mod attachments;
mod editor;
mod palette;
mod platform;
mod rich_text;
mod settings;
mod sidebar;

pub(crate) use platform::{UserPrefs, WindowSize};

use crate::document::{LinkTarget, RichDoc};
use crate::notebook::{ExportFormat, MoveDirection, NoteId, Notebook};
use crate::theme::{
    apply_theme, configure_egui, FontPreference, Palette, ThemeMode, ZoomLevel, ZoomOp, ZoomState,
};
use crate::AppConfig;
use egui::{Key, RichText};
use std::time::Instant;

const RESPONSIVE_BREAKPOINT_PX: f32 = 768.0;

pub(super) enum UiCommand {
    NewNote,
    SelectNote(NoteId),
    RenameNote(NoteId, String),
    DuplicateNote(NoteId),
    MoveNote(NoteId, MoveDirection),
    ReorderNote(NoteId, usize),
    RequestDelete(NoteId),
    ConfirmDelete(NoteId),
    ExportNote(NoteId, ExportFormat),
    ExportAll(ExportFormat),
    ImportFileDialog,
    OpenSettings,
    ToggleCommandPalette,
    ToggleMobileDrawer,
    SetThemeMode(ThemeMode),
    SetFontPreference(FontPreference),
    SetLineNumbers(bool),
    SetShowRibbon(bool),
    SetReducedMotion(bool),
    SetDefaultZoom(ZoomLevel),
    OpenDataDir,
    OpenTarget(LinkTarget),
    ShowBanner(String),
}

pub struct InkiApp {
    notebook: Notebook,
    prefs: platform::UserPrefs,
    zoom: ZoomState,
    scroll_zoom_accum: f32,
    last_normal_window_size: Option<platform::WindowSize>,
    last_ctx_zoom_factor: f32,
    sidebar: sidebar::SidebarState,
    editor: editor::EditorState,
    palette: palette::PaletteState,
    settings: settings::SettingsState,
    mobile_drawer_open: bool,
    status_banner: Option<String>,
    logo_texture: Option<egui::TextureHandle>,
}

impl InkiApp {
    pub fn new(cc: &eframe::CreationContext<'_>, config: AppConfig) -> Result<Self, String> {
        let data_dir = crate::resolve_data_dir(config.data_dir).map_err(|e| e.to_string())?;
        let prefs = platform::UserPrefs::load(&data_dir);
        Self::with_prefs(cc, prefs)
    }

    pub(crate) fn with_prefs(
        cc: &eframe::CreationContext<'_>,
        prefs: platform::UserPrefs,
    ) -> Result<Self, String> {
        let notebook = Notebook::open(prefs.data_dir()).map_err(|e| e.to_string())?;
        let initial_settings = prefs.settings();
        configure_egui(&cc.egui_ctx, initial_settings.appearance());

        let logo_texture =
            image::load_from_memory(include_bytes!("../../assets/icons/favicon.png"))
                .ok()
                .map(|img| {
                    let rgba = img.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                    cc.egui_ctx
                        .load_texture("inki-logo", color_image, egui::TextureOptions::LINEAR)
                });

        Ok(Self {
            notebook,
            prefs,
            zoom: ZoomState::new(initial_settings.default_zoom),
            scroll_zoom_accum: 0.0,
            last_normal_window_size: None,
            last_ctx_zoom_factor: cc.egui_ctx.zoom_factor(),
            sidebar: sidebar::SidebarState::default(),
            editor: editor::EditorState::default(),
            palette: palette::PaletteState::default(),
            settings: settings::SettingsState::default(),
            mobile_drawer_open: false,
            status_banner: None,
            logo_texture,
        })
    }

    fn handle_global_shortcuts(&mut self, ctx: &egui::Context, cmds: &mut Vec<UiCommand>) {
        let mut export_current = false;
        let default_zoom = self.prefs.settings().default_zoom;
        ctx.input_mut(|i| {
            if i.consume_key(egui::Modifiers::COMMAND, Key::K) {
                self.palette.toggle();
            } else if i.consume_key(egui::Modifiers::COMMAND, Key::N) {
                cmds.push(UiCommand::NewNote);
            } else if i.consume_key(egui::Modifiers::COMMAND, Key::S) {
                export_current = true;
            } else if i.consume_key(egui::Modifiers::COMMAND, Key::Plus)
                || i.consume_key(egui::Modifiers::COMMAND, Key::Equals)
            {
                self.zoom.apply_op(ZoomOp::In, default_zoom);
            } else if i.consume_key(egui::Modifiers::COMMAND, Key::Minus) {
                self.zoom.apply_op(ZoomOp::Out, default_zoom);
            } else if i.consume_key(egui::Modifiers::COMMAND, Key::Num0) {
                self.zoom.apply_op(ZoomOp::Reset, default_zoom);
            }
        });

        let zoom_delta = ctx.input(|i| i.zoom_delta());
        self.zoom
            .apply_scroll_delta(zoom_delta, &mut self.scroll_zoom_accum, default_zoom);

        if export_current {
            let _ = self.notebook.flush();
            if let Some(sel) = self.notebook.selected_id().cloned() {
                cmds.push(UiCommand::ExportNote(sel, ExportFormat::Markdown));
            }
        }
    }

    fn render_chrome(
        &mut self,
        ctx: &egui::Context,
        cmds: &mut Vec<UiCommand>,
    ) -> editor::EditorFrameOutcome {
        let app_settings = self.prefs.settings();
        let palette = Palette::for_mode(app_settings.theme_mode);
        let width = ctx.screen_rect().width();
        let is_compact = width < RESPONSIVE_BREAKPOINT_PX;
        let mut editor_outcome = editor::EditorFrameOutcome::default();

        if !is_compact {
            egui::SidePanel::left("inki-sidebar")
                .default_width(260.0)
                .min_width(200.0)
                .max_width(380.0)
                .frame(
                    egui::Frame::side_top_panel(&ctx.style())
                        .fill(palette.sidebar)
                        .inner_margin(egui::Margin::symmetric(10, 8)),
                )
                .show(ctx, |ui| {
                    sidebar::show(
                        ui,
                        &self.notebook,
                        &mut self.sidebar,
                        &palette,
                        self.logo_texture.as_ref(),
                        cmds,
                    );
                });
        } else if self.mobile_drawer_open {
            egui::Window::new("Notes")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::LEFT_TOP, [8.0, 40.0])
                .fixed_size([260.0, (ctx.screen_rect().height() - 56.0).max(240.0)])
                .show(ctx, |ui| {
                    sidebar::show(
                        ui,
                        &self.notebook,
                        &mut self.sidebar,
                        &palette,
                        self.logo_texture.as_ref(),
                        cmds,
                    );
                });
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style())
                    .fill(palette.background)
                    .inner_margin(egui::Margin::symmetric(16, 10)),
            )
            .show(ctx, |ui| {
                if let Some(err) = self.notebook.last_save_error() {
                    ui.colored_label(palette.destructive, format!("Save error: {err}"));
                } else if let Some(msg) = self.status_banner.clone() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(msg).small().color(palette.muted_foreground));
                        if ui.small_button("Dismiss").clicked() {
                            self.status_banner = None;
                        }
                    });
                }

                let overlays_open = self.palette.open
                    || self.settings.open
                    || self.sidebar.confirm_delete.is_some();
                let chrome_ribbon = editor::ChromeRibbonState {
                    is_compact,
                    mobile_drawer_open: self.mobile_drawer_open,
                    palette_open: self.palette.open,
                };
                editor_outcome = editor::show(
                    ui,
                    &mut self.notebook,
                    &mut self.editor,
                    &mut self.zoom,
                    app_settings.default_zoom,
                    app_settings.font_preference,
                    app_settings.line_numbers,
                    app_settings.show_ribbon,
                    overlays_open,
                    chrome_ribbon,
                    &palette,
                    cmds,
                );
            });

        palette::show(
            ctx,
            &self.notebook,
            &mut self.palette,
            app_settings,
            &palette,
            cmds,
        );

        settings::show(
            ctx,
            &mut self.settings,
            &self.prefs,
            &palette,
            self.logo_texture.as_ref(),
            cmds,
        );

        editor_outcome
    }

    fn update_setting(
        &mut self,
        ctx: &egui::Context,
        mutate: impl FnOnce(&mut platform::AppSettings),
    ) {
        let outcome = self.prefs.update(mutate);
        if outcome.appearance_changed {
            apply_theme(ctx, self.prefs.settings().appearance());
        }
    }

    fn dispatch(&mut self, ctx: &egui::Context, cmd: UiCommand) {
        match cmd {
            UiCommand::NewNote => {
                self.notebook.add_note(None, RichDoc::empty(), &[]);
                self.mobile_drawer_open = false;
            }
            UiCommand::SelectNote(id) => {
                self.notebook.select_note(Some(&id));
                self.mobile_drawer_open = false;
            }
            UiCommand::RenameNote(id, title) => {
                self.notebook.rename_note(&id, &title);
            }
            UiCommand::DuplicateNote(id) => {
                self.notebook.duplicate_note(&id);
            }
            UiCommand::MoveNote(id, dir) => {
                self.notebook.move_note(&id, dir);
            }
            UiCommand::ReorderNote(id, target_idx) => {
                self.notebook.reorder_note(&id, target_idx);
            }
            UiCommand::RequestDelete(id) => {
                self.sidebar.confirm_delete = Some(id);
            }
            UiCommand::ConfirmDelete(id) => {
                self.notebook.delete_note(&id);
            }
            UiCommand::ExportNote(id, format) => {
                let title = self
                    .notebook
                    .notes()
                    .iter()
                    .find(|n| n.id() == &id)
                    .map(|n| n.title().to_string())
                    .unwrap_or_else(|| "note".to_string());
                match self.notebook.export_note(&id, format) {
                    Ok(content) => match platform::save_export_dialog(&title, format, &content) {
                        Ok(true) => self.status_banner = Some("Exported note.".to_string()),
                        Ok(false) => {}
                        Err(e) => self.status_banner = Some(format!("Export failed: {e}")),
                    },
                    Err(e) => self.status_banner = Some(format!("Export failed: {e}")),
                }
            }
            UiCommand::ExportAll(format) => match self.notebook.export_all(format) {
                Ok(content) => {
                    match platform::save_export_dialog("inki-notes-export", format, &content) {
                        Ok(true) => self.status_banner = Some("Exported all notes.".to_string()),
                        Ok(false) => {}
                        Err(e) => self.status_banner = Some(format!("Export failed: {e}")),
                    }
                }
                Err(e) => self.status_banner = Some(format!("Export failed: {e}")),
            },
            UiCommand::ImportFileDialog => match platform::open_import_dialog() {
                Ok(Some((name, bytes))) => match self.notebook.import_bytes(&name, &bytes) {
                    Ok(ids) => {
                        self.status_banner = Some(format!("Imported {} note(s).", ids.len()));
                    }
                    Err(e) => self.status_banner = Some(format!("Import failed: {e}")),
                },
                Ok(None) => {}
                Err(e) => self.status_banner = Some(format!("Import failed: {e}")),
            },
            UiCommand::OpenSettings => {
                self.settings.open();
            }
            UiCommand::ToggleCommandPalette => {
                self.palette.toggle();
            }
            UiCommand::ToggleMobileDrawer => {
                self.mobile_drawer_open = !self.mobile_drawer_open;
            }
            UiCommand::SetThemeMode(mode) => {
                self.update_setting(ctx, |s| s.theme_mode = mode);
            }
            UiCommand::SetFontPreference(pref) => {
                self.update_setting(ctx, |s| s.font_preference = pref);
            }
            UiCommand::SetLineNumbers(show) => {
                self.update_setting(ctx, |s| s.line_numbers = show);
            }
            UiCommand::SetShowRibbon(show) => {
                self.update_setting(ctx, |s| s.show_ribbon = show);
            }
            UiCommand::SetReducedMotion(reduced) => {
                self.update_setting(ctx, |s| s.reduced_motion = reduced);
            }
            UiCommand::SetDefaultZoom(zoom) => {
                self.update_setting(ctx, |s| s.default_zoom = zoom);
                self.zoom.set_editor_zoom(zoom);
            }
            UiCommand::OpenDataDir => {
                if let Err(e) = platform::open_in_file_manager(self.prefs.data_dir()) {
                    self.status_banner = Some(format!("Could not open folder: {e}"));
                }
            }
            UiCommand::OpenTarget(target) => {
                let resolved = self
                    .notebook
                    .resolve_target_path(&target)
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| target.as_str().to_string());
                if let Err(e) = platform::open_external_target(&resolved) {
                    self.status_banner = Some(format!("Could not open target: {e}"));
                }
            }
            UiCommand::ShowBanner(msg) => {
                self.status_banner = Some(msg);
            }
        }
    }

    fn schedule_next_repaint(&self, ctx: &egui::Context) {
        let now = Instant::now();
        if let Some(wakeup) = self.notebook.next_persistence_wakeup() {
            ctx.request_repaint_after(wakeup.saturating_duration_since(now));
        }
    }

    fn sample_normal_window_size(&mut self, ctx: &egui::Context) {
        let zoom = ctx.zoom_factor();
        let (inner_rect, minimized, maximized, fullscreen) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.inner_rect, vp.minimized, vp.maximized, vp.fullscreen)
        });

        if !zoom.is_finite() || zoom <= 0.0 {
            return;
        }

        // egui applies set_zoom_factor on begin_pass without rescaling ViewportInfo::inner_rect for that frame.
        let zoom_transition = (zoom - self.last_ctx_zoom_factor).abs() > f32::EPSILON;
        self.last_ctx_zoom_factor = zoom;
        if zoom_transition {
            return;
        }

        if minimized == Some(true) || maximized == Some(true) || fullscreen == Some(true) {
            return;
        }

        if let Some(rect) = inner_rect {
            if let Some(size) = platform::WindowSize::from_normal_viewport([
                rect.width() * zoom,
                rect.height() * zoom,
            ]) {
                self.last_normal_window_size = Some(size);
            }
        }
    }
}

impl eframe::App for InkiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.notebook.tick_persistence(Instant::now());
        let mut cmds = Vec::new();
        self.handle_global_shortcuts(ctx, &mut cmds);
        let editor_outcome = self.render_chrome(ctx, &mut cmds);

        let clicked_outside_editor_and_zoom = ctx.input(|i| {
            i.pointer.primary_pressed()
                && i.pointer.interact_pos().is_some_and(|pos| {
                    let in_editor = editor_outcome
                        .body_editor_rect
                        .is_some_and(|r| r.contains(pos));
                    let in_zoom = editor_outcome
                        .zoom_controls_rect
                        .is_some_and(|r| r.contains(pos));
                    !in_editor && !in_zoom
                })
        });
        self.zoom.update_scope_from_pointer(
            editor_outcome.body_has_focus,
            clicked_outside_editor_and_zoom,
        );

        for cmd in cmds {
            self.dispatch(ctx, cmd);
        }
        self.sample_normal_window_size(ctx);
        self.zoom.sync_to_context(ctx);
        self.schedule_next_repaint(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = self.notebook.flush();
        if let Some(size) = self.last_normal_window_size {
            self.prefs.update(|s| s.window_size = Some(size));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::App as _;
    use tempfile::TempDir;

    fn test_app(dir: &std::path::Path, initial_zoom: f32) -> InkiApp {
        let prefs = platform::UserPrefs::load(dir);
        let notebook = Notebook::open(dir).unwrap();
        let default_zoom = prefs.settings().default_zoom;
        InkiApp {
            notebook,
            prefs,
            zoom: ZoomState::new(default_zoom),
            scroll_zoom_accum: 0.0,
            last_normal_window_size: None,
            last_ctx_zoom_factor: initial_zoom,
            sidebar: sidebar::SidebarState::default(),
            editor: editor::EditorState::default(),
            palette: palette::PaletteState::default(),
            settings: settings::SettingsState::default(),
            mobile_drawer_open: false,
            status_banner: None,
            logo_texture: None,
        }
    }

    fn raw_input_with_viewport(
        inner_rect: Option<egui::Rect>,
        minimized: Option<bool>,
        maximized: Option<bool>,
        fullscreen: Option<bool>,
    ) -> egui::RawInput {
        let mut input = egui::RawInput::default();
        if let Some(vp) = input.viewports.get_mut(&egui::ViewportId::ROOT) {
            vp.inner_rect = inner_rect;
            vp.minimized = minimized;
            vp.maximized = maximized;
            vp.fullscreen = fullscreen;
        }
        input
    }

    fn rect_of(w: f32, h: f32) -> Option<egui::Rect> {
        Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(w, h),
        ))
    }

    #[test]
    fn sample_normal_window_size_compensates_zoom_and_skips_transition_and_non_normal_states() {
        let dir = TempDir::new().unwrap();
        let ctx = egui::Context::default();
        let mut app = test_app(dir.path(), ctx.zoom_factor());

        let _ = ctx.run(
            raw_input_with_viewport(
                rect_of(1353.0, 725.0),
                Some(false),
                Some(false),
                Some(false),
            ),
            |ctx| app.sample_normal_window_size(ctx),
        );
        assert_eq!(app.last_normal_window_size, Some(WindowSize::DEFAULT));

        let _ = ctx.run(
            raw_input_with_viewport(rect_of(1500.0, 840.0), None, None, None),
            |ctx| {
                app.sample_normal_window_size(ctx);
                ctx.set_zoom_factor(1.5);
            },
        );
        assert_eq!(
            app.last_normal_window_size,
            Some(WindowSize {
                width: 1500,
                height: 840,
            })
        );

        let _ = ctx.run(
            raw_input_with_viewport(rect_of(1500.0, 840.0), None, None, None),
            |ctx| app.sample_normal_window_size(ctx),
        );
        assert_eq!(
            app.last_normal_window_size,
            Some(WindowSize {
                width: 1500,
                height: 840,
            }),
            "must skip capture on the zoom transition frame before inner_rect rescales"
        );

        let _ = ctx.run(
            raw_input_with_viewport(rect_of(902.0, 483.33334), None, None, None),
            |ctx| app.sample_normal_window_size(ctx),
        );
        assert_eq!(
            app.last_normal_window_size,
            Some(WindowSize::DEFAULT),
            "must recover 1353x725 once settled inner_rect reflects 1.5x zoom"
        );

        for state in [
            (
                rect_of(1920.0, 1080.0),
                Some(true),
                Some(false),
                Some(false),
            ),
            (
                rect_of(1920.0, 1080.0),
                Some(false),
                Some(true),
                Some(false),
            ),
            (
                rect_of(1920.0, 1080.0),
                Some(false),
                Some(false),
                Some(true),
            ),
            (rect_of(0.0, 0.0), Some(false), Some(false), Some(false)),
            (rect_of(200.0, 200.0), Some(false), Some(false), Some(false)),
        ] {
            let _ = ctx.run(
                raw_input_with_viewport(state.0, state.1, state.2, state.3),
                |ctx| app.sample_normal_window_size(ctx),
            );
            assert_eq!(app.last_normal_window_size, Some(WindowSize::DEFAULT));
        }
    }

    #[test]
    fn on_exit_persists_captured_normal_size_and_preserves_saved_when_uncaptured() {
        let dir = TempDir::new().unwrap();
        let ctx = egui::Context::default();
        let mut app = test_app(dir.path(), ctx.zoom_factor());

        let _ = ctx.run(
            raw_input_with_viewport(
                rect_of(1440.0, 900.0),
                Some(false),
                Some(false),
                Some(false),
            ),
            |ctx| app.sample_normal_window_size(ctx),
        );
        app.on_exit(None);

        let expected = WindowSize {
            width: 1440,
            height: 900,
        };
        assert_eq!(
            UserPrefs::load(dir.path()).settings().window_size,
            Some(expected)
        );

        let mut fresh_app = test_app(dir.path(), ctx.zoom_factor());
        assert_eq!(fresh_app.last_normal_window_size, None);
        fresh_app.on_exit(None);
        assert_eq!(
            UserPrefs::load(dir.path()).settings().window_size,
            Some(expected),
            "exiting without a sampled normal viewport must preserve previously saved size"
        );
    }
}
