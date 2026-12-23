//! typaper: a fast, native Typst editor with a source pane and live preview.

mod compile;
mod editor;
mod find_view;
mod highlight;
mod keymaps;
mod keymaps_view;
mod line_element;
mod menu_bar;
mod outline_view;
mod palette_view;
mod preview;
mod settings_view;
mod style;
mod theme;
mod ui;
mod zed_editor;

use std::{path::PathBuf, sync::OnceLock, time::Instant};

use gpui::{App, Bounds, Focusable, WindowBounds, WindowOptions, prelude::*, px, size};

use editor::Editor;

/// When the process started, for startup timing.
pub fn started_at() -> Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    *START.get_or_init(Instant::now)
}

fn main() {
    started_at();
    let initial =
        std::env::args_os().skip(1).find(|arg| !arg.to_string_lossy().starts_with('-')).map(PathBuf::from);
    let preload = initial.map(|path| {
        std::thread::spawn(move || {
            let result = typaper_core::Document::load(&path);
            (path, result)
        })
    });
    gpui_platform::application().run(move |cx| {
        init(cx);
        open_window_preloaded(cx, preload);
    });
}

pub fn init(cx: &mut App) {
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
    let overrides = if cfg!(test) {
        std::collections::BTreeMap::new()
    } else {
        typaper_core::AppConfig::load_default().keymaps
    };
    zed_editor::init(cx);
    cx.bind_keys(keymaps::build_key_bindings(cx, &overrides));
}

/// Asks before closing a window with unsaved changes, and focuses the editor.
pub fn attach(window: &mut gpui::Window, cx: &mut App, editor: &gpui::Entity<Editor>) {
    let weak = editor.downgrade();
    window.on_window_should_close(cx, move |window, cx| {
        weak.update(cx, |editor, cx| editor.on_should_close(window, cx)).unwrap_or(true)
    });
    let focus = editor.read(cx).focus_handle(cx);
    window.focus(&focus, cx);
}

pub fn open_window_preloaded(cx: &mut App, preload: Option<editor::PreloadedDoc>) {
    let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        app_id: Some("typaper".into()),
        ..Default::default()
    };
    if let Err(error) = cx.open_window(options, move |window, cx| {
        let editor = cx.new(|cx| Editor::new_with_preload(window, cx, preload));
        attach(window, cx, &editor);
        editor
    }) {
        eprintln!("Couldn't open typaper window: {error}");
    }
    cx.activate(true);
}

#[cfg(test)]
mod tests;
