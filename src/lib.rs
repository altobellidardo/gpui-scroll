//! # `gpui-scroll`
//!
//! Batteries-included smooth scrolling, overlay & reserved-space scrollbars,
//! `O(log n)` variable-height virtualization, and scroll-driven animations for
//! [GPUI](https://www.gpui.rs/).
//!
//! ## Architecture
//!
//! The crate separates its **zero-dependency pure-Rust engine** (available with
//! `default-features = false` for headless tests, WASM, or custom GPUI forks) from
//! its **GPUI rendering layer** (enabled by default via the `gpui` feature):
//!
//! - [`physics`]: Frame-rate independent smooth scrolling, wheel normalization,
//!   and interruptible `ease_out_cubic` programmatic tweens.
//! - [`scrollbar`]: Thumb geometry, min-size clamping, drag-to-offset mapping,
//!   and auto-hide opacity state machine.
//! - [`mod@virtual_list`]: Fenwick-tree backed [`VirtualMetrics`] (`O(log n)` updates,
//!   visible ranges, scroll anchoring, CSS-like [`ScrollSnap`], and sticky headers).
//! - [`state`]: Unified [`ScrollState`] with [`StickToBottom`], [`ScrollChaining`],
//!   [`EdgeThresholdTracker`], and [`ScrollLatching`].
//! - [`timeline`]: CSS-inspired [`ScrollTimeline`] and [`ViewTimeline`] with
//!   `prefers-reduced-motion` support.
//! - `gpui_native` *(feature `gpui`)*: Zero-state `ScrollableExt` extension trait
//!   (`.with_scrollbar(&handle)`) directly on native `gpui::ScrollHandle` and
//!   `UniformListScrollHandle`.
//! - `gpui_ext` *(feature `gpui`)*: Smooth `ScrollArea` (1D & 2D with `Shift+Wheel`,
//!   corner gap, `Overlay` vs `Reserved` layout, `Jump` vs `Page` track click, themes).
//! - `gpui_virtual` *(feature `gpui`)*: `VirtualList` for 100k–1M+ variable-height rows.
//!
//! ## Quick Start — Pure-Rust Core (Runnable)
//!
//! ```rust
//! use gpui_scroll::{ScrollState, StickToBottom, VirtualMetrics, WheelDelta};
//!
//! let mut metrics = VirtualMetrics::new(10_000, 44.0);
//! metrics.set_measured_height(10, 128.0);
//!
//! let mut state = ScrollState::new().with_stick_to_bottom(StickToBottom::enabled(24.0));
//! state.update_bounds(600.0, metrics.total_height());
//! state.on_wheel(WheelDelta::Lines(-2.0));
//!
//! while state.tick(1.0 / 120.0) {}
//!
//! let visible = metrics.visible_range(state.offset(), 600.0, 2);
//! assert!(!visible.is_empty());
//! ```
//!
//! ## Quick Start — One-Line Native GPUI Scrollbar
//!
//! ```rust,ignore
//! use gpui_scroll::{ScrollableExt, ScrollbarLayout, TrackClickBehavior};
//!
//! div()
//!     .id("feed")
//!     .size_full()
//!     .overflow_y_scroll()
//!     .track_scroll(&self.scroll_handle)
//!     .children(rows)
//!     .with_scrollbar("feed-sb", &self.scroll_handle)
//!     .scrollbar_layout(ScrollbarLayout::Reserved)
//!     .track_click(TrackClickBehavior::Page)
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod physics;
pub mod scrollbar;
pub mod state;
pub mod timeline;
pub mod virtual_list;

#[cfg(feature = "gpui")]
pub mod gpui_ext;

#[cfg(feature = "gpui")]
pub mod gpui_native;

#[cfg(feature = "gpui")]
pub mod gpui_virtual;

#[cfg(feature = "gpui")]
pub use gpui_ext::{
    ScrollArea, ScrollAreaHandle, ScrollAxis, ScrollbarLayout, ScrollbarTheme, ThumbRenderState,
    ThumbRenderer, TrackClickBehavior, scroll_area,
};

#[cfg(feature = "gpui")]
pub use gpui_native::{IntoScrollHandle, ScrollableExt, ScrollbarWrapper};

#[cfg(feature = "gpui")]
pub use gpui_virtual::{ScrollbarMarker, VirtualList, VirtualListHandle, virtual_list};

pub use physics::{ScrollPhysics, SmoothScrollConfig, WheelDelta};
pub use scrollbar::{ScrollbarGeometry, ScrollbarStyle, ScrollbarVisibility};
pub use state::{EdgeThresholdTracker, ScrollChaining, ScrollLatching, ScrollState, StickToBottom};
pub use timeline::{
    Easing, ScrollRange, ScrollTimeline, TimelineCache, ViewRange, ViewTimeline, lerp,
};
pub use virtual_list::{ScrollAlign, ScrollSnap, StickyHeaderLayout, VirtualMetrics};
