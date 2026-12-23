//! Floating Find & Replace bar with regex/case toggles, match counter,
//! and real-time replacement preview.

use gpui::{Context, Entity, SharedString, div, prelude::*, px};
use typaper_core::search::{SearchOptions, SearchResult};

use crate::{
    editor::Editor,
    ui::{ButtonVariant, TextInput, badge, button},
};

pub struct FindState {
    pub find_input: Entity<TextInput>,
    pub replace_input: Entity<TextInput>,
    pub show_replace: bool,
    pub replace_edited: bool,
    pub options: SearchOptions,
    pub result: SearchResult,
    pub active_index: usize,
}

impl FindState {
    pub fn new(find_input: Entity<TextInput>, replace_input: Entity<TextInput>, show_replace: bool) -> Self {
        Self {
            find_input,
            replace_input,
            show_replace,
            replace_edited: false,
            options: SearchOptions::default(),
            result: SearchResult::default(),
            active_index: 0,
        }
    }
}

pub fn render_find_bar(editor: &Editor, state: &FindState, cx: &mut Context<Editor>) -> impl IntoElement {
    let theme = &editor.theme;
    let total = state.result.matches.len();
    let count_badge = if let Some(err) = &state.result.regex_error {
        let short = err.lines().last().unwrap_or("Invalid regex").trim().to_string();
        badge(SharedString::from(format!("Regex: {short}")), theme.error_text, theme.danger)
    } else if state.options.query.is_empty() {
        badge("", theme.muted, gpui::transparent_black())
    } else if total == 0 {
        badge("No results", theme.muted, theme.surface)
    } else {
        badge(
            SharedString::from(format!("{} / {}", state.active_index.min(total - 1) + 1, total)),
            theme.text,
            theme.surface,
        )
    };

    div()
        .id("find-replace-bar")
        .absolute()
        .top(px(10.))
        .right(px(20.))
        .w(px(470.))
        .p(px(10.))
        .rounded(px(8.))
        .bg(theme.panel_bg)
        .border_1()
        .border_color(theme.border_strong)
        .flex()
        .flex_col()
        .gap(px(8.))
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        // Row 1: Find input + toggles + navigation
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    button(
                        "find-toggle-replace",
                        if state.show_replace { "▾" } else { "▸" },
                        ButtonVariant::Ghost,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.find_toggle_replace(cx);
                    })),
                )
                .child(div().flex_1().child(state.find_input.clone()))
                .child(
                    button(
                        "find-toggle-regex",
                        ".*",
                        if state.options.use_regex {
                            ButtonVariant::Primary
                        } else {
                            ButtonVariant::Secondary
                        },
                        theme,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.find_toggle_regex(window, cx);
                    })),
                )
                .child(
                    button(
                        "find-toggle-case",
                        "Aa",
                        if state.options.case_sensitive {
                            ButtonVariant::Primary
                        } else {
                            ButtonVariant::Secondary
                        },
                        theme,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.find_toggle_case(window, cx);
                    })),
                )
                .child(button("find-prev", "↑", ButtonVariant::Secondary, theme).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.find_step(-1, window, cx);
                    },
                )))
                .child(button("find-next", "↓", ButtonVariant::Secondary, theme).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.find_step(1, window, cx);
                    },
                )))
                .child(button("find-close", "×", ButtonVariant::Ghost, theme).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.close_find(window, cx);
                    },
                ))),
        )
        // Row 2: Replace input + actions
        .when(state.show_replace, |el| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .pl(px(30.))
                    .child(div().flex_1().child(state.replace_input.clone()))
                    .child(button("find-replace-one", "Replace", ButtonVariant::Secondary, theme).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.find_replace_current(window, cx);
                        }),
                    ))
                    .child(button("find-replace-all", "All", ButtonVariant::Primary, theme).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.find_replace_all(window, cx);
                        }),
                    )),
            )
        })
        // Row 3: Match count
        .child(div().pl(px(30.)).flex().items_center().child(count_badge))
}
