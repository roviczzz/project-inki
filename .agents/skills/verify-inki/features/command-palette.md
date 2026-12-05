# Command palette

The command palette (`Ctrl+K`) lets a user search notes by title/label/preview and run application actions from the keyboard.

## Sub-features

- `palette-toggle` opens with `Ctrl+K` and closes with `Escape` or scrim click.
- `palette-filter` filters commands and notes live as the user types.
- `palette-execute` runs the highlighted action or switches to the selected note on `Enter`.

## How to get to it (user POV)

- Press `Ctrl+K` anywhere in the main window.
- Type a query to filter items, use `ArrowDown` / `ArrowUp` to move selection, and press `Enter` (`Return`) to run.
- Press `Escape` to close without running an item.

## Driving it with orca computer

Preconditions:

- Inki is launched in isolation (`inki-verify.ps1 launch -RunId <run-id>`) and `doctor -RunId <run-id>` passes.

- **Open palette.** Press `Ctrl+K`. Run `orca computer hotkey --app pid:<PID> --key "CmdOrCtrl+K"`. `orca computer get-app-state --app pid:<PID>` shows the `command_palette` overlay and its input field.
- **Filter actions.** Type `Settings`. Run `orca computer type-text --app pid:<PID> --text "Settings"`. The filtered list narrows to `Open Application Settings`.
- **Execute action.** Press `Return`. Run `orca computer press-key --app pid:<PID> --key Return`. The palette closes and the `Settings` modal (`inki-settings-modal`) opens.
- **Close modal and verify toggle-cancel.** Press `Escape` to close Settings, then press `Ctrl+K` and `Escape`. Run `orca computer press-key --app pid:<PID> --key Escape`, `orca computer hotkey --app pid:<PID> --key "CmdOrCtrl+K"`, and `orca computer press-key --app pid:<PID> --key Escape`. The palette opens and closes cleanly.
- **Proof.** Archive the screenshots from `orca computer get-app-state --app pid:<PID>` (palette open and after executing) into `target/verify-artifacts/<run-id>/command-palette/`.

## Gotchas

- `palette.query` clears every time the palette opens; do not assume a previous filter persists.
- If no items match the query, `Return` is a no-op and the palette stays open.
