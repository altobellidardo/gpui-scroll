//! Overlay scrollbar geometry, clamping, and auto-hide state machine.
//!
//! # Example
//! ```rust
//! use gpui_scroll::{ScrollbarGeometry, ScrollbarStyle};
//!
//! let style = ScrollbarStyle::default();
//! let geom = ScrollbarGeometry::compute(500.0, 600.0, 5_000.0, &style);
//! assert!(geom.is_scrollable());
//! assert!(geom.thumb_length >= style.min_thumb_length);
//! ```

/// Visual and behavioral configuration for an overlay scrollbar.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollbarStyle {
    /// Cross-axis thickness of the thumb in pixels.
    pub thickness: f32,
    /// Minimum main-axis length of the thumb in pixels so it never disappears on huge lists.
    pub min_thumb_length: f32,
    /// Padding at both ends of the scrollbar track in pixels.
    pub track_padding: f32,
    /// Delay in milliseconds before an idle scrollbar begins fading out.
    pub auto_hide_delay_ms: f32,
    /// Duration in milliseconds of the fade-out transition.
    pub fade_duration_ms: f32,
}

impl ScrollbarStyle {
    /// Creates a `ScrollbarStyle` with the default values (usable in `const` and `static` contexts).
    #[must_use]
    pub const fn new() -> Self {
        Self {
            thickness: 6.0,
            min_thumb_length: 28.0,
            track_padding: 2.0,
            auto_hide_delay_ms: 800.0,
            fade_duration_ms: 200.0,
        }
    }

    /// Sets the cross-axis thickness of the thumb in pixels.
    #[must_use]
    pub const fn with_thickness(mut self, thickness: f32) -> Self {
        self.thickness = thickness;
        self
    }

    /// Sets the minimum main-axis length of the thumb in pixels.
    #[must_use]
    pub const fn with_min_thumb_length(mut self, min_thumb_length: f32) -> Self {
        self.min_thumb_length = min_thumb_length;
        self
    }

    /// Sets the padding at both ends of the scrollbar track in pixels.
    #[must_use]
    pub const fn with_track_padding(mut self, track_padding: f32) -> Self {
        self.track_padding = track_padding;
        self
    }

    /// Sets the delay in milliseconds before an idle scrollbar begins fading out.
    #[must_use]
    pub const fn with_auto_hide_delay_ms(mut self, delay_ms: f32) -> Self {
        self.auto_hide_delay_ms = delay_ms;
        self
    }

    /// Sets the duration in milliseconds of the fade-out transition.
    #[must_use]
    pub const fn with_fade_duration_ms(mut self, duration_ms: f32) -> Self {
        self.fade_duration_ms = duration_ms;
        self
    }
}

impl Default for ScrollbarStyle {
    fn default() -> Self {
        Self::new()
    }
}

/// Computed thumb geometry along the scroll axis.
///
/// Guarantees that the thumb stays strictly within the track bounds even when
/// `scroll_offset` momentarily overshoots `0..=max_offset` (e.g. during
/// bottom-aligned list updates or rapid content resizes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollbarGeometry {
    /// Start coordinate of the thumb relative to the track origin.
    pub thumb_start: f32,
    /// Length of the thumb along the scroll axis.
    pub thumb_length: f32,
    /// Usable track length after subtracting `2 * track_padding`.
    pub track_length: f32,
    /// Maximum scroll offset (`(content_size - viewport_size).max(0.0)`).
    pub max_offset: f32,
}

impl ScrollbarGeometry {
    /// Computes scrollbar thumb geometry for the given viewport and content dimensions.
    #[inline]
    #[must_use]
    pub fn compute(
        scroll_offset: f32,
        viewport_size: f32,
        content_size: f32,
        style: &ScrollbarStyle,
    ) -> Self {
        if !scroll_offset.is_finite() || !viewport_size.is_finite() || !content_size.is_finite() {
            return Self {
                thumb_start: style.track_padding,
                thumb_length: 0.0,
                track_length: 0.0,
                max_offset: 0.0,
            };
        }
        let track_length = (viewport_size - 2.0 * style.track_padding).max(0.0);
        let max_offset = (content_size - viewport_size).max(0.0);

        if max_offset <= 0.0 || track_length <= 0.0 || content_size <= 0.0 {
            return Self {
                thumb_start: style.track_padding,
                thumb_length: 0.0,
                track_length,
                max_offset,
            };
        }

        let proportional = (viewport_size / content_size) * track_length;
        let thumb_length = proportional.max(style.min_thumb_length).min(track_length);

        let travel = (track_length - thumb_length).max(0.0);
        let progress = (scroll_offset / max_offset).clamp(0.0, 1.0);
        let thumb_start = style.track_padding + progress * travel;

        Self {
            thumb_start,
            thumb_length,
            track_length,
            max_offset,
        }
    }

    /// Returns `true` when the content overflows the viewport and a scrollbar should be shown.
    #[must_use]
    pub fn is_scrollable(&self) -> bool {
        self.max_offset > 0.0 && self.thumb_length > 0.0
    }

    /// Converts a pointer drag delta along the scrollbar track into a content scroll offset delta.
    #[must_use]
    pub fn scroll_delta_for_drag(&self, drag_delta: f32) -> f32 {
        let travel = (self.track_length - self.thumb_length).max(0.0);
        if !drag_delta.is_finite() || travel <= 0.0 || self.max_offset <= 0.0 {
            return 0.0;
        }
        (drag_delta / travel) * self.max_offset
    }
}

/// Auto-hide opacity state machine for an overlay scrollbar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollbarVisibility {
    opacity: f32,
    idle_ms: f32,
    hovered: bool,
    dragging: bool,
}

impl Default for ScrollbarVisibility {
    fn default() -> Self {
        Self::new()
    }
}

impl ScrollbarVisibility {
    /// Creates a hidden overlay scrollbar visibility state.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            opacity: 0.0,
            idle_ms: 0.0,
            hovered: false,
            dragging: false,
        }
    }

    /// Returns the current opacity in `0.0..=1.0`.
    #[must_use]
    pub const fn opacity(&self) -> f32 {
        self.opacity
    }

    /// Marks scroll activity, immediately showing the scrollbar and resetting the idle timer.
    pub fn on_scroll_activity(&mut self) {
        self.opacity = 1.0;
        self.idle_ms = 0.0;
    }

    /// Updates pointer hover state over the scrollbar track.
    pub fn set_hovered(&mut self, hovered: bool) {
        self.hovered = hovered;
        if hovered {
            self.opacity = 1.0;
            self.idle_ms = 0.0;
        }
    }

    /// Returns `true` while the scrollbar thumb is actively being dragged.
    #[inline]
    #[must_use]
    pub const fn is_dragging(&self) -> bool {
        self.dragging
    }

    /// Updates thumb drag state.
    pub fn set_dragging(&mut self, dragging: bool) {
        self.dragging = dragging;
        if dragging {
            self.opacity = 1.0;
            self.idle_ms = 0.0;
        }
    }

    /// Returns the remaining idle delay in milliseconds before fade-out begins,
    /// or `None` if the scrollbar is hidden, hovered, dragged, or already fading out.
    ///
    /// Useful for scheduling a one-shot timer instead of spinning animation frames
    /// during `auto_hide_delay_ms`.
    #[inline]
    #[must_use]
    pub fn pending_fade_delay_ms(&self, style: &ScrollbarStyle) -> Option<f32> {
        if self.hovered || self.dragging || self.opacity <= 0.0 {
            return None;
        }
        let remaining = style.auto_hide_delay_ms - self.idle_ms;
        if remaining > 0.0 {
            Some(remaining)
        } else {
            None
        }
    }

    /// Advances the auto-hide timer by `dt_ms` milliseconds.
    ///
    /// Returns `true` while the opacity is actively changing and needs another frame.
    #[inline]
    pub fn tick(&mut self, dt_ms: f32, style: &ScrollbarStyle) -> bool {
        if self.hovered || self.dragging {
            self.opacity = 1.0;
            self.idle_ms = 0.0;
            return false;
        }

        if self.opacity <= 0.0 {
            return false;
        }

        self.idle_ms += dt_ms.max(0.0);
        if self.idle_ms < style.auto_hide_delay_ms {
            return true;
        }

        let fade_elapsed = self.idle_ms - style.auto_hide_delay_ms;
        if style.fade_duration_ms <= 0.0 || fade_elapsed >= style.fade_duration_ms {
            self.opacity = 0.0;
            return false;
        }

        self.opacity = (1.0 - fade_elapsed / style.fade_duration_ms).clamp(0.0, 1.0);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumb_never_disappears_on_huge_content_or_overshoot() {
        let style = ScrollbarStyle::default();
        let geom = ScrollbarGeometry::compute(9_999_999.0, 600.0, 1_000_000.0, &style);
        assert!(geom.is_scrollable());
        assert!((geom.thumb_length - style.min_thumb_length).abs() < f32::EPSILON);
        assert!(
            geom.thumb_start + geom.thumb_length <= 600.0 - style.track_padding + 1e-4,
            "thumb exceeded track bounds"
        );
    }

    #[test]
    fn drag_delta_maps_full_travel_to_max_offset() {
        let style = ScrollbarStyle::default();
        let geom = ScrollbarGeometry::compute(0.0, 500.0, 2500.0, &style);
        let travel = geom.track_length - geom.thumb_length;
        let scroll_delta = geom.scroll_delta_for_drag(travel);
        assert!((scroll_delta - geom.max_offset).abs() < 1e-3);
    }

    #[test]
    fn visibility_fades_out_after_idle_delay() {
        let style = ScrollbarStyle::default();
        let mut vis = ScrollbarVisibility::new();
        vis.on_scroll_activity();
        assert!((vis.opacity() - 1.0).abs() < f32::EPSILON);

        assert!(vis.tick(style.auto_hide_delay_ms, &style));
        assert!(vis.tick(style.fade_duration_ms / 2.0, &style));
        assert!(vis.opacity() > 0.0 && vis.opacity() < 1.0);

        assert!(!vis.tick(style.fade_duration_ms, &style));
        assert!((vis.opacity()).abs() < f32::EPSILON);
    }

    #[test]
    fn pending_fade_delay_tracks_idle_wait_and_clears_during_fade() {
        let style = ScrollbarStyle::default();
        let mut vis = ScrollbarVisibility::new();
        assert_eq!(vis.pending_fade_delay_ms(&style), None);

        vis.on_scroll_activity();
        assert_eq!(
            vis.pending_fade_delay_ms(&style),
            Some(style.auto_hide_delay_ms)
        );

        vis.set_hovered(true);
        assert_eq!(vis.pending_fade_delay_ms(&style), None);

        vis.set_hovered(false);
        assert_eq!(
            vis.pending_fade_delay_ms(&style),
            Some(style.auto_hide_delay_ms)
        );

        assert!(vis.tick(style.auto_hide_delay_ms, &style));
        assert_eq!(vis.pending_fade_delay_ms(&style), None);
    }

    #[test]
    fn corner_gap_geometry_stays_within_effective_track() {
        let style = ScrollbarStyle::default();
        let corner_gap = 16.0_f32;
        let viewport = 600.0_f32;
        let max_offset = 4_000.0_f32;
        let effective_vp = viewport - corner_gap;

        let geom =
            ScrollbarGeometry::compute(max_offset, effective_vp, effective_vp + max_offset, &style);
        assert!(geom.is_scrollable());
        assert!(
            geom.thumb_start + geom.thumb_length <= effective_vp - style.track_padding + 1e-4,
            "thumb exceeded corner-gap-adjusted track"
        );
        let travel = geom.track_length - geom.thumb_length;
        assert!((geom.scroll_delta_for_drag(travel) - max_offset).abs() < 1e-2);
    }
}
