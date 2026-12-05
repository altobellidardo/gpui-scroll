//! GPUI integration: `ScrollArea`, `ScrollAreaHandle`, and customizable `ScrollbarTheme`.
//!
//! Enabled by default via the `gpui` Cargo feature.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, DispatchPhase, ElementId, FocusHandle, Hsla, InteractiveElement, IntoElement,
    MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, RenderOnce, ScrollHandle,
    StatefulInteractiveElement, StyleRefinement, Styled, Window, canvas, div, hsla,
    linear_color_stop, linear_gradient, point, px,
};

use crate::physics::{SmoothScrollConfig, WheelDelta};
use crate::scrollbar::{ScrollbarGeometry, ScrollbarStyle};
use crate::state::{
    EdgeThresholdTracker, ScrollChaining, ScrollLatching, ScrollState, StickToBottom,
};
use crate::timeline::ScrollTimeline;

/// Shared builder methods for scrollbar theming, layout, track click, Tailwind-style
/// shortcuts, and custom thumb rendering across `ScrollArea`, `VirtualList`, and
/// `ScrollbarWrapper`.
macro_rules! impl_scrollbar_builders {
    () => {
        /// Sets the visual [`ScrollbarTheme`] for the scrollbar.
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
    };
}
pub(crate) use impl_scrollbar_builders;

/// Visual state passed to a custom scrollbar thumb renderer (`.render_thumb(...)`).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThumbRenderState {
    /// `true` for a vertical scrollbar thumb, `false` for horizontal.
    pub is_vertical: bool,
    /// Computed thumb length along the scroll axis in pixels.
    pub thumb_length: f32,
    /// Interpolated thumb thickness across the scroll axis in pixels.
    pub thickness: f32,
    /// Effective opacity in `0.0..=1.0` (accounts for auto-hide fade and `always_visible`).
    pub opacity: f32,
    /// Smooth hover/drag expansion progress in `0.0..=1.0`.
    pub hover_progress: f32,
    /// Whether the pointer is currently hovering the scrollbar track.
    pub hovered: bool,
    /// Whether the user is currently dragging the scrollbar thumb.
    pub dragging: bool,
    /// Active [`ScrollbarTheme`] for reference colors and border radius.
    pub theme: ScrollbarTheme,
}

/// Shared custom scrollbar thumb renderer closure type.
pub type ThumbRenderer = Rc<dyn Fn(ThumbRenderState) -> AnyElement>;

static NEXT_LATCH_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct GlobalLatchState {
    latch: ScrollLatching,
    last_pointer: Option<(gpui::WindowId, f32, f32)>,
}

thread_local! {
    static LATCH_ORIGIN: Instant = Instant::now();
    static GLOBAL_LATCH: RefCell<GlobalLatchState> = RefCell::new(GlobalLatchState::default());
}

pub(crate) fn next_latch_id() -> u64 {
    NEXT_LATCH_ID.fetch_add(1, Ordering::Relaxed)
}

pub(crate) fn latch_should_handle(
    window_id: gpui::WindowId,
    container_id: u64,
    timeout_ms: f64,
    pos: (f32, f32),
) -> bool {
    let now_ms = LATCH_ORIGIN.with(|origin| origin.elapsed().as_secs_f64() * 1000.0);
    GLOBAL_LATCH.with(|cell| {
        let mut guard = cell.borrow_mut();
        if let Some((last_win, lx, ly)) = guard.last_pointer
            && (last_win != window_id || (pos.0 - lx).abs() > 6.0 || (pos.1 - ly).abs() > 6.0)
        {
            guard.latch.release();
        }
        guard.last_pointer = Some((window_id, pos.0, pos.1));
        guard.latch.set_timeout_ms(timeout_ms);
        guard.latch.should_handle(container_id, now_ms)
    })
}

pub(crate) fn latch_note_pointer_move(window_id: gpui::WindowId, pos: (f32, f32)) {
    GLOBAL_LATCH.with(|cell| {
        let mut guard = cell.borrow_mut();
        if let Some((last_win, lx, ly)) = guard.last_pointer
            && (last_win != window_id || (pos.0 - lx).abs() > 6.0 || (pos.1 - ly).abs() > 6.0)
        {
            guard.latch.release();
            guard.last_pointer = Some((window_id, pos.0, pos.1));
        }
    });
}

const PAGE_HOLD_INITIAL_DELAY: Duration = Duration::from_millis(380);
const PAGE_HOLD_REPEAT_INTERVAL: Duration = Duration::from_millis(90);

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct PageHoldState {
    pub(crate) generation: u64,
    pub(crate) active: bool,
    pub(crate) is_vertical: bool,
    pub(crate) pointer_pos: f32,
    pub(crate) direction: f32,
}

impl PageHoldState {
    pub(crate) fn start(&mut self, is_vertical: bool, pointer_pos: f32, direction: f32) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.active = true;
        self.is_vertical = is_vertical;
        self.pointer_pos = pointer_pos;
        self.direction = direction;
        self.generation
    }

    pub(crate) fn cancel(&mut self) -> bool {
        if self.active {
            self.active = false;
            self.generation = self.generation.wrapping_add(1);
            true
        } else {
            false
        }
    }
}

/// Returns `true` while `local_pos` remains on the initial `direction` side of the thumb
/// so hold-to-repeat stops cleanly once the thumb reaches the pointer (zero oscillation).
#[inline]
pub(crate) fn page_hold_should_continue(
    local_pos: f32,
    geom: ScrollbarGeometry,
    direction: f32,
) -> bool {
    if !geom.is_scrollable() {
        return false;
    }
    if direction < 0.0 {
        local_pos < geom.thumb_start
    } else {
        local_pos > geom.thumb_start + geom.thumb_length
    }
}

/// Spawns a lightweight background timer loop that repeats page steps while the user
/// holds down the mouse button on an empty scrollbar track in `TrackClickBehavior::Page` mode.
pub(crate) fn spawn_page_hold_repeat(
    window: &Window,
    cx: &App,
    mut step: impl FnMut(&mut Window) -> bool + 'static,
) {
    window
        .spawn(cx, async move |cx| {
            cx.background_executor()
                .timer(PAGE_HOLD_INITIAL_DELAY)
                .await;
            loop {
                let keep_going = cx.update(|window, _| step(window)).unwrap_or(false);
                if !keep_going {
                    break;
                }
                cx.background_executor()
                    .timer(PAGE_HOLD_REPEAT_INTERVAL)
                    .await;
            }
        })
        .detach();
}

#[inline]
pub(crate) fn wake_frame_clock(last_tick: &mut Option<Instant>, was_animating: bool) {
    if !was_animating || last_tick.is_none() {
        *last_tick = Some(Instant::now());
    }
}

/// Mounts a zero-size canvas during `paint` that captures mouse move/up events
/// across the entire GPUI window while a scrollbar thumb drag is active.
pub(crate) fn build_window_drag_capture(
    on_move: impl Fn(&MouseMoveEvent, &mut Window) + 'static,
    on_up: impl Fn(&mut Window) + 'static,
) -> gpui::Canvas<()> {
    canvas(
        |_, _, _| {},
        move |_, (), window, _cx| {
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, _cx| {
                if phase == DispatchPhase::Bubble {
                    on_move(event, window);
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, _cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                    on_up(window);
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// Schedules a single background timer for `delay_ms` so the UI burns 0% CPU/GPU
/// during `auto_hide_delay_ms` before waking once to run the fade-out animation.
pub(crate) fn schedule_auto_hide_timer(
    delay_ms: f32,
    timer_active: &Rc<Cell<bool>>,
    window: &Window,
    cx: &App,
) {
    if timer_active.get() || !delay_ms.is_finite() || delay_ms <= 0.0 {
        return;
    }
    timer_active.set(true);
    let active = timer_active.clone();
    let wait = Duration::from_millis(delay_ms.ceil().max(1.0) as u64);
    window
        .spawn(cx, async move |cx| {
            cx.background_executor().timer(wait).await;
            active.set(false);
            let _ = cx.update(|window, _| window.refresh());
        })
        .detach();
}

/// Resolved per-frame scrollbar colors, thickness, and visibility for all GPUI widgets.
#[derive(Clone, Copy)]
pub(crate) struct ScrollbarVisuals {
    pub(crate) effective_opacity: f32,
    pub(crate) thickness: f32,
    pub(crate) thumb_color: Hsla,
    pub(crate) track_color: Hsla,
}

#[inline]
pub(crate) fn resolve_scrollbar_visuals(
    opacity: f32,
    hovered: bool,
    dragging: bool,
    hover_progress: f32,
    theme: ScrollbarTheme,
) -> ScrollbarVisuals {
    let effective_opacity = if theme.always_visible { 1.0 } else { opacity };
    let active = hovered || dragging;
    let thickness = theme.thickness + (theme.hover_thickness - theme.thickness) * hover_progress;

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

    ScrollbarVisuals {
        effective_opacity,
        thickness,
        thumb_color,
        track_color,
    }
}

/// Snaps a logical pixel coordinate to the physical pixel grid (`scale_factor`).
#[inline]
pub(crate) fn snap_to_physical_px(value: f32, scale_factor: f32) -> f32 {
    let scale = scale_factor.max(1.0);
    (value * scale).round() / scale
}

/// Renders either the user's custom thumb renderer or the default styled thumb div,
/// snapping coordinates and dimensions to the physical pixel grid for `HiDPI` crispness.
pub(crate) fn render_thumb_element(
    mut state: ThumbRenderState,
    thumb_start: f32,
    thumb_color: Hsla,
    scale_factor: f32,
    renderer: Option<&ThumbRenderer>,
) -> AnyElement {
    let scale = scale_factor.max(1.0);
    let min_px = 1.0 / scale;
    let start = snap_to_physical_px(thumb_start, scale);
    let length = snap_to_physical_px(state.thumb_length, scale).max(min_px);
    let thickness = snap_to_physical_px(state.thickness, scale).max(min_px);
    let margin = snap_to_physical_px(state.theme.margin_right, scale).max(0.0);
    state.thumb_length = length;
    state.thickness = thickness;

    let base = if state.is_vertical {
        div()
            .absolute()
            .top(px(start))
            .right(px(margin))
            .w(px(thickness))
            .h(px(length))
    } else {
        div()
            .absolute()
            .left(px(start))
            .bottom(px(margin))
            .w(px(length))
            .h(px(thickness))
    };

    if let Some(render) = renderer {
        base.child(render(state)).into_any_element()
    } else {
        base.rounded(px(state.theme.border_radius))
            .bg(thumb_color)
            .into_any_element()
    }
}

/// Scrollable axes supported by [`ScrollArea`] and [`crate::ScrollbarWrapper`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ScrollbarLayout {
    /// Scrollbars float above the content with zero layout shift (default).
    #[default]
    Overlay,
    /// Reserves a dedicated gutter equal to `theme.track_hit_width` so scrollbars
    /// never overlap text or interactive buttons.
    Reserved,
}

/// Controls what happens when the user clicks on the empty scrollbar track outside the thumb.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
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
            if p.x.abs() > f32::EPSILON && (!shift_held || p.x.abs() >= p.y.abs()) {
                WheelDelta::Lines(-p.x)
            } else if shift_held {
                WheelDelta::Lines(-p.y)
            } else {
                WheelDelta::Lines(0.0)
            }
        }
        gpui::ScrollDelta::Pixels(p) => {
            let x = f32::from(p.x);
            let y = f32::from(p.y);
            if x.abs() > f32::EPSILON && (!shift_held || x.abs() >= y.abs()) {
                WheelDelta::Pixels(-x)
            } else if shift_held {
                WheelDelta::Pixels(-y)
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
#[non_exhaustive]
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

    /// Sets the interactive hit-target width of the scrollbar track in pixels.
    #[must_use]
    pub const fn track_hit_width(mut self, width: f32) -> Self {
        self.track_hit_width = width;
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
    edge_tracker: EdgeThresholdTracker,
    y_track: AxisTrackState,
    x_track: AxisTrackState,
    has_measured: bool,
    pending_scroll_y: Option<PendingScroll>,
    corner_gap: f32,
    last_tick: Option<Instant>,
    latch_id: u64,
    fade_timer_active: Rc<Cell<bool>>,
    page_hold: PageHoldState,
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

    #[allow(clippy::too_many_lines)]
    fn sync_and_tick(
        &self,
        smooth: bool,
        axis: ScrollAxis,
        always_visible: bool,
        window: &mut Window,
        cx: &App,
    ) -> TickSnapshot {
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
        let raw_dt_secs = inner
            .last_tick
            .map_or(1.0 / 120.0, |prev| (now - prev).as_secs_f32().max(0.0));
        let dt_secs = raw_dt_secs.min(0.05);

        let (vis_active_y, vis_active_x) = {
            if !smooth {
                inner.state.settle_scroll();
                inner.state_x.settle_scroll();
            }
            let _ = inner.state.tick_with_visibility_dt(dt_secs, raw_dt_secs);
            let _ = inner.state_x.tick_with_visibility_dt(dt_secs, raw_dt_secs);
            (
                !always_visible && inner.state.scrollbar_opacity() > 0.0,
                !always_visible && inner.state_x.scrollbar_opacity() > 0.0,
            )
        };

        let hover_step = (dt_secs / 0.10).clamp(0.0, 1.0);
        let active_y = inner.y_track.hovered || inner.y_track.dragging;
        let active_x = inner.x_track.hovered || inner.x_track.dragging;
        let still_animating_hover =
            step_hover(&mut inner.y_track.hover_progress, active_y, hover_step)
                | step_hover(&mut inner.x_track.hover_progress, active_x, hover_step);

        let scroll_animating =
            inner.state.is_scroll_animating() || inner.state_x.is_scroll_animating();

        let pending_y = if always_visible || !axis.allows_y() {
            None
        } else {
            inner.state.pending_fade_delay_ms()
        };
        let pending_x = if always_visible || !axis.allows_x() {
            None
        } else {
            inner.state_x.pending_fade_delay_ms()
        };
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
    offset: f32,
    geom: ScrollbarGeometry,
    style: ScrollbarStyle,
    opacity: f32,
    track: AxisTrackState,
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

    /// Configures scrollable axes (`Vertical`, `Horizontal`, or `Both`).
    #[must_use]
    pub const fn axis(mut self, axis: ScrollAxis) -> Self {
        self.axis = axis;
        self
    }

    /// Attaches a GPUI [`FocusHandle`] enabling keyboard scrolling
    /// (`ArrowUp`/`Down`/`Left`/`Right`, `PageUp`/`PageDown`, `Home`/`End`, `Space`, `Shift+Space`).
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
            let offset = snap.y.offset;
            let dist_bottom = (snap.y.geom.max_offset - offset).max(0.0);
            let mut inner = self.handle.inner.borrow_mut();
            if let Some((threshold, cb)) = self.on_reach_start
                && inner
                    .edge_tracker
                    .check_start(offset, snap.y.geom.max_offset, threshold)
            {
                window.on_next_frame(cb);
            }
            if let Some((threshold, cb)) = self.on_reach_end
                && inner
                    .edge_tracker
                    .check_end(dist_bottom, snap.y.geom.max_offset, threshold)
            {
                window.on_next_frame(cb);
            }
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

        // For Horizontal/Both axes, making `content_interceptor` a `flex_shrink_0()` flex child
        // inside a `flex_row` viewport lets wide children expand past 100% so GPUI computes a
        // non-zero `max_offset().width`; `min_h_full()` keeps empty space filling the viewport.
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

        let scale_factor = window.scale_factor().max(1.0);
        if show_y {
            wrapper = wrapper.child(build_scrollbar_track(
                track_id,
                &self.handle,
                snap.y,
                theme,
                self.track_click,
                corner_gap,
                scale_factor,
                self.thumb_renderer.as_ref(),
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
                scale_factor,
                self.thumb_renderer.as_ref(),
            ));
        }

        wrapper
    }
}

pub(crate) fn attach_vertical_shadows<E: ParentElement>(
    mut wrapper: E,
    offset: f32,
    dist_bottom: f32,
    shadow_height: f32,
    shadow_color: Hsla,
) -> E {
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
            let target = inner.state.offset() - vh * 0.85;
            go_y(&mut inner.state, target);
        }
        "space" if mods.shift && axis.allows_y() => {
            let target = inner.state.offset() - vh * 0.85;
            go_y(&mut inner.state, target);
        }
        "pagedown" | "space" if axis.allows_y() => {
            let target = inner.state.offset() + vh * 0.85;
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
    let original_vp = geom.track_length + 2.0 * style.track_padding;
    let effective_vp = (original_vp - corner_gap).max(0.0);
    ScrollbarGeometry::compute(offset, effective_vp, effective_vp + geom.max_offset, style)
}

fn handle_drag_move(handle: &ScrollAreaHandle, event: &gpui::MouseMoveEvent, window: &mut Window) {
    let mut inner = handle.inner.borrow_mut();
    if !inner.y_track.dragging && !inner.x_track.dragging && !inner.page_hold.active {
        return;
    }
    if event.pressed_button != Some(MouseButton::Left) {
        let mut changed = inner.page_hold.cancel();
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

fn handle_drag_end(handle: &ScrollAreaHandle, window: &mut Window) {
    let mut inner = handle.inner.borrow_mut();
    let mut changed = inner.page_hold.cancel();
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

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn build_horizontal_track(
    track_id: (ElementId, &'static str),
    handle: &ScrollAreaHandle,
    snap: AxisSnapshot,
    theme: ScrollbarTheme,
    track_click: TrackClickBehavior,
    corner_gap: f32,
    scale_factor: f32,
    thumb_renderer: Option<&ThumbRenderer>,
) -> impl IntoElement {
    let vis = resolve_scrollbar_visuals(
        snap.opacity,
        snap.track.hovered,
        snap.track.dragging,
        snap.track.hover_progress,
        theme,
    );

    let hover_handle = handle.clone();
    let down_handle = handle.clone();
    let render_geom = geometry_with_corner_gap(snap.geom, snap.offset, corner_gap, &snap.style);

    let mut track = div()
        .id(track_id)
        .absolute()
        .left_0()
        .right(px(corner_gap))
        .bottom_0()
        .h(px(theme.track_hit_width))
        .bg(vis.track_color)
        .on_hover(move |is_hovered, window, _cx| {
            let mut inner = hover_handle.inner.borrow_mut();
            let was_animating =
                inner.state.is_scroll_animating() || inner.state_x.is_scroll_animating();
            inner.x_track.hovered = *is_hovered;
            inner.state_x.visibility_mut().set_hovered(*is_hovered);
            wake_frame_clock(&mut inner.last_tick, was_animating);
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
            let mut start_page_hold = None;
            if !on_thumb {
                let target = compute_track_click_target(
                    local_x,
                    inner.state_x.offset(),
                    f32::from(bounds.size.width),
                    geom,
                    track_click,
                );
                if track_click == TrackClickBehavior::Page {
                    let was_animating =
                        inner.state.is_scroll_animating() || inner.state_x.is_scroll_animating();
                    inner.state_x.scroll_to(target);
                    wake_frame_clock(&mut inner.last_tick, was_animating);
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
                    inner.state_x.jump_to(target);
                    let x = inner.state_x.offset();
                    let y = inner.state.offset();
                    inner.gpui_handle.set_offset(point(px(-x), px(-y)));
                }
            }
            if on_thumb || track_click == TrackClickBehavior::Jump {
                inner.page_hold.cancel();
                inner.x_track.dragging = true;
                inner.x_track.drag_start_pos = f32::from(event.position.x);
                inner.x_track.drag_start_offset = inner.state_x.offset();
                inner.state_x.visibility_mut().set_dragging(true);
                inner.last_tick = Some(Instant::now());
            }
            drop(inner);
            if let Some(generation) = start_page_hold {
                let repeat_handle = down_handle.clone();
                spawn_page_hold_repeat(window, cx, move |window| {
                    step_area_page_hold(&repeat_handle, generation, window)
                });
            }
            window.refresh();
        });
    if vis.effective_opacity > 0.001 {
        track = track.child(render_thumb_element(
            ThumbRenderState {
                is_vertical: false,
                thumb_length: render_geom.thumb_length,
                thickness: vis.thickness,
                opacity: vis.effective_opacity,
                hover_progress: snap.track.hover_progress,
                hovered: snap.track.hovered,
                dragging: snap.track.dragging,
                theme,
            },
            render_geom.thumb_start,
            vis.thumb_color,
            scale_factor,
            thumb_renderer,
        ));
    }
    track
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

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn build_scrollbar_track(
    track_id: (ElementId, &'static str),
    handle: &ScrollAreaHandle,
    snap: AxisSnapshot,
    theme: ScrollbarTheme,
    track_click: TrackClickBehavior,
    corner_gap: f32,
    scale_factor: f32,
    thumb_renderer: Option<&ThumbRenderer>,
) -> impl IntoElement {
    let vis = resolve_scrollbar_visuals(
        snap.opacity,
        snap.track.hovered,
        snap.track.dragging,
        snap.track.hover_progress,
        theme,
    );

    let hover_handle = handle.clone();
    let down_handle = handle.clone();
    let render_geom = geometry_with_corner_gap(snap.geom, snap.offset, corner_gap, &snap.style);

    let mut track = div()
        .id(track_id)
        .absolute()
        .top_0()
        .right_0()
        .bottom(px(corner_gap))
        .w(px(theme.track_hit_width))
        .bg(vis.track_color)
        .on_hover(move |is_hovered, window, _cx| {
            let mut inner = hover_handle.inner.borrow_mut();
            let was_animating =
                inner.state.is_scroll_animating() || inner.state_x.is_scroll_animating();
            inner.y_track.hovered = *is_hovered;
            inner.state.visibility_mut().set_hovered(*is_hovered);
            wake_frame_clock(&mut inner.last_tick, was_animating);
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

            let mut start_page_hold = None;
            if !on_thumb {
                let target = compute_track_click_target(
                    local_y,
                    inner.state.offset(),
                    f32::from(bounds.size.height),
                    geom,
                    track_click,
                );
                if track_click == TrackClickBehavior::Page {
                    let was_animating =
                        inner.state.is_scroll_animating() || inner.state_x.is_scroll_animating();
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
                    let x = inner.state_x.offset();
                    let y = inner.state.offset();
                    inner.gpui_handle.set_offset(point(px(-x), px(-y)));
                }
            }

            if on_thumb || track_click == TrackClickBehavior::Jump {
                inner.page_hold.cancel();
                inner.y_track.dragging = true;
                inner.y_track.drag_start_pos = f32::from(event.position.y);
                inner.y_track.drag_start_offset = inner.state.offset();
                inner.state.visibility_mut().set_dragging(true);
                inner.last_tick = Some(Instant::now());
            }
            drop(inner);
            if let Some(generation) = start_page_hold {
                let repeat_handle = down_handle.clone();
                spawn_page_hold_repeat(window, cx, move |window| {
                    step_area_page_hold(&repeat_handle, generation, window)
                });
            }
            window.refresh();
        });
    if vis.effective_opacity > 0.001 {
        track = track.child(render_thumb_element(
            ThumbRenderState {
                is_vertical: true,
                thumb_length: render_geom.thumb_length,
                thickness: vis.thickness,
                opacity: vis.effective_opacity,
                hover_progress: snap.track.hover_progress,
                hovered: snap.track.hovered,
                dragging: snap.track.dragging,
                theme,
            },
            render_geom.thumb_start,
            vis.thumb_color,
            scale_factor,
            thumb_renderer,
        ));
    }
    track
}

fn step_area_page_hold(handle: &ScrollAreaHandle, generation: u64, window: &mut Window) -> bool {
    let mut inner = handle.inner.borrow_mut();
    if !inner.page_hold.active || inner.page_hold.generation != generation {
        return false;
    }
    let bounds = inner.gpui_handle.bounds();
    let gap = inner.corner_gap;
    let pointer = inner.page_hold.pointer_pos;
    let dir = inner.page_hold.direction;
    let was_animating = inner.state.is_scroll_animating() || inner.state_x.is_scroll_animating();

    if inner.page_hold.is_vertical {
        let local_y = pointer - f32::from(bounds.origin.y);
        let target_offset = inner.state.target();
        let style = inner.state.scrollbar_style();
        let geom =
            geometry_with_corner_gap(inner.state.scrollbar_geometry(), target_offset, gap, &style);
        if !page_hold_should_continue(local_y, geom, dir) {
            inner.page_hold.active = false;
            return false;
        }
        let next = compute_track_click_target(
            local_y,
            target_offset,
            f32::from(bounds.size.height),
            geom,
            TrackClickBehavior::Page,
        );
        if (next - target_offset).abs() <= f32::EPSILON {
            inner.page_hold.active = false;
            return false;
        }
        inner.state.scroll_to(next);
    } else {
        let local_x = pointer - f32::from(bounds.origin.x);
        let target_offset = inner.state_x.target();
        let style = inner.state_x.scrollbar_style();
        let geom = geometry_with_corner_gap(
            inner.state_x.scrollbar_geometry(),
            target_offset,
            gap,
            &style,
        );
        if !page_hold_should_continue(local_x, geom, dir) {
            inner.page_hold.active = false;
            return false;
        }
        let next = compute_track_click_target(
            local_x,
            target_offset,
            f32::from(bounds.size.width),
            geom,
            TrackClickBehavior::Page,
        );
        if (next - target_offset).abs() <= f32::EPSILON {
            inner.page_hold.active = false;
            return false;
        }
        inner.state_x.scroll_to(next);
    }

    wake_frame_clock(&mut inner.last_tick, was_animating);
    window.refresh();
    true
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
        // Pointer below thumb: should continue paging downward.
        assert!(page_hold_should_continue(
            geom.thumb_start + geom.thumb_length + 40.0,
            geom,
            1.0
        ));
        // Pointer now covered by thumb (or above it): must stop to avoid oscillation.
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
        // Pointer above thumb: should continue paging upward.
        assert!(page_hold_should_continue(
            geom_mid.thumb_start - 20.0,
            geom_mid,
            -1.0
        ));
        // Pointer reached or passed by thumb: must stop.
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

        // Shift + vertical wheel maps to horizontal scroll
        let dx_shift = from_gpui_scroll_delta_x(gpui::ScrollDelta::Lines(point(0.0, -2.0)), true);
        assert_eq!(dx_shift, WheelDelta::Lines(2.0));

        // Without Shift, vertical-only wheel produces 0 horizontal delta
        let dx_plain = from_gpui_scroll_delta_x(gpui::ScrollDelta::Lines(point(0.0, -2.0)), false);
        assert_eq!(dx_plain, WheelDelta::Lines(0.0));
    }

    #[test]
    fn compute_track_click_jump_and_page_modes() {
        let style = ScrollbarStyle::default();
        let geom = ScrollbarGeometry::compute(0.0, 400.0, 2_000.0, &style);

        // Page mode steps by 85% of viewport downward
        let page_target =
            compute_track_click_target(350.0, 0.0, 400.0, geom, TrackClickBehavior::Page);
        assert!((page_target - 340.0).abs() < 1e-2);

        // Jump mode jumps well past a single page toward the end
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
        // With reduced motion enabled, progress() returns 0.0 (resting state) even at non-zero offset.
        let p = tl.progress(&crate::ScrollRange::Pixels(0.0..500.0));
        assert!(p.abs() < 1e-5);
    }
}
