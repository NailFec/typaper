//! Top head decoration bar (File, Edit, Format, View, Tools, Help) and About modal.

use std::path::PathBuf;

use gpui::{Context, CursorStyle, Div, FontWeight, MouseButton, SharedString, div, prelude::*, px};

use crate::{
    editor::Editor,
    keymaps::{all_commands, effective_binding, format_shortcut},
    ui::{ButtonVariant, button, divider, modal_backdrop},
};

pub const MENU_BAR_HEIGHT: f32 = 32.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    File,
    Edit,
    Format,
    View,
    Tools,
    Help,
}

impl MenuKind {
    pub const ALL: [Self; 6] = [Self::File, Self::Edit, Self::Format, Self::View, Self::Tools, Self::Help];

    pub fn label(self) -> &'static str {
        match self {
            Self::File => "File",
            Self::Edit => "Edit",
            Self::Format => "Format",
            Self::View => "View",
            Self::Tools => "Tools",
            Self::Help => "Help",
        }
    }

    fn left_offset(self) -> f32 {
        match self {
            Self::File => 8.0,
            Self::Edit => 50.0,
            Self::Format => 94.0,
            Self::View => 156.0,
            Self::Tools => 204.0,
            Self::Help => 256.0,
        }
    }
}

enum MenuItem {
    Command { id: &'static str, label: &'static str, checked: Option<bool> },
    RecentFile(PathBuf),
    About,
    Separator,
}

fn shortcut_for(editor: &Editor, cmd_id: &str) -> String {
    all_commands()
        .iter()
        .find(|c| c.id == cmd_id)
        .map(|spec| format_shortcut(effective_binding(spec, &editor.config.keymaps)))
        .filter(|s| s != "Unbound")
        .unwrap_or_default()
}

fn menu_items(editor: &Editor, kind: MenuKind) -> Vec<MenuItem> {
    match kind {
        MenuKind::File => {
            let mut items = vec![
                MenuItem::Command { id: "file.new", label: "New File", checked: None },
                MenuItem::Command { id: "file.open", label: "Open File...", checked: None },
            ];
            if !editor.config.recent_files.is_empty() {
                items.push(MenuItem::Separator);
                for p in editor.config.recent_files.iter().take(5) {
                    items.push(MenuItem::RecentFile(p.clone()));
                }
            }
            items.extend([
                MenuItem::Separator,
                MenuItem::Command { id: "file.save", label: "Save", checked: None },
                MenuItem::Command { id: "file.save_as", label: "Save As...", checked: None },
                MenuItem::Separator,
                MenuItem::Command { id: "file.close", label: "Close Window", checked: None },
                MenuItem::Command { id: "file.quit", label: "Quit typaper", checked: None },
            ]);
            items
        }
        MenuKind::Edit => vec![
            MenuItem::Command { id: "edit.undo", label: "Undo", checked: None },
            MenuItem::Command { id: "edit.redo", label: "Redo", checked: None },
            MenuItem::Separator,
            MenuItem::Command { id: "edit.cut", label: "Cut", checked: None },
            MenuItem::Command { id: "edit.copy", label: "Copy", checked: None },
            MenuItem::Command { id: "edit.paste", label: "Paste", checked: None },
            MenuItem::Separator,
            MenuItem::Command { id: "edit.find", label: "Find...", checked: None },
            MenuItem::Command { id: "edit.replace", label: "Find and Replace...", checked: None },
            MenuItem::Separator,
            MenuItem::Command { id: "edit.select_all", label: "Select All", checked: None },
            MenuItem::Command { id: "edit.indent", label: "Indent", checked: None },
            MenuItem::Command { id: "edit.outdent", label: "Outdent", checked: None },
        ],
        MenuKind::Format => vec![
            MenuItem::Command { id: "format.bold", label: "Bold", checked: None },
            MenuItem::Command { id: "format.italic", label: "Italic", checked: None },
            MenuItem::Command { id: "format.strikethrough", label: "Strikethrough", checked: None },
            MenuItem::Command { id: "format.inline_code", label: "Inline Code", checked: None },
            MenuItem::Command { id: "format.link", label: "Link", checked: None },
            MenuItem::Separator,
            MenuItem::Command { id: "format.heading1", label: "Heading 1", checked: None },
            MenuItem::Command { id: "format.heading2", label: "Heading 2", checked: None },
            MenuItem::Command { id: "format.heading3", label: "Heading 3", checked: None },
            MenuItem::Command { id: "format.heading0", label: "Paragraph", checked: None },
            MenuItem::Separator,
            MenuItem::Command { id: "format.document", label: "Format Document", checked: None },
        ],
        MenuKind::View => vec![
            MenuItem::Command {
                id: "view.preview",
                label: "Preview",
                checked: Some(editor.config.appearance.show_preview),
            },
            MenuItem::Command {
                id: "view.line_numbers",
                label: "Line Numbers",
                checked: Some(editor.config.appearance.show_line_numbers),
            },
            MenuItem::Command {
                id: "view.outline",
                label: "Outline",
                checked: Some(editor.config.appearance.show_outline),
            },
            MenuItem::Separator,
            MenuItem::Command { id: "view.cycle_theme", label: "Cycle Theme", checked: None },
        ],
        MenuKind::Tools => vec![
            MenuItem::Command { id: "tools.palette", label: "Command Palette...", checked: None },
            MenuItem::Separator,
            MenuItem::Command { id: "tools.settings", label: "Settings...", checked: None },
            MenuItem::Command { id: "tools.keymaps", label: "Keymaps...", checked: None },
        ],
        MenuKind::Help => vec![
            MenuItem::Command { id: "tools.palette", label: "Command Palette...", checked: None },
            MenuItem::Command { id: "tools.keymaps", label: "Keyboard Shortcuts...", checked: None },
            MenuItem::Separator,
            MenuItem::About,
        ],
    }
}

pub fn render_menu_bar(editor: &Editor, cx: &mut Context<Editor>) -> Div {
    let theme = &editor.theme;
    let open_menu = editor.open_menu;
    let doc_label = {
        let name = editor
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".to_string());
        if editor.document.is_dirty() { format!("● {name}") } else { name }
    };

    div()
        .w_full()
        .h(px(MENU_BAR_HEIGHT))
        .px(px(8.))
        .bg(theme.surface)
        .border_b_1()
        .border_color(theme.border)
        .flex()
        .items_center()
        .justify_between()
        .child(div().flex().items_center().gap(px(2.)).children(MenuKind::ALL.into_iter().map(|kind| {
            let is_open = open_menu == Some(kind);
            let bg = if is_open { theme.surface_active } else { gpui::transparent_black() };
            let hover_bg = theme.surface_hover;
            div()
                .id(SharedString::from(format!("menubar-{}", kind.label())))
                .px(px(8.))
                .py(px(3.))
                .rounded(px(4.))
                .bg(bg)
                .text_size(px(12.5))
                .text_color(theme.text)
                .cursor(CursorStyle::PointingHand)
                .hover(move |s| s.bg(hover_bg))
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered && this.open_menu.is_some() && this.open_menu != Some(kind) {
                        this.open_menu = Some(kind);
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_menu(kind, cx);
                }))
                .child(kind.label())
        })))
        .child(div().text_size(px(12.)).text_color(theme.muted).child(doc_label))
}

pub fn render_menu_dropdown(editor: &Editor, kind: MenuKind, cx: &mut Context<Editor>) -> impl IntoElement {
    let theme = &editor.theme;
    let items = menu_items(editor, kind);
    let hover_bg = theme.surface_hover;

    div()
        .id("menu-dismiss-backdrop")
        .occlude()
        .absolute()
        .top(px(MENU_BAR_HEIGHT))
        .left_0()
        .right_0()
        .bottom_0()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_move(|_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|this, _, _, cx| {
            this.open_menu = None;
            cx.notify();
        }))
        .child(
            div()
                .id("menu-dropdown-panel")
                .absolute()
                .top(px(2.))
                .left(px(kind.left_offset()))
                .min_w(px(228.))
                .py(px(4.))
                .rounded(px(8.))
                .bg(theme.panel_bg)
                .border_1()
                .border_color(theme.border_strong)
                .flex()
                .flex_col()
                .on_click(|_, _, cx| cx.stop_propagation())
                .children(items.into_iter().enumerate().map(|(ix, item)| {
                    match item {
                        MenuItem::Separator => div().py(px(3.)).child(divider(theme)).into_any_element(),
                        MenuItem::Command { id, label, checked } => {
                            let sc = shortcut_for(editor, id);
                            let check_mark = match checked {
                                Some(true) => "✓",
                                Some(false) => "",
                                None => "",
                            };
                            div()
                                .id(SharedString::from(format!("menu-cmd-{ix}-{id}")))
                                .px(px(10.))
                                .py(px(6.))
                                .mx(px(4.))
                                .rounded(px(5.))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(16.))
                                .cursor(CursorStyle::PointingHand)
                                .hover(move |s| s.bg(hover_bg))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_menu = None;
                                    this.execute_command_by_id(id, window, cx);
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .child(
                                            div()
                                                .w(px(12.))
                                                .text_size(px(12.))
                                                .text_color(theme.accent)
                                                .child(check_mark),
                                        )
                                        .child(div().text_size(px(12.5)).text_color(theme.text).child(label)),
                                )
                                .when(!sc.is_empty(), |el| {
                                    el.child(div().text_size(px(11.)).text_color(theme.muted).child(sc))
                                })
                                .into_any_element()
                        }
                        MenuItem::RecentFile(path) => {
                            let name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| path.display().to_string());
                            div()
                                .id(SharedString::from(format!("menu-recent-{ix}")))
                                .px(px(10.))
                                .py(px(5.))
                                .mx(px(4.))
                                .rounded(px(5.))
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .cursor(CursorStyle::PointingHand)
                                .hover(move |s| s.bg(hover_bg))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_menu = None;
                                    this.open_specific_path(path.clone(), window, cx);
                                }))
                                .child(div().w(px(12.)))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(theme.muted)
                                        .child(format!("Recent: {name}")),
                                )
                                .into_any_element()
                        }
                        MenuItem::About => div()
                            .id("menu-about")
                            .px(px(10.))
                            .py(px(6.))
                            .mx(px(4.))
                            .rounded(px(5.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .cursor(CursorStyle::PointingHand)
                            .hover(move |s| s.bg(hover_bg))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_menu = None;
                                this.open_about(cx);
                            }))
                            .child(div().w(px(12.)))
                            .child(div().text_size(px(12.5)).text_color(theme.text).child("About typaper"))
                            .into_any_element(),
                    }
                })),
        )
}

pub fn render_about_modal(editor: &Editor, cx: &mut Context<Editor>) -> impl IntoElement {
    let theme = &editor.theme;
    modal_backdrop("about-backdrop", theme)
        .on_click(cx.listener(|this, _, window, cx| {
            this.close_modal(window, cx);
        }))
        .child(
            div()
                .id("about-dialog")
                .w(px(380.))
                .p(px(20.))
                .rounded(px(10.))
                .bg(theme.panel_bg)
                .border_1()
                .border_color(theme.border_strong)
                .flex()
                .flex_col()
                .gap(px(10.))
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text)
                        .child(format!("typaper {}", env!("CARGO_PKG_VERSION"))),
                )
                .child(div().text_size(px(13.)).text_color(theme.muted).child(
                    "A fast, native Typst editor with source on the left and live preview on the right.",
                ))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.muted)
                        .child("Licensed under Apache-2.0. Press Ctrl+Shift+P for the Command Palette."),
                )
                .child(div().pt(px(6.)).flex().justify_end().child(
                    button("about-close", "Close", ButtonVariant::Primary, theme).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.close_modal(window, cx);
                        },
                    )),
                )),
        )
}
