use std::fs::{self, File, FileTimes};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use jarvis_tools::files::{newest_file, open_recent};

/// Create `name` in `dir`, modified `age_secs` ago.
fn touch(dir: &Path, name: &str, age_secs: u64) {
    let file = File::create(dir.join(name)).unwrap();
    let when = SystemTime::now() - Duration::from_secs(age_secs);
    file.set_times(FileTimes::new().set_modified(when)).unwrap();
}

#[test]
fn newest_file_skips_partial_downloads_hidden_files_and_folders() {
    let dir = tempfile::tempdir().unwrap();
    touch(dir.path(), "report.pdf", 1000);
    for (i, name) in [
        "movie.mp4.crdownload",
        "a.part",
        "b.TMP",
        "c.download",
        "d.opdownload",
        ".hidden.txt",
    ]
    .iter()
    .enumerate()
    {
        touch(dir.path(), name, i as u64);
    }
    fs::create_dir(dir.path().join("newer-folder")).unwrap();

    assert_eq!(newest_file(dir.path()), Some(dir.path().join("report.pdf")));
}

#[test]
fn newest_file_is_none_when_only_partial_files_exist() {
    let dir = tempfile::tempdir().unwrap();
    touch(dir.path(), "x.crdownload", 0);
    assert_eq!(newest_file(dir.path()), None);
}

fn open_in(dir: &Path) -> (Result<String, String>, Vec<PathBuf>) {
    let mut opened = Vec::new();
    let result = open_recent(dir, &mut |p| {
        opened.push(p.to_path_buf());
        Ok(())
    });
    (result, opened)
}

#[test]
fn a_program_or_script_is_never_opened_its_folder_is() {
    for name in [
        "setup.exe",
        "run.BAT",
        "install.sh",
        "thing.AppImage",
        "x.ps1",
    ] {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "old.txt", 100);
        touch(dir.path(), name, 0);

        let (result, opened) = open_in(dir.path());

        assert_eq!(opened, vec![dir.path().to_path_buf()], "{name}");
        assert!(result.unwrap().contains("is a program"), "{name}");
    }
}

#[test]
fn a_document_is_opened_itself() {
    let dir = tempfile::tempdir().unwrap();
    touch(dir.path(), "old.txt", 100);
    touch(dir.path(), "new.pdf", 0);

    let (result, opened) = open_in(dir.path());

    assert_eq!(opened, vec![dir.path().join("new.pdf")]);
    assert_eq!(result.unwrap(), "opened new.pdf");
}

#[test]
fn an_empty_folder_is_an_error_and_opens_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (result, opened) = open_in(dir.path());
    assert!(result.is_err());
    assert!(opened.is_empty());
}
