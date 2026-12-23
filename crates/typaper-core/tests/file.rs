use std::{fs, path::Path};

use typaper_core::{Document, EditKind, file::FileError};

fn save(doc: &mut Document, path: &Path) -> Result<(), FileError> {
    let saved = doc.save_job().run(path)?;
    doc.finish_save(saved);
    Ok(())
}

#[test]
fn saving_does_not_change_untouched_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.typ");
    for bytes in [
        "",
        "no final newline",
        "* a\n- b\n+ c\n\n\n\n",
        "crlf\r\nmixed\nlone\rcr\r\n",
        "\u{feff}# bom\r\n",
        "中文 👩‍💻 é\u{2028}x\u{85}y\u{b}z",
        "trailing  \n\ttab\n__b__ *i* _i_\n===\n",
    ] {
        fs::write(&path, bytes).unwrap();
        let mut doc = Document::load(&path).unwrap();
        save(&mut doc, &path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes.as_bytes(), "{bytes:?}");
        // An edit that is undone also leaves the file as it was.
        doc.edit(0..0, "x\n", EditKind::Other);
        assert!(doc.is_dirty());
        doc.undo();
        assert!(!doc.is_dirty());
        save(&mut doc, &path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes.as_bytes(), "{bytes:?}");
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "temporary files left behind");
}

#[test]
fn edits_during_a_save_stay_unsaved() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.typ");
    let mut doc = Document::new("");
    doc.edit(0..0, "a", EditKind::Type);
    let job = doc.save_job();
    doc.edit(1..1, "b", EditKind::Type);
    let saved = job.run(&path).unwrap();
    doc.finish_save(saved);
    assert!(doc.is_dirty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "a");
    doc.undo();
    assert!(!doc.is_dirty());
}

#[test]
fn refuses_text_that_is_not_utf8() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.typ");
    fs::write(&path, b"caf\xe9").unwrap();
    assert!(matches!(Document::load(&path), Err(FileError::NotUtf8)));
}

#[test]
fn notices_changes_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.typ");
    fs::write(&path, "old").unwrap();
    let mut doc = Document::load(&path).unwrap();
    fs::write(&path, "from elsewhere").unwrap();
    assert!(matches!(save(&mut doc, &path), Err(FileError::ChangedOnDisk)));
    assert_eq!(fs::read_to_string(&path).unwrap(), "from elsewhere");
    let saved = doc.save_job().force().run(&path).unwrap();
    doc.finish_save(saved);
    assert_eq!(fs::read_to_string(&path).unwrap(), "old");
}

#[test]
fn new_lines_use_the_files_line_ending() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.typ");
    fs::write(&path, "a\r\nb").unwrap();
    let doc = Document::load(&path).unwrap();
    assert_eq!(doc.newline(), "\r\n");
    assert_eq!(doc.normalize_newlines("x\ny\r\nz\rw"), "x\r\ny\r\nz\r\nw");
}

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

    use super::*;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn keeps_permissions_and_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let (path, link) = (dir.path().join("a.typ"), dir.path().join("link.typ"));
        fs::write(&path, "a").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        symlink("a.typ", &link).unwrap();
        let mut doc = Document::load(&link).unwrap();
        doc.edit(0..0, "b", EditKind::Type);
        save(&mut doc, &link).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!((fs::read_to_string(&path).unwrap().as_str(), mode(&path)), ("ba", 0o640));
    }

    #[test]
    fn new_files_get_the_default_mode() {
        let dir = tempfile::tempdir().unwrap();
        let (path, reference) = (dir.path().join("a.typ"), dir.path().join("ref"));
        fs::write(&reference, "").unwrap();
        save(&mut Document::new("a"), &path).unwrap();
        assert_eq!(mode(&path), mode(&reference));
    }

    #[test]
    fn keeps_hard_links() {
        let dir = tempfile::tempdir().unwrap();
        let (path, other) = (dir.path().join("a.typ"), dir.path().join("b.typ"));
        fs::write(&path, "a").unwrap();
        fs::hard_link(&path, &other).unwrap();
        let mut doc = Document::load(&path).unwrap();
        doc.edit(0..0, "b", EditKind::Type);
        save(&mut doc, &path).unwrap();
        assert_eq!(fs::read_to_string(&other).unwrap(), "ba");
        assert_eq!(fs::metadata(&path).unwrap().nlink(), 2);
    }

    #[test]
    fn respects_read_only_files_and_folders() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.typ");
        fs::write(&path, "a").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        let mut doc = Document::load(&path).unwrap();
        assert!(matches!(save(&mut doc, &path), Err(FileError::Io(_))));

        // A writable file in a read-only folder can still be saved.
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555)).unwrap();
        doc.edit(0..0, "b", EditKind::Type);
        let result = save(&mut doc, &path);
        let new_file = save(&mut Document::new("x"), &dir.path().join("new.typ"));
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
        result.unwrap();
        assert!(new_file.is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "ba");
    }

    #[test]
    fn deleted_parent_folder_returns_parent_missing() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("notes");
        fs::create_dir(&sub).unwrap();
        let path = sub.join("a.typ");
        fs::write(&path, "hello").unwrap();
        let mut doc = Document::load(&path).unwrap();
        doc.edit(5..5, " world", EditKind::Type);
        fs::remove_dir_all(&sub).unwrap();
        assert!(matches!(save(&mut doc, &path), Err(FileError::ParentMissing)));
        assert!(doc.is_dirty());
    }

    #[test]
    fn detects_same_length_atomic_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.typ");
        fs::write(&path, "aaaa").unwrap();
        let mut doc = Document::load(&path).unwrap();
        // Another program atomically replaces `a.typ` with same length in the same tick.
        let tmp = dir.path().join("other.tmp");
        fs::write(&tmp, "bbbb").unwrap();
        fs::rename(&tmp, &path).unwrap();
        doc.edit(0..0, "x", EditKind::Type);
        assert!(matches!(save(&mut doc, &path), Err(FileError::ChangedOnDisk)));
        assert_eq!(fs::read_to_string(&path).unwrap(), "bbbb");
    }
}
