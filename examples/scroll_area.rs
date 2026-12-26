//! Interactive desktop showcase for `gpui_scroll::ScrollArea`.
//!
//! Run with: `cargo run --example scroll_area --release`

mod common;

use common::{
    accent_soft, accent_text, bg_canvas, bg_inset, bg_surface, bg_surface_hover, bg_toolbar,
    border_strong, border_subtle, brand_lockup, canvas_shadow, control_button, emerald,
    segment_item, segmented_group, text_muted, text_primary, text_secondary,
};
use gpui::{
    App, AppContext, Bounds, Context, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Styled, TaskExt, Window, WindowBounds, WindowOptions, div, px, size,
};
use gpui_scroll::{ScrollAreaHandle, ScrollChaining, ScrollbarTheme, scroll_area};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemePreset {
    MacOs,
    Windows,
    Minimal,
    AlwaysVisible,
}

impl ThemePreset {
    fn to_theme(self) -> ScrollbarTheme {
        match self {
            Self::MacOs => ScrollbarTheme::macos(),
            Self::Windows => ScrollbarTheme::windows(),
            Self::Minimal => ScrollbarTheme::minimal(),
            Self::AlwaysVisible => ScrollbarTheme::always_visible(),
        }
    }
}

struct ScrollDemo {
    main_scroll: ScrollAreaHandle,
    nested_scroll: ScrollAreaHandle,
    preset: ThemePreset,
    smooth: bool,
}

impl ScrollDemo {
    fn new() -> Self {
        Self {
            main_scroll: ScrollAreaHandle::new(),
            nested_scroll: ScrollAreaHandle::new().with_chaining(ScrollChaining::Contain),
            preset: ThemePreset::MacOs,
            smooth: true,
        }
    }

    fn render_header(&self, cx: &Context<Self>) -> impl IntoElement {
        let offset = self.main_scroll.offset();
        let max_offset = self.main_scroll.max_offset();
        let pct = (self.main_scroll.progress() * 100.0).round();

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
                "ScrollArea",
                format!("{offset:.0} / {max_offset:.0} px · {pct:.0}%"),
            ))
            .child(self.render_controls(cx))
    }

    fn render_controls(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme_group = segmented_group()
            .child(segment_item(
                "theme-macos",
                "macOS",
                self.preset == ThemePreset::MacOs,
                |this: &mut Self, _, _| this.preset = ThemePreset::MacOs,
                cx,
            ))
            .child(segment_item(
                "theme-windows",
                "Windows",
                self.preset == ThemePreset::Windows,
                |this: &mut Self, _, _| this.preset = ThemePreset::Windows,
                cx,
            ))
            .child(segment_item(
                "theme-minimal",
                "Minimal",
                self.preset == ThemePreset::Minimal,
                |this: &mut Self, _, _| this.preset = ThemePreset::Minimal,
                cx,
            ))
            .child(segment_item(
                "theme-always",
                "Always",
                self.preset == ThemePreset::AlwaysVisible,
                |this: &mut Self, _, _| this.preset = ThemePreset::AlwaysVisible,
                cx,
            ));

        div()
            .flex()
            .items_center()
            .gap_2()
            .child(theme_group)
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
                "btn-top",
                "Top",
                false,
                |this: &mut Self, w, _| {
                    this.main_scroll.scroll_to_top();
                    w.refresh();
                },
                cx,
            ))
            .child(control_button(
                "btn-bottom",
                "Bottom",
                false,
                |this: &mut Self, w, _| {
                    this.main_scroll.scroll_to_bottom();
                    w.refresh();
                },
                cx,
            ))
    }

    fn render_nested_box(&self, theme: ScrollbarTheme) -> impl IntoElement {
        div()
            .mt_2()
            .p_3()
            .rounded_lg()
            .bg(bg_inset())
            .border_1()
            .border_color(border_strong())
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(emerald()))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(accent_text())
                                    .child("Nested ScrollArea"),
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
                            .child("ScrollChaining::Contain"),
                    ),
            )
            .child(
                scroll_area("nested-scroll", &self.nested_scroll)
                    .h(px(164.0))
                    .w_full()
                    .smooth(self.smooth)
                    .scroll_shadows(true)
                    .shadow_color(canvas_shadow())
                    .shadow_height(28.0)
                    .scrollbar_theme(theme)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .pr_4()
                            .children((1..=25).map(|i| {
                                div()
                                    .px_3()
                                    .py_1p5()
                                    .rounded_md()
                                    .bg(bg_surface())
                                    .border_1()
                                    .border_color(border_subtle())
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div().text_xs().text_color(text_primary()).child(
                                            SharedString::from(format!("Nested entry #{i:02}")),
                                        ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(text_muted())
                                            .child("wheel contained"),
                                    )
                            })),
                    ),
            )
    }
}

impl Render for ScrollDemo {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.preset.to_theme();
        let header = self.render_header(cx);
        let mut nested = Some(self.render_nested_box(theme));

        let cards: Vec<_> = (1..=80)
            .map(|i| {
                let mut card = div()
                    .p_4()
                    .rounded_xl()
                    .bg(bg_surface())
                    .border_1()
                    .border_color(border_subtle())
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
                                    .text_sm()
                                    .text_color(text_primary())
                                    .child(SharedString::from(format!("Item #{i:03}"))),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .py_0p5()
                                    .rounded_full()
                                    .bg(bg_inset())
                                    .border_1()
                                    .border_color(border_subtle())
                                    .text_xs()
                                    .text_color(text_muted())
                                    .child("120fps"),
                            ),
                    )
                    .child(div().text_xs().text_color(text_secondary()).child(
                        "Frame-rate independent smooth physics with draggable overlay scrollbar.",
                    ));

                if i == 3
                    && let Some(nested_box) = nested.take()
                {
                    card = card.child(nested_box);
                }

                card
            })
            .collect();

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(bg_canvas())
            .child(header)
            .child(
                scroll_area("main-scroll", &self.main_scroll)
                    .flex_1()
                    .w_full()
                    .smooth(self.smooth)
                    .scroll_shadows(true)
                    .shadow_color(canvas_shadow())
                    .shadow_height(52.0)
                    .scrollbar_theme(theme)
                    .child(
                        div().w_full().flex().justify_center().px_6().py_5().child(
                            div()
                                .w_full()
                                .max_w(px(740.0))
                                .flex()
                                .flex_col()
                                .gap_3()
                                .children(cards),
                        ),
                    ),
            )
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
            |_window, cx| cx.new(|_| ScrollDemo::new()),
        )
        .detach_and_log_err(cx);
    });
}
