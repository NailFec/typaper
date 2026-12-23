//! In-process Typst compilation and page rasterization for the live preview.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};

use gpui::RenderImage;
use image::{Frame, ImageBuffer, Rgba};
use smallvec::SmallVec;
use typst::{
    Library, LibraryExt, World, WorldExt,
    diag::{FileError, FileResult, Severity, SourceDiagnostic},
    foundations::{Bytes, Datetime, Duration},
    syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot},
    text::{Font, FontBook},
    utils::LazyHash,
};
use typst_kit::{datetime::Time, fonts::FontStore};
use typst_layout::PagedDocument;
use typst_render::{RenderOptions, render};

/// One rasterized preview page.
#[derive(Clone)]
pub struct PreviewPage {
    pub image: Arc<RenderImage>,
    pub width: f32,
    pub height: f32,
}

/// Result of compiling the current buffer.
#[derive(Clone, Default)]
pub struct CompileOutput {
    pub pages: Vec<PreviewPage>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

struct TypaperWorld {
    library: LazyHash<Library>,
    fonts: &'static FontStore,
    main: FileId,
    main_source: Source,
    root: PathBuf,
    slots: Mutex<HashMap<FileId, FileSlot>>,
    time: Time,
}

#[derive(Clone)]
enum FileSlot {
    Source(Source),
    Bytes(Bytes),
}

impl World for TypaperWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.fonts.book()
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main {
            return Ok(self.main_source.clone());
        }
        if let Some(FileSlot::Source(source)) = self.slots.lock().unwrap().get(&id) {
            return Ok(source.clone());
        }
        let path = self.resolve(id)?;
        let text = fs::read_to_string(&path).map_err(|err| file_error(id, err))?;
        let source = Source::new(id, text);
        self.slots.lock().unwrap().insert(id, FileSlot::Source(source.clone()));
        Ok(source)
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.main {
            return Ok(Bytes::from_string(self.main_source.text().to_string()));
        }
        if let Some(slot) = self.slots.lock().unwrap().get(&id) {
            return Ok(match slot {
                FileSlot::Source(source) => Bytes::from_string(source.text().to_string()),
                FileSlot::Bytes(bytes) => bytes.clone(),
            });
        }
        let path = self.resolve(id)?;
        let bytes = fs::read(&path).map_err(|err| file_error(id, err))?;
        let bytes = Bytes::new(bytes);
        self.slots.lock().unwrap().insert(id, FileSlot::Bytes(bytes.clone()));
        Ok(bytes)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        self.time.today(offset)
    }
}

impl TypaperWorld {
    fn resolve(&self, id: FileId) -> FileResult<PathBuf> {
        match id.root() {
            VirtualRoot::Project => {
                let realized = id
                    .vpath()
                    .realize(&self.root)
                    .map_err(|_| FileError::NotFound(id.vpath().get_without_slash().into()))?;
                Ok(realized)
            }
            VirtualRoot::Package(_) => Err(FileError::NotFound(id.vpath().get_without_slash().into())),
        }
    }
}

fn file_error(id: FileId, err: std::io::Error) -> FileError {
    match err.kind() {
        std::io::ErrorKind::NotFound => FileError::NotFound(id.vpath().get_without_slash().into()),
        std::io::ErrorKind::PermissionDenied => FileError::AccessDenied,
        _ => FileError::Other(Some(err.to_string().into())),
    }
}

fn font_store() -> &'static FontStore {
    static FONTS: OnceLock<FontStore> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut store = FontStore::new();
        store.extend(typst_kit::fonts::embedded());
        store.extend(typst_kit::fonts::system());
        store
    })
}

fn main_id(path: Option<&Path>) -> FileId {
    let name = path.and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("main.typ");
    let vpath = VirtualPath::new(name).unwrap_or_else(|_| VirtualPath::new("main.typ").unwrap());
    FileId::new(RootedPath::new(VirtualRoot::Project, vpath))
}

/// Compiles `source` and rasterizes every page for the preview pane.
pub fn compile_preview(source: &str, path: Option<&Path>, pixel_per_pt: f32) -> CompileOutput {
    let root = path
        .and_then(|p| p.parent())
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    let main = main_id(path);
    let world = TypaperWorld {
        library: LazyHash::new(Library::builder().build()),
        fonts: font_store(),
        main,
        main_source: Source::new(main, source.to_string()),
        root,
        slots: Mutex::new(HashMap::new()),
        time: Time::system(),
    };
    let compiled = typst::compile::<PagedDocument>(&world);
    let mut output = CompileOutput::default();
    for warning in compiled.warnings.iter() {
        output.warnings.push(format_diagnostic(&world, warning));
    }
    match compiled.output {
        Ok(document) => {
            let opts =
                RenderOptions { pixel_per_pt: (pixel_per_pt.max(1.0) as f64).into(), render_bleed: false };
            for page in document.pages() {
                let pixmap = render(page, &opts);
                let width = pixmap.width();
                let height = pixmap.height();
                match pixmap_to_page(pixmap, pixel_per_pt) {
                    Ok(page) => output.pages.push(page),
                    Err(err) => output.errors.push(err),
                }
                let _ = (width, height);
            }
            if output.pages.is_empty() {
                output.errors.push("Typst produced no pages.".into());
            }
        }
        Err(errors) => {
            for error in errors.iter() {
                output.errors.push(format_diagnostic(&world, error));
            }
        }
    }
    output
}

fn format_diagnostic(world: &TypaperWorld, diag: &SourceDiagnostic) -> String {
    let mut line = 0usize;
    let mut col = 0usize;
    if let Some(range) = world.range(diag.span)
        && let Ok(source) = world.source(diag.span.id().unwrap_or(world.main()))
    {
        if let Some(l) = source.lines().byte_to_line(range.start) {
            line = l + 1;
        }
        if let Some(c) = source.lines().byte_to_column(range.start) {
            col = c + 1;
        }
    }
    let kind = match diag.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    };
    if line > 0 {
        format!("{kind} at {line}:{col}: {}", diag.message)
    } else {
        format!("{kind}: {}", diag.message)
    }
}

fn pixmap_to_page(pixmap: tiny_skia::Pixmap, pixel_per_pt: f32) -> Result<PreviewPage, String> {
    let width = pixmap.width();
    let height = pixmap.height();
    if width == 0 || height == 0 {
        return Err("preview page has zero size".into());
    }
    let mut rgba = pixmap.take();
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a > 0 && a < 255 {
            px[0] = ((px[0] as u16 * 255) / a as u16) as u8;
            px[1] = ((px[1] as u16 * 255) / a as u16) as u8;
            px[2] = ((px[2] as u16 * 255) / a as u16) as u8;
        }
        px.swap(0, 2);
    }
    let buf = ImageBuffer::<Rgba<u8>, _>::from_raw(width, height, rgba)
        .ok_or_else(|| "invalid preview pixel buffer".to_string())?;
    let mut frames = SmallVec::new();
    frames.push(Frame::new(buf));
    let scale = pixel_per_pt.max(1.0);
    Ok(PreviewPage {
        image: Arc::new(RenderImage::new(frames)),
        width: width as f32 / scale,
        height: height as f32 / scale,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_a_simple_document() {
        let out = compile_preview("= Hello\n\nTypaper preview.\n", None, 1.0);
        assert!(out.errors.is_empty(), "{:?}", out.errors);
        assert!(!out.pages.is_empty());
    }

    #[test]
    fn reports_syntax_errors() {
        let out = compile_preview("#let x =", None, 1.0);
        assert!(!out.errors.is_empty());
    }
}
