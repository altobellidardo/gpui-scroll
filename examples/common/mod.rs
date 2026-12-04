//! Shared design system for `gpui-scroll` desktop showcase examples.
//!
//! Implements the **Warm Graphite & Signal Amber** dark-only palette from `DESIGN.md`
//! across `native_scrollbar`, `scroll_area`, `virtual_list`, and `scroll_driven`.

#![allow(dead_code)]

use gpui::{
    Context, Hsla, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString,
    StatefulInteractiveElement, Styled, Window, div, hsla, px, rgb,
};

// Surface hierarchy (Warm Graphite dark-only theme — DESIGN.md)
pub fn bg_canvas() -> Rgba {
    rgb(0x0c_0c_0b)
}
pub fn bg_toolbar() -> Hsla {
    hsla(0.08, 0.08, 0.06, 0.94)
}
pub fn bg_surface() -> Rgba {
    rgb(0x14_13_11)
}
pub fn bg_surface_hover() -> Rgba {
    rgb(0x1c_1a_17)
}
pub fn bg_inset() -> Rgba {
    rgb(0x09_09_08)
}

// Borders (warm hairlines)
pub fn border_subtle() -> Rgba {
    rgb(0x23_21_1e)
}
pub fn border_strong() -> Rgba {
    rgb(0x36_32_2d)
}

// Text hierarchy (warm alabaster & taupe)
pub fn text_primary() -> Rgba {
    rgb(0xf5_f2_ec)
}
pub fn text_secondary() -> Rgba {
    rgb(0xa6_9f_95)
}
pub fn text_muted() -> Rgba {
    rgb(0x70_6a_61)
}

// Accent & semantics (Signal Amber + Instrument Sage)
pub fn accent() -> Rgba {
    rgb(0xe8_7b_35)
}
pub fn accent_soft() -> Hsla {
    hsla(0.065, 0.79, 0.56, 0.16)
}
pub fn accent_text() -> Rgba {
    rgb(0xf2_9e_63)
}
pub fn emerald() -> Rgba {
    rgb(0x52_b7_88)
}

/// Edge shadow color matched to `bg_canvas()` for seamless content fade-out.
pub fn canvas_shadow() -> Hsla {
    hsla(0.08, 0.08, 0.045, 0.96)
}

/// Consistent brand lockup shown on the left side of every example toolbar.
pub fn brand_lockup(
    demo_name: &'static str,
    telemetry: impl Into<SharedString>,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().w(px(8.0)).h(px(8.0)).rounded_full().bg(accent()))
                .child(
                    div()
                        .text_sm()
                        .text_color(text_primary())
                        .child("gpui-scroll"),
                )
                .child(div().text_sm().text_color(text_muted()).child("/"))
                .child(div().text_sm().text_color(accent_text()).child(demo_name)),
        )
        .child(
            div()
                .px_2p5()
                .py_0p5()
                .rounded_full()
                .bg(bg_inset())
                .border_1()
                .border_color(border_subtle())
                .text_xs()
                .text_color(text_secondary())
                .child(telemetry.into()),
        )
}

/// Segmented control wrapper for mutually-exclusive options (e.g. scrollbar presets).
pub fn segmented_group() -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_0p5()
        .p_0p5()
        .rounded_full()
        .bg(bg_inset())
        .border_1()
        .border_color(border_subtle())
}

/// Tactile pill button with hover and active-press states.
pub fn control_button<V: 'static>(
    id: &'static str,
    label: &'static str,
    active: bool,
    on_click: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> impl IntoElement {
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_full()
        .text_xs()
        .cursor_pointer()
        .bg(if active { accent() } else { bg_surface() })
        .border_1()
        .border_color(if active { accent() } else { border_subtle() })
        .text_color(if active {
            rgb(0x12_0d_09)
        } else {
            text_secondary()
        })
        .hover(move |s| {
            if active {
                s.bg(rgb(0xf2_8d_4b))
            } else {
                s.bg(bg_surface_hover())
                    .border_color(border_strong())
                    .text_color(text_primary())
            }
        })
        .active(|s| s.opacity(0.84))
        .on_click(cx.listener(move |this, _, window, cx| {
            on_click(this, window, cx);
            cx.notify();
        }))
        .child(label)
}

/// Compact item inside a [`segmented_group`].
pub fn segment_item<V: 'static>(
    id: &'static str,
    label: &'static str,
    active: bool,
    on_click: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> impl IntoElement {
    div()
        .id(id)
        .px_2p5()
        .py_0p5()
        .rounded_full()
        .text_xs()
        .cursor_pointer()
        .bg(if active {
            bg_surface_hover()
        } else {
            bg_inset()
        })
        .text_color(if active { text_primary() } else { text_muted() })
        .hover(move |s| {
            if active {
                s
            } else {
                s.text_color(text_secondary())
            }
        })
        .active(|s| s.opacity(0.84))
        .on_click(cx.listener(move |this, _, window, cx| {
            on_click(this, window, cx);
            cx.notify();
        }))
        .child(label)
}
