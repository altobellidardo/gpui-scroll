use std::cell::RefCell;

use gpui_scroll::{
    Easing, ScrollAlign, ScrollRange, ScrollState, ScrollTimeline, ViewRange, ViewTimeline,
    VirtualMetrics, WheelDelta,
};

thread_local! {
    static SCROLLS: RefCell<Vec<ScrollState>> = const { RefCell::new(Vec::new()) };
    static VLISTS: RefCell<Vec<VirtualMetrics>> = const { RefCell::new(Vec::new()) };
}

fn with_scroll<R>(id: u32, default: R, f: impl FnOnce(&ScrollState) -> R) -> R {
    SCROLLS.with(|s| {
        let borrow = s.borrow();
        borrow.get(id as usize).map_or(default, f)
    })
}

fn with_scroll_mut<R>(id: u32, default: R, f: impl FnOnce(&mut ScrollState) -> R) -> R {
    SCROLLS.with(|s| {
        let mut borrow = s.borrow_mut();
        borrow.get_mut(id as usize).map_or(default, f)
    })
}

fn with_vlist<R>(id: u32, default: R, f: impl FnOnce(&VirtualMetrics) -> R) -> R {
    VLISTS.with(|v| {
        let borrow = v.borrow();
        borrow.get(id as usize).map_or(default, f)
    })
}

fn with_vlist_mut<R>(id: u32, default: R, f: impl FnOnce(&mut VirtualMetrics) -> R) -> R {
    VLISTS.with(|v| {
        let mut borrow = v.borrow_mut();
        borrow.get_mut(id as usize).map_or(default, f)
    })
}

// ---------------------------------------------------------------------------
// ScrollState API
// ---------------------------------------------------------------------------

#[unsafe(no_mangle)]
pub extern "C" fn scroll_create() -> u32 {
    SCROLLS.with(|s| {
        let mut borrow = s.borrow_mut();
        let id = borrow.len() as u32;
        borrow.push(ScrollState::new());
        id
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_update_bounds(id: u32, viewport: f32, content: f32) {
    with_scroll_mut(id, (), |st| st.update_bounds(viewport, content));
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_on_wheel_px(id: u32, delta_px: f32) -> f32 {
    with_scroll_mut(id, 0.0, |st| st.on_wheel(WheelDelta::Pixels(delta_px)))
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_scroll_to(id: u32, offset: f32) {
    with_scroll_mut(id, (), |st| st.scroll_to(offset));
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_jump_to(id: u32, offset: f32) {
    with_scroll_mut(id, (), |st| st.jump_to(offset));
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_tick(id: u32, dt_secs: f32) -> u32 {
    with_scroll_mut(id, 0, |st| u32::from(st.tick(dt_secs)))
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_offset(id: u32) -> f32 {
    with_scroll(id, 0.0, ScrollState::offset)
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_max_offset(id: u32) -> f32 {
    with_scroll(id, 0.0, |st| st.scrollbar_geometry().max_offset)
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_is_animating(id: u32) -> u32 {
    with_scroll(id, 0, |st| u32::from(st.is_scroll_animating()))
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_set_hovered(id: u32, hovered: u32) {
    with_scroll_mut(id, (), |st| st.visibility_mut().set_hovered(hovered != 0));
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_set_dragging(id: u32, dragging: u32) {
    with_scroll_mut(id, (), |st| st.visibility_mut().set_dragging(dragging != 0));
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_opacity(id: u32) -> f32 {
    with_scroll(id, 0.0, ScrollState::scrollbar_opacity)
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_thumb_start(id: u32) -> f32 {
    with_scroll(id, 0.0, |st| st.scrollbar_geometry().thumb_start)
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_thumb_length(id: u32) -> f32 {
    with_scroll(id, 0.0, |st| st.scrollbar_geometry().thumb_length)
}

#[unsafe(no_mangle)]
pub extern "C" fn scroll_drag_delta(id: u32, drag_px: f32) -> f32 {
    with_scroll(id, 0.0, |st| {
        st.scrollbar_geometry().scroll_delta_for_drag(drag_px)
    })
}

// ---------------------------------------------------------------------------
// VirtualMetrics API (Fenwick-tree O(log n) 100k+ variable-height rows)
// ---------------------------------------------------------------------------

#[unsafe(no_mangle)]
pub extern "C" fn vlist_create(count: u32, default_height: f32) -> u32 {
    VLISTS.with(|v| {
        let mut borrow = v.borrow_mut();
        let id = borrow.len() as u32;
        let mut metrics = VirtualMetrics::new(count as usize, default_height);
        // Deterministic variable heights matching the desktop virtual_list example
        for i in 0..count as usize {
            let h = if i % 50 == 0 {
                34.0 // section header
            } else if i % 7 == 0 {
                84.0 // tall multiline card
            } else if i % 3 == 0 {
                60.0 // medium row
            } else {
                44.0 // compact row
            };
            metrics.set_measured_height(i, h);
        }
        borrow.push(metrics);
        id
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn vlist_total_height(id: u32) -> f32 {
    with_vlist(id, 0.0, VirtualMetrics::total_height)
}

#[unsafe(no_mangle)]
pub extern "C" fn vlist_item_offset(id: u32, index: u32) -> f32 {
    with_vlist(id, 0.0, |m| m.item_offset(index as usize))
}

#[unsafe(no_mangle)]
pub extern "C" fn vlist_item_height(id: u32, index: u32) -> f32 {
    with_vlist(id, 0.0, |m| m.item_height(index as usize).unwrap_or(0.0))
}

#[unsafe(no_mangle)]
pub extern "C" fn vlist_visible_start(id: u32, offset: f32, viewport: f32, overscan: u32) -> u32 {
    with_vlist(id, 0, |m| {
        m.visible_range(offset, viewport, overscan as usize).start as u32
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn vlist_visible_end(id: u32, offset: f32, viewport: f32, overscan: u32) -> u32 {
    with_vlist(id, 0, |m| {
        m.visible_range(offset, viewport, overscan as usize).end as u32
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn vlist_index_at_offset(id: u32, offset: f32) -> u32 {
    with_vlist(id, 0, |m| m.index_at_offset(offset) as u32)
}

#[unsafe(no_mangle)]
pub extern "C" fn vlist_offset_for_index(
    id: u32,
    index: u32,
    current: f32,
    viewport: f32,
) -> f32 {
    with_vlist(id, 0.0, |m| {
        m.offset_for_index(index as usize, current, viewport, ScrollAlign::Start)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn vlist_set_height(id: u32, index: u32, height: f32) {
    with_vlist_mut(id, (), |m| {
        m.set_measured_height(index as usize, height);
    });
}

// ---------------------------------------------------------------------------
// ScrollTimeline & ViewTimeline API
// ---------------------------------------------------------------------------

#[unsafe(no_mangle)]
pub extern "C" fn timeline_progress(offset: f32, max_offset: f32, reduced: u32) -> f32 {
    ScrollTimeline::new(offset, max_offset)
        .with_reduced_motion(reduced != 0)
        .progress(&ScrollRange::Percent(0.0..1.0))
}

#[unsafe(no_mangle)]
pub extern "C" fn timeline_map_px(
    offset: f32,
    max_offset: f32,
    start_px: f32,
    end_px: f32,
    from: f32,
    to: f32,
    reduced: u32,
) -> f32 {
    ScrollTimeline::new(offset, max_offset)
        .with_reduced_motion(reduced != 0)
        .map(
            &ScrollRange::Pixels(start_px..end_px),
            from..to,
            Easing::EaseOutCubic,
        )
}

#[unsafe(no_mangle)]
pub extern "C" fn view_entry_exit_opacity(
    item_top: f32,
    item_h: f32,
    scroll_offset: f32,
    viewport_h: f32,
    reduced: u32,
) -> f32 {
    ViewTimeline::new(item_top, item_h, scroll_offset, viewport_h)
        .with_reduced_motion(reduced != 0)
        .entry_exit_opacity(Easing::EaseOutCubic)
}

#[unsafe(no_mangle)]
pub extern "C" fn view_map_entry(
    item_top: f32,
    item_h: f32,
    scroll_offset: f32,
    viewport_h: f32,
    from: f32,
    to: f32,
    reduced: u32,
) -> f32 {
    ViewTimeline::new(item_top, item_h, scroll_offset, viewport_h)
        .with_reduced_motion(reduced != 0)
        .map(ViewRange::Entry, from..to, Easing::EaseOutCubic)
}
