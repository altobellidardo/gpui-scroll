# gpui-scroll

Batteries-included smooth scrolling, overlay scrollbars, and variable-height virtualization for [GPUI](https://www.gpui.rs/).

> **Status:** Early development (`0.1.0`). APIs may evolve before `1.0`.

## Why `gpui-scroll`?

GPUI renders at 120fps, but building great scroll experiences out of the box still requires solving several recurring pain points:

- **No built-in overlay scrollbar** — `overflow_y_scroll()` scrolls, but leaves scrollbar chrome, thumb clamping, and auto-hide behavior up to every app.
- **High-resolution wheel & momentum tuning** — mice like Logitech MX Master or trackpads need smooth, interruptible physics without jitter.
- **Variable-height virtualized lists** — feeds, chat UIs, and log viewers need fast `O(log n)` offset lookups, measured height caching, and rock-solid `stick-to-bottom` behavior without disappearing thumbs.
- **Nested scroll boundaries** — cleanly deciding when an inner scroll container consumes wheel deltas vs. chaining to its parent.

## Planned & Current Modules

| Module | Purpose |
| :--- | :--- |
| `physics` | Critically damped / exponential smooth-scroll integrator with high-res wheel normalization and rubber-band overscroll math. |
| `scrollbar` | Overlay scrollbar thumb geometry, min-thumb clamping, drag-to-offset mapping, and auto-hide visibility state machine. |
| `virtual_list` | Variable-height item measurement cache with `O(log n)` Fenwick tree prefix sums for instant scroll-to-index and visible range queries. |
| `state` | `ScrollState` with `StickToBottom`, scroll chaining / boundary propagation, and programmatic scroll-to targets. |

## Installation

Add `gpui-scroll` to your `Cargo.toml`:

```toml
[dependencies]
gpui-scroll = "0.1"
```

If you only want the pure-Rust scroll physics, scrollbar geometry, and virtual-list math (for custom GPUI forks or headless testing without pulling in `gpui`):

```toml
[dependencies]
gpui-scroll = { version = "0.1", default-features = false }
```

## Quick Example

```rust
use gpui_scroll::{
    physics::{ScrollPhysics, SmoothScrollConfig},
    scrollbar::{ScrollbarGeometry, ScrollbarStyle},
    virtual_list::VirtualMetrics,
};

let mut metrics = VirtualMetrics::new(10_000, 44.0);
metrics.set_measured_height(42, 128.0);

let visible = metrics.visible_range(1200.0, 600.0, 2);
assert!(visible.contains(&42));

let geom = ScrollbarGeometry::compute(1200.0, 600.0, metrics.total_height(), &ScrollbarStyle::default());
assert!(geom.is_scrollable());
```

## Development

```bash
# Fast unit tests (no GPUI build required)
cargo test --no-default-features

# Full build & tests with GPUI
cargo test

# Lint & formatting
cargo fmt --check
cargo clippy --all-targets --no-default-features
```

## License

Dual-licensed under either of:

- MIT License ([LICENSE-MIT](LICENSE-MIT))
- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))

at your option.
