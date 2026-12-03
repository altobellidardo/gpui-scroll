//! Frame-rate independent smooth scrolling and wheel normalization.
//!
//! # Example
//! ```rust
//! use gpui_scroll::{ScrollPhysics, SmoothScrollConfig, WheelDelta};
//!
//! let mut physics = ScrollPhysics::new(SmoothScrollConfig::default());
//! physics.set_max_offset(1_000.0);
//! physics.apply_wheel(WheelDelta::Lines(3.0));
//!
//! while physics.step(1.0 / 120.0) {}
//! assert!((physics.current() - 144.0).abs() < 1e-3);
//! ```

/// Incoming scroll delta from a mouse wheel or trackpad.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WheelDelta {
    /// Discrete scroll lines (typical notched mouse wheel).
    Lines(f32),
    /// Exact pixel delta (trackpad or high-resolution mouse wheel).
    Pixels(f32),
}

/// Configuration for [`ScrollPhysics`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SmoothScrollConfig {
    /// Pixel height of a single discrete scroll line.
    pub line_height: f32,
    /// Exponential smoothing half-life in seconds for wheel gestures. Smaller values feel snappier.
    pub smoothing_half_life_secs: f32,
    /// Duration in seconds for programmatic `scroll_to` animations (`ease_out_cubic`).
    pub programmatic_duration_secs: f32,
    /// Minimum remaining distance (in pixels) before snapping to target and stopping.
    pub stop_epsilon: f32,
    /// Multiplier applied to high-resolution pixel wheel events.
    pub pixel_multiplier: f32,
}

impl Default for SmoothScrollConfig {
    fn default() -> Self {
        Self {
            line_height: 48.0,
            smoothing_half_life_secs: 0.065,
            programmatic_duration_secs: 0.35,
            stop_epsilon: 0.2,
            pixel_multiplier: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ProgrammaticTween {
    start: f32,
    elapsed: f32,
    duration: f32,
}

/// 1D smooth-scroll integrator with clamping, frame-rate independent wheel decay,
/// and `ease_out_cubic` programmatic `scroll_to` tweening.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollPhysics {
    current: f32,
    target: f32,
    max_offset: f32,
    tween: Option<ProgrammaticTween>,
    config: SmoothScrollConfig,
}

impl ScrollPhysics {
    /// Creates a new scroll physics controller starting at offset `0.0`.
    #[must_use]
    pub fn new(config: SmoothScrollConfig) -> Self {
        Self {
            current: 0.0,
            target: 0.0,
            max_offset: 0.0,
            tween: None,
            config,
        }
    }

    /// Returns the active configuration.
    #[must_use]
    pub const fn config(&self) -> SmoothScrollConfig {
        self.config
    }

    /// Returns the current interpolated scroll offset.
    #[must_use]
    pub const fn current(&self) -> f32 {
        self.current
    }

    /// Returns the target scroll offset.
    #[must_use]
    pub const fn target(&self) -> f32 {
        self.target
    }

    /// Returns the maximum valid scroll offset (`>= 0.0`).
    #[must_use]
    pub const fn max_offset(&self) -> f32 {
        self.max_offset
    }

    /// Updates the maximum scroll offset and clamps both `current` and `target`.
    pub fn set_max_offset(&mut self, max_offset: f32) {
        if !max_offset.is_finite() {
            return;
        }
        self.max_offset = max_offset.max(0.0);
        self.current = self.current.clamp(0.0, self.max_offset);
        self.target = self.target.clamp(0.0, self.max_offset);
    }

    /// Jumps immediately to `offset` without animation.
    pub fn jump_to(&mut self, offset: f32) {
        if !offset.is_finite() {
            return;
        }
        let clamped = offset.clamp(0.0, self.max_offset);
        self.current = clamped;
        self.target = clamped;
        self.tween = None;
    }

    /// Smoothly animates toward `offset` using an `ease_out_cubic` tween.
    pub fn scroll_to(&mut self, offset: f32) {
        if !offset.is_finite() {
            return;
        }
        let clamped = offset.clamp(0.0, self.max_offset);
        self.target = clamped;
        if (clamped - self.current).abs() <= self.config.stop_epsilon
            || self.config.programmatic_duration_secs <= 0.0
        {
            self.current = clamped;
            self.tween = None;
        } else {
            self.tween = Some(ProgrammaticTween {
                start: self.current,
                elapsed: 0.0,
                duration: self.config.programmatic_duration_secs,
            });
        }
    }

    /// Updates `target` without restarting an active programmatic tween's timer.
    pub fn retarget(&mut self, offset: f32) {
        if !offset.is_finite() {
            return;
        }
        self.target = offset.clamp(0.0, self.max_offset);
    }

    /// Adjusts `current` and/or `target` for scroll anchoring when an item at
    /// `item_top` changes height by `delta` without cancelling an in-flight animation.
    pub fn apply_anchor(&mut self, item_top: f32, delta: f32) {
        if !item_top.is_finite() || !delta.is_finite() || delta == 0.0 {
            return;
        }
        if item_top < self.current {
            self.current = (self.current + delta).clamp(0.0, self.max_offset);
            if let Some(tween) = &mut self.tween {
                tween.start = (tween.start + delta).clamp(0.0, self.max_offset);
            }
        }
        if item_top < self.target {
            self.target = (self.target + delta).clamp(0.0, self.max_offset);
        }
    }

    /// Converts a [`WheelDelta`] into pixels using the current configuration.
    #[inline]
    #[must_use]
    pub fn delta_to_pixels(&self, delta: WheelDelta) -> f32 {
        let px = match delta {
            WheelDelta::Lines(lines) => lines * self.config.line_height,
            WheelDelta::Pixels(px) => px * self.config.pixel_multiplier,
        };
        if px.is_finite() { px } else { 0.0 }
    }

    /// Applies a wheel delta and returns any unconsumed overflow delta (useful for nested scroll chaining).
    ///
    /// Immediately interrupts any in-flight programmatic `scroll_to` tween so wheel input stays 100% responsive.
    #[inline]
    pub fn apply_wheel(&mut self, delta: WheelDelta) -> f32 {
        if self.tween.take().is_some() {
            self.target = self.current;
        }
        let px = self.delta_to_pixels(delta);
        let unclamped = self.target + px;
        let clamped = unclamped.clamp(0.0, self.max_offset);
        self.target = clamped;
        unclamped - clamped
    }

    /// Advances the smooth scroll animation by `dt_secs`.
    ///
    /// Returns `true` if the animation is still active and another frame should be requested.
    #[inline]
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if !dt_secs.is_finite() {
            return self.is_animating();
        }
        let dt = dt_secs.max(0.0);

        if let Some(mut tween) = self.tween {
            tween.elapsed += dt;
            let t = (tween.elapsed / tween.duration).clamp(0.0, 1.0);
            let inv = 1.0 - t;
            let eased = 1.0 - inv * inv * inv; // ease_out_cubic
            self.current = tween.start + (self.target - tween.start) * eased;
            if t >= 1.0 {
                self.current = self.target;
                self.tween = None;
                return false;
            }
            self.tween = Some(tween);
            return true;
        }

        let diff = self.target - self.current;
        if diff.abs() <= self.config.stop_epsilon {
            self.current = self.target;
            return false;
        }

        if self.config.smoothing_half_life_secs <= 0.0 {
            self.current = self.target;
            return false;
        }

        // `0.5^x == 2^(-x)`: `exp2` avoids general-base `powf` overhead while remaining exact.
        let factor = 1.0 - (-dt / self.config.smoothing_half_life_secs).exp2();
        self.current += diff * factor;

        if (self.target - self.current).abs() <= self.config.stop_epsilon {
            self.current = self.target;
            false
        } else {
            true
        }
    }

    /// Returns `true` if `current` has not yet settled on `target`.
    #[inline]
    #[must_use]
    pub fn is_animating(&self) -> bool {
        self.tween.is_some() || (self.target - self.current).abs() > self.config.stop_epsilon
    }
}

/// Applies iOS/macOS-style rubber-band resistance to an overscroll distance.
///
/// `overscroll` is the signed distance past the boundary, and `dimension` is the
/// viewport size along the scroll axis.
#[must_use]
pub fn rubber_band(overscroll: f32, dimension: f32) -> f32 {
    if !overscroll.is_finite() || !dimension.is_finite() || dimension <= 0.0 || overscroll == 0.0 {
        return 0.0;
    }
    let sign = overscroll.signum();
    let abs = overscroll.abs();
    let c = 0.55_f32;
    let resisted = (abs * dimension * c) / (dimension + c * abs);
    sign * resisted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smooth_scroll_converges_and_stops() {
        let mut physics = ScrollPhysics::new(SmoothScrollConfig::default());
        physics.set_max_offset(1000.0);
        let overflow = physics.apply_wheel(WheelDelta::Pixels(200.0));
        assert!((overflow).abs() < f32::EPSILON);
        assert!(physics.is_animating());

        let mut steps = 0;
        while physics.step(1.0 / 120.0) {
            steps += 1;
            assert!(steps < 500, "physics failed to converge");
        }
        assert!((physics.current() - 200.0).abs() <= f32::EPSILON);
    }

    #[test]
    fn wheel_returns_unconsumed_overflow() {
        let mut physics = ScrollPhysics::new(SmoothScrollConfig::default());
        physics.set_max_offset(100.0);
        let overflow = physics.apply_wheel(WheelDelta::Pixels(150.0));
        assert!((physics.target() - 100.0).abs() < f32::EPSILON);
        assert!((overflow - 50.0).abs() < f32::EPSILON);
    }

    #[test]
    fn rubber_band_is_monotonic_and_bounded() {
        let small = rubber_band(20.0, 500.0);
        let large = rubber_band(2000.0, 500.0);
        assert!(small > 0.0 && small < 20.0);
        assert!(large > small && large < 500.0);
        assert!((rubber_band(-20.0, 500.0) + small).abs() < 1e-5);
    }

    #[test]
    fn non_finite_inputs_do_not_poison_state() {
        let mut physics = ScrollPhysics::new(SmoothScrollConfig::default());
        physics.set_max_offset(500.0);
        physics.jump_to(100.0);
        physics.jump_to(f32::NAN);
        physics.scroll_to(f32::INFINITY);
        physics.set_max_offset(f32::NAN);
        let overflow = physics.apply_wheel(WheelDelta::Pixels(f32::NAN));
        assert!((overflow).abs() < f32::EPSILON);
        assert!((physics.current() - 100.0).abs() < f32::EPSILON);
        assert!((physics.target() - 100.0).abs() < f32::EPSILON);
    }

    #[test]
    fn apply_anchor_preserves_in_flight_scroll_target() {
        let mut physics = ScrollPhysics::new(SmoothScrollConfig::default());
        physics.set_max_offset(10_000.0);
        physics.jump_to(5000.0);
        physics.scroll_to(0.0);

        physics.apply_anchor(4000.0, 50.0);
        assert!((physics.current() - 5050.0).abs() < f32::EPSILON);
        assert!(physics.target().abs() < f32::EPSILON);
    }

    #[test]
    fn programmatic_scroll_to_finishes_in_fixed_duration_and_is_interruptible() {
        let mut physics = ScrollPhysics::new(SmoothScrollConfig::default());
        physics.set_max_offset(1_000_000.0);
        physics.scroll_to(500_000.0);
        assert!(physics.is_animating());

        // Mid-flight at 50% duration -> smooth ease_out_cubic progress (> 50%)
        assert!(physics.step(0.175));
        assert!(physics.current() > 250_000.0 && physics.current() < 500_000.0);

        // Wheel input immediately interrupts the tween
        let pos_before = physics.current();
        physics.apply_wheel(WheelDelta::Pixels(-50.0));
        assert!((physics.target() - (pos_before - 50.0)).abs() < 1e-2);

        // Fresh scroll_to finishes cleanly at duration
        physics.scroll_to(0.0);
        assert!(!physics.step(0.40));
        assert!(physics.current().abs() < f32::EPSILON);
    }
}
