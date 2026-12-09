use super::{
    attachments::{self, PhotoCache},
    platform::{self, ClipboardContent, ClipboardPort, SystemClipboard},
    rich_text::{self, EditorLayoutCache, EditorViewOptions},
    UiCommand,
};
use crate::document::{FormatCommand, InlineMarks, LineKind, LinkInsert, LinkTarget};
use crate::notebook::{ExportFormat, ImportedAttachment, NoteId, Notebook};
use crate::theme::{
    context_menu_frame, icon_button, icon_menu_button, icon_menu_row, icon_menu_row_compact,
    mod_key, primary_button, rounded_checkbox, title_family, FontPreference, FrameScale, Icon,
    ModalTransition, PageTransition, Palette, ZoomLevel, ZoomOp, ZoomState,
};
use egui::{Color32, CornerRadius, Id, Pos2, Rect, RichText, Stroke};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditorAction {
    Format(FormatCommand),
    AddLink,
    ImportAttachment,
    Paste,
    Undo,
    Redo,
}

#[derive(Debug, Clone, Copy)]
struct ShortcutSpec {
    label: &'static str,
    key: egui::Key,
}

struct EditorActionSpec {
    action: EditorAction,
    icon: Icon,
    label: &'static str,
    shortcut: Option<ShortcutSpec>,
    ribbon_group: Option<u8>,
    in_overflow: bool,
    in_selection_bar: bool,
    context_group: Option<u8>,
}

const EDITOR_ACTION_SPECS: &[EditorActionSpec] = &[
    EditorActionSpec {
        action: EditorAction::Undo,
        icon: Icon::Undo,
        label: "Undo",
        shortcut: Some(ShortcutSpec {
            label: "Z",
            key: egui::Key::Z,
        }),
        ribbon_group: None,
        in_overflow: false,
        in_selection_bar: false,
        context_group: None,
    },
    EditorActionSpec {
        action: EditorAction::Redo,
        icon: Icon::Redo,
        label: "Redo",
        shortcut: Some(ShortcutSpec {
            label: "Y",
            key: egui::Key::Y,
        }),
        ribbon_group: None,
        in_overflow: false,
        in_selection_bar: false,
        context_group: None,
    },
    EditorActionSpec {
        action: EditorAction::Paste,
        icon: Icon::Paste,
        label: "Paste",
        shortcut: Some(ShortcutSpec {
            label: "V",
            key: egui::Key::V,
        }),
        ribbon_group: None,
        in_overflow: false,
        in_selection_bar: false,
        context_group: Some(0),
    },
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
        shortcut: Some(ShortcutSpec {
            label: "B",
            key: egui::Key::B,
        }),
        ribbon_group: Some(2),
        in_overflow: false,
        in_selection_bar: true,
        context_group: Some(1),
    },
    EditorActionSpec {
        action: EditorAction::Format(FormatCommand::Italic),
        icon: Icon::Italic,
        label: "Italic",
        shortcut: Some(ShortcutSpec {
            label: "I",
            key: egui::Key::I,
        }),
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
struct EditorContextMenuState {
    open: bool,
    anchor_pos: Pos2,
    sel_rect: Option<Rect>,
    menu_rect: Option<Rect>,
}

#[derive(Default)]
struct FloatingChromeState {
    quick_bar_rect: Option<Rect>,
    ribbon_rect: Option<Rect>,
    ribbon_overflow_rect: Option<Rect>,
}

pub(super) struct EditorState {
    last_note_id: Option<NoteId>,
    last_selection: Range<usize>,
    pending_marks: InlineMarks,
    pending_restore_selection: Option<Range<usize>>,
    pending_focus_editor: bool,
    link_dialog: LinkDialogState,
    context_menu: EditorContextMenuState,
    floating: FloatingChromeState,
    pub(super) photo_cache: PhotoCache,
    layout_cache: EditorLayoutCache,
    clipboard: Box<dyn ClipboardPort>,
    command_was_down: bool,
    paste_handled_on_press: bool,
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            last_note_id: None,
            last_selection: 0..0,
            pending_marks: InlineMarks::NONE,
            pending_restore_selection: None,
            pending_focus_editor: false,
            link_dialog: LinkDialogState::default(),
            context_menu: EditorContextMenuState::default(),
            floating: FloatingChromeState::default(),
            photo_cache: PhotoCache::default(),
            layout_cache: EditorLayoutCache::default(),
            clipboard: Box::new(SystemClipboard),
            command_was_down: false,
            paste_handled_on_press: false,
        }
    }
}

impl EditorState {
    fn commit_selection(&mut self, range: Range<usize>, clear_marks: bool) {
        self.last_selection = range.clone();
        self.pending_restore_selection = Some(range);
        self.pending_focus_editor = true;
        if clear_marks {
            self.pending_marks = InlineMarks::NONE;
        }
    }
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
    pub ribbon_rect: Option<egui::Rect>,
    pub quick_bar_rect: Option<egui::Rect>,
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
    ribbon_mode: platform::RibbonMode,
    overlays_open: bool,
    chrome: ChromeRibbonState,
    palette: &Palette,
    out_cmds: &mut Vec<UiCommand>,
) -> EditorFrameOutcome {
    state.photo_cache.sync_notebook(ui.ctx(), notebook);
    state.layout_cache.sync_notebook(notebook);

    let note_area_rect = ui.available_rect_before_wrap();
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
        let mut dummy_action = None;
        let quick_rect = show_quick_actions_bar(
            ui.ctx(),
            note_area_rect,
            !overlays_open && !state.link_dialog.open,
            false,
            false,
            false,
            palette,
            &mut dummy_action,
        );
        state.floating.quick_bar_rect = Some(quick_rect);
        return EditorFrameOutcome {
            quick_bar_rect: Some(quick_rect),
            ..Default::default()
        };
    };

    if state.last_note_id.as_ref() != Some(&sel_id) {
        state.last_note_id = Some(sel_id.clone());
        state.last_selection = 0..0;
        state.pending_marks = InlineMarks::NONE;
        state.pending_restore_selection = None;
        state.pending_focus_editor = false;
        state.link_dialog = LinkDialogState::default();
        state.context_menu = EditorContextMenuState::default();
    }

    let sel_format = notebook.selected().map(|n| {
        n.body()
            .selection_format_state(state.last_selection.clone())
    });
    let display_font = notebook
        .selected()
        .map(|n| font_preference.resolve(n.format()))
        .unwrap_or_else(|| font_preference.resolve(crate::notebook::NoteFormat::Markdown));

    let mut pending_action: Option<EditorAction> = None;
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

            let export_resp = icon_menu_button(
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
            #[cfg(test)]
            ui.ctx().memory_mut(|m| {
                m.data
                    .insert_temp(egui::Id::new("debug-export-menu-rect"), export_resp.rect);
            });
            #[cfg(not(test))]
            let _ = export_resp;
        });
    });

    ui.add_space(4.0);
    ui.separator();
    ui.add_space(6.0);

    let page = PageTransition::begin(ui.ctx(), Id::new("editor-page-anim"), &sel_id);
    let (_title_resp, outcome) = ui
        .scope(|ui| {
            page.apply_opacity(ui);
            let dy = page.slide_y(6.0);
            if dy > 0.0 {
                ui.add_space(dy);
            }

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
                            for label_id in note.labels() {
                                let Some(meta) = notebook.label(label_id) else {
                                    continue;
                                };
                                let color =
                                    Color32::from_rgb(meta.rgb[0], meta.rgb[1], meta.rgb[2]);
                                let galley = ui.fonts(|f| {
                                    f.layout_no_wrap(meta.name.clone(), badge_font.clone(), color)
                                });
                                let (rect, _) = ui
                                    .allocate_exact_size(galley.size() + pad, egui::Sense::hover());
                                ui.painter().rect(
                                    rect,
                                    10.0,
                                    palette.muted,
                                    Stroke::new(1.0_f32, color),
                                    egui::StrokeKind::Inside,
                                );
                                ui.painter()
                                    .galley(rect.min + egui::vec2(8.0, 2.0), galley, color);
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

            if !overlays_open && !state.link_dialog.open {
                let edit_id = rich_text::editor_widget_id(&sel_id);
                handle_editor_shortcuts_and_paste(ui.ctx(), edit_id, notebook, state, out_cmds);
                handle_dropped_files(ui, notebook, state, palette, out_cmds);
            }

            let autoformat_markdown = notebook
                .selected()
                .is_some_and(|n| n.format().is_markdown());
            let view_opts = EditorViewOptions {
                zoom: zoom.editor_zoom(),
                display_font,
                show_line_numbers,
                autoformat_markdown,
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
                                &mut state.layout_cache,
                            )
                        });

                        attachments::show_attachments_section(
                            ui,
                            &sel_id,
                            notebook,
                            &mut state.photo_cache,
                            zoom.editor_zoom(),
                            palette,
                            out_cmds,
                        );
                        ui.add_space(56.0);
                        res
                    })
                })
                .inner;

            (title_resp, outcome)
        })
        .inner;

    if let Some(ref out) = outcome {
        if let Some(ref target) = out.open_link {
            out_cmds.push(UiCommand::OpenTarget(target.clone()));
        }

        if out.secondary_clicked && !overlays_open && !state.link_dialog.open {
            let anchor_pos = ui
                .ctx()
                .input(|i| i.pointer.interact_pos())
                .unwrap_or_else(|| out.response.rect.center());
            state.context_menu = EditorContextMenuState {
                open: true,
                anchor_pos,
                sel_rect: (!state.last_selection.is_empty())
                    .then_some(out.selection_screen_rect)
                    .flatten(),
                menu_rect: None,
            };
        } else if overlays_open || state.link_dialog.open {
            state.context_menu.open = false;
        }

        if state.context_menu.open {
            show_editor_context_menu(
                ui.ctx(),
                notebook,
                state,
                sel_format,
                palette,
                &mut pending_action,
            );
        }

        let is_dragging_editor = ui
            .ctx()
            .is_being_dragged(rich_text::editor_widget_id(&sel_id));
        let context_menu_active = state.context_menu.open
            || ui.input(|i| {
                i.pointer.button_pressed(egui::PointerButton::Secondary)
                    || i.pointer.button_down(egui::PointerButton::Secondary)
            });
        if !overlays_open && !state.link_dialog.open && !is_dragging_editor && !context_menu_active
        {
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

    let floating_interactive = !overlays_open && !state.link_dialog.open;
    let can_undo = notebook.selected().is_some_and(|n| n.body().can_undo());
    let can_redo = notebook.selected().is_some_and(|n| n.body().can_redo());

    let quick_bar_rect = show_quick_actions_bar(
        ui.ctx(),
        note_area_rect,
        floating_interactive,
        can_undo,
        can_redo,
        true,
        palette,
        &mut pending_action,
    );
    state.floating.quick_bar_rect = Some(quick_bar_rect);

    let dock_half_w = 220.0_f32;
    let dock_rect = Rect::from_min_max(
        Pos2::new(
            (note_area_rect.center().x - dock_half_w).max(note_area_rect.min.x),
            (note_area_rect.max.y - 56.0).max(note_area_rect.min.y),
        ),
        Pos2::new(
            (note_area_rect.center().x + dock_half_w).min(note_area_rect.max.x),
            note_area_rect.max.y,
        ),
    );
    let mut hover_zone = state
        .floating
        .ribbon_rect
        .map_or(dock_rect, |r| dock_rect.union(r.expand(8.0)));
    if let Some(overflow_rect) = state.floating.ribbon_overflow_rect {
        hover_zone = hover_zone.union(overflow_rect.expand(8.0));
    }
    let pointer_in_zone = floating_interactive
        && ui.ctx().input(|i| {
            i.pointer
                .hover_pos()
                .is_some_and(|p| hover_zone.contains(p))
        });
    let ribbon_visible = ribbon_mode.is_visible(pointer_in_zone);

    if let Some(transition) = ModalTransition::begin(
        ui.ctx(),
        Id::new("editor-floating-ribbon-anim"),
        ribbon_visible,
    ) {
        let min_x = state
            .floating
            .quick_bar_rect
            .map_or(note_area_rect.min.x + 12.0, |r| r.max.x + 8.0);
        let right_edge = (note_area_rect.max.x - 12.0).max(min_x + 160.0);
        let max_w = (right_edge - min_x).max(160.0);
        let half_prev_w = state.floating.ribbon_rect.map_or(0.0, |r| r.width() * 0.5);
        let center_x = note_area_rect
            .center()
            .x
            .clamp(min_x + half_prev_w, right_edge - half_prev_w);
        let anim_y = note_area_rect.max.y - 12.0 + transition.slide_y(8.0);

        let ribbon_area = egui::Area::new(Id::new("editor-floating-ribbon"))
            .order(egui::Order::Middle)
            .interactable(floating_interactive && transition.interactive)
            .fixed_pos(Pos2::new(center_x, anim_y))
            .pivot(egui::Align2::CENTER_BOTTOM)
            .show(ui.ctx(), |ui| {
                ui.set_max_width(max_w);
                transition.apply_fade_opacity(ui);
                let frosted_fill = palette.popover.gamma_multiply(0.90);
                let frosted_stroke = Stroke::new(1.0_f32, palette.border.gamma_multiply(0.90));
                transition
                    .frame(floating_panel_frame(palette), frosted_fill, frosted_stroke)
                    .show(ui, |ui| {
                        show_formatting_ribbon(
                            ui,
                            zoom,
                            default_zoom,
                            ribbon_mode,
                            sel_format,
                            ribbon_mode == platform::RibbonMode::OnHover && !pointer_in_zone,
                            state,
                            palette,
                            &mut pending_action,
                            out_cmds,
                        )
                    })
                    .inner
            });
        if transition.interactive {
            zoom_controls_rect = Some(ribbon_area.inner);
        }
        state.floating.ribbon_rect = Some(ribbon_area.response.rect);
    } else {
        state.floating.ribbon_rect = None;
        if state.floating.ribbon_overflow_rect.take().is_some() {
            ui.memory_mut(|m| m.close_popup());
        }
    }

    if let Some(action) = pending_action {
        dispatch_editor_action(action, notebook, state, out_cmds);
    }

    show_link_dialog(ui.ctx(), notebook, state, palette);

    EditorFrameOutcome {
        body_editor_rect: outcome.as_ref().map(|r| r.response.rect),
        zoom_controls_rect,
        ribbon_rect: state.floating.ribbon_rect.filter(|_| ribbon_visible),
        quick_bar_rect: state.floating.quick_bar_rect,
        body_has_focus: outcome.as_ref().is_some_and(|r| r.response.has_focus()),
    }
}

#[allow(clippy::too_many_arguments)]
fn show_quick_actions_bar(
    ctx: &egui::Context,
    note_area_rect: Rect,
    interactive: bool,
    can_undo: bool,
    can_redo: bool,
    can_paste: bool,
    palette: &Palette,
    pending_action: &mut Option<EditorAction>,
) -> Rect {
    egui::Area::new(Id::new("editor-bottom-left-actions"))
        .order(egui::Order::Middle)
        .interactable(interactive)
        .fixed_pos(Pos2::new(
            note_area_rect.min.x + 12.0,
            note_area_rect.max.y - 12.0,
        ))
        .pivot(egui::Align2::LEFT_BOTTOM)
        .show(ctx, |ui| {
            floating_panel_frame(palette).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let undo_tip = format!("Undo ({}+Z)", mod_key());
                    ui.add_enabled_ui(can_undo, |ui| {
                        if icon_button(ui, Icon::Undo, &undo_tip, false, palette).clicked() {
                            *pending_action = Some(EditorAction::Undo);
                        }
                    });
                    let redo_tip = format!("Redo ({}+Y)", mod_key());
                    ui.add_enabled_ui(can_redo, |ui| {
                        if icon_button(ui, Icon::Redo, &redo_tip, false, palette).clicked() {
                            *pending_action = Some(EditorAction::Redo);
                        }
                    });
                    let paste_tip = format!("Paste ({}+V)", mod_key());
                    ui.add_enabled_ui(can_paste, |ui| {
                        if icon_button(ui, Icon::Paste, &paste_tip, false, palette).clicked() {
                            *pending_action = Some(EditorAction::Paste);
                        }
                    });
                });
            });
        })
        .response
        .rect
}

fn floating_panel_frame(palette: &Palette) -> egui::Frame {
    egui::Frame::NONE
        .fill(palette.popover.gamma_multiply(0.90))
        .stroke(Stroke::new(1.0_f32, palette.border.gamma_multiply(0.90)))
        .corner_radius(FrameScale::SURFACE.corner_radius())
        .inner_margin(egui::Margin::symmetric(8, 5))
}

const ZOOM_CLUSTER_WIDTH: f32 = 120.0;
const ZOOM_SEPARATOR_MARGIN: f32 = 16.0;

#[allow(clippy::too_many_arguments)]
fn show_formatting_ribbon(
    ui: &mut egui::Ui,
    zoom: &mut ZoomState,
    default_zoom: ZoomLevel,
    ribbon_mode: platform::RibbonMode,
    sel_format: Option<crate::document::SelectionFormatState>,
    dismiss_overflow: bool,
    state: &mut EditorState,
    palette: &Palette,
    pending_action: &mut Option<EditorAction>,
    out_cmds: &mut Vec<UiCommand>,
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
                    Some(sc) => format!("{} ({}+{})", spec.label, mod_key(), sc.label),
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

        state.floating.ribbon_overflow_rect = None;
        icon_menu_button(
            ui,
            "editor-more-menu",
            Icon::More,
            "More Formatting",
            palette,
            |ui| {
                if dismiss_overflow {
                    ui.close_menu();
                    return;
                }
                let mut clicked_any = false;
                for spec in EDITOR_ACTION_SPECS.iter().filter(|s| s.in_overflow) {
                    let is_active = is_action_active(spec.action, sel_format, state.pending_marks);
                    if icon_menu_row(ui, spec.icon, spec.label, None, is_active, palette).clicked()
                    {
                        *pending_action = Some(spec.action);
                        ui.close_menu();
                        clicked_any = true;
                    }
                }
                if !clicked_any {
                    state.floating.ribbon_overflow_rect = Some(ui.min_rect());
                }
            },
        );

        let avail_w = ui.available_rect_before_wrap().width();
        if avail_w >= ZOOM_CLUSTER_WIDTH + ZOOM_SEPARATOR_MARGIN {
            ui.separator();
        } else {
            ui.end_row();
        }
        let zoom_rect = show_zoom_controls(ui, zoom, default_zoom, palette);
        ui.separator();
        icon_menu_button(
            ui,
            "editor-ribbon-mode-menu",
            Icon::ChevronDown,
            "Formatting ribbon",
            palette,
            |ui| {
                if dismiss_overflow {
                    ui.close_menu();
                    return;
                }
                let mut clicked_any = false;
                for mode in platform::RibbonMode::ALL {
                    if icon_menu_row(
                        ui,
                        Icon::Ribbon,
                        mode.label(),
                        None,
                        mode == ribbon_mode,
                        palette,
                    )
                    .clicked()
                    {
                        out_cmds.push(UiCommand::SetRibbonMode(mode));
                        ui.close_menu();
                        clicked_any = true;
                    }
                }
                if !clicked_any {
                    state.floating.ribbon_overflow_rect = Some(ui.min_rect());
                }
            },
        );
        zoom_rect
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

fn show_editor_context_menu(
    ctx: &egui::Context,
    notebook: &mut Notebook,
    state: &mut EditorState,
    sel_format: Option<crate::document::SelectionFormatState>,
    palette: &Palette,
    pending_action: &mut Option<EditorAction>,
) {
    let menu_id = Id::new("editor-context-menu");
    let screen = ctx.screen_rect();
    let est_w = 198.0;
    let est_h = state
        .context_menu
        .menu_rect
        .map(|r| r.height())
        .unwrap_or(370.0);
    let margin = 10.0;

    let clamped_x = state.context_menu.anchor_pos.x.clamp(
        screen.min.x + 8.0,
        (screen.max.x - est_w - 8.0).max(screen.min.x + 8.0),
    );
    let max_y = (screen.max.y - est_h - 8.0).max(screen.min.y + 8.0);
    let (x, y) = if let Some(sel_rect) = state.context_menu.sel_rect {
        let below = sel_rect.max.y + margin;
        if below + est_h <= screen.max.y - 8.0 {
            (clamped_x, below)
        } else {
            let above = sel_rect.min.y - est_h - margin;
            if above >= screen.min.y + 8.0 {
                (clamped_x, above)
            } else {
                let beside_x = if sel_rect.max.x + margin + est_w <= screen.max.x - 8.0 {
                    sel_rect.max.x + margin
                } else if sel_rect.min.x - margin - est_w >= screen.min.x + 8.0 {
                    sel_rect.min.x - margin - est_w
                } else {
                    clamped_x
                };
                (beside_x, sel_rect.min.y.clamp(screen.min.y + 8.0, max_y))
            }
        }
    } else {
        (
            clamped_x,
            (state.context_menu.anchor_pos.y + 6.0).clamp(screen.min.y + 8.0, max_y),
        )
    };

    let area_resp = egui::Area::new(menu_id)
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(x, y))
        .show(ctx, |ui| {
            ui.set_max_width(est_w);
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 1.0);
            context_menu_frame(palette).show(ui, |ui| {
                ui.set_width(184.0);
                for group in [0u8, 1u8, 2u8, 3u8, 4u8] {
                    if group > 0 {
                        ui.add_space(2.0);
                        ui.separator();
                        ui.add_space(2.0);
                    }
                    for spec in EDITOR_ACTION_SPECS
                        .iter()
                        .filter(|s| s.context_group == Some(group))
                    {
                        let is_active =
                            is_action_active(spec.action, sel_format, state.pending_marks);
                        let shortcut_text =
                            spec.shortcut.map(|s| format!("{}+{}", mod_key(), s.label));
                        if icon_menu_row_compact(
                            ui,
                            spec.icon,
                            spec.label,
                            shortcut_text.as_deref(),
                            is_active,
                            palette,
                        )
                        .clicked()
                        {
                            *pending_action = Some(spec.action);
                            state.context_menu.open = false;
                        }
                    }
                }

                if sel_format.is_some_and(|f| f.has_link) {
                    ui.add_space(2.0);
                    ui.separator();
                    ui.add_space(2.0);
                    if icon_menu_row_compact(ui, Icon::Link, "Remove Link", None, false, palette)
                        .clicked()
                    {
                        let sel = state.last_selection.clone();
                        notebook.edit_selected(|draft| {
                            draft.body_mut().remove_link_at(sel);
                        });
                        state.context_menu.open = false;
                    }
                }
            });
        });

    state.context_menu.menu_rect = Some(area_resp.response.rect);

    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let clicked_outside = ctx.input(|i| {
        (i.pointer.primary_pressed() || i.pointer.secondary_pressed())
            && i.pointer
                .interact_pos()
                .is_some_and(|p| !area_resp.response.rect.contains(p))
    });
    if escape || clicked_outside {
        state.context_menu.open = false;
    }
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
    let x = sel_rect.min.x.clamp(
        screen.min.x + 8.0,
        (screen.max.x - est_w - 8.0).max(screen.min.x + 8.0),
    );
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
                            if icon_button(ui, spec.icon, spec.label, is_active, palette).clicked()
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
            state.pending_focus_editor = false;
            state.pending_restore_selection = None;
        }
        EditorAction::ImportAttachment => {
            if let Some(src_path) = platform::pick_attachment_file() {
                import_attachment_from_path(notebook, state, &src_path, out_cmds);
            }
        }
        EditorAction::Paste => match state.clipboard.read() {
            Ok(Some(content)) => apply_clipboard_content(notebook, state, content, out_cmds),
            Ok(None) => {}
            Err(err) => out_cmds.push(UiCommand::ShowBanner(format!(
                "Clipboard read failed: {err}"
            ))),
        },
        EditorAction::Undo => {
            if let Some(Some(pos)) = notebook.edit_selected(|draft| draft.body_mut().undo()) {
                state.commit_selection(pos..pos, true);
            }
        }
        EditorAction::Redo => {
            if let Some(Some(pos)) = notebook.edit_selected(|draft| draft.body_mut().redo()) {
                state.commit_selection(pos..pos, true);
            }
        }
    }
}

fn insert_imported_attachments(
    notebook: &mut Notebook,
    state: &mut EditorState,
    attachments: Vec<ImportedAttachment>,
) {
    if attachments.is_empty() {
        return;
    }
    let items: Vec<LinkInsert> = attachments
        .into_iter()
        .map(|att| LinkInsert {
            label: att.display_name,
            target: LinkTarget::attachment(att.relative_path, att.is_image),
        })
        .collect();
    let sel = state.last_selection.clone();
    let new_range = notebook
        .edit_selected(|draft| draft.body_mut().insert_links(sel, &items, " "))
        .unwrap_or(0..0);
    state.commit_selection(new_range.end..new_range.end, true);
}

fn import_attachment_from_path(
    notebook: &mut Notebook,
    state: &mut EditorState,
    src_path: &std::path::Path,
    out_cmds: &mut Vec<UiCommand>,
) {
    match notebook.import_attachment(src_path) {
        Ok(att) => insert_imported_attachments(notebook, state, vec![att]),
        Err(err) => {
            out_cmds.push(UiCommand::ShowBanner(format!(
                "Attachment import failed: {err}"
            )));
        }
    }
}

fn apply_clipboard_content(
    notebook: &mut Notebook,
    state: &mut EditorState,
    content: ClipboardContent,
    out_cmds: &mut Vec<UiCommand>,
) {
    match content {
        ClipboardContent::Text(text) => {
            if text.is_empty() {
                let sel = state.last_selection.clone();
                state.commit_selection(sel, false);
                return;
            }
            let sel = state.last_selection.clone();
            let marks = state.pending_marks;
            let new_range = notebook
                .edit_selected(|draft| draft.body_mut().replace_range_with_text(sel, &text, marks))
                .unwrap_or(0..0);
            state.commit_selection(new_range, true);
        }
        ClipboardContent::Image {
            width,
            height,
            rgba,
        } => match platform::encode_rgba_to_png(width, height, &rgba)
            .and_then(|png| notebook.import_attachment_bytes("pasted-image.png", &png))
        {
            Ok(att) => insert_imported_attachments(notebook, state, vec![att]),
            Err(err) => {
                out_cmds.push(UiCommand::ShowBanner(format!(
                    "Clipboard image paste failed: {err}"
                )));
            }
        },
        ClipboardContent::Files(paths) => {
            let mut imported = Vec::with_capacity(paths.len());
            let mut failures = Vec::new();
            for path in paths {
                match notebook.import_attachment(&path) {
                    Ok(att) => imported.push(att),
                    Err(err) => failures.push(format!("{}: {err}", path.display())),
                }
            }
            insert_imported_attachments(notebook, state, imported);
            if !failures.is_empty() {
                out_cmds.push(UiCommand::ShowBanner(format!(
                    "Attachment import failed: {}",
                    failures.join("; ")
                )));
            }
        }
    }
}

fn handle_editor_shortcuts_and_paste(
    ctx: &egui::Context,
    edit_id: Id,
    notebook: &mut Notebook,
    state: &mut EditorState,
    out_cmds: &mut Vec<UiCommand>,
) -> bool {
    let cmd_now = ctx.input(|i| i.modifiers.command);
    if !ctx.memory(|m| m.has_focus(edit_id)) {
        state.command_was_down = cmd_now;
        state.paste_handled_on_press = false;
        return false;
    }

    for spec in EDITOR_ACTION_SPECS {
        let Some(sc) = spec.shortcut else {
            continue;
        };
        if ctx.input(|i| i.modifiers.command && i.key_pressed(sc.key)) {
            if spec.action == EditorAction::Paste {
                state.paste_handled_on_press = true;
                match state.clipboard.read() {
                    Ok(Some(content)) => {
                        ctx.input_mut(|i| {
                            i.consume_key(egui::Modifiers::COMMAND, egui::Key::V);
                            i.events.retain(|e| !matches!(e, egui::Event::Paste(_)));
                        });
                        apply_clipboard_content(notebook, state, content, out_cmds);
                        state.command_was_down = cmd_now;
                        return true;
                    }
                    Ok(None) => {
                        state.command_was_down = cmd_now;
                        return false;
                    }
                    Err(err) => {
                        ctx.input_mut(|i| {
                            i.consume_key(egui::Modifiers::COMMAND, egui::Key::V);
                            i.events.retain(|e| !matches!(e, egui::Event::Paste(_)));
                        });
                        out_cmds.push(UiCommand::ShowBanner(format!(
                            "Clipboard read failed: {err}"
                        )));
                        state.command_was_down = cmd_now;
                        return true;
                    }
                }
            } else {
                ctx.input_mut(|i| {
                    i.consume_key(egui::Modifiers::COMMAND, sc.key);
                });
                dispatch_editor_action(spec.action, notebook, state, out_cmds);
                state.command_was_down = cmd_now;
                return true;
            }
        }
    }

    let pasted_text = ctx.input_mut(|i| {
        let mut found: Option<String> = None;
        i.events.retain(|e| {
            if let egui::Event::Paste(text) = e {
                if found.is_none() {
                    found = Some(text.clone());
                }
                false
            } else {
                true
            }
        });
        found
    });
    if let Some(text) = pasted_text {
        state.paste_handled_on_press = true;
        let content = match state.clipboard.read() {
            Ok(Some(c @ (ClipboardContent::Files(_) | ClipboardContent::Image { .. }))) => c,
            _ => ClipboardContent::Text(text),
        };
        apply_clipboard_content(notebook, state, content, out_cmds);
        state.command_was_down = cmd_now;
        return true;
    }

    // `egui-winit` intercepts `Cmd/Ctrl+V` on key-down and emits nothing when the clipboard
    // holds non-text data (images or files); catch the corresponding `Key::V` release here.
    if ctx.input(|i| i.key_released(egui::Key::V)) {
        let already_handled = std::mem::take(&mut state.paste_handled_on_press);
        if !already_handled && (cmd_now || state.command_was_down) {
            state.command_was_down = cmd_now;
            match state.clipboard.read() {
                Ok(Some(content)) => {
                    apply_clipboard_content(notebook, state, content, out_cmds);
                    return true;
                }
                Ok(None) => return false,
                Err(err) => {
                    out_cmds.push(UiCommand::ShowBanner(format!(
                        "Clipboard read failed: {err}"
                    )));
                    return true;
                }
            }
        }
    }

    state.command_was_down = cmd_now;
    false
}

fn handle_dropped_files(
    ui: &mut egui::Ui,
    notebook: &mut Notebook,
    state: &mut EditorState,
    palette: &Palette,
    out_cmds: &mut Vec<UiCommand>,
) {
    let is_hovering = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
    if is_hovering {
        let rect = ui.max_rect().shrink(8.0);
        egui::Area::new(Id::new("editor-drop-overlay"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .show(ui.ctx(), |ui| {
                egui::Frame::NONE
                    .fill(palette.popover.gamma_multiply(0.92))
                    .stroke(Stroke::new(2.0_f32, palette.accent))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(18, 12))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("Drop photo or file to attach")
                                .strong()
                                .color(palette.foreground),
                        );
                    });
            });
    }

    let dropped = ui.ctx().input(|i| i.raw.dropped_files.clone());
    if dropped.is_empty() {
        return;
    }

    let mut imported = Vec::with_capacity(dropped.len());
    let mut failures = Vec::new();
    for file in dropped {
        if let Some(path) = file.path {
            if !path.is_file() {
                failures.push(format!("{}: not a file", path.display()));
                continue;
            }
            match notebook.import_attachment(&path) {
                Ok(att) => imported.push(att),
                Err(err) => failures.push(format!("{}: {err}", path.display())),
            }
        } else if let Some(bytes) = file.bytes {
            let name = if file.name.trim().is_empty() {
                "dropped-attachment"
            } else {
                file.name.as_str()
            };
            match notebook.import_attachment_bytes(name, &bytes) {
                Ok(att) => imported.push(att),
                Err(err) => failures.push(format!("{name}: {err}")),
            }
        }
    }

    insert_imported_attachments(notebook, state, imported);
    if !failures.is_empty() {
        out_cmds.push(UiCommand::ShowBanner(format!(
            "Drop attachment failed: {}",
            failures.join("; ")
        )));
    }
}

fn show_link_dialog(
    ctx: &egui::Context,
    notebook: &mut Notebook,
    state: &mut EditorState,
    palette: &Palette,
) {
    let Some(transition) =
        ModalTransition::begin(ctx, Id::new("link-dialog-anim"), state.link_dialog.open)
    else {
        return;
    };

    if transition.interactive && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.link_dialog.open = false;
        return;
    }

    let mut close = false;
    let base_frame = egui::Frame::window(&ctx.style())
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(16));
    egui::Window::new("Insert Link")
        .id(Id::new("inki-link-modal"))
        .title_bar(false)
        .order(egui::Order::Foreground)
        .interactable(transition.interactive)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, transition.slide_y(8.0)])
        .fixed_size([360.0, 0.0])
        .frame(transition.frame(
            base_frame,
            palette.popover,
            Stroke::new(1.0_f32, palette.border),
        ))
        .show(ctx, |ui| {
            transition.apply_content_opacity(ui);
            ModalTransition::show_header(ui, "Insert Link");
            ui.label("Label");
            ui.add(
                crate::theme::text_input(&mut state.link_dialog.label)
                    .desired_width(f32::INFINITY)
                    .hint_text("Display text (optional)"),
            );
            ui.add_space(6.0);
            ui.label("URL or File Path");
            ui.add(
                crate::theme::text_input(&mut state.link_dialog.target)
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
            rounded_checkbox(
                ui,
                &mut state.link_dialog.is_image,
                "Treat as photo / image",
                palette,
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let parsed = LinkTarget::parse_user_input(
                        &state.link_dialog.target,
                        state.link_dialog.is_image,
                    );
                    if ui
                        .add_enabled_ui(parsed.is_some(), |ui| {
                            primary_button(ui, "Insert", palette)
                        })
                        .inner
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
        EditorAction::ImportAttachment
        | EditorAction::Paste
        | EditorAction::Undo
        | EditorAction::Redo => false,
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
            ui.label(
                RichText::new("Select or create a note")
                    .size(18.0)
                    .family(title_family()),
            );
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
            if primary_button(ui, "+ Create Note", palette).clicked() {
                out_cmds.push(UiCommand::NewNote);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::RichDoc;
    use crate::notebook::default_labels;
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
        let all_label_ids: Vec<_> = default_labels().into_iter().map(|l| l.id).collect();
        notebook.add_note(Some("Prose Layout Title"), doc, &all_label_ids);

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
                        platform::RibbonMode::Off,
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
        let (narrow_inner, narrow_min, narrow_out) = run_editor_frame(
            400.0,
            600.0,
            100,
            "Narrow pane body text wraps without overflow.",
        );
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

    struct MockClipboard {
        next: Result<Option<ClipboardContent>, String>,
    }

    impl MockClipboard {
        fn empty() -> Self {
            Self { next: Ok(None) }
        }

        fn with_content(content: ClipboardContent) -> Self {
            Self {
                next: Ok(Some(content)),
            }
        }
    }

    impl ClipboardPort for MockClipboard {
        fn read(&mut self) -> Result<Option<ClipboardContent>, String> {
            self.next.clone()
        }
    }

    struct TestEditorHarness {
        _dir: tempfile::TempDir,
        notebook: Notebook,
        state: EditorState,
        zoom: ZoomState,
        palette: Palette,
        ctx: egui::Context,
        ribbon_mode: platform::RibbonMode,
    }

    impl TestEditorHarness {
        fn new(body_md: &str) -> Self {
            let dir = tempdir().unwrap();
            let mut notebook = Notebook::open(dir.path()).unwrap();
            let (_, doc) = RichDoc::from_markdown(body_md);
            let all_label_ids: Vec<_> = default_labels().into_iter().map(|l| l.id).collect();
            notebook.add_note(Some("Ribbon Test Note"), doc, &all_label_ids);
            let ctx = egui::Context::default();
            configure_egui(&ctx, Appearance::default());
            ctx.enable_accesskit();
            let state = EditorState {
                clipboard: Box::new(MockClipboard::empty()),
                ..Default::default()
            };
            let mut harness = Self {
                _dir: dir,
                notebook,
                state,
                zoom: ZoomState::new(ZoomLevel::DEFAULT),
                palette: Palette::for_mode(ThemeMode::Light),
                ctx,
                ribbon_mode: platform::RibbonMode::AlwaysShow,
            };
            harness.run_frame(vec![]);
            harness
        }

        fn set_clipboard(&mut self, content: ClipboardContent) {
            self.state.clipboard = Box::new(MockClipboard::with_content(content));
        }

        fn right_click_body_editor(&mut self) {
            let (_, _) = self.run_frame(vec![]);
            let sel_id = self.notebook.selected_id().unwrap().clone();
            let edit_id = rich_text::editor_widget_id(&sel_id);
            let pos = self
                .ctx
                .read_response(edit_id)
                .map(|r| r.rect.center())
                .unwrap_or(Pos2::new(200.0, 260.0));
            let _ = self.run_frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
            let _ = self.run_frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }

        fn run_frame(&mut self, events: Vec<egui::Event>) -> (egui::FullOutput, Vec<UiCommand>) {
            let mut cmds = Vec::new();
            let chrome = ChromeRibbonState {
                is_compact: false,
                mobile_drawer_open: false,
                palette_open: false,
            };
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 800.0))),
                focused: true,
                events,
                ..Default::default()
            };
            let full = self.ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    show(
                        ui,
                        &mut self.notebook,
                        &mut self.state,
                        &mut self.zoom,
                        ZoomLevel::DEFAULT,
                        FontPreference::Fixed(crate::theme::DisplayFont::Geist),
                        false,
                        self.ribbon_mode,
                        false,
                        chrome,
                        &self.palette,
                        &mut cmds,
                    );
                });
            });
            (full, cmds)
        }

        fn find_node_center(output: &egui::FullOutput, name_substr: &str) -> Pos2 {
            let update = output
                .platform_output
                .accesskit_update
                .as_ref()
                .expect("accesskit update enabled");
            let mut fallback: Option<Pos2> = None;
            for (_id, node) in &update.nodes {
                let exact = node.label() == Some(name_substr);
                let matches_label = node.label().is_some_and(|l| l.contains(name_substr));
                let matches_desc = node.description().is_some_and(|d| d.contains(name_substr));
                if exact || matches_label || matches_desc {
                    if let Some(bounds) = node.bounds() {
                        let center = Pos2::new(
                            ((bounds.x0 + bounds.x1) * 0.5) as f32,
                            ((bounds.y0 + bounds.y1) * 0.5) as f32,
                        );
                        if exact {
                            return center;
                        }
                        if fallback.is_none() {
                            fallback = Some(center);
                        }
                    }
                }
            }
            let labels: Vec<String> = update
                .nodes
                .iter()
                .filter_map(|(_, n)| n.label().map(|s| s.to_string()))
                .collect();
            fallback.unwrap_or_else(|| {
                panic!("could not find accesskit node matching {name_substr:?}; labels={labels:?}")
            })
        }

        fn click_at(&mut self, pos: Pos2) -> Vec<UiCommand> {
            let (_, cmds1) = self.run_frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
            let (_, cmds2) = self.run_frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
            let (mut cmds1, _) = (cmds1, ());
            cmds1.extend(cmds2);
            cmds1
        }

        fn click_button(&mut self, name_substr: &str) -> Vec<UiCommand> {
            let (out, _) = self.run_frame(vec![]);
            let pos = Self::find_node_center(&out, name_substr);
            self.click_at(pos)
        }

        fn select_range(&mut self, range: Range<usize>) {
            let sel_id = self.notebook.selected_id().unwrap().clone();
            let edit_id = rich_text::editor_widget_id(&sel_id);
            self.state.last_selection = range.clone();
            self.state.pending_restore_selection = Some(range.clone());
            self.state.pending_focus_editor = true;
            self.run_frame(vec![]);
            let focused_after_1 = self.ctx.memory(|m| m.has_focus(edit_id));
            self.run_frame(vec![]);
            let focused_after_2 = self.ctx.memory(|m| m.has_focus(edit_id));
            assert_eq!(
                self.state.last_selection, range,
                "select_range must persist across frames (focused1={focused_after_1}, focused2={focused_after_2})"
            );
        }
    }

    #[test]
    fn ribbon_formatting_buttons_apply_marks_and_block_styles() {
        let mut h = TestEditorHarness::new("hello world");
        h.select_range(0..5);
        h.click_button("Bold");

        let note = h.notebook.selected().unwrap();
        let fmt = note.body().selection_format_state(0..5);
        assert!(
            fmt.marks.has(InlineMarks::BOLD),
            "Bold button should apply bold mark"
        );

        h.select_range(0..5);
        h.click_button("Header 1");
        let fmt = h
            .notebook
            .selected()
            .unwrap()
            .body()
            .selection_format_state(0..5);
        assert_eq!(
            fmt.line_kind,
            Some(LineKind::Heading(crate::document::HeadingLevel::H1))
        );

        h.select_range(0..0);
        h.click_button("Italic");
        assert!(
            h.state.pending_marks.has(InlineMarks::ITALIC),
            "Italic on empty selection should toggle pending mark"
        );

        h.select_range(6..11);
        h.click_button("Bulleted List");
        let fmt = h
            .notebook
            .selected()
            .unwrap()
            .body()
            .selection_format_state(6..11);
        assert_eq!(fmt.line_kind, Some(LineKind::BulletList));
    }

    #[test]
    fn ribbon_zoom_controls_update_editor_zoom() {
        let mut h = TestEditorHarness::new("zoom test");
        assert_eq!(h.zoom.editor_zoom(), ZoomLevel::DEFAULT);

        h.click_button("Zoom In");
        assert!(h.zoom.editor_zoom().percent() > ZoomLevel::DEFAULT.percent());

        h.click_button("110%");
        assert_eq!(h.zoom.editor_zoom(), ZoomLevel::DEFAULT);

        h.click_button("Zoom Out");
        assert!(h.zoom.editor_zoom().percent() < ZoomLevel::DEFAULT.percent());
    }

    #[test]
    fn ribbon_add_link_opens_modal_keeps_modal_focus_and_inserts_link() {
        let mut h = TestEditorHarness::new("visit docs here");
        h.select_range(6..10); // "docs"
        h.click_button("Add Link");

        assert!(h.state.link_dialog.open, "Add Link should open link dialog");
        assert_eq!(h.state.link_dialog.label, "docs");
        assert!(
            !h.state.pending_focus_editor,
            "Add Link must not steal focus back to body editor while modal is open"
        );

        h.state.link_dialog.target = "https://example.com".to_string();
        let cmds = h.click_button("Insert");
        assert!(cmds.is_empty());
        assert!(!h.state.link_dialog.open, "Insert should close link dialog");

        let note = h.notebook.selected().unwrap();
        let links = note.body().links();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target.as_str(), "https://example.com");

        // Clicking the rendered link pill at the bottom emits OpenTarget.
        let open_cmds = h.click_button("example.com");
        assert!(matches!(
            open_cmds.as_slice(),
            [UiCommand::OpenTarget(t)] if t.as_str() == "https://example.com"
        ));
    }

    #[test]
    fn ribbon_import_attachment_stores_file_and_inserts_link() {
        let mut h = TestEditorHarness::new("notes: ");
        h.state.last_selection = 7..7;

        let src_dir = tempdir().unwrap();
        let img_path = src_dir.path().join("diagram.png");
        std::fs::write(&img_path, b"fake-png-bytes").unwrap();

        let mut cmds = Vec::new();
        import_attachment_from_path(&mut h.notebook, &mut h.state, &img_path, &mut cmds);
        assert!(cmds.is_empty());

        let note = h.notebook.selected().unwrap();
        let links = note.body().links();
        assert_eq!(links.len(), 1);
        assert_eq!(
            links[0].target.kind(),
            crate::document::LinkKind::Attachment
        );
        assert!(links[0].target.is_image());
        assert!(note.body().as_str().contains("diagram.png"));
        let stored = h.notebook.resolve_target_path(&links[0].target).unwrap();
        assert!(stored.exists(), "imported attachment must exist on disk");

        // Missing file emits ShowBanner error.
        let missing = src_dir.path().join("does-not-exist.pdf");
        import_attachment_from_path(&mut h.notebook, &mut h.state, &missing, &mut cmds);
        assert!(matches!(
            cmds.as_slice(),
            [UiCommand::ShowBanner(msg)] if msg.contains("Attachment import failed")
        ));
    }

    #[test]
    fn paste_image_from_clipboard_saves_png_attachment_and_inserts_link() {
        let mut h = TestEditorHarness::new("see screenshot:");
        let end = h.notebook.selected().unwrap().body().char_len();
        h.select_range(end..end);
        h.set_clipboard(ClipboardContent::Image {
            width: 2,
            height: 2,
            rgba: vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ],
        });

        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 800.0))),
            focused: true,
            modifiers: egui::Modifiers::COMMAND,
            events: vec![egui::Event::Key {
                key: egui::Key::V,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }],
            ..Default::default()
        };
        let mut cmds = Vec::new();
        let chrome = ChromeRibbonState {
            is_compact: false,
            mobile_drawer_open: false,
            palette_open: false,
        };
        let _ = h.ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                show(
                    ui,
                    &mut h.notebook,
                    &mut h.state,
                    &mut h.zoom,
                    ZoomLevel::DEFAULT,
                    FontPreference::Fixed(crate::theme::DisplayFont::Geist),
                    false,
                    h.ribbon_mode,
                    false,
                    chrome,
                    &h.palette,
                    &mut cmds,
                );
            });
        });

        assert!(cmds.is_empty());
        let note = h.notebook.selected().unwrap();
        let links = note.body().links();
        assert_eq!(links.len(), 1);
        assert_eq!(
            links[0].target.kind(),
            crate::document::LinkKind::Attachment
        );
        assert!(links[0].target.is_image());

        let stored = h.notebook.resolve_target_path(&links[0].target).unwrap();
        let saved_bytes = std::fs::read(&stored).unwrap();
        assert!(
            saved_bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            "pasted clipboard image must be saved as valid PNG"
        );
    }

    #[test]
    fn paste_files_from_clipboard_imports_attachments_and_reverts_in_one_undo() {
        let mut h = TestEditorHarness::new("files:");
        let end = h.notebook.selected().unwrap().body().char_len();
        h.select_range(end..end);

        let src_dir = tempdir().unwrap();
        let img_path = src_dir.path().join("shot.png");
        let doc_path = src_dir.path().join("report.pdf");
        let png = platform::encode_rgba_to_png(2, 2, &[255; 16]).unwrap();
        std::fs::write(&img_path, png).unwrap();
        std::fs::write(&doc_path, b"%PDF-1.4 test").unwrap();

        h.set_clipboard(ClipboardContent::Files(vec![img_path, doc_path]));
        h.right_click_body_editor();
        let cmds = h.click_button("Paste");
        assert!(cmds.is_empty());

        let note = h.notebook.selected().unwrap();
        let links = note.body().links();
        assert_eq!(links.len(), 2);
        assert!(links[0].target.is_image());
        assert!(!links[1].target.is_image());
        assert!(note.body().as_str().contains("shot.png report.pdf"));

        // A single undo reverts both pasted files and the separator.
        let undone = h.notebook.edit_selected(|draft| draft.body_mut().undo());
        assert!(undone.flatten().is_some());
        let note_after = h.notebook.selected().unwrap();
        assert_eq!(note_after.body().as_str(), "files:");
        assert!(note_after.body().links().is_empty());
    }

    #[test]
    fn paste_text_replaces_selection_in_one_undo_step() {
        let mut h = TestEditorHarness::new("hello old world");
        h.select_range(6..9); // "old"
        h.set_clipboard(ClipboardContent::Text("new".to_string()));

        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 800.0))),
            focused: true,
            modifiers: egui::Modifiers::COMMAND,
            events: vec![egui::Event::Key {
                key: egui::Key::V,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }],
            ..Default::default()
        };
        let mut cmds = Vec::new();
        let chrome = ChromeRibbonState {
            is_compact: false,
            mobile_drawer_open: false,
            palette_open: false,
        };
        let _ = h.ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                show(
                    ui,
                    &mut h.notebook,
                    &mut h.state,
                    &mut h.zoom,
                    ZoomLevel::DEFAULT,
                    FontPreference::Fixed(crate::theme::DisplayFont::Geist),
                    false,
                    h.ribbon_mode,
                    false,
                    chrome,
                    &h.palette,
                    &mut cmds,
                );
            });
        });

        assert!(cmds.is_empty());
        assert_eq!(
            h.notebook.selected().unwrap().body().as_str(),
            "hello new world"
        );
        h.notebook.edit_selected(|draft| draft.body_mut().undo());
        assert_eq!(
            h.notebook.selected().unwrap().body().as_str(),
            "hello old world"
        );
    }

    #[test]
    fn photo_attachments_render_in_prose_column_cache_failures_and_evict_on_note_switch() {
        let mut h = TestEditorHarness::new("gallery:");
        let end = h.notebook.selected().unwrap().body().char_len();
        h.select_range(end..end);

        let src_dir = tempdir().unwrap();
        let img_path = src_dir.path().join("photo.png");
        let png = platform::encode_rgba_to_png(4, 2, &[200; 32]).unwrap();
        std::fs::write(&img_path, png).unwrap();

        let mut cmds = Vec::new();
        import_attachment_from_path(&mut h.notebook, &mut h.state, &img_path, &mut cmds);
        assert!(cmds.is_empty());

        // Clicking the rendered photo card emits OpenTarget and caches texture (1 load attempt).
        let open_cmds = h.click_button("photo.png");
        assert!(matches!(
            open_cmds.as_slice(),
            [UiCommand::OpenTarget(t)] if t.is_image()
        ));
        assert_eq!(h.state.photo_cache.len(), 1);
        assert_eq!(h.state.photo_cache.load_attempts(), 1);

        // Subsequent frames hit cache without re-reading disk.
        h.run_frame(vec![]);
        assert_eq!(h.state.photo_cache.load_attempts(), 1);

        // Missing file caches Failed once, then Retry reloads once file is restored.
        let missing_target = LinkTarget::attachment("attachments/missing.png".to_string(), true);
        h.notebook.edit_selected(|draft| {
            draft
                .body_mut()
                .insert_link(0..0, "missing.png", missing_target.clone());
        });
        h.run_frame(vec![]);
        assert!(h.state.photo_cache.is_failed(&missing_target));
        let attempts_before_retry = h.state.photo_cache.load_attempts();
        h.run_frame(vec![]);
        assert_eq!(
            h.state.photo_cache.load_attempts(),
            attempts_before_retry,
            "failed photo must be negative-cached across frames"
        );

        let missing_disk = h.notebook.resolve_target_path(&missing_target).unwrap();
        std::fs::write(
            &missing_disk,
            platform::encode_rgba_to_png(2, 2, &[100; 16]).unwrap(),
        )
        .unwrap();
        h.click_button("Retry");
        h.run_frame(vec![]);
        assert!(!h.state.photo_cache.is_failed(&missing_target));

        // Switching to another unlocked note retains warm textures for instant switch-back;
        // deleting the note evicts its textures via `Notebook::visibility_epoch()`.
        let first_note_id = h.notebook.selected_id().cloned().unwrap();
        h.notebook
            .add_note(Some("Second Note"), RichDoc::empty(), &[]);
        h.run_frame(vec![]);
        assert_eq!(h.state.photo_cache.len(), 2);
        assert!(h.notebook.delete_note(&first_note_id));
        h.run_frame(vec![]);
        assert!(h.state.photo_cache.is_empty());
    }

    #[test]
    fn fit_photo_size_preserves_aspect_ratio_and_zoom_bounds() {
        let s1 = attachments::fit_photo_size([400, 200], 600.0, 380.0, 1.0);
        assert_eq!(s1, egui::vec2(400.0, 200.0));

        let s2 = attachments::fit_photo_size([1600, 800], 600.0, 380.0, 1.0);
        assert!((s2.x - 600.0).abs() < 0.01);
        assert!((s2.y - 300.0).abs() < 0.01);

        let s3 = attachments::fit_photo_size([200, 200], 600.0, 500.0, 1.5);
        assert_eq!(s3, egui::vec2(300.0, 300.0));
    }

    #[test]
    fn paste_image_on_key_v_release_when_winit_swallows_press() {
        let mut h = TestEditorHarness::new("shot:");
        let end = h.notebook.selected().unwrap().body().char_len();
        h.select_range(end..end);
        h.set_clipboard(ClipboardContent::Image {
            width: 2,
            height: 2,
            rgba: vec![255; 16],
        });

        let chrome = ChromeRibbonState {
            is_compact: false,
            mobile_drawer_open: false,
            palette_open: false,
        };
        let mut run_with_raw = |modifiers: egui::Modifiers, events: Vec<egui::Event>| {
            let mut cmds = Vec::new();
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 800.0))),
                focused: true,
                modifiers,
                events,
                ..Default::default()
            };
            let _ = h.ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    show(
                        ui,
                        &mut h.notebook,
                        &mut h.state,
                        &mut h.zoom,
                        ZoomLevel::DEFAULT,
                        FontPreference::Fixed(crate::theme::DisplayFont::Geist),
                        false,
                        h.ribbon_mode,
                        false,
                        chrome,
                        &h.palette,
                        &mut cmds,
                    );
                });
            });
            cmds
        };

        // Frame 1: Ctrl/Cmd held while egui-winit swallows Key::V press.
        let cmds1 = run_with_raw(egui::Modifiers::COMMAND, vec![]);
        assert!(cmds1.is_empty());

        // Frame 2: Key::V release arrives (even if Cmd was released slightly earlier).
        let cmds2 = run_with_raw(
            egui::Modifiers::NONE,
            vec![egui::Event::Key {
                key: egui::Key::V,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(cmds2.is_empty());
        let links = h.notebook.selected().unwrap().body().links();
        assert_eq!(links.len(), 1);
        assert!(links[0].target.is_image());
    }

    #[test]
    fn paste_event_prefers_clipboard_image_over_fallback_text() {
        let mut h = TestEditorHarness::new("img:");
        let end = h.notebook.selected().unwrap().body().char_len();
        h.select_range(end..end);
        h.set_clipboard(ClipboardContent::Image {
            width: 2,
            height: 2,
            rgba: vec![200; 16],
        });

        let (_, cmds) = h.run_frame(vec![egui::Event::Paste("fallback.png".to_string())]);
        assert!(cmds.is_empty());
        let note = h.notebook.selected().unwrap();
        assert_eq!(note.body().links().len(), 1);
        assert!(note.body().links()[0].target.is_image());
        assert!(!note.body().as_str().contains("fallback.png"));
    }

    #[test]
    fn drag_and_drop_photo_attachments_imports_displays_and_undoes_in_one_step() {
        let mut h = TestEditorHarness::new("dropped:");
        let end = h.notebook.selected().unwrap().body().char_len();
        h.select_range(end..end);

        let src_dir = tempdir().unwrap();
        let p1 = src_dir.path().join("one.png");
        let p2 = src_dir.path().join("two.png");
        let png = platform::encode_rgba_to_png(4, 4, &[180; 64]).unwrap();
        std::fs::write(&p1, &png).unwrap();
        std::fs::write(&p2, &png).unwrap();

        let chrome = ChromeRibbonState {
            is_compact: false,
            mobile_drawer_open: false,
            palette_open: false,
        };

        // Hover frame renders drop overlay cleanly.
        let hover_raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 800.0))),
            focused: true,
            hovered_files: vec![egui::HoveredFile {
                path: Some(p1.clone()),
                mime: String::new(),
            }],
            ..Default::default()
        };
        let _ = h.ctx.run(hover_raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut cmds = Vec::new();
                show(
                    ui,
                    &mut h.notebook,
                    &mut h.state,
                    &mut h.zoom,
                    ZoomLevel::DEFAULT,
                    FontPreference::Fixed(crate::theme::DisplayFont::Geist),
                    false,
                    h.ribbon_mode,
                    false,
                    chrome,
                    &h.palette,
                    &mut cmds,
                );
            });
        });

        // Drop frame imports both photos, caches textures, and displays photo cards.
        let drop_raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 800.0))),
            focused: true,
            dropped_files: vec![
                egui::DroppedFile {
                    path: Some(p1),
                    ..Default::default()
                },
                egui::DroppedFile {
                    path: Some(p2),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let mut drop_cmds = Vec::new();
        let _ = h.ctx.run(drop_raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                show(
                    ui,
                    &mut h.notebook,
                    &mut h.state,
                    &mut h.zoom,
                    ZoomLevel::DEFAULT,
                    FontPreference::Fixed(crate::theme::DisplayFont::Geist),
                    false,
                    h.ribbon_mode,
                    false,
                    chrome,
                    &h.palette,
                    &mut drop_cmds,
                );
            });
        });
        assert!(drop_cmds.is_empty());
        assert_eq!(h.notebook.selected().unwrap().body().links().len(), 2);
        assert_eq!(h.state.photo_cache.len(), 2);

        // Single undo removes both dropped photos.
        h.notebook.edit_selected(|draft| draft.body_mut().undo());
        assert_eq!(h.notebook.selected().unwrap().body().as_str(), "dropped:");
        assert!(h.notebook.selected().unwrap().body().links().is_empty());
    }

    #[test]
    fn right_click_preserves_highlighted_selection() {
        let mut h = TestEditorHarness::new("Hello world from inki");
        h.select_range(0..5);
        assert_eq!(h.state.last_selection, 0..5);

        let sel_id = h.notebook.selected_id().unwrap().clone();
        let edit_id = rich_text::editor_widget_id(&sel_id);
        let pos = h
            .ctx
            .read_response(edit_id)
            .map(|r| r.rect.center())
            .unwrap();

        let sel_bg = h.ctx.style().visuals.selection.bg_fill;
        let count_sel_verts = |full: &egui::FullOutput| -> usize {
            let mut matching_verts = 0usize;
            for cs in &full.shapes {
                fn visit(s: &egui::Shape, fill: egui::Color32, mv: &mut usize) {
                    match s {
                        egui::Shape::Text(t) => {
                            for row in &t.galley.rows {
                                *mv += row
                                    .visuals
                                    .mesh
                                    .vertices
                                    .iter()
                                    .filter(|v| v.color == fill)
                                    .count();
                            }
                        }
                        egui::Shape::Vec(v) => {
                            for x in v {
                                visit(x, fill, mv);
                            }
                        }
                        _ => {}
                    }
                }
                visit(&cs.shape, sel_bg, &mut matching_verts);
            }
            matching_verts
        };
        let count_bold_nodes = |full: &egui::FullOutput| -> usize {
            full.platform_output
                .accesskit_update
                .as_ref()
                .map(|u| {
                    u.nodes
                        .iter()
                        .filter(|(_, n)| n.label() == Some("Bold"))
                        .count()
                })
                .unwrap_or(0)
        };
        let caret_color = h.ctx.style().visuals.text_cursor.stroke.color;
        let find_caret_x = |full: &egui::FullOutput| -> Option<f32> {
            fn visit(s: &egui::Shape, color: egui::Color32) -> Option<f32> {
                match s {
                    egui::Shape::LineSegment { points, stroke }
                        if stroke.color == color && (points[0].x - points[1].x).abs() < 0.01 =>
                    {
                        Some(points[0].x)
                    }
                    egui::Shape::Vec(v) => v.iter().find_map(|x| visit(x, color)),
                    _ => None,
                }
            }
            full.shapes
                .iter()
                .find_map(|cs| visit(&cs.shape, caret_color))
        };
        let (full_f0, _) = h.run_frame(vec![]);
        let caret_x_f0 = find_caret_x(&full_f0).expect("caret should be painted on frame 0");
        assert_eq!(count_sel_verts(&full_f0), 4);
        assert_eq!(count_bold_nodes(&full_f0), 1);

        // Frame 1: Secondary press
        let (full_f1, _) = h.run_frame(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        let stored_f1 = egui::TextEdit::load_state(&h.ctx, edit_id)
            .and_then(|s| s.cursor.char_range())
            .map(|cr| {
                let [a, b] = cr.sorted();
                a.index..b.index
            });
        assert_eq!(h.state.last_selection, 0..5);
        assert_eq!(stored_f1, Some(0..5));
        assert_eq!(
            count_sel_verts(&full_f1),
            4,
            "selection highlight should remain painted on secondary press frame"
        );
        assert_eq!(
            find_caret_x(&full_f1),
            Some(caret_x_f0),
            "caret should not jump on secondary press frame"
        );
        assert_eq!(
            count_bold_nodes(&full_f1),
            0,
            "floating selection bar should hide on right-click press"
        );

        // Frame 1b: Mouse jitters slightly while secondary button is still held
        let moved_pos = pos + egui::vec2(2.0, 0.0);
        let (full_f1b, _) = h.run_frame(vec![egui::Event::PointerMoved(moved_pos)]);
        let stored_f1b = egui::TextEdit::load_state(&h.ctx, edit_id)
            .and_then(|s| s.cursor.char_range())
            .map(|cr| {
                let [a, b] = cr.sorted();
                a.index..b.index
            });
        assert_eq!(h.state.last_selection, 0..5);
        assert_eq!(stored_f1b, Some(0..5));
        assert_eq!(
            find_caret_x(&full_f1b),
            Some(caret_x_f0),
            "caret should not jump while secondary button is held"
        );
        assert_eq!(
            count_sel_verts(&full_f1b),
            4,
            "selection highlight should remain painted while right-click is held"
        );
        assert_eq!(count_bold_nodes(&full_f1b), 0);

        // Frame 2: Secondary release (opens context menu)
        let (full_f2, _) = h.run_frame(vec![
            egui::Event::PointerMoved(moved_pos),
            egui::Event::PointerButton {
                pos: moved_pos,
                button: egui::PointerButton::Secondary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        let stored_f2 = egui::TextEdit::load_state(&h.ctx, edit_id)
            .and_then(|s| s.cursor.char_range())
            .map(|cr| {
                let [a, b] = cr.sorted();
                a.index..b.index
            });
        assert_eq!(h.state.last_selection, 0..5);
        assert_eq!(stored_f2, Some(0..5));
        assert_eq!(
            find_caret_x(&full_f2),
            Some(caret_x_f0),
            "caret should remain at original position when context menu opens"
        );
        assert_eq!(
            count_sel_verts(&full_f2),
            4,
            "selection highlight should remain painted when context menu opens"
        );
        assert_eq!(
            count_bold_nodes(&full_f2),
            1,
            "only the context menu Bold item should be shown, not the floating bar"
        );

        // Frame 3: Idle frame while context menu is open
        let (full_f3, _) = h.run_frame(vec![]);
        let stored_f3 = egui::TextEdit::load_state(&h.ctx, edit_id)
            .and_then(|s| s.cursor.char_range())
            .map(|cr| {
                let [a, b] = cr.sorted();
                a.index..b.index
            });
        assert_eq!(
            count_sel_verts(&full_f3),
            4,
            "selection highlight should remain painted while context menu is open"
        );
        assert_eq!(count_bold_nodes(&full_f3), 1);

        // Verify context menu is compact and has a clear margin from the highlighted text.
        let menu_rect = h
            .state
            .context_menu
            .menu_rect
            .expect("editor context menu should record its bounds");
        assert!(
            menu_rect.width() <= 220.0,
            "context menu too wide: {}",
            menu_rect.width()
        );
        assert!(
            menu_rect.height() <= 420.0,
            "context menu too tall: {}",
            menu_rect.height()
        );
        let sel_rect = h
            .state
            .context_menu
            .sel_rect
            .expect("selection screen rect should be captured when context menu opens");
        let gap = (menu_rect.min.y - sel_rect.max.y).max(sel_rect.min.y - menu_rect.max.y);
        assert!(
            !menu_rect.intersects(sel_rect) && gap >= 8.0,
            "context menu {:?} should have >= 8px margin from highlighted text {:?} (gap={})",
            menu_rect,
            sel_rect,
            gap
        );

        assert_eq!(
            h.state.last_selection,
            0..5,
            "last_selection was reset on right click"
        );
        assert_eq!(
            stored_f3,
            Some(0..5),
            "TextEdit cursor range was reset on right click"
        );

        let _ = h.click_button("Bold");
        let note = h.notebook.selected().unwrap();
        assert_eq!(note.body().to_markdown(), "**Hello** world from inki");
    }

    #[test]
    fn context_menu_does_not_cover_selection_when_vertical_space_is_tight() {
        let mut h = TestEditorHarness::new("Line 1\nLine 2\nLine 3\nLine 4\nLine 5\nLine 6\nLine 7\nLine 8\nTarget word here\nLine 10\nLine 11");
        let target_start = h
            .notebook
            .selected()
            .unwrap()
            .body()
            .as_str()
            .find("Target")
            .unwrap();
        h.select_range(target_start..target_start + 6);

        let sel_id = h.notebook.selected_id().unwrap().clone();
        let edit_id = rich_text::editor_widget_id(&sel_id);

        let run_short = |h: &mut TestEditorHarness, events: Vec<egui::Event>| {
            let mut cmds = Vec::new();
            let chrome = ChromeRibbonState {
                is_compact: false,
                mobile_drawer_open: false,
                palette_open: false,
            };
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 560.0))),
                focused: true,
                events,
                ..Default::default()
            };
            let _ = h.ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    show(
                        ui,
                        &mut h.notebook,
                        &mut h.state,
                        &mut h.zoom,
                        ZoomLevel::DEFAULT,
                        FontPreference::Fixed(crate::theme::DisplayFont::Geist),
                        false,
                        h.ribbon_mode,
                        false,
                        chrome,
                        &h.palette,
                        &mut cmds,
                    );
                });
            });
        };

        run_short(&mut h, vec![]);
        let pos = h
            .ctx
            .read_response(edit_id)
            .map(|r| Pos2::new(r.interact_rect.min.x + 20.0, r.interact_rect.center().y))
            .unwrap();

        run_short(
            &mut h,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        run_short(
            &mut h,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        run_short(&mut h, vec![]);

        let menu_rect = h.state.context_menu.menu_rect.expect("context menu open");
        let sel_rect = h.state.context_menu.sel_rect.expect("sel_rect captured");
        assert!(
            !menu_rect.intersects(sel_rect),
            "context menu {:?} covers highlighted text {:?}",
            menu_rect,
            sel_rect
        );
    }

    #[test]
    fn editor_context_menu_paints_centered_shadow_behind_menu_rect() {
        let mut h = TestEditorHarness::new("Hello world");
        h.right_click_body_editor();
        let menu_rect = h.state.context_menu.menu_rect.expect("context menu open");
        let (full, _) = h.run_frame(vec![]);

        fn collect_rect_shapes<'a>(
            shape: &'a egui::Shape,
            out: &mut Vec<&'a egui::epaint::RectShape>,
        ) {
            match shape {
                egui::Shape::Rect(r) => out.push(r),
                egui::Shape::Vec(v) => {
                    for s in v {
                        collect_rect_shapes(s, out);
                    }
                }
                _ => {}
            }
        }

        let mut rects = Vec::new();
        for clipped in &full.shapes {
            collect_rect_shapes(&clipped.shape, &mut rects);
        }

        let centered_shadow = rects.iter().find(|r| {
            r.blur_width > 0.0
                && r.fill.a() > 0
                && (r.rect.center() - menu_rect.center()).length() < 0.05
                && r.rect.width() >= menu_rect.width()
                && r.rect.height() >= menu_rect.height()
        });
        assert!(
            centered_shadow.is_some(),
            "expected centered shadow RectShape around menu_rect {:?}, got {:?}",
            menu_rect,
            rects
                .iter()
                .filter(|r| r.blur_width > 0.0)
                .map(|r| (r.rect, r.blur_width, r.fill.a()))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn export_button_lives_in_header_bar_and_opens_export_menu() {
        let mut h = TestEditorHarness::new("Hello export");
        let sel_id = h.notebook.selected_id().unwrap().clone();

        let _ = h.run_frame(vec![]);
        let export_rect = h
            .ctx
            .memory(|m| {
                m.data
                    .get_temp::<Rect>(egui::Id::new("debug-export-menu-rect"))
            })
            .expect("debug-export-menu-rect should be recorded in header bar");
        assert!(
            export_rect.min.y < 60.0,
            "expected Export Note button ({export_rect:?}) in top header bar"
        );

        h.click_at(export_rect.center());
        let first_fmt = ExportFormat::ALL[0];
        let cmds = h.click_button(first_fmt.spec().filter_name);
        assert!(
            cmds.iter()
                .any(|c| matches!(c, UiCommand::ExportNote(id, fmt) if id == &sel_id && *fmt == first_fmt)),
            "expected clicking export format to emit ExportNote"
        );
    }
}
