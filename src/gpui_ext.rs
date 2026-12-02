//! GPUI integration helpers (enabled with the `gpui` feature).

use crate::physics::WheelDelta;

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
