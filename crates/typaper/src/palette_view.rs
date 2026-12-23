//! VS Code-style Command Palette (`Ctrl+Shift+P`) for searching and executing
//! all editor commands, including opening Settings and Keymaps.

use gpui::{Context, CursorStyle, Entity, FontWeight, SharedString, Window, div, prelude::*, px};

use crate::{
    editor::Editor,
    keymaps::{CommandSpec, all_commands, effective_binding, format_shortcut},
    ui::{TextInput, kbd_pill},
};

pub struct PaletteState {
    pub input: Entity<TextInput>,
    pub query: String,
    pub selected_index: usize,
}

impl PaletteState {
    pub fn new(input: Entity<TextInput>) -> Self {
        Self { input, query: String::new(), selected_index: 0 }
    }
}

/// Simple fuzzy subsequence scorer (higher is better; `None` means no match).
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    let c = candidate.to_ascii_lowercase();
    if let Some(pos) = c.find(&q) {
        let boundary_bonus = if pos == 0 { 120 } else { 60 };
        return Some(boundary_bonus - pos as i32 - (c.len() as i32 / 4));
    }
    let mut score = 0i32;
    let mut prev_match: Option<usize> = None;
    let mut search_from = 0usize;
    let bytes = c.as_bytes();
    for ch in q.chars() {
        if ch.is_whitespace() {
            continue;
        }
        let rest = &c[search_from..];
        let rel = rest.find(ch)?;
        let pos = search_from + rel;
        score += 10;
        if pos == 0 || matches!(bytes.get(pos.wrapping_sub(1)), Some(b' ' | b':' | b'/' | b'-')) {
            score += 15;
        }
        if let Some(prev) = prev_match
            && pos == prev + 1
        {
            score += 12;
        }
        prev_match = Some(pos);
        search_from = pos + ch.len_utf8();
    }
    Some(score - (c.len() as i32 / 8))
}

pub fn filtered_palette_commands(query: &str) -> Vec<&'static CommandSpec> {
    let mut scored: Vec<(i32, usize, &'static CommandSpec)> = all_commands()
        .iter()
        .enumerate()
        .filter(|(_, spec)| spec.palette)
        .filter_map(|(ix, spec)| {
            let hay = format!("{}: {}", spec.category.label(), spec.label);
            let s = fuzzy_score(query, &hay)?;
            Some((s, ix, spec))
        })
        .collect();
    if !query.trim().is_empty() {
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    }
    scored.into_iter().map(|(_, _, spec)| spec).collect()
}

pub fn render_palette_modal(
    editor: &Editor,
    state: &PaletteState,
    _window: &mut Window,
    cx: &mut Context<Editor>,
) -> impl IntoElement {
    let theme = &editor.theme;
    let overrides = &editor.config.keymaps;
    let commands = filtered_palette_commands(&state.query);
    let selected = state.selected_index.min(commands.len().saturating_sub(1));

    let list_items = if commands.is_empty() {
        vec![
            div()
                .px(px(16.))
                .py(px(20.))
                .text_size(px(13.))
                .text_color(theme.muted)
                .child("No matching commands")
                .into_any_element(),
        ]
    } else {
        commands
            .iter()
            .enumerate()
            .map(|(ix, spec)| {
                let is_sel = ix == selected;
                let bg = if is_sel { theme.surface_active } else { gpui::transparent_black() };
                let hover_bg = theme.surface_hover;
                let binding = effective_binding(spec, overrides);
                let cmd_id = spec.id;

                div()
                    .id(SharedString::from(format!("pal-item-{cmd_id}")))
                    .w_full()
                    .px(px(14.))
                    .py(px(8.))
                    .bg(bg)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .cursor(CursorStyle::PointingHand)
                    .hover(move |s| s.bg(hover_bg))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.execute_command_by_id(cmd_id, window, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme.muted)
                                    .child(format!("{}:", spec.category.label())),
                            )
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(if is_sel {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(if is_sel { theme.accent } else { theme.text })
                                    .child(spec.label),
                            ),
                    )
                    .when(!binding.is_empty(), |el| el.child(kbd_pill(format_shortcut(binding), theme)))
                    .into_any_element()
            })
            .collect()
    };

    div()
        .id("palette-backdrop")
        .occlude()
        .absolute()
        .inset_0()
        .bg(theme.overlay_scrim)
        .pt(px(56.))
        .flex()
        .justify_center()
        .items_start()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(gpui::MouseButton::Middle, |_, _, cx| cx.stop_propagation())
        .on_mouse_move(|_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|this, _, window, cx| {
            this.close_modal(window, cx);
        }))
        .child(
            div()
                .id("palette-panel")
                .w(px(560.))
                .max_w(px(640.))
                .rounded(px(10.))
                .bg(theme.panel_bg)
                .border_1()
                .border_color(theme.border_strong)
                .overflow_hidden()
                .flex()
                .flex_col()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .p(px(10.))
                        .border_b_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.accent)
                                .child(">"),
                        )
                        .child(div().flex_1().child(state.input.clone())),
                )
                .child(
                    div()
                        .id("palette-results")
                        .max_h(px(380.))
                        .overflow_y_scroll()
                        .py(px(4.))
                        .children(list_items),
                ),
        )
}
