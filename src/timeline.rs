//! Scroll-driven animations (`ScrollTimeline` and `ViewTimeline`) with zero dependencies.
//!
//! Inspired by the W3C CSS Scroll-Driven Animations specification (`scroll()` and `view()`),
//! this module lets you map scroll positions and item viewport visibility directly to visual
//! properties (collapsing headers, reading progress bars, parallax, entry/exit reveals) with
//! built-in `prefers-reduced-motion` support.
//!
//! # Example
//! ```rust
//! use gpui_scroll::{Easing, ScrollRange, ScrollTimeline, ViewTimeline};
//!
//! let tl = ScrollTimeline::new(75.0, 1_000.0);
//! let header_h = tl.map(&ScrollRange::Pixels(0.0..150.0), 120.0..48.0, Easing::Linear);
//! assert!((header_h - 84.0).abs() < 1e-3);
//!
//! let vt = ViewTimeline::new(1_000.0, 100.0, 800.0, 500.0);
//! assert!((vt.entry_exit_opacity(Easing::EaseOutCubic) - 1.0).abs() < 1e-4);
//! ```

use std::ops::Range;

/// Standard easing curves for scroll-driven timelines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Easing {
    /// Linear `1:1` mapping (default for scroll-linked timelines).
    #[default]
    Linear,
    /// Quadratic ease-in (`t^2`).
    EaseInQuad,
    /// Quadratic ease-out (`1 - (1 - t)^2`).
    EaseOutQuad,
    /// Quadratic ease-in-out.
    EaseInOutQuad,
    /// Cubic ease-in (`t^3`).
    EaseInCubic,
    /// Cubic ease-out (`1 - (1 - t)^3`).
    EaseOutCubic,
    /// Cubic ease-in-out.
    EaseInOutCubic,
}

impl Easing {
    /// Evaluates the easing curve at `t` (clamped to `0.0..=1.0`).
    #[inline]
    #[must_use]
    pub fn apply(self, t: f32) -> f32 {
        if !t.is_finite() {
            return 0.0;
        }
        let x = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => x,
            Self::EaseInQuad => x * x,
            Self::EaseOutQuad => {
                let inv = 1.0 - x;
                1.0 - inv * inv
            }
            Self::EaseInOutQuad => {
                if x < 0.5 {
                    2.0 * x * x
                } else {
                    let u = -2.0 * x + 2.0;
                    1.0 - (u * u) * 0.5
                }
            }
            Self::EaseInCubic => x * x * x,
            Self::EaseOutCubic => {
                let inv = 1.0 - x;
                1.0 - inv * inv * inv
            }
            Self::EaseInOutCubic => {
                if x < 0.5 {
                    4.0 * x * x * x
                } else {
                    let u = -2.0 * x + 2.0;
                    1.0 - (u * u * u) * 0.5
                }
            }
        }
    }
}

/// Linearly interpolates between `from` and `to` using `t` (`0.0..=1.0`).
#[inline]
#[must_use]
pub fn lerp(from: f32, to: f32, t: f32) -> f32 {
    if !from.is_finite() || !to.is_finite() || !t.is_finite() {
        return from;
    }
    from + (to - from) * t.clamp(0.0, 1.0)
}

/// Range over a [`ScrollTimeline`] in either pixels or normalized percentage (`0.0..=1.0`).
#[derive(Debug, Clone, PartialEq)]
pub enum ScrollRange {
    /// Absolute pixel distance along the scroll axis (e.g. `0.0..150.0` for a shrinking header).
    Pixels(Range<f32>),
    /// Normalized scroll progress range in `0.0..=1.0` (e.g. `0.0..1.0` for a reading progress bar).
    Percent(Range<f32>),
}

/// Drives animations from a scroll container's current offset (`scroll()` in CSS).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollTimeline {
    offset: f32,
    max_offset: f32,
    reduced_motion: bool,
}

impl ScrollTimeline {
    /// Creates a new `ScrollTimeline` from the container's current `offset` and `max_offset`.
    #[must_use]
    pub fn new(offset: f32, max_offset: f32) -> Self {
        let safe_max = if max_offset.is_finite() {
            max_offset.max(0.0)
        } else {
            0.0
        };
        let safe_offset = if offset.is_finite() {
            offset.clamp(0.0, safe_max)
        } else {
            0.0
        };
        Self {
            offset: safe_offset,
            max_offset: safe_max,
            reduced_motion: false,
        }
    }

    /// Enables or disables `prefers-reduced-motion` mode.
    ///
    /// When `true`, `progress()` returns `0.0` (resting/unanimated state) unless
    /// a custom resting value is mapped.
    #[must_use]
    pub const fn with_reduced_motion(mut self, reduced: bool) -> Self {
        self.reduced_motion = reduced;
        self
    }

    /// Returns the raw scroll offset in pixels.
    #[must_use]
    pub const fn offset(&self) -> f32 {
        self.offset
    }

    /// Returns the container's maximum scroll offset in pixels.
    #[must_use]
    pub const fn max_offset(&self) -> f32 {
        self.max_offset
    }

    /// Returns the normalized progress (`0.0..=1.0`) across `range`.
    #[inline]
    #[must_use]
    pub fn progress(&self, range: &ScrollRange) -> f32 {
        if self.reduced_motion {
            return 0.0;
        }
        match range {
            ScrollRange::Pixels(r) => normalize_range(self.offset, r.start, r.end),
            ScrollRange::Percent(r) => {
                let p = if self.max_offset > 0.0 {
                    (self.offset / self.max_offset).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                normalize_range(p, r.start, r.end)
            }
        }
    }

    /// Returns eased progress (`0.0..=1.0`) across `range`.
    #[inline]
    #[must_use]
    pub fn eased(&self, range: &ScrollRange, easing: Easing) -> f32 {
        easing.apply(self.progress(range))
    }

    /// Maps `range` into `output.start..=output.end` with the given `easing`.
    #[inline]
    #[must_use]
    pub fn map(&self, range: &ScrollRange, output: Range<f32>, easing: Easing) -> f32 {
        lerp(output.start, output.end, self.eased(range, easing))
    }
}

/// Visibility phase of an element crossing the scrollport (`view()` ranges in CSS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewRange {
    /// `0.0` when the item's leading edge enters the viewport bottom; `1.0` when fully entered.
    Entry,
    /// `0.0` when fully entered; `1.0` just before the leading edge begins to exit the top.
    Contain,
    /// `0.0` when the item's leading edge starts exiting the viewport top; `1.0` when fully gone.
    Exit,
    /// `0.0` when first entering the bottom; `1.0` when completely exited past the top (parallax).
    Cover,
}

/// Drives animations from a single item's visibility inside a scrollport (`view()` in CSS).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewTimeline {
    item_top: f32,
    item_height: f32,
    scroll_offset: f32,
    viewport_height: f32,
    reduced_motion: bool,
}

impl ViewTimeline {
    /// Creates a `ViewTimeline` for an item at `item_top` with `item_height` inside a
    /// scrollport currently scrolled to `scroll_offset` with height `viewport_height`.
    #[must_use]
    pub fn new(item_top: f32, item_height: f32, scroll_offset: f32, viewport_height: f32) -> Self {
        Self {
            item_top: if item_top.is_finite() { item_top } else { 0.0 },
            item_height: if item_height.is_finite() {
                item_height.max(0.0)
            } else {
                0.0
            },
            scroll_offset: if scroll_offset.is_finite() {
                scroll_offset
            } else {
                0.0
            },
            viewport_height: if viewport_height.is_finite() {
                viewport_height.max(0.0)
            } else {
                0.0
            },
            reduced_motion: false,
        }
    }

    /// Enables or disables `prefers-reduced-motion` mode.
    ///
    /// When `true`, `progress()` returns neutral resting values (`Entry => 1.0`,
    /// `Exit => 0.0`, `Contain => 0.5`, `Cover => 0.5`) so content remains visible
    /// without reveal or exit motion.
    #[must_use]
    pub const fn with_reduced_motion(mut self, reduced: bool) -> Self {
        self.reduced_motion = reduced;
        self
    }

    /// Computes normalized progress (`0.0..=1.0`) for the requested [`ViewRange`].
    #[inline]
    #[must_use]
    pub fn progress(&self, range: ViewRange) -> f32 {
        if self.reduced_motion {
            return match range {
                ViewRange::Entry => 1.0,
                ViewRange::Exit => 0.0,
                ViewRange::Contain | ViewRange::Cover => 0.5,
            };
        }

        if self.viewport_height <= 0.0 || self.item_height <= 0.0 {
            return 0.0;
        }

        // Scroll offsets where the item crosses each boundary:
        let enter_start = self.item_top - self.viewport_height;
        let enter_end = self.item_top + self.item_height - self.viewport_height;
        let exit_start = self.item_top;
        let exit_end = self.item_top + self.item_height;

        match range {
            ViewRange::Entry => normalize_range(self.scroll_offset, enter_start, enter_end),
            ViewRange::Exit => normalize_range(self.scroll_offset, exit_start, exit_end),
            ViewRange::Contain => {
                if enter_end >= exit_start {
                    // Item is taller than the viewport: normalize across full overlap.
                    normalize_range(self.scroll_offset, exit_start, enter_end)
                } else {
                    normalize_range(self.scroll_offset, enter_end, exit_start)
                }
            }
            ViewRange::Cover => normalize_range(self.scroll_offset, enter_start, exit_end),
        }
    }

    /// Computes eased progress (`0.0..=1.0`) for `range`.
    #[inline]
    #[must_use]
    pub fn eased(&self, range: ViewRange, easing: Easing) -> f32 {
        easing.apply(self.progress(range))
    }

    /// Maps `range` into `output.start..=output.end` using `easing`.
    #[inline]
    #[must_use]
    pub fn map(&self, range: ViewRange, output: Range<f32>, easing: Easing) -> f32 {
        lerp(output.start, output.end, self.eased(range, easing))
    }

    /// Convenience helper for symmetric entry/exit opacity: fades in during `Entry`,
    /// holds `1.0` across the `Contain` resting phase, and fades out during `Exit`.
    #[inline]
    #[must_use]
    pub fn entry_exit_opacity(&self, easing: Easing) -> f32 {
        if self.reduced_motion {
            return 1.0;
        }
        if self.viewport_height <= 0.0 || self.item_height <= 0.0 {
            return 0.0;
        }
        let inv_h = 1.0 / self.item_height;
        let enter_start = self.item_top - self.viewport_height;
        let entry_raw = ((self.scroll_offset - enter_start) * inv_h).clamp(0.0, 1.0);
        let exit_raw = ((self.scroll_offset - self.item_top) * inv_h).clamp(0.0, 1.0);
        let entry = easing.apply(entry_raw);
        let exit = easing.apply(exit_raw);
        (entry * (1.0 - exit)).clamp(0.0, 1.0)
    }
}

#[inline]
fn normalize_range(value: f32, start: f32, end: f32) -> f32 {
    if !value.is_finite() || !start.is_finite() || !end.is_finite() {
        return 0.0;
    }
    let span = end - start;
    if span.abs() <= f32::EPSILON {
        return if value >= end { 1.0 } else { 0.0 };
    }
    ((value - start) / span).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_timeline_maps_pixel_and_percent_ranges() {
        let tl = ScrollTimeline::new(75.0, 1000.0);
        assert!((tl.progress(&ScrollRange::Pixels(0.0..150.0)) - 0.5).abs() < 1e-5);
        assert!(
            (tl.map(
                &ScrollRange::Pixels(0.0..150.0),
                200.0..50.0,
                Easing::Linear
            ) - 125.0)
                .abs()
                < 1e-3
        );
        assert!((tl.progress(&ScrollRange::Percent(0.0..1.0)) - 0.075).abs() < 1e-5);

        // Reduced motion returns resting 0.0 progress
        let reduced = tl.with_reduced_motion(true);
        assert!(reduced.progress(&ScrollRange::Pixels(0.0..150.0)).abs() < f32::EPSILON);
    }

    #[test]
    fn view_timeline_tracks_entry_contain_exit_and_cover() {
        // Item at y=1000..1100 inside a 500px viewport:
        // enter_start=500, enter_end=600, exit_start=1000, exit_end=1100
        let entering = ViewTimeline::new(1000.0, 100.0, 550.0, 500.0);
        assert!((entering.progress(ViewRange::Entry) - 0.5).abs() < 1e-5);
        assert!(entering.progress(ViewRange::Exit).abs() < 1e-5);

        // Fully inside viewport (resting Contain phase)
        let contained = ViewTimeline::new(1000.0, 100.0, 800.0, 500.0);
        assert!((contained.progress(ViewRange::Entry) - 1.0).abs() < 1e-5);
        assert!((contained.progress(ViewRange::Contain) - 0.5).abs() < 1e-5);
        assert!(contained.progress(ViewRange::Exit).abs() < 1e-5);
        assert!((contained.entry_exit_opacity(Easing::Linear) - 1.0).abs() < 1e-5);

        // Halfway exiting top
        let exiting = ViewTimeline::new(1000.0, 100.0, 1050.0, 500.0);
        assert!((exiting.progress(ViewRange::Exit) - 0.5).abs() < 1e-5);
        assert!((exiting.entry_exit_opacity(Easing::Linear) - 0.5).abs() < 1e-5);

        // Reduced motion keeps opacity at 1.0 even while entering
        let reduced = entering.with_reduced_motion(true);
        assert!((reduced.entry_exit_opacity(Easing::EaseOutCubic) - 1.0).abs() < 1e-5);
    }
}
