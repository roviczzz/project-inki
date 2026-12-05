# Inki verification map

This directory is the maintained source for verifying the user-facing behavior of Inki. Read this index before driving the app, then follow the matching feature file.

## Baseline preconditions

- Confirm no pre-existing `inki.exe` process is running (`inki-verify.ps1 doctor`).
- Build the verification binary to `target/verify` and launch a clean isolated session with `inki-verify.ps1 launch -RunId <run-id>`.
- Run `inki-verify.ps1 doctor -RunId <run-id>` and confirm `Inki` window and AccessKit state are reachable.
- Never drive an `inki.exe` instance that was not started by this verification run.

## Driving conventions

- Start every recipe from the baseline clean state (Inki creates a default welcome note on an empty data directory) unless its preconditions say otherwise.
- Prefer `orca computer get-app-state --app pid:<PID>` element handles and documented keyboard shortcuts (`Ctrl+N`, `Ctrl+K`, `Ctrl+Plus`, `Ctrl+Minus`, `Ctrl+0`) over raw window coordinates.
- Wait at least 350 ms after any edit or mutation before inspecting `%APPDATA%\rovic\inki\data\notes.json` or `preferences.json` (Inki debounces saves at 300 ms).
- Run `inki-verify.ps1 cleanup -RunId <run-id>` after every run (even failed runs) to stop the verification PID and restore the original `%APPDATA%\rovic\inki\data\` directory. Do not delete `target/verify-artifacts/<run-id>/`.

## Proof and skip reporting

- Capture both the user action and the resulting state, not only the final screen.
- UI proof includes `orca computer get-app-state --app pid:<PID>` output (which captures a screenshot automatically) with the `Inki` window visible.
- Persistence proof includes reading the relevant field from `%APPDATA%\rovic\inki\data\notes.json` or `preferences.json` (or relaunching and re-reading in the UI).
- Record the feature ID and entry point used with every artifact.
- Report an unreachable path with the attempted command and unmet precondition. Do not report a skipped entry point as verified through another path.

## Feature entry contract

Each feature file starts with an H1 title and one paragraph describing the user-visible behavior, followed by four H2 sections in order:

1. `Sub-features` lists short IDs with one line for each behavior.
2. `How to get to it (user POV)` lists every user entry point.
3. `Driving it with orca computer` starts with `Preconditions:` and uses labeled bullets pairing each user action with an exact command and observable result.
4. `Gotchas` lists traps that can waste or invalidate a verification run.

## Features

- [Notes CRUD](./notes-crud.md) covers creating, selecting, renaming, duplicating, deleting notes, and `notes.json` persistence.
- [Rich-text editing](./rich-text-editing.md) covers title/body editing, inline/block formatting, undo/redo, and debounced saves.
- [Command palette](./command-palette.md) covers `Ctrl+K` search, note switching, and executing app commands.
- [Folders and locks](./folders-and-locks.md) covers creating/renaming folders, assigning notes, and passcode locking/unlocking.
- [Settings and zoom](./settings-and-zoom.md) covers the settings modal, theme switching, editor-only zoom, and `preferences.json` persistence.
