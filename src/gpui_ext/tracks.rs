//! Vertical and horizontal overlay scrollbar track builders for [`super::ScrollArea`].

use std::time::Instant;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, point, px,
};

use super::shared::{
    MIN_INTERACTIVE_OPACITY, MIN_VISIBLE_OPACITY, TrackRenderConfig, compute_track_click_target,
    geometry_with_corner_gap, page_hold_should_continue, render_thumb_element,
    resolve_scrollbar_visuals, spawn_page_hold_repeat, wake_frame_clock,
};
use super::theme::{ScrollbarTheme, ThumbRenderState, TrackClickBehavior};
use super::{AxisSnapshot, ScrollAreaHandle};

pub(super) fn build_area_track(
    is_vertical: bool,
    track_id: (ElementId, &'static str),
    handle: &ScrollAreaHandle,
    snap: AxisSnapshot,
    cfg: TrackRenderConfig<'_>,
) -> impl IntoElement {
    let vis = resolve_scrollbar_visuals(
        snap.opacity,
        snap.track.hovered,
        snap.track.dragging,
        snap.track.hover_progress,
        cfg.theme,
    );
    let hover_handle = handle.clone();
    let down_handle = handle.clone();
    let render_geom = geometry_with_corner_gap(snap.geom, snap.offset, cfg.corner_gap, &snap.style);
    let theme = cfg.theme;
    let track_click = cfg.track_click;

    let positioned = if is_vertical {
        div()
            .id(track_id)
            .absolute()
            .top_0()
            .right_0()
            .bottom(px(cfg.corner_gap))
            .w(px(theme.track_hit_width))
    } else {
        div()
            .id(track_id)
            .absolute()
            .left_0()
            .right(px(cfg.corner_gap))
            .bottom_0()
            .h(px(theme.track_hit_width))
    };

    let mut track = positioned
        .bg(vis.track_color)
        .on_hover(move |is_hovered, window, _cx| {
            handle_area_track_hover(&hover_handle, is_vertical, *is_hovered, window);
        })
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            handle_area_track_mouse_down(
                &down_handle,
                is_vertical,
                theme,
                track_click,
                event,
                window,
                cx,
            );
        });

    if vis.effective_opacity > MIN_VISIBLE_OPACITY {
        track = track.child(render_thumb_element(
            ThumbRenderState {
                is_vertical,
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
            cfg.scale_factor,
            cfg.thumb_renderer,
        ));
    }
    track
}

fn handle_area_track_hover(
    handle: &ScrollAreaHandle,
    is_vertical: bool,
    is_hovered: bool,
    window: &mut Window,
) {
    let mut inner = handle.inner.borrow_mut();
    let was_animating = inner.state.is_scroll_animating() || inner.state_x.is_scroll_animating();
    if is_vertical {
        inner.y_track.hovered = is_hovered;
        inner.state.visibility_mut().set_hovered(is_hovered);
    } else {
        inner.x_track.hovered = is_hovered;
        inner.state_x.visibility_mut().set_hovered(is_hovered);
    }
    wake_frame_clock(&mut inner.last_tick, was_animating);
    window.refresh();
}

fn handle_area_track_mouse_down(
    handle: &ScrollAreaHandle,
    is_vertical: bool,
    theme: ScrollbarTheme,
    track_click: TrackClickBehavior,
    event: &MouseDownEvent,
    window: &mut Window,
    cx: &mut App,
) {
    let mut inner = handle.inner.borrow_mut();
    let visible = if is_vertical {
        theme.always_visible
            || inner.y_track.hovered
            || inner.state.scrollbar_opacity() > MIN_INTERACTIVE_OPACITY
    } else {
        theme.always_visible
            || inner.x_track.hovered
            || inner.state_x.scrollbar_opacity() > MIN_INTERACTIVE_OPACITY
    };
    if !visible {
        return;
    }
    cx.stop_propagation();

    let bounds = inner.gpui_handle.bounds();
    let (pointer_pos, local_pos, viewport_size) = if is_vertical {
        (
            f32::from(event.position.y),
            f32::from(event.position.y - bounds.origin.y),
            f32::from(bounds.size.height),
        )
    } else {
        (
            f32::from(event.position.x),
            f32::from(event.position.x - bounds.origin.x),
            f32::from(bounds.size.width),
        )
    };
    let was_animating = inner.state.is_scroll_animating() || inner.state_x.is_scroll_animating();
    let corner_gap = inner.corner_gap;
    let axis_state = if is_vertical {
        &mut inner.state
    } else {
        &mut inner.state_x
    };
    let style = axis_state.scrollbar_style();
    let geom = geometry_with_corner_gap(
        axis_state.scrollbar_geometry(),
        axis_state.offset(),
        corner_gap,
        &style,
    );
    let on_thumb =
        local_pos >= geom.thumb_start && local_pos <= geom.thumb_start + geom.thumb_length;

    let mut start_page_hold = None;
    let mut jumped = false;
    if !on_thumb {
        let target = compute_track_click_target(
            local_pos,
            axis_state.offset(),
            viewport_size,
            geom,
            track_click,
        );
        if track_click == TrackClickBehavior::Page {
            axis_state.scroll_to(target);
            wake_frame_clock(&mut inner.last_tick, was_animating);
            let dir = if local_pos < geom.thumb_start {
                -1.0
            } else {
                1.0
            };
            start_page_hold = Some(inner.page_hold.start(is_vertical, pointer_pos, dir));
        } else {
            axis_state.jump_to(target);
            inner.page_hold.cancel();
            jumped = true;
        }
    }
    if jumped {
        let x = inner.state_x.offset();
        let y = inner.state.offset();
        inner.gpui_handle.set_offset(point(px(-x), px(-y)));
    }
    if on_thumb || track_click == TrackClickBehavior::Jump {
        inner.page_hold.cancel();
        if is_vertical {
            inner.y_track.dragging = true;
            inner.y_track.drag_start_pos = pointer_pos;
            inner.y_track.drag_start_offset = inner.state.offset();
            inner.state.visibility_mut().set_dragging(true);
        } else {
            inner.x_track.dragging = true;
            inner.x_track.drag_start_pos = pointer_pos;
            inner.x_track.drag_start_offset = inner.state_x.offset();
            inner.state_x.visibility_mut().set_dragging(true);
        }
        inner.last_tick = Some(Instant::now());
    }
    drop(inner);

    if let Some(generation) = start_page_hold {
        let repeat_handle = handle.clone();
        spawn_page_hold_repeat(window, cx, move |window| {
            step_area_page_hold(&repeat_handle, generation, window)
        });
    }
    window.refresh();
}

pub(super) fn step_area_page_hold(
    handle: &ScrollAreaHandle,
    generation: u64,
    window: &mut Window,
) -> bool {
    let mut inner = handle.inner.borrow_mut();
    if !inner.page_hold.active || inner.page_hold.generation != generation {
        return false;
    }
    let bounds = inner.gpui_handle.bounds();
    let gap = inner.corner_gap;
    let pointer = inner.page_hold.pointer_pos;
    let dir = inner.page_hold.direction;
    let is_vertical = inner.page_hold.is_vertical;
    let was_animating = inner.state.is_scroll_animating() || inner.state_x.is_scroll_animating();

    let (local_pos, viewport_size) = if is_vertical {
        (
            pointer - f32::from(bounds.origin.y),
            f32::from(bounds.size.height),
        )
    } else {
        (
            pointer - f32::from(bounds.origin.x),
            f32::from(bounds.size.width),
        )
    };
    let axis_state = if is_vertical {
        &mut inner.state
    } else {
        &mut inner.state_x
    };
    let target_offset = axis_state.target();
    let style = axis_state.scrollbar_style();
    let geom =
        geometry_with_corner_gap(axis_state.scrollbar_geometry(), target_offset, gap, &style);
    if !page_hold_should_continue(local_pos, geom, dir) {
        inner.page_hold.active = false;
        return false;
    }
    let next = compute_track_click_target(
        local_pos,
        target_offset,
        viewport_size,
        geom,
        TrackClickBehavior::Page,
    );
    if (next - target_offset).abs() <= f32::EPSILON {
        inner.page_hold.active = false;
        return false;
    }
    axis_state.scroll_to(next);
    wake_frame_clock(&mut inner.last_tick, was_animating);
    window.refresh();
    true
}
