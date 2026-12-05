# Folders and locks

Folders organize notes in the sidebar with custom colors and optional PBKDF2-SHA256 passcode protection (`Lock Folder` / `Unlock Folder...`).

## Sub-features

- `folder-create` creates a new folder from the sidebar empty-area context menu, the `"New Folder"` skeleton tile, a note's `Folder` submenu, or command palette (`Create New Folder`).
- `folder-assign` moves a note into or out of a folder via the note context menu (`Folder` submenu).
- `folder-lock-unlock` sets a passcode (`Set Passcode...`), locks the folder, and unlocks it via `inki-folder-auth-modal`.

## How to get to it (user POV)

- Right-click an empty area of the sidebar and choose `New Folder`, click the `"New Folder"` skeleton tile (when folders exist), choose `Folder` → `+ New Folder...` in a note's context menu, or run `Create New Folder` from `Ctrl+K`.
- Open a folder's context menu for `Rename`, `Color`, `Set Passcode...`, `Lock Folder`, `Unlock Folder...`, `Change Passcode...`, `Remove Passcode...`, or `Delete`.
- Use `Lock All Protected Folders` from the command palette (`Ctrl+K`) when any protected folder is unlocked.

## Driving it with orca computer

Preconditions:

- Inki is launched in isolation (`inki-verify.ps1 launch -RunId <run-id>`) and `doctor -RunId <run-id>` passes.

- **Create folder via palette.** Press `Ctrl+K`, type `Create New Folder`, and press `Return`. Run `orca computer hotkey --app pid:<PID> --key "CmdOrCtrl+K"`, `orca computer type-text --app pid:<PID> --text "Create New Folder"`, and `orca computer press-key --app pid:<PID> --key Return`. An inline folder name input appears in the sidebar.
- **Name and save folder.** Type `Work` and press `Return`. Run `orca computer type-text --app pid:<PID> --text "Work"` and `orca computer press-key --app pid:<PID> --key Return`. The `Work` folder appears in `orca computer get-app-state --app pid:<PID>` and in `%APPDATA%\rovic\inki\data\notes.json` after 400 ms.
- **Set passcode and lock.** Open the `Work` folder context menu (`orca computer click --app pid:<PID> --element-index <n> --mouse-button right`), choose `Set Passcode...`, enter a passcode and confirmation in `inki-folder-auth-modal`, submit, then choose `Lock Folder`. `orca computer get-app-state --app pid:<PID>` shows the locked folder state, and `notes.json` records the `v1$pbkdf2-sha256$` verifier.
- **Proof.** Archive the screenshot from `orca computer get-app-state --app pid:<PID>` into `target/verify-artifacts/<run-id>/folders-and-locks/` and copy `notes.json` to `target/verify-artifacts/<run-id>/folders-and-locks/notes.json`.

## Gotchas

- `Lock All Protected Folders` only appears in the command palette when at least one protected folder is currently unlocked.
- Passcode input cannot be empty or whitespace-only; `Set Passcode...` rejects blank passcodes.
