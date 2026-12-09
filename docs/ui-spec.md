# Inki UI specification

This reference records the exact visual tokens, spacing values, layout rules, and test-enforced invariants in the Inki codebase. For the rationale behind these choices, see [Design principles](design-principles.md).

## Color tokens

Defined in `Palette` (`src/theme/mod.rs`) and constructed by `palette_for` (`src/theme/visuals.rs`).

| Token | Dark hex | Light hex | Role |
|---|---|---|---|
| `background` | `#141416` | `#ffffff` | Main canvas and `extreme_bg_color` |
| `foreground` | `#f4f4f5` | `#18181b` | Primary text and icons |
| `sidebar` | `#18181b` | `#f8f8fa` | Sidebar panel background |
| `card` | `#1e1e22` | `#ffffff` | Note card and noninteractive surface fill |
| `popover` | `#202025` | `#ffffff` | Popups, modals, and `window_fill` |
| `muted` | `#27272a` | `#f4f4f5` | Inactive controls and hover fills |
| `muted_foreground` | `#a1a1aa` | `#71717a` | Secondary labels, dates, and inactive icons |
| `accent` | `#2e2e34` | `#f1f1f4` | Selected and active surface fill |
| `brand_accent` | `#f86262` | `#f86262` | Primary CTA fill (`primary_button`) |
| `brand_accent_hover` | `#e55252` | `#e55252` | Primary CTA hover and press fill |
| `brand_accent_foreground` | `#ffffff` | `#ffffff` | Text on `brand_accent` |
| `primary` | `#f4f4f5` | `#18181b` | High-contrast neutral fill |
| `primary_foreground` | `#141416` | `#fafafa` | Text on `primary` |
| `destructive` | `#ef4444` | `#dc2626` | Delete and destructive actions |
| `border` | `#2e2e33` | `#e4e4e7` | 1px surface and control borders |
| `ring` | `#71717a` | `#a1a1aa` | Focus and hover borders |

Derived color helpers in `Palette` (`src/theme/mod.rs`):

- `brand_accent_tint()` multiplies `brand_accent` alpha by `0.14`.
- `folder_swatch(color)` derives `FolderSwatch { accent, fill, border }` from `FolderColor`:
	- `None` returns `muted_foreground`, `muted`, and `border`.
	- `Some(c)` multiplies base RGB alpha by `(0.14, 0.45)` in `ThemeMode::Light` and `(0.18, 0.50)` in `ThemeMode::Dark`.
- Text selection fill in `apply_visuals` is `rgba(0x3b, 0x82, 0xf6, 0x55)` with a 1px `ring` stroke.
- `heading_text_color` (`src/ui/rich_text.rs`) returns `Color32::WHITE` in dark mode and `Color32::BLACK` in light mode.

## Typography

UI chrome `TextStyle` entries configured in `apply_visuals` (`src/theme/visuals.rs`):

| `TextStyle` | Size (pt) | Family |
|---|---|---|
| `Heading` | `22.0` | `title_family()` (Instrument Sans) |
| `Body` | `14.0` | `FontFamily::Proportional` (Geist) |
| `Button` | `13.0` | `FontFamily::Proportional` (Geist) |
| `Small` | `11.5` | `FontFamily::Proportional` (Geist) |
| `Monospace` | `13.0` | `geist_mono_family()` (Geist Mono) |

Editor prose typography (`src/theme/mod.rs` and `src/ui/rich_text.rs`):

- `H1_BASE_SIZE` is `26.0` pt, scaled by `zoom.scale()` in `h1_font_id`.
- `FontPreference::Auto` resolves `NoteFormat::Markdown` to `DisplayFont::JetBrainsMono` and `NoteFormat::PlainText` to `DisplayFont::Geist`.
- `DisplayFont::JetBrainsMono` maps `regular_family`, `inline_bold_family`, and `code_family` to `jetbrains_mono_family()`, and `bold_family` to `jetbrains_mono_bold_family()`.
- `DisplayFont::Geist` maps `regular_family` to `FontFamily::Proportional`, `bold_family` to `title_family()`, `inline_bold_family` to `semibold_family()`, and `code_family` to `geist_mono_family()`.

## Corner radii and frames

Defined in `FrameScale` and `apply_visuals` (`src/theme/visuals.rs`):

| Symbol or target | Radius (px) | Notes |
|---|---|---|
| `FrameScale::FLOOR` | `4` | Minimum floor for small controls such as `rounded_checkbox` |
| `FrameScale::CONTROL` | `6` | Default radius for all `visuals.widgets.*` states and `primary_button` |
| `FrameScale::SURFACE` | `10` | Cards and nested surfaces |
| `FrameScale::MODAL` | `16` | Outer modal containers |
| `visuals.window_corner_radius` | `12` | Standard `egui` windows |
| `visuals.menu_corner_radius` | `12` | Standard `egui` popup menus |
| `context_menu_frame` | `8` | Custom-positioned context menus (`show_editor_context_menu`) |
| `visuals.widgets.*.expansion` | `0.0` | Disables default 1px hover and press stroke expansion |

## Spacing and widget padding

Global spacing in `apply_visuals` and helpers in `src/theme/visuals.rs` and `src/theme/icons.rs`:

| Token or widget | Value | Source |
|---|---|---|
| `style.spacing.button_padding` | `vec2(10.0, 6.0)` | `src/theme/visuals.rs` |
| `style.spacing.item_spacing` | `vec2(6.0, 6.0)` | `src/theme/visuals.rs` |
| `style.spacing.interact_size` | `vec2(28.0, 26.0)` | `src/theme/visuals.rs` |
| `MENU_MARGIN` (`style.spacing.menu_margin`) | `Margin::symmetric(8, 8)` | `src/theme/visuals.rs` |
| `MENU_ITEM_PADDING` | `vec2(8.0, 4.0)` | `src/theme/visuals.rs` (`context_menu`, `submenu_button`) |
| `TEXT_INPUT_MARGIN` | `Margin::symmetric(10, 6)` | `src/theme/visuals.rs` (`text_input`) |
| `context_menu_frame` `inner_margin` | `Margin::symmetric(8, 7)` | `src/theme/visuals.rs` |
| `icon_menu_button` | `28.0 x 28.0` (`16.0 x 16.0` icon) | `src/theme/icons.rs` |
| `icon_menu_row` | height `26.0`, min width `172.0` | `src/theme/icons.rs` |
| `icon_menu_row_compact` | height `22.0`, width `168.0..=184.0` | `src/theme/icons.rs` |
| `visuals.interact_cursor` | `Some(CursorIcon::PointingHand)` | `src/theme/visuals.rs` |

Framed single-line inputs use `crate::theme::text_input`. Frameless editors (`TextEdit::frame(false)`) do not use `text_input`.

## Elevation and shadows

`CenteredShadow::context_menu` (`src/theme/visuals.rs`) feeds both `visuals.popup_shadow` and `context_menu_frame`:

| Mode | Offset | Blur | Spread | Alpha |
|---|---|---|---|---|
| `ThemeMode::Light` | `[0, 0]` | `14` | `1` | `32` |
| `ThemeMode::Dark` | `[0, 0]` | `16` | `2` | `112` |

## Surface states and motion timings

`SurfaceStyle` presets in `src/theme/visuals.rs`:

- `SurfaceStyle::note_card`: `card` rest, `muted` hover, `accent` selected, `brand_accent` at `0.24` alpha on pulse.
- `SurfaceStyle::nav_tile`: `TRANSPARENT` rest, `muted` hover, `accent` selected, `brand_accent_tint()` on pulse.
- `SurfaceStyle::palette_row`: `TRANSPARENT` rest, `muted` at `0.7` alpha hover, `accent` selected, `brand_accent_tint()` on pulse.

Animation durations (`src/theme/visuals.rs`):

| Transition or constant | Duration (s) | Easing | Reduced motion |
|---|---|---|---|
| `style.animation_time` | `1.0 / 12.0` | `egui` default | `0.0` |
| `SurfaceTransition::HOVER_SECS` | `0.09` | `cubic_out` | `0.0` |
| `SurfaceTransition::ACTIVE_SECS` | `0.14` | `cubic_out` | `0.0` |
| `SurfaceTransition::PULSE_SECS` | `0.18` | `cubic_out` | `0.0` |
| `PageTransition::DURATION_SECS` | `0.14` (`MIN_OPACITY = 0.35`) | `cubic_out` | `0.0` |
| `ModalTransition::DURATION_SECS` | `0.16` | `cubic_out` | `0.0` |

## Layout and zoom rules

- `RESPONSIVE_BREAKPOINT_PX` (`src/ui/mod.rs`) is `768.0` px.
- `PROSE_MAX_WIDTH` (`src/ui/rich_text.rs`) is `700.0` px. `prose_column_width(available_width, zoom)` clamps `(700.0 * zoom.scale()).min(available_width.max(0.0))`.
- `MAX_CACHED_LAYOUTS` (`src/ui/rich_text.rs`) caps `EditorLayoutCache` at `16` entries and purges inaccessible notes on `Notebook::visibility_epoch()` changes.
- `ZoomLevel` (`src/theme/mod.rs`) clamps to `50..=200` percent in steps of `10`, defaulting to `100`.
- `ZoomState` (`src/theme/mod.rs`) routes scroll and keyboard zoom to `ZoomScope::Editor` when body text owns focus and to `ZoomScope::App` when the pointer clicks outside the editor and zoom bar. Scroll delta steps at `0.08` increments.

## Test-enforced UI invariants

Run `cargo test` to verify every invariant below.

| Invariant | Test function | File |
|---|---|---|
| Interactive controls use pointing-hand cursor | `apply_visuals_sets_pointing_hand_interact_cursor` | `src/theme/visuals.rs` |
| Global button padding, menu margin, and context menu frame margin match tokens | `context_menu_and_input_padding_tokens_are_applied` | `src/theme/visuals.rs` |
| Popup shadows are centered with `[0, 0]` offset and `blur < 28` | `popup_shadow_is_centered_with_zero_offset_for_both_themes` | `src/theme/visuals.rs` |
| `context_menu_frame` shares `visuals.popup_shadow`, `popover` fill, and 1px `border` | `context_menu_frame_shares_centered_shadow_with_popup_visuals` | `src/theme/visuals.rs` |
| Editor context menu fits within `220.0` px wide, `420.0` px tall, and `>= 8.0` px from selection | `right_click_preserves_highlighted_selection` | `src/ui/editor.rs` |
| Frameless body editor stays aligned at `inner_rect.min.x + 4.0` across zooms | `prose_column_caps_body_width_and_stays_left_aligned_across_zooms` | `src/ui/editor.rs` |
| `rounded_checkbox` restores `CONTROL` radius after rendering | `rounded_checkbox_restores_control_corner_radius` | `src/ui/settings.rs` |
| `FrameScale` inset and wrap math stays concentric | `frame_scale_concentric_math` | `src/ui/settings.rs` |
