//! Extension trait (`ScrollableExt`) and zero-state `ScrollbarWrapper` for native
//! GPUI [`ScrollHandle`] and [`UniformListScrollHandle`].
//!
//! Lets you attach interactive overlay or reserved-space scrollbars to any existing
//! GPUI `div().overflow_y_scroll().track_scroll(&handle)` or `uniform_list(...)`
//! in a single chained method call — without storing any extra handle on your view.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, ElementId, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement,
    RenderOnce, ScrollHandle, StatefulInteractiveElement, StyleRefinement, Styled,
    UniformListScrollHandle, Window, div, point, px,
};

use crate::gpui_ext::{
    PageHoldState, ScrollAreaHandle, ScrollAxis, ScrollbarLayout, ScrollbarTheme, ThumbRenderState,
    ThumbRenderer, TrackClickBehavior, build_window_drag_capture, compute_track_click_target,
    geometry_with_corner_gap, page_hold_should_continue, render_thumb_element,
    schedule_auto_hide_timer, spawn_page_hold_repeat, step_hover,
};
use crate::scrollbar::{ScrollbarGeometry, ScrollbarStyle, ScrollbarVisibility};

/// Extracts a native GPUI [`ScrollHandle`] from any supported scroll handle type.
///
/// Implemented out of the box for [`gpui::ScrollHandle`], [`gpui::UniformListScrollHandle`],
/// and [`ScrollAreaHandle`].
pub trait IntoScrollHandle {
    /// Returns a cloned [`ScrollHandle`] pointing to the underlying scrollable container.
    fn to_scroll_handle(&self) -> ScrollHandle;
}

impl IntoScrollHandle for ScrollHandle {
    #[inline]
    fn to_scroll_handle(&self) -> ScrollHandle {
        self.clone()
    }
}

impl IntoScrollHandle for UniformListScrollHandle {
    #[inline]
    fn to_scroll_handle(&self) -> ScrollHandle {
        self.0.borrow().base_handle.clone()
    }
}

impl IntoScrollHandle for ScrollAreaHandle {
    #[inline]
    fn to_scroll_handle(&self) -> ScrollHandle {
        self.gpui_handle()
    }
}

/// Extension trait adding one-line interactive scrollbars to any GPUI scrollable element
/// (`Div`, `Stateful<Div>`, `UniformList`, etc.).
///
/// # Example
/// ```rust,ignore
/// use gpui_scroll::{ScrollableExt, ScrollbarLayout, ScrollbarTheme};
///
/// div()
///     .id("feed")
///     .size_full()
///     .overflow_y_scroll()
///     .track_scroll(&self.scroll_handle)
///     .children(rows)
///     .with_scrollbar("feed-sb", &self.scroll_handle)
///     .scrollbar_w(6.0, 10.0)
///     .scrollbar_rounded(999.0)
///     .scrollbar_layout(ScrollbarLayout::Reserved)
/// ```
pub trait ScrollableExt: IntoElement + Sized {
    /// Wraps this scrollable element with an interactive vertical scrollbar bound to a
    /// native GPUI [`ScrollHandle`] or [`UniformListScrollHandle`].
    #[must_use]
    fn vertical_scrollbar(
        self,
        id: impl Into<ElementId>,
        handle: &impl IntoScrollHandle,
    ) -> ScrollbarWrapper {
        ScrollbarWrapper::new(id, handle.to_scroll_handle(), ScrollAxis::Vertical, self)
    }

    /// Alias for [`ScrollableExt::vertical_scrollbar`].
    #[must_use]
    fn with_scrollbar(
        self,
        id: impl Into<ElementId>,
        handle: &impl IntoScrollHandle,
    ) -> ScrollbarWrapper {
        self.vertical_scrollbar(id, handle)
    }

    /// Wraps this scrollable element with interactive vertical, horizontal, or dual-axis
    /// scrollbars bound to a native GPUI [`ScrollHandle`] or [`UniformListScrollHandle`].
    #[must_use]
    fn with_scrollbars(
        self,
        id: impl Into<ElementId>,
        handle: &impl IntoScrollHandle,
        axis: ScrollAxis,
    ) -> ScrollbarWrapper {
        ScrollbarWrapper::new(id, handle.to_scroll_handle(), axis, self)
    }
}

impl<E: IntoElement> ScrollableExt for E {}

#[derive(Debug, Default, Clone, Copy)]
struct NativeTrackState {
    hovered: bool,
    dragging: bool,
    hover_progress: f32,
    drag_start_pos: f32,
    drag_start_offset: f32,
    last_offset: f32,
    visibility: ScrollbarVisibility,
}

#[derive(Debug, Default)]
struct NativeScrollbarInner {
    y: NativeTrackState,
    x: NativeTrackState,
    style: ScrollbarStyle,
    has_measured: bool,
    corner_gap: f32,
    last_tick: Option<Instant>,
    fade_timer_active: Rc<Cell<bool>>,
    page_hold: PageHoldState,
}

#[derive(Clone, Default)]
struct NativeScrollbarState {
    inner: Rc<RefCell<NativeScrollbarInner>>,
}

impl NativeScrollbarState {
    fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(NativeScrollbarInner {
                y: NativeTrackState::default(),
                x: NativeTrackState::default(),
                style: ScrollbarStyle::default(),
                has_measured: false,
                corner_gap: 0.0,
                last_tick: None,
                fade_timer_active: Rc::new(Cell::new(false)),
                page_hold: PageHoldState::default(),
            })),
        }
    }

    #[allow(clippy::too_many_lines)]
    fn sync_and_tick(
        &self,
        gpui_handle: &ScrollHandle,
        axis: ScrollAxis,
        always_visible: bool,
        window: &mut Window,
        cx: &App,
    ) -> NativeSnapshot {
        let mut inner = self.inner.borrow_mut();
        let now = Instant::now();
        let raw_dt_secs = inner
            .last_tick
            .map_or(0.0_f32, |prev| prev.elapsed().as_secs_f32().max(0.0));
        let dt_secs = raw_dt_secs.min(0.05);
        let raw_dt_ms = raw_dt_secs * 1000.0;
        let hover_step = if dt_secs > 0.0 { dt_secs / 0.10 } else { 0.0 };

        let bounds = gpui_handle.bounds();
        let max_off = gpui_handle.max_offset();
        let cur_off = gpui_handle.offset();
        let style = inner.style;

        let vw = f32::from(bounds.size.width).max(0.0);
        let vh = f32::from(bounds.size.height).max(0.0);
        let off_x = (-f32::from(cur_off.x)).max(0.0);
        let off_y = (-f32::from(cur_off.y)).max(0.0);
        let max_x = f32::from(max_off.width).max(0.0);
        let max_y = f32::from(max_off.height).max(0.0);

        let mut keep_animating = false;
        let mut pending_fade_ms: Option<f32> = None;
        let has_size = vw > 0.0 || vh > 0.0;
        if has_size {
            inner.has_measured = true;
        } else if !inner.has_measured {
            // Schedule a single layout-sync frame so native scrollbars appear immediately
            // on first render without spinning when minimized (0x0).
            inner.has_measured = true;
            keep_animating = true;
        }

        if axis.allows_y() {
            if (off_y - inner.y.last_offset).abs() > 0.25 {
                inner.y.visibility.on_scroll_activity();
                inner.y.last_offset = off_y;
            }
            let vis_active = !always_visible && inner.y.visibility.tick(raw_dt_ms, &style);
            let active = inner.y.hovered || inner.y.dragging;
            let hovering = step_hover(&mut inner.y.hover_progress, active, hover_step);
            let pending = if always_visible {
                None
            } else {
                inner.y.visibility.pending_fade_delay_ms(&style)
            };
            if let Some(d) = pending {
                pending_fade_ms = Some(pending_fade_ms.map_or(d, |cur| cur.min(d)));
            }
            let fading = vis_active && pending.is_none() && !active;
            keep_animating |= fading || hovering;
        }

        if axis.allows_x() {
            if (off_x - inner.x.last_offset).abs() > 0.25 {
                inner.x.visibility.on_scroll_activity();
                inner.x.last_offset = off_x;
            }
            let vis_active = !always_visible && inner.x.visibility.tick(raw_dt_ms, &style);
            let active = inner.x.hovered || inner.x.dragging;
            let hovering = step_hover(&mut inner.x.hover_progress, active, hover_step);
            let pending = if always_visible {
                None
            } else {
                inner.x.visibility.pending_fade_delay_ms(&style)
            };
            if let Some(d) = pending {
                pending_fade_ms = Some(pending_fade_ms.map_or(d, |cur| cur.min(d)));
            }
            let fading = vis_active && pending.is_none() && !active;
            keep_animating |= fading || hovering;
        }

        if keep_animating {
            inner.last_tick = Some(now);
            window.request_animation_frame();
        } else if let Some(delay_ms) = pending_fade_ms {
            inner.last_tick = Some(now);
            schedule_auto_hide_timer(delay_ms, &inner.fade_timer_active, window, cx);
        } else {
            inner.last_tick = None;
        }

        let empty_geom = ScrollbarGeometry {
            thumb_start: style.track_padding,
            thumb_length: 0.0,
            track_length: 0.0,
            max_offset: 0.0,
        };
        let geom_y = if axis.allows_y() {
            ScrollbarGeometry::compute(off_y, vh, vh + max_y, &style)
        } else {
            empty_geom
        };
        let geom_x = if axis.allows_x() {
            ScrollbarGeometry::compute(off_x, vw, vw + max_x, &style)
        } else {
            empty_geom
        };

        NativeSnapshot {
            y: NativeAxisSnap {
                geom: geom_y,
                opacity: inner.y.visibility.opacity(),
                track: inner.y,
            },
            x: NativeAxisSnap {
                geom: geom_x,
                opacity: inner.x.visibility.opacity(),
                track: inner.x,
            },
            page_holding: inner.page_hold.active,
        }
    }
}

#[derive(Clone, Copy)]
struct NativeAxisSnap {
    geom: ScrollbarGeometry,
    opacity: f32,
    track: NativeTrackState,
}

#[derive(Clone, Copy)]
struct NativeSnapshot {
    y: NativeAxisSnap,
    x: NativeAxisSnap,
    page_holding: bool,
}

/// Interactive scrollbar wrapper returned by [`ScrollableExt::with_scrollbar`],
/// [`ScrollableExt::vertical_scrollbar`], and [`ScrollableExt::with_scrollbars`].
#[derive(IntoElement)]
pub struct ScrollbarWrapper {
    id: ElementId,
    handle: ScrollHandle,
    axis: ScrollAxis,
    layout: ScrollbarLayout,
    track_click: TrackClickBehavior,
    theme: ScrollbarTheme,
    thumb_renderer: Option<ThumbRenderer>,
    style: StyleRefinement,
    child: AnyElement,
}

impl ScrollbarWrapper {
    fn new(
        id: impl Into<ElementId>,
        handle: ScrollHandle,
        axis: ScrollAxis,
        child: impl IntoElement,
    ) -> Self {
        // Default to `size_full()` so `.with_scrollbar(...)` never collapses in flex
        // layouts; callers can still override width/height via `Styled` methods.
        let mut default_box = div().size_full();
        let default_style = std::mem::take(default_box.style());
        Self {
            id: id.into(),
            handle,
            axis,
            layout: ScrollbarLayout::Overlay,
            track_click: TrackClickBehavior::Jump,
            theme: ScrollbarTheme::default(),
            thumb_renderer: None,
            style: default_style,
            child: child.into_any_element(),
        }
    }

    /// Sets the full [`ScrollbarTheme`] preset or custom theme.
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

impl Styled for ScrollbarWrapper {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for ScrollbarWrapper {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state_entity =
            window.use_keyed_state((self.id.clone(), "native-sb-state"), cx, |_window, _cx| {
                NativeScrollbarState::new()
            });
        let state = state_entity.read(cx).clone();
        let snap = state.sync_and_tick(
            &self.handle,
            self.axis,
            self.theme.always_visible,
            window,
            cx,
        );
        let theme = self.theme;

        let show_y = self.axis.allows_y() && snap.y.geom.is_scrollable();
        let show_x = self.axis.allows_x() && snap.x.geom.is_scrollable();
        let corner_gap = if show_y && show_x {
            theme.track_hit_width
        } else {
            0.0
        };
        state.inner.borrow_mut().corner_gap = corner_gap;

        let mut content_box = div().size_full().min_h_0().min_w_0();
        if self.layout == ScrollbarLayout::Reserved {
            if show_y {
                content_box = content_box.pr(px(theme.track_hit_width));
            }
            if show_x {
                content_box = content_box.pb(px(theme.track_hit_width));
            }
        }
        let content_box = content_box.child(self.child);

        let move_state = state.clone();
        let move_handle = self.handle.clone();
        let up_state = state.clone();
        let up_fast_state = state.clone();

        let mut outer = div();
        *outer.style() = self.style;
        let mut wrapper = outer
            .relative()
            .overflow_hidden()
            .min_h_0()
            .min_w_0()
            .on_mouse_up(MouseButton::Left, move |_event, window, _cx| {
                handle_native_drag_end(&up_fast_state, window);
            })
            .child(content_box);

        if snap.y.track.dragging || snap.x.track.dragging || snap.page_holding {
            wrapper = wrapper.child(build_window_drag_capture(
                move |event, window| {
                    handle_native_drag_move(&move_state, &move_handle, event, window);
                },
                move |window| handle_native_drag_end(&up_state, window),
            ));
        }

        if show_y {
            wrapper = wrapper.child(build_native_track_y(
                (self.id.clone(), "native-sb-y"),
                &state,
                &self.handle,
                snap.y,
                theme,
                self.track_click,
                corner_gap,
                self.thumb_renderer.as_ref(),
            ));
        }
        if show_x {
            wrapper = wrapper.child(build_native_track_x(
                (self.id, "native-sb-x"),
                &state,
                &self.handle,
                snap.x,
                theme,
                self.track_click,
                corner_gap,
                self.thumb_renderer.as_ref(),
            ));
        }

        wrapper
    }
}

fn handle_native_drag_move(
    state: &NativeScrollbarState,
    gpui_handle: &ScrollHandle,
    event: &gpui::MouseMoveEvent,
    window: &mut Window,
) {
    let mut inner = state.inner.borrow_mut();
    // O(1) fast exit on every non-dragging mouse move: avoids 3 GPUI ScrollHandle RefCell borrows.
    if !inner.y.dragging && !inner.x.dragging && !inner.page_hold.active {
        return;
    }
    if event.pressed_button != Some(MouseButton::Left) {
        let mut changed = inner.page_hold.cancel();
        if inner.y.dragging {
            inner.y.dragging = false;
            inner.y.visibility.set_dragging(false);
            changed = true;
        }
        if inner.x.dragging {
            inner.x.dragging = false;
            inner.x.visibility.set_dragging(false);
            changed = true;
        }
        if changed {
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
    if !inner.y.dragging && !inner.x.dragging {
        return;
    }

    let bounds = gpui_handle.bounds();
    let max_off = gpui_handle.max_offset();
    let cur_off = gpui_handle.offset();
    let mut next_x = -f32::from(cur_off.x);
    let mut next_y = -f32::from(cur_off.y);

    let gap = inner.corner_gap;
    if inner.y.dragging {
        let vh = (f32::from(bounds.size.height) - gap).max(0.0);
        let max_y = f32::from(max_off.height).max(0.0);
        let geom = ScrollbarGeometry::compute(next_y, vh, vh + max_y, &inner.style);
        let dy = pointer_y - inner.y.drag_start_pos;
        next_y = (inner.y.drag_start_offset + geom.scroll_delta_for_drag(dy)).clamp(0.0, max_y);
        inner.y.last_offset = next_y;
    }

    if inner.x.dragging {
        let vw = (f32::from(bounds.size.width) - gap).max(0.0);
        let max_x = f32::from(max_off.width).max(0.0);
        let geom = ScrollbarGeometry::compute(next_x, vw, vw + max_x, &inner.style);
        let dx = pointer_x - inner.x.drag_start_pos;
        next_x = (inner.x.drag_start_offset + geom.scroll_delta_for_drag(dx)).clamp(0.0, max_x);
        inner.x.last_offset = next_x;
    }

    gpui_handle.set_offset(point(px(-next_x), px(-next_y)));
    window.refresh();
}

fn handle_native_drag_end(state: &NativeScrollbarState, window: &mut Window) {
    let mut inner = state.inner.borrow_mut();
    let mut changed = inner.page_hold.cancel();
    if inner.y.dragging {
        inner.y.dragging = false;
        inner.y.visibility.set_dragging(false);
        changed = true;
    }
    if inner.x.dragging {
        inner.x.dragging = false;
        inner.x.visibility.set_dragging(false);
        changed = true;
    }
    if changed {
        inner.last_tick = Some(Instant::now());
        window.refresh();
    }
}

fn step_native_page_hold(
    state: &NativeScrollbarState,
    gpui_handle: &ScrollHandle,
    generation: u64,
    window: &mut Window,
) -> bool {
    let mut inner = state.inner.borrow_mut();
    if !inner.page_hold.active || inner.page_hold.generation != generation {
        return false;
    }
    let bounds = gpui_handle.bounds();
    let max_off = gpui_handle.max_offset();
    let cur_off = gpui_handle.offset();
    let mut cur_x = (-f32::from(cur_off.x)).max(0.0);
    let mut cur_y = (-f32::from(cur_off.y)).max(0.0);
    let pointer = inner.page_hold.pointer_pos;
    let dir = inner.page_hold.direction;

    if inner.page_hold.is_vertical {
        let vh = (f32::from(bounds.size.height) - inner.corner_gap).max(0.0);
        let max_y = f32::from(max_off.height).max(0.0);
        let geom = ScrollbarGeometry::compute(cur_y, vh, vh + max_y, &inner.style);
        let local_y = pointer - f32::from(bounds.origin.y);
        if !page_hold_should_continue(local_y, geom, dir) {
            inner.page_hold.active = false;
            return false;
        }
        let next = compute_track_click_target(local_y, cur_y, vh, geom, TrackClickBehavior::Page);
        if (next - cur_y).abs() <= f32::EPSILON {
            inner.page_hold.active = false;
            return false;
        }
        cur_y = next;
        inner.y.last_offset = cur_y;
        inner.y.visibility.on_scroll_activity();
    } else {
        let vw = (f32::from(bounds.size.width) - inner.corner_gap).max(0.0);
        let max_x = f32::from(max_off.width).max(0.0);
        let geom = ScrollbarGeometry::compute(cur_x, vw, vw + max_x, &inner.style);
        let local_x = pointer - f32::from(bounds.origin.x);
        if !page_hold_should_continue(local_x, geom, dir) {
            inner.page_hold.active = false;
            return false;
        }
        let next = compute_track_click_target(local_x, cur_x, vw, geom, TrackClickBehavior::Page);
        if (next - cur_x).abs() <= f32::EPSILON {
            inner.page_hold.active = false;
            return false;
        }
        cur_x = next;
        inner.x.last_offset = cur_x;
        inner.x.visibility.on_scroll_activity();
    }

    gpui_handle.set_offset(point(px(-cur_x), px(-cur_y)));
    inner.last_tick = Some(Instant::now());
    window.refresh();
    true
}

fn resolve_track_colors(snap: NativeAxisSnap, theme: ScrollbarTheme) -> (f32, Hsla, Hsla) {
    let effective_opacity = if theme.always_visible {
        1.0
    } else {
        snap.opacity
    };
    let active = snap.track.hovered || snap.track.dragging;
    let thickness =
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

    (thickness, thumb_color, track_color)
}

#[allow(clippy::too_many_arguments)]
fn build_native_track_y(
    track_id: (ElementId, &'static str),
    state: &NativeScrollbarState,
    gpui_handle: &ScrollHandle,
    snap: NativeAxisSnap,
    theme: ScrollbarTheme,
    track_click: TrackClickBehavior,
    corner_gap: f32,
    thumb_renderer: Option<&ThumbRenderer>,
) -> impl IntoElement {
    let (thumb_w, thumb_color, track_color) = resolve_track_colors(snap, theme);
    let hover_state = state.clone();
    let down_state = state.clone();
    let down_handle = gpui_handle.clone();

    let style = state.inner.borrow().style;
    let render_geom =
        geometry_with_corner_gap(snap.geom, snap.track.last_offset, corner_gap, &style);

    div()
        .id(track_id)
        .absolute()
        .top_0()
        .right_0()
        .bottom(px(corner_gap))
        .w(px(theme.track_hit_width))
        .bg(track_color)
        .on_hover(move |is_hovered, window, _cx| {
            let mut inner = hover_state.inner.borrow_mut();
            inner.y.hovered = *is_hovered;
            inner.y.visibility.set_hovered(*is_hovered);
            inner.last_tick = Some(Instant::now());
            window.refresh();
        })
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            let mut inner = down_state.inner.borrow_mut();
            let visible =
                theme.always_visible || inner.y.hovered || inner.y.visibility.opacity() > 0.05;
            if !visible {
                return;
            }
            cx.stop_propagation();
            let bounds = down_handle.bounds();
            let max_off = down_handle.max_offset();
            let cur_off = down_handle.offset();
            let cur_x = -f32::from(cur_off.x);
            let mut cur_y = (-f32::from(cur_off.y)).max(0.0);
            let vh = (f32::from(bounds.size.height) - inner.corner_gap).max(0.0);
            let max_y = f32::from(max_off.height).max(0.0);
            let geom = ScrollbarGeometry::compute(cur_y, vh, vh + max_y, &inner.style);
            let local_y = f32::from(event.position.y - bounds.origin.y);
            let on_thumb =
                local_y >= geom.thumb_start && local_y <= geom.thumb_start + geom.thumb_length;

            let mut start_page_hold = None;
            if !on_thumb {
                cur_y = compute_track_click_target(local_y, cur_y, vh, geom, track_click);
                down_handle.set_offset(point(px(-cur_x), px(-cur_y)));
                inner.y.last_offset = cur_y;
                if track_click == TrackClickBehavior::Page {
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
                }
            }
            if on_thumb || track_click == TrackClickBehavior::Jump {
                inner.page_hold.cancel();
                inner.y.dragging = true;
                inner.y.drag_start_pos = f32::from(event.position.y);
                inner.y.drag_start_offset = cur_y;
                inner.y.visibility.set_dragging(true);
            }
            inner.last_tick = Some(Instant::now());
            drop(inner);
            if let Some(generation) = start_page_hold {
                let repeat_state = down_state.clone();
                let repeat_handle = down_handle.clone();
                spawn_page_hold_repeat(window, cx, move |window| {
                    step_native_page_hold(&repeat_state, &repeat_handle, generation, window)
                });
            }
            window.refresh();
        })
        .child(render_thumb_element(
            ThumbRenderState {
                is_vertical: true,
                thumb_length: render_geom.thumb_length,
                thickness: thumb_w,
                opacity: if theme.always_visible {
                    1.0
                } else {
                    snap.track.visibility.opacity()
                },
                hover_progress: snap.track.hover_progress,
                hovered: snap.track.hovered,
                dragging: snap.track.dragging,
                theme,
            },
            render_geom.thumb_start,
            thumb_color,
            thumb_renderer,
        ))
}

#[allow(clippy::too_many_arguments)]
fn build_native_track_x(
    track_id: (ElementId, &'static str),
    state: &NativeScrollbarState,
    gpui_handle: &ScrollHandle,
    snap: NativeAxisSnap,
    theme: ScrollbarTheme,
    track_click: TrackClickBehavior,
    corner_gap: f32,
    thumb_renderer: Option<&ThumbRenderer>,
) -> impl IntoElement {
    let (thumb_h, thumb_color, track_color) = resolve_track_colors(snap, theme);
    let hover_state = state.clone();
    let down_state = state.clone();
    let down_handle = gpui_handle.clone();

    let style = state.inner.borrow().style;
    let render_geom =
        geometry_with_corner_gap(snap.geom, snap.track.last_offset, corner_gap, &style);

    div()
        .id(track_id)
        .absolute()
        .left_0()
        .right(px(corner_gap))
        .bottom_0()
        .h(px(theme.track_hit_width))
        .bg(track_color)
        .on_hover(move |is_hovered, window, _cx| {
            let mut inner = hover_state.inner.borrow_mut();
            inner.x.hovered = *is_hovered;
            inner.x.visibility.set_hovered(*is_hovered);
            inner.last_tick = Some(Instant::now());
            window.refresh();
        })
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            let mut inner = down_state.inner.borrow_mut();
            let visible =
                theme.always_visible || inner.x.hovered || inner.x.visibility.opacity() > 0.05;
            if !visible {
                return;
            }
            cx.stop_propagation();
            let bounds = down_handle.bounds();
            let max_off = down_handle.max_offset();
            let cur_off = down_handle.offset();
            let mut cur_x = (-f32::from(cur_off.x)).max(0.0);
            let cur_y = -f32::from(cur_off.y);
            let vw = (f32::from(bounds.size.width) - inner.corner_gap).max(0.0);
            let max_x = f32::from(max_off.width).max(0.0);
            let geom = ScrollbarGeometry::compute(cur_x, vw, vw + max_x, &inner.style);
            let local_x = f32::from(event.position.x - bounds.origin.x);
            let on_thumb =
                local_x >= geom.thumb_start && local_x <= geom.thumb_start + geom.thumb_length;

            let mut start_page_hold = None;
            if !on_thumb {
                cur_x = compute_track_click_target(local_x, cur_x, vw, geom, track_click);
                down_handle.set_offset(point(px(-cur_x), px(-cur_y)));
                inner.x.last_offset = cur_x;
                if track_click == TrackClickBehavior::Page {
                    let dir = if local_x < geom.thumb_start {
                        -1.0
                    } else {
                        1.0
                    };
                    let generation = inner
                        .page_hold
                        .start(false, f32::from(event.position.x), dir);
                    start_page_hold = Some(generation);
                } else {
                    inner.page_hold.cancel();
                }
            }
            if on_thumb || track_click == TrackClickBehavior::Jump {
                inner.page_hold.cancel();
                inner.x.dragging = true;
                inner.x.drag_start_pos = f32::from(event.position.x);
                inner.x.drag_start_offset = cur_x;
                inner.x.visibility.set_dragging(true);
            }
            inner.last_tick = Some(Instant::now());
            drop(inner);
            if let Some(generation) = start_page_hold {
                let repeat_state = down_state.clone();
                let repeat_handle = down_handle.clone();
                spawn_page_hold_repeat(window, cx, move |window| {
                    step_native_page_hold(&repeat_state, &repeat_handle, generation, window)
                });
            }
            window.refresh();
        })
        .child(render_thumb_element(
            ThumbRenderState {
                is_vertical: false,
                thumb_length: render_geom.thumb_length,
                thickness: thumb_h,
                opacity: if theme.always_visible {
                    1.0
                } else {
                    snap.track.visibility.opacity()
                },
                hover_progress: snap.track.hover_progress,
                hovered: snap.track.hovered,
                dragging: snap.track.dragging,
                theme,
            },
            render_geom.thumb_start,
            thumb_color,
            thumb_renderer,
        ))
}
