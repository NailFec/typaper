//! Left Outline panel, bottom `h1 > h2 > h3` breadcrumb bar, and inline clickable `[TOC]` card.

use gpui::{Context, CursorStyle, Div, Entity, FontWeight, SharedString, div, prelude::*, px};
use typaper_core::outline::{HeadingEntry, heading_path_at};

use crate::{
    editor::Editor,
    theme::Theme,
    ui::{ButtonVariant, button, section_header},
};

pub fn render_outline_panel(
    editor: &Editor,
    headings: &[HeadingEntry],
    caret_line: usize,
    cx: &mut Context<Editor>,
) -> Div {
    let theme = &editor.theme;
    let active_line = heading_path_at(headings, caret_line).last().map(|h| h.line);
    let hover_bg = theme.surface_hover;

    div()
        .w(px(236.))
        .h_full()
        .bg(theme.surface)
        .border_r_1()
        .border_color(theme.border)
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(12.))
                .pt(px(12.))
                .pb(px(6.))
                .flex()
                .items_center()
                .justify_between()
                .child(section_header("OUTLINE", theme))
                .child(button("outline-close-btn", "×", ButtonVariant::Ghost, theme).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.set_outline_visible(false, window, cx);
                    },
                ))),
        )
        .child(
            div()
                .id("outline-scroll")
                .flex_1()
                .overflow_y_scroll()
                .px(px(8.))
                .pb(px(12.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .when(headings.is_empty(), |el| {
                    el.child(
                        div()
                            .px(px(8.))
                            .py(px(12.))
                            .text_size(px(12.))
                            .text_color(theme.muted)
                            .child("No headings yet"),
                    )
                })
                .children(headings.iter().enumerate().map(|(ix, h)| {
                    let is_active = active_line == Some(h.line);
                    let indent = px((h.level.saturating_sub(1) as f32) * 12. + 8.);
                    let bg = if is_active { theme.surface_active } else { gpui::transparent_black() };
                    let fg = if is_active { theme.accent } else { theme.text };
                    let target_line = h.line;

                    div()
                        .id(SharedString::from(format!("outline-item-{ix}")))
                        .w_full()
                        .pl(indent)
                        .pr(px(8.))
                        .py(px(5.))
                        .rounded(px(5.))
                        .bg(bg)
                        .text_size(px(12.5))
                        .font_weight(if is_active || h.level == 1 {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(fg)
                        .cursor(CursorStyle::PointingHand)
                        .hover(move |s| s.bg(hover_bg))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.jump_to_line(target_line, window, cx);
                        }))
                        .child(h.title.clone())
                })),
        )
}

pub fn render_breadcrumb_bar(
    editor: &Editor,
    headings: &[HeadingEntry],
    caret_line: usize,
    cx: &mut Context<Editor>,
) -> Div {
    let theme = &editor.theme;
    let path = heading_path_at(headings, caret_line);
    let hover_bg = theme.surface_hover;
    let buf = editor.document.buffer();
    let head = editor.document.selection().head;
    let col = head.saturating_sub(buf.line_start(caret_line)) + 1;

    div()
        .w_full()
        .h(px(26.))
        .px(px(12.))
        .bg(theme.surface)
        .border_t_1()
        .border_color(theme.border)
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .overflow_hidden()
                .when(path.is_empty(), |el| {
                    el.child(div().text_size(px(11.5)).text_color(theme.muted).child("Top of document"))
                })
                .children(path.iter().enumerate().flat_map(|(ix, h)| {
                    let target_line = h.line;
                    let is_last = ix + 1 == path.len();
                    let mut items = Vec::with_capacity(2);
                    if ix > 0 {
                        items.push(
                            div().text_size(px(11.5)).text_color(theme.muted).child("›").into_any_element(),
                        );
                    }
                    items.push(
                        div()
                            .id(SharedString::from(format!("crumb-{ix}-{}", h.line)))
                            .px(px(5.))
                            .py(px(1.))
                            .rounded(px(4.))
                            .text_size(px(11.5))
                            .font_weight(if is_last { FontWeight::MEDIUM } else { FontWeight::NORMAL })
                            .text_color(if is_last { theme.text } else { theme.muted })
                            .cursor(CursorStyle::PointingHand)
                            .hover(move |s| s.bg(hover_bg))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.jump_to_line(target_line, window, cx);
                            }))
                            .child(h.title.clone())
                            .into_any_element(),
                    );
                    items
                })),
        )
        .child(
            div()
                .text_size(px(11.))
                .font_family(theme.mono_family.clone())
                .text_color(theme.muted)
                .child(format!("Ln {}, Col {}", caret_line + 1, col)),
        )
}

#[allow(dead_code)]
pub fn render_toc_block(
    entity: Entity<Editor>,
    toc_line: usize,
    headings: Vec<HeadingEntry>,
    theme: &Theme,
) -> Div {
    let hover_bg = theme.surface_hover;
    let edit_entity = entity.clone();

    div()
        .w_full()
        .my(px(6.))
        .p(px(14.))
        .rounded(px(8.))
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .flex()
        .flex_col()
        .gap(px(4.))
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pb(px(4.))
                .child(section_header("TABLE OF CONTENTS", theme))
                .child(
                    div()
                        .id(SharedString::from(format!("toc-edit-{toc_line}")))
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(px(4.))
                        .text_size(px(11.))
                        .text_color(theme.muted)
                        .cursor(CursorStyle::PointingHand)
                        .hover(move |s| s.bg(hover_bg))
                        .on_click(move |_, window, cx| {
                            edit_entity.update(cx, |editor, cx| {
                                editor.jump_to_line(toc_line, window, cx);
                            });
                        })
                        .child("Edit [TOC]"),
                ),
        )
        .when(headings.is_empty(), |el| {
            el.child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.muted)
                    .child("Add headings (# Title) to populate the table of contents."),
            )
        })
        .children(headings.into_iter().enumerate().map(|(ix, h)| {
            let jump_entity = entity.clone();
            let target_line = h.line;
            let indent = px((h.level.saturating_sub(1) as f32) * 16.);
            div()
                .id(SharedString::from(format!("toc-link-{toc_line}-{ix}")))
                .pl(indent)
                .px(px(6.))
                .py(px(3.))
                .rounded(px(4.))
                .text_size(px(13.))
                .text_color(theme.link)
                .cursor(CursorStyle::PointingHand)
                .hover(move |s| s.bg(hover_bg))
                .on_click(move |_, window, cx| {
                    jump_entity.update(cx, |editor, cx| {
                        editor.jump_to_line(target_line, window, cx);
                    });
                })
                .child(h.title)
        }))
}
