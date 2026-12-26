//! Scroll-Driven Animations showcase for `gpui-scroll` (`ScrollTimeline` + `ViewTimeline`).
//!
//! Run with: `cargo run --example scroll_driven --release`

mod common;

use common::{
    accent, bg_canvas, bg_inset, bg_toolbar, border_subtle, brand_lockup, canvas_shadow,
    control_button,
};
use gpui::{
    App, AppContext, Bounds, Context, IntoElement, ParentElement, Render, SharedString, Styled,
    TaskExt, Window, WindowBounds, WindowOptions, div, hsla, linear_color_stop, linear_gradient,
    px, relative, size,
};
use gpui_scroll::{
    Easing, ScrollRange, ScrollbarTheme, ViewRange, VirtualListHandle, virtual_list,
};

const HEADER_EXPANDED: f32 = 168.0;
const HEADER_COLLAPSED: f32 = 58.0;
const SHRINK_DISTANCE: f32 = HEADER_EXPANDED - HEADER_COLLAPSED;

struct ScrollDrivenDemo {
    list: VirtualListHandle,
    reduced_motion: bool,
}

impl ScrollDrivenDemo {
    fn new() -> Self {
        let list = VirtualListHandle::new(200, 92.0);
        list.set_item_height(0, HEADER_EXPANDED + 16.0);
        Self {
            list,
            reduced_motion: false,
        }
    }

    fn header_metrics(&self) -> (f32, f32, f32, f32) {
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
            return (HEADER_COLLAPSED, 0.0, read_progress, 0.0);
        }
        (
            tl.map(
                &shrink,
                HEADER_EXPANDED..HEADER_COLLAPSED,
                Easing::EaseOutCubic,
            ),
            tl.map(&shrink, 1.0..0.0, Easing::EaseOutQuad),
            read_progress,
            tl.map(&shrink, 0.0..-28.0, Easing::Linear),
        )
    }

    fn render_shrinking_header(&self, cx: &Context<Self>) -> impl IntoElement {
        let (header_h, subtitle_alpha, read_progress, parallax_y) = self.header_metrics();
        let hero_glow = linear_gradient(
            180.0,
            linear_color_stop(hsla(0.065, 0.79, 0.56, 0.14), 0.0),
            linear_color_stop(hsla(0.065, 0.79, 0.56, 0.0), 1.0),
        );

        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(header_h))
            .overflow_hidden()
            .bg(bg_toolbar())
            .border_b_1()
            .border_color(border_subtle())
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
                    .h(px(2.5))
                    .w(relative(read_progress))
                    .bg(accent()),
            )
            .child(
                div()
                    .size_full()
                    .px_5()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(brand_lockup(
                                "Scroll-Driven",
                                format!("{:.0}% read", read_progress * 100.0),
                            ))
                            .when(subtitle_alpha > 0.05, |el| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .text_color(hsla(0.08, 0.12, 0.65, subtitle_alpha))
                                        .child("ScrollTimeline (shrinking hero + progress) & ViewTimeline (entry / contain / exit)"),
                                )
                            }),
                    )
                    .child(control_button(
                        "toggle-reduced-motion",
                        if self.reduced_motion {
                            "Reduced Motion: ON"
                        } else {
                            "Reduced Motion: OFF"
                        },
                        self.reduced_motion,
                        |this: &mut Self, _, _| this.reduced_motion = !this.reduced_motion,
                        cx,
                    )),
            )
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
            .bg(bg_canvas())
            .child(
                virtual_list("scroll-driven-list", &self.list, move |ix, _, _| {
                    if ix == 0 {
                        return div().h(px(HEADER_EXPANDED + 16.0));
                    }

                    let vtl = list_handle.view_timeline(ix).with_reduced_motion(reduced);
                    let opacity = 0.18 + 0.82 * vtl.entry_exit_opacity(Easing::EaseOutCubic);
                    let slide_x = vtl.map(ViewRange::Entry, 24.0..0.0, Easing::EaseOutCubic);
                    let cover = vtl.progress(ViewRange::Cover);

                    div()
                        .h(px(92.0))
                        .w_full()
                        .flex()
                        .justify_center()
                        .px_6()
                        .py_1p5()
                        .child(
                            div()
                                .w_full()
                                .max_w(px(740.0))
                                .h_full()
                                .ml(px(slide_x))
                                .px_4()
                                .rounded_xl()
                                .bg(hsla(0.08, 0.09, 0.08, opacity))
                                .border_1()
                                .border_color(hsla(0.08, 0.10, 0.16, opacity))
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
                                                .text_color(hsla(0.10, 0.22, 0.95, opacity))
                                                .child(SharedString::from(format!(
                                                    "Section #{ix:03}"
                                                ))),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(hsla(0.08, 0.10, 0.62, opacity))
                                                .child(SharedString::from(format!(
                                                    "opacity {opacity:.2} · cover {:.0}%",
                                                    cover * 100.0
                                                ))),
                                        ),
                                )
                                .child(
                                    div()
                                        .w(px(88.0))
                                        .h(px(6.0))
                                        .rounded_full()
                                        .bg(bg_inset())
                                        .border_1()
                                        .border_color(border_subtle())
                                        .child(
                                            div()
                                                .h_full()
                                                .w(relative(cover))
                                                .rounded_full()
                                                .bg(hsla(0.065, 0.79, 0.56, opacity)),
                                        ),
                                ),
                        )
                })
                .size_full()
                .overscan(4)
                .scroll_shadows(true)
                .shadow_color(canvas_shadow())
                .shadow_height(48.0)
                .scrollbar_theme(ScrollbarTheme::macos()),
            )
            .child(self.render_shrinking_header(cx))
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(960.0), px(680.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..WindowOptions::default()
            },
            |_window, cx| cx.new(|_| ScrollDrivenDemo::new()),
        )
        .detach_and_log_err(cx);
    });
}
