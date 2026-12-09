use std::env;
use std::fs;
use std::path::PathBuf;

fn main() -> eframe::Result {
    let mut args = env::args().skip(1);
    let mut custom_data_dir: Option<PathBuf> = None;
    let mut keep_data = false;
    let mut force_onboarding = true;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data-dir" => {
                let value = args.next().unwrap_or_else(|| {
                    eprintln!("Error: --data-dir requires a path argument");
                    std::process::exit(2);
                });
                custom_data_dir = Some(PathBuf::from(value));
            }
            "--keep-data" => {
                keep_data = true;
            }
            "--no-force" => {
                force_onboarding = false;
            }
            "-h" | "--help" => {
                eprintln!(
                    "inki-onboarding-debug — launch Inki in an isolated workspace to test onboarding\n\n\
                     Options:\n\
                     \x20 --data-dir <PATH>  Use a specific data directory (not deleted on exit)\n\
                     \x20 --keep-data        Keep the auto-created temp directory after exit\n\
                     \x20 --no-force         Respect preferences.json instead of forcing onboarding open"
                );
                return Ok(());
            }
            other => {
                eprintln!("Unknown argument: {other} (pass --help for usage)");
                std::process::exit(2);
            }
        }
    }

    let (data_dir, cleanup_on_exit) = match custom_data_dir {
        Some(dir) => (dir, false),
        None => {
            let dir =
                env::temp_dir().join(format!("inki-onboarding-debug-{}", uuid::Uuid::new_v4()));
            if let Err(err) = fs::create_dir_all(&dir) {
                eprintln!("Failed to create temp data dir {}: {err}", dir.display());
                std::process::exit(1);
            }
            (dir, !keep_data)
        }
    };

    eprintln!(
        "[inki-onboarding-debug] data_dir={} force_onboarding={} cleanup_on_exit={}",
        data_dir.display(),
        force_onboarding,
        cleanup_on_exit
    );

    let result = inki::run(inki::AppConfig {
        data_dir: Some(data_dir.clone()),
        window_size: None,
        force_onboarding,
    });

    if cleanup_on_exit {
        if let Err(err) = fs::remove_dir_all(&data_dir) {
            eprintln!(
                "[inki-onboarding-debug] failed to remove temp dir {}: {err}",
                data_dir.display()
            );
        }
    }

    result
}
