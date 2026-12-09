use super::{platform::AppSettings, UiCommand};
use crate::notebook::{ExportFormat, NoteId, Notebook};
use crate::theme::{
    clickable_cursor, mod_key, paint_icon, FontPreference, Icon, ModalTransition, Palette,
    ThemeMode,
};
use egui::{Align2, Color32, CornerRadius, Key, RichText, Sense, Stroke};

#[derive(Default)]
pub(super) struct PaletteState {
    pub open: bool,
    pub query: String,
    pub selected_idx: usize,
    focus_input: bool,
}

impl PaletteState {
    pub(super) fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            self.query.clear();
            self.selected_idx = 0;
            self.focus_input = true;
        }
    }
}

struct PaletteItem {
    icon: Icon,
    title: String,
    subtitle: String,
    command: UiCommand,
}

pub(super) fn show(
    ctx: &egui::Context,
    notebook: &Notebook,
    state: &mut PaletteState,
    settings: AppSettings,
    palette: &Palette,
    out_cmds: &mut Vec<UiCommand>,
) {
    let Some(transition) =
        ModalTransition::begin(ctx, egui::Id::new("command-palette-anim"), state.open)
    else {
        return;
    };

    let mut items = build_items(notebook, settings);
    let q = state.query.trim().to_ascii_lowercase();
    if !q.is_empty() {
        items.retain(|it| {
            it.title.to_ascii_lowercase().contains(&q)
                || it.subtitle.to_ascii_lowercase().contains(&q)
        });
    }
    if items.is_empty() {
        state.selected_idx = 0;
    } else if state.selected_idx >= items.len() {
        state.selected_idx = items.len() - 1;
    }

    let mut close = false;
    let mut trigger_idx: Option<usize> = None;

    if transition.interactive {
        ctx.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, Key::Escape) {
                close = true;
            } else if i.consume_key(egui::Modifiers::NONE, Key::ArrowDown) && !items.is_empty() {
                state.selected_idx = (state.selected_idx + 1) % items.len();
            } else if i.consume_key(egui::Modifiers::NONE, Key::ArrowUp) && !items.is_empty() {
                state.selected_idx = if state.selected_idx == 0 {
                    items.len() - 1
                } else {
                    state.selected_idx - 1
                };
            } else if i.consume_key(egui::Modifiers::NONE, Key::Enter) && !items.is_empty() {
                trigger_idx = Some(state.selected_idx);
            }
        });
    }

    let screen_rect = ctx.screen_rect();
    let scrim_sense = if transition.interactive {
        Sense::click()
    } else {
        Sense::empty()
    };
    egui::Area::new(egui::Id::new("command-palette-scrim"))
        .order(egui::Order::Middle)
        .interactable(transition.interactive)
        .fixed_pos(screen_rect.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen_rect.size(), scrim_sense);
            ui.painter().rect_filled(
                rect,
                0.0,
                Color32::from_black_alpha(transition.scrim_alpha(100)),
            );
            if transition.interactive && resp.clicked() {
                close = true;
            }
        });

    let base_frame = egui::Frame::window(&ctx.style())
        .corner_radius(CornerRadius::same(12))
        .inner_margin(14.0);
    egui::Window::new("command_palette")
        .order(egui::Order::Foreground)
        .interactable(transition.interactive)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, [0.0, 64.0 + transition.slide_y(8.0)])
        .fixed_size([480.0, 340.0])
        .frame(transition.frame(
            base_frame,
            palette.popover,
            Stroke::new(1.0_f32, palette.border),
        ))
        .show(ctx, |ui| {
            transition.apply_content_opacity(ui);
            let resp = ui.add(
                crate::theme::text_input(&mut state.query)
                    .desired_width(f32::INFINITY)
                    .hint_text("Type a command or search notes..."),
            );
            if transition.interactive && state.focus_input {
                resp.request_focus();
                state.focus_input = false;
            }
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);

            egui::ScrollArea::vertical()
                .max_height(260.0)
                .show(ui, |ui| {
                    if items.is_empty() {
                        ui.label(
                            RichText::new("No matching commands or notes.")
                                .color(palette.muted_foreground),
                        );
                        return;
                    }
                    for (idx, item) in items.iter().enumerate() {
                        let is_sel = idx == state.selected_idx;
                        let fill = if is_sel {
                            palette.accent
                        } else {
                            Color32::TRANSPARENT
                        };
                        let row = clickable_cursor(
                            egui::Frame::NONE
                                .fill(fill)
                                .corner_radius(6.0)
                                .inner_margin(egui::Margin::symmetric(8, 6))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let (icon_rect, _) = ui.allocate_exact_size(
                                            egui::Vec2::splat(16.0),
                                            Sense::empty(),
                                        );
                                        let icon_fg = if is_sel {
                                            palette.foreground
                                        } else {
                                            palette.muted_foreground
                                        };
                                        paint_icon(ui.painter(), icon_rect, icon_fg, item.icon);
                                        ui.label(RichText::new(&item.title).strong());
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(&item.subtitle)
                                                        .small()
                                                        .color(palette.muted_foreground),
                                                );
                                            },
                                        );
                                    });
                                })
                                .response
                                .interact(egui::Sense::click()),
                        );
                        if transition.interactive && row.clicked() {
                            trigger_idx = Some(idx);
                        }
                    }
                });
        });

    if let Some(idx) = trigger_idx {
        if let Some(item) = items.into_iter().nth(idx) {
            out_cmds.push(item.command);
        }
        close = true;
    }
    if close {
        state.open = false;
    }
}

fn build_items(notebook: &Notebook, settings: AppSettings) -> Vec<PaletteItem> {
    let mut items = vec![
        PaletteItem {
            icon: Icon::NewNote,
            title: "Create New Note".to_string(),
            subtitle: format!("{}+N", mod_key()),
            command: UiCommand::NewNote,
        },
        PaletteItem {
            icon: Icon::Import,
            title: "Import File (.md, .txt, .json)".to_string(),
            subtitle: "Action".to_string(),
            command: UiCommand::ImportFileDialog,
        },
        PaletteItem {
            icon: Icon::Settings,
            title: "Open Application Settings".to_string(),
            subtitle: "Settings".to_string(),
            command: UiCommand::OpenSettings,
        },
        PaletteItem {
            icon: match settings.theme_mode {
                ThemeMode::Dark => Icon::ThemeSun,
                ThemeMode::Light => Icon::ThemeMoon,
            },
            title: match settings.theme_mode {
                ThemeMode::Dark => "Switch to Light Mode".to_string(),
                ThemeMode::Light => "Switch to Dark Mode".to_string(),
            },
            subtitle: "Theme".to_string(),
            command: UiCommand::SetThemeMode(settings.theme_mode.toggled()),
        },
        PaletteItem {
            icon: Icon::Font,
            title: format!("Display Font: {}", FontPreference::Auto.label()),
            subtitle: "Font".to_string(),
            command: UiCommand::SetFontPreference(FontPreference::Auto),
        },
        PaletteItem {
            icon: Icon::Font,
            title: format!(
                "Display Font: {}",
                FontPreference::Fixed(crate::theme::DisplayFont::GeistMono).label()
            ),
            subtitle: "Font".to_string(),
            command: UiCommand::SetFontPreference(FontPreference::Fixed(
                crate::theme::DisplayFont::GeistMono,
            )),
        },
        PaletteItem {
            icon: Icon::Font,
            title: format!(
                "Display Font: {}",
                FontPreference::Fixed(crate::theme::DisplayFont::Geist).label()
            ),
            subtitle: "Font".to_string(),
            command: UiCommand::SetFontPreference(FontPreference::Fixed(
                crate::theme::DisplayFont::Geist,
            )),
        },
        PaletteItem {
            icon: Icon::LineNumbers,
            title: if settings.line_numbers {
                "Hide Line Numbers".to_string()
            } else {
                "Show Line Numbers".to_string()
            },
            subtitle: "Editor".to_string(),
            command: UiCommand::SetLineNumbers(!settings.line_numbers),
        },
        PaletteItem {
            icon: Icon::Folder,
            title: "Open Data Directory in Explorer".to_string(),
            subtitle: "Storage".to_string(),
            command: UiCommand::OpenDataDir,
        },
    ];

    for mode in super::platform::RibbonMode::ALL {
        if mode != settings.ribbon_mode {
            items.push(PaletteItem {
                icon: Icon::Ribbon,
                title: format!("Formatting Ribbon: {}", mode.label()),
                subtitle: "Editor".to_string(),
                command: UiCommand::SetRibbonMode(mode),
            });
        }
    }

    if let Some(sel) = notebook.selected() {
        let sel_id: NoteId = sel.id().clone();
        for fmt in ExportFormat::ALL {
            let spec = fmt.spec();
            items.push(PaletteItem {
                icon: Icon::Export,
                title: format!("Export Current Note as {}", spec.filter_name),
                subtitle: format!(".{}", spec.extension),
                command: UiCommand::ExportNote(sel_id.clone(), fmt),
            });
        }
        items.push(PaletteItem {
            icon: Icon::Trash,
            title: "Delete Current Note".to_string(),
            subtitle: "Action".to_string(),
            command: UiCommand::RequestDelete(sel_id),
        });
    }

    items.push(PaletteItem {
        icon: Icon::Export,
        title: "Export All Notes (JSON)".to_string(),
        subtitle: ".json".to_string(),
        command: UiCommand::ExportAll(ExportFormat::Json),
    });
    items.push(PaletteItem {
        icon: Icon::Export,
        title: "Export All Notes (CSV)".to_string(),
        subtitle: ".csv".to_string(),
        command: UiCommand::ExportAll(ExportFormat::Csv),
    });

    items.push(PaletteItem {
        icon: Icon::FolderPlus,
        title: "Create New Folder".to_string(),
        subtitle: "Folder".to_string(),
        command: UiCommand::BeginCreateFolder { assign_note: None },
    });

    for folder in notebook.folders() {
        if notebook.is_folder_locked(folder.id()) {
            items.push(PaletteItem {
                icon: Icon::Unlock,
                title: format!("Unlock Folder: {}", folder.name()),
                subtitle: "Locked Folder".to_string(),
                command: UiCommand::PromptFolderAuth(super::FolderAuthAction::Unlock {
                    folder_id: folder.id().clone(),
                    select_on_unlock: true,
                    select_note: None,
                }),
            });
        } else if folder.is_protected() {
            items.push(PaletteItem {
                icon: Icon::Lock,
                title: format!("Lock Folder: {}", folder.name()),
                subtitle: "Folder".to_string(),
                command: UiCommand::LockFolder(folder.id().clone()),
            });
        }
    }
    if notebook
        .folders()
        .iter()
        .any(|f| f.is_protected() && !notebook.is_folder_locked(f.id()))
    {
        items.push(PaletteItem {
            icon: Icon::Lock,
            title: "Lock All Protected Folders".to_string(),
            subtitle: "Security".to_string(),
            command: UiCommand::LockAllFolders,
        });
    }

    for note in notebook.notes() {
        let labels_text: Vec<&str> = note
            .labels()
            .iter()
            .filter_map(|l| notebook.label(l).map(|m| m.name.as_str()))
            .collect();
        let preview = note.preview(48);
        let subtitle = if labels_text.is_empty() {
            preview.to_string()
        } else {
            format!("{} | {}", labels_text.join(", "), preview)
        };
        items.push(PaletteItem {
            icon: Icon::Note,
            title: note.title().to_string(),
            subtitle,
            command: UiCommand::SelectNote(note.id().clone()),
        });
    }

    items
}
