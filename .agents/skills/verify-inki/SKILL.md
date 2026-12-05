---
name: verify-inki
description: Verify user-facing behavior of the Inki native desktop app (Rust/egui) on Windows by launching an isolated verification run, driving its UI with `orca computer`, capturing screenshots/AccessKit state and `notes.json`/`preferences.json` side effects, and cleaning up safely. Use when proving UI changes, regressions, or end-to-end desktop workflows in Inki.
---

# Verify Inki

Inki is a native Windows desktop notepad built with Rust, `eframe`, and `egui`. It has no web server or headless CLI mode for the app itself; verification builds the desktop binary, launches it under strict single-instance isolation, drives the real window via `orca computer` (AccessKit + Win32 input), and inspects both visible state and persisted files.

Read [the feature map](./features/README.md) before driving any feature.

## Isolation Rule (Read First)

`inki.exe` resolves its data directory via `directories::ProjectDirs::from("com", "rovic", "inki")` (`%APPDATA%\rovic\inki\data\`, storing `notes.json`, `preferences.json`, and `attachments\`). There is **no** `--data-dir` flag or `INKI_DATA_DIR` environment variable.

- **Never** launch or drive a second `inki.exe` if a user's `inki.exe` is already running. Two instances share `%APPDATA%\rovic\inki\data\` and will overwrite each other's `notes.json`.
- Always build to `target/verify` (`cargo build --target-dir target/verify`) so compilation never collides with a locked `target/debug/inki.exe`.
- Always back up `%APPDATA%\rovic\inki\data\` before launching and restore it in cleanup.

## Helper Script

All lifecycle operations (doctor, launch, cleanup) are wrapped in [inki-verify.ps1](./scripts/inki-verify.ps1). Run it from the repository root in PowerShell:

```powershell
# 1. Pre-flight check (before launch)
powershell -ExecutionPolicy Bypass -File .agents/skills/verify-inki/scripts/inki-verify.ps1 doctor

# 2. Build (if needed), back up %APPDATA%\rovic\inki\data, seed clean state, and launch
powershell -ExecutionPolicy Bypass -File .agents/skills/verify-inki/scripts/inki-verify.ps1 launch -RunId <run-id>

# 3. Post-launch check (verifies PID, window, and AccessKit availability)
powershell -ExecutionPolicy Bypass -File .agents/skills/verify-inki/scripts/inki-verify.ps1 doctor -RunId <run-id>

# 4. Tear down verification PID and restore %APPDATA%\rovic\inki\data (preserves evidence)
powershell -ExecutionPolicy Bypass -File .agents/skills/verify-inki/scripts/inki-verify.ps1 cleanup -RunId <run-id>
```

State for an active run is stored in `target/verify-state/<run-id>.json`. Evidence is stored in `target/verify-artifacts/<run-id>/` and is **never** deleted by `cleanup`.

## Launch

1. Run `doctor` first to confirm no pre-existing `inki` process is running.
2. Run `cargo build --target-dir target/verify` (done automatically by `launch` unless `-SkipBuild` is passed).
3. Run `inki-verify.ps1 launch -RunId <run-id>`. It:
   - Fails immediately if any `inki` process is already running.
   - Backs up `%APPDATA%\rovic\inki\data` (if present) to `target/verify-state/<run-id>-backup/`.
   - Starts with a clean empty data directory (Inki automatically creates a welcome note on first launch) or optional `-SeedDir <path>`.
   - Starts `target\verify\debug\inki.exe` via `Start-Process -PassThru` and records its PID.
   - Waits until `orca computer list-windows --app pid:<PID>` sees the `Inki` window.

## Doctor

Run `inki-verify.ps1 doctor` (pre-launch) or `inki-verify.ps1 doctor -RunId <run-id>` (post-launch). It checks:

- **Pre-launch:** `Get-Process -Name inki` returns nothing (refuses to run if a user session is active), `orca` is on `PATH`, and `target\verify\debug\inki.exe` exists (or can be built).
- **Post-launch:** The recorded verification PID is alive, `Get-Process -Name inki` has only that PID, `orca computer list-windows --app pid:<PID>` reports the `Inki` window, and `orca computer get-app-state --app pid:<PID>` returns an AccessKit snapshot.

Run `doctor` first whenever any UI action behaves unexpectedly.

## Drive

Use `orca computer` targeting `--app pid:<PID>` (from `target/verify-state/<run-id>.json`):

- **Inspect UI & elements:** `orca computer get-app-state --app pid:<PID>` (automatically captures a screenshot unless `--no-screenshot` is passed)
- **Keyboard shortcuts:** `orca computer hotkey --app pid:<PID> --key "CmdOrCtrl+K"` (command palette), `"CmdOrCtrl+N"` (new note), `"CmdOrCtrl+Plus"` / `"CmdOrCtrl+Minus"` / `"CmdOrCtrl+0"` (editor zoom)
- **Type & press keys:** `orca computer type-text --app pid:<PID> --text "..."` and `orca computer press-key --app pid:<PID> --key Return`
- **Click elements:** `orca computer click --app pid:<PID> --element-index <n>` (from `get-app-state`; prefer AccessKit element indices/names over raw coordinates)

> **Environment note:** `orca computer` inspects windows on the interactive desktop (`WinSta0\Default`). If an agent launches `inki.exe` from a sandboxed desktop (such as `WinSta0\exebox-*`), `orca computer list-windows --app pid:<PID>` will report `appNotFound`.

## Evidence

Save all proof artifacts under `target/verify-artifacts/<run-id>/<feature>/`.

Proof standards:
- Exercise the real user path (keyboard shortcuts, sidebar buttons, palette items, editor input), never unit-test-only setters.
- Capture both the **action** and the **resulting state** (before/after `orca computer get-app-state` snapshots and screenshots).
- Verify **side effects** on disk: wait >350 ms (Inki debounces saves at 300 ms) and inspect `%APPDATA%\rovic\inki\data\notes.json` or `preferences.json` before cleanup.
- Record the feature ID and entry point used alongside each artifact.

## Cleanup

Always run `inki-verify.ps1 cleanup -RunId <run-id>` after every run—including failed runs:

- Stops **only** the verification PID recorded in `target/verify-state/<run-id>.json` (never kills by process name).
- Restores `%APPDATA%\rovic\inki\data` from `target/verify-state/<run-id>-backup/` (or removes the verification-created directory if none existed before the run).
- Removes `target/verify-state/<run-id>.json` and the backup folder.
- **Never** deletes `target/verify-artifacts/<run-id>/`.
