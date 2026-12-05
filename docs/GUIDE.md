# `gpui-scroll` Usage Guide

Practical recipes for smooth scrolling, customizable overlay/reserved scrollbars, and 1M+ variable-height virtualization in GPUI (`v1.0.0`). Try the [interactive WASM demos](https://gpui-scroll.altobellidardo.workers.dev) or see the [v1.0 Migration Guide](MIGRATION.md) for upgrading from `v0.5`/`v0.6`.

---

## 1. Choosing the Right Component

| Need | Use | Why |
| :--- | :--- | :--- |
| Existing `div().overflow_y_scroll()` or `uniform_list` | `ScrollableExt` (`.with_scrollbar()`) | Attaches drag/click/hover/auto-hide/Reserved scrollbars to native `ScrollHandle` & `UniformListScrollHandle` with zero extra view state. |
| Settings page, form, sidebar, 2D canvas (< ~200 elements) | `ScrollArea` | Renders all children normally, clips on GPU, adds `f64` smooth wheel physics, edge shadows, and 1D/2D scrollbars. |
| Chat, log viewer, feed, table (200 – 1,000,000+ rows) | `VirtualList` | Renders only visible rows + `overscan`, auto-measures variable heights in an `O(log n)` Fenwick tree, supports sticky headers, snap, and `prepend_items`. |
| Headless tests, custom renderer, or WebAssembly | Core (`default-features = false`) | Zero dependencies, `#![forbid(unsafe_code)]`: `ScrollPhysics`, `ScrollbarGeometry`, `VirtualMetrics`, `ScrollState`, `timeline`. |

---

## 2. Recipe: `ScrollArea` with Smooth Scroll & Edge Shadows

Store `ScrollAreaHandle` on your view struct so scroll state persists across frames:

```rust
use gpui::{Context, IntoElement, ParentElement, Render, Styled, Window, div};
use gpui_scroll::{ScrollAreaHandle, ScrollbarTheme, scroll_area};

struct MyView {
    scroll: ScrollAreaHandle,
}

impl MyView {
    fn new() -> Self {
        Self {
            scroll: ScrollAreaHandle::new(),
        }
    }
}

impl Render for MyView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().flex().flex_col().child(
            scroll_area("my-scroll", &self.scroll)
                .flex_1()
                .w_full()
                .smooth(true)
                .scroll_shadows(true)
                .scrollbar_theme(ScrollbarTheme::macos())
                .child(div().flex().flex_col().gap_2().p_4().child("Content...")),
        )
    }
}
```

> **Tip:** `ScrollArea` automatically applies `.relative().overflow_hidden().min_h_0().min_w_0()`, so `.flex_1()` works inside flex columns without extra boilerplate. For horizontal or 2D layouts, pass `.axis(ScrollAxis::Horizontal)` or `.axis(ScrollAxis::Both)` (with automatic `Shift + Wheel` horizontal scrolling, 2D corner gap, and horizontal handle helpers like `scroll_to_x`, `scroll_to_left`, `scroll_to_right`, and `timeline_x`).

---

## 3. Recipe: `VirtualList` with 100,000 Variable-Height Items & Markers

`VirtualList` only constructs rows intersecting the viewport (plus `overscan`), and measures each rendered row's actual height automatically:

```rust
use gpui::{Context, IntoElement, ParentElement, Render, SharedString, Styled, Window, div, hsla};
use gpui_scroll::{
    ScrollAlign, ScrollbarMarker, ScrollbarTheme, StickToBottom, VirtualListHandle, virtual_list,
};

struct LogViewer {
    list: VirtualListHandle,
    markers: Vec<ScrollbarMarker>,
}

impl LogViewer {
    fn new() -> Self {
        let list = VirtualListHandle::new(100_000, 56.0)
            .with_stick_to_bottom(StickToBottom::enabled(24.0));

        let markers = vec![
            ScrollbarMarker::new(0.25, hsla(0.0, 0.85, 0.60, 0.90)).height(3.0),
            ScrollbarMarker::new(0.72, hsla(0.11, 0.90, 0.58, 0.80)).height(3.0),
        ];

        Self { list, markers }
    }
}

impl Render for LogViewer {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        virtual_list("logs", &self.list, |ix, _window, _cx| {
            div()
                .px_4()
                .py_2()
                .child(SharedString::from(format!("Log line #{ix}")))
        })
        .flex_1()
        .w_full()
        .overscan(4)
        .scrollbar_theme(ScrollbarTheme::always_visible())
        .markers(self.markers.clone())
    }
}
```

### Programmatic Navigation, Sticky Headers, Snap & Upward Prepend

Inside click or keyboard handlers, call the handle method followed by `window.refresh()`:

```rust
// Smooth ease-out-cubic glide (350ms, interruptible by wheel/drag)
self.list.scroll_to_index(50_000, ScrollAlign::Center);
window.refresh();

// Append live items (automatically stays pinned if StickToBottom is active)
self.list.set_item_count(self.list.len() + 1);
window.refresh();

// Prepend older history at index 0 with automatic scroll anchoring (viewport stays steady)
self.list.prepend_items(50);
window.refresh();
```

`VirtualList` also supports sticky section headers, CSS-like scroll snap points, floating drag badges, and keyboard navigation (`PageUp`/`PageDown`/`Home`/`End`/arrows):

```rust
virtual_list("logs", &self.list, |ix, _window, _cx| render_row(ix))
    .flex_1()
    .sticky_headers(vec![0, 50, 120])
    .snap(ScrollSnap::Start)
    .drag_badge(|top_ix| format!("Row #{}", top_ix + 1).into())
    .focus_handle(&self.focus_handle)
```

### Infinite Scroll (`on_reach_end` / `on_reach_start`)

```rust
virtual_list("feed", &self.list, |ix, _, _| render_row(ix))
    .on_reach_end(200.0, move |window, _cx| {
        // Load next page; re-arms automatically once more items are appended
        window.refresh();
    })
```

---

## 3b. Recipe: Scroll-Driven Animations (`ScrollTimeline` & `ViewTimeline`)

Drive shrinking headers, reading progress bars, parallax, and entry/exit reveals directly from scroll position:

```rust
use gpui_scroll::{Easing, ScrollRange, TimelineCache, ViewRange};

// ScrollTimeline (shrinking header over first 140px)
let tl = self.list.timeline().with_reduced_motion(reduced);
let header_h = tl.map(&ScrollRange::Pixels(0.0..140.0), 168.0..58.0, Easing::EaseOutCubic);
let read_pct = tl.progress(&ScrollRange::Percent(0.0..1.0));

// ViewTimeline with O(1) viewport culling & dirty-check cache for 1,000+ subscribers
let vtl = self.list.view_timeline(ix).with_reduced_motion(reduced);
let opacity = if vtl.is_visible() {
    vtl.entry_exit_opacity(Easing::EaseOutCubic)
} else {
    0.0
};
if let Some(next_opacity) = cache.update(opacity) {
    // Only rebuild styles when progress actually changed (call `cache.invalidate()` on resize/reorder)
    let _ = next_opacity;
}
let slide_x = vtl.map(ViewRange::Entry, 24.0..0.0, Easing::EaseOutCubic);
```

You can also enable `prefers-reduced-motion` directly on `ScrollArea` / `VirtualList` (or their handles via `.with_reduced_motion(true)` / `.reduced_motion(true)`), which disables smooth scroll interpolation and automatically propagates resting values to `.timeline()` and `.view_timeline(ix)`.

Run `cargo run --example scroll_driven --release` to see all patterns live.

---

## 4. Recipe: Nested Scroll Containers

Prevent an inner scrollable container from leaking wheel deltas to its parent:

```rust
use gpui_scroll::{ScrollAreaHandle, ScrollChaining, scroll_area};

let inner_handle = ScrollAreaHandle::new().with_chaining(ScrollChaining::Contain);

scroll_area("code-block", &inner_handle)
    .h(gpui::px(200.0))
    .w_full()
    .child(code_content)
```

Use `ScrollChaining::Always` (the default) if you want overflow deltas to continue scrolling the outer container once the inner container hits its top or bottom boundary.

For Safari/macOS-style gesture latching (preventing an inner container that scrolls under the cursor mid-gesture from hijacking a continuous wheel burst), enable `.latching(true)` (with optional `.latching_timeout_ms(200.0)`) on `ScrollArea` or `VirtualList`. Intentional pointer movement automatically releases the latch.

---

## 5. One-Line Native GPUI Scrollbars (`ScrollableExt`)

If you already have a raw GPUI `div().overflow_y_scroll().track_scroll(&handle)` or `uniform_list(...).track_scroll(uniform_handle)`, attach an interactive scrollbar in **one line** without storing any extra handle on your view:

```rust
use gpui::{div, uniform_list, hsla, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled};
use gpui_scroll::{ScrollAxis, ScrollableExt, ScrollbarLayout, TrackClickBehavior};

// 1. Works directly on native `gpui::ScrollHandle`
div()
    .id("settings")
    .size_full()
    .overflow_y_scroll()
    .track_scroll(&self.scroll_handle)
    .children(rows)
    .with_scrollbar("settings-sb", &self.scroll_handle)
    .size_full()
    .scrollbar_w(6.0, 10.0)
    .scrollbar_thumb(hsla(0.66, 0.85, 0.68, 0.72))
    .scrollbar_rounded(999.0)
    .scrollbar_auto_hide(true)
    .scrollbar_layout(ScrollbarLayout::Reserved)
    .track_click(TrackClickBehavior::Page)

// 2. Works directly on `uniform_list` + `gpui::UniformListScrollHandle`
uniform_list("items", 50_000, |range, _, _| /* ... */)
    .size_full()
    .track_scroll(self.uniform_handle.clone())
    .vertical_scrollbar("items-sb", &self.uniform_handle)
    .size_full()

// 3. Dual-axis 2D with automatic corner gap (`ScrollAxis::Both`)
div()
    .id("matrix")
    .size_full()
    .overflow_scroll()
    .track_scroll(&self.grid_handle)
    .child(wide_tall_grid)
    .with_scrollbars("matrix-sb", &self.grid_handle, ScrollAxis::Both)
    .size_full()
```

- **`ScrollbarLayout::Overlay`** (default): floats over content with zero layout shift.
- **`ScrollbarLayout::Reserved`**: reserves a dedicated gutter equal to `track_hit_width` so scrollbars never overlap buttons or text.
- **`TrackClickBehavior::Jump`** (default) vs **`TrackClickBehavior::Page`**: choose whether clicking the empty track jumps directly to the cursor or steps one viewport page.
- **2D Corner Gap**: whenever both vertical and horizontal scrollbars are visible simultaneously, both tracks automatically leave an open bottom-right corner gap so they never collide.

Run `cargo run --example native_scrollbar --release` to test all three modes side-by-side.

---

## 6. Customizing `ScrollbarTheme` & Tailwind Shortcuts

Start from any built-in preset (`macos`, `windows`, `minimal`, `always_visible`) and override any field, or use the direct Tailwind-style builder shortcuts on `ScrollArea`, `VirtualList`, and `ScrollbarWrapper`:

```rust
use gpui::hsla;
use gpui_scroll::ScrollbarTheme;

let custom = ScrollbarTheme::macos()
    .thumb_color(hsla(0.60, 0.85, 0.65, 0.60))
    .thumb_hover_color(hsla(0.60, 0.90, 0.72, 0.95))
    .thickness(5.0, 9.0)
    .border_radius(999.0)
    .margin(3.0)
    .with_always_visible(false);

// Or derive automatically from your app's theme tokens (gpui-component / gpui-kit / custom):
let themed = ScrollbarTheme::from_palette(surface_bg, foreground_text, brand_accent);
let auto_mode = ScrollbarTheme::from_dark_mode(is_dark, brand_accent);
```

Direct shortcuts available on all three GPUI elements:
- `.scrollbar_w(idle, hover)`
- `.scrollbar_thumb(color)` / `.scrollbar_track(color)`
- `.scrollbar_rounded(radius)`
- `.scrollbar_auto_hide(bool)`
- `.scrollbar_margin(px)`
- `.scrollbar_layout(ScrollbarLayout::Overlay | Reserved)`
- `.track_click(TrackClickBehavior::Jump | Page)`
- `.render_thumb(|state: ThumbRenderState| ...)` — custom thumb element (gradients, grips, or design-system tokens) while `gpui-scroll` keeps drag capture, geometry, and auto-hide fade managed automatically.

---

## 7. GPUI Forks Compatibility (`gpui-ce`, `gpui-wgpu`, Zed git)

- **Official `gpui = "0.2.2"`**: Supported out of the box with default features (`gpui-scroll = "1.0"`).
- **Community forks (`gpui-ce = "0.3"`, `bezel-gpui-wgpu`, or Zed `git` revisions)**:
  - **Headless engine (always 100% compatible with any fork):** Disable default features to use `ScrollPhysics`, `ScrollbarGeometry`, `VirtualMetrics`, `ScrollState`, `ScrollTimeline`, and `ViewTimeline` with zero GPUI version coupling:
    ```toml
    [dependencies]
    gpui-scroll = { version = "1.0", default-features = false }
    ```
  - **Drop-in `gpui 0.2`-compatible forks:** Override `gpui` in your workspace `Cargo.toml` via `[patch.crates-io]`.

---

## 8. Benchmarks

Run the headless Criterion benchmark suite (`VirtualMetrics` 10k–1M items, `ScrollPhysics`, `ScrollState`, `ScrollbarGeometry`, `ScrollTimeline`, `ViewTimeline`):

```bash
cargo bench --no-default-features --bench core_bench
```

---

## 9. Troubleshooting

| Symptom | Cause | Fix |
| :--- | :--- | :--- |
| Panic: `this method can only be called during request_layout, prepaint, or paint` | Calling `window.request_animation_frame()` inside an event handler (`on_click`, `on_scroll_wheel`). | Call `window.refresh()` in event handlers instead. |
| Scroll feels sluggish in development | Running `cargo run` in unoptimized debug mode. | Test smooth 120fps performance with `cargo run --release`. |
| Scroll state resets every frame | Creating `ScrollAreaHandle::new()` inside `render()`. | Store the handle as a field on your GPUI view struct. |
| Linux build fails on `xattr 0.2.3` (`ENOATTR`) | Upstream `gpui 0.2.2` transitive dependency issue on newer `libc`. | See `.github/workflows/ci.yml` for the 5-line `[patch.crates-io]` workaround, or use `default-features = false` for core tests. |
