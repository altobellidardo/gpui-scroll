//! Minimal example demonstrating `gpui-scroll` core primitives.
//!
//! Run with: `cargo run --example basic --no-default-features`

use gpui_scroll::{ScrollState, StickToBottom, VirtualMetrics, WheelDelta};

fn main() {
    let mut metrics = VirtualMetrics::new(50_000, 44.0);
    metrics.set_measured_height(10, 120.0);
    metrics.set_measured_height(11, 88.0);

    let mut state = ScrollState::new().with_stick_to_bottom(StickToBottom::enabled(24.0));
    state.update_bounds(600.0, metrics.total_height());

    println!(
        "Total height: {:.1}px | Initial offset (pinned bottom): {:.1}px",
        metrics.total_height(),
        state.offset()
    );

    // Simulate scrolling up 3 wheel lines
    state.on_wheel(WheelDelta::Lines(-3.0));
    for _ in 0..30 {
        state.tick(1.0 / 120.0);
    }

    let visible = metrics.visible_range(state.offset(), 600.0, 2);
    let geom = state.scrollbar_geometry();
    println!(
        "Offset: {:.1}px | Visible items: {:?} | Thumb: start={:.1}px len={:.1}px",
        state.offset(),
        visible,
        geom.thumb_start,
        geom.thumb_length
    );
}
