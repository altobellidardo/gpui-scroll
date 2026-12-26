<div align="center">

# `gpui-scroll`

**Batteries-included smooth scrolling, overlay scrollbars, and variable-height virtualization for [GPUI](https://www.gpui.rs/).**

[![Live Demo](https://img.shields.io/badge/demo-live%20WASM-E87B35.svg)](https://gpui-scroll.altobellidardo.workers.dev)
[![Crates.io](https://img.shields.io/crates/v/gpui-scroll.svg)](https://crates.io/crates/gpui-scroll)
[![Docs.rs](https://docs.rs/gpui-scroll/badge.svg)](https://docs.rs/gpui-scroll)
[![CI](https://github.com/altobellidardo/gpui-scroll/actions/workflows/ci.yml/badge.svg)](https://github.com/altobellidardo/gpui-scroll/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![MSRV](https://img.shields.io/badge/MSRV-1.85-orange.svg)](https://www.rust-lang.org)
[![Unsafe](https://img.shields.io/badge/unsafe-forbidden-brightgreen.svg)](src/lib.rs)

[Live Website & WASM Demos](https://gpui-scroll.altobellidardo.workers.dev) • [Why gpui-scroll?](#why-gpui-scroll) • [Quick Start](#quick-start) • [Usage Guide](docs/GUIDE.md) • [AI Agent Skill](skills/gpui-scroll/SKILL.md) • [Roadmap](ROADMAP.md) • [Contributing](CONTRIBUTING.md)

</div>

---

> **Status:** `v2.0.0` is live — upgraded to **`gpui 0.3.0`**! SemVer-stable API with `#[non_exhaustive]` `const fn` builders, window-level thumb drag capture, timer-backed zero-CPU auto-hide, custom `.render_thumb(...)`, wired `.latching(true)`, single-pass `f64` Fenwick virtualization (`44.8 ns` on 1M rows), batched `paint_quad` scrollbar markers, `TimelineCache` + `ViewTimeline::is_visible()` culling, `prefers-reduced-motion`, opt-in `direct_pixel_scroll`, and `HiDPI` physical pixel snapping. Try the [live WASM demos](https://gpui-scroll.altobellidardo.workers.dev) or see the [v1.0 Migration Guide](docs/MIGRATION.md).

<p align="center">
  <a href="https://gpui-scroll.altobellidardo.workers.dev">
    <img src="docs/demo.gif" alt="gpui-scroll v1.0 native GPUI VirtualList showcase — 100k variable-height rows, live drag badge, and paint_quad markers" width="840" />
  </a>
</p>

## Why `gpui-scroll`?

GPUI renders at 120fps, but shipping a polished scroll experience in real desktop apps still means solving the same tricky problems over and over:

| Pain point in raw GPUI | How `gpui-scroll` solves it |
| :--- | :--- |
| `overflow_y_scroll()` has no visual scrollbar | Overlay scrollbar geometry with min-thumb clamping, drag-to-offset, and macOS/Windows-style auto-hide fade. |
| High-res mouse wheels (e.g. MX Master) feel choppy or jumpy | Frame-rate independent smooth-scroll integrator with normalized `Lines` / `Pixels` deltas and immediate direction reversal. |
| Bottom-aligned lists (`ListAlignment::Bottom`) can lose or miscalculate the thumb | Clamped progress math (`0.0..=1.0`) + first-class `StickToBottom` tracker that pins on new content and unpins cleanly on upward scroll. |
| Variable-height virtualized lists are slow or hard to index | Fenwick-tree backed `VirtualMetrics` with `O(log n)` height updates, offset queries, and visible-range binary lifting. |
| Nested scroll containers fight over wheel events | Configurable `ScrollChaining` (`Always` / `Contain`) that returns exact unconsumed overflow deltas. |

## Quick Start

Add `gpui-scroll` to your `Cargo.toml`:

```toml
[dependencies]
gpui-scroll = "2.0"
```

### 0. One-Line Drop-In on Native `gpui::ScrollHandle` / `UniformListScrollHandle`

```rust,ignore
use gpui_scroll::{ScrollableExt, ScrollbarLayout, TrackClickBehavior};

div()
    .id("my-list")
    .size_full()
    .overflow_y_scroll()
    .track_scroll(&self.scroll_handle)
    .children(rows)
    .with_scrollbar("my-list-sb", &self.scroll_handle)
    .scrollbar_w(6.0, 10.0)
    .scrollbar_rounded(999.0)
    .scrollbar_layout(ScrollbarLayout::Reserved)
    .track_click(TrackClickBehavior::Page)
```

### 1. GPUI `ScrollArea` (Smooth Scroll + Overlay Scrollbar)

```rust,ignore
use gpui_scroll::{ScrollAreaHandle, ScrollChaining, ScrollbarTheme, scroll_area};

// Store on your view struct:
let scroll = ScrollAreaHandle::new();

// Inside your `Render::render`:
scroll_area("feed", &self.scroll)
    .flex_1()
    .w_full()
    .smooth(true)
    .scroll_shadows(true)
    .scrollbar_theme(ScrollbarTheme::macos()) // or ::windows(), ::minimal(), ::always_visible()
    .chaining(ScrollChaining::Contain)
    .child(my_content)
```

### 2. GPUI `VirtualList` (100,000+ Variable-Height Items + Track Markers)

```rust,ignore
use gpui_scroll::{ScrollbarMarker, ScrollbarTheme, StickToBottom, VirtualListHandle, virtual_list};

let list = VirtualListHandle::new(100_000, 56.0)
    .with_stick_to_bottom(StickToBottom::enabled(24.0));

virtual_list("logs", &self.list, |ix, _window, _cx| render_row(ix))
    .flex_1()
    .w_full()
    .overscan(4)
    .scroll_shadows(true)
    .scrollbar_theme(ScrollbarTheme::always_visible())
    .markers(self.markers.clone())
```

Run the interactive desktop showcases:

```bash
cargo run --example scroll_area --release
cargo run --example virtual_list --release
cargo run --example scroll_driven --release
```

See [docs/GUIDE.md](docs/GUIDE.md) for full recipes, theming, and troubleshooting.

### Using with AI Coding Agents

`gpui-scroll` ships an official LLM-first Agent Skill at [skills/gpui-scroll/SKILL.md](skills/gpui-scroll/SKILL.md) (compatible with Antigravity, Cursor, Claude Code, and Codex):

```bash
npx skills add altobellidardo/gpui-scroll
```

### Pure-Rust Core (Zero Dependencies / Headless / WASM)

```toml
[dependencies]
gpui-scroll = { version = "2.0", default-features = false }
```

### Example: 50,000 Variable-Height Items with `StickToBottom`

```rust
use gpui_scroll::{ScrollState, StickToBottom, VirtualMetrics, WheelDelta};

// 1. Track 50,000 items with an estimated height of 44px
let mut metrics = VirtualMetrics::new(50_000, 44.0);
metrics.set_measured_height(10, 120.0);
metrics.set_measured_height(11, 88.0);

// 2. Create a scroll state pinned to the bottom (ideal for chats & log viewers)
let mut state = ScrollState::new().with_stick_to_bottom(StickToBottom::enabled(24.0));
state.update_bounds(600.0, metrics.total_height());

// 3. Apply a wheel gesture and advance smooth-scroll frames at 120fps
state.on_wheel(WheelDelta::Lines(-3.0));
while state.tick(1.0 / 120.0) {
    // Request next frame while animating or fading out scrollbar
}

// 4. Query only the visible items + overscan and the overlay thumb geometry
let visible = metrics.visible_range(state.offset(), 600.0, 2);
let thumb = state.scrollbar_geometry();

assert!(!visible.is_empty());
assert!(thumb.is_scrollable());
```

Run the included examples:

```bash
# Headless core example (no GPUI compile needed)
cargo run --example basic --no-default-features

# Interactive GPUI showcases
cargo run --example native_scrollbar --release
cargo run --example scroll_area --release
cargo run --example virtual_list --release
cargo run --example scroll_driven --release
```

## Architecture

`gpui-scroll` splits its **pure-Rust scroll engine** from its **GPUI rendering layer** so layout math, physics, and virtualization stay fast, portable, and 100% deterministic:

```text
gpui-scroll
├── physics       → WheelDelta, SmoothScrollConfig, ScrollPhysics
├── scrollbar     → ScrollbarStyle, ScrollbarGeometry, ScrollbarVisibility
├── virtual_list  → VirtualMetrics (Fenwick tree: O(log n) update & binary lifting), ScrollAlign, ScrollSnap, StickyHeaderLayout
├── state         → ScrollState, StickToBottom, ScrollChaining, EdgeThresholdTracker, ScrollLatching
├── timeline      → ScrollTimeline, ViewTimeline, TimelineCache, ScrollRange, ViewRange, Easing, lerp()
├── gpui_ext      → ScrollArea, ScrollAreaHandle, ScrollAxis, ScrollbarTheme, ScrollbarLayout, TrackClickBehavior (behind `gpui` feature)
├── gpui_native   → ScrollableExt, IntoScrollHandle, ScrollbarWrapper for native ScrollHandle & UniformListScrollHandle (behind `gpui` feature)
└── gpui_virtual  → VirtualList, VirtualListHandle, ScrollbarMarker (behind `gpui` feature)
```

## Roadmap

See [ROADMAP.md](ROADMAP.md) for the full milestone plan from `v0.1` to `v1.0`. Highlights:

- **`v0.1` – `v0.3`** — Core physics, overlay scrollbar math, Fenwick-tree `VirtualMetrics`, `ScrollArea`, and 100k+ variable-height `VirtualList`.
- **`v0.4`** — Scroll-Driven Animations (`ScrollTimeline` + `ViewTimeline`), sticky headers, scroll snap, drag badges, 2D/`Shift+Wheel` scroll, and keyboard nav.
- **`v0.5`** — One-line `ScrollableExt` for native `gpui::ScrollHandle` & `UniformListScrollHandle`, `Overlay` vs `Reserved` layout, 2D corner gap, `Page` track click, Tailwind shortcuts, and Criterion benchmarks/optimizations.
- **`v0.6`** — Window-level drag capture, zero-CPU idle timers, custom `.render_thumb(...)`, wired `.latching(true)`, single-pass `f64` Fenwick queries, batched `paint_quad` markers, `TimelineCache` culling, `prefers-reduced-motion`, `direct_pixel_scroll`, `shrink_to_fit`, and `HiDPI` snapping.
- **`v1.0` (Current)** — SemVer-stable public API (`#[non_exhaustive]` + `const fn` builders), multi-OS CI (Linux, macOS, Windows + WASM), modularized GPUI layer, and [Migration Guide](docs/MIGRATION.md).

## Development

```bash
# Run core unit & doc tests (fast, no GPUI compile needed)
cargo test --no-default-features

# Run Criterion benchmarks (10k–1M items, ~45 ns single-pass visible range)
cargo bench --no-default-features --bench core_bench

# Run Clippy with pedantic lints
cargo clippy --all-targets --no-default-features -- -D warnings

# Verify formatting
cargo fmt --all -- --check

# Check full GPUI integration
cargo check --all-targets
```

## Contributing

Contributions, bug reports, and feature requests are welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) and our [Code of Conduct](CODE_OF_CONDUCT.md) before opening a pull request.

## License

Dual-licensed under either of:

- **MIT License** ([LICENSE-MIT](LICENSE-MIT))
- **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE))

at your option.
