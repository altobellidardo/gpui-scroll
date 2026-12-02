//! Interactive desktop showcase for `gpui_scroll::ScrollArea`.
//!
//! Run with: `cargo run --example scroll_area`

use gpui::{
    App, AppContext, Application, Bounds, Context, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Window, WindowBounds, WindowOptions,
    div, hsla, px, rgb, size,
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

    fn pill_button(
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
        let offset = self.main_scroll.offset();
        let max_offset = self.main_scroll.max_offset();
        let pct = (self.main_scroll.progress() * 100.0).round();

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
                    .gap_2()
                    .child(
                        div()
                            .text_base()
                            .text_color(rgb(0xf8_fa_fc))
                            .child("gpui-scroll"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x94_a3_b8))
                            .child(SharedString::from(format!(
                                "{offset:.0} / {max_offset:.0} px ({pct:.0}%)"
                            ))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Self::pill_button(
                        "theme-macos",
                        "macOS",
                        self.preset == ThemePreset::MacOs,
                        |this, _, _| this.preset = ThemePreset::MacOs,
                        cx,
                    ))
                    .child(Self::pill_button(
                        "theme-windows",
                        "Windows",
                        self.preset == ThemePreset::Windows,
                        |this, _, _| this.preset = ThemePreset::Windows,
                        cx,
                    ))
                    .child(Self::pill_button(
                        "theme-minimal",
                        "Minimal",
                        self.preset == ThemePreset::Minimal,
                        |this, _, _| this.preset = ThemePreset::Minimal,
                        cx,
                    ))
                    .child(Self::pill_button(
                        "theme-always",
                        "Always",
                        self.preset == ThemePreset::AlwaysVisible,
                        |this, _, _| this.preset = ThemePreset::AlwaysVisible,
                        cx,
                    ))
                    .child(Self::pill_button(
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
                    .child(Self::pill_button(
                        "btn-top",
                        "Top",
                        false,
                        |this, window, _| {
                            this.main_scroll.scroll_to_top();
                            window.refresh();
                        },
                        cx,
                    ))
                    .child(Self::pill_button(
                        "btn-bottom",
                        "Bottom",
                        false,
                        |this, window, _| {
                            this.main_scroll.scroll_to_bottom();
                            window.refresh();
                        },
                        cx,
                    )),
            )
    }

    fn render_nested_box(&self, theme: ScrollbarTheme) -> impl IntoElement {
        div()
            .p_3()
            .rounded_lg()
            .bg(rgb(0x11_15_20))
            .border_1()
            .border_color(rgb(0x31_3a_52))
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(0xa5_b4_fc))
                    .mb_2()
                    .child("Nested ScrollArea (ScrollChaining::Contain — wheel stays inside)"),
            )
            .child(
                scroll_area("nested-scroll", &self.nested_scroll)
                    .h(px(160.0))
                    .w_full()
                    .smooth(self.smooth)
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
                                    .py_1()
                                    .rounded_sm()
                                    .bg(rgb(0x1b_20_30))
                                    .text_xs()
                                    .text_color(rgb(0xcb_d5_e1))
                                    .child(SharedString::from(format!("Nested log entry #{i:02}")))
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
                    .rounded_lg()
                    .bg(rgb(0x17_1c_2a))
                    .border_1()
                    .border_color(rgb(0x25_2b_3d))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(0xf1_f5_f9))
                            .child(SharedString::from(format!("Card #{i:03}"))),
                    )
                    .child(div().text_xs().text_color(rgb(0x94_a3_b8)).child(
                        "Smooth 120fps scrolling with draggable, auto-hiding overlay scrollbar.",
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
            .bg(rgb(0x0f_11_1a))
            .child(header)
            .child(
                scroll_area("main-scroll", &self.main_scroll)
                    .flex_1()
                    .w_full()
                    .smooth(self.smooth)
                    .scroll_shadows(true)
                    .shadow_color(hsla(0.64, 0.27, 0.06, 0.95))
                    .shadow_height(52.0)
                    .scrollbar_theme(theme)
                    .child(div().flex().flex_col().gap_3().p_4().pr_6().children(cards)),
            )
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(920.0), px(660.0)), cx);
        let _ = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..WindowOptions::default()
            },
            |_window, cx| cx.new(|_| ScrollDemo::new()),
        );
    });
}
