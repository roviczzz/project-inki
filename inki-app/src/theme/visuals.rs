use super::{geist_mono_family, title_family, Appearance, Palette, ThemeMode};
use egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Margin, Stroke, TextStyle, Visuals,
};

/// Concentric corner-radius scale modeled on Ariakit `ak-frame`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameScale {
    pub radius: u8,
}

impl FrameScale {
    pub const FLOOR: Self = Self::new(4);
    pub const CONTROL: Self = Self::new(6);
    pub const SURFACE: Self = Self::new(10);
    pub const MODAL: Self = Self::new(16);

    pub const fn new(radius: u8) -> Self {
        Self { radius }
    }

    pub const fn inset(self, padding: u8) -> Self {
        Self {
            radius: self.radius.saturating_sub(padding),
        }
    }

    pub const fn inset_floored(self, padding: u8, floor: u8) -> Self {
        let next = self.radius.saturating_sub(padding);
        Self {
            radius: if next < floor { floor } else { next },
        }
    }

    pub const fn wrap(self, padding: u8) -> Self {
        Self {
            radius: self.radius.saturating_add(padding),
        }
    }

    pub const fn corner_radius(self) -> CornerRadius {
        CornerRadius::same(self.radius)
    }

    pub fn container(self, padding: u8) -> (egui::Frame, Self) {
        let clamped_margin = padding.min(i8::MAX as u8) as i8;
        let frame = egui::Frame::NONE
            .corner_radius(self.corner_radius())
            .inner_margin(Margin::same(clamped_margin));
        (frame, self.inset(padding))
    }
}

/// Sets the pointing-hand hover cursor on custom interactable widgets.
pub fn clickable_cursor(response: egui::Response) -> egui::Response {
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Coordinates subtle fade and vertical slide transitions for modal overlays.
#[derive(Debug, Clone, Copy)]
pub struct ModalTransition {
    pub progress: f32,
    pub interactive: bool,
}

impl ModalTransition {
    const DURATION_SECS: f32 = 0.16;

    pub fn begin(ctx: &Context, id: egui::Id, open: bool) -> Option<Self> {
        let duration = if ctx.style().animation_time == 0.0 {
            0.0
        } else {
            Self::DURATION_SECS
        };
        let progress = ctx.animate_bool_with_time_and_easing(
            id,
            open,
            duration,
            egui::emath::easing::cubic_out,
        );
        if !open && progress <= 0.001 {
            return None;
        }
        Some(Self {
            progress,
            interactive: open,
        })
    }

    pub fn scrim_alpha(&self, max_alpha: u8) -> u8 {
        (f32::from(max_alpha) * self.progress)
            .round()
            .clamp(0.0, 255.0) as u8
    }

    pub fn slide_y(&self, offset_px: f32) -> f32 {
        (1.0 - self.progress) * offset_px
    }

    pub fn frame(&self, base: egui::Frame, fill: Color32, stroke: Stroke) -> egui::Frame {
        base.fill(fill.gamma_multiply(self.progress))
            .stroke(Stroke::new(
                stroke.width,
                stroke.color.gamma_multiply(self.progress),
            ))
    }

    pub fn apply_content_opacity(&self, ui: &mut egui::Ui) {
        ui.multiply_opacity(self.progress);
        if !self.interactive {
            ui.disable();
        }
    }
}

/// Renders an `egui::Checkbox` with a 4px floor radius so 14-16px boxes stay rounded squares rather than circles.
pub fn rounded_checkbox(
    ui: &mut egui::Ui,
    checked: &mut bool,
    label: impl Into<egui::WidgetText>,
) -> egui::Response {
    let prev = {
        let w = &ui.visuals().widgets;
        [
            w.noninteractive.corner_radius,
            w.inactive.corner_radius,
            w.hovered.corner_radius,
            w.active.corner_radius,
            w.open.corner_radius,
        ]
    };
    set_widget_corner_radius(
        &mut ui.visuals_mut().widgets,
        FrameScale::FLOOR.corner_radius(),
    );
    let resp = ui.checkbox(checked, label);
    let w = &mut ui.visuals_mut().widgets;
    w.noninteractive.corner_radius = prev[0];
    w.inactive.corner_radius = prev[1];
    w.hovered.corner_radius = prev[2];
    w.active.corner_radius = prev[3];
    w.open.corner_radius = prev[4];
    resp
}

fn set_widget_corner_radius(widgets: &mut egui::style::Widgets, radius: CornerRadius) {
    for w in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        w.corner_radius = radius;
    }
}

pub(super) const fn palette_for(mode: ThemeMode) -> Palette {
    match mode {
        ThemeMode::Dark => Palette {
            mode,
            background: Color32::from_rgb(0x14, 0x14, 0x16),
            foreground: Color32::from_rgb(0xf4, 0xf4, 0xf5),
            sidebar: Color32::from_rgb(0x18, 0x18, 0x1b),
            card: Color32::from_rgb(0x1e, 0x1e, 0x22),
            popover: Color32::from_rgb(0x20, 0x20, 0x25),
            muted: Color32::from_rgb(0x27, 0x27, 0x2a),
            muted_foreground: Color32::from_rgb(0xa1, 0xa1, 0xaa),
            accent: Color32::from_rgb(0x2e, 0x2e, 0x34),
            primary: Color32::from_rgb(0xf4, 0xf4, 0xf5),
            primary_foreground: Color32::from_rgb(0x14, 0x14, 0x16),
            destructive: Color32::from_rgb(0xef, 0x44, 0x44),
            border: Color32::from_rgb(0x2e, 0x2e, 0x33),
            ring: Color32::from_rgb(0x71, 0x71, 0x7a),
        },
        ThemeMode::Light => Palette {
            mode,
            background: Color32::from_rgb(0xff, 0xff, 0xff),
            foreground: Color32::from_rgb(0x18, 0x18, 0x1b),
            sidebar: Color32::from_rgb(0xf8, 0xf8, 0xfa),
            card: Color32::from_rgb(0xff, 0xff, 0xff),
            popover: Color32::from_rgb(0xff, 0xff, 0xff),
            muted: Color32::from_rgb(0xf4, 0xf4, 0xf5),
            muted_foreground: Color32::from_rgb(0x71, 0x71, 0x7a),
            accent: Color32::from_rgb(0xf1, 0xf1, 0xf4),
            primary: Color32::from_rgb(0x18, 0x18, 0x1b),
            primary_foreground: Color32::from_rgb(0xfa, 0xfa, 0xfa),
            destructive: Color32::from_rgb(0xdc, 0x26, 0x26),
            border: Color32::from_rgb(0xe4, 0xe4, 0xe7),
            ring: Color32::from_rgb(0xa1, 0xa1, 0xaa),
        },
    }
}

pub(super) fn apply_visuals(ctx: &Context, appearance: Appearance) {
    let p = palette_for(appearance.theme);
    let mut visuals = match appearance.theme {
        ThemeMode::Dark => Visuals::dark(),
        ThemeMode::Light => Visuals::light(),
    };

    visuals.panel_fill = p.background;
    visuals.window_fill = p.popover;
    visuals.extreme_bg_color = p.background;
    visuals.faint_bg_color = p.muted;
    visuals.override_text_color = Some(p.foreground);

    visuals.window_stroke = Stroke::new(1.0_f32, p.border);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(12);

    let control_radius = FrameScale::CONTROL.corner_radius();
    for w in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        w.corner_radius = control_radius;
        // Disable egui's default 1px hover/active stroke expansion to preserve exact concentric padding.
        w.expansion = 0.0;
    }

    visuals.widgets.noninteractive.bg_fill = p.card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.foreground);

    visuals.widgets.inactive.bg_fill = p.muted;
    visuals.widgets.inactive.weak_bg_fill = p.muted;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.foreground);

    visuals.widgets.hovered.bg_fill = p.accent;
    visuals.widgets.hovered.weak_bg_fill = p.accent;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.ring);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.foreground);

    visuals.widgets.active.bg_fill = p.accent;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.ring);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.foreground);

    visuals.widgets.open.bg_fill = p.accent;
    visuals.widgets.open.weak_bg_fill = p.accent;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.ring);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.foreground);

    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0x3b, 0x82, 0xf6, 0x55);
    visuals.selection.stroke = Stroke::new(1.0_f32, p.ring);
    visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);

    ctx.style_mut(|style| {
        style.visuals = visuals;
        style.animation_time = if appearance.reduced_motion {
            0.0
        } else {
            1.0 / 12.0
        };
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::new(22.0, title_family()));
        style
            .text_styles
            .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(13.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(11.5, FontFamily::Proportional),
        );
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::new(13.0, geist_mono_family()));
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
        style.spacing.item_spacing = egui::vec2(6.0, 6.0);
        style.spacing.interact_size = egui::vec2(28.0, 26.0);
        style.spacing.menu_margin = Margin::same(6);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_visuals_sets_pointing_hand_interact_cursor() {
        let ctx = Context::default();
        apply_visuals(&ctx, Appearance::default());
        assert_eq!(
            ctx.style().visuals.interact_cursor,
            Some(egui::CursorIcon::PointingHand)
        );
    }

    #[test]
    fn modal_transition_helpers_scale_alpha_offset_and_frame() {
        let t0 = ModalTransition {
            progress: 0.0,
            interactive: false,
        };
        assert_eq!(t0.scrim_alpha(120), 0);
        assert!((t0.slide_y(10.0) - 10.0).abs() < 1e-5);

        let t_half = ModalTransition {
            progress: 0.5,
            interactive: true,
        };
        assert_eq!(t_half.scrim_alpha(120), 60);
        assert!((t_half.slide_y(10.0) - 5.0).abs() < 1e-5);

        let fill = Color32::from_rgba_unmultiplied(200, 100, 50, 255);
        let stroke = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(100, 150, 200, 255));
        let framed = t0.frame(egui::Frame::NONE, fill, stroke);
        assert_eq!(framed.fill.a(), 0);
        assert_eq!(framed.stroke.color.a(), 0);
        assert_eq!(framed.stroke.width, 1.0);

        let t1 = ModalTransition {
            progress: 1.0,
            interactive: true,
        };
        assert_eq!(t1.scrim_alpha(120), 120);
        assert!(t1.slide_y(10.0).abs() < 1e-5);
        let framed_full = t1.frame(egui::Frame::NONE, fill, stroke);
        assert_eq!(framed_full.fill, fill);
        assert_eq!(framed_full.stroke, stroke);
    }

    #[test]
    fn modal_transition_begin_respects_reduced_motion_and_animates() {
        let id = egui::Id::new("test-modal-anim");

        let reduced_ctx = Context::default();
        apply_visuals(
            &reduced_ctx,
            Appearance {
                theme: ThemeMode::Light,
                reduced_motion: true,
            },
        );
        assert!(ModalTransition::begin(&reduced_ctx, id, false).is_none());
        let open_now = ModalTransition::begin(&reduced_ctx, id, true)
            .expect("reduced motion open should be immediately visible");
        assert_eq!(open_now.progress, 1.0);
        assert!(open_now.interactive);
        assert!(ModalTransition::begin(&reduced_ctx, id, false).is_none());

        let anim_ctx = Context::default();
        crate::theme::configure_egui(
            &anim_ctx,
            Appearance {
                theme: ThemeMode::Light,
                reduced_motion: false,
            },
        );
        let _ = anim_ctx.run(
            egui::RawInput {
                time: Some(0.0),
                ..Default::default()
            },
            |ctx| {
                assert!(ModalTransition::begin(ctx, id, false).is_none());
            },
        );
        let _ = anim_ctx.run(
            egui::RawInput {
                time: Some(0.08),
                ..Default::default()
            },
            |ctx| {
                let t = ModalTransition::begin(ctx, id, true).expect("opening modal");
                assert!(t.interactive);
            },
        );
        let _ = anim_ctx.run(
            egui::RawInput {
                time: Some(0.50),
                ..Default::default()
            },
            |ctx| {
                let t = ModalTransition::begin(ctx, id, true).expect("settled open modal");
                assert!((t.progress - 1.0).abs() < 1e-4);
            },
        );
        let _ = anim_ctx.run(
            egui::RawInput {
                time: Some(0.54),
                ..Default::default()
            },
            |ctx| {
                let t = ModalTransition::begin(ctx, id, false)
                    .expect("closing modal stays visible mid-animation");
                assert!(!t.interactive);
                assert!(t.progress > 0.0 && t.progress < 1.0);
            },
        );
        let _ = anim_ctx.run(
            egui::RawInput {
                time: Some(1.0),
                ..Default::default()
            },
            |ctx| {
                assert!(ModalTransition::begin(ctx, id, false).is_none());
            },
        );
    }
}
