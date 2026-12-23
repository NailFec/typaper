//! Host helpers for embedding Zed's `editor::Editor` in Typaper.

use editor::{
    Editor as ZedEditor, EditorEvent,
    actions::{
        Backspace, Backtab, Cancel, Copy, Cut, Delete, DeleteToNextWordEnd, DeleteToPreviousWordStart,
        MoveDownByLines, MoveLeft, MovePageDown, MovePageUp, MoveRight, MoveToBeginning,
        MoveToBeginningOfLine, MoveToEnd, MoveToEndOfLine, MoveToNextWordEnd, MoveToPreviousWordStart,
        MoveUpByLines, Newline, Paste, Redo, SelectAll, SelectDownByLines, SelectLeft, SelectRight,
        SelectToBeginning, SelectToBeginningOfLine, SelectToEnd, SelectToEndOfLine, SelectToNextWordEnd,
        SelectToPreviousWordStart, SelectUpByLines, Tab, Undo,
    },
};

use std::sync::Arc;

use gpui::{App, AppContext, BorrowAppContext, Context, Entity, Global, KeyBinding, Subscription, Window};
use language::{Buffer, Language, LanguageConfig, LanguageName, LanguageRegistry};
use release_channel::AppVersion;
use settings::SettingsStore;

struct TypstLanguage {
    registry: Arc<LanguageRegistry>,
    language: Arc<Language>,
}

impl Global for TypstLanguage {}

/// Initialize Zed settings, theme, editor integration, and Linux editor keys.
pub fn init(cx: &mut App) {
    release_channel::init(AppVersion::load(env!("CARGO_PKG_VERSION"), None, None), cx);
    settings::init(cx);
    cx.update_global::<SettingsStore, _>(|store, cx| {
        let _ = store.set_user_settings(
            r#"{
                "buffer_font_family": "JetBrains Mono",
                "ui_font_family": "Noto Sans",
                "session": { "restore_unsaved_buffers": false },
                "git": { "inline_blame": { "enabled": false } },
                "minimap": { "show": "never" },
                "gutter": { "line_numbers": true }
            }"#,
            cx,
        );
    });
    theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
    editor::init(cx);
    install_typst_language(cx);
    bind_editor_keys(cx);
}

fn install_typst_language(cx: &mut App) {
    let registry = Arc::new(LanguageRegistry::new(cx.background_executor().clone()));
    let config = LanguageConfig {
        name: LanguageName::new_static("Typst"),
        grammar: Some("typst".into()),
        ..LanguageConfig::default()
    };
    let language = Arc::new(
        Language::new(config, Some(tree_sitter_typst::LANGUAGE.into()))
            .with_highlights_query(include_str!("../queries/typst-highlights.scm"))
            .expect("Typst highlight query"),
    );
    registry.add(language.clone());
    {
        use theme::ActiveTheme;
        registry.set_theme(cx.theme().clone());
    }
    let registry_for_theme = registry.clone();
    cx.observe_global::<theme::GlobalTheme>(move |cx| {
        use theme::ActiveTheme;
        registry_for_theme.set_theme(cx.theme().clone());
    })
    .detach();
    cx.set_global(TypstLanguage { registry, language });
}

fn bind_editor_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", Cancel, Some("Editor")),
        KeyBinding::new("backspace", Backspace, Some("Editor")),
        KeyBinding::new("shift-backspace", Backspace, Some("Editor")),
        KeyBinding::new("delete", Delete, Some("Editor")),
        KeyBinding::new("tab", Tab, Some("Editor")),
        KeyBinding::new("shift-tab", Backtab, Some("Editor")),
        KeyBinding::new("enter", Newline, Some("Editor && mode == full")),
        KeyBinding::new("left", MoveLeft, Some("Editor")),
        KeyBinding::new("right", MoveRight, Some("Editor")),
        KeyBinding::new("up", MoveUpByLines::default(), Some("Editor")),
        KeyBinding::new("down", MoveDownByLines::default(), Some("Editor")),
        KeyBinding::new("shift-left", SelectLeft, Some("Editor")),
        KeyBinding::new("shift-right", SelectRight, Some("Editor")),
        KeyBinding::new("shift-up", SelectUpByLines::default(), Some("Editor")),
        KeyBinding::new("shift-down", SelectDownByLines::default(), Some("Editor")),
        KeyBinding::new("ctrl-left", MoveToPreviousWordStart, Some("Editor")),
        KeyBinding::new("ctrl-right", MoveToNextWordEnd, Some("Editor")),
        KeyBinding::new("ctrl-shift-left", SelectToPreviousWordStart, Some("Editor")),
        KeyBinding::new("ctrl-shift-right", SelectToNextWordEnd, Some("Editor")),
        KeyBinding::new("home", MoveToBeginningOfLine::default(), Some("Editor")),
        KeyBinding::new("end", MoveToEndOfLine::default(), Some("Editor")),
        KeyBinding::new("shift-home", SelectToBeginningOfLine::default(), Some("Editor")),
        KeyBinding::new("shift-end", SelectToEndOfLine::default(), Some("Editor")),
        KeyBinding::new("ctrl-home", MoveToBeginning, Some("Editor")),
        KeyBinding::new("ctrl-end", MoveToEnd, Some("Editor")),
        KeyBinding::new("ctrl-shift-home", SelectToBeginning, Some("Editor")),
        KeyBinding::new("ctrl-shift-end", SelectToEnd, Some("Editor")),
        KeyBinding::new("pageup", MovePageUp::default(), Some("Editor")),
        KeyBinding::new("pagedown", MovePageDown::default(), Some("Editor")),
        KeyBinding::new("ctrl-a", SelectAll, Some("Editor")),
        KeyBinding::new("ctrl-c", Copy, Some("Editor")),
        KeyBinding::new("ctrl-x", Cut, Some("Editor")),
        KeyBinding::new("ctrl-v", Paste, Some("Editor")),
        KeyBinding::new("ctrl-z", Undo, Some("Editor")),
        KeyBinding::new("ctrl-y", Redo, Some("Editor")),
        KeyBinding::new("ctrl-shift-z", Redo, Some("Editor")),
        KeyBinding::new("ctrl-backspace", DeleteToPreviousWordStart::default(), Some("Editor")),
        KeyBinding::new("ctrl-delete", DeleteToNextWordEnd::default(), Some("Editor")),
    ]);
}

/// Create a local Zed editor for `text`.
pub fn create<T: 'static>(text: String, window: &mut Window, cx: &mut Context<T>) -> Entity<ZedEditor> {
    let TypstLanguage { registry, language } = cx.global::<TypstLanguage>();
    let registry = registry.clone();
    let language = language.clone();
    cx.new(|cx| {
        let buffer = cx.new(|cx| {
            let mut buffer = Buffer::local(text, cx);
            buffer.set_language_registry(registry.clone());
            buffer.set_language(Some(language.clone()), cx);
            buffer
        });
        let mut editor = ZedEditor::for_buffer(buffer, None, window, cx);
        editor.set_show_gutter(true, cx);
        editor.set_show_indent_guides(true, cx);
        editor
    })
}

/// Replace the editor contents.
pub fn set_text(editor: &Entity<ZedEditor>, text: String, window: &mut Window, cx: &mut App) {
    editor.update(cx, |editor, cx| {
        editor.finalize_last_transaction(cx);
        editor.set_text(text, window, cx);
        editor.finalize_last_transaction(cx);
    });
}

pub fn text(editor: &Entity<ZedEditor>, cx: &App) -> String {
    editor.read(cx).text(cx)
}

#[cfg(test)]
pub fn typst_language(cx: &App) -> Arc<Language> {
    cx.global::<TypstLanguage>().language.clone()
}

pub fn subscribe_edits<T: 'static>(
    editor: &Entity<ZedEditor>,
    window: &mut Window,
    cx: &mut Context<T>,
    mut on_edit: impl FnMut(&mut T, &mut Window, &mut Context<T>) + 'static,
) -> Subscription {
    cx.subscribe_in(editor, window, move |this, _, event, window, cx| {
        if matches!(event, EditorEvent::BufferEdited) {
            on_edit(this, window, cx);
        }
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn typst_grammar_parses_markup() {
        let language: tree_sitter::Language = tree_sitter_typst::LANGUAGE.into();
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&language).expect("load Typst grammar");
        let tree = parser.parse("= Title\n*bold* and _italic_\n", None).expect("parse");
        assert!(!tree.root_node().has_error(), "{}", tree.root_node().to_sexp());
        let query = tree_sitter::Query::new(&language, include_str!("../queries/typst-highlights.scm"))
            .expect("highlight query");
        assert!(query.capture_names().contains(&"title"));
        assert!(query.capture_names().contains(&"emphasis.strong"));
    }
}
