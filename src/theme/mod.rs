mod icons;
mod visuals;

pub use icons::{
    icon_button, icon_menu_button, icon_menu_row, icon_menu_row_compact, paint_icon, Icon,
};
pub use visuals::{
    apply_menu_item_padding, clickable_cursor, context_menu, context_menu_frame,
    paint_animated_checkbox, primary_button, rounded_checkbox, submenu_button, text_input,
    FrameScale, ImpulseShake, ModalTransition, PageTransition, SurfaceFrame, SurfaceStyle,
    SurfaceTransition, MENU_ITEM_PADDING, MENU_MARGIN, TEXT_INPUT_MARGIN,
};

use crate::document::FormatCommand;
use crate::notebook::NoteFormat;
use egui::{Color32, Context, FontFamily};
use std::fmt;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemeMode {
    #[default]
    Light,
    Dark,
}

impl ThemeMode {
    pub const ALL: [Self; 2] = [Self::Light, Self::Dark];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    pub const fn toggled(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

/// Display font mode for editor body and headings (UI chrome uses Geist + Instrument Sans).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DisplayFont {
    #[default]
    GeistMono,
    Geist,
}

impl DisplayFont {
    pub fn regular_family(self) -> FontFamily {
        match self {
            Self::GeistMono => geist_mono_family(),
            Self::Geist => FontFamily::Proportional,
        }
    }

    pub fn bold_family(self) -> FontFamily {
        match self {
            Self::GeistMono => geist_mono_bold_family(),
            Self::Geist => title_family(),
        }
    }

    pub fn inline_bold_family(self) -> FontFamily {
        match self {
            Self::GeistMono => geist_mono_semibold_family(),
            Self::Geist => semibold_family(),
        }
    }

    pub fn code_family(self) -> FontFamily {
        match self {
            Self::GeistMono => geist_mono_family(),
            Self::Geist => geist_mono_family(),
        }
    }
}

/// Application font policy: `Auto` uses Geist Mono for Markdown notes and Geist for other formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FontPreference {
    #[default]
    Auto,
    Fixed(DisplayFont),
}

impl FontPreference {
    pub const ALL: [Self; 3] = [
        Self::Auto,
        Self::Fixed(DisplayFont::GeistMono),
        Self::Fixed(DisplayFont::Geist),
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Fixed(DisplayFont::GeistMono) => "Geist Mono",
            Self::Fixed(DisplayFont::Geist) => "Geist Sans",
        }
    }

    pub const fn resolve(self, format: NoteFormat) -> DisplayFont {
        match self {
            Self::Auto => match format {
                NoteFormat::Markdown => DisplayFont::GeistMono,
                NoteFormat::PlainText => DisplayFont::Geist,
            },
            Self::Fixed(font) => font,
        }
    }

    pub fn preview_family(self) -> Option<FontFamily> {
        match self {
            Self::Auto => None,
            Self::Fixed(font) => Some(font.regular_family()),
        }
    }
}

/// Visual appearance applied at the `egui::Context` boundary (UI chrome only; body font is per-editor).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Appearance {
    pub theme: ThemeMode,
    pub reduced_motion: bool,
}

/// Session-only editor body zoom percentage (`50..=200`, step `10`, default `100`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoomLevel(u16);

impl Default for ZoomLevel {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl ZoomLevel {
    pub const MIN: u16 = 50;
    pub const MAX: u16 = 200;
    pub const STEP: u16 = 10;
    pub const DEFAULT: Self = Self(100);

    pub fn from_percent_clamped(percent: u16) -> Self {
        let clamped = percent.clamp(Self::MIN, Self::MAX);
        let snapped = ((clamped + Self::STEP / 2) / Self::STEP) * Self::STEP;
        Self(snapped.clamp(Self::MIN, Self::MAX))
    }

    pub const fn percent(self) -> u16 {
        self.0
    }

    pub fn scale(self) -> f32 {
        f32::from(self.0) / 100.0
    }

    pub fn zoom_in(&mut self) {
        self.0 = (self.0 + Self::STEP).min(Self::MAX);
    }

    pub fn zoom_out(&mut self) {
        self.0 = self.0.saturating_sub(Self::STEP).max(Self::MIN);
    }

    pub fn reset(&mut self) {
        self.0 = 100;
    }

    pub fn reset_to(&mut self, default_zoom: Self) {
        self.0 = default_zoom.0;
    }
}

impl fmt::Display for ZoomLevel {
    /// Formats zoom as a bare percentage (e.g. `"100%"`) without any scope prefix.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}%", self.0)
    }
}

/// Which surface receives zoom shortcuts, scroll-zoom, and toolbar zoom controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum ZoomScope {
    #[default]
    App,
    Editor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoomOp {
    In,
    Out,
    Reset,
}

/// Single owner for session-only App UI zoom (`egui::Context::zoom_factor`) and Editor text zoom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoomState {
    app: ZoomLevel,
    editor: ZoomLevel,
    scope: ZoomScope,
}

impl ZoomState {
    pub const fn new(default_editor_zoom: ZoomLevel) -> Self {
        Self {
            app: ZoomLevel::DEFAULT,
            editor: default_editor_zoom,
            scope: ZoomScope::App,
        }
    }

    pub const fn app_zoom(self) -> ZoomLevel {
        self.app
    }

    pub const fn editor_zoom(self) -> ZoomLevel {
        self.editor
    }

    #[cfg(test)]
    const fn active_scope(self) -> ZoomScope {
        self.scope
    }

    pub fn set_editor_zoom(&mut self, level: ZoomLevel) {
        self.editor = level;
    }

    /// Updates zoom scope at the frame boundary:
    /// `Editor` when body text owns focus, `App` when the user clicks outside the text and zoom bar.
    pub fn update_scope_from_pointer(
        &mut self,
        body_has_focus: bool,
        clicked_outside_editor_and_zoom: bool,
    ) {
        if body_has_focus {
            self.scope = ZoomScope::Editor;
        } else if clicked_outside_editor_and_zoom {
            self.scope = ZoomScope::App;
        }
    }

    /// Applies `op` to whichever zoom target matches `self.scope`; returns `true` if `app` zoom changed.
    pub fn apply_op(&mut self, op: ZoomOp, default_editor_zoom: ZoomLevel) -> bool {
        self.apply_to_scope(self.scope, op, default_editor_zoom)
    }

    /// Explicitly adjusts editor text zoom and pins `self.scope` to `ZoomScope::Editor`.
    /// Used by the ribbon's zoom controls so clicking `-`, `%`, or `+` always zooms the note
    /// regardless of prior focus and keeps subsequent keyboard zoom on the editor.
    pub fn apply_editor_op(&mut self, op: ZoomOp, default_editor_zoom: ZoomLevel) {
        self.scope = ZoomScope::Editor;
        let _ = self.apply_to_scope(ZoomScope::Editor, op, default_editor_zoom);
    }

    fn apply_to_scope(
        &mut self,
        scope: ZoomScope,
        op: ZoomOp,
        default_editor_zoom: ZoomLevel,
    ) -> bool {
        let target = match scope {
            ZoomScope::App => &mut self.app,
            ZoomScope::Editor => &mut self.editor,
        };
        let prev = *target;
        match op {
            ZoomOp::In => target.zoom_in(),
            ZoomOp::Out => target.zoom_out(),
            ZoomOp::Reset => match scope {
                ZoomScope::App => target.reset(),
                ZoomScope::Editor => target.reset_to(default_editor_zoom),
            },
        }
        scope == ZoomScope::App && *target != prev
    }

    /// Converts continuous pinch/`Ctrl+Scroll` `zoom_delta` into discrete 10% `ZoomOp` steps.
    pub fn apply_scroll_delta(
        &mut self,
        zoom_delta: f32,
        accum: &mut f32,
        default_editor_zoom: ZoomLevel,
    ) -> bool {
        if (zoom_delta - 1.0).abs() < f32::EPSILON {
            return false;
        }
        *accum += zoom_delta - 1.0;
        let mut app_changed = false;
        while *accum >= 0.08 {
            *accum -= 0.08;
            app_changed |= self.apply_op(ZoomOp::In, default_editor_zoom);
        }
        while *accum <= -0.08 {
            *accum += 0.08;
            app_changed |= self.apply_op(ZoomOp::Out, default_editor_zoom);
        }
        app_changed
    }

    /// Idempotently syncs `self.app` to `egui::Context::zoom_factor`.
    pub fn sync_to_context(self, ctx: &Context) {
        let desired = self.app.scale();
        if (ctx.zoom_factor() - desired).abs() > 0.001 {
            ctx.set_zoom_factor(desired);
        }
    }
}

/// Color palette converted from Inki's light/dark OKLCH tokens.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub mode: ThemeMode,
    pub background: Color32,
    pub foreground: Color32,
    pub sidebar: Color32,
    pub card: Color32,
    pub popover: Color32,
    pub muted: Color32,
    pub muted_foreground: Color32,
    pub accent: Color32,
    pub brand_accent: Color32,
    pub brand_accent_hover: Color32,
    pub brand_accent_foreground: Color32,
    pub primary: Color32,
    pub primary_foreground: Color32,
    pub destructive: Color32,
    pub border: Color32,
    pub ring: Color32,
}

impl Palette {
    pub const fn for_mode(mode: ThemeMode) -> Self {
        visuals::palette_for(mode)
    }

    pub fn brand_accent_tint(&self) -> Color32 {
        self.brand_accent.gamma_multiply(0.14)
    }

    pub fn folder_swatch(&self, color: Option<crate::notebook::FolderColor>) -> FolderSwatch {
        let Some(c) = color else {
            return FolderSwatch {
                accent: self.muted_foreground,
                fill: self.muted,
                border: self.border,
            };
        };
        let [r, g, b] = c.meta().rgb;
        let base = Color32::from_rgb(r, g, b);
        let (fill_alpha, border_alpha) = match self.mode {
            ThemeMode::Light => (0.14, 0.45),
            ThemeMode::Dark => (0.18, 0.50),
        };
        FolderSwatch {
            accent: base,
            fill: base.gamma_multiply(fill_alpha),
            border: base.gamma_multiply(border_alpha),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FolderSwatch {
    pub accent: Color32,
    pub fill: Color32,
    pub border: Color32,
}

/// Configures `egui` fonts, zoom options, and theme visuals.
pub fn configure_egui(ctx: &Context, appearance: Appearance) {
    register_fonts(ctx);
    ctx.options_mut(|opts| {
        opts.zoom_with_keyboard = false;
    });
    apply_theme(ctx, appearance);
}

fn register_fonts(ctx: &Context) {
    ctx.set_fonts(build_font_definitions());
}

fn build_font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let geist_tweak = egui::FontTweak {
        y_offset_factor: 0.02,
        ..Default::default()
    };
    let mut insert_font = |name: &str, bytes: &'static [u8], tweak: egui::FontTweak| {
        let mut data = egui::FontData::from_static(bytes);
        data.tweak = tweak;
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
    };

    for (name, bytes) in [
        (
            "geist-regular",
            include_bytes!("../../assets/fonts/Geist-Regular.ttf") as &'static [u8],
        ),
        (
            "geist-semibold",
            include_bytes!("../../assets/fonts/Geist-SemiBold.ttf"),
        ),
        (
            "geist-bold",
            include_bytes!("../../assets/fonts/Geist-Bold.ttf"),
        ),
        (
            "geist-mono",
            include_bytes!("../../assets/fonts/GeistMono-Regular.ttf"),
        ),
        (
            "geist-mono-semibold",
            include_bytes!("../../assets/fonts/GeistMono-SemiBold.ttf"),
        ),
        (
            "geist-mono-bold",
            include_bytes!("../../assets/fonts/GeistMono-Bold.ttf"),
        ),
    ] {
        insert_font(name, bytes, geist_tweak);
    }

    for (name, bytes) in [
        (
            "instrument-sans-semibold",
            include_bytes!("../../assets/fonts/InstrumentSans-SemiBold.ttf") as &'static [u8],
        ),
        (
            "instrument-sans-bold",
            include_bytes!("../../assets/fonts/InstrumentSans-Bold.ttf"),
        ),
    ] {
        insert_font(name, bytes, egui::FontTweak::default());
    }

    let fallback_proportional = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "geist-regular".to_owned());

    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "geist-mono".to_owned());

    let mut register_family = |family: FontFamily, primary: &str| {
        let mut list = vec![primary.to_owned()];
        list.extend(fallback_proportional.iter().cloned());
        fonts.families.insert(family, list);
    };

    register_family(semibold_family(), "geist-semibold");
    register_family(bold_family(), "geist-bold");
    register_family(title_family(), "instrument-sans-bold");
    register_family(brand_family(), "instrument-sans-semibold");
    register_family(geist_mono_family(), "geist-mono");
    register_family(geist_mono_semibold_family(), "geist-mono-semibold");
    register_family(geist_mono_bold_family(), "geist-mono-bold");

    fonts
}

pub fn apply_theme(ctx: &Context, appearance: Appearance) {
    visuals::apply_visuals(ctx, appearance);
}

pub const fn format_icon(cmd: FormatCommand) -> Icon {
    icons::from_format_command(cmd)
}

pub fn mono_family() -> FontFamily {
    FontFamily::Monospace
}

pub fn semibold_family() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn title_family() -> FontFamily {
    FontFamily::Name("title".into())
}

pub fn brand_family() -> FontFamily {
    FontFamily::Name("brand".into())
}

pub fn geist_mono_family() -> FontFamily {
    FontFamily::Name("geist-mono".into())
}

pub fn geist_mono_semibold_family() -> FontFamily {
    FontFamily::Name("geist-mono-semibold".into())
}

pub fn geist_mono_bold_family() -> FontFamily {
    FontFamily::Name("geist-mono-bold".into())
}

pub const fn mod_key() -> &'static str {
    if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_preference_resolves_markdown_vs_plain_text() {
        assert_eq!(
            FontPreference::Auto.resolve(NoteFormat::Markdown),
            DisplayFont::GeistMono
        );
        assert_eq!(
            FontPreference::Auto.resolve(NoteFormat::PlainText),
            DisplayFont::Geist
        );
        assert_eq!(
            FontPreference::Fixed(DisplayFont::Geist).resolve(NoteFormat::Markdown),
            DisplayFont::Geist
        );
        assert_eq!(
            FontPreference::Fixed(DisplayFont::GeistMono).resolve(NoteFormat::PlainText),
            DisplayFont::GeistMono
        );
    }

    #[test]
    fn zoom_state_routes_between_editor_and_app() {
        let default_editor = ZoomLevel::from_percent_clamped(110);
        let mut z = ZoomState::new(default_editor);
        assert_eq!(z.active_scope(), ZoomScope::App);
        assert!(z.apply_op(ZoomOp::In, default_editor));
        assert_eq!(z.app_zoom().percent(), 110);
        assert_eq!(z.editor_zoom().percent(), 110);

        z.update_scope_from_pointer(true, false);
        assert_eq!(z.active_scope(), ZoomScope::Editor);
        assert!(!z.apply_op(ZoomOp::In, default_editor));
        assert_eq!(z.editor_zoom().percent(), 120);
        assert_eq!(z.app_zoom().percent(), 110);

        z.update_scope_from_pointer(false, true);
        assert_eq!(z.active_scope(), ZoomScope::App);
        assert!(z.apply_op(ZoomOp::Reset, default_editor));
        assert_eq!(z.app_zoom().percent(), 100);
        assert_eq!(z.editor_zoom().percent(), 120);
    }

    #[test]
    fn configure_egui_uses_default_tessellation_and_geist_font_tweak() {
        let ctx = Context::default();
        configure_egui(&ctx, Appearance::default());

        ctx.options(|opts| {
            assert_eq!(
                opts.tessellation_options,
                egui::epaint::TessellationOptions::default()
            );
            assert!(opts.tessellation_options.round_text_to_pixels);
        });

        let fonts = build_font_definitions();
        for name in [
            "geist-regular",
            "geist-semibold",
            "geist-bold",
            "geist-mono",
            "geist-mono-semibold",
            "geist-mono-bold",
        ] {
            let tweak = fonts.font_data[name].tweak;
            assert!(
                (tweak.y_offset_factor - 0.02).abs() < 1e-6,
                "{name} tweak mismatch"
            );
        }
    }

    #[test]
    fn zoom_level_displays_bare_percent_and_apply_editor_op_targets_editor() {
        let default_editor = ZoomLevel::from_percent_clamped(110);
        assert_eq!(default_editor.to_string(), "110%");

        let mut z = ZoomState::new(default_editor);
        assert_eq!(z.active_scope(), ZoomScope::App);

        z.apply_editor_op(ZoomOp::In, default_editor);
        assert_eq!(z.active_scope(), ZoomScope::Editor);
        assert_eq!(z.editor_zoom().percent(), 120);
        assert_eq!(z.app_zoom().percent(), 100);

        z.apply_editor_op(ZoomOp::Reset, default_editor);
        assert_eq!(z.editor_zoom().percent(), 110);
    }

    #[test]
    fn display_font_uses_lighter_family_for_inline_bold_than_headings() {
        assert_eq!(DisplayFont::Geist.inline_bold_family(), semibold_family());
        assert_eq!(DisplayFont::Geist.bold_family(), title_family());
        assert_eq!(
            DisplayFont::GeistMono.inline_bold_family(),
            geist_mono_semibold_family()
        );
        assert_eq!(
            DisplayFont::GeistMono.bold_family(),
            geist_mono_bold_family()
        );
        assert_ne!(
            DisplayFont::GeistMono.regular_family(),
            DisplayFont::GeistMono.inline_bold_family()
        );
        assert_ne!(
            DisplayFont::GeistMono.inline_bold_family(),
            DisplayFont::GeistMono.bold_family()
        );
        assert_ne!(
            DisplayFont::GeistMono.regular_family(),
            DisplayFont::GeistMono.bold_family()
        );
    }

    #[test]
    fn font_preference_preview_family_matches_option_typeface() {
        assert_eq!(FontPreference::Auto.preview_family(), None);
        assert_eq!(
            FontPreference::Fixed(DisplayFont::GeistMono).preview_family(),
            Some(geist_mono_family())
        );
        assert_eq!(
            FontPreference::Fixed(DisplayFont::Geist).preview_family(),
            Some(FontFamily::Proportional)
        );
    }
}
