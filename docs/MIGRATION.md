# Migration Guide (`v0.5` / `v0.6` → `v1.0`)

`gpui-scroll v1.0` freezes the public API for SemVer stability. Most existing code continues to compile unchanged; the only breaking changes are `#[non_exhaustive]` annotations added to configuration structs and extensible enums so `1.x` releases can add options without breaking downstream callers.

---

## 1. Configuration Structs (`#[non_exhaustive]`)

`SmoothScrollConfig`, `ScrollbarStyle`, `ScrollbarTheme`, and `ThumbRenderState` are now marked `#[non_exhaustive]`. Direct struct literals from outside the crate are no longer allowed. Use `::new()` (usable in `const` and `static` contexts) or `Default::default()` with the `const fn` builder methods instead.

### `SmoothScrollConfig`

**Before (`v0.5` / `v0.6`):**
```rust
use gpui_scroll::SmoothScrollConfig;

let config = SmoothScrollConfig {
    line_height: 40.0,
    smoothing_half_life_secs: 0.05,
    ..SmoothScrollConfig::default()
};
```

**After (`v1.0`):**
```rust
use gpui_scroll::SmoothScrollConfig;

const CONFIG: SmoothScrollConfig = SmoothScrollConfig::new()
    .with_line_height(40.0)
    .with_smoothing_half_life_secs(0.05);
```

Available `const fn` builders: `with_line_height`, `with_smoothing_half_life_secs`, `with_programmatic_duration_secs`, `with_stop_epsilon`, and `with_pixel_multiplier`.

### `ScrollbarStyle`

**Before (`v0.5` / `v0.6`):**
```rust
use gpui_scroll::ScrollbarStyle;

let style = ScrollbarStyle {
    min_thumb_length: 36.0,
    auto_hide_delay_ms: 1_200.0,
    ..ScrollbarStyle::default()
};
```

**After (`v1.0`):**
```rust
use gpui_scroll::ScrollbarStyle;

const STYLE: ScrollbarStyle = ScrollbarStyle::new()
    .with_min_thumb_length(36.0)
    .with_auto_hide_delay_ms(1_200.0);
```

Available `const fn` builders: `with_thickness`, `with_min_thumb_length`, `with_track_padding`, `with_auto_hide_delay_ms`, and `with_fade_duration_ms`.

### `ScrollbarTheme`

**Before (`v0.5` / `v0.6`):**
```rust
use gpui_scroll::ScrollbarTheme;

let theme = ScrollbarTheme {
    track_hit_width: 20.0,
    always_visible: true,
    ..ScrollbarTheme::macos()
};
```

**After (`v1.0`):**
```rust
use gpui_scroll::ScrollbarTheme;

let theme = ScrollbarTheme::macos()
    .track_hit_width(20.0)
    .with_always_visible(true);
```

All fields remain directly readable, and every field has a matching `const fn` builder (`thumb_color`, `thumb_hover_color`, `thumb_drag_color`, `track_color`, `track_hover_color`, `thickness`, `track_hit_width`, `border_radius`, `with_always_visible`, `margin`).

### `ThumbRenderState`

`ThumbRenderState` is constructed by `gpui-scroll` and passed to `.render_thumb(|state| ...)`. Reading fields (`state.thumb_length`, `state.thickness`, `state.opacity`, etc.) is unchanged; if you destructure it in a pattern, add `..`:

```rust
.render_thumb(|ThumbRenderState { thumb_length, opacity, .. }| {
    // custom thumb element
})
```

---

## 2. Extensible Enums (`#[non_exhaustive]`)

`Easing` and `ScrollRange` are marked `#[non_exhaustive]` so future `1.x` releases can add easing curves or range units without a major version bump. Add a wildcard arm when matching exhaustively:

**Before (`v0.5` / `v0.6`):**
```rust
let label = match easing {
    Easing::Linear => "linear",
    Easing::EaseInQuad => "ease-in-quad",
    Easing::EaseOutQuad => "ease-out-quad",
    Easing::EaseInOutQuad => "ease-in-out-quad",
    Easing::EaseInCubic => "ease-in-cubic",
    Easing::EaseOutCubic => "ease-out-cubic",
    Easing::EaseInOutCubic => "ease-in-out-cubic",
};
```

**After (`v1.0`):**
```rust
let label = match easing {
    Easing::Linear => "linear",
    Easing::EaseOutCubic => "ease-out-cubic",
    _ => "custom",
};
```

Closed domain enums (`WheelDelta`, `ScrollAxis`, `ScrollbarLayout`, `TrackClickBehavior`, `ScrollChaining`, `ScrollAlign`, `ScrollSnap`, `ViewRange`) remain exhaustive.

---

## 3. Removed Pre-`1.0` Helper (`v0.5` → `v0.6`+)

`gpui_scroll::physics::rubber_band` was removed in `v0.6.0`. No other public APIs were removed.

---

## 4. New Opt-In Capabilities Available in `v0.6` / `v1.0`

- **Immediate `1:1` trackpad pixel scrolling (`direct_pixel_scroll`):** Keep exponential smoothing for discrete wheel lines (`WheelDelta::Lines`) and `scroll_to` tweens while bypassing smoothing lag on continuous OS trackpad `WheelDelta::Pixels` streams:
  ```rust
  let handle = ScrollAreaHandle::new().with_direct_pixel_scroll(true);
  // or per-widget:
  scroll_area("editor", &handle).direct_pixel_scroll(true)
  ```
- **`O(1)` viewport culling & dirty-check caching (`ViewTimeline::is_visible` + `TimelineCache`):** Skip easing evaluation and style rebuilds for off-screen or unchanged subscribers in 1,000+ element scroll-driven scenes:
  ```rust
  use gpui_scroll::{Easing, TimelineCache};

  let mut cache = TimelineCache::default();
  let opacity = if vtl.is_visible() {
      vtl.entry_exit_opacity(Easing::EaseOutCubic)
  } else {
      0.0
  };
  if let Some(next) = cache.update(opacity) {
      // apply updated style; call `cache.invalidate()` on viewport resize or list reorder
  }
  ```
- **Explicit memory compaction (`shrink_to_fit`):** Release retained Fenwick tree and height buffer capacity immediately after clearing or filtering large `VirtualMetrics` / `VirtualListHandle` lists:
  ```rust
  self.list.set_item_count(0);
  self.list.shrink_to_fit();
  ```
