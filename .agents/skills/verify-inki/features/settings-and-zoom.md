# Settings and zoom

Settings and zoom let a user configure theme mode, display font, reduced motion, formatting ribbon, line numbers, default zoom, and app/editor zoom (`Ctrl+Plus`, `Ctrl+Minus`, `Ctrl+0`), persisting preferences to `preferences.json`.

## Sub-features

- `settings-modal` opens `Open Application Settings` from `Ctrl+K` across `Appearance`, `Editor`, `Storage`, and `About` sections.
- `settings-theme` switches between Light and Dark mode and persists `dark_mode` in `preferences.json`.
- `editor-zoom` scales editor text with `Ctrl+Plus`, `Ctrl+Minus`, and `Ctrl+0` without scaling window chrome when the editor body has focus (otherwise scales app chrome).

## How to get to it (user POV)

- Press `Ctrl+K` and choose `Open Application Settings` (or `Switch to Light Mode` / `Switch to Dark Mode`).
- Press `Ctrl+Plus` (or `Ctrl+=`), `Ctrl+Minus`, and `Ctrl+0` in the main window to zoom the editor.

## Driving it with orca computer

Preconditions:

- Inki is launched in isolation (`inki-verify.ps1 launch -RunId <run-id>`) and `doctor -RunId <run-id>` passes.

- **Toggle theme via palette.** Press `Ctrl+K`, type `Switch to`, and press `Return`. Run `orca computer hotkey --app pid:<PID> --key "CmdOrCtrl+K"`, `orca computer type-text --app pid:<PID> --text "Switch to"`, and `orca computer press-key --app pid:<PID> --key Return`. The window palette switches between Light and Dark mode, and `%APPDATA%\rovic\inki\data\preferences.json` updates `dark_mode`.
- **Zoom editor.** Focus the editor body first, then press `Ctrl+Plus` twice and `Ctrl+0`. Run `orca computer hotkey --app pid:<PID> --key "CmdOrCtrl+Plus"` twice, inspect `orca computer get-app-state --app pid:<PID>`, then run `orca computer hotkey --app pid:<PID> --key "CmdOrCtrl+0"`.
- **Open settings modal.** Press `Ctrl+K`, type `Open Application Settings`, and press `Return`. `orca computer get-app-state --app pid:<PID>` shows `Appearance`, `Editor`, `Storage`, and `About` sections. Press `Escape` to close.
- **Proof.** Archive the screenshot from `orca computer get-app-state --app pid:<PID>` into `target/verify-artifacts/<run-id>/settings-and-zoom/` and copy `preferences.json` to `target/verify-artifacts/<run-id>/settings-and-zoom/preferences.json`.

## Gotchas

- Editor zoom (`Ctrl+Plus`/`Ctrl+Minus`/`Ctrl+0`) only targets the editor body without scaling window chrome when the editor body has focus; outside editor focus it scales the app zoom factor. Zoom is session-only unless `Default Zoom` is changed in Settings.
- `preferences.json` is written to `%APPDATA%\rovic\inki\data\preferences.json`, separate from `notes.json`.
