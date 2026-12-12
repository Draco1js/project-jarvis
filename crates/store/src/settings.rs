//! The settings file (`settings.json` in the data folder).
//!
//! Plain JSON, versioned. A missing file gives the defaults; an unreadable or
//! invalid one gives the defaults and a logged warning. Loading never fails
//! and never overwrites a file it could not read.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use jarvis_core::Bang;
use serde::{Deserialize, Serialize};

/// The settings file name.
pub const FILE_NAME: &str = "settings.json";
/// The file the action settings used to live in on their own.
const OLD_ACTIONS_FILE: &str = "actions.json";

/// Overrides [`Settings::city`].
pub const CITY_ENV: &str = "JARVIS_CITY";
/// Overrides [`Settings::notes_dir`].
pub const NOTES_DIR_ENV: &str = "JARVIS_NOTES_DIR";

/// The version this code writes. Bump it when a field changes meaning, and
/// upgrade older files in [`Settings::load`].
const VERSION: u32 = 1;

/// A spoken site name and its bang (without `!`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BangSetting {
    pub name: String,
    pub bang: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ActionSettings {
    /// `None` is the system default browser. Otherwise a browser name
    /// ("chrome", "firefox", ...) or the path of an executable.
    pub browser: Option<String>,
    pub bangs: Vec<BangSetting>,
}

impl Default for ActionSettings {
    fn default() -> Self {
        let bang = |name: &str, bang: &str| BangSetting {
            name: name.into(),
            bang: bang.into(),
        };
        Self {
            browser: None,
            bangs: vec![
                bang("YouTube", "yt"),
                bang("Reddit", "r"),
                bang("GitHub", "gh"),
                bang("Amazon", "a"),
                bang("Wikipedia", "w"),
            ],
        }
    }
}

impl ActionSettings {
    pub fn to_bangs(&self) -> Vec<Bang> {
        self.bangs
            .iter()
            .map(|b| Bang {
                name: b.name.clone(),
                bang: b.bang.clone(),
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Version of this file's layout.
    pub version: u32,
    /// City for weather. `None` lets wttr.in guess from the IP address.
    pub city: Option<String>,
    /// Where notes are kept. `None` is `Documents/Jarvis Notes`.
    pub notes_dir: Option<PathBuf>,
    pub actions: ActionSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            city: None,
            notes_dir: None,
            actions: ActionSettings::default(),
        }
    }
}

impl Settings {
    /// The settings in `dir`. First run writes the defaults so the file can
    /// be edited; an old `actions.json` is moved into the new file (and
    /// renamed `actions.json.old`, never deleted).
    pub fn load(dir: &Path) -> Self {
        let path = dir.join(FILE_NAME);
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text, &path),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::first_run(dir),
            Err(e) => {
                log::warn!("cannot read {}: {e}; using defaults", path.display());
                Self::default()
            }
        }
    }

    fn parse(text: &str, path: &Path) -> Self {
        match serde_json::from_str::<Self>(text) {
            Ok(settings) => {
                if settings.version > VERSION {
                    log::warn!(
                        "{} is version {}, newer than this Jarvis ({VERSION}); \
                         reading what is understood",
                        path.display(),
                        settings.version
                    );
                }
                settings
            }
            Err(e) => {
                log::warn!("bad settings in {}: {e}; using defaults", path.display());
                Self::default()
            }
        }
    }

    fn first_run(dir: &Path) -> Self {
        let mut settings = Self::default();
        let old = dir.join(OLD_ACTIONS_FILE);
        let mut migrated = false;
        match std::fs::read_to_string(&old) {
            Ok(text) => match serde_json::from_str(&text) {
                Ok(actions) => {
                    settings.actions = actions;
                    migrated = true;
                }
                Err(e) => log::warn!(
                    "bad settings in {}: {e}; not carrying them over",
                    old.display()
                ),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => log::warn!("cannot read {}: {e}", old.display()),
        }
        match settings.save(dir) {
            Ok(()) if migrated => {
                let renamed = dir.join("actions.json.old");
                if let Err(e) = std::fs::rename(&old, &renamed) {
                    log::warn!("cannot rename {}: {e}", old.display());
                }
            }
            Ok(()) => {}
            Err(e) => log::warn!("cannot write {}: {e}", dir.join(FILE_NAME).display()),
        }
        settings
    }

    /// Write pretty JSON into `dir`, creating it. Written to a temporary
    /// file first so a crash cannot leave half a file.
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let temp = dir.join(format!("{FILE_NAME}.tmp"));
        std::fs::write(&temp, text)?;
        std::fs::rename(&temp, dir.join(FILE_NAME))
    }

    /// These settings with the environment variables [`CITY_ENV`] and
    /// [`NOTES_DIR_ENV`] applied on top, when set and not empty.
    pub fn with_env_overrides(self) -> Self {
        self.with_overrides(
            std::env::var(CITY_ENV).ok(),
            std::env::var_os(NOTES_DIR_ENV),
        )
    }

    /// The same with the given values applied when present and not empty.
    pub fn with_overrides(mut self, city: Option<String>, notes_dir: Option<OsString>) -> Self {
        if let Some(city) = city.filter(|c| !c.trim().is_empty()) {
            self.city = Some(city);
        }
        if let Some(dir) = notes_dir.filter(|d| !d.is_empty()) {
            self.notes_dir = Some(PathBuf::from(dir));
        }
        self
    }
}
