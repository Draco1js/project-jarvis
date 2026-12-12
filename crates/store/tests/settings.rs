use std::ffi::OsString;
use std::path::PathBuf;

use jarvis_store::settings::{ActionSettings, FILE_NAME, Settings};

#[test]
fn default_settings_use_the_system_browser_and_five_bangs() {
    let s = Settings::default();
    assert_eq!(s.city, None);
    assert_eq!(s.notes_dir, None);
    assert_eq!(s.actions.browser, None);
    let bangs = s.actions.to_bangs();
    let pairs: Vec<_> = bangs
        .iter()
        .map(|b| (b.name.as_str(), b.bang.as_str()))
        .collect();
    assert_eq!(
        pairs,
        [
            ("YouTube", "yt"),
            ("Reddit", "r"),
            ("GitHub", "gh"),
            ("Amazon", "a"),
            ("Wikipedia", "w")
        ]
    );
}

#[test]
fn saved_settings_load_back_unchanged_and_create_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("a/b");
    let mut s = Settings {
        city: Some("Pune".into()),
        notes_dir: Some(PathBuf::from("/notes")),
        ..Default::default()
    };
    s.actions.browser = Some("brave".into());
    s.actions.bangs.pop();

    s.save(&folder).unwrap();

    assert!(
        std::fs::read_to_string(folder.join(FILE_NAME))
            .unwrap()
            .contains('\n')
    );
    assert_eq!(Settings::load(&folder), s);
}

#[test]
fn a_missing_file_gives_the_defaults_and_writes_them_for_editing() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(Settings::load(dir.path()), Settings::default());
    assert!(dir.path().join(FILE_NAME).exists());
}

#[test]
fn bad_json_gives_the_defaults_and_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    std::fs::write(&path, "{ not json").unwrap();

    assert_eq!(Settings::load(dir.path()), Settings::default());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
}

#[test]
fn a_file_with_wrong_types_gives_the_defaults() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(FILE_NAME), r#"{"city": 12}"#).unwrap();
    assert_eq!(Settings::load(dir.path()), Settings::default());
}

#[test]
fn missing_fields_keep_their_defaults() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join(FILE_NAME),
        r#"{"city": "Oslo", "actions": {"browser": "firefox"}}"#,
    )
    .unwrap();

    let s = Settings::load(dir.path());

    assert_eq!(s.city.as_deref(), Some("Oslo"));
    assert_eq!(s.actions.browser.as_deref(), Some("firefox"));
    assert_eq!(s.actions.bangs, ActionSettings::default().bangs);
}

#[test]
fn an_old_actions_file_is_moved_into_the_settings_not_lost() {
    let dir = tempfile::tempdir().unwrap();
    let old = r#"{"browser": "brave", "bangs": [{"name": "Crates", "bang": "crates"}]}"#;
    std::fs::write(dir.path().join("actions.json"), old).unwrap();

    let s = Settings::load(dir.path());

    assert_eq!(s.actions.browser.as_deref(), Some("brave"));
    assert_eq!(s.actions.bangs.len(), 1);
    assert_eq!(s.actions.bangs[0].bang, "crates");
    // It is now in the new file, and the old one is kept under another name.
    assert_eq!(Settings::load(dir.path()), s);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("actions.json.old")).unwrap(),
        old
    );
    assert!(!dir.path().join("actions.json").exists());
}

#[test]
fn an_old_actions_file_that_is_bad_is_left_where_it_is() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("actions.json"), "{ nope").unwrap();

    assert_eq!(Settings::load(dir.path()), Settings::default());
    assert!(dir.path().join("actions.json").exists());
}

#[test]
fn an_existing_settings_file_wins_over_an_old_actions_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("actions.json"), r#"{"browser": "brave"}"#).unwrap();
    std::fs::write(
        dir.path().join(FILE_NAME),
        r#"{"actions": {"browser": "firefox"}}"#,
    )
    .unwrap();

    let s = Settings::load(dir.path());

    assert_eq!(s.actions.browser.as_deref(), Some("firefox"));
    assert!(dir.path().join("actions.json").exists());
}

#[test]
fn environment_values_override_the_file_when_not_empty() {
    let file = Settings {
        city: Some("Pune".into()),
        notes_dir: Some(PathBuf::from("/from-file")),
        ..Default::default()
    };

    let overridden = file
        .clone()
        .with_overrides(Some("Oslo".into()), Some(OsString::from("/from-env")));
    assert_eq!(overridden.city.as_deref(), Some("Oslo"));
    assert_eq!(overridden.notes_dir, Some(PathBuf::from("/from-env")));

    let empty = file
        .clone()
        .with_overrides(Some("  ".into()), Some(OsString::new()));
    assert_eq!(empty, file);
    assert_eq!(file.clone().with_overrides(None, None), file);
}
