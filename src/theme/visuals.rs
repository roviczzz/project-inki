use super::{geist_mono_family, title_family, Appearance, Palette, ThemeMode};
use egui::epaint::PathShape;
use egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Margin, Pos2, Rect, Sense, Stroke,
    StrokeKind, TextStyle, Vec2, Visuals,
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

fn effective_duration(ctx: &Context, base_secs: f32) -> f32 {
    if ctx.style().animation_time == 0.0 {
        0.0
    } else {
        base_secs
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let mix = |x: u8, y: u8| -> u8 {
        (f32::from(x) + (f32::from(y) - f32::from(x)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

fn lerp_stroke(a: Stroke, b: Stroke, t: f32) -> Stroke {
    let t = t.clamp(0.0, 1.0);
    Stroke::new(
        a.width + (b.width - a.width) * t,
        lerp_color(a.color, b.color, t),
    )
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
        let duration = effective_duration(ctx, Self::DURATION_SECS);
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

    pub fn slide_x(&self, offset_px: f32) -> f32 {
        (1.0 - self.progress) * offset_px
    }

    pub fn frame(&self, base: egui::Frame, fill: Color32, stroke: Stroke) -> egui::Frame {
        let mut frame = base
            .fill(fill.gamma_multiply(self.progress))
            .stroke(Stroke::new(
                stroke.width,
                stroke.color.gamma_multiply(self.progress),
            ));
        frame.shadow.color = frame.shadow.color.gamma_multiply(self.progress);
        frame
    }

    pub fn apply_fade_opacity(&self, ui: &mut egui::Ui) {
        ui.multiply_opacity(self.progress);
    }

    pub fn apply_content_opacity(&self, ui: &mut egui::Ui) {
        ui.multiply_opacity(self.progress);
        if !self.interactive {
            ui.disable();
        }
    }

    pub fn show_header(ui: &mut egui::Ui, title: &str) {
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new(title).size(16.0).strong());
        });
        ui.add_space(4.0);
        ui.separator();
        ui.add_space(6.0);
    }
}

/// Decaying horizontal impulse shake for modal validation or authentication errors.
#[derive(Debug, Clone, Copy)]
pub struct ImpulseShake {
    pub offset_x: f32,
    pub active: bool,
}

impl ImpulseShake {
    const DURATION_SECS: f32 = 0.28;
    const AMPLITUDE_PX: f32 = 6.0;
    const CYCLES: f32 = 3.0;

    pub fn trigger(ctx: &Context, id: egui::Id) {
        if effective_duration(ctx, Self::DURATION_SECS) == 0.0 {
            return;
        }
        let now = ctx.input(|i| i.time);
        ctx.memory_mut(|m| m.data.insert_temp(id, now));
        ctx.request_repaint();
    }

    pub fn clear(ctx: &Context, id: egui::Id) {
        ctx.memory_mut(|m| m.data.remove::<f64>(id));
    }

    pub fn begin(ctx: &Context, id: egui::Id) -> Self {
        let duration = effective_duration(ctx, Self::DURATION_SECS);
        if duration == 0.0 {
            Self::clear(ctx, id);
            return Self {
                offset_x: 0.0,
                active: false,
            };
        }

        let Some(t0) = ctx.memory(|m| m.data.get_temp::<f64>(id)) else {
            return Self {
                offset_x: 0.0,
                active: false,
            };
        };

        let now = ctx.input(|i| i.time);
        let elapsed = (now - t0).max(0.0) as f32;
        if elapsed >= duration {
            Self::clear(ctx, id);
            return Self {
                offset_x: 0.0,
                active: false,
            };
        }

        let t = (elapsed / duration).clamp(0.0, 1.0);
        let decay = (1.0 - t).powi(2);
        let offset_x =
            (t * std::f32::consts::TAU * Self::CYCLES).sin() * Self::AMPLITUDE_PX * decay;
        ctx.request_repaint();
        Self {
            offset_x,
            active: true,
        }
    }
}

#[derive(Clone, Copy)]
struct PageAnimState {
    current_key: egui::Id,
    started_at: Option<f64>,
}

/// Subtle fade + vertical settle triggered whenever a page key changes after initial mount.
#[derive(Debug, Clone, Copy)]
pub struct PageTransition {
    pub progress: f32,
}

impl PageTransition {
    const DURATION_SECS: f32 = 0.14;
    const MIN_OPACITY: f32 = 0.35;

    pub fn begin<K: std::hash::Hash>(ctx: &Context, scope_id: egui::Id, page_key: &K) -> Self {
        let key_id = egui::Id::new(page_key);
        let duration = effective_duration(ctx, Self::DURATION_SECS);
        if duration == 0.0 {
            ctx.memory_mut(|m| {
                m.data.insert_temp(
                    scope_id,
                    PageAnimState {
                        current_key: key_id,
                        started_at: None,
                    },
                );
            });
            return Self { progress: 1.0 };
        }

        let now = ctx.input(|i| i.time);
        let prev = ctx.memory(|m| m.data.get_temp::<PageAnimState>(scope_id));
        match prev {
            None => {
                ctx.memory_mut(|m| {
                    m.data.insert_temp(
                        scope_id,
                        PageAnimState {
                            current_key: key_id,
                            started_at: None,
                        },
                    );
                });
                Self { progress: 1.0 }
            }
            Some(state) if state.current_key != key_id => {
                ctx.memory_mut(|m| {
                    m.data.insert_temp(
                        scope_id,
                        PageAnimState {
                            current_key: key_id,
                            started_at: Some(now),
                        },
                    );
                });
                ctx.request_repaint();
                Self { progress: 0.0 }
            }
            Some(PageAnimState {
                started_at: Some(t0),
                ..
            }) => {
                let elapsed = (now - t0).max(0.0) as f32;
                if elapsed >= duration {
                    ctx.memory_mut(|m| {
                        m.data.insert_temp(
                            scope_id,
                            PageAnimState {
                                current_key: key_id,
                                started_at: None,
                            },
                        );
                    });
                    Self { progress: 1.0 }
                } else {
                    ctx.request_repaint();
                    Self {
                        progress: egui::emath::easing::cubic_out(
                            (elapsed / duration).clamp(0.0, 1.0),
                        ),
                    }
                }
            }
            Some(PageAnimState {
                started_at: None, ..
            }) => Self { progress: 1.0 },
        }
    }

    pub fn slide_y(self, offset_px: f32) -> f32 {
        (1.0 - self.progress) * offset_px
    }

    pub fn opacity(self) -> f32 {
        Self::MIN_OPACITY + (1.0 - Self::MIN_OPACITY) * self.progress
    }

    pub fn apply_opacity(self, ui: &mut egui::Ui) {
        ui.multiply_opacity(self.opacity());
    }
}

/// Resolved paint tokens for one frame of a card, tile, or command palette row.
#[derive(Debug, Clone, Copy)]
pub struct SurfaceFrame {
    pub fill: Color32,
    pub stroke: Stroke,
    pub fg: Color32,
}

/// Target appearance across rest, hover, active/selected, and click-pulse states.
#[derive(Debug, Clone, Copy)]
pub struct SurfaceStyle {
    pub rest_fill: Color32,
    pub hover_fill: Color32,
    pub active_fill: Color32,
    pub rest_stroke: Stroke,
    pub hover_stroke: Stroke,
    pub active_stroke: Stroke,
    pub rest_fg: Color32,
    pub active_fg: Color32,
    pub pulse_fill: Color32,
    pub pulse_stroke: Stroke,
}

impl SurfaceStyle {
    /// Sidebar note cards: neutral card -> muted hover -> `accent` selected (background only).
    pub fn note_card(palette: &Palette) -> Self {
        Self {
            rest_fill: palette.card,
            hover_fill: palette.muted,
            active_fill: palette.accent,
            rest_stroke: Stroke::new(1.0_f32, palette.border),
            hover_stroke: Stroke::new(1.0_f32, palette.ring),
            active_stroke: Stroke::new(1.0_f32, palette.border),
            rest_fg: palette.foreground,
            active_fg: palette.foreground,
            pulse_fill: palette.brand_accent.gamma_multiply(0.24),
            pulse_stroke: Stroke::new(1.5_f32, palette.brand_accent),
        }
    }

    /// Folder tiles, settings footer card, and settings section nav items.
    pub fn nav_tile(palette: &Palette) -> Self {
        Self {
            rest_fill: Color32::TRANSPARENT,
            hover_fill: palette.muted,
            active_fill: palette.accent,
            rest_stroke: Stroke::NONE,
            hover_stroke: Stroke::new(1.0_f32, palette.border),
            active_stroke: Stroke::new(1.0_f32, palette.ring),
            rest_fg: palette.muted_foreground,
            active_fg: palette.foreground,
            pulse_fill: palette.brand_accent_tint(),
            pulse_stroke: Stroke::new(1.0_f32, palette.brand_accent.gamma_multiply(0.75)),
        }
    }

    /// Command palette entry rows: transparent -> muted hover -> accent selected -> coral confirm pulse.
    pub fn palette_row(palette: &Palette) -> Self {
        Self {
            rest_fill: Color32::TRANSPARENT,
            hover_fill: palette.muted.gamma_multiply(0.7),
            active_fill: palette.accent,
            rest_stroke: Stroke::NONE,
            hover_stroke: Stroke::NONE,
            active_stroke: Stroke::NONE,
            rest_fg: palette.foreground,
            active_fg: palette.foreground,
            pulse_fill: palette.brand_accent_tint(),
            pulse_stroke: Stroke::new(1.0_f32, palette.brand_accent.gamma_multiply(0.7)),
        }
    }
}

/// Coordinates hover, selection, and decaying click-pulse transitions for interactive surfaces.
#[derive(Debug, Clone, Copy)]
pub struct SurfaceTransition {
    pub hover: f32,
    pub active: f32,
    pub pulse: f32,
}

impl SurfaceTransition {
    const HOVER_SECS: f32 = 0.09;
    const ACTIVE_SECS: f32 = 0.14;
    const PULSE_SECS: f32 = 0.18;

    pub fn begin(ctx: &Context, id: egui::Id, active: bool, hovered: bool) -> Self {
        let hover = ctx.animate_bool_with_time_and_easing(
            id.with("hover"),
            hovered,
            effective_duration(ctx, Self::HOVER_SECS),
            egui::emath::easing::cubic_out,
        );
        let active = ctx.animate_bool_with_time_and_easing(
            id.with("active"),
            active,
            effective_duration(ctx, Self::ACTIVE_SECS),
            egui::emath::easing::cubic_out,
        );
        let pulse_id = id.with("pulse");
        let pulse_dur = effective_duration(ctx, Self::PULSE_SECS);
        let pulse = if pulse_dur == 0.0 {
            ctx.memory_mut(|m| m.data.remove::<f64>(pulse_id));
            0.0
        } else if let Some(t0) = ctx.memory(|m| m.data.get_temp::<f64>(pulse_id)) {
            let now = ctx.input(|i| i.time);
            let elapsed = (now - t0).max(0.0) as f32;
            if elapsed >= pulse_dur {
                ctx.memory_mut(|m| m.data.remove::<f64>(pulse_id));
                0.0
            } else {
                ctx.request_repaint();
                1.0 - egui::emath::easing::cubic_out((elapsed / pulse_dur).clamp(0.0, 1.0))
            }
        } else {
            0.0
        };
        Self {
            hover,
            active,
            pulse,
        }
    }

    pub fn pulse(ctx: &Context, id: egui::Id) {
        if effective_duration(ctx, Self::PULSE_SECS) == 0.0 {
            return;
        }
        let now = ctx.input(|i| i.time);
        ctx.memory_mut(|m| m.data.insert_temp(id.with("pulse"), now));
        ctx.request_repaint();
    }

    pub fn resolve(self, style: &SurfaceStyle) -> SurfaceFrame {
        let base_fill = lerp_color(style.rest_fill, style.hover_fill, self.hover);
        let sel_fill = lerp_color(base_fill, style.active_fill, self.active);
        let fill = lerp_color(sel_fill, style.pulse_fill, self.pulse);

        let base_stroke = lerp_stroke(style.rest_stroke, style.hover_stroke, self.hover);
        let sel_stroke = lerp_stroke(base_stroke, style.active_stroke, self.active);
        let stroke = lerp_stroke(sel_stroke, style.pulse_stroke, self.pulse);

        let fg = lerp_color(style.rest_fg, style.active_fg, self.hover.max(self.active));
        SurfaceFrame { fill, stroke, fg }
    }
}

/// Renders a high-emphasis primary CTA button using `palette.brand_accent` (`#f86262`).
pub fn primary_button(
    ui: &mut egui::Ui,
    label: impl Into<egui::WidgetText>,
    palette: &Palette,
) -> egui::Response {
    let text: egui::WidgetText = label.into();
    let rich = egui::RichText::new(text.text())
        .family(super::semibold_family())
        .color(palette.brand_accent_foreground);
    let prev = ui.visuals().widgets.clone();
    {
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.weak_bg_fill = palette.brand_accent;
        w.inactive.bg_fill = palette.brand_accent;
        w.inactive.bg_stroke = Stroke::new(1.0_f32, palette.brand_accent);
        w.hovered.weak_bg_fill = palette.brand_accent_hover;
        w.hovered.bg_fill = palette.brand_accent_hover;
        w.hovered.bg_stroke = Stroke::new(1.0_f32, palette.brand_accent_hover);
        w.active.weak_bg_fill = palette.brand_accent_hover;
        w.active.bg_fill = palette.brand_accent_hover;
        w.active.bg_stroke = Stroke::new(1.0_f32, palette.brand_accent_hover);
    }
    let resp = ui.add(egui::Button::new(rich).corner_radius(FrameScale::CONTROL.corner_radius()));
    ui.visuals_mut().widgets = prev;
    clickable_cursor(resp)
}

/// Paints a rounded checkbox with a smooth, reduced-motion-aware fill and checkmark transition.
pub fn paint_animated_checkbox(
    ui: &egui::Ui,
    rect: Rect,
    id: egui::Id,
    checked: bool,
    hovered: bool,
    palette: &Palette,
) {
    let duration = effective_duration(ui.ctx(), 0.14);
    let t = ui.ctx().animate_bool_with_time(id, checked, duration);

    let radius = FrameScale::FLOOR.corner_radius();
    let unchecked_stroke = if hovered {
        palette.foreground
    } else {
        palette.border
    };
    let fill = lerp_color(palette.card, palette.brand_accent, t);
    let stroke_color = lerp_color(unchecked_stroke, palette.brand_accent, t);

    ui.painter().rect(
        rect,
        radius,
        fill,
        Stroke::new(1.5_f32, stroke_color),
        StrokeKind::Inside,
    );

    if t > 0.01 {
        let center = rect.center();
        let base_s = rect.width().min(rect.height()) / 20.0;
        let s = base_s * (0.7 + 0.3 * t);
        let pt = |dx: f32, dy: f32| Pos2::new(center.x + dx * s, center.y + dy * s);
        let check_color = palette.brand_accent_foreground.gamma_multiply(t);
        ui.painter().add(PathShape::line(
            vec![pt(-4.5, 0.3), pt(-1.2, 3.6), pt(4.8, -3.2)],
            Stroke::new(2.0 * base_s, check_color),
        ));
    }
}

/// Renders an animated rounded checkbox with a clickable label in the shared brand-accent style.
pub fn rounded_checkbox(
    ui: &mut egui::Ui,
    checked: &mut bool,
    label: impl Into<egui::WidgetText>,
    palette: &Palette,
) -> egui::Response {
    const BOX_SIZE: f32 = 18.0;
    const GAP: f32 = 8.0;

    let widget_text: egui::WidgetText = label.into();
    let label_str = widget_text.text().to_owned();
    let wrap_width = (ui.available_width() - BOX_SIZE - GAP).max(40.0);
    let galley = widget_text.into_galley(
        ui,
        Some(egui::TextWrapMode::Wrap),
        wrap_width,
        TextStyle::Body,
    );

    let desired_size = Vec2::new(
        BOX_SIZE + GAP + galley.size().x,
        BOX_SIZE.max(galley.size().y).max(20.0),
    );
    let (rect, mut resp) = ui.allocate_exact_size(desired_size, Sense::click());
    if resp.clicked() {
        *checked = !*checked;
        resp.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let box_center = Pos2::new(rect.min.x + BOX_SIZE * 0.5, rect.center().y);
        let box_rect = Rect::from_center_size(box_center, Vec2::splat(BOX_SIZE));
        paint_animated_checkbox(
            ui,
            box_rect,
            resp.id.with("cb-anim"),
            *checked,
            resp.hovered(),
            palette,
        );

        let text_pos = Pos2::new(
            rect.min.x + BOX_SIZE + GAP,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(text_pos, galley, palette.foreground);
    }

    resp.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::Checkbox,
            true,
            *checked,
            label_str.clone(),
        )
    });
    clickable_cursor(resp)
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
            brand_accent: Color32::from_rgb(0xf8, 0x62, 0x62),
            brand_accent_hover: Color32::from_rgb(0xe5, 0x52, 0x52),
            brand_accent_foreground: Color32::WHITE,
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
            brand_accent: Color32::from_rgb(0xf8, 0x62, 0x62),
            brand_accent_hover: Color32::from_rgb(0xe5, 0x52, 0x52),
            brand_accent_foreground: Color32::WHITE,
            primary: Color32::from_rgb(0x18, 0x18, 0x1b),
            primary_foreground: Color32::from_rgb(0xfa, 0xfa, 0xfa),
            destructive: Color32::from_rgb(0xdc, 0x26, 0x26),
            border: Color32::from_rgb(0xe4, 0xe4, 0xe7),
            ring: Color32::from_rgb(0xa1, 0xa1, 0xaa),
        },
    }
}

/// Drop-shadow specification structurally constrained to `[0, 0]` offset.
///
/// No `offset` field exists, so off-center context-menu shadows are unrepresentable.
/// `blur` stays below ~30pt (the 1-row folder Color submenu height) so `epaint`'s
/// tessellator never clamps the penumbra asymmetrically.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CenteredShadow {
    blur: u8,
    spread: u8,
    alpha: u8,
}

impl CenteredShadow {
    const fn context_menu(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self {
                blur: 14,
                spread: 1,
                alpha: 32,
            },
            ThemeMode::Dark => Self {
                blur: 16,
                spread: 2,
                alpha: 112,
            },
        }
    }

    const fn into_egui(self) -> egui::Shadow {
        egui::Shadow {
            offset: [0, 0],
            blur: self.blur,
            spread: self.spread,
            color: Color32::from_black_alpha(self.alpha),
        }
    }
}

/// Comfortable interior margin for popup and context menus.
pub const MENU_MARGIN: Margin = Margin::symmetric(8, 8);

/// Padding between a popup/context menu option container (hover highlight) and its label.
/// Overrides `egui::menu::menu_style`'s tight `(2.0, 0.0)` default.
pub const MENU_ITEM_PADDING: egui::Vec2 = egui::vec2(8.0, 4.0);

/// Applies [`MENU_ITEM_PADDING`] inside a popup or context menu `Ui`.
pub fn apply_menu_item_padding(ui: &mut egui::Ui) {
    ui.spacing_mut().button_padding = MENU_ITEM_PADDING;
}

/// Opens a context menu on `response` with [`MENU_ITEM_PADDING`] applied.
pub fn context_menu(
    response: &egui::Response,
    add_contents: impl FnOnce(&mut egui::Ui),
) -> Option<egui::InnerResponse<()>> {
    response.context_menu(|ui| {
        apply_menu_item_padding(ui);
        add_contents(ui);
    })
}

/// Opens a submenu button with [`MENU_ITEM_PADDING`] applied inside its popup.
pub fn submenu_button<R>(
    ui: &mut egui::Ui,
    title: impl Into<egui::WidgetText>,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    ui.menu_button(title, |ui| {
        apply_menu_item_padding(ui);
        add_contents(ui)
    })
}

/// Comfortable interior margin for framed single-line text inputs.
pub const TEXT_INPUT_MARGIN: Margin = Margin::symmetric(10, 6);

/// Single-line `TextEdit` with comfortable interior padding for framed inputs.
pub fn text_input<'a>(text: &'a mut dyn egui::TextBuffer) -> egui::TextEdit<'a> {
    egui::TextEdit::singleline(text).margin(TEXT_INPUT_MARGIN)
}

/// Returns the themed frame (popover fill, border stroke, comfortable padding, and
/// centered zero-offset drop shadow) for custom-positioned context menus.
pub fn context_menu_frame(palette: &Palette) -> egui::Frame {
    egui::Frame::NONE
        .fill(palette.popover)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(8, 7))
        .shadow(CenteredShadow::context_menu(palette.mode).into_egui())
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
    visuals.popup_shadow = CenteredShadow::context_menu(appearance.theme).into_egui();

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
        style.spacing.button_padding = egui::vec2(10.0, 6.0);
        style.spacing.item_spacing = egui::vec2(6.0, 6.0);
        style.spacing.interact_size = egui::vec2(28.0, 26.0);
        style.spacing.menu_margin = MENU_MARGIN;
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

    #[test]
    fn page_transition_settles_on_mount_and_animates_on_key_change() {
        let scope = egui::Id::new("test-page-anim");
        let ctx = Context::default();
        crate::theme::configure_egui(
            &ctx,
            Appearance {
                theme: ThemeMode::Light,
                reduced_motion: false,
            },
        );

        let _ = ctx.run(
            egui::RawInput {
                time: Some(0.0),
                ..Default::default()
            },
            |ctx| {
                let p = PageTransition::begin(ctx, scope, &"note-1");
                assert!((p.progress - 1.0).abs() < 1e-5);
                assert!((p.opacity() - 1.0).abs() < 1e-5);
                assert!(p.slide_y(6.0).abs() < 1e-5);
            },
        );

        let _ = ctx.run(
            egui::RawInput {
                time: Some(0.05),
                ..Default::default()
            },
            |ctx| {
                let p = PageTransition::begin(ctx, scope, &"note-2");
                assert!(p.progress.abs() < 1e-5);
                assert!((p.opacity() - PageTransition::MIN_OPACITY).abs() < 1e-5);
                assert!((p.slide_y(6.0) - 6.0).abs() < 1e-5);
            },
        );

        let _ = ctx.run(
            egui::RawInput {
                time: Some(0.12),
                ..Default::default()
            },
            |ctx| {
                let p = PageTransition::begin(ctx, scope, &"note-2");
                assert!(p.progress > 0.0 && p.progress < 1.0);
            },
        );

        let _ = ctx.run(
            egui::RawInput {
                time: Some(0.30),
                ..Default::default()
            },
            |ctx| {
                let p = PageTransition::begin(ctx, scope, &"note-2");
                assert!((p.progress - 1.0).abs() < 1e-5);
            },
        );
    }

    #[test]
    fn surface_transition_respects_reduced_motion_and_decays_pulse() {
        let id = egui::Id::new("test-surface-anim");
        let reduced = Context::default();
        apply_visuals(
            &reduced,
            Appearance {
                theme: ThemeMode::Light,
                reduced_motion: true,
            },
        );
        SurfaceTransition::pulse(&reduced, id);
        let s = SurfaceTransition::begin(&reduced, id, true, false);
        assert_eq!(s.active, 1.0);
        assert_eq!(s.pulse, 0.0);

        let anim = Context::default();
        crate::theme::configure_egui(
            &anim,
            Appearance {
                theme: ThemeMode::Light,
                reduced_motion: false,
            },
        );
        let _ = anim.run(
            egui::RawInput {
                time: Some(1.0),
                ..Default::default()
            },
            |ctx| {
                SurfaceTransition::pulse(ctx, id);
                let s = SurfaceTransition::begin(ctx, id, false, false);
                assert!((s.pulse - 1.0).abs() < 1e-5);
            },
        );
        let _ = anim.run(
            egui::RawInput {
                time: Some(1.09),
                ..Default::default()
            },
            |ctx| {
                let s = SurfaceTransition::begin(ctx, id, false, false);
                assert!(s.pulse > 0.0 && s.pulse < 1.0);
            },
        );
        let _ = anim.run(
            egui::RawInput {
                time: Some(1.30),
                ..Default::default()
            },
            |ctx| {
                let s = SurfaceTransition::begin(ctx, id, false, false);
                assert_eq!(s.pulse, 0.0);
            },
        );
    }

    #[test]
    fn popup_shadow_is_centered_with_zero_offset_for_both_themes() {
        for mode in ThemeMode::ALL {
            let ctx = Context::default();
            apply_visuals(
                &ctx,
                Appearance {
                    theme: mode,
                    reduced_motion: false,
                },
            );
            let shadow = ctx.style().visuals.popup_shadow;
            assert_eq!(shadow.offset, [0, 0]);
            assert!(shadow.blur > 0 && shadow.blur < 28);
            assert!(shadow.color.a() > 0);
            let m = shadow.margin();
            assert_eq!(m.left, m.right);
            assert_eq!(m.top, m.bottom);
        }
    }

    #[test]
    fn context_menu_frame_shares_centered_shadow_with_popup_visuals() {
        for mode in ThemeMode::ALL {
            let ctx = Context::default();
            apply_visuals(
                &ctx,
                Appearance {
                    theme: mode,
                    reduced_motion: false,
                },
            );
            let palette = Palette::for_mode(mode);
            let frame = context_menu_frame(&palette);
            assert_eq!(frame.shadow, ctx.style().visuals.popup_shadow);
            assert_eq!(frame.fill, palette.popover);
            assert_eq!(frame.stroke, Stroke::new(1.0_f32, palette.border));
        }
    }

    #[test]
    fn context_menu_and_input_padding_tokens_are_applied() {
        let ctx = Context::default();
        apply_visuals(&ctx, Appearance::default());
        let spacing = &ctx.style().spacing;
        assert_eq!(spacing.button_padding, egui::vec2(10.0, 6.0));
        assert_eq!(spacing.menu_margin, MENU_MARGIN);

        let palette = Palette::for_mode(ThemeMode::Dark);
        let frame = context_menu_frame(&palette);
        assert_eq!(frame.inner_margin, Margin::symmetric(8, 7));
    }

    #[test]
    fn menu_item_padding_overrides_egui_menu_style_default() {
        let ctx = Context::default();
        let mut observed = egui::Vec2::ZERO;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.spacing_mut().button_padding = egui::vec2(2.0, 0.0);
                apply_menu_item_padding(ui);
                observed = ui.spacing().button_padding;
            });
        });
        assert_eq!(observed, MENU_ITEM_PADDING);
        assert!(observed.x > 2.0);
        assert!(observed.y > 0.0);
    }

    #[test]
    fn impulse_shake_oscillates_decays_and_respects_reduced_motion() {
        let id = egui::Id::new("test-impulse-shake");

        let reduced = Context::default();
        crate::theme::configure_egui(
            &reduced,
            Appearance {
                theme: ThemeMode::Light,
                reduced_motion: true,
            },
        );
        let _ = reduced.run(
            egui::RawInput {
                time: Some(1.0),
                ..Default::default()
            },
            |ctx| {
                ImpulseShake::trigger(ctx, id);
                let shake = ImpulseShake::begin(ctx, id);
                assert!(!shake.active);
                assert_eq!(shake.offset_x, 0.0);
            },
        );

        let anim = Context::default();
        crate::theme::configure_egui(
            &anim,
            Appearance {
                theme: ThemeMode::Light,
                reduced_motion: false,
            },
        );
        let _ = anim.run(
            egui::RawInput {
                time: Some(2.0),
                ..Default::default()
            },
            |ctx| {
                let idle = ImpulseShake::begin(ctx, id);
                assert!(!idle.active);
                assert_eq!(idle.offset_x, 0.0);
                ImpulseShake::trigger(ctx, id);
            },
        );
        let _ = anim.run(
            egui::RawInput {
                time: Some(2.0 + 0.28 / 12.0),
                ..Default::default()
            },
            |ctx| {
                let shake = ImpulseShake::begin(ctx, id);
                assert!(shake.active);
                assert!(shake.offset_x.abs() > 0.5 && shake.offset_x.abs() <= 6.0);
            },
        );
        let _ = anim.run(
            egui::RawInput {
                time: Some(2.35),
                ..Default::default()
            },
            |ctx| {
                let done = ImpulseShake::begin(ctx, id);
                assert!(!done.active);
                assert_eq!(done.offset_x, 0.0);
            },
        );
    }
}
