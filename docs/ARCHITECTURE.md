# Inki Pure Rust + `egui` (`eframe`) Architecture

## Problem

Inki currently splits a minimal desktop notepad across two runtimes: a thin Tauri v2 host (`inki-app/src-tauri/`) with zero domain logic, and a SvelteKit 2 + Svelte 5 SPA (`inki-app/src/`) coupled to DOM `contenteditable`, `document.execCommand`, browser `localStorage`, and Web File APIs. Converting to pure Rust + `egui` (`eframe`) removes the WebView and Node/Vite toolchain while honoring four constraints from day one:

1. **No DOM `contenteditable` in `egui`**: `Note.content` currently stores raw HTML, and `egui::TextEdit` only edits plain UTF-8 strings via `egui::TextBuffer`.
2. **Persistence without `localStorage`**: `notes.svelte.ts` debounces saves at 300 ms, flushes synchronously before structural actions and exit, recovers corrupt payloads, and merges external updates without clobbering active unsaved drafts.
3. **Editor-only zoom**: `Ctrl/Cmd +/-/0` scales only the note body (`50..=200%`, step `10%`, session-only), whereas `egui` binds `Ctrl +/-/0` to whole-window zoom by default.
4. **0% idle CPU**: Immediate-mode UI should sleep until input, animation, external poll, or 300 ms debounce deadlines.

---

## Usage (caller's view)

### Quickstart (`src/main.rs`)

```rust
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    inki::run(inki::AppConfig::default())
}
```

### Call site 1: Headless notebook editing, labeling, and export

```rust
use inki::document::{FormatCommand, RichDoc};
use inki::notebook::{ExportFormat, LabelId, MoveDirection, Notebook};

let mut book = Notebook::open("C:/Users/example/AppData/Roaming/com.rovic.inki")?;

let id = book.add_note(None, RichDoc::empty(), &[]);
assert!(book.rename_note(&id, "  Release checklist  "));

book.edit_selected(|draft| {
    draft.body_mut().insert_text(0, "Ship native egui build");
    draft.body_mut().apply_format(FormatCommand::Bold, 0..4);
    draft.body_mut().apply_format(FormatCommand::Heading1, 0..22);
});

book.toggle_label(&id, LabelId::Feature);
book.move_note(&id, MoveDirection::Top);

let md = book.export_note(&id, ExportFormat::Markdown)?;
assert!(md.starts_with("---\ntitle: \"Release checklist\""));

book.flush()?;
```

### Call site 2: Importing legacy `localStorage` JSON or `.md` / `.txt` backups

```rust
use inki::notebook::{ExportFormat, Notebook};

let mut book = Notebook::open(temp_dir.path())?;
let legacy_dump = std::fs::read("inki-notes-localstorage.json")?;
let imported_ids = book.import_bytes("inki-notes-localstorage.json", &legacy_dump)?;
assert!(!imported_ids.is_empty());

let csv_backup = book.export_all(ExportFormat::Csv)?;
```

### Call site 3: `eframe::App` frame loop (`src/ui/mod.rs`)

```rust
impl eframe::App for InkiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.notebook.tick_persistence(std::time::Instant::now());
        self.handle_global_shortcuts(ctx);
        self.render_chrome(ctx);
        self.schedule_next_repaint(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = self.notebook.flush();
        let _ = self.prefs.save();
    }
}
```

---

## Module map

Single Cargo package (`inki`) replacing `inki-app/` with a library crate (`src/lib.rs`) and a thin desktop binary (`src/main.rs`). `egui` and `eframe` sit behind the default `app` feature so `cargo check --no-default-features` enforces compile-time isolation for `document` and `notebook`.

```text
inki-app/
├── Cargo.toml                  # [lib] name = "inki", [[bin]] name = "inki", default = ["app"]
├── assets/
│   ├── fonts/                  # Embedded Geist-Regular/Bold/Italic + GeistMono-Regular
│   └── icons/favicon.png
└── src/
    ├── main.rs                 # windows_subsystem + inki::run(AppConfig::default())
    ├── lib.rs                  # Public surface: AppConfig, InkiApp (#[cfg(feature = "app")]), run()
    ├── document/               # Pure Rust (0 egui/serde deps): RichDoc, FormatCommand, codecs
    │   ├── mod.rs              # RichDoc, LineKind, InlineMarks, MarkRun, UndoStack
    │   ├── html.rs             # Private: HTML <-> RichDoc parser & canonical emitter
    │   └── markdown.rs         # Private: Markdown + YAML frontmatter <-> RichDoc & plain text
    ├── notebook/               # Pure Rust (0 egui deps): Notebook, Note, LabelId, store, export/import
    │   ├── mod.rs              # Notebook, Note, NoteDraft, NoteId, MoveDirection, TickOutcome
    │   ├── labels.rs           # LabelId (10 variants) + exhaustive LabelMeta table
    │   ├── wire.rs             # Private: camelCase JSON, legacy localStorage import, atomic writer, mtime merge
    │   └── transfer.rs         # ExportFormat, ExportSpec, ExportError, ImportError
    ├── theme/                  # #[cfg(feature = "app")]: tokens, fonts, icons, MotionClock
    │   ├── mod.rs
    │   ├── visuals.rs
    │   └── icons.rs
    └── ui/                     # #[cfg(feature = "app")], private submodules except InkiApp
        ├── mod.rs              # InkiApp, UiCommand dispatcher, shortcuts, 768px breakpoint
        ├── sidebar.rs          # Note cards, drag ghost, inline rename, delete modal, ctx menu
        ├── editor.rs           # Title input, tag menu, UI FormatCommand layout table, empty state
        ├── rich_text.rs        # RichTextBridge (egui::TextBuffer + LayoutJob + galley decorations)
        ├── palette.rs          # Ctrl+K command & note fuzzy-filter modal
        └── platform.rs         # rfd file dialogs & preferences.json persistence
```

---

## Type sketch and signatures

### `src/document/mod.rs`

```rust
mod html;
mod markdown;

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HeadingLevel { H1, H2, H3 }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LineKind {
    #[default]
    Body,
    Heading(HeadingLevel),
    Blockquote,
    CodeBlock,
    BulletList,
    NumberedList,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct InlineMarks(u8);

impl InlineMarks {
    pub const NONE: Self = Self(0);
    pub const BOLD: Self = Self(1 << 0);
    pub const ITALIC: Self = Self(1 << 1);
    pub const STRIKETHROUGH: Self = Self(1 << 2);
    pub const CODE: Self = Self(1 << 3);
}

/// Invariants: `range.start < range.end <= doc.char_len()`, `!marks.is_empty()`,
/// `RichDoc::marks` is sorted, non-overlapping, and coalesced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkRun {
    pub range: Range<usize>,
    pub marks: InlineMarks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FormatCommand {
    Heading1, Heading2, Heading3,
    Bold, Italic, Strikethrough,
    CodeBlock, Blockquote, BulletList, NumberedList,
}

impl FormatCommand {
    pub const ALL: [Self; 10] = [
        Self::Heading1, Self::Heading2, Self::Heading3,
        Self::Bold, Self::Italic, Self::Strikethrough,
        Self::CodeBlock, Self::Blockquote, Self::BulletList, Self::NumberedList,
    ];
    pub const fn inline_mark(self) -> Option<InlineMarks> { todo!() }
}

/// Authoritative rich-text document.
/// Invariants: normalized `\n` endings, `lines.len() == text.split('\n').count()`,
/// `char_count == text.chars().count()`, char-indexed `marks`, unified `UndoStack`.
#[derive(Debug, Clone)]
pub struct RichDoc {
    text: String,
    char_count: usize,
    lines: Vec<LineKind>,
    marks: Vec<MarkRun>,
    revision: u64,
    undo: UndoStack,
}

impl RichDoc {
    pub fn empty() -> Self { todo!() }
    pub fn from_plain_text(raw: &str) -> Self { todo!() }
    pub fn from_html(raw_html: &str) -> Self { todo!() }
    pub fn from_markdown(raw_md: &str) -> (Option<MarkdownMeta>, Self) { todo!() }
    pub fn as_str(&self) -> &str { &self.text }
    pub fn char_len(&self) -> usize { self.char_count }
    pub fn revision(&self) -> u64 { self.revision }
    pub fn lines(&self) -> &[LineKind] { &self.lines }
    pub fn marks(&self) -> &[MarkRun] { &self.marks }
    pub fn iter_lines(&self) -> impl Iterator<Item = StyledLine<'_>> { std::iter::empty() }
    pub fn insert_text(&mut self, char_index: usize, inserted: &str) -> usize { todo!() }
    pub fn insert_text_with_marks(&mut self, char_index: usize, inserted: &str, pending_marks: InlineMarks, now_ms: Option<u64>) -> usize { todo!() }
    pub fn delete_char_range(&mut self, char_range: Range<usize>) { todo!() }
    pub fn apply_format(&mut self, cmd: FormatCommand, selection: Range<usize>) -> bool { todo!() }
    pub fn try_exit_empty_list_at(&mut self, char_index: usize) -> bool { todo!() }
    pub fn undo(&mut self) -> Option<usize> { todo!() }
    pub fn redo(&mut self) -> Option<usize> { todo!() }
    pub fn to_html(&self) -> String { html::emit_html(self) }
    pub fn to_markdown(&self) -> String { markdown::emit_markdown(self) }
    pub fn to_plain_text(&self) -> String { markdown::emit_plain_text(self) }
    pub fn preview(&self, max_chars: usize) -> String { todo!() }
}
```

### `src/notebook/mod.rs`

```rust
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NoteId(String); // Accepts any non-whitespace legacy ID or new UUIDv4

#[derive(Debug, Clone)]
pub struct Note {
    id: NoteId,
    title: String,
    body: RichDoc,
    created_at_ms: u64,
    updated_at_ms: u64,
    position: usize,
    labels: Vec<LabelId>,
}

pub struct Notebook {
    notes: Vec<Note>, // Sorted with notes[i].position == i
    selected: Option<NoteId>,
    dirty_deadline: Option<Instant>,
    active_dirty: bool,
    last_error: Option<StoreError>,
    store: wire::Store, // Implements Drop to flush and join writer thread
}

impl Notebook {
    pub fn open(data_dir: impl AsRef<Path>) -> Result<Self, StoreError> { todo!() }
    pub fn notes(&self) -> &[Note] { &self.notes }
    pub fn selected(&self) -> Option<&Note> { todo!() }
    pub fn last_save_error(&self) -> Option<&StoreError> { self.last_error.as_ref() }
    pub fn edit_selected<R>(&mut self, f: impl FnOnce(&mut NoteDraft<'_>) -> R) -> Option<R> { todo!() }
    pub fn add_note(&mut self, title: Option<&str>, body: RichDoc, labels: &[LabelId]) -> NoteId { todo!() }
    pub fn select_note(&mut self, id: Option<&NoteId>) -> bool { todo!() }
    pub fn rename_note(&mut self, id: &NoteId, title: &str) -> bool { todo!() }
    pub fn toggle_label(&mut self, id: &NoteId, label: LabelId) -> bool { todo!() }
    pub fn delete_note(&mut self, id: &NoteId) -> bool { todo!() }
    pub fn duplicate_note(&mut self, id: &NoteId) -> Option<NoteId> { todo!() }
    pub fn reorder_note(&mut self, id: &NoteId, target_index: usize) -> bool { todo!() }
    pub fn move_note(&mut self, id: &NoteId, dir: MoveDirection) -> bool { todo!() }
    pub fn tick_persistence(&mut self, now: Instant) -> TickOutcome { todo!() }
    pub fn next_persistence_wakeup(&self) -> Option<Instant> { todo!() } // Min of dirty_deadline and external poll
    pub fn flush(&mut self) -> Result<(), StoreError> { todo!() }
    pub fn export_note(&mut self, id: &NoteId, format: ExportFormat) -> Result<String, ExportError> { todo!() }
    pub fn export_all(&mut self, format: ExportFormat) -> Result<String, ExportError> { todo!() }
    pub fn import_bytes(&mut self, filename: &str, bytes: &[u8]) -> Result<Vec<NoteId>, ImportError> { todo!() }
}
```

---

## Shape

`RichDoc` and `Notebook` own all document and collection invariants behind deep, `egui`-free APIs, while `ui::rich_text::RichTextBridge` borrows `&mut RichDoc` for a single frame as an `egui::TextBuffer`. Typing inside `InkiApp` runs through `Notebook::edit_selected(|draft| ...)`, which checks `title` and `body.revision()` on return to bump `updated_at_ms` and arm the 300 ms save deadline automatically (`per boundary-discipline` and `encode-lessons-in-structure`). Private `wire::Store` isolates camelCase JSON, HTML conversion, background atomic temp+rename writes, and mtime merge.

---

## Synthesis decision

Candidate 1 (`RichDoc` + `Notebook` + Thin `egui` Shell) is the base because it scored 22/25 against Candidate 2's 12/25 in cross-judge evaluation. Candidate 1 solves WYSIWYG rich editing, unified text+formatting undo, editor-only zoom, legacy non-UUID `NoteId`s, and deep single-owner persistence up front.

Grafts folded from Candidate 2 and red-flag review:

1. **Legacy `localStorage` `{ notes, selectedNoteId }` import**: Added into `Notebook::import_bytes` and `wire` so users can import raw WebView dumps directly, without probing OS-specific WebView2/WebKit/WKWebView internal storage files.
2. **Surfaced persistence errors (`last_save_error`)**: Added `last_error: Option<StoreError>` to `Notebook` so background write failures are visible to `InkiApp`.
3. **Explicit `_ms` timestamp naming and `thiserror` error types**: Adopted `created_at_ms` / `updated_at_ms` and `thiserror::Error` (removing `serde_json::Error` from `ExportError`).
4. **Compile-time `egui` fence**: Gated `theme` and `ui` behind `#[cfg(feature = "app")]` instead of splitting into a two-crate workspace.
5. **UI layout separation**: Moved `inline_group`, `in_overflow`, and `context_group` out of `document` into `ui::editor`, wired `now_ms` into `RichTextBridge`, keyed `TextEdit::id` on `NoteId`, and added `Drop` to `wire::Store`.

---

## Tradeoffs accepted

- We accept single-crate `pub(crate)` encapsulation with a Cargo `app` feature gate in exchange for zero cross-crate pass-through boilerplate.
- We accept single-level `LineKind` blocks plus character-indexed `MarkRun` spans inside one `egui::TextEdit` in exchange for native OS clipboard, IME, and cross-block selection.
- We accept capturing `Ctrl+Z` / `Ctrl+Y` in `RichDoc` in exchange for overriding `egui`'s text-only undoer so text and formatting share one history.
- We accept atomic temp+rename JSON (`notes.json`) with 1-second mtime polling in exchange for SQLite, preserving human-readable backup compatibility.

---

## Alternatives considered

1. **Markdown-source `NoteBody` + two-crate workspace (`inki-core` + `inki-app`) + `UiIntent` loop (Candidate 2)**: Rejected because it changes Inki from WYSIWYG to a visible-syntax Markdown editor, exposes `NoteBody` Markdown representation publicly, splits ownership across `Notebook`/`SaveScheduler`/`JsonFileStore` and `UiIntent` shadow buffers, and scales the entire window on zoom.
2. **Multi-block widget stack (`Vec<Block>` with separate `TextEdit` per paragraph)**: Rejected because it exposes cross-block selection, copy/cut, and arrow navigation complexity to `ui`.

---

## Next implementation step

Install the Rust toolchain (`rustup` / `cargo` / `rustc`), then scaffold `inki-app/Cargo.toml`, `src/document/`, and `src/notebook/` on `feat/egui-rewrite` and verify round-trip unit tests via `cargo test --no-default-features` before replacing the SvelteKit/Tauri files and wiring `eframe` UI views.
