# Inki design principles

This document explains why Inki's UI, theme, and layout are shaped the way they are. For exact hex values, pixel sizes, and test-enforced invariants, see [UI specification](ui-spec.md).

## Keep chrome quiet so prose leads

Inki is a writing tool, so surrounding panels must stay neutral and recede behind the note. Both light and dark themes in `palette_for` (`src/theme/visuals.rs`) use low-saturation grays for `background`, `sidebar`, `card`, `popover`, `muted`, and `accent`.

Color is rationed on purpose. `brand_accent` (`#f86262`) appears only on high-emphasis actions through `primary_button` and on brief confirmation pulses in `SurfaceTransition::pulse`. Destructive actions use `destructive`. Everything else relies on luminance and subtle 1px borders (`border` and `ring`) rather than saturated fills.

Metadata follows the same restraint. Inside a sidebar note card (`src/ui/sidebar.rs`), the folder indicator renders an inline colored `Icon::Folder` and plain folder name next to the edited date with no pill border or filled container. Dropping unnecessary boxes keeps dense lists scannable without visual noise.

## Derive corner radii from one concentric scale

Nested rounded boxes look wrong when inner and outer radii are picked independently. `FrameScale` in `src/theme/visuals.rs` defines four named tiers (`FLOOR`, `CONTROL`, `SURFACE`, and `MODAL`) and provides `inset`, `inset_floored`, `wrap`, and `container` so nested padding subtracts cleanly from the outer radius.

Two `egui` defaults fight concentric geometry and are overridden globally in `apply_visuals`:

- Every widget state sets `expansion = 0.0`. `egui` normally expands strokes by 1px on hover and press, which breaks aligned padding.
- `rounded_checkbox` temporarily sets widget radius to `FrameScale::FLOOR` (4px). Without that floor, 14px to 16px checkboxes collapse into circles under the 6px `CONTROL` radius.

## Own spacing and popups in the theme layer

When spacing lives at individual widget call sites, new dialogs and menus drift back to `egui`'s cramped defaults. Inki centralizes reusable spacing tokens and thin constructors in `src/theme/visuals.rs` and re-exports them from `src/theme/mod.rs`:

- `MENU_MARGIN`, `MENU_ITEM_PADDING`, `apply_menu_item_padding`, `context_menu`, and `submenu_button` override `egui::menu::menu_style`'s tight `(2.0, 0.0)` button padding so every popup menu gets consistent breathing room.
- `TEXT_INPUT_MARGIN` and `text_input` replace `egui::TextEdit`'s `(4, 2)` default margin for framed single-line inputs in modals, rename fields, and the command palette.
- `context_menu_frame` owns the fill, border, radius, inner margin, and shadow for custom-positioned menus such as the editor right-click menu.

Frameless text editors (`TextEdit::frame(false)`) opt out of `text_input` on purpose. The note title (`src/ui/editor.rs`), note body (`src/ui/rich_text.rs`), settings search (`src/ui/settings.rs`), and inline folder tile rename (`src/ui/sidebar.rs`) sit inside custom layouts where extra input margin would shift alignment or break the 4px body margin contract.

## Constrain popup shadows and height structurally

Off-center drop shadows and oversized context menus feel disconnected from the text or control that opened them.

`CenteredShadow` in `src/theme/visuals.rs` has no `offset` field. Every popup shadow compiles down to `[0, 0]` offset, so off-center menu shadows are unrepresentable. Its blur stays under 30pt so `epaint`'s tessellator never clamps the penumbra asymmetrically on single-row submenus such as the folder color picker.

The editor right-click menu (`show_editor_context_menu` in `src/ui/editor.rs`) uses `icon_menu_row_compact` (`src/theme/icons.rs`) to stay compact. Because the menu carries five formatting groups, even a 2px or 3px per-row height increase can push it past 420px and force it to cover highlighted text. Keeping compact rows tight preserves a clear gap from the active selection.

## Separate app zoom from editor zoom

`egui` binds `Ctrl+` and `Ctrl-` to whole-window scaling by default, which bloats toolbars and sidebars when a writer only wants larger prose. `ZoomState` in `src/theme/mod.rs` splits session-only zoom into two scopes:

- `ZoomScope::Editor` scales note typography and the reading column (`prose_column_width` in `src/ui/rich_text.rs`) without resizing chrome.
- `ZoomScope::App` syncs to `egui::Context::zoom_factor` when the user focuses outside the editor and zoom controls.

This trade-off keeps keyboard zoom predictable while letting the ribbon zoom controls pin focus to `ZoomScope::Editor` via `ZoomState::apply_editor_op`.

## Keep motion short and honor reduced motion

Transitions exist to confirm state changes, not to delay input. `ModalTransition`, `PageTransition`, and `SurfaceTransition` (`src/theme/visuals.rs`) use cubic-out easing with durations between 90ms and 180ms.

Every animation helper reads `effective_duration`, which checks `ctx.style().animation_time == 0.0`. When `Appearance.reduced_motion` is enabled, `apply_visuals` sets `animation_time` to `0.0`, and every transition collapses to an immediate state change with no per-widget special cases.

## Match typography to note format

UI chrome uses Geist and Instrument Sans so labels, menus, and settings stay uniform. Note prose adapts to what the user writes through `FontPreference` (`src/theme/mod.rs`). Under `FontPreference::Auto`, Markdown notes use JetBrains Mono for clear syntax alignment, while plain text notes use Geist Sans for comfortable reading.

`DisplayFont` also separates heading weight (`bold_family`) from inline emphasis (`inline_bold_family`) so bold words inside a paragraph stand out without overpowering headings.
