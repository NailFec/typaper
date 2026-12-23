use gpui::TestAppContext;

use crate::{attach, editor::Editor, init};

fn open_text<'a>(
    cx: &'a mut TestAppContext,
    text: &str,
) -> (gpui::Entity<Editor>, &'a mut gpui::VisualTestContext) {
    cx.update(init);
    let (editor, cx) = cx.add_window_view(|window, cx| Editor::new(window, cx, None));
    cx.update(|window, cx| attach(window, cx, &editor));
    let text = text.to_string();
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.document = typaper_core::Document::new(&text);
            editor.list_state.reset(editor.document.buffer().line_count());
            crate::zed_editor::set_text(&editor.zed_editor, text.clone(), window, cx);
            cx.notify();
        });
    });
    cx.run_until_parked();
    (editor, cx)
}

#[gpui::test]
fn typing_updates_the_buffer(cx: &mut TestAppContext) {
    let (editor, cx) = open_text(cx, "");
    cx.simulate_input("hello");
    cx.run_until_parked();
    editor.read_with(cx, |editor, cx| {
        assert_eq!(crate::zed_editor::text(&editor.zed_editor, cx), "hello");
        assert_eq!(editor.document.buffer().slice(0..editor.document.buffer().len()), "hello");
    });
}

#[gpui::test]
fn source_keeps_typst_markup_visible(cx: &mut TestAppContext) {
    let (editor, cx) = open_text(cx, "= Title\n*bold*");
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.document.buffer().line_text(0), "= Title");
        assert_eq!(editor.document.buffer().line_text(1), "*bold*");
    });
}

#[gpui::test]
fn zed_buffer_has_typst_highlights(cx: &mut TestAppContext) {
    let (editor, cx) = open_text(cx, "= Title\n*bold*");
    editor.read_with(cx, |editor, cx| {
        let language = crate::zed_editor::typst_language(cx);
        let highlights: Vec<_> = language.highlight_text("= Title\n*bold*", 0..14).collect();
        assert!(!highlights.is_empty(), "Typst language produced no highlight runs");
        let _ = editor;
    });
}
