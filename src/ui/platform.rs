use crate::notebook::ExportFormat;
use crate::theme::{Appearance, DisplayFont, FontPreference, ThemeMode, ZoomLevel};
use crate::{DEFAULT_WINDOW_SIZE, MAX_WINDOW_SIZE, MIN_WINDOW_SIZE};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WindowSize {
    pub width: u32,
    pub height: u32,
}

impl WindowSize {
    pub const DEFAULT: Self = Self {
        width: DEFAULT_WINDOW_SIZE[0] as u32,
        height: DEFAULT_WINDOW_SIZE[1] as u32,
    };

    pub fn from_logical_clamped(raw: [f32; 2]) -> Option<Self> {
        let [w, h] = round_positive_logical(raw)?;
        Some(Self {
            width: w.clamp(MIN_WINDOW_SIZE[0] as u32, MAX_WINDOW_SIZE),
            height: h.clamp(MIN_WINDOW_SIZE[1] as u32, MAX_WINDOW_SIZE),
        })
    }

    pub fn from_normal_viewport(raw: [f32; 2]) -> Option<Self> {
        let [width, height] = round_positive_logical(raw)?;
        let min_w = MIN_WINDOW_SIZE[0] as u32;
        let min_h = MIN_WINDOW_SIZE[1] as u32;
        ((min_w..=MAX_WINDOW_SIZE).contains(&width) && (min_h..=MAX_WINDOW_SIZE).contains(&height))
            .then_some(Self { width, height })
    }

    pub const fn to_logical(self) -> [f32; 2] {
        [self.width as f32, self.height as f32]
    }
}

fn round_positive_logical(raw: [f32; 2]) -> Option<[u32; 2]> {
    let [w, h] = raw;
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return None;
    }
    Some([w.round() as u32, h.round() as u32])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum RibbonMode {
    #[default]
    AlwaysShow,
    OnHover,
    Off,
}

impl RibbonMode {
    pub const ALL: [Self; 3] = [Self::AlwaysShow, Self::OnHover, Self::Off];

    pub const fn label(self) -> &'static str {
        match self {
            Self::AlwaysShow => "Always show",
            Self::OnHover => "On hover",
            Self::Off => "Off",
        }
    }

    pub const fn wire_key(self) -> &'static str {
        match self {
            Self::AlwaysShow => "always-show",
            Self::OnHover => "on-hover",
            Self::Off => "off",
        }
    }

    pub fn from_wire(raw: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|m| m.wire_key() == raw)
    }

    pub const fn is_visible(self, hovered: bool) -> bool {
        match self {
            Self::AlwaysShow => true,
            Self::OnHover => hovered,
            Self::Off => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AppSettings {
    pub theme_mode: ThemeMode,
    pub font_preference: FontPreference,
    pub line_numbers: bool,
    pub ribbon_mode: RibbonMode,
    pub reduced_motion: bool,
    pub default_zoom: ZoomLevel,
    pub window_size: Option<WindowSize>,
    pub onboarding_completed: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme_mode: ThemeMode::Light,
            font_preference: FontPreference::Auto,
            line_numbers: true,
            ribbon_mode: RibbonMode::AlwaysShow,
            reduced_motion: false,
            default_zoom: ZoomLevel::DEFAULT,
            window_size: None,
            onboarding_completed: false,
        }
    }
}

impl AppSettings {
    pub(crate) const fn appearance(self) -> Appearance {
        Appearance {
            theme: self.theme_mode,
            reduced_motion: self.reduced_motion,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PrefsUpdateOutcome {
    pub changed: bool,
    pub appearance_changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct StoredPrefs {
    dark_mode: Option<bool>,
    display_font: Option<String>,
    line_numbers: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ribbon_mode: Option<String>,
    reduced_motion: Option<bool>,
    default_zoom_percent: Option<u16>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_window_size_lossy"
    )]
    window_size: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    onboarding_completed: Option<bool>,
}

fn deserialize_window_size_lossy<'de, D>(deserializer: D) -> Result<Option<[f32; 2]>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.and_then(|v| serde_json::from_value::<[f32; 2]>(v).ok()))
}

pub(crate) struct UserPrefs {
    data_dir: PathBuf,
    path: PathBuf,
    settings: AppSettings,
    last_error: Option<String>,
}

impl UserPrefs {
    pub(crate) fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("preferences.json");
        let stored = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<StoredPrefs>(&s).ok())
            .unwrap_or_default();

        let defaults = AppSettings::default();
        let theme_mode = match stored.dark_mode {
            Some(true) => ThemeMode::Dark,
            Some(false) | None => ThemeMode::Light,
        };
        let font_preference = match stored.display_font.as_deref() {
            Some("auto") | None => FontPreference::Auto,
            Some("geist") => FontPreference::Fixed(DisplayFont::Geist),
            Some("geist-mono") | Some("jetbrains-mono") => {
                FontPreference::Fixed(DisplayFont::GeistMono)
            }
            Some(_) => defaults.font_preference,
        };
        let line_numbers = stored.line_numbers.unwrap_or(defaults.line_numbers);
        let ribbon_mode = stored
            .ribbon_mode
            .as_deref()
            .and_then(RibbonMode::from_wire)
            .unwrap_or(defaults.ribbon_mode);
        let reduced_motion = stored.reduced_motion.unwrap_or(defaults.reduced_motion);
        let default_zoom = stored
            .default_zoom_percent
            .map(ZoomLevel::from_percent_clamped)
            .unwrap_or(defaults.default_zoom);
        let window_size = stored
            .window_size
            .and_then(WindowSize::from_logical_clamped);
        let onboarding_completed = stored
            .onboarding_completed
            .unwrap_or(defaults.onboarding_completed);

        Self {
            data_dir: data_dir.to_path_buf(),
            path,
            settings: AppSettings {
                theme_mode,
                font_preference,
                line_numbers,
                ribbon_mode,
                reduced_motion,
                default_zoom,
                window_size,
                onboarding_completed,
            },
            last_error: None,
        }
    }

    pub(crate) const fn settings(&self) -> AppSettings {
        self.settings
    }

    pub(crate) fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub(crate) fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub(crate) fn update(&mut self, mutate: impl FnOnce(&mut AppSettings)) -> PrefsUpdateOutcome {
        let prev = self.settings;
        let mut next = prev;
        mutate(&mut next);
        if next == prev {
            return PrefsUpdateOutcome {
                changed: false,
                appearance_changed: false,
            };
        }

        let appearance_changed = prev.appearance() != next.appearance();
        self.settings = next;
        self.last_error = self.save().err().map(|e| e.to_string());

        PrefsUpdateOutcome {
            changed: true,
            appearance_changed,
        }
    }

    fn save(&self) -> std::io::Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let payload = StoredPrefs {
            dark_mode: Some(self.settings.theme_mode == ThemeMode::Dark),
            display_font: Some(match self.settings.font_preference {
                FontPreference::Auto => "auto".to_owned(),
                FontPreference::Fixed(DisplayFont::GeistMono) => "geist-mono".to_owned(),
                FontPreference::Fixed(DisplayFont::Geist) => "geist".to_owned(),
            }),
            line_numbers: Some(self.settings.line_numbers),
            ribbon_mode: Some(self.settings.ribbon_mode.wire_key().to_owned()),
            reduced_motion: Some(self.settings.reduced_motion),
            default_zoom_percent: Some(self.settings.default_zoom.percent()),
            window_size: self.settings.window_size.map(WindowSize::to_logical),
            onboarding_completed: Some(self.settings.onboarding_completed),
        };
        let json = serde_json::to_string_pretty(&payload)
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        fs::write(&self.path, json)
    }
}

pub(super) fn save_export_dialog(
    default_name: &str,
    format: ExportFormat,
    content: &str,
) -> Result<bool, String> {
    let spec = format.spec();
    let sanitized = sanitize_filename(default_name);
    let file_name = format!("{sanitized}.{}", spec.extension);
    let Some(path) = rfd::FileDialog::new()
        .set_file_name(&file_name)
        .add_filter(spec.filter_name, &[spec.extension])
        .save_file()
    else {
        return Ok(false);
    };
    fs::write(&path, content.as_bytes()).map_err(|e| e.to_string())?;
    Ok(true)
}

pub(super) fn open_import_dialog() -> Result<Option<(String, Vec<u8>)>, String> {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Inki Notes", &["md", "markdown", "txt", "json"])
        .pick_file()
    else {
        return Ok(None);
    };
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("import.txt")
        .to_string();
    let bytes = fs::read(&path).map_err(|e| e.to_string())?;
    Ok(Some((name, bytes)))
}

/// Normalized clipboard payload parsed behind the `ClipboardPort` boundary.
/// Precedence in `SystemClipboard::read`: `Files` > `Image` > `Text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ClipboardContent {
    Files(Vec<PathBuf>),
    Image {
        width: usize,
        height: usize,
        rgba: Vec<u8>,
    },
    Text(String),
}

/// Narrow port isolating OS clipboard access (`arboard`) for deterministic headless tests.
pub(super) trait ClipboardPort: Send {
    fn read(&mut self) -> Result<Option<ClipboardContent>, String>;
}

#[derive(Default)]
pub(super) struct SystemClipboard;

impl ClipboardPort for SystemClipboard {
    fn read(&mut self) -> Result<Option<ClipboardContent>, String> {
        let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
        if let Ok(paths) = clipboard.get().file_list() {
            if !paths.is_empty() {
                let files: Vec<PathBuf> = paths.into_iter().filter(|p| p.is_file()).collect();
                if !files.is_empty() {
                    return Ok(Some(ClipboardContent::Files(files)));
                }
                return Err(
                    "Clipboard paths contain no files (folders cannot be pasted)".to_string(),
                );
            }
        }
        if let Ok(img) = clipboard.get_image() {
            if img.width > 0 && img.height > 0 {
                return Ok(Some(ClipboardContent::Image {
                    width: img.width,
                    height: img.height,
                    rgba: img.bytes.into_owned(),
                }));
            }
        }
        if let Ok(text) = clipboard.get_text() {
            if !text.is_empty() {
                return Ok(Some(ClipboardContent::Text(text)));
            }
        }
        Ok(None)
    }
}

pub(super) fn encode_rgba_to_png(
    width: usize,
    height: usize,
    rgba: &[u8],
) -> Result<Vec<u8>, String> {
    use image::ImageEncoder;
    let expected = width
        .checked_mul(height)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| "Clipboard image dimensions overflow".to_string())?;
    if width == 0 || height == 0 || rgba.len() != expected {
        return Err("Invalid clipboard image dimensions".to_string());
    }
    let w_u32 = u32::try_from(width).map_err(|_| "Image width too large".to_string())?;
    let h_u32 = u32::try_from(height).map_err(|_| "Image height too large".to_string())?;
    let mut buf = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut buf);
    encoder
        .write_image(rgba, w_u32, h_u32, image::ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    Ok(buf)
}

pub(super) fn pick_attachment_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(
            "Photos & Files",
            &[
                "png", "jpg", "jpeg", "webp", "gif", "bmp", "pdf", "txt", "md", "csv", "json",
            ],
        )
        .add_filter("All Files", &["*"])
        .pick_file()
}

pub(super) fn pick_link_file(images_only: bool) -> Option<PathBuf> {
    let dialog = rfd::FileDialog::new();
    if images_only {
        dialog
            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif", "bmp"])
            .pick_file()
    } else {
        dialog.add_filter("All Files", &["*"]).pick_file()
    }
}

pub(super) fn open_in_file_manager(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    open_external_target(&dir.to_string_lossy())
}

pub(super) fn open_external_target(target: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(target)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(target)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(target)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn sanitize_filename(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            _ if c.is_control() => '-',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "note".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn defaults_to_light_auto_font_and_line_numbers() {
        let dir = TempDir::new().unwrap();
        let prefs = UserPrefs::load(dir.path());
        let s = prefs.settings();
        assert_eq!(s.theme_mode, ThemeMode::Light);
        assert_eq!(s.font_preference, FontPreference::Auto);
        assert!(s.line_numbers);
        assert!(!s.reduced_motion);
        assert_eq!(s.default_zoom, ZoomLevel::DEFAULT);
        assert_eq!(s.window_size, None);
    }

    #[test]
    fn migrates_legacy_dark_mode_and_clamps_zoom() {
        let dir = TempDir::new().unwrap();
        fs::write(
            dir.path().join("preferences.json"),
            r#"{"dark_mode": true, "default_zoom_percent": 999}"#,
        )
        .unwrap();
        let prefs = UserPrefs::load(dir.path());
        let s = prefs.settings();
        assert_eq!(s.theme_mode, ThemeMode::Dark);
        assert_eq!(s.font_preference, FontPreference::Auto);
        assert!(s.line_numbers);
        assert_eq!(s.default_zoom.percent(), ZoomLevel::MAX);
    }

    #[test]
    fn update_persists_on_diff_and_roundtrips() {
        let dir = TempDir::new().unwrap();
        let mut prefs = UserPrefs::load(dir.path());
        let no_op = prefs.update(|_| {});
        assert!(!no_op.changed);
        assert!(!dir.path().join("preferences.json").exists());

        let changed = prefs.update(|s| {
            s.theme_mode = ThemeMode::Dark;
            s.font_preference = FontPreference::Fixed(DisplayFont::Geist);
            s.line_numbers = false;
            s.reduced_motion = true;
            s.default_zoom = ZoomLevel::from_percent_clamped(120);
        });
        assert!(changed.changed);
        assert!(changed.appearance_changed);
        assert!(prefs.last_error().is_none());

        let reloaded = UserPrefs::load(dir.path());
        assert_eq!(reloaded.settings(), prefs.settings());
    }

    #[test]
    fn window_size_from_logical_clamped_validates_rounds_and_clamps() {
        assert_eq!(WindowSize::DEFAULT.to_logical(), DEFAULT_WINDOW_SIZE);
        assert_eq!(
            WindowSize::from_logical_clamped([1352.6, 724.6]),
            Some(WindowSize {
                width: 1353,
                height: 725,
            })
        );
        assert_eq!(
            WindowSize::from_logical_clamped([100.0, 200.0]),
            Some(WindowSize {
                width: 420,
                height: 360,
            })
        );
        assert_eq!(
            WindowSize::from_logical_clamped([0.1, 0.1]),
            Some(WindowSize {
                width: 420,
                height: 360,
            })
        );
        assert_eq!(
            WindowSize::from_logical_clamped([20_000.0, f32::MAX]),
            Some(WindowSize {
                width: 16_384,
                height: 16_384,
            })
        );

        for invalid in [
            [f32::NAN, 725.0],
            [1353.0, f32::NAN],
            [f32::INFINITY, 725.0],
            [1353.0, f32::NEG_INFINITY],
            [0.0, 725.0],
            [-0.0, 725.0],
            [1353.0, -10.0],
        ] {
            assert_eq!(
                WindowSize::from_logical_clamped(invalid),
                None,
                "{invalid:?}"
            );
        }
    }

    #[test]
    fn window_size_from_normal_viewport_rejects_degenerate_and_out_of_range() {
        assert_eq!(
            WindowSize::from_normal_viewport([419.6, 359.6]),
            Some(WindowSize {
                width: 420,
                height: 360,
            })
        );
        assert_eq!(
            WindowSize::from_normal_viewport([16_384.4, 16_384.4]),
            Some(WindowSize {
                width: 16_384,
                height: 16_384,
            })
        );

        for rejected in [
            [f32::NAN, 725.0],
            [f32::INFINITY, 725.0],
            [f32::NEG_INFINITY, 725.0],
            [0.0, 0.0],
            [-420.0, 725.0],
            [419.4, 725.0],
            [420.0, 359.4],
            [16_384.6, 725.0],
            [f32::MAX, 725.0],
        ] {
            assert_eq!(
                WindowSize::from_normal_viewport(rejected),
                None,
                "{rejected:?}"
            );
        }
    }

    #[test]
    fn window_size_roundtrips_and_survives_unrelated_updates() {
        let dir = TempDir::new().unwrap();
        let mut prefs = UserPrefs::load(dir.path());
        let saved_size = WindowSize {
            width: 1440,
            height: 900,
        };
        let first = prefs.update(|s| s.window_size = Some(saved_size));
        assert!(first.changed);
        assert!(!first.appearance_changed);

        let second = prefs.update(|s| {
            s.theme_mode = ThemeMode::Dark;
            s.line_numbers = false;
        });
        assert!(second.changed);
        assert!(second.appearance_changed);

        let reloaded = UserPrefs::load(dir.path());
        assert_eq!(reloaded.settings().window_size, Some(saved_size));
        assert_eq!(reloaded.settings().theme_mode, ThemeMode::Dark);
        assert!(!reloaded.settings().line_numbers);
    }

    #[test]
    fn malformed_window_size_in_preferences_preserves_other_settings() {
        let malformed_payloads = [
            r#"{"dark_mode": true, "line_numbers": false, "default_zoom_percent": 120, "window_size": "bad"}"#,
            r#"{"dark_mode": true, "line_numbers": false, "default_zoom_percent": 120, "window_size": [800]}"#,
            r#"{"dark_mode": true, "line_numbers": false, "default_zoom_percent": 120, "window_size": [800, 600, 100]}"#,
            r#"{"dark_mode": true, "line_numbers": false, "default_zoom_percent": 120, "window_size": {"w": 800, "h": 600}}"#,
            r#"{"dark_mode": true, "line_numbers": false, "default_zoom_percent": 120, "window_size": [null, 600]}"#,
            r#"{"dark_mode": true, "line_numbers": false, "default_zoom_percent": 120, "window_size": [-100, 725]}"#,
        ];

        for json in malformed_payloads {
            let dir = TempDir::new().unwrap();
            fs::write(dir.path().join("preferences.json"), json).unwrap();
            let s = UserPrefs::load(dir.path()).settings();
            assert_eq!(s.window_size, None, "payload: {json}");
            assert_eq!(s.theme_mode, ThemeMode::Dark, "payload: {json}");
            assert!(!s.line_numbers, "payload: {json}");
            assert_eq!(s.default_zoom.percent(), 120, "payload: {json}");
        }

        let dir = TempDir::new().unwrap();
        fs::write(
            dir.path().join("preferences.json"),
            r#"{"dark_mode": true, "window_size": [200, 200]}"#,
        )
        .unwrap();
        let s = UserPrefs::load(dir.path()).settings();
        assert_eq!(s.theme_mode, ThemeMode::Dark);
        assert_eq!(
            s.window_size,
            Some(WindowSize {
                width: 420,
                height: 360,
            })
        );
    }

    #[test]
    fn ribbon_mode_defaults_to_always_show_and_ignores_legacy_show_ribbon() {
        let dir = TempDir::new().unwrap();
        let default_prefs = UserPrefs::load(dir.path());
        assert_eq!(default_prefs.settings().ribbon_mode, RibbonMode::AlwaysShow);

        fs::write(
            dir.path().join("preferences.json"),
            r#"{"dark_mode": false, "show_ribbon": true}"#,
        )
        .unwrap();
        let migrated = UserPrefs::load(dir.path());
        assert_eq!(migrated.settings().ribbon_mode, RibbonMode::AlwaysShow);

        let mut mutable = migrated;
        mutable.update(|s| s.ribbon_mode = RibbonMode::OnHover);
        let reloaded = UserPrefs::load(dir.path());
        assert_eq!(reloaded.settings().ribbon_mode, RibbonMode::OnHover);
        assert!(reloaded.settings().ribbon_mode.is_visible(true));
        assert!(!reloaded.settings().ribbon_mode.is_visible(false));
    }

    #[test]
    fn onboarding_completed_defaults_false_and_roundtrips() {
        let dir = TempDir::new().unwrap();
        let mut prefs = UserPrefs::load(dir.path());
        assert!(!prefs.settings().onboarding_completed);

        let outcome = prefs.update(|s| s.onboarding_completed = true);
        assert!(outcome.changed);
        assert!(!outcome.appearance_changed);

        let reloaded = UserPrefs::load(dir.path());
        assert!(reloaded.settings().onboarding_completed);
    }
}
