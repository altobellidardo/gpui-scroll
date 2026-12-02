//! Shared design system for `gpui-scroll` desktop showcase examples.
//!
//! Keeps palette, typography hierarchy, segmented controls, and hairline borders
//! cohesive across `scroll_area`, `virtual_list`, and `scroll_driven`.

#![allow(dead_code)]

use gpui::{
    Context, Hsla, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString,
    StatefulInteractiveElement, Styled, Window, div, hsla, px, rgb,
};

// Surface hierarchy (Obsidian dark theme)
pub fn bg_canvas() -> Rgba {
    rgb(0x0a_0b_0f)
}
pub fn bg_toolbar() -> Hsla {
    hsla(0.64, 0.20, 0.06, 0.94)
}
pub fn bg_surface() -> Rgba {
    rgb(0x12_14_1d)
}
pub fn bg_surface_hover() -> Rgba {
    rgb(0x17_1a_26)
}
pub fn bg_inset() -> Rgba {
    rgb(0x000d_0f16)
}

// Borders
pub fn border_subtle() -> Rgba {
    rgb(0x1f_24_33)
}
pub fn border_strong() -> Rgba {
    rgb(0x2e_36_4d)
}

// Text hierarchy
pub fn text_primary() -> Rgba {
    rgb(0xf4_f6_fb)
}
pub fn text_secondary() -> Rgba {
    rgb(0x94_a0_b8)
}
pub fn text_muted() -> Rgba {
    rgb(0x5e_68_80)
}

// Accent & semantics
pub fn accent() -> Rgba {
    rgb(0x63_66_f1)
}
pub fn accent_soft() -> Hsla {
    hsla(0.66, 0.84, 0.65, 0.16)
}
pub fn accent_text() -> Rgba {
    rgb(0xa5_b4_fc)
}
pub fn emerald() -> Rgba {
    rgb(0x10_b9_81)
}

/// Edge shadow color matched to `bg_canvas()` for seamless content fade-out.
pub fn canvas_shadow() -> Hsla {
    hsla(0.64, 0.25, 0.04, 0.96)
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
        .rounded_lg()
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
        .px_2p5()
        .py_1()
        .rounded_md()
        .text_xs()
        .cursor_pointer()
        .bg(if active { accent() } else { rgb(0x18_1c_28) })
        .border_1()
        .border_color(if active { accent() } else { border_subtle() })
        .text_color(if active {
            rgb(0xff_ff_ff)
        } else {
            text_secondary()
        })
        .hover(move |s| {
            if active {
                s.bg(rgb(0x73_76_f5))
            } else {
                s.bg(rgb(0x22_27_38)).text_color(text_primary())
            }
        })
        .active(|s| s.opacity(0.82))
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
        .rounded_md()
        .text_xs()
        .cursor_pointer()
        .bg(if active { rgb(0x23_28_3b) } else { bg_inset() })
        .text_color(if active { text_primary() } else { text_muted() })
        .hover(move |s| {
            if active {
                s
            } else {
                s.text_color(text_secondary())
            }
        })
        .active(|s| s.opacity(0.82))
        .on_click(cx.listener(move |this, _, window, cx| {
            on_click(this, window, cx);
            cx.notify();
        }))
        .child(label)
}
