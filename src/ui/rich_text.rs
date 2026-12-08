use crate::document::{HeadingLevel, InlineMarks, LineKind, LinkRun, LinkTarget, MarkRun, RichDoc};
use crate::notebook::{NoteId, Notebook};
use crate::theme::{clickable_cursor, DisplayFont, Palette, ThemeMode, ZoomLevel};
use egui::{
    text::{CCursor, CCursorRange, LayoutJob, LayoutSection},
    Align2, Color32, CornerRadius, FontId, Galley, Key, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, TextBuffer, TextEdit, TextFormat, Vec2,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_CACHED_LAYOUTS: usize = 16;

pub(super) const H1_BASE_SIZE: f32 = 26.0;
pub(super) const PROSE_MAX_WIDTH: f32 = 700.0;

pub(super) fn prose_column_width(available_width: f32, zoom: ZoomLevel) -> f32 {
    (PROSE_MAX_WIDTH * zoom.scale()).min(available_width.max(0.0))
}

pub(super) fn heading_text_color(palette: &Palette) -> Color32 {
    match palette.mode {
        ThemeMode::Dark => Color32::WHITE,
        ThemeMode::Light => Color32::BLACK,
    }
}

pub(super) fn h1_font_id(zoom: ZoomLevel, display_font: DisplayFont) -> FontId {
    FontId::new(H1_BASE_SIZE * zoom.scale(), display_font.bold_family())
}

pub(super) fn editor_widget_id(note_id: &NoteId) -> egui::Id {
    egui::Id::new(("inki-rich-editor", note_id.as_str()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct LayoutCacheKey {
    doc_revision: u64,
    wrap_width_bits: u32,
    scale_bits: u32,
    pixels_per_point_bits: u32,
    display_font: DisplayFont,
    theme_mode: ThemeMode,
}

struct CachedNoteLayout {
    key: LayoutCacheKey,
    galley: Arc<Galley>,
    last_used_tick: u64,
}

/// Bounded LRU cache of shaped `Arc<Galley>` per note, owned by `EditorState`.
/// Purges inaccessible notes automatically when `Notebook::visibility_epoch()` changes.
#[derive(Default)]
pub(super) struct EditorLayoutCache {
    last_visibility_epoch: u64,
    lru_tick: u64,
    entries: HashMap<NoteId, CachedNoteLayout>,
}

impl EditorLayoutCache {
    pub(super) fn sync_notebook(&mut self, notebook: &Notebook) {
        let epoch = notebook.visibility_epoch();
        if epoch != self.last_visibility_epoch {
            self.entries.retain(|id, _| notebook.is_note_accessible(id));
            self.last_visibility_epoch = epoch;
        }
    }

    fn lookup(&mut self, note_id: &NoteId, key: LayoutCacheKey) -> Option<Arc<Galley>> {
        let entry = self.entries.get_mut(note_id)?;
        if entry.key != key {
            return None;
        }
        self.lru_tick = self.lru_tick.wrapping_add(1);
        entry.last_used_tick = self.lru_tick;
        Some(Arc::clone(&entry.galley))
    }

    fn store(&mut self, note_id: NoteId, key: LayoutCacheKey, galley: Arc<Galley>) {
        self.lru_tick = self.lru_tick.wrapping_add(1);
        let tick = self.lru_tick;
        self.entries.insert(
            note_id,
            CachedNoteLayout {
                key,
                galley,
                last_used_tick: tick,
            },
        );
        if self.entries.len() > MAX_CACHED_LAYOUTS {
            if let Some(victim) = self
                .entries
                .iter()
                .min_by_key(|(_, v)| v.last_used_tick)
                .map(|(k, _)| k.clone())
            {
                self.entries.remove(&victim);
            }
        }
    }
}

struct LayoutSnapshot {
    revision: u64,
    lines: Vec<LineKind>,
    marks: Vec<MarkRun>,
    links: Vec<LinkRun>,
}

impl LayoutSnapshot {
    fn refresh_from(&mut self, doc: &RichDoc) {
        self.revision = doc.revision();
        self.lines.clear();
        self.lines.extend_from_slice(doc.lines());
        self.marks.clear();
        self.marks.extend_from_slice(doc.marks());
        self.links.clear();
        self.links.extend_from_slice(doc.links());
    }
}

/// Single-frame adapter borrowing `RichDoc` as an `egui::TextBuffer` with zero string copying.
pub(super) struct RichTextBridge<'a> {
    doc: &'a mut RichDoc,
    pending_marks: &'a mut InlineMarks,
    now_ms: u64,
    autoformat_markdown: bool,
    layout_snap: &'a RefCell<LayoutSnapshot>,
    cursor_shift: isize,
    autoformat_cursor: Option<usize>,
}

impl<'a> TextBuffer for RichTextBridge<'a> {
    fn is_mutable(&self) -> bool {
        true
    }

    fn as_str(&self) -> &str {
        self.doc.as_str()
    }

    fn insert_text(&mut self, text: &str, char_index: usize) -> usize {
        let adj = (char_index as isize + self.cursor_shift).max(0) as usize;
        let outcome = self.doc.insert_typed_text(
            adj,
            text,
            *self.pending_marks,
            Some(self.now_ms),
            self.autoformat_markdown,
        );
        if outcome.autoformatted {
            self.layout_snap.borrow_mut().refresh_from(self.doc);
            self.cursor_shift +=
                outcome.cursor_after as isize - (adj + outcome.raw_inserted_chars) as isize;
            self.autoformat_cursor = Some(outcome.cursor_after);
        } else if self.doc.revision() != self.layout_snap.borrow().revision {
            self.layout_snap.borrow_mut().refresh_from(self.doc);
        }
        outcome.raw_inserted_chars
    }

    fn delete_char_range(&mut self, char_range: Range<usize>) {
        let start = (char_range.start as isize + self.cursor_shift).max(0) as usize;
        let end = (char_range.end as isize + self.cursor_shift).max(0) as usize;
        self.doc.delete_char_range(start..end);
        if self.doc.revision() != self.layout_snap.borrow().revision {
            self.layout_snap.borrow_mut().refresh_from(self.doc);
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct EditorViewOptions {
    pub zoom: ZoomLevel,
    pub display_font: DisplayFont,
    pub show_line_numbers: bool,
    pub autoformat_markdown: bool,
    pub restore_selection: Option<Range<usize>>,
    pub focus_editor: bool,
}

pub(super) struct RichEditorOutcome {
    pub response: egui::Response,
    pub secondary_clicked: bool,
    pub selection_screen_rect: Option<Rect>,
    pub open_link: Option<LinkTarget>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn show_rich_editor(
    ui: &mut egui::Ui,
    note_id: &NoteId,
    doc: &mut RichDoc,
    view: EditorViewOptions,
    palette: &Palette,
    pending_marks: &mut InlineMarks,
    last_selection: &mut Range<usize>,
    layout_cache: &mut EditorLayoutCache,
) -> RichEditorOutcome {
    let edit_id = editor_widget_id(note_id);
    let mut undo_cursor: Option<usize> = None;
    let mut exit_list = false;

    if ui.memory(|m| m.has_focus(edit_id)) {
        ui.input_mut(|i| {
            if i.consume_key(egui::Modifiers::COMMAND, Key::Z) {
                undo_cursor = doc.undo();
            } else if i.consume_key(egui::Modifiers::COMMAND, Key::Y)
                || i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::Z)
            {
                undo_cursor = doc.redo();
            } else if last_selection.start == last_selection.end
                && i.key_pressed(Key::Enter)
                && !i.modifiers.shift
                && doc.try_exit_empty_list_at(last_selection.start)
            {
                i.consume_key(egui::Modifiers::NONE, Key::Enter);
                exit_list = true;
            } else if last_selection.start == last_selection.end
                && i.key_pressed(Key::Backspace)
                && !i.modifiers.command
                && !i.modifiers.ctrl
                && !i.modifiers.alt
                && doc.try_backspace_list_at(last_selection.start)
            {
                i.consume_key(i.modifiers, Key::Backspace);
                exit_list = true;
            }
        });
    }

    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);

    let layout_snap = RefCell::new(LayoutSnapshot {
        revision: doc.revision(),
        lines: doc.lines().to_vec(),
        marks: doc.marks().to_vec(),
        links: doc.links().to_vec(),
    });
    let line_count = layout_snap.borrow().lines.len().max(1);

    let mut bridge = RichTextBridge {
        doc,
        pending_marks,
        now_ms,
        autoformat_markdown: view.autoformat_markdown,
        layout_snap: &layout_snap,
        cursor_shift: 0,
        autoformat_cursor: None,
    };

    let scale = view.zoom.scale();
    let display_font = view.display_font;
    let ppp_bits = ui.ctx().pixels_per_point().to_bits();
    let theme_mode = palette.mode;
    let mut layouter = |ui: &egui::Ui, text: &str, wrap_width: f32| {
        let snap = layout_snap.borrow();
        let key = LayoutCacheKey {
            doc_revision: snap.revision,
            wrap_width_bits: wrap_width.to_bits(),
            scale_bits: scale.to_bits(),
            pixels_per_point_bits: ppp_bits,
            display_font,
            theme_mode,
        };
        if let Some(cached) = layout_cache.lookup(note_id, key) {
            return cached;
        }
        let job = build_layout_job_from_parts(
            text,
            &snap.lines,
            &snap.marks,
            &snap.links,
            wrap_width,
            scale,
            display_font,
            palette,
        );
        let galley = ui.fonts(|f| f.layout_job(job));
        layout_cache.store(note_id.clone(), key, Arc::clone(&galley));
        galley
    };

    let outer_rect = ui.available_rect_before_wrap();
    let gutter_w = if view.show_line_numbers {
        let digits = line_count.to_string().len().max(2) as f32;
        ((digits * 8.0 + 16.0) * scale).round()
    } else {
        0.0
    };

    let mut editor_rect = outer_rect;
    editor_rect.min.x = (editor_rect.min.x + gutter_w).min(editor_rect.max.x);

    let prev_char_range =
        egui::TextEdit::load_state(ui.ctx(), edit_id).and_then(|s| s.cursor.char_range());
    let secondary_pointer_active = ui.input(|i| {
        (i.pointer.button_pressed(egui::PointerButton::Secondary)
            || i.pointer.button_down(egui::PointerButton::Secondary))
            && !i.pointer.primary_pressed()
            && !i.pointer.primary_down()
    });
    let preserve_selection_on_secondary = secondary_pointer_active
        && (prev_char_range.is_some_and(|cr| cr.primary.index != cr.secondary.index)
            || last_selection.start < last_selection.end);

    let mut editor_ui = ui.new_child(egui::UiBuilder::new().max_rect(editor_rect));
    // Suppress pointer state during TextEdit::show when secondary-clicking an active
    // selection so TextEdit neither collapses the selection nor paints a 1-frame caret jump.
    let saved_pointer = preserve_selection_on_secondary
        .then(|| ui.ctx().input_mut(|i| std::mem::take(&mut i.pointer)));
    let show_hint = bridge
        .doc
        .lines()
        .first()
        .copied()
        .unwrap_or(LineKind::Body)
        == LineKind::Body;
    let mut text_edit = TextEdit::multiline(&mut bridge)
        .id(edit_id)
        .frame(false)
        .desired_width(f32::INFINITY)
        .desired_rows(16)
        .layouter(&mut layouter);
    if show_hint {
        text_edit = text_edit.hint_text("Start writing...");
    }
    let mut output = text_edit.show(&mut editor_ui);
    if let Some(pointer) = saved_pointer {
        ui.ctx().input_mut(|i| i.pointer = pointer);
    }

    let full_rect = Rect::from_min_max(
        outer_rect.min,
        Pos2::new(
            output.response.rect.max.x.max(outer_rect.min.x + gutter_w),
            output.response.rect.max.y,
        ),
    );
    ui.advance_cursor_after_rect(full_rect);

    let RichTextBridge {
        doc,
        pending_marks,
        autoformat_cursor,
        ..
    } = bridge;

    if let Some(pos) = undo_cursor {
        let clamped = pos.min(doc.char_len());
        output
            .state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(clamped))));
        output.state.store(ui.ctx(), edit_id);
        *last_selection = clamped..clamped;
    } else if let Some(af_cur) = autoformat_cursor {
        let clamped = af_cur.min(doc.char_len());
        output
            .state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(clamped))));
        output.state.store(ui.ctx(), edit_id);
        *last_selection = clamped..clamped;
        *pending_marks = InlineMarks::NONE;
        ui.ctx().request_repaint();
    } else if let Some(ref restore) = view.restore_selection {
        let s = restore.start.min(doc.char_len());
        let e = restore.end.min(doc.char_len());
        output
            .state
            .cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(s), CCursor::new(e))));
        output.state.store(ui.ctx(), edit_id);
        if view.focus_editor {
            output.response.request_focus();
        }
        *last_selection = s..e;
    } else if let Some(cr) = output.cursor_range {
        let [a, b] = cr.sorted_cursors();
        let next_sel = a.ccursor.index..b.ccursor.index;
        if next_sel != *last_selection && !exit_list {
            *pending_marks = InlineMarks::NONE;
        }
        *last_selection = next_sel;
    }

    let active_cursor = if last_selection.start == last_selection.end {
        Some(last_selection.end)
    } else {
        output.cursor_range.map(|cr| cr.primary.ccursor.index)
    };

    let metrics = collect_line_metrics(doc, &output.galley, output.galley_pos, scale);
    let tab_advance_px = {
        let space_w = ui.fonts(|f| {
            f.glyph_width(
                &FontId::new(15.0 * scale, display_font.regular_family()),
                ' ',
            )
        });
        (space_w * 4.0).max(12.0 * scale)
    };
    let line_strs: Vec<&str> = output.galley.job.text.split('\n').collect();
    let indent_guides =
        IndentGuideLayout::compute(&line_strs, &metrics, output.galley_pos.x, tab_advance_px);
    indent_guides.paint(ui, output.response.rect, palette);

    let toggled_task_line = paint_block_decorations(
        ui,
        &metrics,
        output.galley_pos,
        output.response.rect,
        scale,
        display_font,
        palette,
    );
    if let Some(line_idx) = toggled_task_line {
        doc.toggle_task_at_line(line_idx);
    }

    if view.show_line_numbers && gutter_w > 0.0 {
        let gutter_rect = Rect::from_min_max(
            outer_rect.min,
            Pos2::new(outer_rect.min.x + gutter_w, full_rect.max.y),
        );
        paint_line_numbers(
            ui,
            &metrics,
            gutter_rect,
            active_cursor,
            scale,
            display_font,
            palette,
        );
    }

    // Compute selection screen rect from `output.cursor_range` OR `last_selection` fallback
    // so floating selection toolbars don't vanish on mouse-down when TextEdit loses focus.
    let sel_range = if let Some(cr) = output.cursor_range {
        let [a, b] = cr.sorted_cursors();
        if a.ccursor.index != b.ccursor.index {
            Some(a.ccursor.index..b.ccursor.index)
        } else {
            None
        }
    } else if last_selection.start < last_selection.end {
        Some(last_selection.clone())
    } else {
        None
    };

    let selection_screen_rect = sel_range.map(|r| {
        let start_rect = output
            .galley
            .pos_from_cursor(&output.galley.from_ccursor(CCursor::new(r.start)));
        let end_rect = output
            .galley
            .pos_from_cursor(&output.galley.from_ccursor(CCursor::new(r.end)));
        let min_x = start_rect.min.x.min(end_rect.min.x);
        let max_x = start_rect.max.x.max(end_rect.max.x).max(min_x + 24.0);
        let min_y = start_rect.min.y.min(end_rect.min.y);
        let max_y = start_rect.max.y.max(end_rect.max.y);
        Rect::from_min_max(
            output.galley_pos + Vec2::new(min_x, min_y),
            output.galley_pos + Vec2::new(max_x, max_y),
        )
    });

    let mut open_link: Option<LinkTarget> = None;
    if let Some(pointer_pos) = ui.ctx().pointer_hover_pos() {
        if output.response.rect.contains(pointer_pos) {
            let local = pointer_pos - output.galley_pos;
            let cursor = output.galley.cursor_from_pos(local);
            if let Some(run) = doc.link_at_char(cursor.ccursor.index) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                let target = run.target.clone();
                let tip = format!("{} (Ctrl+Click to open)", target.as_str());
                egui::show_tooltip_at_pointer(
                    ui.ctx(),
                    ui.layer_id(),
                    egui::Id::new("editor-link-hover"),
                    |ui| {
                        ui.label(RichText::new(tip).small());
                    },
                );
                let ctrl_click = ui.input(|i| i.modifiers.command && i.pointer.primary_clicked());
                if ctrl_click {
                    open_link = Some(target);
                }
            }
        }
    }

    let secondary_clicked = output.response.secondary_clicked()
        || (output.response.hovered()
            && ui.input(|i| {
                i.pointer.secondary_clicked()
                    && i.pointer
                        .press_origin()
                        .is_some_and(|p| output.response.rect.contains(p))
            }));

    RichEditorOutcome {
        response: output.response,
        secondary_clicked,
        selection_screen_rect,
        open_link,
    }
}

fn line_height_for(size: f32, is_heading: bool, display_font: DisplayFont) -> Option<f32> {
    let mult = match (display_font, is_heading) {
        (DisplayFont::Geist, true) => 1.30,
        (DisplayFont::Geist, false) => 1.48,
        (DisplayFont::JetBrainsMono, true) => 1.35,
        (DisplayFont::JetBrainsMono, false) => 1.55,
    };
    Some(size * mult)
}

fn line_style_for(
    kind: LineKind,
    scale: f32,
    palette: &Palette,
) -> (f32, Color32, bool, bool, bool, f32) {
    match kind {
        LineKind::Heading(HeadingLevel::H1) => (
            H1_BASE_SIZE * scale,
            palette.foreground,
            true,
            true,
            false,
            0.0,
        ),
        LineKind::Heading(HeadingLevel::H2) => {
            (21.0 * scale, palette.foreground, true, true, false, 0.0)
        }
        LineKind::Heading(HeadingLevel::H3) => {
            (17.0 * scale, palette.foreground, true, true, false, 0.0)
        }
        LineKind::Blockquote => (
            15.0 * scale,
            palette.muted_foreground,
            false,
            false,
            false,
            14.0 * scale,
        ),
        LineKind::CodeBlock => (
            14.0 * scale,
            palette.foreground,
            false,
            false,
            true,
            8.0 * scale,
        ),
        LineKind::BulletList | LineKind::NumberedList | LineKind::TaskList { .. } => (
            15.0 * scale,
            palette.foreground,
            false,
            false,
            false,
            22.0 * scale,
        ),
        LineKind::Divider => (
            12.0 * scale,
            palette.muted_foreground,
            false,
            false,
            false,
            0.0,
        ),
        LineKind::Body => (15.0 * scale, palette.foreground, false, false, false, 0.0),
    }
}

#[allow(clippy::too_many_arguments)]
fn build_layout_job_from_parts(
    text: &str,
    lines: &[LineKind],
    marks: &[MarkRun],
    links: &[LinkRun],
    wrap_width: f32,
    scale: f32,
    display_font: DisplayFont,
    palette: &Palette,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    if text.is_empty() {
        let kind = lines.first().copied().unwrap_or(LineKind::Body);
        let (base_size, color, extra_bold, is_heading, is_code_block, leading_indent) =
            line_style_for(kind, scale, palette);
        job.sections.push(LayoutSection {
            leading_space: leading_indent,
            byte_range: 0..0,
            format: make_text_format(
                base_size,
                color,
                InlineMarks::NONE,
                extra_bold,
                is_heading,
                is_code_block,
                false,
                display_font,
                palette,
            ),
        });
        return job;
    }

    job.text = text.to_owned();
    let total_lines = text.split('\n').count();
    let mut char_start = 0usize;
    let mut byte_start = 0usize;
    let mut m_idx = 0usize;
    let mut l_idx = 0usize;
    let mut boundaries: Vec<usize> = Vec::new();

    for (line_idx, line_str) in text.split('\n').enumerate() {
        let kind = lines.get(line_idx).copied().unwrap_or(LineKind::Body);
        let (base_size, color, extra_bold, is_heading, is_code_block, leading_indent) =
            line_style_for(kind, scale, palette);

        let line_byte_len = line_str.len();
        let line_char_len = if line_str.is_ascii() {
            line_byte_len
        } else {
            line_str.chars().count()
        };
        let char_end = char_start + line_char_len;

        while m_idx < marks.len() && marks[m_idx].range.end <= char_start {
            m_idx += 1;
        }
        while l_idx < links.len() && links[l_idx].range.end <= char_start {
            l_idx += 1;
        }

        if line_char_len == 0 {
            let section_range = if line_idx + 1 < total_lines {
                let r = byte_start..(byte_start + 1);
                byte_start += 1;
                r
            } else {
                byte_start..byte_start
            };
            job.sections.push(LayoutSection {
                leading_space: leading_indent,
                byte_range: section_range,
                format: make_text_format(
                    base_size,
                    color,
                    InlineMarks::NONE,
                    extra_bold,
                    is_heading,
                    is_code_block,
                    false,
                    display_font,
                    palette,
                ),
            });
            char_start += 1;
            continue;
        }

        let has_mark = m_idx < marks.len() && marks[m_idx].range.start < char_end;
        let has_link = l_idx < links.len() && links[l_idx].range.start < char_end;

        if !has_mark && !has_link {
            // Fast path: unstyled line emits one LayoutSection directly from byte_start.
            job.sections.push(LayoutSection {
                leading_space: leading_indent,
                byte_range: byte_start..(byte_start + line_byte_len),
                format: make_text_format(
                    base_size,
                    color,
                    InlineMarks::NONE,
                    extra_bold,
                    is_heading,
                    is_code_block,
                    false,
                    display_font,
                    palette,
                ),
            });
        } else {
            // Collect sorted char boundaries within [char_start, char_end] from overlapping runs.
            boundaries.clear();
            boundaries.push(char_start);
            boundaries.push(char_end);

            let mut mi = m_idx;
            while mi < marks.len() && marks[mi].range.start < char_end {
                let s = marks[mi].range.start.max(char_start);
                let e = marks[mi].range.end.min(char_end);
                if s < e {
                    boundaries.push(s);
                    boundaries.push(e);
                }
                mi += 1;
            }
            let mut li = l_idx;
            while li < links.len() && links[li].range.start < char_end {
                let s = links[li].range.start.max(char_start);
                let e = links[li].range.end.min(char_end);
                if s < e {
                    boundaries.push(s);
                    boundaries.push(e);
                }
                li += 1;
            }
            boundaries.sort_unstable();
            boundaries.dedup();

            // Map char offsets to byte offsets in one forward pass over `line_str`.
            let mut char_iter = line_str.char_indices().enumerate();
            let mut cur_byte = 0usize;
            let mut prev_c = char_start;

            let mut m_scan = m_idx;
            let mut l_scan = l_idx;

            for &next_c in &boundaries[1..] {
                let rel_target = next_c - char_start;
                let end_byte = if line_str.is_ascii() {
                    rel_target
                } else if rel_target == line_char_len {
                    line_byte_len
                } else {
                    loop {
                        match char_iter.next() {
                            Some((ci, (bi, _))) if ci == rel_target => break bi,
                            Some(_) => continue,
                            None => break line_byte_len,
                        }
                    }
                };

                while m_scan < marks.len() && marks[m_scan].range.end <= prev_c {
                    m_scan += 1;
                }
                while l_scan < links.len() && links[l_scan].range.end <= prev_c {
                    l_scan += 1;
                }

                let m = if m_scan < marks.len()
                    && marks[m_scan].range.start <= prev_c
                    && prev_c < marks[m_scan].range.end
                {
                    marks[m_scan].marks
                } else {
                    InlineMarks::NONE
                };
                let is_link = l_scan < links.len()
                    && links[l_scan].range.start <= prev_c
                    && prev_c < links[l_scan].range.end;

                job.sections.push(LayoutSection {
                    leading_space: if prev_c == char_start {
                        leading_indent
                    } else {
                        0.0
                    },
                    byte_range: (byte_start + cur_byte)..(byte_start + end_byte),
                    format: make_text_format(
                        base_size,
                        color,
                        m,
                        extra_bold,
                        is_heading,
                        is_code_block,
                        is_link,
                        display_font,
                        palette,
                    ),
                });
                cur_byte = end_byte;
                prev_c = next_c;
            }
        }

        byte_start += line_byte_len;
        if line_idx + 1 < total_lines {
            job.sections.push(LayoutSection {
                leading_space: 0.0,
                byte_range: byte_start..(byte_start + 1),
                format: make_text_format(
                    base_size,
                    color,
                    InlineMarks::NONE,
                    extra_bold,
                    is_heading,
                    is_code_block,
                    false,
                    display_font,
                    palette,
                ),
            });
            byte_start += 1;
        }
        char_start = char_end + 1;
    }

    job
}

#[allow(clippy::too_many_arguments)]
fn make_text_format(
    size: f32,
    color: Color32,
    marks: InlineMarks,
    force_bold: bool,
    is_heading: bool,
    force_code: bool,
    is_link: bool,
    display_font: DisplayFont,
    palette: &Palette,
) -> TextFormat {
    let is_code = force_code || marks.has(InlineMarks::CODE);
    let is_bold = force_bold || marks.has(InlineMarks::BOLD);
    let family = if is_code {
        display_font.code_family()
    } else if force_bold {
        display_font.bold_family()
    } else if marks.has(InlineMarks::BOLD) {
        display_font.inline_bold_family()
    } else {
        display_font.regular_family()
    };

    let mut fmt = TextFormat::simple(FontId::new(size, family), color);
    fmt.line_height = line_height_for(size, is_heading, display_font);
    fmt.italics = marks.has(InlineMarks::ITALIC);
    if marks.has(InlineMarks::STRIKETHROUGH) {
        fmt.strikethrough = Stroke::new(1.2_f32, color);
    }
    if is_bold && !is_link {
        fmt.color = heading_text_color(palette);
    }
    if is_link {
        let link_color = if palette.mode == crate::theme::ThemeMode::Dark {
            Color32::from_rgb(0x60, 0xa5, 0xfa)
        } else {
            Color32::from_rgb(0x25, 0x63, 0xeb)
        };
        fmt.color = link_color;
        fmt.underline = Stroke::new(1.0_f32, link_color);
    }
    if marks.has(InlineMarks::CODE) && !force_code {
        fmt.background = palette.muted;
    }
    fmt
}

struct LineMetric {
    line_index: usize,
    kind: LineKind,
    list_ordinal: Option<usize>,
    char_range: Range<usize>,
    min_y: f32,
    max_y: f32,
    first_row_text_center_y: f32,
}

fn collect_line_metrics(
    doc: &RichDoc,
    galley: &egui::Galley,
    origin: Pos2,
    scale: f32,
) -> Vec<LineMetric> {
    let lines: Vec<_> = doc.iter_lines().collect();
    let mut metrics = Vec::with_capacity(lines.len());

    let mut row_spans: Vec<(usize, usize, Rect)> = Vec::with_capacity(galley.rows.len());
    let mut row_char_pos = 0usize;
    for placed_row in &galley.rows {
        let row_chars =
            placed_row.char_count_excluding_newline() + usize::from(placed_row.ends_with_newline);
        let rect = placed_row.rect.translate(origin.to_vec2());
        row_spans.push((row_char_pos, row_char_pos + row_chars, rect));
        row_char_pos += row_chars;
    }

    let mut row_idx = 0usize;
    for (line_idx, line) in lines.iter().enumerate() {
        let start = line.char_range.start;
        let end = line.char_range.end;

        while row_idx < row_spans.len()
            && row_spans[row_idx].1 <= start
            && row_spans[row_idx].0 < start
        {
            row_idx += 1;
        }

        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut first_row_min_y = None;
        let mut first_row_height = 0.0_f32;

        let mut scan = row_idx;
        while scan < row_spans.len() {
            let (r_start, r_end, rect) = row_spans[scan];
            if r_start > end && !(start == end && r_start == start) {
                break;
            }
            let covers = if start == end {
                r_start <= start && start <= r_end
            } else {
                r_end > start && r_start <= end
            };
            if covers {
                if first_row_min_y.is_none() {
                    first_row_min_y = Some(rect.min.y);
                    first_row_height = rect.height();
                }
                min_y = min_y.min(rect.min.y);
                max_y = max_y.max(rect.max.y);
                row_idx = scan;
            }
            scan += 1;
        }

        if first_row_min_y.is_none() && line_idx + 1 == lines.len() {
            if let Some(&(_, _, rect)) = row_spans.last() {
                min_y = rect.min.y;
                max_y = rect.max.y;
                first_row_min_y = Some(rect.min.y);
                first_row_height = rect.height();
            } else if lines.len() == 1 {
                let fallback_h = 15.0 * scale * 1.48;
                min_y = origin.y;
                max_y = origin.y + fallback_h;
                first_row_min_y = Some(origin.y);
                first_row_height = fallback_h;
            }
        }

        if let Some(top_y) = first_row_min_y {
            let base_pt = match line.kind {
                LineKind::Heading(HeadingLevel::H1) => H1_BASE_SIZE * scale,
                LineKind::Heading(HeadingLevel::H2) => 21.0 * scale,
                LineKind::Heading(HeadingLevel::H3) => 17.0 * scale,
                _ => 15.0 * scale,
            };
            // `epaint` places extra `line_height` padding below glyphs, so align to glyph height.
            let glyph_h = first_row_height.min(base_pt * 1.25);
            let first_row_text_center_y = top_y + glyph_h * 0.52;
            metrics.push(LineMetric {
                line_index: line.line_index,
                kind: line.kind,
                list_ordinal: line.list_ordinal,
                char_range: line.char_range.clone(),
                min_y,
                max_y,
                first_row_text_center_y,
            });
        }
    }

    metrics
}

fn paint_block_decorations(
    ui: &mut egui::Ui,
    metrics: &[LineMetric],
    origin: Pos2,
    editor_rect: Rect,
    scale: f32,
    display_font: DisplayFont,
    palette: &Palette,
) -> Option<usize> {
    let clipped = ui.clip_rect().intersect(editor_rect);
    let painter = ui.painter_at(clipped);
    let mut toggled_task_line: Option<usize> = None;

    for line in metrics {
        match line.kind {
            LineKind::Blockquote => {
                let x = origin.x + 2.0 * scale;
                painter.line_segment(
                    [
                        egui::pos2(x, line.min_y + 2.0),
                        egui::pos2(x, line.max_y - 2.0),
                    ],
                    Stroke::new(3.0 * scale, palette.ring),
                );
            }
            LineKind::CodeBlock => {
                let rect = Rect::from_min_max(
                    egui::pos2(origin.x, line.min_y - 1.0),
                    egui::pos2(editor_rect.max.x, line.max_y + 1.0),
                );
                painter.rect_filled(rect, 4.0, palette.muted.gamma_multiply(0.45));
            }
            LineKind::BulletList => {
                let center = egui::pos2(origin.x + 9.0 * scale, line.first_row_text_center_y);
                painter.circle_filled(center, 2.5 * scale, palette.muted_foreground);
            }
            LineKind::NumberedList => {
                let ord = line.list_ordinal.unwrap_or(1);
                painter.text(
                    egui::pos2(origin.x + 2.0 * scale, line.first_row_text_center_y),
                    Align2::LEFT_CENTER,
                    format!("{ord}."),
                    FontId::new(14.0 * scale, display_font.regular_family()),
                    palette.muted_foreground,
                );
            }
            LineKind::TaskList { checked } => {
                let box_size = 13.0 * scale;
                let box_rect = Rect::from_center_size(
                    Pos2::new(origin.x + 9.0 * scale, line.first_row_text_center_y),
                    Vec2::splat(box_size),
                );
                if clipped.intersects(box_rect) {
                    let resp = clickable_cursor(ui.interact(
                        box_rect.expand(3.0),
                        ui.id().with(("task-checkbox", line.line_index)),
                        Sense::click(),
                    ));
                    if resp.clicked() {
                        toggled_task_line = Some(line.line_index);
                    }
                    if checked {
                        painter.rect_filled(box_rect, CornerRadius::same(3), palette.primary);
                        painter.add(egui::epaint::PathShape::line(
                            vec![
                                Pos2::new(box_rect.min.x + 3.0 * scale, box_rect.center().y),
                                Pos2::new(
                                    box_rect.center().x - 0.5 * scale,
                                    box_rect.max.y - 3.2 * scale,
                                ),
                                Pos2::new(
                                    box_rect.max.x - 2.6 * scale,
                                    box_rect.min.y + 3.2 * scale,
                                ),
                            ],
                            Stroke::new(1.6 * scale, palette.primary_foreground),
                        ));
                    } else {
                        painter.rect_stroke(
                            box_rect,
                            CornerRadius::same(3),
                            Stroke::new(1.3 * scale, palette.ring),
                            StrokeKind::Middle,
                        );
                    }
                }
            }
            LineKind::Divider => {
                let y = line.first_row_text_center_y;
                painter.line_segment(
                    [
                        Pos2::new(origin.x, y),
                        Pos2::new(editor_rect.max.x - 8.0, y),
                    ],
                    Stroke::new(1.5_f32, palette.border),
                );
            }
            LineKind::Body | LineKind::Heading(_) => {}
        }
    }
    toggled_task_line
}

fn paint_line_numbers(
    ui: &egui::Ui,
    metrics: &[LineMetric],
    gutter_rect: Rect,
    active_cursor: Option<usize>,
    scale: f32,
    display_font: DisplayFont,
    palette: &Palette,
) {
    let clipped = ui.clip_rect().intersect(gutter_rect);
    let painter = ui.painter_at(clipped);
    let num_x = gutter_rect.max.x - 12.0 * scale;
    let font = FontId::new(12.0 * scale, display_font.code_family());

    for (idx, line) in metrics.iter().enumerate() {
        let is_active = active_cursor
            .is_some_and(|pos| pos >= line.char_range.start && pos <= line.char_range.end);
        let color = if is_active {
            palette.foreground
        } else {
            palette.muted_foreground
        };
        painter.text(
            Pos2::new(num_x, line.first_row_text_center_y),
            Align2::RIGHT_CENTER,
            format!("{}", idx + 1),
            font.clone(),
            color,
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct IndentGuideSegment {
    level: usize,
    x: f32,
    min_y: f32,
    max_y: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct IndentGuideLayout {
    segments: Vec<IndentGuideSegment>,
}

impl IndentGuideLayout {
    fn compute(lines: &[&str], metrics: &[LineMetric], origin_x: f32, tab_advance_px: f32) -> Self {
        let count = lines.len().min(metrics.len());
        if count == 0 || tab_advance_px <= 0.0 {
            return Self::default();
        }

        let mut raw_levels: Vec<Option<usize>> = Vec::with_capacity(count);
        for line in &lines[..count] {
            if line.trim().is_empty() {
                raw_levels.push(None);
            } else {
                let mut cols = 0usize;
                for ch in line.chars() {
                    match ch {
                        '\t' => cols += 4,
                        ' ' => cols += 1,
                        _ => break,
                    }
                }
                raw_levels.push(Some(cols / 4));
            }
        }

        let mut next_non_blank = vec![0usize; count];
        let mut next_lvl = 0usize;
        for i in (0..count).rev() {
            if let Some(lvl) = raw_levels[i] {
                next_lvl = lvl;
            }
            next_non_blank[i] = next_lvl;
        }

        let mut effective_levels = vec![0usize; count];
        let mut prev_lvl = 0usize;
        for i in 0..count {
            match raw_levels[i] {
                Some(lvl) => {
                    effective_levels[i] = lvl;
                    prev_lvl = lvl;
                }
                None => {
                    effective_levels[i] = prev_lvl.min(next_non_blank[i]);
                }
            }
        }

        let max_level = effective_levels.iter().copied().max().unwrap_or(0);
        let mut segments = Vec::new();
        for level in 0..max_level {
            let x = origin_x + (level as f32) * tab_advance_px + 1.0;
            let mut active: Option<(f32, f32)> = None;
            for (i, &lvl) in effective_levels.iter().enumerate() {
                let m = &metrics[i];
                if lvl > level {
                    match &mut active {
                        Some((_, max_y)) => *max_y = (*max_y).max(m.max_y),
                        None => active = Some((m.min_y, m.max_y)),
                    }
                } else if let Some((min_y, max_y)) = active.take() {
                    segments.push(IndentGuideSegment {
                        level,
                        x,
                        min_y,
                        max_y,
                    });
                }
            }
            if let Some((min_y, max_y)) = active {
                segments.push(IndentGuideSegment {
                    level,
                    x,
                    min_y,
                    max_y,
                });
            }
        }

        Self { segments }
    }

    fn paint(&self, ui: &egui::Ui, editor_rect: Rect, palette: &Palette) {
        if self.segments.is_empty() {
            return;
        }
        let clipped = ui.clip_rect().intersect(editor_rect);
        let painter = ui.painter_at(clipped);
        let stroke = Stroke::new(1.0_f32, palette.border.gamma_multiply(0.55));
        for seg in &self.segments {
            painter.line_segment(
                [Pos2::new(seg.x, seg.min_y), Pos2::new(seg.x, seg.max_y)],
                stroke,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_metric(min_y: f32, max_y: f32) -> LineMetric {
        LineMetric {
            line_index: 0,
            char_range: 0..1,
            kind: LineKind::Body,
            list_ordinal: None,
            min_y,
            max_y,
            first_row_text_center_y: (min_y + max_y) * 0.5,
        }
    }

    #[test]
    fn indent_guides_bridge_blank_lines_and_coalesce() {
        let lines = [
            "root",
            "\tchild1",
            "",
            "        grandchild",
            "\tchild2",
            "end",
        ];
        let metrics = [
            fake_metric(0.0, 20.0),
            fake_metric(20.0, 40.0),
            fake_metric(40.0, 60.0),
            fake_metric(60.0, 80.0),
            fake_metric(80.0, 100.0),
            fake_metric(100.0, 120.0),
        ];
        let layout = IndentGuideLayout::compute(&lines, &metrics, 10.0, 24.0);
        assert_eq!(
            layout.segments,
            vec![
                IndentGuideSegment {
                    level: 0,
                    x: 11.0,
                    min_y: 20.0,
                    max_y: 100.0,
                },
                IndentGuideSegment {
                    level: 1,
                    x: 35.0,
                    min_y: 60.0,
                    max_y: 80.0,
                },
            ]
        );
    }

    #[test]
    fn h1_style_helpers_match_zoom_font_and_theme() {
        let zoom = ZoomLevel::from_percent_clamped(125);
        let font = h1_font_id(zoom, DisplayFont::Geist);
        assert_eq!(font.size, 26.0 * zoom.scale());
        assert_eq!(font.family, DisplayFont::Geist.bold_family());

        let mono_font = h1_font_id(
            ZoomLevel::from_percent_clamped(100),
            DisplayFont::JetBrainsMono,
        );
        assert_eq!(mono_font.size, 26.0);
        assert_eq!(mono_font.family, DisplayFont::JetBrainsMono.bold_family());

        assert_eq!(
            heading_text_color(&Palette::for_mode(ThemeMode::Dark)),
            Color32::WHITE
        );
        assert_eq!(
            heading_text_color(&Palette::for_mode(ThemeMode::Light)),
            Color32::BLACK
        );
    }

    #[test]
    fn line_height_for_uses_variant_b_ratios_for_geist_and_keeps_mono() {
        assert_eq!(
            line_height_for(15.0, false, DisplayFont::Geist),
            Some(15.0 * 1.48)
        );
        assert_eq!(
            line_height_for(26.0, true, DisplayFont::Geist),
            Some(26.0 * 1.30)
        );
        assert_eq!(
            line_height_for(15.0, false, DisplayFont::JetBrainsMono),
            Some(15.0 * 1.55)
        );
        assert_eq!(
            line_height_for(26.0, true, DisplayFont::JetBrainsMono),
            Some(26.0 * 1.35)
        );
    }

    #[test]
    fn prose_column_width_clamps_to_scaled_max_or_available_width() {
        let zoom_80 = ZoomLevel::from_percent_clamped(80);
        let zoom_100 = ZoomLevel::from_percent_clamped(100);
        let zoom_150 = ZoomLevel::from_percent_clamped(150);

        assert!((prose_column_width(1400.0, zoom_80) - 560.0).abs() < 1e-4);
        assert!((prose_column_width(1400.0, zoom_100) - 700.0).abs() < 1e-4);
        assert!((prose_column_width(1400.0, zoom_150) - 1050.0).abs() < 1e-4);

        assert!((prose_column_width(900.0, zoom_150) - 900.0).abs() < 1e-4);
        assert!((prose_column_width(480.0, zoom_100) - 480.0).abs() < 1e-4);
        assert!((prose_column_width(90.0, zoom_100) - 90.0).abs() < 1e-4);
        assert_eq!(prose_column_width(-10.0, zoom_100), 0.0);
    }

    #[test]
    fn collect_line_metrics_centers_markers_with_geist_line_height() {
        let ctx = egui::Context::default();
        crate::theme::configure_egui(&ctx, crate::theme::Appearance::default());
        let palette = Palette::for_mode(ThemeMode::Light);
        let (_, doc) = RichDoc::from_markdown("- [ ] Task item\n- Bullet item\nBody line");
        let scale = 1.0_f32;
        let mut metrics = Vec::new();
        let mut row0_height = 0.0_f32;
        let mut row0_mesh_center_y = 0.0_f32;

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let job = build_layout_job_from_parts(
                doc.as_str(),
                doc.lines(),
                doc.marks(),
                doc.links(),
                700.0,
                scale,
                DisplayFont::Geist,
                &palette,
            );
            let galley = ctx.fonts(|f| f.layout_job(job));
            row0_height = galley.rows[0].rect.height();
            row0_mesh_center_y = galley.rows[0].visuals.mesh_bounds.center().y;
            metrics = collect_line_metrics(&doc, &galley, Pos2::ZERO, scale);
        });

        assert!((row0_height - 15.0 * 1.48).abs() < 0.5);
        assert_eq!(metrics.len(), 3);
        let m0 = &metrics[0];
        let row_midpoint_y = (m0.min_y + m0.max_y) * 0.5;
        assert!(m0.first_row_text_center_y < row_midpoint_y);
        assert!(
            (m0.first_row_text_center_y - row0_mesh_center_y).abs() < 1.5,
            "marker center {} drifted from mesh center {}",
            m0.first_row_text_center_y,
            row0_mesh_center_y
        );
    }

    #[test]
    fn heading_keeps_bold_family_while_inline_bold_uses_inline_bold_family() {
        let palette = Palette::for_mode(ThemeMode::Light);
        let (_, doc) = RichDoc::from_markdown("# Title\n\n**bold** plain");

        for display_font in [DisplayFont::Geist, DisplayFont::JetBrainsMono] {
            let job = build_layout_job_from_parts(
                doc.as_str(),
                doc.lines(),
                doc.marks(),
                doc.links(),
                700.0,
                1.0,
                display_font,
                &palette,
            );
            let heading_section = job
                .sections
                .iter()
                .find(|s| &job.text[s.byte_range.clone()] == "Title")
                .expect("heading section");
            let bold_section = job
                .sections
                .iter()
                .find(|s| &job.text[s.byte_range.clone()] == "bold")
                .expect("inline bold section");

            assert_eq!(
                heading_section.format.font_id.family,
                display_font.bold_family()
            );
            assert_eq!(
                bold_section.format.font_id.family,
                display_font.inline_bold_family()
            );
            assert_eq!(bold_section.format.color, heading_text_color(&palette));
        }
    }

    #[test]
    fn empty_bullet_note_sets_leading_space_and_line_metric() {
        let ctx = egui::Context::default();
        crate::theme::configure_egui(&ctx, crate::theme::Appearance::default());
        let palette = Palette::for_mode(ThemeMode::Light);
        let doc = RichDoc::from_parts(String::new(), vec![LineKind::BulletList], vec![]);
        let scale = 1.0_f32;

        let mut caret_x = 0.0_f32;
        let mut metrics = Vec::new();
        let mut leading_space = 0.0_f32;

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let job = build_layout_job_from_parts(
                doc.as_str(),
                doc.lines(),
                doc.marks(),
                doc.links(),
                700.0,
                scale,
                DisplayFont::Geist,
                &palette,
            );
            leading_space = job.sections[0].leading_space;
            let galley = ctx.fonts(|f| f.layout_job(job));
            caret_x = galley
                .pos_from_cursor(&galley.from_ccursor(CCursor::new(0)))
                .min
                .x;
            metrics = collect_line_metrics(&doc, &galley, Pos2::ZERO, scale);
        });

        assert_eq!(leading_space, 22.0 * scale);
        assert_eq!(metrics.len(), 1);
        assert_eq!(metrics[0].kind, LineKind::BulletList);
        assert!(
            caret_x >= 22.0 * scale - 0.5,
            "empty bullet caret_x {caret_x} should be >= leading_space"
        );
    }

    #[test]
    fn trailing_empty_bullet_line_places_caret_after_bullet() {
        let ctx = egui::Context::default();
        crate::theme::configure_egui(&ctx, crate::theme::Appearance::default());
        let palette = Palette::for_mode(ThemeMode::Light);
        let doc = RichDoc::from_parts(
            "item\n".to_string(),
            vec![LineKind::BulletList, LineKind::BulletList],
            vec![],
        );
        let scale = 1.0_f32;

        let mut caret_x = 0.0_f32;
        let mut last_section_indent = 0.0_f32;

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let job = build_layout_job_from_parts(
                doc.as_str(),
                doc.lines(),
                doc.marks(),
                doc.links(),
                700.0,
                scale,
                DisplayFont::Geist,
                &palette,
            );
            last_section_indent = job.sections.last().map(|s| s.leading_space).unwrap_or(0.0);
            let galley = ctx.fonts(|f| f.layout_job(job));
            caret_x = galley
                .pos_from_cursor(&galley.from_ccursor(CCursor::new(doc.char_len())))
                .min
                .x;
        });

        assert_eq!(last_section_indent, 22.0 * scale);
        assert!(
            caret_x >= 22.0 * scale - 0.5,
            "trailing empty bullet caret_x {caret_x} should be >= leading_space"
        );
    }
}
