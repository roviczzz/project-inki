pub mod document;
pub mod notebook;

#[cfg(feature = "app")]
pub mod theme;
#[cfg(feature = "app")]
mod ui;

#[cfg(feature = "app")]
use std::path::PathBuf;
#[cfg(feature = "app")]
pub use ui::InkiApp;

#[cfg(feature = "app")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AppAbout {
    pub name: &'static str,
    pub version: &'static str,
    pub author: &'static str,
    pub description: &'static str,
    pub tech_stack: &'static str,
}

#[cfg(feature = "app")]
pub(crate) const APP_ABOUT: AppAbout = AppAbout {
    name: "Inki",
    version: env!("CARGO_PKG_VERSION"),
    author: "roviczzz",
    description: "Minimalist desktop notes with rich markdown editing.",
    tech_stack: "Rust • egui / eframe • pulldown-cmark",
};

#[cfg(feature = "app")]
pub const DEFAULT_WINDOW_SIZE: [f32; 2] = [1353.0, 725.0];
#[cfg(feature = "app")]
pub const MIN_WINDOW_SIZE: [f32; 2] = [420.0, 360.0];
#[cfg(feature = "app")]
pub(crate) const MAX_WINDOW_SIZE: u32 = 16_384;

/// Startup configuration for the native Inki desktop application.
#[cfg(feature = "app")]
#[derive(Debug, Clone, Default)]
pub struct AppConfig {
    /// Override directory for `notes.json` and `preferences.json`.
    pub data_dir: Option<PathBuf>,
    /// Optional initial logical window size in points (`None` restores saved size or `1353x725`).
    pub window_size: Option<[f32; 2]>,
    /// Force the new-user onboarding flow to open on startup regardless of saved preferences.
    pub force_onboarding: bool,
}

#[cfg(feature = "app")]
pub(crate) fn resolve_data_dir(
    override_dir: Option<PathBuf>,
) -> Result<PathBuf, notebook::StoreError> {
    match override_dir {
        Some(dir) => Ok(dir),
        None => notebook::default_data_dir(),
    }
}

#[cfg(feature = "app")]
pub(crate) fn resolve_initial_window_size(
    config_override: Option<[f32; 2]>,
    saved: Option<ui::WindowSize>,
) -> ui::WindowSize {
    config_override
        .and_then(ui::WindowSize::from_logical_clamped)
        .or(saved)
        .unwrap_or(ui::WindowSize::DEFAULT)
}

/// Launches the `eframe` native desktop window with `InkiApp`.
#[cfg(feature = "app")]
pub fn run(config: AppConfig) -> eframe::Result {
    let data_dir =
        resolve_data_dir(config.data_dir).map_err(|e| eframe::Error::AppCreation(Box::new(e)))?;
    let prefs = ui::UserPrefs::load(&data_dir);
    let initial_size =
        resolve_initial_window_size(config.window_size, prefs.settings().window_size);

    let icon = load_app_icon();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Inki")
        .with_inner_size(initial_size.to_logical())
        .with_min_inner_size(MIN_WINDOW_SIZE);
    if let Some(icon_data) = icon {
        viewport = viewport.with_icon(std::sync::Arc::new(icon_data));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let force_onboarding = config.force_onboarding;
    eframe::run_native(
        "Inki",
        options,
        Box::new(move |cc| Ok(Box::new(InkiApp::with_prefs(cc, prefs, force_onboarding)?))),
    )
}

#[cfg(feature = "app")]
fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icons/inki-icon.ico");
    let decoded = image::load_from_memory_with_format(bytes, image::ImageFormat::Ico)
        .ok()?
        .into_rgba8();
    let (width, height) = decoded.dimensions();
    Some(egui::IconData {
        rgba: decoded.into_raw(),
        width,
        height,
    })
}

#[cfg(all(test, feature = "app"))]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn app_config_default_resolves_to_1353x725_without_saved_size() {
        let dir = TempDir::new().unwrap();
        let config = AppConfig::default();
        assert_eq!(config.window_size, None);

        let data_dir = resolve_data_dir(Some(dir.path().to_path_buf())).unwrap();
        assert_eq!(data_dir, dir.path());

        let prefs = ui::UserPrefs::load(&data_dir);
        let resolved =
            resolve_initial_window_size(config.window_size, prefs.settings().window_size);
        assert_eq!(resolved.to_logical(), [1353.0, 725.0]);
        assert_eq!(resolved.to_logical(), DEFAULT_WINDOW_SIZE);
    }

    #[test]
    fn initial_window_size_precedence_prefers_override_then_saved_then_default() {
        let dir = TempDir::new().unwrap();
        let mut prefs = ui::UserPrefs::load(dir.path());
        let saved = ui::WindowSize {
            width: 1600,
            height: 900,
        };
        prefs.update(|s| s.window_size = Some(saved));
        let reloaded = ui::UserPrefs::load(dir.path());

        assert_eq!(
            resolve_initial_window_size(None, reloaded.settings().window_size).to_logical(),
            [1600.0, 900.0]
        );
        assert_eq!(
            resolve_initial_window_size(Some([1000.0, 700.0]), reloaded.settings().window_size)
                .to_logical(),
            [1000.0, 700.0]
        );
        assert_eq!(
            resolve_initial_window_size(Some([100.0, 100.0]), reloaded.settings().window_size)
                .to_logical(),
            MIN_WINDOW_SIZE
        );
        assert_eq!(
            resolve_initial_window_size(Some([f32::NAN, 700.0]), reloaded.settings().window_size),
            saved
        );
        assert_eq!(
            resolve_initial_window_size(Some([-10.0, 700.0]), None),
            ui::WindowSize::DEFAULT
        );
    }
}
