---
name: gpui-scroll
description: "Trigger: gpui-scroll, ScrollArea, VirtualList, GPUI scrollbar, smooth scroll, StickToBottom. Implement smooth scrolling and virtualization in GPUI apps."
license: MIT OR Apache-2.0
metadata:
  author: altobellidardo
  version: "1.0.0"
---

## Activation Contract

Use when adding or fixing scrollable containers, overlay scrollbars, nested scrolling, chat/log `StickToBottom`, or large variable-height lists in a Rust GPUI application using `gpui-scroll`.

## Hard Rules

- Store `ScrollAreaHandle`, `VirtualListHandle`, `gpui::ScrollHandle`, or `gpui::UniformListScrollHandle` on the GPUI view struct; never recreate a handle inside `Render::render`.
- For existing GPUI `div().overflow_y_scroll().track_scroll(&h)` or `uniform_list(...).track_scroll(h)`, prefer `ScrollableExt` (`.with_scrollbar(id, &h)` / `.vertical_scrollbar(id, &h)`) — it requires zero extra view state and gives full drag/click/hover/auto-hide/Reserved-gutter support.
- After calling programmatic handle methods (`scroll_to_top`, `scroll_to_bottom`, `scroll_to_index`, `set_item_count`) inside event handlers (`on_click`, `on_key_down`), call `window.refresh()`, never `window.request_animation_frame()`.
- Do not wrap `ScrollArea` inside another raw `overflow_y_scroll()` for the same axis.
- Use `VirtualList` (not `ScrollArea`) whenever item count exceeds ~200 or items have dynamic heights at scale.
- Use `default-features = false` when only `ScrollPhysics`, `ScrollbarGeometry`, `VirtualMetrics`, `ScrollTimeline`, `ViewTimeline`, or `ScrollState` are needed (headless tests or WASM).

## Decision Gates

| Scenario | Component | Key Configuration |
| :--- | :--- | :--- |
| Existing GPUI `div().overflow_y_scroll()` or `uniform_list` | `ScrollableExt` (`.with_scrollbar(id, &handle)`) | Works directly on native `ScrollHandle` / `UniformListScrollHandle` with zero extra view state + `.scroll_shadows(true)` |
| Forms, settings, articles (< ~200 children) | `scroll_area(id, &handle)` | `.flex_1().w_full().smooth(true).scroll_shadows(true).reduced_motion(...).direct_pixel_scroll(...)` + 1D/2D `ScrollAxis` + `scroll_to_x` / `timeline_x` |
| Feeds, logs, chats (200 – 1M+ variable-height rows) | `virtual_list(id, &handle, render_item)` | `.overscan(4).markers(...)` (batched `paint_quad` canvas) + `VirtualListHandle::new(count, est_h)` + `.shrink_to_fit()` |
| Chat / streaming logs pinned to bottom or loading older history | Either handle / `VirtualListHandle` | `.with_stick_to_bottom(StickToBottom::enabled(24.0))`; call `handle.prepend_items(n)` for upward infinite scroll with scroll anchoring |
| Sticky section headers, snap points, drag badge, keyboard nav | `VirtualList` / `ScrollArea` | `.sticky_headers(vec![...])`, `.snap(ScrollSnap::Start\|Center\|End)`, `.drag_badge(\|ix\| ...)`, `.focus_handle(&focus)` |
| Scrollable box inside another scrollable view | Inner container | `.chaining(ScrollChaining::Contain)` and optionally `.latching(true)` for Safari/macOS gesture latching |
| Infinite pagination near top/bottom | `VirtualList` | `.on_reach_end(200.0, cb)` / `.on_reach_start(200.0, cb)` |
| Shrinking headers, progress bars, reveal effects | `handle.timeline()` / `handle.view_timeline(ix)` | `ScrollRange::Pixels` / `ViewRange::Entry\|Contain\|Exit\|Cover`, `ViewTimeline::is_visible()`, `TimelineCache`, `.with_reduced_motion(...)` |
| Custom scrollbar look, layout & thumb | `.scrollbar_theme(...)` / `.render_thumb(...)` | Presets (`macos`, `windows`, `minimal`, `always_visible`), `ScrollbarTheme::from_palette` / `from_dark_mode`, `.render_thumb(\|state\| ...)`, `ScrollbarLayout::Overlay\|Reserved`, `TrackClickBehavior::Jump\|Page` |

## Execution Steps

1. Add `gpui-scroll = "1.0"` to `Cargo.toml`.
2. Choose the integration level:
   - **Drop-in on native GPUI:** keep your existing `ScrollHandle` / `UniformListScrollHandle` and chain `.with_scrollbar(id, &handle)` (or `.with_scrollbars(id, &handle, ScrollAxis::Both)`).
   - **Smooth physics container:** store `ScrollAreaHandle` on the view struct and render `scroll_area(id, &handle)`.
   - **Large variable-height list:** store `VirtualListHandle` on the view struct and render `virtual_list(id, &handle, render_item)`.
3. Size the scroll container (`.flex_1().w_full()` or explicit `.h(px(...))`) and optionally set `.scrollbar_layout(ScrollbarLayout::Reserved)` or `.track_click(TrackClickBehavior::Page)`.
4. For `VirtualList`, update item counts via `handle.set_item_count(n)` and jump via `handle.scroll_to_index(ix, ScrollAlign::Center)`.
5. Trigger `window.refresh()` after programmatic handle mutations in event handlers.

## Output Contract

Ensure:
- Handle is persisted on the view struct.
- Correct component (`ScrollableExt` vs `ScrollArea` vs `VirtualList`) matches the use case and data scale.
- Compiles cleanly with `cargo check` and zero `unsafe`.

## References

- `docs/GUIDE.md` — full copy-pasteable recipes, native handle wrappers, theming, benchmarks, and troubleshooting.
- `docs/MIGRATION.md` — `v0.5` / `v0.6` → `v1.0` migration guide (`#[non_exhaustive]` `const fn` builders and new opt-in APIs).
- `examples/native_scrollbar.rs` — `.with_scrollbar(&scroll_handle)`, `uniform_list` (50k rows), 2D corner gap, `Overlay` vs `Reserved`, and `Jump` vs `Page`.
- `examples/scroll_area.rs` — interactive `ScrollArea` + nested scroll + theme presets.
- `examples/virtual_list.rs` — 100,000 variable-height items + scrollbar track markers + drag badge.
- `examples/scroll_driven.rs` — `ScrollTimeline` + `ViewTimeline` scroll-driven animations.
