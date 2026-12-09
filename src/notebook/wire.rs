use super::lock::PasscodeHash;
use super::{
    default_labels, Folder, FolderColor, FolderId, Label, LabelId, Note, NoteFormat, NoteId,
    StoreError,
};
use crate::document::RichDoc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::SystemTime;

const NOTES_FILENAME: &str = "notes.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredFolder {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    created_at: u64,
    #[serde(default)]
    position: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lock: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredNote {
    #[serde(default)]
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    content: String,
    #[serde(default)]
    created_at: u64,
    #[serde(default)]
    updated_at: u64,
    #[serde(default)]
    position: usize,
    #[serde(default)]
    labels: Vec<String>,
    #[serde(default)]
    format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    folder_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredLabel {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    rgb: [u8; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredNotebook {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    folders: Vec<StoredFolder>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    labels: Option<Vec<StoredLabel>>,
    #[serde(default)]
    notes: Vec<StoredNote>,
    #[serde(default)]
    selected_note_id: Option<String>,
}

/// Owned snapshot of one dirty note shipped to `"inki-store-writer"`.
/// `body.to_html()` runs exclusively on the background writer thread, never the UI thread.
pub(super) struct DirtyNotePayload {
    pub id: NoteId,
    pub title: String,
    pub body: RichDoc,
    pub format_wire: &'static str,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub position: usize,
    pub labels_wire: Vec<String>,
    pub folder_id: Option<FolderId>,
}

impl DirtyNotePayload {
    pub(super) fn from_note(n: &Note) -> Self {
        Self {
            id: n.id().clone(),
            title: n.title().to_string(),
            body: n.body().clone_without_undo(),
            format_wire: n.format().wire_key(),
            created_at_ms: n.created_at_ms(),
            updated_at_ms: n.updated_at_ms(),
            position: n.position(),
            labels_wire: n.labels().iter().map(|l| l.as_str().to_string()).collect(),
            folder_id: n.folder_id().cloned(),
        }
    }

    fn into_stored(self) -> StoredNote {
        StoredNote {
            id: self.id.as_str().to_string(),
            title: self.title,
            content: self.body.to_html(),
            created_at: self.created_at_ms,
            updated_at: self.updated_at_ms,
            position: self.position,
            labels: self.labels_wire,
            format: Some(self.format_wire.to_string()),
            folder_id: self.folder_id.map(|id| id.as_str().to_string()),
        }
    }
}

pub(super) struct StorePatch {
    pub seq: u64,
    pub folders: Option<Vec<Folder>>,
    pub labels: Option<Vec<Label>>,
    pub upsert_notes: Vec<DirtyNotePayload>,
    pub remove_notes: Vec<NoteId>,
    pub note_order: Option<Vec<NoteId>>,
    pub selected: Option<Option<NoteId>>,
}

enum WriterMsg {
    Patch {
        patch: StorePatch,
        ack: Option<Sender<Result<Option<SystemTime>, String>>>,
    },
    ResetAll {
        seq: u64,
        folders: Vec<Folder>,
        labels: Vec<Label>,
        notes: Vec<DirtyNotePayload>,
        selected: Option<NoteId>,
    },
    Shutdown,
}

struct WriteAck {
    seq: u64,
    result: Result<Option<SystemTime>, String>,
}

/// Writer-thread-owned mirror of `StoredNotebook` so untouched notes never re-run
/// `RichDoc::to_html()` on note switches or single-note edits.
struct WriterMirror {
    notebook: StoredNotebook,
    note_idx_by_id: HashMap<String, usize>,
}

impl WriterMirror {
    fn from_initial(
        folders: &[Folder],
        labels: &[Label],
        notes: &[Note],
        selected: Option<&NoteId>,
        raw_html_by_id: &HashMap<String, String>,
    ) -> Self {
        let stored_folders = folders.iter().map(to_stored_folder).collect();
        let stored_labels = Some(labels.iter().map(to_stored_label).collect());
        let stored_notes: Vec<StoredNote> = notes
            .iter()
            .map(|n| StoredNote {
                id: n.id().as_str().to_string(),
                title: n.title().to_string(),
                content: raw_html_by_id
                    .get(n.id().as_str())
                    .cloned()
                    .unwrap_or_else(|| n.body().to_html()),
                created_at: n.created_at_ms(),
                updated_at: n.updated_at_ms(),
                position: n.position(),
                labels: n.labels().iter().map(|l| l.as_str().to_string()).collect(),
                format: Some(n.format().wire_key().to_string()),
                folder_id: n.folder_id().map(|id| id.as_str().to_string()),
            })
            .collect();
        let mut mirror = Self {
            notebook: StoredNotebook {
                folders: stored_folders,
                labels: stored_labels,
                notes: stored_notes,
                selected_note_id: selected.map(|id| id.as_str().to_string()),
            },
            note_idx_by_id: HashMap::new(),
        };
        mirror.rebuild_index();
        mirror
    }

    fn rebuild_index(&mut self) {
        self.note_idx_by_id.clear();
        for (i, n) in self.notebook.notes.iter().enumerate() {
            self.note_idx_by_id.insert(n.id.clone(), i);
        }
    }

    fn apply_patch(&mut self, patch: StorePatch) {
        if let Some(folders) = patch.folders {
            self.notebook.folders = folders.iter().map(to_stored_folder).collect();
        }
        if let Some(labels) = patch.labels {
            self.notebook.labels = Some(labels.iter().map(to_stored_label).collect());
        }
        if !patch.remove_notes.is_empty() {
            let remove_set: std::collections::HashSet<&str> =
                patch.remove_notes.iter().map(|id| id.as_str()).collect();
            self.notebook
                .notes
                .retain(|n| !remove_set.contains(n.id.as_str()));
            self.rebuild_index();
        }
        for payload in patch.upsert_notes {
            let stored = payload.into_stored();
            if let Some(&idx) = self.note_idx_by_id.get(&stored.id) {
                self.notebook.notes[idx] = stored;
            } else {
                let idx = self.notebook.notes.len();
                self.note_idx_by_id.insert(stored.id.clone(), idx);
                self.notebook.notes.push(stored);
            }
        }
        if let Some(order) = patch.note_order {
            let mut by_id: HashMap<String, StoredNote> = self
                .notebook
                .notes
                .drain(..)
                .map(|n| (n.id.clone(), n))
                .collect();
            for (pos, id) in order.iter().enumerate() {
                if let Some(mut note) = by_id.remove(id.as_str()) {
                    note.position = pos;
                    self.notebook.notes.push(note);
                }
            }
            self.rebuild_index();
        }
        if let Some(selected) = patch.selected {
            self.notebook.selected_note_id = selected.map(|id| id.as_str().to_string());
        }
    }

    fn reset_all(
        &mut self,
        folders: Vec<Folder>,
        labels: Vec<Label>,
        notes: Vec<DirtyNotePayload>,
        selected: Option<NoteId>,
    ) {
        self.notebook = StoredNotebook {
            folders: folders.iter().map(to_stored_folder).collect(),
            labels: Some(labels.iter().map(to_stored_label).collect()),
            notes: notes
                .into_iter()
                .map(DirtyNotePayload::into_stored)
                .collect(),
            selected_note_id: selected.map(|id| id.as_str().to_string()),
        };
        self.rebuild_index();
    }
}

pub(super) struct Store {
    notes_path: PathBuf,
    last_known_mtime: Option<SystemTime>,
    next_seq: u64,
    acked_seq: u64,
    tx: Sender<WriterMsg>,
    ack_rx: Receiver<WriteAck>,
    handle: Option<JoinHandle<()>>,
}

pub(super) type ParsedNotebook = (Vec<Folder>, Vec<Label>, Vec<Note>, Option<NoteId>);
pub(super) type OpenedStore = (Store, Vec<Folder>, Vec<Label>, Vec<Note>, Option<NoteId>);

impl Store {
    pub(super) fn open(data_dir: &Path) -> Result<OpenedStore, StoreError> {
        fs::create_dir_all(data_dir)?;
        let notes_path = data_dir.join(NOTES_FILENAME);

        let (folders, labels, notes, selected, mtime, raw_html_by_id) = if notes_path.exists() {
            let meta_mtime = fs::metadata(&notes_path).and_then(|m| m.modified()).ok();
            let raw = fs::read_to_string(&notes_path).unwrap_or_default();
            let raw_html_by_id = extract_raw_html_map(&raw);
            let (folders, labels, notes, sel) = parse_stored_notebook(&raw);
            (folders, labels, notes, sel, meta_mtime, raw_html_by_id)
        } else {
            (
                Vec::new(),
                default_labels(),
                Vec::new(),
                None,
                None,
                HashMap::new(),
            )
        };

        let mut mirror = WriterMirror::from_initial(
            &folders,
            &labels,
            &notes,
            selected.as_ref(),
            &raw_html_by_id,
        );

        let (tx, rx) = mpsc::channel::<WriterMsg>();
        let (ack_tx, ack_rx) = mpsc::channel::<WriteAck>();
        let worker_path = notes_path.clone();

        let handle = std::thread::Builder::new()
            .name("inki-store-writer".to_string())
            .spawn(move || {
                while let Ok(first) = rx.recv() {
                    let mut batch = vec![first];
                    while let Ok(more) = rx.try_recv() {
                        batch.push(more);
                    }

                    let mut latest_seq = 0u64;
                    let mut acks: Vec<Sender<Result<Option<SystemTime>, String>>> = Vec::new();
                    let mut should_write = false;
                    let mut shutdown = false;

                    for msg in batch {
                        match msg {
                            WriterMsg::Patch { patch, ack } => {
                                latest_seq = latest_seq.max(patch.seq);
                                mirror.apply_patch(patch);
                                should_write = true;
                                if let Some(reply) = ack {
                                    acks.push(reply);
                                }
                            }
                            WriterMsg::ResetAll {
                                seq,
                                folders,
                                labels,
                                notes,
                                selected,
                            } => {
                                latest_seq = latest_seq.max(seq);
                                mirror.reset_all(folders, labels, notes, selected);
                            }
                            WriterMsg::Shutdown => {
                                shutdown = true;
                            }
                        }
                    }

                    if should_write {
                        let res =
                            write_atomic(&worker_path, &mirror.notebook).map_err(|e| e.to_string());
                        for reply in acks {
                            let _ = reply.send(res.clone());
                        }
                        let _ = ack_tx.send(WriteAck {
                            seq: latest_seq,
                            result: res,
                        });
                    }

                    if shutdown {
                        break;
                    }
                }
            })?;

        Ok((
            Self {
                notes_path,
                last_known_mtime: mtime,
                next_seq: 0,
                acked_seq: 0,
                tx,
                ack_rx,
                handle: Some(handle),
            },
            folders,
            labels,
            notes,
            selected,
        ))
    }

    pub(super) fn next_seq(&mut self) -> u64 {
        self.next_seq += 1;
        self.next_seq
    }

    pub(super) fn write_patch_async(&self, patch: StorePatch) {
        let _ = self.tx.send(WriterMsg::Patch { patch, ack: None });
    }

    pub(super) fn write_patch_sync(&mut self, patch: StorePatch) -> Result<(), StoreError> {
        let seq = patch.seq;
        let (ack_tx, ack_rx) = mpsc::channel();
        self.tx
            .send(WriterMsg::Patch {
                patch,
                ack: Some(ack_tx),
            })
            .map_err(|_| StoreError::Io(std::io::Error::other("writer thread stopped")))?;
        match ack_rx.recv() {
            Ok(Ok(mtime)) => {
                if mtime.is_some() {
                    self.last_known_mtime = mtime;
                }
                self.acked_seq = self.acked_seq.max(seq);
                Ok(())
            }
            Ok(Err(msg)) => Err(StoreError::Io(std::io::Error::other(msg))),
            Err(_) => Err(StoreError::Io(std::io::Error::other(
                "writer thread dropped",
            ))),
        }
    }

    pub(super) fn reset_mirror_async(
        &mut self,
        folders: &[Folder],
        labels: &[Label],
        notes: &[Note],
        selected: Option<&NoteId>,
    ) {
        let seq = self.next_seq();
        let payload_notes = notes.iter().map(DirtyNotePayload::from_note).collect();
        let _ = self.tx.send(WriterMsg::ResetAll {
            seq,
            folders: folders.to_vec(),
            labels: labels.to_vec(),
            notes: payload_notes,
            selected: selected.cloned(),
        });
    }

    pub(super) fn poll_writer_status(&mut self) -> (u64, Option<StoreError>) {
        let mut latest_err = None;
        while let Ok(ack) = self.ack_rx.try_recv() {
            match ack.result {
                Ok(mtime) => {
                    if mtime.is_some() {
                        self.last_known_mtime = mtime;
                    }
                    self.acked_seq = self.acked_seq.max(ack.seq);
                }
                Err(msg) => {
                    latest_err = Some(StoreError::Io(std::io::Error::other(msg)));
                }
            }
        }
        (self.acked_seq, latest_err)
    }

    pub(super) fn check_external_update(&mut self) -> Option<ParsedNotebook> {
        let mtime = fs::metadata(&self.notes_path)
            .and_then(|m| m.modified())
            .ok()?;
        if Some(mtime) == self.last_known_mtime {
            return None;
        }
        self.last_known_mtime = Some(mtime);
        let raw = fs::read_to_string(&self.notes_path).ok()?;
        Some(parse_stored_notebook(&raw))
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        let _ = self.tx.send(WriterMsg::Shutdown);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn write_atomic(target: &Path, payload: &StoredNotebook) -> std::io::Result<Option<SystemTime>> {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let tmp_path = parent.join(".notes.json.tmp");
    let json =
        serde_json::to_string_pretty(payload).map_err(|e| std::io::Error::other(e.to_string()))?;

    {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(json.as_bytes())?;
        file.sync_all()?;
    }

    // On Windows, fs::rename replaces an existing target file since Rust 1.60+.
    fs::rename(&tmp_path, target)?;
    Ok(fs::metadata(target).and_then(|m| m.modified()).ok())
}

fn to_stored_folder(f: &Folder) -> StoredFolder {
    StoredFolder {
        id: f.id().as_str().to_string(),
        name: f.name().to_string(),
        created_at: f.created_at_ms(),
        position: f.position(),
        color: f.color().map(|c| c.meta().wire_key.to_string()),
        lock: f.lock_hash().map(PasscodeHash::to_wire),
    }
}

fn to_stored_label(l: &Label) -> StoredLabel {
    StoredLabel {
        id: l.id.as_str().to_string(),
        name: l.name.clone(),
        rgb: l.rgb,
    }
}

fn to_stored_note(n: &Note) -> StoredNote {
    StoredNote {
        id: n.id().as_str().to_string(),
        title: n.title().to_string(),
        content: n.body().to_html(),
        created_at: n.created_at_ms(),
        updated_at: n.updated_at_ms(),
        position: n.position(),
        labels: n.labels().iter().map(|l| l.as_str().to_string()).collect(),
        format: Some(n.format().wire_key().to_string()),
        folder_id: n.folder_id().map(|id| id.as_str().to_string()),
    }
}

pub(super) fn serialize_notes_json(notes: &[Note]) -> Result<String, String> {
    let stored: Vec<StoredNote> = notes.iter().map(to_stored_note).collect();
    serde_json::to_string_pretty(&stored).map_err(|e| e.to_string())
}

fn extract_raw_html_map(raw: &str) -> HashMap<String, String> {
    if let Ok(nb) = serde_json::from_str::<StoredNotebook>(raw) {
        return nb
            .notes
            .into_iter()
            .filter(|n| !n.id.trim().is_empty())
            .map(|n| (n.id, n.content))
            .collect();
    }
    HashMap::new()
}

/// Parses `{ folders, labels, notes, selectedNoteId }`, `Vec<StoredNote>`, or a single `StoredNote`.
pub(super) fn parse_import_json(raw: &str) -> ParsedNotebook {
    if let Ok(nb) = serde_json::from_str::<StoredNotebook>(raw) {
        let has_labels = nb.labels.is_some();
        let folders = sanitize_folders(nb.folders);
        let labels = match nb.labels {
            Some(raw_labels) => sanitize_labels(raw_labels),
            None => default_labels(),
        };
        let notes = sanitize_notes(nb.notes, &folders, &labels);
        let sel = nb.selected_note_id.and_then(|s| NoteId::parse(&s));
        if !notes.is_empty() || !folders.is_empty() || has_labels {
            return (folders, labels, notes, sel);
        }
    }
    let defaults = default_labels();
    if let Ok(list) = serde_json::from_str::<Vec<StoredNote>>(raw) {
        let notes = sanitize_notes(list, &[], &defaults);
        if !notes.is_empty() {
            return (Vec::new(), defaults, notes, None);
        }
    }
    if let Ok(single) = serde_json::from_str::<StoredNote>(raw) {
        let notes = sanitize_notes(vec![single], &[], &defaults);
        return (Vec::new(), defaults, notes, None);
    }
    (Vec::new(), defaults, Vec::new(), None)
}

fn parse_stored_notebook(raw: &str) -> ParsedNotebook {
    if raw.trim().is_empty() {
        return (Vec::new(), default_labels(), Vec::new(), None);
    }
    parse_import_json(raw)
}

fn sanitize_labels(raw_labels: Vec<StoredLabel>) -> Vec<Label> {
    let mut seen = std::collections::HashSet::new();
    raw_labels
        .into_iter()
        .filter_map(|sl| {
            let name = sl.name.trim().to_string();
            if name.is_empty() {
                return None;
            }
            let id = LabelId::parse(&sl.id).unwrap_or_else(LabelId::new_v4);
            if !seen.insert(id.clone()) {
                return None;
            }
            Some(Label {
                id,
                name,
                rgb: sl.rgb,
            })
        })
        .collect()
}

fn sanitize_folders(raw_folders: Vec<StoredFolder>) -> Vec<Folder> {
    let now = super::now_epoch_ms();
    let mut seen = std::collections::HashSet::new();
    let mut folders: Vec<Folder> = raw_folders
        .into_iter()
        .filter_map(|sf| {
            let name = sf.name.trim().to_string();
            if name.is_empty() {
                return None;
            }
            let id = FolderId::parse(&sf.id).unwrap_or_else(FolderId::new_v4);
            if !seen.insert(id.clone()) {
                return None;
            }
            let created = if sf.created_at == 0 {
                now
            } else {
                sf.created_at
            };
            let color = sf.color.as_deref().and_then(FolderColor::from_wire);
            let lock = sf.lock.as_deref().map(PasscodeHash::from_wire);
            Some(Folder::from_sanitized(
                id,
                name,
                created,
                sf.position.min(usize::MAX - 1),
                color,
                lock,
            ))
        })
        .collect();
    folders.sort_by_key(|f| f.position());
    for (i, folder) in folders.iter_mut().enumerate() {
        folder.set_position(i);
    }
    folders
}

fn sanitize_notes(
    raw_notes: Vec<StoredNote>,
    folders: &[Folder],
    labels_def: &[Label],
) -> Vec<Note> {
    let now = super::now_epoch_ms();
    let mut notes: Vec<Note> = raw_notes
        .into_iter()
        .map(|sn| {
            let id = NoteId::parse(&sn.id).unwrap_or_else(NoteId::new_v4);
            let title = if sn.title.trim().is_empty() {
                "Untitled Note".to_string()
            } else {
                sn.title
            };
            let created = if sn.created_at == 0 {
                now
            } else {
                sn.created_at
            };
            let updated = sn.updated_at.max(created);
            let mut labels = Vec::new();
            for raw_label in sn.labels {
                if let Some(lid) = LabelId::parse(&raw_label) {
                    if labels_def.iter().any(|l| l.id == lid) && !labels.contains(&lid) {
                        labels.push(lid);
                    }
                }
            }
            let format = sn
                .format
                .as_deref()
                .and_then(NoteFormat::from_wire)
                .unwrap_or(NoteFormat::Markdown);
            let folder_id = sn
                .folder_id
                .as_deref()
                .and_then(FolderId::parse)
                .filter(|fid| folders.iter().any(|f| f.id() == fid));
            Note::from_sanitized(
                id,
                title,
                RichDoc::from_html(&sn.content),
                format,
                created,
                updated,
                sn.position.min(usize::MAX - 1),
                labels,
                folder_id,
            )
        })
        .collect();

    notes.sort_by_key(|n| n.position());
    for (i, note) in notes.iter_mut().enumerate() {
        note.set_position(i);
    }
    notes
}
