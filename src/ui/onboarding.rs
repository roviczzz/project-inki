use super::platform::AppSettings;
use super::UiCommand;
use crate::theme::{
    brand_family, clickable_cursor, paint_animated_checkbox, paint_icon, primary_button,
    semibold_family, FontPreference, FrameScale, Icon, ModalTransition, PageTransition, Palette,
    ThemeMode,
};
use egui::{
    Align, Align2, Color32, Id, Key, Layout, Margin, Modifiers, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, Vec2,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(super) enum OnboardingStep {
    #[default]
    Welcome,
    Appearance,
    QuickTour,
    Ready,
}

impl OnboardingStep {
    pub(super) const ALL: [Self; 4] = [
        Self::Welcome,
        Self::Appearance,
        Self::QuickTour,
        Self::Ready,
    ];

    pub(super) const fn index(self) -> usize {
        match self {
            Self::Welcome => 0,
            Self::Appearance => 1,
            Self::QuickTour => 2,
            Self::Ready => 3,
        }
    }

    pub(super) const fn next(self) -> Option<Self> {
        match self {
            Self::Welcome => Some(Self::Appearance),
            Self::Appearance => Some(Self::QuickTour),
            Self::QuickTour => Some(Self::Ready),
            Self::Ready => None,
        }
    }

    pub(super) const fn prev(self) -> Option<Self> {
        match self {
            Self::Welcome => None,
            Self::Appearance => Some(Self::Welcome),
            Self::QuickTour => Some(Self::Appearance),
            Self::Ready => Some(Self::QuickTour),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OnboardingState {
    pub open: bool,
    pub step: OnboardingStep,
    pub create_starter_note: bool,
}

impl OnboardingState {
    pub(super) fn new(open: bool) -> Self {
        Self {
            open,
            step: OnboardingStep::Welcome,
            create_starter_note: true,
        }
    }

    pub(super) fn open(&mut self) {
        self.open = true;
        self.step = OnboardingStep::Welcome;
        self.create_starter_note = true;
    }

    pub(super) fn close(&mut self) {
        self.open = false;
    }

    pub(super) fn advance(&mut self) -> bool {
        if let Some(next) = self.step.next() {
            self.step = next;
            true
        } else {
            false
        }
    }

    pub(super) fn go_back(&mut self) -> bool {
        if let Some(prev) = self.step.prev() {
            self.step = prev;
            true
        } else {
            false
        }
    }
}

pub(super) fn starter_note_markdown() -> &'static str {
    "# Welcome to Inki\n\n\
Inki stores your notes locally in plain, portable files with rich markdown editing.\n\n\
## Quick checklist\n\n\
- [x] Pick your theme and font\n\
- [ ] Press `Ctrl+K` (or `Cmd+K`) to open the Command Palette\n\
- [ ] Press `Ctrl+N` (or `Cmd+N`) to create a new note\n\
- [ ] Organize notes with folders, labels, or passcode-locked folders\n\n\
## Writing tips\n\n\
Type `# ` for headings, `- ` for bullet lists, `[] ` for checklists, and `**bold**` or `*italic*` for inline formatting.\n"
}

pub(super) fn show(
    ctx: &egui::Context,
    state: &mut OnboardingState,
    app_settings: AppSettings,
    palette: &Palette,
    logo_texture: Option<&egui::TextureHandle>,
    out_cmds: &mut Vec<UiCommand>,
) {
    let Some(transition) =
        ModalTransition::begin(ctx, Id::new("onboarding-modal-anim"), state.open)
    else {
        return;
    };

    if transition.interactive {
        let mut skip = false;
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                skip = true;
            }
        });
        if skip {
            state.close();
            out_cmds.push(UiCommand::SkipOnboarding);
            ctx.request_repaint();
        }
    }

    let screen = ctx.screen_rect();
    let scrim_sense = if transition.interactive {
        Sense::click()
    } else {
        Sense::empty()
    };
    egui::Area::new(Id::new("onboarding-scrim"))
        .order(egui::Order::Middle)
        .interactable(transition.interactive)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let _ = ui.allocate_rect(screen, scrim_sense);
            ui.painter().rect_filled(
                screen,
                egui::CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(0, 0, 0, transition.scrim_alpha(140)),
            );
        });

    let modal_w = (screen.width() - 32.0).clamp(320.0, 540.0);
    let modal_h = (screen.height() - 48.0).clamp(320.0, 440.0);

    let (modal_frame, _) = FrameScale::MODAL.container(10);
    let modal_frame = transition.frame(
        modal_frame,
        palette.popover,
        Stroke::new(1.0_f32, palette.border),
    );

    egui::Window::new("Welcome to Inki")
        .id(Id::new("inki-onboarding-modal"))
        .order(egui::Order::Foreground)
        .interactable(transition.interactive)
        .collapsible(false)
        .resizable(false)
        .title_bar(false)
        .anchor(Align2::CENTER_CENTER, [0.0, transition.slide_y(12.0)])
        .fixed_size([modal_w, modal_h])
        .frame(modal_frame)
        .show(ctx, |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            transition.apply_content_opacity(ui);

            egui::TopBottomPanel::top("onboarding-header")
                .frame(egui::Frame::NONE.inner_margin(Margin::symmetric(8, 6)))
                .show_separator_line(false)
                .show_inside(ui, |ui| {
                    show_step_header(ui, state.step, palette);
                });

            egui::TopBottomPanel::bottom("onboarding-footer")
                .frame(egui::Frame::NONE.inner_margin(Margin::symmetric(8, 6)))
                .show_separator_line(false)
                .show_inside(ui, |ui| {
                    ui.separator();
                    ui.add_space(6.0);
                    show_footer(ui, state, palette, out_cmds);
                });

            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.inner_margin(Margin::symmetric(12, 10)))
                .show_inside(ui, |ui| {
                    let page = PageTransition::begin(
                        ui.ctx(),
                        Id::new("onboarding-page-anim"),
                        &state.step,
                    );
                    egui::ScrollArea::vertical()
                        .id_salt(("onboarding-step-scroll", state.step))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            page.apply_opacity(ui);
                            let dy = page.slide_y(6.0);
                            if dy > 0.0 {
                                ui.add_space(dy);
                            }
                            match state.step {
                                OnboardingStep::Welcome => {
                                    show_welcome_step(ui, palette, logo_texture);
                                }
                                OnboardingStep::Appearance => {
                                    show_appearance_step(ui, app_settings, palette, out_cmds);
                                }
                                OnboardingStep::QuickTour => {
                                    show_quick_tour_step(ui, palette);
                                }
                                OnboardingStep::Ready => {
                                    show_ready_step(ui, state, palette);
                                }
                            }
                        });
                });
        });
}

fn show_step_header(ui: &mut egui::Ui, step: OnboardingStep, palette: &Palette) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!(
                "Step {} of {}",
                step.index() + 1,
                OnboardingStep::ALL.len()
            ))
            .small()
            .color(palette.muted_foreground),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for candidate in OnboardingStep::ALL.into_iter().rev() {
                let is_current = candidate == step;
                let color = if is_current {
                    palette.brand_accent
                } else if candidate.index() < step.index() {
                    palette.foreground
                } else {
                    palette.border
                };
                let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 3.5, color);
            }
        });
    });
}

const HERO_TITLE_SIZE: f32 = 22.0;
const HERO_SUBTITLE_SIZE: f32 = 13.5;
const PAGE_TITLE_SIZE: f32 = 18.0;
const CARD_TITLE_SIZE: f32 = 13.5;

fn page_title_text(text: &str, palette: &Palette) -> RichText {
    RichText::new(text)
        .size(PAGE_TITLE_SIZE)
        .family(brand_family())
        .color(palette.foreground)
}

fn page_subtitle_text(text: &str, palette: &Palette) -> RichText {
    RichText::new(text).small().color(palette.muted_foreground)
}

fn section_title_text(text: &str, palette: &Palette) -> RichText {
    RichText::new(text)
        .size(CARD_TITLE_SIZE)
        .family(semibold_family())
        .color(palette.foreground)
}

fn card_body_text(text: &str, palette: &Palette) -> RichText {
    RichText::new(text).small().color(palette.muted_foreground)
}

fn show_welcome_step(
    ui: &mut egui::Ui,
    palette: &Palette,
    logo_texture: Option<&egui::TextureHandle>,
) {
    ui.add_space(16.0);
    ui.vertical_centered(|ui| {
        if let Some(tex) = logo_texture {
            ui.add(
                egui::Image::new(egui::load::SizedTexture::new(
                    tex.id(),
                    egui::vec2(52.0, 52.0),
                ))
                .corner_radius(egui::CornerRadius::same(10)),
            );
            ui.add_space(12.0);
        }
        ui.label(
            RichText::new("Welcome to Inki")
                .size(HERO_TITLE_SIZE)
                .family(brand_family())
                .color(palette.foreground),
        );
        ui.add_space(8.0);
        ui.label(
            RichText::new(
                "A fast, local-first desktop notebook with rich markdown editing. \
                 Take a moment to set up your workspace or skip straight to writing.",
            )
            .size(HERO_SUBTITLE_SIZE)
            .color(palette.muted_foreground),
        );
    });
}

fn show_appearance_step(
    ui: &mut egui::Ui,
    app_settings: AppSettings,
    palette: &Palette,
    out_cmds: &mut Vec<UiCommand>,
) {
    ui.label(page_title_text("Make it yours", palette));
    ui.add_space(4.0);
    ui.label(page_subtitle_text(
        "Changes apply immediately so you can preview them as you choose.",
        palette,
    ));
    ui.add_space(16.0);

    ui.label(section_title_text("Theme", palette));
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        for mode in ThemeMode::ALL {
            let selected = app_settings.theme_mode == mode;
            let icon = match mode {
                ThemeMode::Light => Icon::ThemeSun,
                ThemeMode::Dark => Icon::ThemeMoon,
            };
            if option_card_button(ui, Some(icon), None, mode.label(), selected, palette).clicked()
                && !selected
            {
                out_cmds.push(UiCommand::SetThemeMode(mode));
            }
        }
    });

    ui.add_space(16.0);
    ui.label(section_title_text("Editor font", palette));
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        for pref in FontPreference::ALL {
            let selected = app_settings.font_preference == pref;
            if option_card_button(
                ui,
                None,
                pref.preview_family(),
                pref.label(),
                selected,
                palette,
            )
            .clicked()
                && !selected
            {
                out_cmds.push(UiCommand::SetFontPreference(pref));
            }
        }
    });
}

fn show_quick_tour_step(ui: &mut egui::Ui, palette: &Palette) {
    ui.label(page_title_text("A few things you can do", palette));
    ui.add_space(12.0);

    let highlights = [
        (
            Icon::NewNote,
            "Rich Markdown editing",
            "Write naturally with headings, checklists, code blocks, links, and inline images.",
        ),
        (
            Icon::CommandPalette,
            "Keyboard-first flow",
            "Use Ctrl+K (or Cmd+K) for the Command Palette and Ctrl+N (or Cmd+N) to start a new note.",
        ),
        (
            Icon::Folder,
            "Folders, labels & locks",
            "Group notes into colored folders, tag with labels, and protect sensitive folders with a passcode.",
        ),
    ];

    for (icon, title, body) in highlights {
        onboarding_info_card(ui, icon, title, body, palette);
        ui.add_space(8.0);
    }
}

fn show_ready_step(ui: &mut egui::Ui, state: &mut OnboardingState, palette: &Palette) {
    ui.label(page_title_text("You're all set", palette));
    ui.add_space(4.0);
    ui.label(page_subtitle_text(
        "Your notes stay on your device. You can revisit this guide anytime from Settings.",
        palette,
    ));
    ui.add_space(16.0);

    starter_note_toggle_card(
        ui,
        Icon::Note,
        "Create a \"Welcome to Inki\" starter note",
        "Includes a quick checklist and formatting cheat sheet.",
        &mut state.create_starter_note,
        palette,
    );
}

fn show_footer(
    ui: &mut egui::Ui,
    state: &mut OnboardingState,
    palette: &Palette,
    out_cmds: &mut Vec<UiCommand>,
) {
    ui.horizontal(|ui| {
        let skip_btn =
            egui::Button::new(RichText::new("Skip").color(palette.muted_foreground)).frame(false);
        if ui.add(skip_btn).clicked() {
            state.close();
            out_cmds.push(UiCommand::SkipOnboarding);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let primary_label = match state.step {
                OnboardingStep::Welcome => "Get started",
                OnboardingStep::Appearance | OnboardingStep::QuickTour => "Next",
                OnboardingStep::Ready => "Start writing",
            };
            if primary_button(ui, primary_label, palette).clicked() {
                if state.step == OnboardingStep::Ready {
                    let create_starter_note = state.create_starter_note;
                    state.close();
                    out_cmds.push(UiCommand::CompleteOnboarding {
                        create_starter_note,
                    });
                } else {
                    state.advance();
                }
            }

            if state.step.prev().is_some() {
                let back_btn =
                    egui::Button::new("Back").corner_radius(FrameScale::CONTROL.corner_radius());
                if ui.add(back_btn).clicked() {
                    state.go_back();
                }
            }
        });
    });
}

const CARD_ICON_BADGE_SIZE: f32 = 28.0;

fn paint_card_icon_badge_at(painter: &egui::Painter, center: Pos2, icon: Icon, palette: &Palette) {
    let rect = Rect::from_center_size(center, Vec2::splat(CARD_ICON_BADGE_SIZE));
    painter.rect(
        rect,
        FrameScale::CONTROL.corner_radius(),
        palette.card,
        Stroke::new(1.0_f32, palette.border),
        StrokeKind::Inside,
    );
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(16.0));
    paint_icon(painter, icon_rect, palette.foreground, icon);
}

fn onboarding_info_card(ui: &mut egui::Ui, icon: Icon, title: &str, body: &str, palette: &Palette) {
    const CARD_PAD_X: i8 = 12;
    const CARD_PAD_Y: i8 = 10;

    let mut frame = egui::Frame::NONE
        .fill(palette.muted)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .corner_radius(FrameScale::CONTROL.corner_radius())
        .inner_margin(Margin::symmetric(CARD_PAD_X, CARD_PAD_Y))
        .begin(ui);

    {
        let content_ui = &mut frame.content_ui;
        content_ui.set_width(content_ui.available_width());
        content_ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let _ = ui.allocate_exact_size(Vec2::splat(CARD_ICON_BADGE_SIZE), Sense::hover());
            ui.vertical(|ui| {
                ui.label(section_title_text(title, palette));
                ui.add_space(2.0);
                ui.label(card_body_text(body, palette));
            });
        });
    }

    let card_rect = frame.allocate_space(ui).rect;
    frame.paint(ui);
    if ui.is_rect_visible(card_rect) {
        let badge_center = Pos2::new(
            card_rect.min.x + CARD_PAD_X as f32 + CARD_ICON_BADGE_SIZE * 0.5,
            card_rect.center().y,
        );
        paint_card_icon_badge_at(ui.painter(), badge_center, icon, palette);
    }
}

fn starter_note_toggle_card(
    ui: &mut egui::Ui,
    icon: Icon,
    title: &str,
    subtitle: &str,
    checked: &mut bool,
    palette: &Palette,
) -> egui::Response {
    const CHECKBOX_SIZE: f32 = 20.0;
    const CARD_PAD_X: i8 = 12;
    const CARD_PAD_Y: i8 = 10;

    let mut frame = egui::Frame::NONE
        .fill(palette.muted)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .corner_radius(FrameScale::CONTROL.corner_radius())
        .inner_margin(Margin::symmetric(CARD_PAD_X, CARD_PAD_Y))
        .begin(ui);

    {
        let content_ui = &mut frame.content_ui;
        content_ui.set_width(content_ui.available_width());
        content_ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let _ = ui.allocate_exact_size(Vec2::splat(CARD_ICON_BADGE_SIZE), Sense::hover());

            let text_width = (ui.available_width() - CHECKBOX_SIZE - 12.0).max(80.0);
            ui.allocate_ui_with_layout(
                Vec2::new(text_width, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(text_width);
                    ui.label(section_title_text(title, palette));
                    ui.add_space(2.0);
                    ui.label(card_body_text(subtitle, palette));
                },
            );
        });
    }

    let card_rect = frame.allocate_space(ui).rect;
    let resp = ui.interact(
        card_rect,
        ui.id().with("onboarding-starter-note-card"),
        Sense::click(),
    );
    if resp.clicked() {
        *checked = !*checked;
    }

    let hover_duration = if ui.ctx().style().animation_time == 0.0 {
        0.0
    } else {
        0.16
    };
    let hover_t = ui.ctx().animate_bool_with_time_and_easing(
        ui.id().with("onboarding-starter-note-hover"),
        resp.hovered(),
        hover_duration,
        egui::emath::easing::cubic_in_out,
    );
    frame.frame.fill = palette.muted.lerp_to_gamma(palette.accent, hover_t);
    frame.frame.stroke = Stroke::new(
        1.0_f32,
        palette.border.lerp_to_gamma(palette.brand_accent, hover_t),
    );
    frame.paint(ui);

    if ui.is_rect_visible(card_rect) {
        let badge_center = Pos2::new(
            card_rect.min.x + CARD_PAD_X as f32 + CARD_ICON_BADGE_SIZE * 0.5,
            card_rect.center().y,
        );
        paint_card_icon_badge_at(ui.painter(), badge_center, icon, palette);

        let cb_center = Pos2::new(
            card_rect.max.x - CARD_PAD_X as f32 - CHECKBOX_SIZE * 0.5,
            card_rect.center().y,
        );
        let cb_rect = Rect::from_center_size(cb_center, Vec2::splat(CHECKBOX_SIZE));
        paint_animated_checkbox(
            ui,
            cb_rect,
            resp.id.with("cb-anim"),
            *checked,
            resp.hovered(),
            palette,
        );
    }

    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *checked, title)
    });
    clickable_cursor(resp)
}

fn option_card_button(
    ui: &mut egui::Ui,
    icon: Option<Icon>,
    font_family: Option<egui::FontFamily>,
    label: &str,
    selected: bool,
    palette: &Palette,
) -> egui::Response {
    let fill = if selected {
        palette.accent
    } else {
        palette.muted
    };
    let stroke_color = if selected {
        palette.brand_accent
    } else {
        palette.border
    };
    let text_color = if selected {
        palette.foreground
    } else {
        palette.muted_foreground
    };

    let Some(icon) = icon else {
        let mut text = RichText::new(label).color(text_color);
        if let Some(family) = font_family {
            text = text.family(family);
        }
        let btn = egui::Button::new(text)
            .fill(fill)
            .stroke(Stroke::new(
                if selected { 1.5_f32 } else { 1.0_f32 },
                stroke_color,
            ))
            .corner_radius(FrameScale::CONTROL.corner_radius())
            .min_size(egui::vec2(104.0, 34.0));
        return clickable_cursor(ui.add(btn));
    };

    let icon_size = 15.0;
    let gap = 6.0;
    let mut font_id = egui::TextStyle::Button.resolve(ui.style());
    if let Some(family) = font_family {
        font_id.family = family;
    }
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_id.clone(), text_color);
    let content_w = icon_size + gap + galley.size().x;
    let size = Vec2::new((content_w + 24.0).max(104.0), 34.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let bg = if selected || hovered {
            palette.accent
        } else {
            palette.muted
        };
        let fg = if selected || hovered {
            palette.foreground
        } else {
            palette.muted_foreground
        };
        let stroke = Stroke::new(
            if selected { 1.5_f32 } else { 1.0_f32 },
            if selected {
                palette.brand_accent
            } else {
                palette.border
            },
        );
        ui.painter().rect(
            rect,
            FrameScale::CONTROL.corner_radius(),
            bg,
            stroke,
            StrokeKind::Inside,
        );

        let start_x = rect.center().x - content_w * 0.5;
        let icon_rect = Rect::from_center_size(
            Pos2::new(start_x + icon_size * 0.5, rect.center().y),
            Vec2::splat(icon_size),
        );
        paint_icon(ui.painter(), icon_rect, fg, icon);

        let text_pos = Pos2::new(
            start_x + icon_size + gap,
            rect.center().y - galley.size().y * 0.5,
        );
        let galley = if fg == text_color {
            galley
        } else {
            ui.painter().layout_no_wrap(label.to_owned(), font_id, fg)
        };
        ui.painter().galley(text_pos, galley, fg);
    }

    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, label)
    });
    clickable_cursor(resp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn onboarding_step_transitions_forward_and_backward() {
        let mut state = OnboardingState::new(true);
        assert_eq!(state.step, OnboardingStep::Welcome);
        assert!(!state.go_back());

        assert!(state.advance());
        assert_eq!(state.step, OnboardingStep::Appearance);
        assert!(state.advance());
        assert_eq!(state.step, OnboardingStep::QuickTour);
        assert!(state.advance());
        assert_eq!(state.step, OnboardingStep::Ready);
        assert!(!state.advance());

        assert!(state.go_back());
        assert_eq!(state.step, OnboardingStep::QuickTour);
        assert!(state.go_back());
        assert_eq!(state.step, OnboardingStep::Appearance);
        assert!(state.go_back());
        assert_eq!(state.step, OnboardingStep::Welcome);
    }

    #[test]
    fn escape_key_closes_onboarding_and_emits_skip_command() {
        let ctx = egui::Context::default();
        let settings = AppSettings::default();
        crate::theme::configure_egui(&ctx, settings.appearance());
        let palette = Palette::for_mode(ThemeMode::Light);
        let mut state = OnboardingState::new(true);
        let mut cmds = Vec::new();

        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 720.0),
            )),
            ..Default::default()
        };
        input.events.push(egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });

        let _ = ctx.run(input, |ctx| {
            show(ctx, &mut state, settings, &palette, None, &mut cmds);
        });

        assert!(!state.open);
        assert!(matches!(cmds.as_slice(), [UiCommand::SkipOnboarding]));
    }

    #[test]
    fn open_resets_step_to_welcome_and_starter_note_default() {
        let mut state = OnboardingState::new(false);
        state.step = OnboardingStep::Ready;
        state.create_starter_note = false;
        state.open();

        assert!(state.open);
        assert_eq!(state.step, OnboardingStep::Welcome);
        assert!(state.create_starter_note);
    }

    #[test]
    fn starter_note_card_toggles_on_container_click() {
        let ctx = egui::Context::default();
        let settings = AppSettings::default();
        crate::theme::configure_egui(&ctx, settings.appearance());
        let palette = Palette::for_mode(ThemeMode::Light);
        let mut checked = true;

        let base_input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(640.0, 480.0),
            )),
            ..Default::default()
        };

        let mut card_rect = Rect::NOTHING;
        let _ = ctx.run(base_input(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let resp = starter_note_toggle_card(
                    ui,
                    Icon::Note,
                    "Create a \"Welcome to Inki\" starter note",
                    "Includes a quick checklist and formatting cheat sheet.",
                    &mut checked,
                    &palette,
                );
                card_rect = resp.rect;
            });
        });
        assert!(card_rect.width() > 100.0);
        assert!(checked);

        // Click on the left/middle text area of the card (far away from the right-side checkbox).
        let click_pos = Pos2::new(card_rect.min.x + 60.0, card_rect.center().y);
        for expected in [false, true] {
            let mut down = base_input();
            down.events.push(egui::Event::PointerMoved(click_pos));
            down.events.push(egui::Event::PointerButton {
                pos: click_pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            });
            let _ = ctx.run(down, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    starter_note_toggle_card(
                        ui,
                        Icon::Note,
                        "Create a \"Welcome to Inki\" starter note",
                        "Includes a quick checklist and formatting cheat sheet.",
                        &mut checked,
                        &palette,
                    );
                });
            });

            let mut up = base_input();
            up.events.push(egui::Event::PointerMoved(click_pos));
            up.events.push(egui::Event::PointerButton {
                pos: click_pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            });
            let _ = ctx.run(up, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    starter_note_toggle_card(
                        ui,
                        Icon::Note,
                        "Create a \"Welcome to Inki\" starter note",
                        "Includes a quick checklist and formatting cheat sheet.",
                        &mut checked,
                        &palette,
                    );
                });
            });

            assert_eq!(checked, expected);
        }
    }

    #[test]
    fn all_onboarding_steps_render_in_light_and_dark_modes() {
        for mode in ThemeMode::ALL {
            let ctx = egui::Context::default();
            let settings = AppSettings {
                theme_mode: mode,
                ..AppSettings::default()
            };
            crate::theme::configure_egui(&ctx, settings.appearance());
            let palette = Palette::for_mode(mode);
            let mut state = OnboardingState::new(true);
            let mut cmds = Vec::new();

            for step in OnboardingStep::ALL {
                state.step = step;
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1024.0, 720.0),
                    )),
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| {
                    show(ctx, &mut state, settings, &palette, None, &mut cmds);
                });
            }
        }
    }
}
