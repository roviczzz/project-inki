# Rich-text editing

Rich-text editing lets a user write and format note titles and bodies with headings, inline marks, lists, code blocks, blockquotes, dividers, and unified undo/redo.

## Sub-features

- `edit-title-body` updates the active note's title and body text.
- `edit-format-inline` applies bold (`Ctrl+B`), italic (`Ctrl+I`), and other inline/block formats.
- `edit-undo-redo` undoes (`Ctrl+Z`) and redoes (`Ctrl+Y`) edits and formatting.
- `edit-persist` flushes edits to `notes.json` after the 300 ms trailing debounce.

## How to get to it (user POV)

- Click into the note title or body area in the central editor panel and type.
- Use formatting keyboard shortcuts (`Ctrl+B`, `Ctrl+I`, etc.) or the formatting ribbon.
- Press `Ctrl+Z` to undo and `Ctrl+Y` to redo.

## Driving it with orca computer

Preconditions:

- Inki is launched in isolation (`inki-verify.ps1 launch -RunId <run-id>`) and `doctor -RunId <run-id>` passes.
- A note is selected and the editor body has focus (click the editor area from `orca computer get-app-state --app pid:<PID>`).

- **Type body text.** Focus the editor body and type `Hello Inki`. Run `orca computer type-text --app pid:<PID> --text "Hello Inki"`. `orca computer get-app-state --app pid:<PID>` shows `Hello Inki` in the editor.
- **Undo and redo.** Press `Ctrl+Z` then `Ctrl+Y`. Run `orca computer hotkey --app pid:<PID> --key "CmdOrCtrl+Z"`, inspect `get-app-state`, then run `orca computer hotkey --app pid:<PID> --key "CmdOrCtrl+Y"`. The text reverts and then returns.
- **Confirm persistence.** Wait 400 ms and read `%APPDATA%\rovic\inki\data\notes.json`. The active note's serialized body contains `Hello Inki`.
- **Proof.** Archive the screenshot from `orca computer get-app-state --app pid:<PID>` into `target/verify-artifacts/<run-id>/rich-text-editing/` and copy `notes.json` to `target/verify-artifacts/<run-id>/rich-text-editing/notes.json`.

## Gotchas

- Click into the editor body before `type-text`; after launch or palette dismissal, focus may be on the sidebar or unattached.
- Check `%APPDATA%\rovic\inki\data\notes.json` only after >350 ms so the 300 ms debounce has flushed.
