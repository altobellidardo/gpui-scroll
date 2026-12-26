//! 100,000 variable-height items showcase for `gpui_scroll::VirtualList`.
//!
//! Run with: `cargo run --example virtual_list --release`

mod common;

use common::{
    bg_canvas, bg_inset, bg_surface, bg_surface_hover, bg_toolbar, border_strong, border_subtle,
    brand_lockup, canvas_shadow, control_button, text_muted, text_primary, text_secondary,
};
use gpui::{
    App, AppContext, Bounds, Context, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Styled, TaskExt, Window, WindowBounds, WindowOptions, div, hsla, px, rgb, size,
};
use gpui_scroll::{
    ScrollAlign, ScrollbarMarker, ScrollbarTheme, StickToBottom, VirtualListHandle, virtual_list,
};

const INITIAL_ITEMS: usize = 100_000;

struct VirtualDemo {
    list: VirtualListHandle,
    markers: Vec<ScrollbarMarker>,
    smooth: bool,
    always_visible: bool,
}

impl VirtualDemo {
    fn new() -> Self {
        let list = VirtualListHandle::new(INITIAL_ITEMS, 64.0)
            .with_stick_to_bottom(StickToBottom::enabled(24.0));

        // Colored track markers across the 100,000 items (coral errors, amber warnings).
        let mut markers = Vec::new();
        for step in 1..=22 {
            let pos = (step as f32) / 23.0;
            let color = if step % 3 == 0 {
                hsla(0.97, 0.85, 0.62, 0.90)
            } else {
                hsla(0.10, 0.92, 0.56, 0.78)
            };
            markers.push(ScrollbarMarker::new(pos, color).height(3.0));
        }

        list.jump_to_index(0, ScrollAlign::Start);

        Self {
            list,
            markers,
            smooth: true,
            always_visible: true,
        }
    }

    fn render_header(&self, cx: &Context<Self>) -> impl IntoElement {
        let rendered_count = self.list.visible_range(4).len();
        let total_items = self.list.len();
        let pct = (self.list.progress() * 100.0).round();

        div()
            .flex()
            .items_center()
            .justify_between()
            .px_5()
            .py_3()
            .bg(bg_toolbar())
            .border_b_1()
            .border_color(border_subtle())
            .child(brand_lockup(
                "VirtualList · 100k",
                format!("Rendering {rendered_count} / {total_items} · {pct:.0}%"),
            ))
            .child(self.render_controls(cx))
    }

    fn render_controls(&self, cx: &Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(control_button(
                "jump-0",
                "#0",
                false,
                |this: &mut Self, w, _| {
                    this.list.scroll_to_index(0, ScrollAlign::Start);
                    w.refresh();
                },
                cx,
            ))
            .child(control_button(
                "jump-50k",
                "#50,000",
                false,
                |this: &mut Self, w, _| {
                    this.list.scroll_to_index(50_000, ScrollAlign::Center);
                    w.refresh();
                },
                cx,
            ))
            .child(control_button(
                "jump-end",
                "Bottom",
                false,
                |this: &mut Self, w, _| {
                    this.list.scroll_to_bottom();
                    w.refresh();
                },
                cx,
            ))
            .child(control_button(
                "append-item",
                "+ Append",
                false,
                |this: &mut Self, w, _| {
                    this.list.set_item_count(this.list.len() + 1);
                    w.refresh();
                },
                cx,
            ))
            .child(control_button(
                "toggle-smooth",
                if self.smooth {
                    "Smooth: ON"
                } else {
                    "Smooth: OFF"
                },
                self.smooth,
                |this: &mut Self, _, _| this.smooth = !this.smooth,
                cx,
            ))
            .child(control_button(
                "toggle-bar",
                if self.always_visible {
                    "Bar: Always"
                } else {
                    "Bar: Auto"
                },
                self.always_visible,
                |this: &mut Self, _, _| this.always_visible = !this.always_visible,
                cx,
            ))
    }
}

fn render_log_row(ix: usize) -> impl IntoElement {
    let is_error = ix % 37 == 0;
    let is_warn = !is_error && ix % 11 == 0;

    let (badge, pill_bg, text_col, border_col) = if is_error {
        (
            "ERROR",
            hsla(0.97, 0.85, 0.60, 0.16),
            rgb(0xfb_71_85),
            hsla(0.97, 0.70, 0.50, 0.35),
        )
    } else if is_warn {
        (
            "WARN",
            hsla(0.10, 0.90, 0.55, 0.15),
            rgb(0xfb_bf_24),
            hsla(0.10, 0.75, 0.48, 0.32),
        )
    } else {
        (
            "INFO",
            hsla(0.08, 0.12, 0.50, 0.14),
            text_secondary(),
            hsla(0.08, 0.10, 0.16, 1.0),
        )
    };

    let mut card = div()
        .w_full()
        .max_w(px(740.0))
        .p_3p5()
        .rounded_xl()
        .bg(bg_surface())
        .border_1()
        .border_color(border_col)
        .hover(|s| s.bg(bg_surface_hover()).border_color(border_strong()))
        .flex()
        .flex_col()
        .gap_1p5()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded_md()
                                .bg(pill_bg)
                                .text_xs()
                                .text_color(text_col)
                                .child(badge),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(text_primary())
                                .child(SharedString::from(format!("Event #{ix:06}"))),
                        ),
                )
                .child(div().text_xs().text_color(text_muted()).child("O(log n)")),
        );

    if is_warn {
        card =
            card.child(div().text_xs().text_color(rgb(0xfc_d3_4d)).child(
                "Variable-height warning row — auto-measured into Fenwick tree without jank.",
            ));
    } else if is_error {
        card = card
            .child(div().text_xs().text_color(rgb(0xfd_a4_af)).child(
                "Tall stack-trace row — scroll anchoring keeps the viewport rock-solid.",
            ))
            .child(
                div()
                    .p_2p5()
                    .rounded_lg()
                    .bg(bg_inset())
                    .border_1()
                    .border_color(border_subtle())
                    .text_xs()
                    .text_color(text_secondary())
                    .child("at gpui_scroll::virtual_list::VirtualMetrics::index_at_offset\nat gpui_scroll::gpui_virtual::VirtualList::render"),
            );
    }

    div()
        .w_full()
        .flex()
        .justify_center()
        .px_6()
        .py_1()
        .child(card)
}

impl Render for VirtualDemo {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = if self.always_visible {
            ScrollbarTheme::always_visible()
        } else {
            ScrollbarTheme::macos()
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(bg_canvas())
            .child(self.render_header(cx))
            .child(
                virtual_list("main-virtual-list", &self.list, |ix, _window, _cx| {
                    render_log_row(ix)
                })
                .flex_1()
                .w_full()
                .overscan(4)
                .smooth(self.smooth)
                .scroll_shadows(true)
                .shadow_color(canvas_shadow())
                .shadow_height(52.0)
                .scrollbar_theme(theme)
                .markers(self.markers.clone())
                .drag_badge(|ix| SharedString::from(format!("Event #{ix:06}"))),
            )
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(980.0), px(680.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..WindowOptions::default()
            },
            |_window, cx| cx.new(|_| VirtualDemo::new()),
        )
        .detach_and_log_err(cx);
    });
}
