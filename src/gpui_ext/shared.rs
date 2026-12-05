//! Internal `pub(crate)` primitives shared across `ScrollArea`, `ScrollbarWrapper`,
//! and `VirtualList` (constants, latching, page-hold, `HiDPI` snapping, visuals, and shadows).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, DispatchPhase, Hsla, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent,
    ParentElement, Styled, Window, canvas, div, hsla, linear_color_stop, linear_gradient, px,
};

use super::theme::{ScrollbarTheme, ThumbRenderState, ThumbRenderer, TrackClickBehavior};
use crate::physics::WheelDelta;
use crate::scrollbar::{ScrollbarGeometry, ScrollbarStyle};
use crate::state::ScrollLatching;

/// Duration (in seconds) of the scrollbar hover-thickness expansion transition.
pub(crate) const HOVER_TRANSITION_SECS: f32 = 0.10;
/// Maximum per-frame physics timestep clamp (50 ms) to keep animations stable across stalls.
pub(crate) const MAX_FRAME_DT_SECS: f32 = 0.05;
/// Fraction of the viewport scrolled on `PageUp` / `PageDown` / `Space` / `TrackClickBehavior::Page`.
pub(crate) const PAGE_STEP_RATIO: f32 = 0.85;
/// Minimum effective opacity below which the scrollbar thumb element is omitted from layout.
pub(crate) const MIN_VISIBLE_OPACITY: f32 = 0.001;
/// Minimum scrollbar opacity required to accept track clicks when not hovered or `always_visible`.
pub(crate) const MIN_INTERACTIVE_OPACITY: f32 = 0.05;
/// Pointer movement distance (in logical pixels) that releases active gesture scroll latching.
pub(crate) const LATCH_MOVE_RELEASE_PX: f32 = 6.0;

const PAGE_HOLD_INITIAL_DELAY: Duration = Duration::from_millis(380);
const PAGE_HOLD_REPEAT_INTERVAL: Duration = Duration::from_millis(90);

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

/// Shared rendering configuration passed to internal scrollbar track builders.
#[derive(Clone, Copy)]
pub(crate) struct TrackRenderConfig<'a> {
    pub(crate) theme: ScrollbarTheme,
    pub(crate) track_click: TrackClickBehavior,
    pub(crate) corner_gap: f32,
    pub(crate) scale_factor: f32,
    pub(crate) thumb_renderer: Option<&'a ThumbRenderer>,
}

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
            && (last_win != window_id
                || (pos.0 - lx).abs() > LATCH_MOVE_RELEASE_PX
                || (pos.1 - ly).abs() > LATCH_MOVE_RELEASE_PX)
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
            && (last_win != window_id
                || (pos.0 - lx).abs() > LATCH_MOVE_RELEASE_PX
                || (pos.1 - ly).abs() > LATCH_MOVE_RELEASE_PX)
        {
            guard.latch.release();
            guard.last_pointer = Some((window_id, pos.0, pos.1));
        }
    });
}

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct PageHoldState {
    pub(crate) generation: u64,
    pub(crate) active: bool,
    pub(crate) is_vertical: bool,
    pub(crate) pointer_pos: f32,
    pub(crate) direction: f32,
}

impl PageHoldState {
    pub(crate) const fn start(
        &mut self,
        is_vertical: bool,
        pointer_pos: f32,
        direction: f32,
    ) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.active = true;
        self.is_vertical = is_vertical;
        self.pointer_pos = pointer_pos;
        self.direction = direction;
        self.generation
    }

    pub(crate) const fn cancel(&mut self) -> bool {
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
            let page = (viewport_size * PAGE_STEP_RATIO).max(32.0);
            let dir = if local_pos < geom.thumb_start {
                -1.0
            } else {
                1.0
            };
            (current_offset + dir * page).clamp(0.0, geom.max_offset)
        }
    }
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

#[inline]
pub(crate) fn wheel_delta_is_nonzero(delta: WheelDelta) -> bool {
    match delta {
        WheelDelta::Lines(v) | WheelDelta::Pixels(v) => v.is_finite() && v.abs() > f32::EPSILON,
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
