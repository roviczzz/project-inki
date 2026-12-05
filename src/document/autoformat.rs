use std::ops::Range;

use super::{HeadingLevel, InlineMarks, LineKind, LinkRun, LinkTarget, MarkRun, RichDoc};

/// Attempts a single live Markdown transformation triggered at `insert_start + raw_delta`.
///
/// Returns `Some(new_cursor)` if `doc` was rewritten (having already pushed an undo snapshot
/// capturing the pre-rewrite raw symbols), or `None` if no trigger matched.
pub(super) fn try_autoformat_at(
    doc: &mut RichDoc,
    insert_start: usize,
    inserted_norm: &str,
    raw_delta: usize,
) -> Option<usize> {
    if raw_delta == 0 || inserted_norm.matches('\n').count() > 1 {
        return None;
    }

    let cursor = (insert_start + raw_delta).min(doc.char_count);
    let last_char = inserted_norm.chars().last()?;

    if last_char == '\n' {
        return try_enter_trigger(doc, cursor);
    }

    if last_char == ' ' {
        if let Some(next_cur) = try_space_prefix_trigger(doc, cursor) {
            return Some(next_cur);
        }
    }

    if matches!(last_char, '*' | '_' | '~' | '`' | ')') {
        return try_inline_trigger(doc, cursor, last_char);
    }

    None
}

fn try_enter_trigger(doc: &mut RichDoc, cursor: usize) -> Option<usize> {
    if cursor == 0 {
        return None;
    }
    let cur_line = doc.line_index_at_char(cursor);
    if cur_line == 0 {
        return None;
    }
    let prev_line = cur_line - 1;
    if doc.lines.get(prev_line) != Some(&LineKind::Body) {
        return None;
    }

    let prev_start = doc.line_char_start(prev_line);
    let prev_end = doc.line_char_end(prev_line);
    if cursor != prev_end + 1 || line_has_code_or_link(doc, prev_start..prev_end) {
        return None;
    }

    let prev_text = slice_chars(doc, prev_start..prev_end);
    match prev_text {
        "---" | "***" | "___" => {
            doc.push_undo(cursor);
            doc.clear_typing_coalesce();
            doc.delete_range_without_undo(prev_start, prev_end);
            doc.lines[prev_line] = LineKind::Divider;
            doc.revision += 1;
            Some(prev_start + 1)
        }
        "```" => {
            doc.push_undo(cursor);
            doc.clear_typing_coalesce();
            doc.delete_range_without_undo(prev_start, cursor);
            doc.lines[prev_line] = LineKind::CodeBlock;
            doc.revision += 1;
            Some(prev_start)
        }
        _ => None,
    }
}

fn try_space_prefix_trigger(doc: &mut RichDoc, cursor: usize) -> Option<usize> {
    let line_idx = doc.line_index_at_char(cursor);
    let line_kind = *doc.lines.get(line_idx)?;
    if line_kind == LineKind::CodeBlock {
        return None;
    }

    let line_start = doc.line_char_start(line_idx);
    if cursor <= line_start || line_has_code_or_link(doc, line_start..cursor) {
        return None;
    }

    let prefix = slice_chars(doc, line_start..cursor);
    let target_kind = match line_kind {
        LineKind::Body => match prefix {
            "# " => Some(LineKind::Heading(HeadingLevel::H1)),
            "## " => Some(LineKind::Heading(HeadingLevel::H2)),
            "### " => Some(LineKind::Heading(HeadingLevel::H3)),
            "> " => Some(LineKind::Blockquote),
            "- " | "* " => Some(LineKind::BulletList),
            "- [ ] " | "* [ ] " => Some(LineKind::TaskList { checked: false }),
            "- [x] " | "- [X] " | "* [x] " | "* [X] " => Some(LineKind::TaskList { checked: true }),
            "``` " => Some(LineKind::CodeBlock),
            "--- " => Some(LineKind::Divider),
            _ => parse_numbered_prefix(prefix).then_some(LineKind::NumberedList),
        },
        LineKind::BulletList => match prefix {
            "[ ] " => Some(LineKind::TaskList { checked: false }),
            "[x] " | "[X] " => Some(LineKind::TaskList { checked: true }),
            _ => None,
        },
        _ => None,
    }?;

    doc.push_undo(cursor);
    doc.clear_typing_coalesce();
    doc.delete_range_without_undo(line_start, cursor);
    doc.lines[line_idx] = target_kind;
    doc.revision += 1;
    Some(line_start)
}

fn parse_numbered_prefix(prefix: &str) -> bool {
    let Some(digits) = prefix.strip_suffix(". ") else {
        return false;
    };
    !digits.is_empty() && digits.len() <= 3 && digits.chars().all(|c| c.is_ascii_digit())
}

fn try_inline_trigger(doc: &mut RichDoc, cursor: usize, trigger: char) -> Option<usize> {
    let line_idx = doc.line_index_at_char(cursor);
    if doc.lines.get(line_idx) == Some(&LineKind::CodeBlock) {
        return None;
    }
    let line_start = doc.line_char_start(line_idx);
    if cursor <= line_start + 1 {
        return None;
    }
    let line_slice = slice_chars(doc, line_start..cursor).to_string();

    if trigger == ')' {
        return try_inline_link(doc, line_start, &line_slice, cursor);
    }

    let (delim, mark, require_word_boundary) = match trigger {
        '*' => {
            if line_slice.ends_with("**") {
                ("**", InlineMarks::BOLD, false)
            } else {
                ("*", InlineMarks::ITALIC, false)
            }
        }
        '_' => {
            if line_slice.ends_with("__") {
                ("__", InlineMarks::BOLD, false)
            } else {
                ("_", InlineMarks::ITALIC, true)
            }
        }
        '~' => {
            if line_slice.ends_with("~~") {
                ("~~", InlineMarks::STRIKETHROUGH, false)
            } else {
                return None;
            }
        }
        '`' => ("`", InlineMarks::CODE, false),
        _ => return None,
    };

    let d_chars = delim.chars().count();
    let line_chars: Vec<char> = line_slice.chars().collect();
    if line_chars.len() < d_chars * 2 + 1 {
        return None;
    }
    let close_start_rel = line_chars.len() - d_chars;

    // For single `*` or `_`, avoid triggering inside `**` / `__` or immediately after another delimiter.
    if d_chars == 1 && close_start_rel > 0 && line_chars[close_start_rel - 1] == trigger {
        return None;
    }

    // Scan backwards for the matching opening delimiter on the same line.
    let delim_ch = delim.chars().next()?;
    let mut open_rel: Option<usize> = None;
    let mut idx = close_start_rel;
    while idx > 0 {
        idx -= 1;
        let matches_delim = (0..d_chars).all(|k| line_chars.get(idx + k) == Some(&delim_ch));
        if !matches_delim {
            continue;
        }
        if d_chars == 1 {
            let prev_same = idx > 0 && line_chars[idx - 1] == delim_ch;
            let next_same = line_chars.get(idx + 1) == Some(&delim_ch);
            if prev_same || next_same {
                continue;
            }
            if require_word_boundary && idx > 0 && line_chars[idx - 1].is_alphanumeric() {
                continue;
            }
        } else {
            // Avoid splitting `***` into `**` + `*`.
            let prev_same = idx > 0 && line_chars[idx - 1] == delim_ch;
            if prev_same {
                continue;
            }
        }
        open_rel = Some(idx);
        break;
    }

    let open_rel = open_rel?;
    let inner_start_rel = open_rel + d_chars;
    if inner_start_rel >= close_start_rel {
        return None;
    }
    let inner: String = line_chars[inner_start_rel..close_start_rel]
        .iter()
        .collect();
    if inner.trim().is_empty() || (d_chars == 1 && inner.contains(delim_ch)) {
        return None;
    }
    // Skip fenced code prefix ```
    if trigger == '`' && inner.contains('`') {
        return None;
    }

    let open_abs = line_start + open_rel;
    let close_abs = line_start + close_start_rel;
    if line_has_code_or_link(doc, open_abs..cursor) {
        return None;
    }

    doc.push_undo(cursor);
    doc.clear_typing_coalesce();
    doc.delete_range_without_undo(close_abs, close_abs + d_chars);
    doc.delete_range_without_undo(open_abs, open_abs + d_chars);

    let new_end = close_abs - d_chars;
    doc.marks.push(MarkRun {
        range: open_abs..new_end,
        marks: mark,
    });
    doc.normalize_marks();
    doc.suppress_inherit_at = Some(new_end);
    doc.revision += 1;
    Some(new_end)
}

fn try_inline_link(
    doc: &mut RichDoc,
    line_start: usize,
    line_slice: &str,
    cursor: usize,
) -> Option<usize> {
    // Match `[label](url)` ending at `cursor`.
    let body = line_slice.strip_suffix(')')?;
    let (before_url, url_raw) = body.rsplit_once("](")?;
    let url = url_raw.trim();
    if url.is_empty() || url.contains(char::is_whitespace) {
        return None;
    }
    let looks_like_link = url.starts_with("http://")
        || url.starts_with("https://")
        || url.starts_with("mailto:")
        || url.starts_with('/')
        || url.starts_with('\\')
        || url.starts_with('.')
        || url.contains('.');
    if !looks_like_link {
        return None;
    }
    let target = LinkTarget::parse_user_input(url, false)?;
    let (prefix_before_bracket, label) = before_url.rsplit_once('[')?;
    if label.is_empty() || label.contains(']') {
        return None;
    }

    let open_bracket_abs = line_start + prefix_before_bracket.chars().count();
    let label_chars = label.chars().count();
    if line_has_code_or_link(doc, open_bracket_abs..cursor) {
        return None;
    }

    let close_bracket_abs = open_bracket_abs + 1 + label_chars;
    doc.push_undo(cursor);
    doc.clear_typing_coalesce();
    doc.delete_range_without_undo(close_bracket_abs, cursor);
    doc.delete_range_without_undo(open_bracket_abs, open_bracket_abs + 1);

    let new_end = open_bracket_abs + label_chars;
    doc.links.push(LinkRun {
        range: open_bracket_abs..new_end,
        target,
    });
    doc.normalize_links();
    doc.suppress_inherit_at = Some(new_end);
    doc.revision += 1;
    Some(new_end)
}

fn line_has_code_or_link(doc: &RichDoc, range: Range<usize>) -> bool {
    doc.marks.iter().any(|m| {
        m.marks.has(InlineMarks::CODE) && m.range.start < range.end && m.range.end > range.start
    }) || doc
        .links
        .iter()
        .any(|l| l.range.start < range.end && l.range.end > range.start)
}

fn slice_chars(doc: &RichDoc, range: Range<usize>) -> &str {
    let start_b = doc.char_to_byte(range.start);
    let end_b = doc.char_to_byte(range.end);
    &doc.text[start_b..end_b]
}
