use super::{HeadingLevel, InlineMarks, LineKind, LinkRun, LinkTarget, MarkRun, RichDoc};

/// Parses legacy Inki `contenteditable` HTML into a structured `RichDoc`.
pub(super) fn parse_html(raw: &str) -> RichDoc {
    if raw.trim().is_empty() {
        return RichDoc::empty();
    }
    if !raw.contains('<') && !raw.contains('&') {
        return RichDoc::from_plain_text(raw);
    }

    let mut text = String::new();
    let mut lines: Vec<LineKind> = Vec::new();
    let mut marks: Vec<MarkRun> = Vec::new();
    let mut links: Vec<LinkRun> = Vec::new();
    let mut char_pos = 0usize;

    let mut current_line_kind = LineKind::Body;
    let mut line_started = false;
    let mut empty_para_start = false;
    let mut between_blocks = true;
    let mut active_marks = InlineMarks::NONE;
    let mut active_link: Option<(usize, LinkTarget)> = None;
    let mut in_pre = false;
    let mut list_stack: Vec<LineKind> = Vec::new();
    let mut chars = raw.char_indices().peekable();

    let flush_new_line = |text: &mut String,
                          lines: &mut Vec<LineKind>,
                          char_pos: &mut usize,
                          line_kind: LineKind,
                          line_started: &mut bool| {
        if *line_started {
            text.push('\n');
            *char_pos += 1;
        }
        lines.push(line_kind);
        *line_started = true;
    };

    while let Some((_, ch)) = chars.next() {
        if ch == '<' {
            let mut tag_buf = String::new();
            for (_, tc) in chars.by_ref() {
                if tc == '>' {
                    break;
                }
                tag_buf.push(tc);
            }
            let tag_trim = tag_buf.trim();
            if tag_trim.is_empty() {
                continue;
            }
            let is_closing = tag_trim.starts_with('/');
            let tag_body = tag_trim.trim_start_matches('/').trim_end_matches('/');
            let tag_name = tag_body
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();

            match tag_name.as_str() {
                "br" => {
                    let is_placeholder = empty_para_start
                        && chars
                            .peek()
                            .is_some_and(|&(idx, _)| is_closing_para_next(&raw[idx..]));
                    empty_para_start = false;
                    between_blocks = false;
                    if is_placeholder {
                        continue;
                    }
                    if !line_started {
                        lines.push(current_line_kind);
                        line_started = true;
                    }
                    text.push('\n');
                    char_pos += 1;
                    lines.push(current_line_kind);
                }
                "b" | "strong" => {
                    active_marks = if is_closing {
                        active_marks.without(InlineMarks::BOLD)
                    } else {
                        active_marks.with(InlineMarks::BOLD)
                    };
                }
                "i" | "em" => {
                    active_marks = if is_closing {
                        active_marks.without(InlineMarks::ITALIC)
                    } else {
                        active_marks.with(InlineMarks::ITALIC)
                    };
                }
                "s" | "strike" | "del" => {
                    active_marks = if is_closing {
                        active_marks.without(InlineMarks::STRIKETHROUGH)
                    } else {
                        active_marks.with(InlineMarks::STRIKETHROUGH)
                    };
                }
                "code" => {
                    if !in_pre {
                        active_marks = if is_closing {
                            active_marks.without(InlineMarks::CODE)
                        } else {
                            active_marks.with(InlineMarks::CODE)
                        };
                    }
                }
                "pre" => {
                    empty_para_start = false;
                    if is_closing {
                        in_pre = false;
                        current_line_kind = LineKind::Body;
                        between_blocks = true;
                    } else {
                        in_pre = true;
                        between_blocks = false;
                        current_line_kind = LineKind::CodeBlock;
                        flush_new_line(
                            &mut text,
                            &mut lines,
                            &mut char_pos,
                            current_line_kind,
                            &mut line_started,
                        );
                    }
                }
                "h1" => {
                    empty_para_start = false;
                    if is_closing {
                        current_line_kind = LineKind::Body;
                        between_blocks = true;
                    } else {
                        between_blocks = false;
                        current_line_kind = LineKind::Heading(HeadingLevel::H1);
                        flush_new_line(
                            &mut text,
                            &mut lines,
                            &mut char_pos,
                            current_line_kind,
                            &mut line_started,
                        );
                    }
                }
                "h2" => {
                    empty_para_start = false;
                    if is_closing {
                        current_line_kind = LineKind::Body;
                        between_blocks = true;
                    } else {
                        between_blocks = false;
                        current_line_kind = LineKind::Heading(HeadingLevel::H2);
                        flush_new_line(
                            &mut text,
                            &mut lines,
                            &mut char_pos,
                            current_line_kind,
                            &mut line_started,
                        );
                    }
                }
                "h3" => {
                    empty_para_start = false;
                    if is_closing {
                        current_line_kind = LineKind::Body;
                        between_blocks = true;
                    } else {
                        between_blocks = false;
                        current_line_kind = LineKind::Heading(HeadingLevel::H3);
                        flush_new_line(
                            &mut text,
                            &mut lines,
                            &mut char_pos,
                            current_line_kind,
                            &mut line_started,
                        );
                    }
                }
                "blockquote" => {
                    empty_para_start = false;
                    if is_closing {
                        current_line_kind = LineKind::Body;
                        between_blocks = true;
                    } else {
                        between_blocks = false;
                        current_line_kind = LineKind::Blockquote;
                        flush_new_line(
                            &mut text,
                            &mut lines,
                            &mut char_pos,
                            current_line_kind,
                            &mut line_started,
                        );
                    }
                }
                "ul" => {
                    empty_para_start = false;
                    between_blocks = true;
                    if is_closing {
                        list_stack.pop();
                        current_line_kind = list_stack.last().copied().unwrap_or(LineKind::Body);
                    } else {
                        let kind = if tag_body.contains("task-list") {
                            LineKind::TaskList { checked: false }
                        } else {
                            LineKind::BulletList
                        };
                        list_stack.push(kind);
                        current_line_kind = kind;
                    }
                }
                "ol" => {
                    empty_para_start = false;
                    between_blocks = true;
                    if is_closing {
                        list_stack.pop();
                        current_line_kind = list_stack.last().copied().unwrap_or(LineKind::Body);
                    } else {
                        list_stack.push(LineKind::NumberedList);
                        current_line_kind = LineKind::NumberedList;
                    }
                }
                "li" => {
                    empty_para_start = false;
                    if is_closing {
                        between_blocks = true;
                    } else {
                        between_blocks = false;
                        let mut lk = list_stack.last().copied().unwrap_or(LineKind::BulletList);
                        if let Some(val) = extract_attr(tag_body, "data-checked") {
                            lk = LineKind::TaskList {
                                checked: val.eq_ignore_ascii_case("true"),
                            };
                        }
                        current_line_kind = lk;
                        flush_new_line(&mut text, &mut lines, &mut char_pos, lk, &mut line_started);
                    }
                }
                "hr" => {
                    empty_para_start = false;
                    between_blocks = true;
                    flush_new_line(
                        &mut text,
                        &mut lines,
                        &mut char_pos,
                        LineKind::Divider,
                        &mut line_started,
                    );
                    current_line_kind = LineKind::Body;
                }
                "a" => {
                    if is_closing {
                        if let Some((start, target)) = active_link.take() {
                            if start < char_pos {
                                links.push(LinkRun {
                                    range: start..char_pos,
                                    target,
                                });
                            }
                        }
                    } else if let Some(href) = extract_attr(tag_body, "href") {
                        let is_img = extract_attr(tag_body, "data-image")
                            .is_some_and(|v| v.eq_ignore_ascii_case("true"));
                        active_link = LinkTarget::from_wire(&href, is_img).map(|t| (char_pos, t));
                    }
                }
                "img" => {
                    if !is_closing {
                        if let Some(src) = extract_attr(tag_body, "src") {
                            if let Some(target) = LinkTarget::from_wire(&src, true) {
                                empty_para_start = false;
                                between_blocks = false;
                                if !line_started {
                                    lines.push(current_line_kind);
                                    line_started = true;
                                }
                                let alt = extract_attr(tag_body, "alt")
                                    .filter(|a| !a.trim().is_empty())
                                    .unwrap_or_else(|| src.clone());
                                let start = char_pos;
                                text.push_str(&alt);
                                char_pos += alt.chars().count();
                                links.push(LinkRun {
                                    range: start..char_pos,
                                    target,
                                });
                            }
                        }
                    }
                }
                "p" | "div" => {
                    if is_closing {
                        empty_para_start = false;
                        between_blocks = true;
                    } else {
                        empty_para_start = true;
                        between_blocks = false;
                        if line_started {
                            flush_new_line(
                                &mut text,
                                &mut lines,
                                &mut char_pos,
                                current_line_kind,
                                &mut line_started,
                            );
                        } else {
                            lines.push(current_line_kind);
                            line_started = true;
                        }
                    }
                }
                _ => {}
            }
            continue;
        }

        let decoded = if ch == '&' {
            decode_entity(&mut chars)
        } else {
            ch.to_string()
        };

        for out_ch in decoded.chars() {
            if out_ch == '\r' {
                continue;
            }
            if ch != '&' && between_blocks && !in_pre && out_ch.is_whitespace() {
                continue;
            }
            empty_para_start = false;
            between_blocks = false;
            if !line_started {
                lines.push(current_line_kind);
                line_started = true;
            }
            if out_ch == '\n' {
                text.push('\n');
                char_pos += 1;
                lines.push(current_line_kind);
                continue;
            }
            let start = char_pos;
            text.push(out_ch);
            char_pos += 1;
            if !active_marks.is_empty() {
                if let Some(last) = marks.last_mut() {
                    if last.range.end == start && last.marks == active_marks {
                        last.range.end = char_pos;
                        continue;
                    }
                }
                marks.push(MarkRun {
                    range: start..char_pos,
                    marks: active_marks,
                });
            }
        }
    }

    if lines.is_empty() {
        lines.push(LineKind::Body);
    }
    RichDoc::from_parts_with_links(text, lines, marks, links)
}

fn is_closing_para_next(rest: &str) -> bool {
    let trimmed = rest.trim_start();
    let Some(after) = trimmed.strip_prefix("</") else {
        return false;
    };
    let tag = after
        .split(|c: char| c.is_whitespace() || c == '>')
        .next()
        .unwrap_or("");
    tag.eq_ignore_ascii_case("p") || tag.eq_ignore_ascii_case("div")
}

fn extract_attr(tag_body: &str, attr_name: &str) -> Option<String> {
    let lower = tag_body.to_ascii_lowercase();
    let needle = format!("{attr_name}=");
    let idx = lower.find(&needle)?;
    let rest = tag_body[idx + needle.len()..].trim_start();
    let quote = rest.chars().next()?;
    if quote == '"' || quote == '\'' {
        let inner = &rest[quote.len_utf8()..];
        let end = inner.find(quote)?;
        Some(inner[..end].to_string())
    } else {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        Some(rest[..end].to_string())
    }
}

fn decode_entity<I: Iterator<Item = (usize, char)>>(chars: &mut std::iter::Peekable<I>) -> String {
    let mut ent = String::new();
    let mut found_semi = false;
    while let Some(&(_, c)) = chars.peek() {
        if c == ';' {
            chars.next();
            found_semi = true;
            break;
        }
        if ent.len() >= 10 || c.is_whitespace() || c == '<' || c == '&' {
            break;
        }
        ent.push(c);
        chars.next();
    }
    if !found_semi {
        return format!("&{ent}");
    }
    match ent.as_str() {
        "amp" => "&".to_string(),
        "lt" => "<".to_string(),
        "gt" => ">".to_string(),
        "quot" => "\"".to_string(),
        "apos" | "#39" => "'".to_string(),
        "nbsp" => " ".to_string(),
        _ => {
            if let Some(num) = ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X")) {
                if let Ok(code) = u32::from_str_radix(num, 16) {
                    if let Some(c) = char::from_u32(code) {
                        return c.to_string();
                    }
                }
            } else if let Some(num) = ent.strip_prefix('#') {
                if let Ok(code) = num.parse::<u32>() {
                    if let Some(c) = char::from_u32(code) {
                        return c.to_string();
                    }
                }
            }
            format!("&{ent};")
        }
    }
}

/// Emits canonical semantic HTML for `notes.json` and HTML/CSV export.
pub(super) fn emit_html(doc: &RichDoc) -> String {
    if doc.is_empty() && doc.lines().iter().all(|k| *k == LineKind::Body) {
        return String::new();
    }
    let lines: Vec<_> = doc.iter_lines().collect();
    let mut out = String::new();
    let mut i = 0usize;

    while i < lines.len() {
        let kind = lines[i].kind;
        match kind {
            LineKind::BulletList | LineKind::NumberedList => {
                let tag = if kind == LineKind::BulletList {
                    "ul"
                } else {
                    "ol"
                };
                out.push('<');
                out.push_str(tag);
                out.push('>');
                while i < lines.len() && lines[i].kind == kind {
                    out.push_str("<li>");
                    emit_inline_html(doc, lines[i].char_range.clone(), &mut out);
                    out.push_str("</li>");
                    i += 1;
                }
                out.push_str("</");
                out.push_str(tag);
                out.push('>');
            }
            LineKind::CodeBlock => {
                out.push_str("<pre><code>");
                let mut first = true;
                while i < lines.len() && lines[i].kind == LineKind::CodeBlock {
                    if !first {
                        out.push('\n');
                    }
                    first = false;
                    push_escaped_html(lines[i].text, &mut out);
                    i += 1;
                }
                out.push_str("</code></pre>");
            }
            LineKind::Blockquote => {
                out.push_str("<blockquote>");
                let mut first = true;
                while i < lines.len() && lines[i].kind == LineKind::Blockquote {
                    if !first {
                        out.push_str("<br>");
                    }
                    first = false;
                    emit_inline_html(doc, lines[i].char_range.clone(), &mut out);
                    i += 1;
                }
                out.push_str("</blockquote>");
            }
            LineKind::Heading(level) => {
                let tag = match level {
                    HeadingLevel::H1 => "h1",
                    HeadingLevel::H2 => "h2",
                    HeadingLevel::H3 => "h3",
                };
                out.push('<');
                out.push_str(tag);
                out.push('>');
                emit_inline_html(doc, lines[i].char_range.clone(), &mut out);
                out.push_str("</");
                out.push_str(tag);
                out.push('>');
                i += 1;
            }
            LineKind::TaskList { .. } => {
                out.push_str("<ul class=\"task-list\">");
                while i < lines.len() {
                    let LineKind::TaskList { checked } = lines[i].kind else {
                        break;
                    };
                    out.push_str(if checked {
                        "<li data-checked=\"true\">"
                    } else {
                        "<li data-checked=\"false\">"
                    });
                    emit_inline_html(doc, lines[i].char_range.clone(), &mut out);
                    out.push_str("</li>");
                    i += 1;
                }
                out.push_str("</ul>");
            }
            LineKind::Divider => {
                out.push_str("<hr>");
                i += 1;
            }
            LineKind::Body => {
                out.push_str("<p>");
                if lines[i].text.is_empty() {
                    out.push_str("<br>");
                } else {
                    emit_inline_html(doc, lines[i].char_range.clone(), &mut out);
                }
                out.push_str("</p>");
                i += 1;
            }
        }
    }
    out
}

fn emit_inline_html(doc: &RichDoc, range: std::ops::Range<usize>, out: &mut String) {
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
            out.push_str("<a href=\"");
            push_escaped_html(target.as_str(), out);
            out.push('"');
            if target.is_image() {
                out.push_str(" data-image=\"true\"");
            }
            out.push('>');
        }
        if m.has(InlineMarks::CODE) {
            out.push_str("<code>");
        }
        if m.has(InlineMarks::BOLD) {
            out.push_str("<strong>");
        }
        if m.has(InlineMarks::ITALIC) {
            out.push_str("<em>");
        }
        if m.has(InlineMarks::STRIKETHROUGH) {
            out.push_str("<s>");
        }
        for &c in &chars[pos..run_end] {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                _ => out.push(c),
            }
        }
        if m.has(InlineMarks::STRIKETHROUGH) {
            out.push_str("</s>");
        }
        if m.has(InlineMarks::ITALIC) {
            out.push_str("</em>");
        }
        if m.has(InlineMarks::BOLD) {
            out.push_str("</strong>");
        }
        if m.has(InlineMarks::CODE) {
            out.push_str("</code>");
        }
        if link.is_some() {
            out.push_str("</a>");
        }
        pos = run_end;
    }
}

pub(crate) fn push_escaped_html(raw: &str, out: &mut String) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_lines_round_trip() {
        for sample in ["a\n\nb", "a\n\n\nb", "\n", "a\n"] {
            let orig = RichDoc::from_plain_text(sample);
            let mut doc = RichDoc::from_html(&orig.to_html());
            assert_eq!(doc.as_str(), sample, "first round-trip for {sample:?}");
            assert_eq!(doc.lines(), orig.lines(), "lines mismatch for {sample:?}");

            for cycle in 1..=5 {
                doc = RichDoc::from_html(&doc.to_html());
                assert_eq!(
                    doc.as_str(),
                    sample,
                    "round-trip {cycle} drifted for {sample:?}"
                );
                assert_eq!(
                    doc.lines(),
                    orig.lines(),
                    "round-trip {cycle} lines drifted for {sample:?}"
                );
            }
        }
    }

    #[test]
    fn explicit_br_and_pre_preserved() {
        let leading_br = RichDoc::from_html("<p><br>hello</p>");
        assert_eq!(leading_br.as_str(), "\nhello");
        assert_eq!(leading_br.lines(), &[LineKind::Body, LineKind::Body]);

        let trailing_br = RichDoc::from_html("<p>hello<br></p>");
        assert_eq!(trailing_br.as_str(), "hello\n");
        assert_eq!(trailing_br.lines(), &[LineKind::Body, LineKind::Body]);

        let quote_br = RichDoc::from_html("<blockquote><br>q</blockquote>");
        assert_eq!(quote_br.as_str(), "\nq");
        assert_eq!(
            quote_br.lines(),
            &[LineKind::Blockquote, LineKind::Blockquote]
        );

        let pre_nl = RichDoc::from_html("<pre><code>\n</code></pre>");
        assert_eq!(pre_nl.as_str(), "\n");
        assert_eq!(pre_nl.lines(), &[LineKind::CodeBlock, LineKind::CodeBlock]);
    }

    #[test]
    fn inter_tag_whitespace_ignored() {
        let paras = RichDoc::from_html("<p>a</p>\n<p>b</p>");
        assert_eq!(paras.as_str(), "a\nb");
        assert_eq!(paras.lines(), &[LineKind::Body, LineKind::Body]);

        let list = RichDoc::from_html("<ul>\n  <li>one</li>\n  <li>two</li>\n</ul>");
        assert_eq!(list.as_str(), "one\ntwo");
        assert_eq!(list.lines(), &[LineKind::BulletList, LineKind::BulletList]);
    }
}
