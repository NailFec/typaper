//! Right-hand Typst preview pane.

use gpui::{Context, FontWeight, SharedString, div, img, prelude::*, px};

use crate::{compile::CompileOutput, editor::Editor, theme::Theme};

pub fn render_preview_pane(
    editor: &Editor,
    output: &CompileOutput,
    compiling: bool,
    cx: &mut Context<Editor>,
) -> impl gpui::IntoElement {
    let theme = &editor.theme;
    let zoom = editor.config.appearance.preview_zoom.clamp(0.5, 3.0);
    div()
        .id("preview-pane")
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.surface)
        .child(preview_toolbar(editor, compiling, cx))
        .child(
            div()
                .id("preview-scroll")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .p(px(16.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(16.))
                .when(!output.errors.is_empty(), |el| el.child(error_list(theme, &output.errors)))
                .when(output.errors.is_empty() && output.pages.is_empty() && !compiling, |el| {
                    el.child(
                        div().text_size(px(13.)).text_color(theme.muted).child("Preview will appear here."),
                    )
                })
                .children(output.pages.iter().enumerate().map(|(ix, page)| {
                    let w = px(page.width * zoom);
                    let h = px(page.height * zoom);
                    div()
                        .id(SharedString::from(format!("preview-page-{ix}")))
                        .bg(gpui::white())
                        .border_1()
                        .border_color(theme.border)
                        .shadow_md()
                        .child(img(page.image.clone()).w(w).h(h))
                })),
        )
}

fn preview_toolbar(editor: &Editor, compiling: bool, cx: &mut Context<Editor>) -> impl gpui::IntoElement {
    let theme = &editor.theme;
    let zoom = editor.config.appearance.preview_zoom;
    let status = if compiling {
        "Compiling…"
    } else if !editor.preview.errors.is_empty() {
        "Compile error"
    } else {
        "Preview"
    };
    div()
        .h(px(28.))
        .px(px(10.))
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if editor.preview.errors.is_empty() { theme.muted } else { theme.danger })
                .child(status),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(zoom_btn("zoom-out", "−", cx, |this, window, cx| {
                    this.zoom_preview(-0.1, window, cx)
                }))
                .child(
                    div()
                        .min_w(px(44.))
                        .flex()
                        .justify_center()
                        .text_size(px(11.5))
                        .font_family(theme.mono_family.clone())
                        .text_color(theme.muted)
                        .child(format!("{:.0}%", zoom * 100.0)),
                )
                .child(zoom_btn("zoom-in", "+", cx, |this, window, cx| this.zoom_preview(0.1, window, cx))),
        )
}

fn zoom_btn(
    id: &'static str,
    label: &'static str,
    cx: &mut Context<Editor>,
    on_click: impl Fn(&mut Editor, &mut gpui::Window, &mut Context<Editor>) + 'static,
) -> impl gpui::IntoElement {
    div()
        .id(id)
        .px(px(6.))
        .py(px(1.))
        .rounded(px(4.))
        .text_size(px(13.))
        .cursor(gpui::CursorStyle::PointingHand)
        .hover(|s| s.bg(gpui::rgba(0x88888822)))
        .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx)))
        .child(label)
}

fn error_list(theme: &Theme, errors: &[String]) -> impl gpui::IntoElement {
    div()
        .w_full()
        .p(px(12.))
        .rounded(px(8.))
        .bg(theme.panel_bg)
        .border_1()
        .border_color(theme.danger)
        .flex()
        .flex_col()
        .gap(px(6.))
        .children(errors.iter().enumerate().map(|(ix, err)| {
            div()
                .id(SharedString::from(format!("preview-error-{ix}")))
                .text_size(px(12.5))
                .text_color(theme.danger)
                .child(err.clone())
        }))
}
