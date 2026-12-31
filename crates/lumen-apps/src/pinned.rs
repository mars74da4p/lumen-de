//! Persistent list of applications pinned to the panel's task area.
//!
//! The list lives in `pinned.toml` next to the active `config.toml`, so a
//! custom `--config` keeps its own pinned state. Both the task context menu
//! and the future desktop-icon drag-and-drop flow use this store.

use std::fs;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// A pinned application entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinnedApp {
    /// Wayland `app_id` reported by windows of this application.
    pub app_id: String,
    /// Matching `.desktop` file id (stem), when one was found at pin time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop_id: Option<String>,
    /// Application name from the desktop entry, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl PinnedApp {
    /// Creates a pinned entry, rejecting empty application ids.
    #[must_use]
    pub fn new(app_id: &str, desktop_id: Option<String>, name: Option<String>) -> Option<Self> {
        let app_id = app_id.trim();
        if app_id.is_empty() {
            return None;
        }
        Some(Self {
            app_id: app_id.to_string(),
            desktop_id: desktop_id.filter(|id| !id.trim().is_empty()),
            name: name.filter(|name| !name.trim().is_empty()),
        })
    }

    /// Case-insensitive `app_id` match used to group windows under a pin.
    #[must_use]
    pub fn matches(&self, app_id: &str) -> bool {
        !self.app_id.is_empty() && self.app_id.eq_ignore_ascii_case(app_id.trim())
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PinnedFile {
    #[serde(default)]
    pinned: Vec<PinnedApp>,
}

/// Pinned applications loaded from disk, with atomic persistence.
#[derive(Debug)]
pub struct PinnedStore {
    path: PathBuf,
    apps: Vec<PinnedApp>,
}

impl PinnedStore {
    /// Loads the pinned list; a missing file is an empty list, while parse or
    /// read errors are logged and also yield an empty list.
    #[must_use]
    pub fn load(path: PathBuf) -> Self {
        let apps = match fs::read_to_string(&path) {
            Ok(text) => match toml::from_str::<PinnedFile>(&text) {
                Ok(file) => normalize(file.pinned),
                Err(err) => {
                    eprintln!(
                        "[lumen-panel] failed to parse {}: {err}; starting with no pinned apps",
                        path.display()
                    );
                    Vec::new()
                }
            },
            Err(err) if err.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(err) => {
                eprintln!(
                    "[lumen-panel] failed to read {}: {err}; starting with no pinned apps",
                    path.display()
                );
                Vec::new()
            }
        };
        Self { path, apps }
    }

    /// Path of the backing `pinned.toml`.
    #[must_use]
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Pinned applications in panel order.
    #[must_use]
    pub fn apps(&self) -> &[PinnedApp] {
        &self.apps
    }

    /// Looks up a pinned entry by `app_id` (case-insensitive).
    #[must_use]
    pub fn get(&self, app_id: &str) -> Option<&PinnedApp> {
        self.apps.iter().find(|app| app.matches(app_id))
    }

    /// Returns whether `app_id` is already pinned.
    #[must_use]
    pub fn is_pinned(&self, app_id: &str) -> bool {
        self.get(app_id).is_some()
    }

    /// Adds an application to the end of the pinned list.
    #[must_use]
    pub fn pin(&mut self, app: PinnedApp) -> bool {
        if app.app_id.trim().is_empty() || self.is_pinned(&app.app_id) {
            return false;
        }
        self.apps.push(app);
        true
    }

    /// Removes a pinned application by `app_id`.
    #[must_use]
    pub fn unpin(&mut self, app_id: &str) -> bool {
        let before = self.apps.len();
        self.apps.retain(|app| !app.matches(app_id));
        self.apps.len() != before
    }

    /// Moves a pinned application to `index` (clamped to the list bounds).
    /// Returns `true` when the order changed.
    pub fn move_app(&mut self, app_id: &str, index: usize) -> bool {
        let Some(from) = self.apps.iter().position(|app| app.matches(app_id)) else {
            return false;
        };
        if self.apps.len() < 2 {
            return false;
        }
        let to = index.min(self.apps.len() - 1);
        if from == to {
            return false;
        }
        let app = self.apps.remove(from);
        self.apps.insert(to, app);
        true
    }

    /// Writes the pinned list atomically next to the config file.
    pub fn save(&self) -> Result<(), String> {
        let file = PinnedFile {
            pinned: self.apps.clone(),
        };
        let body = toml::to_string_pretty(&file).map_err(|err| err.to_string())?;
        let text = format!("# Lumen pinned taskbar applications.\n{body}");
        if let Some(parent) = self
            .path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent).map_err(|err| format!("{}: {err}", parent.display()))?;
        }
        let file_name = self
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("pinned.toml");
        let tmp = self.path.with_file_name(format!(".{file_name}.tmp"));
        fs::write(&tmp, text).map_err(|err| format!("{}: {err}", tmp.display()))?;
        fs::rename(&tmp, &self.path).map_err(|err| {
            let _ = fs::remove_file(&tmp);
            format!("{}: {err}", self.path.display())
        })
    }
}

fn normalize(apps: Vec<PinnedApp>) -> Vec<PinnedApp> {
    let mut result: Vec<PinnedApp> = Vec::new();
    for app in apps {
        let Some(app) = PinnedApp::new(&app.app_id, app.desktop_id, app.name) else {
            continue;
        };
        if !result.iter().any(|existing| existing.matches(&app.app_id)) {
            result.push(app);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_and_unpin_are_case_insensitive() {
        let mut store = PinnedStore {
            path: PathBuf::from("/tmp/unused-pinned.toml"),
            apps: Vec::new(),
        };
        let app = PinnedApp::new(
            "qterminal",
            Some("qterminal".to_string()),
            Some("QTerminal".to_string()),
        )
        .expect("qterminal is a valid app id");
        assert!(store.pin(app.clone()));
        assert!(!store.pin(app));
        assert!(store.is_pinned("QTerminal"));
        assert_eq!(store.apps().len(), 1);

        assert!(store.unpin("QTERMINAL"));
        assert!(!store.unpin("qterminal"));
        assert!(store.apps().is_empty());
    }

    #[test]
    fn rejects_empty_app_ids_and_deduplicates() {
        assert!(PinnedApp::new("  ", None, None).is_none());
        let apps = normalize(vec![
            PinnedApp {
                app_id: "firefox".to_string(),
                desktop_id: Some("firefox".to_string()),
                name: None,
            },
            PinnedApp {
                app_id: "Firefox".to_string(),
                desktop_id: None,
                name: None,
            },
            PinnedApp {
                app_id: String::new(),
                desktop_id: None,
                name: None,
            },
        ]);
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].app_id, "firefox");
    }

    #[test]
    fn toml_roundtrip_and_missing_file() {
        let parsed: PinnedFile = toml::from_str(
            "[[pinned]]\napp_id = \"qterminal\"\ndesktop_id = \"qterminal\"\nname = \"QTerminal\"\n\
             \n[[pinned]]\napp_id = \"firefox\"\n",
        )
        .expect("valid pinned file");
        assert_eq!(parsed.pinned.len(), 2);
        assert_eq!(parsed.pinned[0].app_id, "qterminal");
        assert_eq!(parsed.pinned[1].desktop_id, None);

        let mut app = PinnedApp::new("qterminal", None, None).expect("valid app");
        assert_eq!(app.app_id, "qterminal");
        app.desktop_id = Some("qterminal".to_string());
        let text = toml::to_string_pretty(&PinnedFile { pinned: vec![app] }).expect("serialize");
        let reparsed: PinnedFile = toml::from_str(&text).expect("deserialize");
        assert_eq!(reparsed.pinned.len(), 1);
        assert_eq!(reparsed.pinned[0].desktop_id.as_deref(), Some("qterminal"));

        let missing = PinnedStore::load(PathBuf::from("/tmp/lumen-pinned-does-not-exist.toml"));
        assert!(missing.apps().is_empty());
    }

    #[test]
    fn move_app_reorders_and_clamps_index() {
        let mut store = PinnedStore {
            path: PathBuf::from("/tmp/unused-pinned.toml"),
            apps: vec![
                PinnedApp::new("a", None, None).expect("a"),
                PinnedApp::new("b", None, None).expect("b"),
                PinnedApp::new("c", None, None).expect("c"),
            ],
        };
        assert!(store.move_app("a", 2));
        let ids: Vec<&str> = store.apps().iter().map(|app| app.app_id.as_str()).collect();
        assert_eq!(ids, ["b", "c", "a"]);
        assert!(store.move_app("c", 0));
        let ids: Vec<&str> = store.apps().iter().map(|app| app.app_id.as_str()).collect();
        assert_eq!(ids, ["c", "b", "a"]);
        assert!(!store.move_app("c", 0));
        assert!(!store.move_app("missing", 1));
        assert!(store.move_app("c", 99));
        let ids: Vec<&str> = store.apps().iter().map(|app| app.app_id.as_str()).collect();
        assert_eq!(ids, ["b", "a", "c"]);
    }

    #[test]
    fn saves_and_reloads_pinned_list() {
        let dir = std::env::temp_dir().join(format!("lumen-pinned-test-{}", std::process::id()));
        let path = dir.join("pinned.toml");
        let _ = fs::remove_dir_all(&dir);

        let mut store = PinnedStore::load(path.clone());
        assert!(
            store.pin(PinnedApp::new("qterminal", Some("qterminal".to_string()), None).unwrap())
        );
        store.save().expect("save pinned list");

        let mut reloaded = PinnedStore::load(path);
        assert_eq!(reloaded.apps().len(), 1);
        assert!(reloaded.is_pinned("qterminal"));
        assert!(reloaded.unpin("qterminal"));
        reloaded.save().expect("save empty list");
        let empty = PinnedStore::load(reloaded.path().to_path_buf());
        assert!(empty.apps().is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
