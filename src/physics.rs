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
#[non_exhaustive]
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

impl SmoothScrollConfig {
    /// Creates a `SmoothScrollConfig` with the default values (usable in `const` and `static` contexts).
    #[must_use]
    pub const fn new() -> Self {
        Self {
            line_height: 48.0,
            smoothing_half_life_secs: 0.065,
            programmatic_duration_secs: 0.35,
            stop_epsilon: 0.2,
            pixel_multiplier: 1.0,
        }
    }

    /// Sets the pixel height of a single discrete scroll line.
    #[must_use]
    pub const fn with_line_height(mut self, line_height: f32) -> Self {
        self.line_height = line_height;
        self
    }

    /// Sets the exponential smoothing half-life in seconds for wheel gestures.
    #[must_use]
    pub const fn with_smoothing_half_life_secs(mut self, secs: f32) -> Self {
        self.smoothing_half_life_secs = secs;
        self
    }

    /// Sets the duration in seconds for programmatic `scroll_to` animations.
    #[must_use]
    pub const fn with_programmatic_duration_secs(mut self, secs: f32) -> Self {
        self.programmatic_duration_secs = secs;
        self
    }

    /// Sets the minimum remaining distance (in pixels) before snapping to target and stopping.
    #[must_use]
    pub const fn with_stop_epsilon(mut self, epsilon: f32) -> Self {
        self.stop_epsilon = epsilon;
        self
    }

    /// Sets the multiplier applied to high-resolution pixel wheel events.
    #[must_use]
    pub const fn with_pixel_multiplier(mut self, multiplier: f32) -> Self {
        self.pixel_multiplier = multiplier;
        self
    }
}

impl Default for SmoothScrollConfig {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ProgrammaticTween {
    start: f64,
    elapsed: f32,
    duration: f32,
}

/// 1D smooth-scroll integrator with clamping, frame-rate independent wheel decay,
/// and `ease_out_cubic` programmatic `scroll_to` tweening.
///
/// Internally stores `current`, `target`, and `max_offset` in `f64` so sub-pixel
/// wheel steps remain exact even on lists exceeding `16,777,216 px` (1M+ items).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollPhysics {
    current: f64,
    target: f64,
    max_offset: f64,
    direct_pixel_scroll: bool,
    tween: Option<ProgrammaticTween>,
    config: SmoothScrollConfig,
}

impl Default for ScrollPhysics {
    fn default() -> Self {
        Self::new(SmoothScrollConfig::new())
    }
}

impl ScrollPhysics {
    /// Creates a new scroll physics controller starting at offset `0.0`.
    #[must_use]
    pub const fn new(config: SmoothScrollConfig) -> Self {
        Self {
            current: 0.0,
            target: 0.0,
            max_offset: 0.0,
            direct_pixel_scroll: false,
            tween: None,
            config,
        }
    }

    /// Enables or disables immediate `1:1` response for [`WheelDelta::Pixels`] gestures
    /// (ideal for continuous OS trackpads that already supply smooth inertial deltas),
    /// while keeping exponential smoothing for [`WheelDelta::Lines`] and programmatic `scroll_to` tweens.
    pub const fn set_direct_pixel_scroll(&mut self, direct: bool) {
        self.direct_pixel_scroll = direct;
    }

    /// Builder variant of [`ScrollPhysics::set_direct_pixel_scroll`].
    #[must_use]
    pub const fn with_direct_pixel_scroll(mut self, direct: bool) -> Self {
        self.direct_pixel_scroll = direct;
        self
    }

    /// Returns `true` when [`WheelDelta::Pixels`] bypasses exponential smoothing.
    #[must_use]
    pub const fn direct_pixel_scroll(&self) -> bool {
        self.direct_pixel_scroll
    }

    /// Updates the smoothing configuration in place without resetting offsets.
    pub const fn set_config(&mut self, config: SmoothScrollConfig) {
        self.config = config;
    }

    /// Snaps `current` directly to `target` without advancing any other state.
    pub const fn settle_position(&mut self) {
        self.current = self.target;
        self.tween = None;
    }

    /// Returns the active configuration.
    #[must_use]
    pub const fn config(&self) -> SmoothScrollConfig {
        self.config
    }

    /// Returns the current interpolated scroll offset.
    #[must_use]
    pub const fn current(&self) -> f32 {
        self.current as f32
    }

    /// Returns the current interpolated scroll offset in `f64` precision.
    #[must_use]
    pub const fn current_f64(&self) -> f64 {
        self.current
    }

    /// Returns the target scroll offset.
    #[must_use]
    pub const fn target(&self) -> f32 {
        self.target as f32
    }

    /// Returns the target scroll offset in `f64` precision.
    #[must_use]
    pub const fn target_f64(&self) -> f64 {
        self.target
    }

    /// Returns the maximum valid scroll offset (`>= 0.0`).
    #[must_use]
    pub const fn max_offset(&self) -> f32 {
        self.max_offset as f32
    }

    /// Returns the maximum valid scroll offset (`>= 0.0`) in `f64` precision.
    #[must_use]
    pub const fn max_offset_f64(&self) -> f64 {
        self.max_offset
    }

    /// Updates the maximum scroll offset and clamps `current`, `target`, and any active tween start.
    pub fn set_max_offset(&mut self, max_offset: f32) {
        self.set_max_offset_f64(f64::from(max_offset));
    }

    /// Updates the maximum scroll offset in `f64` precision and clamps active state.
    #[inline]
    pub fn set_max_offset_f64(&mut self, max_offset: f64) {
        if !max_offset.is_finite() {
            return;
        }
        self.max_offset = max_offset.max(0.0);
        self.current = self.current.clamp(0.0, self.max_offset);
        self.target = self.target.clamp(0.0, self.max_offset);
        if let Some(tween) = &mut self.tween {
            tween.start = tween.start.clamp(0.0, self.max_offset);
            let eps = if self.config.stop_epsilon.is_finite() {
                f64::from(self.config.stop_epsilon.max(0.0))
            } else {
                0.2
            };
            if (self.target - self.current).abs() <= eps {
                self.current = self.target;
                self.tween = None;
            }
        }
    }

    /// Jumps immediately to `offset` without animation.
    pub fn jump_to(&mut self, offset: f32) {
        self.jump_to_f64(f64::from(offset));
    }

    /// Jumps immediately to `offset` (`f64`) without animation.
    #[inline]
    pub fn jump_to_f64(&mut self, offset: f64) {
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
        self.scroll_to_f64(f64::from(offset));
    }

    /// Smoothly animates toward `offset` (`f64`) using an `ease_out_cubic` tween.
    #[inline]
    pub fn scroll_to_f64(&mut self, offset: f64) {
        if !offset.is_finite() {
            return;
        }
        let clamped = offset.clamp(0.0, self.max_offset);
        self.target = clamped;
        let eps = if self.config.stop_epsilon.is_finite() {
            f64::from(self.config.stop_epsilon.max(0.0))
        } else {
            0.2
        };
        if (clamped - self.current).abs() <= eps
            || !self.config.programmatic_duration_secs.is_finite()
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
        self.retarget_f64(f64::from(offset));
    }

    /// Updates `target` (`f64`) without restarting an active programmatic tween's timer.
    #[inline]
    pub fn retarget_f64(&mut self, offset: f64) {
        if !offset.is_finite() {
            return;
        }
        self.target = offset.clamp(0.0, self.max_offset);
    }

    /// Adjusts `current` and/or `target` for scroll anchoring when an item at
    /// `item_top` changes height by `delta` without cancelling an in-flight animation.
    pub fn apply_anchor(&mut self, item_top: f32, delta: f32) {
        self.apply_anchor_f64(f64::from(item_top), f64::from(delta));
    }

    /// Adjusts `current` and/or `target` in `f64` precision for scroll anchoring.
    pub fn apply_anchor_f64(&mut self, item_top: f64, delta: f64) {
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
        let px = f64::from(self.delta_to_pixels(delta));
        let remaining = self.target - self.current;
        // Cancel residual momentum immediately when the user reverses scroll direction.
        if remaining != 0.0 && px != 0.0 && remaining.signum() != px.signum() {
            self.target = self.current;
        }
        let unclamped = self.target + px;
        let clamped = unclamped.clamp(0.0, self.max_offset);
        self.target = clamped;
        if self.direct_pixel_scroll && matches!(delta, WheelDelta::Pixels(_)) {
            self.current = clamped;
        }
        (unclamped - clamped) as f32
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
        let eps = if self.config.stop_epsilon.is_finite() {
            f64::from(self.config.stop_epsilon.max(0.0))
        } else {
            0.2
        };

        if let Some(mut tween) = self.tween {
            if !tween.duration.is_finite() || tween.duration <= 0.0 {
                self.current = self.target;
                self.tween = None;
                return false;
            }
            tween.elapsed += dt;
            let t = f64::from((tween.elapsed / tween.duration).clamp(0.0, 1.0));
            let inv = 1.0 - t;
            let eased = 1.0 - inv * inv * inv; // ease_out_cubic
            self.current =
                (tween.start + (self.target - tween.start) * eased).clamp(0.0, self.max_offset);
            if t >= 1.0 {
                self.current = self.target;
                self.tween = None;
                return false;
            }
            self.tween = Some(tween);
            return true;
        }

        let diff = self.target - self.current;
        if diff.abs() <= eps {
            self.current = self.target;
            return false;
        }

        if !self.config.smoothing_half_life_secs.is_finite()
            || self.config.smoothing_half_life_secs <= 0.0
        {
            self.current = self.target;
            return false;
        }

        // `0.5^x == 2^(-x)`: `exp2` avoids general-base `powf` overhead while remaining exact.
        let factor = 1.0 - f64::from((-dt / self.config.smoothing_half_life_secs).exp2());
        self.current = (self.current + diff * factor).clamp(0.0, self.max_offset);

        if (self.target - self.current).abs() <= eps {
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
        let eps = if self.config.stop_epsilon.is_finite() {
            f64::from(self.config.stop_epsilon.max(0.0))
        } else {
            0.2
        };
        self.tween.is_some() || (self.target - self.current).abs() > eps
    }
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

    #[test]
    fn wheel_direction_reversal_cancels_residual_momentum() {
        let mut physics = ScrollPhysics::new(SmoothScrollConfig::default());
        physics.set_max_offset(2_000.0);
        physics.apply_wheel(WheelDelta::Pixels(500.0));
        assert!(physics.step(1.0 / 120.0));
        let mid = physics.current();
        assert!(physics.target() > mid + 100.0);

        // Reversing direction immediately targets `mid - 40.0`, not `500.0 - 40.0`
        physics.apply_wheel(WheelDelta::Pixels(-40.0));
        assert!((physics.target() - (mid - 40.0).max(0.0)).abs() < 1e-3);
    }

    #[test]
    fn framerate_invariance_across_60_120_240hz() {
        let simulate = |hz: usize, duration_secs: f32| -> f32 {
            let mut p = ScrollPhysics::new(SmoothScrollConfig::default());
            p.set_max_offset(5_000.0);
            p.apply_wheel(WheelDelta::Pixels(400.0));
            let dt = 1.0 / hz as f32;
            let steps = (duration_secs * hz as f32).round() as usize;
            for _ in 0..steps {
                p.step(dt);
            }
            p.current()
        };

        for &t in &[0.05_f32, 0.15, 0.30] {
            let p60 = simulate(60, t);
            let p120 = simulate(120, t);
            let p240 = simulate(240, t);
            assert!(
                (p60 - p120).abs() < 0.5,
                "60Hz ({p60}) vs 120Hz ({p120}) diverged at t={t}"
            );
            assert!(
                (p120 - p240).abs() < 0.5,
                "120Hz ({p120}) vs 240Hz ({p240}) diverged at t={t}"
            );
        }
    }

    #[test]
    fn f64_precision_preserves_subpixel_steps_at_50m_px() {
        let mut p = ScrollPhysics::new(SmoothScrollConfig::default());
        p.set_max_offset_f64(100_000_000.0);
        p.jump_to_f64(50_000_000.0);

        // At 50,000,000 px, `f32` ULP is 4.0 px and would completely drop a 0.5 px step.
        // With `f64` internals, sub-pixel wheel steps advance accurately.
        let overflow = p.apply_wheel(WheelDelta::Pixels(0.5));
        assert!(overflow.abs() < f32::EPSILON);
        assert!((p.target_f64() - 50_000_000.5).abs() < 1e-6);

        while p.step(1.0 / 120.0) {}
        assert!((p.current_f64() - 50_000_000.5).abs() < 1e-6);
    }

    #[test]
    fn non_finite_config_values_do_not_poison_or_loop() {
        let mut p = ScrollPhysics::new(
            SmoothScrollConfig::new()
                .with_smoothing_half_life_secs(f32::NAN)
                .with_programmatic_duration_secs(f32::NAN)
                .with_stop_epsilon(f32::NAN),
        );
        p.set_max_offset(1_000.0);
        p.scroll_to(400.0);
        assert!(!p.step(1.0 / 120.0));
        assert!(p.current().is_finite());
        assert!((p.current() - 400.0).abs() < 1e-3);

        p.apply_wheel(WheelDelta::Pixels(50.0));
        assert!(!p.step(1.0 / 120.0));
        assert!(p.current().is_finite());
    }

    #[test]
    fn shrinking_max_offset_mid_tween_clears_redundant_tween() {
        let mut p = ScrollPhysics::new(SmoothScrollConfig::default());
        p.set_max_offset_f64(2_000.0);
        p.jump_to_f64(1_000.0);
        p.scroll_to_f64(1_800.0);
        assert!(p.is_animating());

        // Shrink content so both `current` and `target` clamp to 500.0:
        // tween must clear immediately so no zombie animation frames spin.
        p.set_max_offset_f64(500.0);
        assert!(!p.is_animating());
        assert!((p.current_f64() - 500.0).abs() < 1e-6);
        assert!((p.target_f64() - 500.0).abs() < 1e-6);
    }

    #[test]
    fn physics_invariants_hold_under_random_resizes_and_non_finite_inputs() {
        let mut p = ScrollPhysics::new(SmoothScrollConfig::default());
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next_u64 = || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            seed
        };

        for step_ix in 0..1_500 {
            let r = next_u64();
            match r % 9 {
                0 => {
                    let max = match (r >> 8) % 5 {
                        0 => 0.0, // content <= viewport
                        1 => f64::NAN,
                        2 => f64::INFINITY,
                        3 => -500.0,
                        _ => ((r >> 16) % 20_000) as f64,
                    };
                    p.set_max_offset_f64(max);
                }
                1 | 2 => {
                    let delta = if (r >> 8) % 10 == 0 {
                        f32::NAN
                    } else if (r >> 8) % 10 == 1 {
                        f32::NEG_INFINITY
                    } else {
                        (((r >> 16) % 600) as f32) - 300.0
                    };
                    let _ = p.apply_wheel(WheelDelta::Pixels(delta));
                }
                3 => {
                    let target = if (r >> 8) % 8 == 0 {
                        f64::INFINITY
                    } else {
                        ((r >> 16) % 25_000) as f64 - 500.0
                    };
                    p.scroll_to_f64(target);
                }
                4 => {
                    let pos = if (r >> 8) % 8 == 0 {
                        f64::NAN
                    } else {
                        ((r >> 16) % 25_000) as f64 - 500.0
                    };
                    p.jump_to_f64(pos);
                }
                5 => {
                    let anchor_top = ((r >> 16) % 20_000) as f64;
                    let delta = (((r >> 32) % 200) as f64) - 100.0;
                    p.apply_anchor_f64(anchor_top, delta);
                }
                _ => {
                    let dt = if (r >> 8) % 12 == 0 {
                        f32::NAN
                    } else {
                        1.0 / [60.0_f32, 120.0, 240.0][((r >> 16) % 3) as usize]
                    };
                    let _ = p.step(dt);
                }
            }

            let cur = p.current_f64();
            let tgt = p.target_f64();
            let max = p.max_offset_f64();
            assert!(cur.is_finite(), "non-finite current at step {step_ix}");
            assert!(tgt.is_finite(), "non-finite target at step {step_ix}");
            assert!(
                max.is_finite() && max >= 0.0,
                "invalid max at step {step_ix}"
            );
            assert!(
                (0.0..=max).contains(&cur),
                "current={cur} out of 0..={max} at step {step_ix}"
            );
            assert!(
                (0.0..=max).contains(&tgt),
                "target={tgt} out of 0..={max} at step {step_ix}"
            );
        }

        // Any active animation must converge cleanly within bounded frames.
        let mut frames = 0;
        while p.step(1.0 / 60.0) {
            frames += 1;
            assert!(
                frames < 500,
                "physics failed to settle after random sequence"
            );
        }
        assert!(!p.is_animating());
    }

    #[test]
    fn direct_pixel_scroll_tracks_pixels_immediately_while_smoothing_lines_and_tweens() {
        let mut p =
            ScrollPhysics::new(SmoothScrollConfig::default()).with_direct_pixel_scroll(true);
        p.set_max_offset(2_000.0);
        assert!(p.direct_pixel_scroll());

        // Trackpad pixel delta updates `current` immediately with no residual animation.
        let overflow = p.apply_wheel(WheelDelta::Pixels(120.0));
        assert!(overflow.abs() < f32::EPSILON);
        assert!((p.current() - 120.0).abs() < 1e-4);
        assert!(!p.is_animating());

        // Discrete wheel lines still use exponential smoothing.
        let _ = p.apply_wheel(WheelDelta::Lines(3.0));
        assert!(p.is_animating());
        assert!((p.current() - 120.0).abs() < 1e-4);
        assert!(p.step(1.0 / 120.0));
        assert!(p.current() > 120.0 && p.current() < p.target());

        // Programmatic `scroll_to` still runs the ease_out_cubic tween.
        p.scroll_to(1_500.0);
        assert!(p.is_animating());
        assert!(p.step(0.10));
        assert!(p.current() < 1_500.0);
    }
}
