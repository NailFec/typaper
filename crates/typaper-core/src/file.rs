//! Loading and crash-safe saving.

use std::{
    fmt,
    fs::{self, File},
    io::{self, BufWriter, Read, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

use ropey::Rope;

const BOM: &str = "\u{feff}";

/// Identifies a version of a file on disk, to notice changes made elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    modified: Option<SystemTime>,
    len: u64,
    #[cfg(unix)]
    ino: u64,
}

impl Stamp {
    /// `None` if the file does not exist.
    pub fn read(path: &Path) -> io::Result<Option<Self>> {
        match fs::metadata(path) {
            Ok(meta) => Ok(Some(Self::of(&meta))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn of(meta: &fs::Metadata) -> Self {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            Self { modified: meta.modified().ok(), len: meta.len(), ino: meta.ino() }
        }
        #[cfg(not(unix))]
        Self { modified: meta.modified().ok(), len: meta.len() }
    }
}

#[derive(Debug)]
pub enum FileError {
    /// Opening it would damage text that is not valid UTF-8.
    NotUtf8,
    /// The file changed on disk since it was loaded or last saved.
    ChangedOnDisk,
    /// The directory containing the file no longer exists.
    ParentMissing,
    Io(io::Error),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotUtf8 => f.write_str("this file is not UTF-8 text"),
            Self::ChangedOnDisk => f.write_str("the file was changed by another program"),
            Self::ParentMissing => f.write_str("the file's folder no longer exists"),
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for FileError {}

impl From<io::Error> for FileError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub struct Loaded {
    /// The text without its byte order mark.
    pub text: Rope,
    pub bom: bool,
    pub stamp: Stamp,
}

pub fn load(path: &Path) -> Result<Loaded, FileError> {
    let mut file = File::open(path)?;
    let stamp = Stamp::of(&file.metadata()?);
    let mut bytes = Vec::with_capacity(stamp.len as usize + 1);
    file.read_to_end(&mut bytes)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| FileError::NotUtf8)?;
    let stripped = text.strip_prefix(BOM);
    Ok(Loaded { text: Rope::from_str(stripped.unwrap_or(text)), bom: stripped.is_some(), stamp })
}

/// Saves by writing a temporary file next to the target and renaming it over the
/// target, so a crash leaves either the old or the new version.
///
/// Fails with [`FileError::ChangedOnDisk`] if `expected` no longer matches the
/// file; pass `None` to overwrite regardless.
pub fn save(path: &Path, text: &Rope, bom: bool, expected: Option<Stamp>) -> Result<Stamp, FileError> {
    // Write through symlinks instead of replacing them.
    let target = match fs::canonicalize(path) {
        Ok(target) => target,
        Err(error) if error.kind() == io::ErrorKind::NotFound => dangling_target(path),
        Err(error) => return Err(error.into()),
    };
    let existing = match fs::metadata(&target) {
        Ok(meta) => Some(meta),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    if let (Some(expected), Some(meta)) = (expected, &existing)
        && Stamp::of(meta) != expected
    {
        return Err(FileError::ChangedOnDisk);
    }
    // A rename would silently replace a read-only file.
    if existing.as_ref().is_some_and(|meta| meta.permissions().readonly()) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "the file is read-only").into());
    }

    if existing.as_ref().is_some_and(must_write_in_place) {
        return write_in_place(&target, text, bom);
    }
    let dir = target.parent().filter(|dir| !dir.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut builder = tempfile::Builder::new();
    builder.prefix(".typaper-").suffix(".tmp");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // New files get the usual umask-derived mode, not the private default.
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let temp = match builder.tempfile_in(dir) {
        Ok(temp) => temp,
        // The file may be writable even though its folder is not.
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied && existing.is_some() => {
            return write_in_place(&target, text, bom);
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound && !dir.exists() => {
            return Err(FileError::ParentMissing);
        }
        Err(error) => return Err(error.into()),
    };
    write_all(temp.as_file(), text, bom)?;
    if let Some(meta) = &existing {
        temp.as_file().set_permissions(meta.permissions())?;
    }
    temp.as_file().sync_all()?;
    let file = temp.persist(&target).map_err(|error| error.error)?;
    #[cfg(unix)]
    if let Ok(dir) = File::open(dir) {
        // Makes the rename itself durable; not all filesystems support it.
        let _ = dir.sync_all();
    }
    Ok(Stamp::of(&file.metadata()?))
}

fn dangling_target(path: &Path) -> PathBuf {
    match fs::read_link(path) {
        Ok(link) if link.is_absolute() => link,
        Ok(link) => path.parent().unwrap_or(Path::new("")).join(link),
        Err(_) => path.to_path_buf(),
    }
}

/// Renaming would break hard links or change the owner of these files.
#[cfg(unix)]
fn must_write_in_place(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    if meta.nlink() > 1 {
        return true;
    }
    // A new file is owned by us, so compare against one we certainly own.
    match tempfile::tempfile().and_then(|file| file.metadata()) {
        Ok(ours) => ours.uid() != meta.uid(),
        Err(_) => false,
    }
}

#[cfg(not(unix))]
fn must_write_in_place(_: &fs::Metadata) -> bool {
    false
}

fn write_in_place(target: &Path, text: &Rope, bom: bool) -> Result<Stamp, FileError> {
    let file = fs::OpenOptions::new().write(true).truncate(true).open(target)?;
    write_all(&file, text, bom)?;
    file.sync_all()?;
    Ok(Stamp::of(&file.metadata()?))
}

fn write_all(file: &File, text: &Rope, bom: bool) -> io::Result<()> {
    let mut writer = BufWriter::with_capacity(64 * 1024, file);
    if bom {
        writer.write_all(BOM.as_bytes())?;
    }
    for chunk in text.chunks() {
        writer.write_all(chunk.as_bytes())?;
    }
    writer.flush()
}
