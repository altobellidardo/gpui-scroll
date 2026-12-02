//! GPUI integration: `ScrollArea`, `ScrollAreaHandle`, and customizable `ScrollbarTheme`.
//!
//! Enabled by default via the `gpui` Cargo feature.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, ElementId, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement,
    RenderOnce, ScrollHandle, StatefulInteractiveElement, StyleRefinement, Styled, Window, div,
    hsla, linear_color_stop, linear_gradient, point, px,
};

use crate::physics::{SmoothScrollConfig, WheelDelta};
use crate::scrollbar::{ScrollbarGeometry, ScrollbarStyle};
use crate::state::{ScrollChaining, ScrollState, StickToBottom};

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

    /// Windows 11-inspired overlay scrollbar: subtle rounded bar with soft hover track.
    #[must_use]
    pub fn windows() -> Self {
        Self {
            thumb_color: hsla(0.0, 0.0, 0.60, 0.65),
            thumb_hover_color: hsla(0.0, 0.0, 0.72, 0.88),
            thumb_drag_color: hsla(0.0, 0.0, 0.82, 0.96),
            track_color: hsla(0.0, 0.0, 1.0, 0.03),
            track_hover_color: hsla(0.0, 0.0, 1.0, 0.09),
            thickness: 7.0,
            hover_thickness: 10.0,
            track_hit_width: 16.0,
            border_radius: 4.0,
            margin_right: 2.0,
            always_visible: false,
        }
    }

    /// Minimalist hairline scrollbar with zero track chrome.
    #[must_use]
    pub fn minimal() -> Self {
        Self {
            thumb_color: hsla(0.60, 0.85, 0.68, 0.55),
            thumb_hover_color: hsla(0.60, 0.90, 0.74, 0.90),
            thumb_drag_color: hsla(0.60, 0.95, 0.80, 1.0),
            track_color: hsla(0.0, 0.0, 0.0, 0.0),
            track_hover_color: hsla(0.0, 0.0, 0.0, 0.0),
            thickness: 4.0,
            hover_thickness: 6.0,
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
}

#[derive(Debug)]
struct ScrollAreaInner {
    gpui_handle: ScrollHandle,
    state: ScrollState,
    hovered: bool,
    dragging: bool,
    hover_progress: f32,
    drag_start_y: f32,
    drag_start_offset: f32,
    last_tick: Option<Instant>,
}

/// Cloneable controller for a GPUI [`ScrollArea`].
///
/// Store this handle on your view struct to persist scroll state across frames
/// and trigger programmatic scrolling (`scroll_to`, `scroll_to_top`, `scroll_to_bottom`).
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
                hovered: false,
                dragging: false,
                hover_progress: 0.0,
                drag_start_y: 0.0,
                drag_start_offset: 0.0,
                last_tick: None,
            })),
        }
    }

    /// Configures smooth scroll physics on this handle.
    #[must_use]
    pub fn with_physics(self, config: SmoothScrollConfig) -> Self {
        let mut inner = self.inner.borrow_mut();
        let current = inner.state.clone().with_physics(config);
        inner.state = current;
        drop(inner);
        self
    }

    /// Configures scrollbar timing and minimum thumb geometry on this handle.
    #[must_use]
    pub fn with_scrollbar_style(self, style: ScrollbarStyle) -> Self {
        let mut inner = self.inner.borrow_mut();
        let current = inner.state.clone().with_scrollbar_style(style);
        inner.state = current;
        drop(inner);
        self
    }

    /// Configures nested scroll chaining behavior on this handle.
    #[must_use]
    pub fn with_chaining(self, chaining: ScrollChaining) -> Self {
        let mut inner = self.inner.borrow_mut();
        let current = inner.state.clone().with_chaining(chaining);
        inner.state = current;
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

    /// Smoothly animates to `offset_y` pixels from the top.
    pub fn scroll_to(&self, offset_y: f32) {
        let mut inner = self.inner.borrow_mut();
        let delta = offset_y - inner.state.offset();
        inner.state.on_wheel(WheelDelta::Pixels(delta));
        inner.last_tick = Some(Instant::now());
    }

    /// Immediately jumps to `offset_y` pixels from the top without animation.
    pub fn jump_to(&self, offset_y: f32) {
        let mut inner = self.inner.borrow_mut();
        let max_offset = inner.state.scrollbar_geometry().max_offset;
        let clamped = if offset_y.is_finite() {
            offset_y.clamp(0.0, max_offset)
        } else {
            0.0
        };
        let delta = clamped - inner.state.offset();
        inner.state.on_wheel(WheelDelta::Pixels(delta));
        inner.state.tick(10.0);
        let current_x = inner.gpui_handle.offset().x;
        let y = inner.state.offset();
        inner.gpui_handle.set_offset(point(current_x, px(-y)));
    }

    /// Smoothly scrolls to the top (`0.0`).
    pub fn scroll_to_top(&self) {
        self.scroll_to(0.0);
    }

    /// Smoothly scrolls to the bottom (`max_offset`).
    pub fn scroll_to_bottom(&self) {
        let max = self.max_offset();
        self.scroll_to(max);
    }

    fn sync_and_tick(
        &self,
        smooth: bool,
        window: &mut Window,
    ) -> (ScrollbarGeometry, f32, f32, bool, bool) {
        let mut inner = self.inner.borrow_mut();
        let bounds = inner.gpui_handle.bounds();
        let max_offset_size = inner.gpui_handle.max_offset();
        let viewport_h = f32::from(bounds.size.height).max(0.0);
        let max_y = f32::from(max_offset_size.height).max(0.0);
        let content_h = viewport_h + max_y;

        if viewport_h > 0.0 {
            inner.state.update_bounds(viewport_h, content_h);
        }

        let now = Instant::now();
        let dt_secs = inner
            .last_tick
            .map_or(1.0 / 120.0, |prev| (now - prev).as_secs_f32().min(0.05));

        let still_animating_scroll = if smooth {
            inner.state.tick(dt_secs)
        } else {
            // Settle scroll immediately while still advancing scrollbar auto-hide fade.
            let _ = inner.state.tick(10.0);
            inner.state.tick(dt_secs)
        };

        // Smoothly interpolate hover thickness progress over ~100ms.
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

        if still_animating_scroll || still_animating_hover {
            inner.last_tick = Some(now);
            window.request_animation_frame();
        } else {
            inner.last_tick = None;
        }

        let current_x = inner.gpui_handle.offset().x;
        let offset_y = inner.state.offset();
        inner
            .gpui_handle
            .set_offset(point(current_x, px(-offset_y)));

        let geom = inner.state.scrollbar_geometry();
        let opacity = inner.state.scrollbar_opacity();
        (
            geom,
            opacity,
            inner.hover_progress,
            inner.hovered,
            inner.dragging,
        )
    }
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
    smooth: bool,
    overlay_scrollbar: bool,
    scroll_shadows: bool,
    shadow_color: Hsla,
    shadow_height: f32,
    theme: ScrollbarTheme,
    chaining: Option<ScrollChaining>,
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
            smooth: true,
            overlay_scrollbar: true,
            scroll_shadows: false,
            shadow_color: hsla(0.0, 0.0, 0.0, 0.40),
            shadow_height: 24.0,
            theme: ScrollbarTheme::default(),
            chaining: None,
            style: StyleRefinement::default(),
            children: Vec::new(),
        }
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
            let updated = inner.state.clone().with_chaining(chaining);
            inner.state = updated;
        }

        let (geom, raw_opacity, hover_progress, hovered, dragging) =
            self.handle.sync_and_tick(self.smooth, window);
        let gpui_handle = self.handle.gpui_handle();
        let theme = self.theme;
        let smooth = self.smooth;

        // Wheel event handler (replaces GPUI's raw jump with our smooth integrator).
        let wheel_handle = self.handle.clone();
        let move_handle = self.handle.clone();
        let up_handle = self.handle.clone();
        let up_out_handle = self.handle.clone();

        let mut outer = div();
        *outer.style() = self.style;
        let outer = outer.relative().overflow_hidden().min_h_0().min_w_0();

        let track_id = (self.id.clone(), "track");
        // Intercept wheel events on an inner child wrapper so they run in Bubble
        // phase *before* GPUI's built-in `overflow_y_scroll()` listener on the
        // parent viewport (which would otherwise jump the raw offset immediately).
        let content_interceptor = div()
            .w_full()
            .on_scroll_wheel(move |event, window, cx| {
                let delta = from_gpui_scroll_delta_y(event.delta);
                let mut inner = wheel_handle.inner.borrow_mut();
                let leftover = inner.state.on_wheel(delta);
                if !smooth {
                    let _ = inner.state.tick(10.0);
                    let current_x = inner.gpui_handle.offset().x;
                    let y = inner.state.offset();
                    inner.gpui_handle.set_offset(point(current_x, px(-y)));
                }
                inner.last_tick = Some(Instant::now());

                if leftover.abs() < f32::EPSILON {
                    cx.stop_propagation();
                }
                window.refresh();
            })
            .children(self.children);

        let inner_viewport = div()
            .id(self.id)
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&gpui_handle)
            .child(content_interceptor);

        let mut wrapper = outer
            .on_mouse_move(move |event, window, _cx| {
                handle_drag_move(&move_handle, f32::from(event.position.y), window);
            })
            .on_mouse_up(MouseButton::Left, move |_event, window, _cx| {
                handle_drag_end(&up_handle, window);
            })
            .on_mouse_up_out(MouseButton::Left, move |_event, window, _cx| {
                handle_drag_end(&up_out_handle, window);
            })
            .child(inner_viewport);

        if self.scroll_shadows && geom.is_scrollable() {
            let offset = self.handle.offset();
            let dist_bottom = self.handle.distance_from_bottom();
            let h = self.shadow_height.max(1.0);

            if offset > 0.5 {
                let top_alpha = (offset / h).clamp(0.0, 1.0);
                wrapper = wrapper.child(build_edge_shadow(true, h, self.shadow_color, top_alpha));
            }
            if dist_bottom > 0.5 {
                let bottom_alpha = (dist_bottom / h).clamp(0.0, 1.0);
                wrapper =
                    wrapper.child(build_edge_shadow(false, h, self.shadow_color, bottom_alpha));
            }
        }

        if self.overlay_scrollbar && geom.is_scrollable() {
            wrapper = wrapper.child(build_scrollbar_track(
                track_id,
                &self.handle,
                geom,
                raw_opacity,
                hover_progress,
                hovered,
                dragging,
                theme,
            ));
        }

        wrapper
    }
}

fn handle_drag_move(handle: &ScrollAreaHandle, pointer_y: f32, window: &mut Window) {
    let mut inner = handle.inner.borrow_mut();
    if !inner.dragging {
        return;
    }
    let dy = pointer_y - inner.drag_start_y;
    let geom = inner.state.scrollbar_geometry();
    let scroll_delta = geom.scroll_delta_for_drag(dy);
    let target = (inner.drag_start_offset + scroll_delta).clamp(0.0, geom.max_offset);
    let delta_from_current = target - inner.state.offset();
    inner.state.on_wheel(WheelDelta::Pixels(delta_from_current));
    let _ = inner.state.tick(10.0);
    let current_x = inner.gpui_handle.offset().x;
    let y = inner.state.offset();
    inner.gpui_handle.set_offset(point(current_x, px(-y)));
    window.refresh();
}

fn handle_drag_end(handle: &ScrollAreaHandle, window: &mut Window) {
    let mut inner = handle.inner.borrow_mut();
    if inner.dragging {
        inner.dragging = false;
        inner.state.visibility_mut().set_dragging(false);
        inner.last_tick = Some(Instant::now());
        window.refresh();
    }
}

fn build_edge_shadow(top: bool, height: f32, mut color: Hsla, factor: f32) -> impl IntoElement {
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

#[allow(clippy::too_many_arguments)]
fn build_scrollbar_track(
    track_id: (ElementId, &'static str),
    handle: &ScrollAreaHandle,
    geom: ScrollbarGeometry,
    raw_opacity: f32,
    hover_progress: f32,
    hovered: bool,
    dragging: bool,
    theme: ScrollbarTheme,
) -> impl IntoElement {
    let effective_opacity = if theme.always_visible {
        1.0
    } else {
        raw_opacity
    };

    let active = hovered || dragging;
    let thumb_w = theme.thickness + (theme.hover_thickness - theme.thickness) * hover_progress;

    let mut thumb_color = if dragging {
        theme.thumb_drag_color
    } else if hovered {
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
            inner.hovered = *is_hovered;
            inner.state.visibility_mut().set_hovered(*is_hovered);
            inner.last_tick = Some(Instant::now());
            window.refresh();
        })
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            cx.stop_propagation();
            let mut inner = down_handle.inner.borrow_mut();
            let bounds = inner.gpui_handle.bounds();
            let local_y = f32::from(event.position.y - bounds.origin.y);
            let geom = inner.state.scrollbar_geometry();

            let on_thumb =
                local_y >= geom.thumb_start && local_y <= geom.thumb_start + geom.thumb_length;

            if !on_thumb {
                let desired_thumb_start = local_y - geom.thumb_length * 0.5;
                let delta_px = desired_thumb_start - geom.thumb_start;
                let scroll_delta = geom.scroll_delta_for_drag(delta_px);
                inner.state.on_wheel(WheelDelta::Pixels(scroll_delta));
                let _ = inner.state.tick(10.0);
                let current_x = inner.gpui_handle.offset().x;
                let y = inner.state.offset();
                inner.gpui_handle.set_offset(point(current_x, px(-y)));
            }

            inner.dragging = true;
            inner.drag_start_y = f32::from(event.position.y);
            inner.drag_start_offset = inner.state.offset();
            inner.state.visibility_mut().set_dragging(true);
            window.refresh();
        })
        .child(
            div()
                .absolute()
                .top(px(geom.thumb_start))
                .right(px(theme.margin_right))
                .w(px(thumb_w))
                .h(px(geom.thumb_length))
                .rounded(px(theme.border_radius))
                .bg(thumb_color),
        )
}
