//! DaVinci Resolve-style interactive Keymaps Page:
//! visual physical keyboard heat-map at the top + category sidebar and
//! searchable command table with live keystroke recording & conflict detection below.

use std::collections::HashSet;

use gpui::{Context, CursorStyle, Div, Entity, FontWeight, SharedString, Window, div, prelude::*, px};

use crate::{
    editor::Editor,
    keymaps::{
        CommandCategory, CommandSpec, all_commands, binding_conflicts, effective_binding, format_shortcut,
        parse_binding_parts,
    },
    ui::{ButtonVariant, TextInput, badge, button, kbd_pill, modal_backdrop, section_header},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeymapCategoryFilter {
    #[default]
    All,
    Category(CommandCategory),
    Conflicts,
}

pub struct KeymapsState {
    pub search_input: Entity<TextInput>,
    pub query: String,
    pub category: KeymapCategoryFilter,
    /// Modifier lens for the visual keyboard at the top.
    pub mod_secondary: bool,
    pub mod_alt: bool,
    pub mod_shift: bool,
    /// Currently selected physical key on the visual keyboard (filters the list below).
    pub selected_key: Option<String>,
    /// Command ID currently listening for a new keystroke recording.
    pub recording_command: Option<&'static str>,
}

impl KeymapsState {
    pub fn new(search_input: Entity<TextInput>) -> Self {
        Self {
            search_input,
            query: String::new(),
            category: KeymapCategoryFilter::All,
            mod_secondary: true, // Default lens shows Ctrl/Cmd shortcuts immediately!
            mod_alt: false,
            mod_shift: false,
            selected_key: None,
            recording_command: None,
        }
    }
}

struct KeyCap {
    id: &'static str,
    label: &'static str,
    width: f32,
}

const ROW_1: &[KeyCap] = &[
    KeyCap { id: "escape", label: "Esc", width: 42. },
    KeyCap { id: "1", label: "1", width: 38. },
    KeyCap { id: "2", label: "2", width: 38. },
    KeyCap { id: "3", label: "3", width: 38. },
    KeyCap { id: "4", label: "4", width: 38. },
    KeyCap { id: "5", label: "5", width: 38. },
    KeyCap { id: "6", label: "6", width: 38. },
    KeyCap { id: "7", label: "7", width: 38. },
    KeyCap { id: "8", label: "8", width: 38. },
    KeyCap { id: "9", label: "9", width: 38. },
    KeyCap { id: "0", label: "0", width: 38. },
    KeyCap { id: "-", label: "-", width: 38. },
    KeyCap { id: "=", label: "=", width: 38. },
    KeyCap { id: "backspace", label: "Bksp", width: 64. },
    KeyCap { id: "home", label: "Home", width: 46. },
    KeyCap { id: "pageup", label: "PgUp", width: 46. },
];

const ROW_2: &[KeyCap] = &[
    KeyCap { id: "tab", label: "Tab", width: 54. },
    KeyCap { id: "q", label: "Q", width: 38. },
    KeyCap { id: "w", label: "W", width: 38. },
    KeyCap { id: "e", label: "E", width: 38. },
    KeyCap { id: "r", label: "R", width: 38. },
    KeyCap { id: "t", label: "T", width: 38. },
    KeyCap { id: "y", label: "Y", width: 38. },
    KeyCap { id: "u", label: "U", width: 38. },
    KeyCap { id: "i", label: "I", width: 38. },
    KeyCap { id: "o", label: "O", width: 38. },
    KeyCap { id: "p", label: "P", width: 38. },
    KeyCap { id: "[", label: "[", width: 38. },
    KeyCap { id: "]", label: "]", width: 38. },
    KeyCap { id: "\\", label: "\\", width: 52. },
    KeyCap { id: "end", label: "End", width: 46. },
    KeyCap { id: "pagedown", label: "PgDn", width: 46. },
];

const ROW_3: &[KeyCap] = &[
    KeyCap { id: "a", label: "A", width: 38. },
    KeyCap { id: "s", label: "S", width: 38. },
    KeyCap { id: "d", label: "D", width: 38. },
    KeyCap { id: "f", label: "F", width: 38. },
    KeyCap { id: "g", label: "G", width: 38. },
    KeyCap { id: "h", label: "H", width: 38. },
    KeyCap { id: "j", label: "J", width: 38. },
    KeyCap { id: "k", label: "K", width: 38. },
    KeyCap { id: "l", label: "L", width: 38. },
    KeyCap { id: ";", label: ";", width: 38. },
    KeyCap { id: "'", label: "'", width: 38. },
    KeyCap { id: "enter", label: "Enter", width: 78. },
    KeyCap { id: "delete", label: "Del", width: 46. },
    KeyCap { id: "up", label: "↑", width: 46. },
];

const ROW_4: &[KeyCap] = &[
    KeyCap { id: "z", label: "Z", width: 38. },
    KeyCap { id: "x", label: "X", width: 38. },
    KeyCap { id: "c", label: "C", width: 38. },
    KeyCap { id: "v", label: "V", width: 38. },
    KeyCap { id: "b", label: "B", width: 38. },
    KeyCap { id: "n", label: "N", width: 38. },
    KeyCap { id: "m", label: "M", width: 38. },
    KeyCap { id: ",", label: ",", width: 38. },
    KeyCap { id: ".", label: ".", width: 38. },
    KeyCap { id: "/", label: "/", width: 38. },
    KeyCap { id: "space", label: "Space", width: 112. },
    KeyCap { id: "left", label: "←", width: 38. },
    KeyCap { id: "down", label: "↓", width: 38. },
    KeyCap { id: "right", label: "→", width: 38. },
];

pub fn render_keymaps_modal(
    editor: &Editor,
    state: &KeymapsState,
    _window: &mut Window,
    cx: &mut Context<Editor>,
) -> impl IntoElement {
    let theme = &editor.theme;
    let overrides = &editor.config.keymaps;
    let conflicts = binding_conflicts(overrides);

    // Determine which physical keys are bound under the active modifier lens.
    let mut bound_keys: HashSet<String> = HashSet::new();
    let mut conflict_keys: HashSet<String> = HashSet::new();
    for spec in all_commands() {
        let b = effective_binding(spec, overrides);
        if b.is_empty() {
            continue;
        }
        let (sec, alt, sh, key) = parse_binding_parts(b);
        if sec == state.mod_secondary && alt == state.mod_alt && sh == state.mod_shift {
            if conflicts.contains_key(&b.to_ascii_lowercase()) {
                conflict_keys.insert(key.clone());
            }
            bound_keys.insert(key);
        }
    }

    let secondary_name = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
    let alt_name = if cfg!(target_os = "macos") { "Opt" } else { "Alt" };

    // Modifier toggle bar (DaVinci Resolve-style visual keyboard lens).
    let mod_bar = div()
        .flex()
        .items_center()
        .justify_between()
        .pb(px(8.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(div().text_size(px(12.)).text_color(theme.muted).child("Modifiers:"))
                .child(
                    button(
                        "km-mod-sec",
                        secondary_name,
                        if state.mod_secondary { ButtonVariant::Primary } else { ButtonVariant::Secondary },
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.keymaps_toggle_mod(true, false, false, cx);
                    })),
                )
                .child(
                    button(
                        "km-mod-shift",
                        "Shift",
                        if state.mod_shift { ButtonVariant::Primary } else { ButtonVariant::Secondary },
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.keymaps_toggle_mod(false, false, true, cx);
                    })),
                )
                .child(
                    button(
                        "km-mod-alt",
                        alt_name,
                        if state.mod_alt { ButtonVariant::Primary } else { ButtonVariant::Secondary },
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.keymaps_toggle_mod(false, true, false, cx);
                    })),
                )
                .when(state.selected_key.is_some(), |el| {
                    let key_label = state.selected_key.clone().unwrap_or_default().to_ascii_uppercase();
                    el.child(
                        button(
                            "km-clear-key-filter",
                            format!("Key: {key_label} ×"),
                            ButtonVariant::Secondary,
                            theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.keymaps_select_key(None, cx);
                        })),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .text_size(px(11.5))
                .text_color(theme.muted)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(div().w(px(8.)).h(px(8.)).rounded_full().bg(theme.accent))
                        .child("Bound"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(div().w(px(8.)).h(px(8.)).rounded_full().bg(theme.danger))
                        .child("Conflict"),
                ),
        );

    let keyboard = div()
        .w_full()
        .p(px(12.))
        .bg(theme.surface)
        .border_b_1()
        .border_color(theme.border)
        .flex()
        .flex_col()
        .gap(px(5.))
        .child(mod_bar)
        .children([ROW_1, ROW_2, ROW_3, ROW_4].into_iter().enumerate().map(|(r_ix, row)| {
            div().flex().items_center().justify_center().gap(px(4.)).children(row.iter().map(|cap| {
                let is_bound = bound_keys.contains(cap.id);
                let is_conflict = conflict_keys.contains(cap.id);
                let is_selected = state.selected_key.as_deref() == Some(cap.id);
                let bg = if is_selected {
                    theme.accent
                } else if is_conflict {
                    theme.danger
                } else if is_bound {
                    theme.surface_active
                } else {
                    theme.panel_bg
                };
                let fg = if is_selected || is_conflict {
                    theme.accent_text
                } else if is_bound {
                    theme.accent
                } else {
                    theme.muted
                };
                let border = if is_selected || is_bound { theme.accent } else { theme.border };
                let cap_id = cap.id.to_string();
                div()
                    .id(SharedString::from(format!("kb-{r_ix}-{}", cap.id)))
                    .w(px(cap.width))
                    .h(px(30.))
                    .rounded(px(5.))
                    .bg(bg)
                    .border_1()
                    .border_color(border)
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .text_size(px(11.5))
                    .font_weight(if is_bound || is_selected {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(fg)
                    .cursor(CursorStyle::PointingHand)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.keymaps_select_key(Some(cap_id.clone()), cx);
                    }))
                    .child(cap.label)
            }))
        }));

    // Filter commands by category, selected physical key, and search query.
    let q = state.query.trim().to_ascii_lowercase();
    let filtered: Vec<&'static CommandSpec> = all_commands()
        .iter()
        .filter(|spec| {
            let binding = effective_binding(spec, overrides);
            match state.category {
                KeymapCategoryFilter::All => {}
                KeymapCategoryFilter::Category(c) if spec.category != c => return false,
                KeymapCategoryFilter::Category(_) => {}
                KeymapCategoryFilter::Conflicts => {
                    if !conflicts.contains_key(&binding.to_ascii_lowercase()) {
                        return false;
                    }
                }
            }
            if let Some(sel_key) = &state.selected_key {
                let (_, _, _, key) = parse_binding_parts(binding);
                if key != *sel_key {
                    return false;
                }
            }
            if !q.is_empty() {
                let hay = format!(
                    "{} {} {} {}",
                    spec.label.to_ascii_lowercase(),
                    spec.category.label().to_ascii_lowercase(),
                    binding.to_ascii_lowercase(),
                    format_shortcut(binding).to_ascii_lowercase()
                );
                if !hay.contains(&q) {
                    return false;
                }
            }
            true
        })
        .collect();

    // Left category sidebar.
    let mut cat_items: Vec<(KeymapCategoryFilter, SharedString)> =
        vec![(KeymapCategoryFilter::All, "All Commands".into())];
    for c in CommandCategory::ALL {
        cat_items.push((KeymapCategoryFilter::Category(c), c.label().into()));
    }
    if !conflicts.is_empty() {
        cat_items.push((
            KeymapCategoryFilter::Conflicts,
            SharedString::from(format!("Conflicts ({})", conflicts.len())),
        ));
    }

    let cat_sidebar = div()
        .w(px(164.))
        .h_full()
        .bg(theme.surface)
        .border_r_1()
        .border_color(theme.border)
        .p(px(10.))
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(section_header("COMMANDS", theme))
        .children(cat_items.into_iter().enumerate().map(|(ix, (filter, label))| {
            let selected = state.category == filter;
            let bg = if selected { theme.surface_active } else { gpui::transparent_black() };
            let fg = if matches!(filter, KeymapCategoryFilter::Conflicts) {
                theme.danger
            } else if selected {
                theme.accent
            } else {
                theme.text
            };
            let hover_bg = theme.surface_hover;
            div()
                .id(SharedString::from(format!("km-cat-{ix}")))
                .px(px(8.))
                .py(px(6.))
                .rounded(px(5.))
                .bg(bg)
                .text_color(fg)
                .text_size(px(12.5))
                .cursor(CursorStyle::PointingHand)
                .hover(move |s| s.bg(hover_bg))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.keymaps_set_category(filter, cx);
                }))
                .child(label)
        }));

    // Command table rows.
    let rows: Vec<Div> = filtered
        .into_iter()
        .map(|spec| {
            let binding = effective_binding(spec, overrides);
            let is_custom = overrides.contains_key(spec.id);
            let is_recording = state.recording_command == Some(spec.id);
            let is_conflict = !binding.is_empty() && conflicts.contains_key(&binding.to_ascii_lowercase());
            let cmd_id = spec.id;
            let hover_bg = theme.surface_hover;

            div()
                .w_full()
                .px(px(12.))
                .py(px(7.))
                .border_b_1()
                .border_color(theme.border)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .hover(move |s| s.bg(hover_bg))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(div().text_size(px(13.)).text_color(theme.text).child(spec.label))
                        .child(badge(spec.category.label(), theme.muted, theme.surface))
                        .when(is_conflict, |el| el.child(badge("Conflict", theme.error_text, theme.danger))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(if is_recording {
                            badge("Press shortcut... (Esc)", theme.accent_text, theme.accent)
                        } else {
                            kbd_pill(format_shortcut(binding), theme)
                        })
                        .child(
                            button(
                                SharedString::from(format!("km-rec-{cmd_id}")),
                                if is_recording { "Cancel" } else { "Bind" },
                                if is_recording { ButtonVariant::Primary } else { ButtonVariant::Secondary },
                                theme,
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.keymaps_toggle_record(cmd_id, window, cx);
                            })),
                        )
                        .when(!binding.is_empty(), |el| {
                            el.child(
                                button(
                                    SharedString::from(format!("km-clr-{cmd_id}")),
                                    "×",
                                    ButtonVariant::Ghost,
                                    theme,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.keymaps_set_binding(cmd_id, String::new(), window, cx);
                                    },
                                )),
                            )
                        })
                        .when(is_custom, |el| {
                            el.child(
                                button(
                                    SharedString::from(format!("km-rst-{cmd_id}")),
                                    "Reset",
                                    ButtonVariant::Ghost,
                                    theme,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.keymaps_reset_one(cmd_id, window, cx);
                                    },
                                )),
                            )
                        }),
                )
        })
        .collect();

    modal_backdrop("keymaps-backdrop", theme)
        .on_click(cx.listener(|this, _, window, cx| {
            this.close_modal(window, cx);
        }))
        .child(
            div()
                .id("keymaps-dialog")
                .w(px(820.))
                .h(px(600.))
                .max_w(px(900.))
                .rounded(px(10.))
                .bg(theme.panel_bg)
                .border_1()
                .border_color(theme.border_strong)
                .overflow_hidden()
                .flex()
                .flex_col()
                .on_click(|_, _, cx| cx.stop_propagation())
                // Header
                .child(
                    div()
                        .px(px(16.))
                        .py(px(10.))
                        .border_b_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child("Keyboard Customization"),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    button("km-reset-all", "Reset All", ButtonVariant::Secondary, theme)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.keymaps_reset_all(window, cx);
                                        })),
                                )
                                .child(button("km-done", "Done", ButtonVariant::Primary, theme).on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.close_modal(window, cx);
                                    }),
                                )),
                        ),
                )
                // Top DaVinci-style physical keyboard
                .child(keyboard)
                // Bottom split: categories + searchable command list
                .child(
                    div().flex_1().min_h(px(0.)).flex().child(cat_sidebar).child(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .p(px(10.))
                                    .border_b_1()
                                    .border_color(theme.border)
                                    .child(state.search_input.clone()),
                            )
                            .child(div().id("keymaps-list").flex_1().overflow_y_scroll().children(rows)),
                    ),
                ),
        )
}
