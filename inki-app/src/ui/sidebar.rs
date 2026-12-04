use super::UiCommand;
use crate::notebook::{ExportFormat, MoveDirection, NoteId, Notebook};
use crate::theme::{
    brand_family, clickable_cursor, icon_button, icon_menu_button, mod_key, paint_icon,
    semibold_family, Icon, Palette,
};
use egui::{
    Align2, Color32, CornerRadius, FontFamily, Key, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};

#[derive(Default)]
pub(super) struct SidebarState {
    renaming_id: Option<NoteId>,
    rename_buf: String,
    focus_rename: bool,
    pub confirm_delete: Option<NoteId>,
    dragging_id: Option<NoteId>,
    drag_start_pos: Option<Pos2>,
    drag_active: bool,
    drop_target_idx: Option<usize>,
}

impl SidebarState {
    pub(super) fn begin_rename(&mut self, id: NoteId, current_title: &str) {
        self.renaming_id = Some(id);
        self.rename_buf = current_title.to_string();
        self.focus_rename = true;
    }
}

pub(super) fn show(
    ui: &mut egui::Ui,
    notebook: &Notebook,
    state: &mut SidebarState,
    palette: &Palette,
    logo_texture: Option<&egui::TextureHandle>,
    out_cmds: &mut Vec<UiCommand>,
) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if let Some(tex) = logo_texture {
            ui.add(
                egui::Image::from_texture(tex)
                    .fit_to_exact_size(Vec2::splat(20.0))
                    .corner_radius(CornerRadius::same(5)),
            );
        }
        ui.add(
            egui::Label::new(RichText::new("Inki").size(15.0).family(brand_family()))
                .selectable(false),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let new_tip = format!("New Note ({}+N)", mod_key());
            if icon_button(ui, Icon::NewNote, &new_tip, false, palette).clicked() {
                out_cmds.push(UiCommand::NewNote);
            }
            if icon_button(
                ui,
                Icon::Import,
                "Import (.md, .txt, .json)",
                false,
                palette,
            )
            .clicked()
            {
                out_cmds.push(UiCommand::ImportFileDialog);
            }
        });
    });
    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);

    let notes = notebook.notes();
    let selected_id = notebook.selected_id().cloned();

    let mut card_rects: Vec<(usize, NoteId, Rect)> = Vec::with_capacity(notes.len());
    let mut commit_rename: Option<(NoteId, String)> = None;
    let mut cancel_rename = false;

    egui::TopBottomPanel::bottom("sidebar-settings-footer")
        .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(0, 2)))
        .show_separator_line(false)
        .show_inside(ui, |ui| {
            ui.separator();
            ui.add_space(2.0);
            let right_inset = 2.0_f32
                + if ui.style().spacing.scroll.floating {
                    0.0
                } else {
                    ui.style().spacing.scroll.bar_width
                        + ui.style().spacing.scroll.bar_inner_margin
                        + ui.style().spacing.scroll.bar_outer_margin
                };
            let card_w = (ui.available_width() - right_inset).max(80.0);
            let card_size = Vec2::new(card_w, 34.0);
            let (rect, resp) = ui.allocate_exact_size(card_size, Sense::click());
            let resp = clickable_cursor(resp);
            #[cfg(test)]
            ui.ctx().memory_mut(|m| {
                m.data
                    .insert_temp(egui::Id::new("debug-settings-card-rect"), rect);
            });
            if ui.is_rect_visible(rect) {
                let hovered = resp.hovered();
                let (bg, stroke) = if hovered {
                    (palette.accent, Stroke::new(1.0_f32, palette.ring))
                } else {
                    (Color32::TRANSPARENT, Stroke::NONE)
                };
                if bg != Color32::TRANSPARENT {
                    ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
                }
                if stroke != Stroke::NONE {
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(8),
                        stroke,
                        egui::StrokeKind::Inside,
                    );
                }
                let icon_rect = Rect::from_center_size(
                    Pos2::new(rect.min.x + 18.0, rect.center().y),
                    Vec2::splat(16.0),
                );
                let fg = if hovered {
                    palette.foreground
                } else {
                    palette.muted_foreground
                };
                paint_icon(ui.painter(), icon_rect, fg, Icon::Settings);
                ui.painter().text(
                    Pos2::new(rect.min.x + 34.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    "Settings",
                    egui::FontId::new(13.5, semibold_family()),
                    palette.foreground,
                );
            }
            if resp.clicked() {
                out_cmds.push(UiCommand::OpenSettings);
            }
        });

    let scroll_resp = egui::ScrollArea::vertical()
        .id_salt("sidebar-notes-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if notes.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No notes yet").color(palette.muted_foreground));
                    ui.add_space(6.0);
                    if ui.button("Create first note").clicked() {
                        out_cmds.push(UiCommand::NewNote);
                    }
                });
                return;
            }

            for (idx, note) in notes.iter().enumerate() {
                let id = note.id().clone();
                let is_selected = selected_id.as_ref() == Some(&id);
                let is_dragging_this = state.drag_active && state.dragging_id.as_ref() == Some(&id);

                let bg = if is_selected {
                    palette.accent
                } else {
                    palette.card
                };
                let stroke = if is_selected {
                    Stroke::new(1.0_f32, palette.ring)
                } else {
                    Stroke::new(1.0_f32, palette.border)
                };

                let mut option_btn_rect: Option<Rect> = None;

                let frame_resp = egui::Frame::NONE
                    .fill(if is_dragging_this { palette.muted } else { bg })
                    .stroke(stroke)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());

                        if state.renaming_id.as_ref() == Some(&id) {
                            let edit = ui.add(
                                egui::TextEdit::singleline(&mut state.rename_buf)
                                    .desired_width(f32::INFINITY),
                            );
                            if state.focus_rename {
                                edit.request_focus();
                                state.focus_rename = false;
                            }
                            if ui.input(|i| i.key_pressed(Key::Escape)) {
                                cancel_rename = true;
                            } else if (edit.lost_focus() || ui.input(|i| i.key_pressed(Key::Enter)))
                                && !cancel_rename
                            {
                                commit_rename = Some((id.clone(), state.rename_buf.clone()));
                            }
                        } else {
                            ui.horizontal(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let (btn_rect, _) = ui
                                            .allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                                        option_btn_rect = Some(btn_rect);
                                        ui.with_layout(
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(note.title())
                                                            .family(semibold_family()),
                                                    )
                                                    .truncate(),
                                                );
                                            },
                                        );
                                    },
                                );
                            });
                            let preview = note.body().preview(64);
                            if !preview.is_empty() {
                                ui.label(
                                    RichText::new(preview)
                                        .small()
                                        .family(FontFamily::Proportional)
                                        .color(palette.muted_foreground),
                                );
                            }
                            if !note.labels().is_empty() {
                                ui.add_space(3.0);
                                ui.horizontal_wrapped(|ui| {
                                    for l in note.labels() {
                                        let m = l.meta();
                                        let c = Color32::from_rgb(m.rgb[0], m.rgb[1], m.rgb[2]);
                                        let (dot_rect, _) = ui.allocate_exact_size(
                                            egui::vec2(8.0, 8.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().circle_filled(dot_rect.center(), 3.5, c);
                                        ui.label(
                                            RichText::new(m.name)
                                                .small()
                                                .color(palette.muted_foreground),
                                        );
                                    }
                                });
                            }
                        }
                    });

                let rect = frame_resp.response.rect;
                card_rects.push((idx, id.clone(), rect));

                let interact = clickable_cursor(ui.interact(
                    rect,
                    ui.id().with(("note-card", id.as_str())),
                    Sense::click_and_drag(),
                ));

                if interact.clicked() && !state.drag_active {
                    out_cmds.push(UiCommand::SelectNote(id.clone()));
                }
                if interact.double_clicked() {
                    state.begin_rename(id.clone(), note.title());
                }
                if interact.drag_started() {
                    state.dragging_id = Some(id.clone());
                    state.drag_start_pos = ui.input(|i| i.pointer.interact_pos());
                    state.drag_active = false;
                }

                interact.context_menu(|ui| {
                    show_note_context_menu(ui, &id, note.title(), state, palette, out_cmds);
                });

                if let Some(btn_rect) = option_btn_rect {
                    let mut btn_ui = ui.new_child(egui::UiBuilder::new().max_rect(btn_rect));
                    icon_menu_button(
                        &mut btn_ui,
                        ("note-card-options", id.as_str()),
                        Icon::More,
                        "Note Options",
                        palette,
                        |ui| {
                            show_note_context_menu(ui, &id, note.title(), state, palette, out_cmds);
                        },
                    );
                }

                ui.add_space(4.0);
            }
        });

    scroll_resp.inner_rect.tap(|_| {});
    let empty_interact = ui.interact(
        ui.available_rect_before_wrap(),
        ui.id().with("sidebar-empty-area"),
        Sense::click(),
    );
    empty_interact.context_menu(|ui| {
        if ui.button("New Note").clicked() {
            out_cmds.push(UiCommand::NewNote);
            ui.close_menu();
        }
        if ui.button("Import File").clicked() {
            out_cmds.push(UiCommand::ImportFileDialog);
            ui.close_menu();
        }
    });

    if cancel_rename {
        state.renaming_id = None;
    } else if let Some((id, new_title)) = commit_rename {
        state.renaming_id = None;
        out_cmds.push(UiCommand::RenameNote(id, new_title));
    }

    if let Some(drag_id) = state.dragging_id.clone() {
        let pointer_down = ui.input(|i| i.pointer.primary_down());
        let pointer_pos = ui.input(|i| i.pointer.interact_pos());

        if pointer_down {
            if let (Some(start), Some(cur)) = (state.drag_start_pos, pointer_pos) {
                if cur.distance(start) > 6.0 {
                    state.drag_active = true;
                }
                if state.drag_active {
                    let mut target = notes.len().saturating_sub(1);
                    for (idx, _, r) in &card_rects {
                        if cur.y <= r.center().y {
                            target = *idx;
                            break;
                        }
                    }
                    state.drop_target_idx = Some(target);

                    if let Some((_, _, r)) = card_rects.get(target) {
                        ui.painter().line_segment(
                            [
                                Pos2::new(r.left(), r.top() - 2.0),
                                Pos2::new(r.right(), r.top() - 2.0),
                            ],
                            Stroke::new(2.0_f32, palette.ring),
                        );
                    }

                    if let Some(drag_note) = notes.iter().find(|n| n.id() == &drag_id) {
                        egui::Area::new(egui::Id::new("drag-ghost-card"))
                            .order(egui::Order::Tooltip)
                            .fixed_pos(cur + egui::vec2(12.0, 12.0))
                            .show(ui.ctx(), |ui| {
                                egui::Frame::NONE
                                    .fill(palette.popover)
                                    .stroke(Stroke::new(1.0_f32, palette.ring))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(egui::Margin::symmetric(10, 6))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(drag_note.title())
                                                .family(semibold_family()),
                                        );
                                    });
                            });
                    }
                }
            }
        } else {
            if state.drag_active {
                if let Some(target_idx) = state.drop_target_idx {
                    out_cmds.push(UiCommand::ReorderNote(drag_id, target_idx));
                }
            }
            state.dragging_id = None;
            state.drag_start_pos = None;
            state.drag_active = false;
            state.drop_target_idx = None;
        }
    }

    if let Some(del_id) = state.confirm_delete.clone() {
        let title = notes
            .iter()
            .find(|n| n.id() == &del_id)
            .map(|n| n.title().to_string())
            .unwrap_or_else(|| "this note".to_string());

        let mut close_modal = false;
        let screen_rect = ui.ctx().screen_rect();
        egui::Area::new(egui::Id::new("delete-modal-scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen_rect.min)
            .show(ui.ctx(), |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen_rect.size(), Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(100));
                if resp.clicked() {
                    close_modal = true;
                }
            });

        egui::Window::new("Delete Note")
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(
                egui::Frame::window(&ui.ctx().style())
                    .fill(palette.popover)
                    .stroke(Stroke::new(1.0_f32, palette.border))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(16.0),
            )
            .show(ui.ctx(), |ui| {
                ui.label(format!("Delete \"{title}\"? This cannot be undone."));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        close_modal = true;
                    }
                    if ui
                        .button(RichText::new("Delete").color(palette.destructive))
                        .clicked()
                    {
                        out_cmds.push(UiCommand::ConfirmDelete(del_id.clone()));
                        close_modal = true;
                    }
                });
            });
        if close_modal {
            state.confirm_delete = None;
        }
    }
}

trait TapExt: Sized {
    fn tap(self, f: impl FnOnce(&Self)) -> Self {
        f(&self);
        self
    }
}
impl<T> TapExt for T {}

fn show_note_context_menu(
    ui: &mut egui::Ui,
    id: &NoteId,
    title: &str,
    state: &mut SidebarState,
    palette: &Palette,
    out_cmds: &mut Vec<UiCommand>,
) {
    if ui.button("Rename").clicked() {
        state.begin_rename(id.clone(), title);
        ui.close_menu();
    }
    if ui.button("Duplicate").clicked() {
        out_cmds.push(UiCommand::DuplicateNote(id.clone()));
        ui.close_menu();
    }
    ui.separator();
    ui.horizontal(|ui| {
        const MOVE_ACTIONS: [(MoveDirection, Icon, &str); 4] = [
            (MoveDirection::Top, Icon::MoveToTop, "Move to Top"),
            (MoveDirection::Up, Icon::MoveUp, "Move Up"),
            (MoveDirection::Down, Icon::MoveDown, "Move Down"),
            (MoveDirection::Bottom, Icon::MoveToBottom, "Move to Bottom"),
        ];
        for (dir, icon, tip) in MOVE_ACTIONS {
            if icon_button(ui, icon, tip, false, palette).clicked() {
                out_cmds.push(UiCommand::MoveNote(id.clone(), dir));
                ui.close_menu();
            }
        }
    });
    ui.separator();
    ui.menu_button("Export", |ui| {
        for fmt in ExportFormat::ALL {
            let spec = fmt.spec();
            if ui.button(spec.filter_name).clicked() {
                out_cmds.push(UiCommand::ExportNote(id.clone(), fmt));
                ui.close_menu();
            }
        }
    });
    ui.separator();
    if ui
        .button(RichText::new("Delete").color(palette.destructive))
        .clicked()
    {
        out_cmds.push(UiCommand::RequestDelete(id.clone()));
        ui.close_menu();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{configure_egui, Appearance};
    use tempfile::tempdir;

    #[test]
    fn settings_card_fits_inside_sidebar_inner_bounds() {
        let dir = tempdir().unwrap();
        let mut book = Notebook::open(dir.path()).unwrap();
        book.add_note(Some("Test"), crate::document::RichDoc::empty(), &[]);
        let mut state = SidebarState::default();
        let palette = Palette::for_mode(crate::theme::ThemeMode::Light);

        let ctx = egui::Context::default();
        configure_egui(&ctx, Appearance::default());

        let mut panel_rect = Rect::NOTHING;
        let mut inner_max_x = 0.0_f32;
        let mut settings_rect = Rect::NOTHING;

        for _ in 0..2 {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                let panel_resp = egui::SidePanel::left("inki-sidebar")
                    .default_width(260.0)
                    .min_width(200.0)
                    .max_width(380.0)
                    .frame(
                        egui::Frame::side_top_panel(&ctx.style())
                            .fill(palette.sidebar)
                            .inner_margin(egui::Margin::symmetric(10, 8)),
                    )
                    .show(ctx, |ui| {
                        inner_max_x = ui.max_rect().max.x;
                        let mut cmds = Vec::new();
                        show(ui, &book, &mut state, &palette, None, &mut cmds);
                        settings_rect = ui.ctx().memory(|m| {
                            m.data
                                .get_temp::<Rect>(egui::Id::new("debug-settings-card-rect"))
                                .unwrap_or(Rect::NOTHING)
                        });
                    });
                panel_rect = panel_resp.response.rect;
            });
        }

        assert!(
            settings_rect.max.x < inner_max_x,
            "settings card right edge ({}) should stay inset from sidebar inner max_x ({}), panel_rect={:?}, settings_rect={:?}",
            settings_rect.max.x,
            inner_max_x,
            panel_rect,
            settings_rect
        );
    }
}
