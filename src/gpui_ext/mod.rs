//! GPUI integration: `ScrollArea`, `ScrollAreaHandle`, and customizable `ScrollbarTheme`.
//!
//! Enabled by default via the `gpui` Cargo feature.

mod shared;
mod theme;
mod tracks;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, ElementId, FocusHandle, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, RenderOnce, ScrollHandle, StatefulInteractiveElement, StyleRefinement, Styled,
    Window, div, hsla, point, px,
};

pub(crate) use shared::{
    HOVER_TRANSITION_SECS, MAX_FRAME_DT_SECS, MIN_INTERACTIVE_OPACITY, MIN_VISIBLE_OPACITY,
    PAGE_STEP_RATIO, PageHoldState, TrackRenderConfig, attach_vertical_shadows,
    build_window_drag_capture, compute_track_click_target, geometry_with_corner_gap,
    impl_scrollbar_builders, latch_note_pointer_move, latch_should_handle, next_latch_id,
    page_hold_should_continue, render_thumb_element, resolve_scrollbar_visuals,
    schedule_auto_hide_timer, snap_to_physical_px, spawn_page_hold_repeat, step_hover,
    wake_frame_clock, wheel_delta_is_nonzero,
};
pub use theme::{
    ScrollAxis, ScrollbarLayout, ScrollbarTheme, ThumbRenderState, ThumbRenderer,
    TrackClickBehavior, from_gpui_scroll_delta_x, from_gpui_scroll_delta_y,
};

use crate::physics::{SmoothScrollConfig, WheelDelta};
use crate::scrollbar::{ScrollbarGeometry, ScrollbarStyle};
use crate::state::{EdgeThresholdTracker, ScrollChaining, ScrollState, StickToBottom};
use crate::timeline::ScrollTimeline;

#[derive(Debug, Default, Clone, Copy)]
pub(super) struct AxisTrackState {
    pub(super) hovered: bool,
    pub(super) dragging: bool,
    pub(super) hover_progress: f32,
    pub(super) drag_start_pos: f32,
    pub(super) drag_start_offset: f32,
}

#[derive(Debug, Clone, Copy)]
enum PendingScroll {
    ScrollTo(f32),
    JumpTo(f32),
    ScrollToBottom,
}

#[derive(Debug)]
pub(super) struct ScrollAreaInner {
    pub(super) gpui_handle: ScrollHandle,
    pub(super) state: ScrollState,
    pub(super) state_x: ScrollState,
    edge_tracker: EdgeThresholdTracker,
    pub(super) y_track: AxisTrackState,
    pub(super) x_track: AxisTrackState,
    has_measured: bool,
    pending_scroll_y: Option<PendingScroll>,
    pub(super) corner_gap: f32,
    pub(super) last_tick: Option<Instant>,
    latch_id: u64,
    fade_timer_active: Rc<Cell<bool>>,
    pub(super) page_hold: PageHoldState,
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
    pub(super) inner: Rc<RefCell<ScrollAreaInner>>,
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
                edge_tracker: EdgeThresholdTracker::new(),
                y_track: AxisTrackState::default(),
                x_track: AxisTrackState::default(),
                has_measured: false,
                pending_scroll_y: None,
                corner_gap: 0.0,
                last_tick: None,
                latch_id: next_latch_id(),
                fade_timer_active: Rc::new(Cell::new(false)),
                page_hold: PageHoldState::default(),
            })),
        }
    }

    /// Configures smooth scroll physics on both vertical and horizontal axes.
    #[must_use]
    pub fn with_physics(self, config: SmoothScrollConfig) -> Self {
        let mut inner = self.inner.borrow_mut();
        inner.state.set_physics(config);
        inner.state_x.set_physics(config);
        drop(inner);
        self
    }

    /// Configures scrollbar timing and minimum thumb geometry on both axes.
    #[must_use]
    pub fn with_scrollbar_style(self, style: ScrollbarStyle) -> Self {
        let mut inner = self.inner.borrow_mut();
        inner.state.set_scrollbar_style(style);
        inner.state_x.set_scrollbar_style(style);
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
        self.inner.borrow_mut().state.set_stick_to_bottom(stick);
        self
    }

    /// Enables or disables `prefers-reduced-motion` mode on both axes.
    #[must_use]
    pub fn with_reduced_motion(self, reduced: bool) -> Self {
        let mut inner = self.inner.borrow_mut();
        inner.state.set_reduced_motion(reduced);
        inner.state_x.set_reduced_motion(reduced);
        drop(inner);
        self
    }

    /// Enables or disables immediate `1:1` response for `WheelDelta::Pixels` trackpad gestures
    /// on both axes while keeping smooth interpolation for discrete wheel lines and `scroll_to`.
    #[must_use]
    pub fn with_direct_pixel_scroll(self, direct: bool) -> Self {
        let mut inner = self.inner.borrow_mut();
        inner.state.set_direct_pixel_scroll(direct);
        inner.state_x.set_direct_pixel_scroll(direct);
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

    /// Creates a [`ScrollTimeline`] snapshot bound to this handle's current offset and `max_offset`,
    /// automatically inheriting this handle's `reduced_motion` setting.
    #[must_use]
    pub fn timeline(&self) -> ScrollTimeline {
        let inner = self.inner.borrow();
        ScrollTimeline::new(
            inner.state.offset(),
            inner.state.scrollbar_geometry().max_offset,
        )
        .with_reduced_motion(inner.state.reduced_motion())
    }

    /// Smoothly animates to `offset_y` pixels from the top.
    ///
    /// Safe to call in `new()` before the first layout pass: the target is automatically
    /// applied once real viewport/content bounds are measured.
    pub fn scroll_to(&self, offset_y: f32) {
        let mut inner = self.inner.borrow_mut();
        let was_animating =
            inner.state.is_scroll_animating() || inner.state_x.is_scroll_animating();
        if inner.has_measured {
            inner.pending_scroll_y = None;
            inner.state.scroll_to(offset_y);
        } else {
            inner.pending_scroll_y = Some(PendingScroll::ScrollTo(offset_y));
        }
        wake_frame_clock(&mut inner.last_tick, was_animating);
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
        let was_animating =
            inner.state.is_scroll_animating() || inner.state_x.is_scroll_animating();
        if !inner.has_measured {
            inner.pending_scroll_y = Some(PendingScroll::ScrollToBottom);
            wake_frame_clock(&mut inner.last_tick, was_animating);
            return;
        }
        inner.pending_scroll_y = None;
        let max = inner.state.scrollbar_geometry().max_offset;
        inner.state.scroll_to(max);
        wake_frame_clock(&mut inner.last_tick, was_animating);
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
        let was_animating =
            inner.state.is_scroll_animating() || inner.state_x.is_scroll_animating();
        inner.state_x.scroll_to(offset_x);
        wake_frame_clock(&mut inner.last_tick, was_animating);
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

    // Single `RefCell::borrow_mut` frame-tick entry point combining bounds sync, physics,
    // hover interpolation, fade scheduling, and GPUI scroll offset writeback.
    #[allow(clippy::too_many_lines)]
    fn sync_and_tick(
        &self,
        smooth: bool,
        axis: ScrollAxis,
        always_visible: bool,
        window: &Window,
        cx: &App,
    ) -> TickSnapshot {
        let mut inner = self.inner.borrow_mut();
        let needs_layout_sync = sync_area_bounds(&mut inner);

        let now = Instant::now();
        let raw_dt_secs = inner
            .last_tick
            .map_or(1.0 / 120.0, |prev| (now - prev).as_secs_f32().max(0.0));
        let dt_secs = raw_dt_secs.min(MAX_FRAME_DT_SECS);

        if !smooth {
            inner.state.settle_scroll();
            inner.state_x.settle_scroll();
        }
        let _ = inner.state.tick_with_visibility_dt(dt_secs, raw_dt_secs);
        let _ = inner.state_x.tick_with_visibility_dt(dt_secs, raw_dt_secs);
        let vis_active_y = !always_visible && inner.state.scrollbar_opacity() > 0.0;
        let vis_active_x = !always_visible && inner.state_x.scrollbar_opacity() > 0.0;

        let hover_step = (dt_secs / HOVER_TRANSITION_SECS).clamp(0.0, 1.0);
        let active_y = inner.y_track.hovered || inner.y_track.dragging;
        let active_x = inner.x_track.hovered || inner.x_track.dragging;
        let still_animating_hover =
            step_hover(&mut inner.y_track.hover_progress, active_y, hover_step)
                | step_hover(&mut inner.x_track.hover_progress, active_x, hover_step);

        let scroll_animating =
            inner.state.is_scroll_animating() || inner.state_x.is_scroll_animating();
        let pending_y = (!always_visible && axis.allows_y())
            .then(|| inner.state.pending_fade_delay_ms())
            .flatten();
        let pending_x = (!always_visible && axis.allows_x())
            .then(|| inner.state_x.pending_fade_delay_ms())
            .flatten();
        let actively_fading = (vis_active_y && axis.allows_y() && pending_y.is_none() && !active_y)
            || (vis_active_x && axis.allows_x() && pending_x.is_none() && !active_x);

        if scroll_animating || still_animating_hover || needs_layout_sync || actively_fading {
            inner.last_tick = Some(now);
            window.request_animation_frame();
        } else if let Some(delay_ms) = match (pending_y, pending_x) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        } {
            inner.last_tick = Some(now);
            schedule_auto_hide_timer(delay_ms, &inner.fade_timer_active, window, cx);
        } else {
            inner.last_tick = None;
        }

        let scale = window.scale_factor().max(1.0);
        let snap_px = |v: f32| {
            if scroll_animating {
                v
            } else {
                snap_to_physical_px(v, scale)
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
                offset: inner.state.offset(),
                geom: inner.state.scrollbar_geometry(),
                style: inner.state.scrollbar_style(),
                opacity: inner.state.scrollbar_opacity(),
                track: inner.y_track,
            },
            x: AxisSnapshot {
                offset: inner.state_x.offset(),
                geom: inner.state_x.scrollbar_geometry(),
                style: inner.state_x.scrollbar_style(),
                opacity: inner.state_x.scrollbar_opacity(),
                track: inner.x_track,
            },
            gpui_handle: inner.gpui_handle.clone(),
            page_holding: inner.page_hold.active,
        }
    }
}

fn sync_area_bounds(inner: &mut ScrollAreaInner) -> bool {
    let bounds = inner.gpui_handle.bounds();
    let max_offset_size = inner.gpui_handle.max_offset();
    let viewport_h = f32::from(bounds.size.height).max(0.0);
    let viewport_w = f32::from(bounds.size.width).max(0.0);
    let max_y = f32::from(max_offset_size.height).max(0.0);
    let max_x = f32::from(max_offset_size.width).max(0.0);

    let prev_max = inner.state.scrollbar_geometry().max_offset;
    let prev_max_x = inner.state_x.scrollbar_geometry().max_offset;
    if viewport_h > 0.0 || viewport_w > 0.0 {
        inner.has_measured = true;
        if viewport_h > 0.0 {
            inner.state.update_bounds(viewport_h, viewport_h + max_y);
        }
        if viewport_w > 0.0 {
            inner.state_x.update_bounds(viewport_w, viewport_w + max_x);
        }
        apply_pending_scroll_y(inner);
        (inner.state.scrollbar_geometry().max_offset - prev_max).abs() > 0.5
            || (inner.state_x.scrollbar_geometry().max_offset - prev_max_x).abs() > 0.5
    } else if !inner.has_measured {
        // Wait a single frame for initial layout measurement, then stay idle if 0x0 (minimized).
        inner.has_measured = true;
        true
    } else {
        false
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

#[derive(Clone, Copy)]
pub(super) struct AxisSnapshot {
    pub(super) offset: f32,
    pub(super) geom: ScrollbarGeometry,
    pub(super) style: ScrollbarStyle,
    pub(super) opacity: f32,
    pub(super) track: AxisTrackState,
}

#[derive(Clone)]
struct TickSnapshot {
    y: AxisSnapshot,
    x: AxisSnapshot,
    gpui_handle: ScrollHandle,
    page_holding: bool,
}

type AreaEdgeCallback = Box<dyn FnOnce(&mut Window, &mut App)>;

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
    reduced_motion: Option<bool>,
    direct_pixel_scroll: Option<bool>,
    overlay_scrollbar: bool,
    layout: ScrollbarLayout,
    track_click: TrackClickBehavior,
    scroll_shadows: bool,
    shadow_color: Hsla,
    shadow_height: f32,
    theme: ScrollbarTheme,
    chaining: Option<ScrollChaining>,
    latching: Option<f64>,
    thumb_renderer: Option<ThumbRenderer>,
    focus_handle: Option<FocusHandle>,
    on_reach_start: Option<(f32, AreaEdgeCallback)>,
    on_reach_end: Option<(f32, AreaEdgeCallback)>,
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
            reduced_motion: None,
            direct_pixel_scroll: None,
            overlay_scrollbar: true,
            layout: ScrollbarLayout::Overlay,
            track_click: TrackClickBehavior::Jump,
            scroll_shadows: false,
            shadow_color: hsla(0.0, 0.0, 0.0, 0.55),
            shadow_height: 32.0,
            theme: ScrollbarTheme::default(),
            chaining: None,
            latching: None,
            thumb_renderer: None,
            focus_handle: None,
            on_reach_start: None,
            on_reach_end: None,
            style: StyleRefinement::default(),
            children: Vec::new(),
        }
    }

    /// Selects which scroll axes are active (`Vertical`, `Horizontal`, or `Both`).
    #[must_use]
    pub const fn axis(mut self, axis: ScrollAxis) -> Self {
        self.axis = axis;
        self
    }

    /// Attaches a [`FocusHandle`] enabling keyboard navigation (`ArrowUp`/`ArrowDown`,
    /// `ArrowLeft`/`ArrowRight`, `PageUp`/`PageDown`, `Home`/`End`, `Space`).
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

    /// Enables or disables `prefers-reduced-motion` mode (instant scroll jumps).
    #[must_use]
    pub const fn reduced_motion(mut self, reduced: bool) -> Self {
        self.reduced_motion = Some(reduced);
        self
    }

    /// Enables or disables immediate `1:1` response for `WheelDelta::Pixels` trackpad gestures
    /// while keeping smooth interpolation for discrete wheel lines and programmatic `scroll_to`.
    #[must_use]
    pub const fn direct_pixel_scroll(mut self, direct: bool) -> Self {
        self.direct_pixel_scroll = Some(direct);
        self
    }

    /// Registers an infinite-scroll callback invoked on the next frame whenever the
    /// user scrolls within `threshold_px` pixels of the top (`0.0`).
    #[must_use]
    pub fn on_reach_start(
        mut self,
        threshold_px: f32,
        callback: impl FnOnce(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_reach_start = Some((threshold_px, Box::new(callback)));
        self
    }

    /// Registers an infinite-scroll callback invoked on the next frame whenever the
    /// user scrolls within `threshold_px` pixels of the bottom (`max_offset`).
    #[must_use]
    pub fn on_reach_end(
        mut self,
        threshold_px: f32,
        callback: impl FnOnce(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_reach_end = Some((threshold_px, Box::new(callback)));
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

    impl_scrollbar_builders!();

    /// Overrides the nested [`ScrollChaining`] mode for this container.
    #[must_use]
    pub const fn chaining(mut self, chaining: ScrollChaining) -> Self {
        self.chaining = Some(chaining);
        self
    }

    /// Enables or disables Safari/macOS-style gesture scroll latching (default: `false`).
    ///
    /// When enabled, continuous wheel bursts remain locked to the starting container until
    /// `latching_timeout_ms` (default `200ms`) elapses or the pointer moves intentionally.
    #[must_use]
    pub const fn latching(mut self, enabled: bool) -> Self {
        self.latching = if enabled {
            Some(match self.latching {
                Some(ms) => ms,
                None => 200.0,
            })
        } else {
            None
        };
        self
    }

    /// Sets the idle timeout in milliseconds for gesture scroll latching and enables it.
    #[must_use]
    pub const fn latching_timeout_ms(mut self, timeout_ms: f64) -> Self {
        self.latching = Some(timeout_ms);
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
    // GPUI RenderOnce element assembly: wires viewport, event handlers, shadows, and dual tracks.
    #[allow(clippy::too_many_lines)]
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let effective_smooth = {
            let mut inner = self.handle.inner.borrow_mut();
            if let Some(chaining) = self.chaining {
                inner.state.set_chaining(chaining);
                inner.state_x.set_chaining(chaining);
            }
            if let Some(reduced) = self.reduced_motion {
                inner.state.set_reduced_motion(reduced);
                inner.state_x.set_reduced_motion(reduced);
            }
            if let Some(direct) = self.direct_pixel_scroll {
                inner.state.set_direct_pixel_scroll(direct);
                inner.state_x.set_direct_pixel_scroll(direct);
            }
            self.smooth && !inner.state.reduced_motion()
        };
        let axis = self.axis;
        let snap = self.handle.sync_and_tick(
            effective_smooth,
            axis,
            self.theme.always_visible,
            window,
            cx,
        );
        let gpui_handle = snap.gpui_handle;
        let theme = self.theme;
        let smooth = effective_smooth;

        if (self.on_reach_start.is_some() || self.on_reach_end.is_some())
            && axis.allows_y()
            && snap.y.geom.is_scrollable()
        {
            dispatch_area_edges(
                &self.handle,
                snap.y.offset,
                snap.y.geom.max_offset,
                self.on_reach_start,
                self.on_reach_end,
                window,
            );
        }

        let wheel_handle = self.handle.clone();
        let mut outer = div();
        *outer.style() = self.style;
        let mut outer = outer.relative().overflow_hidden().min_h_0().min_w_0();

        if let Some(focus) = self.focus_handle {
            let key_handle = self.handle.clone();
            let focus_for_key = focus.clone();
            outer = outer
                .track_focus(&focus)
                .on_key_down(move |event, window, cx| {
                    if handle_area_key(&key_handle, axis, smooth, &focus_for_key, event, window) {
                        cx.stop_propagation();
                    }
                });
        }

        let track_id = (self.id.clone(), "track");
        let track_x_id = (self.id.clone(), "track-x");
        let latching = self.latching;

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
            if handle_area_wheel(&wheel_handle, axis, smooth, latching, event, window) {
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

        let up_fast_handle = self.handle.clone();
        let mut wrapper = outer
            .on_mouse_up(MouseButton::Left, move |_event, window, _cx| {
                handle_drag_end(&up_fast_handle, window);
            })
            .child(inner_viewport);
        if latching.is_some() {
            wrapper = wrapper.on_mouse_move(|event, window, _cx| {
                latch_note_pointer_move(
                    window.window_handle().window_id(),
                    (f32::from(event.position.x), f32::from(event.position.y)),
                );
            });
        }
        if snap.y.track.dragging || snap.x.track.dragging || snap.page_holding {
            let move_handle = self.handle.clone();
            let up_handle = self.handle.clone();
            wrapper = wrapper.child(build_window_drag_capture(
                move |event, window| handle_drag_move(&move_handle, event, window),
                move |window| handle_drag_end(&up_handle, window),
            ));
        }

        if self.scroll_shadows && axis.allows_y() && snap.y.geom.is_scrollable() {
            let dist_bottom = (snap.y.geom.max_offset - snap.y.offset).max(0.0);
            wrapper = attach_vertical_shadows(
                wrapper,
                snap.y.offset,
                dist_bottom,
                self.shadow_height,
                self.shadow_color,
            );
        }

        let track_cfg = TrackRenderConfig {
            theme,
            track_click: self.track_click,
            corner_gap,
            scale_factor: window.scale_factor().max(1.0),
            thumb_renderer: self.thumb_renderer.as_ref(),
        };
        if show_y {
            wrapper = wrapper.child(tracks::build_area_track(
                true,
                track_id,
                &self.handle,
                snap.y,
                track_cfg,
            ));
        }
        if show_x {
            wrapper = wrapper.child(tracks::build_area_track(
                false,
                track_x_id,
                &self.handle,
                snap.x,
                track_cfg,
            ));
        }

        wrapper
    }
}

fn dispatch_area_edges(
    handle: &ScrollAreaHandle,
    offset: f32,
    max_offset: f32,
    on_reach_start: Option<(f32, AreaEdgeCallback)>,
    on_reach_end: Option<(f32, AreaEdgeCallback)>,
    window: &Window,
) {
    let dist_bottom = (max_offset - offset).max(0.0);
    let mut inner = handle.inner.borrow_mut();
    if let Some((threshold, cb)) = on_reach_start
        && inner
            .edge_tracker
            .check_start(offset, max_offset, threshold)
    {
        window.on_next_frame(cb);
    }
    if let Some((threshold, cb)) = on_reach_end
        && inner
            .edge_tracker
            .check_end(dist_bottom, max_offset, threshold)
    {
        window.on_next_frame(cb);
    }
}

fn handle_area_wheel(
    handle: &ScrollAreaHandle,
    axis: ScrollAxis,
    smooth: bool,
    latching: Option<f64>,
    event: &gpui::ScrollWheelEvent,
    window: &mut Window,
) -> bool {
    let shift = event.modifiers.shift;
    let mut inner = handle.inner.borrow_mut();

    if let Some(timeout_ms) = latching
        && !latch_should_handle(
            window.window_handle().window_id(),
            inner.latch_id,
            timeout_ms,
            (f32::from(event.position.x), f32::from(event.position.y)),
        )
    {
        return false;
    }

    // Immediately cancel residual momentum when the user rests fingers on a trackpad.
    if matches!(event.touch_phase, gpui::TouchPhase::Started) {
        inner.state.settle_scroll();
        inner.state_x.settle_scroll();
        window.refresh();
    }

    let was_animating = inner.state.is_scroll_animating() || inner.state_x.is_scroll_animating();
    let mut consumed = false;
    let mut any_input = false;

    if axis.allows_x() {
        let dx = from_gpui_scroll_delta_x(event.delta, shift);
        if wheel_delta_is_nonzero(dx) {
            any_input = true;
            let prev_target_x = inner.state_x.target();
            let leftover_x = inner.state_x.on_wheel(dx);
            if !smooth {
                inner.state_x.settle_scroll();
            }
            let moved_x = (inner.state_x.target() - prev_target_x).abs() > f32::EPSILON
                || inner.state_x.is_scroll_animating();
            if moved_x || leftover_x.abs() < f32::EPSILON {
                consumed = true;
            }
        }
    }
    if axis.allows_y() && !(shift && axis.allows_x()) {
        let dy = from_gpui_scroll_delta_y(event.delta);
        if wheel_delta_is_nonzero(dy) {
            any_input = true;
            let prev_target_y = inner.state.target();
            let leftover_y = inner.state.on_wheel(dy);
            if !smooth {
                inner.state.settle_scroll();
            }
            let moved_y = (inner.state.target() - prev_target_y).abs() > f32::EPSILON
                || inner.state.is_scroll_animating();
            if moved_y || leftover_y.abs() < f32::EPSILON {
                consumed = true;
            }
        }
    }

    if any_input && consumed {
        wake_frame_clock(&mut inner.last_tick, was_animating);
        if !smooth {
            let x = inner.state_x.offset();
            let y = inner.state.offset();
            inner.gpui_handle.set_offset(point(px(-x), px(-y)));
        }
        window.refresh();
    }
    consumed
}

fn handle_area_key(
    handle: &ScrollAreaHandle,
    axis: ScrollAxis,
    smooth: bool,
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
    let was_animating = inner.state.is_scroll_animating() || inner.state_x.is_scroll_animating();
    let prev_target_y = inner.state.target();
    let prev_target_x = inner.state_x.target();
    let vh = f32::from(inner.gpui_handle.bounds().size.height).max(400.0);
    let go_y = |state: &mut ScrollState, target: f32| {
        if smooth {
            state.scroll_to(target);
        } else {
            state.jump_to(target);
        }
    };
    match key {
        "up" if axis.allows_y() => {
            inner.state.on_wheel(WheelDelta::Lines(-1.0));
            if !smooth {
                inner.state.settle_scroll();
            }
        }
        "down" if axis.allows_y() => {
            inner.state.on_wheel(WheelDelta::Lines(1.0));
            if !smooth {
                inner.state.settle_scroll();
            }
        }
        "left" if axis.allows_x() => {
            inner.state_x.on_wheel(WheelDelta::Lines(-1.0));
            if !smooth {
                inner.state_x.settle_scroll();
            }
        }
        "right" if axis.allows_x() => {
            inner.state_x.on_wheel(WheelDelta::Lines(1.0));
            if !smooth {
                inner.state_x.settle_scroll();
            }
        }
        "pageup" if axis.allows_y() => {
            let target = inner.state.offset() - vh * PAGE_STEP_RATIO;
            go_y(&mut inner.state, target);
        }
        "space" if mods.shift && axis.allows_y() => {
            let target = inner.state.offset() - vh * PAGE_STEP_RATIO;
            go_y(&mut inner.state, target);
        }
        "pagedown" | "space" if axis.allows_y() => {
            let target = inner.state.offset() + vh * PAGE_STEP_RATIO;
            go_y(&mut inner.state, target);
        }
        "home" if axis.allows_y() => go_y(&mut inner.state, 0.0),
        "end" if axis.allows_y() => {
            let max = inner.state.scrollbar_geometry().max_offset;
            go_y(&mut inner.state, max);
        }
        _ => return false,
    }
    let moved = (inner.state.target() - prev_target_y).abs() > f32::EPSILON
        || (inner.state_x.target() - prev_target_x).abs() > f32::EPSILON;
    let contains = inner.state.chaining() == ScrollChaining::Contain;
    if !moved && !contains {
        return false;
    }
    if !smooth {
        let x = inner.state_x.offset();
        let y = inner.state.offset();
        inner.gpui_handle.set_offset(point(px(-x), px(-y)));
    }
    if moved {
        wake_frame_clock(&mut inner.last_tick, was_animating);
        window.refresh();
    }
    true
}

fn handle_drag_move(handle: &ScrollAreaHandle, event: &gpui::MouseMoveEvent, window: &mut Window) {
    let mut inner = handle.inner.borrow_mut();
    if !inner.y_track.dragging && !inner.x_track.dragging && !inner.page_hold.active {
        return;
    }
    if event.pressed_button != Some(MouseButton::Left) {
        if cancel_area_drag(&mut inner) {
            inner.last_tick = Some(Instant::now());
            window.refresh();
        }
        return;
    }
    let pointer_x = f32::from(event.position.x);
    let pointer_y = f32::from(event.position.y);
    if inner.page_hold.active {
        inner.page_hold.pointer_pos = if inner.page_hold.is_vertical {
            pointer_y
        } else {
            pointer_x
        };
    }
    if !inner.y_track.dragging && !inner.x_track.dragging {
        return;
    }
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

fn cancel_area_drag(inner: &mut ScrollAreaInner) -> bool {
    let page_cancelled = inner.page_hold.cancel();
    let y_cancelled = std::mem::take(&mut inner.y_track.dragging);
    if y_cancelled {
        inner.state.visibility_mut().set_dragging(false);
    }
    let x_cancelled = std::mem::take(&mut inner.x_track.dragging);
    if x_cancelled {
        inner.state_x.visibility_mut().set_dragging(false);
    }
    page_cancelled || y_cancelled || x_cancelled
}

fn handle_drag_end(handle: &ScrollAreaHandle, window: &mut Window) {
    let mut inner = handle.inner.borrow_mut();
    if cancel_area_drag(&mut inner) {
        inner.last_tick = Some(Instant::now());
        window.refresh();
    }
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

    #[test]
    fn page_hold_stops_once_thumb_reaches_pointer_without_overshoot() {
        let style = ScrollbarStyle::default();
        let geom = ScrollbarGeometry::compute(0.0, 400.0, 2_000.0, &style);
        assert!(page_hold_should_continue(
            geom.thumb_start + geom.thumb_length + 40.0,
            geom,
            1.0
        ));
        assert!(!page_hold_should_continue(
            geom.thumb_start + geom.thumb_length * 0.5,
            geom,
            1.0
        ));
        assert!(!page_hold_should_continue(
            geom.thumb_start - 10.0,
            geom,
            1.0
        ));

        let geom_mid = ScrollbarGeometry::compute(1_000.0, 400.0, 2_000.0, &style);
        assert!(page_hold_should_continue(
            geom_mid.thumb_start - 20.0,
            geom_mid,
            -1.0
        ));
        assert!(!page_hold_should_continue(
            geom_mid.thumb_start + 5.0,
            geom_mid,
            -1.0
        ));
    }

    #[test]
    fn gpui_scroll_delta_adapters_invert_sign_and_map_shift_wheel() {
        let dy = from_gpui_scroll_delta_y(gpui::ScrollDelta::Lines(point(0.0, -3.0)));
        assert_eq!(dy, WheelDelta::Lines(3.0));

        let dx_shift = from_gpui_scroll_delta_x(gpui::ScrollDelta::Lines(point(0.0, -2.0)), true);
        assert_eq!(dx_shift, WheelDelta::Lines(2.0));

        let dx_plain = from_gpui_scroll_delta_x(gpui::ScrollDelta::Lines(point(0.0, -2.0)), false);
        assert_eq!(dx_plain, WheelDelta::Lines(0.0));
    }

    #[test]
    fn compute_track_click_jump_and_page_modes() {
        let style = ScrollbarStyle::default();
        let geom = ScrollbarGeometry::compute(0.0, 400.0, 2_000.0, &style);

        let page_target =
            compute_track_click_target(350.0, 0.0, 400.0, geom, TrackClickBehavior::Page);
        assert!((page_target - 340.0).abs() < 1e-2);

        let jump_target =
            compute_track_click_target(350.0, 0.0, 400.0, geom, TrackClickBehavior::Jump);
        assert!(jump_target > 1_000.0 && jump_target <= geom.max_offset);
    }

    #[test]
    fn step_hover_converges_smoothly_in_both_directions() {
        let mut p = 0.0_f32;
        assert!(step_hover(&mut p, true, 0.4));
        assert!((p - 0.4).abs() < 1e-4);
        assert!(step_hover(&mut p, true, 0.4));
        assert!(step_hover(&mut p, true, 0.4));
        assert!(!step_hover(&mut p, true, 0.4));
        assert!((p - 1.0).abs() < 1e-4);

        assert!(step_hover(&mut p, false, 0.6));
        assert!((p - 0.4).abs() < 1e-4);
        assert!(step_hover(&mut p, false, 0.6));
        assert!(!step_hover(&mut p, false, 0.6));
        assert!(p.abs() < 1e-4);
    }

    #[test]
    fn handle_reduced_motion_propagates_to_timeline() {
        let handle = ScrollAreaHandle::new().with_reduced_motion(true);
        handle
            .inner
            .borrow_mut()
            .state
            .update_bounds(400.0, 2_000.0);
        handle.inner.borrow_mut().state.jump_to(250.0);
        let tl = handle.timeline();
        let p = tl.progress(&crate::ScrollRange::Pixels(0.0..500.0));
        assert!(p.abs() < 1e-5);
    }
}
