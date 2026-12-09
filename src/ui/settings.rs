use super::platform::{AppSettings, RibbonMode, UserPrefs};
use super::UiCommand;
use crate::theme::{
    brand_family, clickable_cursor, paint_icon, rounded_checkbox, FontPreference, FrameScale, Icon,
    ModalTransition, PageTransition, Palette, SurfaceStyle, SurfaceTransition, ThemeMode,
    ZoomLevel,
};
use crate::APP_ABOUT;
use egui::{
    Align, Align2, Color32, FontId, Id, Key, Layout, Margin, Modifiers, Pos2, Rect, RichText,
    Sense, Stroke, StrokeKind, Vec2,
};

const COMPACT_BREAKPOINT_PX: f32 = 460.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
enum SettingsSection {
    #[default]
    Appearance,
    Editor,
    Storage,
    About,
}

#[derive(Debug, Clone, Copy)]
struct SectionMeta {
    id: SettingsSection,
    label: &'static str,
    icon: Icon,
}

impl SettingsSection {
    const ALL: [Self; 4] = [Self::Appearance, Self::Editor, Self::Storage, Self::About];

    const fn meta(self) -> SectionMeta {
        match self {
            Self::Appearance => SectionMeta {
                id: Self::Appearance,
                label: "Appearance",
                icon: Icon::ThemeSun,
            },
            Self::Editor => SectionMeta {
                id: Self::Editor,
                label: "Editor",
                icon: Icon::LineNumbers,
            },
            Self::Storage => SectionMeta {
                id: Self::Storage,
                label: "Storage",
                icon: Icon::Folder,
            },
            Self::About => SectionMeta {
                id: Self::About,
                label: "About",
                icon: Icon::Info,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingId {
    ThemeMode,
    DisplayFont,
    ReducedMotion,
    RibbonMode,
    LineNumbers,
    DefaultZoom,
    DataDirectory,
    AboutApp,
}

#[derive(Debug, Clone, Copy)]
struct SettingSpec {
    id: SettingId,
    section: SettingsSection,
    title: &'static str,
    description: &'static str,
    keywords: &'static [&'static str],
}

impl SettingSpec {
    fn matches(&self, tokens: &[String]) -> bool {
        if tokens.is_empty() {
            return true;
        }
        let section_label = self.section.meta().label.to_lowercase();
        let title = self.title.to_lowercase();
        let description = self.description.to_lowercase();
        tokens.iter().all(|tok| {
            section_label.contains(tok)
                || title.contains(tok)
                || description.contains(tok)
                || self
                    .keywords
                    .iter()
                    .any(|kw| kw.to_lowercase().contains(tok))
        })
    }
}

const SETTINGS_CATALOG: &[SettingSpec] = &[
    SettingSpec {
        id: SettingId::ThemeMode,
        section: SettingsSection::Appearance,
        title: "Theme",
        description: "Choose between light and dark interface themes.",
        keywords: &["theme", "dark", "light", "mode", "color"],
    },
    SettingSpec {
        id: SettingId::DisplayFont,
        section: SettingsSection::Appearance,
        title: "Display Font",
        description: "Choose the default typeface for note content.",
        keywords: &[
            "font", "mono", "geist", "normal", "default", "auto", "typeface",
        ],
    },
    SettingSpec {
        id: SettingId::ReducedMotion,
        section: SettingsSection::Appearance,
        title: "Reduce UI animations",
        description: "Minimize motion and transition timing across the interface.",
        keywords: &[
            "motion",
            "animations",
            "transitions",
            "reduced",
            "accessibility",
        ],
    },
    SettingSpec {
        id: SettingId::RibbonMode,
        section: SettingsSection::Editor,
        title: "Formatting ribbon",
        description: "Control when the floating formatting ribbon appears in the editor.",
        keywords: &[
            "ribbon",
            "toolbar",
            "formatting",
            "buttons",
            "hover",
            "always",
            "off",
        ],
    },
    SettingSpec {
        id: SettingId::LineNumbers,
        section: SettingsSection::Editor,
        title: "Show line numbers in editor",
        description: "Display line numbers alongside note blocks.",
        keywords: &["line", "numbers", "gutter"],
    },
    SettingSpec {
        id: SettingId::DefaultZoom,
        section: SettingsSection::Editor,
        title: "Default Zoom",
        description: "Starting text zoom level for notes.",
        keywords: &["zoom", "scale", "size", "magnify", "percent"],
    },
    SettingSpec {
        id: SettingId::DataDirectory,
        section: SettingsSection::Storage,
        title: "Data Directory",
        description: "Location where notes and preferences are saved.",
        keywords: &[
            "data",
            "directory",
            "folder",
            "storage",
            "path",
            "explorer",
            "files",
        ],
    },
    SettingSpec {
        id: SettingId::AboutApp,
        section: SettingsSection::About,
        title: "About Inki",
        description: "Application version and technology stack.",
        keywords: &["about", "version", "inki", "info", "stack", "credits"],
    },
];

#[derive(Debug, Default)]
pub(super) struct SettingsState {
    pub open: bool,
    section: SettingsSection,
    query: String,
    focus_search: bool,
}

impl SettingsState {
    pub(super) fn open(&mut self) {
        self.open = true;
        self.query.clear();
        self.focus_search = true;
    }

    pub(super) fn close(&mut self) {
        self.open = false;
        self.query.clear();
    }
}

fn tokenize_query(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}

fn section_match_counts(tokens: &[String]) -> [usize; 4] {
    let mut counts = [0_usize; 4];
    for spec in SETTINGS_CATALOG {
        if spec.matches(tokens) {
            if let Some(idx) = SettingsSection::ALL.iter().position(|&s| s == spec.section) {
                counts[idx] += 1;
            }
        }
    }
    counts
}

pub(super) fn show(
    ctx: &egui::Context,
    state: &mut SettingsState,
    prefs: &UserPrefs,
    palette: &Palette,
    logo_texture: Option<&egui::TextureHandle>,
    out_cmds: &mut Vec<UiCommand>,
) {
    let Some(transition) = ModalTransition::begin(ctx, Id::new("settings-modal-anim"), state.open)
    else {
        return;
    };

    if transition.interactive {
        // Read popup state outside input_mut to avoid re-entrant ContextImpl lock contention.
        let any_popup = ctx.memory(|m| m.any_popup_open());
        let mut close_modal = false;
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::COMMAND, Key::F) {
                state.focus_search = true;
            }
            if !any_popup && i.consume_key(Modifiers::NONE, Key::Escape) {
                if state.query.is_empty() {
                    close_modal = true;
                } else {
                    state.query.clear();
                    state.focus_search = true;
                }
            }
        });
        if close_modal {
            state.close();
            ctx.request_repaint();
        }
    } else {
        state.focus_search = false;
    }

    let screen = ctx.screen_rect();
    let scrim_sense = if transition.interactive {
        Sense::click()
    } else {
        Sense::empty()
    };
    egui::Area::new(Id::new("settings-scrim"))
        .order(egui::Order::Middle)
        .interactable(transition.interactive)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let resp = ui.allocate_rect(screen, scrim_sense);
            ui.painter().rect_filled(
                screen,
                egui::CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(0, 0, 0, transition.scrim_alpha(120)),
            );
            if transition.interactive && resp.clicked() {
                state.close();
            }
        });

    let settings = prefs.settings();
    let modal_w = (screen.width() - 32.0).clamp(320.0, 600.0);
    let modal_h = (screen.height() - 48.0).clamp(300.0, 440.0);

    let (modal_frame, inner_scale) = FrameScale::MODAL.container(6);
    let modal_frame = transition.frame(
        modal_frame,
        palette.popover,
        Stroke::new(1.0_f32, palette.border),
    );

    egui::Window::new("Application Settings")
        .id(Id::new("inki-settings-modal"))
        .order(egui::Order::Foreground)
        .interactable(transition.interactive)
        .collapsible(false)
        .resizable(false)
        .title_bar(false)
        .anchor(Align2::CENTER_CENTER, [0.0, transition.slide_y(10.0)])
        .fixed_size([modal_w, modal_h])
        .frame(modal_frame)
        .show(ctx, |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            transition.apply_content_opacity(ui);
            egui::Frame::NONE
                .inner_margin(Margin::symmetric(6, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new("Settings").size(16.0).family(brand_family()),
                            )
                            .selectable(false),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let close_btn = egui::Button::new("Close")
                                .corner_radius(FrameScale::CONTROL.corner_radius());
                            if ui.add(close_btn).clicked() {
                                state.close();
                            }
                        });
                    });

                    ui.add_space(6.0);
                    show_search_bar(ui, state, palette);
                });

            ui.separator();

            if let Some(err) = prefs.last_error() {
                egui::TopBottomPanel::bottom("settings-error-footer")
                    .frame(egui::Frame::NONE.inner_margin(Margin::symmetric(6, 4)))
                    .show_separator_line(false)
                    .show_inside(ui, |ui| {
                        ui.separator();
                        ui.add_space(2.0);
                        ui.colored_label(
                            palette.destructive,
                            format!("Settings save error: {err}"),
                        );
                    });
            }

            let tokens = tokenize_query(&state.query);
            let searching = !tokens.is_empty();
            let counts = section_match_counts(&tokens);

            if modal_w >= COMPACT_BREAKPOINT_PX {
                const RAIL_PADDING: u8 = 8;
                let rail_w = (modal_w * 0.27).clamp(136.0, 164.0);
                let body_h = ui.available_height().max(120.0);
                let rail_inset = f32::from(RAIL_PADDING) * 2.0;
                let rail_frame = egui::Frame::NONE
                    .corner_radius(inner_scale.corner_radius())
                    .inner_margin(Margin::same(RAIL_PADDING as i8))
                    .fill(palette.sidebar);
                let nav_scale = inner_scale.inset_floored(RAIL_PADDING, FrameScale::FLOOR.radius);

                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(rail_w, body_h),
                        Layout::top_down(Align::Min),
                        |ui| {
                            rail_frame.show(ui, |ui| {
                                ui.set_width((rail_w - rail_inset).max(40.0));
                                ui.set_min_height((body_h - rail_inset).max(40.0));
                                show_sidebar_nav(ui, state, &counts, searching, nav_scale, palette);
                            });
                        },
                    );

                    ui.separator();

                    let content_w = ui.available_width().max(120.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(content_w, body_h),
                        Layout::top_down(Align::Min),
                        |ui| {
                            show_body_scroll(
                                ui,
                                state,
                                prefs,
                                settings,
                                &tokens,
                                searching,
                                palette,
                                logo_texture,
                                out_cmds,
                            );
                        },
                    );
                });
            } else {
                egui::Frame::NONE
                    .inner_margin(Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        show_compact_nav_strip(ui, state, &counts, searching, palette);
                    });
                ui.separator();
                show_body_scroll(
                    ui,
                    state,
                    prefs,
                    settings,
                    &tokens,
                    searching,
                    palette,
                    logo_texture,
                    out_cmds,
                );
            }
        });
}

fn show_search_bar(ui: &mut egui::Ui, state: &mut SettingsState, palette: &Palette) {
    let search_id = Id::new("settings-search-input");
    let focused = ui.ctx().memory(|m| m.has_focus(search_id));

    egui::Frame::NONE
        .fill(palette.muted)
        .stroke(Stroke::new(
            1.0_f32,
            if focused {
                palette.ring
            } else {
                palette.border
            },
        ))
        .corner_radius(FrameScale::CONTROL.corner_radius())
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                paint_icon(
                    ui.painter(),
                    icon_rect,
                    palette.muted_foreground,
                    Icon::Search,
                );

                let clear_reserve = if state.query.is_empty() { 0.0 } else { 26.0 };
                let edit_w = (ui.available_width() - clear_reserve).max(60.0);
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut state.query)
                        .id(search_id)
                        .frame(false)
                        .hint_text("Search settings...")
                        .desired_width(edit_w),
                );
                if state.focus_search {
                    edit.request_focus();
                    state.focus_search = false;
                }

                if !state.query.is_empty() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if clear_search_button(ui, palette).clicked() {
                            state.query.clear();
                            state.focus_search = true;
                        }
                    });
                }
            });
        });
}

fn clear_search_button(ui: &mut egui::Ui, palette: &Palette) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        if hovered {
            ui.painter()
                .rect_filled(rect, FrameScale::FLOOR.corner_radius(), palette.accent);
        }
        let fg = if hovered {
            palette.foreground
        } else {
            palette.muted_foreground
        };
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(12.0));
        paint_icon(ui.painter(), icon_rect, fg, Icon::Close);
    }
    clickable_cursor(resp).on_hover_text("Clear search")
}

fn show_sidebar_nav(
    ui: &mut egui::Ui,
    state: &mut SettingsState,
    counts: &[usize; 4],
    searching: bool,
    nav_scale: FrameScale,
    palette: &Palette,
) {
    let radius = nav_scale.corner_radius();
    for (idx, section) in SettingsSection::ALL.iter().copied().enumerate() {
        let meta = section.meta();
        let count = counts[idx];
        let active = !searching && state.section == meta.id;
        let dimmed = searching && count == 0;

        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
        let resp = clickable_cursor(resp);
        let nav_id = ui.id().with(("settings-nav-item", meta.id));
        if ui.is_rect_visible(rect) {
            let surface = SurfaceTransition::begin(ui.ctx(), nav_id, active, resp.hovered())
                .resolve(&SurfaceStyle::nav_tile(palette));
            if surface.fill != Color32::TRANSPARENT {
                ui.painter().rect_filled(rect, radius, surface.fill);
            }
            if surface.stroke != Stroke::NONE {
                ui.painter()
                    .rect_stroke(rect, radius, surface.stroke, StrokeKind::Inside);
            }

            let fg = if dimmed && !active && !resp.hovered() {
                palette.muted_foreground.gamma_multiply(0.5)
            } else {
                surface.fg
            };

            let icon_rect = Rect::from_center_size(
                Pos2::new(rect.min.x + 14.0, rect.center().y),
                Vec2::splat(14.0),
            );
            paint_icon(ui.painter(), icon_rect, fg, meta.icon);

            let label_font = FontId::proportional(13.0);
            ui.painter().text(
                Pos2::new(rect.min.x + 28.0, rect.center().y),
                Align2::LEFT_CENTER,
                meta.label,
                label_font,
                fg,
            );

            if searching {
                let count_color = if count == 0 {
                    palette.muted_foreground.gamma_multiply(0.5)
                } else {
                    palette.muted_foreground
                };
                ui.painter().text(
                    Pos2::new(rect.max.x - 8.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    count.to_string(),
                    FontId::proportional(11.5),
                    count_color,
                );
            }
        }

        if resp.clicked() {
            SurfaceTransition::pulse(ui.ctx(), nav_id);
            state.section = meta.id;
            if !state.query.is_empty() {
                state.query.clear();
            }
        }
    }
}

fn show_compact_nav_strip(
    ui: &mut egui::Ui,
    state: &mut SettingsState,
    counts: &[usize; 4],
    searching: bool,
    palette: &Palette,
) {
    let radius = FrameScale::CONTROL.corner_radius();
    ui.horizontal_wrapped(|ui| {
        for (idx, section) in SettingsSection::ALL.iter().copied().enumerate() {
            let meta = section.meta();
            let count = counts[idx];
            let active = !searching && state.section == meta.id;
            let dimmed = searching && count == 0;
            let text = if searching {
                format!("{} ({})", meta.label, count)
            } else {
                meta.label.to_owned()
            };
            let font = FontId::proportional(12.5);
            let preview =
                ui.painter()
                    .layout_no_wrap(text.clone(), font.clone(), palette.foreground);
            let pill_w = 24.0 + preview.size().x + 8.0;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(pill_w, 26.0), Sense::click());
            let resp = clickable_cursor(resp);

            let nav_id = ui.id().with(("settings-compact-nav", meta.id));
            if ui.is_rect_visible(rect) {
                let surface = SurfaceTransition::begin(ui.ctx(), nav_id, active, resp.hovered())
                    .resolve(&SurfaceStyle::nav_tile(palette));
                if surface.fill != Color32::TRANSPARENT {
                    ui.painter().rect_filled(rect, radius, surface.fill);
                }
                if surface.stroke != Stroke::NONE {
                    ui.painter()
                        .rect_stroke(rect, radius, surface.stroke, StrokeKind::Inside);
                }

                let fg = if dimmed && !active && !resp.hovered() {
                    palette.muted_foreground.gamma_multiply(0.5)
                } else {
                    surface.fg
                };
                let icon_rect = Rect::from_center_size(
                    Pos2::new(rect.min.x + 13.0, rect.center().y),
                    Vec2::splat(13.0),
                );
                paint_icon(ui.painter(), icon_rect, fg, meta.icon);

                let galley = ui.painter().layout_no_wrap(text, font, fg);
                ui.painter().galley(
                    Pos2::new(rect.min.x + 24.0, rect.center().y - galley.size().y * 0.5),
                    galley,
                    fg,
                );
            }

            if resp.clicked() {
                SurfaceTransition::pulse(ui.ctx(), nav_id);
                state.section = meta.id;
                if !state.query.is_empty() {
                    state.query.clear();
                }
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn show_body_scroll(
    ui: &mut egui::Ui,
    state: &mut SettingsState,
    prefs: &UserPrefs,
    settings: AppSettings,
    tokens: &[String],
    searching: bool,
    palette: &Palette,
    logo_texture: Option<&egui::TextureHandle>,
    out_cmds: &mut Vec<UiCommand>,
) {
    let scroll_key = if searching { None } else { Some(state.section) };
    let page = PageTransition::begin(ui.ctx(), Id::new("settings-page-anim"), &scroll_key);
    egui::ScrollArea::vertical()
        .id_salt(("settings-body-scroll", scroll_key))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            page.apply_opacity(ui);
            let dy = page.slide_y(5.0);
            if dy > 0.0 {
                ui.add_space(dy);
            }
            egui::Frame::NONE
                .inner_margin(Margin {
                    left: 8,
                    right: 10,
                    top: 6,
                    bottom: 8,
                })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if !searching {
                        let meta = state.section.meta();
                        ui.label(RichText::new(meta.label).size(14.5));
                        ui.add_space(6.0);
                        let items: Vec<&SettingSpec> = SETTINGS_CATALOG
                            .iter()
                            .filter(|s| s.section == state.section)
                            .collect();
                        render_section_items(
                            ui,
                            &items,
                            prefs,
                            settings,
                            palette,
                            logo_texture,
                            out_cmds,
                        );
                        return;
                    }

                    let mut any_match = false;
                    for section in SettingsSection::ALL {
                        let matches: Vec<&SettingSpec> = SETTINGS_CATALOG
                            .iter()
                            .filter(|s| s.section == section && s.matches(tokens))
                            .collect();
                        if matches.is_empty() {
                            continue;
                        }
                        if any_match {
                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(6.0);
                        }
                        any_match = true;
                        ui.label(
                            RichText::new(section.meta().label)
                                .small()
                                .color(palette.muted_foreground),
                        );
                        ui.add_space(6.0);
                        render_section_items(
                            ui,
                            &matches,
                            prefs,
                            settings,
                            palette,
                            logo_texture,
                            out_cmds,
                        );
                    }

                    if !any_match {
                        ui.add_space(36.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "No settings match \"{}\"",
                                    state.query.trim()
                                ))
                                .color(palette.muted_foreground),
                            );
                            ui.add_space(8.0);
                            let clear_btn = egui::Button::new("Clear search")
                                .corner_radius(FrameScale::CONTROL.corner_radius());
                            if ui.add(clear_btn).clicked() {
                                state.query.clear();
                                state.focus_search = true;
                            }
                        });
                    }
                });
        });
}

fn render_section_items(
    ui: &mut egui::Ui,
    items: &[&SettingSpec],
    prefs: &UserPrefs,
    settings: AppSettings,
    palette: &Palette,
    logo_texture: Option<&egui::TextureHandle>,
    out_cmds: &mut Vec<UiCommand>,
) {
    for (idx, spec) in items.iter().enumerate() {
        if idx > 0 {
            ui.add_space(10.0);
        }
        render_setting(ui, spec, prefs, settings, palette, logo_texture, out_cmds);
    }
}

fn render_setting(
    ui: &mut egui::Ui,
    spec: &SettingSpec,
    prefs: &UserPrefs,
    settings: AppSettings,
    palette: &Palette,
    logo_texture: Option<&egui::TextureHandle>,
    out_cmds: &mut Vec<UiCommand>,
) {
    match spec.id {
        SettingId::ThemeMode => {
            render_theme_switch_row(ui, spec, settings.theme_mode, palette, |mode| {
                out_cmds.push(UiCommand::SetThemeMode(mode));
            });
        }
        SettingId::DisplayFont => {
            render_dropdown_row(
                ui,
                spec,
                settings.font_preference,
                &FontPreference::ALL,
                FontPreference::label,
                palette,
                |pref| out_cmds.push(UiCommand::SetFontPreference(pref)),
            );
        }
        SettingId::ReducedMotion => {
            let mut val = settings.reduced_motion;
            if rounded_checkbox(ui, &mut val, spec.title, palette).changed() {
                out_cmds.push(UiCommand::SetReducedMotion(val));
            }
            ui.label(
                RichText::new(spec.description)
                    .small()
                    .color(palette.muted_foreground),
            );
        }
        SettingId::RibbonMode => {
            render_dropdown_row(
                ui,
                spec,
                settings.ribbon_mode,
                &RibbonMode::ALL,
                RibbonMode::label,
                palette,
                |picked| out_cmds.push(UiCommand::SetRibbonMode(picked)),
            );
        }
        SettingId::LineNumbers => {
            let mut val = settings.line_numbers;
            if rounded_checkbox(ui, &mut val, spec.title, palette).changed() {
                out_cmds.push(UiCommand::SetLineNumbers(val));
            }
            ui.label(
                RichText::new(spec.description)
                    .small()
                    .color(palette.muted_foreground),
            );
        }
        SettingId::DefaultZoom => {
            ui.horizontal(|ui| {
                ui.label(spec.title);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut z = settings.default_zoom;
                    let radius = FrameScale::CONTROL.corner_radius();
                    let plus = egui::Button::new("+")
                        .min_size(Vec2::splat(26.0))
                        .corner_radius(radius);
                    if ui.add_enabled(z.percent() < ZoomLevel::MAX, plus).clicked() {
                        z.zoom_in();
                        out_cmds.push(UiCommand::SetDefaultZoom(z));
                    }
                    ui.label(RichText::new(z.to_string()).color(palette.muted_foreground));
                    let minus = egui::Button::new("-")
                        .min_size(Vec2::splat(26.0))
                        .corner_radius(radius);
                    if ui
                        .add_enabled(z.percent() > ZoomLevel::MIN, minus)
                        .clicked()
                    {
                        z.zoom_out();
                        out_cmds.push(UiCommand::SetDefaultZoom(z));
                    }
                });
            });
            ui.label(
                RichText::new(spec.description)
                    .small()
                    .color(palette.muted_foreground),
            );
        }
        SettingId::DataDirectory => {
            ui.horizontal(|ui| {
                ui.label(spec.title);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let btn = egui::Button::new("Open in Explorer")
                        .corner_radius(FrameScale::CONTROL.corner_radius());
                    if ui.add(btn).clicked() {
                        out_cmds.push(UiCommand::OpenDataDir);
                    }
                });
            });
            ui.add_space(4.0);
            egui::Frame::NONE
                .fill(palette.muted)
                .stroke(Stroke::new(1.0_f32, palette.border))
                .corner_radius(FrameScale::CONTROL.corner_radius())
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(
                            RichText::new(prefs.data_dir().display().to_string())
                                .small()
                                .color(palette.muted_foreground),
                        )
                        .wrap(),
                    );
                });
            ui.add_space(2.0);
            ui.label(
                RichText::new(spec.description)
                    .small()
                    .color(palette.muted_foreground),
            );
        }
        SettingId::AboutApp => {
            show_about_section(ui, logo_texture, palette);
            ui.add_space(10.0);
            let replay_btn = egui::Button::new("Replay onboarding")
                .corner_radius(FrameScale::CONTROL.corner_radius());
            if ui.add(replay_btn).clicked() {
                out_cmds.push(UiCommand::OpenOnboarding);
            }
        }
    }
}

fn render_theme_switch_row(
    ui: &mut egui::Ui,
    spec: &SettingSpec,
    current: ThemeMode,
    palette: &Palette,
    on_toggle: impl FnOnce(ThemeMode),
) {
    let is_dark = current == ThemeMode::Dark;
    let mut toggled = false;

    ui.horizontal(|ui| {
        ui.label(spec.title);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if theme_toggle_switch(ui, is_dark, palette).clicked() {
                toggled = true;
            }
            ui.label(RichText::new(current.label()).color(palette.muted_foreground));
        });
    });

    if toggled {
        on_toggle(current.toggled());
    }

    ui.add_space(2.0);
    ui.label(
        RichText::new(spec.description)
            .small()
            .color(palette.muted_foreground),
    );
}

fn theme_toggle_switch(ui: &mut egui::Ui, is_dark: bool, palette: &Palette) -> egui::Response {
    const TRACK_SIZE: Vec2 = Vec2::new(40.0, 22.0);
    const TRACK_RADIUS: u8 = 11;
    const THUMB_RADIUS: f32 = 8.0;
    const THUMB_INSET: f32 = 11.0;

    let (rect, resp) = ui.allocate_exact_size(TRACK_SIZE, Sense::click());
    if ui.is_rect_visible(rect) {
        let duration = if ui.ctx().style().animation_time == 0.0 {
            0.0
        } else {
            0.14
        };
        let t = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("theme-switch"), is_dark, duration);
        let radius = egui::CornerRadius::same(TRACK_RADIUS);
        let (track_fill, track_stroke, thumb_fill) = if is_dark {
            (
                palette.brand_accent,
                Stroke::new(1.0_f32, palette.brand_accent),
                palette.brand_accent_foreground,
            )
        } else {
            let stroke_color = if resp.hovered() {
                palette.ring
            } else {
                palette.border
            };
            (
                palette.muted,
                Stroke::new(1.0_f32, stroke_color),
                palette.foreground,
            )
        };
        ui.painter()
            .rect(rect, radius, track_fill, track_stroke, StrokeKind::Inside);
        let thumb_x = egui::lerp((rect.min.x + THUMB_INSET)..=(rect.max.x - THUMB_INSET), t);
        ui.painter().circle_filled(
            Pos2::new(thumb_x, rect.center().y),
            THUMB_RADIUS,
            thumb_fill,
        );
    }

    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, is_dark, "Theme")
    });
    clickable_cursor(resp)
}

fn render_dropdown_row<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    spec: &SettingSpec,
    current: T,
    options: &[T],
    label_of: impl Fn(T) -> &'static str,
    palette: &Palette,
    on_pick: impl FnOnce(T),
) {
    let mut picked = current;
    let mut show_combo = |ui: &mut egui::Ui| {
        egui::ComboBox::from_id_salt(("settings-dropdown", spec.title))
            .selected_text(label_of(current))
            .width(180.0)
            .show_ui(ui, |ui| {
                for &val in options {
                    ui.selectable_value(&mut picked, val, label_of(val));
                }
            });
    };

    if ui.available_width() >= 360.0 {
        ui.horizontal(|ui| {
            ui.label(spec.title);
            ui.with_layout(Layout::right_to_left(Align::Center), show_combo);
        });
    } else {
        ui.label(spec.title);
        ui.add_space(4.0);
        show_combo(ui);
    }

    if picked != current {
        on_pick(picked);
    }

    ui.add_space(2.0);
    ui.label(
        RichText::new(spec.description)
            .small()
            .color(palette.muted_foreground),
    );
}

fn show_about_section(
    ui: &mut egui::Ui,
    logo_texture: Option<&egui::TextureHandle>,
    palette: &Palette,
) {
    ui.vertical_centered(|ui| {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let total_w = if logo_texture.is_some() { 96.0 } else { 52.0 };
            ui.add_space(((ui.available_width() - total_w) * 0.5).max(0.0));
            if let Some(tex) = logo_texture {
                ui.add(
                    egui::Image::from_texture(tex)
                        .fit_to_exact_size(Vec2::splat(28.0))
                        .corner_radius(FrameScale::CONTROL.corner_radius()),
                );
            }
            ui.add(
                egui::Label::new(
                    RichText::new(APP_ABOUT.name)
                        .size(20.0)
                        .family(brand_family()),
                )
                .selectable(false),
            );
        });
        ui.add_space(2.0);
        ui.label(
            RichText::new(format!("Version {}", APP_ABOUT.version))
                .small()
                .color(palette.muted_foreground),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new(format!("Author: {}", APP_ABOUT.author))
                .small()
                .color(palette.muted_foreground),
        );
        ui.add_space(8.0);
        ui.label(APP_ABOUT.description);
        ui.add_space(4.0);
        ui.label(
            RichText::new(APP_ABOUT.tech_stack)
                .small()
                .color(palette.muted_foreground),
        );
        ui.add_space(6.0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{configure_egui, Appearance};
    use tempfile::tempdir;

    fn catalog_matches(query: &str) -> Vec<SettingId> {
        let tokens = tokenize_query(query);
        SETTINGS_CATALOG
            .iter()
            .filter(|s| s.matches(&tokens))
            .map(|s| s.id)
            .collect()
    }

    #[test]
    fn catalog_search_matches_across_sections_multi_token_and_zero_match() {
        assert_eq!(catalog_matches("zoom"), vec![SettingId::DefaultZoom]);
        assert_eq!(catalog_matches("dark"), vec![SettingId::ThemeMode]);
        assert_eq!(
            catalog_matches("line numbers"),
            vec![SettingId::LineNumbers]
        );
        assert_eq!(catalog_matches("EDITOR ZOOM"), vec![SettingId::DefaultZoom]);
        assert!(catalog_matches("nonexistent-setting-xyz").is_empty());
    }

    #[test]
    fn escape_clears_query_first_then_closes_modal() {
        let dir = tempdir().unwrap();
        let prefs = UserPrefs::load(dir.path());
        let palette = Palette::for_mode(ThemeMode::Light);
        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());

        let mut state = SettingsState::default();
        state.open();
        state.query = "zoom".to_string();

        let screen = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0)));
        let mut cmds = Vec::new();
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: screen,
                ..Default::default()
            },
            |ctx| show(ctx, &mut state, &prefs, &palette, None, &mut cmds),
        );
        assert!(state.open);
        assert_eq!(state.query, "zoom");

        let esc_event = egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: screen,
                events: vec![esc_event.clone()],
                ..Default::default()
            },
            |ctx| show(ctx, &mut state, &prefs, &palette, None, &mut cmds),
        );
        assert!(state.open, "first Escape must keep modal open");
        assert!(state.query.is_empty(), "first Escape must clear query");
        assert!(
            ctx.memory(|m| m.has_focus(Id::new("settings-search-input"))),
            "first Escape must re-focus the search input"
        );

        let _ = ctx.run(
            egui::RawInput {
                screen_rect: screen,
                events: vec![esc_event],
                ..Default::default()
            },
            |ctx| show(ctx, &mut state, &prefs, &palette, None, &mut cmds),
        );
        assert!(!state.open, "second Escape must close modal");
    }

    #[test]
    fn frame_scale_concentric_math() {
        assert_eq!(FrameScale::MODAL.inset(6), FrameScale::SURFACE);
        assert_eq!(FrameScale::SURFACE.inset(4), FrameScale::CONTROL);
        assert_eq!(
            FrameScale::CONTROL.inset_floored(4, FrameScale::FLOOR.radius),
            FrameScale::FLOOR
        );
        assert_eq!(FrameScale::CONTROL.wrap(2), FrameScale::new(8));

        let (modal_frame, inner_scale) = FrameScale::MODAL.container(6);
        assert_eq!(inner_scale, FrameScale::SURFACE);
        assert_eq!(modal_frame.corner_radius, FrameScale::MODAL.corner_radius());
        assert_eq!(modal_frame.inner_margin, Margin::same(6));
    }

    #[test]
    fn cmd_f_focuses_search_and_compact_layout_renders() {
        let dir = tempdir().unwrap();
        let prefs = UserPrefs::load(dir.path());
        let palette = Palette::for_mode(ThemeMode::Dark);
        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());

        let mut state = SettingsState::default();
        state.open();
        state.focus_search = false;

        let compact_screen = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 480.0)));
        let mut cmds = Vec::new();
        let cmd_f = egui::Event::Key {
            key: Key::F,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        };
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: compact_screen,
                events: vec![cmd_f],
                ..Default::default()
            },
            |ctx| show(ctx, &mut state, &prefs, &palette, None, &mut cmds),
        );
        assert!(state.open);
        assert!(
            ctx.memory(|m| m.has_focus(Id::new("settings-search-input"))),
            "Cmd/Ctrl+F must focus the search input"
        );
    }

    #[test]
    fn rounded_checkbox_restores_control_corner_radius() {
        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());
        let mut checked = false;
        let mut after_radius = egui::CornerRadius::ZERO;

        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 200.0))),
                ..Default::default()
            },
            |ctx| {
                let palette = Palette::for_mode(ThemeMode::Light);
                egui::CentralPanel::default().show(ctx, |ui| {
                    let _ = rounded_checkbox(ui, &mut checked, "Test option", &palette);
                    after_radius = ui.visuals().widgets.inactive.corner_radius;
                });
            },
        );
        assert_eq!(after_radius, FrameScale::CONTROL.corner_radius());
    }

    #[test]
    fn error_banner_stays_within_modal_bounds_even_on_zero_match_search() {
        let dir = tempdir().unwrap();
        let blocking_file = dir.path().join("not-a-dir");
        std::fs::write(&blocking_file, b"x").unwrap();
        let mut prefs = UserPrefs::load(&blocking_file);
        prefs.update(|s| s.reduced_motion = true);
        assert!(prefs.last_error().is_some());

        let palette = Palette::for_mode(ThemeMode::Light);
        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());

        let mut state = SettingsState::default();
        state.open();
        state.query = "no-such-setting".to_string();

        let screen = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0)));
        let mut cmds = Vec::new();
        let mut modal_rect = Rect::NOTHING;
        let mut error_pos: Option<Pos2> = None;
        for _ in 0..2 {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: screen,
                    ..Default::default()
                },
                |ctx| show(ctx, &mut state, &prefs, &palette, None, &mut cmds),
            );
            modal_rect = ctx
                .memory(|m| m.area_rect(Id::new("inki-settings-modal")))
                .unwrap_or(Rect::NOTHING);
            error_pos = output.shapes.iter().find_map(|cs| match &cs.shape {
                egui::epaint::Shape::Text(text)
                    if text.galley.text().contains("Settings save error:") =>
                {
                    Some(text.pos)
                }
                _ => None,
            });
        }
        assert!(modal_rect.is_positive());
        assert!(modal_rect.width() <= 600.0 + 16.0 && modal_rect.height() <= 440.0 + 16.0);
        let pos = error_pos.expect("error banner must render during zero-match search");
        assert!(
            modal_rect.contains(pos),
            "error banner pos {pos:?} must stay inside modal rect {modal_rect:?}"
        );
    }

    #[test]
    fn appearance_section_renders_theme_and_font_dropdowns_without_panicking() {
        let dir = tempdir().unwrap();
        let prefs = UserPrefs::load(dir.path());
        let palette = Palette::for_mode(ThemeMode::Light);
        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());

        let mut state = SettingsState::default();
        state.open();
        assert_eq!(state.section, SettingsSection::Appearance);

        let mut cmds = Vec::new();
        let screen = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0)));
        let mut rendered_texts = Vec::new();
        for _ in 0..2 {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: screen,
                    ..Default::default()
                },
                |ctx| show(ctx, &mut state, &prefs, &palette, None, &mut cmds),
            );
            rendered_texts = output
                .shapes
                .iter()
                .filter_map(|cs| match &cs.shape {
                    egui::epaint::Shape::Text(text) => Some(text.galley.text().to_owned()),
                    _ => None,
                })
                .collect();
        }
        assert!(rendered_texts
            .iter()
            .any(|t| t == ThemeMode::default().label()));
        assert!(rendered_texts
            .iter()
            .any(|t| t == FontPreference::default().label()));
        assert_eq!(ThemeMode::ALL, [ThemeMode::Light, ThemeMode::Dark]);
        assert_eq!(
            FontPreference::ALL,
            [
                FontPreference::Auto,
                FontPreference::Fixed(crate::theme::DisplayFont::GeistMono),
                FontPreference::Fixed(crate::theme::DisplayFont::Geist),
            ]
        );
    }

    #[test]
    fn theme_switch_toggles_between_light_and_dark_on_click() {
        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());
        let palette = Palette::for_mode(ThemeMode::Light);
        let screen = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 120.0)));
        let spec = SETTINGS_CATALOG
            .iter()
            .find(|s| s.id == SettingId::ThemeMode)
            .expect("ThemeMode spec must exist");

        let mut switch_rect = Rect::NOTHING;
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: screen,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    switch_rect = theme_toggle_switch(ui, false, &palette).rect;
                });
            },
        );
        assert!(switch_rect.is_positive());

        let click_pos = switch_rect.center();
        let mut emitted = None;
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: screen,
                events: vec![
                    egui::Event::PointerMoved(click_pos),
                    egui::Event::PointerButton {
                        pos: click_pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: click_pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let resp = theme_toggle_switch(ui, false, &palette);
                    if resp.clicked() {
                        emitted = Some(ThemeMode::Light.toggled());
                    }
                });
            },
        );
        assert_eq!(emitted, Some(ThemeMode::Dark));

        let mut row_toggled = None;
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: screen,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    render_theme_switch_row(ui, spec, ThemeMode::Dark, &palette, |m| {
                        row_toggled = Some(m);
                    });
                });
            },
        );
        assert_eq!(row_toggled, None);
    }
}
