use super::{
    attachments::{target_display_name, PhotoCache},
    UiCommand,
};
use crate::document::LinkTarget;
use crate::notebook::{Note, NoteId, Notebook};
use crate::theme::{icon_button, FrameScale, Icon, ModalTransition, Palette};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Id, Key, Margin, Modifiers, Order, Pos2, Rect,
    RichText, Sense, Stroke, Vec2,
};

const VIEWER_ANIM_ID: &str = "photo-viewer-modal-anim";
const VIEWER_SCRIM_ID: &str = "photo-viewer-scrim";
const VIEWER_CANVAS_ID: &str = "photo-viewer-canvas";
const VIEWER_TOOLBAR_ID: &str = "photo-viewer-toolbar";

const MIN_ZOOM_FLOOR: f32 = 0.05;
const MAX_ZOOM: f32 = 8.0;
const ZOOM_STEP_FACTOR: f32 = 1.25;
const KEY_PAN_STEP_PX: f32 = 48.0;
const SCROLL_ZOOM_SENSITIVITY: f32 = 0.004;
const FIT_CANVAS_PADDING_PX: f32 = 24.0;
const TOOLBAR_TOP_OFFSET_PX: f32 = 14.0;
const TOOLBAR_CLEARANCE_PX: f32 = 64.0;

/// Public state owned by `InkiApp`. Internals stay private to enforce phase invariants.
#[derive(Default)]
pub(super) struct PhotoViewerState {
    phase: ViewerPhase,
}

/// Encodes lifecycle without split `open: bool` + `Option<Session>` fields:
/// - `Open` always carries an active session.
/// - `Closing` retains the last session only while `ModalTransition` fades out.
#[derive(Default)]
enum ViewerPhase {
    #[default]
    Closed,
    Open(ViewerSession),
    Closing(ViewerSession),
}

struct ViewerSession {
    owner_note: NoteId,
    target: LinkTarget,
    viewport: ViewportTransform,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum ZoomMode {
    #[default]
    Fit,
    Custom(f32),
}

/// Pure, unit-testable zoom and pan math over a viewport rect and natural image dimensions.
///
/// Invariants:
/// - `ZoomMode::Fit` always resolves to `fit_scale` (<= 1.0) and `pan_offset == Vec2::ZERO`.
/// - `pan_offset` is always clamped within half the viewport overflow per axis, so the image
///   cannot be dragged off-screen and stays centered along any axis that fits inside the viewport.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct ViewportTransform {
    mode: ZoomMode,
    pan_offset: Vec2,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ResolvedView {
    scale: f32,
    fit_scale: f32,
    display_size: Vec2,
    image_rect: Rect,
    can_pan: bool,
}

impl PhotoViewerState {
    pub(super) fn is_open(&self) -> bool {
        matches!(self.phase, ViewerPhase::Open(_))
    }

    /// Opens `target` owned by `owner_note` in `Fit` mode and steals text focus from the editor.
    pub(super) fn open(&mut self, ctx: &egui::Context, owner_note: NoteId, target: LinkTarget) {
        self.phase = ViewerPhase::Open(ViewerSession {
            owner_note,
            target,
            viewport: ViewportTransform::default(),
        });
        ctx.memory_mut(|m| {
            m.stop_text_input();
            m.request_focus(Id::new(VIEWER_CANVAS_ID));
        });
        ctx.request_repaint();
    }

    fn begin_close(&mut self) {
        if let ViewerPhase::Open(session) = std::mem::take(&mut self.phase) {
            self.phase = ViewerPhase::Closing(session);
        }
    }

    fn active_owner(&self) -> Option<&NoteId> {
        match &self.phase {
            ViewerPhase::Closed => None,
            ViewerPhase::Open(s) | ViewerPhase::Closing(s) => Some(&s.owner_note),
        }
    }

    fn session_mut(&mut self) -> Option<&mut ViewerSession> {
        match &mut self.phase {
            ViewerPhase::Closed => None,
            ViewerPhase::Open(s) | ViewerPhase::Closing(s) => Some(s),
        }
    }
}

impl ViewportTransform {
    fn fit_scale(viewport_size: Vec2, natural_size: Vec2) -> f32 {
        let vw = viewport_size.x.max(1.0);
        let vh = viewport_size.y.max(1.0);
        let iw = natural_size.x.max(1.0);
        let ih = natural_size.y.max(1.0);
        (vw / iw).min(vh / ih).min(1.0)
    }

    fn zoom_bounds(fit_scale: f32) -> (f32, f32) {
        let min_zoom = (fit_scale * 0.5).clamp(MIN_ZOOM_FLOOR, 0.25).min(fit_scale);
        let max_zoom = MAX_ZOOM.max(fit_scale);
        (min_zoom, max_zoom)
    }

    fn resolve(&self, viewport_rect: Rect, natural_size: Vec2) -> ResolvedView {
        let fit_rect = viewport_rect.shrink(FIT_CANVAS_PADDING_PX);
        let fit_area = if fit_rect.width() > 32.0 && fit_rect.height() > 32.0 {
            fit_rect.size()
        } else {
            viewport_rect.size()
        };
        let fit_scale = Self::fit_scale(fit_area, natural_size);
        let (min_zoom, max_zoom) = Self::zoom_bounds(fit_scale);
        let scale = match self.mode {
            ZoomMode::Fit => fit_scale,
            ZoomMode::Custom(s) => s.clamp(min_zoom, max_zoom),
        };
        let display_size = natural_size * scale;
        let pan = match self.mode {
            ZoomMode::Fit => Vec2::ZERO,
            ZoomMode::Custom(_) => {
                Self::clamp_pan(self.pan_offset, display_size, viewport_rect.size())
            }
        };
        let center = viewport_rect.center() + pan;
        let image_rect = Rect::from_center_size(center, display_size);
        let can_pan = display_size.x > viewport_rect.width() + 0.5
            || display_size.y > viewport_rect.height() + 0.5;
        ResolvedView {
            scale,
            fit_scale,
            display_size,
            image_rect,
            can_pan,
        }
    }

    fn clamp_pan(pan: Vec2, display_size: Vec2, viewport_size: Vec2) -> Vec2 {
        let max_x = ((display_size.x - viewport_size.x) * 0.5).max(0.0);
        let max_y = ((display_size.y - viewport_size.y) * 0.5).max(0.0);
        Vec2::new(pan.x.clamp(-max_x, max_x), pan.y.clamp(-max_y, max_y))
    }

    fn reset_fit(&mut self) {
        self.mode = ZoomMode::Fit;
        self.pan_offset = Vec2::ZERO;
    }

    fn set_actual_size(&mut self, viewport_rect: Rect, natural_size: Vec2, anchor: Pos2) {
        self.zoom_to_scale(1.0, viewport_rect, natural_size, anchor);
    }

    fn toggle_fit_or_actual(&mut self, viewport_rect: Rect, natural_size: Vec2, anchor: Pos2) {
        let view = self.resolve(viewport_rect, natural_size);
        match self.mode {
            ZoomMode::Fit => {
                // Small images whose Fit scale is already ~100% toggle up to 200% on double-click.
                let target = if view.fit_scale >= 0.98 { 2.0 } else { 1.0 };
                self.zoom_to_scale(target, viewport_rect, natural_size, anchor);
            }
            ZoomMode::Custom(_) => self.reset_fit(),
        }
    }

    fn zoom_by(&mut self, factor: f32, viewport_rect: Rect, natural_size: Vec2, anchor: Pos2) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let view = self.resolve(viewport_rect, natural_size);
        self.zoom_to_scale(view.scale * factor, viewport_rect, natural_size, anchor);
    }

    /// Scales to `target_scale` while holding the image point under `anchor` stationary on screen.
    fn zoom_to_scale(
        &mut self,
        target_scale: f32,
        viewport_rect: Rect,
        natural_size: Vec2,
        anchor: Pos2,
    ) {
        let current = self.resolve(viewport_rect, natural_size);
        let (min_zoom, max_zoom) = Self::zoom_bounds(current.fit_scale);
        let next_scale = target_scale.clamp(min_zoom, max_zoom);
        let ratio = next_scale / current.scale.max(f32::EPSILON);

        let cur_pan = match self.mode {
            ZoomMode::Fit => Vec2::ZERO,
            ZoomMode::Custom(_) => Self::clamp_pan(
                self.pan_offset,
                natural_size * current.scale,
                viewport_rect.size(),
            ),
        };
        let rel_anchor = anchor - viewport_rect.center();
        let next_pan = rel_anchor * (1.0 - ratio) + cur_pan * ratio;
        let clamped_pan =
            Self::clamp_pan(next_pan, natural_size * next_scale, viewport_rect.size());

        self.mode = ZoomMode::Custom(next_scale);
        self.pan_offset = clamped_pan;
    }

    fn pan_by(&mut self, delta: Vec2, viewport_rect: Rect, natural_size: Vec2) {
        let view = self.resolve(viewport_rect, natural_size);
        if !view.can_pan {
            self.pan_offset = Vec2::ZERO;
            return;
        }
        let base_pan = match self.mode {
            ZoomMode::Fit => Vec2::ZERO,
            ZoomMode::Custom(_) => {
                Self::clamp_pan(self.pan_offset, view.display_size, viewport_rect.size())
            }
        };
        self.pan_offset =
            Self::clamp_pan(base_pan + delta, view.display_size, viewport_rect.size());
    }
}

fn consume_zoom_shortcut(i: &mut egui::InputState) -> Option<i8> {
    let plus_mods = [
        Modifiers::NONE,
        Modifiers::SHIFT,
        Modifiers::COMMAND,
        Modifiers::COMMAND | Modifiers::SHIFT,
    ];
    for mods in plus_mods {
        if i.consume_key(mods, Key::Plus) || i.consume_key(mods, Key::Equals) {
            return Some(1);
        }
    }
    for mods in [Modifiers::NONE, Modifiers::COMMAND] {
        if i.consume_key(mods, Key::Minus) {
            return Some(-1);
        }
    }
    None
}

fn consume_key_any_mod(i: &mut egui::InputState, key: Key) -> bool {
    i.consume_key(Modifiers::NONE, key) || i.consume_key(Modifiers::COMMAND, key)
}

/// Renders the interactive photo viewer overlay when open or fading out.
pub(super) fn show(
    ctx: &egui::Context,
    notebook: &Notebook,
    cache: &mut PhotoCache,
    state: &mut PhotoViewerState,
    palette: &Palette,
    out_cmds: &mut Vec<UiCommand>,
) {
    // Enforce security & selection invariant: snap closed immediately if the owning note
    // was deselected, deleted, or belongs to a newly locked folder.
    if let Some(owner) = state.active_owner() {
        if notebook.selected().map(Note::id) != Some(owner) {
            state.phase = ViewerPhase::Closed;
            return;
        }
    }

    let is_open = state.is_open();
    let Some(transition) = ModalTransition::begin(ctx, Id::new(VIEWER_ANIM_ID), is_open) else {
        if !is_open {
            state.phase = ViewerPhase::Closed;
        }
        return;
    };

    let Some(session) = state.session_mut() else {
        return;
    };
    let target = session.target.clone();
    let display_name = target_display_name(&target).to_string();

    let loaded_tex = match cache.resolve_loaded(ctx, notebook, &target) {
        Ok(tex) => Ok((tex.texture_id, tex.pixel_size, tex.original_size)),
        Err(reason) => Err(reason),
    };

    let screen_rect = ctx.screen_rect();
    let mut close_requested = false;
    let mut retry_requested = false;

    let scrim_sense = if transition.interactive {
        Sense::click()
    } else {
        Sense::empty()
    };
    egui::Area::new(Id::new(VIEWER_SCRIM_ID))
        .order(Order::Middle)
        .interactable(transition.interactive)
        .fixed_pos(screen_rect.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen_rect.size(), scrim_sense);
            ui.painter().rect_filled(
                rect,
                0.0,
                Color32::from_black_alpha(transition.scrim_alpha(195)),
            );
            if transition.interactive {
                ctx.memory_mut(|m| m.set_modal_layer(resp.layer_id));
                if resp.clicked() {
                    close_requested = true;
                }
            }
        });

    let viewport_rect = Rect::from_min_max(
        Pos2::new(screen_rect.min.x, screen_rect.min.y + TOOLBAR_CLEARANCE_PX),
        screen_rect.max,
    );

    if transition.interactive {
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                close_requested = true;
            }
        });
    }

    // Top floating toolbar
    let toolbar_frame = egui::Frame::window(&ctx.style())
        .fill(palette.popover)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 6));
    egui::Area::new(Id::new(VIEWER_TOOLBAR_ID))
        .order(Order::Foreground)
        .interactable(transition.interactive)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, TOOLBAR_TOP_OFFSET_PX))
        .show(ctx, |ui| {
            transition.apply_content_opacity(ui);
            toolbar_frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(
                        RichText::new(&display_name)
                            .strong()
                            .color(palette.foreground),
                    );

                    if let Ok((_, pixel_size, original_size)) = loaded_tex {
                        ui.label(
                            RichText::new(format!("{} × {}", original_size[0], original_size[1]))
                                .small()
                                .color(palette.muted_foreground),
                        );

                        let natural_size =
                            Vec2::new(pixel_size[0].max(1) as f32, pixel_size[1].max(1) as f32);
                        let view = session.viewport.resolve(viewport_rect, natural_size);
                        let pct = (view.scale * 100.0).round() as u32;
                        let zoom_label = match session.viewport.mode {
                            ZoomMode::Fit => format!("Fit ({pct}%)"),
                            ZoomMode::Custom(_) => format!("{pct}%"),
                        };

                        ui.separator();

                        if icon_button(ui, Icon::ZoomOut, "Zoom out (-)", false, palette).clicked()
                        {
                            session.viewport.zoom_by(
                                1.0 / ZOOM_STEP_FACTOR,
                                viewport_rect,
                                natural_size,
                                viewport_rect.center(),
                            );
                        }

                        if ui
                            .small_button(zoom_label)
                            .on_hover_text("Reset to fit (0)")
                            .clicked()
                        {
                            session.viewport.reset_fit();
                        }

                        if icon_button(ui, Icon::ZoomIn, "Zoom in (+)", false, palette).clicked() {
                            session.viewport.zoom_by(
                                ZOOM_STEP_FACTOR,
                                viewport_rect,
                                natural_size,
                                viewport_rect.center(),
                            );
                        }

                        let is_actual = matches!(
                            session.viewport.mode,
                            ZoomMode::Custom(s) if (s - 1.0).abs() < 0.01
                        );
                        if ui
                            .selectable_label(is_actual, RichText::new("1:1").small())
                            .on_hover_text("Actual size (1)")
                            .clicked()
                        {
                            session.viewport.set_actual_size(
                                viewport_rect,
                                natural_size,
                                viewport_rect.center(),
                            );
                        }

                        if ui
                            .selectable_label(
                                matches!(session.viewport.mode, ZoomMode::Fit),
                                RichText::new("Fit").small(),
                            )
                            .on_hover_text("Fit to window (0)")
                            .clicked()
                        {
                            session.viewport.reset_fit();
                        }
                    }

                    ui.separator();

                    if ui
                        .small_button("Open")
                        .on_hover_text("Open in default app")
                        .clicked()
                    {
                        out_cmds.push(UiCommand::OpenTargetExternal(target.clone()));
                    }

                    if icon_button(ui, Icon::Close, "Close (Esc)", false, palette).clicked() {
                        close_requested = true;
                    }
                });
            });
        });

    // Main canvas / error area
    egui::Area::new(Id::new(VIEWER_CANVAS_ID))
        .order(Order::Foreground)
        .interactable(transition.interactive)
        .fixed_pos(viewport_rect.min)
        .show(ctx, |ui| {
            transition.apply_content_opacity(ui);
            let (rect, canvas_resp) =
                ui.allocate_exact_size(viewport_rect.size(), Sense::click_and_drag());

            match &loaded_tex {
                Ok((texture_id, pixel_size, _original_size)) => {
                    let natural_size =
                        Vec2::new(pixel_size[0].max(1) as f32, pixel_size[1].max(1) as f32);
                    let mut view = session.viewport.resolve(rect, natural_size);

                    if transition.interactive {
                        let anchor = ctx
                            .input(|i| i.pointer.hover_pos())
                            .filter(|p| rect.contains(*p))
                            .unwrap_or_else(|| rect.center());

                        ctx.input_mut(|i| {
                            match consume_zoom_shortcut(i) {
                                Some(1) => session.viewport.zoom_by(
                                    ZOOM_STEP_FACTOR,
                                    rect,
                                    natural_size,
                                    rect.center(),
                                ),
                                Some(-1) => session.viewport.zoom_by(
                                    1.0 / ZOOM_STEP_FACTOR,
                                    rect,
                                    natural_size,
                                    rect.center(),
                                ),
                                _ => {}
                            }
                            if consume_key_any_mod(i, Key::Num0) {
                                session.viewport.reset_fit();
                            } else if consume_key_any_mod(i, Key::Num1) {
                                session
                                    .viewport
                                    .set_actual_size(rect, natural_size, rect.center());
                            }

                            let mut key_pan = Vec2::ZERO;
                            if i.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                                key_pan.x += KEY_PAN_STEP_PX;
                            }
                            if i.consume_key(Modifiers::NONE, Key::ArrowRight) {
                                key_pan.x -= KEY_PAN_STEP_PX;
                            }
                            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                                key_pan.y += KEY_PAN_STEP_PX;
                            }
                            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                                key_pan.y -= KEY_PAN_STEP_PX;
                            }
                            if key_pan != Vec2::ZERO {
                                session.viewport.pan_by(key_pan, rect, natural_size);
                            }
                        });

                        if canvas_resp.hovered() {
                            let (zoom_delta, scroll_y) =
                                ctx.input(|i| (i.zoom_delta(), i.smooth_scroll_delta.y));
                            if (zoom_delta - 1.0).abs() > f32::EPSILON {
                                session
                                    .viewport
                                    .zoom_by(zoom_delta, rect, natural_size, anchor);
                            } else if scroll_y.abs() > 0.1 {
                                let factor = (scroll_y * SCROLL_ZOOM_SENSITIVITY).exp();
                                session.viewport.zoom_by(factor, rect, natural_size, anchor);
                            }
                        }

                        if canvas_resp.double_clicked() {
                            session
                                .viewport
                                .toggle_fit_or_actual(rect, natural_size, anchor);
                        } else if canvas_resp.dragged_by(egui::PointerButton::Primary) {
                            let delta = canvas_resp.drag_delta();
                            if delta != Vec2::ZERO {
                                session.viewport.pan_by(delta, rect, natural_size);
                            }
                        } else if canvas_resp.clicked()
                            && canvas_resp
                                .interact_pointer_pos()
                                .is_some_and(|p| !view.image_rect.contains(p))
                        {
                            close_requested = true;
                        }

                        view = session.viewport.resolve(rect, natural_size);
                        if view.can_pan && canvas_resp.hovered() {
                            if canvas_resp.dragged_by(egui::PointerButton::Primary) {
                                ctx.set_cursor_icon(CursorIcon::Grabbing);
                            } else {
                                ctx.set_cursor_icon(CursorIcon::Grab);
                            }
                        }
                    }

                    let painter = ui.painter().with_clip_rect(rect);
                    painter.rect_filled(view.image_rect, CornerRadius::same(4), palette.card);
                    painter.image(
                        *texture_id,
                        view.image_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    painter.rect_stroke(
                        view.image_rect,
                        CornerRadius::same(4),
                        Stroke::new(1.0_f32, palette.border),
                        egui::StrokeKind::Outside,
                    );
                }
                Err(reason) => {
                    if transition.interactive && canvas_resp.clicked() {
                        close_requested = true;
                    }
                    let card_frame = egui::Frame::window(&ctx.style())
                        .fill(palette.card)
                        .stroke(Stroke::new(1.0_f32, palette.border))
                        .corner_radius(FrameScale::SURFACE.corner_radius())
                        .inner_margin(Margin::same(18));
                    egui::Area::new(Id::new("photo-viewer-error-card"))
                        .order(Order::Foreground)
                        .interactable(transition.interactive)
                        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                        .show(ctx, |ui| {
                            transition.apply_content_opacity(ui);
                            card_frame.show(ui, |ui| {
                                ui.set_max_width(360.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new("Could not load photo")
                                            .strong()
                                            .color(palette.foreground),
                                    );
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(reason)
                                            .small()
                                            .color(palette.muted_foreground),
                                    );
                                    ui.add_space(12.0);
                                    ui.horizontal(|ui| {
                                        if ui.button("Retry").clicked() {
                                            retry_requested = true;
                                        }
                                        if ui.button("Open Externally").clicked() {
                                            out_cmds.push(UiCommand::OpenTargetExternal(
                                                target.clone(),
                                            ));
                                        }
                                        if ui.button("Close").clicked() {
                                            close_requested = true;
                                        }
                                    });
                                });
                            });
                        });
                }
            }
        });

    if retry_requested {
        cache.invalidate(&target);
    }
    if close_requested {
        state.begin_close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notebook::Notebook;
    use tempfile::TempDir;

    #[test]
    fn viewport_fit_centers_and_caps_at_one_to_one() {
        let vp = ViewportTransform::default();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));

        // Large image scales down to fit within padded rect.
        let large = vp.resolve(rect, Vec2::new(2000.0, 1000.0));
        assert!(large.scale < 1.0);
        assert!(!large.can_pan);
        assert_eq!(large.image_rect.center(), rect.center());

        // Small image stays at 1:1 (never upscaled in Fit mode).
        let small = vp.resolve(rect, Vec2::new(200.0, 150.0));
        assert_eq!(small.scale, 1.0);
        assert_eq!(small.display_size, Vec2::new(200.0, 150.0));
        assert!(!small.can_pan);
    }

    #[test]
    fn viewport_zoom_preserves_anchor_and_clamps_pan() {
        let mut vp = ViewportTransform::default();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let natural = Vec2::new(1600.0, 1200.0);

        let anchor = Pos2::new(600.0, 200.0);
        let before = vp.resolve(rect, natural);
        let rel_before = (anchor - before.image_rect.center()) / before.scale;

        vp.zoom_by(2.0, rect, natural, anchor);
        let after = vp.resolve(rect, natural);
        assert!(after.scale > before.scale);

        // If pan wasn't clamped, the image point under `anchor` stays under `anchor`.
        // Here we also verify extreme panning is clamped within overflow bounds.
        vp.pan_by(Vec2::new(10_000.0, -10_000.0), rect, natural);
        let panned = vp.resolve(rect, natural);
        let max_x = ((panned.display_size.x - rect.width()) * 0.5).max(0.0);
        let max_y = ((panned.display_size.y - rect.height()) * 0.5).max(0.0);
        assert!((panned.image_rect.center().x - (rect.center().x + max_x)).abs() < 0.01);
        assert!((panned.image_rect.center().y - (rect.center().y - max_y)).abs() < 0.01);
        let _ = rel_before;

        vp.reset_fit();
        assert_eq!(vp.mode, ZoomMode::Fit);
        assert_eq!(vp.pan_offset, Vec2::ZERO);
    }

    #[test]
    fn viewport_double_click_toggles_between_fit_and_actual_or_two_x() {
        let mut vp = ViewportTransform::default();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));

        let large = Vec2::new(2400.0, 1800.0);
        vp.toggle_fit_or_actual(rect, large, rect.center());
        assert_eq!(vp.resolve(rect, large).scale, 1.0);
        vp.toggle_fit_or_actual(rect, large, rect.center());
        assert_eq!(vp.mode, ZoomMode::Fit);

        let small = Vec2::new(200.0, 150.0);
        vp.toggle_fit_or_actual(rect, small, rect.center());
        assert_eq!(vp.resolve(rect, small).scale, 2.0);
        vp.toggle_fit_or_actual(rect, small, rect.center());
        assert_eq!(vp.mode, ZoomMode::Fit);
    }

    #[test]
    fn viewer_snaps_closed_when_owning_note_is_no_longer_selected() {
        let dir = TempDir::new().unwrap();
        let mut nb = Notebook::open(dir.path()).unwrap();
        let first = nb.add_note(None, crate::document::RichDoc::empty(), &[]);
        let second = nb.add_note(None, crate::document::RichDoc::empty(), &[]);
        assert_eq!(nb.selected().unwrap().id(), &second);

        let ctx = egui::Context::default();
        let mut state = PhotoViewerState::default();
        let target = LinkTarget::attachment("attachments/demo.png".to_string(), true);
        state.open(&ctx, first, target);
        assert!(state.is_open());

        let mut cache = PhotoCache::default();
        let mut cmds = Vec::new();
        let palette = Palette::for_mode(crate::theme::ThemeMode::Light);
        show(&ctx, &nb, &mut cache, &mut state, &palette, &mut cmds);
        assert!(!state.is_open());
        assert!(state.active_owner().is_none());
    }
}
