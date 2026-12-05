# `gpui-scroll` Roadmap

This roadmap outlines the path from the initial core engine (`v0.1`) to a production-ready, `1.0` scroll and virtualization toolkit for GPUI.

Milestones are focused and incremental so every release is usable, well-tested, and verifiable.

---

## `v0.1` — Core Engine & Open-Source Foundation *(Completed)*

Goal: Ship a rock-solid, zero-`unsafe`, headless-testable Rust core covering the hardest math and state problems behind smooth scrolling.

- [x] `physics`: Frame-rate independent smooth scroll integrator (`ScrollPhysics`)
- [x] `physics`: `WheelDelta::Lines` / `WheelDelta::Pixels` normalization
- [x] `scrollbar`: `ScrollbarGeometry` with `min_thumb_length` clamping and drag-to-offset conversion
- [x] `scrollbar`: `ScrollbarVisibility` auto-hide opacity state machine (hover, drag, idle delay, fade-out)
- [x] `virtual_list`: Fenwick-tree backed `VirtualMetrics` (`O(log n)` height updates, prefix sums, and binary lifting)
- [x] `state`: Unified `ScrollState` with `StickToBottom` and nested `ScrollChaining` (`Always` / `Contain`)
- [x] `gpui_ext`: Initial `gpui::ScrollDelta` adapter under optional `gpui` feature
- [x] CI pipeline (`fmt`, `clippy::pedantic`, core tests, cross-platform GPUI check) & dual MIT/Apache-2.0 licensing

---

## `v0.2` — GPUI `ScrollArea` & Draggable Overlay Scrollbar *(Completed)*

Goal: Provide a drop-in GPUI container that replaces raw `overflow_y_scroll()` with smooth physics and a native-feeling overlay scrollbar.

- [x] `ScrollArea` GPUI element with builder API (`scroll_area("id", &handle).smooth(true).overlay_scrollbar(true)`)
- [x] Draggable overlay scrollbar thumb with track click (jump) and hover expansion
- [x] Customizable scrollbar themes & presets (`macOS`, `Windows`, `Minimal`, `AlwaysVisible`, or custom thumb/track colors, radius, and width)
- [x] Smooth wheel animation loop hooked into GPUI frame scheduling (zero CPU when idle)
- [x] Smooth hover-thickness interpolation (~100ms transition instead of snapping)
- [x] Optional top/bottom scroll edge shadows (visual cue when more content exists)
- [x] Ergonomic position helpers on `ScrollAreaHandle` (`is_at_top()`, `is_at_bottom()`, `distance_from_bottom()`, `progress()`)
- [x] Respect `prefers-reduced-motion` (instant scroll fallback when enabled via `.reduced_motion(true)` / `.with_reduced_motion(true)`)
- [x] Nested `ScrollArea` delta chaining (`ScrollChaining::Always` vs `ScrollChaining::Contain`)
- [x] Visual GPUI example (`examples/scroll_area.rs`) showcasing smooth scroll, live theme switching, edge shadows, and nested containers

---

## `v0.3` — GPUI `VirtualList` & Chat/Feed Ergonomics *(Completed)*

Goal: Make rendering 100,000+ variable-height items at 120fps effortless, with zero jumpiness when items measure or prepend.

- [x] `VirtualList` GPUI widget backed by `VirtualMetrics`
- [x] Automatic post-layout height measurement feedback into `VirtualMetrics`
- [x] Scroll anchoring (adjust scroll offset automatically when items above the viewport resize or prepend)
- [x] First-class `StickToBottom` integration for chat UIs and streaming log viewers
- [x] Programmatic `scroll_to_index(idx, ScrollAlign::Start | Center | End | Nearest)`
- [x] Infinite scroll callbacks (`on_reach_end` / `on_reach_start` with configurable pixel threshold)
- [x] Scrollbar track markers (highlight search hits, log errors, or unread jumps at `0.0..=1.0` positions)
- [x] Interactive showcase app (`examples/virtual_list.rs`) with 100k variable-height items + scrollbar markers

---

## `v0.4` — Scroll-Driven Animations, Sticky Headers, 2D & Snap *(Completed)*

Goal: Bring CSS Scroll-Driven Animations (`scroll()` / `view()`) to native GPUI apps and cover advanced desktop UI patterns found in tables, editors, galleries, and dashboards.

- [x] `timeline` core module (0-deps): `ScrollTimeline` (`ScrollRange::Pixels` / `Percent`) for shrinking headers, reading progress bars, and scrollytelling
- [x] `ViewTimeline` with CSS-standard `ViewRange` phases (`Entry`, `Contain`, `Exit`, `Cover`) for reveal, fade/scale, and parallax effects
- [x] Built-in `prefers-reduced-motion` fallback returning neutral resting values automatically
- [x] Sticky section headers inside `VirtualList`
- [x] Horizontal (`overflow_x`) and 2D (`both`) scroll areas with dual overlay scrollbars + `Shift + Wheel` horizontal scrolling
- [x] Floating drag badge/tooltip (`drag_badge` — show current date, line number, or letter while dragging)
- [x] Custom thumb renderer
- [x] CSS-like scroll snap points (`ScrollSnap::Start | Center | End`) for carousels and galleries
- [x] Keyboard scrolling bindings (`ArrowUp`/`ArrowDown`, `PageUp`/`PageDown`, `Home`/`End`, `Space`)
- [x] Optional gesture scroll latching (`ScrollLatching` — keep wheel gestures locked to the starting container until a short pause or intentional pointer move)

---

## `v0.5` — Native Ergonomics, Performance & Polish *(Completed)*

Goal: Harden edge cases, benchmark hot paths, and ensure smooth adoption across the GPUI ecosystem.

- [x] Extension trait on `Div` / `Stateful<Div>` (`.with_scrollbar(&handle)` / `.vertical_scrollbar(&handle)` / `.with_scrollbars(...)`) supporting native `gpui::ScrollHandle` and `UniformListScrollHandle`
- [x] Scrollbar layout modes: **Overlay** (floating, zero layout shift) vs. **Reserved space** (dedicated gutter so scrollbars never cover text or buttons)
- [x] Corner gap for dual-axis (`ScrollAxis::Both`) scrollbars so vertical and horizontal tracks never overlap
- [x] Optional page-up / page-down mode on track click (`TrackClickBehavior::Page`, in addition to `Jump`)
- [x] Tailwind-style direct scrollbar utility methods (`.scrollbar_w(...)`, `.scrollbar_thumb(...)`, `.scrollbar_rounded(...)`, `.scrollbar_auto_hide(...)`) in addition to `ScrollbarTheme`
- [x] Criterion benchmarks for `VirtualMetrics` (10k, 100k, 1M items) and `ScrollPhysics` (`benches/core_bench.rs`)
- [x] Interactive showcase app (`examples/native_scrollbar.rs`) for native `ScrollHandle`, `UniformListScrollHandle` (50k rows), and 2D corner gap
- [x] Compatibility guidance & headless support for community GPUI forks (`gpui-ce`, `gpui-wgpu`)
- [x] Theme integration helpers (`ScrollbarTheme::from_palette` / `from_dark_mode` for `gpui-component`, `gpui-kit`, or custom tokens)
- [x] Comprehensive rustdoc guide with runnable examples on docs.rs

---

## `v0.6` — Native Desktop Feel, Performance & Battery Polish *(Completed)*

Goal: Close the remaining subtle desktop UX gaps (window-level drag capture, zero-CPU idle timers, custom thumb rendering, and wired scroll latching) and optimize hot paths before freezing the `1.0` API.

- [x] Window-level pointer capture while dragging a scrollbar thumb (drag stays smooth even if the cursor leaves a narrow sidebar)
- [x] Timer-backed `auto_hide_delay_ms` scheduling (0% GPU/CPU frames during the 800ms idle wait before fade-out)
- [x] Custom thumb renderer (`.render_thumb(...)`) for custom gradients, grips, or design-system thumbs
- [x] Wire `ScrollLatching` into `ScrollArea` and `VirtualList` (`.latching(true)`) for Safari/macOS-style nested scroll ergonomics
- [x] Single-pass `f64` Fenwick queries (`visible_range_with_origin_f64`), batched `paint_quad` markers, `TimelineCache` + `ViewTimeline::is_visible()` culling, `direct_pixel_scroll`, `shrink_to_fit`, and `HiDPI` physical pixel snapping

---

## `v1.0` — Stable Release *(Released)*

- [x] API audit, `#[non_exhaustive]` / visibility review, and `const fn` builder completeness
- [x] Multi-platform CI verification across Linux, macOS, Windows, and WASM
- [x] Migration guide for pre-`1.0` breaking changes (`docs/MIGRATION.md`: `v0.5` / `v0.6` → `v1.0`)
- [ ] Official `gpui 0.3` compatibility pass when released on crates.io (planned for `1.x` / `2.0` depending on upstream GPUI changes)

---

## Non-Goals

To keep `gpui-scroll` focused, lightweight, and composable, the following are intentionally **out of scope**:

- Being a full UI component kit (use `gpui-component` or `gpui-kit` alongside `gpui-scroll`).
- Implementing a full data-grid / spreadsheet model (tables can be built *on top* of `gpui-scroll`).
- Pulling in heavy runtime dependencies or `unsafe` platform hacks.
