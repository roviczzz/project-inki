use super::{
    HeadingLevel, InlineMarks, LineKind, LinkRun, LinkTarget, MarkRun, MarkdownMeta, RichDoc,
};
use pulldown_cmark::{Event, HeadingLevel as MdHeading, Options, Parser, Tag, TagEnd};

/// Parses Markdown with optional YAML frontmatter into metadata and `RichDoc`.
pub(super) fn parse_markdown(raw_md: &str) -> (Option<MarkdownMeta>, RichDoc) {
    let normalized = super::normalize_newlines(raw_md);
    let (meta, body_src) = extract_frontmatter(&normalized);

    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TASKLISTS);
    let parser = Parser::new_ext(body_src, opts);

    let mut text = String::new();
    let mut lines: Vec<LineKind> = Vec::new();
    let mut marks: Vec<MarkRun> = Vec::new();
    let mut links: Vec<LinkRun> = Vec::new();
    let mut char_pos = 0usize;

    let mut active_marks = InlineMarks::NONE;
    let mut active_link: Option<(usize, LinkTarget)> = None;
    let mut block_kind = LineKind::Body;
    let mut list_stack: Vec<LineKind> = Vec::new();
    let mut line_started = false;

    let push_line = |text: &mut String,
                     lines: &mut Vec<LineKind>,
                     char_pos: &mut usize,
                     kind: LineKind,
                     line_started: &mut bool| {
        if *line_started {
            text.push('\n');
            *char_pos += 1;
        }
        lines.push(kind);
        *line_started = true;
    };

    for event in parser {
        match event {
            Event::Start(tag) => match tag {
                Tag::Heading { level, .. } => {
                    block_kind = match level {
                        MdHeading::H1 => LineKind::Heading(HeadingLevel::H1),
                        MdHeading::H2 => LineKind::Heading(HeadingLevel::H2),
                        _ => LineKind::Heading(HeadingLevel::H3),
                    };
                    push_line(
                        &mut text,
                        &mut lines,
                        &mut char_pos,
                        block_kind,
                        &mut line_started,
                    );
                }
                Tag::Paragraph => {
                    if block_kind == LineKind::Body && list_stack.is_empty() {
                        push_line(
                            &mut text,
                            &mut lines,
                            &mut char_pos,
                            LineKind::Body,
                            &mut line_started,
                        );
                    }
                }
                Tag::BlockQuote(_) => {
                    block_kind = LineKind::Blockquote;
                    push_line(
                        &mut text,
                        &mut lines,
                        &mut char_pos,
                        LineKind::Blockquote,
                        &mut line_started,
                    );
                }
                Tag::CodeBlock(_) => {
                    block_kind = LineKind::CodeBlock;
                    push_line(
                        &mut text,
                        &mut lines,
                        &mut char_pos,
                        LineKind::CodeBlock,
                        &mut line_started,
                    );
                }
                Tag::List(Some(_)) => list_stack.push(LineKind::NumberedList),
                Tag::List(None) => list_stack.push(LineKind::BulletList),
                Tag::Item => {
                    let lk = list_stack.last().copied().unwrap_or(LineKind::BulletList);
                    block_kind = lk;
                    push_line(&mut text, &mut lines, &mut char_pos, lk, &mut line_started);
                }
                Tag::Strong => active_marks = active_marks.with(InlineMarks::BOLD),
                Tag::Emphasis => active_marks = active_marks.with(InlineMarks::ITALIC),
                Tag::Strikethrough => active_marks = active_marks.with(InlineMarks::STRIKETHROUGH),
                Tag::Link { dest_url, .. } => {
                    active_link =
                        LinkTarget::from_wire(dest_url.as_ref(), false).map(|t| (char_pos, t));
                }
                Tag::Image { dest_url, .. } => {
                    active_link =
                        LinkTarget::from_wire(dest_url.as_ref(), true).map(|t| (char_pos, t));
                }
                _ => {}
            },
            Event::End(tag_end) => match tag_end {
                TagEnd::Heading(_) | TagEnd::BlockQuote(_) | TagEnd::CodeBlock | TagEnd::Item => {
                    block_kind = list_stack.last().copied().unwrap_or(LineKind::Body);
                }
                TagEnd::List(_) => {
                    list_stack.pop();
                    block_kind = list_stack.last().copied().unwrap_or(LineKind::Body);
                }
                TagEnd::Strong => active_marks = active_marks.without(InlineMarks::BOLD),
                TagEnd::Emphasis => active_marks = active_marks.without(InlineMarks::ITALIC),
                TagEnd::Strikethrough => {
                    active_marks = active_marks.without(InlineMarks::STRIKETHROUGH)
                }
                TagEnd::Link | TagEnd::Image => {
                    if let Some((start, target)) = active_link.take() {
                        if start < char_pos {
                            links.push(LinkRun {
                                range: start..char_pos,
                                target,
                            });
                        }
                    }
                }
                _ => {}
            },
            Event::TaskListMarker(checked) => {
                if let Some(last) = lines.last_mut() {
                    *last = LineKind::TaskList { checked };
                }
                block_kind = LineKind::TaskList { checked };
            }
            Event::Rule => {
                push_line(
                    &mut text,
                    &mut lines,
                    &mut char_pos,
                    LineKind::Divider,
                    &mut line_started,
                );
                block_kind = LineKind::Body;
            }
            Event::Text(s) => {
                let s_str = s.as_ref();
                let trimmed = if block_kind == LineKind::CodeBlock {
                    s_str.strip_suffix('\n').unwrap_or(s_str)
                } else {
                    s_str
                };
                for c in trimmed.chars() {
                    if !line_started {
                        lines.push(block_kind);
                        line_started = true;
                    }
                    if c == '\n' {
                        text.push('\n');
                        char_pos += 1;
                        lines.push(block_kind);
                        continue;
                    }
                    let start = char_pos;
                    text.push(c);
                    char_pos += 1;
                    if !active_marks.is_empty() {
                        marks.push(MarkRun {
                            range: start..char_pos,
                            marks: active_marks,
                        });
                    }
                }
            }
            Event::Code(s) => {
                if !line_started {
                    lines.push(block_kind);
                    line_started = true;
                }
                let start = char_pos;
                text.push_str(s.as_ref());
                char_pos += s.chars().count();
                if start < char_pos {
                    marks.push(MarkRun {
                        range: start..char_pos,
                        marks: active_marks.with(InlineMarks::CODE),
                    });
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if !line_started {
                    lines.push(block_kind);
                    line_started = true;
                }
                text.push('\n');
                char_pos += 1;
                lines.push(block_kind);
            }
            _ => {}
        }
    }

    if lines.is_empty() {
        lines.push(LineKind::Body);
    }
    (
        meta,
        RichDoc::from_parts_with_links(text, lines, marks, links),
    )
}

fn extract_frontmatter(src: &str) -> (Option<MarkdownMeta>, &str) {
    let Some(rest) = src.strip_prefix("---\n") else {
        return (None, src);
    };
    let Some(end_idx) = rest.find("\n---\n").or_else(|| rest.find("\n---")) else {
        return (None, src);
    };
    let yaml = &rest[..end_idx];
    let after = &rest[end_idx + 4..];
    let body = after.strip_prefix('\n').unwrap_or(after);

    let mut meta = MarkdownMeta {
        title: None,
        created_at_ms: None,
        updated_at_ms: None,
    };
    for line in yaml.lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim().trim_matches('"').trim_matches('\'');
        match key {
            "title" if !val.is_empty() => meta.title = Some(val.to_string()),
            "created" | "createdAt" | "created_at" => {
                if let Ok(ms) = val.parse::<u64>() {
                    meta.created_at_ms = Some(ms);
                }
            }
            "updated" | "updatedAt" | "updated_at" => {
                if let Ok(ms) = val.parse::<u64>() {
                    meta.updated_at_ms = Some(ms);
                }
            }
            _ => {}
        }
    }
    (Some(meta), body)
}

/// Emits standard Markdown for a `RichDoc` (without frontmatter).
pub(super) fn emit_markdown(doc: &RichDoc) -> String {
    let lines: Vec<_> = doc.iter_lines().collect();
    let mut out = String::new();
    let mut i = 0usize;

    while i < lines.len() {
        if i > 0 {
            out.push('\n');
        }
        let line = &lines[i];
        match line.kind {
            LineKind::Heading(HeadingLevel::H1) => {
                out.push_str("# ");
                emit_inline_markdown(doc, line.char_range.clone(), &mut out);
                i += 1;
            }
            LineKind::Heading(HeadingLevel::H2) => {
                out.push_str("## ");
                emit_inline_markdown(doc, line.char_range.clone(), &mut out);
                i += 1;
            }
            LineKind::Heading(HeadingLevel::H3) => {
                out.push_str("### ");
                emit_inline_markdown(doc, line.char_range.clone(), &mut out);
                i += 1;
            }
            LineKind::Blockquote => {
                out.push_str("> ");
                emit_inline_markdown(doc, line.char_range.clone(), &mut out);
                i += 1;
            }
            LineKind::BulletList => {
                out.push_str("- ");
                emit_inline_markdown(doc, line.char_range.clone(), &mut out);
                i += 1;
            }
            LineKind::NumberedList => {
                let ord = line.list_ordinal.unwrap_or(1);
                out.push_str(&format!("{ord}. "));
                emit_inline_markdown(doc, line.char_range.clone(), &mut out);
                i += 1;
            }
            LineKind::CodeBlock => {
                out.push_str("```\n");
                let mut first = true;
                while i < lines.len() && lines[i].kind == LineKind::CodeBlock {
                    if !first {
                        out.push('\n');
                    }
                    first = false;
                    out.push_str(lines[i].text);
                    i += 1;
                }
                out.push_str("\n```");
            }
            LineKind::TaskList { checked } => {
                out.push_str(if checked { "- [x] " } else { "- [ ] " });
                emit_inline_markdown(doc, line.char_range.clone(), &mut out);
                i += 1;
            }
            LineKind::Divider => {
                out.push_str("---");
                i += 1;
            }
            LineKind::Body => {
                emit_inline_markdown(doc, line.char_range.clone(), &mut out);
                i += 1;
            }
        }
    }
    out
}

fn emit_inline_markdown(doc: &RichDoc, range: std::ops::Range<usize>, out: &mut String) {
    let chars: Vec<char> = doc.as_str().chars().collect();
    let mut pos = range.start;
    while pos < range.end {
        let m = doc.marks_at_char(pos);
        let link = doc.link_at_char(pos).map(|l| l.target.clone());
        let mut run_end = pos + 1;
        while run_end < range.end
            && doc.marks_at_char(run_end) == m
            && doc.link_at_char(run_end).map(|l| &l.target) == link.as_ref()
        {
            run_end += 1;
        }
        if let Some(ref target) = link {
            if target.is_image() {
                out.push('!');
            }
            out.push('[');
        }
        if m.has(InlineMarks::CODE) {
            out.push('`');
        }
        if m.has(InlineMarks::BOLD) {
            out.push_str("**");
        }
        if m.has(InlineMarks::ITALIC) {
            out.push('*');
        }
        if m.has(InlineMarks::STRIKETHROUGH) {
            out.push_str("~~");
        }
        for &c in &chars[pos..run_end] {
            out.push(c);
        }
        if m.has(InlineMarks::STRIKETHROUGH) {
            out.push_str("~~");
        }
        if m.has(InlineMarks::ITALIC) {
            out.push('*');
        }
        if m.has(InlineMarks::BOLD) {
            out.push_str("**");
        }
        if m.has(InlineMarks::CODE) {
            out.push('`');
        }
        if let Some(ref target) = link {
            out.push_str("](");
            out.push_str(target.as_str());
            out.push(')');
        }
        pos = run_end;
    }
}

pub(super) fn emit_plain_text(doc: &RichDoc) -> String {
    doc.as_str().to_string()
}
