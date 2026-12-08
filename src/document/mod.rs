mod autoformat;
mod html;
mod markdown;

use std::ops::Range;

/// Heading depth supported by the editor and HTML/Markdown codecs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HeadingLevel {
    H1,
    H2,
    H3,
}

/// Block style for a single `\n`-delimited logical line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LineKind {
    #[default]
    Body,
    Heading(HeadingLevel),
    Blockquote,
    CodeBlock,
    BulletList,
    NumberedList,
    TaskList {
        checked: bool,
    },
    Divider,
}

/// Inline text marks stored as a compact bitmask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct InlineMarks(u8);

impl InlineMarks {
    pub const NONE: Self = Self(0);
    pub const BOLD: Self = Self(1 << 0);
    pub const ITALIC: Self = Self(1 << 1);
    pub const STRIKETHROUGH: Self = Self(1 << 2);
    pub const CODE: Self = Self(1 << 3);

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn has(self, flag: Self) -> bool {
        (self.0 & flag.0) == flag.0
    }

    pub const fn with(self, flag: Self) -> Self {
        Self(self.0 | flag.0)
    }

    pub const fn without(self, flag: Self) -> Self {
        Self(self.0 & !flag.0)
    }

    pub const fn toggled(self, flag: Self) -> Self {
        Self(self.0 ^ flag.0)
    }
}

/// Styled character range within a `RichDoc`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkRun {
    pub range: Range<usize>,
    pub marks: InlineMarks,
}

/// Formatting actions exposed in the editor UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FormatCommand {
    Heading1,
    Heading2,
    Heading3,
    Bold,
    Italic,
    Strikethrough,
    CodeBlock,
    Blockquote,
    BulletList,
    NumberedList,
    Checklist,
    Divider,
}

impl FormatCommand {
    pub const ALL: [Self; 12] = [
        Self::Heading1,
        Self::Heading2,
        Self::Heading3,
        Self::Bold,
        Self::Italic,
        Self::Strikethrough,
        Self::CodeBlock,
        Self::Blockquote,
        Self::BulletList,
        Self::NumberedList,
        Self::Checklist,
        Self::Divider,
    ];

    /// Returns the inline mark flag for inline-toggleable commands (`None` for block-only).
    pub const fn inline_mark(self) -> Option<InlineMarks> {
        match self {
            Self::Bold => Some(InlineMarks::BOLD),
            Self::Italic => Some(InlineMarks::ITALIC),
            Self::Strikethrough => Some(InlineMarks::STRIKETHROUGH),
            Self::CodeBlock => Some(InlineMarks::CODE),
            Self::Heading1
            | Self::Heading2
            | Self::Heading3
            | Self::Blockquote
            | Self::BulletList
            | Self::NumberedList
            | Self::Checklist
            | Self::Divider => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinkKind {
    Url,
    File,
    Attachment,
}

/// Validated link or media target constructed at UI/codec boundaries.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LinkTarget {
    raw: String,
    kind: LinkKind,
    is_image: bool,
}

impl LinkTarget {
    pub fn parse_user_input(raw: &str, force_image: bool) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let kind = classify_target(trimmed);
        let is_image = force_image || has_image_extension(trimmed);
        Some(Self {
            raw: trimmed.to_owned(),
            kind,
            is_image,
        })
    }

    pub fn from_wire(raw: &str, is_image: bool) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let kind = classify_target(trimmed);
        Some(Self {
            raw: trimmed.to_owned(),
            kind,
            is_image: is_image || has_image_extension(trimmed),
        })
    }

    pub fn attachment(relative_path: String, is_image: bool) -> Self {
        Self {
            raw: relative_path,
            kind: LinkKind::Attachment,
            is_image,
        }
    }

    pub fn as_str(&self) -> &str {
        &self.raw
    }

    pub const fn kind(&self) -> LinkKind {
        self.kind
    }

    pub const fn is_image(&self) -> bool {
        self.is_image
    }

    /// True when this target refers to a local/attached image suitable for in-app viewing.
    pub const fn is_local_image(&self) -> bool {
        self.is_image && !matches!(self.kind, LinkKind::Url)
    }
}

fn classify_target(raw: &str) -> LinkKind {
    if raw.starts_with("attachments/") || raw.starts_with("attachments\\") {
        LinkKind::Attachment
    } else if raw.starts_with("http://")
        || raw.starts_with("https://")
        || raw.starts_with("mailto:")
    {
        LinkKind::Url
    } else {
        LinkKind::File
    }
}

pub fn has_image_extension(path: &str) -> bool {
    let base = path.split(['?', '#']).next().unwrap_or(path);
    let ext = base.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
    )
}

/// Hyperlink or media reference attached to a character range in `RichDoc`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRun {
    pub range: Range<usize>,
    pub target: LinkTarget,
}

/// Validated link label + target descriptor passed to batch insertion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkInsert {
    pub label: String,
    pub target: LinkTarget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionFormatState {
    pub line_kind: Option<LineKind>,
    pub marks: InlineMarks,
    pub has_link: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DocSnapshot {
    text: String,
    lines: Vec<LineKind>,
    marks: Vec<MarkRun>,
    links: Vec<LinkRun>,
    cursor_hint: usize,
}

const MAX_UNDO_DEPTH: usize = 128;
const TYPING_COALESCE_MS: u64 = 600;

#[derive(Debug, Clone, Default)]
struct UndoStack {
    undo: Vec<DocSnapshot>,
    redo: Vec<DocSnapshot>,
    last_typing_ms: Option<u64>,
    last_typing_cursor: Option<usize>,
}

/// Outcome returned by `RichDoc::insert_typed_text` so `TextBuffer` adapters can keep
/// external widget cursors synchronized when live auto-formatting rewrites symbols.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedEditOutcome {
    pub raw_inserted_chars: usize,
    pub cursor_after: usize,
    pub autoformatted: bool,
}

/// Authoritative rich-text document for a note body.
#[derive(Debug, Clone)]
pub struct RichDoc {
    text: String,
    char_count: usize,
    lines: Vec<LineKind>,
    marks: Vec<MarkRun>,
    links: Vec<LinkRun>,
    revision: u64,
    undo: UndoStack,
    suppress_inherit_at: Option<usize>,
}

/// Read-only view of one logical line with its list ordinal and byte/char offsets.
#[derive(Debug, Clone)]
pub struct StyledLine<'a> {
    pub line_index: usize,
    pub kind: LineKind,
    pub list_ordinal: Option<usize>,
    pub text: &'a str,
    pub byte_range: Range<usize>,
    pub char_range: Range<usize>,
}

/// Optional frontmatter extracted during Markdown import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownMeta {
    pub title: Option<String>,
    pub created_at_ms: Option<u64>,
    pub updated_at_ms: Option<u64>,
}

impl RichDoc {
    pub fn empty() -> Self {
        Self {
            text: String::new(),
            char_count: 0,
            lines: vec![LineKind::Body],
            marks: Vec::new(),
            links: Vec::new(),
            revision: 0,
            undo: UndoStack::default(),
            suppress_inherit_at: None,
        }
    }

    pub fn from_parts(text: String, lines: Vec<LineKind>, marks: Vec<MarkRun>) -> Self {
        Self::from_parts_with_links(text, lines, marks, Vec::new())
    }

    pub fn from_parts_with_links(
        text: String,
        lines: Vec<LineKind>,
        marks: Vec<MarkRun>,
        links: Vec<LinkRun>,
    ) -> Self {
        let normalized = normalize_newlines(&text);
        let char_count = normalized.chars().count();
        let line_count = normalized.split('\n').count().max(1);
        let mut norm_lines = lines;
        norm_lines.resize(line_count, LineKind::Body);
        let mut doc = Self {
            text: normalized,
            char_count,
            lines: norm_lines,
            marks,
            links,
            revision: 0,
            undo: UndoStack::default(),
            suppress_inherit_at: None,
        };
        doc.normalize_marks();
        doc.normalize_links();
        doc
    }

    pub fn from_plain_text(raw: &str) -> Self {
        let normalized = normalize_newlines(raw);
        let char_count = normalized.chars().count();
        let line_count = normalized.split('\n').count().max(1);
        Self {
            text: normalized,
            char_count,
            lines: vec![LineKind::Body; line_count],
            marks: Vec::new(),
            links: Vec::new(),
            revision: 0,
            undo: UndoStack::default(),
            suppress_inherit_at: None,
        }
    }

    pub fn from_html(raw_html: &str) -> Self {
        html::parse_html(raw_html)
    }

    pub fn from_markdown(raw_md: &str) -> (Option<MarkdownMeta>, Self) {
        markdown::parse_markdown(raw_md)
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn char_len(&self) -> usize {
        self.char_count
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Clones the current document state without copying up to 128 `UndoStack`
    /// snapshots, for off-thread serialization.
    pub fn clone_without_undo(&self) -> Self {
        Self {
            text: self.text.clone(),
            char_count: self.char_count,
            lines: self.lines.clone(),
            marks: self.marks.clone(),
            links: self.links.clone(),
            revision: self.revision,
            undo: UndoStack::default(),
            suppress_inherit_at: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn lines(&self) -> &[LineKind] {
        &self.lines
    }

    pub fn marks(&self) -> &[MarkRun] {
        &self.marks
    }

    pub fn links(&self) -> &[LinkRun] {
        &self.links
    }

    pub fn link_at_char(&self, char_index: usize) -> Option<&LinkRun> {
        self.links
            .iter()
            .find(|r| r.range.start <= char_index && char_index < r.range.end)
    }

    pub fn iter_lines(&self) -> impl Iterator<Item = StyledLine<'_>> {
        let mut byte_start = 0usize;
        let mut char_start = 0usize;
        let mut numbered_run = 0usize;

        self.text
            .split('\n')
            .enumerate()
            .map(move |(idx, line_str)| {
                let kind = self.lines.get(idx).copied().unwrap_or(LineKind::Body);
                let list_ordinal = if kind == LineKind::NumberedList {
                    numbered_run += 1;
                    Some(numbered_run)
                } else {
                    numbered_run = 0;
                    None
                };
                let byte_end = byte_start + line_str.len();
                let line_chars = line_str.chars().count();
                let char_end = char_start + line_chars;
                let item = StyledLine {
                    line_index: idx,
                    kind,
                    list_ordinal,
                    text: line_str,
                    byte_range: byte_start..byte_end,
                    char_range: char_start..char_end,
                };
                byte_start = byte_end + 1;
                char_start = char_end + 1;
                item
            })
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undo.redo.is_empty()
    }

    pub fn insert_text(&mut self, char_index: usize, inserted: &str) -> usize {
        self.insert_text_with_marks(char_index, inserted, InlineMarks::NONE, None)
    }

    /// Inserts typed text and optionally converts completed Markdown prefixes,
    /// dividers, fenced code triggers, inline delimiters, and `[label](url)` links.
    pub fn insert_typed_text(
        &mut self,
        char_index: usize,
        inserted: &str,
        pending_marks: InlineMarks,
        now_ms: Option<u64>,
        autoformat_markdown: bool,
    ) -> TypedEditOutcome {
        let norm = normalize_newlines(inserted);
        let pos = char_index.min(self.char_count);
        let raw_inserted_chars = self.insert_text_with_marks(pos, &norm, pending_marks, now_ms);
        if !autoformat_markdown || raw_inserted_chars == 0 {
            return TypedEditOutcome {
                raw_inserted_chars,
                cursor_after: pos + raw_inserted_chars,
                autoformatted: false,
            };
        }
        if let Some(cursor_after) =
            autoformat::try_autoformat_at(self, pos, &norm, raw_inserted_chars)
        {
            TypedEditOutcome {
                raw_inserted_chars,
                cursor_after,
                autoformatted: true,
            }
        } else {
            TypedEditOutcome {
                raw_inserted_chars,
                cursor_after: pos + raw_inserted_chars,
                autoformatted: false,
            }
        }
    }

    pub fn insert_text_with_marks(
        &mut self,
        char_index: usize,
        inserted: &str,
        pending_marks: InlineMarks,
        now_ms: Option<u64>,
    ) -> usize {
        let norm = normalize_newlines(inserted);
        if norm.is_empty() {
            return 0;
        }
        let pos = char_index.min(self.char_count);
        let delta = norm.chars().count();

        let should_coalesce = match (
            now_ms,
            self.undo.last_typing_ms,
            self.undo.last_typing_cursor,
        ) {
            (Some(now), Some(prev), Some(prev_cur)) => {
                delta == 1
                    && norm != "\n"
                    && prev_cur == pos
                    && now.saturating_sub(prev) <= TYPING_COALESCE_MS
            }
            _ => false,
        };
        if !should_coalesce {
            self.push_undo(pos);
        }
        self.undo.last_typing_ms = now_ms;
        self.undo.last_typing_cursor = Some(pos + delta);

        self.insert_normalized_without_undo(pos, &norm, pending_marks, true);
        self.revision += 1;
        delta
    }

    /// Atomically replaces `selection` with `inserted` text (applying `pending_marks`)
    /// in a single undo snapshot. Returns the post-paste caret range.
    pub fn replace_range_with_text(
        &mut self,
        selection: Range<usize>,
        inserted: &str,
        pending_marks: InlineMarks,
    ) -> Range<usize> {
        let start = selection.start.min(self.char_count);
        let end = selection.end.min(self.char_count).max(start);
        let norm = normalize_newlines(inserted);
        if start == end && norm.is_empty() {
            return start..start;
        }
        self.push_undo(end);
        self.undo.last_typing_ms = None;
        self.undo.last_typing_cursor = None;

        if start < end {
            self.delete_range_without_undo(start, end);
        }
        let delta = if norm.is_empty() {
            0
        } else {
            self.insert_normalized_without_undo(start, &norm, pending_marks, true)
        };
        self.revision += 1;
        let caret = start + delta;
        caret..caret
    }

    fn insert_normalized_without_undo(
        &mut self,
        pos: usize,
        norm: &str,
        pending_marks: InlineMarks,
        continue_list_lines: bool,
    ) -> usize {
        let delta = norm.chars().count();
        if delta == 0 {
            return 0;
        }
        let byte_pos = self.char_to_byte(pos);
        let line_idx = self.line_index_at_char(pos);
        let line_end_char = self.line_char_end(line_idx);

        self.text.insert_str(byte_pos, norm);
        self.char_count += delta;

        let newline_count = norm.matches('\n').count();
        if newline_count > 0 {
            let cur_kind = self.lines[line_idx];
            let next_kind = if continue_list_lines {
                match cur_kind {
                    LineKind::Heading(_) if pos == line_end_char => LineKind::Body,
                    LineKind::BulletList
                    | LineKind::NumberedList
                    | LineKind::Blockquote
                    | LineKind::CodeBlock => cur_kind,
                    LineKind::TaskList { .. } => LineKind::TaskList { checked: false },
                    _ => LineKind::Body,
                }
            } else {
                LineKind::Body
            };
            let insert_at = line_idx + 1;
            for offset in 0..newline_count {
                let kind = if !continue_list_lines {
                    LineKind::Body
                } else if offset == 0 && pos == line_end_char {
                    next_kind
                } else if matches!(
                    cur_kind,
                    LineKind::BulletList
                        | LineKind::NumberedList
                        | LineKind::Blockquote
                        | LineKind::CodeBlock
                ) {
                    cur_kind
                } else if matches!(cur_kind, LineKind::TaskList { .. }) {
                    LineKind::TaskList { checked: false }
                } else {
                    LineKind::Body
                };
                self.lines.insert(insert_at + offset, kind);
            }
        } else if continue_list_lines && self.lines.get(line_idx) == Some(&LineKind::Divider) {
            self.lines[line_idx] = LineKind::Body;
        }

        let suppressed_pos = self.suppress_inherit_at.take();
        let mut inherited = pending_marks;
        if continue_list_lines && inherited.is_empty() && pos > 0 && suppressed_pos != Some(pos) {
            for run in &self.marks {
                if run.range.start < pos && pos <= run.range.end {
                    inherited = run.marks;
                    break;
                }
            }
        }

        self.shift_marks_on_insert(pos, delta);
        if continue_list_lines {
            self.shift_links_without_trailing_extend(pos, delta);
        } else {
            self.shift_links_on_insert(pos, delta);
        }

        if !inherited.is_empty() {
            self.marks.push(MarkRun {
                range: pos..(pos + delta),
                marks: inherited,
            });
            self.normalize_marks();
        }

        delta
    }

    pub fn delete_char_range(&mut self, char_range: Range<usize>) {
        let start = char_range.start.min(self.char_count);
        let end = char_range.end.min(self.char_count);
        if start >= end {
            return;
        }
        self.push_undo(end);
        self.undo.last_typing_ms = None;
        self.undo.last_typing_cursor = None;

        self.delete_range_without_undo(start, end);
        self.revision += 1;
    }

    fn shift_links_without_trailing_extend(&mut self, pos: usize, delta: usize) {
        for link in &mut self.links {
            if link.range.start >= pos {
                link.range.start += delta;
                link.range.end += delta;
            } else if link.range.end > pos {
                link.range.end += delta;
            }
        }
    }

    fn delete_range_without_undo(&mut self, start: usize, end: usize) {
        let start_byte = self.char_to_byte(start);
        let end_byte = self.char_to_byte(end);
        let deleted_newlines = self.text[start_byte..end_byte].matches('\n').count();
        let start_line = self.line_index_at_char(start);

        self.text.replace_range(start_byte..end_byte, "");
        self.char_count -= end - start;

        if deleted_newlines > 0 {
            let drain_start = (start_line + 1).min(self.lines.len());
            let drain_end = (drain_start + deleted_newlines).min(self.lines.len());
            self.lines.drain(drain_start..drain_end);
        }
        if self.lines.is_empty() {
            self.lines.push(LineKind::Body);
        }

        self.shift_marks_on_delete(start, end);
        self.shift_links_on_delete(start, end);
    }

    pub fn apply_format(&mut self, cmd: FormatCommand, selection: Range<usize>) -> bool {
        let start = selection.start.min(self.char_count);
        let end = selection.end.min(self.char_count);

        match cmd {
            FormatCommand::Bold | FormatCommand::Italic | FormatCommand::Strikethrough => {
                if start >= end {
                    return false;
                }
                let flag = cmd.inline_mark().expect("inline command has mark");
                self.push_undo(end);
                self.toggle_inline_mark(start..end, flag);
                self.revision += 1;
                true
            }
            FormatCommand::CodeBlock => {
                let start_line = self.line_index_at_char(start);
                let end_line = self.line_index_at_char(end);
                if start < end && start_line == end_line {
                    self.push_undo(end);
                    self.toggle_inline_mark(start..end, InlineMarks::CODE);
                    self.revision += 1;
                    true
                } else {
                    self.toggle_block_kind(start..end, LineKind::CodeBlock)
                }
            }
            FormatCommand::Heading1 => {
                self.toggle_block_kind(start..end, LineKind::Heading(HeadingLevel::H1))
            }
            FormatCommand::Heading2 => {
                self.toggle_block_kind(start..end, LineKind::Heading(HeadingLevel::H2))
            }
            FormatCommand::Heading3 => {
                self.toggle_block_kind(start..end, LineKind::Heading(HeadingLevel::H3))
            }
            FormatCommand::Blockquote => self.toggle_block_kind(start..end, LineKind::Blockquote),
            FormatCommand::BulletList => self.toggle_block_kind(start..end, LineKind::BulletList),
            FormatCommand::NumberedList => {
                self.toggle_block_kind(start..end, LineKind::NumberedList)
            }
            FormatCommand::Checklist => self.toggle_task_list(start..end),
            FormatCommand::Divider => self.insert_divider_at(start..end),
        }
    }

    pub fn toggle_task_at_line(&mut self, line_index: usize) -> bool {
        let Some(LineKind::TaskList { checked }) = self.lines.get(line_index).copied() else {
            return false;
        };
        let cursor = self.line_char_end(line_index);
        self.push_undo(cursor);
        self.lines[line_index] = LineKind::TaskList { checked: !checked };
        self.revision += 1;
        true
    }

    /// Atomically replaces `selection` with `items` separated by `separator` in a single
    /// undo snapshot. Preserves existing selected text when `items.len() == 1`, `selection`
    /// is non-empty, and `items[0].label.trim().is_empty()`.
    pub fn insert_links(
        &mut self,
        selection: Range<usize>,
        items: &[LinkInsert],
        separator: &str,
    ) -> Range<usize> {
        let start = selection.start.min(self.char_count);
        let end = selection.end.min(self.char_count).max(start);
        if items.is_empty() {
            return start..start;
        }

        self.push_undo(end);
        self.undo.last_typing_ms = None;
        self.undo.last_typing_cursor = None;

        if items.len() == 1 && start < end && items[0].label.trim().is_empty() {
            let link_range = start..end;
            self.links
                .retain(|l| l.range.end <= link_range.start || l.range.start >= link_range.end);
            self.links.push(LinkRun {
                range: link_range.clone(),
                target: items[0].target.clone(),
            });
            self.normalize_links();
            self.revision += 1;
            return link_range;
        }

        if start < end {
            self.delete_range_without_undo(start, end);
        }

        let norm_sep = normalize_newlines(separator);
        let mut cursor = start;
        let mut new_links = Vec::with_capacity(items.len());

        for (idx, item) in items.iter().enumerate() {
            if idx > 0 && !norm_sep.is_empty() {
                cursor += self.insert_normalized_without_undo(
                    cursor,
                    &norm_sep,
                    InlineMarks::NONE,
                    false,
                );
            }
            let trimmed = item.label.trim();
            let text_to_insert = if trimmed.is_empty() {
                item.target.as_str()
            } else {
                trimmed
            };
            let norm = normalize_newlines(text_to_insert);
            let delta =
                self.insert_normalized_without_undo(cursor, &norm, InlineMarks::NONE, false);
            let run_range = cursor..(cursor + delta);
            new_links.push(LinkRun {
                range: run_range,
                target: item.target.clone(),
            });
            cursor += delta;
        }

        let total_range = start..cursor;
        self.links
            .retain(|l| l.range.end <= total_range.start || l.range.start >= total_range.end);
        self.links.extend(new_links);
        self.normalize_links();
        self.revision += 1;
        total_range
    }

    pub fn insert_link(
        &mut self,
        selection: Range<usize>,
        label: &str,
        target: LinkTarget,
    ) -> Range<usize> {
        self.insert_links(
            selection,
            &[LinkInsert {
                label: label.to_owned(),
                target,
            }],
            "",
        )
    }

    pub fn remove_link_at(&mut self, selection: Range<usize>) -> bool {
        let start = selection.start.min(self.char_count);
        let end = selection.end.min(self.char_count).max(start);
        let before = self.links.len();
        let matches = |r: &Range<usize>| {
            if start == end {
                r.start <= start && start < r.end
            } else {
                r.start < end && r.end > start
            }
        };
        if !self.links.iter().any(|l| matches(&l.range)) {
            return false;
        }
        self.push_undo(end);
        self.links.retain(|l| !matches(&l.range));
        if self.links.len() != before {
            self.revision += 1;
            true
        } else {
            false
        }
    }

    pub fn selection_format_state(&self, selection: Range<usize>) -> SelectionFormatState {
        let start = selection.start.min(self.char_count);
        let end = selection.end.min(self.char_count).max(start);
        let start_line = self.line_index_at_char(start);
        let end_line = self.line_index_at_char(end);
        let first_kind = self
            .lines
            .get(start_line)
            .copied()
            .unwrap_or(LineKind::Body);
        let uniform = (start_line..=end_line)
            .all(|i| self.lines.get(i).copied().unwrap_or(LineKind::Body) == first_kind);
        let line_kind = if uniform { Some(first_kind) } else { None };

        let marks = if start < end {
            let mut active = InlineMarks::NONE;
            for flag in [
                InlineMarks::BOLD,
                InlineMarks::ITALIC,
                InlineMarks::STRIKETHROUGH,
                InlineMarks::CODE,
            ] {
                if self.range_has_mark(start..end, flag) {
                    active = active.with(flag);
                }
            }
            active
        } else {
            self.marks_at_char(start)
        };

        let has_link = if start == end {
            self.link_at_char(start).is_some()
        } else {
            self.links
                .iter()
                .any(|l| l.range.start < end && l.range.end > start)
        };

        SelectionFormatState {
            line_kind,
            marks,
            has_link,
        }
    }

    pub fn try_exit_empty_list_at(&mut self, char_index: usize) -> bool {
        let pos = char_index.min(self.char_count);
        let line_idx = self.line_index_at_char(pos);
        let kind = self.lines.get(line_idx).copied().unwrap_or(LineKind::Body);
        if !matches!(
            kind,
            LineKind::BulletList | LineKind::NumberedList | LineKind::TaskList { .. }
        ) {
            return false;
        }
        let line_empty = self
            .iter_lines()
            .nth(line_idx)
            .is_some_and(|l| l.text.is_empty());
        if !line_empty {
            return false;
        }
        self.push_undo(pos);
        self.lines[line_idx] = LineKind::Body;
        self.revision += 1;
        true
    }

    pub fn try_backspace_list_at(&mut self, char_index: usize) -> bool {
        let pos = char_index.min(self.char_count);
        let line_idx = self.line_index_at_char(pos);
        if pos != self.line_char_start(line_idx) {
            return false;
        }
        let kind = self.lines.get(line_idx).copied().unwrap_or(LineKind::Body);
        if !matches!(
            kind,
            LineKind::BulletList
                | LineKind::NumberedList
                | LineKind::TaskList { .. }
                | LineKind::Blockquote
        ) {
            return false;
        }
        self.push_undo(pos);
        self.lines[line_idx] = LineKind::Body;
        self.revision += 1;
        true
    }

    pub fn undo(&mut self) -> Option<usize> {
        let prev = self.undo.undo.pop()?;
        let current = DocSnapshot {
            text: self.text.clone(),
            lines: self.lines.clone(),
            marks: self.marks.clone(),
            links: self.links.clone(),
            cursor_hint: prev.cursor_hint.min(self.char_count),
        };
        self.undo.redo.push(current);
        let cursor = prev.cursor_hint;
        self.restore_snapshot(prev);
        Some(cursor)
    }

    pub fn redo(&mut self) -> Option<usize> {
        let next = self.undo.redo.pop()?;
        let current = DocSnapshot {
            text: self.text.clone(),
            lines: self.lines.clone(),
            marks: self.marks.clone(),
            links: self.links.clone(),
            cursor_hint: next.cursor_hint.min(self.char_count),
        };
        self.undo.undo.push(current);
        let cursor = next.cursor_hint;
        self.restore_snapshot(next);
        Some(cursor)
    }

    pub fn to_html(&self) -> String {
        html::emit_html(self)
    }

    pub fn to_markdown(&self) -> String {
        markdown::emit_markdown(self)
    }

    pub fn to_plain_text(&self) -> String {
        markdown::emit_plain_text(self)
    }

    pub fn preview(&self, max_chars: usize) -> String {
        let mut out = String::new();
        self.preview_into(max_chars, &mut out);
        out
    }

    pub fn preview_into(&self, max_chars: usize, out: &mut String) {
        out.clear();
        if max_chars == 0 {
            return;
        }
        let mut written = 0usize;
        let mut prev_space = true;
        let mut link_idx = 0usize;
        for (char_idx, ch) in self.text.chars().enumerate() {
            while link_idx < self.links.len() && self.links[link_idx].range.end <= char_idx {
                link_idx += 1;
            }
            if let Some(run) = self.links.get(link_idx) {
                if run.range.start <= char_idx
                    && char_idx < run.range.end
                    && run.target.kind() == LinkKind::Attachment
                {
                    continue;
                }
            }
            if ch.is_whitespace() {
                if !prev_space {
                    out.push(' ');
                    written += 1;
                    prev_space = true;
                }
            } else {
                out.push(ch);
                written += 1;
                prev_space = false;
            }
            if written >= max_chars {
                break;
            }
        }
        while out.ends_with(' ') {
            out.pop();
        }
    }

    pub fn line_kind_at_char(&self, char_index: usize) -> LineKind {
        let idx = self.line_index_at_char(char_index.min(self.char_count));
        self.lines.get(idx).copied().unwrap_or(LineKind::Body)
    }

    pub fn marks_at_char(&self, char_index: usize) -> InlineMarks {
        let pos = char_index.min(self.char_count);
        for run in &self.marks {
            if run.range.start <= pos && pos < run.range.end {
                return run.marks;
            }
        }
        InlineMarks::NONE
    }

    fn toggle_task_list(&mut self, selection: Range<usize>) -> bool {
        let start_line = self.line_index_at_char(selection.start);
        let end_line = self.line_index_at_char(selection.end);
        let all_tasks = (start_line..=end_line)
            .all(|i| matches!(self.lines.get(i).copied(), Some(LineKind::TaskList { .. })));
        let next = if all_tasks {
            LineKind::Body
        } else {
            LineKind::TaskList { checked: false }
        };

        self.push_undo(selection.end);
        for i in start_line..=end_line {
            if let Some(slot) = self.lines.get_mut(i) {
                *slot = next;
            }
        }
        self.revision += 1;
        true
    }

    fn insert_divider_at(&mut self, selection: Range<usize>) -> bool {
        let pos = selection.end.min(self.char_count);
        let line_idx = self.line_index_at_char(pos);
        let line_empty = self
            .iter_lines()
            .nth(line_idx)
            .is_some_and(|l| l.text.is_empty());

        self.push_undo(pos);
        if line_empty {
            if let Some(slot) = self.lines.get_mut(line_idx) {
                *slot = LineKind::Divider;
            }
            if line_idx + 1 == self.lines.len() {
                self.text.push('\n');
                self.char_count += 1;
                self.lines.push(LineKind::Body);
            }
        } else {
            let line_end = self.line_char_end(line_idx);
            let byte_pos = self.char_to_byte(line_end);
            self.text.insert_str(byte_pos, "\n\n");
            self.char_count += 2;
            self.lines.insert(line_idx + 1, LineKind::Divider);
            self.lines.insert(line_idx + 2, LineKind::Body);
            self.shift_marks_on_insert(line_end, 2);
            self.shift_links_on_insert(line_end, 2);
        }
        self.revision += 1;
        true
    }

    fn shift_marks_on_insert(&mut self, pos: usize, delta: usize) {
        for run in &mut self.marks {
            if run.range.start >= pos {
                run.range.start += delta;
                run.range.end += delta;
            } else if run.range.end > pos {
                run.range.end += delta;
            }
        }
    }

    fn shift_links_on_insert(&mut self, pos: usize, delta: usize) {
        self.shift_links_without_trailing_extend(pos, delta);
    }

    fn shift_marks_on_delete(&mut self, start: usize, end: usize) {
        let delta = end - start;
        let mut next = Vec::with_capacity(self.marks.len());
        for mut run in self.marks.drain(..) {
            if run.range.end <= start {
                next.push(run);
            } else if run.range.start >= end {
                run.range.start -= delta;
                run.range.end -= delta;
                next.push(run);
            } else {
                let ns = run.range.start.min(start);
                let ne = if run.range.end > end {
                    run.range.end - delta
                } else {
                    start
                };
                if ns < ne {
                    next.push(MarkRun {
                        range: ns..ne,
                        marks: run.marks,
                    });
                }
            }
        }
        self.marks = next;
        self.normalize_marks();
    }

    fn shift_links_on_delete(&mut self, start: usize, end: usize) {
        let delta = end - start;
        let mut next = Vec::with_capacity(self.links.len());
        for mut link in self.links.drain(..) {
            if link.range.end <= start {
                next.push(link);
            } else if link.range.start >= end {
                link.range.start -= delta;
                link.range.end -= delta;
                next.push(link);
            } else {
                let ns = link.range.start.min(start);
                let ne = if link.range.end > end {
                    link.range.end - delta
                } else {
                    start
                };
                if ns < ne {
                    next.push(LinkRun {
                        range: ns..ne,
                        target: link.target,
                    });
                }
            }
        }
        self.links = next;
        self.normalize_links();
    }

    fn toggle_block_kind(&mut self, selection: Range<usize>, target: LineKind) -> bool {
        let start_line = self.line_index_at_char(selection.start);
        let end_line = self.line_index_at_char(selection.end);
        let all_match = (start_line..=end_line).all(|i| self.lines.get(i).copied() == Some(target));
        let next = if all_match { LineKind::Body } else { target };

        self.push_undo(selection.end);
        for i in start_line..=end_line {
            if let Some(slot) = self.lines.get_mut(i) {
                *slot = next;
            }
        }
        self.revision += 1;
        true
    }

    fn toggle_inline_mark(&mut self, range: Range<usize>, flag: InlineMarks) {
        let all_have = self.range_has_mark(range.clone(), flag);
        let mut points: Vec<usize> = vec![range.start, range.end];
        for run in &self.marks {
            points.push(run.range.start);
            points.push(run.range.end);
        }
        points.sort_unstable();
        points.dedup();

        let mut rebuilt = Vec::new();
        for win in points.windows(2) {
            let seg_start = win[0];
            let seg_end = win[1];
            if seg_start >= seg_end {
                continue;
            }
            let mut marks = self.marks_at_char(seg_start);
            if seg_start >= range.start && seg_end <= range.end {
                marks = if all_have {
                    marks.without(flag)
                } else {
                    marks.with(flag)
                };
            }
            if !marks.is_empty() {
                rebuilt.push(MarkRun {
                    range: seg_start..seg_end,
                    marks,
                });
            }
        }
        self.marks = rebuilt;
        self.normalize_marks();
    }

    fn range_has_mark(&self, range: Range<usize>, flag: InlineMarks) -> bool {
        if range.start >= range.end {
            return false;
        }
        let mut cursor = range.start;
        for run in &self.marks {
            if run.range.end <= cursor {
                continue;
            }
            if run.range.start > cursor {
                return false;
            }
            if !run.marks.has(flag) {
                return false;
            }
            cursor = run.range.end.min(range.end);
            if cursor >= range.end {
                return true;
            }
        }
        cursor >= range.end
    }

    fn normalize_marks(&mut self) {
        self.marks.retain(|r| {
            r.range.start < r.range.end && r.range.end <= self.char_count && !r.marks.is_empty()
        });
        if self.marks.len() <= 1 {
            return;
        }
        let mut points = Vec::with_capacity(self.marks.len() * 2);
        for r in &self.marks {
            points.push(r.range.start);
            points.push(r.range.end);
        }
        points.sort_unstable();
        points.dedup();

        let mut merged: Vec<MarkRun> = Vec::new();
        for win in points.windows(2) {
            let s = win[0];
            let e = win[1];
            if s >= e {
                continue;
            }
            let mut combined = InlineMarks::NONE;
            for r in &self.marks {
                if r.range.start <= s && e <= r.range.end {
                    combined = combined.with(r.marks);
                }
            }
            if combined.is_empty() {
                continue;
            }
            if let Some(last) = merged.last_mut() {
                if last.range.end == s && last.marks == combined {
                    last.range.end = e;
                    continue;
                }
            }
            merged.push(MarkRun {
                range: s..e,
                marks: combined,
            });
        }
        self.marks = merged;
    }

    fn normalize_links(&mut self) {
        self.links
            .retain(|l| l.range.start < l.range.end && l.range.end <= self.char_count);
        self.links.sort_by_key(|l| (l.range.start, l.range.end));
    }

    fn push_undo(&mut self, cursor_hint: usize) {
        self.undo.redo.clear();
        if self.undo.undo.len() >= MAX_UNDO_DEPTH {
            self.undo.undo.remove(0);
        }
        self.undo.undo.push(DocSnapshot {
            text: self.text.clone(),
            lines: self.lines.clone(),
            marks: self.marks.clone(),
            links: self.links.clone(),
            cursor_hint,
        });
    }

    fn clear_typing_coalesce(&mut self) {
        self.undo.last_typing_ms = None;
        self.undo.last_typing_cursor = None;
    }

    fn restore_snapshot(&mut self, snap: DocSnapshot) {
        self.text = snap.text;
        self.char_count = self.text.chars().count();
        self.lines = snap.lines;
        self.marks = snap.marks;
        self.links = snap.links;
        self.suppress_inherit_at = None;
        self.clear_typing_coalesce();
        self.revision += 1;
    }

    fn char_to_byte(&self, char_idx: usize) -> usize {
        if char_idx >= self.char_count {
            return self.text.len();
        }
        self.text
            .char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(self.text.len())
    }

    fn line_index_at_char(&self, char_idx: usize) -> usize {
        let mut count = 0usize;
        for (i, ch) in self.text.chars().enumerate() {
            if i >= char_idx {
                break;
            }
            if ch == '\n' {
                count += 1;
            }
        }
        count.min(self.lines.len().saturating_sub(1))
    }

    fn line_char_start(&self, line_idx: usize) -> usize {
        self.iter_lines()
            .nth(line_idx)
            .map(|l| l.char_range.start)
            .unwrap_or(self.char_count)
    }

    fn line_char_end(&self, line_idx: usize) -> usize {
        self.iter_lines()
            .nth(line_idx)
            .map(|l| l.char_range.end)
            .unwrap_or(self.char_count)
    }
}

pub(crate) fn normalize_newlines(raw: &str) -> String {
    raw.replace("\r\n", "\n").replace('\r', "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attachment_run(range: Range<usize>, path: &str, is_image: bool) -> LinkRun {
        LinkRun {
            range,
            target: LinkTarget::attachment(path.to_string(), is_image),
        }
    }

    #[test]
    fn preview_omits_attachment_only_note() {
        let doc = RichDoc::from_parts_with_links(
            "photo.png\nreport.pdf".to_string(),
            vec![LineKind::Body, LineKind::Body],
            vec![],
            vec![
                attachment_run(0..9, "attachments/photo.png", true),
                attachment_run(10..20, "attachments/report.pdf", false),
            ],
        );
        let mut out = String::new();
        doc.preview_into(64, &mut out);
        assert_eq!(out, "");
    }

    #[test]
    fn preview_omits_attachment_before_prose() {
        let doc = RichDoc::from_parts_with_links(
            "photo.png\nMeeting notes".to_string(),
            vec![LineKind::Body, LineKind::Body],
            vec![],
            vec![attachment_run(0..9, "attachments/photo.png", true)],
        );
        let mut out = String::new();
        doc.preview_into(64, &mut out);
        assert_eq!(out, "Meeting notes");
    }

    #[test]
    fn preview_collapses_space_around_inline_attachment() {
        let doc = RichDoc::from_parts_with_links(
            "Hello photo.png world".to_string(),
            vec![LineKind::Body],
            vec![],
            vec![attachment_run(6..15, "attachments/photo.png", true)],
        );
        let mut out = String::new();
        doc.preview_into(64, &mut out);
        assert_eq!(out, "Hello world");
    }

    #[test]
    fn preview_keeps_regular_url_links() {
        let url_target = LinkTarget::parse_user_input("https://example.com", false).unwrap();
        let doc = RichDoc::from_parts_with_links(
            "See Example site".to_string(),
            vec![LineKind::Body],
            vec![],
            vec![LinkRun {
                range: 4..11,
                target: url_target,
            }],
        );
        let mut out = String::new();
        doc.preview_into(64, &mut out);
        assert_eq!(out, "See Example site");
    }

    #[test]
    fn backspace_at_first_line_empty_bullet_clears_bullet_and_is_undoable() {
        let mut doc = RichDoc::from_parts(String::new(), vec![LineKind::BulletList], vec![]);
        assert!(doc.try_backspace_list_at(0));
        assert_eq!(doc.lines(), &[LineKind::Body]);
        assert_eq!(doc.undo(), Some(0));
        assert_eq!(doc.lines(), &[LineKind::BulletList]);
    }

    #[test]
    fn backspace_at_first_line_non_empty_bullet_clears_bullet_and_keeps_text() {
        let mut doc =
            RichDoc::from_parts("hello".to_string(), vec![LineKind::BulletList], vec![]);
        assert!(doc.try_backspace_list_at(0));
        assert_eq!(doc.lines(), &[LineKind::Body]);
        assert_eq!(doc.as_str(), "hello");
    }

    #[test]
    fn backspace_mid_line_leaves_bullet_intact() {
        let mut doc =
            RichDoc::from_parts("hello".to_string(), vec![LineKind::BulletList], vec![]);
        assert!(!doc.try_backspace_list_at(2));
        assert_eq!(doc.lines(), &[LineKind::BulletList]);
    }
}
