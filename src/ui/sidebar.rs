use super::{attachments::PhotoCache, FolderAuthAction, UiCommand};
use crate::document::LinkTarget;
use crate::notebook::{
    DropPlace, ExportFormat, Folder, FolderColor, FolderId, LabelId, LockError, MoveDirection,
    Note, NoteId, Notebook, LABEL_COLOR_SWATCHES,
};
use crate::theme::{
    brand_family, clickable_cursor, context_menu, icon_button, icon_menu_button, mod_key,
    paint_icon, primary_button, semibold_family, submenu_button, FrameScale, Icon, ImpulseShake,
    ModalTransition, Palette, SurfaceStyle, SurfaceTransition,
};
use egui::{
    Align2, Color32, CornerRadius, FontFamily, Key, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use std::collections::HashMap;
use time::{OffsetDateTime, UtcOffset};

const NOTE_CARD_GAP: f32 = 4.0;
const NOTE_CARD_HEIGHT: f32 = 108.0;
const NOTE_THUMB_SIZE: f32 = 44.0;
const NOTE_THUMB_GAP: f32 = 8.0;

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

#[derive(Clone, Copy, Debug)]
struct EaseTween {
    from: f32,
    to: f32,
    elapsed: f32,
    duration: f32,
}

impl EaseTween {
    fn settled(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            elapsed: 0.0,
            duration: 0.0,
        }
    }

    fn value(&self) -> f32 {
        if self.duration <= 0.0 || self.elapsed >= self.duration {
            self.to
        } else {
            let t = (self.elapsed / self.duration).clamp(0.0, 1.0);
            egui::lerp(self.from..=self.to, egui::emath::easing::cubic_in_out(t))
        }
    }

    fn set_target(&mut self, target: f32, duration: f32) {
        if (self.to - target).abs() > f32::EPSILON {
            self.from = self.value();
            self.to = target;
            self.elapsed = 0.0;
            self.duration = duration;
        }
    }

    fn snap(&mut self, value: f32) {
        self.from = value;
        self.to = value;
        self.elapsed = self.duration;
    }

    fn advance(&mut self, dt: f32) -> bool {
        if self.duration > 0.0 && self.elapsed < self.duration {
            self.elapsed = (self.elapsed + dt).min(self.duration);
            self.elapsed < self.duration
        } else {
            false
        }
    }

    fn is_settled_at(&self, target: f32) -> bool {
        (self.to - target).abs() <= f32::EPSILON
            && (self.duration <= 0.0 || self.elapsed >= self.duration)
    }
}

#[derive(Clone)]
struct NoteDropSettle {
    id: NoteId,
    from_pos: Pos2,
    card_size: Vec2,
    elapsed: f32,
    duration: f32,
}

#[derive(Clone)]
enum SidebarDrag {
    Note {
        id: NoteId,
        start_pos: Pos2,
        grab_offset: Vec2,
        card_size: Vec2,
        active: bool,
        target: Option<NoteDropTarget>,
        lift: EaseTween,
    },
    Folder {
        id: FolderId,
        start_pos: Pos2,
        active: bool,
        target: Option<FolderDropTarget>,
    },
}

const FOLDER_AUTH_ANIM_ID: &str = "folder-auth-modal-anim";
const FOLDER_AUTH_SHAKE_ID: &str = "folder-auth-modal-shake";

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
enum FolderAuthPhase {
    #[default]
    Closed,
    Open(FolderAuthModal),
    Closing(FolderAuthModal),
}

struct NoteSlideAnim {
    offsets: HashMap<NoteId, EaseTween>,
    card_heights: HashMap<NoteId, f32>,
    gap: EaseTween,
}

impl Default for NoteSlideAnim {
    fn default() -> Self {
        Self {
            offsets: HashMap::new(),
            card_heights: HashMap::new(),
            gap: EaseTween::settled(NOTE_CARD_GAP),
        }
    }
}

impl NoteSlideAnim {
    const DRAG_CARD_GAP: f32 = 10.0;
    const ANIM_DURATION: f32 = 0.18;
    const LIFT_DURATION: f32 = 0.16;
    const DROP_SETTLE_DURATION: f32 = 0.20;
    const SETTLE_EPSILON: f32 = 0.25;

    fn compute_target_shift(
        visible_ids: &[NoteId],
        drag: Option<&SidebarDrag>,
        card_gap: f32,
    ) -> HashMap<NoteId, f32> {
        let mut targets = HashMap::new();
        let Some(SidebarDrag::Note {
            id: drag_id,
            card_size,
            active: true,
            target: Some(NoteDropTarget::Reorder { anchor, place }),
            ..
        }) = drag
        else {
            return targets;
        };

        let Some(drag_idx) = visible_ids.iter().position(|id| id == drag_id) else {
            return targets;
        };
        let Some(anchor_idx) = visible_ids.iter().position(|id| id == anchor) else {
            return targets;
        };

        let drop_slot = match place {
            DropPlace::Before => anchor_idx,
            DropPlace::After => anchor_idx + 1,
        };
        let stride = card_size.y + card_gap;

        if drop_slot > drag_idx + 1 {
            for id in &visible_ids[(drag_idx + 1)..drop_slot] {
                targets.insert(id.clone(), -stride);
            }
        } else if drop_slot < drag_idx {
            for id in &visible_ids[drop_slot..drag_idx] {
                targets.insert(id.clone(), stride);
            }
        }

        targets
    }

    fn step(
        &mut self,
        ctx: &egui::Context,
        visible_ids: &[NoteId],
        targets: &HashMap<NoteId, f32>,
        is_dragging_note: bool,
    ) {
        self.offsets.retain(|id, _| visible_ids.contains(id));
        let target_gap = if is_dragging_note {
            Self::DRAG_CARD_GAP
        } else {
            NOTE_CARD_GAP
        };

        if ctx.style().animation_time == 0.0 {
            self.offsets.clear();
            for (id, &target) in targets {
                if target.abs() > Self::SETTLE_EPSILON {
                    self.offsets.insert(id.clone(), EaseTween::settled(target));
                }
            }
            self.gap.snap(target_gap);
            return;
        }

        let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.05);
        let mut needs_repaint = false;

        self.gap.set_target(target_gap, Self::ANIM_DURATION);
        if self.gap.advance(dt) {
            needs_repaint = true;
        }

        for id in visible_ids {
            let target = targets.get(id).copied().unwrap_or(0.0);
            if target == 0.0 && !self.offsets.contains_key(id) {
                continue;
            }
            let tween = self
                .offsets
                .entry(id.clone())
                .or_insert_with(|| EaseTween::settled(0.0));
            tween.set_target(target, Self::ANIM_DURATION);
            if tween.advance(dt) {
                needs_repaint = true;
            } else if tween.is_settled_at(0.0) {
                self.offsets.remove(id);
            }
        }

        if needs_repaint {
            ctx.request_repaint();
        }
    }

    fn gap_px(&self) -> f32 {
        self.gap.value()
    }

    fn offset(&self, id: &NoteId) -> f32 {
        self.offsets.get(id).map_or(0.0, EaseTween::value)
    }

    fn reset(&mut self) {
        self.offsets.clear();
    }
}

struct TagManagerModal {
    new_name: String,
    new_rgb: [u8; 3],
    focus_new: bool,
    create_only: bool,
    assign_note: Option<NoteId>,
    editing: Option<(LabelId, String, [u8; 3])>,
}

impl Default for TagManagerModal {
    fn default() -> Self {
        Self {
            new_name: String::new(),
            new_rgb: LABEL_COLOR_SWATCHES[0],
            focus_new: true,
            create_only: false,
            assign_note: None,
            editing: None,
        }
    }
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
    drop_settle: Option<NoteDropSettle>,
    note_slide: NoteSlideAnim,
    folder_auth: FolderAuthPhase,
    tag_manager: Option<TagManagerModal>,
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

    pub(super) fn open_tag_manager(&mut self, assign_note: Option<NoteId>) {
        self.tag_manager = Some(TagManagerModal {
            assign_note,
            ..Default::default()
        });
    }

    pub(super) fn open_create_tag(&mut self, assign_note: Option<NoteId>) {
        self.tag_manager = Some(TagManagerModal {
            create_only: true,
            assign_note,
            ..Default::default()
        });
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
        self.folder_auth = FolderAuthPhase::Open(FolderAuthModal {
            action,
            folder_name,
            current_buf: String::new(),
            passcode_buf: String::new(),
            confirm_buf: String::new(),
            focus_input: true,
            error: None,
        });
    }

    pub(super) fn apply_auth_result(&mut self, ctx: &egui::Context, res: Result<(), LockError>) {
        match res {
            Ok(()) => {
                if let FolderAuthPhase::Open(modal) = std::mem::take(&mut self.folder_auth) {
                    self.folder_auth = FolderAuthPhase::Closing(modal);
                }
                ImpulseShake::clear(ctx, egui::Id::new(FOLDER_AUTH_SHAKE_ID));
            }
            Err(err) => {
                if let FolderAuthPhase::Open(modal) = &mut self.folder_auth {
                    modal.error = Some(err.to_string());
                    modal.focus_input = true;
                    ImpulseShake::trigger(ctx, egui::Id::new(FOLDER_AUTH_SHAKE_ID));
                }
            }
        }
    }

    pub(super) fn select_folder(&mut self, id: FolderId) {
        self.active_folder = Some(id);
    }

    /// Switches `active_folder` and re-locks the previous folder if it was passcode-protected.
    fn set_active_folder(
        &mut self,
        next: Option<FolderId>,
        notebook: &Notebook,
        out_cmds: &mut Vec<UiCommand>,
    ) {
        if self.active_folder == next {
            return;
        }
        if let Some(prev_id) = self.active_folder.take() {
            if notebook.folder(&prev_id).is_some_and(Folder::is_protected) {
                out_cmds.push(UiCommand::LockFolder(prev_id));
            }
        }
        self.active_folder = next;
    }

    pub(super) fn clear_active_if(&mut self, id: &FolderId) {
        if self.active_folder.as_ref() == Some(id) {
            self.active_folder = None;
        }
    }

    pub(super) fn has_modal_open(&self) -> bool {
        self.confirm_delete.is_some() || matches!(self.folder_auth, FolderAuthPhase::Open(_))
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
    photo_cache: &mut PhotoCache,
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
    if state
        .renaming_id
        .as_ref()
        .is_some_and(|id| !notebook.is_note_accessible(id))
    {
        state.renaming_id = None;
    }
    if state
        .confirm_delete
        .as_ref()
        .is_some_and(|id| !notebook.is_note_accessible(id))
    {
        state.confirm_delete = None;
        state.last_confirm_delete = None;
    }
    if matches!(
        &state.folder_edit,
        Some(FolderInlineEdit::Rename { id, .. }) if notebook.is_folder_locked(id)
    ) {
        state.folder_edit = None;
    }
    if state
        .tag_manager
        .as_ref()
        .and_then(|tm| tm.assign_note.as_ref())
        .is_some_and(|id| !notebook.is_note_accessible(id))
    {
        state.tag_manager = None;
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

    let show_all_notes_pill = state.active_folder.is_some() && !state.is_dragging_note();
    #[cfg(test)]
    ui.ctx().memory_mut(|m| {
        m.data.insert_temp(
            egui::Id::new("debug-all-notes-pill-visible"),
            show_all_notes_pill,
        );
    });
    if show_all_notes_pill {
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
                state.set_active_folder(None, notebook, out_cmds);
            }
        });
        ui.add_space(4.0);
    }

    let visible_notes: Vec<&Note> = notes
        .iter()
        .copied()
        .filter(|n| match state.active_folder.as_ref() {
            Some(fid) => n.folder_id() == Some(fid),
            None => !n
                .folder_id()
                .is_some_and(|fid| notebook.folder(fid).is_some_and(Folder::is_protected)),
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

            let visible_ids: Vec<NoteId> = visible_notes.iter().map(|n| n.id().clone()).collect();
            let is_dragging_note = state.is_dragging_note();
            let slide_targets = NoteSlideAnim::compute_target_shift(
                &visible_ids,
                state.drag.as_ref(),
                state.note_slide.gap_px(),
            );
            state
                .note_slide
                .step(ui.ctx(), &visible_ids, &slide_targets, is_dragging_note);
            let card_gap = state.note_slide.gap_px();

            let note_card_style = SurfaceStyle::note_card(palette);
            for note in &visible_notes {
                let id = note.id().clone();
                let is_selected = selected_id.as_ref() == Some(&id);
                let placeholder_card_size = match &state.drag {
                    Some(SidebarDrag::Note {
                        id: did,
                        card_size,
                        active: true,
                        ..
                    }) if did == &id => Some(*card_size),
                    _ => state
                        .drop_settle
                        .as_ref()
                        .filter(|s| s.id == id)
                        .map(|s| s.card_size),
                };

                if let Some(card_size) = placeholder_card_size {
                    let (base_rect, _) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), card_size.y),
                        Sense::hover(),
                    );
                    #[cfg(test)]
                    if card_rects.is_empty() {
                        ui.ctx().memory_mut(|m| {
                            m.data
                                .insert_temp(egui::Id::new("debug-first-card-rect"), base_rect);
                        });
                    }
                    card_rects.push((id, base_rect));
                    ui.add_space(card_gap);
                    continue;
                }

                let card_id = ui.id().with(("note-card", id.as_str()));
                let prev_hovered = ui.ctx().read_response(card_id).is_some_and(|r| r.hovered());
                let (card_fill, card_stroke) = if is_selected {
                    (note_card_style.active_fill, note_card_style.active_stroke)
                } else if prev_hovered {
                    (note_card_style.hover_fill, note_card_style.hover_stroke)
                } else {
                    (note_card_style.rest_fill, note_card_style.rest_stroke)
                };

                let mut option_btn_rect: Option<Rect> = None;
                let offset_y = state.note_slide.offset(&id);
                let first_photo = first_note_photo(note);

                let render_card_details = |ui: &mut egui::Ui, desc_width: f32| {
                    let small_font = egui::TextStyle::Small.resolve(ui.style());
                    let two_line_h = ui.fonts(|f| f.row_height(&small_font)) * 2.0;
                    let preview = note.preview(160);
                    ui.allocate_ui_with_layout(
                        Vec2::new(desc_width, two_line_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_min_size(Vec2::new(desc_width, two_line_h));
                            ui.set_max_size(Vec2::new(desc_width, two_line_h));
                            if !preview.is_empty() {
                                let mut job = egui::text::LayoutJob::simple(
                                    preview.to_string(),
                                    small_font.clone(),
                                    palette.muted_foreground,
                                    desc_width,
                                );
                                job.wrap.max_rows = 2;
                                job.wrap.overflow_character = Some('…');
                                ui.add(egui::Label::new(job));
                            }
                        },
                    );
                    if !note.labels().is_empty() {
                        ui.add_space(3.0);
                        ui.horizontal_wrapped(|ui| {
                            for l in note.labels() {
                                let Some(m) = notebook.label(l) else {
                                    continue;
                                };
                                let c = Color32::from_rgb(m.rgb[0], m.rgb[1], m.rgb[2]);
                                let (dot_rect, _) =
                                    ui.allocate_exact_size(egui::vec2(8.0, 8.0), Sense::hover());
                                ui.painter().circle_filled(dot_rect.center(), 3.5, c);
                                ui.label(
                                    RichText::new(&m.name)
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
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                let (f_rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                                paint_icon(ui.painter(), f_rect, swatch.accent, Icon::Folder);
                                ui.label(
                                    RichText::new(folder.name())
                                        .small()
                                        .color(palette.foreground),
                                );
                            });
                        }
                        ui.label(
                            RichText::new(edited_str)
                                .small()
                                .color(palette.muted_foreground),
                        );
                    });
                };

                let render_card =
                    |target_ui: &mut egui::Ui,
                     state: &mut SidebarState,
                     photo_cache: &mut PhotoCache,
                     option_btn_rect: &mut Option<Rect>,
                     cancel_rename: &mut bool,
                     commit_rename: &mut Option<(NoteId, String)>| {
                        let (card_rect, _) = target_ui.allocate_exact_size(
                            Vec2::new(target_ui.available_width(), NOTE_CARD_HEIGHT),
                            Sense::hover(),
                        );
                        target_ui.painter().rect(
                            card_rect,
                            CornerRadius::same(8),
                            card_fill,
                            card_stroke,
                            egui::StrokeKind::Inside,
                        );

                        let inner_rect = card_rect.shrink2(Vec2::new(10.0, 8.0));
                        let mut child_ui = target_ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(inner_rect)
                                .layout(egui::Layout::top_down(egui::Align::Min)),
                        );
                        child_ui.set_clip_rect(inner_rect.intersect(target_ui.clip_rect()));
                        let ui = &mut child_ui;
                        ui.set_width(inner_rect.width());
                        ui.spacing_mut().item_spacing.y = 3.0;

                        if state.renaming_id.as_ref() == Some(&id) {
                            let edit = ui.add(
                                crate::theme::text_input(&mut state.rename_buf)
                                    .desired_width(f32::INFINITY),
                            );
                            if state.focus_rename {
                                edit.request_focus();
                                state.focus_rename = false;
                            }
                            if ui.input(|i| i.key_pressed(Key::Escape)) {
                                *cancel_rename = true;
                            } else if (edit.lost_focus() || ui.input(|i| i.key_pressed(Key::Enter)))
                                && !*cancel_rename
                            {
                                *commit_rename = Some((id.clone(), state.rename_buf.clone()));
                            }
                        } else {
                            ui.horizontal(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let (btn_rect, _) = ui
                                            .allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                                        *option_btn_rect = Some(btn_rect);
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

                            if let Some(photo_target) = first_photo.as_ref() {
                                let total_w = inner_rect.width();
                                let text_w = (total_w - NOTE_THUMB_SIZE - NOTE_THUMB_GAP).max(80.0);
                                ui.with_layout(
                                    egui::Layout::left_to_right(egui::Align::Min),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = NOTE_THUMB_GAP;
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(text_w, 0.0),
                                            egui::Layout::top_down(egui::Align::Min),
                                            |ui| {
                                                ui.set_width(text_w);
                                                render_card_details(ui, text_w);
                                            },
                                        );
                                        paint_note_thumbnail(
                                            ui,
                                            &id,
                                            notebook,
                                            photo_cache,
                                            photo_target,
                                            palette,
                                        );
                                    },
                                );
                            } else {
                                render_card_details(ui, inner_rect.width());
                            }
                        }

                        card_rect
                    };

                let (base_rect, visual_rect) = if offset_y.abs() > 0.1 {
                    let h = state
                        .note_slide
                        .card_heights
                        .get(&id)
                        .copied()
                        .unwrap_or(64.0);
                    let (base_rect, _) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
                    let shifted_rect = base_rect.translate(Vec2::new(0.0, offset_y));
                    let mut shifted_ui =
                        ui.new_child(egui::UiBuilder::new().max_rect(shifted_rect));
                    let painted_rect = render_card(
                        &mut shifted_ui,
                        state,
                        photo_cache,
                        &mut option_btn_rect,
                        &mut cancel_rename,
                        &mut commit_rename,
                    );
                    (base_rect, painted_rect)
                } else {
                    let rect = render_card(
                        ui,
                        state,
                        photo_cache,
                        &mut option_btn_rect,
                        &mut cancel_rename,
                        &mut commit_rename,
                    );
                    state
                        .note_slide
                        .card_heights
                        .insert(id.clone(), rect.height());
                    (rect, rect)
                };

                #[cfg(test)]
                if card_rects.is_empty() {
                    ui.ctx().memory_mut(|m| {
                        m.data
                            .insert_temp(egui::Id::new("debug-first-card-rect"), base_rect);
                    });
                }
                card_rects.push((id.clone(), base_rect));

                let interact =
                    clickable_cursor(ui.interact(visual_rect, card_id, Sense::click_and_drag()));

                if interact.clicked() && !state.is_dragging() {
                    out_cmds.push(UiCommand::SelectNote(id.clone()));
                }
                if interact.double_clicked() {
                    state.begin_rename(id.clone(), note.title());
                }
                if interact.drag_started() && state.renaming_id.as_ref() != Some(&id) {
                    if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                        state.drop_settle = None;
                        state.drag = Some(SidebarDrag::Note {
                            id: id.clone(),
                            start_pos: pos,
                            grab_offset: pos - visual_rect.min,
                            card_size: visual_rect.size(),
                            active: false,
                            target: None,
                            lift: EaseTween::settled(0.0),
                        });
                    }
                }

                context_menu(&interact, |ui| {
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

                ui.add_space(card_gap);
            }

            let rem_rect = ui.available_rect_before_wrap();
            #[cfg(test)]
            ui.ctx().memory_mut(|m| {
                let heights: Vec<f32> = card_rects.iter().map(|(_, r)| r.height()).collect();
                m.data
                    .insert_temp(egui::Id::new("debug-all-card-heights"), heights);
            });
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

    if !matches!(state.folder_auth, FolderAuthPhase::Closed) {
        let is_open = matches!(state.folder_auth, FolderAuthPhase::Open(_));
        if let Some(transition) =
            ModalTransition::begin(ui.ctx(), egui::Id::new(FOLDER_AUTH_ANIM_ID), is_open)
        {
            show_folder_auth_modal(ui, state, palette, transition, out_cmds);
        } else {
            ImpulseShake::clear(ui.ctx(), egui::Id::new(FOLDER_AUTH_SHAKE_ID));
            state.folder_auth = FolderAuthPhase::Closed;
        }
    }

    if state.tag_manager.is_some() {
        show_tag_manager_modal(ui, notebook, state, palette, out_cmds);
    }
}

fn show_empty_area_context_menu(ui: &egui::Ui, rem_rect: Rect, out_cmds: &mut Vec<UiCommand>) {
    if rem_rect.height() <= 0.0 || rem_rect.width() <= 0.0 {
        return;
    }
    let empty_interact = ui.interact(rem_rect, ui.id().with("sidebar-empty-area"), Sense::click());
    context_menu(&empty_interact, |ui| {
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
                        #[cfg(test)]
                        if folder_rects.is_empty() {
                            ui.ctx().memory_mut(|m| {
                                m.data
                                    .insert_temp(egui::Id::new("debug-first-folder-rect"), rect);
                            });
                        }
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
                                            select_note: None,
                                        },
                                    ));
                                } else if is_active {
                                    state.set_active_folder(None, notebook, out_cmds);
                                } else {
                                    state.set_active_folder(Some(fid.clone()), notebook, out_cmds);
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

                        context_menu(&resp, |ui| {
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
                select_note: None,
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

    submenu_button(ui, "Color", |ui| {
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
        handle_note_drop_settle(ui, notes, card_rects, state, palette);
        return;
    };
    let pointer_down = ui.input(|i| i.pointer.primary_down());
    let pointer_pos = ui.input(|i| i.pointer.interact_pos());

    match &mut drag {
        SidebarDrag::Note {
            id,
            start_pos,
            grab_offset,
            card_size,
            active,
            target,
            lift,
        } => {
            if pointer_down {
                if let Some(cur) = pointer_pos {
                    if cur.distance(*start_pos) > 6.0 {
                        *active = true;
                    }
                    if *active {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                        if ui.ctx().style().animation_time == 0.0 {
                            lift.snap(1.0);
                        } else {
                            let dt = ui.ctx().input(|i| i.stable_dt).clamp(0.0, 0.05);
                            lift.set_target(1.0, NoteSlideAnim::LIFT_DURATION);
                            if lift.advance(dt) {
                                ui.ctx().request_repaint();
                            }
                        }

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
                                    chosen = Some((anchor_id.clone(), DropPlace::Before));
                                    break;
                                }
                            }
                            let (anchor, place) = chosen.unwrap_or_else(|| {
                                let (last_id, _) = card_rects.last().unwrap();
                                (last_id.clone(), DropPlace::After)
                            });
                            *target = Some(NoteDropTarget::Reorder { anchor, place });
                        } else {
                            *target = None;
                        }

                        if let Some(drag_note) = notes.iter().find(|n| n.id() == id) {
                            paint_note_drag_ghost(
                                ui.ctx(),
                                cur - *grab_offset,
                                *card_size,
                                drag_note,
                                palette,
                                lift.value(),
                            );
                        }
                    }
                }
                state.drag = Some(drag);
            } else if *active {
                let release_pos = pointer_pos.unwrap_or(*start_pos) - *grab_offset;
                let mut should_settle = false;
                match target.take() {
                    Some(NoteDropTarget::AssignFolder(fid)) => {
                        out_cmds.push(UiCommand::AssignNoteFolder(id.clone(), Some(fid)));
                    }
                    Some(NoteDropTarget::Unfile) => {
                        out_cmds.push(UiCommand::AssignNoteFolder(id.clone(), None));
                    }
                    Some(NoteDropTarget::Reorder { anchor, place }) => {
                        state.note_slide.reset();
                        out_cmds.push(UiCommand::ReorderNoteNear {
                            id: id.clone(),
                            anchor,
                            place,
                        });
                        should_settle = true;
                    }
                    None => {
                        should_settle = true;
                    }
                }
                if should_settle && ui.ctx().style().animation_time > 0.0 {
                    state.drop_settle = Some(NoteDropSettle {
                        id: id.clone(),
                        from_pos: release_pos,
                        card_size: *card_size,
                        elapsed: 0.0,
                        duration: NoteSlideAnim::DROP_SETTLE_DURATION,
                    });
                    if let Some(drag_note) = notes.iter().find(|n| n.id() == id) {
                        paint_note_drag_ghost(
                            ui.ctx(),
                            release_pos,
                            *card_size,
                            drag_note,
                            palette,
                            lift.value(),
                        );
                    }
                    ui.ctx().request_repaint();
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

fn first_note_photo(note: &Note) -> Option<LinkTarget> {
    note.body()
        .links()
        .iter()
        .find(|link| link.target.is_local_image())
        .map(|link| link.target.clone())
}

fn square_cover_uv(pixel_size: [usize; 2]) -> Rect {
    super::attachments::cover_uv(pixel_size, Vec2::splat(NOTE_THUMB_SIZE))
}

fn paint_note_thumbnail(
    ui: &mut egui::Ui,
    note_id: &NoteId,
    notebook: &Notebook,
    photo_cache: &mut PhotoCache,
    target: &LinkTarget,
    palette: &Palette,
) {
    let (thumb_rect, _) = ui.allocate_exact_size(Vec2::splat(NOTE_THUMB_SIZE), Sense::hover());
    let rounding = CornerRadius::same(6);
    match photo_cache.resolve_note_photo(ui.ctx(), note_id, notebook, target) {
        Ok(tex) => {
            egui::Image::from_texture((tex.texture_id, Vec2::splat(NOTE_THUMB_SIZE)))
                .uv(square_cover_uv(tex.pixel_size))
                .corner_radius(rounding)
                .paint_at(ui, thumb_rect);
            ui.painter().rect_stroke(
                thumb_rect,
                rounding,
                Stroke::new(1.0_f32, palette.border),
                egui::StrokeKind::Inside,
            );
        }
        Err(_) => {
            ui.painter().rect(
                thumb_rect,
                rounding,
                palette.muted,
                Stroke::new(1.0_f32, palette.border),
                egui::StrokeKind::Inside,
            );
        }
    }
}

fn handle_note_drop_settle(
    ui: &egui::Ui,
    notes: &[&Note],
    card_rects: &[(NoteId, Rect)],
    state: &mut SidebarState,
    palette: &Palette,
) {
    let Some(mut settle) = state.drop_settle.take() else {
        return;
    };
    if ui.ctx().style().animation_time == 0.0 || settle.duration <= 0.0 {
        return;
    }
    let dt = ui.ctx().input(|i| i.stable_dt).clamp(0.0, 0.05);
    settle.elapsed = (settle.elapsed + dt).min(settle.duration);
    if settle.elapsed >= settle.duration {
        return;
    }
    let Some((_, dest_rect)) = card_rects.iter().find(|(cid, _)| cid == &settle.id) else {
        return;
    };
    let Some(note) = notes.iter().find(|n| n.id() == &settle.id) else {
        return;
    };

    let progress = (settle.elapsed / settle.duration).clamp(0.0, 1.0);
    let eased = egui::emath::easing::cubic_in_out(progress);
    let pos = settle.from_pos.lerp(dest_rect.min, eased);
    paint_note_drag_ghost(ui.ctx(), pos, settle.card_size, note, palette, 1.0 - eased);
    ui.ctx().request_repaint();
    state.drop_settle = Some(settle);
}

fn paint_note_drag_ghost(
    ctx: &egui::Context,
    top_left: Pos2,
    card_size: Vec2,
    note: &Note,
    palette: &Palette,
    lift_t: f32,
) {
    let lift_t = lift_t.clamp(0.0, 1.0);
    let width = card_size.x.max(120.0);
    let lifted_pos = top_left - Vec2::new(0.0, 2.0 * lift_t);
    let fill = palette
        .card
        .lerp_to_gamma(palette.popover.gamma_multiply(0.92), lift_t);
    let stroke_color = palette.border.lerp_to_gamma(palette.ring, lift_t);
    let stroke_width = egui::lerp(1.0_f32..=1.25_f32, lift_t);
    let content_opacity = egui::lerp(1.0_f32..=0.92_f32, lift_t);

    egui::Area::new(egui::Id::new("drag-ghost-note-card"))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fixed_pos(lifted_pos)
        .show(ctx, |ui| {
            ui.set_width(width);
            egui::Frame::NONE
                .fill(fill)
                .stroke(Stroke::new(stroke_width, stroke_color))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width((width - 20.0).max(80.0));
                    ui.multiply_opacity(content_opacity);
                    ui.add(
                        egui::Label::new(RichText::new(note.title()).family(semibold_family()))
                            .truncate(),
                    );
                    let preview = note.preview(64);
                    if !preview.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(preview)
                                    .small()
                                    .family(FontFamily::Proportional)
                                    .color(palette.muted_foreground),
                            )
                            .truncate(),
                        );
                    }
                });
        });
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
        .title_bar(false)
        .order(egui::Order::Foreground)
        .interactable(transition.interactive)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, [0.0, transition.slide_y(8.0)])
        .frame(transition.frame(
            base_frame,
            palette.popover,
            Stroke::new(1.0_f32, palette.border),
        ))
        .show(ui.ctx(), |ui| {
            transition.apply_content_opacity(ui);
            ui.set_max_width(320.0);
            ModalTransition::show_header(ui, "Delete Note");
            ui.label(format!("Delete \"{title}\"? This cannot be undone."));
            ui.add_space(10.0);
            let row_w = ui.min_rect().width();
            let row_h = ui.spacing().interact_size.y;
            ui.allocate_ui_with_layout(
                Vec2::new(row_w, row_h),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    if ui
                        .button(RichText::new("Delete").color(palette.destructive))
                        .clicked()
                    {
                        out_cmds.push(UiCommand::ConfirmDelete(del_id.clone()));
                        close_modal = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close_modal = true;
                    }
                },
            );
        });
    if close_modal {
        state.confirm_delete = None;
    }
}

fn paint_square_checkbox(painter: &egui::Painter, rect: Rect, checked: bool, palette: &Palette) {
    let fill = if checked {
        palette.accent
    } else {
        palette.popover
    };
    let border = if checked {
        palette.foreground
    } else {
        palette.border
    };
    painter.rect(
        rect,
        CornerRadius::ZERO,
        fill,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    if checked {
        let c = rect.center();
        let pts = vec![
            Pos2::new(c.x - 3.5, c.y + 0.2),
            Pos2::new(c.x - 1.0, c.y + 2.8),
            Pos2::new(c.x + 3.8, c.y - 2.6),
        ];
        painter.add(egui::epaint::PathShape::line(
            pts,
            Stroke::new(1.5_f32, palette.foreground),
        ));
    }
}

fn tag_toggle_option(
    ui: &mut egui::Ui,
    width: f32,
    checked: Option<bool>,
    rgb: [u8; 3],
    name: &str,
    palette: &Palette,
) -> egui::Response {
    let sense = if checked.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width.max(40.0), 24.0), sense);
    if ui.is_rect_visible(rect) {
        if checked.is_some() && resp.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, palette.accent);
        }
        let mut x = rect.min.x + 4.0;
        let cy = rect.center().y;
        if let Some(is_checked) = checked {
            let cb_rect = Rect::from_center_size(Pos2::new(x + 7.0, cy), Vec2::splat(14.0));
            paint_square_checkbox(ui.painter(), cb_rect, is_checked, palette);
            x += 22.0;
        }
        let dot_color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        ui.painter()
            .circle_filled(Pos2::new(x + 4.0, cy), 4.0, dot_color);
        x += 16.0;
        let font_id = egui::TextStyle::Body.resolve(ui.style());
        ui.painter().text(
            Pos2::new(x, cy),
            Align2::LEFT_CENTER,
            name,
            font_id,
            palette.foreground,
        );
    }
    if checked.is_some() {
        clickable_cursor(resp)
    } else {
        resp
    }
}

fn paint_tag_color_swatches(ui: &mut egui::Ui, selected: &mut [u8; 3], palette: &Palette) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        for &rgb in &LABEL_COLOR_SWATCHES {
            let is_selected = *selected == rgb;
            let color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::click());
            let resp = clickable_cursor(resp);
            if is_selected {
                ui.painter().circle_stroke(
                    rect.center(),
                    8.5,
                    Stroke::new(1.5_f32, palette.foreground),
                );
            }
            ui.painter().circle_filled(rect.center(), 6.0, color);
            if resp.clicked() {
                *selected = rgb;
            }
        }
    });
}

fn show_tag_manager_modal(
    ui: &egui::Ui,
    notebook: &Notebook,
    state: &mut SidebarState,
    palette: &Palette,
    out_cmds: &mut Vec<UiCommand>,
) {
    let mut close_modal = ui
        .ctx()
        .input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));

    let screen_rect = ui.ctx().screen_rect();
    egui::Area::new(egui::Id::new("tag-manager-scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen_rect.min)
        .show(ui.ctx(), |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen_rect.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(100));
            if resp.clicked() {
                close_modal = true;
            }
        });

    let Some(modal) = state.tag_manager.as_mut() else {
        return;
    };

    let (base_modal_frame, _inner_scale) = FrameScale::MODAL.container(10);
    let frame = base_modal_frame
        .fill(palette.popover)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .shadow(ui.ctx().style().visuals.popup_shadow);

    let window_title = if modal.create_only {
        "New Tag"
    } else {
        "Manage Tags"
    };
    let modal_w = if modal.create_only { 272.0 } else { 312.0 };
    egui::Window::new(window_title)
        .title_bar(false)
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .frame(frame)
        .show(ui.ctx(), |ui| {
            ui.set_width(modal_w);

            ui.horizontal(|ui| {
                ui.label(RichText::new(window_title).strong());
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 24.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        if icon_button(ui, Icon::Close, "Close", false, palette).clicked() {
                            close_modal = true;
                        }
                    },
                );
            });
            ui.add_space(6.0);

            let mut submit_create = false;
            ui.horizontal(|ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut modal.new_name)
                        .desired_width(if modal.create_only {
                            modal_w
                        } else {
                            modal_w - 64.0
                        })
                        .hint_text("New tag name..."),
                );
                if modal.focus_new {
                    edit.request_focus();
                    modal.focus_new = false;
                }
                if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    submit_create = true;
                }
                if !modal.create_only {
                    let can_add = !modal.new_name.trim().is_empty();
                    ui.add_enabled_ui(can_add, |ui| {
                        if primary_button(ui, "Add", palette).clicked() {
                            submit_create = true;
                        }
                    });
                }
            });
            ui.add_space(8.0);
            paint_tag_color_swatches(ui, &mut modal.new_rgb, palette);

            if modal.create_only {
                ui.add_space(10.0);
                let can_create = !modal.new_name.trim().is_empty();
                ui.allocate_ui_with_layout(
                    Vec2::new(modal_w, 28.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.add_enabled_ui(can_create, |ui| {
                            if primary_button(ui, "Create", palette).clicked() {
                                submit_create = true;
                            }
                        });
                        if ui.button("Cancel").clicked() {
                            close_modal = true;
                        }
                    },
                );
            }

            if submit_create && !modal.new_name.trim().is_empty() {
                out_cmds.push(UiCommand::CreateLabel {
                    name: modal.new_name.trim().to_string(),
                    rgb: modal.new_rgb,
                    assign_note: modal.assign_note.clone(),
                });
                modal.new_name.clear();
                if modal.create_only {
                    close_modal = true;
                }
            }

            if modal.create_only {
                return;
            }

            ui.add_space(10.0);

            let target_note_labels: Option<&[LabelId]> =
                modal.assign_note.as_ref().and_then(|nid| {
                    notebook
                        .notes()
                        .iter()
                        .find(|n| n.id() == nid)
                        .map(|n| n.labels())
                });

            egui::Frame::NONE
                .fill(palette.background)
                .stroke(Stroke::new(1.0_f32, palette.border))
                .corner_radius(CornerRadius::ZERO)
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    ui.set_width(modal_w - 14.0);
                    egui::ScrollArea::vertical()
                        .max_height(210.0)
                        .show(ui, |ui| {
                            if notebook.labels().is_empty() {
                                ui.label(
                                    RichText::new("No tags yet.")
                                        .small()
                                        .color(palette.muted_foreground),
                                );
                                return;
                            }
                            for label in notebook.labels() {
                                let is_editing = modal
                                    .editing
                                    .as_ref()
                                    .is_some_and(|(eid, _, _)| eid == &label.id);
                                if is_editing {
                                    if let Some((eid, edit_name, edit_rgb)) = modal.editing.as_mut()
                                    {
                                        let mut save_edit = false;
                                        let mut cancel_edit = false;
                                        ui.vertical(|ui| {
                                            ui.horizontal(|ui| {
                                                let resp = ui.add(
                                                    egui::TextEdit::singleline(edit_name)
                                                        .desired_width(156.0),
                                                );
                                                if resp.lost_focus()
                                                    && ui.input(|i| i.key_pressed(Key::Enter))
                                                {
                                                    save_edit = true;
                                                }
                                                let can_save = !edit_name.trim().is_empty();
                                                ui.add_enabled_ui(can_save, |ui| {
                                                    if ui.button("Save").clicked() {
                                                        save_edit = true;
                                                    }
                                                });
                                                if ui.button("Cancel").clicked() {
                                                    cancel_edit = true;
                                                }
                                            });
                                            ui.add_space(4.0);
                                            paint_tag_color_swatches(ui, edit_rgb, palette);
                                        });
                                        if save_edit && !edit_name.trim().is_empty() {
                                            out_cmds.push(UiCommand::UpdateLabel {
                                                id: eid.clone(),
                                                name: edit_name.trim().to_string(),
                                                rgb: *edit_rgb,
                                            });
                                            modal.editing = None;
                                        } else if cancel_edit {
                                            modal.editing = None;
                                        }
                                    }
                                } else {
                                    ui.horizontal(|ui| {
                                        let checked = target_note_labels
                                            .map(|active| active.contains(&label.id));
                                        let option_w = (ui.available_width() - 80.0).max(80.0);
                                        if tag_toggle_option(
                                            ui,
                                            option_w,
                                            checked,
                                            label.rgb,
                                            &label.name,
                                            palette,
                                        )
                                        .clicked()
                                        {
                                            if let Some(note_id) = modal.assign_note.as_ref() {
                                                out_cmds.push(UiCommand::ToggleNoteLabel(
                                                    note_id.clone(),
                                                    label.id.clone(),
                                                ));
                                            }
                                        }
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(ui.available_width(), 24.0),
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if icon_button(
                                                    ui,
                                                    Icon::Trash,
                                                    "Delete tag",
                                                    false,
                                                    palette,
                                                )
                                                .clicked()
                                                {
                                                    out_cmds.push(UiCommand::DeleteLabel(
                                                        label.id.clone(),
                                                    ));
                                                }
                                                if ui.button("Edit").clicked() {
                                                    modal.editing = Some((
                                                        label.id.clone(),
                                                        label.name.clone(),
                                                        label.rgb,
                                                    ));
                                                }
                                            },
                                        );
                                    });
                                }
                                ui.add_space(2.0);
                            }
                        });
                });

            ui.add_space(8.0);
            ui.allocate_ui_with_layout(
                Vec2::new(modal_w, 28.0),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    if ui.button("Done").clicked() {
                        close_modal = true;
                    }
                },
            );
        });

    if close_modal {
        state.tag_manager = None;
    }
}

fn show_folder_auth_modal(
    ui: &egui::Ui,
    state: &mut SidebarState,
    palette: &Palette,
    transition: ModalTransition,
    out_cmds: &mut Vec<UiCommand>,
) {
    let modal = match &mut state.folder_auth {
        FolderAuthPhase::Open(m) | FolderAuthPhase::Closing(m) => m,
        FolderAuthPhase::Closed => return,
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

    let shake = ImpulseShake::begin(ui.ctx(), egui::Id::new(FOLDER_AUTH_SHAKE_ID));
    let mut close_modal = false;
    let mut submit = false;
    let screen_rect = ui.ctx().screen_rect();
    let scrim_sense = if transition.interactive {
        Sense::click()
    } else {
        Sense::empty()
    };
    egui::Area::new(egui::Id::new("folder-auth-scrim"))
        .order(egui::Order::Middle)
        .interactable(transition.interactive)
        .fixed_pos(screen_rect.min)
        .show(ui.ctx(), |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen_rect.size(), scrim_sense);
            ui.painter().rect_filled(
                rect,
                0.0,
                Color32::from_black_alpha(transition.scrim_alpha(110)),
            );
            if transition.interactive && resp.clicked() {
                close_modal = true;
            }
        });

    let base_frame = egui::Frame::window(&ui.ctx().style())
        .corner_radius(CornerRadius::same(12))
        .inner_margin(16.0);
    egui::Window::new(&title)
        .id(egui::Id::new("inki-folder-auth-modal"))
        .title_bar(false)
        .order(egui::Order::Foreground)
        .interactable(transition.interactive)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(320.0, 0.0))
        .anchor(
            Align2::CENTER_CENTER,
            [shake.offset_x, transition.slide_y(8.0)],
        )
        .frame(transition.frame(
            base_frame,
            palette.popover,
            Stroke::new(1.0_f32, palette.border),
        ))
        .show(ui.ctx(), |ui| {
            transition.apply_content_opacity(ui);
            ModalTransition::show_header(ui, &title);
            if transition.interactive && ui.input(|i| i.key_pressed(Key::Escape)) {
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
                    crate::theme::text_input(&mut modal.current_buf)
                        .password(true)
                        .desired_width(f32::INFINITY),
                );
                if transition.interactive && modal.focus_input {
                    resp.request_focus();
                    modal.focus_input = false;
                }
                if transition.interactive
                    && !needs_new
                    && resp.lost_focus()
                    && ui.input(|i| i.key_pressed(Key::Enter))
                {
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
                    crate::theme::text_input(&mut modal.passcode_buf)
                        .password(true)
                        .desired_width(f32::INFINITY),
                );
                if transition.interactive && modal.focus_input && !needs_current {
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
                    crate::theme::text_input(&mut modal.confirm_buf)
                        .password(true)
                        .desired_width(f32::INFINITY),
                );
                if transition.interactive
                    && confirm_resp.lost_focus()
                    && ui.input(|i| i.key_pressed(Key::Enter))
                {
                    submit = true;
                }
                ui.add_space(6.0);
            }

            if let Some(ref err) = modal.error {
                ui.label(RichText::new(err).small().color(palette.destructive));
                ui.add_space(6.0);
            }

            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() && transition.interactive {
                    close_modal = true;
                }
                if primary_button(ui, submit_label, palette).clicked() && transition.interactive {
                    submit = true;
                }
            });
        });

    if close_modal {
        if let FolderAuthPhase::Open(modal) = std::mem::take(&mut state.folder_auth) {
            state.folder_auth = FolderAuthPhase::Closing(modal);
        }
        ImpulseShake::clear(ui.ctx(), egui::Id::new(FOLDER_AUTH_SHAKE_ID));
        return;
    }

    if submit && transition.interactive {
        if let FolderAuthPhase::Open(modal) = &mut state.folder_auth {
            if needs_new && modal.passcode_buf.trim().is_empty() {
                modal.error = Some("Passcode cannot be empty".to_string());
                modal.focus_input = true;
                ImpulseShake::trigger(ui.ctx(), egui::Id::new(FOLDER_AUTH_SHAKE_ID));
                return;
            }
            if needs_new && modal.passcode_buf != modal.confirm_buf {
                modal.error = Some("Passcodes do not match".to_string());
                modal.focus_input = true;
                ImpulseShake::trigger(ui.ctx(), egui::Id::new(FOLDER_AUTH_SHAKE_ID));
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

    submenu_button(ui, "Tags", |ui| {
        let active_labels = note.labels();
        if notebook.labels().is_empty() {
            ui.label(
                RichText::new("No tags yet")
                    .small()
                    .color(palette.muted_foreground),
            );
        } else {
            for label in notebook.labels() {
                let checked = active_labels.contains(&label.id);
                let row_w = ui.available_width().clamp(160.0, 200.0);
                if tag_toggle_option(ui, row_w, Some(checked), label.rgb, &label.name, palette)
                    .clicked()
                {
                    out_cmds.push(UiCommand::ToggleNoteLabel(id.clone(), label.id.clone()));
                }
            }
        }
        ui.separator();
        if ui.button("+ New Tag...").clicked() {
            state.open_create_tag(Some(id.clone()));
            ui.close_menu();
        }
        if ui.button("Manage Tags...").clicked() {
            state.open_tag_manager(Some(id.clone()));
            ui.close_menu();
        }
    });

    submenu_button(ui, "Folder", |ui| {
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
    submenu_button(ui, "Export", |ui| {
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
                        let mut photo_cache = PhotoCache::new_inline();
                        show(
                            ui,
                            &book,
                            &mut state,
                            &mut photo_cache,
                            &palette,
                            None,
                            &mut cmds,
                        );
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
                        let mut photo_cache = PhotoCache::new_inline();
                        show(
                            ui,
                            &book,
                            &mut state,
                            &mut photo_cache,
                            &palette,
                            None,
                            out_cmds,
                        );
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

    #[test]
    fn note_slide_targets_shift_neighbors_when_dragging_down_and_up() {
        let a = NoteId::parse("a").unwrap();
        let b = NoteId::parse("b").unwrap();
        let c = NoteId::parse("c").unwrap();
        let d = NoteId::parse("d").unwrap();
        let visible = vec![a.clone(), b.clone(), c.clone(), d.clone()];

        let drag_down = SidebarDrag::Note {
            id: a.clone(),
            start_pos: Pos2::ZERO,
            grab_offset: Vec2::ZERO,
            card_size: Vec2::new(200.0, 60.0),
            active: true,
            target: Some(NoteDropTarget::Reorder {
                anchor: c.clone(),
                place: DropPlace::After,
            }),
            lift: EaseTween::settled(1.0),
        };
        let down_targets =
            NoteSlideAnim::compute_target_shift(&visible, Some(&drag_down), NOTE_CARD_GAP);
        assert_eq!(down_targets.get(&a).copied().unwrap_or(0.0), 0.0);
        assert_eq!(down_targets.get(&b).copied().unwrap_or(0.0), -64.0);
        assert_eq!(down_targets.get(&c).copied().unwrap_or(0.0), -64.0);
        assert_eq!(down_targets.get(&d).copied().unwrap_or(0.0), 0.0);

        let drag_up = SidebarDrag::Note {
            id: d.clone(),
            start_pos: Pos2::ZERO,
            grab_offset: Vec2::ZERO,
            card_size: Vec2::new(200.0, 60.0),
            active: true,
            target: Some(NoteDropTarget::Reorder {
                anchor: b.clone(),
                place: DropPlace::Before,
            }),
            lift: EaseTween::settled(1.0),
        };
        let up_targets =
            NoteSlideAnim::compute_target_shift(&visible, Some(&drag_up), NOTE_CARD_GAP);
        assert_eq!(up_targets.get(&a).copied().unwrap_or(0.0), 0.0);
        assert_eq!(up_targets.get(&b).copied().unwrap_or(0.0), 64.0);
        assert_eq!(up_targets.get(&c).copied().unwrap_or(0.0), 64.0);
        assert_eq!(up_targets.get(&d).copied().unwrap_or(0.0), 0.0);

        let drag_folder = SidebarDrag::Note {
            id: a.clone(),
            start_pos: Pos2::ZERO,
            grab_offset: Vec2::ZERO,
            card_size: Vec2::new(200.0, 60.0),
            active: true,
            target: Some(NoteDropTarget::AssignFolder(FolderId::new_v4())),
            lift: EaseTween::settled(1.0),
        };
        assert!(
            NoteSlideAnim::compute_target_shift(&visible, Some(&drag_folder), NOTE_CARD_GAP)
                .is_empty()
        );

        let drag_unfile = SidebarDrag::Note {
            id: a,
            start_pos: Pos2::ZERO,
            grab_offset: Vec2::ZERO,
            card_size: Vec2::new(200.0, 60.0),
            active: true,
            target: Some(NoteDropTarget::Unfile),
            lift: EaseTween::settled(1.0),
        };
        assert!(
            NoteSlideAnim::compute_target_shift(&visible, Some(&drag_unfile), NOTE_CARD_GAP)
                .is_empty()
        );
    }

    #[test]
    fn note_slide_anim_converges_and_resets_on_drop() {
        let a = NoteId::parse("a").unwrap();
        let b = NoteId::parse("b").unwrap();
        let visible = vec![a.clone(), b.clone()];
        let mut targets = HashMap::new();
        targets.insert(b.clone(), -64.0);

        let ctx = egui::Context::default();
        let mut anim = NoteSlideAnim::default();

        let mut prev = 0.0_f32;
        for frame in 1..=40 {
            let raw = egui::RawInput {
                time: Some(frame as f64 * (1.0 / 60.0)),
                predicted_dt: 1.0 / 60.0,
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                anim.step(ctx, &visible, &targets, true);
            });
            let cur = anim.offset(&b);
            assert!(cur <= prev, "offset should move monotonically toward -64.0");
            assert!(cur >= -64.0, "offset should not overshoot -64.0");
            prev = cur;
        }
        assert_eq!(anim.offset(&b), -64.0);
        assert_eq!(anim.offset(&a), 0.0);

        anim.reset();
        assert_eq!(anim.offset(&b), 0.0);
    }

    #[test]
    fn note_slide_gap_expands_on_drag_and_collapses_on_release() {
        let a = NoteId::parse("a").unwrap();
        let b = NoteId::parse("b").unwrap();
        let visible = vec![a, b];
        let targets = HashMap::new();

        let ctx = egui::Context::default();
        let mut anim = NoteSlideAnim::default();
        assert_eq!(anim.gap_px(), NOTE_CARD_GAP);

        let mut prev_gap = anim.gap_px();
        for frame in 1..=40 {
            let raw = egui::RawInput {
                time: Some(frame as f64 * (1.0 / 60.0)),
                predicted_dt: 1.0 / 60.0,
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                anim.step(ctx, &visible, &targets, true);
            });
            let cur_gap = anim.gap_px();
            assert!(
                cur_gap >= prev_gap,
                "gap should expand monotonically while dragging"
            );
            assert!(
                cur_gap <= NoteSlideAnim::DRAG_CARD_GAP,
                "gap should not overshoot DRAG_CARD_GAP"
            );
            prev_gap = cur_gap;
        }
        assert_eq!(anim.gap_px(), NoteSlideAnim::DRAG_CARD_GAP);

        anim.reset();
        assert_eq!(anim.gap_px(), NoteSlideAnim::DRAG_CARD_GAP);

        for frame in 41..=80 {
            let raw = egui::RawInput {
                time: Some(frame as f64 * (1.0 / 60.0)),
                predicted_dt: 1.0 / 60.0,
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                anim.step(ctx, &visible, &targets, false);
            });
            let cur_gap = anim.gap_px();
            assert!(
                cur_gap <= prev_gap,
                "gap should collapse monotonically after release"
            );
            assert!(
                cur_gap >= NOTE_CARD_GAP,
                "gap should not undershoot NOTE_CARD_GAP"
            );
            prev_gap = cur_gap;
        }
        assert_eq!(anim.gap_px(), NOTE_CARD_GAP);
    }

    #[test]
    fn all_notes_pill_hidden_while_dragging_note() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        let folder_id = book.create_folder("Work").unwrap();
        let note_id = book.add_note(Some("Note A"), crate::document::RichDoc::empty(), &[]);
        book.assign_note_folder(&note_id, Some(&folder_id));

        let mut state = SidebarState::default();
        let palette = Palette::for_mode(crate::theme::ThemeMode::Light);
        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());

        let run_and_check_pill = |state: &mut SidebarState| -> bool {
            let mut visible = false;
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::SidePanel::left("inki-sidebar")
                    .default_width(260.0)
                    .show(ctx, |ui| {
                        let mut cmds = Vec::new();
                        let mut photo_cache = PhotoCache::new_inline();
                        show(
                            ui,
                            &book,
                            state,
                            &mut photo_cache,
                            &palette,
                            None,
                            &mut cmds,
                        );
                    });
                visible = ctx.memory(|m| {
                    m.data
                        .get_temp::<bool>(egui::Id::new("debug-all-notes-pill-visible"))
                        .unwrap_or(false)
                });
            });
            visible
        };

        // Not dragging in All Notes view -> hidden.
        assert!(!run_and_check_pill(&mut state));

        // Not dragging inside a folder -> visible.
        state.active_folder = Some(folder_id.clone());
        assert!(run_and_check_pill(&mut state));

        // Dragging a note inside a folder -> hidden.
        state.drag = Some(SidebarDrag::Note {
            id: note_id.clone(),
            start_pos: Pos2::new(50.0, 100.0),
            grab_offset: Vec2::ZERO,
            card_size: Vec2::new(200.0, 60.0),
            active: true,
            target: None,
            lift: EaseTween::settled(1.0),
        });
        assert!(!run_and_check_pill(&mut state));

        // Dragging a note in All Notes view (with folders present) -> hidden.
        state.active_folder = None;
        state.drag = Some(SidebarDrag::Note {
            id: note_id,
            start_pos: Pos2::new(50.0, 100.0),
            grab_offset: Vec2::ZERO,
            card_size: Vec2::new(200.0, 60.0),
            active: true,
            target: None,
            lift: EaseTween::settled(1.0),
        });
        assert!(!run_and_check_pill(&mut state));
    }

    #[test]
    fn ease_tween_uses_ease_in_ease_out_curve() {
        let mut tween = EaseTween::settled(0.0);
        tween.set_target(100.0, 0.20);
        assert_eq!(tween.value(), 0.0);

        // First quarter (0.05s / 0.20s = 0.25): cubic_in_out(0.25) = 0.0625 -> slow start.
        assert!(tween.advance(0.05));
        let v_q1 = tween.value();
        assert!(v_q1 < 15.0, "expected slow ease-in at t=0.25, got {v_q1}");

        // Second quarter (t=0.50): cubic_in_out(0.5) = 0.5 -> fastest near midpoint.
        assert!(tween.advance(0.05));
        let v_mid = tween.value();
        assert!(
            (v_mid - 50.0).abs() < 0.01,
            "expected 50.0 at midpoint, got {v_mid}"
        );
        assert!(
            v_mid - v_q1 > v_q1,
            "middle step should outpace initial ease-in step"
        );

        // Third quarter (t=0.75): cubic_in_out(0.75) = 0.9375 -> slowing down.
        assert!(tween.advance(0.05));
        let v_q3 = tween.value();
        assert!(
            v_q3 > 85.0,
            "expected near-target ease-out at t=0.75, got {v_q3}"
        );
        assert!(
            100.0 - v_q3 < v_q3 - v_mid,
            "final ease-out step should slow down"
        );

        // End (t=1.0): settled cleanly at target.
        assert!(!tween.advance(0.05));
        assert_eq!(tween.value(), 100.0);
    }

    #[test]
    fn note_drop_settle_animates_from_release_to_slot_and_clears() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        let first_id = book.add_note(Some("First"), crate::document::RichDoc::empty(), &[]);
        let second_id = book.add_note(Some("Second"), crate::document::RichDoc::empty(), &[]);

        let mut state = SidebarState::default();
        let palette = Palette::for_mode(crate::theme::ThemeMode::Light);
        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());

        // Set up an active reorder drag and release pointer on the next frame.
        state.drag = Some(SidebarDrag::Note {
            id: first_id.clone(),
            start_pos: Pos2::new(60.0, 120.0),
            grab_offset: Vec2::new(10.0, 10.0),
            card_size: Vec2::new(200.0, 60.0),
            active: true,
            target: Some(NoteDropTarget::Reorder {
                anchor: second_id,
                place: DropPlace::After,
            }),
            lift: EaseTween::settled(1.0),
        });

        let mut cmds = Vec::new();
        let drop_raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
            time: Some(0.1),
            predicted_dt: 1.0 / 60.0,
            ..Default::default()
        };
        let _ = ctx.run(drop_raw, |ctx| {
            egui::SidePanel::left("inki-sidebar")
                .default_width(260.0)
                .show(ctx, |ui| {
                    let mut photo_cache = PhotoCache::new_inline();
                    show(
                        ui,
                        &book,
                        &mut state,
                        &mut photo_cache,
                        &palette,
                        None,
                        &mut cmds,
                    );
                });
        });

        assert!(
            cmds.iter()
                .any(|c| matches!(c, UiCommand::ReorderNoteNear { id, .. } if id == &first_id)),
            "expected ReorderNoteNear command on drop"
        );
        assert!(
            state.drop_settle.is_some(),
            "expected drop_settle animation to start on drop"
        );

        // Step a few frames partway through settle: still animating.
        let mut t = 0.1;
        for _ in 0..4 {
            t += 1.0 / 60.0;
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                time: Some(t),
                predicted_dt: 1.0 / 60.0,
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::SidePanel::left("inki-sidebar")
                    .default_width(260.0)
                    .show(ctx, |ui| {
                        let mut frame_cmds = Vec::new();
                        let mut photo_cache = PhotoCache::new_inline();
                        show(
                            ui,
                            &book,
                            &mut state,
                            &mut photo_cache,
                            &palette,
                            None,
                            &mut frame_cmds,
                        );
                    });
            });
        }
        assert!(
            state.drop_settle.is_some(),
            "expected drop_settle to still be in flight mid-animation"
        );

        // Step past DROP_SETTLE_DURATION: clears cleanly.
        for _ in 0..20 {
            t += 1.0 / 60.0;
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                time: Some(t),
                predicted_dt: 1.0 / 60.0,
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::SidePanel::left("inki-sidebar")
                    .default_width(260.0)
                    .show(ctx, |ui| {
                        let mut frame_cmds = Vec::new();
                        let mut photo_cache = PhotoCache::new_inline();
                        show(
                            ui,
                            &book,
                            &mut state,
                            &mut photo_cache,
                            &palette,
                            None,
                            &mut frame_cmds,
                        );
                    });
            });
        }
        assert!(
            state.drop_settle.is_none(),
            "expected drop_settle to clear after animation completes"
        );
    }

    #[test]
    fn square_cover_uv_crops_landscape_and_portrait_to_center() {
        let square = square_cover_uv([100, 100]);
        assert_eq!(square.min, Pos2::new(0.0, 0.0));
        assert_eq!(square.max, Pos2::new(1.0, 1.0));

        // 200x100 landscape -> crop 25% off left and right.
        let landscape = square_cover_uv([200, 100]);
        assert!((landscape.min.x - 0.25).abs() < 1e-5);
        assert!((landscape.max.x - 0.75).abs() < 1e-5);
        assert_eq!(landscape.min.y, 0.0);
        assert_eq!(landscape.max.y, 1.0);

        // 100x200 portrait -> crop 25% off top and bottom.
        let portrait = square_cover_uv([100, 200]);
        assert_eq!(portrait.min.x, 0.0);
        assert_eq!(portrait.max.x, 1.0);
        assert!((portrait.min.y - 0.25).abs() < 1e-5);
        assert!((portrait.max.y - 0.75).abs() < 1e-5);
    }

    #[test]
    fn first_note_photo_finds_first_local_image() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();

        let plain_id = book.add_note(
            Some("Plain"),
            crate::document::RichDoc::from_markdown(
                "See [example](https://example.com) and [doc](attachments/report.pdf).",
            )
            .1,
            &[],
        );
        let plain_note = book
            .notes()
            .into_iter()
            .find(|n| n.id() == &plain_id)
            .unwrap();
        assert!(first_note_photo(plain_note).is_none());

        let photo_id = book.add_note(
            Some("With Photo"),
            crate::document::RichDoc::from_markdown(
                "Check [pic](attachments/photo.png) and [second](attachments/two.jpg).",
            )
            .1,
            &[],
        );
        let photo_note = book
            .notes()
            .into_iter()
            .find(|n| n.id() == &photo_id)
            .unwrap();
        let target = first_note_photo(photo_note).expect("expected local photo target");
        assert_eq!(target.as_str(), "attachments/photo.png");
    }

    #[test]
    fn photo_note_card_height_stays_compact() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        book.add_note(
            Some("Welcome to Inki"),
            crate::document::RichDoc::from_markdown(
                "Hello! what are we doing today? [pic](attachments/photo.png)",
            )
            .1,
            &[],
        );

        let mut state = SidebarState::default();
        let mut photo_cache = PhotoCache::new_inline();
        let palette = Palette::for_mode(crate::theme::ThemeMode::Dark);
        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());

        let mut card_rect = Rect::NOTHING;
        for _ in 0..2 {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::SidePanel::left("inki-sidebar")
                    .default_width(260.0)
                    .show(ctx, |ui| {
                        let mut cmds = Vec::new();
                        show(
                            ui,
                            &book,
                            &mut state,
                            &mut photo_cache,
                            &palette,
                            None,
                            &mut cmds,
                        );
                    });
                card_rect = ctx.memory(|m| {
                    m.data
                        .get_temp::<Rect>(egui::Id::new("debug-first-card-rect"))
                        .unwrap_or(Rect::NOTHING)
                });
            });
        }

        assert!(
            card_rect.height() > 0.0 && card_rect.height() < 160.0,
            "photo note card should stay compact, got height {}",
            card_rect.height()
        );
    }

    #[test]
    fn all_note_cards_have_uniform_height_regardless_of_text_or_photo() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        book.add_note(Some("Empty"), crate::document::RichDoc::empty(), &[]);
        book.add_note(
            Some("Long"),
            crate::document::RichDoc::from_markdown(
                "Line one with lots of words that wrap across multiple lines in a narrow sidebar.\nLine two continues.\nLine three should be clipped.",
            )
            .1,
            &[],
        );
        book.add_note(
            Some("Photo"),
            crate::document::RichDoc::from_markdown("Short caption [pic](attachments/photo.png)").1,
            &[],
        );

        let mut state = SidebarState::default();
        let mut photo_cache = PhotoCache::new_inline();
        let palette = Palette::for_mode(crate::theme::ThemeMode::Dark);
        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());

        let mut heights = Vec::new();
        for _ in 0..2 {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::SidePanel::left("inki-sidebar")
                    .default_width(260.0)
                    .show(ctx, |ui| {
                        let mut cmds = Vec::new();
                        show(
                            ui,
                            &book,
                            &mut state,
                            &mut photo_cache,
                            &palette,
                            None,
                            &mut cmds,
                        );
                    });
                heights = ctx.memory(|m| {
                    m.data
                        .get_temp::<Vec<f32>>(egui::Id::new("debug-all-card-heights"))
                        .unwrap_or_default()
                });
            });
        }

        assert_eq!(heights.len(), 3);
        for h in &heights {
            assert_eq!(
                *h, NOTE_CARD_HEIGHT,
                "every note card must have uniform height {NOTE_CARD_HEIGHT}, got {heights:?}"
            );
        }
    }

    #[test]
    fn clicking_locked_folder_tile_prompts_passcode_and_hides_member_notes() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        let folder_id = book.create_folder("Secret").unwrap();
        book.add_note_in_folder(
            Some("Hidden Note"),
            crate::document::RichDoc::empty(),
            &[],
            Some(&folder_id),
        );
        book.set_folder_passcode(&folder_id, "1234").unwrap();
        assert!(book.is_folder_locked(&folder_id));

        let mut state = SidebarState::default();
        let palette = Palette::for_mode(crate::theme::ThemeMode::Light);
        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());

        let mut run_sidebar = |events: Vec<egui::Event>, out_cmds: &mut Vec<UiCommand>| -> Rect {
            let mut folder_rect = Rect::NOTHING;
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::SidePanel::left("inki-sidebar")
                    .default_width(260.0)
                    .show(ctx, |ui| {
                        let mut photo_cache = PhotoCache::new_inline();
                        show(
                            ui,
                            &book,
                            &mut state,
                            &mut photo_cache,
                            &palette,
                            None,
                            out_cmds,
                        );
                    });
                folder_rect = ctx.memory(|m| {
                    m.data
                        .get_temp::<Rect>(egui::Id::new("debug-first-folder-rect"))
                        .unwrap_or(Rect::NOTHING)
                });
            });
            folder_rect
        };

        let mut cmds = Vec::new();
        let folder_rect = run_sidebar(vec![], &mut cmds);
        assert!(folder_rect.is_positive());
        let card_heights = ctx.memory(|m| {
            m.data
                .get_temp::<Vec<f32>>(egui::Id::new("debug-all-card-heights"))
                .unwrap_or_default()
        });
        assert!(card_heights.is_empty());

        let center = folder_rect.center();
        cmds.clear();
        run_sidebar(
            vec![
                egui::Event::PointerMoved(center),
                egui::Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            &mut cmds,
        );
        run_sidebar(
            vec![
                egui::Event::PointerMoved(center),
                egui::Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            &mut cmds,
        );

        assert_eq!(state.active_folder(), None);
        assert!(
            cmds.iter().any(|c| matches!(
                c,
                UiCommand::PromptFolderAuth(FolderAuthAction::Unlock {
                    folder_id: fid,
                    select_on_unlock: true,
                    select_note: None,
                }) if fid == &folder_id
            )),
            "expected clicking locked folder tile to prompt for passcode"
        );
    }

    #[test]
    fn delete_note_modal_aligns_buttons_to_bottom_right() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        let note_id = book.add_note_in_folder(
            Some("Note - Dec 09, 2026"),
            crate::document::RichDoc::empty(),
            &[],
            None,
        );

        let mut state = SidebarState::default();
        state.request_delete_note(note_id);
        let palette = Palette::for_mode(crate::theme::ThemeMode::Light);
        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());

        let mut cancel_pos = None;
        let mut delete_pos = None;
        let mut modal_rect = Rect::NOTHING;
        for _ in 0..2 {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                    ..Default::default()
                },
                |ctx| {
                    egui::SidePanel::left("inki-sidebar")
                        .default_width(260.0)
                        .show(ctx, |ui| {
                            let mut photo_cache = PhotoCache::new_inline();
                            let mut cmds = Vec::new();
                            show(
                                ui,
                                &book,
                                &mut state,
                                &mut photo_cache,
                                &palette,
                                None,
                                &mut cmds,
                            );
                        });
                },
            );
            modal_rect = ctx
                .memory(|m| m.area_rect(egui::Id::new("Delete Note")))
                .unwrap_or(Rect::NOTHING);
            for cs in &output.shapes {
                if let egui::epaint::Shape::Text(text) = &cs.shape {
                    let s = text.galley.text();
                    if s == "Cancel" {
                        cancel_pos = Some(text.pos);
                    } else if s == "Delete" {
                        delete_pos = Some(text.pos);
                    }
                }
            }
        }
        assert!(modal_rect.is_positive());
        let modal_width = modal_rect.width();
        let modal_height = modal_rect.height();
        assert!(
            modal_width <= 360.0,
            "Delete Note modal width should be compact (<= 360px), got {modal_width} (height={modal_height})"
        );
        assert!(
            modal_height < 180.0,
            "Delete Note modal height should be compact (< 180px), got {modal_height} (width={modal_width})"
        );
        let cancel_x = cancel_pos.expect("Cancel button must render").x;
        let delete_x = delete_pos.expect("Delete button must render").x;
        assert!(
            delete_x > cancel_x,
            "Delete ({delete_x}) must be to the right of Cancel ({cancel_x})"
        );
        assert!(
            cancel_x > modal_rect.center().x,
            "buttons must be right-aligned past modal center ({}): cancel={cancel_x}",
            modal_rect.center().x
        );
    }

    #[test]
    fn delete_note_modal_fades_header_with_body_on_close() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        let note_id = book.add_note_in_folder(
            Some("Note - Dec 09, 2026"),
            crate::document::RichDoc::empty(),
            &[],
            None,
        );

        let mut state = SidebarState::default();
        state.request_delete_note(note_id);
        let palette = Palette::for_mode(crate::theme::ThemeMode::Light);
        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());

        let run_frame = |time: f64, state: &mut SidebarState| {
            ctx.run(
                egui::RawInput {
                    time: Some(time),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                    ..Default::default()
                },
                |ctx| {
                    egui::SidePanel::left("inki-sidebar")
                        .default_width(260.0)
                        .show(ctx, |ui| {
                            let mut photo_cache = PhotoCache::new_inline();
                            let mut cmds = Vec::new();
                            show(
                                ui,
                                &book,
                                state,
                                &mut photo_cache,
                                &palette,
                                None,
                                &mut cmds,
                            );
                        });
                },
            )
        };

        run_frame(0.0, &mut state);
        run_frame(0.30, &mut state);

        state.confirm_delete = None;
        let mid_close = run_frame(0.34, &mut state);

        let text_alpha = |label: &str| -> u8 {
            for cs in &mid_close.shapes {
                if let egui::epaint::Shape::Text(text) = &cs.shape {
                    if text.galley.text() == label {
                        let base_alpha = if let Some(color) = text.override_text_color {
                            color.a()
                        } else if let Some(row) = text.galley.rows.first() {
                            row.visuals
                                .mesh
                                .vertices
                                .first()
                                .map_or(255, |v| v.color.a())
                        } else {
                            255
                        };
                        return (f32::from(base_alpha) * text.opacity_factor)
                            .round()
                            .clamp(0.0, 255.0) as u8;
                    }
                }
            }
            panic!("expected text shape for {label:?} during close transition");
        };

        let header_alpha = text_alpha("Delete Note");
        let cancel_alpha = text_alpha("Cancel");
        assert!(
            header_alpha < 255,
            "Delete Note header must fade with the modal body (header_alpha={header_alpha}, cancel_alpha={cancel_alpha})"
        );
        assert!(
            header_alpha.abs_diff(cancel_alpha) <= 2,
            "Delete Note header alpha ({header_alpha}) must match body alpha ({cancel_alpha})"
        );
    }

    #[test]
    fn folder_auth_modal_transitions_and_shakes_on_error() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        let folder_id = book.create_folder("Private").unwrap();
        book.set_folder_passcode(&folder_id, "secret").unwrap();

        let mut state = SidebarState::default();
        let palette = Palette::for_mode(crate::theme::ThemeMode::Light);
        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());

        let run_frame = |time: f64, state: &mut SidebarState| {
            let mut cmds = Vec::new();
            let _ = ctx.run(
                egui::RawInput {
                    time: Some(time),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                    ..Default::default()
                },
                |ctx| {
                    egui::SidePanel::left("inki-sidebar")
                        .default_width(260.0)
                        .show(ctx, |ui| {
                            let mut photo_cache = PhotoCache::new_inline();
                            show(
                                ui,
                                &book,
                                state,
                                &mut photo_cache,
                                &palette,
                                None,
                                &mut cmds,
                            );
                        });
                },
            );
            cmds
        };

        state.open_folder_auth(
            FolderAuthAction::Unlock {
                folder_id: folder_id.clone(),
                select_on_unlock: true,
                select_note: None,
            },
            &book,
        );
        assert!(state.has_modal_open());
        run_frame(0.0, &mut state);
        run_frame(0.25, &mut state);

        state.apply_auth_result(&ctx, Err(LockError::WrongPasscode));
        assert!(state.has_modal_open());
        run_frame(0.25, &mut state);
        let shake_mid = ctx.run(
            egui::RawInput {
                time: Some(0.25 + 0.28 / 12.0),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                ..Default::default()
            },
            |ctx| {
                let shake = ImpulseShake::begin(ctx, egui::Id::new(FOLDER_AUTH_SHAKE_ID));
                assert!(shake.active);
                assert!(shake.offset_x.abs() > 0.5);
            },
        );
        let _ = shake_mid;

        state.apply_auth_result(&ctx, Ok(()));
        assert!(!state.has_modal_open());
        assert!(matches!(state.folder_auth, FolderAuthPhase::Closing(_)));
        run_frame(0.30, &mut state);
        assert!(matches!(state.folder_auth, FolderAuthPhase::Closing(_)));
        run_frame(0.60, &mut state);
        assert!(matches!(state.folder_auth, FolderAuthPhase::Closed));
    }

    #[test]
    fn folder_auth_modal_snaps_closed_with_reduced_motion() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        let folder_id = book.create_folder("Private").unwrap();
        book.set_folder_passcode(&folder_id, "secret").unwrap();

        let mut state = SidebarState::default();
        let palette = Palette::for_mode(crate::theme::ThemeMode::Light);
        let ctx = egui::Context::default();
        configure_egui(
            &ctx,
            Appearance {
                theme: crate::theme::ThemeMode::Light,
                reduced_motion: true,
            },
        );

        state.open_folder_auth(
            FolderAuthAction::Unlock {
                folder_id,
                select_on_unlock: true,
                select_note: None,
            },
            &book,
        );
        let _ = ctx.run(
            egui::RawInput {
                time: Some(0.0),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                ..Default::default()
            },
            |ctx| {
                egui::SidePanel::left("inki-sidebar")
                    .default_width(260.0)
                    .show(ctx, |ui| {
                        let mut photo_cache = PhotoCache::new_inline();
                        let mut cmds = Vec::new();
                        show(
                            ui,
                            &book,
                            &mut state,
                            &mut photo_cache,
                            &palette,
                            None,
                            &mut cmds,
                        );
                    });
            },
        );

        state.apply_auth_result(&ctx, Err(LockError::WrongPasscode));
        assert!(!ImpulseShake::begin(&ctx, egui::Id::new(FOLDER_AUTH_SHAKE_ID)).active);
        assert_eq!(
            ImpulseShake::begin(&ctx, egui::Id::new(FOLDER_AUTH_SHAKE_ID)).offset_x,
            0.0
        );

        state.apply_auth_result(&ctx, Ok(()));
        let _ = ctx.run(
            egui::RawInput {
                time: Some(0.01),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                ..Default::default()
            },
            |ctx| {
                egui::SidePanel::left("inki-sidebar")
                    .default_width(260.0)
                    .show(ctx, |ui| {
                        let mut photo_cache = PhotoCache::new_inline();
                        let mut cmds = Vec::new();
                        show(
                            ui,
                            &book,
                            &mut state,
                            &mut photo_cache,
                            &palette,
                            None,
                            &mut cmds,
                        );
                    });
            },
        );
        assert!(matches!(state.folder_auth, FolderAuthPhase::Closed));
    }

    #[test]
    fn all_notes_filter_hides_protected_folder_notes_even_when_unlocked() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        let folder_id = book.create_folder("Secret").unwrap();
        let secret_note = book.add_note_in_folder(
            Some("Secret Note"),
            crate::document::RichDoc::empty(),
            &[],
            Some(&folder_id),
        );
        let public_note = book.add_note_in_folder(
            Some("Public Note"),
            crate::document::RichDoc::empty(),
            &[],
            None,
        );
        book.set_folder_passcode(&folder_id, "1234").unwrap();
        book.unlock_folder(&folder_id, "1234").unwrap();
        assert!(!book.is_folder_locked(&folder_id));

        let mut state = SidebarState::default();
        assert_eq!(state.active_folder(), None);
        let palette = Palette::for_mode(crate::theme::ThemeMode::Light);
        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());

        let mut cmds = Vec::new();
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                ..Default::default()
            },
            |ctx| {
                egui::SidePanel::left("inki-sidebar")
                    .default_width(260.0)
                    .show(ctx, |ui| {
                        let mut photo_cache = PhotoCache::new_inline();
                        show(
                            ui,
                            &book,
                            &mut state,
                            &mut photo_cache,
                            &palette,
                            None,
                            &mut cmds,
                        );
                    });
            },
        );
        let card_heights = ctx.memory(|m| {
            m.data
                .get_temp::<Vec<f32>>(egui::Id::new("debug-all-card-heights"))
                .unwrap_or_default()
        });
        assert_eq!(card_heights.len(), 1);
        assert_ne!(book.selected_id(), Some(&secret_note));
        let _ = public_note;
    }

    #[test]
    fn leaving_protected_folder_for_all_notes_emits_lock_folder() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        let folder_id = book.create_folder("Secret").unwrap();
        book.set_folder_passcode(&folder_id, "1234").unwrap();
        book.unlock_folder(&folder_id, "1234").unwrap();

        let mut state = SidebarState::default();
        state.select_folder(folder_id.clone());
        let mut cmds = Vec::new();
        state.set_active_folder(None, &book, &mut cmds);
        assert_eq!(state.active_folder(), None);
        assert!(cmds
            .iter()
            .any(|c| matches!(c, UiCommand::LockFolder(id) if id == &folder_id)));
    }
}
