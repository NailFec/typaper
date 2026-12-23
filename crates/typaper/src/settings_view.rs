//! Interactive Settings Page overlay rendered using `ui` primitives.

use gpui::{Context, CursorStyle, Div, FontWeight, SharedString, Window, div, prelude::*, px};
use typaper_core::config::{AppConfig, ThemeMode};

use crate::{
    editor::Editor,
    ui::{ButtonVariant, button, checkbox_control, divider, modal_backdrop, section_header, toggle_switch},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsTab {
    #[default]
    General,
    Appearance,
    Formatting,
    Preview,
}

impl SettingsTab {
    const ALL: [Self; 4] = [Self::General, Self::Appearance, Self::Formatting, Self::Preview];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Formatting => "Formatting",
            Self::Preview => "Preview",
        }
    }
}

pub fn render_settings_modal(
    editor: &Editor,
    active_tab: SettingsTab,
    _window: &mut Window,
    cx: &mut Context<Editor>,
) -> impl IntoElement {
    let theme = &editor.theme;
    let config = &editor.config;

    let sidebar = div()
        .w(px(176.))
        .h_full()
        .bg(theme.surface)
        .border_r_1()
        .border_color(theme.border)
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .px(px(8.))
                .pb(px(10.))
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child("Settings"),
        )
        .children(SettingsTab::ALL.iter().copied().map(|tab| {
            let selected = tab == active_tab;
            let bg = if selected { theme.surface_active } else { gpui::transparent_black() };
            let hover_bg = theme.surface_hover;
            let fg = if selected { theme.accent } else { theme.text };
            div()
                .id(SharedString::from(format!("settings-tab-{}", tab.label())))
                .px(px(10.))
                .py(px(7.))
                .rounded(px(6.))
                .bg(bg)
                .text_color(fg)
                .text_size(px(13.))
                .font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                .cursor(CursorStyle::PointingHand)
                .hover(move |s| s.bg(hover_bg))
                .on_click(cx.listener(move |this, _, _window, cx| {
                    this.open_settings_tab(tab, cx);
                }))
                .child(tab.label())
        }))
        .child(div().flex_1())
        .child(button("settings-keymaps-btn", "Keymaps...", ButtonVariant::Secondary, theme).on_click(
            cx.listener(|this, _, window, cx| {
                this.open_keymaps(window, cx);
            }),
        ))
        .child(button("settings-reset-btn", "Reset Defaults", ButtonVariant::Secondary, theme).on_click(
            cx.listener(|this, _, window, cx| {
                this.reset_config(window, cx);
            }),
        ));

    let body = match active_tab {
        SettingsTab::General => render_general_tab(editor, config, cx),
        SettingsTab::Appearance => render_appearance_tab(editor, config, cx),
        SettingsTab::Formatting => render_formatting_tab(editor, config, cx),
        SettingsTab::Preview => render_preview_tab(editor, config, cx),
    };

    modal_backdrop("settings-backdrop", theme)
        .on_click(cx.listener(|this, _, window, cx| {
            this.close_modal(window, cx);
        }))
        .child(
            div()
                .id("settings-dialog")
                .w(px(740.))
                .h(px(520.))
                .max_w(px(860.))
                .rounded(px(10.))
                .bg(theme.panel_bg)
                .border_1()
                .border_color(theme.border_strong)
                .overflow_hidden()
                .flex()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(sidebar)
                .child(
                    div()
                        .flex_1()
                        .h_full()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .px(px(20.))
                                .py(px(14.))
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
                                        .child(active_tab.label()),
                                )
                                .child(
                                    button("settings-close-btn", "Done", ButtonVariant::Primary, theme)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_modal(window, cx);
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .id("settings-scroll")
                                .flex_1()
                                .overflow_y_scroll()
                                .p(px(20.))
                                .flex()
                                .flex_col()
                                .gap(px(14.))
                                .child(body),
                        ),
                ),
        )
}

fn setting_row(
    title: &'static str,
    description: &'static str,
    control: impl IntoElement,
    theme: &crate::theme::Theme,
) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(13.5)).text_color(theme.text).child(title))
                .child(div().text_size(px(12.)).text_color(theme.muted).child(description)),
        )
        .child(control)
}

fn stepper(
    id_prefix: &'static str,
    value_label: String,
    on_dec: impl Fn(&mut Editor, &mut Window, &mut Context<Editor>) + 'static,
    on_inc: impl Fn(&mut Editor, &mut Window, &mut Context<Editor>) + 'static,
    theme: &crate::theme::Theme,
    cx: &mut Context<Editor>,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(
            button(SharedString::from(format!("{id_prefix}-dec")), "−", ButtonVariant::Secondary, theme)
                .on_click(cx.listener(move |this, _, window, cx| on_dec(this, window, cx))),
        )
        .child(
            div()
                .min_w(px(58.))
                .flex()
                .justify_center()
                .text_size(px(13.))
                .font_family(theme.mono_family.clone())
                .text_color(theme.text)
                .child(value_label),
        )
        .child(
            button(SharedString::from(format!("{id_prefix}-inc")), "+", ButtonVariant::Secondary, theme)
                .on_click(cx.listener(move |this, _, window, cx| on_inc(this, window, cx))),
        )
}

fn render_general_tab(editor: &Editor, config: &AppConfig, cx: &mut Context<Editor>) -> Div {
    let theme = &editor.theme;
    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(section_header("SAVING & SESSIONS", theme))
        .child(setting_row(
            "Real-time auto-save",
            "Automatically save edits to existing files and untitled drafts shortly after typing.",
            toggle_switch("set-realtime-save", config.editor.realtime_save, theme).on_click(cx.listener(
                |this, _, window, cx| {
                    this.update_config(window, cx, |c| c.editor.realtime_save = !c.editor.realtime_save);
                },
            )),
            theme,
        ))
        .child(setting_row(
            "Auto-save debounce delay",
            "Wait time after typing before saving changes to disk.",
            stepper(
                "autosave-delay",
                format!("{} ms", config.editor.autosave_delay_ms),
                |this, window, cx| {
                    this.update_config(window, cx, |c| {
                        c.editor.autosave_delay_ms = c.editor.autosave_delay_ms.saturating_sub(200).max(200);
                    });
                },
                |this, window, cx| {
                    this.update_config(window, cx, |c| {
                        c.editor.autosave_delay_ms = (c.editor.autosave_delay_ms + 200).min(5000);
                    });
                },
                theme,
                cx,
            ),
            theme,
        ))
        .child(setting_row(
            "Restore untitled draft on launch",
            "When opening typaper without a file argument, restore the last unsaved untitled draft.",
            toggle_switch("set-restore-draft", config.editor.restore_untitled_draft, theme).on_click(
                cx.listener(|this, _, window, cx| {
                    this.update_config(window, cx, |c| {
                        c.editor.restore_untitled_draft = !c.editor.restore_untitled_draft;
                    });
                }),
            ),
            theme,
        ))
        .child(divider(theme))
        .child(section_header("AUTO-PAIR DELIMITERS", theme))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    checkbox_control(
                        "set-autopair-asterisk",
                        "Auto-pair * (strong)",
                        config.editor.auto_pair_asterisk,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.update_config(window, cx, |c| {
                            c.editor.auto_pair_asterisk = !c.editor.auto_pair_asterisk;
                        });
                    })),
                )
                .child(
                    checkbox_control(
                        "set-autopair-underscore",
                        "Auto-pair _ (emphasis)",
                        config.editor.auto_pair_underscore,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.update_config(window, cx, |c| {
                            c.editor.auto_pair_underscore = !c.editor.auto_pair_underscore;
                        });
                    })),
                )
                .child(
                    checkbox_control(
                        "set-autopair-dollar",
                        "Auto-pair $ (math)",
                        config.editor.auto_pair_dollar,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.update_config(window, cx, |c| {
                            c.editor.auto_pair_dollar = !c.editor.auto_pair_dollar;
                        });
                    })),
                )
                .child(
                    checkbox_control(
                        "set-autopair-backtick",
                        "Auto-pair ` (raw)",
                        config.editor.auto_pair_backtick,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.update_config(window, cx, |c| {
                            c.editor.auto_pair_backtick = !c.editor.auto_pair_backtick;
                        });
                    })),
                )
                .child(
                    checkbox_control(
                        "set-autopair-brackets",
                        "Auto-pair (), [], {}",
                        config.editor.auto_pair_brackets,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.update_config(window, cx, |c| {
                            c.editor.auto_pair_brackets = !c.editor.auto_pair_brackets;
                        });
                    })),
                )
                .child(
                    checkbox_control(
                        "set-autopair-quotes",
                        "Auto-pair quotes",
                        config.editor.auto_pair_quotes,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.update_config(window, cx, |c| {
                            c.editor.auto_pair_quotes = !c.editor.auto_pair_quotes;
                        });
                    })),
                ),
        )
}

fn render_appearance_tab(editor: &Editor, config: &AppConfig, cx: &mut Context<Editor>) -> Div {
    let theme = &editor.theme;
    let modes = [(ThemeMode::System, "System"), (ThemeMode::Light, "Light"), (ThemeMode::Dark, "Dark")];
    let theme_picker = div().flex().gap(px(6.)).children(modes.into_iter().map(|(mode, label)| {
        let variant =
            if config.appearance.theme == mode { ButtonVariant::Primary } else { ButtonVariant::Secondary };
        button(SharedString::from(format!("theme-mode-{label}")), label, variant, theme).on_click(
            cx.listener(move |this, _, window, cx| {
                this.update_config(window, cx, |c| c.appearance.theme = mode);
            }),
        )
    }));

    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(section_header("THEME", theme))
        .child(setting_row(
            "Color appearance",
            "Uses default Light and default Dark themes.",
            theme_picker,
            theme,
        ))
        .child(divider(theme))
        .child(section_header("TYPOGRAPHY & LAYOUT", theme))
        .child(setting_row(
            "Font size",
            "Source editor monospace font size in pixels.",
            stepper(
                "font-size",
                format!("{:.0} px", config.appearance.font_size),
                |this, window, cx| {
                    this.update_config(window, cx, |c| {
                        c.appearance.font_size = (c.appearance.font_size - 1.0).max(12.0);
                        c.appearance.line_height = (c.appearance.font_size * 1.57).round();
                    });
                },
                |this, window, cx| {
                    this.update_config(window, cx, |c| {
                        c.appearance.font_size = (c.appearance.font_size + 1.0).min(28.0);
                        c.appearance.line_height = (c.appearance.font_size * 1.57).round();
                    });
                },
                theme,
                cx,
            ),
            theme,
        ))
        .child(setting_row(
            "Show line numbers",
            "Display a line-number gutter beside the Typst source.",
            toggle_switch("set-line-numbers", config.appearance.show_line_numbers, theme).on_click(
                cx.listener(|this, _, window, cx| {
                    this.update_config(window, cx, |c| {
                        c.appearance.show_line_numbers = !c.appearance.show_line_numbers;
                    });
                }),
            ),
            theme,
        ))
        .child(setting_row(
            "Show outline panel",
            "Display the document heading outline on the left (off by default).",
            toggle_switch("set-outline", config.appearance.show_outline, theme).on_click(cx.listener(
                |this, _, window, cx| {
                    this.update_config(window, cx, |c| {
                        c.appearance.show_outline = !c.appearance.show_outline;
                    });
                },
            )),
            theme,
        ))
}

fn render_formatting_tab(editor: &Editor, config: &AppConfig, cx: &mut Context<Editor>) -> Div {
    let theme = &editor.theme;
    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(section_header("TYPST FORMATTER (MANUAL TRIGGER ONLY)", theme))
        .child(setting_row(
            "Trim trailing whitespace",
            "Remove trailing spaces when running Format Document.",
            toggle_switch("fmt-trim", config.format.trim_trailing_whitespace, theme).on_click(cx.listener(
                |this, _, window, cx| {
                    this.update_config(window, cx, |c| {
                        c.format.trim_trailing_whitespace = !c.format.trim_trailing_whitespace;
                    });
                },
            )),
            theme,
        ))
        .child(setting_row(
            "Collapse consecutive blank lines",
            "Limit runs of empty lines to two blank lines.",
            toggle_switch("fmt-blanks", config.format.collapse_blank_lines, theme).on_click(cx.listener(
                |this, _, window, cx| {
                    this.update_config(window, cx, |c| {
                        c.format.collapse_blank_lines = !c.format.collapse_blank_lines;
                    });
                },
            )),
            theme,
        ))
        .child(setting_row(
            "Ensure final newline",
            "End formatted documents with a single trailing newline.",
            toggle_switch("fmt-eof-nl", config.format.ensure_final_newline, theme).on_click(cx.listener(
                |this, _, window, cx| {
                    this.update_config(window, cx, |c| {
                        c.format.ensure_final_newline = !c.format.ensure_final_newline;
                    });
                },
            )),
            theme,
        ))
}

fn render_preview_tab(editor: &Editor, config: &AppConfig, cx: &mut Context<Editor>) -> Div {
    let theme = &editor.theme;
    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(section_header("LIVE PREVIEW", theme))
        .child(setting_row(
            "Show preview pane",
            "Keep the compiled Typst preview on the right of the source editor.",
            toggle_switch("set-preview", config.appearance.show_preview, theme).on_click(cx.listener(
                |this, _, window, cx| {
                    this.update_config(window, cx, |c| {
                        c.appearance.show_preview = !c.appearance.show_preview;
                    });
                    this.schedule_preview(window, cx);
                },
            )),
            theme,
        ))
        .child(setting_row(
            "Compile delay",
            "Wait time after typing before recompiling the preview.",
            stepper(
                "compile-delay",
                format!("{} ms", config.editor.compile_delay_ms),
                |this, window, cx| {
                    this.update_config(window, cx, |c| {
                        c.editor.compile_delay_ms = c.editor.compile_delay_ms.saturating_sub(50).max(50);
                    });
                },
                |this, window, cx| {
                    this.update_config(window, cx, |c| {
                        c.editor.compile_delay_ms = (c.editor.compile_delay_ms + 50).min(2000);
                    });
                },
                theme,
                cx,
            ),
            theme,
        ))
        .child(setting_row(
            "Preview zoom",
            "Scale of compiled pages in the preview pane.",
            stepper(
                "preview-zoom",
                format!("{:.0}%", config.appearance.preview_zoom * 100.0),
                |this, window, cx| this.zoom_preview(-0.1, window, cx),
                |this, window, cx| this.zoom_preview(0.1, window, cx),
                theme,
                cx,
            ),
            theme,
        ))
}
