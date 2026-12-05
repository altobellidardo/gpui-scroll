//! Public scrollbar theming, axis/layout enums, custom thumb render state,
//! and GPUI `ScrollDelta` adapters.

use std::rc::Rc;

use gpui::{AnyElement, Hsla, hsla};

use crate::physics::WheelDelta;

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

/// Scrollable axes supported by [`crate::ScrollArea`] and [`crate::ScrollbarWrapper`].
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

/// Visual theme for the overlay scrollbar rendered by [`crate::ScrollArea`].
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
