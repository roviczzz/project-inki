use super::{Note, StoreError};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExportFormat {
    Markdown,
    Html,
    PlainText,
    Json,
    Csv,
}

#[derive(Debug, Clone, Copy)]
pub struct ExportSpec {
    pub format: ExportFormat,
    pub extension: &'static str,
    pub filter_name: &'static str,
}

impl ExportFormat {
    pub const ALL: [Self; 5] = [
        Self::Markdown,
        Self::Html,
        Self::PlainText,
        Self::Json,
        Self::Csv,
    ];

    pub const fn spec(self) -> ExportSpec {
        match self {
            Self::Markdown => ExportSpec {
                format: self,
                extension: "md",
                filter_name: "Markdown",
            },
            Self::Html => ExportSpec {
                format: self,
                extension: "html",
                filter_name: "HTML",
            },
            Self::PlainText => ExportSpec {
                format: self,
                extension: "txt",
                filter_name: "Plain Text",
            },
            Self::Json => ExportSpec {
                format: self,
                extension: "json",
                filter_name: "JSON",
            },
            Self::Csv => ExportSpec {
                format: self,
                extension: "csv",
                filter_name: "CSV",
            },
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        let lower = ext.trim_start_matches('.').to_ascii_lowercase();
        Self::ALL
            .iter()
            .copied()
            .find(|f| f.spec().extension == lower)
    }
}

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("note not found")]
    NoteNotFound,
    #[error("failed to flush pending changes: {0}")]
    PersistFailed(#[from] StoreError),
    #[error("serialization failed: {0}")]
    SerializeFailed(String),
}

#[derive(Debug, Error)]
pub enum ImportError {
    #[error("input file is not valid UTF-8")]
    InvalidUtf8,
    #[error("backup contains no valid notes")]
    EmptyBackup,
    #[error("failed to persist imported notes: {0}")]
    PersistFailed(#[from] StoreError),
}

pub(super) fn format_single_note(note: &Note, format: ExportFormat) -> Result<String, ExportError> {
    match format {
        ExportFormat::Markdown => {
            let title_escaped = note.title().replace('"', "\\\"");
            let labels_str: Vec<&str> = note.labels().iter().map(|l| l.meta().wire_key).collect();
            let mut out = format!(
                "---\ntitle: \"{title_escaped}\"\ncreatedAt: {}\nupdatedAt: {}\n",
                note.created_at_ms(),
                note.updated_at_ms(),
            );
            if !labels_str.is_empty() {
                out.push_str(&format!("labels: [{}]\n", labels_str.join(", ")));
            }
            out.push_str("---\n\n");
            out.push_str(&note.body().to_markdown());
            Ok(out)
        }
        ExportFormat::Html => {
            let mut escaped_title = String::new();
            escape_html_text(note.title(), &mut escaped_title);
            let body_html = note.body().to_html();
            Ok(format!(
                "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>{escaped_title}</title>\n</head>\n<body>\n<h1>{escaped_title}</h1>\n{body_html}\n</body>\n</html>"
            ))
        }
        ExportFormat::PlainText => Ok(format!(
            "{}\n\n{}",
            note.title(),
            note.body().to_plain_text()
        )),
        ExportFormat::Json => super::wire::serialize_notes_json(std::slice::from_ref(note))
            .map_err(ExportError::SerializeFailed),
        ExportFormat::Csv => Ok(format_csv(std::slice::from_ref(note))),
    }
}

pub(super) fn format_all_notes(
    notes: &[Note],
    format: ExportFormat,
) -> Result<String, ExportError> {
    match format {
        ExportFormat::Json => {
            super::wire::serialize_notes_json(notes).map_err(ExportError::SerializeFailed)
        }
        ExportFormat::Csv => Ok(format_csv(notes)),
        ExportFormat::Markdown | ExportFormat::Html | ExportFormat::PlainText => {
            let mut parts = Vec::with_capacity(notes.len());
            for n in notes {
                parts.push(format_single_note(n, format)?);
            }
            let sep = match format {
                ExportFormat::Markdown => "\n\n---\n\n",
                _ => "\n\n",
            };
            Ok(parts.join(sep))
        }
    }
}

fn format_csv(notes: &[Note]) -> String {
    let mut out = String::from("id,title,content,createdAt,updatedAt,position,labels\n");
    for n in notes {
        let labels_joined: Vec<&str> = n.labels().iter().map(|l| l.meta().wire_key).collect();
        let row = [
            csv_cell(n.id().as_str()),
            csv_cell(n.title()),
            csv_cell(&n.body().to_html()),
            n.created_at_ms().to_string(),
            n.updated_at_ms().to_string(),
            n.position().to_string(),
            csv_cell(&labels_joined.join(";")),
        ];
        out.push_str(&row.join(","));
        out.push('\n');
    }
    out
}

fn csv_cell(raw: &str) -> String {
    if raw.contains(',') || raw.contains('"') || raw.contains('\n') || raw.contains('\r') {
        let escaped = raw.replace('"', "\"\"");
        format!("\"{escaped}\"")
    } else {
        raw.to_string()
    }
}

fn escape_html_text(raw: &str, out: &mut String) {
    for c in raw.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
}
