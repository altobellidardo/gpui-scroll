//! Interactive GPUI showcase for `v0.5.0` native scrollbar ergonomics:
//! - One-line `.with_scrollbar(&scroll_handle)` on native `gpui::ScrollHandle`
//! - One-line `.vertical_scrollbar(&uniform_handle)` on `gpui::uniform_list` (50k rows)
//! - 2D scrolling (`ScrollAxis::Both`) with automatic corner gap & `Shift + Wheel`
//! - Live toggles for `ScrollbarLayout::Overlay | Reserved`, `TrackClickBehavior::Jump | Page`,
//!   and auto-hide vs always-visible using Tailwind-style shortcuts.
//!
//! Run with: `cargo run --example native_scrollbar`

mod common;

use common::{
    accent, accent_soft, accent_text, bg_canvas, bg_inset, bg_surface, bg_surface_hover,
    bg_toolbar, border_strong, border_subtle, brand_lockup, control_button, emerald, segment_item,
    segmented_group, text_muted, text_primary, text_secondary,
};
use gpui::{
    App, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, TaskExt, UniformListScrollHandle, Window,
    WindowOptions, div, hsla, px, uniform_list,
};
use gpui_scroll::{
    ScrollAreaHandle, ScrollAxis, ScrollableExt, ScrollbarLayout, ScrollbarTheme,
    TrackClickBehavior, scroll_area,
};

struct NativeScrollbarDemo {
    div_handle: ScrollHandle,
    uniform_handle: UniformListScrollHandle,
    grid_handle: ScrollAreaHandle,
    grid_labels: Vec<Vec<SharedString>>,
    layout: ScrollbarLayout,
    track_click: TrackClickBehavior,
    auto_hide: bool,
}

impl NativeScrollbarDemo {
    fn new() -> Self {
        let grid_labels = (0..20)
            .map(|r| {
                (0..8)
                    .map(|c| SharedString::from(format!("R{:02} · C{:02}", r + 1, c + 1)))
                    .collect()
            })
            .collect();
        Self {
            div_handle: ScrollHandle::new(),
            uniform_handle: UniformListScrollHandle::new(),
            grid_handle: ScrollAreaHandle::new(),
            grid_labels,
            layout: ScrollbarLayout::Overlay,
            track_click: TrackClickBehavior::Jump,
            auto_hide: false,
        }
    }

    fn render_toolbar(&self, cx: &Context<Self>) -> impl IntoElement {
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
                "native_scrollbar",
                "ScrollHandle · UniformList · 2D Corner Gap",
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        segmented_group()
                            .child(segment_item(
                                "layout-overlay",
                                "Overlay",
                                self.layout == ScrollbarLayout::Overlay,
                                |this, _, _| this.layout = ScrollbarLayout::Overlay,
                                cx,
                            ))
                            .child(segment_item(
                                "layout-reserved",
                                "Reserved",
                                self.layout == ScrollbarLayout::Reserved,
                                |this, _, _| this.layout = ScrollbarLayout::Reserved,
                                cx,
                            )),
                    )
                    .child(
                        segmented_group()
                            .child(segment_item(
                                "click-jump",
                                "Track: Jump",
                                self.track_click == TrackClickBehavior::Jump,
                                |this, _, _| this.track_click = TrackClickBehavior::Jump,
                                cx,
                            ))
                            .child(segment_item(
                                "click-page",
                                "Track: Page",
                                self.track_click == TrackClickBehavior::Page,
                                |this, _, _| this.track_click = TrackClickBehavior::Page,
                                cx,
                            )),
                    )
                    .child(control_button(
                        "toggle-autohide",
                        if self.auto_hide {
                            "Auto-Hide: ON"
                        } else {
                            "Auto-Hide: OFF"
                        },
                        self.auto_hide,
                        |this, _, _| this.auto_hide = !this.auto_hide,
                        cx,
                    )),
            )
    }

    fn render_native_div_panel(&self) -> impl IntoElement {
        let rows = (0..45).map(|i| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .px_3()
                .py_2p5()
                .rounded_md()
                .bg(bg_surface())
                .border_1()
                .border_color(border_subtle())
                .hover(|s| s.bg(bg_surface_hover()).border_color(border_strong()))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(
                            div()
                                .text_xs()
                                .text_color(text_primary())
                                .child(format!("Native Div Row #{:02}", i + 1)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(text_muted())
                                .child("Toggle Reserved to see gutter protection"),
                        ),
                )
                .child(
                    div()
                        .px_2()
                        .py_0p5()
                        .rounded_sm()
                        .bg(accent_soft())
                        .text_xs()
                        .text_color(accent_text())
                        .child("Action"),
                )
        });

        panel_shell(
            "1 · Native gpui::ScrollHandle",
            ".with_scrollbar(\"div-sb\", &scroll_handle)",
            div()
                .id("native-div-scroll")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.div_handle)
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .children(rows)
                .with_scrollbar("native-div-sb", &self.div_handle)
                .size_full()
                .scrollbar_w(6.0, 10.0)
                .scrollbar_thumb(hsla(0.065, 0.79, 0.56, 0.78))
                .scrollbar_rounded(999.0)
                .scrollbar_auto_hide(self.auto_hide)
                .scrollbar_layout(self.layout)
                .track_click(self.track_click),
        )
    }

    fn render_uniform_list_panel(&self) -> impl IntoElement {
        let list = uniform_list("native-uniform-list", 50_000, |range, _window, _cx| {
            range
                .map(|ix| {
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .h(px(36.0))
                        .px_3()
                        .border_b_1()
                        .border_color(border_subtle())
                        .bg(if ix % 2 == 0 {
                            bg_surface()
                        } else {
                            bg_inset()
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(6.0))
                                        .h(px(6.0))
                                        .rounded_full()
                                        .bg(if ix % 7 == 0 { emerald() } else { accent() }),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(text_primary())
                                        .child(format!("uniform_list item #{:05}", ix + 1)),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(text_muted())
                                .child(format!("{} B", (ix * 137) % 4096 + 64)),
                        )
                })
                .collect()
        })
        .size_full()
        .track_scroll(&self.uniform_handle)
        .vertical_scrollbar("native-uniform-sb", &self.uniform_handle)
        .size_full()
        .scrollbar_theme(ScrollbarTheme::macos())
        .scrollbar_auto_hide(self.auto_hide)
        .scrollbar_layout(self.layout)
        .track_click(self.track_click);

        panel_shell(
            "2 · Native UniformList (50,000 rows)",
            ".vertical_scrollbar(\"ul-sb\", &uniform_handle)",
            list,
        )
    }

    fn render_2d_panel(&self) -> impl IntoElement {
        let grid_rows = self.grid_labels.iter().enumerate().map(|(r, row)| {
            div()
                .flex()
                .flex_row()
                .gap_2()
                .children(row.iter().enumerate().map(move |(c, label)| {
                    div()
                        .w(px(110.0))
                        .h(px(44.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .bg(if (r + c) % 5 == 0 {
                            bg_surface_hover()
                        } else {
                            bg_surface()
                        })
                        .border_1()
                        .border_color(border_subtle())
                        .text_xs()
                        .text_color(text_secondary())
                        .child(label.clone())
                }))
        });

        let area = scroll_area("native-2d-area", &self.grid_handle)
            .size_full()
            .axis(ScrollAxis::Both)
            .scrollbar_theme(ScrollbarTheme::windows())
            .scrollbar_auto_hide(self.auto_hide)
            .scrollbar_layout(self.layout)
            .track_click(self.track_click)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_2()
                    .p_3()
                    .children(grid_rows),
            );

        panel_shell(
            "3 · 2D Scroll + Corner Gap",
            "ScrollAxis::Both · Hold Shift + Wheel",
            area,
        )
    }
}

fn panel_shell(
    title: &'static str,
    subtitle: &'static str,
    body: impl IntoElement,
) -> impl IntoElement {
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .rounded_xl()
        .overflow_hidden()
        .bg(bg_inset())
        .border_1()
        .border_color(border_subtle())
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .px_3p5()
                .py_2p5()
                .bg(bg_surface())
                .border_b_1()
                .border_color(border_subtle())
                .child(div().text_xs().text_color(text_primary()).child(title))
                .child(div().text_xs().text_color(text_muted()).child(subtitle)),
        )
        .child(div().flex_1().min_h_0().w_full().child(body))
}

impl Render for NativeScrollbarDemo {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(bg_canvas())
            .child(self.render_toolbar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_row()
                    .gap_4()
                    .p_4()
                    .child(self.render_native_div_panel())
                    .child(self.render_uniform_list_panel())
                    .child(self.render_2d_panel()),
            )
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        cx.open_window(WindowOptions::default(), |_window, cx| {
            cx.new(|_| NativeScrollbarDemo::new())
        })
        .detach_and_log_err(cx);
    });
}
