# Inki

A native desktop notepad built with Rust and `egui` (`eframe`).

<img width="1920" height="1020" alt="Inki screenshot" src="https://github.com/user-attachments/assets/effe69e7-fbd8-480c-9cd6-c24d23e98b9d" />

## Features

- **Two-panel interface.** Collapsible note sidebar with drag-to-reorder cards, inline rename, delete confirmation, and 10 note labels.
- **Rich-text editing.** Supports headings (`H1` through `H3`), bold, italic, strikethrough, blockquotes, code blocks, bullet lists, numbered lists, task lists, dividers, and hyperlinks with unified undo and redo.
- **Command palette.** Press `Ctrl+K` (macOS `Cmd+K`) to search notes and run actions.
- **Editor-only zoom.** Press `Ctrl+Plus`, `Ctrl+Minus`, or `Ctrl+0` (macOS `Cmd+Plus`, `Cmd+Minus`, `Cmd+0`) to scale the note body between 50% and 200% without scaling the window chrome.
- **Atomic local persistence.** Debounces saves at 300 ms, writes `notes.json` atomically, and merges external edits without overwriting active drafts.
- **Import and export.** Exports and imports Markdown with YAML frontmatter, HTML, plain text, JSON (including legacy `localStorage` dumps), and CSV.
- **Light and dark themes.** Includes Geist and JetBrains Mono fonts, reduced-motion support, and persistent window size in `preferences.json`.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+N` / `Cmd+N` | Create a new note |
| `Ctrl+K` / `Cmd+K` | Toggle the command and note palette |
| `Ctrl+S` / `Cmd+S` | Export the active note |
| `Ctrl+Plus` / `Cmd+Plus` | Zoom editor text in |
| `Ctrl+Minus` / `Cmd+Minus` | Zoom editor text out |
| `Ctrl+0` / `Cmd+0` | Reset editor zoom |

## Project structure

```text
inki-app/
├── assets/
│   ├── fonts/          # Embedded Geist and JetBrains Mono fonts
│   └── icons/          # Application icon (favicon.png)
├── build.rs            # Embeds favicon.png into Windows release executables
├── Cargo.toml          # Single crate with optional `app` feature for eframe/egui
└── src/
    ├── document/       # Pure Rust rich-text model, undo stack, HTML and Markdown codecs
    ├── notebook/       # Pure Rust note collection, labels, atomic store, import/export
    ├── theme/          # Light/dark palettes, fonts, vector icons, motion helpers
    ├── ui/             # eframe app shell, sidebar, editor, rich-text bridge, palette, settings
    ├── lib.rs          # Public crate API and window bootstrap
    └── main.rs         # Desktop binary entry point
```

## Getting started

Run all Cargo commands from `inki-app/`.

```bash
cd inki-app
cargo run
```

To build a release binary:

```bash
cargo build --release
```

## Development checks

```bash
cd inki-app
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --no-default-features
cargo test
```

On Linux, building with the default `app` feature requires GTK3 and X11/Wayland development headers (`libgtk-3-dev`, `libxcb-render0-dev`, `libxcb-shape0-dev`, `libxcb-xfixes0-dev`, `libxkbcommon-dev`).
