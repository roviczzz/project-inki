use super::{
    apply_menu_item_padding, bold_family, clickable_cursor, semibold_family, FrameScale, Palette,
};
use crate::document::FormatCommand;
use egui::{
    epaint::PathShape, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke,
    StrokeKind, Vec2,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Heading1,
    Heading2,
    Heading3,
    Bold,
    Italic,
    Strikethrough,
    Code,
    Quote,
    BulletList,
    NumberedList,
    ThemeSun,
    ThemeMoon,
    CommandPalette,
    NewNote,
    Import,
    More,
    Tags,
    Export,
    ZoomIn,
    ZoomOut,
    Sidebar,
    Settings,
    LineNumbers,
    MoveToTop,
    MoveUp,
    MoveDown,
    MoveToBottom,
    Checkbox,
    Divider,
    Link,
    Attachment,
    Ribbon,
    Search,
    Close,
    Folder,
    FolderPlus,
    Lock,
    Unlock,
    Info,
    Paste,
    Undo,
    Redo,
    Font,
    Trash,
    Note,
    ChevronDown,
}

impl Icon {
    pub const fn glyph(self) -> &'static str {
        match self {
            Self::Heading1 => "H1",
            Self::Heading2 => "H2",
            Self::Heading3 => "H3",
            Self::Bold => "B",
            Self::Italic => "I",
            Self::Strikethrough => "S",
            Self::Code => "</>",
            Self::Quote => "\"",
            Self::BulletList => "•",
            Self::NumberedList => "1.",
            Self::ThemeSun => "Sun",
            Self::ThemeMoon => "Moon",
            Self::CommandPalette => "⌘",
            Self::NewNote => "+",
            Self::Import => "Import",
            Self::More => "•••",
            Self::Tags => "Tags",
            Self::Export => "Export",
            Self::ZoomIn => "+",
            Self::ZoomOut => "-",
            Self::Sidebar => "Sidebar",
            Self::Settings => "Settings",
            Self::LineNumbers => "123",
            Self::MoveToTop => "Top",
            Self::MoveUp => "Up",
            Self::MoveDown => "Down",
            Self::MoveToBottom => "Bottom",
            Self::Checkbox => "Checklist",
            Self::Divider => "Section",
            Self::Link => "Link",
            Self::Attachment => "Attachment",
            Self::Ribbon => "Ribbon",
            Self::Search => "Search",
            Self::Close => "Close",
            Self::Folder => "Folder",
            Self::FolderPlus => "New Folder",
            Self::Lock => "Lock",
            Self::Unlock => "Unlock",
            Self::Info => "Info",
            Self::Paste => "Paste",
            Self::Undo => "Undo",
            Self::Redo => "Redo",
            Self::Font => "Aa",
            Self::Trash => "Delete",
            Self::Note => "Note",
            Self::ChevronDown => "v",
        }
    }
}

pub(super) const fn from_format_command(cmd: FormatCommand) -> Icon {
    match cmd {
        FormatCommand::Heading1 => Icon::Heading1,
        FormatCommand::Heading2 => Icon::Heading2,
        FormatCommand::Heading3 => Icon::Heading3,
        FormatCommand::Bold => Icon::Bold,
        FormatCommand::Italic => Icon::Italic,
        FormatCommand::Strikethrough => Icon::Strikethrough,
        FormatCommand::CodeBlock => Icon::Code,
        FormatCommand::Blockquote => Icon::Quote,
        FormatCommand::BulletList => Icon::BulletList,
        FormatCommand::NumberedList => Icon::NumberedList,
        FormatCommand::Checklist => Icon::Checkbox,
        FormatCommand::Divider => Icon::Divider,
    }
}

/// Ghost-style 28x28 icon button with 6px corner radius and centered 16x16 vector icon.
pub fn icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    tooltip: &str,
    active: bool,
    palette: &Palette,
) -> egui::Response {
    let size = Vec2::splat(28.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());

    let enabled = ui.is_enabled();
    if ui.is_rect_visible(rect) {
        let bg = if !enabled {
            Color32::TRANSPARENT
        } else if active {
            palette.accent
        } else if resp.hovered() {
            palette.muted
        } else {
            Color32::TRANSPARENT
        };
        let fg = if !enabled {
            palette.muted_foreground
        } else if active || resp.hovered() {
            palette.foreground
        } else {
            palette.muted_foreground
        };

        if bg != Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(rect, FrameScale::CONTROL.corner_radius(), bg);
        }
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(16.0));
        paint_icon(ui.painter(), icon_rect, fg, icon);
    }

    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, tooltip));
    if enabled {
        clickable_cursor(resp).on_hover_text(tooltip)
    } else {
        resp.on_disabled_hover_text(tooltip)
    }
}

/// Ghost-style 28x28 icon button that opens a popup menu below itself.
pub fn icon_menu_button(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    icon: Icon,
    tooltip: &str,
    palette: &Palette,
    add_contents: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    ui.push_id(id_salt, |ui| {
        let btn = egui::Button::new("")
            .min_size(Vec2::splat(28.0))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .corner_radius(FrameScale::CONTROL.corner_radius());
        let inner = egui::menu::menu_custom_button(ui, btn, |ui| {
            apply_menu_item_padding(ui);
            add_contents(ui);
        });
        let active = inner.inner.is_some();
        let rect = inner.response.rect;
        if ui.is_rect_visible(rect) {
            let bg = if active {
                palette.accent
            } else if inner.response.hovered() {
                palette.muted
            } else {
                Color32::TRANSPARENT
            };
            let fg = if active || inner.response.hovered() {
                palette.foreground
            } else {
                palette.muted_foreground
            };
            if bg != Color32::TRANSPARENT {
                ui.painter()
                    .rect_filled(rect, FrameScale::CONTROL.corner_radius(), bg);
            }
            let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(16.0));
            paint_icon(ui.painter(), icon_rect, fg, icon);
        }
        inner.response.on_hover_text(tooltip)
    })
    .inner
}

/// Menu row button with a 16x16 vector icon before the label and an optional right-aligned shortcut.
pub fn icon_menu_row(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    shortcut: Option<&str>,
    active: bool,
    palette: &Palette,
) -> egui::Response {
    icon_menu_row_sized(
        ui,
        icon,
        label,
        shortcut,
        active,
        palette,
        ui.available_width().clamp(160.0, 184.0),
        26.0,
        13.0,
        15.0,
    )
}

/// Compact menu row button for dense context menus.
pub fn icon_menu_row_compact(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    shortcut: Option<&str>,
    active: bool,
    palette: &Palette,
) -> egui::Response {
    icon_menu_row_sized(
        ui,
        icon,
        label,
        shortcut,
        active,
        palette,
        ui.available_width().clamp(168.0, 184.0),
        22.0,
        12.0,
        13.5,
    )
}

#[allow(clippy::too_many_arguments)]
fn icon_menu_row_sized(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    shortcut: Option<&str>,
    active: bool,
    palette: &Palette,
    width: f32,
    height: f32,
    font_size: f32,
    icon_size: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let bg = if hovered || active {
            palette.accent
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(rect, FrameScale::CONTROL.corner_radius(), bg);
        }
        let fg = if hovered || active {
            palette.foreground
        } else {
            palette.muted_foreground
        };
        let icon_rect = Rect::from_center_size(
            Pos2::new(rect.min.x + 13.0, rect.center().y),
            Vec2::splat(icon_size),
        );
        paint_icon(ui.painter(), icon_rect, fg, icon);

        ui.painter().text(
            Pos2::new(rect.min.x + 26.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(font_size),
            palette.foreground,
        );

        if let Some(sc) = shortcut {
            ui.painter().text(
                Pos2::new(rect.max.x - 8.0, rect.center().y),
                Align2::RIGHT_CENTER,
                sc,
                FontId::proportional((font_size - 1.5).max(10.5)),
                palette.muted_foreground,
            );
        }
    }
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    clickable_cursor(resp)
}

/// Paints a crisp 1.5px vector or typographic icon centered inside `rect`.
pub fn paint_icon(painter: &egui::Painter, rect: Rect, color: Color32, icon: Icon) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) / 16.0;
    let stroke = Stroke::new(1.5 * s, color);
    let pt = |dx: f32, dy: f32| Pos2::new(c.x + dx * s, c.y + dy * s);

    match icon {
        Icon::Heading1 | Icon::Heading2 | Icon::Heading3 => {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                icon.glyph(),
                FontId::new(11.0 * s, semibold_family()),
                color,
            );
        }
        Icon::Bold => {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                "B",
                FontId::new(13.0 * s, bold_family()),
                color,
            );
        }
        Icon::Italic => {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                "I",
                FontId::new(13.0 * s, semibold_family()),
                color,
            );
        }
        Icon::Strikethrough => {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                "S",
                FontId::new(12.5 * s, semibold_family()),
                color,
            );
            painter.line_segment([pt(-4.5, 0.2), pt(4.5, 0.2)], stroke);
        }
        Icon::ThemeSun => {
            painter.circle_stroke(c, 3.0 * s, stroke);
            for i in 0..8 {
                let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (sin, cos) = angle.sin_cos();
                painter.line_segment([pt(cos * 4.8, sin * 4.8), pt(cos * 6.6, sin * 6.6)], stroke);
            }
        }
        Icon::ThemeMoon => {
            let points = vec![
                pt(1.5, -5.5),
                pt(-1.0, -4.5),
                pt(-2.5, -2.0),
                pt(-2.5, 1.5),
                pt(-0.8, 4.0),
                pt(2.0, 5.2),
                pt(5.0, 4.8),
                pt(2.5, 6.2),
                pt(-1.2, 6.0),
                pt(-4.2, 4.0),
                pt(-5.5, 0.5),
                pt(-4.5, -3.2),
                pt(-1.8, -5.5),
            ];
            painter.add(PathShape::closed_line(points, stroke));
        }
        Icon::CommandPalette => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(4.4 * s)),
                CornerRadius::ZERO,
                stroke,
                StrokeKind::Middle,
            );
            let loop_size = Vec2::splat(3.4 * s);
            for (ox, oy) in [(-3.9, -3.9), (3.9, -3.9), (-3.9, 3.9), (3.9, 3.9)] {
                painter.rect_stroke(
                    Rect::from_center_size(pt(ox, oy), loop_size),
                    CornerRadius::same(2),
                    stroke,
                    StrokeKind::Middle,
                );
            }
        }
        Icon::NewNote => {
            let box_pts = vec![
                pt(0.0, -5.0),
                pt(-5.0, -5.0),
                pt(-5.0, 5.0),
                pt(5.0, 5.0),
                pt(5.0, 0.0),
            ];
            painter.add(PathShape::line(box_pts, stroke));
            painter.line_segment([pt(-0.5, 0.5), pt(5.5, -5.5)], stroke);
            painter.line_segment([pt(-0.5, 0.5), pt(-1.2, 1.8)], stroke);
        }
        Icon::Import => {
            let tray = vec![pt(-5.5, 1.8), pt(-5.5, 5.2), pt(5.5, 5.2), pt(5.5, 1.8)];
            painter.add(PathShape::line(tray, stroke));
            painter.line_segment([pt(0.0, -5.5), pt(0.0, 2.2)], stroke);
            painter.add(PathShape::line(
                vec![pt(-3.0, -0.8), pt(0.0, 2.2), pt(3.0, -0.8)],
                stroke,
            ));
        }
        Icon::Export => {
            let tray = vec![pt(-5.5, 1.8), pt(-5.5, 5.2), pt(5.5, 5.2), pt(5.5, 1.8)];
            painter.add(PathShape::line(tray, stroke));
            painter.line_segment([pt(0.0, 2.2), pt(0.0, -5.5)], stroke);
            painter.add(PathShape::line(
                vec![pt(-3.0, -2.5), pt(0.0, -5.5), pt(3.0, -2.5)],
                stroke,
            ));
        }
        Icon::More => {
            for dx in [-4.5, 0.0, 4.5] {
                painter.circle_filled(pt(dx, 0.0), 1.2 * s, color);
            }
        }
        Icon::Tags => {
            let tag = vec![
                pt(-5.5, -5.5),
                pt(-0.5, -5.5),
                pt(5.5, 0.5),
                pt(0.5, 5.5),
                pt(-5.5, -0.5),
            ];
            painter.add(PathShape::closed_line(tag, stroke));
            painter.circle_filled(pt(-2.5, -2.5), 1.0 * s, color);
        }
        Icon::ZoomIn => {
            painter.line_segment([pt(-4.5, 0.0), pt(4.5, 0.0)], stroke);
            painter.line_segment([pt(0.0, -4.5), pt(0.0, 4.5)], stroke);
        }
        Icon::ZoomOut => {
            painter.line_segment([pt(-4.5, 0.0), pt(4.5, 0.0)], stroke);
        }
        Icon::Sidebar => {
            painter.rect_stroke(
                Rect::from_min_max(pt(-6.0, -5.0), pt(6.0, 5.0)),
                CornerRadius::same(2),
                stroke,
                StrokeKind::Middle,
            );
            painter.line_segment([pt(-1.8, -5.0), pt(-1.8, 5.0)], stroke);
            painter.line_segment([pt(-4.5, -2.2), pt(-3.0, -2.2)], stroke);
            painter.line_segment([pt(-4.5, 0.2), pt(-3.0, 0.2)], stroke);
        }
        Icon::Code => {
            painter.add(PathShape::line(
                vec![pt(-3.0, -3.2), pt(-6.0, 0.0), pt(-3.0, 3.2)],
                stroke,
            ));
            painter.line_segment([pt(-1.2, 4.0), pt(1.2, -4.0)], stroke);
            painter.add(PathShape::line(
                vec![pt(3.0, -3.2), pt(6.0, 0.0), pt(3.0, 3.2)],
                stroke,
            ));
        }
        Icon::Quote => {
            for x in [-3.2, 1.8] {
                painter.rect_filled(
                    Rect::from_min_max(pt(x, -3.2), pt(x + 2.4, -0.5)),
                    CornerRadius::same(1),
                    color,
                );
                painter.line_segment([pt(x + 2.0, -0.5), pt(x + 0.6, 2.8)], stroke);
            }
        }
        Icon::BulletList => {
            for dy in [-4.0, 0.0, 4.0] {
                painter.circle_filled(pt(-4.5, dy), 1.1 * s, color);
                painter.line_segment([pt(-1.5, dy), pt(5.5, dy)], stroke);
            }
        }
        Icon::NumberedList => {
            for (i, dy) in [-4.0, 0.0, 4.0].iter().enumerate() {
                painter.text(
                    pt(-4.5, *dy),
                    Align2::CENTER_CENTER,
                    format!("{}", i + 1),
                    FontId::new(6.5 * s, semibold_family()),
                    color,
                );
                painter.line_segment([pt(-1.5, *dy), pt(5.5, *dy)], stroke);
            }
        }
        Icon::Settings => {
            const TEETH: usize = 6;
            const STEP: f32 = std::f32::consts::TAU / TEETH as f32;
            const TIP_HALF: f32 = 0.14;
            const VALLEY_START: f32 = 0.30;
            const R_OUTER: f32 = 5.8;
            const R_ROOT: f32 = 3.9;
            const R_BORE: f32 = 1.85;

            let mut outline = Vec::with_capacity(TEETH * 4);
            for i in 0..TEETH {
                let base = (i as f32) * STEP - std::f32::consts::FRAC_PI_2;
                for (angle, radius) in [
                    (base - TIP_HALF, R_OUTER),
                    (base + TIP_HALF, R_OUTER),
                    (base + VALLEY_START, R_ROOT),
                    (base + STEP - VALLEY_START, R_ROOT),
                ] {
                    let (sin, cos) = angle.sin_cos();
                    outline.push(pt(cos * radius, sin * radius));
                }
            }
            painter.add(PathShape::closed_line(outline, stroke));
            painter.circle_stroke(c, R_BORE * s, stroke);
        }
        Icon::LineNumbers => {
            painter.line_segment([pt(-1.8, -5.5), pt(-1.8, 5.5)], stroke);
            for (i, dy) in [-4.0, 0.0, 4.0].iter().enumerate() {
                painter.text(
                    pt(-4.5, *dy),
                    Align2::CENTER_CENTER,
                    format!("{}", i + 1),
                    FontId::new(5.8 * s, semibold_family()),
                    color,
                );
                painter.line_segment([pt(0.2, *dy), pt(5.5, *dy)], stroke);
            }
        }
        Icon::MoveToTop => {
            painter.line_segment([pt(-4.5, -5.0), pt(4.5, -5.0)], stroke);
            painter.line_segment([pt(0.0, 5.0), pt(0.0, -2.0)], stroke);
            painter.add(PathShape::line(
                vec![pt(-3.2, 1.2), pt(0.0, -2.0), pt(3.2, 1.2)],
                stroke,
            ));
        }
        Icon::MoveUp => {
            painter.line_segment([pt(0.0, 4.5), pt(0.0, -4.5)], stroke);
            painter.add(PathShape::line(
                vec![pt(-3.5, -1.0), pt(0.0, -4.5), pt(3.5, -1.0)],
                stroke,
            ));
        }
        Icon::MoveDown => {
            painter.line_segment([pt(0.0, -4.5), pt(0.0, 4.5)], stroke);
            painter.add(PathShape::line(
                vec![pt(-3.5, 1.0), pt(0.0, 4.5), pt(3.5, 1.0)],
                stroke,
            ));
        }
        Icon::MoveToBottom => {
            painter.line_segment([pt(-4.5, 5.0), pt(4.5, 5.0)], stroke);
            painter.line_segment([pt(0.0, -5.0), pt(0.0, 2.0)], stroke);
            painter.add(PathShape::line(
                vec![pt(-3.2, -1.2), pt(0.0, 2.0), pt(3.2, -1.2)],
                stroke,
            ));
        }
        Icon::Checkbox => {
            painter.rect_stroke(
                Rect::from_min_max(pt(-5.5, -5.5), pt(5.5, 5.5)),
                CornerRadius::same(2),
                stroke,
                StrokeKind::Middle,
            );
            painter.add(PathShape::line(
                vec![pt(-3.0, 0.2), pt(-0.8, 2.6), pt(3.2, -2.2)],
                stroke,
            ));
        }
        Icon::Divider => {
            painter.line_segment([pt(-5.5, -3.8), pt(5.5, -3.8)], Stroke::new(1.1 * s, color));
            painter.line_segment([pt(-6.0, 0.0), pt(6.0, 0.0)], Stroke::new(1.8 * s, color));
            painter.line_segment([pt(-5.5, 3.8), pt(5.5, 3.8)], Stroke::new(1.1 * s, color));
        }
        Icon::Link => {
            painter.add(PathShape::line(
                vec![
                    pt(-1.0, -3.2),
                    pt(-4.2, -3.2),
                    pt(-5.5, 0.0),
                    pt(-4.2, 3.2),
                    pt(-1.0, 3.2),
                ],
                stroke,
            ));
            painter.add(PathShape::line(
                vec![
                    pt(1.0, -3.2),
                    pt(4.2, -3.2),
                    pt(5.5, 0.0),
                    pt(4.2, 3.2),
                    pt(1.0, 3.2),
                ],
                stroke,
            ));
            painter.line_segment([pt(-2.5, 0.0), pt(2.5, 0.0)], stroke);
        }
        Icon::Attachment => {
            painter.add(PathShape::line(
                vec![
                    pt(2.8, -3.0),
                    pt(2.8, 2.5),
                    pt(0.0, 5.2),
                    pt(-2.8, 2.5),
                    pt(-2.8, -3.8),
                    pt(-0.4, -5.8),
                    pt(1.8, -3.8),
                    pt(1.8, 1.5),
                    pt(0.2, 3.0),
                    pt(-1.2, 1.5),
                    pt(-1.2, -2.5),
                ],
                stroke,
            ));
        }
        Icon::Ribbon => {
            painter.rect_stroke(
                Rect::from_min_max(pt(-6.0, -4.5), pt(6.0, 4.5)),
                CornerRadius::same(2),
                stroke,
                StrokeKind::Middle,
            );
            painter.line_segment([pt(-6.0, -1.0), pt(6.0, -1.0)], stroke);
            painter.line_segment([pt(-3.5, -2.8), pt(-1.5, -2.8)], stroke);
            painter.line_segment([pt(0.5, -2.8), pt(3.5, -2.8)], stroke);
        }
        Icon::Search => {
            painter.circle_stroke(pt(-1.0, -1.0), 4.0 * s, stroke);
            painter.line_segment([pt(1.85, 1.85), pt(5.2, 5.2)], stroke);
        }
        Icon::Close => {
            painter.line_segment([pt(-4.2, -4.2), pt(4.2, 4.2)], stroke);
            painter.line_segment([pt(4.2, -4.2), pt(-4.2, 4.2)], stroke);
        }
        Icon::Folder => {
            let pts = vec![
                pt(-5.8, -3.8),
                pt(-5.8, 4.5),
                pt(5.8, 4.5),
                pt(5.8, -2.0),
                pt(0.2, -2.0),
                pt(-1.2, -3.8),
            ];
            painter.add(PathShape::closed_line(pts, stroke));
        }
        Icon::Info => {
            painter.circle_stroke(c, 5.5 * s, stroke);
            painter.circle_filled(pt(0.0, -2.6), 0.95 * s, color);
            painter.line_segment([pt(0.0, -0.4), pt(0.0, 3.2)], stroke);
        }
        Icon::Paste => {
            painter.rect_stroke(
                Rect::from_min_max(pt(-4.2, -3.5), pt(4.2, 5.5)),
                CornerRadius::same(1),
                stroke,
                StrokeKind::Middle,
            );
            painter.rect_stroke(
                Rect::from_min_max(pt(-2.0, -5.5), pt(2.0, -3.5)),
                CornerRadius::same(1),
                stroke,
                StrokeKind::Middle,
            );
            painter.line_segment([pt(-2.2, 0.2), pt(2.2, 0.2)], stroke);
            painter.line_segment([pt(-2.2, 2.8), pt(1.5, 2.8)], stroke);
        }
        Icon::Undo => {
            // Curved arrow pointing left
            let pts = vec![
                pt(-4.5, -1.5),
                pt(1.5, -1.5),
                pt(3.8, -0.5),
                pt(4.5, 1.5),
                pt(3.8, 3.5),
                pt(1.5, 4.5),
                pt(-2.0, 4.5),
            ];
            painter.add(PathShape::line(pts, stroke));
            painter.line_segment([pt(-4.5, -1.5), pt(-1.5, -4.5)], stroke);
            painter.line_segment([pt(-4.5, -1.5), pt(-1.5, 1.5)], stroke);
        }
        Icon::Redo => {
            // Curved arrow pointing right
            let pts = vec![
                pt(4.5, -1.5),
                pt(-1.5, -1.5),
                pt(-3.8, -0.5),
                pt(-4.5, 1.5),
                pt(-3.8, 3.5),
                pt(-1.5, 4.5),
                pt(2.0, 4.5),
            ];
            painter.add(PathShape::line(pts, stroke));
            painter.line_segment([pt(4.5, -1.5), pt(1.5, -4.5)], stroke);
            painter.line_segment([pt(4.5, -1.5), pt(1.5, 1.5)], stroke);
        }
        Icon::FolderPlus => {
            let pts = vec![
                pt(-6.0, -4.5),
                pt(-1.5, -4.5),
                pt(0.0, -2.5),
                pt(6.0, -2.5),
                pt(6.0, 4.5),
                pt(-6.0, 4.5),
            ];
            painter.add(PathShape::closed_line(pts, stroke));
            painter.line_segment([pt(0.0, -0.5), pt(0.0, 2.7)], stroke);
            painter.line_segment([pt(-1.6, 1.1), pt(1.6, 1.1)], stroke);
        }
        Icon::Lock => {
            painter.rect_stroke(
                Rect::from_min_max(pt(-4.2, -0.5), pt(4.2, 5.2)),
                CornerRadius::same(1),
                stroke,
                StrokeKind::Middle,
            );
            let shackle = vec![
                pt(-2.5, -0.5),
                pt(-2.5, -3.2),
                pt(-1.4, -4.8),
                pt(1.4, -4.8),
                pt(2.5, -3.2),
                pt(2.5, -0.5),
            ];
            painter.add(PathShape::line(shackle, stroke));
            painter.circle_filled(pt(0.0, 2.3), 0.95 * s, color);
        }
        Icon::Unlock => {
            painter.rect_stroke(
                Rect::from_min_max(pt(-4.2, -0.5), pt(4.2, 5.2)),
                CornerRadius::same(1),
                stroke,
                StrokeKind::Middle,
            );
            let shackle = vec![
                pt(-2.5, -0.5),
                pt(-2.5, -3.2),
                pt(-1.4, -4.8),
                pt(1.4, -4.8),
                pt(2.5, -3.2),
            ];
            painter.add(PathShape::line(shackle, stroke));
            painter.circle_filled(pt(0.0, 2.3), 0.95 * s, color);
        }
        Icon::Font => {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                "Aa",
                FontId::new(10.5 * s, semibold_family()),
                color,
            );
        }
        Icon::Trash => {
            painter.line_segment([pt(-5.0, -3.5), pt(5.0, -3.5)], stroke);
            painter.add(PathShape::line(
                vec![pt(-2.0, -3.5), pt(-2.0, -5.2), pt(2.0, -5.2), pt(2.0, -3.5)],
                stroke,
            ));
            painter.add(PathShape::line(
                vec![pt(-4.0, -3.5), pt(-3.2, 5.2), pt(3.2, 5.2), pt(4.0, -3.5)],
                stroke,
            ));
            painter.line_segment([pt(-1.3, -1.2), pt(-1.1, 3.2)], stroke);
            painter.line_segment([pt(1.3, -1.2), pt(1.1, 3.2)], stroke);
        }
        Icon::Note => {
            painter.add(PathShape::closed_line(
                vec![
                    pt(-4.5, -5.5),
                    pt(1.5, -5.5),
                    pt(4.5, -2.5),
                    pt(4.5, 5.5),
                    pt(-4.5, 5.5),
                ],
                stroke,
            ));
            painter.add(PathShape::line(
                vec![pt(1.5, -5.5), pt(1.5, -2.5), pt(4.5, -2.5)],
                stroke,
            ));
            painter.line_segment([pt(-2.5, 0.5), pt(2.5, 0.5)], stroke);
            painter.line_segment([pt(-2.5, 2.8), pt(1.2, 2.8)], stroke);
        }
        Icon::ChevronDown => {
            painter.add(PathShape::line(
                vec![pt(-4.0, -2.0), pt(0.0, 2.5), pt(4.0, -2.0)],
                stroke,
            ));
        }
    }
}
