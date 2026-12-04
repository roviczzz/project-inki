use super::{LabelId, Note, NoteFormat, NoteId, StoreError};
use crate::document::RichDoc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::SystemTime;

const NOTES_FILENAME: &str = "notes.json";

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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredNotebook {
    #[serde(default)]
    notes: Vec<StoredNote>,
    #[serde(default)]
    selected_note_id: Option<String>,
}

#[derive(Debug)]
enum WriterMsg {
    Write {
        payload: StoredNotebook,
        ack: Option<Sender<Result<Option<SystemTime>, String>>>,
    },
    Shutdown,
}

pub(super) struct Store {
    notes_path: PathBuf,
    last_known_mtime: Option<SystemTime>,
    tx: Sender<WriterMsg>,
    err_rx: Receiver<Result<Option<SystemTime>, String>>,
    handle: Option<JoinHandle<()>>,
}

impl Store {
    pub(super) fn open(data_dir: &Path) -> Result<(Self, Vec<Note>, Option<NoteId>), StoreError> {
        fs::create_dir_all(data_dir)?;
        let notes_path = data_dir.join(NOTES_FILENAME);

        let (notes, selected, mtime) = if notes_path.exists() {
            let meta_mtime = fs::metadata(&notes_path).and_then(|m| m.modified()).ok();
            let raw = fs::read_to_string(&notes_path).unwrap_or_default();
            let (notes, sel) = parse_stored_notebook(&raw);
            (notes, sel, meta_mtime)
        } else {
            (Vec::new(), None, None)
        };

        let (tx, rx) = mpsc::channel::<WriterMsg>();
        let (err_tx, err_rx) = mpsc::channel::<Result<Option<SystemTime>, String>>();
        let worker_path = notes_path.clone();

        let handle = std::thread::Builder::new()
            .name("inki-store-writer".to_string())
            .spawn(move || {
                while let Ok(msg) = rx.recv() {
                    match msg {
                        WriterMsg::Write { payload, ack } => {
                            let res =
                                write_atomic(&worker_path, &payload).map_err(|e| e.to_string());
                            if let Some(reply) = ack {
                                let _ = reply.send(res);
                            } else {
                                let _ = err_tx.send(res);
                            }
                        }
                        WriterMsg::Shutdown => break,
                    }
                }
            })?;

        Ok((
            Self {
                notes_path,
                last_known_mtime: mtime,
                tx,
                err_rx,
                handle: Some(handle),
            },
            notes,
            selected,
        ))
    }

    pub(super) fn write_async(&self, notes: &[Note], selected: Option<&NoteId>) {
        let payload = to_stored_notebook(notes, selected);
        let _ = self.tx.send(WriterMsg::Write { payload, ack: None });
    }

    pub(super) fn write_sync(
        &mut self,
        notes: &[Note],
        selected: Option<&NoteId>,
    ) -> Result<(), StoreError> {
        let payload = to_stored_notebook(notes, selected);
        let (ack_tx, ack_rx) = mpsc::channel();
        self.tx
            .send(WriterMsg::Write {
                payload,
                ack: Some(ack_tx),
            })
            .map_err(|_| StoreError::Io(std::io::Error::other("writer thread stopped")))?;
        match ack_rx.recv() {
            Ok(Ok(mtime)) => {
                if mtime.is_some() {
                    self.last_known_mtime = mtime;
                }
                Ok(())
            }
            Ok(Err(msg)) => Err(StoreError::Io(std::io::Error::other(msg))),
            Err(_) => Err(StoreError::Io(std::io::Error::other(
                "writer thread dropped",
            ))),
        }
    }

    pub(super) fn poll_writer_status(&mut self) -> Option<StoreError> {
        let mut latest_err = None;
        while let Ok(res) = self.err_rx.try_recv() {
            match res {
                Ok(mtime) => {
                    if mtime.is_some() {
                        self.last_known_mtime = mtime;
                    }
                }
                Err(msg) => {
                    latest_err = Some(StoreError::Io(std::io::Error::other(msg)));
                }
            }
        }
        latest_err
    }

    pub(super) fn check_external_update(&mut self) -> Option<(Vec<Note>, Option<NoteId>)> {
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

fn to_stored_notebook(notes: &[Note], selected: Option<&NoteId>) -> StoredNotebook {
    StoredNotebook {
        notes: notes.iter().map(to_stored_note).collect(),
        selected_note_id: selected.map(|id| id.as_str().to_string()),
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
        labels: n
            .labels()
            .iter()
            .map(|l| l.meta().wire_key.to_string())
            .collect(),
        format: Some(n.format().wire_key().to_string()),
    }
}

pub(super) fn serialize_notes_json(notes: &[Note]) -> Result<String, String> {
    let stored: Vec<StoredNote> = notes.iter().map(to_stored_note).collect();
    serde_json::to_string_pretty(&stored).map_err(|e| e.to_string())
}

/// Parses `{ notes, selectedNoteId }`, `Vec<StoredNote>`, or a single `StoredNote`.
pub(super) fn parse_import_json(raw: &str) -> (Vec<Note>, Option<NoteId>) {
    if let Ok(nb) = serde_json::from_str::<StoredNotebook>(raw) {
        let notes = sanitize_notes(nb.notes);
        let sel = nb.selected_note_id.and_then(|s| NoteId::parse(&s));
        if !notes.is_empty() {
            return (notes, sel);
        }
    }
    if let Ok(list) = serde_json::from_str::<Vec<StoredNote>>(raw) {
        let notes = sanitize_notes(list);
        if !notes.is_empty() {
            return (notes, None);
        }
    }
    if let Ok(single) = serde_json::from_str::<StoredNote>(raw) {
        let notes = sanitize_notes(vec![single]);
        return (notes, None);
    }
    (Vec::new(), None)
}

fn parse_stored_notebook(raw: &str) -> (Vec<Note>, Option<NoteId>) {
    if raw.trim().is_empty() {
        return (Vec::new(), None);
    }
    parse_import_json(raw)
}

fn sanitize_notes(raw_notes: Vec<StoredNote>) -> Vec<Note> {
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
                if let Some(lid) = LabelId::from_wire(&raw_label) {
                    if !labels.contains(&lid) {
                        labels.push(lid);
                    }
                }
            }
            let format = sn
                .format
                .as_deref()
                .and_then(NoteFormat::from_wire)
                .unwrap_or(NoteFormat::Markdown);
            Note::from_sanitized(
                id,
                title,
                RichDoc::from_html(&sn.content),
                format,
                created,
                updated,
                sn.position.min(usize::MAX - 1),
                labels,
            )
        })
        .collect();

    notes.sort_by_key(|n| n.position());
    for (i, note) in notes.iter_mut().enumerate() {
        note.set_position(i);
    }
    notes
}
