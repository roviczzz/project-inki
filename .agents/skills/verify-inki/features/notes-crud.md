# Notes CRUD

Notes CRUD lets a user create, select, rename, duplicate, and delete notes in the sidebar or via keyboard/palette shortcuts, persisting changes atomically to `notes.json`.

## Sub-features

- `notes-create` creates a new note and selects it in the editor.
- `notes-rename` renames a note inline from its sidebar context menu.
- `notes-duplicate` duplicates an existing note into a new card.
- `notes-delete` deletes a note after confirming the delete modal.

## How to get to it (user POV)

- Press `Ctrl+N` anywhere in the main window (outside modals).
- Click the new-note icon button (`+`) in the sidebar header or `Create note` when the list is empty.
- Open the command palette (`Ctrl+K`) and choose `Create New Note` or `Delete Current Note`.
- Open a note card's context menu in the sidebar and choose `Rename`, `Duplicate`, or `Delete`.

## Driving it with orca computer

Preconditions:

- Inki is launched in isolation (`inki-verify.ps1 launch -RunId <run-id>`) and `doctor -RunId <run-id>` passes.
- The `Inki` window is focused.

- **Create note via shortcut.** Press `Ctrl+N`. Run `orca computer hotkey --app pid:<PID> --key "CmdOrCtrl+N"`. A new untitled note is created, selected, and appears in `orca computer get-app-state --app pid:<PID>`.
- **Edit title and body.** Type a title or body in the editor, wait 400 ms for the 300 ms save debounce, and inspect `%APPDATA%\rovic\inki\data\notes.json`. The new note record is present on disk.
- **Create note via palette.** Press `Ctrl+K`, type `Create New Note`, and press `Return`. Run `orca computer hotkey --app pid:<PID> --key "CmdOrCtrl+K"`, `orca computer type-text --app pid:<PID> --text "Create New Note"`, and `orca computer press-key --app pid:<PID> --key Return`. A second new note appears in the sidebar.
- **Delete note via palette.** With the second note selected, press `Ctrl+K`, type `Delete Current Note`, and press `Return`, then confirm `Delete` in the modal. Run `orca computer get-app-state --app pid:<PID>` to locate the `Delete` button's `--element-index` and click it with `orca computer click --app pid:<PID> --element-index <n>`. The note is removed from the sidebar and `notes.json`.
- **Proof.** Capture `orca computer get-app-state --app pid:<PID>` (archive the returned screenshot into `target/verify-artifacts/<run-id>/notes-crud/`) and copy `notes.json` to `target/verify-artifacts/<run-id>/notes-crud/notes.json`.

## Gotchas

- `Ctrl+N` and `Ctrl+K` only skip when the photo viewer overlay is open (`photo_viewer.is_open()`); they still fire when other modals are open.
- Saves are debounced by 300 ms; reading `notes.json` immediately after typing without waiting >350 ms can miss the latest edit.
- Deleting a note requires confirming the modal (`Cancel` / `Delete`); triggering `Delete Current Note` alone does not remove the note.
