use super::{FolderAuthAction, UiCommand};
use crate::notebook::{
    DropPlace, ExportFormat, Folder, FolderColor, FolderId, LabelId, LockError, MoveDirection,
    Note, NoteId, Notebook,
};
use crate::theme::{
    brand_family, clickable_cursor, icon_button, icon_menu_button, mod_key, paint_icon,
    primary_button, semibold_family, Icon, ModalTransition, Palette, SurfaceStyle,
    SurfaceTransition,
};
use egui::{
    Align2, Color32, CornerRadius, FontFamily, Key, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use time::{OffsetDateTime, UtcOffset};

#[derive(Clone, PartialEq, Eq)]
enum FolderInlineEdit {
    Create {
        buf: String,
        focus: bool,
        assign_note: Option<NoteId>,
    },
    Rename {
        id: FolderId,
        buf: String,
        focus: bool,
    },
}

#[derive(Clone, PartialEq, Eq)]
enum NoteDropTarget {
    Reorder { anchor: NoteId, place: DropPlace },
    AssignFolder(FolderId),
    Unfile,
}

#[derive(Clone, PartialEq, Eq)]
struct FolderDropTarget {
    anchor: FolderId,
    place: DropPlace,
}

#[derive(Clone)]
enum SidebarDrag {
    Note {
        id: NoteId,
        start_pos: Pos2,
        active: bool,
        target: Option<NoteDropTarget>,
    },
    Folder {
        id: FolderId,
        start_pos: Pos2,
        active: bool,
        target: Option<FolderDropTarget>,
    },
}

struct FolderAuthModal {
    action: FolderAuthAction,
    folder_name: String,
    current_buf: String,
    passcode_buf: String,
    confirm_buf: String,
    focus_input: bool,
    error: Option<String>,
}

#[derive(Default)]
pub(super) struct SidebarState {
    renaming_id: Option<NoteId>,
    rename_buf: String,
    focus_rename: bool,
    confirm_delete: Option<NoteId>,
    last_confirm_delete: Option<NoteId>,
    folder_edit: Option<FolderInlineEdit>,
    drag: Option<SidebarDrag>,
    folder_auth: Option<FolderAuthModal>,
    active_folder: Option<FolderId>,
}

impl SidebarState {
    pub(super) fn begin_rename(&mut self, id: NoteId, current_title: &str) {
        self.renaming_id = Some(id);
        self.rename_buf = current_title.to_string();
        self.focus_rename = true;
    }

    pub(super) fn request_delete_note(&mut self, id: NoteId) {
        self.confirm_delete = Some(id);
    }

    pub(super) fn begin_create_folder(&mut self, assign_note: Option<NoteId>) {
        self.folder_edit = Some(FolderInlineEdit::Create {
            buf: String::new(),
            focus: true,
            assign_note,
        });
    }

    pub(super) fn open_folder_auth(&mut self, action: FolderAuthAction, notebook: &Notebook) {
        let folder_name = notebook
            .folder(action.folder_id())
            .map(|f| f.name().to_string())
            .unwrap_or_else(|| "Folder".to_string());
        self.folder_auth = Some(FolderAuthModal {
            action,
            folder_name,
            current_buf: String::new(),
            passcode_buf: String::new(),
            confirm_buf: String::new(),
            focus_input: true,
            error: None,
        });
    }

    pub(super) fn apply_auth_result(&mut self, res: Result<(), LockError>) {
        match res {
            Ok(()) => {
                self.folder_auth = None;
            }
            Err(err) => {
                if let Some(modal) = self.folder_auth.as_mut() {
                    modal.error = Some(err.to_string());
                    modal.focus_input = true;
                }
            }
        }
    }

    pub(super) fn select_folder(&mut self, id: FolderId) {
        self.active_folder = Some(id);
    }

    pub(super) fn clear_active_if(&mut self, id: &FolderId) {
        if self.active_folder.as_ref() == Some(id) {
            self.active_folder = None;
        }
    }

    pub(super) fn has_modal_open(&self) -> bool {
        self.confirm_delete.is_some() || self.folder_auth.is_some()
    }

    pub(super) fn active_folder(&self) -> Option<&FolderId> {
        self.active_folder.as_ref()
    }

    fn is_creating_folder(&self) -> bool {
        matches!(self.folder_edit, Some(FolderInlineEdit::Create { .. }))
    }

    fn is_dragging(&self) -> bool {
        matches!(
            self.drag,
            Some(SidebarDrag::Note { active: true, .. } | SidebarDrag::Folder { active: true, .. })
        )
    }

    fn is_dragging_note(&self) -> bool {
        matches!(self.drag, Some(SidebarDrag::Note { active: true, .. }))
    }
}

pub(super) fn show(
    ui: &mut egui::Ui,
    notebook: &Notebook,
    state: &mut SidebarState,
    palette: &Palette,
    logo_texture: Option<&egui::TextureHandle>,
    out_cmds: &mut Vec<UiCommand>,
) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if let Some(tex) = logo_texture {
            ui.add(
                egui::Image::from_texture(tex)
                    .fit_to_exact_size(Vec2::splat(20.0))
                    .corner_radius(CornerRadius::same(5)),
            );
        }
        ui.add(
            egui::Label::new(RichText::new("Inki").size(15.0).family(brand_family()))
                .selectable(false),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let new_tip = format!("New Note ({}+N)", mod_key());
            if icon_button(ui, Icon::NewNote, &new_tip, false, palette).clicked() {
                out_cmds.push(UiCommand::NewNote);
            }
            if icon_button(
                ui,
                Icon::Import,
                "Import (.md, .txt, .json)",
                false,
                palette,
            )
            .clicked()
            {
                out_cmds.push(UiCommand::ImportFileDialog);
            }
        });
    });
    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);

    if let Some(ref active) = state.active_folder {
        if notebook.folder(active).is_none() || notebook.is_folder_locked(active) {
            state.active_folder = None;
        }
    }

    let folders = notebook.folders();
    let notes = notebook.notes();
    let selected_id = notebook.selected_id().cloned();

    let mut folder_rects: Vec<(FolderId, Rect)> = Vec::with_capacity(folders.len());
    let mut unfile_rect: Option<Rect> = None;

    if !folders.is_empty() || state.is_creating_folder() {
        show_folder_grid(
            ui,
            notebook,
            folders,
            state,
            palette,
            &mut folder_rects,
            out_cmds,
        );
        ui.separator();
        ui.add_space(4.0);
    }

    if state.active_folder.is_some() || (state.is_dragging_note() && !folders.is_empty()) {
        ui.horizontal(|ui| {
            let unfile_hovered = matches!(
                state.drag,
                Some(SidebarDrag::Note {
                    target: Some(NoteDropTarget::Unfile),
                    ..
                })
            );
            let pill = egui::Button::new(RichText::new("All Notes").small())
                .selected(state.active_folder.is_none() || unfile_hovered)
                .corner_radius(CornerRadius::same(6));
            let resp = clickable_cursor(ui.add(pill));
            unfile_rect = Some(resp.rect);
            if resp.clicked() {
                state.active_folder = None;
            }
        });
        ui.add_space(4.0);
    }

    let visible_notes: Vec<&Note> = notes
        .iter()
        .copied()
        .filter(|n| {
            state
                .active_folder
                .as_ref()
                .is_none_or(|fid| n.folder_id() == Some(fid))
        })
        .collect();

    let mut card_rects: Vec<(NoteId, Rect)> = Vec::with_capacity(visible_notes.len());
    let mut commit_rename: Option<(NoteId, String)> = None;
    let mut cancel_rename = false;

    egui::TopBottomPanel::bottom("sidebar-settings-footer")
        .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(0, 2)))
        .show_separator_line(false)
        .show_inside(ui, |ui| {
            ui.separator();
            ui.add_space(2.0);
            let right_inset = 2.0_f32
                + if ui.style().spacing.scroll.floating {
                    0.0
                } else {
                    ui.style().spacing.scroll.bar_width
                        + ui.style().spacing.scroll.bar_inner_margin
                        + ui.style().spacing.scroll.bar_outer_margin
                };
            let card_w = (ui.available_width() - right_inset).max(80.0);
            let card_size = Vec2::new(card_w, 34.0);
            let (settings_rect, settings_resp) = ui.allocate_exact_size(card_size, Sense::click());
            let settings_resp = clickable_cursor(settings_resp);
            #[cfg(test)]
            ui.ctx().memory_mut(|m| {
                m.data
                    .insert_temp(egui::Id::new("debug-settings-card-rect"), settings_rect);
            });
            if ui.is_rect_visible(settings_rect) {
                let card_id = ui.id().with("sidebar-settings-card");
                let surface =
                    SurfaceTransition::begin(ui.ctx(), card_id, false, settings_resp.hovered())
                        .resolve(&SurfaceStyle::nav_tile(palette));
                if surface.fill != Color32::TRANSPARENT {
                    ui.painter()
                        .rect_filled(settings_rect, CornerRadius::same(8), surface.fill);
                }
                if surface.stroke != Stroke::NONE {
                    ui.painter().rect_stroke(
                        settings_rect,
                        CornerRadius::same(8),
                        surface.stroke,
                        egui::StrokeKind::Inside,
                    );
                }
                let icon_rect = Rect::from_center_size(
                    Pos2::new(settings_rect.min.x + 18.0, settings_rect.center().y),
                    Vec2::splat(16.0),
                );
                paint_icon(ui.painter(), icon_rect, surface.fg, Icon::Settings);
                ui.painter().text(
                    Pos2::new(settings_rect.min.x + 34.0, settings_rect.center().y),
                    Align2::LEFT_CENTER,
                    "Settings",
                    egui::FontId::new(13.5, semibold_family()),
                    palette.foreground,
                );
            }
            if settings_resp.clicked() {
                SurfaceTransition::pulse(ui.ctx(), ui.id().with("sidebar-settings-card"));
                out_cmds.push(UiCommand::OpenSettings);
            }
        });

    let now_local = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());

    egui::ScrollArea::vertical()
        .id_salt("sidebar-notes-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if visible_notes.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    let msg = if state.active_folder.is_some() {
                        "No notes in this folder"
                    } else {
                        "No notes yet"
                    };
                    ui.label(RichText::new(msg).color(palette.muted_foreground));
                    ui.add_space(6.0);
                    if primary_button(ui, "Create note", palette).clicked() {
                        out_cmds.push(UiCommand::NewNote);
                    }
                });
                let rem_rect = ui.available_rect_before_wrap();
                show_empty_area_context_menu(ui, rem_rect, out_cmds);
                return;
            }

            let note_card_style = SurfaceStyle::note_card(palette);
            for note in &visible_notes {
                let id = note.id().clone();
                let is_selected = selected_id.as_ref() == Some(&id);
                let is_dragging_this = matches!(
                    &state.drag,
                    Some(SidebarDrag::Note { id: did, active: true, .. }) if did == &id
                );

                let card_id = ui.id().with(("note-card", id.as_str()));
                let prev_hovered = ui.ctx().read_response(card_id).is_some_and(|r| r.hovered());
                let surface =
                    SurfaceTransition::begin(ui.ctx(), card_id, is_selected, prev_hovered)
                        .resolve(&note_card_style);

                let mut option_btn_rect: Option<Rect> = None;

                let frame_resp = egui::Frame::NONE
                    .fill(if is_dragging_this {
                        palette.muted
                    } else {
                        surface.fill
                    })
                    .stroke(surface.stroke)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());

                        if state.renaming_id.as_ref() == Some(&id) {
                            let edit = ui.add(
                                egui::TextEdit::singleline(&mut state.rename_buf)
                                    .desired_width(f32::INFINITY),
                            );
                            if state.focus_rename {
                                edit.request_focus();
                                state.focus_rename = false;
                            }
                            if ui.input(|i| i.key_pressed(Key::Escape)) {
                                cancel_rename = true;
                            } else if (edit.lost_focus() || ui.input(|i| i.key_pressed(Key::Enter)))
                                && !cancel_rename
                            {
                                commit_rename = Some((id.clone(), state.rename_buf.clone()));
                            }
                        } else {
                            ui.horizontal(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let (btn_rect, _) = ui
                                            .allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                                        option_btn_rect = Some(btn_rect);
                                        ui.with_layout(
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(note.title())
                                                            .family(semibold_family()),
                                                    )
                                                    .truncate(),
                                                );
                                            },
                                        );
                                    },
                                );
                            });
                            let preview = note.preview(64);
                            if !preview.is_empty() {
                                ui.label(
                                    RichText::new(preview)
                                        .small()
                                        .family(FontFamily::Proportional)
                                        .color(palette.muted_foreground),
                                );
                            }
                            if !note.labels().is_empty() {
                                ui.add_space(3.0);
                                ui.horizontal_wrapped(|ui| {
                                    for l in note.labels() {
                                        let m = l.meta();
                                        let c = Color32::from_rgb(m.rgb[0], m.rgb[1], m.rgb[2]);
                                        let (dot_rect, _) = ui.allocate_exact_size(
                                            egui::vec2(8.0, 8.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().circle_filled(dot_rect.center(), 3.5, c);
                                        ui.label(
                                            RichText::new(m.name)
                                                .small()
                                                .color(palette.muted_foreground),
                                        );
                                    }
                                });
                            }

                            ui.add_space(3.0);
                            let folder_meta = note.folder_id().and_then(|fid| notebook.folder(fid));
                            let edited_str = format_edited_date(note.updated_at_ms(), now_local);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if let Some(folder) = folder_meta {
                                    let swatch = palette.folder_swatch(folder.color());
                                    egui::Frame::NONE
                                        .fill(swatch.fill)
                                        .stroke(Stroke::new(1.0_f32, swatch.border))
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(egui::Margin::symmetric(5, 1))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 3.0;
                                                let (f_rect, _) = ui.allocate_exact_size(
                                                    Vec2::splat(10.0),
                                                    Sense::hover(),
                                                );
                                                paint_icon(
                                                    ui.painter(),
                                                    f_rect,
                                                    swatch.accent,
                                                    Icon::Folder,
                                                );
                                                ui.label(
                                                    RichText::new(folder.name())
                                                        .small()
                                                        .color(palette.foreground),
                                                );
                                            });
                                        });
                                }
                                ui.label(
                                    RichText::new(edited_str)
                                        .small()
                                        .color(palette.muted_foreground),
                                );
                            });
                        }
                    });

                let rect = frame_resp.response.rect;
                #[cfg(test)]
                if card_rects.is_empty() {
                    ui.ctx().memory_mut(|m| {
                        m.data
                            .insert_temp(egui::Id::new("debug-first-card-rect"), rect);
                    });
                }
                card_rects.push((id.clone(), rect));

                let interact =
                    clickable_cursor(ui.interact(rect, card_id, Sense::click_and_drag()));

                if interact.clicked() && !state.is_dragging() {
                    SurfaceTransition::pulse(ui.ctx(), card_id);
                    out_cmds.push(UiCommand::SelectNote(id.clone()));
                }
                if interact.double_clicked() {
                    state.begin_rename(id.clone(), note.title());
                }
                if interact.drag_started() && state.renaming_id.as_ref() != Some(&id) {
                    if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                        state.drag = Some(SidebarDrag::Note {
                            id: id.clone(),
                            start_pos: pos,
                            active: false,
                            target: None,
                        });
                    }
                }

                interact.context_menu(|ui| {
                    show_note_context_menu(ui, note, folders, notebook, state, palette, out_cmds);
                });

                if let Some(btn_rect) = option_btn_rect {
                    let mut btn_ui = ui.new_child(egui::UiBuilder::new().max_rect(btn_rect));
                    icon_menu_button(
                        &mut btn_ui,
                        ("note-card-options", id.as_str()),
                        Icon::More,
                        "Note Options",
                        palette,
                        |ui| {
                            show_note_context_menu(
                                ui, note, folders, notebook, state, palette, out_cmds,
                            );
                        },
                    );
                }

                ui.add_space(4.0);
            }

            let rem_rect = ui.available_rect_before_wrap();
            show_empty_area_context_menu(ui, rem_rect, out_cmds);
        });

    if cancel_rename {
        state.renaming_id = None;
    } else if let Some((id, new_title)) = commit_rename {
        state.renaming_id = None;
        out_cmds.push(UiCommand::RenameNote(id, new_title));
    }

    handle_sidebar_drag(
        ui,
        notebook,
        folders,
        &notes,
        &folder_rects,
        unfile_rect,
        &card_rects,
        state,
        palette,
        out_cmds,
    );

    if let Some(del_id) = state.confirm_delete.clone() {
        state.last_confirm_delete = Some(del_id);
    }
    if let Some(del_id) = state.last_confirm_delete.clone() {
        if let Some(transition) = ModalTransition::begin(
            ui.ctx(),
            egui::Id::new("delete-note-modal-anim"),
            state.confirm_delete.is_some(),
        ) {
            show_delete_note_modal(ui, &del_id, &notes, state, palette, transition, out_cmds);
        } else {
            state.last_confirm_delete = None;
        }
    }

    if state.folder_auth.is_some() {
        show_folder_auth_modal(ui, state, palette, out_cmds);
    }
}

fn show_empty_area_context_menu(ui: &egui::Ui, rem_rect: Rect, out_cmds: &mut Vec<UiCommand>) {
    if rem_rect.height() <= 0.0 || rem_rect.width() <= 0.0 {
        return;
    }
    let empty_interact = ui.interact(rem_rect, ui.id().with("sidebar-empty-area"), Sense::click());
    empty_interact.context_menu(|ui| {
        if ui.button("New Note").clicked() {
            out_cmds.push(UiCommand::NewNote);
            ui.close_menu();
        }
        if ui.button("New Folder").clicked() {
            out_cmds.push(UiCommand::BeginCreateFolder { assign_note: None });
            ui.close_menu();
        }
        if ui.button("Import File").clicked() {
            out_cmds.push(UiCommand::ImportFileDialog);
            ui.close_menu();
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn show_folder_grid(
    ui: &mut egui::Ui,
    notebook: &Notebook,
    folders: &[Folder],
    state: &mut SidebarState,
    palette: &Palette,
    folder_rects: &mut Vec<(FolderId, Rect)>,
    out_cmds: &mut Vec<UiCommand>,
) {
    const FOLDERS_PER_ROW: usize = 3;
    let gap = 6.0_f32;
    let avail_w = ui.available_width();
    let tile_w =
        ((avail_w - gap * (FOLDERS_PER_ROW as f32 - 1.0)) / FOLDERS_PER_ROW as f32).max(44.0);
    let tile_size = Vec2::new(tile_w, 52.0);

    let mut commit_new: Option<(String, Option<NoteId>)> = None;
    let mut cancel_new = false;
    let mut commit_rename: Option<(FolderId, String)> = None;
    let mut cancel_rename = false;

    enum GridSlot<'a> {
        Folder(&'a Folder),
        Skeleton,
    }

    let mut slots: Vec<GridSlot<'_>> = folders.iter().map(GridSlot::Folder).collect();
    slots.push(GridSlot::Skeleton);

    for row in slots.chunks(FOLDERS_PER_ROW) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for slot in row {
                match slot {
                    GridSlot::Folder(folder) => {
                        let fid = folder.id().clone();
                        let is_active = state.active_folder.as_ref() == Some(&fid);
                        let is_locked = notebook.is_folder_locked(&fid);
                        let is_note_drop = matches!(
                            &state.drag,
                            Some(SidebarDrag::Note {
                                active: true,
                                target: Some(NoteDropTarget::AssignFolder(id)),
                                ..
                            }) if id == &fid
                        );
                        let is_dragging_this = matches!(
                            &state.drag,
                            Some(SidebarDrag::Folder { id, active: true, .. }) if id == &fid
                        );
                        let is_renaming = matches!(
                            &state.folder_edit,
                            Some(FolderInlineEdit::Rename { id, .. }) if id == &fid
                        );

                        let sense = if is_renaming {
                            Sense::click()
                        } else {
                            Sense::click_and_drag()
                        };
                        let (rect, resp) = ui.allocate_exact_size(tile_size, sense);
                        let resp = clickable_cursor(resp);
                        folder_rects.push((fid.clone(), rect));

                        let tile_id = ui.id().with(("folder-tile", fid.as_str()));
                        if ui.is_rect_visible(rect) {
                            let swatch = palette.folder_swatch(folder.color());
                            let style = if folder.color().is_some() {
                                SurfaceStyle {
                                    rest_fill: swatch.fill.gamma_multiply(0.65),
                                    hover_fill: swatch.fill,
                                    active_fill: swatch.fill,
                                    rest_stroke: Stroke::new(1.0_f32, swatch.border),
                                    hover_stroke: Stroke::new(1.0_f32, swatch.accent),
                                    active_stroke: Stroke::new(1.5_f32, swatch.accent),
                                    rest_fg: palette.muted_foreground,
                                    active_fg: palette.foreground,
                                    pulse_fill: swatch.fill,
                                    pulse_stroke: Stroke::new(1.5_f32, swatch.accent),
                                }
                            } else {
                                SurfaceStyle::nav_tile(palette)
                            };
                            let surface = SurfaceTransition::begin(
                                ui.ctx(),
                                tile_id,
                                is_note_drop || is_active,
                                resp.hovered(),
                            )
                            .resolve(&style);
                            let bg = if is_dragging_this {
                                palette.muted
                            } else {
                                surface.fill
                            };
                            if bg != Color32::TRANSPARENT {
                                ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
                            }

                            if surface.stroke != Stroke::NONE {
                                ui.painter().rect_stroke(
                                    rect,
                                    CornerRadius::same(8),
                                    surface.stroke,
                                    egui::StrokeKind::Inside,
                                );
                            }

                            let icon_rect = Rect::from_center_size(
                                Pos2::new(rect.center().x, rect.min.y + 17.0),
                                Vec2::splat(18.0),
                            );
                            let icon_fg = if folder.color().is_some() {
                                swatch.accent
                            } else {
                                surface.fg
                            };
                            paint_icon(ui.painter(), icon_rect, icon_fg, Icon::Folder);

                            if folder.is_protected() {
                                let lock_rect = Rect::from_center_size(
                                    Pos2::new(rect.max.x - 10.0, rect.min.y + 10.0),
                                    Vec2::splat(11.0),
                                );
                                let lock_icon = if is_locked { Icon::Lock } else { Icon::Unlock };
                                paint_icon(
                                    ui.painter(),
                                    lock_rect,
                                    palette.muted_foreground,
                                    lock_icon,
                                );
                            }

                            if !is_renaming {
                                let text_fg = surface.fg;
                                let galley = ui.painter().layout(
                                    folder.name().to_string(),
                                    egui::FontId::new(11.5, FontFamily::Proportional),
                                    text_fg,
                                    tile_w - 8.0,
                                );
                                let label_pos = Pos2::new(
                                    rect.center().x - galley.size().x * 0.5,
                                    rect.min.y + 32.0,
                                );
                                ui.painter()
                                    .with_clip_rect(rect.shrink2(Vec2::new(3.0, 2.0)))
                                    .galley(label_pos, galley, text_fg);
                            }
                        }

                        if is_renaming {
                            if let Some(FolderInlineEdit::Rename { buf, focus, .. }) =
                                state.folder_edit.as_mut()
                            {
                                let band = Rect::from_min_max(
                                    Pos2::new(rect.min.x + 3.0, rect.min.y + 28.0),
                                    Pos2::new(rect.max.x - 3.0, rect.max.y - 3.0),
                                );
                                let mut edit_ui =
                                    ui.new_child(egui::UiBuilder::new().max_rect(band));
                                let edit_id = edit_ui.id().with(("rename-folder", fid.as_str()));
                                let edit_resp = edit_ui.add(
                                    egui::TextEdit::singleline(buf)
                                        .id(edit_id)
                                        .frame(false)
                                        .font(egui::FontId::new(11.5, FontFamily::Proportional))
                                        .horizontal_align(egui::Align::Center)
                                        .desired_width(f32::INFINITY),
                                );
                                if *focus {
                                    edit_resp.request_focus();
                                    *focus = false;
                                }
                                if edit_ui.input(|i| i.key_pressed(Key::Escape)) {
                                    cancel_rename = true;
                                } else if edit_resp.lost_focus()
                                    || edit_ui.input(|i| i.key_pressed(Key::Enter))
                                {
                                    commit_rename = Some((fid.clone(), buf.clone()));
                                }
                            }
                        } else {
                            if resp.clicked() && !state.is_dragging() {
                                SurfaceTransition::pulse(ui.ctx(), tile_id);
                                if is_locked {
                                    out_cmds.push(UiCommand::PromptFolderAuth(
                                        FolderAuthAction::Unlock {
                                            folder_id: fid.clone(),
                                            select_on_unlock: true,
                                        },
                                    ));
                                } else if is_active {
                                    state.active_folder = None;
                                } else {
                                    state.active_folder = Some(fid.clone());
                                }
                            }
                            if resp.drag_started() {
                                if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                                    state.drag = Some(SidebarDrag::Folder {
                                        id: fid.clone(),
                                        start_pos: pos,
                                        active: false,
                                        target: None,
                                    });
                                }
                            }
                        }

                        resp.context_menu(|ui| {
                            show_folder_context_menu(
                                ui, folder, is_locked, state, palette, out_cmds,
                            );
                        });
                    }
                    GridSlot::Skeleton => {
                        let (rect, resp) = ui.allocate_exact_size(tile_size, Sense::click());
                        let resp = clickable_cursor(resp);
                        let is_creating = state.is_creating_folder();

                        if ui.is_rect_visible(rect) {
                            let bg = if is_creating || resp.hovered() {
                                palette.muted
                            } else {
                                Color32::TRANSPARENT
                            };
                            if bg != Color32::TRANSPARENT {
                                ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
                            }
                            let dash_color = if is_creating || resp.hovered() {
                                palette.ring
                            } else {
                                palette.border
                            };
                            paint_dashed_rect(
                                ui.painter(),
                                rect.shrink(0.5),
                                CornerRadius::same(8),
                                Stroke::new(1.0_f32, dash_color),
                            );

                            let icon_rect = Rect::from_center_size(
                                Pos2::new(rect.center().x, rect.min.y + 17.0),
                                Vec2::splat(18.0),
                            );
                            let fg = if is_creating || resp.hovered() {
                                palette.foreground
                            } else {
                                palette.muted_foreground
                            };
                            paint_icon(ui.painter(), icon_rect, fg, Icon::FolderPlus);

                            if !is_creating {
                                let galley = ui.painter().layout(
                                    "New Folder".to_string(),
                                    egui::FontId::new(11.0, FontFamily::Proportional),
                                    fg,
                                    tile_w - 6.0,
                                );
                                let label_pos = Pos2::new(
                                    rect.center().x - galley.size().x * 0.5,
                                    rect.min.y + 32.0,
                                );
                                ui.painter()
                                    .with_clip_rect(rect.shrink2(Vec2::new(3.0, 2.0)))
                                    .galley(label_pos, galley, fg);
                            }
                        }

                        if is_creating {
                            if let Some(FolderInlineEdit::Create {
                                buf,
                                focus,
                                assign_note,
                            }) = state.folder_edit.as_mut()
                            {
                                let band = Rect::from_min_max(
                                    Pos2::new(rect.min.x + 3.0, rect.min.y + 28.0),
                                    Pos2::new(rect.max.x - 3.0, rect.max.y - 3.0),
                                );
                                let mut edit_ui =
                                    ui.new_child(egui::UiBuilder::new().max_rect(band));
                                let edit_id = edit_ui.id().with("new-folder-input");
                                let edit_resp = edit_ui.add(
                                    egui::TextEdit::singleline(buf)
                                        .id(edit_id)
                                        .frame(false)
                                        .hint_text("Name...")
                                        .font(egui::FontId::new(11.5, FontFamily::Proportional))
                                        .horizontal_align(egui::Align::Center)
                                        .desired_width(f32::INFINITY),
                                );
                                if *focus {
                                    edit_resp.request_focus();
                                    *focus = false;
                                }
                                if edit_ui.input(|i| i.key_pressed(Key::Escape)) {
                                    cancel_new = true;
                                } else if edit_resp.lost_focus()
                                    || edit_ui.input(|i| i.key_pressed(Key::Enter))
                                {
                                    let trimmed = buf.trim().to_string();
                                    if trimmed.is_empty() {
                                        cancel_new = true;
                                    } else {
                                        commit_new = Some((trimmed, assign_note.clone()));
                                    }
                                }
                            }
                        } else if resp.clicked() {
                            state.begin_create_folder(None);
                        }
                    }
                }
            }
        });
        ui.add_space(4.0);
    }

    if cancel_new {
        state.folder_edit = None;
    } else if let Some((name, assign_note)) = commit_new {
        state.folder_edit = None;
        out_cmds.push(UiCommand::CreateFolderAndAssign { name, assign_note });
    }

    if cancel_rename {
        state.folder_edit = None;
    } else if let Some((fid, new_name)) = commit_rename {
        state.folder_edit = None;
        out_cmds.push(UiCommand::RenameFolder(fid, new_name));
    }
}

fn show_folder_context_menu(
    ui: &mut egui::Ui,
    folder: &Folder,
    is_locked: bool,
    state: &mut SidebarState,
    palette: &Palette,
    out_cmds: &mut Vec<UiCommand>,
) {
    let fid = folder.id().clone();
    if is_locked {
        if ui.button("Unlock Folder...").clicked() {
            out_cmds.push(UiCommand::PromptFolderAuth(FolderAuthAction::Unlock {
                folder_id: fid.clone(),
                select_on_unlock: true,
            }));
            ui.close_menu();
        }
        ui.separator();
        if ui
            .button(RichText::new("Delete").color(palette.destructive))
            .clicked()
        {
            out_cmds.push(UiCommand::PromptFolderAuth(FolderAuthAction::DeleteLocked(
                fid,
            )));
            ui.close_menu();
        }
        return;
    }

    if ui.button("Rename").clicked() {
        state.folder_edit = Some(FolderInlineEdit::Rename {
            id: fid.clone(),
            buf: folder.name().to_string(),
            focus: true,
        });
        ui.close_menu();
    }

    ui.menu_button("Color", |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (def_rect, def_resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
            let def_resp = clickable_cursor(def_resp);
            ui.painter()
                .circle_filled(def_rect.center(), 7.0, palette.muted);
            let def_stroke = if folder.color().is_none() {
                Stroke::new(1.5_f32, palette.foreground)
            } else {
                Stroke::new(1.0_f32, palette.border)
            };
            ui.painter()
                .circle_stroke(def_rect.center(), 7.0, def_stroke);
            if def_resp.on_hover_text("Default").clicked() {
                out_cmds.push(UiCommand::SetFolderColor(fid.clone(), None));
                ui.close_menu();
            }

            for color in FolderColor::ALL {
                let meta = color.meta();
                let rgb = Color32::from_rgb(meta.rgb[0], meta.rgb[1], meta.rgb[2]);
                let (c_rect, c_resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                let c_resp = clickable_cursor(c_resp);
                ui.painter().circle_filled(c_rect.center(), 7.0, rgb);
                if folder.color() == Some(color) {
                    ui.painter().circle_stroke(
                        c_rect.center(),
                        8.5,
                        Stroke::new(1.5_f32, palette.foreground),
                    );
                }
                if c_resp.on_hover_text(meta.name).clicked() {
                    out_cmds.push(UiCommand::SetFolderColor(fid.clone(), Some(color)));
                    ui.close_menu();
                }
            }
        });
    });

    ui.separator();
    if folder.is_protected() {
        if ui.button("Lock Folder").clicked() {
            out_cmds.push(UiCommand::LockFolder(fid.clone()));
            ui.close_menu();
        }
        if ui.button("Change Passcode...").clicked() {
            out_cmds.push(UiCommand::PromptFolderAuth(
                FolderAuthAction::ChangePasscode(fid.clone()),
            ));
            ui.close_menu();
        }
        if ui.button("Remove Passcode...").clicked() {
            out_cmds.push(UiCommand::PromptFolderAuth(
                FolderAuthAction::RemovePasscode(fid.clone()),
            ));
            ui.close_menu();
        }
    } else if ui.button("Set Passcode...").clicked() {
        out_cmds.push(UiCommand::PromptFolderAuth(FolderAuthAction::SetPasscode(
            fid.clone(),
        )));
        ui.close_menu();
    }

    ui.separator();
    ui.horizontal(|ui| {
        const MOVE_ACTIONS: [(MoveDirection, Icon, &str); 4] = [
            (MoveDirection::Top, Icon::MoveToTop, "Move to Start"),
            (MoveDirection::Up, Icon::MoveUp, "Move Left"),
            (MoveDirection::Down, Icon::MoveDown, "Move Right"),
            (MoveDirection::Bottom, Icon::MoveToBottom, "Move to End"),
        ];
        for (dir, icon, tip) in MOVE_ACTIONS {
            if icon_button(ui, icon, tip, false, palette).clicked() {
                out_cmds.push(UiCommand::MoveFolder(fid.clone(), dir));
                ui.close_menu();
            }
        }
    });

    ui.separator();
    if ui
        .button(RichText::new("Delete").color(palette.destructive))
        .clicked()
    {
        out_cmds.push(UiCommand::DeleteFolder(fid));
        ui.close_menu();
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_sidebar_drag(
    ui: &egui::Ui,
    notebook: &Notebook,
    folders: &[Folder],
    notes: &[&Note],
    folder_rects: &[(FolderId, Rect)],
    unfile_rect: Option<Rect>,
    card_rects: &[(NoteId, Rect)],
    state: &mut SidebarState,
    palette: &Palette,
    out_cmds: &mut Vec<UiCommand>,
) {
    let Some(mut drag) = state.drag.take() else {
        return;
    };
    let pointer_down = ui.input(|i| i.pointer.primary_down());
    let pointer_pos = ui.input(|i| i.pointer.interact_pos());

    match &mut drag {
        SidebarDrag::Note {
            id,
            start_pos,
            active,
            target,
        } => {
            if pointer_down {
                if let Some(cur) = pointer_pos {
                    if cur.distance(*start_pos) > 6.0 {
                        *active = true;
                    }
                    if *active {
                        let hovered_folder = folder_rects
                            .iter()
                            .find(|(_, r)| r.contains(cur))
                            .map(|(fid, _)| NoteDropTarget::AssignFolder(fid.clone()))
                            .or_else(|| {
                                unfile_rect
                                    .filter(|r| r.contains(cur))
                                    .map(|_| NoteDropTarget::Unfile)
                            });

                        if let Some(ft) = hovered_folder {
                            *target = Some(ft);
                        } else if !card_rects.is_empty() {
                            let mut chosen = None;
                            for (anchor_id, r) in card_rects {
                                if cur.y <= r.center().y {
                                    chosen = Some((
                                        anchor_id.clone(),
                                        DropPlace::Before,
                                        r.top() - 2.0,
                                        r.left(),
                                        r.right(),
                                    ));
                                    break;
                                }
                            }
                            let (anchor, place, line_y, left, right) =
                                chosen.unwrap_or_else(|| {
                                    let (last_id, r) = card_rects.last().unwrap();
                                    (
                                        last_id.clone(),
                                        DropPlace::After,
                                        r.bottom() + 2.0,
                                        r.left(),
                                        r.right(),
                                    )
                                });
                            *target = Some(NoteDropTarget::Reorder { anchor, place });
                            ui.painter().line_segment(
                                [Pos2::new(left, line_y), Pos2::new(right, line_y)],
                                Stroke::new(2.0_f32, palette.ring),
                            );
                        } else {
                            *target = None;
                        }

                        if let Some(drag_note) = notes.iter().find(|n| n.id() == id) {
                            paint_drag_ghost(ui.ctx(), cur, drag_note.title(), palette);
                        }
                    }
                }
                state.drag = Some(drag);
            } else if *active {
                match target.take() {
                    Some(NoteDropTarget::AssignFolder(fid)) => {
                        out_cmds.push(UiCommand::AssignNoteFolder(id.clone(), Some(fid)));
                    }
                    Some(NoteDropTarget::Unfile) => {
                        out_cmds.push(UiCommand::AssignNoteFolder(id.clone(), None));
                    }
                    Some(NoteDropTarget::Reorder { anchor, place }) => {
                        out_cmds.push(UiCommand::ReorderNoteNear {
                            id: id.clone(),
                            anchor,
                            place,
                        });
                    }
                    None => {}
                }
            }
        }
        SidebarDrag::Folder {
            id,
            start_pos,
            active,
            target,
        } => {
            if pointer_down {
                if let Some(cur) = pointer_pos {
                    if cur.distance(*start_pos) > 6.0 {
                        *active = true;
                    }
                    if *active {
                        if let Some((anchor, r)) =
                            folder_rects.iter().find(|(_, r)| r.contains(cur))
                        {
                            if anchor != id {
                                let place = if cur.x <= r.center().x {
                                    DropPlace::Before
                                } else {
                                    DropPlace::After
                                };
                                let line_x = match place {
                                    DropPlace::Before => r.left() - 2.0,
                                    DropPlace::After => r.right() + 2.0,
                                };
                                ui.painter().line_segment(
                                    [Pos2::new(line_x, r.top()), Pos2::new(line_x, r.bottom())],
                                    Stroke::new(2.0_f32, palette.ring),
                                );
                                *target = Some(FolderDropTarget {
                                    anchor: anchor.clone(),
                                    place,
                                });
                            } else {
                                *target = None;
                            }
                        } else {
                            *target = None;
                        }

                        if let Some(drag_folder) = folders
                            .iter()
                            .find(|f| f.id() == id)
                            .or_else(|| notebook.folder(id))
                        {
                            paint_drag_ghost(ui.ctx(), cur, drag_folder.name(), palette);
                        }
                    }
                }
                state.drag = Some(drag);
            } else if *active {
                if let Some(ft) = target.take() {
                    out_cmds.push(UiCommand::ReorderFolderNear {
                        id: id.clone(),
                        anchor: ft.anchor,
                        place: ft.place,
                    });
                }
            }
        }
    }
}

fn paint_drag_ghost(ctx: &egui::Context, cur: Pos2, label: &str, palette: &Palette) {
    egui::Area::new(egui::Id::new("drag-ghost-card"))
        .order(egui::Order::Tooltip)
        .fixed_pos(cur + egui::vec2(12.0, 12.0))
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(palette.popover)
                .stroke(Stroke::new(1.0_f32, palette.ring))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.label(RichText::new(label).family(semibold_family()));
                });
        });
}

fn show_delete_note_modal(
    ui: &egui::Ui,
    del_id: &NoteId,
    notes: &[&Note],
    state: &mut SidebarState,
    palette: &Palette,
    transition: ModalTransition,
    out_cmds: &mut Vec<UiCommand>,
) {
    let title = notes
        .iter()
        .find(|n| n.id() == del_id)
        .map(|n| n.title().to_string())
        .unwrap_or_else(|| "this note".to_string());

    let mut close_modal = false;
    let screen_rect = ui.ctx().screen_rect();
    let scrim_sense = if transition.interactive {
        Sense::click()
    } else {
        Sense::empty()
    };
    egui::Area::new(egui::Id::new("delete-modal-scrim"))
        .order(egui::Order::Middle)
        .interactable(transition.interactive)
        .fixed_pos(screen_rect.min)
        .show(ui.ctx(), |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen_rect.size(), scrim_sense);
            ui.painter().rect_filled(
                rect,
                0.0,
                Color32::from_black_alpha(transition.scrim_alpha(100)),
            );
            if transition.interactive && resp.clicked() {
                close_modal = true;
            }
        });

    let base_frame = egui::Frame::window(&ui.ctx().style())
        .corner_radius(CornerRadius::same(12))
        .inner_margin(16.0);
    egui::Window::new("Delete Note")
        .order(egui::Order::Foreground)
        .interactable(transition.interactive)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, transition.slide_y(8.0)])
        .frame(transition.frame(
            base_frame,
            palette.popover,
            Stroke::new(1.0_f32, palette.border),
        ))
        .show(ui.ctx(), |ui| {
            transition.apply_content_opacity(ui);
            ui.label(format!("Delete \"{title}\"? This cannot be undone."));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    close_modal = true;
                }
                if ui
                    .button(RichText::new("Delete").color(palette.destructive))
                    .clicked()
                {
                    out_cmds.push(UiCommand::ConfirmDelete(del_id.clone()));
                    close_modal = true;
                }
            });
        });
    if close_modal {
        state.confirm_delete = None;
    }
}

fn show_folder_auth_modal(
    ui: &egui::Ui,
    state: &mut SidebarState,
    palette: &Palette,
    out_cmds: &mut Vec<UiCommand>,
) {
    let Some(modal) = state.folder_auth.as_mut() else {
        return;
    };

    let (title, needs_current, needs_new, submit_label) = match &modal.action {
        FolderAuthAction::Unlock { .. } => (
            format!("Unlock \"{}\"", modal.folder_name),
            true,
            false,
            "Unlock",
        ),
        FolderAuthAction::SetPasscode(_) => (
            format!("Set Passcode for \"{}\"", modal.folder_name),
            false,
            true,
            "Set Passcode",
        ),
        FolderAuthAction::ChangePasscode(_) => (
            format!("Change Passcode for \"{}\"", modal.folder_name),
            true,
            true,
            "Update",
        ),
        FolderAuthAction::RemovePasscode(_) => (
            format!("Remove Passcode for \"{}\"", modal.folder_name),
            true,
            false,
            "Remove",
        ),
        FolderAuthAction::DeleteLocked(_) => (
            format!("Delete Locked Folder \"{}\"", modal.folder_name),
            true,
            false,
            "Unlock & Delete",
        ),
    };

    let mut close_modal = false;
    let mut submit = false;
    let screen_rect = ui.ctx().screen_rect();
    egui::Area::new(egui::Id::new("folder-auth-scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen_rect.min)
        .show(ui.ctx(), |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen_rect.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(110));
            if resp.clicked() {
                close_modal = true;
            }
        });

    egui::Window::new(title)
        .id(egui::Id::new("inki-folder-auth-modal"))
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(320.0, 0.0))
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .frame(
            egui::Frame::window(&ui.ctx().style())
                .fill(palette.popover)
                .stroke(Stroke::new(1.0_f32, palette.border))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(16.0),
        )
        .show(ui.ctx(), |ui| {
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                close_modal = true;
            }
            if needs_current {
                let label = if needs_new {
                    "Current passcode"
                } else {
                    "Passcode"
                };
                ui.label(RichText::new(label).small().color(palette.muted_foreground));
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut modal.current_buf)
                        .password(true)
                        .desired_width(f32::INFINITY),
                );
                if modal.focus_input {
                    resp.request_focus();
                    modal.focus_input = false;
                }
                if !needs_new && resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    submit = true;
                }
                ui.add_space(6.0);
            }

            if needs_new {
                ui.label(
                    RichText::new("New passcode")
                        .small()
                        .color(palette.muted_foreground),
                );
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut modal.passcode_buf)
                        .password(true)
                        .desired_width(f32::INFINITY),
                );
                if modal.focus_input && !needs_current {
                    resp.request_focus();
                    modal.focus_input = false;
                }
                ui.add_space(6.0);

                ui.label(
                    RichText::new("Confirm passcode")
                        .small()
                        .color(palette.muted_foreground),
                );
                let confirm_resp = ui.add(
                    egui::TextEdit::singleline(&mut modal.confirm_buf)
                        .password(true)
                        .desired_width(f32::INFINITY),
                );
                if confirm_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    submit = true;
                }
                ui.add_space(6.0);
            }

            if let Some(ref err) = modal.error {
                ui.label(RichText::new(err).small().color(palette.destructive));
                ui.add_space(6.0);
            }

            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    close_modal = true;
                }
                if primary_button(ui, submit_label, palette).clicked() {
                    submit = true;
                }
            });
        });

    if close_modal {
        state.folder_auth = None;
        return;
    }

    if submit {
        if let Some(modal) = state.folder_auth.as_mut() {
            if needs_new && modal.passcode_buf.trim().is_empty() {
                modal.error = Some("Passcode cannot be empty".to_string());
                return;
            }
            if needs_new && modal.passcode_buf != modal.confirm_buf {
                modal.error = Some("Passcodes do not match".to_string());
                return;
            }
            out_cmds.push(UiCommand::SubmitFolderAuth {
                action: modal.action.clone(),
                current: modal.current_buf.clone(),
                next: modal.passcode_buf.clone(),
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn show_note_context_menu(
    ui: &mut egui::Ui,
    note: &Note,
    folders: &[Folder],
    notebook: &Notebook,
    state: &mut SidebarState,
    palette: &Palette,
    out_cmds: &mut Vec<UiCommand>,
) {
    let id = note.id();
    let title = note.title();
    let current_folder = note.folder_id();

    if ui.button("Rename").clicked() {
        state.begin_rename(id.clone(), title);
        ui.close_menu();
    }
    if ui.button("Duplicate").clicked() {
        out_cmds.push(UiCommand::DuplicateNote(id.clone()));
        ui.close_menu();
    }
    ui.separator();

    ui.menu_button("Tags", |ui| {
        let active_labels = note.labels();
        for label in LabelId::ALL {
            let meta = label.meta();
            let mut checked = active_labels.contains(&label);
            let dot_color = Color32::from_rgb(meta.rgb[0], meta.rgb[1], meta.rgb[2]);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 4.0, dot_color);
                if ui.checkbox(&mut checked, meta.name).changed() {
                    out_cmds.push(UiCommand::ToggleNoteLabel(id.clone(), label));
                }
            });
        }
    });

    ui.menu_button("Folder", |ui| {
        if folders.is_empty() {
            ui.label(
                RichText::new("No folders yet")
                    .small()
                    .color(palette.muted_foreground),
            );
        } else {
            for folder in folders {
                let is_member = current_folder == Some(folder.id());
                let suffix = if notebook.is_folder_locked(folder.id()) {
                    " (Locked)"
                } else {
                    ""
                };
                let label = if is_member {
                    format!("✓ {}{}", folder.name(), suffix)
                } else {
                    format!("{}{}", folder.name(), suffix)
                };
                if ui.button(label).clicked() {
                    let next = if is_member {
                        None
                    } else {
                        Some(folder.id().clone())
                    };
                    out_cmds.push(UiCommand::AssignNoteFolder(id.clone(), next));
                    ui.close_menu();
                }
            }
            if current_folder.is_some() {
                ui.separator();
                if ui.button("Remove from Folder").clicked() {
                    out_cmds.push(UiCommand::AssignNoteFolder(id.clone(), None));
                    ui.close_menu();
                }
            }
        }
        ui.separator();
        if ui.button("+ New Folder...").clicked() {
            out_cmds.push(UiCommand::BeginCreateFolder {
                assign_note: Some(id.clone()),
            });
            ui.close_menu();
        }
    });

    ui.separator();
    ui.horizontal(|ui| {
        const MOVE_ACTIONS: [(MoveDirection, Icon, &str); 4] = [
            (MoveDirection::Top, Icon::MoveToTop, "Move to Top"),
            (MoveDirection::Up, Icon::MoveUp, "Move Up"),
            (MoveDirection::Down, Icon::MoveDown, "Move Down"),
            (MoveDirection::Bottom, Icon::MoveToBottom, "Move to Bottom"),
        ];
        for (dir, icon, tip) in MOVE_ACTIONS {
            if icon_button(ui, icon, tip, false, palette).clicked() {
                out_cmds.push(UiCommand::MoveNote(
                    id.clone(),
                    dir,
                    state.active_folder.clone(),
                ));
                ui.close_menu();
            }
        }
    });
    ui.separator();
    ui.menu_button("Export", |ui| {
        for fmt in ExportFormat::ALL {
            let spec = fmt.spec();
            if ui.button(spec.filter_name).clicked() {
                out_cmds.push(UiCommand::ExportNote(id.clone(), fmt));
                ui.close_menu();
            }
        }
    });
    ui.separator();
    if ui
        .button(RichText::new("Delete").color(palette.destructive))
        .clicked()
    {
        out_cmds.push(UiCommand::RequestDelete(id.clone()));
        ui.close_menu();
    }
}

fn paint_dashed_rect(painter: &egui::Painter, rect: Rect, radius: CornerRadius, stroke: Stroke) {
    let r = (radius.nw as f32)
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5);
    let segments = [
        (
            Pos2::new(rect.left() + r, rect.top()),
            Pos2::new(rect.right() - r, rect.top()),
        ),
        (
            Pos2::new(rect.right(), rect.top() + r),
            Pos2::new(rect.right(), rect.bottom() - r),
        ),
        (
            Pos2::new(rect.right() - r, rect.bottom()),
            Pos2::new(rect.left() + r, rect.bottom()),
        ),
        (
            Pos2::new(rect.left(), rect.bottom() - r),
            Pos2::new(rect.left(), rect.top() + r),
        ),
    ];
    let dash = 4.0_f32;
    let gap = 3.0_f32;
    for (a, b) in segments {
        let delta = b - a;
        let len = delta.length();
        if len <= 0.1 {
            continue;
        }
        let dir = delta / len;
        let mut t = 0.0;
        while t < len {
            let end = (t + dash).min(len);
            painter.line_segment([a + dir * t, a + dir * end], stroke);
            t += dash + gap;
        }
    }
}

pub(super) fn format_edited_date(updated_at_ms: u64, now_local: OffsetDateTime) -> String {
    let secs = (updated_at_ms / 1000) as i64;
    let Ok(utc_dt) = OffsetDateTime::from_unix_timestamp(secs) else {
        return String::new();
    };
    let offset = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
    let local_dt = utc_dt.to_offset(offset);
    let today = now_local.date();
    let date = local_dt.date();
    if date == today {
        return "Today".to_string();
    }
    if today.previous_day() == Some(date) {
        return "Yesterday".to_string();
    }
    let mon = match date.month() {
        time::Month::January => "Jan",
        time::Month::February => "Feb",
        time::Month::March => "Mar",
        time::Month::April => "Apr",
        time::Month::May => "May",
        time::Month::June => "Jun",
        time::Month::July => "Jul",
        time::Month::August => "Aug",
        time::Month::September => "Sep",
        time::Month::October => "Oct",
        time::Month::November => "Nov",
        time::Month::December => "Dec",
    };
    if date.year() == today.year() {
        format!("{mon} {}", date.day())
    } else {
        format!("{mon} {}, {}", date.day(), date.year())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{configure_egui, Appearance};
    use tempfile::tempdir;

    #[test]
    fn settings_card_fits_inside_sidebar_inner_bounds() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        book.add_note(Some("Test"), crate::document::RichDoc::empty(), &[]);
        let mut state = SidebarState::default();
        let palette = Palette::for_mode(crate::theme::ThemeMode::Light);

        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());

        let mut panel_rect = Rect::NOTHING;
        let mut inner_max_x = 0.0_f32;
        let mut settings_rect = Rect::NOTHING;

        for _ in 0..2 {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                let panel_resp = egui::SidePanel::left("inki-sidebar")
                    .default_width(260.0)
                    .min_width(200.0)
                    .max_width(380.0)
                    .frame(
                        egui::Frame::side_top_panel(&ctx.style())
                            .fill(palette.sidebar)
                            .inner_margin(egui::Margin::symmetric(10, 8)),
                    )
                    .show(ctx, |ui| {
                        inner_max_x = ui.max_rect().max.x;
                        let mut cmds = Vec::new();
                        show(ui, &book, &mut state, &palette, None, &mut cmds);
                        settings_rect = ui.ctx().memory(|m| {
                            m.data
                                .get_temp::<Rect>(egui::Id::new("debug-settings-card-rect"))
                                .unwrap_or(Rect::NOTHING)
                        });
                    });
                panel_rect = panel_resp.response.rect;
            });
        }

        assert!(
            settings_rect.max.x < inner_max_x,
            "settings card right edge ({}) should stay inset from sidebar inner max_x ({}), panel_rect={:?}, settings_rect={:?}",
            settings_rect.max.x,
            inner_max_x,
            panel_rect,
            settings_rect
        );
    }

    #[test]
    fn format_edited_date_formats_today_yesterday_and_dates() {
        let now = time::macros::datetime!(2026-12-05 14:00:00 UTC);
        let today_ms = (now.unix_timestamp() as u64) * 1000;
        let yesterday_ms = ((now.unix_timestamp() - 86_400) as u64) * 1000;
        let older_same_year_ms =
            (time::macros::datetime!(2026-04-12 10:00:00 UTC).unix_timestamp() as u64) * 1000;
        let prior_year_ms =
            (time::macros::datetime!(2025-04-12 10:00:00 UTC).unix_timestamp() as u64) * 1000;

        assert_eq!(format_edited_date(today_ms, now), "Today");
        assert_eq!(format_edited_date(yesterday_ms, now), "Yesterday");
        assert_eq!(format_edited_date(older_same_year_ms, now), "Apr 12");
        assert_eq!(format_edited_date(prior_year_ms, now), "Apr 12, 2025");
    }

    #[test]
    fn clicking_other_note_card_emits_select_note() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        let first_id = book.add_note(Some("First"), crate::document::RichDoc::empty(), &[]);
        let second_id = book.add_note(Some("Second"), crate::document::RichDoc::empty(), &[]);
        assert_eq!(book.selected_id(), Some(&second_id));

        let mut state = SidebarState::default();
        let palette = Palette::for_mode(crate::theme::ThemeMode::Light);
        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());

        let mut run_sidebar = |events: Vec<egui::Event>, out_cmds: &mut Vec<UiCommand>| -> Rect {
            let mut card_rect = Rect::NOTHING;
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::SidePanel::left("inki-sidebar")
                    .default_width(260.0)
                    .show(ctx, |ui| {
                        show(ui, &book, &mut state, &palette, None, out_cmds);
                    });
                card_rect = ctx.memory(|m| {
                    m.data
                        .get_temp::<Rect>(egui::Id::new("debug-first-card-rect"))
                        .unwrap_or(Rect::NOTHING)
                });
            });
            card_rect
        };

        // Warm up layout and click the exact center of the first card.
        let mut cmds = Vec::new();
        let first_card_rect = run_sidebar(vec![], &mut cmds);
        assert!(first_card_rect.is_positive());
        let first_card_center = first_card_rect.center();

        cmds.clear();
        run_sidebar(
            vec![
                egui::Event::PointerMoved(first_card_center),
                egui::Event::PointerButton {
                    pos: first_card_center,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            &mut cmds,
        );
        run_sidebar(
            vec![
                egui::Event::PointerMoved(first_card_center),
                egui::Event::PointerButton {
                    pos: first_card_center,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            &mut cmds,
        );

        assert!(
            cmds.iter()
                .any(|c| matches!(c, UiCommand::SelectNote(id) if id == &first_id)),
            "expected clicking first note card to emit SelectNote({first_id:?}), got {} cmds",
            cmds.len()
        );
    }
}
