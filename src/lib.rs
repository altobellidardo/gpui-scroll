//! # `gpui-scroll`
//!
//! Batteries-included smooth scrolling, overlay scrollbars, and variable-height
//! virtualization for [GPUI](https://www.gpui.rs/).
//!
//! The crate is organized into four core building blocks that work both with
//! GPUI and standalone (`default-features = false`) for fast, deterministic unit
//! testing:
//!
//! - [`physics`]: Frame-rate independent smooth scrolling, high-res wheel
//!   normalization, and rubber-band overscroll math.
//! - [`scrollbar`]: Overlay scrollbar thumb geometry, min-size clamping,
//!   drag-to-offset mapping, and auto-hide opacity state machine.
//! - [`virtual_list`]: `O(log n)` variable-height virtualization backed by a
//!   Fenwick tree.
//! - [`state`]: Unified [`state::ScrollState`] with [`state::StickToBottom`]
//!   and nested scroll chaining.
//!
//! ## Example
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
    ScrollArea, ScrollAreaHandle, ScrollAxis, ScrollbarLayout, ScrollbarTheme, TrackClickBehavior,
    scroll_area,
};

#[cfg(feature = "gpui")]
pub use gpui_native::{IntoScrollHandle, ScrollableExt, ScrollbarWrapper};

#[cfg(feature = "gpui")]
pub use gpui_virtual::{ScrollbarMarker, VirtualList, VirtualListHandle, virtual_list};

pub use physics::{ScrollPhysics, SmoothScrollConfig, WheelDelta};
pub use scrollbar::{ScrollbarGeometry, ScrollbarStyle, ScrollbarVisibility};
pub use state::{EdgeThresholdTracker, ScrollChaining, ScrollLatching, ScrollState, StickToBottom};
pub use timeline::{Easing, ScrollRange, ScrollTimeline, ViewRange, ViewTimeline, lerp};
pub use virtual_list::{ScrollAlign, ScrollSnap, StickyHeaderLayout, VirtualMetrics};
