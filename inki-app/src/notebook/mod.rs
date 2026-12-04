mod labels;
mod transfer;
mod wire;

pub use labels::{LabelId, LabelMeta};
pub use transfer::{ExportError, ExportFormat, ExportSpec, ImportError};

use crate::document::{has_image_extension, LinkKind, LinkTarget, RichDoc};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use thiserror::Error;
use uuid::Uuid;

const SAVE_DEBOUNCE: Duration = Duration::from_millis(300);
const EXTERNAL_POLL_INTERVAL: Duration = Duration::from_secs(1);

/// Non-empty identifier for a `Note`, preserving legacy non-UUID string IDs.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NoteId(String);

impl NoteId {
    pub fn new_v4() -> Self {
        Self(Uuid::new_v4().to_string())
    }

    pub fn parse(raw: &str) -> Option<Self> {
        (!raw.trim().is_empty()).then(|| Self(raw.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDirection {
    Up,
    Down,
    Top,
    Bottom,
}

/// Source/authored document format for a note, driving default editor typography.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NoteFormat {
    #[default]
    Markdown,
    PlainText,
}

impl NoteFormat {
    pub const ALL: [Self; 2] = [Self::Markdown, Self::PlainText];

    pub const fn is_markdown(self) -> bool {
        matches!(self, Self::Markdown)
    }

    pub const fn wire_key(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::PlainText => "plain-text",
        }
    }

    pub fn from_wire(raw: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|f| f.wire_key() == raw)
    }

    pub fn from_extension(ext: &str) -> Self {
        match ext.trim_start_matches('.').to_ascii_lowercase().as_str() {
            "md" | "markdown" => Self::Markdown,
            _ => Self::PlainText,
        }
    }
}

/// Domain note entity with private fields to uphold collection invariants.
#[derive(Debug, Clone)]
pub struct Note {
    id: NoteId,
    title: String,
    body: RichDoc,
    format: NoteFormat,
    created_at_ms: u64,
    updated_at_ms: u64,
    position: usize,
    labels: Vec<LabelId>,
}

impl Note {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn from_sanitized(
        id: NoteId,
        title: String,
        body: RichDoc,
        format: NoteFormat,
        created_at_ms: u64,
        updated_at_ms: u64,
        position: usize,
        labels: Vec<LabelId>,
    ) -> Self {
        Self {
            id,
            title,
            body,
            format,
            created_at_ms,
            updated_at_ms,
            position,
            labels,
        }
    }

    pub(super) fn set_position(&mut self, pos: usize) {
        self.position = pos;
    }

    pub fn id(&self) -> &NoteId {
        &self.id
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn body(&self) -> &RichDoc {
        &self.body
    }

    pub const fn format(&self) -> NoteFormat {
        self.format
    }

    pub fn created_at_ms(&self) -> u64 {
        self.created_at_ms
    }

    pub fn updated_at_ms(&self) -> u64 {
        self.updated_at_ms
    }

    pub fn position(&self) -> usize {
        self.position
    }

    pub fn labels(&self) -> &[LabelId] {
        &self.labels
    }
}

/// Scoped mutable handle passed to `Notebook::edit_selected`.
pub struct NoteDraft<'a> {
    note: &'a mut Note,
}

impl<'a> NoteDraft<'a> {
    pub fn id(&self) -> &NoteId {
        &self.note.id
    }

    pub fn title(&self) -> &str {
        &self.note.title
    }

    pub fn title_mut(&mut self) -> &mut String {
        &mut self.note.title
    }

    pub fn body(&self) -> &RichDoc {
        &self.note.body
    }

    pub fn body_mut(&mut self) -> &mut RichDoc {
        &mut self.note.body
    }

    pub fn labels(&self) -> &[LabelId] {
        &self.note.labels
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TickOutcome {
    Idle,
    SavedSnapshot,
    MergedExternal,
}

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("storage I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid data directory")]
    InvalidDataDir,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedAttachment {
    pub display_name: String,
    pub relative_path: String,
    pub is_image: bool,
}

/// Single owner of Inki's ordered note collection, active selection, 300 ms trailing
/// save debounce, atomic disk persistence, and external modification merge.
pub struct Notebook {
    data_dir: std::path::PathBuf,
    notes: Vec<Note>,
    selected: Option<NoteId>,
    dirty_deadline: Option<Instant>,
    active_dirty: bool,
    next_poll_at: Instant,
    last_error: Option<StoreError>,
    store: wire::Store,
}

impl Notebook {
    pub fn open(data_dir: impl AsRef<Path>) -> Result<Self, StoreError> {
        let data_dir_buf = data_dir.as_ref().to_path_buf();
        let (store, mut notes, selected) = wire::Store::open(&data_dir_buf)?;
        normalize_positions(&mut notes);
        let valid_selected = selected.filter(|id| notes.iter().any(|n| &n.id == id));
        let final_selected = valid_selected.or_else(|| notes.first().map(|n| n.id.clone()));

        Ok(Self {
            data_dir: data_dir_buf,
            notes,
            selected: final_selected,
            dirty_deadline: None,
            active_dirty: false,
            next_poll_at: Instant::now() + EXTERNAL_POLL_INTERVAL,
            last_error: None,
            store,
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn import_attachment(&self, src: &Path) -> Result<ImportedAttachment, String> {
        let file_name = src
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("attachment");
        self.import_attachment_with(file_name, |dest| {
            std::fs::copy(src, dest)
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
    }

    pub fn import_attachment_bytes(
        &self,
        file_name: &str,
        bytes: &[u8],
    ) -> Result<ImportedAttachment, String> {
        let name = if file_name.trim().is_empty() {
            "attachment"
        } else {
            file_name
        };
        self.import_attachment_with(name, |dest| {
            std::fs::write(dest, bytes).map_err(|e| e.to_string())
        })
    }

    fn import_attachment_with(
        &self,
        file_name: &str,
        write_dest: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<ImportedAttachment, String> {
        let sanitized: String = file_name
            .chars()
            .map(|c| match c {
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
                _ if c.is_control() => '-',
                _ => c,
            })
            .collect();
        let attachments_dir = self.data_dir.join("attachments");
        std::fs::create_dir_all(&attachments_dir).map_err(|e| e.to_string())?;

        let short_id = &uuid::Uuid::new_v4().simple().to_string()[..8];
        let dest_name = format!("{short_id}-{sanitized}");
        let dest_path = attachments_dir.join(&dest_name);
        write_dest(&dest_path)?;

        let relative_path = format!("attachments/{dest_name}");
        let is_image = has_image_extension(&sanitized);
        Ok(ImportedAttachment {
            display_name: file_name.to_string(),
            relative_path,
            is_image,
        })
    }

    pub fn resolve_target_path(&self, target: &LinkTarget) -> Option<std::path::PathBuf> {
        match target.kind() {
            LinkKind::Attachment => {
                let mut resolved = self.data_dir.clone();
                let mut has_segment = false;
                for seg in target.as_str().split(['/', '\\']) {
                    if seg.is_empty() || seg == "." || seg == ".." || seg.contains(':') {
                        return None;
                    }
                    has_segment = true;
                    resolved.push(seg);
                }
                has_segment.then_some(resolved)
            }
            LinkKind::File => {
                let trimmed = target.as_str().trim();
                (!trimmed.is_empty()).then(|| std::path::PathBuf::from(trimmed))
            }
            LinkKind::Url => None,
        }
    }

    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    pub fn selected(&self) -> Option<&Note> {
        let id = self.selected.as_ref()?;
        self.notes.iter().find(|n| &n.id == id)
    }

    pub fn selected_id(&self) -> Option<&NoteId> {
        self.selected.as_ref()
    }

    pub fn last_save_error(&self) -> Option<&StoreError> {
        self.last_error.as_ref()
    }

    pub fn edit_selected<R>(&mut self, f: impl FnOnce(&mut NoteDraft<'_>) -> R) -> Option<R> {
        let sel_id = self.selected.clone()?;
        let idx = self.notes.iter().position(|n| n.id == sel_id)?;
        let prev_title = self.notes[idx].title.clone();
        let prev_rev = self.notes[idx].body.revision();

        let result = f(&mut NoteDraft {
            note: &mut self.notes[idx],
        });

        let note = &mut self.notes[idx];
        if note.title != prev_title || note.body.revision() != prev_rev {
            note.updated_at_ms = now_epoch_ms().max(note.created_at_ms);
            self.active_dirty = true;
            self.dirty_deadline = Some(Instant::now() + SAVE_DEBOUNCE);
        }
        Some(result)
    }

    pub fn add_note(&mut self, title: Option<&str>, body: RichDoc, labels: &[LabelId]) -> NoteId {
        let _ = self.flush();
        let id = NoteId::new_v4();
        let now = now_epoch_ms();
        let resolved_title = title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .unwrap_or_else(default_note_title);

        let mut dedup_labels = Vec::new();
        for &l in labels {
            if !dedup_labels.contains(&l) {
                dedup_labels.push(l);
            }
        }

        let pos = self.notes.len();
        self.notes.push(Note {
            id: id.clone(),
            title: resolved_title,
            body,
            format: NoteFormat::Markdown,
            created_at_ms: now,
            updated_at_ms: now,
            position: pos,
            labels: dedup_labels,
        });
        self.selected = Some(id.clone());
        self.active_dirty = true;
        self.dirty_deadline = Some(Instant::now() + SAVE_DEBOUNCE);
        id
    }

    pub fn select_note(&mut self, id: Option<&NoteId>) -> bool {
        let target = match id {
            Some(tid) if self.notes.iter().any(|n| &n.id == tid) => Some(tid.clone()),
            Some(_) => return false,
            None => None,
        };
        if self.selected == target {
            return true;
        }
        let _ = self.flush();
        self.selected = target;
        self.store.write_async(&self.notes, self.selected.as_ref());
        true
    }

    pub fn rename_note(&mut self, id: &NoteId, title: &str) -> bool {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return false;
        }
        let Some(note) = self.notes.iter_mut().find(|n| &n.id == id) else {
            return false;
        };
        if note.title == trimmed {
            return true;
        }
        note.title = trimmed.to_string();
        note.updated_at_ms = now_epoch_ms().max(note.created_at_ms);
        self.active_dirty = true;
        let _ = self.flush();
        true
    }

    pub fn toggle_label(&mut self, id: &NoteId, label: LabelId) -> bool {
        let Some(note) = self.notes.iter_mut().find(|n| &n.id == id) else {
            return false;
        };
        if let Some(pos) = note.labels.iter().position(|l| *l == label) {
            note.labels.remove(pos);
        } else {
            note.labels.push(label);
        }
        note.updated_at_ms = now_epoch_ms().max(note.created_at_ms);
        self.active_dirty = true;
        let _ = self.flush();
        true
    }

    pub fn delete_note(&mut self, id: &NoteId) -> bool {
        let _ = self.flush();
        let Some(idx) = self.notes.iter().position(|n| &n.id == id) else {
            return false;
        };
        self.notes.remove(idx);
        normalize_positions(&mut self.notes);

        if self.selected.as_ref() == Some(id) {
            self.selected = self
                .notes
                .get(idx)
                .or_else(|| idx.checked_sub(1).and_then(|p| self.notes.get(p)))
                .map(|n| n.id.clone());
        }
        self.active_dirty = true;
        let _ = self.flush();
        true
    }

    pub fn duplicate_note(&mut self, id: &NoteId) -> Option<NoteId> {
        let _ = self.flush();
        let idx = self.notes.iter().position(|n| &n.id == id)?;
        let src = self.notes[idx].clone();
        let new_id = NoteId::new_v4();
        let now = now_epoch_ms();
        let copy = Note {
            id: new_id.clone(),
            title: format!("{} (copy)", src.title),
            body: src.body,
            format: src.format,
            created_at_ms: now,
            updated_at_ms: now,
            position: idx + 1,
            labels: src.labels,
        };
        self.notes.insert(idx + 1, copy);
        normalize_positions(&mut self.notes);
        self.selected = Some(new_id.clone());
        self.active_dirty = true;
        let _ = self.flush();
        Some(new_id)
    }

    pub fn reorder_note(&mut self, id: &NoteId, target_index: usize) -> bool {
        let Some(from_idx) = self.notes.iter().position(|n| &n.id == id) else {
            return false;
        };
        if self.notes.len() <= 1 {
            return false;
        }
        let _ = self.flush();
        let clamped = target_index.min(self.notes.len() - 1);
        if from_idx == clamped {
            return true;
        }
        let item = self.notes.remove(from_idx);
        self.notes.insert(clamped, item);
        normalize_positions(&mut self.notes);
        self.active_dirty = true;
        let _ = self.flush();
        true
    }

    pub fn move_note(&mut self, id: &NoteId, dir: MoveDirection) -> bool {
        let Some(idx) = self.notes.iter().position(|n| &n.id == id) else {
            return false;
        };
        let last = self.notes.len().saturating_sub(1);
        let target = match dir {
            MoveDirection::Up => idx.saturating_sub(1),
            MoveDirection::Down => (idx + 1).min(last),
            MoveDirection::Top => 0,
            MoveDirection::Bottom => last,
        };
        self.reorder_note(id, target)
    }

    pub fn tick_persistence(&mut self, now: Instant) -> TickOutcome {
        if let Some(err) = self.store.poll_writer_status() {
            self.last_error = Some(err);
        }

        if let Some(deadline) = self.dirty_deadline {
            if now >= deadline {
                self.dirty_deadline = None;
                self.active_dirty = false;
                self.store.write_async(&self.notes, self.selected.as_ref());
                return TickOutcome::SavedSnapshot;
            }
        }

        if now >= self.next_poll_at {
            self.next_poll_at = now + EXTERNAL_POLL_INTERVAL;
            if let Some((ext_notes, ext_sel)) = self.store.check_external_update() {
                self.merge_external(ext_notes, ext_sel);
                return TickOutcome::MergedExternal;
            }
        }

        TickOutcome::Idle
    }

    pub fn next_persistence_wakeup(&self) -> Option<Instant> {
        match self.dirty_deadline {
            Some(d) => Some(d.min(self.next_poll_at)),
            None => Some(self.next_poll_at),
        }
    }

    pub fn flush(&mut self) -> Result<(), StoreError> {
        if !self.active_dirty && self.dirty_deadline.is_none() {
            return Ok(());
        }
        self.dirty_deadline = None;
        self.active_dirty = false;
        let res = self.store.write_sync(&self.notes, self.selected.as_ref());
        if let Err(ref e) = res {
            self.last_error = Some(StoreError::Io(std::io::Error::other(e.to_string())));
        } else {
            self.last_error = None;
        }
        res
    }

    pub fn export_note(
        &mut self,
        id: &NoteId,
        format: ExportFormat,
    ) -> Result<String, ExportError> {
        self.flush()?;
        let note = self
            .notes
            .iter()
            .find(|n| &n.id == id)
            .ok_or(ExportError::NoteNotFound)?;
        transfer::format_single_note(note, format)
    }

    pub fn export_all(&mut self, format: ExportFormat) -> Result<String, ExportError> {
        self.flush()?;
        transfer::format_all_notes(&self.notes, format)
    }

    pub fn import_bytes(
        &mut self,
        filename: &str,
        bytes: &[u8],
    ) -> Result<Vec<NoteId>, ImportError> {
        let raw = std::str::from_utf8(bytes).map_err(|_| ImportError::InvalidUtf8)?;
        let _ = self.flush();

        let ext = Path::new(filename)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        let created_ids = if ext == "json" {
            let (parsed, _) = wire::parse_import_json(raw);
            if parsed.is_empty() {
                return Err(ImportError::EmptyBackup);
            }
            let mut ids = Vec::with_capacity(parsed.len());
            for mut note in parsed {
                let fresh_id = NoteId::new_v4();
                note.id = fresh_id.clone();
                note.position = self.notes.len();
                self.notes.push(note);
                ids.push(fresh_id);
            }
            ids
        } else if ext == "md" || ext == "markdown" {
            let (meta, doc) = RichDoc::from_markdown(raw);
            let stem = Path::new(filename)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Imported Note");
            let title = meta
                .as_ref()
                .and_then(|m| m.title.clone())
                .unwrap_or_else(|| stem.to_string());
            let now = now_epoch_ms();
            let created = meta.as_ref().and_then(|m| m.created_at_ms).unwrap_or(now);
            let updated = meta
                .as_ref()
                .and_then(|m| m.updated_at_ms)
                .unwrap_or(created)
                .max(created);
            let id = NoteId::new_v4();
            let pos = self.notes.len();
            self.notes.push(Note {
                id: id.clone(),
                title,
                body: doc,
                format: NoteFormat::Markdown,
                created_at_ms: created,
                updated_at_ms: updated,
                position: pos,
                labels: Vec::new(),
            });
            vec![id]
        } else {
            let stem = Path::new(filename)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Imported Note");
            let id = NoteId::new_v4();
            let now = now_epoch_ms();
            let pos = self.notes.len();
            self.notes.push(Note {
                id: id.clone(),
                title: stem.to_string(),
                body: RichDoc::from_plain_text(raw),
                format: NoteFormat::from_extension(&ext),
                created_at_ms: now,
                updated_at_ms: now,
                position: pos,
                labels: Vec::new(),
            });
            vec![id]
        };

        normalize_positions(&mut self.notes);
        if let Some(first) = created_ids.first() {
            self.selected = Some(first.clone());
        }
        self.active_dirty = true;
        self.flush()?;
        Ok(created_ids)
    }

    fn merge_external(&mut self, mut ext_notes: Vec<Note>, ext_sel: Option<NoteId>) {
        if self.active_dirty {
            if let Some(active) = self.selected().cloned() {
                if let Some(slot) = ext_notes.iter_mut().find(|n| n.id == active.id) {
                    *slot = active;
                } else {
                    ext_notes.push(active);
                }
            }
        }
        normalize_positions(&mut ext_notes);
        self.notes = ext_notes;
        if let Some(sel) = &self.selected {
            if !self.notes.iter().any(|n| &n.id == sel) {
                self.selected = ext_sel
                    .filter(|id| self.notes.iter().any(|n| &n.id == id))
                    .or_else(|| self.notes.first().map(|n| n.id.clone()));
            }
        } else {
            self.selected = ext_sel
                .filter(|id| self.notes.iter().any(|n| &n.id == id))
                .or_else(|| self.notes.first().map(|n| n.id.clone()));
        }
    }
}

fn normalize_positions(notes: &mut [Note]) {
    for (i, n) in notes.iter_mut().enumerate() {
        n.position = i;
    }
}

pub(crate) fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn default_data_dir() -> Result<std::path::PathBuf, StoreError> {
    directories::ProjectDirs::from("com", "rovic", "inki")
        .map(|d| d.data_dir().to_path_buf())
        .ok_or(StoreError::InvalidDataDir)
}

fn default_note_title() -> String {
    let fmt = time::format_description::parse_borrowed::<2>(
        "[month repr:short] [day padding:zero], [year]",
    )
    .ok();
    let date_part = time::OffsetDateTime::now_local()
        .ok()
        .and_then(|dt| fmt.as_ref().and_then(|f| dt.format(f).ok()))
        .unwrap_or_else(|| "Today".to_string());
    format!("Note - {date_part}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::FormatCommand;
    use tempfile::tempdir;

    #[test]
    fn rich_doc_edit_format_undo_and_html_roundtrip() {
        let mut doc = RichDoc::empty();
        doc.insert_text(0, "Hello world");
        assert!(doc.apply_format(FormatCommand::Bold, 0..5));
        assert!(doc.apply_format(FormatCommand::Heading1, 0..11));
        assert_eq!(doc.to_html(), "<h1><strong>Hello</strong> world</h1>");
        assert_eq!(doc.to_markdown(), "# **Hello** world");

        let parsed = RichDoc::from_html(&doc.to_html());
        assert_eq!(parsed.as_str(), "Hello world");
        assert_eq!(parsed.to_markdown(), "# **Hello** world");

        assert!(doc.undo().is_some());
        assert_eq!(doc.to_markdown(), "**Hello** world");
        assert!(doc.redo().is_some());
        assert_eq!(doc.to_markdown(), "# **Hello** world");
    }

    #[test]
    fn task_list_divider_and_links_roundtrip() {
        use crate::document::{LineKind, LinkTarget};

        let mut doc = RichDoc::empty();
        doc.insert_text(0, "Buy milk");
        assert!(doc.apply_format(FormatCommand::Checklist, 0..8));
        assert!(doc.toggle_task_at_line(0));
        assert!(doc.apply_format(FormatCommand::Divider, 8..8));
        doc.insert_text(10, "See Inki");
        let target = LinkTarget::parse_user_input("https://example.com", false).unwrap();
        doc.insert_link(14..18, "", target);

        let html = doc.to_html();
        let from_html = RichDoc::from_html(&html);
        assert_eq!(
            from_html.lines().first().copied(),
            Some(LineKind::TaskList { checked: true })
        );
        assert_eq!(from_html.lines().get(1).copied(), Some(LineKind::Divider));
        assert_eq!(from_html.links().len(), 1);
        assert_eq!(from_html.links()[0].target.as_str(), "https://example.com");

        let md = doc.to_markdown();
        let (_, from_md) = RichDoc::from_markdown(&md);
        assert_eq!(
            from_md.lines().first().copied(),
            Some(LineKind::TaskList { checked: true })
        );
        assert_eq!(from_md.lines().get(1).copied(), Some(LineKind::Divider));
        assert_eq!(from_md.links().len(), 1);

        assert!(doc.undo().is_some());
        assert!(doc.links().is_empty());
    }

    #[test]
    fn notebook_persistence_and_legacy_localstorage_import() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();

        let id = book.add_note(Some("  Checklist  "), RichDoc::empty(), &[LabelId::Feature]);
        assert_eq!(book.selected().unwrap().title(), "Checklist");

        book.edit_selected(|draft| {
            draft.body_mut().insert_text(0, "Ship native egui build");
            draft.body_mut().apply_format(FormatCommand::Bold, 0..4);
        });
        book.flush().unwrap();

        let reopened = Notebook::open(dir.path()).unwrap();
        assert_eq!(reopened.notes().len(), 1);
        assert_eq!(reopened.notes()[0].id(), &id);
        assert_eq!(
            reopened.notes()[0].body().to_markdown(),
            "**Ship** native egui build"
        );

        let legacy_json = br#"{
            "notes": [
                {
                    "id": "legacy-non-uuid-1",
                    "title": "Old Note",
                    "content": "<p>Hello <strong>Inki</strong></p>",
                    "createdAt": 1700000000000,
                    "updatedAt": 1700000001000,
                    "position": 0,
                    "labels": ["bug"]
                }
            ],
            "selectedNoteId": "legacy-non-uuid-1"
        }"#;

        let imported = book.import_bytes("inki-notes.json", legacy_json).unwrap();
        assert_eq!(imported.len(), 1);
        let md = book
            .export_note(&imported[0], ExportFormat::Markdown)
            .unwrap();
        assert!(md.contains("title: \"Old Note\""));
        assert!(md.contains("Hello **Inki**"));
        let csv = book.export_all(ExportFormat::Csv).unwrap();
        assert!(csv.contains("Old Note"));
    }

    #[test]
    fn delete_selects_adjacent_and_normalizes_positions() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        let a = book.add_note(Some("A"), RichDoc::empty(), &[]);
        let b = book.add_note(Some("B"), RichDoc::empty(), &[]);
        let c = book.add_note(Some("C"), RichDoc::empty(), &[]);

        assert!(book.select_note(Some(&b)));
        assert!(book.delete_note(&b));
        assert_eq!(book.selected_id(), Some(&c));
        assert_eq!(book.notes()[0].position(), 0);
        assert_eq!(book.notes()[1].position(), 1);
        assert!(book.move_note(&c, MoveDirection::Top));
        assert_eq!(book.notes()[0].id(), &c);
        assert_eq!(book.notes()[1].id(), &a);
    }
}
