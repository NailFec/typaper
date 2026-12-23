use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::OnceLock,
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Background file-load handle started before GPUI finishes window setup.
pub type PreloadedDoc = JoinHandle<(PathBuf, Result<Document, FileError>)>;

fn cached_fonts(window: &Window) -> &'static [String] {
    static FONTS: OnceLock<Vec<String>> = OnceLock::new();
    FONTS.get_or_init(|| window.text_system().all_font_names())
}

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, EntityInputHandler, ExternalPaths, FocusHandle,
    Focusable, ListAlignment, ListState, MouseButton, MouseMoveEvent, MouseUpEvent, PathPromptOptions,
    Pixels, Point, PromptLevel, Render, SharedString, Subscription, Task, UTF16Selection, Window,
    WindowAppearance, WrappedLine, actions, div, point, prelude::*, px, size,
};
use typaper_core::{
    AppConfig, Document, EditKind, LineChange, LineDisplay, SaveJob, Saved, Selection, build_line_display,
    commands::{self, InlineFormat},
    config::{ThemeMode, clear_draft, load_draft, save_draft, untitled_draft_path},
    file::{FileError, Stamp},
    movement::{next_grapheme, next_word, prev_grapheme, prev_word},
};

use crate::{
    compile::{CompileOutput, compile_preview},
    find_view::{FindState, render_find_bar},
    keymaps,
    keymaps_view::{KeymapCategoryFilter, KeymapsState, render_keymaps_modal},
    line_element::{LayoutCache, is_row_start_after_first, shape_styled_line},
    menu_bar::{MenuKind, render_about_modal, render_menu_bar, render_menu_dropdown},
    outline_view::{render_breadcrumb_bar, render_outline_panel},
    palette_view::{PaletteState, filtered_palette_commands, render_palette_modal},
    preview::render_preview_pane,
    settings_view::{SettingsTab, render_settings_modal},
    style::{StyledLine, style_line},
    theme::{Theme, ThemeOverride},
    ui::{TextInput, TextInputEvent},
};

actions!(
    typaper,
    [
        Backspace,
        Delete,
        BackspaceWord,
        DeleteWord,
        Left,
        Right,
        Up,
        Down,
        WordLeft,
        WordRight,
        Home,
        End,
        DocumentStart,
        DocumentEnd,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectWordLeft,
        SelectWordRight,
        SelectHome,
        SelectEnd,
        SelectDocumentStart,
        SelectDocumentEnd,
        SelectAll,
        PageUp,
        PageDown,
        SelectPageUp,
        SelectPageDown,
        Enter,
        FormatDocument,
        Tab,
        ShiftTab,
        Bold,
        Italic,
        Strikethrough,
        InlineCode,
        InsertLink,
        Heading0,
        Heading1,
        Heading2,
        Heading3,
        Heading4,
        Heading5,
        Heading6,
        ToggleLineNumbers,
        ToggleOutline,
        TogglePreview,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        CycleTheme,
        Copy,
        Cut,
        Paste,
        PastePrimary,
        Undo,
        Redo,
        NewFile,
        OpenFile,
        OpenFind,
        OpenFindReplace,
        OpenPalette,
        OpenSettings,
        OpenKeymaps,
        Save,
        SaveAs,
        CloseWindow,
        QuitApp,
    ]
);

const BLINK_INTERVAL: Duration = Duration::from_millis(530);
/// The caret stops blinking after this many half-periods without input.
const BLINK_COUNT: u32 = 10;
const INFO_MESSAGE_TIME: Duration = Duration::from_secs(4);
const ERROR_MESSAGE_TIME: Duration = Duration::from_secs(8);
pub struct Editor {
    pub(crate) document: Document,
    pub(crate) path: Option<PathBuf>,
    pub(crate) list_state: ListState,
    pub(crate) focus_handle: FocusHandle,
    pub(crate) zed_editor: gpui::Entity<::editor::Editor>,
    syncing_zed: bool,
    pub(crate) theme: Theme,
    pub(crate) config: AppConfig,
    pub(crate) active_modal: Option<ActiveModal>,
    pub(crate) find: Option<FindState>,
    pub(crate) open_menu: Option<MenuKind>,
    system_appearance: WindowAppearance,
    pub(crate) reveal: Selection,
    pub(crate) layouts: LayoutCache,
    pub(crate) preview: CompileOutput,
    pub(crate) compiling: bool,
    compile_epoch: u64,
    compile_task: Option<Task<()>>,
    dragging_split: bool,
    pub(crate) split_left: Pixels,
    /// Width available to a line, remembered from the last paint.
    pub(crate) width: Pixels,
    /// Byte range of the text an IME is composing.
    pub(crate) marked_range: Option<Range<usize>>,
    /// Horizontal position kept while moving up and down.
    goal_x: Option<Pixels>,
    /// The caret is at the start of a wrapped row, so it is drawn there
    /// instead of at the end of the row before.
    prefer_downstream: bool,
    blink: Blink,
    pub(crate) message: Option<Message>,
    next_message_id: u64,
    message_task: Option<Task<()>>,
    /// A window alert is being shown.
    prompt_active: bool,
    /// A file dialog is being shown.
    dialog_active: bool,
    saving: bool,
    /// The on-disk stamp we have already asked the user about.
    external_prompt: Option<Stamp>,
    pub(crate) draft_path: PathBuf,
    pub(crate) autosave_enabled: bool,
    autosave_epoch: u64,
    autosave_task: Option<Task<()>>,
    pub(crate) perf: Perf,
    _subscriptions: Vec<Subscription>,
}

pub enum ActiveModal {
    Palette(PaletteState),
    Settings(SettingsTab),
    Keymaps(KeymapsState),
    About,
}

struct Blink {
    visible: bool,
    epoch: u64,
    task: Option<Task<()>>,
}

pub(crate) struct Message {
    id: u64,
    pub(crate) text: SharedString,
    error: bool,
}

/// What to do once unsaved changes are dealt with.
#[derive(Clone, Debug)]
enum After {
    Nothing,
    Close,
    OpenDialog,
    Open(PathBuf),
    New,
}

pub struct Perf {
    enabled: bool,
    start: Instant,
    /// The input being timed, and when it arrived.
    pending: Option<(&'static str, Instant)>,
    /// Time spent in our own handlers for the pending input.
    handled: Option<Duration>,
    first_render: bool,
    /// Start of the frame being drawn, for timing its UI-thread work.
    frame_start: Option<Instant>,
    frame_work: Option<Duration>,
    frame_lines: usize,
}

impl Perf {
    fn new() -> Self {
        Self {
            enabled: std::env::var_os("TYPAPER_PERF").is_some(),
            start: crate::started_at(),
            pending: None,
            handled: None,
            first_render: false,
            frame_start: None,
            frame_work: None,
            frame_lines: 0,
        }
    }

    fn mark(&mut self, label: &'static str) {
        if self.enabled {
            self.pending = Some((label, Instant::now()));
            self.handled = None;
        }
    }

    /// Records the end of the handler for the pending input.
    fn handled(&mut self) {
        if let Some((_, at)) = &self.pending {
            self.handled = Some(at.elapsed());
        }
    }
}

/// Where a mouse position falls in the document.
#[derive(Clone, Copy, Debug)]
struct Hit {
    offset: usize,
}

impl Editor {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn new(window: &mut Window, cx: &mut Context<Self>, path: Option<PathBuf>) -> Self {
        let loaded = path.map(|path| {
            let result = Document::load(&path);
            (path, result)
        });
        Self::build(window, cx, loaded, None)
    }

    pub fn new_with_preload(
        window: &mut Window,
        cx: &mut Context<Self>,
        preload: Option<PreloadedDoc>,
    ) -> Self {
        match preload {
            Some(handle) if handle.is_finished() => {
                let loaded = handle.join().ok();
                Self::build(window, cx, loaded, None)
            }
            Some(handle) => Self::build(window, cx, None, Some(handle)),
            None => Self::build(window, cx, None, None),
        }
    }

    fn build(
        window: &mut Window,
        cx: &mut Context<Self>,
        loaded: Option<(PathBuf, Result<Document, FileError>)>,
        pending: Option<PreloadedDoc>,
    ) -> Self {
        let perf = Perf::new();
        if perf.enabled {
            eprintln!("typaper perf: editor build start at {:?}", perf.start.elapsed());
        }
        let fonts = cached_fonts(window);
        if perf.enabled {
            eprintln!("typaper perf: fonts ready at {:?}", perf.start.elapsed());
        }
        let system_appearance = window.appearance();
        let config = if cfg!(test) { AppConfig::default() } else { AppConfig::load_default() };
        let mut theme = Theme::for_window(system_appearance, fonts);
        apply_config_to_theme(&mut theme, &config, system_appearance);
        let (document, path, failed, restored_draft) = match loaded {
            Some((path, Ok(document))) => (document, Some(path), None, false),
            Some((path, Err(FileError::Io(ref io_err))))
                if io_err.kind() == std::io::ErrorKind::NotFound
                    && path.parent().is_none_or(|p| p.as_os_str().is_empty() || p.exists()) =>
            {
                // `typaper newfile.md` from terminal: open an empty document bound to that path.
                (Document::new(""), Some(path), None, false)
            }
            Some((path, Err(error))) => {
                (Document::new(""), None, Some(format!("Couldn't open {}: {error}", path.display())), false)
            }
            None => {
                let draft_path = untitled_draft_path();
                if pending.is_none()
                    && !cfg!(test)
                    && config.editor.restore_untitled_draft
                    && let Some(draft) = load_draft(&draft_path)
                {
                    (Document::new(&draft), None, None, true)
                } else {
                    (Document::new(""), None, None, false)
                }
            }
        };
        let reveal = document.selection();
        let list_state = ListState::new(document.buffer().line_count(), ListAlignment::Top, px(600.));
        let focus_handle = cx.focus_handle();
        let initial_text = document.buffer().slice(0..document.buffer().len()).into_owned();
        let zed_editor = crate::zed_editor::create(initial_text, window, cx);
        let mut subscriptions = Vec::new();
        subscriptions.push(crate::zed_editor::subscribe_edits(
            &zed_editor,
            window,
            cx,
            |this, window, cx| {
                this.sync_from_zed(window, cx);
            },
        ));
        subscriptions.push(cx.on_focus(&focus_handle, window, |this, window, cx| {
            this.blink_caret(window, cx);
        }));
        subscriptions.push(cx.on_blur(&focus_handle, window, |this, _window, cx| {
            this.stop_blinking(cx);
        }));
        subscriptions.push(cx.observe_window_appearance(window, |this, window, cx| {
            this.system_appearance = window.appearance();
            this.theme.set_appearance(this.system_appearance);
            cx.notify();
        }));
        subscriptions.push(cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.check_external_change(window, cx);
            }
        }));

        let mut editor = Self {
            document,
            path,
            list_state,
            focus_handle,
            zed_editor,
            syncing_zed: false,
            theme,
            config,
            active_modal: None,
            find: None,
            open_menu: None,
            system_appearance,
            reveal,
            layouts: LayoutCache::default(),
            preview: CompileOutput::default(),
            compiling: false,
            compile_epoch: 0,
            compile_task: None,
            dragging_split: false,
            split_left: px(640.),
            width: px(640.),
            marked_range: None,
            goal_x: None,
            prefer_downstream: false,
            blink: Blink { visible: true, epoch: 0, task: None },
            message: None,
            next_message_id: 0,
            message_task: None,
            prompt_active: false,
            dialog_active: false,
            saving: false,
            external_prompt: None,
            draft_path: untitled_draft_path(),
            autosave_enabled: !cfg!(test),
            autosave_epoch: 0,
            autosave_task: None,
            perf,
            _subscriptions: subscriptions,
        };
        if let Some(ref p) = editor.path {
            editor.config.record_recent_file(p);
            editor.persist_config();
        }
        if let Some(text) = failed {
            editor.show_message(text, true, cx);
        } else if restored_draft {
            editor.show_message("Restored untitled draft", false, cx);
        }
        if let Some(handle) = pending {
            let task = cx.background_executor().spawn(async move { handle.join().ok() });
            cx.spawn_in(window, async move |this, cx| {
                if let Some((path, result)) = task.await {
                    this.update_in(cx, |editor, window, cx| {
                        // Only apply if the user hasn't started editing or opened another file.
                        if editor.path.is_none() && !editor.document.is_dirty() {
                            editor.apply_loaded(path, result, window, cx);
                        }
                    })
                    .ok();
                }
            })
            .detach();
        }
        editor.refresh_title(window);
        editor.schedule_preview(window, cx);
        editor
    }

    fn apply_loaded(
        &mut self,
        path: PathBuf,
        result: Result<Document, FileError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(document) => {
                self.document = document;
                self.path = Some(path.clone());
                self.config.record_recent_file(&path);
                self.persist_config();
                self.marked_range = None;
                self.reveal = self.document.selection();
                self.external_prompt = None;
                self.goal_x = None;
                self.prefer_downstream = false;
                self.layouts.borrow_mut().clear();
                self.list_state.reset(self.document.buffer().line_count());
                self.push_document_to_zed(window, cx);
                window.notify_text_input_changed(&self.focus_handle);
                window.invalidate_character_coordinates();
                self.refresh_title(window);
                self.perf.mark("open");
                self.schedule_preview(window, cx);
                cx.notify();
            }
            Err(FileError::Io(ref io_err))
                if io_err.kind() == std::io::ErrorKind::NotFound
                    && path.parent().is_none_or(|p| p.as_os_str().is_empty() || p.exists()) =>
            {
                self.document = Document::new("");
                self.path = Some(path);
                self.marked_range = None;
                self.reveal = self.document.selection();
                self.external_prompt = None;
                self.goal_x = None;
                self.prefer_downstream = false;
                self.layouts.borrow_mut().clear();
                self.list_state.reset(1);
                self.push_document_to_zed(window, cx);
                window.notify_text_input_changed(&self.focus_handle);
                window.invalidate_character_coordinates();
                self.refresh_title(window);
                cx.notify();
            }
            Err(error) => {
                self.show_message(format!("Couldn't open {}: {error}", path.display()), true, cx);
            }
        }
    }

    // ----------------------------------------------------------------------
    // State and rendering
    // ----------------------------------------------------------------------

    #[cfg(test)]
    pub fn text(&self) -> String {
        self.document.buffer().slice(0..self.document.buffer().len()).into_owned()
    }

    fn display_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".to_string())
    }

    pub fn title(&self) -> String {
        let name = self.display_name();
        if self.document.is_dirty() {
            format!("● {name} — typaper")
        } else {
            format!("{name} — typaper")
        }
    }

    fn refresh_title(&self, window: &mut Window) {
        window.set_window_title(&self.title());
        window.set_window_edited(self.document.is_dirty());
    }

    fn log_perf(&mut self, window: &mut Window) {
        if !self.perf.enabled {
            return;
        }
        if !self.perf.first_render {
            self.perf.first_render = true;
            eprintln!("typaper perf: first render at {:?}", self.perf.start.elapsed());
        }
        if let Some((label, at)) = self.perf.pending.take() {
            let handled = self.perf.handled.unwrap_or_default();
            let lines = self.perf.frame_lines;
            let work = self.perf.frame_work.unwrap_or_default();
            eprintln!(
                "typaper perf: {label}: handler {handled:?}, next render {:?} after input (last frame: {lines} lines, UI work {work:?})",
                at.elapsed()
            );
            window.on_next_frame(move |_, _| {
                eprintln!("typaper perf: {label}: next frame at {:?}", at.elapsed());
            });
        }
        self.perf.frame_start = Some(Instant::now());
        self.perf.frame_work = None;
        self.perf.frame_lines = 0;
    }

    // ----------------------------------------------------------------------
    // Geometry
    // ----------------------------------------------------------------------

    fn shape_line(&self, line: usize, window: &Window) -> (WrappedLine, StyledLine) {
        let styled = style_line(&self.document, line, self.config.appearance.show_line_numbers, &self.theme);
        let text_width = (self.width - styled.content_x - px(8.)).max(px(1.));
        let layout = shape_styled_line(
            &styled.display.display.text,
            &styled.runs,
            styled.metrics.font_size,
            text_width,
            window,
        );
        (layout, styled)
    }

    #[allow(dead_code)]
    fn line_display(&self, line: usize) -> LineDisplay {
        let text = self.document.buffer().line_text(line);
        build_line_display(&text).display
    }

    fn snap_out_of_hidden(&self, offset: usize, _forward: bool) -> usize {
        offset
    }

    fn hit_test(&self, position: Point<Pixels>) -> Hit {
        let buffer = self.document.buffer();
        let layouts = self.layouts.borrow();
        let mut best: Option<(&usize, &crate::line_element::LineLayout, Pixels)> = None;
        for (line, entry) in layouts.iter() {
            let distance = if position.y < entry.bounds.top() {
                entry.bounds.top() - position.y
            } else if position.y >= entry.bounds.bottom() {
                position.y - entry.bounds.bottom() + px(1.)
            } else {
                px(0.)
            };
            if best.as_ref().is_none_or(|(_, _, d)| distance < *d) {
                best = Some((line, entry, distance));
            }
        }
        let Some((&line, entry, _)) = best else {
            return Hit { offset: buffer.len() };
        };
        let line_start = buffer.line_start(line);
        let line_end = buffer.line_range(line).end;
        if position.y < entry.bounds.top() {
            return Hit { offset: line_start };
        }
        if position.y >= entry.bounds.bottom() {
            return Hit { offset: line_end };
        }
        let local = position - entry.text_origin;
        let disp_index =
            entry.layout.closest_index_for_position(local, entry.line_height).unwrap_or_else(|index| index);
        let after = local.x >= px(0.);
        let src_index = entry.display.to_source(disp_index, after);
        Hit { offset: (line_start + src_index).min(line_end) }
    }

    fn offset_for_visual(&self, line: usize, row: usize, x: Pixels, window: &Window) -> (usize, bool) {
        let (layout, styled) = self.shape_line(line, window);
        let lh = styled.metrics.line_height;
        let y = lh * row as f32 + lh * 0.5;
        let local_x = (x - styled.content_x).max(px(0.));
        let disp_index =
            layout.closest_index_for_position(point(local_x, y), lh).unwrap_or_else(|index| index);
        let line_range = self.document.buffer().line_range(line);
        let src_index = styled.display.display.to_source(disp_index, true);
        let prefer = row > 0 && is_row_start_after_first(&layout, disp_index);
        ((line_range.start + src_index).min(line_range.end), prefer)
    }

    fn caret_bounds(&self, offset: usize, window: &Window) -> Option<Bounds<Pixels>> {
        let buffer = self.document.buffer();
        let offset = buffer.clamp(offset);
        let line = buffer.line_of(offset);
        let line_range = buffer.line_range(line);
        let src_index = offset.clamp(line_range.start, line_range.end) - line_range.start;
        let prefer = buffer.line_of(self.document.selection().head) == line && self.prefer_downstream;
        let layouts = self.layouts.borrow();
        if let Some(entry) = layouts.get(&line) {
            let disp = entry.display.to_display(src_index);
            let p = caret_point(&entry.layout, disp, entry.line_height, prefer)?;
            return Some(Bounds::new(entry.text_origin + p, size(px(2.), entry.line_height)));
        }
        let (layout, styled) = self.shape_line(line, window);
        let disp = styled.display.display.to_display(src_index);
        let lh = styled.metrics.line_height;
        let p = caret_point(&layout, disp, lh, prefer)?;
        let origin = self.list_state.viewport_bounds().origin + point(styled.content_x, px(0.));
        Some(Bounds::new(origin + p, size(px(2.), lh)))
    }

    // ----------------------------------------------------------------------
    // Editing
    // ----------------------------------------------------------------------

    fn apply_line_change(&mut self, change: LineChange, window: &mut Window, cx: &mut Context<Self>) {
        self.list_state.splice(change.start..change.start + change.old, change.new);
        if !self.syncing_zed {
            self.push_document_to_zed(window, cx);
        }
        self.after_edit(window, cx);
    }

    fn apply_line_changes(&mut self, changes: Vec<LineChange>, window: &mut Window, cx: &mut Context<Self>) {
        if changes.is_empty() {
            return;
        }
        for change in changes {
            self.list_state.splice(change.start..change.start + change.old, change.new);
        }
        if !self.syncing_zed {
            self.push_document_to_zed(window, cx);
        }
        self.after_edit(window, cx);
    }

    fn document_text(&self) -> String {
        self.document.buffer().slice(0..self.document.buffer().len()).into_owned()
    }

    fn push_document_to_zed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.document_text();
        if crate::zed_editor::text(&self.zed_editor, cx) == text {
            return;
        }
        self.syncing_zed = true;
        crate::zed_editor::set_text(&self.zed_editor, text, window, cx);
        self.syncing_zed = false;
    }

    fn sync_from_zed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.syncing_zed {
            return;
        }
        let text = crate::zed_editor::text(&self.zed_editor, cx);
        if text == self.document_text() {
            return;
        }
        self.syncing_zed = true;
        let len = self.document.buffer().len();
        let change = self.document.edit(0..len, &text, EditKind::Other);
        self.list_state.splice(change.start..change.start + change.old, change.new);
        self.after_edit(window, cx);
        self.syncing_zed = false;
    }

    fn after_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.prefer_downstream = false;
        self.sync_reveal();
        self.refresh_title(window);
        window.notify_text_input_changed(&self.focus_handle);
        window.invalidate_character_coordinates();
        self.scroll_to_caret();
        self.blink_caret(window, cx);
        self.refresh_find_results();
        self.schedule_preview(window, cx);
        self.schedule_autosave(window, cx);
        self.perf.handled();
        cx.notify();
    }

    /// Schedules a debounced real-time save: existing files save atomically on
    /// disk; untitled documents persist to the draft file for next-launch restore.
    pub(crate) fn schedule_autosave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.autosave_enabled || !self.config.editor.realtime_save {
            return;
        }
        self.autosave_epoch += 1;
        let epoch = self.autosave_epoch;
        let delay = Duration::from_millis(self.config.editor.autosave_delay_ms.max(50));
        self.autosave_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            this.update_in(cx, |editor, window, cx| {
                if editor.autosave_epoch != epoch || !editor.config.editor.realtime_save {
                    return;
                }
                editor.flush_realtime_save(window, cx);
            })
            .ok();
        }));
    }

    pub(crate) fn flush_realtime_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.prompt_active || self.dialog_active {
            return;
        }
        if self.path.is_some() {
            if self.document.is_dirty() && !self.saving {
                self.begin_save_inner(None, false, After::Nothing, true, window, cx);
            }
        } else {
            let rope = self.document.buffer().rope().clone();
            let draft_path = self.draft_path.clone();
            cx.background_executor()
                .spawn(async move {
                    let _ = save_draft(&draft_path, &rope);
                })
                .detach();
        }
    }

    /// Restores an untitled draft from `draft_path` if present and non-empty.
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn restore_draft_from(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.draft_path = path.clone();
        if let Some(draft) = load_draft(&path) {
            self.document = Document::new(&draft);
            self.path = None;
            self.reveal = self.document.selection();
            self.layouts.borrow_mut().clear();
            self.list_state.reset(self.document.buffer().line_count());
            self.push_document_to_zed(window, cx);
            self.refresh_title(window);
            cx.notify();
        }
    }

    /// Updates `self.reveal` to match `self.document.selection()` when neither
    /// a mouse drag nor an IME composition is in progress, and remeasures only
    /// the rows whose revealed syntax may have changed.
    fn sync_reveal(&mut self) {
        if self.marked_range.is_some() {
            return;
        }
        let next = self.document.selection();
        let prev = self.reveal;
        if prev == next {
            return;
        }
        let old_range = self.reveal_affected_lines(prev);
        let new_range = self.reveal_affected_lines(next);
        self.reveal = next;
        let _ = (old_range, new_range);
    }

    fn reveal_affected_lines(&self, sel: Selection) -> Range<usize> {
        let buffer = self.document.buffer();
        let count = buffer.line_count();
        let r = sel.range();
        let first = buffer.line_of(r.start.min(buffer.len()));
        let last = buffer.line_of(r.end.min(buffer.len()));
        first.min(count)..(last + 1).min(count)
    }

    #[allow(dead_code)]
    fn remeasure_lines(&mut self, range: Range<usize>) {
        let count = self.list_state.item_count();
        let start = range.start.min(count);
        let end = range.end.min(count);
        if start < end {
            self.list_state.splice(start..end, end - start);
        }
    }

    fn replace_range(
        &mut self,
        range: Range<usize>,
        text: &str,
        kind: EditKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let change = self.document.edit(range, text, kind);
        self.apply_line_change(change, window, cx);
    }

    fn replace_selection(&mut self, text: &str, kind: EditKind, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.document.selection().range();
        self.replace_range(range, text, kind, window, cx);
    }

    fn insert_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.document.normalize_newlines(text);
        self.replace_selection(&text, EditKind::Other, window, cx);
    }

    fn selected_text(&self) -> Option<String> {
        let range = self.document.selection().range();
        (!range.is_empty()).then(|| self.document.buffer().slice(range).into_owned())
    }

    fn scroll_to_caret(&mut self) {
        if self.list_state.viewport_bounds().size.height <= px(0.) {
            return;
        }
        let line = self.document.buffer().line_of(self.document.selection().head);
        self.list_state.scroll_to_reveal_item(line);
    }

    fn blink_caret(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.blink.visible = true;
        self.blink.epoch += 1;
        let epoch = self.blink.epoch;
        self.blink.task = Some(cx.spawn_in(window, async move |this, cx| {
            for _ in 0..BLINK_COUNT {
                cx.background_executor().timer(BLINK_INTERVAL).await;
                let keep_going = this
                    .update(cx, |editor, cx| {
                        if editor.blink.epoch != epoch {
                            return false;
                        }
                        editor.blink.visible = !editor.blink.visible;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        }));
    }

    fn stop_blinking(&mut self, cx: &mut Context<Self>) {
        self.blink.epoch += 1;
        self.blink.task = None;
        self.blink.visible = false;
        cx.notify();
    }

    // ----------------------------------------------------------------------
    // Messages and prompts
    // ----------------------------------------------------------------------

    fn show_message(&mut self, text: impl Into<SharedString>, error: bool, cx: &mut Context<Self>) {
        self.next_message_id += 1;
        let id = self.next_message_id;
        self.message = Some(Message { id, text: text.into(), error });
        let duration = if error { ERROR_MESSAGE_TIME } else { INFO_MESSAGE_TIME };
        self.message_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duration).await;
            this.update(cx, |editor, cx| {
                if editor.message.as_ref().is_some_and(|message| message.id == id) {
                    editor.message = None;
                    cx.notify();
                }
            })
            .ok();
        }));
        cx.notify();
    }

    fn guard(&mut self, after: After, window: &mut Window, cx: &mut Context<Self>) {
        if !self.document.is_dirty() {
            self.perform(after, window, cx);
            return;
        }
        if self.prompt_active {
            return;
        }
        self.prompt_active = true;
        let name = self.display_name();
        let receiver = window.prompt(
            PromptLevel::Warning,
            &format!("Save changes to “{name}”?"),
            Some("Your changes will be lost."),
            &["Save", "Don't Save", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let answer = receiver.await;
            this.update_in(cx, |editor, window, cx| {
                editor.prompt_active = false;
                match answer {
                    Ok(0) => editor.save_then(after, window, cx),
                    Ok(1) => editor.perform(after, window, cx),
                    _ => {}
                }
            })
            .ok();
        })
        .detach();
    }

    fn perform(&mut self, after: After, window: &mut Window, cx: &mut Context<Self>) {
        match after {
            After::Nothing => {}
            After::Close => window.remove_window(),
            After::OpenDialog => self.open_dialog(window, cx),
            After::Open(path) => self.load_path(path, window, cx),
            After::New => self.new_document(window, cx),
        }
    }

    // ----------------------------------------------------------------------
    // Files
    // ----------------------------------------------------------------------

    fn load_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        match Document::load(&path) {
            Ok(document) => {
                self.document = document;
                self.path = Some(path.clone());
                self.config.record_recent_file(&path);
                self.persist_config();
                self.marked_range = None;
                self.reveal = self.document.selection();
                self.external_prompt = None;
                self.goal_x = None;
                self.prefer_downstream = false;
                self.layouts.borrow_mut().clear();
                self.list_state.reset(self.document.buffer().line_count());
                self.push_document_to_zed(window, cx);
                window.notify_text_input_changed(&self.focus_handle);
                window.invalidate_character_coordinates();
                self.refresh_title(window);
                self.perf.mark("open");
                self.schedule_preview(window, cx);
                cx.notify();
            }
            Err(error) => {
                self.show_message(format!("Couldn't open {}: {error}", path.display()), true, cx);
            }
        }
    }

    fn new_document(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.document = Document::new("");
        self.path = None;
        clear_draft(&self.draft_path);
        self.marked_range = None;
        self.reveal = self.document.selection();
        self.external_prompt = None;
        self.goal_x = None;
        self.prefer_downstream = false;
        self.layouts.borrow_mut().clear();
        self.list_state.reset(1);
        self.push_document_to_zed(window, cx);
        window.notify_text_input_changed(&self.focus_handle);
        window.invalidate_character_coordinates();
        self.refresh_title(window);
        self.schedule_preview(window, cx);
        cx.notify();
    }

    fn open_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_active {
            return;
        }
        self.dialog_active = true;
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = receiver.await;
            this.update_in(cx, |editor, window, cx| {
                editor.dialog_active = false;
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            editor.guard(After::Open(path), window, cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => {
                        editor.show_message(format!("Couldn't open the file dialog: {error}"), true, cx);
                    }
                    Err(_) => {}
                }
            })
            .ok();
        })
        .detach();
    }

    fn save_then(&mut self, after: After, window: &mut Window, cx: &mut Context<Self>) {
        if self.path.is_some() {
            self.begin_save(None, false, after, window, cx);
        } else {
            self.save_as_then(after, window, cx);
        }
    }

    fn save_as_then(&mut self, after: After, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_active {
            return;
        }
        let directory = self
            .path
            .as_ref()
            .and_then(|path| path.parent())
            .filter(|dir| !dir.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let suggested = self
            .path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled.typ".to_string());
        self.dialog_active = true;
        let receiver = cx.prompt_for_new_path(&directory, Some(&suggested));
        cx.spawn_in(window, async move |this, cx| {
            let result = receiver.await;
            this.update_in(cx, |editor, window, cx| {
                editor.dialog_active = false;
                match result {
                    Ok(Ok(Some(path))) => editor.begin_save(Some(path), true, after, window, cx),
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => {
                        editor.show_message(format!("Couldn't open the save dialog: {error}"), true, cx);
                    }
                    Err(_) => {}
                }
            })
            .ok();
        })
        .detach();
    }

    fn begin_save(
        &mut self,
        path: Option<PathBuf>,
        overwrite: bool,
        after: After,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.begin_save_inner(path, overwrite, after, false, window, cx);
    }

    fn begin_save_inner(
        &mut self,
        path: Option<PathBuf>,
        overwrite: bool,
        after: After,
        quiet: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = path.or_else(|| self.path.clone()) else {
            self.save_as_then(after, window, cx);
            return;
        };
        if self.saving {
            return;
        }
        self.sync_from_zed(window, cx);
        let job = self.document.save_job();
        let job: SaveJob = if overwrite { job.force() } else { job };
        self.saving = true;
        self.perf.mark("save");
        let target_for_job = target.clone();
        let task = cx.background_executor().spawn(async move { job.run(&target_for_job) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |editor, window, cx| {
                editor.saving = false;
                editor.finish_save(target, result, after, quiet, window, cx);
            })
            .ok();
        })
        .detach();
    }

    fn finish_save(
        &mut self,
        path: PathBuf,
        result: Result<Saved, FileError>,
        after: After,
        quiet: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(saved) => {
                let was_untitled = self.path.is_none();
                self.document.finish_save(saved);
                self.path = Some(path.clone());
                if was_untitled {
                    clear_draft(&self.draft_path);
                }
                self.config.record_recent_file(&path);
                self.persist_config();
                self.external_prompt = None;
                self.refresh_title(window);
                if !quiet {
                    self.show_message("Saved", false, cx);
                }
                self.perf.mark("saved");
                self.perform(after, window, cx);
                cx.notify();
            }
            Err(FileError::ChangedOnDisk) => {
                self.show_message("The file was changed by another program", true, cx);
                self.ask_overwrite(path, after, window, cx);
            }
            Err(error) => {
                self.show_message(format!("Couldn't save: {error}"), true, cx);
            }
        }
    }

    fn ask_overwrite(&mut self, path: PathBuf, after: After, window: &mut Window, cx: &mut Context<Self>) {
        if self.prompt_active {
            return;
        }
        self.prompt_active = true;
        let receiver = window.prompt(
            PromptLevel::Warning,
            "The file has changed on disk since it was opened.",
            Some("Overwrite it with your version?"),
            &["Overwrite", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let answer = receiver.await;
            this.update_in(cx, |editor, window, cx| {
                editor.prompt_active = false;
                if matches!(answer, Ok(0)) {
                    editor.begin_save(Some(path), true, after, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn check_external_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving || self.prompt_active || self.dialog_active {
            return;
        }
        let Some(path) = self.path.clone() else {
            return;
        };
        let Some(stamp) = self.document.stamp() else {
            return;
        };
        match Stamp::read(&path) {
            Ok(Some(disk)) if disk != stamp && self.external_prompt != Some(disk) => {
                self.external_prompt = Some(disk);
                self.ask_reload(path, window, cx);
            }
            _ => {}
        }
    }

    fn ask_reload(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.prompt_active {
            return;
        }
        self.prompt_active = true;
        let detail = if self.document.is_dirty() {
            "Reloading will discard your unsaved changes."
        } else {
            "Reload the file from disk?"
        };
        let receiver = window.prompt(
            PromptLevel::Warning,
            "This file has changed on disk.",
            Some(detail),
            &["Reload", "Keep Mine"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let answer = receiver.await;
            this.update_in(cx, |editor, window, cx| {
                editor.prompt_active = false;
                if matches!(answer, Ok(0)) {
                    editor.load_path(path, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    // ----------------------------------------------------------------------
    // Navigation
    // ----------------------------------------------------------------------

    pub(crate) fn move_selection(
        &mut self,
        selection: Selection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.document.select(selection);
        self.sync_reveal();
        window.notify_text_selection_changed(&self.focus_handle);
        window.invalidate_character_coordinates();
        self.scroll_to_caret();
        self.blink_caret(window, cx);
        self.perf.handled();
        cx.notify();
    }

    fn move_to(&mut self, target: usize, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.goal_x = None;
        self.prefer_downstream = false;
        let selection = if extend {
            Selection { anchor: self.document.selection().anchor, head: target }
        } else {
            Selection::caret(target)
        };
        self.move_selection(selection, window, cx);
    }

    fn move_vertical(&mut self, delta: isize, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        let buffer = self.document.buffer().clone();
        let head = self.document.selection().head;
        let line = buffer.line_of(head);
        let line_range = buffer.line_range(line);
        let (layout, styled) = self.shape_line(line, window);
        let lh = styled.metrics.line_height;
        let src_index = head.clamp(line_range.start, line_range.end) - line_range.start;
        let disp_index = styled.display.display.to_display(src_index);
        let position = layout.position_for_index(disp_index, lh).unwrap_or_else(|| point(px(0.), px(0.)));
        let row = (position.y / lh).round() as isize;
        let rows = (layout.wrap_boundaries().len() + 1) as isize;
        let x = match self.goal_x {
            Some(x) => x,
            None => {
                let abs_x = styled.content_x + position.x;
                self.goal_x = Some(abs_x);
                abs_x
            }
        };

        let line_count = buffer.line_count();
        let (target, prefer);
        if delta > 0 {
            if row + 1 < rows {
                (target, prefer) = self.offset_for_visual(line, (row + 1) as usize, x, window);
            } else if line + 1 < line_count {
                (target, prefer) = self.offset_for_visual(line + 1, 0, x, window);
            } else {
                (target, prefer) = (buffer.len(), false);
            }
        } else if row > 0 {
            (target, prefer) = self.offset_for_visual(line, (row - 1) as usize, x, window);
        } else if line > 0 {
            let (prev_layout, _) = self.shape_line(line - 1, window);
            let prev_rows = prev_layout.wrap_boundaries().len();
            (target, prefer) = self.offset_for_visual(line - 1, prev_rows, x, window);
        } else {
            (target, prefer) = (0, false);
        }
        self.prefer_downstream = prefer;
        let selection = if extend {
            Selection { anchor: self.document.selection().anchor, head: target }
        } else {
            Selection::caret(target)
        };
        self.move_selection(selection, window, cx);
    }

    fn move_page(&mut self, down: bool, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        let lh = self.theme.line_height;
        let viewport = self.list_state.viewport_bounds().size.height;
        let page = ((viewport / lh).round() as isize).max(1);
        let buffer = self.document.buffer().clone();
        let head = self.document.selection().head;
        let line = buffer.line_of(head);
        let last_line = buffer.line_count().saturating_sub(1);
        let target_line =
            (line as isize + if down { page } else { -page }).clamp(0, last_line as isize) as usize;

        let x = match self.goal_x {
            Some(x) => x,
            None => {
                let line_range = buffer.line_range(line);
                let (layout, styled) = self.shape_line(line, window);
                let src_index = head.clamp(line_range.start, line_range.end) - line_range.start;
                let disp_index = styled.display.display.to_display(src_index);
                let line_lh = styled.metrics.line_height;
                let local_x =
                    layout.position_for_index(disp_index, line_lh).unwrap_or_else(|| point(px(0.), px(0.))).x;
                let abs_x = styled.content_x + local_x;
                self.goal_x = Some(abs_x);
                abs_x
            }
        };
        let row = if down { 0 } else { self.shape_line(target_line, window).0.wrap_boundaries().len() };
        let (target, prefer) = self.offset_for_visual(target_line, row, x, window);
        self.prefer_downstream = prefer;
        let selection = if extend {
            Selection { anchor: self.document.selection().anchor, head: target }
        } else {
            Selection::caret(target)
        };
        self.move_selection(selection, window, cx);
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.perf.mark("left");
        let selection = self.document.selection();
        let target = if selection.is_empty() {
            let raw = prev_grapheme(self.document.buffer(), selection.head);
            self.snap_out_of_hidden(raw, false)
        } else {
            selection.range().start
        };
        self.move_to(target, false, window, cx);
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.perf.mark("right");
        let selection = self.document.selection();
        let target = if selection.is_empty() {
            let raw = next_grapheme(self.document.buffer(), selection.head);
            self.snap_out_of_hidden(raw, true)
        } else {
            selection.range().end
        };
        self.move_to(target, false, window, cx);
    }

    fn word_left(&mut self, _: &WordLeft, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let selection = self.document.selection();
        let target = if selection.is_empty() {
            let raw = prev_word(self.document.buffer(), selection.head);
            self.snap_out_of_hidden(raw, false)
        } else {
            selection.range().start
        };
        self.move_to(target, false, window, cx);
    }

    fn word_right(&mut self, _: &WordRight, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let selection = self.document.selection();
        let target = if selection.is_empty() {
            let raw = next_word(self.document.buffer(), selection.head);
            self.snap_out_of_hidden(raw, true)
        } else {
            selection.range().end
        };
        self.move_to(target, false, window, cx);
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let line = self.document.buffer().line_of(self.document.selection().head);
        let target = self.document.buffer().line_range(line).start;
        self.move_to(target, false, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let line = self.document.buffer().line_of(self.document.selection().head);
        let target = self.document.buffer().line_range(line).end;
        self.move_to(target, false, window, cx);
    }

    fn document_start(&mut self, _: &DocumentStart, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.move_to(0, false, window, cx);
    }

    fn document_end(&mut self, _: &DocumentEnd, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let end = self.document.buffer().len();
        self.move_to(end, false, window, cx);
    }

    fn up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.perf.mark("up");
        self.move_vertical(-1, false, window, cx);
    }

    fn down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.perf.mark("down");
        self.move_vertical(1, false, window, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let head = self.document.selection().head;
        let raw = prev_grapheme(self.document.buffer(), head);
        let target = self.snap_out_of_hidden(raw, false);
        self.move_to(target, true, window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let head = self.document.selection().head;
        let raw = next_grapheme(self.document.buffer(), head);
        let target = self.snap_out_of_hidden(raw, true);
        self.move_to(target, true, window, cx);
    }

    fn select_word_left(&mut self, _: &SelectWordLeft, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let head = self.document.selection().head;
        let raw = prev_word(self.document.buffer(), head);
        let target = self.snap_out_of_hidden(raw, false);
        self.move_to(target, true, window, cx);
    }

    fn select_word_right(&mut self, _: &SelectWordRight, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let head = self.document.selection().head;
        let raw = next_word(self.document.buffer(), head);
        let target = self.snap_out_of_hidden(raw, true);
        self.move_to(target, true, window, cx);
    }

    fn select_up(&mut self, _: &SelectUp, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.move_vertical(-1, true, window, cx);
    }

    fn select_down(&mut self, _: &SelectDown, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.move_vertical(1, true, window, cx);
    }

    fn select_home(&mut self, _: &SelectHome, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let line = self.document.buffer().line_of(self.document.selection().head);
        let target = self.document.buffer().line_range(line).start;
        self.move_to(target, true, window, cx);
    }

    fn select_end(&mut self, _: &SelectEnd, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let line = self.document.buffer().line_of(self.document.selection().head);
        let target = self.document.buffer().line_range(line).end;
        self.move_to(target, true, window, cx);
    }

    fn select_document_start(
        &mut self,
        _: &SelectDocumentStart,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        self.move_to(0, true, window, cx);
    }

    fn select_document_end(&mut self, _: &SelectDocumentEnd, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let end = self.document.buffer().len();
        self.move_to(end, true, window, cx);
    }

    fn page_up(&mut self, _: &PageUp, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.move_page(false, false, window, cx);
    }

    fn page_down(&mut self, _: &PageDown, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.move_page(true, false, window, cx);
    }

    fn select_page_up(&mut self, _: &SelectPageUp, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.move_page(false, true, window, cx);
    }

    fn select_page_down(&mut self, _: &SelectPageDown, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.move_page(true, true, window, cx);
    }

    // ----------------------------------------------------------------------
    // Editing actions
    // ----------------------------------------------------------------------

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.perf.mark("backspace");
        if let Some(change) = commands::try_auto_pair_backspace(&mut self.document, &self.config.editor) {
            self.apply_line_change(change, window, cx);
            return;
        }
        let selection = self.document.selection();
        if !selection.is_empty() {
            let range = selection.range();
            self.replace_range(range, "", EditKind::Delete, window, cx);
        } else if selection.head > 0 {
            let prev = prev_grapheme(self.document.buffer(), selection.head);
            self.replace_range(prev..selection.head, "", EditKind::Delete, window, cx);
        } else {
            window.play_system_bell();
        }
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let selection = self.document.selection();
        if !selection.is_empty() {
            let range = selection.range();
            self.replace_range(range, "", EditKind::Delete, window, cx);
        } else if selection.head < self.document.buffer().len() {
            let next = next_grapheme(self.document.buffer(), selection.head);
            self.replace_range(selection.head..next, "", EditKind::Delete, window, cx);
        } else {
            window.play_system_bell();
        }
    }

    fn backspace_word(&mut self, _: &BackspaceWord, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let selection = self.document.selection();
        if !selection.is_empty() {
            let range = selection.range();
            self.replace_range(range, "", EditKind::Delete, window, cx);
        } else if selection.head > 0 {
            let prev = prev_word(self.document.buffer(), selection.head);
            self.replace_range(prev..selection.head, "", EditKind::Delete, window, cx);
        } else {
            window.play_system_bell();
        }
    }

    fn delete_word(&mut self, _: &DeleteWord, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let selection = self.document.selection();
        if !selection.is_empty() {
            let range = selection.range();
            self.replace_range(range, "", EditKind::Delete, window, cx);
        } else if selection.head < self.document.buffer().len() {
            let next = next_word(self.document.buffer(), selection.head);
            self.replace_range(selection.head..next, "", EditKind::Delete, window, cx);
        } else {
            window.play_system_bell();
        }
    }

    fn enter(&mut self, _: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.perf.mark("enter");
        let changes = commands::enter(&mut self.document);
        self.apply_line_changes(changes, window, cx);
    }

    fn tab(&mut self, _: &Tab, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let changes = commands::indent(&mut self.document, false);
        self.apply_line_changes(changes, window, cx);
    }

    fn shift_tab(&mut self, _: &ShiftTab, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let changes = commands::indent(&mut self.document, true);
        self.apply_line_changes(changes, window, cx);
    }

    fn bold(&mut self, _: &Bold, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let changes = commands::toggle_inline(&mut self.document, InlineFormat::Bold);
        self.apply_line_changes(changes, window, cx);
    }

    fn italic(&mut self, _: &Italic, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let changes = commands::toggle_inline(&mut self.document, InlineFormat::Italic);
        self.apply_line_changes(changes, window, cx);
    }

    fn strikethrough(&mut self, _: &Strikethrough, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let changes = commands::toggle_inline(&mut self.document, InlineFormat::Strikethrough);
        self.apply_line_changes(changes, window, cx);
    }

    fn inline_code(&mut self, _: &InlineCode, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let changes = commands::toggle_inline(&mut self.document, InlineFormat::Code);
        self.apply_line_changes(changes, window, cx);
    }

    fn insert_link(&mut self, _: &InsertLink, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let changes = commands::toggle_link(&mut self.document);
        self.apply_line_changes(changes, window, cx);
    }

    fn set_heading_level(&mut self, level: u8, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let changes = commands::set_heading(&mut self.document, level);
        self.apply_line_changes(changes, window, cx);
    }

    fn heading_0(&mut self, _: &Heading0, window: &mut Window, cx: &mut Context<Self>) {
        self.set_heading_level(0, window, cx);
    }
    fn heading_1(&mut self, _: &Heading1, window: &mut Window, cx: &mut Context<Self>) {
        self.set_heading_level(1, window, cx);
    }
    fn heading_2(&mut self, _: &Heading2, window: &mut Window, cx: &mut Context<Self>) {
        self.set_heading_level(2, window, cx);
    }
    fn heading_3(&mut self, _: &Heading3, window: &mut Window, cx: &mut Context<Self>) {
        self.set_heading_level(3, window, cx);
    }
    fn heading_4(&mut self, _: &Heading4, window: &mut Window, cx: &mut Context<Self>) {
        self.set_heading_level(4, window, cx);
    }
    fn heading_5(&mut self, _: &Heading5, window: &mut Window, cx: &mut Context<Self>) {
        self.set_heading_level(5, window, cx);
    }
    fn heading_6(&mut self, _: &Heading6, window: &mut Window, cx: &mut Context<Self>) {
        self.set_heading_level(6, window, cx);
    }

    fn format_document(&mut self, _: &FormatDocument, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let len = self.document.buffer().len();
        let current = self.document.buffer().slice(0..len).into_owned();
        let formatted =
            typaper_core::format::format_typst(&current, &self.config.format, self.document.newline());
        if formatted == current {
            self.show_message("Already formatted", false, cx);
            return;
        }
        let caret = self.document.selection().head.min(formatted.len());
        let change = self.document.edit_at(
            0..len,
            &formatted,
            Selection::caret(caret),
            EditKind::Other,
            Instant::now(),
        );
        self.apply_line_change(change, window, cx);
        self.show_message("Formatted document", false, cx);
    }

    fn toggle_line_numbers(&mut self, _: &ToggleLineNumbers, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let next = !self.config.appearance.show_line_numbers;
        self.update_config(window, cx, |c| c.appearance.show_line_numbers = next);
        self.show_message(if next { "Line numbers on" } else { "Line numbers off" }, false, cx);
    }

    pub(crate) fn schedule_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.config.appearance.show_preview {
            return;
        }
        self.compile_epoch += 1;
        let epoch = self.compile_epoch;
        let delay = Duration::from_millis(self.config.editor.compile_delay_ms.max(50));
        self.compiling = true;
        let source = crate::zed_editor::text(&self.zed_editor, cx);
        let path = self.path.clone();
        let zoom = self.config.appearance.preview_zoom;
        self.compile_task = Some(cx.spawn_in(window, async move |this, cx| {
            if !cfg!(test) {
                cx.background_executor().timer(delay).await;
            }
            let still = this.update(cx, |editor, _| editor.compile_epoch == epoch).unwrap_or(false);
            if !still {
                return;
            }
            let result = cx
                .background_executor()
                .spawn(async move { compile_preview(&source, path.as_deref(), (2.0 * zoom).max(1.0)) })
                .await;
            this.update(cx, |editor, cx| {
                if editor.compile_epoch != epoch {
                    return;
                }
                editor.preview = result;
                editor.compiling = false;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    pub(crate) fn zoom_preview(&mut self, delta: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.update_config(window, cx, |c| {
            c.appearance.preview_zoom = (c.appearance.preview_zoom + delta).clamp(0.5, 3.0);
        });
        self.schedule_preview(window, cx);
    }

    fn toggle_preview(&mut self, _: &TogglePreview, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let next = !self.config.appearance.show_preview;
        self.update_config(window, cx, |c| c.appearance.show_preview = next);
        if next {
            self.schedule_preview(window, cx);
        }
        self.show_message(if next { "Preview shown" } else { "Preview hidden" }, false, cx);
    }

    fn zoom_in(&mut self, _: &ZoomIn, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.zoom_preview(0.1, window, cx);
    }

    fn zoom_out(&mut self, _: &ZoomOut, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.zoom_preview(-0.1, window, cx);
    }

    fn zoom_reset(&mut self, _: &ZoomReset, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.update_config(window, cx, |c| c.appearance.preview_zoom = 1.0);
        self.schedule_preview(window, cx);
    }

    fn toggle_outline(&mut self, _: &ToggleOutline, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let next = !self.config.appearance.show_outline;
        self.set_outline_visible(next, window, cx);
    }

    pub(crate) fn set_outline_visible(&mut self, visible: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.update_config(window, cx, |c| c.appearance.show_outline = visible);
        self.show_message(if visible { "Outline shown" } else { "Outline hidden" }, false, cx);
    }

    pub(crate) fn jump_to_line(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.document.buffer().line_count();
        if count == 0 {
            return;
        }
        let target_line = line.min(count - 1);
        let offset = self.document.buffer().line_start(target_line);
        self.goal_x = None;
        self.prefer_downstream = false;
        self.move_selection(Selection::caret(offset), window, cx);
        self.list_state.scroll_to_reveal_item(target_line);
        window.focus(&self.focus_handle, cx);
    }

    fn cycle_theme(&mut self, _: &CycleTheme, _window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let next = self.theme.override_mode.cycle();
        self.theme.set_override(next, self.system_appearance);
        self.config.appearance.theme = match next {
            ThemeOverride::System => ThemeMode::System,
            ThemeOverride::Light => ThemeMode::Light,
            ThemeOverride::Dark => ThemeMode::Dark,
        };
        self.persist_config();
        self.show_message(next.label(), false, cx);
        cx.notify();
    }

    fn open_find_action(&mut self, _: &OpenFind, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.open_find(false, window, cx);
    }

    fn open_find_replace_action(&mut self, _: &OpenFindReplace, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.open_find(true, window, cx);
    }

    pub(crate) fn open_find(&mut self, show_replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.open_menu = None;
        let selected = self.selected_text().filter(|s| !s.contains('\n'));
        if let Some(find) = &mut self.find {
            find.show_replace = find.show_replace || show_replace;
            if let Some(sel) = selected {
                find.options.query = sel.clone();
                find.find_input.update(cx, |input, cx| {
                    input.set_value(sel, cx);
                    input.select_all(cx);
                });
            }
            let focus = if show_replace {
                find.replace_input.read(cx).focus_handle.clone()
            } else {
                find.find_input.read(cx).focus_handle.clone()
            };
            self.refresh_find_results();
            window.focus(&focus, cx);
            cx.notify();
            return;
        }

        let theme = self.theme.clone();
        let find_input = cx.new(|cx| TextInput::new(cx, "Find...", theme.clone()).compact(true));
        let replace_input = cx.new(|cx| TextInput::new(cx, "Replace with...", theme).compact(true));
        if let Some(sel) = &selected {
            find_input.update(cx, |input, cx| {
                input.set_value(sel.clone(), cx);
                input.select_all(cx);
            });
        }

        let replace_for_tab = replace_input.clone();
        cx.subscribe_in(
            &find_input,
            window,
            move |this, _, event: &TextInputEvent, window, cx| match event {
                TextInputEvent::Changed(val) => {
                    if let Some(find) = &mut this.find {
                        find.options.query = val.clone();
                        this.refresh_find_results();
                        this.scroll_to_active_match();
                        cx.notify();
                    }
                }
                TextInputEvent::Submit(_) => {
                    this.find_step(1, window, cx);
                }
                TextInputEvent::Tab => {
                    if let Some(find) = &mut this.find {
                        find.show_replace = true;
                    }
                    let focus = replace_for_tab.read(cx).focus_handle.clone();
                    window.focus(&focus, cx);
                    cx.notify();
                }
                TextInputEvent::Cancel => {
                    this.close_find(window, cx);
                }
                _ => {}
            },
        )
        .detach();

        let find_for_tab = find_input.clone();
        cx.subscribe_in(
            &replace_input,
            window,
            move |this, _, event: &TextInputEvent, window, cx| match event {
                TextInputEvent::Changed(val) => {
                    if let Some(find) = &mut this.find {
                        find.options.replacement = val.clone();
                        find.replace_edited = true;
                        this.refresh_find_results();
                        cx.notify();
                    }
                }
                TextInputEvent::Submit(_) => {
                    this.find_replace_current(window, cx);
                }
                TextInputEvent::Tab => {
                    let focus = find_for_tab.read(cx).focus_handle.clone();
                    window.focus(&focus, cx);
                    cx.notify();
                }
                TextInputEvent::Cancel => {
                    this.close_find(window, cx);
                }
                _ => {}
            },
        )
        .detach();

        let focus = find_input.read(cx).focus_handle.clone();
        let mut state = FindState::new(find_input, replace_input, show_replace);
        if let Some(sel) = selected {
            state.options.query = sel;
        }
        self.find = Some(state);
        self.refresh_find_results();
        self.scroll_to_active_match();
        window.focus(&focus, cx);
        cx.notify();
    }

    pub(crate) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn find_toggle_replace(&mut self, cx: &mut Context<Self>) {
        if let Some(find) = &mut self.find {
            find.show_replace = !find.show_replace;
            cx.notify();
        }
    }

    pub(crate) fn find_toggle_regex(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(find) = &mut self.find {
            find.options.use_regex = !find.options.use_regex;
            self.refresh_find_results();
            self.scroll_to_active_match();
            cx.notify();
        }
    }

    pub(crate) fn find_toggle_case(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(find) = &mut self.find {
            find.options.case_sensitive = !find.options.case_sensitive;
            self.refresh_find_results();
            self.scroll_to_active_match();
            cx.notify();
        }
    }

    pub(crate) fn find_step(&mut self, delta: isize, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(find) = &mut self.find {
            let total = find.result.matches.len();
            if total == 0 {
                return;
            }
            let cur = find.active_index.min(total - 1) as isize;
            find.active_index = (cur + delta).rem_euclid(total as isize) as usize;
            let range = find.result.matches[find.active_index].range.clone();
            self.document.select(Selection { anchor: range.start, head: range.end });
            self.sync_reveal();
            self.scroll_to_active_match();
            cx.notify();
        }
    }

    pub(crate) fn find_replace_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.find.as_ref().and_then(|find| {
            let total = find.result.matches.len();
            if total == 0 {
                return None;
            }
            let m = &find.result.matches[find.active_index.min(total - 1)];
            Some((m.range.clone(), m.replacement_preview.clone()))
        });
        if let Some((range, replacement)) = target {
            let change = self.document.edit(range, &replacement, EditKind::Other);
            self.apply_line_change(change, window, cx);
            self.scroll_to_active_match();
        }
    }

    pub(crate) fn find_replace_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let edits: Vec<(Range<usize>, String)> = self
            .find
            .as_ref()
            .map(|find| {
                find.result.matches.iter().map(|m| (m.range.clone(), m.replacement_preview.clone())).collect()
            })
            .unwrap_or_default();
        if edits.is_empty() {
            return;
        }
        let count = edits.len();
        let after = Selection::caret(edits[0].0.start);
        let changes = self.document.edit_batch(&edits, after);
        self.apply_line_changes(changes, window, cx);
        self.show_message(format!("Replaced {count} match(es)"), false, cx);
    }

    pub(crate) fn refresh_find_results(&mut self) {
        let Some(find) = &mut self.find else { return };
        let full = self.document.buffer().slice(0..self.document.buffer().len()).into_owned();
        find.result = typaper_core::search::find_all(&full, &find.options);
        if find.result.matches.is_empty() {
            find.active_index = 0;
        } else {
            let head = self.document.selection().head;
            if find.active_index >= find.result.matches.len() {
                find.active_index = find
                    .result
                    .matches
                    .partition_point(|m| m.range.start < head)
                    .min(find.result.matches.len() - 1);
            }
        }
    }

    fn scroll_to_active_match(&mut self) {
        if let Some(find) = &self.find
            && let Some(m) = find.result.matches.get(find.active_index)
            && self.list_state.viewport_bounds().size.height > px(0.)
        {
            let line = self.document.buffer().line_of(m.range.start);
            self.list_state.scroll_to_reveal_item(line);
        }
    }

    fn open_palette_action(&mut self, _: &OpenPalette, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.open_palette(window, cx);
    }

    pub(crate) fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_menu = None;
        let theme = self.theme.clone();
        let input = cx.new(|cx| TextInput::new(cx, "Type a command...", theme));
        cx.subscribe_in(&input, window, |this, _, event: &TextInputEvent, window, cx| match event {
            TextInputEvent::Changed(val) => {
                if let Some(ActiveModal::Palette(p)) = &mut this.active_modal {
                    p.query = val.clone();
                    p.selected_index = 0;
                    cx.notify();
                }
            }
            TextInputEvent::ArrowUp => {
                if let Some(ActiveModal::Palette(p)) = &mut this.active_modal {
                    let count = filtered_palette_commands(&p.query).len();
                    if count > 0 {
                        p.selected_index =
                            if p.selected_index == 0 { count - 1 } else { p.selected_index - 1 };
                        cx.notify();
                    }
                }
            }
            TextInputEvent::ArrowDown => {
                if let Some(ActiveModal::Palette(p)) = &mut this.active_modal {
                    let count = filtered_palette_commands(&p.query).len();
                    if count > 0 {
                        p.selected_index = (p.selected_index + 1) % count;
                        cx.notify();
                    }
                }
            }
            TextInputEvent::Submit(_) => {
                let target_id = if let Some(ActiveModal::Palette(p)) = &this.active_modal {
                    let list = filtered_palette_commands(&p.query);
                    list.get(p.selected_index.min(list.len().saturating_sub(1))).map(|c| c.id)
                } else {
                    None
                };
                if let Some(id) = target_id {
                    this.execute_command_by_id(id, window, cx);
                } else {
                    this.close_modal(window, cx);
                }
            }
            TextInputEvent::Cancel => {
                this.close_modal(window, cx);
            }
            _ => {}
        })
        .detach();
        let focus = input.read(cx).focus_handle.clone();
        self.active_modal = Some(ActiveModal::Palette(PaletteState::new(input)));
        window.focus(&focus, cx);
        cx.notify();
    }

    pub(crate) fn execute_command_by_id(
        &mut self,
        cmd_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_modal(window, cx);
        if let Some(spec) = keymaps::all_commands().iter().find(|c| c.id == cmd_id) {
            window.dispatch_action((spec.make_action)(), cx);
        }
    }

    fn open_settings(&mut self, _: &OpenSettings, _window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.open_settings_tab(SettingsTab::General, cx);
    }

    pub(crate) fn open_settings_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        self.open_menu = None;
        self.active_modal = Some(ActiveModal::Settings(tab));
        cx.notify();
    }

    pub(crate) fn open_about(&mut self, cx: &mut Context<Self>) {
        self.open_menu = None;
        self.active_modal = Some(ActiveModal::About);
        cx.notify();
    }

    pub(crate) fn toggle_menu(&mut self, kind: MenuKind, cx: &mut Context<Self>) {
        self.open_menu = if self.open_menu == Some(kind) { None } else { Some(kind) };
        cx.notify();
    }

    pub(crate) fn open_specific_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.guard(After::Open(path), window, cx);
    }

    fn open_keymaps_action(&mut self, _: &OpenKeymaps, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.open_keymaps(window, cx);
    }

    pub(crate) fn open_keymaps(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_menu = None;
        let theme = self.theme.clone();
        let input = cx.new(|cx| TextInput::new(cx, "Search commands or shortcuts...", theme).compact(true));
        cx.subscribe_in(&input, window, |this, _, event: &TextInputEvent, window, cx| match event {
            TextInputEvent::Changed(val) => {
                if let Some(ActiveModal::Keymaps(km)) = &mut this.active_modal {
                    km.query = val.clone();
                    cx.notify();
                }
            }
            TextInputEvent::Cancel => {
                this.close_modal(window, cx);
            }
            _ => {}
        })
        .detach();
        let focus = input.read(cx).focus_handle.clone();
        self.active_modal = Some(ActiveModal::Keymaps(KeymapsState::new(input)));
        window.focus(&focus, cx);
        cx.notify();
    }

    pub(crate) fn keymaps_toggle_mod(
        &mut self,
        secondary: bool,
        alt: bool,
        shift: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(ActiveModal::Keymaps(km)) = &mut self.active_modal {
            if secondary {
                km.mod_secondary = !km.mod_secondary;
            }
            if alt {
                km.mod_alt = !km.mod_alt;
            }
            if shift {
                km.mod_shift = !km.mod_shift;
            }
            cx.notify();
        }
    }

    pub(crate) fn keymaps_select_key(&mut self, key: Option<String>, cx: &mut Context<Self>) {
        if let Some(ActiveModal::Keymaps(km)) = &mut self.active_modal {
            km.selected_key = if km.selected_key == key { None } else { key };
            cx.notify();
        }
    }

    pub(crate) fn keymaps_set_category(&mut self, cat: KeymapCategoryFilter, cx: &mut Context<Self>) {
        if let Some(ActiveModal::Keymaps(km)) = &mut self.active_modal {
            km.category = cat;
            cx.notify();
        }
    }

    pub(crate) fn keymaps_toggle_record(
        &mut self,
        cmd_id: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ActiveModal::Keymaps(km)) = &mut self.active_modal {
            if km.recording_command == Some(cmd_id) {
                km.recording_command = None;
            } else {
                km.recording_command = Some(cmd_id);
                window.focus(&self.focus_handle, cx);
            }
            cx.notify();
        }
    }

    pub(crate) fn keymaps_set_binding(
        &mut self,
        cmd_id: &'static str,
        binding: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ActiveModal::Keymaps(km)) = &mut self.active_modal {
            km.recording_command = None;
        }
        let default_key = keymaps::all_commands().iter().find(|c| c.id == cmd_id).map(|c| c.default_key);
        if default_key == Some(binding.as_str()) {
            self.config.keymaps.remove(cmd_id);
        } else {
            self.config.keymaps.insert(cmd_id.to_string(), binding);
        }
        self.persist_config();
        let overrides = self.config.keymaps.clone();
        keymaps::reload_key_bindings(cx, &overrides);
        let _ = window;
        cx.notify();
    }

    pub(crate) fn keymaps_reset_one(
        &mut self,
        cmd_id: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.config.keymaps.remove(cmd_id);
        self.persist_config();
        let overrides = self.config.keymaps.clone();
        keymaps::reload_key_bindings(cx, &overrides);
        let _ = window;
        cx.notify();
    }

    pub(crate) fn keymaps_reset_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.config.keymaps.clear();
        self.persist_config();
        let overrides = self.config.keymaps.clone();
        keymaps::reload_key_bindings(cx, &overrides);
        let _ = window;
        self.show_message("Keymaps reset to defaults", false, cx);
        cx.notify();
    }

    pub(crate) fn close_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.active_modal = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(crate) fn update_config(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut AppConfig),
    ) {
        f(&mut self.config);
        apply_config_to_theme(&mut self.theme, &self.config, self.system_appearance);
        self.persist_config();
        let count = self.document.buffer().line_count();
        let top = self.list_state.logical_scroll_top();
        self.list_state.reset(count);
        self.list_state.scroll_to(top);
        window.invalidate_character_coordinates();
        cx.notify();
    }

    pub(crate) fn reset_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.update_config(window, cx, |c| *c = AppConfig::default());
        self.show_message("Settings reset to defaults", false, cx);
    }

    pub(crate) fn persist_config(&self) {
        if cfg!(test) {
            return;
        }
        let _ = self.config.save_default();
    }

    fn copy(&mut self, _: &Copy, _window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if let Some(text) = self.selected_text() {
            self.write_clipboard(text, cx);
        }
    }

    fn write_clipboard(&self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        cx.write_to_primary(ClipboardItem::new_string(text));
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if let Some(text) = self.selected_text() {
            self.write_clipboard(text, cx);
            self.replace_selection("", EditKind::Delete, window, cx);
        }
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.perf.mark("paste");
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.insert_text(&text, window, cx);
        }
    }

    fn paste_primary(&mut self, _: &PastePrimary, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if let Some(text) = cx.read_from_primary().and_then(|item| item.text()) {
            self.insert_text(&text, window, cx);
        }
    }

    fn undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.perf.mark("undo");
        let changes = self.document.undo();
        if changes.is_empty() {
            return;
        }
        for change in changes {
            self.list_state.splice(change.start..change.start + change.old, change.new);
        }
        self.marked_range = None;
        self.after_edit(window, cx);
    }

    fn redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.perf.mark("redo");
        let changes = self.document.redo();
        if changes.is_empty() {
            return;
        }
        for change in changes {
            self.list_state.splice(change.start..change.start + change.old, change.new);
        }
        self.marked_range = None;
        self.after_edit(window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let end = self.document.buffer().len();
        self.move_to(end, false, window, cx);
        self.document.select(Selection { anchor: 0, head: end });
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    // ----------------------------------------------------------------------
    // File actions
    // ----------------------------------------------------------------------

    fn new_file(&mut self, _: &NewFile, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.guard(After::New, window, cx);
    }

    fn open_file(&mut self, _: &OpenFile, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.guard(After::OpenDialog, window, cx);
    }

    fn save(&mut self, _: &Save, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.perf.mark("save");
        self.save_then(After::Nothing, window, cx);
    }

    fn save_as(&mut self, _: &SaveAs, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.save_as_then(After::Nothing, window, cx);
    }

    fn close(&mut self, _: &CloseWindow, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.guard(After::Close, window, cx);
    }

    fn quit(&mut self, _: &QuitApp, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.guard(After::Close, window, cx);
    }

    /// Called by the window when the user tries to close it.
    pub fn on_should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.autosave_enabled && self.config.editor.realtime_save {
            if self.path.is_none() && self.config.editor.restore_untitled_draft {
                let _ = save_draft(&self.draft_path, self.document.buffer().rope());
                return true;
            }
            if self.path.is_some() && self.document.is_dirty() && !self.saving {
                self.begin_save_inner(None, false, After::Close, true, window, cx);
                return false;
            }
        }
        if !self.document.is_dirty() && !self.saving {
            return true;
        }
        self.guard(After::Close, window, cx);
        false
    }

    fn on_drop_paths(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = paths.paths().first().cloned() {
            self.guard(After::Open(path), window, cx);
        }
    }

    // ----------------------------------------------------------------------
    // Mouse
    // ----------------------------------------------------------------------

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_modal.is_some() || self.open_menu.is_some() {
            return;
        }
        if self.dragging_split && event.pressed_button.is_some() {
            let width = window.viewport_size().width.as_f32().max(1.0);
            let ratio = (event.position.x.as_f32() / width).clamp(0.25, 0.75);
            self.split_left = event.position.x;
            self.config.appearance.split_ratio = ratio;
            cx.notify();
        }
    }

    fn on_mouse_up(&mut self, _event: &MouseUpEvent, _window: &mut Window, _cx: &mut Context<Self>) {
        if self.dragging_split {
            self.dragging_split = false;
            self.persist_config();
        }
    }
}

fn caret_point(
    layout: &WrappedLine,
    index: usize,
    line_height: Pixels,
    prefer_downstream: bool,
) -> Option<Point<Pixels>> {
    if prefer_downstream {
        let mut row = 0;
        for boundary in layout.wrap_boundaries() {
            row += 1;
            let run = &layout.runs()[boundary.run_ix];
            if run.glyphs[boundary.glyph_ix].index == index {
                return Some(point(px(0.), line_height * row as f32));
            }
        }
    }
    layout.position_for_index(index, line_height)
}

fn utf16_to_byte(text: &str, offset: usize) -> usize {
    let mut utf16 = 0;
    for (ix, ch) in text.char_indices() {
        if utf16 >= offset {
            return ix;
        }
        utf16 += ch.len_utf16();
    }
    text.len()
}

impl Focusable for Editor {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.zed_editor.focus_handle(cx)
    }
}

impl EntityInputHandler for Editor {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let buffer = self.document.buffer();
        let start = buffer.from_utf16(range_utf16.start);
        let end = buffer.from_utf16(range_utf16.end).max(start);
        *adjusted_range = Some(buffer.to_utf16(start)..buffer.to_utf16(end));
        Some(buffer.slice(start..end).into_owned())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let selection = self.document.selection();
        let buffer = self.document.buffer();
        let range = selection.range();
        Some(UTF16Selection {
            range: buffer.to_utf16(range.start)..buffer.to_utf16(range.end),
            reversed: selection.anchor > selection.head,
        })
    }

    fn marked_text_range(&self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_range.as_ref().map(|range| {
            let buffer = self.document.buffer();
            buffer.to_utf16(range.start)..buffer.to_utf16(range.end)
        })
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.marked_range.take().is_some() {
            self.sync_reveal();
            window.notify_text_input_changed(&self.focus_handle);
            cx.notify();
        }
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.perf.mark("type");
        let composing = self.marked_range.is_some() || range_utf16.is_some();
        if !composing
            && let Some(outcome) = commands::try_auto_pair_type(&mut self.document, text, &self.config.editor)
        {
            match outcome {
                commands::AutoPairOutcome::Edited(change) => self.apply_line_change(change, window, cx),
                commands::AutoPairOutcome::Moved(pos) => self.move_to(pos, false, window, cx),
            }
            return;
        }
        let range = match &range_utf16 {
            Some(range) => {
                let buffer = self.document.buffer();
                buffer.from_utf16(range.start)..buffer.from_utf16(range.end)
            }
            None => self.marked_range.clone().unwrap_or_else(|| self.document.selection().range()),
        };
        self.marked_range = None;
        let kind = if composing { EditKind::Compose } else { EditKind::Type };
        self.replace_range(range, text, kind, window, cx);
        if composing {
            self.document.seal_undo();
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.perf.mark("compose");
        let range = match &range_utf16 {
            Some(range) => {
                let buffer = self.document.buffer();
                buffer.from_utf16(range.start)..buffer.from_utf16(range.end)
            }
            None => self.marked_range.clone().unwrap_or_else(|| self.document.selection().range()),
        };
        let caret_in_text = new_selected_range_utf16
            .map(|selected| utf16_to_byte(new_text, selected.end))
            .unwrap_or(new_text.len());
        let caret = Selection::caret(range.start + caret_in_text);
        let change = self.document.edit_at(range.clone(), new_text, caret, EditKind::Compose, Instant::now());
        self.marked_range = (!new_text.is_empty()).then(|| range.start..range.start + new_text.len());
        self.apply_line_change(change, window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _element_bounds: Bounds<Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let offset = self.document.buffer().from_utf16(range_utf16.start);
        self.caret_bounds(offset, window)
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let hit = self.hit_test(position);
        Some(self.document.buffer().to_utf16(hit.offset))
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selection = {
            let buffer = self.document.buffer();
            Selection {
                anchor: buffer.from_utf16(range_utf16.start),
                head: buffer.from_utf16(range_utf16.end),
            }
        };
        self.goal_x = None;
        self.prefer_downstream = false;
        self.move_selection(selection, window, cx);
    }

    fn text_length_utf16(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        Some(self.document.buffer().len_utf16())
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.log_perf(window);

        let theme = self.theme.clone();
        self.layouts.borrow_mut().clear();

        let show_outline = self.config.appearance.show_outline;
        let show_preview = self.config.appearance.show_preview;
        let headings = typaper_core::outline::extract_headings(&self.document);
        let caret_line = self.document.buffer().line_of(self.document.selection().head);
        let split = self.config.appearance.split_ratio.clamp(0.25, 0.75);
        let window_w = window.viewport_size().width;
        self.split_left = window_w * split;

        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(theme.mono_family.clone())
            .text_size(theme.font_size)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::backspace_word))
            .on_action(cx.listener(Self::delete_word))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::document_start))
            .on_action(cx.listener(Self::document_end))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::select_home))
            .on_action(cx.listener(Self::select_end))
            .on_action(cx.listener(Self::select_document_start))
            .on_action(cx.listener(Self::select_document_end))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::page_up))
            .on_action(cx.listener(Self::page_down))
            .on_action(cx.listener(Self::select_page_up))
            .on_action(cx.listener(Self::select_page_down))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::format_document))
            .on_action(cx.listener(Self::tab))
            .on_action(cx.listener(Self::shift_tab))
            .on_action(cx.listener(Self::bold))
            .on_action(cx.listener(Self::italic))
            .on_action(cx.listener(Self::strikethrough))
            .on_action(cx.listener(Self::inline_code))
            .on_action(cx.listener(Self::insert_link))
            .on_action(cx.listener(Self::heading_0))
            .on_action(cx.listener(Self::heading_1))
            .on_action(cx.listener(Self::heading_2))
            .on_action(cx.listener(Self::heading_3))
            .on_action(cx.listener(Self::heading_4))
            .on_action(cx.listener(Self::heading_5))
            .on_action(cx.listener(Self::heading_6))
            .on_action(cx.listener(Self::toggle_line_numbers))
            .on_action(cx.listener(Self::toggle_outline))
            .on_action(cx.listener(Self::toggle_preview))
            .on_action(cx.listener(Self::zoom_in))
            .on_action(cx.listener(Self::zoom_out))
            .on_action(cx.listener(Self::zoom_reset))
            .on_action(cx.listener(Self::cycle_theme))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::paste_primary))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::new_file))
            .on_action(cx.listener(Self::open_file))
            .on_action(cx.listener(Self::open_find_action))
            .on_action(cx.listener(Self::open_find_replace_action))
            .on_action(cx.listener(Self::open_palette_action))
            .on_action(cx.listener(Self::open_settings))
            .on_action(cx.listener(Self::open_keymaps_action))
            .on_action(cx.listener(Self::save))
            .on_action(cx.listener(Self::save_as))
            .on_action(cx.listener(Self::close))
            .on_action(cx.listener(Self::quit))
            .on_drop::<ExternalPaths>(cx.listener(Self::on_drop_paths))
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                if let Some(ActiveModal::Keymaps(km)) = &mut this.active_modal
                    && let Some(cmd_id) = km.recording_command
                {
                    cx.stop_propagation();
                    if event.keystroke.key == "escape" {
                        km.recording_command = None;
                        cx.notify();
                        return;
                    }
                    if let Some(binding) = keymaps::keystroke_to_binding(&event.keystroke, cx) {
                        this.keymaps_set_binding(cmd_id, binding, window, cx);
                    }
                    return;
                }
                if event.keystroke.key == "escape" && this.open_menu.is_some() {
                    cx.stop_propagation();
                    this.open_menu = None;
                    cx.notify();
                    return;
                }
                if event.keystroke.key == "escape" && this.active_modal.is_some() {
                    cx.stop_propagation();
                    this.close_modal(window, cx);
                    return;
                }
                if event.keystroke.key == "escape" && this.find.is_some() {
                    cx.stop_propagation();
                    this.close_find(window, cx);
                }
            }))
            .child(render_menu_bar(self, cx))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .flex()
                    .when(show_outline, |this| {
                        this.child(render_outline_panel(self, &headings, caret_line, cx))
                    })
                    .child(
                        div()
                            .relative()
                            .when(show_preview, |this| this.w(self.split_left))
                            .when(!show_preview, |this| this.flex_1())
                            .min_h(px(0.))
                            .h_full()
                            .child(div().size_full().flex().child(self.zed_editor.clone()))
                            .when_some(self.find.as_ref(), |this, find| {
                                this.child(render_find_bar(self, find, cx))
                            }),
                    )
                    .when(show_preview, |this| {
                        this.child(
                            div()
                                .id("split-handle")
                                .w(px(5.))
                                .h_full()
                                .bg(theme.border)
                                .cursor(CursorStyle::ResizeLeftRight)
                                .hover(|s| s.bg(theme.accent))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.dragging_split = true;
                                        cx.notify();
                                    }),
                                )
                                .on_mouse_move(cx.listener(Self::on_mouse_move))
                                .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .h_full()
                                .border_l_1()
                                .border_color(theme.border)
                                .child(render_preview_pane(self, &self.preview, self.compiling, cx)),
                        )
                    }),
            )
            .when(show_outline, |this| this.child(render_breadcrumb_bar(self, &headings, caret_line, cx)))
            .when_some(self.message.as_ref(), |this, message| {
                this.child(
                    div()
                        .absolute()
                        .bottom(px(20.))
                        .left(px(0.))
                        .right(px(0.))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .px(px(14.))
                                .py(px(6.))
                                .rounded_md()
                                .bg(if message.error { theme.error_bg } else { theme.toast_bg })
                                .text_color(if message.error { theme.error_text } else { theme.toast_text })
                                .text_size(px(13.))
                                .child(message.text.clone()),
                        ),
                )
            })
            .when_some(self.open_menu, |this, kind| this.child(render_menu_dropdown(self, kind, cx)))
            .when_some(self.active_modal.as_ref(), |this, modal| match modal {
                ActiveModal::Palette(pal) => {
                    this.child(render_palette_modal(self, pal, window, cx).into_any_element())
                }
                ActiveModal::Settings(tab) => {
                    this.child(render_settings_modal(self, *tab, window, cx).into_any_element())
                }
                ActiveModal::Keymaps(km) => {
                    this.child(render_keymaps_modal(self, km, window, cx).into_any_element())
                }
                ActiveModal::About => this.child(render_about_modal(self, cx).into_any_element()),
            })
    }
}

fn apply_config_to_theme(theme: &mut Theme, config: &AppConfig, system: WindowAppearance) {
    if std::env::var_os("TYPAPER_THEME").is_none() {
        let mode = match config.appearance.theme {
            ThemeMode::System => ThemeOverride::System,
            ThemeMode::Light => ThemeOverride::Light,
            ThemeMode::Dark => ThemeOverride::Dark,
        };
        theme.set_override(mode, system);
    }
    theme.font_size = px(config.appearance.font_size.clamp(12., 28.));
    theme.line_height = px(config.appearance.line_height.clamp(18., 48.));
}
