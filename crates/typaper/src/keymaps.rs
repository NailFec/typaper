//! Central command registry and dynamic GPUI keymap management.

use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate, Keystroke};

use crate::editor::{
    Backspace, BackspaceWord, Bold, CloseWindow, Copy, Cut, CycleTheme, Delete, DeleteWord, DocumentEnd,
    DocumentStart, Down, End, Enter, FormatDocument, Heading0, Heading1, Heading2, Heading3, Heading4,
    Heading5, Heading6, Home, InlineCode, InsertLink, Italic, Left, NewFile, OpenFile, OpenFind,
    OpenFindReplace, OpenKeymaps, OpenPalette, OpenSettings, PageDown, PageUp, Paste, QuitApp, Redo, Right,
    Save, SaveAs, SelectAll, SelectDocumentEnd, SelectDocumentStart, SelectDown, SelectEnd, SelectHome,
    SelectLeft, SelectPageDown, SelectPageUp, SelectRight, SelectUp, SelectWordLeft, SelectWordRight,
    ShiftTab, Strikethrough, Tab, ToggleLineNumbers, ToggleOutline, TogglePreview, Undo, Up, WordLeft,
    WordRight, ZoomIn, ZoomOut, ZoomReset,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommandCategory {
    File,
    Edit,
    Formatting,
    View,
    Tools,
    Navigation,
}

impl CommandCategory {
    pub const ALL: [Self; 6] =
        [Self::File, Self::Edit, Self::Formatting, Self::View, Self::Tools, Self::Navigation];

    pub fn label(self) -> &'static str {
        match self {
            Self::File => "File",
            Self::Edit => "Edit",
            Self::Formatting => "Formatting",
            Self::View => "View",
            Self::Tools => "Tools",
            Self::Navigation => "Navigation",
        }
    }
}

pub struct CommandSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub category: CommandCategory,
    pub default_key: &'static str,
    /// Whether this command is surfaced in the Command Palette (`Ctrl+Shift+P`).
    pub palette: bool,
    pub make_action: fn() -> Box<dyn Action>,
}

macro_rules! cmd {
    ($id:expr, $label:expr, $cat:expr, $key:expr, $palette:expr, $action:expr) => {
        CommandSpec {
            id: $id,
            label: $label,
            category: $cat,
            default_key: $key,
            palette: $palette,
            make_action: || Box::new($action),
        }
    };
}

/// Complete registry of all editor commands and their default keybindings.
pub fn all_commands() -> &'static [CommandSpec] {
    static COMMANDS: &[CommandSpec] = &[
        // File
        cmd!("file.new", "New File", CommandCategory::File, "secondary-n", true, NewFile),
        cmd!("file.open", "Open File...", CommandCategory::File, "secondary-o", true, OpenFile),
        cmd!("file.save", "Save", CommandCategory::File, "secondary-s", true, Save),
        cmd!("file.save_as", "Save As...", CommandCategory::File, "secondary-shift-s", true, SaveAs),
        cmd!("file.close", "Close Window", CommandCategory::File, "secondary-w", true, CloseWindow),
        cmd!("file.quit", "Quit typaper", CommandCategory::File, "secondary-q", true, QuitApp),
        // Edit
        cmd!("edit.undo", "Undo", CommandCategory::Edit, "secondary-z", true, Undo),
        cmd!("edit.redo", "Redo", CommandCategory::Edit, "secondary-shift-z", true, Redo),
        cmd!("edit.cut", "Cut", CommandCategory::Edit, "secondary-x", true, Cut),
        cmd!("edit.copy", "Copy", CommandCategory::Edit, "secondary-c", true, Copy),
        cmd!("edit.paste", "Paste", CommandCategory::Edit, "secondary-v", true, Paste),
        cmd!("edit.select_all", "Select All", CommandCategory::Edit, "secondary-a", true, SelectAll),
        cmd!("edit.find", "Find", CommandCategory::Edit, "secondary-f", true, OpenFind),
        cmd!("edit.replace", "Find and Replace", CommandCategory::Edit, "secondary-h", true, OpenFindReplace),
        cmd!("edit.enter", "New Line / Continue List", CommandCategory::Edit, "enter", false, Enter),
        cmd!("edit.indent", "Indent / Tab", CommandCategory::Edit, "tab", true, Tab),
        cmd!("edit.outdent", "Outdent / Shift+Tab", CommandCategory::Edit, "shift-tab", true, ShiftTab),
        cmd!("edit.backspace", "Backspace", CommandCategory::Edit, "backspace", false, Backspace),
        cmd!("edit.delete", "Delete", CommandCategory::Edit, "delete", false, Delete),
        cmd!(
            "edit.backspace_word",
            "Delete Previous Word",
            CommandCategory::Edit,
            "secondary-backspace",
            false,
            BackspaceWord
        ),
        cmd!(
            "edit.delete_word",
            "Delete Next Word",
            CommandCategory::Edit,
            "secondary-delete",
            false,
            DeleteWord
        ),
        // Formatting
        cmd!(
            "format.document",
            "Format Document",
            CommandCategory::Formatting,
            "alt-shift-f",
            true,
            FormatDocument
        ),
        cmd!("format.bold", "Toggle Bold", CommandCategory::Formatting, "secondary-b", true, Bold),
        cmd!("format.italic", "Toggle Italic", CommandCategory::Formatting, "secondary-i", true, Italic),
        cmd!(
            "format.strikethrough",
            "Toggle Strikethrough",
            CommandCategory::Formatting,
            "secondary-shift-x",
            true,
            Strikethrough
        ),
        cmd!(
            "format.inline_code",
            "Toggle Inline Code",
            CommandCategory::Formatting,
            "secondary-e",
            true,
            InlineCode
        ),
        cmd!(
            "format.link",
            "Insert / Unwrap Link",
            CommandCategory::Formatting,
            "secondary-k",
            true,
            InsertLink
        ),
        cmd!(
            "format.heading0",
            "Paragraph (Remove Heading)",
            CommandCategory::Formatting,
            "secondary-0",
            true,
            Heading0
        ),
        cmd!("format.heading1", "Heading 1", CommandCategory::Formatting, "secondary-1", true, Heading1),
        cmd!("format.heading2", "Heading 2", CommandCategory::Formatting, "secondary-2", true, Heading2),
        cmd!("format.heading3", "Heading 3", CommandCategory::Formatting, "secondary-3", true, Heading3),
        cmd!("format.heading4", "Heading 4", CommandCategory::Formatting, "secondary-4", true, Heading4),
        cmd!("format.heading5", "Heading 5", CommandCategory::Formatting, "secondary-5", true, Heading5),
        cmd!("format.heading6", "Heading 6", CommandCategory::Formatting, "secondary-6", true, Heading6),
        // View
        cmd!("view.preview", "Toggle Preview", CommandCategory::View, "secondary-\\", true, TogglePreview),
        cmd!(
            "view.line_numbers",
            "Toggle Line Numbers",
            CommandCategory::View,
            "secondary-shift-l",
            true,
            ToggleLineNumbers
        ),
        cmd!(
            "view.outline",
            "Toggle Outline",
            CommandCategory::View,
            "secondary-shift-o",
            true,
            ToggleOutline
        ),
        cmd!(
            "view.cycle_theme",
            "Cycle Theme (System / Light / Dark)",
            CommandCategory::View,
            "secondary-shift-t",
            true,
            CycleTheme
        ),
        cmd!("view.zoom_in", "Zoom Preview In", CommandCategory::View, "secondary-=", true, ZoomIn),
        cmd!("view.zoom_out", "Zoom Preview Out", CommandCategory::View, "secondary--", true, ZoomOut),
        cmd!(
            "view.zoom_reset",
            "Reset Preview Zoom",
            CommandCategory::View,
            "secondary-shift-0",
            true,
            ZoomReset
        ),
        // Tools
        cmd!(
            "tools.palette",
            "Command Palette",
            CommandCategory::Tools,
            "secondary-shift-p",
            false,
            OpenPalette
        ),
        cmd!("tools.settings", "Open Settings", CommandCategory::Tools, "secondary-,", true, OpenSettings),
        cmd!("tools.keymaps", "Open Keymaps", CommandCategory::Tools, "secondary-alt-k", true, OpenKeymaps),
        // Navigation
        cmd!("nav.left", "Move Left", CommandCategory::Navigation, "left", false, Left),
        cmd!("nav.right", "Move Right", CommandCategory::Navigation, "right", false, Right),
        cmd!("nav.up", "Move Up", CommandCategory::Navigation, "up", false, Up),
        cmd!("nav.down", "Move Down", CommandCategory::Navigation, "down", false, Down),
        cmd!(
            "nav.word_left",
            "Move Word Left",
            CommandCategory::Navigation,
            "secondary-left",
            false,
            WordLeft
        ),
        cmd!(
            "nav.word_right",
            "Move Word Right",
            CommandCategory::Navigation,
            "secondary-right",
            false,
            WordRight
        ),
        cmd!("nav.home", "Move to Line Start", CommandCategory::Navigation, "home", false, Home),
        cmd!("nav.end", "Move to Line End", CommandCategory::Navigation, "end", false, End),
        cmd!(
            "nav.doc_start",
            "Move to Document Start",
            CommandCategory::Navigation,
            "secondary-home",
            false,
            DocumentStart
        ),
        cmd!(
            "nav.doc_end",
            "Move to Document End",
            CommandCategory::Navigation,
            "secondary-end",
            false,
            DocumentEnd
        ),
        cmd!("nav.page_up", "Page Up", CommandCategory::Navigation, "pageup", false, PageUp),
        cmd!("nav.page_down", "Page Down", CommandCategory::Navigation, "pagedown", false, PageDown),
        cmd!("nav.select_left", "Select Left", CommandCategory::Navigation, "shift-left", false, SelectLeft),
        cmd!(
            "nav.select_right",
            "Select Right",
            CommandCategory::Navigation,
            "shift-right",
            false,
            SelectRight
        ),
        cmd!("nav.select_up", "Select Up", CommandCategory::Navigation, "shift-up", false, SelectUp),
        cmd!("nav.select_down", "Select Down", CommandCategory::Navigation, "shift-down", false, SelectDown),
        cmd!(
            "nav.select_word_left",
            "Select Word Left",
            CommandCategory::Navigation,
            "secondary-shift-left",
            false,
            SelectWordLeft
        ),
        cmd!(
            "nav.select_word_right",
            "Select Word Right",
            CommandCategory::Navigation,
            "secondary-shift-right",
            false,
            SelectWordRight
        ),
        cmd!(
            "nav.select_home",
            "Select to Line Start",
            CommandCategory::Navigation,
            "shift-home",
            false,
            SelectHome
        ),
        cmd!(
            "nav.select_end",
            "Select to Line End",
            CommandCategory::Navigation,
            "shift-end",
            false,
            SelectEnd
        ),
        cmd!(
            "nav.select_doc_start",
            "Select to Document Start",
            CommandCategory::Navigation,
            "secondary-shift-home",
            false,
            SelectDocumentStart
        ),
        cmd!(
            "nav.select_doc_end",
            "Select to Document End",
            CommandCategory::Navigation,
            "secondary-shift-end",
            false,
            SelectDocumentEnd
        ),
        cmd!(
            "nav.select_page_up",
            "Select Page Up",
            CommandCategory::Navigation,
            "shift-pageup",
            false,
            SelectPageUp
        ),
        cmd!(
            "nav.select_page_down",
            "Select Page Down",
            CommandCategory::Navigation,
            "shift-pagedown",
            false,
            SelectPageDown
        ),
    ];
    COMMANDS
}

pub fn effective_binding<'a>(spec: &'a CommandSpec, overrides: &'a BTreeMap<String, String>) -> &'a str {
    overrides.get(spec.id).map(String::as_str).unwrap_or(spec.default_key)
}

pub fn build_key_bindings(cx: &App, overrides: &BTreeMap<String, String>) -> Vec<KeyBinding> {
    let editor_ctx = KeyBindingContextPredicate::parse("Editor").ok().map(Rc::new);
    let mut list = Vec::with_capacity(all_commands().len() + 2);
    for spec in all_commands() {
        let key = effective_binding(spec, overrides).trim();
        if key.is_empty() {
            continue;
        }
        // Zed's editor owns typing, selection, clipboard, undo, and caret motion.
        if matches!(spec.category, CommandCategory::Edit | CommandCategory::Navigation)
            && !matches!(spec.id, "edit.find" | "edit.replace")
        {
            continue;
        }
        let context = if matches!(spec.category, CommandCategory::Tools)
            || matches!(
                spec.id,
                "file.new"
                    | "file.open"
                    | "file.save"
                    | "file.save_as"
                    | "file.close"
                    | "file.quit"
                    | "edit.find"
                    | "edit.replace"
            ) {
            None
        } else {
            editor_ctx.clone()
        };
        if let Ok(binding) = KeyBinding::load(key, (spec.make_action)(), context, false, None, cx) {
            list.push(binding);
        }
    }
    // Keep alternate standard shortcuts when not bound elsewhere.
    let _ = editor_ctx;
    list
}

pub fn reload_key_bindings(cx: &mut App, overrides: &BTreeMap<String, String>) {
    cx.clear_key_bindings();
    let bindings = build_key_bindings(cx, overrides);
    cx.bind_keys(bindings);
}

/// Returns a map from normalized binding string to the command IDs that share it (len >= 2).
pub fn binding_conflicts(overrides: &BTreeMap<String, String>) -> HashMap<String, Vec<&'static str>> {
    let mut map: HashMap<String, Vec<&'static str>> = HashMap::new();
    for spec in all_commands() {
        let key = effective_binding(spec, overrides).trim();
        if !key.is_empty() {
            map.entry(key.to_ascii_lowercase()).or_default().push(spec.id);
        }
    }
    map.retain(|_, ids| ids.len() > 1);
    map
}

/// Formats a GPUI keystroke string (e.g. `"secondary-shift-t"`) into a human-friendly label.
pub fn format_shortcut(binding: &str) -> String {
    if binding.trim().is_empty() {
        return "Unbound".to_string();
    }
    let secondary_label = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
    binding
        .split('-')
        .map(|part| match part {
            "secondary" | "ctrl" | "control" => secondary_label.to_string(),
            "shift" => "Shift".to_string(),
            "alt" => if cfg!(target_os = "macos") { "Opt" } else { "Alt" }.to_string(),
            "backspace" => "Bksp".to_string(),
            "delete" => "Del".to_string(),
            "enter" => "Enter".to_string(),
            "tab" => "Tab".to_string(),
            "escape" => "Esc".to_string(),
            "space" => "Space".to_string(),
            "pageup" => "PgUp".to_string(),
            "pagedown" => "PgDn".to_string(),
            "home" => "Home".to_string(),
            "end" => "End".to_string(),
            "left" => "Left".to_string(),
            "right" => "Right".to_string(),
            "up" => "Up".to_string(),
            "down" => "Down".to_string(),
            other if other.len() == 1 => other.to_ascii_uppercase(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Converts a live GPUI `Keystroke` into a canonical binding string suitable for `KeyBinding::load`.
pub fn keystroke_to_binding(ks: &Keystroke, cx: &App) -> Option<String> {
    let key = ks.key.to_ascii_lowercase();
    if matches!(
        key.as_str(),
        "" | "control" | "shift" | "alt" | "platform" | "meta" | "super" | "capslock" | "fn"
    ) {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    if ks.modifiers.secondary(cx) {
        parts.push("secondary");
    }
    if ks.modifiers.alt {
        parts.push("alt");
    }
    if ks.modifiers.shift {
        parts.push("shift");
    }
    parts.push(&key);
    Some(parts.join("-"))
}

/// Splits a binding string into `(secondary, alt, shift, base_key)`.
pub fn parse_binding_parts(binding: &str) -> (bool, bool, bool, String) {
    let mut secondary = false;
    let mut alt = false;
    let mut shift = false;
    let mut key = String::new();
    for part in binding.split('-') {
        match part {
            "secondary" | "ctrl" | "control" => secondary = true,
            "alt" => alt = true,
            "shift" => shift = true,
            other => key = other.to_ascii_lowercase(),
        }
    }
    (secondary, alt, shift, key)
}
