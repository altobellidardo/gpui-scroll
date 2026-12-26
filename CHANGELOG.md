# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [2.0.0] - 2026-12-26

### Changed
- **Breaking:** Upgraded optional `gpui` dependency from `0.2.2` to `0.3.0` (`default-features = false`).
  - Migrated `max_offset()` field accesses from `.width`/`.height` to `.x`/`.y` (`gpui_ext`, `gpui_native`, `gpui_virtual`).
  - Migrated `.on_scroll_wheel(...)` / `gpui::ScrollWheelEvent` to `.on_scroll(...)` / `gpui::ScrollEvent`.
  - Updated examples to use `gpui_platform::application()`, `TaskExt::detach_and_log_err(cx)`, and `uniform_list.track_scroll(&handle)`.
  - Note: with default `gpui` features enabled, `gpui 0.3.0` transitively pulls crates requiring Rust 1.88–1.89 (`icu_*`, `heapless`, `smol_str`); core `--no-default-features` remains zero-dependency and Rust 1.85 compatible.

### Fixed
- Disabled default features on the optional `gpui` dependency in `Cargo.toml`.

## [1.0.0] - 2026-12-05

### Added
- `physics` / `scrollbar` / `gpui_ext`: Added `const fn` constructors and complete field builders (`SmoothScrollConfig::new` + `with_*`, `ScrollbarStyle::new` + `with_*`, `ScrollbarTheme::track_hit_width`) for `const`/`static` configuration without struct literals.
- `gpui_ext` / `gpui_virtual`: Exposed `.with_direct_pixel_scroll(bool)` on `ScrollAreaHandle` / `VirtualListHandle` and `.direct_pixel_scroll(bool)` on `ScrollArea` / `VirtualList`.
- Standard traits: Derived `Hash` on `ScrollAxis`, `ScrollbarLayout`, `TrackClickBehavior`, `ScrollChaining`, `Easing`, `ViewRange`, `ScrollAlign`, and `ScrollSnap`; derived `Default` on `ScrollPhysics`; derived `PartialEq` on `ScrollState` and `VirtualMetrics`.
- Docs: Added [docs/MIGRATION.md](docs/MIGRATION.md) covering `v0.5` / `v0.6` → `v1.0` upgrades and multi-OS CI coverage (Linux, macOS, Windows + WASM).

### Changed
- **Breaking (SemVer `1.0` hardening):** Marked `SmoothScrollConfig`, `ScrollbarStyle`, `ScrollbarTheme`, `ThumbRenderState`, `Easing`, and `ScrollRange` with `#[non_exhaustive]` so `1.x` releases can add options and variants without breaking downstream callers. Use `::new()` / `Default::default()` + builder methods instead of direct struct literals, and include a wildcard `_ =>` arm when matching on `Easing` or `ScrollRange`.
- Internal architecture: Modularized `gpui_ext` into focused private submodules (`mod.rs`, `theme.rs`, `shared.rs`, `tracks.rs`), unified vertical/horizontal scrollbar track builders via `TrackRenderConfig`, centralized shared animation/interaction constants, and hardened `[lints.clippy]` (`perf`, `needless_pass_by_ref_mut`, `useless_let_if_seq`).

## [0.6.0] - 2026-12-05

### Added
- `gpui_ext` / `gpui_virtual` / `gpui_native`: Window-level pointer capture while dragging a scrollbar thumb so drags stay smooth even when the cursor leaves narrow sidebars.
- `gpui_ext` / `gpui_virtual` / `gpui_native`: Custom scrollbar thumb renderer (`.render_thumb(|state: ThumbRenderState| ...)`) for custom gradients, grips, or design-system thumbs.
- `gpui_ext` / `gpui_virtual`: Wired Safari/macOS-style gesture scroll latching via `.latching(true)` and `.latching_timeout_ms(...)` with automatic release on intentional pointer movement.
- `gpui_ext` / `gpui_virtual` / `gpui_native`: Hold-to-repeat paging on empty scrollbar tracks in `TrackClickBehavior::Page` mode (380 ms initial delay, 90 ms repeat interval, stops cleanly once the thumb reaches the pointer or on window-level mouse-up).
- `scrollbar` / `state`: `ScrollbarVisibility::pending_fade_delay_ms`, `ScrollState::pending_fade_delay_ms`, `ScrollState::target`, and `ScrollState::tick_with_visibility_dt` for zero-frame idle auto-hide scheduling.
- `state` / `gpui_ext` / `gpui_virtual`: First-class `prefers-reduced-motion` support (`with_reduced_motion` / `set_reduced_motion` / `.reduced_motion(bool)`) that switches smooth scrolling to instant jumps and propagates resting states to `ScrollTimeline` / `ViewTimeline`.
- `gpui_native`: Added `.scroll_shadows(bool)`, `.shadow_color(...)`, and `.shadow_height(...)` to `ScrollbarWrapper`.
- `virtual_list`: Added `VirtualMetrics::visible_range_with_origin_f64`, `VirtualMetrics::active_sticky_header_at`, and `f64` query variants (`visible_range_f64`, `index_at_offset_f64`, `offset_for_index_f64`, `item_offset_f64`, `total_height_f64`) for sub-pixel accuracy past 16.7M px.
- `timeline`: Added `ViewTimeline::is_visible()` for `O(1)` viewport culling and `TimelineCache` (`update`, `last`, `invalidate`, `reset`) for skipping redundant style rebuilds across 1,000+ scroll-driven subscribers.
- `physics` / `state`: Added opt-in `with_direct_pixel_scroll(bool)` / `set_direct_pixel_scroll(bool)` for `1:1` continuous trackpad `WheelDelta::Pixels` tracking while preserving smooth interpolation on `WheelDelta::Lines` and `scroll_to`.
- `virtual_list` / `gpui_virtual`: Added `shrink_to_fit()` on `VirtualMetrics` and `VirtualListHandle` to explicitly release excess heap capacity after clearing or filtering large lists.

### Changed
- `virtual_list`: Optimized `VirtualMetrics::resize` from `O(n)` full Fenwick rebuild to `O(1)` amortized per appended item and `O(log n)` on shrink — streaming appends on 1M-row lists now take nanoseconds instead of milliseconds.
- `gpui_ext` / `gpui_virtual` / `gpui_native`: Timer-backed `auto_hide_delay_ms` scheduling via `window.spawn` background timers — 0% CPU/GPU frames during the idle wait before fade-out.
- `gpui_virtual`: Single-pass Fenwick lookup (`visible_range_with_origin_f64`), zero-allocation reusable row-offset buffer (`std::mem::take`), single-container rows, and batched `canvas` (`paint_quad`) rendering for `ScrollbarMarker`s underneath the thumb (0 Taffy nodes per marker).
- `gpui_ext` / `gpui_native`: Consolidated render snapshots to reduce per-frame `RefCell` borrows, skipped hidden thumb construction when `opacity <= 0.001`, eliminated duplicate `Instant::now()` syscall in `gpui_native`, and precomputed `ScrollTimeline::normalized_offset` + fast-path culling in `ViewTimeline::entry_exit_opacity`.

### Removed
- `physics`: Removed `rubber_band()` overscroll resistance helper.

### Fixed
- `state` / `gpui_virtual`: Prevented `StickToBottom` from yanking the viewport during active thumb drags (`!visibility.is_dragging()`), and shifted `drag_start_offset` on `prepend_items` while dragging so drags stay 1:1.
- `gpui_ext` / `gpui_virtual`: Scoped global `ScrollLatching` pointer tracking by `gpui::WindowId` so switching between multi-window GPUI views never blocks wheel input across windows.
- `gpui_virtual`: Fixed `ArrowUp` / `ArrowDown` getting snapped back to the same item when `ScrollSnap` is active on items taller than 96px (keys now step by one snapped item).
- `virtual_list`: Released retained heap capacity in `VirtualMetrics::resize` on large shrinks (>4× from >4096 items, preventing ~12 MB retention when shrinking a 1M-row list to 10 items).
- `physics`: Cleared redundant in-flight programmatic tweens in `ScrollPhysics::set_max_offset_f64` when content shrinks so `current` and `target` clamp to the same offset (eliminates idle animation frames).
- `gpui_virtual`: Preserved full `f64` precision in viewport/row layout probes past 16.7M px and compensated `drag_start_offset` during active thumb drags when rows above the viewport resize.
- `gpui_ext` / `gpui_native` / `gpui_virtual`: Snapped scrollbar thumb and `ScrollbarMarker` coordinates/dimensions to the HiDPI physical pixel grid (`scale_factor`, min `1.0 / scale`) to prevent subpixel blur on 125%/150% displays, and respected `ScrollChaining::Always` for keyboard navigation at scroll boundaries.
- `gpui_ext`: Fixed `from_gpui_scroll_delta_x` on `Shift + Wheel` when a trackpad emits tiny horizontal noise (`|x| < |y|`) while preserving macOS native `Shift + Wheel` horizontal deltas.
- `gpui_virtual`: Fixed `VirtualListHandle::prepend_items` not anchoring when resting at `offset == 0.0` (the upward infinite-scroll trigger case) by anchoring strictly before index 0 (`-1.0`).
- `gpui_ext`: Fixed `geometry_with_corner_gap` subtracting `2 * track_padding` twice in 2D `ScrollAxis::Both` scrollbars.
- `virtual_list`: Fixed `snap_offset` missing closer `ix - 1` snap targets on variable-height lists, and guarded `visible_range` and `offset_for_index` against `NaN` viewport/offset inputs.
- `physics`: Guarded `ScrollPhysics::scroll_to_f64` and `step` against non-finite `SmoothScrollConfig` fields to prevent `NaN` poisoning or infinite tween loops.
- `gpui_ext` / `gpui_virtual` / `gpui_native`: Added same-frame `on_mouse_up` fallback alongside window-level drag capture so fast (<8ms) clicks on a scrollbar thumb release immediately.
- `gpui_ext` / `gpui_virtual`: Fixed frame-clock resets during continuous wheel/keyboard scrolling (`wake_frame_clock`) and partial boundary consumption so GPUI's native scroll listener never fights `ScrollArea` near edges.
- `state` / `gpui_ext`: Added `ScrollLatching::set_timeout_ms` and wired custom `.latching_timeout_ms(...)` values into the global latch controller.

## [0.5.2] - 2026-12-03

### Added
- `physics` / `state` / `virtual_list`: Internal `f64` precision in `ScrollPhysics` (`current_f64`, `target_f64`, `max_offset_f64`, `set_max_offset_f64`, `jump_to_f64`, `scroll_to_f64`, `ScrollState::offset_f64`, `VirtualMetrics::item_offset_f64`) preserving sub-pixel accuracy past `50,000,000 px` (1M+ items).
- `gpui_ext`: Full horizontal parity on `ScrollAreaHandle` (`max_offset_x`, `distance_from_right`, `is_at_left`, `is_at_right`, `progress_x`, `timeline_x`, `scroll_to_x`, `jump_to_x`, `scroll_to_left`, `scroll_to_right`).
- `virtual_list` / `gpui_virtual`: `VirtualMetrics::prepend` and `VirtualListHandle::prepend_items` with automatic scroll anchoring for upward infinite scroll.
- `state`: `ScrollState::is_scroll_animating()`, `ScrollState::scrollbar_style()`, and `ScrollState::retarget()`.

### Fixed
- **Trackpad & wheel feel:** Immediately cancel residual momentum on `TouchPhase::Started` and on sudden wheel direction reversal.
- **Snap & HiDPI timing:** Separated pure scroll physics (`is_scroll_animating()`) from scrollbar auto-hide fade so `ScrollSnap`, `pending_target` cleanup, and physical-pixel HiDPI snapping happen immediately on settle instead of waiting 1s for auto-hide.
- **`VirtualList` convergence & sticky headers:** Added `pending_target` post-layout convergence for `scroll_to_index`/`jump_to_index`, fixed sticky header `build_row_probe` measurement, prevented `ScrollSnap` from fighting `StickToBottom`, optimized `sync_and_tick` from `O(V log N)` to `O(log N + V)` with HiDPI physical-grid snapping, and avoided re-sorting already-sorted `sticky_headers`.
- **`ScrollArea` layout & initial scroll:** Fixed `content_interceptor` using `min_w_full().min_h_full()` for `Horizontal`/`Both` axes, deferred pre-measurement `scroll_to`/`jump_to`/`scroll_to_bottom` calls until first layout, preserved custom `ScrollbarStyle` in 2D `corner_gap`, applied `with_physics`/`with_scrollbar_style`/`with_chaining` to both axes, and restricted `Space` key scrolling to direct focus without modifiers.
- **Hitbox & edge-case hardening:** Hidden auto-hide scrollbar tracks no longer intercept clicks on underlying buttons; `ScrollbarWrapper` schedules a single initial layout-sync frame; `ScrollState::update_bounds` ignores non-finite bounds; `ScrollbarGeometry::compute` preserves true `max_offset` when `viewport < 2 * track_padding`; `ScrollPhysics::set_max_offset` clamps active `tween.start`.

## [0.5.1] - 2026-12-03

### Added
- `gpui_ext`: `ScrollbarTheme::from_palette(surface, foreground, accent)` and `ScrollbarTheme::from_dark_mode(is_dark, accent)` for zero-dependency integration with app theme tokens (`gpui-component`, `gpui-kit`, or custom palettes).
- `examples/native_scrollbar.rs`: 3-panel Obsidian showcase demonstrating native `gpui::ScrollHandle`, `UniformListScrollHandle` (50k rows), 2D `ScrollAxis::Both` corner gap, `Overlay` vs `Reserved`, and `Jump` vs `Page`.
- Runnable rustdoc doctests across all core modules (`lib`, `physics`, `scrollbar`, `virtual_list`, `state`, `timeline`).

### Fixed
- **Zero-size CPU spin:** Fixed `ScrollArea` and `VirtualList` continuously calling `request_animation_frame()` when minimized or sized `0x0`.
- **Sticky drag outside OS window:** Auto-release thumb drag in `on_mouse_move` if `MouseButton::Left` is no longer pressed.
- **2D `ScrollAxis::Both` propagation:** Ignored zero-delta axes in `handle_area_wheel` so nested `ScrollChaining::Always` works properly in 2D containers and inactive scrollbars are not woken up; skipped unnecessary `window.refresh()` on unconsumed wheel events and redundant `gpui_handle.set_offset()` writes.
- **Exact 1:1 2D corner-gap geometry:** Computed `ScrollbarGeometry` consistently with `(viewport - corner_gap)` across paint, track-click hit-testing, and thumb drag.
- **Default `ScrollbarWrapper` sizing:** Defaulted `ScrollbarWrapper` to `size_full()` so `.with_scrollbar(...)` never collapses inside flex layouts.

## [0.5.0] - 2026-12-03

### Added
- `gpui_native`: Zero-state `ScrollableExt` extension trait (`.with_scrollbar(id, &handle)`, `.vertical_scrollbar(id, &handle)`, `.with_scrollbars(id, &handle, axis)`) and `IntoScrollHandle` working directly with native GPUI `ScrollHandle` and `UniformListScrollHandle` (no extra view state required).
- `gpui_ext` / `gpui_virtual` / `gpui_native`: `ScrollbarLayout` (`Overlay` vs. `Reserved` gutter space), `TrackClickBehavior` (`Jump` vs. `Page`), dual-axis 2D corner gap so vertical and horizontal scrollbars never overlap, and Tailwind-style builder shortcuts (`.scrollbar_w`, `.scrollbar_thumb`, `.scrollbar_track`, `.scrollbar_rounded`, `.scrollbar_auto_hide`, `.scrollbar_margin`).
- `benches/core_bench.rs`: Reproducible Criterion benchmark suite covering `VirtualMetrics` (10k–1M items), `ScrollPhysics`, `ScrollState`, `ScrollbarGeometry`, `ScrollTimeline`, and `ViewTimeline`.

### Changed (Performance)
- `virtual_list`: Optimized `active_sticky_header` from `O(K log N)` to `O(log N + log K)` (~76x faster on 1M items / 1k headers), `VirtualMetrics::new` with sequential Fenwick initialization (~2.4x–3.1x faster), `visible_range` with L1 sequential height scanning (~1.7x faster), `snap_offset` from 3 to 1 Fenwick lookup (~1.9x faster), and `set_measured_height_anchored` O(1) no-op fast path (~3.9x faster).
- `physics` / `timeline` / `state` / `scrollbar`: Replaced `0.5_f32.powf` with `exp2`, unified `ViewTimeline::entry_exit_opacity` (~30x faster), and added `#[inline]` to cross-crate hot paths.

## [0.4.0] - 2026-12-02

### Added
- `gpui_virtual`: Sticky section headers (`.sticky_headers(...)`) with smooth push-up transitions, CSS-like scroll snap points (`.snap(ScrollSnap::Start | Center | End)`), floating thumb drag badge (`.drag_badge(|ix| ...)`), and keyboard scrolling via `.focus_handle(...)`.
- `gpui_ext`: Horizontal and 2D scrolling (`ScrollAxis::Vertical | Horizontal | Both`) with dual overlay scrollbars, automatic `Shift + Wheel` horizontal scrolling, and keyboard scrolling via `.focus_handle(...)`.
- `virtual_list`: `ScrollSnap`, `StickyHeaderLayout`, `VirtualMetrics::snap_offset`, and `VirtualMetrics::active_sticky_header`.
- `state`: Optional gesture `ScrollLatching` controller for macOS/Safari-style nested scroll ergonomics.

## [0.3.1] - 2026-12-02

### Added
- `timeline`: Zero-dependency Scroll-Driven Animations (`ScrollTimeline`, `ViewTimeline`, `ScrollRange`, `ViewRange`, `Easing`, `lerp`) with `prefers-reduced-motion` support and `.timeline()` / `.view_timeline(ix)` handle helpers.
- `gpui_virtual`: Infinite scroll callbacks (`on_reach_start`, `on_reach_end`) backed by `EdgeThresholdTracker`.
- `examples/scroll_driven.rs` + shared Obsidian design system (`examples/common/mod.rs`) across all GPUI showcase examples.

### Fixed
- Eliminated subpixel DPI measurement jitter and text shimmer in `VirtualList` by rounding measured heights (`> 1.0px` deadband) and rendered row Y offsets.
- Made `ScrollbarTheme::windows()` and `ScrollbarTheme::minimal()` visually distinct from `ScrollbarTheme::macos()`.
- Deduplicated internal `build_edge_shadow` helper across `gpui_ext` and `gpui_virtual`.

## [0.3.0] - 2026-12-02

### Added
- `gpui_virtual`: `VirtualList`, `VirtualListHandle`, and `ScrollbarMarker` for 100k+ variable-height items with `O(log n)` Fenwick tree indexing, automatic post-layout height measurement, scroll anchoring, `StickToBottom`, and colored scrollbar track markers.
- `virtual_list`: `ScrollAlign` (`Start`, `Center`, `End`, `Nearest`), `VirtualMetrics::offset_for_index`, and `VirtualMetrics::set_measured_height_anchored`.
- `physics`: Interruptible `ease_out_cubic` programmatic `scroll_to` tween (`programmatic_duration_secs`) + `apply_anchor` and `retarget` helpers.
- `examples/virtual_list.rs`: Interactive 100,000-item variable-height GPUI showcase with track markers and live append.
- `docs/GUIDE.md`: Practical usage cookbook and troubleshooting guide.
- `skills/gpui-scroll/SKILL.md`: Official LLM-first Agent Skill for AI coding assistants.

### Fixed
- Schedule follow-up frame on initial layout / bounds change in `ScrollArea` so `max_offset` and edge shadows appear immediately on launch.
- Preserve smooth `scroll_to_bottom` flight when `StickToBottom` is enabled and row heights update mid-flight.

## [0.2.1] - 2026-12-02

### Added
- Direct `ScrollState::scroll_to`, `ScrollState::jump_to`, `ScrollState::settle_scroll`, `ScrollState::tick_visibility`, and `ScrollState::set_chaining` methods.
- Runnable rustdoc doctest example in `src/lib.rs`.

### Fixed
- Thumb dragging, track click, and `ScrollAreaHandle::scroll_to`/`jump_to` now bypass `pixel_multiplier` and target offsets directly for true 1:1 interruptible manipulation.
- `ScrollArea::smooth(false)` now settles scroll physics without advancing the scrollbar auto-hide fade timer.
- Eliminated per-frame `ScrollState` clone when `.chaining(...)` is configured on `ScrollArea`.

## [0.2.0] - 2026-12-02

### Added
- `gpui_ext`: `ScrollArea` GPUI widget, `ScrollAreaHandle`, and `ScrollbarTheme` with presets (`macos`, `windows`, `minimal`, `always_visible`) and full color/geometry customization.
- Smooth hover-thickness interpolation (~100ms) on the overlay scrollbar thumb.
- Optional top/bottom GPU linear-gradient scroll edge shadows (`.scroll_shadows(true)`, `.shadow_color(...)`, `.shadow_height(...)`).
- Position helpers on `ScrollAreaHandle`: `is_at_top()`, `is_at_bottom()`, `distance_from_bottom()`, and `progress()`.
- `examples/scroll_area.rs`: Interactive desktop GPUI showcase with live scrollbar theme switcher, smooth-scroll toggle, edge shadows, programmatic scroll buttons, and nested `ScrollChaining::Contain`.
- Non-finite (`NaN`/`Infinity`) input guards across `physics`, `scrollbar`, and `virtual_list`.

### Fixed
- Intercept wheel events before GPUI's built-in `overflow_y_scroll()` listener so smooth physics never fights raw wheel jumps.
- Preserve `.relative().overflow_hidden().min_h_0().min_w_0()` on `ScrollArea` so `.flex_1()` containers scroll out of the box.

## [0.1.0] - 2026-12-02

### Added
- Initial project scaffold with dual MIT/Apache-2.0 licensing and CI workflow.
- `physics`: Smooth scroll integrator, high-res wheel normalization, and rubber-band overscroll math.
- `scrollbar`: Overlay scrollbar thumb geometry, min-size clamping, drag-to-offset conversion, and auto-hide state machine.
- `virtual_list`: Fenwick-tree backed `VirtualMetrics` for `O(log n)` variable-height virtualization.
- `state`: `ScrollState` with `StickToBottom` tracking and nested scroll chaining helpers.
