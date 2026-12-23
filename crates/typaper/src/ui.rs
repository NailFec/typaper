//! Reusable GPUI UI components and design-system primitives for `typaper`.
//!
//! All components consume semantic tokens from [`Theme`] so both Default Light
//! and Default Dark appearances stay consistent without custom theme bloat.

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, Div, ElementId, ElementInputHandler,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton, MouseDownEvent,
    Pixels, Point, Render, SharedString, Stateful, UTF16Selection, Window, div, prelude::*, px,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::theme::Theme;

// ---------------------------------------------------------------------------
// TextInput: single-line focusable input with cursor, selection & IME support
// ---------------------------------------------------------------------------

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub enum TextInputEvent {
    Changed(String),
    Submit(String),
    Cancel,
    ArrowUp,
    ArrowDown,
    Tab,
}

pub struct TextInput {
    pub focus_handle: FocusHandle,
    value: String,
    placeholder: SharedString,
    anchor: usize,
    head: usize,
    marked_range: Option<Range<usize>>,
    theme: Theme,
    compact: bool,
}

impl EventEmitter<TextInputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextInput {
    pub fn new(cx: &mut Context<Self>, placeholder: impl Into<SharedString>, theme: Theme) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            value: String::new(),
            placeholder: placeholder.into(),
            anchor: 0,
            head: 0,
            marked_range: None,
            theme,
            compact: false,
        }
    }

    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    #[allow(dead_code)]
    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    #[allow(dead_code)]
    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set_value(&mut self, value: impl Into<String>, cx: &mut Context<Self>) {
        self.value = value.into();
        let len = self.value.len();
        self.anchor = len;
        self.head = len;
        self.marked_range = None;
        cx.notify();
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.anchor = 0;
        self.head = self.value.len();
        cx.notify();
    }

    fn sel_range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    fn clamp_boundary(&self, idx: usize) -> usize {
        let mut i = idx.min(self.value.len());
        while i > 0 && !self.value.is_char_boundary(i) {
            i -= 1;
        }
        i
    }

    fn prev_grapheme(&self, idx: usize) -> usize {
        let prefix = &self.value[..self.clamp_boundary(idx)];
        prefix.grapheme_indices(true).next_back().map_or(0, |(i, _)| i)
    }

    fn next_grapheme(&self, idx: usize) -> usize {
        let start = self.clamp_boundary(idx);
        let suffix = &self.value[start..];
        suffix.graphemes(true).next().map_or(self.value.len(), |g| start + g.len())
    }

    fn replace_bytes(&mut self, range: Range<usize>, text: &str, cx: &mut Context<Self>) {
        let start = self.clamp_boundary(range.start);
        let end = self.clamp_boundary(range.end).max(start);
        let clean = text.replace(['\r', '\n'], " ");
        self.value.replace_range(start..end, &clean);
        let caret = start + clean.len();
        self.anchor = caret;
        self.head = caret;
        cx.emit(TextInputEvent::Changed(self.value.clone()));
        cx.notify();
    }

    fn byte_to_utf16(&self, byte_idx: usize) -> usize {
        self.value[..self.clamp_boundary(byte_idx)].encode_utf16().count()
    }

    fn utf16_to_byte(&self, utf16_idx: usize) -> usize {
        let mut count = 0;
        for (ix, ch) in self.value.char_indices() {
            if count >= utf16_idx {
                return ix;
            }
            count += ch.len_utf16();
        }
        self.value.len()
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = &event.keystroke.modifiers;
        let secondary = mods.secondary(cx);

        match key {
            "escape" => {
                cx.stop_propagation();
                cx.emit(TextInputEvent::Cancel);
            }
            "enter" => {
                cx.stop_propagation();
                cx.emit(TextInputEvent::Submit(self.value.clone()));
            }
            "up" => {
                cx.stop_propagation();
                cx.emit(TextInputEvent::ArrowUp);
            }
            "down" => {
                cx.stop_propagation();
                cx.emit(TextInputEvent::ArrowDown);
            }
            "tab" => {
                cx.stop_propagation();
                cx.emit(TextInputEvent::Tab);
            }
            "backspace" => {
                cx.stop_propagation();
                let r = self.sel_range();
                if !r.is_empty() {
                    self.replace_bytes(r, "", cx);
                } else if self.head > 0 {
                    let prev = self.prev_grapheme(self.head);
                    self.replace_bytes(prev..self.head, "", cx);
                }
            }
            "delete" => {
                cx.stop_propagation();
                let r = self.sel_range();
                if !r.is_empty() {
                    self.replace_bytes(r, "", cx);
                } else if self.head < self.value.len() {
                    let next = self.next_grapheme(self.head);
                    self.replace_bytes(self.head..next, "", cx);
                }
            }
            "left" => {
                cx.stop_propagation();
                let target = if !mods.shift && self.anchor != self.head {
                    self.sel_range().start
                } else {
                    self.prev_grapheme(self.head)
                };
                self.head = target;
                if !mods.shift {
                    self.anchor = target;
                }
                cx.notify();
            }
            "right" => {
                cx.stop_propagation();
                let target = if !mods.shift && self.anchor != self.head {
                    self.sel_range().end
                } else {
                    self.next_grapheme(self.head)
                };
                self.head = target;
                if !mods.shift {
                    self.anchor = target;
                }
                cx.notify();
            }
            "home" => {
                cx.stop_propagation();
                self.head = 0;
                if !mods.shift {
                    self.anchor = 0;
                }
                cx.notify();
            }
            "end" => {
                cx.stop_propagation();
                self.head = self.value.len();
                if !mods.shift {
                    self.anchor = self.head;
                }
                cx.notify();
            }
            "a" if secondary => {
                cx.stop_propagation();
                self.select_all(cx);
            }
            "c" if secondary => {
                cx.stop_propagation();
                let r = self.sel_range();
                if !r.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.value[r].to_string()));
                }
            }
            "x" if secondary => {
                cx.stop_propagation();
                let r = self.sel_range();
                if !r.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.value[r.clone()].to_string()));
                    self.replace_bytes(r, "", cx);
                }
            }
            "v" if secondary => {
                cx.stop_propagation();
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let r = self.sel_range();
                    self.replace_bytes(r, &text, cx);
                }
            }
            _ => {
                if !secondary
                    && !mods.control
                    && !mods.alt
                    && let Some(ch) = &event.keystroke.key_char
                    && !ch.is_empty()
                    && !ch.chars().all(|c| c.is_control())
                {
                    cx.stop_propagation();
                    let r = self.sel_range();
                    self.replace_bytes(r, ch, cx);
                }
            }
        }
    }

    fn on_mouse_down(&mut self, _event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        window.focus(&self.focus_handle, cx);
        self.head = self.value.len();
        self.anchor = self.head;
        cx.notify();
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let start = self.utf16_to_byte(range_utf16.start);
        let end = self.utf16_to_byte(range_utf16.end).max(start);
        *adjusted_range = Some(self.byte_to_utf16(start)..self.byte_to_utf16(end));
        Some(self.value[start..end].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let r = self.sel_range();
        Some(UTF16Selection {
            range: self.byte_to_utf16(r.start)..self.byte_to_utf16(r.end),
            reversed: self.anchor > self.head,
        })
    }

    fn marked_text_range(&self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_range.as_ref().map(|r| self.byte_to_utf16(r.start)..self.byte_to_utf16(r.end))
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = match range_utf16 {
            Some(r) => self.utf16_to_byte(r.start)..self.utf16_to_byte(r.end),
            None => self.marked_range.clone().unwrap_or_else(|| self.sel_range()),
        };
        self.marked_range = None;
        self.replace_bytes(range, text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range_utf16: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = match range_utf16 {
            Some(r) => self.utf16_to_byte(r.start)..self.utf16_to_byte(r.end),
            None => self.marked_range.clone().unwrap_or_else(|| self.sel_range()),
        };
        let start = self.clamp_boundary(range.start);
        self.replace_bytes(range, new_text, cx);
        self.marked_range = (!new_text.is_empty()).then(|| start..start + new_text.len());
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(element_bounds)
    }

    fn character_index_for_point(
        &mut self,
        _position: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.byte_to_utf16(self.value.len()))
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.anchor = self.utf16_to_byte(range_utf16.start);
        self.head = self.utf16_to_byte(range_utf16.end);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        Some(self.byte_to_utf16(self.value.len()))
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.is_focused(window);
        let theme = &self.theme;
        let entity = cx.entity();
        let focus = self.focus_handle.clone();
        let border_color = if focused { theme.accent } else { theme.border };
        let py_val = if self.compact { px(4.) } else { px(6.) };
        let font_sz = if self.compact { px(12.5) } else { px(13.5) };

        let content = if self.value.is_empty() {
            div()
                .flex()
                .items_center()
                .when(focused, |el| el.child(div().w(px(1.5)).h(px(15.)).bg(theme.caret).mr(px(1.))))
                .child(div().text_color(theme.muted).child(self.placeholder.clone()))
        } else {
            let r = self.sel_range();
            if !r.is_empty() && focused {
                let before = self.value[..r.start].to_string();
                let selected = self.value[r.clone()].to_string();
                let after = self.value[r.end..].to_string();
                div()
                    .flex()
                    .items_center()
                    .when(!before.is_empty(), |el| el.child(before))
                    .child(div().bg(theme.selection).child(selected))
                    .when(!after.is_empty(), |el| el.child(after))
            } else {
                let head = self.clamp_boundary(self.head);
                let before = self.value[..head].to_string();
                let after = self.value[head..].to_string();
                div()
                    .flex()
                    .items_center()
                    .when(!before.is_empty(), |el| el.child(before))
                    .when(focused, |el| el.child(div().w(px(1.5)).h(px(15.)).bg(theme.caret)))
                    .when(!after.is_empty(), |el| el.child(after))
            }
        };

        // Attach IME input handler via a zero-layout canvas sibling or direct handle_input.
        let ime_layer = gpui::canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(bounds, entity.clone()), cx);
            },
        )
        .absolute()
        .inset_0();

        div()
            .key_context("TextInput")
            .track_focus(&self.focus_handle)
            .relative()
            .w_full()
            .px(px(10.))
            .py(py_val)
            .rounded(px(6.))
            .bg(theme.input_bg)
            .border_1()
            .border_color(border_color)
            .text_color(theme.text)
            .text_size(font_sz)
            .cursor(CursorStyle::IBeam)
            .overflow_hidden()
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .child(ime_layer)
            .child(content)
    }
}

// ---------------------------------------------------------------------------
// Stateless Design-System Primitives
// ---------------------------------------------------------------------------

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    theme: &Theme,
) -> Stateful<Div> {
    let (bg, hover_bg, fg, border) = match variant {
        ButtonVariant::Primary => (theme.accent, theme.accent_hover, theme.accent_text, theme.accent),
        ButtonVariant::Secondary => (theme.surface, theme.surface_hover, theme.text, theme.border),
        ButtonVariant::Ghost => {
            (gpui::transparent_black(), theme.surface_hover, theme.text, gpui::transparent_black())
        }
        ButtonVariant::Danger => (theme.danger, theme.danger, theme.error_text, theme.danger),
    };
    div()
        .id(id)
        .px(px(10.))
        .py(px(5.))
        .rounded(px(6.))
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_color(fg)
        .text_size(px(12.5))
        .cursor(CursorStyle::PointingHand)
        .hover(move |s| s.bg(hover_bg))
        .child(label.into())
}

pub fn toggle_switch(id: impl Into<ElementId>, checked: bool, theme: &Theme) -> Stateful<Div> {
    let track_bg = if checked { theme.accent } else { theme.border_strong };
    let knob_bg = if checked { theme.accent_text } else { theme.panel_bg };
    div()
        .id(id)
        .w(px(34.))
        .h(px(18.))
        .rounded_full()
        .bg(track_bg)
        .p(px(2.))
        .flex()
        .items_center()
        .when(checked, |d| d.justify_end())
        .cursor(CursorStyle::PointingHand)
        .child(div().w(px(14.)).h(px(14.)).rounded_full().bg(knob_bg))
}

pub fn checkbox_control(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let box_bg = if checked { theme.accent } else { theme.input_bg };
    let box_border = if checked { theme.accent } else { theme.border_strong };
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.))
        .cursor(CursorStyle::PointingHand)
        .child(
            div()
                .w(px(15.))
                .h(px(15.))
                .rounded(px(4.))
                .bg(box_bg)
                .border_1()
                .border_color(box_border)
                .flex()
                .items_center()
                .justify_center()
                .when(checked, |el| {
                    el.child(div().w(px(7.)).h(px(7.)).rounded(px(1.5)).bg(theme.accent_text))
                }),
        )
        .child(div().text_size(px(13.)).text_color(theme.text).child(label.into()))
}

pub fn kbd_pill(shortcut: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .px(px(6.))
        .py(px(2.))
        .rounded(px(4.))
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .font_family(theme.mono_family.clone())
        .text_size(px(11.))
        .text_color(theme.muted)
        .child(shortcut.into())
}

pub fn badge(label: impl Into<SharedString>, color: gpui::Hsla, bg: gpui::Hsla) -> Div {
    div()
        .px(px(6.))
        .py(px(2.))
        .rounded(px(4.))
        .bg(bg)
        .text_color(color)
        .text_size(px(11.))
        .child(label.into())
}

pub fn section_header(title: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .text_size(px(11.5))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme.muted)
        .pb(px(6.))
        .child(title.into())
}

pub fn divider(theme: &Theme) -> Div {
    div().w_full().h(px(1.)).bg(theme.border)
}

pub fn modal_backdrop(id: impl Into<ElementId>, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .occlude()
        .absolute()
        .inset_0()
        .bg(theme.overlay_scrim)
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
        .on_mouse_move(|_, _, cx| cx.stop_propagation())
}
