use super::{
    platform,
    rich_text::{self, EditorViewOptions},
    UiCommand,
};
use crate::document::{FormatCommand, InlineMarks, LineKind, LinkTarget};
use crate::notebook::{ExportFormat, LabelId, Notebook, NoteId};
use crate::theme::{
    icon_button, icon_menu_button, icon_menu_row, mod_key, FontPreference, FrameScale, Icon,
    Palette, ZoomLevel, ZoomOp, ZoomState,
};
use egui::{Color32, CornerRadius, Id, Pos2, Rect, RichText, Stroke};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditorAction {
    Format(FormatCommand),
    AddLink,
    ImportAttachment,
}

struct EditorActionSpec {
    action: EditorAction,
    icon: Icon,
    label: &'static str,
    shortcut: Option<&'static str>,
    ribbon_group: Option<u8>,
    in_overflow: bool,
    in_selection_bar: bool,
    context_group: Option<u8>,
}

const EDITOR_ACTION_SPECS: &[EditorActionSpec] = &[
    EditorActionSpec {
        action: EditorAction::Format(FormatCommand::Heading1),
        icon: Icon::Heading1,
        label: "Header 1",
        shortcut: None,
        ribbon_group: Some(1),
        in_overflow: false,
        in_selection_bar: true,
        context_group: Some(2),
    },
    EditorActionSpec {
        action: EditorAction::Format(FormatCommand::Heading2),
        icon: Icon::Heading2,
        label: "Header 2",
        shortcut: None,
        ribbon_group: Some(1),
        in_overflow: false,
        in_selection_bar: true,
        context_group: Some(2),
    },
    EditorActionSpec {
        action: EditorAction::Format(FormatCommand::Heading3),
        icon: Icon::Heading3,
        label: "Header 3",
        shortcut: None,
        ribbon_group: Some(1),
        in_overflow: false,
        in_selection_bar: false,
        context_group: Some(2),
    },
    EditorActionSpec {
        action: EditorAction::Format(FormatCommand::Bold),
        icon: Icon::Bold,
        label: "Bold",
        shortcut: Some("B"),
        ribbon_group: Some(2),
        in_overflow: false,
        in_selection_bar: true,
        context_group: Some(1),
    },
    EditorActionSpec {
        action: EditorAction::Format(FormatCommand::Italic),
        icon: Icon::Italic,
        label: "Italic",
        shortcut: Some("I"),
        ribbon_group: Some(2),
        in_overflow: false,
        in_selection_bar: true,
        context_group: Some(1),
    },
    EditorActionSpec {
        action: EditorAction::Format(FormatCommand::Strikethrough),
        icon: Icon::Strikethrough,
        label: "Strikethrough",
        shortcut: None,
        ribbon_group: Some(2),
        in_overflow: false,
        in_selection_bar: true,
        context_group: Some(1),
    },
    EditorActionSpec {
        action: EditorAction::Format(FormatCommand::BulletList),
        icon: Icon::BulletList,
        label: "Bulleted List",
        shortcut: None,
        ribbon_group: Some(3),
        in_overflow: false,
        in_selection_bar: true,
        context_group: Some(3),
    },
    EditorActionSpec {
        action: EditorAction::Format(FormatCommand::NumberedList),
        icon: Icon::NumberedList,
        label: "Numbered List",
        shortcut: None,
        ribbon_group: Some(3),
        in_overflow: false,
        in_selection_bar: false,
        context_group: Some(3),
    },
    EditorActionSpec {
        action: EditorAction::Format(FormatCommand::Checklist),
        icon: Icon::Checkbox,
        label: "Checkboxes",
        shortcut: None,
        ribbon_group: Some(3),
        in_overflow: false,
        in_selection_bar: true,
        context_group: Some(3),
    },
    EditorActionSpec {
        action: EditorAction::Format(FormatCommand::Divider),
        icon: Icon::Divider,
        label: "Section",
        shortcut: None,
        ribbon_group: Some(3),
        in_overflow: false,
        in_selection_bar: false,
        context_group: Some(3),
    },
    EditorActionSpec {
        action: EditorAction::AddLink,
        icon: Icon::Link,
        label: "Add Link",
        shortcut: None,
        ribbon_group: Some(4),
        in_overflow: false,
        in_selection_bar: true,
        context_group: Some(4),
    },
    EditorActionSpec {
        action: EditorAction::ImportAttachment,
        icon: Icon::Attachment,
        label: "Import Attachment",
        shortcut: None,
        ribbon_group: Some(4),
        in_overflow: false,
        in_selection_bar: false,
        context_group: Some(4),
    },
    EditorActionSpec {
        action: EditorAction::Format(FormatCommand::CodeBlock),
        icon: Icon::Code,
        label: "Code Block",
        shortcut: None,
        ribbon_group: None,
        in_overflow: true,
        in_selection_bar: true,
        context_group: Some(1),
    },
    EditorActionSpec {
        action: EditorAction::Format(FormatCommand::Blockquote),
        icon: Icon::Quote,
        label: "Blockquote",
        shortcut: None,
        ribbon_group: None,
        in_overflow: true,
        in_selection_bar: false,
        context_group: Some(3),
    },
];

#[derive(Default)]
struct LinkDialogState {
    open: bool,
    selection: Range<usize>,
    label: String,
    target: String,
    is_image: bool,
}

#[derive(Default)]
pub(super) struct EditorState {
    last_note_id: Option<NoteId>,
    last_selection: Range<usize>,
    pending_marks: InlineMarks,
    pending_restore_selection: Option<Range<usize>>,
    pending_focus_editor: bool,
    link_dialog: LinkDialogState,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct ChromeRibbonState {
    pub is_compact: bool,
    pub mobile_drawer_open: bool,
    pub palette_open: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct EditorFrameOutcome {
    pub body_editor_rect: Option<egui::Rect>,
    pub zoom_controls_rect: Option<egui::Rect>,
    pub body_has_focus: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn show(
    ui: &mut egui::Ui,
    notebook: &mut Notebook,
    state: &mut EditorState,
    zoom: &mut ZoomState,
    default_zoom: ZoomLevel,
    font_preference: FontPreference,
    show_line_numbers: bool,
    show_ribbon: bool,
    overlays_open: bool,
    chrome: ChromeRibbonState,
    palette: &Palette,
    out_cmds: &mut Vec<UiCommand>,
) -> EditorFrameOutcome {
    let Some(sel_id) = notebook.selected_id().cloned() else {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            if chrome.is_compact
                && icon_button(
                    ui,
                    Icon::Sidebar,
                    "Toggle Sidebar",
                    chrome.mobile_drawer_open,
                    palette,
                )
                .clicked()
            {
                out_cmds.push(UiCommand::ToggleMobileDrawer);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let palette_tip = format!("Command Palette ({}+K)", mod_key());
                if icon_button(
                    ui,
                    Icon::CommandPalette,
                    &palette_tip,
                    chrome.palette_open,
                    palette,
                )
                .clicked()
                {
                    out_cmds.push(UiCommand::ToggleCommandPalette);
                }
            });
        });
        show_empty_state(ui, palette, out_cmds);
        return EditorFrameOutcome::default();
    };

    if state.last_note_id.as_ref() != Some(&sel_id) {
        state.last_note_id = Some(sel_id.clone());
        state.last_selection = 0..0;
        state.pending_marks = InlineMarks::NONE;
        state.pending_restore_selection = None;
        state.pending_focus_editor = false;
        state.link_dialog = LinkDialogState::default();
    }

    let sel_format = notebook
        .selected()
        .map(|n| n.body().selection_format_state(state.last_selection.clone()));
    let display_font = notebook
        .selected()
        .map(|n| font_preference.resolve(n.format()))
        .unwrap_or_else(|| font_preference.resolve(crate::notebook::NoteFormat::Markdown));

    let mut pending_action: Option<EditorAction> = None;
    let mut toggle_label: Option<LabelId> = None;
    let mut zoom_controls_rect: Option<egui::Rect> = None;

    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        if chrome.is_compact
            && icon_button(
                ui,
                Icon::Sidebar,
                "Toggle Sidebar",
                chrome.mobile_drawer_open,
                palette,
            )
            .clicked()
        {
            out_cmds.push(UiCommand::ToggleMobileDrawer);
        }

        let ribbon_tip = if show_ribbon {
            "Hide Formatting Ribbon"
        } else {
            "Show Formatting Ribbon"
        };
        if icon_button(ui, Icon::Ribbon, ribbon_tip, show_ribbon, palette).clicked() {
            out_cmds.push(UiCommand::SetShowRibbon(!show_ribbon));
        }

        icon_menu_button(
            ui,
            "editor-tags-menu",
            Icon::Tags,
            "Manage Tags",
            palette,
            |ui| {
                let active_labels: Vec<LabelId> = notebook
                    .selected()
                    .map(|n| n.labels().to_vec())
                    .unwrap_or_default();
                for label in LabelId::ALL {
                    let meta = label.meta();
                    let mut checked = active_labels.contains(&label);
                    let dot_color = Color32::from_rgb(meta.rgb[0], meta.rgb[1], meta.rgb[2]);
                    ui.horizontal(|ui| {
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                        ui.painter().circle_filled(r.center(), 4.0, dot_color);
                        if ui.checkbox(&mut checked, meta.name).changed() {
                            toggle_label = Some(label);
                        }
                    });
                }
            },
        );

        let ln_tip = if show_line_numbers {
            "Hide Line Numbers"
        } else {
            "Show Line Numbers"
        };
        if icon_button(ui, Icon::LineNumbers, ln_tip, show_line_numbers, palette).clicked() {
            out_cmds.push(UiCommand::SetLineNumbers(!show_line_numbers));
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let palette_tip = format!("Command Palette ({}+K)", mod_key());
            if icon_button(
                ui,
                Icon::CommandPalette,
                &palette_tip,
                chrome.palette_open,
                palette,
            )
            .clicked()
            {
                out_cmds.push(UiCommand::ToggleCommandPalette);
            }

            icon_menu_button(
                ui,
                "editor-export-menu",
                Icon::Export,
                "Export Note",
                palette,
                |ui| {
                    for fmt in ExportFormat::ALL {
                        let spec = fmt.spec();
                        if ui.button(spec.filter_name).clicked() {
                            out_cmds.push(UiCommand::ExportNote(sel_id.clone(), fmt));
                            ui.close_menu();
                        }
                    }
                },
            );
        });
    });

    if show_ribbon {
        zoom_controls_rect = Some(show_formatting_ribbon(
            ui,
            zoom,
            default_zoom,
            sel_format,
            state,
            palette,
            &mut pending_action,
        ));
    }

    if let Some(label) = toggle_label {
        notebook.toggle_label(&sel_id, label);
    }

    ui.add_space(4.0);
    ui.separator();
    ui.add_space(6.0);

    let title_resp = show_prose_column(ui, zoom.editor_zoom(), |ui| {
        let resp = notebook
            .edit_selected(|draft| {
                ui.add(
                    egui::TextEdit::singleline(draft.title_mut())
                        .font(rich_text::h1_font_id(zoom.editor_zoom(), display_font))
                        .text_color(rich_text::heading_text_color(palette))
                        .frame(false)
                        .desired_width(f32::INFINITY)
                        .hint_text("Untitled Note"),
                )
            })
            .unwrap();

        if let Some(note) = notebook.selected() {
            if !note.labels().is_empty() {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let badge_font = egui::TextStyle::Small.resolve(ui.style());
                    let pad = egui::vec2(16.0, 4.0);
                    for label in note.labels() {
                        let meta = label.meta();
                        let color = Color32::from_rgb(meta.rgb[0], meta.rgb[1], meta.rgb[2]);
                        let galley = ui.fonts(|f| {
                            f.layout_no_wrap(meta.name.to_owned(), badge_font.clone(), color)
                        });
                        let (rect, _) =
                            ui.allocate_exact_size(galley.size() + pad, egui::Sense::hover());
                        ui.painter().rect(
                            rect,
                            10.0,
                            palette.muted,
                            Stroke::new(1.0_f32, color),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().galley(
                            rect.min + egui::vec2(8.0, 2.0),
                            galley,
                            color,
                        );
                    }
                });
            }
        }
        resp
    });

    if title_resp.lost_focus() {
        let empty = notebook
            .selected()
            .is_some_and(|n| n.title().trim().is_empty());
        if empty {
            notebook.rename_note(&sel_id, "Untitled Note");
        }
    }

    ui.add_space(6.0);

    let view_opts = EditorViewOptions {
        zoom: zoom.editor_zoom(),
        display_font,
        show_line_numbers,
        restore_selection: state.pending_restore_selection.take(),
        focus_editor: std::mem::take(&mut state.pending_focus_editor),
    };

    let outcome = egui::ScrollArea::vertical()
        .id_salt(("editor-scroll", sel_id.as_str()))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            show_prose_column(ui, zoom.editor_zoom(), |ui| {
                let res = notebook.edit_selected(|draft| {
                    rich_text::show_rich_editor(
                        ui,
                        &sel_id,
                        draft.body_mut(),
                        view_opts,
                        palette,
                        &mut state.pending_marks,
                        &mut state.last_selection,
                    )
                });

                if let Some(note) = notebook.selected() {
                    let links = note.body().links();
                    if !links.is_empty() {
                        ui.add_space(12.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("Links & Attachments:")
                                    .small()
                                    .color(palette.muted_foreground),
                            );
                            for (idx, link) in links.iter().enumerate() {
                                let label = link
                                    .target
                                    .as_str()
                                    .rsplit(['/', '\\'])
                                    .next()
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or(link.target.as_str());
                                let prefix = if link.target.is_image() {
                                    "Photo: "
                                } else {
                                    ""
                                };
                                let btn = egui::Button::new(
                                    RichText::new(format!("{prefix}{label}")).small(),
                                )
                                .fill(palette.muted)
                                .stroke(Stroke::new(1.0_f32, palette.border))
                                .corner_radius(6.0);
                                if ui
                                    .add(btn)
                                    .on_hover_text(link.target.as_str())
                                    .clicked()
                                {
                                    out_cmds.push(UiCommand::OpenTarget(link.target.clone()));
                                }
                                let _ = idx;
                            }
                        });
                    }
                }
                res
            })
        })
        .inner;

    if let Some(ref out) = outcome {
        if let Some(ref target) = out.open_link {
            out_cmds.push(UiCommand::OpenTarget(target.clone()));
        }

        out.response.context_menu(|ui| {
            for group in [1u8, 2u8, 3u8, 4u8] {
                if group > 1 {
                    ui.separator();
                }
                for spec in EDITOR_ACTION_SPECS
                    .iter()
                    .filter(|s| s.context_group == Some(group))
                {
                    let is_active =
                        is_action_active(spec.action, sel_format, state.pending_marks);
                    let shortcut_text = spec.shortcut.map(|s| format!("{}+{s}", mod_key()));
                    if icon_menu_row(
                        ui,
                        spec.icon,
                        spec.label,
                        shortcut_text.as_deref(),
                        is_active,
                        palette,
                    )
                    .clicked()
                    {
                        pending_action = Some(spec.action);
                        ui.close_menu();
                    }
                }
            }

            if sel_format.is_some_and(|f| f.has_link) {
                ui.separator();
                if icon_menu_row(ui, Icon::Link, "Remove Link", None, false, palette).clicked() {
                    let sel = state.last_selection.clone();
                    notebook.edit_selected(|draft| {
                        draft.body_mut().remove_link_at(sel);
                    });
                    ui.close_menu();
                }
            }
        });

        let is_dragging_editor = ui
            .ctx()
            .is_being_dragged(rich_text::editor_widget_id(&sel_id));
        if !overlays_open && !state.link_dialog.open && !is_dragging_editor {
            if let Some(sel_rect) = out.selection_screen_rect {
                if !state.last_selection.is_empty() {
                    show_selection_floating_bar(
                        ui.ctx(),
                        sel_rect,
                        sel_format,
                        state.pending_marks,
                        palette,
                        &mut pending_action,
                        state,
                    );
                }
            }
        }
    }

    if let Some(action) = pending_action {
        dispatch_editor_action(action, notebook, state, out_cmds);
    }

    show_link_dialog(ui.ctx(), notebook, state, palette);

    EditorFrameOutcome {
        body_editor_rect: outcome.as_ref().map(|r| r.response.rect),
        zoom_controls_rect,
        body_has_focus: outcome.as_ref().is_some_and(|r| r.response.has_focus()),
    }
}

const ZOOM_CLUSTER_WIDTH: f32 = 120.0;
const ZOOM_SEPARATOR_MARGIN: f32 = 16.0;

fn show_formatting_ribbon(
    ui: &mut egui::Ui,
    zoom: &mut ZoomState,
    default_zoom: ZoomLevel,
    sel_format: Option<crate::document::SelectionFormatState>,
    state: &mut EditorState,
    palette: &Palette,
    pending_action: &mut Option<EditorAction>,
) -> Rect {
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        for group in [1u8, 2u8, 3u8, 4u8] {
            for spec in EDITOR_ACTION_SPECS
                .iter()
                .filter(|s| s.ribbon_group == Some(group))
            {
                let is_active = is_action_active(spec.action, sel_format, state.pending_marks);
                let tip = match spec.shortcut {
                    Some(sc) => format!("{} ({}+{sc})", spec.label, mod_key()),
                    None => spec.label.to_string(),
                };
                if icon_button(ui, spec.icon, &tip, is_active, palette).clicked() {
                    *pending_action = Some(spec.action);
                    state.pending_restore_selection = Some(state.last_selection.clone());
                    state.pending_focus_editor = true;
                }
            }
            ui.separator();
        }

        icon_menu_button(
            ui,
            "editor-more-menu",
            Icon::More,
            "More Formatting",
            palette,
            |ui| {
                for spec in EDITOR_ACTION_SPECS.iter().filter(|s| s.in_overflow) {
                    let is_active =
                        is_action_active(spec.action, sel_format, state.pending_marks);
                    if icon_menu_row(ui, spec.icon, spec.label, None, is_active, palette).clicked()
                    {
                        *pending_action = Some(spec.action);
                        ui.close_menu();
                    }
                }
            },
        );

        let avail_w = ui.available_rect_before_wrap().width();
        if avail_w >= ZOOM_CLUSTER_WIDTH + ZOOM_SEPARATOR_MARGIN {
            ui.separator();
        } else {
            ui.end_row();
        }
        show_zoom_controls(ui, zoom, default_zoom, palette)
    })
    .inner
}

fn show_zoom_controls(
    ui: &mut egui::Ui,
    zoom: &mut ZoomState,
    default_zoom: ZoomLevel,
    palette: &Palette,
) -> Rect {
    let mut union_rect: Option<Rect> = None;
    ui.allocate_ui_with_layout(
        egui::vec2(ZOOM_CLUSTER_WIDTH, 28.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let zoom_out_tip = format!("Zoom Out ({}+-)", mod_key());
            let r_out = icon_button(ui, Icon::ZoomOut, &zoom_out_tip, false, palette);
            if r_out.clicked() {
                zoom.apply_editor_op(ZoomOp::Out, default_zoom);
            }

            let reset_tip = format!("Reset Zoom ({}+0)", mod_key());
            let reset_btn = egui::Button::new(
                RichText::new(zoom.editor_zoom().to_string())
                    .small()
                    .color(palette.muted_foreground),
            )
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .corner_radius(FrameScale::CONTROL.corner_radius())
            .min_size(egui::vec2(48.0, 28.0));
            let r_reset = ui.add(reset_btn).on_hover_text(reset_tip);
            if r_reset.clicked() {
                zoom.apply_editor_op(ZoomOp::Reset, default_zoom);
            }

            let zoom_in_tip = format!("Zoom In ({}++)", mod_key());
            let r_in = icon_button(ui, Icon::ZoomIn, &zoom_in_tip, false, palette);
            if r_in.clicked() {
                zoom.apply_editor_op(ZoomOp::In, default_zoom);
            }

            union_rect = Some(r_out.rect.union(r_reset.rect).union(r_in.rect));
        },
    );
    union_rect.expect("zoom cluster allocates three buttons")
}

fn show_selection_floating_bar(
    ctx: &egui::Context,
    sel_rect: Rect,
    sel_format: Option<crate::document::SelectionFormatState>,
    pending_marks: InlineMarks,
    palette: &Palette,
    pending_action: &mut Option<EditorAction>,
    state: &mut EditorState,
) {
    let screen = ctx.screen_rect();
    let est_w = 320.0;
    let bar_h = 36.0;
    let x = sel_rect
        .min
        .x
        .clamp(screen.min.x + 8.0, (screen.max.x - est_w - 8.0).max(screen.min.x + 8.0));
    let y = if sel_rect.min.y - bar_h - 8.0 >= screen.min.y + 8.0 {
        sel_rect.min.y - bar_h - 8.0
    } else {
        (sel_rect.max.y + 8.0).min(screen.max.y - bar_h - 8.0)
    };

    egui::Area::new(Id::new("editor-selection-floating-bar"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(x, y))
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(palette.popover)
                .stroke(Stroke::new(1.0_f32, palette.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(6, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for spec in EDITOR_ACTION_SPECS.iter().filter(|s| s.in_selection_bar) {
                            let is_active =
                                is_action_active(spec.action, sel_format, pending_marks);
                            if icon_button(ui, spec.icon, spec.label, is_active, palette)
                                .clicked()
                            {
                                *pending_action = Some(spec.action);
                                state.pending_restore_selection =
                                    Some(state.last_selection.clone());
                                state.pending_focus_editor = true;
                            }
                        }
                    });
                });
        });
}

fn dispatch_editor_action(
    action: EditorAction,
    notebook: &mut Notebook,
    state: &mut EditorState,
    out_cmds: &mut Vec<UiCommand>,
) {
    match action {
        EditorAction::Format(cmd) => {
            let sel = state.last_selection.clone();
            notebook.edit_selected(|draft| {
                if !draft.body_mut().apply_format(cmd, sel) {
                    if let Some(flag) = cmd.inline_mark() {
                        state.pending_marks = state.pending_marks.toggled(flag);
                    }
                }
            });
        }
        EditorAction::AddLink => {
            let sel = state.last_selection.clone();
            let selected_text = notebook
                .selected()
                .map(|n| {
                    n.body()
                        .as_str()
                        .chars()
                        .skip(sel.start)
                        .take(sel.end.saturating_sub(sel.start))
                        .collect::<String>()
                })
                .unwrap_or_default();
            state.link_dialog = LinkDialogState {
                open: true,
                selection: sel,
                label: selected_text,
                target: String::new(),
                is_image: false,
            };
        }
        EditorAction::ImportAttachment => {
            if let Some(src_path) = platform::pick_attachment_file() {
                match notebook.import_attachment(&src_path) {
                    Ok(att) => {
                        let sel = state.last_selection.clone();
                        let target = LinkTarget::attachment(att.relative_path, att.is_image);
                        let new_range = notebook
                            .edit_selected(|draft| {
                                draft.body_mut().insert_link(sel, &att.display_name, target)
                            })
                            .unwrap_or(0..0);
                        state.last_selection = new_range.end..new_range.end;
                        state.pending_restore_selection = Some(state.last_selection.clone());
                        state.pending_focus_editor = true;
                    }
                    Err(err) => {
                        out_cmds.push(UiCommand::ShowBanner(format!(
                            "Attachment import failed: {err}"
                        )));
                    }
                }
            }
        }
    }
}

fn show_link_dialog(
    ctx: &egui::Context,
    notebook: &mut Notebook,
    state: &mut EditorState,
    palette: &Palette,
) {
    if !state.link_dialog.open {
        return;
    }

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.link_dialog.open = false;
        return;
    }

    let mut close = false;
    egui::Window::new("Insert Link")
        .id(Id::new("inki-link-modal"))
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .fixed_size([360.0, 0.0])
        .frame(
            egui::Frame::window(&ctx.style())
                .fill(palette.popover)
                .stroke(Stroke::new(1.0_f32, palette.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::same(16)),
        )
        .show(ctx, |ui| {
            ui.label("Label");
            ui.add(
                egui::TextEdit::singleline(&mut state.link_dialog.label)
                    .desired_width(f32::INFINITY)
                    .hint_text("Display text (optional)"),
            );
            ui.add_space(6.0);
            ui.label("URL or File Path");
            ui.add(
                egui::TextEdit::singleline(&mut state.link_dialog.target)
                    .desired_width(f32::INFINITY)
                    .hint_text("https://... or local file/photo path"),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Browse Photo...").clicked() {
                    if let Some(p) = platform::pick_link_file(true) {
                        state.link_dialog.target = p.to_string_lossy().to_string();
                        state.link_dialog.is_image = true;
                        if state.link_dialog.label.trim().is_empty() {
                            if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                                state.link_dialog.label = name.to_string();
                            }
                        }
                    }
                }
                if ui.button("Browse File...").clicked() {
                    if let Some(p) = platform::pick_link_file(false) {
                        state.link_dialog.target = p.to_string_lossy().to_string();
                        if state.link_dialog.label.trim().is_empty() {
                            if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                                state.link_dialog.label = name.to_string();
                            }
                        }
                    }
                }
            });
            ui.add_space(4.0);
            ui.checkbox(&mut state.link_dialog.is_image, "Treat as photo / image");
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let parsed = LinkTarget::parse_user_input(
                        &state.link_dialog.target,
                        state.link_dialog.is_image,
                    );
                    if ui
                        .add_enabled(parsed.is_some(), egui::Button::new("Insert"))
                        .clicked()
                    {
                        if let Some(target) = parsed {
                            let sel = state.link_dialog.selection.clone();
                            let label = state.link_dialog.label.clone();
                            let new_range = notebook
                                .edit_selected(|draft| {
                                    draft.body_mut().insert_link(sel, &label, target)
                                })
                                .unwrap_or(0..0);
                            state.last_selection = new_range.end..new_range.end;
                            state.pending_restore_selection = Some(state.last_selection.clone());
                            state.pending_focus_editor = true;
                            close = true;
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
            });
        });

    if close {
        state.link_dialog.open = false;
    }
}

fn is_action_active(
    action: EditorAction,
    sel_format: Option<crate::document::SelectionFormatState>,
    pending_marks: InlineMarks,
) -> bool {
    match action {
        EditorAction::Format(cmd) => {
            if let Some(flag) = cmd.inline_mark() {
                pending_marks.has(flag) || sel_format.is_some_and(|s| s.marks.has(flag))
            } else {
                let target_kind = match cmd {
                    FormatCommand::Heading1 => {
                        Some(LineKind::Heading(crate::document::HeadingLevel::H1))
                    }
                    FormatCommand::Heading2 => {
                        Some(LineKind::Heading(crate::document::HeadingLevel::H2))
                    }
                    FormatCommand::Heading3 => {
                        Some(LineKind::Heading(crate::document::HeadingLevel::H3))
                    }
                    FormatCommand::Blockquote => Some(LineKind::Blockquote),
                    FormatCommand::BulletList => Some(LineKind::BulletList),
                    FormatCommand::NumberedList => Some(LineKind::NumberedList),
                    FormatCommand::Checklist => Some(LineKind::TaskList { checked: false }),
                    _ => None,
                };
                match (target_kind, sel_format.and_then(|s| s.line_kind)) {
                    (Some(LineKind::TaskList { .. }), Some(LineKind::TaskList { .. })) => true,
                    (Some(a), Some(b)) => a == b,
                    _ => false,
                }
            }
        }
        EditorAction::AddLink => sel_format.is_some_and(|s| s.has_link),
        EditorAction::ImportAttachment => false,
    }
}

fn show_prose_column<R>(
    ui: &mut egui::Ui,
    zoom: ZoomLevel,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let avail = ui.available_rect_before_wrap();
    let width = rich_text::prose_column_width(avail.width(), zoom);
    let rect = Rect::from_min_max(avail.min, Pos2::new(avail.min.x + width, avail.max.y));
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), add_contents)
        .inner
}

fn show_empty_state(ui: &mut egui::Ui, palette: &Palette, out_cmds: &mut Vec<UiCommand>) {
    ui.centered_and_justified(|ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(80.0);
            ui.label(RichText::new("Select or create a note").size(18.0).strong());
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!(
                    "Press {}+N to start a new note, or {}+K for commands.",
                    mod_key(),
                    mod_key()
                ))
                .color(palette.muted_foreground),
            );
            ui.add_space(12.0);
            if ui.button("+ Create Note").clicked() {
                out_cmds.push(UiCommand::NewNote);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::RichDoc;
    use crate::theme::{configure_egui, Appearance, ThemeMode};
    use tempfile::tempdir;

    fn run_editor_frame(
        panel_width: f32,
        panel_height: f32,
        zoom_pct: u16,
        body_md: &str,
    ) -> (Rect, Rect, EditorFrameOutcome) {
        let dir = tempdir().unwrap();
        let mut notebook = Notebook::open(dir.path()).unwrap();
        let (_, doc) = RichDoc::from_markdown(body_md);
        notebook.add_note(Some("Prose Layout Title"), doc, &LabelId::ALL);

        let mut state = EditorState::default();
        let mut zoom = ZoomState::new(ZoomLevel::from_percent_clamped(zoom_pct));
        let palette = Palette::for_mode(ThemeMode::Light);
        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());

        let mut inner_rect = Rect::NOTHING;
        let mut min_rect = Rect::NOTHING;
        let mut outcome = EditorFrameOutcome::default();
        let chrome = ChromeRibbonState {
            is_compact: false,
            mobile_drawer_open: false,
            palette_open: false,
        };

        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(panel_width, panel_height),
            )),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::central_panel(&ctx.style())
                        .fill(palette.background)
                        .inner_margin(egui::Margin::symmetric(16, 10)),
                )
                .show(ctx, |ui| {
                    inner_rect = ui.available_rect_before_wrap();
                    let mut cmds = Vec::new();
                    outcome = show(
                        ui,
                        &mut notebook,
                        &mut state,
                        &mut zoom,
                        ZoomLevel::DEFAULT,
                        FontPreference::Fixed(crate::theme::DisplayFont::Geist),
                        false,
                        false,
                        false,
                        chrome,
                        &palette,
                        &mut cmds,
                    );
                    min_rect = ui.min_rect();
                });
        });

        (inner_rect, min_rect, outcome)
    }

    #[test]
    fn prose_column_caps_body_width_and_stays_left_aligned_across_zooms() {
        for (zoom_pct, expected_w) in [(80, 560.0), (100, 700.0), (150, 1050.0)] {
            let (inner_rect, _min_rect, outcome) = run_editor_frame(
                1400.0,
                800.0,
                zoom_pct,
                "Long prose line that wraps inside the prose column measure cleanly.",
            );
            let body_rect = outcome.body_editor_rect.expect("body editor rect");
            // `TextEdit` response rect excludes its symmetric 4px horizontal margin.
            assert!(
                (body_rect.min.x - (inner_rect.min.x + 4.0)).abs() < 1.0,
                "zoom {zoom_pct}%: body left {} != inner left + 4 ({})",
                body_rect.min.x,
                inner_rect.min.x + 4.0
            );
            assert!(
                (body_rect.width() + 8.0 - expected_w).abs() < 1.5,
                "zoom {zoom_pct}%: expected outer width ~{expected_w}, got {}",
                body_rect.width() + 8.0
            );
        }
    }

    #[test]
    fn prose_column_clamps_to_narrow_panel_and_expands_vertically_in_scroll_area() {
        let (narrow_inner, narrow_min, narrow_out) =
            run_editor_frame(400.0, 600.0, 100, "Narrow pane body text wraps without overflow.");
        let narrow_body = narrow_out.body_editor_rect.expect("narrow body rect");
        assert!(
            narrow_min.max.x <= narrow_inner.max.x + 1.0,
            "narrow content {} overflowed panel {}",
            narrow_min.max.x,
            narrow_inner.max.x
        );
        assert!(
            narrow_body.max.x <= narrow_inner.max.x + 1.0,
            "narrow body {} overflowed panel {}",
            narrow_body.max.x,
            narrow_inner.max.x
        );
        assert!(
            (narrow_body.min.x - (narrow_inner.min.x + 4.0)).abs() < 1.0,
            "narrow body left {} != panel left + 4 ({})",
            narrow_body.min.x,
            narrow_inner.min.x + 4.0
        );

        let tall_md = (0..50)
            .map(|i| format!("Line {i} of tall document"))
            .collect::<Vec<_>>()
            .join("\n");
        let (_, _, tall_out) = run_editor_frame(1200.0, 400.0, 100, &tall_md);
        let tall_body = tall_out.body_editor_rect.expect("tall body rect");
        assert!(tall_body.height() > 400.0);
        assert!(tall_body.width() + 8.0 <= 700.5);
    }
}
