//! Scroll-Driven Animations showcase for `gpui-scroll` (`ScrollTimeline` + `ViewTimeline`).
//!
//! Demonstrates:
//! - Reading progress bar (`ScrollTimeline` + `ScrollRange::Percent`)
//! - Shrinking hero header (`ScrollTimeline` + `ScrollRange::Pixels`, non-in-flow)
//! - Entry / Contain / Exit card reveals (`ViewTimeline` + `ViewRange::Entry` / `Exit`)
//! - `prefers-reduced-motion` toggle returning neutral resting values
//!
//! Run with: `cargo run --example scroll_driven --release`

use gpui::{
    App, AppContext, Application, Bounds, Context, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Window, WindowBounds, WindowOptions,
    div, hsla, linear_color_stop, linear_gradient, px, relative, rgb, size,
};
use gpui_scroll::{
    Easing, ScrollRange, ScrollbarTheme, ViewRange, VirtualListHandle, virtual_list,
};

const HEADER_EXPANDED: f32 = 176.0;
const HEADER_COLLAPSED: f32 = 60.0;
const SHRINK_DISTANCE: f32 = HEADER_EXPANDED - HEADER_COLLAPSED;

struct ScrollDrivenDemo {
    list: VirtualListHandle,
    reduced_motion: bool,
}

impl ScrollDrivenDemo {
    fn new() -> Self {
        let list = VirtualListHandle::new(200, 92.0);
        // Reserve top spacer equal to the expanded header height so item #0 starts cleanly below it.
        list.set_item_height(0, HEADER_EXPANDED + 12.0);
        Self {
            list,
            reduced_motion: false,
        }
    }

    fn header_metrics(&self) -> (f32, f32, f32, f32, f32) {
        let tl = self
            .list
            .timeline()
            .with_reduced_motion(self.reduced_motion);
        let shrink = ScrollRange::Pixels(0.0..SHRINK_DISTANCE);
        let read_progress = self
            .list
            .timeline()
            .progress(&ScrollRange::Percent(0.0..1.0));
        if self.reduced_motion {
            return (HEADER_COLLAPSED, 0.0, 1.0, read_progress, 0.0);
        }
        (
            tl.map(
                &shrink,
                HEADER_EXPANDED..HEADER_COLLAPSED,
                Easing::EaseOutCubic,
            ),
            tl.map(&shrink, 1.0..0.0, Easing::EaseOutQuad),
            tl.map(
                &ScrollRange::Pixels(60.0..SHRINK_DISTANCE),
                0.0..1.0,
                Easing::EaseOutQuad,
            ),
            read_progress,
            tl.map(&shrink, 0.0..-28.0, Easing::Linear),
        )
    }

    fn render_shrinking_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (header_h, subtitle_alpha, compact_badge_alpha, read_progress, parallax_y) =
            self.header_metrics();
        let hero_glow = linear_gradient(
            180.0,
            linear_color_stop(hsla(0.66, 0.85, 0.62, 0.16), 0.0),
            linear_color_stop(hsla(0.66, 0.85, 0.62, 0.0), 1.0),
        );

        let badge = div()
            .px_2()
            .py_0p5()
            .rounded_sm()
            .bg(hsla(0.66, 0.84, 0.65, 0.25 * compact_badge_alpha))
            .text_xs()
            .text_color(hsla(0.66, 0.90, 0.82, compact_badge_alpha))
            .child(SharedString::from(format!(
                "{:.0}% read",
                read_progress * 100.0
            )));

        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(header_h))
            .overflow_hidden()
            .bg(hsla(0.64, 0.30, 0.09, 0.94))
            .border_b_1()
            .border_color(rgb(0x25_2b_3d))
            .child(
                div()
                    .absolute()
                    .top(px(parallax_y))
                    .left_0()
                    .right_0()
                    .h(px(HEADER_EXPANDED))
                    .bg(hero_glow),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .h(px(3.0))
                    .w(relative(read_progress))
                    .bg(rgb(0x63_66_f1)),
            )
            .child(
                div()
                    .size_full()
                    .px_6()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        div()
                                            .text_lg()
                                            .text_color(rgb(0xf8_fa_fc))
                                            .child("Scroll-Driven Animations"),
                                    )
                                    .child(badge),
                            )
                            .when(subtitle_alpha > 0.05, |el| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .text_color(hsla(0.60, 0.22, 0.68, subtitle_alpha))
                                        .child("ScrollTimeline & ViewTimeline at 120fps"),
                                )
                            }),
                    )
                    .child(self.render_reduced_motion_toggle(cx)),
            )
    }

    fn render_reduced_motion_toggle(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("toggle-reduced-motion")
            .px_3()
            .py_1()
            .rounded_md()
            .text_xs()
            .cursor_pointer()
            .bg(if self.reduced_motion {
                rgb(0x63_66_f1)
            } else {
                rgb(0x1f_24_33)
            })
            .text_color(rgb(0xf8_fa_fc))
            .on_click(cx.listener(|this, _, _, cx| {
                this.reduced_motion = !this.reduced_motion;
                cx.notify();
            }))
            .child(if self.reduced_motion {
                "Reduced Motion: ON"
            } else {
                "Reduced Motion: OFF"
            })
    }
}

trait WhenExt: Sized {
    fn when(self, cond: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if cond { f(self) } else { self }
    }
}
impl<T> WhenExt for T {}

impl Render for ScrollDrivenDemo {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let list_handle = self.list.clone();
        let reduced = self.reduced_motion;

        div()
            .size_full()
            .relative()
            .bg(rgb(0x0f_11_1a))
            .child(
                virtual_list("scroll-driven-list", &self.list, move |ix, _, _| {
                    if ix == 0 {
                        return div().h(px(HEADER_EXPANDED + 12.0));
                    }

                    let vtl = list_handle.view_timeline(ix).with_reduced_motion(reduced);
                    let opacity = 0.15 + 0.85 * vtl.entry_exit_opacity(Easing::EaseOutCubic);
                    let slide_x = vtl.map(ViewRange::Entry, 28.0..0.0, Easing::EaseOutCubic);
                    let cover = vtl.progress(ViewRange::Cover);

                    div().h(px(92.0)).px_6().py_2().child(
                        div()
                            .size_full()
                            .ml(px(slide_x))
                            .p_4()
                            .rounded_lg()
                            .bg(hsla(0.64, 0.28, 0.13, opacity))
                            .border_1()
                            .border_color(hsla(0.65, 0.35, 0.32, opacity))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(hsla(0.60, 0.25, 0.95, opacity))
                                            .child(SharedString::from(format!("Section #{ix:03}"))),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(hsla(0.60, 0.20, 0.68, opacity))
                                            .child(SharedString::from(format!(
                                                "ViewTimeline · opacity={opacity:.2} · cover={:.0}%",
                                                cover * 100.0
                                            ))),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(80.0))
                                    .h(px(6.0))
                                    .rounded_full()
                                    .bg(hsla(0.0, 0.0, 1.0, 0.08))
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative(cover))
                                            .rounded_full()
                                            .bg(hsla(0.66, 0.84, 0.66, opacity)),
                                    ),
                            ),
                    )
                })
                .size_full()
                .overscan(4)
                .scrollbar_theme(ScrollbarTheme::macos()),
            )
            .child(self.render_shrinking_header(cx))
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(920.0), px(680.0)), cx);
        let _ = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..WindowOptions::default()
            },
            |_window, cx| cx.new(|_| ScrollDrivenDemo::new()),
        );
    });
}
