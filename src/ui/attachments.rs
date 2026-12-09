use crate::document::LinkTarget;
use crate::notebook::{NoteId, Notebook};
use crate::theme::{clickable_cursor, Palette, ZoomLevel};
use crate::ui::UiCommand;
use egui::{
    ColorImage, Context, CornerRadius, RichText, Sense, Stroke, TextureHandle, TextureOptions, Vec2,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread::JoinHandle;

const MAX_IMAGE_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_TEXTURE_SIDE: u32 = 2048;
const MAX_CACHE_ENTRIES: usize = 32;
const MAX_CACHE_BYTES: usize = 96 * 1024 * 1024;
const MAX_PENDING_JOBS: usize = 32;
const PHOTO_THUMB_SIZE_BASE: f32 = 180.0;
const PHOTO_CARD_PAD: f32 = 8.0;

/// Borrowed view of a decoded GPU texture owned by `PhotoCache`.
pub(super) struct PhotoTexture<'a> {
    pub texture_id: egui::TextureId,
    pub pixel_size: [usize; 2],
    pub original_size: [usize; 2],
    _marker: std::marker::PhantomData<&'a TextureHandle>,
}

enum PhotoLoadState {
    Loading,
    Loaded {
        texture: TextureHandle,
        pixel_size: [usize; 2],
        original_size: [usize; 2],
        byte_size: usize,
    },
    Failed {
        reason: String,
    },
}

struct PhotoEntry {
    state: PhotoLoadState,
    referencing_notes: HashSet<NoteId>,
    last_used_tick: u64,
}

struct DecodedRgba {
    color_image: ColorImage,
    pixel_size: [usize; 2],
    original_size: [usize; 2],
    byte_size: usize,
}

#[cfg_attr(test, allow(dead_code))]
struct DecodeJob {
    target: LinkTarget,
    resolved_path: Option<PathBuf>,
    requested_for: NoteId,
    generation: u64,
    ctx: Context,
}

struct DecodeResult {
    target: LinkTarget,
    generation: u64,
    outcome: Result<DecodedRgba, String>,
}

struct DecodeQueueState {
    active_note: Option<NoteId>,
    pending: VecDeque<DecodeJob>,
    shutdown: bool,
}

#[cfg_attr(test, allow(dead_code))]
enum DecodeDriver {
    Background {
        queue: Arc<(Mutex<DecodeQueueState>, Condvar)>,
        completed_rx: mpsc::Receiver<DecodeResult>,
        worker: Option<JoinHandle<()>>,
    },
    #[cfg(test)]
    Inline,
}

impl Drop for DecodeDriver {
    fn drop(&mut self) {
        #[allow(irrefutable_let_patterns)]
        if let Self::Background { queue, worker, .. } = self {
            {
                let (lock, cvar) = &**queue;
                if let Ok(mut guard) = lock.lock() {
                    guard.shutdown = true;
                    cvar.notify_all();
                }
            }
            if let Some(handle) = worker.take() {
                let _ = handle.join();
            }
        }
    }
}

/// Bounded cross-note LRU cache of decoded GPU `TextureHandle`s and negative errors.
///
/// Invariants:
/// - Warm photos survive switching between unlocked notes (0 disk/decode/upload on switch back).
/// - Locked or deleted notes are purged when `Notebook::visibility_epoch()` changes.
/// - Total decoded GPU byte footprint stays bounded by `MAX_CACHE_BYTES` and `MAX_CACHE_ENTRIES`.
pub(super) struct PhotoCache {
    active_note: Option<NoteId>,
    last_visibility_epoch: u64,
    lru_tick: u64,
    generation: u64,
    total_bytes: usize,
    entries: HashMap<LinkTarget, PhotoEntry>,
    in_flight: HashMap<LinkTarget, u64>,
    driver: DecodeDriver,
    load_attempts: usize,
}

impl Default for PhotoCache {
    fn default() -> Self {
        #[cfg(test)]
        {
            Self::new_inline()
        }
        #[cfg(not(test))]
        {
            Self::new_background()
        }
    }
}

impl PhotoCache {
    #[cfg_attr(test, allow(dead_code))]
    pub(super) fn new_background() -> Self {
        let queue = Arc::new((
            Mutex::new(DecodeQueueState {
                active_note: None,
                pending: VecDeque::new(),
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let (completed_tx, completed_rx) = mpsc::channel::<DecodeResult>();
        let worker_queue = Arc::clone(&queue);
        let worker = std::thread::Builder::new()
            .name("inki-photo-decoder".to_string())
            .spawn(move || {
                let (lock, cvar) = &*worker_queue;
                loop {
                    let job = {
                        let mut guard = match lock.lock() {
                            Ok(g) => g,
                            Err(_) => break,
                        };
                        while guard.pending.is_empty() && !guard.shutdown {
                            guard = match cvar.wait(guard) {
                                Ok(g) => g,
                                Err(_) => return,
                            };
                        }
                        if guard.shutdown {
                            break;
                        }
                        // Prioritize jobs belonging to the currently active note.
                        let prio_idx = guard
                            .active_note
                            .as_ref()
                            .and_then(|active| {
                                guard
                                    .pending
                                    .iter()
                                    .position(|j| &j.requested_for == active)
                            })
                            .unwrap_or(0);
                        guard.pending.remove(prio_idx)
                    };
                    let Some(job) = job else { continue };
                    let outcome = decode_and_resize_photo(job.resolved_path.as_deref());
                    let ctx = job.ctx;
                    let _ = completed_tx.send(DecodeResult {
                        target: job.target,
                        generation: job.generation,
                        outcome,
                    });
                    ctx.request_repaint();
                }
            })
            .ok();

        Self {
            active_note: None,
            last_visibility_epoch: 0,
            lru_tick: 0,
            generation: 0,
            total_bytes: 0,
            entries: HashMap::new(),
            in_flight: HashMap::new(),
            driver: DecodeDriver::Background {
                queue,
                completed_rx,
                worker,
            },
            load_attempts: 0,
        }
    }

    #[cfg(test)]
    pub(super) fn new_inline() -> Self {
        Self {
            active_note: None,
            last_visibility_epoch: 0,
            lru_tick: 0,
            generation: 0,
            total_bytes: 0,
            entries: HashMap::new(),
            in_flight: HashMap::new(),
            driver: DecodeDriver::Inline,
            load_attempts: 0,
        }
    }

    /// Synchronizes cache state with `notebook` once per frame (even when no note is selected):
    /// purges locked/deleted notes on `visibility_epoch` changes, drains completed background
    /// decodes into GPU textures, and updates active-note decode priority.
    pub(super) fn sync_notebook(&mut self, ctx: &Context, notebook: &Notebook) {
        self.active_note = notebook.selected_id().cloned();
        let epoch = notebook.visibility_epoch();
        if epoch != self.last_visibility_epoch {
            self.purge_inaccessible(notebook);
            self.last_visibility_epoch = epoch;
        }
        self.poll_completed(ctx, notebook);
        #[allow(irrefutable_let_patterns)]
        if let DecodeDriver::Background { queue, .. } = &self.driver {
            if let Ok(mut guard) = queue.0.lock() {
                guard.active_note = self.active_note.clone();
            }
        }
    }

    fn purge_inaccessible(&mut self, notebook: &Notebook) {
        let mut freed = 0usize;
        self.entries.retain(|target, entry| {
            entry
                .referencing_notes
                .retain(|nid| notebook.is_note_accessible(nid));
            if entry.referencing_notes.is_empty() {
                if let PhotoLoadState::Loaded { byte_size, .. } = &entry.state {
                    freed += *byte_size;
                }
                self.in_flight.remove(target);
                false
            } else {
                true
            }
        });
        self.total_bytes = self.total_bytes.saturating_sub(freed);
    }

    fn poll_completed(&mut self, ctx: &Context, notebook: &Notebook) {
        let mut finished = Vec::new();
        #[allow(irrefutable_let_patterns)]
        if let DecodeDriver::Background { completed_rx, .. } = &self.driver {
            while let Ok(res) = completed_rx.try_recv() {
                finished.push(res);
            }
        }
        for res in finished {
            if self.in_flight.get(&res.target).copied() != Some(res.generation) {
                continue;
            }
            self.in_flight.remove(&res.target);
            let Some(entry) = self.entries.get_mut(&res.target) else {
                continue;
            };
            entry
                .referencing_notes
                .retain(|nid| notebook.is_note_accessible(nid));
            if entry.referencing_notes.is_empty() {
                self.entries.remove(&res.target);
                continue;
            }
            match res.outcome {
                Ok(decoded) => {
                    let tex_name = format!("inki-photo:{}", res.target.as_str());
                    let texture =
                        ctx.load_texture(tex_name, decoded.color_image, TextureOptions::LINEAR);
                    self.total_bytes += decoded.byte_size;
                    entry.state = PhotoLoadState::Loaded {
                        texture,
                        pixel_size: decoded.pixel_size,
                        original_size: decoded.original_size,
                        byte_size: decoded.byte_size,
                    };
                }
                Err(reason) => {
                    entry.state = PhotoLoadState::Failed { reason };
                }
            }
        }
        self.evict_lru_to_budget();
    }

    fn reconcile_note_links(&mut self, note_id: &NoteId, active: &[LinkTarget]) {
        let keep: HashSet<&LinkTarget> = active.iter().collect();
        let mut freed = 0usize;
        self.entries.retain(|target, entry| {
            if !keep.contains(target) {
                entry.referencing_notes.remove(note_id);
                if entry.referencing_notes.is_empty() {
                    if let PhotoLoadState::Loaded { byte_size, .. } = &entry.state {
                        freed += *byte_size;
                    }
                    self.in_flight.remove(target);
                    return false;
                }
            }
            true
        });
        self.total_bytes = self.total_bytes.saturating_sub(freed);
    }

    pub(super) fn invalidate(&mut self, target: &LinkTarget) {
        if let Some(entry) = self.entries.remove(target) {
            if let PhotoLoadState::Loaded { byte_size, .. } = entry.state {
                self.total_bytes = self.total_bytes.saturating_sub(byte_size);
            }
        }
        self.in_flight.remove(target);
    }

    pub(super) fn resolve_loaded(
        &mut self,
        ctx: &Context,
        notebook: &Notebook,
        target: &LinkTarget,
    ) -> Result<PhotoTexture<'_>, String> {
        if let Some(note_id) = notebook.selected_id().cloned() {
            self.ensure_requested(ctx, &note_id, notebook, target);
        }
        self.lookup_loaded(target)
    }

    pub(super) fn resolve_note_photo(
        &mut self,
        ctx: &Context,
        note_id: &NoteId,
        notebook: &Notebook,
        target: &LinkTarget,
    ) -> Result<PhotoTexture<'_>, String> {
        self.ensure_requested(ctx, note_id, notebook, target);
        self.lookup_loaded(target)
    }

    fn lookup_loaded(&self, target: &LinkTarget) -> Result<PhotoTexture<'_>, String> {
        match self.entries.get(target).map(|e| &e.state) {
            Some(PhotoLoadState::Loaded {
                texture,
                pixel_size,
                original_size,
                ..
            }) => Ok(PhotoTexture {
                texture_id: texture.id(),
                pixel_size: *pixel_size,
                original_size: *original_size,
                _marker: std::marker::PhantomData,
            }),
            Some(PhotoLoadState::Loading) => Err("Loading image…".to_string()),
            Some(PhotoLoadState::Failed { reason }) => Err(reason.clone()),
            None => Err("Image unavailable".to_string()),
        }
    }

    fn ensure_requested(
        &mut self,
        ctx: &Context,
        note_id: &NoteId,
        notebook: &Notebook,
        target: &LinkTarget,
    ) {
        self.lru_tick = self.lru_tick.wrapping_add(1);
        let tick = self.lru_tick;
        if let Some(entry) = self.entries.get_mut(target) {
            entry.last_used_tick = tick;
            entry.referencing_notes.insert(note_id.clone());
            return;
        }

        self.load_attempts += 1;
        self.generation = self.generation.wrapping_add(1);
        let gen = self.generation;
        let resolved_path = notebook.resolve_target_path(target);

        let mut refs = HashSet::new();
        refs.insert(note_id.clone());

        match &self.driver {
            DecodeDriver::Background { queue, .. } => {
                self.entries.insert(
                    target.clone(),
                    PhotoEntry {
                        state: PhotoLoadState::Loading,
                        referencing_notes: refs,
                        last_used_tick: tick,
                    },
                );
                self.in_flight.insert(target.clone(), gen);
                let (lock, cvar) = &**queue;
                if let Ok(mut guard) = lock.lock() {
                    if guard.pending.len() >= MAX_PENDING_JOBS {
                        // Drop oldest non-active job to keep queue bounded.
                        if let Some(drop_idx) = guard.pending.iter().position(|j| {
                            guard
                                .active_note
                                .as_ref()
                                .is_none_or(|a| &j.requested_for != a)
                        }) {
                            guard.pending.remove(drop_idx);
                        }
                    }
                    guard.pending.push_back(DecodeJob {
                        target: target.clone(),
                        resolved_path,
                        requested_for: note_id.clone(),
                        generation: gen,
                        ctx: ctx.clone(),
                    });
                    cvar.notify_one();
                }
            }
            #[cfg(test)]
            DecodeDriver::Inline => {
                let state = match decode_and_resize_photo(resolved_path.as_deref()) {
                    Ok(decoded) => {
                        let tex_name = format!("inki-photo:{}", target.as_str());
                        let texture =
                            ctx.load_texture(tex_name, decoded.color_image, TextureOptions::LINEAR);
                        self.total_bytes += decoded.byte_size;
                        PhotoLoadState::Loaded {
                            texture,
                            pixel_size: decoded.pixel_size,
                            original_size: decoded.original_size,
                            byte_size: decoded.byte_size,
                        }
                    }
                    Err(reason) => PhotoLoadState::Failed { reason },
                };
                self.entries.insert(
                    target.clone(),
                    PhotoEntry {
                        state,
                        referencing_notes: refs,
                        last_used_tick: tick,
                    },
                );
            }
        }
        self.evict_lru_to_budget();
    }

    fn evict_lru_to_budget(&mut self) {
        while self.entries.len() > MAX_CACHE_ENTRIES || self.total_bytes > MAX_CACHE_BYTES {
            let victim = self
                .entries
                .iter()
                .filter(|(_, entry)| {
                    self.active_note
                        .as_ref()
                        .is_none_or(|a| !entry.referencing_notes.contains(a))
                })
                .min_by_key(|(_, entry)| entry.last_used_tick)
                .map(|(k, _)| k.clone());
            let Some(victim) = victim else {
                break;
            };
            self.invalidate(&victim);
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
        matches!(
            self.entries.get(target).map(|e| &e.state),
            Some(PhotoLoadState::Failed { .. })
        )
    }

    #[cfg(test)]
    pub(super) fn load_attempts(&self) -> usize {
        self.load_attempts
    }
}

/// Computes aspect-preserving display size fitted within `(max_width, max_height)`
/// without upscaling past `pixel_size * max_upscale`.
#[cfg(test)]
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

/// Returns a uniform square thumbnail size for attachment photos, independent
/// of individual photo dimensions.
pub(super) fn uniform_photo_thumb_size(max_width: f32, zoom: ZoomLevel) -> Vec2 {
    let side = (PHOTO_THUMB_SIZE_BASE * zoom.scale())
        .min(max_width)
        .max(48.0);
    Vec2::splat(side)
}

/// Computes center-cropped UV coordinates so a photo of `pixel_size` fills
/// `target_size` without distortion.
pub(super) fn cover_uv(pixel_size: [usize; 2], target_size: Vec2) -> egui::Rect {
    let w = pixel_size[0] as f32;
    let h = pixel_size[1] as f32;
    if w <= 0.0 || h <= 0.0 || target_size.x <= 0.0 || target_size.y <= 0.0 {
        return egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0));
    }
    let src_aspect = w / h;
    let dst_aspect = target_size.x / target_size.y;
    if (src_aspect - dst_aspect).abs() < f32::EPSILON {
        return egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0));
    }
    if src_aspect > dst_aspect {
        let pad = (1.0 - dst_aspect / src_aspect) * 0.5;
        egui::Rect::from_min_max(egui::Pos2::new(pad, 0.0), egui::Pos2::new(1.0 - pad, 1.0))
    } else {
        let pad = (1.0 - src_aspect / dst_aspect) * 0.5;
        egui::Rect::from_min_max(egui::Pos2::new(0.0, pad), egui::Pos2::new(1.0, 1.0 - pad))
    }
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
        cache.reconcile_note_links(note_id, &[]);
        return;
    }

    let mut local_photos: Vec<LinkTarget> = Vec::new();
    let mut seen_photos: HashSet<LinkTarget> = HashSet::new();
    let mut pill_links: Vec<LinkTarget> = Vec::new();
    let mut seen_pills: HashSet<LinkTarget> = HashSet::new();

    for link in links {
        if link.target.is_local_image() {
            if seen_photos.insert(link.target.clone()) {
                local_photos.push(link.target.clone());
            }
        } else if seen_pills.insert(link.target.clone()) {
            pill_links.push(link.target.clone());
        }
    }

    cache.reconcile_note_links(note_id, &local_photos);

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
        let display_size = uniform_photo_thumb_size(max_img_w, zoom);
        let mut retry_target: Option<LinkTarget> = None;

        for target in &local_photos {
            cache.ensure_requested(ui.ctx(), note_id, notebook, target);
            let label = target_display_name(target);
            let card_label = format!("Photo: {label}");

            let frame_resp = egui::Frame::NONE
                .fill(palette.muted)
                .stroke(Stroke::new(1.0_f32, palette.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(PHOTO_CARD_PAD as i8))
                .show(ui, |ui| match cache.entries.get(target).map(|e| &e.state) {
                    Some(PhotoLoadState::Loading) => {
                        ui.label(
                            RichText::new(format!("Loading {label}…"))
                                .small()
                                .color(palette.muted_foreground),
                        );
                    }
                    Some(PhotoLoadState::Loaded {
                        texture,
                        pixel_size,
                        original_size,
                        ..
                    }) => {
                        let (img_rect, img_resp) =
                            ui.allocate_exact_size(display_size, Sense::click());
                        if ui.is_rect_visible(img_rect) {
                            egui::Image::from_texture((texture.id(), display_size))
                                .uv(cover_uv(*pixel_size, display_size))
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
                    Some(PhotoLoadState::Failed { reason }) => {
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

pub(super) fn target_display_name(target: &LinkTarget) -> &str {
    target
        .as_str()
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(target.as_str())
}

fn decode_and_resize_photo(path: Option<&Path>) -> Result<DecodedRgba, String> {
    let path = path.ok_or_else(|| "Invalid attachment path".to_string())?;
    let meta = std::fs::metadata(path).map_err(|err| format!("Unavailable: {err}"))?;
    if !meta.is_file() {
        return Err("Target is not a file".to_string());
    }
    if meta.len() > MAX_IMAGE_FILE_BYTES {
        return Err("Image exceeds 32 MiB preview limit".to_string());
    }
    let bytes = std::fs::read(path).map_err(|err| format!("Read failed: {err}"))?;
    let dyn_img = image::load_from_memory(&bytes)
        .map_err(|err| format!("Unsupported or corrupt image: {err}"))?;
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
    let byte_size = rgba.as_raw().len();
    let color_image = ColorImage::from_rgba_unmultiplied(pixel_size, rgba.as_raw());
    Ok(DecodedRgba {
        color_image,
        pixel_size,
        original_size,
        byte_size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_photo_thumb_size_is_fixed_square_and_clamped() {
        let normal = uniform_photo_thumb_size(400.0, ZoomLevel::default());
        assert_eq!(normal.x, normal.y);
        assert_eq!(normal.x, PHOTO_THUMB_SIZE_BASE);

        let narrow = uniform_photo_thumb_size(100.0, ZoomLevel::default());
        assert_eq!(narrow, Vec2::splat(100.0));

        let tiny = uniform_photo_thumb_size(20.0, ZoomLevel::default());
        assert_eq!(tiny, Vec2::splat(48.0));
    }
}
