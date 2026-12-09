mod labels;
mod lock;
mod transfer;
mod wire;

pub use labels::{default_labels, Label, LabelId, LABEL_COLOR_SWATCHES};
pub use transfer::{ExportError, ExportFormat, ExportSpec, ImportError};

use crate::document::{has_image_extension, LinkKind, LinkTarget, RichDoc};
use lock::PasscodeHash;
use std::collections::{HashMap, HashSet};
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

/// Non-empty identifier for a `Folder`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FolderId(String);

impl FolderId {
    pub fn new_v4() -> Self {
        Self(Uuid::new_v4().to_string())
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(Self(trimmed.to_string()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Closed 6-color palette for folder customization (`None` on `Folder` means neutral theme default).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FolderColor {
    Coral,
    Amber,
    Emerald,
    Teal,
    Cobalt,
    Violet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FolderColorMeta {
    pub id: FolderColor,
    pub wire_key: &'static str,
    pub name: &'static str,
    pub rgb: [u8; 3],
}

impl FolderColor {
    pub const ALL: [Self; 6] = [
        Self::Coral,
        Self::Amber,
        Self::Emerald,
        Self::Teal,
        Self::Cobalt,
        Self::Violet,
    ];

    pub const fn meta(self) -> FolderColorMeta {
        match self {
            Self::Coral => FolderColorMeta {
                id: self,
                wire_key: "coral",
                name: "Coral",
                rgb: [239, 98, 98],
            },
            Self::Amber => FolderColorMeta {
                id: self,
                wire_key: "amber",
                name: "Amber",
                rgb: [234, 154, 48],
            },
            Self::Emerald => FolderColorMeta {
                id: self,
                wire_key: "emerald",
                name: "Emerald",
                rgb: [52, 184, 118],
            },
            Self::Teal => FolderColorMeta {
                id: self,
                wire_key: "teal",
                name: "Teal",
                rgb: [45, 178, 196],
            },
            Self::Cobalt => FolderColorMeta {
                id: self,
                wire_key: "cobalt",
                name: "Cobalt",
                rgb: [76, 134, 245],
            },
            Self::Violet => FolderColorMeta {
                id: self,
                wire_key: "violet",
                name: "Violet",
                rgb: [152, 108, 242],
            },
        }
    }

    pub fn from_wire(raw: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|c| c.meta().wire_key == raw)
    }
}

/// Relative insertion anchor for drag-and-drop reordering of folders and notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropPlace {
    Before,
    After,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LockError {
    #[error("Folder not found")]
    FolderNotFound,
    #[error("Folder does not have a passcode")]
    NotProtected,
    #[error("Folder already has a passcode")]
    AlreadyProtected,
    #[error("Passcode cannot be empty")]
    EmptyPasscode,
    #[error("Incorrect passcode")]
    WrongPasscode,
}

/// Domain folder entity pinned above notes in the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    id: FolderId,
    name: String,
    created_at_ms: u64,
    position: usize,
    color: Option<FolderColor>,
    lock: Option<PasscodeHash>,
}

impl Folder {
    pub(in crate::notebook) fn from_sanitized(
        id: FolderId,
        name: String,
        created_at_ms: u64,
        position: usize,
        color: Option<FolderColor>,
        lock: Option<PasscodeHash>,
    ) -> Self {
        Self {
            id,
            name,
            created_at_ms,
            position,
            color,
            lock,
        }
    }

    pub(super) fn set_position(&mut self, pos: usize) {
        self.position = pos;
    }

    pub fn id(&self) -> &FolderId {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn created_at_ms(&self) -> u64 {
        self.created_at_ms
    }

    pub fn position(&self) -> usize {
        self.position
    }

    pub const fn color(&self) -> Option<FolderColor> {
        self.color
    }

    pub const fn is_protected(&self) -> bool {
        self.lock.is_some()
    }

    pub(in crate::notebook) fn lock_hash(&self) -> Option<&PasscodeHash> {
        self.lock.as_ref()
    }
}

const MAX_CACHED_PREVIEW_CHARS: usize = 64;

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
    folder_id: Option<FolderId>,
    cached_preview: String,
}

impl Note {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::notebook) fn from_sanitized(
        id: NoteId,
        title: String,
        body: RichDoc,
        format: NoteFormat,
        created_at_ms: u64,
        updated_at_ms: u64,
        position: usize,
        labels: Vec<LabelId>,
        folder_id: Option<FolderId>,
    ) -> Self {
        let cached_preview = body.preview(MAX_CACHED_PREVIEW_CHARS);
        Self {
            id,
            title,
            body,
            format,
            created_at_ms,
            updated_at_ms,
            position,
            labels,
            folder_id,
            cached_preview,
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

    pub fn folder_id(&self) -> Option<&FolderId> {
        self.folder_id.as_ref()
    }

    /// Zero-allocation O(min(len, max_chars)) slice of the cached single-line preview.
    pub fn preview(&self, max_chars: usize) -> &str {
        let cap = max_chars.min(MAX_CACHED_PREVIEW_CHARS);
        if cap == 0 || self.cached_preview.is_empty() {
            return "";
        }
        match self.cached_preview.char_indices().nth(cap) {
            Some((end, _)) => &self.cached_preview[..end],
            None => &self.cached_preview,
        }
    }

    pub(super) fn refresh_preview(&mut self) {
        self.body
            .preview_into(MAX_CACHED_PREVIEW_CHARS, &mut self.cached_preview);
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

    pub fn folder_id(&self) -> Option<&FolderId> {
        self.note.folder_id.as_ref()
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
    folders: Vec<Folder>,
    labels: Vec<Label>,
    notes: Vec<Note>,
    selected: Option<NoteId>,
    unlocked_folders: HashSet<FolderId>,
    dirty_deadline: Option<Instant>,
    edit_seq: u64,
    dirty_notes: HashMap<NoteId, u64>,
    removed_notes: Vec<NoteId>,
    structure_dirty: bool,
    selection_dirty: bool,
    visibility_epoch: u64,
    next_poll_at: Instant,
    last_error: Option<StoreError>,
    store: wire::Store,
}

impl Notebook {
    pub fn open(data_dir: impl AsRef<Path>) -> Result<Self, StoreError> {
        let data_dir_buf = data_dir.as_ref().to_path_buf();
        let (store, mut folders, labels, mut notes, selected) = wire::Store::open(&data_dir_buf)?;
        normalize_folder_positions(&mut folders);
        normalize_positions(&mut notes);
        let is_locked_at_open = |note: &Note| {
            note.folder_id
                .as_ref()
                .is_some_and(|fid| folders.iter().any(|f| &f.id == fid && f.is_protected()))
        };
        let valid_selected =
            selected.filter(|id| notes.iter().any(|n| &n.id == id && !is_locked_at_open(n)));
        let final_selected = valid_selected.or_else(|| {
            notes
                .iter()
                .find(|n| !is_locked_at_open(n))
                .map(|n| n.id.clone())
        });

        Ok(Self {
            data_dir: data_dir_buf,
            folders,
            labels,
            notes,
            selected: final_selected,
            unlocked_folders: HashSet::new(),
            dirty_deadline: None,
            edit_seq: 0,
            dirty_notes: HashMap::new(),
            removed_notes: Vec::new(),
            structure_dirty: false,
            selection_dirty: false,
            visibility_epoch: 0,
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

    /// Returns accessible (unlocked) notes in position order.
    /// Invariant: notes in locked folders are never exposed to UI, palette, or bulk exports.
    pub fn notes(&self) -> Vec<&Note> {
        self.notes
            .iter()
            .filter(|n| !self.is_note_locked(n))
            .collect()
    }

    pub fn is_folder_locked(&self, id: &FolderId) -> bool {
        self.folder(id)
            .is_some_and(|f| f.is_protected() && !self.unlocked_folders.contains(id))
    }

    pub fn is_note_locked(&self, note: &Note) -> bool {
        note.folder_id
            .as_ref()
            .is_some_and(|fid| self.is_folder_locked(fid))
    }

    pub fn selected(&self) -> Option<&Note> {
        let id = self.selected.as_ref()?;
        self.notes
            .iter()
            .find(|n| &n.id == id && !self.is_note_locked(n))
    }

    pub fn selected_id(&self) -> Option<&NoteId> {
        self.selected().map(Note::id)
    }

    pub fn last_save_error(&self) -> Option<&StoreError> {
        self.last_error.as_ref()
    }

    pub fn visibility_epoch(&self) -> u64 {
        self.visibility_epoch
    }

    pub fn is_note_accessible(&self, id: &NoteId) -> bool {
        self.notes
            .iter()
            .any(|n| &n.id == id && !self.is_note_locked(n))
    }

    /// Returns the owning locked folder ID if `id` exists and belongs to a currently locked folder.
    pub fn locked_folder_for_note(&self, id: &NoteId) -> Option<FolderId> {
        let note = self.notes.iter().find(|n| &n.id == id)?;
        let fid = note.folder_id.as_ref()?;
        self.is_folder_locked(fid).then(|| fid.clone())
    }

    fn mark_note_dirty(&mut self, id: NoteId) {
        self.edit_seq = self.edit_seq.wrapping_add(1);
        self.dirty_notes.insert(id, self.edit_seq);
    }

    fn build_patch(&mut self, seq: u64, full_sync: bool) -> wire::StorePatch {
        let upsert_notes = if full_sync {
            self.notes
                .iter()
                .map(wire::DirtyNotePayload::from_note)
                .collect()
        } else {
            self.notes
                .iter()
                .filter(|n| self.dirty_notes.contains_key(&n.id))
                .map(wire::DirtyNotePayload::from_note)
                .collect()
        };
        let folders = (full_sync || self.structure_dirty).then(|| self.folders.clone());
        let labels = (full_sync || self.structure_dirty).then(|| self.labels.clone());
        let remove_notes = std::mem::take(&mut self.removed_notes);
        let note_order = (full_sync || self.structure_dirty)
            .then(|| self.notes.iter().map(|n| n.id.clone()).collect());
        let selected = (full_sync || self.selection_dirty).then(|| self.selected.clone());
        wire::StorePatch {
            seq,
            folders,
            labels,
            upsert_notes,
            remove_notes,
            note_order,
            selected,
        }
    }

    pub fn edit_selected<R>(&mut self, f: impl FnOnce(&mut NoteDraft<'_>) -> R) -> Option<R> {
        let sel_id = self.selected.clone()?;
        let idx = self
            .notes
            .iter()
            .position(|n| n.id == sel_id && !self.is_note_locked(n))?;
        let prev_title = self.notes[idx].title.clone();
        let prev_rev = self.notes[idx].body.revision();

        let result = f(&mut NoteDraft {
            note: &mut self.notes[idx],
        });

        let body_changed = self.notes[idx].body.revision() != prev_rev;
        let title_changed = self.notes[idx].title != prev_title;
        if body_changed {
            self.notes[idx].refresh_preview();
        }
        if title_changed || body_changed {
            let note = &mut self.notes[idx];
            note.updated_at_ms = now_epoch_ms().max(note.created_at_ms);
            self.mark_note_dirty(sel_id);
            self.dirty_deadline = Some(Instant::now() + SAVE_DEBOUNCE);
        }
        Some(result)
    }

    pub fn folders(&self) -> &[Folder] {
        &self.folders
    }

    pub fn folder(&self, id: &FolderId) -> Option<&Folder> {
        self.folders.iter().find(|f| &f.id == id)
    }

    /// Creates a folder with trimmed non-empty `name`; returns `None` if blank.
    pub fn create_folder(&mut self, name: &str) -> Option<FolderId> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return None;
        }
        let _ = self.flush();
        let id = FolderId::new_v4();
        let pos = self.folders.len();
        self.folders.push(Folder {
            id: id.clone(),
            name: trimmed.to_string(),
            created_at_ms: now_epoch_ms(),
            position: pos,
            color: None,
            lock: None,
        });
        normalize_folder_positions(&mut self.folders);
        self.structure_dirty = true;
        let _ = self.flush();
        Some(id)
    }

    /// Renames an existing unlocked folder; rejects blank names or locked folders. Idempotent if unchanged.
    pub fn rename_folder(&mut self, id: &FolderId, name: &str) -> bool {
        if self.is_folder_locked(id) {
            return false;
        }
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return false;
        }
        let Some(folder) = self.folders.iter_mut().find(|f| &f.id == id) else {
            return false;
        };
        if folder.name == trimmed {
            return true;
        }
        folder.name = trimmed.to_string();
        self.structure_dirty = true;
        let _ = self.flush();
        true
    }

    /// Idempotently sets or clears an unlocked folder's custom color; persists synchronously.
    pub fn set_folder_color(&mut self, id: &FolderId, color: Option<FolderColor>) -> bool {
        if self.is_folder_locked(id) {
            return false;
        }
        let Some(folder) = self.folders.iter_mut().find(|f| &f.id == id) else {
            return false;
        };
        if folder.color == color {
            return true;
        }
        folder.color = color;
        self.structure_dirty = true;
        let _ = self.flush();
        true
    }

    /// Deletes a folder and unfiles (`folder_id = None`) all member notes; never deletes notes.
    /// Refuses (`false`) while the folder is locked so member notes cannot be unfiled without unlocking.
    pub fn delete_folder(&mut self, id: &FolderId) -> bool {
        if self.is_folder_locked(id) {
            return false;
        }
        let _ = self.flush();
        let Some(idx) = self.folders.iter().position(|f| &f.id == id) else {
            return false;
        };
        self.folders.remove(idx);
        self.unlocked_folders.remove(id);
        normalize_folder_positions(&mut self.folders);
        let now = now_epoch_ms();
        let mut unfiled_ids = Vec::new();
        for note in &mut self.notes {
            if note.folder_id.as_ref() == Some(id) {
                note.folder_id = None;
                note.updated_at_ms = now.max(note.created_at_ms);
                unfiled_ids.push(note.id.clone());
            }
        }
        for nid in unfiled_ids {
            self.mark_note_dirty(nid);
        }
        self.structure_dirty = true;
        let _ = self.flush();
        true
    }

    /// Idempotently assigns (`Some(fid)`) or removes (`None`) an accessible note's folder;
    /// rejects unknown `FolderId`s and refuses to move notes that are currently in a locked folder.
    pub fn assign_note_folder(&mut self, note_id: &NoteId, folder_id: Option<&FolderId>) -> bool {
        if !self.is_note_accessible(note_id) {
            return false;
        }
        if let Some(fid) = folder_id {
            if self.folder(fid).is_none() {
                return false;
            }
        }
        let target_locked = folder_id.is_some_and(|fid| self.is_folder_locked(fid));
        let Some(note) = self.notes.iter_mut().find(|n| &n.id == note_id) else {
            return false;
        };
        if note.folder_id.as_ref() == folder_id {
            return true;
        }
        note.folder_id = folder_id.cloned();
        note.updated_at_ms = now_epoch_ms().max(note.created_at_ms);
        if target_locked && self.selected.as_ref() == Some(note_id) {
            self.selected = None;
            self.selection_dirty = true;
        }
        if target_locked {
            self.visibility_epoch = self.visibility_epoch.wrapping_add(1);
        }
        self.mark_note_dirty(note_id.clone());
        let _ = self.flush();
        true
    }

    pub fn add_note(&mut self, title: Option<&str>, body: RichDoc, labels: &[LabelId]) -> NoteId {
        self.add_note_in_folder(title, body, labels, None)
    }

    pub fn add_note_in_folder(
        &mut self,
        title: Option<&str>,
        body: RichDoc,
        labels: &[LabelId],
        folder_id: Option<&FolderId>,
    ) -> NoteId {
        let _ = self.flush();
        let id = NoteId::new_v4();
        let now = now_epoch_ms();
        let resolved_title = title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .unwrap_or_else(default_note_title);

        let mut dedup_labels = Vec::new();
        for l in labels {
            if !dedup_labels.contains(l) {
                dedup_labels.push(l.clone());
            }
        }
        let valid_folder_id = folder_id
            .filter(|fid| self.folder(fid).is_some() && !self.is_folder_locked(fid))
            .cloned();

        let cached_preview = body.preview(MAX_CACHED_PREVIEW_CHARS);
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
            folder_id: valid_folder_id,
            cached_preview,
        });
        self.selected = Some(id.clone());
        self.mark_note_dirty(id.clone());
        self.selection_dirty = true;
        self.structure_dirty = true;
        self.dirty_deadline = Some(Instant::now() + SAVE_DEBOUNCE);
        id
    }

    /// Switches the active note in memory without blocking the UI thread on `flush()`
    /// or `RichDoc::to_html()`. Any pending edits remain in `dirty_notes` and are
    /// persisted asynchronously with `selected` on the next `tick_persistence` or `flush`.
    pub fn select_note(&mut self, id: Option<&NoteId>) -> bool {
        let target = match id {
            Some(tid)
                if self
                    .notes
                    .iter()
                    .any(|n| &n.id == tid && !self.is_note_locked(n)) =>
            {
                Some(tid.clone())
            }
            Some(_) => return false,
            None => None,
        };
        if self.selected == target {
            return true;
        }
        self.selected = target;
        self.selection_dirty = true;
        if self.dirty_deadline.is_none() {
            self.dirty_deadline = Some(Instant::now() + SAVE_DEBOUNCE);
        }
        true
    }

    pub fn rename_note(&mut self, id: &NoteId, title: &str) -> bool {
        if !self.is_note_accessible(id) {
            return false;
        }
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
        self.mark_note_dirty(id.clone());
        let _ = self.flush();
        true
    }

    pub fn labels(&self) -> &[Label] {
        &self.labels
    }

    pub fn label(&self, id: &LabelId) -> Option<&Label> {
        self.labels.iter().find(|l| &l.id == id)
    }

    pub fn create_label(&mut self, name: &str, rgb: [u8; 3]) -> Option<LabelId> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return None;
        }
        let id = LabelId::new_v4();
        self.labels.push(Label {
            id: id.clone(),
            name: trimmed.to_string(),
            rgb,
        });
        self.structure_dirty = true;
        let _ = self.flush();
        Some(id)
    }

    pub fn update_label(&mut self, id: &LabelId, name: &str, rgb: [u8; 3]) -> bool {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return false;
        }
        let Some(label) = self.labels.iter_mut().find(|l| &l.id == id) else {
            return false;
        };
        if label.name == trimmed && label.rgb == rgb {
            return true;
        }
        label.name = trimmed.to_string();
        label.rgb = rgb;
        self.structure_dirty = true;
        let _ = self.flush();
        true
    }

    pub fn delete_label(&mut self, id: &LabelId) -> bool {
        let Some(idx) = self.labels.iter().position(|l| &l.id == id) else {
            return false;
        };
        self.labels.remove(idx);
        let mut modified_notes = Vec::new();
        for note in &mut self.notes {
            let before = note.labels.len();
            note.labels.retain(|l| l != id);
            if note.labels.len() != before {
                modified_notes.push(note.id.clone());
            }
        }
        for nid in modified_notes {
            self.mark_note_dirty(nid);
        }
        self.structure_dirty = true;
        let _ = self.flush();
        true
    }

    pub fn toggle_label(&mut self, id: &NoteId, label: &LabelId) -> bool {
        if !self.is_note_accessible(id) {
            return false;
        }
        let label_exists = self.labels.iter().any(|l| &l.id == label);
        let Some(note) = self.notes.iter_mut().find(|n| &n.id == id) else {
            return false;
        };
        if let Some(pos) = note.labels.iter().position(|l| l == label) {
            note.labels.remove(pos);
        } else if label_exists {
            note.labels.push(label.clone());
        } else {
            return false;
        }
        note.updated_at_ms = now_epoch_ms().max(note.created_at_ms);
        self.mark_note_dirty(id.clone());
        let _ = self.flush();
        true
    }

    pub fn delete_note(&mut self, id: &NoteId) -> bool {
        if !self.is_note_accessible(id) {
            return false;
        }
        let _ = self.flush();
        let Some(idx) = self.notes.iter().position(|n| &n.id == id) else {
            return false;
        };
        self.notes.remove(idx);
        normalize_positions(&mut self.notes);

        if self.selected.as_ref() == Some(id) {
            let next_unlocked = (idx..self.notes.len())
                .filter_map(|i| self.notes.get(i))
                .find(|n| !self.is_note_locked(n))
                .or_else(|| {
                    (0..idx)
                        .rev()
                        .filter_map(|i| self.notes.get(i))
                        .find(|n| !self.is_note_locked(n))
                });
            self.selected = next_unlocked.map(|n| n.id.clone());
            self.selection_dirty = true;
        }
        self.dirty_notes.remove(id);
        self.removed_notes.push(id.clone());
        self.structure_dirty = true;
        self.visibility_epoch = self.visibility_epoch.wrapping_add(1);
        let _ = self.flush();
        true
    }

    pub fn duplicate_note(&mut self, id: &NoteId) -> Option<NoteId> {
        if !self.is_note_accessible(id) {
            return None;
        }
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
            folder_id: src.folder_id,
            cached_preview: src.cached_preview,
        };
        self.notes.insert(idx + 1, copy);
        normalize_positions(&mut self.notes);
        self.selected = Some(new_id.clone());
        self.mark_note_dirty(new_id.clone());
        self.selection_dirty = true;
        self.structure_dirty = true;
        let _ = self.flush();
        Some(new_id)
    }

    /// Reorders `id` directly before or after `anchor` in `self.folders`.
    pub fn reorder_folder_near(
        &mut self,
        id: &FolderId,
        anchor: &FolderId,
        place: DropPlace,
    ) -> bool {
        let _ = self.flush();
        if !reorder_by_anchor(
            &mut self.folders,
            |f| &f.id,
            id,
            anchor,
            place,
            normalize_folder_positions,
        ) {
            return false;
        }
        self.structure_dirty = true;
        let _ = self.flush();
        true
    }

    /// Moves a folder one step or to start/end (`Top/Up/Down/Bottom` map to grid order).
    pub fn move_folder(&mut self, id: &FolderId, dir: MoveDirection) -> bool {
        let Some(idx) = self.folders.iter().position(|f| &f.id == id) else {
            return false;
        };
        let last = self.folders.len().saturating_sub(1);
        let target = match dir {
            MoveDirection::Up => idx.saturating_sub(1),
            MoveDirection::Down => (idx + 1).min(last),
            MoveDirection::Top => 0,
            MoveDirection::Bottom => last,
        };
        if idx == target || self.folders.len() <= 1 {
            return idx == target && !self.folders.is_empty();
        }
        let _ = self.flush();
        let item = self.folders.remove(idx);
        self.folders.insert(target, item);
        normalize_folder_positions(&mut self.folders);
        self.structure_dirty = true;
        let _ = self.flush();
        true
    }

    /// Reorders an unlocked note directly before or after another unlocked `anchor` note.
    pub fn reorder_note_near(&mut self, id: &NoteId, anchor: &NoteId, place: DropPlace) -> bool {
        let id_accessible = self
            .notes
            .iter()
            .any(|n| &n.id == id && !self.is_note_locked(n));
        let anchor_accessible = self
            .notes
            .iter()
            .any(|n| &n.id == anchor && !self.is_note_locked(n));
        if !id_accessible || !anchor_accessible {
            return false;
        }
        let _ = self.flush();
        if !reorder_by_anchor(
            &mut self.notes,
            |n| &n.id,
            id,
            anchor,
            place,
            normalize_positions,
        ) {
            return false;
        }
        self.structure_dirty = true;
        let _ = self.flush();
        true
    }

    /// Moves an unlocked note within accessible notes (or within `scope` folder if `Some`).
    /// Skips invisible locked notes and out-of-scope notes so every move is visibly observable.
    pub fn move_note_in_scope(
        &mut self,
        id: &NoteId,
        dir: MoveDirection,
        scope: Option<&FolderId>,
    ) -> bool {
        let visible_indices: Vec<usize> = self
            .notes
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                !self.is_note_locked(n) && scope.is_none_or(|fid| n.folder_id.as_ref() == Some(fid))
            })
            .map(|(i, _)| i)
            .collect();
        let Some(vis_pos) = visible_indices
            .iter()
            .position(|&idx| &self.notes[idx].id == id)
        else {
            return false;
        };
        let last_vis = visible_indices.len().saturating_sub(1);
        let target_vis = match dir {
            MoveDirection::Up => vis_pos.saturating_sub(1),
            MoveDirection::Down => (vis_pos + 1).min(last_vis),
            MoveDirection::Top => 0,
            MoveDirection::Bottom => last_vis,
        };
        let from_idx = visible_indices[vis_pos];
        let target_idx = visible_indices[target_vis];
        self.reorder_note_to_index(from_idx, target_idx)
    }

    pub fn move_note(&mut self, id: &NoteId, dir: MoveDirection) -> bool {
        self.move_note_in_scope(id, dir, None)
    }

    fn reorder_note_to_index(&mut self, from_idx: usize, target_index: usize) -> bool {
        if self.notes.len() <= 1 || from_idx >= self.notes.len() {
            return false;
        }
        let clamped = target_index.min(self.notes.len() - 1);
        if from_idx == clamped {
            return true;
        }
        let _ = self.flush();
        let item = self.notes.remove(from_idx);
        self.notes.insert(clamped, item);
        normalize_positions(&mut self.notes);
        self.structure_dirty = true;
        let _ = self.flush();
        true
    }

    /// Sets an initial passcode on an unprotected folder and immediately locks it.
    pub fn set_folder_passcode(&mut self, id: &FolderId, passcode: &str) -> Result<(), LockError> {
        let idx = self
            .folders
            .iter()
            .position(|f| &f.id == id)
            .ok_or(LockError::FolderNotFound)?;
        if self.folders[idx].is_protected() {
            return Err(LockError::AlreadyProtected);
        }
        let hash = PasscodeHash::create(passcode)?;
        let _ = self.flush();
        self.folders[idx].lock = Some(hash);
        self.unlocked_folders.remove(id);
        self.clear_selected_if_locked();
        self.visibility_epoch = self.visibility_epoch.wrapping_add(1);
        self.structure_dirty = true;
        let _ = self.flush();
        Ok(())
    }

    /// Verifies `current` before replacing with `next`; rejects empty `next`.
    pub fn change_folder_passcode(
        &mut self,
        id: &FolderId,
        current: &str,
        next: &str,
    ) -> Result<(), LockError> {
        let idx = self
            .folders
            .iter()
            .position(|f| &f.id == id)
            .ok_or(LockError::FolderNotFound)?;
        let existing = self.folders[idx]
            .lock
            .as_ref()
            .ok_or(LockError::NotProtected)?;
        if !existing.verify(current) {
            return Err(LockError::WrongPasscode);
        }
        let next_hash = PasscodeHash::create(next)?;
        let _ = self.flush();
        self.folders[idx].lock = Some(next_hash);
        self.unlocked_folders.insert(id.clone());
        self.structure_dirty = true;
        let _ = self.flush();
        Ok(())
    }

    /// Verifies `current` before removing protection from the folder.
    pub fn remove_folder_passcode(
        &mut self,
        id: &FolderId,
        current: &str,
    ) -> Result<(), LockError> {
        let idx = self
            .folders
            .iter()
            .position(|f| &f.id == id)
            .ok_or(LockError::FolderNotFound)?;
        let existing = self.folders[idx]
            .lock
            .as_ref()
            .ok_or(LockError::NotProtected)?;
        if !existing.verify(current) {
            return Err(LockError::WrongPasscode);
        }
        let _ = self.flush();
        self.folders[idx].lock = None;
        self.unlocked_folders.remove(id);
        self.structure_dirty = true;
        let _ = self.flush();
        Ok(())
    }

    /// Verifies `passcode` and unlocks `id` for the current session.
    pub fn unlock_folder(&mut self, id: &FolderId, passcode: &str) -> Result<(), LockError> {
        let folder = self.folder(id).ok_or(LockError::FolderNotFound)?;
        let Some(existing) = folder.lock.as_ref() else {
            return Ok(());
        };
        if !existing.verify(passcode) {
            return Err(LockError::WrongPasscode);
        }
        self.unlocked_folders.insert(id.clone());
        self.visibility_epoch = self.visibility_epoch.wrapping_add(1);
        Ok(())
    }

    /// Re-locks a protected folder for the current session and clears `selected` if it pointed inside.
    pub fn lock_folder(&mut self, id: &FolderId) -> bool {
        let Some(folder) = self.folder(id) else {
            return false;
        };
        if !folder.is_protected() {
            return false;
        }
        self.unlocked_folders.remove(id);
        self.clear_selected_if_locked();
        self.visibility_epoch = self.visibility_epoch.wrapping_add(1);
        true
    }

    /// Locks all currently unlocked protected folders and clears `selected` if it pointed inside.
    pub fn lock_all_folders(&mut self) {
        self.unlocked_folders.clear();
        self.clear_selected_if_locked();
        self.visibility_epoch = self.visibility_epoch.wrapping_add(1);
    }

    fn clear_selected_if_locked(&mut self) {
        let locked_sel = self
            .selected
            .as_ref()
            .and_then(|sid| self.notes.iter().find(|n| &n.id == sid))
            .is_some_and(|n| self.is_note_locked(n));
        if locked_sel {
            self.selected = None;
            self.selection_dirty = true;
            if self.dirty_deadline.is_none() {
                self.dirty_deadline = Some(Instant::now() + SAVE_DEBOUNCE);
            }
        }
    }

    pub fn tick_persistence(&mut self, now: Instant) -> TickOutcome {
        let (acked_seq, err) = self.store.poll_writer_status();
        self.dirty_notes.retain(|_, seq| *seq > acked_seq);
        if let Some(err) = err {
            self.last_error = Some(err);
        }

        if let Some(deadline) = self.dirty_deadline {
            if now >= deadline {
                self.dirty_deadline = None;
                let seq = self.store.next_seq();
                let patch = self.build_patch(seq, false);
                self.structure_dirty = false;
                self.selection_dirty = false;
                self.store.write_patch_async(patch);
                return TickOutcome::SavedSnapshot;
            }
        }

        if now >= self.next_poll_at {
            self.next_poll_at = now + EXTERNAL_POLL_INTERVAL;
            if let Some((ext_folders, ext_labels, ext_notes, ext_sel)) =
                self.store.check_external_update()
            {
                self.merge_external(ext_folders, ext_labels, ext_notes, ext_sel);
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
        if self.dirty_notes.is_empty()
            && !self.structure_dirty
            && !self.selection_dirty
            && self.dirty_deadline.is_none()
            && self.removed_notes.is_empty()
        {
            return Ok(());
        }
        self.dirty_deadline = None;
        let seq = self.store.next_seq();
        let patch = self.build_patch(seq, false);
        let res = self.store.write_patch_sync(patch);
        if let Err(ref e) = res {
            self.last_error = Some(StoreError::Io(std::io::Error::other(e.to_string())));
        } else {
            self.dirty_notes.clear();
            self.structure_dirty = false;
            self.selection_dirty = false;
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
            .find(|n| &n.id == id && !self.is_note_locked(n))
            .ok_or(ExportError::NoteNotFound)?;
        transfer::format_single_note(note, format)
    }

    pub fn export_all(&mut self, format: ExportFormat) -> Result<String, ExportError> {
        self.flush()?;
        let accessible: Vec<Note> = self
            .notes
            .iter()
            .filter(|n| !self.is_note_locked(n))
            .cloned()
            .collect();
        transfer::format_all_notes(&accessible, format)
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
            let (_folders, _labels, parsed, _) = wire::parse_import_json(raw);
            if parsed.is_empty() {
                return Err(ImportError::EmptyBackup);
            }
            let mut ids = Vec::with_capacity(parsed.len());
            for mut note in parsed {
                let fresh_id = NoteId::new_v4();
                note.id = fresh_id.clone();
                note.position = self.notes.len();
                if let Some(ref fid) = note.folder_id {
                    if self.folder(fid).is_none() || self.is_folder_locked(fid) {
                        note.folder_id = None;
                    }
                }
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
            let cached_preview = doc.preview(MAX_CACHED_PREVIEW_CHARS);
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
                folder_id: None,
                cached_preview,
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
            let doc = RichDoc::from_plain_text(raw);
            let cached_preview = doc.preview(MAX_CACHED_PREVIEW_CHARS);
            self.notes.push(Note {
                id: id.clone(),
                title: stem.to_string(),
                body: doc,
                format: NoteFormat::from_extension(&ext),
                created_at_ms: now,
                updated_at_ms: now,
                position: pos,
                labels: Vec::new(),
                folder_id: None,
                cached_preview,
            });
            vec![id]
        };

        normalize_positions(&mut self.notes);
        if let Some(first) = created_ids.iter().find(|id| self.is_note_accessible(id)) {
            self.selected = Some(first.clone());
            self.selection_dirty = true;
        }
        for id in &created_ids {
            self.mark_note_dirty(id.clone());
        }
        self.structure_dirty = true;
        self.flush()?;
        Ok(created_ids)
    }

    fn merge_external(
        &mut self,
        mut ext_folders: Vec<Folder>,
        ext_labels: Vec<Label>,
        mut ext_notes: Vec<Note>,
        ext_sel: Option<NoteId>,
    ) {
        normalize_folder_positions(&mut ext_folders);
        if !self.dirty_notes.is_empty() {
            let dirty_ids: Vec<NoteId> = self.dirty_notes.keys().cloned().collect();
            for dirty_id in dirty_ids {
                if let Some(mut local) = self.notes.iter().find(|n| n.id == dirty_id).cloned() {
                    if let Some(ref fid) = local.folder_id {
                        if !ext_folders.iter().any(|f| &f.id == fid) {
                            local.folder_id = None;
                        }
                    }
                    if let Some(slot) = ext_notes.iter_mut().find(|n| n.id == local.id) {
                        *slot = local;
                    } else {
                        ext_notes.push(local);
                    }
                }
            }
        }
        for note in &mut ext_notes {
            if let Some(ref fid) = note.folder_id {
                if !ext_folders.iter().any(|f| &f.id == fid) {
                    note.folder_id = None;
                }
            }
        }
        normalize_positions(&mut ext_notes);
        // Re-lock any folder whose passcode hash changed externally or was removed.
        self.unlocked_folders.retain(|fid| {
            let old_lock = self
                .folders
                .iter()
                .find(|f| &f.id == fid)
                .and_then(|f| f.lock.as_ref());
            let new_lock = ext_folders
                .iter()
                .find(|f| &f.id == fid)
                .and_then(|f| f.lock.as_ref());
            matches!((old_lock, new_lock), (Some(a), Some(b)) if a == b)
        });
        self.folders = ext_folders;
        self.labels = ext_labels;
        self.notes = ext_notes;
        let is_accessible = |id: &NoteId| {
            self.notes
                .iter()
                .any(|n| &n.id == id && !self.is_note_locked(n))
        };
        if self.selected.as_ref().is_none_or(|sel| !is_accessible(sel)) {
            self.selected = ext_sel.filter(is_accessible).or_else(|| {
                self.notes
                    .iter()
                    .find(|n| !self.is_note_locked(n))
                    .map(|n| n.id.clone())
            });
        }
        self.visibility_epoch = self.visibility_epoch.wrapping_add(1);
        self.store.reset_mirror_async(
            &self.folders,
            &self.labels,
            &self.notes,
            self.selected.as_ref(),
        );
    }
}

impl Drop for Notebook {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

fn reorder_by_anchor<T, K: PartialEq>(
    items: &mut Vec<T>,
    key_of: impl Fn(&T) -> &K,
    id: &K,
    anchor: &K,
    place: DropPlace,
    normalize: impl Fn(&mut [T]),
) -> bool {
    if id == anchor || items.len() <= 1 {
        return false;
    }
    let Some(from_idx) = items.iter().position(|item| key_of(item) == id) else {
        return false;
    };
    let Some(anchor_idx) = items.iter().position(|item| key_of(item) == anchor) else {
        return false;
    };
    let raw_insert = match place {
        DropPlace::Before => anchor_idx,
        DropPlace::After => anchor_idx + 1,
    };
    let insert_idx = if from_idx < raw_insert {
        raw_insert - 1
    } else {
        raw_insert
    };
    if insert_idx == from_idx {
        return true;
    }
    let item = items.remove(from_idx);
    items.insert(insert_idx, item);
    normalize(items);
    true
}

fn normalize_positions(notes: &mut [Note]) {
    for (i, n) in notes.iter_mut().enumerate() {
        n.position = i;
    }
}

fn normalize_folder_positions(folders: &mut [Folder]) {
    for (i, f) in folders.iter_mut().enumerate() {
        f.set_position(i);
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

        let feature_label = LabelId::parse("feature").unwrap();
        let id = book.add_note(Some("  Checklist  "), RichDoc::empty(), &[feature_label]);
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

    #[test]
    fn folders_crud_membership_persistence_and_delete_unfiles() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();

        assert!(book.create_folder("   ").is_none());
        let work_id = book.create_folder("  Work  ").unwrap();
        assert_eq!(book.folders().len(), 1);
        assert_eq!(book.folders()[0].name(), "Work");

        assert!(book.rename_folder(&work_id, "Projects"));
        assert!(!book.rename_folder(&work_id, "  "));

        let note_id =
            book.add_note_in_folder(Some("Sprint"), RichDoc::empty(), &[], Some(&work_id));
        assert_eq!(book.notes()[0].folder_id(), Some(&work_id));
        book.flush().unwrap();

        let reopened = Notebook::open(dir.path()).unwrap();
        assert_eq!(reopened.folders().len(), 1);
        assert_eq!(reopened.folders()[0].name(), "Projects");
        assert_eq!(reopened.notes()[0].folder_id(), Some(&work_id));

        assert!(book.delete_folder(&work_id));
        assert!(book.folders().is_empty());
        assert_eq!(book.notes().len(), 1);
        assert_eq!(book.notes()[0].id(), &note_id);
        assert_eq!(book.notes()[0].folder_id(), None);
    }

    #[test]
    fn live_markdown_autoformat_blocks_inline_and_undo() {
        use crate::document::{HeadingLevel, InlineMarks, LineKind};
        let mut doc = RichDoc::empty();
        assert!(!doc.can_undo());

        // Block prefix: "# " -> Heading1
        let o1 = doc.insert_typed_text(0, "#", InlineMarks::NONE, Some(100), true);
        assert!(!o1.autoformatted);
        let o2 = doc.insert_typed_text(1, " ", InlineMarks::NONE, Some(120), true);
        assert!(o2.autoformatted);
        assert_eq!(o2.cursor_after, 0);
        assert_eq!(doc.as_str(), "");
        assert_eq!(doc.lines()[0], LineKind::Heading(HeadingLevel::H1));

        // Inline bold: "**bold**" -> "bold" with BOLD, then space does not inherit BOLD
        let mut cur = 0;
        for (i, ch) in ["*", "*", "b", "o", "l", "d", "*", "*"]
            .into_iter()
            .enumerate()
        {
            let out =
                doc.insert_typed_text(cur, ch, InlineMarks::NONE, Some(200 + i as u64 * 10), true);
            cur = out.cursor_after;
        }
        assert_eq!(doc.as_str(), "bold");
        assert_eq!(cur, 4);
        assert!(doc.marks()[0].marks.has(InlineMarks::BOLD));

        let sp = doc.insert_typed_text(cur, " ", InlineMarks::NONE, Some(350), true);
        assert_eq!(doc.as_str(), "bold ");
        assert_eq!(doc.marks().len(), 1);
        assert_eq!(doc.marks()[0].range, 0..4);
        assert!(sp.cursor_after == 5);

        // Intraword underscore is preserved (snake_case_name)
        let mut c2 = sp.cursor_after;
        for ch in "snake_case_name".chars() {
            let s = ch.to_string();
            let out = doc.insert_typed_text(c2, &s, InlineMarks::NONE, Some(400), true);
            assert!(!out.autoformatted);
            c2 = out.cursor_after;
        }
        assert!(doc.as_str().ends_with("snake_case_name"));

        // Undo reverts back cleanly
        assert!(doc.can_undo());
        assert!(doc.undo().is_some());
        assert!(doc.can_redo());
    }

    #[test]
    fn folder_colors_and_reordering_persist() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        let f1 = book.create_folder("Alpha").unwrap();
        let f2 = book.create_folder("Beta").unwrap();
        let f3 = book.create_folder("Gamma").unwrap();

        assert!(book.set_folder_color(&f2, Some(FolderColor::Emerald)));
        assert!(book.reorder_folder_near(&f3, &f1, DropPlace::Before));
        assert_eq!(
            book.folders()
                .iter()
                .map(|f| f.id().clone())
                .collect::<Vec<_>>(),
            vec![f3.clone(), f1.clone(), f2.clone()]
        );
        assert!(book.move_folder(&f2, MoveDirection::Top));
        assert_eq!(
            book.folders()
                .iter()
                .map(|f| f.id().clone())
                .collect::<Vec<_>>(),
            vec![f2.clone(), f3.clone(), f1.clone()]
        );
        drop(book);

        let reopened = Notebook::open(dir.path()).unwrap();
        assert_eq!(
            reopened.folder(&f2).unwrap().color(),
            Some(FolderColor::Emerald)
        );
        assert_eq!(
            reopened
                .folders()
                .iter()
                .map(|f| f.id().clone())
                .collect::<Vec<_>>(),
            vec![f2, f3, f1]
        );
    }

    #[test]
    fn folder_passcode_hides_notes_and_enforces_lock_invariants() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        let secret_dir = book.create_folder("Secret").unwrap();
        let public_note = book.add_note(Some("Public"), RichDoc::empty(), &[]);
        let secret_note = book.add_note_in_folder(
            Some("Secret Note"),
            RichDoc::empty(),
            &[],
            Some(&secret_dir),
        );
        let _ = book.flush();

        assert_eq!(
            book.set_folder_passcode(&secret_dir, "   "),
            Err(LockError::EmptyPasscode)
        );
        let epoch_before = book.visibility_epoch();
        book.set_folder_passcode(&secret_dir, "pass-1").unwrap();

        // Setting a passcode immediately locks the folder and hides member notes from every read/write path.
        assert!(book.is_folder_locked(&secret_dir));
        assert_ne!(book.visibility_epoch(), epoch_before);
        assert_eq!(
            book.notes()
                .iter()
                .map(|n| n.id().clone())
                .collect::<Vec<_>>(),
            vec![public_note.clone()]
        );
        assert_eq!(book.selected_id(), None);
        assert!(book.selected().is_none());
        assert!(book.edit_selected(|_| ()).is_none());
        assert_eq!(
            book.locked_folder_for_note(&secret_note),
            Some(secret_dir.clone())
        );
        assert_eq!(book.locked_folder_for_note(&public_note), None);
        assert!(!book.select_note(Some(&secret_note)));
        assert!(!book.assign_note_folder(&secret_note, None));
        assert!(!book.rename_note(&secret_note, "Tampered"));
        let bug_label = LabelId::parse("bug").unwrap();
        assert!(!book.toggle_label(&secret_note, &bug_label));
        assert!(!book.delete_note(&secret_note));
        assert!(book.duplicate_note(&secret_note).is_none());
        assert!(!book.rename_folder(&secret_dir, "Renamed"));
        assert!(!book.set_folder_color(&secret_dir, Some(FolderColor::Coral)));
        assert!(!book.delete_folder(&secret_dir));
        assert!(matches!(
            book.export_note(&secret_note, ExportFormat::Markdown),
            Err(ExportError::NoteNotFound)
        ));
        let exported = book.export_all(ExportFormat::PlainText).unwrap();
        assert!(!exported.contains("Secret Note"));
        assert!(exported.contains("Public"));

        // Wrong passcode fails; correct passcode unlocks and allows access & re-locking.
        assert_eq!(
            book.unlock_folder(&secret_dir, "wrong"),
            Err(LockError::WrongPasscode)
        );
        book.unlock_folder(&secret_dir, "pass-1").unwrap();
        assert!(!book.is_folder_locked(&secret_dir));
        assert!(book.select_note(Some(&secret_note)));
        assert_eq!(book.selected_id(), Some(&secret_note));
        assert_eq!(book.notes().len(), 2);

        // Explicitly re-locking hides notes and clears selection again.
        assert!(book.lock_folder(&secret_dir));
        assert!(book.is_folder_locked(&secret_dir));
        assert_eq!(book.selected_id(), None);
        assert_eq!(book.notes().len(), 1);
        book.unlock_folder(&secret_dir, "pass-1").unwrap();
        assert!(book.select_note(Some(&secret_note)));

        book.change_folder_passcode(&secret_dir, "pass-1", "pass-2")
            .unwrap();
        drop(book);

        // Reopen starts locked again and does not restore locked selection.
        let mut reopened = Notebook::open(dir.path()).unwrap();
        assert!(reopened.is_folder_locked(&secret_dir));
        assert_eq!(reopened.selected_id(), Some(&public_note));
        assert_eq!(
            reopened.unlock_folder(&secret_dir, "pass-1"),
            Err(LockError::WrongPasscode)
        );
        reopened.unlock_folder(&secret_dir, "pass-2").unwrap();
        reopened
            .remove_folder_passcode(&secret_dir, "pass-2")
            .unwrap();
        assert!(!reopened.folder(&secret_dir).unwrap().is_protected());
    }

    #[test]
    fn locked_folder_blocks_add_note_and_json_import_into_locked_folder() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        let locked_dir = book.create_folder("Vault").unwrap();
        book.set_folder_passcode(&locked_dir, "1234").unwrap();
        assert!(book.is_folder_locked(&locked_dir));

        let added =
            book.add_note_in_folder(Some("New Note"), RichDoc::empty(), &[], Some(&locked_dir));
        assert_eq!(book.selected_id(), Some(&added));
        assert_eq!(book.selected().unwrap().folder_id(), None);

        let json = format!(
            r#"{{
                "folders": [{{ "id": "{}", "name": "Vault", "createdAt": 1, "position": 0 }}],
                "notes": [{{
                    "id": "imp-1",
                    "title": "Imported",
                    "content": "<p>hello</p>",
                    "createdAt": 1,
                    "updatedAt": 1,
                    "position": 0,
                    "labels": [],
                    "folderId": "{}"
                }}]
            }}"#,
            locked_dir.as_str(),
            locked_dir.as_str()
        );
        let imported = book.import_bytes("backup.json", json.as_bytes()).unwrap();
        assert_eq!(imported.len(), 1);
        assert_eq!(book.selected_id(), Some(&imported[0]));
        assert_eq!(book.selected().unwrap().folder_id(), None);
    }

    #[test]
    fn labels_crud_cascading_delete_and_persistence_roundtrip() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        assert_eq!(book.labels().len(), 10);

        // Create a custom tag and attach it to a note.
        let custom_id = book
            .create_label("  Urgent  ", [0xff, 0x33, 0x22])
            .expect("custom label created");
        assert_eq!(book.label(&custom_id).unwrap().name, "Urgent");
        assert_eq!(book.label(&custom_id).unwrap().rgb, [0xff, 0x33, 0x22]);

        let note_id = book.add_note(Some("Triage"), RichDoc::empty(), &[]);
        assert!(book.toggle_label(&note_id, &custom_id));
        assert!(book.selected().unwrap().labels().contains(&custom_id));

        // Update tag name and color.
        assert!(book.update_label(&custom_id, "Critical", [0xaa, 0x11, 0x99]));
        assert_eq!(book.label(&custom_id).unwrap().name, "Critical");
        assert_eq!(book.label(&custom_id).unwrap().rgb, [0xaa, 0x11, 0x99]);

        // Reopen and verify persistence.
        drop(book);
        let mut reopened = Notebook::open(dir.path()).unwrap();
        assert_eq!(reopened.label(&custom_id).unwrap().name, "Critical");
        assert_eq!(reopened.label(&custom_id).unwrap().rgb, [0xaa, 0x11, 0x99]);
        assert!(reopened.notes()[0].labels().contains(&custom_id));

        // Delete tag and verify cascading removal from notes + persistence.
        assert!(reopened.delete_label(&custom_id));
        assert!(reopened.label(&custom_id).is_none());
        assert!(!reopened.notes()[0].labels().contains(&custom_id));
        drop(reopened);

        let after_delete = Notebook::open(dir.path()).unwrap();
        assert!(after_delete.label(&custom_id).is_none());
        assert!(!after_delete.notes()[0].labels().contains(&custom_id));
    }
}
