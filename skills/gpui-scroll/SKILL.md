---
name: gpui-scroll
description: "Trigger: gpui-scroll, ScrollArea, VirtualList, GPUI scrollbar, smooth scroll, StickToBottom. Implement smooth scrolling and virtualization in GPUI apps."
license: MIT OR Apache-2.0
metadata:
  author: altobellidardo
  version: "0.5.0"
---

## Activation Contract

Use when adding or fixing scrollable containers, overlay scrollbars, nested scrolling, chat/log `StickToBottom`, or large variable-height lists in a Rust GPUI application using `gpui-scroll`.

## Hard Rules

- Store `ScrollAreaHandle` or `VirtualListHandle` on the GPUI view struct; never recreate a handle inside `Render::render`.
- After calling programmatic handle methods (`scroll_to_top`, `scroll_to_bottom`, `scroll_to_index`, `set_item_count`) inside event handlers (`on_click`, `on_key_down`), call `window.refresh()`, never `window.request_animation_frame()`.
- Do not wrap `ScrollArea` inside another raw `overflow_y_scroll()` for the same axis.
- Use `VirtualList` (not `ScrollArea`) whenever item count exceeds ~200 or items have dynamic heights at scale.
- Use `default-features = false` when only `ScrollPhysics`, `ScrollbarGeometry`, `VirtualMetrics`, or `ScrollState` are needed (headless tests or WASM).

## Decision Gates

| Scenario | Component | Key Configuration |
| :--- | :--- | :--- |
| Existing GPUI `div().overflow_y_scroll()` or `uniform_list` | `ScrollableExt` (`.with_scrollbar(id, &handle)`) | Works directly on native `ScrollHandle` / `UniformListScrollHandle` with zero extra view state |
| Forms, settings, articles (< ~200 children) | `scroll_area(id, &handle)` | `.flex_1().w_full().smooth(true).scroll_shadows(true)` |
| Feeds, logs, chats (200 – 1M+ variable-height rows) | `virtual_list(id, &handle, render_item)` | `.overscan(4).markers(...)` + `VirtualListHandle::new(count, est_h)` |
| Chat / streaming logs pinned to bottom | Either handle | `.with_stick_to_bottom(StickToBottom::enabled(24.0))` |
| Scrollable box inside another scrollable view | Inner container | `.chaining(ScrollChaining::Contain)` |
| Infinite pagination near top/bottom | `VirtualList` | `.on_reach_end(200.0, cb)` / `.on_reach_start(200.0, cb)` |
| Shrinking headers, progress bars, reveal effects | `handle.timeline()` / `handle.view_timeline(ix)` | `ScrollRange::Pixels` / `ViewRange::Entry\|Contain\|Exit\|Cover` + `.with_reduced_motion(...)` |
| Custom scrollbar look & layout | `.scrollbar_theme(...)` / `.scrollbar_layout(...)` | Presets (`macos`, `windows`, `minimal`, `always_visible`) + `.scrollbar_w()`, `.scrollbar_thumb()`, `.scrollbar_rounded()`, `ScrollbarLayout::Overlay\|Reserved`, `TrackClickBehavior::Jump\|Page` |

## Execution Steps

1. Add `gpui-scroll = "0.3"` to `Cargo.toml`.
2. Add a `ScrollAreaHandle` or `VirtualListHandle` field to the GPUI view struct and initialize it in `new()`.
3. Render `scroll_area(...)` or `virtual_list(...)` inside `Render::render` with sizing (`.flex_1().w_full()` or explicit `.h(px(...))`).
4. For `VirtualList`, update item counts via `handle.set_item_count(n)` and jump via `handle.scroll_to_index(ix, ScrollAlign::Center)`.
5. Trigger `window.refresh()` after programmatic handle mutations in event handlers.

## Output Contract

Ensure:
- Handle is persisted on the view struct.
- Correct component (`ScrollArea` vs `VirtualList`) matches the data scale.
- Compiles cleanly with `cargo check` and zero `unsafe`.

## References

- `docs/GUIDE.md` — full copy-pasteable recipes, theming guide, and troubleshooting.
- `examples/scroll_area.rs` — interactive `ScrollArea` + nested scroll + theme presets.
- `examples/virtual_list.rs` — 100,000 variable-height items + scrollbar track markers.
