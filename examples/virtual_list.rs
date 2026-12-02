//! 100,000 variable-height items showcase for `gpui_scroll::VirtualList`.
//!
//! Run with: `cargo run --example virtual_list --release`

use gpui::{
    App, AppContext, Application, Bounds, Context, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Window, WindowBounds, WindowOptions,
    div, hsla, px, rgb, size,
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
        let list = VirtualListHandle::new(INITIAL_ITEMS, 56.0)
            .with_stick_to_bottom(StickToBottom::enabled(24.0));

        // Sample colored markers across the 100,000 items (errors in red, warnings in amber).
        let mut markers = Vec::new();
        for step in 1..=20 {
            let pos = (step as f32) / 21.0;
            let color = if step % 3 == 0 {
                hsla(0.0, 0.85, 0.60, 0.90)
            } else {
                hsla(0.11, 0.90, 0.58, 0.75)
            };
            markers.push(ScrollbarMarker::new(pos, color).height(3.0));
        }

        // Start at the top so users immediately see item #0 and can jump anywhere.
        list.jump_to_index(0, ScrollAlign::Start);

        Self {
            list,
            markers,
            smooth: true,
            always_visible: true,
        }
    }

    fn button(
        id: &'static str,
        label: &'static str,
        active: bool,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id)
            .px_3()
            .py_1()
            .rounded_md()
            .text_sm()
            .cursor_pointer()
            .bg(if active {
                rgb(0x63_66_f1)
            } else {
                rgb(0x1f_24_33)
            })
            .text_color(if active {
                rgb(0xff_ff_ff)
            } else {
                rgb(0xcb_d5_e1)
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                on_click(this, window, cx);
                cx.notify();
            }))
            .child(label)
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rendered_count = self.list.visible_range(4).len();
        let total_items = self.list.len();
        let pct = (self.list.progress() * 100.0).round();

        div()
            .flex()
            .items_center()
            .justify_between()
            .px_4()
            .py_3()
            .bg(rgb(0x14_18_24))
            .border_b_1()
            .border_color(rgb(0x25_2b_3d))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_base()
                            .text_color(rgb(0xf8_fa_fc))
                            .child("gpui-scroll · VirtualList"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x94_a3_b8))
                            .child(SharedString::from(format!(
                                "Rendering {rendered_count} / {total_items} items · {pct:.0}%"
                            ))),
                    ),
            )
            .child(self.render_controls(cx))
    }

    fn render_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(Self::button(
                "jump-0",
                "#0",
                false,
                |this, window, _| {
                    this.list.scroll_to_index(0, ScrollAlign::Start);
                    window.refresh();
                },
                cx,
            ))
            .child(Self::button(
                "jump-50k",
                "#50,000",
                false,
                |this, window, _| {
                    this.list.scroll_to_index(50_000, ScrollAlign::Center);
                    window.refresh();
                },
                cx,
            ))
            .child(Self::button(
                "jump-end",
                "Bottom",
                false,
                |this, window, _| {
                    this.list.scroll_to_bottom();
                    window.refresh();
                },
                cx,
            ))
            .child(Self::button(
                "append-item",
                "+ Append",
                false,
                |this, window, _| {
                    let next = this.list.len() + 1;
                    this.list.set_item_count(next);
                    window.refresh();
                },
                cx,
            ))
            .child(Self::button(
                "toggle-smooth",
                if self.smooth {
                    "Smooth: ON"
                } else {
                    "Smooth: OFF"
                },
                self.smooth,
                |this, _, _| this.smooth = !this.smooth,
                cx,
            ))
            .child(Self::button(
                "toggle-bar",
                if self.always_visible {
                    "Bar: Always"
                } else {
                    "Bar: Auto"
                },
                self.always_visible,
                |this, _, _| this.always_visible = !this.always_visible,
                cx,
            ))
    }
}

fn render_log_row(ix: usize) -> impl IntoElement {
    let is_error = ix % 37 == 0;
    let is_warn = !is_error && ix % 11 == 0;

    let (badge, badge_bg, border_hex) = if is_error {
        ("ERROR", rgb(0x99_1b_1b), rgb(0x7f_1d_1d))
    } else if is_warn {
        ("WARN", rgb(0x92_40_0e), rgb(0x78_35_0f))
    } else {
        ("INFO", rgb(0x1e_29_3b), rgb(0x25_2b_3d))
    };

    let mut row = div()
        .mx_4()
        .my_1()
        .p_3()
        .rounded_lg()
        .bg(rgb(0x17_1c_2a))
        .border_1()
        .border_color(border_hex)
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .px_2()
                        .py_0p5()
                        .rounded_sm()
                        .bg(badge_bg)
                        .text_xs()
                        .text_color(rgb(0xf8_fa_fc))
                        .child(badge),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(0xf1_f5_f9))
                        .child(SharedString::from(format!("Event #{ix:06}"))),
                ),
        );

    if is_warn {
        row = row.child(
            div()
                .text_xs()
                .text_color(rgb(0xfc_d3_4d))
                .child("Medium variable-height row: auto-measured into Fenwick tree in O(log n)."),
        );
    } else if is_error {
        row = row
            .child(div().text_xs().text_color(rgb(0xfc_a5_a5)).child(
                "Tall variable-height stack trace row — scroll anchoring keeps the viewport stable.",
            ))
            .child(
                div()
                    .p_2()
                    .rounded_sm()
                    .bg(rgb(0x11_15_20))
                    .text_xs()
                    .text_color(rgb(0x94_a3_b8))
                    .child("at gpui_scroll::virtual_list::VirtualMetrics::index_at_offset (O(log n))\nat gpui_scroll::gpui_virtual::VirtualList::render"),
            );
    }

    row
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
            .bg(rgb(0x0f_11_1a))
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
                .shadow_color(hsla(0.64, 0.27, 0.06, 0.95))
                .shadow_height(48.0)
                .scrollbar_theme(theme)
                .markers(self.markers.clone()),
            )
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(980.0), px(680.0)), cx);
        let _ = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..WindowOptions::default()
            },
            |_window, cx| cx.new(|_| VirtualDemo::new()),
        );
    });
}
