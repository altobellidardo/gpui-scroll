//! GPUI `VirtualList` widget: `O(log n)` variable-height virtualization,
//! automatic row measurement with scroll anchoring, `StickToBottom`, and
//! overlay scrollbar track markers.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, Bounds, ElementId, FocusHandle, Hsla, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Pixels, RenderOnce, SharedString, StatefulInteractiveElement,
    StyleRefinement, Styled, Window, canvas, div, hsla, px, rgb,
};

use crate::gpui_ext::{
    PageHoldState, ScrollbarLayout, ScrollbarTheme, ThumbRenderState, ThumbRenderer,
    TrackClickBehavior, build_edge_shadow, build_window_drag_capture, compute_track_click_target,
    from_gpui_scroll_delta_y, latch_note_pointer_move, latch_should_handle, next_latch_id,
    page_hold_should_continue, render_thumb_element, schedule_auto_hide_timer,
    spawn_page_hold_repeat, wake_frame_clock, wheel_delta_is_nonzero,
};
use crate::physics::{SmoothScrollConfig, WheelDelta};
use crate::scrollbar::{ScrollbarGeometry, ScrollbarStyle};
use crate::state::{EdgeThresholdTracker, ScrollChaining, ScrollState, StickToBottom};
use crate::timeline::{ScrollTimeline, ViewTimeline};
use crate::virtual_list::{ScrollAlign, ScrollSnap, StickyHeaderLayout, VirtualMetrics};

/// A colored indicator painted directly on the overlay scrollbar track.
///
/// Useful for highlighting search matches, error log lines, or unread chat
/// mentions across large lists.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollbarMarker {
    /// Normalized position along the scrollable content (`0.0..=1.0`).
    pub position: f32,
    /// Fill color of the marker tick.
    pub color: Hsla,
    /// Height of the marker tick in pixels.
    pub height: f32,
}

impl ScrollbarMarker {
    /// Creates a new scrollbar track marker at `position` (`0.0..=1.0`).
    #[must_use]
    pub const fn new(position: f32, color: Hsla) -> Self {
        Self {
            position,
            color,
            height: 3.0,
        }
    }

    /// Sets the marker tick height in pixels.
    #[must_use]
    pub const fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }
}

#[derive(Debug, Clone, Copy)]
enum PendingVirtualTarget {
    Index(usize, ScrollAlign, bool),
    Bottom,
}

#[derive(Debug)]
struct VirtualListInner {
    state: ScrollState,
    metrics: VirtualMetrics,
    edge_tracker: EdgeThresholdTracker,
    viewport_bounds: Option<Bounds<Pixels>>,
    pending_target: Option<PendingVirtualTarget>,
    has_measured: bool,
    hovered: bool,
    dragging: bool,
    hover_progress: f32,
    drag_start_y: f32,
    drag_start_offset: f32,
    last_tick: Option<Instant>,
    latch_id: u64,
    fade_timer_active: Rc<Cell<bool>>,
    page_hold: PageHoldState,
}

/// Cloneable controller for a GPUI [`VirtualList`].
///
/// Manages the `O(log n)` Fenwick-tree height index (`VirtualMetrics`), smooth
/// scroll physics, `StickToBottom`, and programmatic index navigation.
///
/// Internally backed by `Rc<RefCell<_>>` (zero `Entity` subscription leaks); invoke
/// mutating methods (`set_item_count`, `scroll_to_index`) from event handlers rather than
/// re-entrantly inside `render_item`.
#[derive(Clone, Debug)]
pub struct VirtualListHandle {
    inner: Rc<RefCell<VirtualListInner>>,
}

impl VirtualListHandle {
    /// Creates a new handle for `item_count` items with an initial `estimated_height` in pixels.
    #[must_use]
    pub fn new(item_count: usize, estimated_height: f32) -> Self {
        let metrics = VirtualMetrics::new(item_count, estimated_height);
        Self {
            inner: Rc::new(RefCell::new(VirtualListInner {
                state: ScrollState::new(),
                metrics,
                edge_tracker: EdgeThresholdTracker::new(),
                viewport_bounds: None,
                pending_target: None,
                has_measured: false,
                hovered: false,
                dragging: false,
                hover_progress: 0.0,
                drag_start_y: 0.0,
                drag_start_offset: 0.0,
                last_tick: None,
                latch_id: next_latch_id(),
                fade_timer_active: Rc::new(Cell::new(false)),
                page_hold: PageHoldState::default(),
            })),
        }
    }

    /// Configures smooth scroll physics on this handle.
    #[must_use]
    pub fn with_physics(self, config: SmoothScrollConfig) -> Self {
        let mut inner = self.inner.borrow_mut();
        let updated = inner.state.clone().with_physics(config);
        inner.state = updated;
        drop(inner);
        self
    }

    /// Configures overlay scrollbar timing and minimum thumb length.
    #[must_use]
    pub fn with_scrollbar_style(self, style: ScrollbarStyle) -> Self {
        let mut inner = self.inner.borrow_mut();
        let updated = inner.state.clone().with_scrollbar_style(style);
        inner.state = updated;
        drop(inner);
        self
    }

    /// Configures nested scroll chaining behavior.
    #[must_use]
    pub fn with_chaining(self, chaining: ScrollChaining) -> Self {
        self.inner.borrow_mut().state.set_chaining(chaining);
        self
    }

    /// Enables or disables `StickToBottom` behavior (ideal for chats and live logs).
    #[must_use]
    pub fn with_stick_to_bottom(self, stick: StickToBottom) -> Self {
        let mut inner = self.inner.borrow_mut();
        let updated = inner.state.clone().with_stick_to_bottom(stick);
        inner.state = updated;
        drop(inner);
        self
    }

    /// Returns the total number of items tracked.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.borrow().metrics.len()
    }

    /// Returns `true` if the list contains no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inner.borrow().metrics.is_empty()
    }

    /// Resizes the list while preserving already-measured heights and `StickToBottom`.
    pub fn set_item_count(&self, new_count: usize) {
        let mut inner = self.inner.borrow_mut();
        inner.metrics.resize(new_count);
        let total = inner.metrics.total_height();
        if let Some(bounds) = inner.viewport_bounds {
            let vh = f32::from(bounds.size.height).max(0.0);
            inner.state.update_bounds(vh, total);
        }
    }

    /// Prepends `count` items at the beginning of the list (ideal for upward infinite scroll
    /// in chat/feed UIs) and automatically shifts `scroll_offset` so the visible rows stay
    /// visually anchored without jumping.
    pub fn prepend_items(&self, count: usize) {
        if count == 0 {
            return;
        }
        let mut inner = self.inner.borrow_mut();
        let added_h = inner.metrics.prepend(count);
        let total = inner.metrics.total_height();
        if let Some(bounds) = inner.viewport_bounds {
            let vh = f32::from(bounds.size.height).max(0.0);
            inner.state.update_bounds(vh, total);
        }
        if added_h > 0.0 {
            // Prepended items sit strictly before index 0, so pass `-1.0` to anchor even
            // when the user is resting at `offset == 0.0` (the upward infinite-scroll case).
            inner.state.apply_anchor(-1.0, added_h);
            if inner.dragging {
                inner.drag_start_offset += added_h;
            }
        }
    }

    /// Pre-populates or updates the measured height of `index` in `O(log n)`,
    /// automatically applying scroll anchoring if the item is above the viewport.
    pub fn set_item_height(&self, index: usize, height: f32) {
        let mut inner = self.inner.borrow_mut();
        let item_top = inner.metrics.item_offset(index);
        let delta = inner.metrics.set_measured_height(index, height);
        let total = inner.metrics.total_height();
        if let Some(bounds) = inner.viewport_bounds {
            let vh = f32::from(bounds.size.height).max(0.0);
            inner.state.update_bounds(vh, total);
        }
        if delta != 0.0 {
            inner.state.apply_anchor(item_top, delta);
        }
    }

    /// Returns the current vertical scroll offset in pixels.
    #[must_use]
    pub fn offset(&self) -> f32 {
        self.inner.borrow().state.offset()
    }

    /// Returns the maximum vertical scroll offset in pixels.
    #[must_use]
    pub fn max_offset(&self) -> f32 {
        self.inner.borrow().state.scrollbar_geometry().max_offset
    }

    /// Returns the total content height across all items in `O(1)`.
    #[must_use]
    pub fn total_height(&self) -> f32 {
        self.inner.borrow().metrics.total_height()
    }

    /// Returns the remaining distance to the bottom in pixels.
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

    /// Creates a [`ScrollTimeline`] snapshot for this virtual list.
    #[must_use]
    pub fn timeline(&self) -> ScrollTimeline {
        let inner = self.inner.borrow();
        ScrollTimeline::new(
            inner.state.offset(),
            inner.state.scrollbar_geometry().max_offset,
        )
    }

    /// Creates a [`ViewTimeline`] for item `index` using its `O(log n)` Fenwick-tree
    /// offset and measured height against the current viewport.
    #[must_use]
    pub fn view_timeline(&self, index: usize) -> ViewTimeline {
        let inner = self.inner.borrow();
        let vh = inner
            .viewport_bounds
            .map_or(0.0, |b| f32::from(b.size.height).max(0.0));
        let item_top = inner.metrics.item_offset(index);
        let item_h = inner.metrics.item_height(index).unwrap_or(0.0);
        ViewTimeline::new(item_top, item_h, inner.state.offset(), vh)
    }

    /// Returns the currently visible item index range expanded by `overscan`.
    #[must_use]
    pub fn visible_range(&self, overscan: usize) -> Range<usize> {
        let inner = self.inner.borrow();
        let vh = inner
            .viewport_bounds
            .map_or(0.0, |b| f32::from(b.size.height).max(0.0));
        inner
            .metrics
            .visible_range(inner.state.offset(), vh, overscan)
    }

    /// Smoothly scrolls to `index` using `align` with an `ease_out_cubic` tween.
    ///
    /// Tracks `index` as a pending target so if unmeasured variable-height rows measure
    /// during `prepaint`, the target offset converges automatically to the exact row position.
    pub fn scroll_to_index(&self, index: usize, align: ScrollAlign) {
        let mut inner = self.inner.borrow_mut();
        let vh = inner
            .viewport_bounds
            .map_or(600.0, |b| f32::from(b.size.height).max(1.0));
        let current = inner.state.offset();
        let target = inner.metrics.offset_for_index(index, current, vh, align);
        inner.pending_target = Some(PendingVirtualTarget::Index(index, align, true));
        inner.state.scroll_to(target);
        inner.last_tick = Some(Instant::now());
    }

    /// Immediately jumps to `index` using `align` without animation.
    ///
    /// Tracks `index` as a pending target for post-layout convergence if unmeasured rows
    /// report different heights during `prepaint`.
    pub fn jump_to_index(&self, index: usize, align: ScrollAlign) {
        let mut inner = self.inner.borrow_mut();
        let vh = inner
            .viewport_bounds
            .map_or(0.0, |b| f32::from(b.size.height).max(0.0));
        let current = inner.state.offset();
        let target = inner.metrics.offset_for_index(index, current, vh, align);
        inner.pending_target = Some(PendingVirtualTarget::Index(index, align, false));
        inner.state.jump_to(target);
    }

    /// Smoothly scrolls to the top (`0.0`).
    pub fn scroll_to_top(&self) {
        let mut inner = self.inner.borrow_mut();
        inner.pending_target = None;
        inner.state.scroll_to(0.0);
        inner.last_tick = Some(Instant::now());
    }

    /// Smoothly scrolls to the bottom (`max_offset`).
    ///
    /// Safe to call in `new()` before the first layout pass: once the viewport height is
    /// measured, the list automatically scrolls to the true bottom.
    pub fn scroll_to_bottom(&self) {
        let mut inner = self.inner.borrow_mut();
        if inner.has_measured {
            inner.pending_target = None;
            let max = inner.state.scrollbar_geometry().max_offset;
            inner.state.scroll_to(max);
        } else {
            inner.pending_target = Some(PendingVirtualTarget::Bottom);
        }
        inner.last_tick = Some(Instant::now());
    }

    fn sync_and_tick(
        &self,
        smooth: bool,
        overscan: usize,
        always_visible: bool,
        window: &mut Window,
        cx: &App,
    ) -> VirtualSnapshot {
        let mut inner = self.inner.borrow_mut();
        let vh = inner
            .viewport_bounds
            .map_or(0.0, |b| f32::from(b.size.height).max(0.0));
        let total_h = inner.metrics.total_height();
        let prev_max = inner.state.scrollbar_geometry().max_offset;

        let needs_layout_sync = if vh > 0.0 {
            inner.has_measured = true;
            inner.state.update_bounds(vh, total_h);
            if matches!(inner.pending_target, Some(PendingVirtualTarget::Bottom)) {
                inner.pending_target = None;
                let max = inner.state.scrollbar_geometry().max_offset;
                inner.state.scroll_to(max);
            }
            (inner.state.scrollbar_geometry().max_offset - prev_max).abs() > 0.5
        } else if !inner.has_measured {
            // Wait a single frame for initial layout measurement, then stay idle if 0x0 (minimized).
            inner.has_measured = true;
            true
        } else {
            false
        };

        let now = Instant::now();
        let raw_dt_secs = inner
            .last_tick
            .map_or(1.0 / 120.0, |prev| (now - prev).as_secs_f32().max(0.0));
        let dt_secs = raw_dt_secs.min(0.05);

        let vis_active = if smooth {
            let _ = inner.state.tick_with_visibility_dt(dt_secs, raw_dt_secs);
            !always_visible && inner.state.scrollbar_opacity() > 0.0
        } else {
            inner.state.settle_scroll();
            !always_visible && inner.state.tick_visibility(raw_dt_secs)
        };
        // Track pure scroll-physics motion separately from scrollbar auto-hide fade so
        // ScrollSnap and pending_target clear immediately when scrolling settles (not 1s later).
        let scroll_animating = inner.state.is_scroll_animating();

        let hover_target = if inner.hovered || inner.dragging {
            1.0_f32
        } else {
            0.0_f32
        };
        let hover_step = (dt_secs / 0.10).clamp(0.0, 1.0);
        let hover_diff = hover_target - inner.hover_progress;
        let still_animating_hover = if hover_diff.abs() <= 0.01 {
            inner.hover_progress = hover_target;
            false
        } else {
            inner.hover_progress += hover_diff.signum() * hover_diff.abs().min(hover_step);
            true
        };

        if !scroll_animating && !needs_layout_sync && inner.has_measured {
            inner.pending_target = None;
        }

        let pending_fade = if always_visible {
            None
        } else {
            inner.state.pending_fade_delay_ms()
        };
        let actively_fading =
            vis_active && pending_fade.is_none() && !inner.hovered && !inner.dragging;

        if scroll_animating || still_animating_hover || needs_layout_sync || actively_fading {
            inner.last_tick = Some(now);
            window.request_animation_frame();
        } else if let Some(delay_ms) = pending_fade {
            inner.last_tick = Some(now);
            schedule_auto_hide_timer(delay_ms, &inner.fade_timer_active, window, cx);
        } else {
            inner.last_tick = None;
        }

        let offset = inner.state.offset();
        let offset_f64 = inner.state.offset_f64();
        let visible = inner.metrics.visible_range(offset, vh, overscan);
        let top_index = inner.metrics.index_at_offset(offset);
        let scale = window.scale_factor().max(1.0);
        let mut item_offsets = Vec::with_capacity(visible.len());
        if !visible.is_empty() {
            // Single O(log n) Fenwick lookup in f64 + O(V) L1-sequential accumulation so
            // relative row positions stay exact even at >16.7M px (10M+ items), then snap
            // cumulative `(y - offset)` to the physical pixel grid for Retina/HiDPI crispness.
            let mut y = inner.metrics.item_offset_f64(visible.start);
            for ix in visible {
                let rel = (y - offset_f64) as f32;
                let snapped_y = (rel * scale).round() / scale;
                item_offsets.push((ix, snapped_y));
                y += f64::from(inner.metrics.item_height(ix).unwrap_or(0.0));
            }
        }

        VirtualSnapshot {
            offset,
            viewport_h: vh,
            top_index,
            scroll_animating,
            geom: inner.state.scrollbar_geometry(),
            opacity: inner.state.scrollbar_opacity(),
            hover_progress: inner.hover_progress,
            hovered: inner.hovered,
            dragging: inner.dragging,
            page_holding: inner.page_hold.active,
            item_offsets,
        }
    }
}

#[allow(clippy::struct_excessive_bools)]
struct VirtualSnapshot {
    offset: f32,
    viewport_h: f32,
    top_index: usize,
    scroll_animating: bool,
    geom: ScrollbarGeometry,
    opacity: f32,
    hover_progress: f32,
    hovered: bool,
    dragging: bool,
    page_holding: bool,
    item_offsets: Vec<(usize, f32)>,
}

type RenderItemFn = Box<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;
type EdgeCallback = Box<dyn FnOnce(&mut Window, &mut App)>;
type DragBadgeFn = Box<dyn Fn(usize) -> SharedString>;

/// Convenience constructor for [`VirtualList`].
#[must_use]
pub fn virtual_list<F, E>(
    id: impl Into<ElementId>,
    handle: &VirtualListHandle,
    render_item: F,
) -> VirtualList
where
    F: Fn(usize, &mut Window, &mut App) -> E + 'static,
    E: IntoElement,
{
    VirtualList::new(id, handle, render_item)
}

/// High-performance GPUI virtualized list for variable-height items.
///
/// Only renders items intersecting the viewport plus `overscan`, automatically
/// measures each row's real rendered height into an `O(log n)` Fenwick tree,
/// and supports smooth scrolling, edge shadows, and scrollbar track markers.
#[derive(IntoElement)]
pub struct VirtualList {
    id: ElementId,
    handle: VirtualListHandle,
    render_item: RenderItemFn,
    overscan: usize,
    smooth: bool,
    overlay_scrollbar: bool,
    layout: ScrollbarLayout,
    track_click: TrackClickBehavior,
    scroll_shadows: bool,
    shadow_color: Hsla,
    shadow_height: f32,
    theme: ScrollbarTheme,
    markers: Vec<ScrollbarMarker>,
    sticky_headers: Vec<usize>,
    snap: Option<ScrollSnap>,
    drag_badge: Option<DragBadgeFn>,
    focus_handle: Option<FocusHandle>,
    on_reach_start: Option<(f32, EdgeCallback)>,
    on_reach_end: Option<(f32, EdgeCallback)>,
    chaining: Option<ScrollChaining>,
    latching: Option<f64>,
    thumb_renderer: Option<ThumbRenderer>,
    style: StyleRefinement,
}

impl VirtualList {
    /// Creates a new `VirtualList` bound to `handle`.
    #[must_use]
    pub fn new<F, E>(id: impl Into<ElementId>, handle: &VirtualListHandle, render_item: F) -> Self
    where
        F: Fn(usize, &mut Window, &mut App) -> E + 'static,
        E: IntoElement,
    {
        Self {
            id: id.into(),
            handle: handle.clone(),
            render_item: Box::new(move |ix, window, cx| {
                render_item(ix, window, cx).into_any_element()
            }),
            overscan: 4,
            smooth: true,
            overlay_scrollbar: true,
            layout: ScrollbarLayout::Overlay,
            track_click: TrackClickBehavior::Jump,
            scroll_shadows: false,
            shadow_color: hsla(0.0, 0.0, 0.0, 0.55),
            shadow_height: 32.0,
            theme: ScrollbarTheme::default(),
            markers: Vec::new(),
            sticky_headers: Vec::new(),
            snap: None,
            drag_badge: None,
            focus_handle: None,
            on_reach_start: None,
            on_reach_end: None,
            chaining: None,
            latching: None,
            thumb_renderer: None,
            style: StyleRefinement::default(),
        }
    }

    /// Sets how many extra items above and below the viewport to pre-render (default `4`).
    #[must_use]
    pub const fn overscan(mut self, overscan: usize) -> Self {
        self.overscan = overscan;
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

    /// Sets the visual [`ScrollbarTheme`] for the overlay scrollbar.
    #[must_use]
    pub const fn scrollbar_theme(mut self, theme: ScrollbarTheme) -> Self {
        self.theme = theme;
        self
    }

    /// Selects whether the scrollbar floats (`Overlay`) or reserves a gutter (`Reserved`).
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

    /// Sets colored track markers to paint on the overlay scrollbar.
    #[must_use]
    pub fn markers(mut self, markers: Vec<ScrollbarMarker>) -> Self {
        self.markers = markers;
        self
    }

    /// Declares sorted item indices that act as sticky section headers pinned to the
    /// top of the viewport and smoothly pushed up by subsequent headers.
    #[must_use]
    pub fn sticky_headers(mut self, mut indices: Vec<usize>) -> Self {
        if !indices.windows(2).all(|w| w[0] < w[1]) {
            indices.sort_unstable();
            indices.dedup();
        }
        self.sticky_headers = indices;
        self
    }

    /// Enables CSS-like scroll snap alignment when scrolling settles.
    #[must_use]
    pub const fn snap(mut self, snap: ScrollSnap) -> Self {
        self.snap = Some(snap);
        self
    }

    /// Displays a floating pill badge beside the scrollbar thumb while dragging,
    /// formatted from the current top visible item index.
    #[must_use]
    pub fn drag_badge(mut self, format: impl Fn(usize) -> SharedString + 'static) -> Self {
        self.drag_badge = Some(Box::new(format));
        self
    }

    /// Attaches a GPUI [`FocusHandle`] enabling keyboard scrolling
    /// (`ArrowUp`, `ArrowDown`, `PageUp`, `PageDown`, `Home`, `End`, `Space`).
    #[must_use]
    pub fn focus_handle(mut self, focus: FocusHandle) -> Self {
        self.focus_handle = Some(focus);
        self
    }

    /// Registers an infinite-scroll callback invoked on the next frame whenever the
    /// user scrolls within `threshold_px` pixels of the start (`0.0`).
    ///
    /// Fires once per entry into the threshold zone and automatically re-arms after
    /// scrolling past `threshold_px`.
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
    ///
    /// Fires once per entry into the threshold zone and automatically re-arms once
    /// more items are appended or the user scrolls up past `threshold_px`.
    #[must_use]
    pub fn on_reach_end(
        mut self,
        threshold_px: f32,
        callback: impl FnOnce(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_reach_end = Some((threshold_px, Box::new(callback)));
        self
    }

    /// Enables or disables subtle top/bottom edge shadows.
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

    /// Overrides the nested [`ScrollChaining`] mode for this list.
    #[must_use]
    pub const fn chaining(mut self, chaining: ScrollChaining) -> Self {
        self.chaining = Some(chaining);
        self
    }

    /// Enables or disables Safari/macOS-style gesture scroll latching (default: `false`).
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

    /// Sets a custom renderer for the scrollbar thumb (e.g. custom gradients, grips, or
    /// design-system thumbs).
    #[must_use]
    pub fn render_thumb<E: IntoElement>(
        mut self,
        renderer: impl Fn(ThumbRenderState) -> E + 'static,
    ) -> Self {
        self.thumb_renderer = Some(Rc::new(move |state| renderer(state).into_any_element()));
        self
    }
}

impl Styled for VirtualList {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for VirtualList {
    #[allow(clippy::too_many_lines)]
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if let Some(chaining) = self.chaining {
            self.handle.inner.borrow_mut().state.set_chaining(chaining);
        }

        let snap = self.handle.sync_and_tick(
            self.smooth,
            self.overscan,
            self.theme.always_visible,
            window,
            cx,
        );
        let smooth = self.smooth;
        let track_id = (self.id.clone(), "vtrack");

        apply_snap_if_settled(&self.handle, &snap, self.snap, window);
        dispatch_edge_callbacks(
            &self.handle,
            &snap,
            self.on_reach_start,
            self.on_reach_end,
            window,
        );

        let show_scrollbar = self.overlay_scrollbar && snap.geom.is_scrollable();
        let right_gutter = if show_scrollbar && self.layout == ScrollbarLayout::Reserved {
            self.theme.track_hit_width
        } else {
            0.0
        };
        let sticky = resolve_sticky_header(&self.handle, &snap, &self.sticky_headers);
        let (rendered_rows, sticky_element) = render_virtual_rows(
            &self.handle,
            &snap.item_offsets,
            sticky,
            right_gutter,
            self.render_item.as_ref(),
            window,
            cx,
        );

        let wheel_handle = self.handle.clone();
        let key_handle = self.handle.clone();
        let move_handle = self.handle.clone();
        let up_handle = self.handle.clone();
        let up_fast_handle = self.handle.clone();
        let latching = self.latching;

        let mut outer = div();
        *outer.style() = self.style;
        let mut wrapper = outer
            .id(self.id)
            .relative()
            .overflow_hidden()
            .min_h_0()
            .min_w_0();

        if let Some(focus) = self.focus_handle {
            let focus_for_key = focus.clone();
            let snap_mode = self.snap;
            wrapper = wrapper
                .track_focus(&focus)
                .on_key_down(move |event, window, cx| {
                    if handle_virtual_key(&key_handle, &focus_for_key, snap_mode, event, window) {
                        cx.stop_propagation();
                    }
                });
        }

        let mut wrapper = wrapper
            .on_scroll_wheel(move |event, window, cx| {
                if handle_virtual_wheel(&wheel_handle, smooth, latching, event, window) {
                    cx.stop_propagation();
                }
            })
            .on_mouse_up(MouseButton::Left, move |_event, window, _cx| {
                handle_vdrag_end(&up_fast_handle, window);
            })
            .child(build_viewport_probe(&self.handle))
            .children(rendered_rows)
            .children(sticky_element);

        if latching.is_some() {
            wrapper = wrapper.on_mouse_move(|event, window, _cx| {
                latch_note_pointer_move(
                    window.window_handle().window_id(),
                    (f32::from(event.position.x), f32::from(event.position.y)),
                );
            });
        }
        if snap.dragging || snap.page_holding {
            wrapper = wrapper.child(build_window_drag_capture(
                move |event, window| handle_vdrag_move(&move_handle, event, window),
                move |window| handle_vdrag_end(&up_handle, window),
            ));
        }

        if self.scroll_shadows && snap.geom.is_scrollable() {
            wrapper = attach_virtual_shadows(
                wrapper,
                &self.handle,
                snap.offset,
                self.shadow_height,
                self.shadow_color,
            );
        }

        if show_scrollbar {
            let badge_text = if snap.dragging {
                self.drag_badge.as_ref().map(|f| f(snap.top_index))
            } else {
                None
            };
            wrapper = wrapper.child(build_virtual_scrollbar(
                track_id,
                &self.handle,
                &snap,
                self.theme,
                self.track_click,
                &self.markers,
                badge_text,
                self.thumb_renderer.as_ref(),
            ));
        }

        wrapper
    }
}

fn render_virtual_rows(
    handle: &VirtualListHandle,
    item_offsets: &[(usize, f32)],
    sticky: Option<crate::virtual_list::StickyHeaderLayout>,
    right_gutter: f32,
    render_item: &dyn Fn(usize, &mut Window, &mut App) -> AnyElement,
    window: &mut Window,
    cx: &mut App,
) -> (Vec<AnyElement>, Option<gpui::Div>) {
    let rows = item_offsets
        .iter()
        .filter(|&&(ix, _)| sticky.is_none_or(|s| s.index != ix))
        .map(|&(ix, top)| {
            let row_probe = build_row_probe(handle, ix);
            let content = render_item(ix, window, cx);
            div()
                .absolute()
                .top(px(top))
                .left_0()
                .right(px(right_gutter))
                .child(div().relative().w_full().child(row_probe).child(content))
                .into_any_element()
        })
        .collect();

    let scale = window.scale_factor().max(1.0);
    let sticky_el = sticky.map(|s| {
        let row_probe = build_row_probe(handle, s.index);
        let content = render_item(s.index, window, cx);
        let snapped_top = (s.top_offset * scale).round() / scale;
        div()
            .absolute()
            .top(px(snapped_top))
            .left_0()
            .right(px(right_gutter))
            .child(div().relative().w_full().child(row_probe).child(content))
    });

    (rows, sticky_el)
}

fn handle_virtual_wheel(
    handle: &VirtualListHandle,
    smooth: bool,
    latching: Option<f64>,
    event: &gpui::ScrollWheelEvent,
    window: &mut Window,
) -> bool {
    if let Some(timeout_ms) = latching {
        let latch_id = handle.inner.borrow().latch_id;
        if !latch_should_handle(
            window.window_handle().window_id(),
            latch_id,
            timeout_ms,
            (f32::from(event.position.x), f32::from(event.position.y)),
        ) {
            return false;
        }
    }
    if matches!(event.touch_phase, gpui::TouchPhase::Started) {
        handle.inner.borrow_mut().state.settle_scroll();
        window.refresh();
    }
    let delta = from_gpui_scroll_delta_y(event.delta);
    if !wheel_delta_is_nonzero(delta) {
        return false;
    }
    let mut inner = handle.inner.borrow_mut();
    let was_animating = inner.state.is_scroll_animating();
    let prev_target = inner.state.target();
    inner.pending_target = None;
    let leftover = inner.state.on_wheel(delta);
    if !smooth {
        inner.state.settle_scroll();
    }
    let moved = (inner.state.target() - prev_target).abs() > f32::EPSILON;
    let consumed = moved || leftover.abs() < f32::EPSILON;
    if consumed {
        wake_frame_clock(&mut inner.last_tick, was_animating);
        window.refresh();
    }
    consumed
}

fn attach_virtual_shadows(
    mut wrapper: gpui::Stateful<gpui::Div>,
    handle: &VirtualListHandle,
    offset: f32,
    shadow_height: f32,
    shadow_color: Hsla,
) -> gpui::Stateful<gpui::Div> {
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

fn apply_snap_if_settled(
    handle: &VirtualListHandle,
    snap: &VirtualSnapshot,
    scroll_snap: Option<ScrollSnap>,
    window: &mut Window,
) {
    let at_edge = snap.offset <= 1.0 || (snap.geom.max_offset - snap.offset).abs() <= 1.0;
    if let Some(mode) = scroll_snap
        && !snap.scroll_animating
        && !snap.dragging
        && !at_edge
        && snap.geom.is_scrollable()
    {
        let inner = handle.inner.borrow();
        if inner.state.stick_to_bottom().is_pinned() {
            return;
        }
        let snapped = inner
            .metrics
            .snap_offset(snap.offset, snap.viewport_h, mode);
        drop(inner);
        if (snapped - snap.offset).abs() > 1.0 {
            handle.inner.borrow_mut().state.scroll_to(snapped);
            window.request_animation_frame();
        }
    }
}

fn resolve_sticky_header(
    handle: &VirtualListHandle,
    snap: &VirtualSnapshot,
    sticky_headers: &[usize],
) -> Option<StickyHeaderLayout> {
    if sticky_headers.is_empty() {
        return None;
    }
    handle
        .inner
        .borrow()
        .metrics
        .active_sticky_header(snap.offset, sticky_headers)
}

fn handle_virtual_key(
    handle: &VirtualListHandle,
    focus: &FocusHandle,
    snap_mode: Option<ScrollSnap>,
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
    let was_animating = inner.state.is_scroll_animating();
    inner.pending_target = None;
    let vh = inner
        .viewport_bounds
        .map_or(600.0, |b| f32::from(b.size.height).max(1.0));
    match key {
        "up" => {
            if let Some(mode) = snap_mode
                && !inner.metrics.is_empty()
            {
                let cur = inner.state.offset();
                let probe = match mode {
                    ScrollSnap::Start => cur,
                    ScrollSnap::Center => cur + vh * 0.5,
                    ScrollSnap::End => cur + vh,
                };
                let cur_ix = inner.metrics.index_at_offset(probe);
                let prev_ix = cur_ix.saturating_sub(1);
                let align = match mode {
                    ScrollSnap::Start => ScrollAlign::Start,
                    ScrollSnap::Center => ScrollAlign::Center,
                    ScrollSnap::End => ScrollAlign::End,
                };
                let target = inner.metrics.offset_for_index(prev_ix, cur, vh, align);
                inner.state.scroll_to(target);
            } else {
                inner.state.on_wheel(WheelDelta::Lines(-1.0));
            }
        }
        "down" => {
            if let Some(mode) = snap_mode
                && !inner.metrics.is_empty()
            {
                let cur = inner.state.offset();
                let probe = match mode {
                    ScrollSnap::Start => cur,
                    ScrollSnap::Center => cur + vh * 0.5,
                    ScrollSnap::End => cur + vh,
                };
                let cur_ix = inner.metrics.index_at_offset(probe);
                let next_ix = (cur_ix + 1).min(inner.metrics.len() - 1);
                let align = match mode {
                    ScrollSnap::Start => ScrollAlign::Start,
                    ScrollSnap::Center => ScrollAlign::Center,
                    ScrollSnap::End => ScrollAlign::End,
                };
                let target = inner.metrics.offset_for_index(next_ix, cur, vh, align);
                inner.state.scroll_to(target);
            } else {
                inner.state.on_wheel(WheelDelta::Lines(1.0));
            }
        }
        "pageup" => {
            let target = inner.state.offset() - vh * 0.85;
            inner.state.scroll_to(target);
        }
        "pagedown" | "space" => {
            let target = inner.state.offset() + vh * 0.85;
            inner.state.scroll_to(target);
        }
        "home" => {
            inner.state.scroll_to(0.0);
        }
        "end" => {
            let max = inner.state.scrollbar_geometry().max_offset;
            inner.state.scroll_to(max);
        }
        _ => return false,
    }
    wake_frame_clock(&mut inner.last_tick, was_animating);
    window.refresh();
    true
}

fn dispatch_edge_callbacks(
    handle: &VirtualListHandle,
    snap: &VirtualSnapshot,
    on_reach_start: Option<(f32, EdgeCallback)>,
    on_reach_end: Option<(f32, EdgeCallback)>,
    window: &mut Window,
) {
    if !snap.geom.is_scrollable() {
        return;
    }
    let dist_bottom = (snap.geom.max_offset - snap.offset).max(0.0);
    let mut inner = handle.inner.borrow_mut();
    if let Some((threshold, cb)) = on_reach_start
        && inner
            .edge_tracker
            .check_start(snap.offset, snap.geom.max_offset, threshold)
    {
        window.on_next_frame(cb);
    }
    if let Some((threshold, cb)) = on_reach_end
        && inner
            .edge_tracker
            .check_end(dist_bottom, snap.geom.max_offset, threshold)
    {
        window.on_next_frame(cb);
    }
}

fn build_viewport_probe(handle: &VirtualListHandle) -> impl IntoElement {
    let measure_handle = handle.clone();
    canvas(
        move |bounds, window, _cx| {
            let mut inner = measure_handle.inner.borrow_mut();
            let changed = inner.viewport_bounds.is_none_or(|prev| {
                (f32::from(prev.size.height) - f32::from(bounds.size.height)).abs() > 0.5
            });
            inner.viewport_bounds = Some(bounds);
            if changed {
                let vh = f32::from(bounds.size.height).max(0.0);
                let total = inner.metrics.total_height();
                inner.state.update_bounds(vh, total);
                window.request_animation_frame();
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .size_full()
}

fn build_row_probe(handle: &VirtualListHandle, ix: usize) -> impl IntoElement {
    let row_handle = handle.clone();
    canvas(
        move |bounds, window, _cx| {
            // Round to whole pixels and use a > 1.0px deadband to prevent subpixel
            // DPI rounding oscillations (e.g. 125%/150% Windows scaling) from
            // triggering repeated anchor shifts after scrolling settles.
            let measured_h = f32::from(bounds.size.height).round();
            if measured_h <= 0.0 {
                return;
            }
            let mut inner = row_handle.inner.borrow_mut();
            let Some(prev) = inner.metrics.item_height(ix) else {
                return;
            };
            if (measured_h - prev).abs() > 1.0 {
                let item_top = inner.metrics.item_offset(ix);
                let delta = inner.metrics.set_measured_height(ix, measured_h);
                let total = inner.metrics.total_height();
                let vh = inner
                    .viewport_bounds
                    .map_or(0.0, |vb| f32::from(vb.size.height).max(0.0));
                if inner.viewport_bounds.is_some() {
                    inner.state.update_bounds(vh, total);
                }
                if let Some(PendingVirtualTarget::Index(target_ix, align, animated)) =
                    inner.pending_target
                {
                    let current = inner.state.offset();
                    let new_target = inner
                        .metrics
                        .offset_for_index(target_ix, current, vh, align);
                    if animated {
                        inner.state.retarget(new_target);
                    } else {
                        inner.state.jump_to(new_target);
                    }
                } else if delta != 0.0 {
                    inner.state.apply_anchor(item_top, delta);
                }
                window.request_animation_frame();
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .size_full()
}

fn handle_vdrag_move(
    handle: &VirtualListHandle,
    event: &gpui::MouseMoveEvent,
    window: &mut Window,
) {
    let mut inner = handle.inner.borrow_mut();
    if !inner.dragging && !inner.page_hold.active {
        return;
    }
    if event.pressed_button != Some(MouseButton::Left) {
        let mut changed = inner.page_hold.cancel();
        if inner.dragging {
            inner.dragging = false;
            inner.state.visibility_mut().set_dragging(false);
            changed = true;
        }
        if changed {
            inner.last_tick = Some(Instant::now());
            window.refresh();
        }
        return;
    }
    let pointer_y = f32::from(event.position.y);
    if inner.page_hold.active {
        inner.page_hold.pointer_pos = pointer_y;
    }
    if !inner.dragging {
        return;
    }
    let dy = pointer_y - inner.drag_start_y;
    let geom = inner.state.scrollbar_geometry();
    let scroll_delta = geom.scroll_delta_for_drag(dy);
    let target = (inner.drag_start_offset + scroll_delta).clamp(0.0, geom.max_offset);
    inner.state.jump_to(target);
    window.refresh();
}

fn handle_vdrag_end(handle: &VirtualListHandle, window: &mut Window) {
    let mut inner = handle.inner.borrow_mut();
    let mut changed = inner.page_hold.cancel();
    if inner.dragging {
        inner.dragging = false;
        inner.state.visibility_mut().set_dragging(false);
        changed = true;
    }
    if changed {
        inner.last_tick = Some(Instant::now());
        window.refresh();
    }
}

fn step_virtual_page_hold(
    handle: &VirtualListHandle,
    generation: u64,
    window: &mut Window,
) -> bool {
    let mut inner = handle.inner.borrow_mut();
    if !inner.page_hold.active || inner.page_hold.generation != generation {
        return false;
    }
    let origin_y = inner.viewport_bounds.map_or(0.0, |b| f32::from(b.origin.y));
    let vh = inner
        .viewport_bounds
        .map_or(400.0, |b| f32::from(b.size.height));
    let local_y = inner.page_hold.pointer_pos - origin_y;
    let target_offset = inner.state.target();
    let style = inner.state.scrollbar_style();
    let max_offset = inner.state.scrollbar_geometry().max_offset;
    let geom = ScrollbarGeometry::compute(target_offset, vh, vh + max_offset, &style);
    if !page_hold_should_continue(local_y, geom, inner.page_hold.direction) {
        inner.page_hold.active = false;
        return false;
    }
    let next =
        compute_track_click_target(local_y, target_offset, vh, geom, TrackClickBehavior::Page);
    if (next - target_offset).abs() <= f32::EPSILON {
        inner.page_hold.active = false;
        return false;
    }
    let was_animating = inner.state.is_scroll_animating();
    inner.pending_target = None;
    inner.state.scroll_to(next);
    wake_frame_clock(&mut inner.last_tick, was_animating);
    window.refresh();
    true
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn build_virtual_scrollbar(
    track_id: (ElementId, &'static str),
    handle: &VirtualListHandle,
    snap: &VirtualSnapshot,
    theme: ScrollbarTheme,
    track_click: TrackClickBehavior,
    markers: &[ScrollbarMarker],
    badge_text: Option<SharedString>,
    thumb_renderer: Option<&ThumbRenderer>,
) -> impl IntoElement {
    let effective_opacity = if theme.always_visible {
        1.0
    } else {
        snap.opacity
    };

    let active = snap.hovered || snap.dragging;
    let thumb_w = theme.thickness + (theme.hover_thickness - theme.thickness) * snap.hover_progress;

    let mut thumb_color = if snap.dragging {
        theme.thumb_drag_color
    } else if snap.hovered {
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

    let track_h = snap.geom.track_length.max(1.0);
    let marker_elements = build_track_markers(markers, track_h, theme);

    div()
        .id(track_id)
        .absolute()
        .top_0()
        .right_0()
        .bottom_0()
        .w(px(theme.track_hit_width))
        .bg(track_color)
        .on_hover(move |is_hovered, window, _cx| {
            let mut inner = hover_handle.inner.borrow_mut();
            let was_animating = inner.state.is_scroll_animating();
            inner.hovered = *is_hovered;
            inner.state.visibility_mut().set_hovered(*is_hovered);
            wake_frame_clock(&mut inner.last_tick, was_animating);
            window.refresh();
        })
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            let mut inner = down_handle.inner.borrow_mut();
            let visible =
                theme.always_visible || inner.hovered || inner.state.scrollbar_opacity() > 0.05;
            if !visible {
                return;
            }
            cx.stop_propagation();
            inner.pending_target = None;
            let origin_y = inner.viewport_bounds.map_or(0.0, |b| f32::from(b.origin.y));
            let local_y = f32::from(event.position.y) - origin_y;
            let geom = inner.state.scrollbar_geometry();

            let on_thumb =
                local_y >= geom.thumb_start && local_y <= geom.thumb_start + geom.thumb_length;

            let mut start_page_hold = None;
            if !on_thumb {
                let vh = inner
                    .viewport_bounds
                    .map_or(400.0, |b| f32::from(b.size.height));
                let target = compute_track_click_target(
                    local_y,
                    inner.state.offset(),
                    vh,
                    geom,
                    track_click,
                );
                if track_click == TrackClickBehavior::Page {
                    let was_animating = inner.state.is_scroll_animating();
                    inner.state.scroll_to(target);
                    wake_frame_clock(&mut inner.last_tick, was_animating);
                    let dir = if local_y < geom.thumb_start {
                        -1.0
                    } else {
                        1.0
                    };
                    let generation = inner
                        .page_hold
                        .start(true, f32::from(event.position.y), dir);
                    start_page_hold = Some(generation);
                } else {
                    inner.page_hold.cancel();
                    inner.state.jump_to(target);
                }
            }

            if on_thumb || track_click == TrackClickBehavior::Jump {
                inner.page_hold.cancel();
                inner.dragging = true;
                inner.drag_start_y = f32::from(event.position.y);
                inner.drag_start_offset = inner.state.offset();
                inner.state.visibility_mut().set_dragging(true);
                inner.last_tick = Some(Instant::now());
            }
            drop(inner);
            if let Some(generation) = start_page_hold {
                let repeat_handle = down_handle.clone();
                spawn_page_hold_repeat(window, cx, move |window| {
                    step_virtual_page_hold(&repeat_handle, generation, window)
                });
            }
            window.refresh();
        })
        .children(marker_elements)
        .children(badge_text.map(|label| build_drag_badge(label, snap.geom, track_h, theme)))
        .child(render_thumb_element(
            ThumbRenderState {
                is_vertical: true,
                thumb_length: snap.geom.thumb_length,
                thickness: thumb_w,
                opacity: effective_opacity,
                hover_progress: snap.hover_progress,
                hovered: snap.hovered,
                dragging: snap.dragging,
                theme,
            },
            snap.geom.thumb_start,
            thumb_color,
            thumb_renderer,
        ))
}

fn build_track_markers(
    markers: &[ScrollbarMarker],
    track_h: f32,
    theme: ScrollbarTheme,
) -> Vec<AnyElement> {
    markers
        .iter()
        .filter(|m| m.position.is_finite())
        .map(|m| {
            let pos = m.position.clamp(0.0, 1.0);
            let y = pos * (track_h - m.height.max(1.0)).max(0.0);
            div()
                .absolute()
                .top(px(y))
                .right(px(theme.margin_right))
                .w(px(theme.hover_thickness))
                .h(px(m.height.max(1.0)))
                .rounded_sm()
                .bg(m.color)
                .into_any_element()
        })
        .collect()
}

fn build_drag_badge(
    label: SharedString,
    geom: ScrollbarGeometry,
    track_h: f32,
    theme: ScrollbarTheme,
) -> impl IntoElement {
    let badge_y =
        (geom.thumb_start + geom.thumb_length * 0.5 - 12.0).clamp(4.0, (track_h - 28.0).max(4.0));
    div()
        .absolute()
        .top(px(badge_y))
        .right(px(theme.track_hit_width + 6.0))
        .px_2p5()
        .py_0p5()
        .rounded_md()
        .bg(rgb(0x18_1c_28))
        .border_1()
        .border_color(rgb(0x2e_36_4d))
        .text_xs()
        .text_color(rgb(0xf4_f6_fb))
        .whitespace_nowrap()
        .child(label)
}
