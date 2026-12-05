//! Unified scroll state with `StickToBottom`, nested `ScrollChaining`,
//! infinite-scroll `EdgeThresholdTracker`, and `ScrollLatching`.
//!
//! # Example
//! ```rust
//! use gpui_scroll::{ScrollChaining, ScrollState, StickToBottom, WheelDelta};
//!
//! let mut state = ScrollState::new()
//!     .with_chaining(ScrollChaining::Contain)
//!     .with_stick_to_bottom(StickToBottom::enabled(24.0));
//! state.update_bounds(500.0, 2_000.0);
//! assert!(state.stick_to_bottom().is_pinned());
//!
//! // Overflow deltas are swallowed when `ScrollChaining::Contain` is active:
//! let leftover = state.on_wheel(WheelDelta::Pixels(500.0));
//! assert!(leftover.abs() < f32::EPSILON);
//! ```

use crate::physics::{ScrollPhysics, SmoothScrollConfig, WheelDelta};
use crate::scrollbar::{ScrollbarGeometry, ScrollbarStyle, ScrollbarVisibility};

/// Controls how unconsumed wheel deltas propagate to parent scroll containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollChaining {
    /// Pass unconsumed overflow deltas to parent scroll containers.
    #[default]
    Always,
    /// Consume overflow deltas at the boundary without propagating to parents.
    Contain,
}

/// Optional gesture scroll-latching controller.
///
/// Keeps continuous wheel bursts locked to the starting scroll container until
/// either `timeout_ms` elapses without wheel input or the pointer moves intentionally
/// to another container (macOS/Safari-style nested scroll ergonomics).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollLatching {
    active_container: Option<u64>,
    last_event_ms: f64,
    timeout_ms: f64,
}

impl Default for ScrollLatching {
    fn default() -> Self {
        Self::new(200.0)
    }
}

impl ScrollLatching {
    /// Creates a new scroll-latching tracker with the given idle timeout in milliseconds.
    #[must_use]
    pub const fn new(timeout_ms: f64) -> Self {
        Self {
            active_container: None,
            last_event_ms: 0.0,
            timeout_ms,
        }
    }

    /// Returns `true` if `container_id` is allowed to claim the wheel event at `now_ms`.
    ///
    /// If another container is currently latched within `timeout_ms`, returns `false`
    /// so the gesture continues scrolling the latched container instead of getting trapped.
    pub fn should_handle(&mut self, container_id: u64, now_ms: f64) -> bool {
        if !now_ms.is_finite() {
            return true;
        }
        let expired = (now_ms - self.last_event_ms) > self.timeout_ms.max(0.0);
        if expired || self.active_container.is_none() || self.active_container == Some(container_id)
        {
            self.active_container = Some(container_id);
            self.last_event_ms = now_ms;
            true
        } else {
            false
        }
    }

    /// Updates the idle timeout in milliseconds.
    pub fn set_timeout_ms(&mut self, timeout_ms: f64) {
        if timeout_ms.is_finite() {
            self.timeout_ms = timeout_ms.max(0.0);
        }
    }

    /// Releases the latch immediately (call on intentional pointer movement).
    pub fn release(&mut self) {
        self.active_container = None;
    }
}

/// Tracks whether a feed/chat/log view should stay pinned to the bottom as new items arrive.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StickToBottom {
    enabled: bool,
    pinned: bool,
    threshold_px: f32,
}

impl Default for StickToBottom {
    fn default() -> Self {
        Self::disabled()
    }
}

impl StickToBottom {
    /// Creates a disabled `StickToBottom` tracker.
    #[must_use]
    pub const fn disabled() -> Self {
        Self {
            enabled: false,
            pinned: false,
            threshold_px: 24.0,
        }
    }

    /// Creates an enabled `StickToBottom` tracker starting pinned at the bottom.
    #[must_use]
    pub const fn enabled(threshold_px: f32) -> Self {
        Self {
            enabled: true,
            pinned: true,
            threshold_px,
        }
    }

    /// Returns `true` if the container is currently pinned to the bottom.
    #[must_use]
    pub const fn is_pinned(&self) -> bool {
        self.enabled && self.pinned
    }

    /// Updates pinned state based on the user's current scroll position.
    pub fn update_from_scroll(&mut self, offset: f32, max_offset: f32) {
        self.update_from_scroll_f64(f64::from(offset), f64::from(max_offset));
    }

    /// Updates pinned state in `f64` precision based on the user's current scroll position.
    pub fn update_from_scroll_f64(&mut self, offset: f64, max_offset: f64) {
        if !self.enabled {
            return;
        }
        self.pinned = (max_offset - offset) <= f64::from(self.threshold_px);
    }
}

/// Edge-triggered threshold detector for infinite scroll (`on_reach_start` / `on_reach_end`).
///
/// Fires once when the scroll offset enters the threshold zone and automatically
/// re-arms once the offset leaves the zone (for example, after new items are appended
/// or the user scrolls away).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EdgeThresholdTracker {
    start_fired: bool,
    end_fired: bool,
}

impl EdgeThresholdTracker {
    /// Creates a new tracker with neither edge triggered.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            start_fired: false,
            end_fired: false,
        }
    }

    /// Checks whether the scroll offset just entered the start threshold zone (`offset <= threshold_px`).
    pub fn check_start(&mut self, offset: f32, max_offset: f32, threshold_px: f32) -> bool {
        if !offset.is_finite()
            || !max_offset.is_finite()
            || !threshold_px.is_finite()
            || max_offset <= 0.0
        {
            return false;
        }
        let threshold = threshold_px.max(0.0);
        if offset <= threshold {
            if !self.start_fired {
                self.start_fired = true;
                return true;
            }
        } else {
            self.start_fired = false;
        }
        false
    }

    /// Checks whether the scroll offset just entered the end threshold zone
    /// (`distance_from_bottom <= threshold_px`).
    pub fn check_end(
        &mut self,
        distance_from_bottom: f32,
        max_offset: f32,
        threshold_px: f32,
    ) -> bool {
        if !distance_from_bottom.is_finite()
            || !max_offset.is_finite()
            || !threshold_px.is_finite()
            || max_offset <= 0.0
        {
            return false;
        }
        let threshold = threshold_px.max(0.0);
        if distance_from_bottom <= threshold {
            if !self.end_fired {
                self.end_fired = true;
                return true;
            }
        } else {
            self.end_fired = false;
        }
        false
    }
}

/// High-level scroll container state combining physics, overlay scrollbar,
/// nested scroll chaining, and optional `StickToBottom`.
#[derive(Debug, Clone)]
pub struct ScrollState {
    physics: ScrollPhysics,
    scrollbar_style: ScrollbarStyle,
    visibility: ScrollbarVisibility,
    chaining: ScrollChaining,
    stick_to_bottom: StickToBottom,
    reduced_motion: bool,
    viewport_size: f64,
    content_size: f64,
}

impl Default for ScrollState {
    fn default() -> Self {
        Self::new()
    }
}

impl ScrollState {
    /// Creates a new `ScrollState` with default physics and overlay scrollbar style.
    #[must_use]
    pub fn new() -> Self {
        Self {
            physics: ScrollPhysics::new(SmoothScrollConfig::default()),
            scrollbar_style: ScrollbarStyle::default(),
            visibility: ScrollbarVisibility::new(),
            chaining: ScrollChaining::default(),
            stick_to_bottom: StickToBottom::disabled(),
            reduced_motion: false,
            viewport_size: 0.0,
            content_size: 0.0,
        }
    }

    /// Configures smooth scroll physics.
    #[must_use]
    pub fn with_physics(mut self, config: SmoothScrollConfig) -> Self {
        self.physics.set_config(config);
        self
    }

    /// Updates smooth scroll physics in place without cloning or resetting offset.
    pub fn set_physics(&mut self, config: SmoothScrollConfig) {
        self.physics.set_config(config);
    }

    /// Enables or disables immediate `1:1` response for [`WheelDelta::Pixels`] gestures
    /// while keeping smooth interpolation for [`WheelDelta::Lines`] and programmatic `scroll_to`.
    #[must_use]
    pub fn with_direct_pixel_scroll(mut self, direct: bool) -> Self {
        self.physics.set_direct_pixel_scroll(direct);
        self
    }

    /// Updates direct pixel scrolling mode in place.
    pub fn set_direct_pixel_scroll(&mut self, direct: bool) {
        self.physics.set_direct_pixel_scroll(direct);
    }

    /// Returns `true` when [`WheelDelta::Pixels`] bypasses exponential smoothing.
    #[must_use]
    pub const fn direct_pixel_scroll(&self) -> bool {
        self.physics.direct_pixel_scroll()
    }

    /// Configures overlay scrollbar style.
    #[must_use]
    pub fn with_scrollbar_style(mut self, style: ScrollbarStyle) -> Self {
        self.scrollbar_style = style;
        self
    }

    /// Updates overlay scrollbar style in place without cloning.
    pub fn set_scrollbar_style(&mut self, style: ScrollbarStyle) {
        self.scrollbar_style = style;
    }

    /// Configures nested scroll chaining behavior.
    #[must_use]
    pub fn with_chaining(mut self, chaining: ScrollChaining) -> Self {
        self.chaining = chaining;
        self
    }

    /// Updates nested scroll chaining behavior in place without cloning.
    pub fn set_chaining(&mut self, chaining: ScrollChaining) {
        self.chaining = chaining;
    }

    /// Returns the active [`ScrollChaining`] mode.
    #[must_use]
    pub const fn chaining(&self) -> ScrollChaining {
        self.chaining
    }

    /// Enables or disables `StickToBottom` behavior.
    #[must_use]
    pub fn with_stick_to_bottom(mut self, stick: StickToBottom) -> Self {
        self.stick_to_bottom = stick;
        self
    }

    /// Updates `StickToBottom` behavior in place without cloning.
    pub fn set_stick_to_bottom(&mut self, stick: StickToBottom) {
        self.stick_to_bottom = stick;
    }

    /// Enables or disables `prefers-reduced-motion` mode (instant scroll jumps).
    #[must_use]
    pub fn with_reduced_motion(mut self, reduced: bool) -> Self {
        self.set_reduced_motion(reduced);
        self
    }

    /// Updates `prefers-reduced-motion` mode in place.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
        if reduced {
            let target = self.physics.target_f64();
            self.physics.jump_to_f64(target);
        }
    }

    /// Returns `true` when `prefers-reduced-motion` mode is active.
    #[must_use]
    pub const fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    /// Updates viewport and content dimensions, preserving `StickToBottom` if pinned
    /// and bounds actually changed. Non-finite inputs (`NaN`, `±Infinity`) are ignored.
    pub fn update_bounds(&mut self, viewport_size: f32, content_size: f32) {
        self.update_bounds_f64(f64::from(viewport_size), f64::from(content_size));
    }

    /// Updates viewport and content dimensions in `f64` precision (supports >16.7M px lists).
    pub fn update_bounds_f64(&mut self, viewport_size: f64, content_size: f64) {
        if !viewport_size.is_finite() || !content_size.is_finite() {
            return;
        }
        let prev_max = (self.content_size - self.viewport_size).max(0.0);
        self.viewport_size = viewport_size.max(0.0);
        self.content_size = content_size.max(0.0);
        let max_offset = (self.content_size - self.viewport_size).max(0.0);
        self.physics.set_max_offset_f64(max_offset);

        if self.stick_to_bottom.is_pinned()
            && !self.visibility.is_dragging()
            && (max_offset - prev_max).abs() > 0.5
        {
            if self.physics.is_animating() && !self.reduced_motion {
                self.physics.retarget_f64(max_offset);
            } else {
                self.physics.jump_to_f64(max_offset);
            }
        }
    }

    /// Handles a wheel delta and returns any unconsumed pixel delta for parent containers
    /// according to [`ScrollChaining`].
    #[inline]
    pub fn on_wheel(&mut self, delta: WheelDelta) -> f32 {
        let overflow = self.physics.apply_wheel(delta);
        if self.reduced_motion {
            let target = self.physics.target_f64();
            self.physics.jump_to_f64(target);
        }
        self.visibility.on_scroll_activity();
        self.stick_to_bottom
            .update_from_scroll_f64(self.physics.target_f64(), self.physics.max_offset_f64());

        match self.chaining {
            ScrollChaining::Always => overflow,
            ScrollChaining::Contain => 0.0,
        }
    }

    /// Smoothly animates directly to `offset` pixels without applying wheel multipliers.
    pub fn scroll_to(&mut self, offset: f32) {
        self.scroll_to_f64(f64::from(offset));
    }

    /// Smoothly animates directly to `offset` (`f64`) pixels (or jumps immediately in reduced-motion mode).
    pub fn scroll_to_f64(&mut self, offset: f64) {
        if self.reduced_motion {
            self.physics.jump_to_f64(offset);
        } else {
            self.physics.scroll_to_f64(offset);
        }
        self.visibility.on_scroll_activity();
        self.stick_to_bottom
            .update_from_scroll_f64(self.physics.target_f64(), self.physics.max_offset_f64());
    }

    /// Immediately jumps to `offset` pixels without animation or wheel multipliers.
    ///
    /// Ideal for 1:1 pointer dragging on a scrollbar thumb.
    pub fn jump_to(&mut self, offset: f32) {
        self.jump_to_f64(f64::from(offset));
    }

    /// Immediately jumps to `offset` (`f64`) pixels without animation.
    pub fn jump_to_f64(&mut self, offset: f64) {
        self.physics.jump_to_f64(offset);
        self.visibility.on_scroll_activity();
        self.stick_to_bottom
            .update_from_scroll_f64(self.physics.current_f64(), self.physics.max_offset_f64());
    }

    /// Updates the target of an active scroll animation without restarting its timer.
    #[inline]
    pub fn retarget(&mut self, offset: f32) {
        self.physics.retarget(offset);
    }

    /// Updates the target (`f64`) of an active scroll animation without restarting its timer.
    #[inline]
    pub fn retarget_f64(&mut self, offset: f64) {
        self.physics.retarget_f64(offset);
    }

    /// Applies a scroll-anchoring adjustment when an item at `item_top` changes
    /// height by `delta`, preserving any in-flight smooth scroll target.
    #[inline]
    pub fn apply_anchor(&mut self, item_top: f32, delta: f32) {
        self.physics.apply_anchor(item_top, delta);
    }

    /// Applies a scroll-anchoring adjustment in `f64` precision.
    #[inline]
    pub fn apply_anchor_f64(&mut self, item_top: f64, delta: f64) {
        self.physics.apply_anchor_f64(item_top, delta);
    }

    /// Snaps any in-flight scroll animation directly to its target without advancing
    /// the scrollbar auto-hide fade timer.
    pub fn settle_scroll(&mut self) {
        self.physics.settle_position();
    }

    /// Advances only the scrollbar auto-hide fade timer by `dt_secs`.
    ///
    /// Returns `true` if another animation frame is required.
    #[inline]
    pub fn tick_visibility(&mut self, dt_secs: f32) -> bool {
        self.visibility
            .tick(dt_secs * 1000.0, &self.scrollbar_style)
    }

    /// Advances scroll physics and scrollbar auto-hide fade.
    ///
    /// Returns `true` if another animation frame is required.
    #[inline]
    pub fn tick(&mut self, dt_secs: f32) -> bool {
        self.tick_with_visibility_dt(dt_secs, dt_secs)
    }

    /// Advances scroll physics by `physics_dt_secs` and scrollbar auto-hide by `visibility_dt_secs`.
    ///
    /// Useful when waking from a timer after `auto_hide_delay_ms`, where visibility should
    /// advance by the full elapsed duration while scroll physics stays clamped.
    #[inline]
    pub fn tick_with_visibility_dt(
        &mut self,
        physics_dt_secs: f32,
        visibility_dt_secs: f32,
    ) -> bool {
        let animating_scroll = self.physics.step(physics_dt_secs);
        let animating_fade = self.tick_visibility(visibility_dt_secs);
        animating_scroll || animating_fade
    }

    /// Returns the remaining idle delay in milliseconds before scrollbar fade-out begins,
    /// or `None` if hidden, hovered/dragged, or already fading.
    #[inline]
    #[must_use]
    pub fn pending_fade_delay_ms(&self) -> Option<f32> {
        self.visibility.pending_fade_delay_ms(&self.scrollbar_style)
    }

    /// Returns the current interpolated scroll offset.
    #[must_use]
    pub const fn offset(&self) -> f32 {
        self.physics.current()
    }

    /// Returns the current target scroll offset.
    #[must_use]
    pub const fn target(&self) -> f32 {
        self.physics.target()
    }

    /// Returns the current interpolated scroll offset in `f64` precision.
    #[must_use]
    pub const fn offset_f64(&self) -> f64 {
        self.physics.current_f64()
    }

    /// Returns the maximum valid scroll offset in `f64` precision.
    #[must_use]
    pub const fn max_offset_f64(&self) -> f64 {
        self.physics.max_offset_f64()
    }

    /// Returns `true` if scroll physics (wheel decay or programmatic tween) is currently active.
    ///
    /// Unlike [`ScrollState::tick`], this excludes scrollbar auto-hide fade timers.
    #[inline]
    #[must_use]
    pub fn is_scroll_animating(&self) -> bool {
        self.physics.is_animating()
    }

    /// Returns the configured [`ScrollbarStyle`].
    #[inline]
    #[must_use]
    pub const fn scrollbar_style(&self) -> ScrollbarStyle {
        self.scrollbar_style
    }

    /// Returns the current overlay scrollbar opacity (`0.0..=1.0`).
    #[must_use]
    pub const fn scrollbar_opacity(&self) -> f32 {
        self.visibility.opacity()
    }

    /// Computes the current overlay scrollbar geometry.
    #[inline]
    #[must_use]
    pub fn scrollbar_geometry(&self) -> ScrollbarGeometry {
        ScrollbarGeometry::compute(
            self.physics.current(),
            self.viewport_size as f32,
            self.content_size as f32,
            &self.scrollbar_style,
        )
    }

    /// Returns a mutable reference to the scrollbar visibility state machine.
    pub fn visibility_mut(&mut self) -> &mut ScrollbarVisibility {
        &mut self.visibility
    }

    /// Returns a reference to the `StickToBottom` tracker.
    #[must_use]
    pub const fn stick_to_bottom(&self) -> &StickToBottom {
        &self.stick_to_bottom
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stick_to_bottom_tracks_new_content_and_releases_on_scroll_up() {
        let mut state = ScrollState::new().with_stick_to_bottom(StickToBottom::enabled(24.0));
        state.update_bounds(400.0, 1000.0);
        assert!((state.offset() - 600.0).abs() < f32::EPSILON);

        // New messages arrive -> stays pinned at bottom
        state.update_bounds(400.0, 1400.0);
        assert!((state.offset() - 1000.0).abs() < f32::EPSILON);

        // User scrolls up past threshold -> unpins
        state.on_wheel(WheelDelta::Pixels(-120.0));
        assert!(!state.stick_to_bottom().is_pinned());
    }

    #[test]
    fn contain_chaining_swallows_overflow() {
        let mut state = ScrollState::new().with_chaining(ScrollChaining::Contain);
        state.update_bounds(400.0, 500.0);
        let leftover = state.on_wheel(WheelDelta::Pixels(500.0));
        assert!((leftover).abs() < f32::EPSILON);
    }

    #[test]
    fn jump_to_ignores_wheel_multiplier_and_settle_preserves_visibility() {
        let cfg = SmoothScrollConfig {
            pixel_multiplier: 2.5,
            ..SmoothScrollConfig::default()
        };
        let mut state = ScrollState::new().with_physics(cfg);
        state.update_bounds(400.0, 2000.0);

        state.jump_to(500.0);
        assert!((state.offset() - 500.0).abs() < f32::EPSILON);
        assert!((state.scrollbar_opacity() - 1.0).abs() < f32::EPSILON);

        state.scroll_to(800.0);
        state.settle_scroll();
        assert!((state.offset() - 800.0).abs() < f32::EPSILON);
        assert!((state.scrollbar_opacity() - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn edge_tracker_fires_once_and_rearms_when_leaving_threshold() {
        let mut tracker = EdgeThresholdTracker::new();
        // Empty / non-scrollable content never triggers
        assert!(!tracker.check_end(0.0, 0.0, 200.0));

        // Enters end zone -> fires once
        assert!(tracker.check_end(150.0, 2000.0, 200.0));
        // Still inside end zone -> deduplicated
        assert!(!tracker.check_end(50.0, 2000.0, 200.0));
        // Content grows (distance_from_bottom > 200) -> re-arms
        assert!(!tracker.check_end(600.0, 2600.0, 200.0));
        // Enters end zone again -> fires again
        assert!(tracker.check_end(180.0, 2600.0, 200.0));

        // Same behavior for start edge
        assert!(tracker.check_start(10.0, 2600.0, 100.0));
        assert!(!tracker.check_start(0.0, 2600.0, 100.0));
        assert!(!tracker.check_start(300.0, 2600.0, 100.0));
        assert!(tracker.check_start(50.0, 2600.0, 100.0));
    }

    #[test]
    fn scroll_latching_locks_during_burst_and_releases_on_timeout_or_move() {
        let mut latch = ScrollLatching::new(200.0);
        // Outer container (1) starts scrolling at t=1000ms
        assert!(latch.should_handle(1, 1000.0));
        // Nested container (2) passes under cursor 50ms later -> blocked!
        assert!(!latch.should_handle(2, 1050.0));
        // Outer container (1) continues smoothly
        assert!(latch.should_handle(1, 1080.0));
        // After 250ms pause -> nested container (2) can claim
        assert!(latch.should_handle(2, 1350.0));
        // Intentional pointer move releases immediately
        latch.release();
        assert!(latch.should_handle(1, 1360.0));
    }

    #[test]
    fn zero_and_nan_wheel_deltas_do_not_produce_overflow() {
        let mut state = ScrollState::new();
        state.update_bounds(500.0, 2_000.0);
        assert!(state.on_wheel(WheelDelta::Pixels(0.0)).abs() < f32::EPSILON);
        assert!(state.on_wheel(WheelDelta::Lines(0.0)).abs() < f32::EPSILON);
        assert!(state.on_wheel(WheelDelta::Pixels(f32::NAN)).abs() < f32::EPSILON);
        assert!(state.offset().abs() < f32::EPSILON);
    }

    #[test]
    fn edge_tracker_hysteresis_does_not_spam_when_parked_at_bottom() {
        let mut tracker = EdgeThresholdTracker::new();
        // Enter end threshold once -> fires once
        assert!(tracker.check_end(10.0, 5_000.0, 200.0));
        // Parked at bottom for 240 consecutive frames while waiting for network -> never re-fires
        for _ in 0..240 {
            assert!(!tracker.check_end(0.0, 5_000.0, 200.0));
        }
        // Still inside threshold even if distance jitters slightly (150px <= 200px) -> never re-fires
        assert!(!tracker.check_end(150.0, 5_000.0, 200.0));
        // Network appends items -> distance grows past 200px -> re-arms without firing
        assert!(!tracker.check_end(1_200.0, 6_200.0, 200.0));
        // User scrolls back into threshold -> fires cleanly once
        assert!(tracker.check_end(180.0, 6_200.0, 200.0));
        assert!(!tracker.check_end(100.0, 6_200.0, 200.0));
    }

    #[test]
    fn stick_to_bottom_does_not_fight_active_thumb_drag() {
        let mut state = ScrollState::new().with_stick_to_bottom(StickToBottom::enabled(24.0));
        state.update_bounds(500.0, 2_000.0);
        assert!((state.offset() - 1_500.0).abs() < 1e-3);

        // User starts dragging thumb while pinned near bottom; new content arrives mid-drag.
        state.visibility_mut().set_dragging(true);
        state.update_bounds(500.0, 2_500.0);
        assert!(
            (state.offset() - 1_500.0).abs() < 1e-3,
            "StickToBottom yanked offset during active thumb drag: {}",
            state.offset()
        );

        // After releasing drag, future updates resume pinning cleanly.
        state.visibility_mut().set_dragging(false);
        state.jump_to(2_000.0);
        state.update_bounds(500.0, 3_000.0);
        assert!((state.offset() - 2_500.0).abs() < 1e-3);
    }

    #[test]
    fn reduced_motion_jumps_instantly() {
        let mut state = ScrollState::new().with_reduced_motion(true);
        state.update_bounds(500.0, 2_000.0);

        state.scroll_to(800.0);
        assert!(!state.is_scroll_animating());
        assert!((state.offset() - 800.0).abs() < f32::EPSILON);
    }

    #[test]
    fn update_bounds_f64_preserves_subpixel_precision_past_50m_px() {
        let mut state = ScrollState::new();
        state.update_bounds_f64(600.0, 60_000_000.0);
        state.jump_to_f64(50_000_000.25);
        assert!((state.offset_f64() - 50_000_000.25).abs() < 1e-6);
        assert!((state.max_offset_f64() - 59_999_400.0).abs() < 1e-6);
    }
}
