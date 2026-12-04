use crate::document::{LinkKind, LinkTarget};
use crate::notebook::{NoteId, Notebook};
use crate::theme::{clickable_cursor, Palette, ZoomLevel};
use crate::ui::UiCommand;
use egui::{
    ColorImage, Context, CornerRadius, RichText, Sense, Stroke, TextureHandle, TextureOptions, Vec2,
};
use std::collections::{HashMap, HashSet};

const MAX_IMAGE_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_TEXTURE_SIDE: u32 = 2048;
const PHOTO_MAX_HEIGHT_BASE: f32 = 380.0;
const PHOTO_CARD_PAD: f32 = 8.0;

enum PhotoEntry {
    Loaded {
        texture: TextureHandle,
        pixel_size: [usize; 2],
        original_size: [usize; 2],
    },
    Failed {
        reason: String,
    },
}

/// Single-note cache of decoded GPU `TextureHandle`s and negative read/decode errors.
///
/// Invariant: holds entries only for `owner_note` and active local `is_image()` targets.
/// Switching notes, deselecting, or removing a link drops `TextureHandle`s immediately.
#[derive(Default)]
pub(super) struct PhotoCache {
    owner_note: Option<NoteId>,
    entries: HashMap<LinkTarget, PhotoEntry>,
    load_attempts: usize,
}

impl PhotoCache {
    /// Synchronizes cache ownership with the currently selected note ID.
    /// Must be called at the top of `editor::show` (even when no note is selected)
    /// so deleting or deselecting the last note drops GPU textures immediately.
    pub(super) fn sync_selected_note(&mut self, selected: Option<&NoteId>) {
        if self.owner_note.as_ref() != selected {
            self.entries.clear();
            self.owner_note = selected.cloned();
        }
    }

    fn retain_active(&mut self, active: &[LinkTarget]) {
        let keep: HashSet<&LinkTarget> = active.iter().collect();
        self.entries.retain(|k, _| keep.contains(k));
    }

    fn invalidate(&mut self, target: &LinkTarget) {
        self.entries.remove(target);
    }

    fn ensure_loaded(&mut self, ctx: &Context, notebook: &Notebook, target: &LinkTarget) {
        if !self.entries.contains_key(target) {
            self.load_attempts += 1;
            let entry = load_local_photo_entry(ctx, notebook, target);
            self.entries.insert(target.clone(), entry);
        }
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[cfg(test)]
    pub(super) fn is_failed(&self, target: &LinkTarget) -> bool {
        matches!(self.entries.get(target), Some(PhotoEntry::Failed { .. }))
    }

    #[cfg(test)]
    pub(super) fn load_attempts(&self) -> usize {
        self.load_attempts
    }
}

/// Computes aspect-preserving display size fitted within `(max_width, max_height)`
/// without upscaling past `pixel_size * max_upscale`.
pub(super) fn fit_photo_size(
    pixel_size: [usize; 2],
    max_width: f32,
    max_height: f32,
    max_upscale: f32,
) -> Vec2 {
    let w = pixel_size[0].max(1) as f32;
    let h = pixel_size[1].max(1) as f32;
    let mw = max_width.max(1.0);
    let mh = max_height.max(1.0);
    let scale = (mw / w).min(mh / h).min(max_upscale.max(1.0));
    Vec2::new((w * scale).max(1.0), (h * scale).max(1.0))
}

/// Renders local photo cards (for `Attachment`/`File` targets where `is_image()` is true)
/// and non-photo/URL link pills inside the caller's `show_prose_column` UI.
pub(super) fn show_attachments_section(
    ui: &mut egui::Ui,
    note_id: &NoteId,
    notebook: &Notebook,
    cache: &mut PhotoCache,
    zoom: ZoomLevel,
    palette: &Palette,
    out_cmds: &mut Vec<UiCommand>,
) {
    let Some(note) = notebook.selected() else {
        return;
    };
    let links = note.body().links();
    if links.is_empty() {
        cache.retain_active(&[]);
        return;
    }

    let mut local_photos: Vec<LinkTarget> = Vec::new();
    let mut seen_photos: HashSet<LinkTarget> = HashSet::new();
    let mut pill_links: Vec<LinkTarget> = Vec::new();
    let mut seen_pills: HashSet<LinkTarget> = HashSet::new();

    for link in links {
        if link.target.is_image() && link.target.kind() != LinkKind::Url {
            if seen_photos.insert(link.target.clone()) {
                local_photos.push(link.target.clone());
            }
        } else if seen_pills.insert(link.target.clone()) {
            pill_links.push(link.target.clone());
        }
    }

    cache.sync_selected_note(Some(note_id));
    cache.retain_active(&local_photos);

    ui.add_space(12.0);
    ui.separator();
    ui.add_space(6.0);

    if !local_photos.is_empty() {
        ui.label(
            RichText::new("Photos")
                .small()
                .color(palette.muted_foreground),
        );
        ui.add_space(4.0);

        let max_img_w = (ui.available_width() - PHOTO_CARD_PAD * 2.0).max(48.0);
        let max_img_h = PHOTO_MAX_HEIGHT_BASE * zoom.scale();
        let max_upscale = zoom.scale().max(1.0);
        let mut retry_target: Option<LinkTarget> = None;

        for target in &local_photos {
            cache.ensure_loaded(ui.ctx(), notebook, target);
            let label = target_display_name(target);
            let card_label = format!("Photo: {label}");

            let frame_resp = egui::Frame::NONE
                .fill(palette.muted)
                .stroke(Stroke::new(1.0_f32, palette.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(PHOTO_CARD_PAD as i8))
                .show(ui, |ui| match cache.entries.get(target) {
                    Some(PhotoEntry::Loaded {
                        texture,
                        pixel_size,
                        original_size,
                    }) => {
                        let display_size =
                            fit_photo_size(*pixel_size, max_img_w, max_img_h, max_upscale);
                        let (img_rect, img_resp) =
                            ui.allocate_exact_size(display_size, Sense::click());
                        if ui.is_rect_visible(img_rect) {
                            egui::Image::from_texture((texture.id(), display_size))
                                .corner_radius(CornerRadius::same(6))
                                .paint_at(ui, img_rect);
                        }
                        img_resp.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::Button,
                                true,
                                card_label.as_str(),
                            )
                        });
                        let img_resp = clickable_cursor(img_resp)
                            .on_hover_text(format!("{} (Click to open)", target.as_str()));
                        if img_resp.clicked() {
                            out_cmds.push(UiCommand::OpenTarget(target.clone()));
                        }
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!(
                                "{label} ({}×{})",
                                original_size[0], original_size[1]
                            ))
                            .small()
                            .color(palette.muted_foreground),
                        );
                    }
                    Some(PhotoEntry::Failed { reason }) => {
                        ui.horizontal_wrapped(|ui| {
                            let open_btn = egui::Button::new(RichText::new(&card_label).small())
                                .fill(palette.background)
                                .stroke(Stroke::new(1.0_f32, palette.border))
                                .corner_radius(6.0);
                            if ui.add(open_btn).on_hover_text(target.as_str()).clicked() {
                                out_cmds.push(UiCommand::OpenTarget(target.clone()));
                            }
                            ui.label(
                                RichText::new(reason)
                                    .small()
                                    .color(palette.muted_foreground),
                            );
                            if ui.small_button("Retry").clicked() {
                                retry_target = Some(target.clone());
                            }
                        });
                    }
                    None => {}
                });
            let _ = frame_resp;
            ui.add_space(6.0);
        }

        if let Some(target) = retry_target {
            cache.invalidate(&target);
        }
    }

    if !pill_links.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Links & Attachments:")
                    .small()
                    .color(palette.muted_foreground),
            );
            for target in &pill_links {
                let label = target_display_name(target);
                let prefix = if target.is_image() { "Photo: " } else { "" };
                let btn = egui::Button::new(RichText::new(format!("{prefix}{label}")).small())
                    .fill(palette.muted)
                    .stroke(Stroke::new(1.0_f32, palette.border))
                    .corner_radius(6.0);
                if ui.add(btn).on_hover_text(target.as_str()).clicked() {
                    out_cmds.push(UiCommand::OpenTarget(target.clone()));
                }
            }
        });
    }
}

fn target_display_name(target: &LinkTarget) -> &str {
    target
        .as_str()
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(target.as_str())
}

fn load_local_photo_entry(ctx: &Context, notebook: &Notebook, target: &LinkTarget) -> PhotoEntry {
    let Some(path) = notebook.resolve_target_path(target) else {
        return PhotoEntry::Failed {
            reason: "Invalid attachment path".to_string(),
        };
    };
    let meta = match std::fs::metadata(&path) {
        Ok(m) => m,
        Err(err) => {
            return PhotoEntry::Failed {
                reason: format!("Unavailable: {err}"),
            };
        }
    };
    if !meta.is_file() {
        return PhotoEntry::Failed {
            reason: "Target is not a file".to_string(),
        };
    }
    if meta.len() > MAX_IMAGE_FILE_BYTES {
        return PhotoEntry::Failed {
            reason: "Image exceeds 32 MiB preview limit".to_string(),
        };
    }
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(err) => {
            return PhotoEntry::Failed {
                reason: format!("Read failed: {err}"),
            };
        }
    };
    let dyn_img = match image::load_from_memory(&bytes) {
        Ok(img) => img,
        Err(err) => {
            return PhotoEntry::Failed {
                reason: format!("Unsupported or corrupt image: {err}"),
            };
        }
    };
    let original_size = [dyn_img.width() as usize, dyn_img.height() as usize];
    let resized = if dyn_img.width() > MAX_TEXTURE_SIDE || dyn_img.height() > MAX_TEXTURE_SIDE {
        dyn_img.resize(
            MAX_TEXTURE_SIDE,
            MAX_TEXTURE_SIDE,
            image::imageops::FilterType::Triangle,
        )
    } else {
        dyn_img
    };
    let rgba = resized.to_rgba8();
    let pixel_size = [rgba.width() as usize, rgba.height() as usize];
    let color_image = ColorImage::from_rgba_unmultiplied(pixel_size, rgba.as_raw());
    let tex_name = format!("inki-photo:{}", target.as_str());
    let texture = ctx.load_texture(tex_name, color_image, TextureOptions::LINEAR);
    PhotoEntry::Loaded {
        texture,
        pixel_size,
        original_size,
    }
}
