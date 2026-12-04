//! GPUI integration: `ScrollArea`, `ScrollAreaHandle`, and customizable `ScrollbarTheme`.
//!
//! Enabled by default via the `gpui` Cargo feature.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, ElementId, FocusHandle, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, RenderOnce, ScrollHandle, StatefulInteractiveElement, StyleRefinement, Styled,
    Window, div, hsla, linear_color_stop, linear_gradient, point, px,
};

use crate::physics::{SmoothScrollConfig, WheelDelta};
use crate::scrollbar::{ScrollbarGeometry, ScrollbarStyle};
use crate::state::{ScrollChaining, ScrollState, StickToBottom};
use crate::timeline::ScrollTimeline;

/// Scrollable axes supported by [`ScrollArea`] and [`crate::ScrollbarWrapper`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollAxis {
    /// Vertical scrolling only (default).
    #[default]
    Vertical,
    /// Horizontal scrolling only (supports `Shift + Wheel` automatically).
    Horizontal,
    /// Simultaneous vertical and horizontal (2D) scrolling with dual overlay scrollbars.
    Both,
}

impl ScrollAxis {
    pub(crate) const fn allows_y(self) -> bool {
        matches!(self, Self::Vertical | Self::Both)
    }

    pub(crate) const fn allows_x(self) -> bool {
        matches!(self, Self::Horizontal | Self::Both)
    }
}

/// Controls how scrollbars are positioned relative to the scrollable content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollbarLayout {
    /// Scrollbars float above the content with zero layout shift (default).
    #[default]
    Overlay,
    /// Reserves a dedicated gutter equal to `theme.track_hit_width` so scrollbars
    /// never overlap text or interactive buttons.
    Reserved,
}

/// Controls what happens when the user clicks on the empty scrollbar track outside the thumb.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrackClickBehavior {
    /// Jump directly so the thumb centers on the clicked position (default).
    #[default]
    Jump,
    /// Step one viewport page up/down (or left/right) toward the clicked position.
    Page,
}

/// Converts a GPUI [`gpui::ScrollDelta`] along the vertical axis into a [`WheelDelta`].
///
/// GPUI uses positive Y deltas for scrolling up (content moving down), so this
/// helper inverts the sign to match standard top-down scroll offsets.
#[must_use]
pub fn from_gpui_scroll_delta_y(delta: gpui::ScrollDelta) -> WheelDelta {
    match delta {
        gpui::ScrollDelta::Lines(point) => WheelDelta::Lines(-point.y),
        gpui::ScrollDelta::Pixels(point) => WheelDelta::Pixels(-f32::from(point.y)),
    }
}

/// Converts a GPUI [`gpui::ScrollDelta`] along the horizontal axis into a [`WheelDelta`].
///
/// When `shift_held` is `true` and the horizontal delta is zero, maps the vertical wheel
/// delta to horizontal scrolling (`Shift + Wheel`).
#[must_use]
pub fn from_gpui_scroll_delta_x(delta: gpui::ScrollDelta, shift_held: bool) -> WheelDelta {
    match delta {
        gpui::ScrollDelta::Lines(p) => {
            if p.x.abs() > f32::EPSILON {
                WheelDelta::Lines(-p.x)
            } else if shift_held {
                WheelDelta::Lines(-p.y)
            } else {
                WheelDelta::Lines(0.0)
            }
        }
        gpui::ScrollDelta::Pixels(p) => {
            let x = f32::from(p.x);
            if x.abs() > f32::EPSILON {
                WheelDelta::Pixels(-x)
            } else if shift_held {
                WheelDelta::Pixels(-f32::from(p.y))
            } else {
                WheelDelta::Pixels(0.0)
            }
        }
    }
}

/// Visual theme for the overlay scrollbar rendered by [`ScrollArea`].
///
/// Start from a built-in preset ([`ScrollbarTheme::macos`], [`ScrollbarTheme::windows`],
/// [`ScrollbarTheme::minimal`], [`ScrollbarTheme::always_visible`]) and customize any
/// property with builder methods.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollbarTheme {
    /// Base thumb fill color.
    pub thumb_color: Hsla,
    /// Thumb fill color when hovered.
    pub thumb_hover_color: Hsla,
    /// Thumb fill color while being dragged.
    pub thumb_drag_color: Hsla,
    /// Track fill color when idle.
    pub track_color: Hsla,
    /// Track fill color when hovered or dragging.
    pub track_hover_color: Hsla,
    /// Thumb width in pixels when idle.
    pub thickness: f32,
    /// Thumb width in pixels when hovered or dragging.
    pub hover_thickness: f32,
    /// Interactive hit-target width of the scrollbar track in pixels.
    pub track_hit_width: f32,
    /// Border radius of the thumb in pixels.
    pub border_radius: f32,
    /// Right margin between the thumb and the viewport edge in pixels.
    pub margin_right: f32,
    /// When `true`, the scrollbar remains visible even when idle.
    pub always_visible: bool,
}

impl Default for ScrollbarTheme {
    fn default() -> Self {
        Self::macos()
    }
}

impl ScrollbarTheme {
    /// macOS-inspired overlay scrollbar: thin pill thumb that widens on hover and auto-hides.
    #[must_use]
    pub fn macos() -> Self {
        Self {
            thumb_color: hsla(0.0, 0.0, 0.65, 0.55),
            thumb_hover_color: hsla(0.0, 0.0, 0.78, 0.80),
            thumb_drag_color: hsla(0.0, 0.0, 0.90, 0.92),
            track_color: hsla(0.0, 0.0, 0.0, 0.0),
            track_hover_color: hsla(0.0, 0.0, 1.0, 0.05),
            thickness: 6.0,
            hover_thickness: 9.0,
            track_hit_width: 16.0,
            border_radius: 999.0,
            margin_right: 3.0,
            always_visible: false,
        }
    }

    /// Windows 11-inspired Fluent scrollbar: visible rail, wider squared-pill thumb (`8px -> 12px`).
    #[must_use]
    pub fn windows() -> Self {
        Self {
            thumb_color: hsla(0.0, 0.0, 0.62, 0.72),
            thumb_hover_color: hsla(0.0, 0.0, 0.78, 0.92),
            thumb_drag_color: hsla(0.0, 0.0, 0.90, 1.0),
            track_color: hsla(0.0, 0.0, 1.0, 0.07),
            track_hover_color: hsla(0.0, 0.0, 1.0, 0.14),
            thickness: 8.0,
            hover_thickness: 12.0,
            track_hit_width: 18.0,
            border_radius: 3.0,
            margin_right: 3.0,
            always_visible: false,
        }
    }

    /// Minimalist hairline scrollbar with zero track chrome and vivid accent tint.
    #[must_use]
    pub fn minimal() -> Self {
        Self {
            thumb_color: hsla(0.66, 0.88, 0.68, 0.70),
            thumb_hover_color: hsla(0.66, 0.92, 0.74, 0.95),
            thumb_drag_color: hsla(0.66, 0.95, 0.80, 1.0),
            track_color: hsla(0.0, 0.0, 0.0, 0.0),
            track_hover_color: hsla(0.0, 0.0, 0.0, 0.0),
            thickness: 3.0,
            hover_thickness: 5.0,
            track_hit_width: 14.0,
            border_radius: 999.0,
            margin_right: 3.0,
            always_visible: false,
        }
    }

    /// macOS-styled scrollbar that stays permanently visible (ideal for tables and dashboards).
    #[must_use]
    pub fn always_visible() -> Self {
        Self::macos().with_always_visible(true)
    }

    /// Generates a balanced scrollbar theme directly from your app's color tokens
    /// (works seamlessly with `gpui-component`, `gpui-kit`, or any custom light/dark palette
    /// without adding extra dependencies).
    ///
    /// Uses `foreground` at graduated opacities for idle/hover states, `accent` for active
    /// dragging, and a subtle `foreground` tint for the hovered track.
    #[must_use]
    pub fn from_palette(surface: Hsla, foreground: Hsla, accent: Hsla) -> Self {
        let is_dark = surface.l < 0.5;
        let idle_alpha = if is_dark { 0.36 } else { 0.28 };
        let hover_alpha = if is_dark { 0.60 } else { 0.48 };
        let track_hover_alpha = if is_dark { 0.06 } else { 0.05 };
        Self {
            thumb_color: hsla(foreground.h, foreground.s, foreground.l, idle_alpha),
            thumb_hover_color: hsla(foreground.h, foreground.s, foreground.l, hover_alpha),
            thumb_drag_color: hsla(accent.h, accent.s, accent.l, 0.90),
            track_color: hsla(0.0, 0.0, 0.0, 0.0),
            track_hover_color: hsla(foreground.h, foreground.s, foreground.l, track_hover_alpha),
            ..Self::macos()
        }
    }

    /// Convenience helper for apps with a light/dark mode toggle and a single brand `accent`.
    #[must_use]
    pub fn from_dark_mode(is_dark: bool, accent: Hsla) -> Self {
        let (surface, fg) = if is_dark {
            (hsla(0.0, 0.0, 0.08, 1.0), hsla(0.0, 0.0, 0.92, 1.0))
        } else {
            (hsla(0.0, 0.0, 0.98, 1.0), hsla(0.0, 0.0, 0.14, 1.0))
        };
        Self::from_palette(surface, fg, accent)
    }

    /// Sets the idle thumb color.
    #[must_use]
    pub const fn thumb_color(mut self, color: Hsla) -> Self {
        self.thumb_color = color;
        self
    }

    /// Sets the hovered thumb color.
    #[must_use]
    pub const fn thumb_hover_color(mut self, color: Hsla) -> Self {
        self.thumb_hover_color = color;
        self
    }

    /// Sets the dragged thumb color.
    #[must_use]
    pub const fn thumb_drag_color(mut self, color: Hsla) -> Self {
        self.thumb_drag_color = color;
        self
    }

    /// Sets the idle track color.
    #[must_use]
    pub const fn track_color(mut self, color: Hsla) -> Self {
        self.track_color = color;
        self
    }

    /// Sets the hovered track color.
    #[must_use]
    pub const fn track_hover_color(mut self, color: Hsla) -> Self {
        self.track_hover_color = color;
        self
    }

    /// Sets idle and hover thumb thickness in pixels.
    #[must_use]
    pub const fn thickness(mut self, idle: f32, hover: f32) -> Self {
        self.thickness = idle;
        self.hover_thickness = hover;
        self
    }

    /// Sets the thumb corner radius in pixels.
    #[must_use]
    pub const fn border_radius(mut self, radius: f32) -> Self {
        self.border_radius = radius;
        self
    }

    /// Controls whether the scrollbar stays visible when idle.
    #[must_use]
    pub const fn with_always_visible(mut self, always_visible: bool) -> Self {
        self.always_visible = always_visible;
        self
    }

    /// Sets the margin (in pixels) between the thumb and the container edge.
    #[must_use]
    pub const fn margin(mut self, margin: f32) -> Self {
        self.margin_right = margin;
        self
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct AxisTrackState {
    hovered: bool,
    dragging: bool,
    hover_progress: f32,
    drag_start_pos: f32,
    drag_start_offset: f32,
}

#[derive(Debug, Clone, Copy)]
enum PendingScroll {
    ScrollTo(f32),
    JumpTo(f32),
    ScrollToBottom,
}

#[derive(Debug)]
struct ScrollAreaInner {
    gpui_handle: ScrollHandle,
    state: ScrollState,
    state_x: ScrollState,
    y_track: AxisTrackState,
    x_track: AxisTrackState,
    has_measured: bool,
    pending_scroll_y: Option<PendingScroll>,
    corner_gap: f32,
    last_tick: Option<Instant>,
}

/// Cloneable controller for a GPUI [`ScrollArea`].
///
/// Store this handle on your view struct to persist scroll state across frames
/// and trigger programmatic scrolling (`scroll_to`, `scroll_to_top`, `scroll_to_bottom`).
///
/// Internally backed by `Rc<RefCell<_>>` (zero `Entity` subscription leaks); invoke
/// mutating methods from event handlers (`on_click`, `on_key_down`) rather than re-entrantly
/// during `ScrollArea` layout.
#[derive(Clone, Debug)]
pub struct ScrollAreaHandle {
    inner: Rc<RefCell<ScrollAreaInner>>,
}

impl Default for ScrollAreaHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl ScrollAreaHandle {
    /// Creates a new `ScrollAreaHandle` with default smooth scroll physics and scrollbar style.
    #[must_use]
    pub fn new() -> Self {
        Self::from_state(ScrollState::new())
    }

    /// Creates a `ScrollAreaHandle` from a pre-configured [`ScrollState`].
    #[must_use]
    pub fn from_state(state: ScrollState) -> Self {
        Self {
            inner: Rc::new(RefCell::new(ScrollAreaInner {
                gpui_handle: ScrollHandle::new(),
                state,
                state_x: ScrollState::new(),
                y_track: AxisTrackState::default(),
                x_track: AxisTrackState::default(),
                has_measured: false,
                pending_scroll_y: None,
                corner_gap: 0.0,
                last_tick: None,
            })),
        }
    }

    /// Configures smooth scroll physics on both vertical and horizontal axes.
    #[must_use]
    pub fn with_physics(self, config: SmoothScrollConfig) -> Self {
        let mut inner = self.inner.borrow_mut();
        inner.state = inner.state.clone().with_physics(config);
        inner.state_x = inner.state_x.clone().with_physics(config);
        drop(inner);
        self
    }

    /// Configures scrollbar timing and minimum thumb geometry on both axes.
    #[must_use]
    pub fn with_scrollbar_style(self, style: ScrollbarStyle) -> Self {
        let mut inner = self.inner.borrow_mut();
        inner.state = inner.state.clone().with_scrollbar_style(style);
        inner.state_x = inner.state_x.clone().with_scrollbar_style(style);
        drop(inner);
        self
    }

    /// Configures nested scroll chaining behavior on both axes.
    #[must_use]
    pub fn with_chaining(self, chaining: ScrollChaining) -> Self {
        let mut inner = self.inner.borrow_mut();
        inner.state.set_chaining(chaining);
        inner.state_x.set_chaining(chaining);
        drop(inner);
        self
    }

    /// Enables or disables `StickToBottom` behavior on this handle.
    #[must_use]
    pub fn with_stick_to_bottom(self, stick: StickToBottom) -> Self {
        let mut inner = self.inner.borrow_mut();
        let current = inner.state.clone().with_stick_to_bottom(stick);
        inner.state = current;
        drop(inner);
        self
    }

    /// Returns a clone of the underlying [`gpui::ScrollHandle`].
    #[must_use]
    pub fn gpui_handle(&self) -> ScrollHandle {
        self.inner.borrow().gpui_handle.clone()
    }

    /// Returns the current vertical scroll offset in pixels (`>= 0.0`).
    #[must_use]
    pub fn offset(&self) -> f32 {
        self.inner.borrow().state.offset()
    }

    /// Returns the current horizontal scroll offset in pixels (`>= 0.0`).
    #[must_use]
    pub fn offset_x(&self) -> f32 {
        self.inner.borrow().state_x.offset()
    }

    /// Returns the current maximum vertical scroll offset in pixels (`>= 0.0`).
    #[must_use]
    pub fn max_offset(&self) -> f32 {
        self.inner.borrow().state.scrollbar_geometry().max_offset
    }

    /// Returns the remaining distance to the bottom in pixels (`>= 0.0`).
    #[must_use]
    pub fn distance_from_bottom(&self) -> f32 {
        let inner = self.inner.borrow();
        let max = inner.state.scrollbar_geometry().max_offset;
        (max - inner.state.offset()).max(0.0)
    }

    /// Returns `true` when scrolled to the top (within `1.0` pixel).
    #[must_use]
    pub fn is_at_top(&self) -> bool {
        self.offset() <= 1.0
    }

    /// Returns `true` when scrolled to the bottom (within `1.0` pixel).
    #[must_use]
    pub fn is_at_bottom(&self) -> bool {
        self.distance_from_bottom() <= 1.0
    }

    /// Returns the normalized scroll progress in `0.0..=1.0`.
    #[must_use]
    pub fn progress(&self) -> f32 {
        let inner = self.inner.borrow();
        let max = inner.state.scrollbar_geometry().max_offset;
        if max <= 0.0 {
            return 0.0;
        }
        (inner.state.offset() / max).clamp(0.0, 1.0)
    }

    /// Creates a [`ScrollTimeline`] snapshot bound to this handle's current offset and `max_offset`.
    #[must_use]
    pub fn timeline(&self) -> ScrollTimeline {
        let inner = self.inner.borrow();
        ScrollTimeline::new(
            inner.state.offset(),
            inner.state.scrollbar_geometry().max_offset,
        )
    }

    /// Smoothly animates to `offset_y` pixels from the top.
    ///
    /// Safe to call in `new()` before the first layout pass: the target is automatically
    /// applied once real viewport/content bounds are measured.
    pub fn scroll_to(&self, offset_y: f32) {
        let mut inner = self.inner.borrow_mut();
        if inner.has_measured {
            inner.pending_scroll_y = None;
            inner.state.scroll_to(offset_y);
        } else {
            inner.pending_scroll_y = Some(PendingScroll::ScrollTo(offset_y));
        }
        inner.last_tick = Some(Instant::now());
    }

    /// Immediately jumps to `offset_y` pixels from the top without animation.
    pub fn jump_to(&self, offset_y: f32) {
        let mut inner = self.inner.borrow_mut();
        if !inner.has_measured {
            inner.pending_scroll_y = Some(PendingScroll::JumpTo(offset_y));
            return;
        }
        inner.pending_scroll_y = None;
        inner.state.jump_to(offset_y);
        let current_x = inner.gpui_handle.offset().x;
        let y = inner.state.offset();
        inner.gpui_handle.set_offset(point(current_x, px(-y)));
    }

    /// Smoothly scrolls to the top (`0.0`).
    pub fn scroll_to_top(&self) {
        self.scroll_to(0.0);
    }

    /// Smoothly scrolls to the bottom (`max_offset`).
    ///
    /// Safe to call in `new()` before the first layout pass.
    pub fn scroll_to_bottom(&self) {
        let mut inner = self.inner.borrow_mut();
        if !inner.has_measured {
            inner.pending_scroll_y = Some(PendingScroll::ScrollToBottom);
            inner.last_tick = Some(Instant::now());
            return;
        }
        inner.pending_scroll_y = None;
        let max = inner.state.scrollbar_geometry().max_offset;
        inner.state.scroll_to(max);
        inner.last_tick = Some(Instant::now());
    }

    /// Returns the maximum horizontal scroll offset in pixels.
    #[must_use]
    pub fn max_offset_x(&self) -> f32 {
        self.inner.borrow().state_x.scrollbar_geometry().max_offset
    }

    /// Returns the remaining horizontal distance to the right edge in pixels (`>= 0.0`).
    #[must_use]
    pub fn distance_from_right(&self) -> f32 {
        let inner = self.inner.borrow();
        let max = inner.state_x.scrollbar_geometry().max_offset;
        (max - inner.state_x.offset()).max(0.0)
    }

    /// Returns `true` when horizontally scrolled to the left edge (within `1.0` pixel).
    #[must_use]
    pub fn is_at_left(&self) -> bool {
        self.offset_x() <= 1.0
    }

    /// Returns `true` when horizontally scrolled to the right edge (within `1.0` pixel).
    #[must_use]
    pub fn is_at_right(&self) -> bool {
        self.distance_from_right() <= 1.0
    }

    /// Returns the normalized horizontal scroll progress in `0.0..=1.0`.
    #[must_use]
    pub fn progress_x(&self) -> f32 {
        let inner = self.inner.borrow();
        let max = inner.state_x.scrollbar_geometry().max_offset;
        if max <= 0.0 {
            return 0.0;
        }
        (inner.state_x.offset() / max).clamp(0.0, 1.0)
    }

    /// Creates a [`ScrollTimeline`] snapshot bound to this handle's horizontal axis.
    #[must_use]
    pub fn timeline_x(&self) -> ScrollTimeline {
        let inner = self.inner.borrow();
        ScrollTimeline::new(
            inner.state_x.offset(),
            inner.state_x.scrollbar_geometry().max_offset,
        )
    }

    /// Smoothly animates horizontally to `offset_x` pixels from the left edge.
    pub fn scroll_to_x(&self, offset_x: f32) {
        let mut inner = self.inner.borrow_mut();
        inner.state_x.scroll_to(offset_x);
        inner.last_tick = Some(Instant::now());
    }

    /// Immediately jumps horizontally to `offset_x` pixels without animation.
    pub fn jump_to_x(&self, offset_x: f32) {
        let mut inner = self.inner.borrow_mut();
        inner.state_x.jump_to(offset_x);
        let x = inner.state_x.offset();
        let current_y = inner.gpui_handle.offset().y;
        inner.gpui_handle.set_offset(point(px(-x), current_y));
    }

    /// Smoothly scrolls horizontally to the left edge (`0.0`).
    pub fn scroll_to_left(&self) {
        self.scroll_to_x(0.0);
    }

    /// Smoothly scrolls horizontally to the right edge (`max_offset_x`).
    pub fn scroll_to_right(&self) {
        let max = self.max_offset_x();
        self.scroll_to_x(max);
    }

    fn sync_and_tick(&self, smooth: bool, axis: ScrollAxis, window: &mut Window) -> TickSnapshot {
        let mut inner = self.inner.borrow_mut();
        let bounds = inner.gpui_handle.bounds();
        let max_offset_size = inner.gpui_handle.max_offset();
        let viewport_h = f32::from(bounds.size.height).max(0.0);
        let viewport_w = f32::from(bounds.size.width).max(0.0);
        let max_y = f32::from(max_offset_size.height).max(0.0);
        let max_x = f32::from(max_offset_size.width).max(0.0);
        let content_h = viewport_h + max_y;
        let content_w = viewport_w + max_x;

        let prev_max = inner.state.scrollbar_geometry().max_offset;
        let prev_max_x = inner.state_x.scrollbar_geometry().max_offset;
        let has_size = viewport_h > 0.0 || viewport_w > 0.0;
        let needs_layout_sync = if has_size {
            inner.has_measured = true;
            if viewport_h > 0.0 {
                inner.state.update_bounds(viewport_h, content_h);
            }
            if viewport_w > 0.0 {
                inner.state_x.update_bounds(viewport_w, content_w);
            }
            apply_pending_scroll_y(&mut inner);
            (inner.state.scrollbar_geometry().max_offset - prev_max).abs() > 0.5
                || (inner.state_x.scrollbar_geometry().max_offset - prev_max_x).abs() > 0.5
        } else if !inner.has_measured {
            // Wait a single frame for initial layout measurement, then stay idle if 0x0 (minimized).
            inner.has_measured = true;
            true
        } else {
            false
        };

        let now = Instant::now();
        let dt_secs = inner
            .last_tick
            .map_or(1.0 / 120.0, |prev| (now - prev).as_secs_f32().min(0.05));

        let still_animating_scroll = if smooth {
            inner.state.tick(dt_secs) | inner.state_x.tick(dt_secs)
        } else {
            inner.state.settle_scroll();
            inner.state_x.settle_scroll();
            inner.state.tick_visibility(dt_secs) | inner.state_x.tick_visibility(dt_secs)
        };

        let hover_step = (dt_secs / 0.10).clamp(0.0, 1.0);
        let active_y = inner.y_track.hovered || inner.y_track.dragging;
        let active_x = inner.x_track.hovered || inner.x_track.dragging;
        let still_animating_hover =
            step_hover(&mut inner.y_track.hover_progress, active_y, hover_step)
                | step_hover(&mut inner.x_track.hover_progress, active_x, hover_step);

        if still_animating_scroll || still_animating_hover || needs_layout_sync {
            inner.last_tick = Some(now);
            window.request_animation_frame();
        } else {
            inner.last_tick = None;
        }

        let scroll_animating =
            inner.state.is_scroll_animating() || inner.state_x.is_scroll_animating();
        let scale = window.scale_factor().max(1.0);
        let snap_px = |v: f32| {
            if scroll_animating {
                v
            } else {
                (v * scale).round() / scale
            }
        };
        let offset_x = if axis.allows_x() {
            snap_px(inner.state_x.offset())
        } else {
            0.0
        };
        let offset_y = if axis.allows_y() {
            snap_px(inner.state.offset())
        } else {
            0.0
        };
        let cur_gpui = inner.gpui_handle.offset();
        if (f32::from(cur_gpui.x) + offset_x).abs() > 0.01
            || (f32::from(cur_gpui.y) + offset_y).abs() > 0.01
        {
            inner
                .gpui_handle
                .set_offset(point(px(-offset_x), px(-offset_y)));
        }

        TickSnapshot {
            y: AxisSnapshot {
                geom: inner.state.scrollbar_geometry(),
                opacity: inner.state.scrollbar_opacity(),
                track: inner.y_track,
            },
            x: AxisSnapshot {
                geom: inner.state_x.scrollbar_geometry(),
                opacity: inner.state_x.scrollbar_opacity(),
                track: inner.x_track,
            },
        }
    }
}

fn apply_pending_scroll_y(inner: &mut ScrollAreaInner) {
    if let Some(pending) = inner.pending_scroll_y.take() {
        match pending {
            PendingScroll::ScrollTo(y) => inner.state.scroll_to(y),
            PendingScroll::JumpTo(y) => inner.state.jump_to(y),
            PendingScroll::ScrollToBottom => {
                let max = inner.state.scrollbar_geometry().max_offset;
                inner.state.scroll_to(max);
            }
        }
    }
}

#[inline]
pub(crate) fn step_hover(progress: &mut f32, active: bool, step: f32) -> bool {
    let target = if active { 1.0_f32 } else { 0.0_f32 };
    let diff = target - *progress;
    if diff.abs() <= 0.01 {
        *progress = target;
        false
    } else {
        *progress += diff.signum() * diff.abs().min(step);
        true
    }
}

#[inline]
pub(crate) fn compute_track_click_target(
    local_pos: f32,
    current_offset: f32,
    viewport_size: f32,
    geom: ScrollbarGeometry,
    behavior: TrackClickBehavior,
) -> f32 {
    match behavior {
        TrackClickBehavior::Jump => {
            let desired_thumb_start = local_pos - geom.thumb_length * 0.5;
            let delta_px = desired_thumb_start - geom.thumb_start;
            let scroll_delta = geom.scroll_delta_for_drag(delta_px);
            (current_offset + scroll_delta).clamp(0.0, geom.max_offset)
        }
        TrackClickBehavior::Page => {
            let page = (viewport_size * 0.85).max(32.0);
            let dir = if local_pos < geom.thumb_start {
                -1.0
            } else {
                1.0
            };
            (current_offset + dir * page).clamp(0.0, geom.max_offset)
        }
    }
}

#[derive(Clone, Copy)]
struct AxisSnapshot {
    geom: ScrollbarGeometry,
    opacity: f32,
    track: AxisTrackState,
}

#[derive(Clone, Copy)]
struct TickSnapshot {
    y: AxisSnapshot,
    x: AxisSnapshot,
}

/// Convenience constructor for [`ScrollArea`].
#[must_use]
pub fn scroll_area(id: impl Into<ElementId>, handle: &ScrollAreaHandle) -> ScrollArea {
    ScrollArea::new(id, handle)
}

/// A batteries-included GPUI scroll container with smooth wheel physics,
/// customizable overlay scrollbars, drag-to-scroll, and nested scroll chaining.
#[derive(IntoElement)]
pub struct ScrollArea {
    id: ElementId,
    handle: ScrollAreaHandle,
    axis: ScrollAxis,
    smooth: bool,
    overlay_scrollbar: bool,
    layout: ScrollbarLayout,
    track_click: TrackClickBehavior,
    scroll_shadows: bool,
    shadow_color: Hsla,
    shadow_height: f32,
    theme: ScrollbarTheme,
    chaining: Option<ScrollChaining>,
    focus_handle: Option<FocusHandle>,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl ScrollArea {
    /// Creates a new `ScrollArea` bound to `handle`.
    #[must_use]
    pub fn new(id: impl Into<ElementId>, handle: &ScrollAreaHandle) -> Self {
        Self {
            id: id.into(),
            handle: handle.clone(),
            axis: ScrollAxis::Vertical,
            smooth: true,
            overlay_scrollbar: true,
            layout: ScrollbarLayout::Overlay,
            track_click: TrackClickBehavior::Jump,
            scroll_shadows: false,
            shadow_color: hsla(0.0, 0.0, 0.0, 0.55),
            shadow_height: 32.0,
            theme: ScrollbarTheme::default(),
            chaining: None,
            focus_handle: None,
            style: StyleRefinement::default(),
            children: Vec::new(),
        }
    }

    /// Configures scrollable axes (`Vertical`, `Horizontal`, or `Both`).
    #[must_use]
    pub const fn axis(mut self, axis: ScrollAxis) -> Self {
        self.axis = axis;
        self
    }

    /// Attaches a GPUI [`FocusHandle`] enabling keyboard scrolling
    /// (`ArrowUp`/`Down`/`Left`/`Right`, `PageUp`/`PageDown`, `Home`/`End`, `Space`).
    #[must_use]
    pub fn focus_handle(mut self, focus: FocusHandle) -> Self {
        self.focus_handle = Some(focus);
        self
    }

    /// Enables or disables smooth scroll interpolation (enabled by default).
    #[must_use]
    pub const fn smooth(mut self, smooth: bool) -> Self {
        self.smooth = smooth;
        self
    }

    /// Enables or disables the floating overlay scrollbar (enabled by default).
    #[must_use]
    pub const fn overlay_scrollbar(mut self, enabled: bool) -> Self {
        self.overlay_scrollbar = enabled;
        self
    }

    /// Enables or disables subtle top/bottom edge shadows indicating hidden scrollable content.
    #[must_use]
    pub const fn scroll_shadows(mut self, enabled: bool) -> Self {
        self.scroll_shadows = enabled;
        self
    }

    /// Sets the base color for the top/bottom scroll edge shadows.
    #[must_use]
    pub const fn shadow_color(mut self, color: Hsla) -> Self {
        self.shadow_color = color;
        self
    }

    /// Sets the height (in pixels) of the top/bottom scroll edge shadows.
    #[must_use]
    pub const fn shadow_height(mut self, height: f32) -> Self {
        self.shadow_height = height;
        self
    }

    /// Sets the visual [`ScrollbarTheme`] for the overlay scrollbar.
    #[must_use]
    pub const fn scrollbar_theme(mut self, theme: ScrollbarTheme) -> Self {
        self.theme = theme;
        self
    }

    /// Selects whether scrollbars float (`Overlay`) or reserve a gutter (`Reserved`).
    #[must_use]
    pub const fn scrollbar_layout(mut self, layout: ScrollbarLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Controls track-click behavior (`Jump` to click or `Page` up/down).
    #[must_use]
    pub const fn track_click(mut self, behavior: TrackClickBehavior) -> Self {
        self.track_click = behavior;
        self
    }

    /// Tailwind-style shortcut: sets idle and hover scrollbar thickness in pixels.
    #[must_use]
    pub const fn scrollbar_w(mut self, idle: f32, hover: f32) -> Self {
        self.theme.thickness = idle;
        self.theme.hover_thickness = hover;
        self
    }

    /// Tailwind-style shortcut: sets the scrollbar thumb color.
    #[must_use]
    pub const fn scrollbar_thumb(mut self, color: Hsla) -> Self {
        self.theme.thumb_color = color;
        self
    }

    /// Tailwind-style shortcut: sets the scrollbar track background color.
    #[must_use]
    pub const fn scrollbar_track(mut self, color: Hsla) -> Self {
        self.theme.track_color = color;
        self
    }

    /// Tailwind-style shortcut: sets the scrollbar thumb border radius in pixels.
    #[must_use]
    pub const fn scrollbar_rounded(mut self, radius: f32) -> Self {
        self.theme.border_radius = radius;
        self
    }

    /// Tailwind-style shortcut: enables or disables auto-hide when idle.
    #[must_use]
    pub const fn scrollbar_auto_hide(mut self, auto_hide: bool) -> Self {
        self.theme.always_visible = !auto_hide;
        self
    }

    /// Tailwind-style shortcut: sets the margin between the thumb and container edge.
    #[must_use]
    pub const fn scrollbar_margin(mut self, margin: f32) -> Self {
        self.theme.margin_right = margin;
        self
    }

    /// Overrides the nested [`ScrollChaining`] mode for this container.
    #[must_use]
    pub const fn chaining(mut self, chaining: ScrollChaining) -> Self {
        self.chaining = Some(chaining);
        self
    }
}

impl Styled for ScrollArea {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for ScrollArea {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ScrollArea {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        if let Some(chaining) = self.chaining {
            let mut inner = self.handle.inner.borrow_mut();
            inner.state.set_chaining(chaining);
            inner.state_x.set_chaining(chaining);
        }

        let axis = self.axis;
        let snap = self.handle.sync_and_tick(self.smooth, axis, window);
        let gpui_handle = self.handle.gpui_handle();
        let theme = self.theme;
        let smooth = self.smooth;

        let wheel_handle = self.handle.clone();
        let key_handle = self.handle.clone();
        let move_handle = self.handle.clone();
        let up_handle = self.handle.clone();
        let up_out_handle = self.handle.clone();

        let mut outer = div();
        *outer.style() = self.style;
        let mut outer = outer.relative().overflow_hidden().min_h_0().min_w_0();

        if let Some(focus) = self.focus_handle {
            let focus_for_key = focus.clone();
            outer = outer
                .track_focus(&focus)
                .on_key_down(move |event, window, cx| {
                    if handle_area_key(&key_handle, axis, &focus_for_key, event, window) {
                        cx.stop_propagation();
                    }
                });
        }

        let track_id = (self.id.clone(), "track");
        let track_x_id = (self.id.clone(), "track-x");

        // For Horizontal/Both axes, making `content_interceptor` a `flex_shrink_0()` flex child
        // inside a `flex_row` viewport lets wide children expand past 100% so GPUI computes a
        // non-zero `max_offset().width`; `min_h_full()` keeps empty space catching wheel events.
        let content_interceptor = (if axis.allows_x() {
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .min_w_full()
                .min_h_full()
        } else {
            div().w_full().min_h_full()
        })
        .on_scroll_wheel(move |event, window, cx| {
            if handle_area_wheel(&wheel_handle, axis, smooth, event, window) {
                cx.stop_propagation();
            }
        })
        .children(self.children);

        let show_y = self.overlay_scrollbar && axis.allows_y() && snap.y.geom.is_scrollable();
        let show_x = self.overlay_scrollbar && axis.allows_x() && snap.x.geom.is_scrollable();
        let corner_gap = if show_y && show_x {
            theme.track_hit_width
        } else {
            0.0
        };
        self.handle.inner.borrow_mut().corner_gap = corner_gap;

        let mut inner_viewport = div().id(self.id).size_full().track_scroll(&gpui_handle);
        if self.layout == ScrollbarLayout::Reserved {
            if show_y {
                inner_viewport = inner_viewport.pr(px(theme.track_hit_width));
            }
            if show_x {
                inner_viewport = inner_viewport.pb(px(theme.track_hit_width));
            }
        }
        inner_viewport = match axis {
            ScrollAxis::Vertical => inner_viewport.overflow_y_scroll(),
            ScrollAxis::Horizontal => inner_viewport
                .flex()
                .flex_row()
                .items_start()
                .overflow_x_scroll(),
            ScrollAxis::Both => inner_viewport
                .flex()
                .flex_row()
                .items_start()
                .overflow_scroll(),
        };
        let inner_viewport = inner_viewport.child(content_interceptor);

        let mut wrapper = outer
            .on_mouse_move(move |event, window, _cx| {
                handle_drag_move(&move_handle, event, window);
            })
            .on_mouse_up(MouseButton::Left, move |_event, window, _cx| {
                handle_drag_end(&up_handle, window);
            })
            .on_mouse_up_out(MouseButton::Left, move |_event, window, _cx| {
                handle_drag_end(&up_out_handle, window);
            })
            .child(inner_viewport);

        if self.scroll_shadows && axis.allows_y() && snap.y.geom.is_scrollable() {
            wrapper =
                attach_area_shadows(wrapper, &self.handle, self.shadow_height, self.shadow_color);
        }

        if show_y {
            wrapper = wrapper.child(build_scrollbar_track(
                track_id,
                &self.handle,
                snap.y,
                theme,
                self.track_click,
                corner_gap,
            ));
        }
        if show_x {
            wrapper = wrapper.child(build_horizontal_track(
                track_x_id,
                &self.handle,
                snap.x,
                theme,
                self.track_click,
                corner_gap,
            ));
        }

        wrapper
    }
}

fn attach_area_shadows(
    mut wrapper: gpui::Div,
    handle: &ScrollAreaHandle,
    shadow_height: f32,
    shadow_color: Hsla,
) -> gpui::Div {
    let offset = handle.offset();
    let dist_bottom = handle.distance_from_bottom();
    let h = shadow_height.max(1.0);
    if offset > 0.5 {
        let top_alpha = (offset / h).clamp(0.0, 1.0);
        wrapper = wrapper.child(build_edge_shadow(true, h, shadow_color, top_alpha));
    }
    if dist_bottom > 0.5 {
        let bottom_alpha = (dist_bottom / h).clamp(0.0, 1.0);
        wrapper = wrapper.child(build_edge_shadow(false, h, shadow_color, bottom_alpha));
    }
    wrapper
}

#[inline]
pub(crate) fn wheel_delta_is_nonzero(delta: WheelDelta) -> bool {
    match delta {
        WheelDelta::Lines(v) | WheelDelta::Pixels(v) => v.is_finite() && v.abs() > f32::EPSILON,
    }
}

fn handle_area_wheel(
    handle: &ScrollAreaHandle,
    axis: ScrollAxis,
    smooth: bool,
    event: &gpui::ScrollWheelEvent,
    window: &mut Window,
) -> bool {
    let shift = event.modifiers.shift;
    let mut inner = handle.inner.borrow_mut();

    // Immediately cancel residual momentum when the user rests fingers on a trackpad.
    if matches!(event.touch_phase, gpui::TouchPhase::Started) {
        inner.state.settle_scroll();
        inner.state_x.settle_scroll();
        window.refresh();
    }

    let mut consumed = false;
    let mut any_input = false;

    if axis.allows_x() {
        let dx = from_gpui_scroll_delta_x(event.delta, shift);
        if wheel_delta_is_nonzero(dx) {
            any_input = true;
            let leftover_x = inner.state_x.on_wheel(dx);
            if !smooth {
                inner.state_x.settle_scroll();
            }
            if leftover_x.abs() < f32::EPSILON {
                consumed = true;
            }
        }
    }
    if axis.allows_y() && !(shift && axis.allows_x()) {
        let dy = from_gpui_scroll_delta_y(event.delta);
        if wheel_delta_is_nonzero(dy) {
            any_input = true;
            let leftover_y = inner.state.on_wheel(dy);
            if !smooth {
                inner.state.settle_scroll();
            }
            if leftover_y.abs() < f32::EPSILON {
                consumed = true;
            }
        }
    }

    if any_input && consumed {
        inner.last_tick = Some(Instant::now());
        let x = inner.state_x.offset();
        let y = inner.state.offset();
        inner.gpui_handle.set_offset(point(px(-x), px(-y)));
        window.refresh();
    }
    consumed
}

fn handle_area_key(
    handle: &ScrollAreaHandle,
    axis: ScrollAxis,
    focus: &FocusHandle,
    event: &gpui::KeyDownEvent,
    window: &mut Window,
) -> bool {
    let mods = &event.keystroke.modifiers;
    if mods.control || mods.alt || mods.platform {
        return false;
    }
    let key = event.keystroke.key.as_str();
    if key == "space" && !focus.is_focused(window) {
        return false;
    }
    let mut inner = handle.inner.borrow_mut();
    let vh = f32::from(inner.gpui_handle.bounds().size.height).max(400.0);
    match key {
        "up" if axis.allows_y() => {
            inner.state.on_wheel(WheelDelta::Lines(-1.0));
        }
        "down" if axis.allows_y() => {
            inner.state.on_wheel(WheelDelta::Lines(1.0));
        }
        "left" if axis.allows_x() => {
            inner.state_x.on_wheel(WheelDelta::Lines(-1.0));
        }
        "right" if axis.allows_x() => {
            inner.state_x.on_wheel(WheelDelta::Lines(1.0));
        }
        "pageup" if axis.allows_y() => {
            let target = inner.state.offset() - vh * 0.85;
            inner.state.scroll_to(target);
        }
        "pagedown" | "space" if axis.allows_y() => {
            let target = inner.state.offset() + vh * 0.85;
            inner.state.scroll_to(target);
        }
        "home" if axis.allows_y() => inner.state.scroll_to(0.0),
        "end" if axis.allows_y() => {
            let max = inner.state.scrollbar_geometry().max_offset;
            inner.state.scroll_to(max);
        }
        _ => return false,
    }
    inner.last_tick = Some(Instant::now());
    window.refresh();
    true
}

#[inline]
pub(crate) fn geometry_with_corner_gap(
    geom: ScrollbarGeometry,
    offset: f32,
    corner_gap: f32,
    style: &ScrollbarStyle,
) -> ScrollbarGeometry {
    if corner_gap <= 0.0 || !geom.is_scrollable() {
        return geom;
    }
    let effective_vp = (geom.track_length - corner_gap).max(0.0);
    ScrollbarGeometry::compute(offset, effective_vp, effective_vp + geom.max_offset, style)
}

fn handle_drag_move(handle: &ScrollAreaHandle, event: &gpui::MouseMoveEvent, window: &mut Window) {
    let mut inner = handle.inner.borrow_mut();
    if !inner.y_track.dragging && !inner.x_track.dragging {
        return;
    }
    if event.pressed_button != Some(MouseButton::Left) {
        if inner.y_track.dragging {
            inner.y_track.dragging = false;
            inner.state.visibility_mut().set_dragging(false);
        }
        if inner.x_track.dragging {
            inner.x_track.dragging = false;
            inner.state_x.visibility_mut().set_dragging(false);
        }
        inner.last_tick = Some(Instant::now());
        window.refresh();
        return;
    }
    let pointer_x = f32::from(event.position.x);
    let pointer_y = f32::from(event.position.y);
    let gap = inner.corner_gap;
    if inner.y_track.dragging {
        let dy = pointer_y - inner.y_track.drag_start_pos;
        let style = inner.state.scrollbar_style();
        let geom = geometry_with_corner_gap(
            inner.state.scrollbar_geometry(),
            inner.state.offset(),
            gap,
            &style,
        );
        let target = (inner.y_track.drag_start_offset + geom.scroll_delta_for_drag(dy))
            .clamp(0.0, geom.max_offset);
        inner.state.jump_to(target);
    }
    if inner.x_track.dragging {
        let dx = pointer_x - inner.x_track.drag_start_pos;
        let style = inner.state_x.scrollbar_style();
        let geom = geometry_with_corner_gap(
            inner.state_x.scrollbar_geometry(),
            inner.state_x.offset(),
            gap,
            &style,
        );
        let target = (inner.x_track.drag_start_offset + geom.scroll_delta_for_drag(dx))
            .clamp(0.0, geom.max_offset);
        inner.state_x.jump_to(target);
    }
    let x = inner.state_x.offset();
    let y = inner.state.offset();
    inner.gpui_handle.set_offset(point(px(-x), px(-y)));
    window.refresh();
}

fn handle_drag_end(handle: &ScrollAreaHandle, window: &mut Window) {
    let mut inner = handle.inner.borrow_mut();
    let mut changed = false;
    if inner.y_track.dragging {
        inner.y_track.dragging = false;
        inner.state.visibility_mut().set_dragging(false);
        changed = true;
    }
    if inner.x_track.dragging {
        inner.x_track.dragging = false;
        inner.state_x.visibility_mut().set_dragging(false);
        changed = true;
    }
    if changed {
        inner.last_tick = Some(Instant::now());
        window.refresh();
    }
}

fn build_horizontal_track(
    track_id: (ElementId, &'static str),
    handle: &ScrollAreaHandle,
    snap: AxisSnapshot,
    theme: ScrollbarTheme,
    track_click: TrackClickBehavior,
    corner_gap: f32,
) -> impl IntoElement {
    let effective_opacity = if theme.always_visible {
        1.0
    } else {
        snap.opacity
    };
    let active = snap.track.hovered || snap.track.dragging;
    let thumb_h =
        theme.thickness + (theme.hover_thickness - theme.thickness) * snap.track.hover_progress;
    let mut thumb_color = if snap.track.dragging {
        theme.thumb_drag_color
    } else if snap.track.hovered {
        theme.thumb_hover_color
    } else {
        theme.thumb_color
    };
    thumb_color.a *= effective_opacity;

    let mut track_color = if active {
        theme.track_hover_color
    } else {
        theme.track_color
    };
    track_color.a *= effective_opacity;

    let hover_handle = handle.clone();
    let down_handle = handle.clone();
    let style_x = handle.inner.borrow().state_x.scrollbar_style();
    let render_geom = geometry_with_corner_gap(snap.geom, handle.offset_x(), corner_gap, &style_x);

    div()
        .id(track_id)
        .absolute()
        .left_0()
        .right(px(corner_gap))
        .bottom_0()
        .h(px(theme.track_hit_width))
        .bg(track_color)
        .on_hover(move |is_hovered, window, _cx| {
            let mut inner = hover_handle.inner.borrow_mut();
            inner.x_track.hovered = *is_hovered;
            inner.state_x.visibility_mut().set_hovered(*is_hovered);
            inner.last_tick = Some(Instant::now());
            window.refresh();
        })
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            let mut inner = down_handle.inner.borrow_mut();
            let visible = theme.always_visible
                || inner.x_track.hovered
                || inner.state_x.scrollbar_opacity() > 0.05;
            if !visible {
                return;
            }
            cx.stop_propagation();
            let bounds = inner.gpui_handle.bounds();
            let local_x = f32::from(event.position.x - bounds.origin.x);
            let style_x = inner.state_x.scrollbar_style();
            let geom = geometry_with_corner_gap(
                inner.state_x.scrollbar_geometry(),
                inner.state_x.offset(),
                inner.corner_gap,
                &style_x,
            );
            let on_thumb =
                local_x >= geom.thumb_start && local_x <= geom.thumb_start + geom.thumb_length;
            if !on_thumb {
                let target = compute_track_click_target(
                    local_x,
                    inner.state_x.offset(),
                    f32::from(bounds.size.width),
                    geom,
                    track_click,
                );
                if track_click == TrackClickBehavior::Page {
                    inner.state_x.scroll_to(target);
                } else {
                    inner.state_x.jump_to(target);
                    let x = inner.state_x.offset();
                    let y = inner.state.offset();
                    inner.gpui_handle.set_offset(point(px(-x), px(-y)));
                }
            }
            if on_thumb || track_click == TrackClickBehavior::Jump {
                inner.x_track.dragging = true;
                inner.x_track.drag_start_pos = f32::from(event.position.x);
                inner.x_track.drag_start_offset = inner.state_x.offset();
                inner.state_x.visibility_mut().set_dragging(true);
            }
            inner.last_tick = Some(Instant::now());
            window.refresh();
        })
        .child(
            div()
                .absolute()
                .left(px(render_geom.thumb_start))
                .bottom(px(theme.margin_right))
                .w(px(render_geom.thumb_length))
                .h(px(thumb_h))
                .rounded(px(theme.border_radius))
                .bg(thumb_color),
        )
}

pub(crate) fn build_edge_shadow(
    top: bool,
    height: f32,
    mut color: Hsla,
    factor: f32,
) -> impl IntoElement {
    color.a *= factor;
    let transparent = hsla(color.h, color.s, color.l, 0.0);
    let gradient = if top {
        linear_gradient(
            180.0,
            linear_color_stop(color, 0.0),
            linear_color_stop(transparent, 1.0),
        )
    } else {
        linear_gradient(
            0.0,
            linear_color_stop(color, 0.0),
            linear_color_stop(transparent, 1.0),
        )
    };

    let base = div()
        .absolute()
        .left_0()
        .right_0()
        .h(px(height))
        .bg(gradient);
    if top { base.top_0() } else { base.bottom_0() }
}

fn build_scrollbar_track(
    track_id: (ElementId, &'static str),
    handle: &ScrollAreaHandle,
    snap: AxisSnapshot,
    theme: ScrollbarTheme,
    track_click: TrackClickBehavior,
    corner_gap: f32,
) -> impl IntoElement {
    let effective_opacity = if theme.always_visible {
        1.0
    } else {
        snap.opacity
    };

    let active = snap.track.hovered || snap.track.dragging;
    let thumb_w =
        theme.thickness + (theme.hover_thickness - theme.thickness) * snap.track.hover_progress;

    let mut thumb_color = if snap.track.dragging {
        theme.thumb_drag_color
    } else if snap.track.hovered {
        theme.thumb_hover_color
    } else {
        theme.thumb_color
    };
    thumb_color.a *= effective_opacity;

    let mut track_color = if active {
        theme.track_hover_color
    } else {
        theme.track_color
    };
    track_color.a *= effective_opacity;

    let hover_handle = handle.clone();
    let down_handle = handle.clone();
    let style_y = handle.inner.borrow().state.scrollbar_style();
    let render_geom = geometry_with_corner_gap(snap.geom, handle.offset(), corner_gap, &style_y);

    div()
        .id(track_id)
        .absolute()
        .top_0()
        .right_0()
        .bottom(px(corner_gap))
        .w(px(theme.track_hit_width))
        .bg(track_color)
        .on_hover(move |is_hovered, window, _cx| {
            let mut inner = hover_handle.inner.borrow_mut();
            inner.y_track.hovered = *is_hovered;
            inner.state.visibility_mut().set_hovered(*is_hovered);
            inner.last_tick = Some(Instant::now());
            window.refresh();
        })
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            let mut inner = down_handle.inner.borrow_mut();
            let visible = theme.always_visible
                || inner.y_track.hovered
                || inner.state.scrollbar_opacity() > 0.05;
            if !visible {
                return;
            }
            cx.stop_propagation();
            let bounds = inner.gpui_handle.bounds();
            let local_y = f32::from(event.position.y - bounds.origin.y);
            let style_y = inner.state.scrollbar_style();
            let geom = geometry_with_corner_gap(
                inner.state.scrollbar_geometry(),
                inner.state.offset(),
                inner.corner_gap,
                &style_y,
            );

            let on_thumb =
                local_y >= geom.thumb_start && local_y <= geom.thumb_start + geom.thumb_length;

            if !on_thumb {
                let target = compute_track_click_target(
                    local_y,
                    inner.state.offset(),
                    f32::from(bounds.size.height),
                    geom,
                    track_click,
                );
                if track_click == TrackClickBehavior::Page {
                    inner.state.scroll_to(target);
                } else {
                    inner.state.jump_to(target);
                    let x = inner.state_x.offset();
                    let y = inner.state.offset();
                    inner.gpui_handle.set_offset(point(px(-x), px(-y)));
                }
            }

            if on_thumb || track_click == TrackClickBehavior::Jump {
                inner.y_track.dragging = true;
                inner.y_track.drag_start_pos = f32::from(event.position.y);
                inner.y_track.drag_start_offset = inner.state.offset();
                inner.state.visibility_mut().set_dragging(true);
            }
            inner.last_tick = Some(Instant::now());
            window.refresh();
        })
        .child(
            div()
                .absolute()
                .top(px(render_geom.thumb_start))
                .right(px(theme.margin_right))
                .w(px(thumb_w))
                .h(px(render_geom.thumb_length))
                .rounded(px(theme.border_radius))
                .bg(thumb_color),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::ScrollRange;

    #[test]
    fn scroll_area_handle_horizontal_api_tracks_bounds_and_navigation() {
        let handle = ScrollAreaHandle::new();
        handle
            .inner
            .borrow_mut()
            .state_x
            .update_bounds(400.0, 2_400.0);

        assert!((handle.max_offset_x() - 2_000.0).abs() < 1e-3);
        assert!(handle.is_at_left());
        assert!(!handle.is_at_right());
        assert!((handle.distance_from_right() - 2_000.0).abs() < 1e-3);
        assert!(handle.progress_x().abs() < 1e-5);

        handle.jump_to_x(1_000.0);
        assert!((handle.offset_x() - 1_000.0).abs() < 1e-3);
        assert!(!handle.is_at_left());
        assert!(!handle.is_at_right());
        assert!((handle.progress_x() - 0.5).abs() < 1e-4);
        assert!(
            (handle
                .timeline_x()
                .progress(&ScrollRange::Percent(0.0..1.0))
                - 0.5)
                .abs()
                < 1e-4
        );

        handle.scroll_to_right();
        while handle.inner.borrow_mut().state_x.tick(1.0 / 120.0) {}
        assert!(handle.is_at_right());
        assert!((handle.offset_x() - 2_000.0).abs() < 1e-2);

        handle.scroll_to_left();
        while handle.inner.borrow_mut().state_x.tick(1.0 / 120.0) {}
        assert!(handle.is_at_left());
        assert!(handle.offset_x().abs() < 1e-2);
    }
}
