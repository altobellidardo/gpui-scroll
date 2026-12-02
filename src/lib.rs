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

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod physics;
pub mod scrollbar;
pub mod state;
pub mod virtual_list;

#[cfg(feature = "gpui")]
pub mod gpui_ext;

#[cfg(feature = "gpui")]
pub use gpui_ext::{ScrollArea, ScrollAreaHandle, ScrollbarTheme, scroll_area};

pub use physics::{ScrollPhysics, SmoothScrollConfig, WheelDelta};
pub use scrollbar::{ScrollbarGeometry, ScrollbarStyle, ScrollbarVisibility};
pub use state::{ScrollChaining, ScrollState, StickToBottom};
pub use virtual_list::VirtualMetrics;
