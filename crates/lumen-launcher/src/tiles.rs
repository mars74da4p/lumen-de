//! Persistent tile layout for the Start menu.
//!
//! Tiles live in `launcher-tiles.toml` next to `pinned.toml` and
//! `launcher-history.toml`. Each record is one grid cell: a single desktop id
//! is a regular tile, while several ids form a folder with an optional name.
//! When the file is missing or empty the launcher falls back to the automatic
//! pinned/favorite/recent order.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// One tile cell as stored on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TileRecord {
    /// Desktop file ids contained in the cell, in grid order.
    #[serde(default)]
    pub apps: Vec<String>,
    /// Folder name; empty for anonymous folders and single tiles.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
}

impl TileRecord {
    /// Returns `true` when the cell groups two or more applications.
    #[must_use]
    pub fn is_folder(&self) -> bool {
        self.apps.len() > 1
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct TilesFile {
    #[serde(default)]
    tile: Vec<TileRecord>,
}

/// Persistent tile layout with atomic saves.
#[derive(Debug)]
pub struct TileStore {
    path: PathBuf,
    /// `None` when no custom layout has been saved yet.
    records: Option<Vec<TileRecord>>,
}

impl TileStore {
    /// Loads `launcher-tiles.toml`; a missing file keeps the automatic layout.
    #[must_use]
    pub fn load(path: PathBuf) -> Self {
        let records = match fs::read_to_string(&path) {
            Ok(text) => match toml::from_str::<TilesFile>(&text) {
                Ok(file) => {
                    let mut records = normalize(file.tile);
                    if records.is_empty() {
                        None
                    } else {
                        Some(std::mem::take(&mut records))
                    }
                }
                Err(err) => {
                    eprintln!(
                        "[lumen-launcher] failed to parse {}: {err}; using automatic tiles",
                        path.display()
                    );
                    None
                }
            },
            Err(err) if err.kind() == io::ErrorKind::NotFound => None,
            Err(err) => {
                eprintln!(
                    "[lumen-launcher] failed to read {}: {err}; using automatic tiles",
                    path.display()
                );
                None
            }
        };
        Self { path, records }
    }

    /// Path of the backing file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Saved custom records, or `None` for the automatic layout.
    #[must_use]
    pub fn records(&self) -> Option<&[TileRecord]> {
        self.records.as_deref()
    }

    /// Removes the saved layout, returning the launcher to automatic tiles.
    pub fn reset(&mut self) -> Result<(), String> {
        self.records = None;
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!("{}: {err}", self.path.display())),
        }
    }

    /// Writes the records atomically next to the config file.
    pub fn save(&mut self, records: Vec<TileRecord>) -> Result<(), String> {
        let file = TilesFile {
            tile: records.clone(),
        };
        let body = toml::to_string_pretty(&file).map_err(|err| err.to_string())?;
        let text = format!("# Lumen launcher tiles and folders.\n{body}");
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
            .unwrap_or("launcher-tiles.toml");
        let tmp = self.path.with_file_name(format!(".{file_name}.tmp"));
        fs::write(&tmp, text).map_err(|err| format!("{}: {err}", tmp.display()))?;
        fs::rename(&tmp, &self.path).map_err(|err| {
            let _ = fs::remove_file(&tmp);
            format!("{}: {err}", self.path.display())
        })?;
        self.records = Some(records);
        Ok(())
    }
}

fn normalize(records: Vec<TileRecord>) -> Vec<TileRecord> {
    let mut result = Vec::new();
    for record in records {
        let mut apps = Vec::new();
        for id in record.apps {
            let id = id.trim();
            if !id.is_empty()
                && !apps
                    .iter()
                    .any(|known: &String| known.eq_ignore_ascii_case(id))
            {
                apps.push(id.to_string());
            }
        }
        if apps.is_empty() {
            continue;
        }
        result.push(TileRecord {
            apps,
            name: record.name.trim().to_string(),
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_keeps_automatic_layout() {
        let store = TileStore::load(PathBuf::from(
            "/tmp/lumen-launcher-tiles-does-not-exist.toml",
        ));
        assert!(store.records().is_none());
    }

    #[test]
    fn saves_and_reloads_folders_and_singles() {
        let dir = std::env::temp_dir().join(format!("lumen-tiles-test-{}", std::process::id()));
        let path = dir.join("launcher-tiles.toml");
        let _ = fs::remove_dir_all(&dir);

        let mut store = TileStore::load(path.clone());
        let records = vec![
            TileRecord {
                apps: vec!["firefox".to_string()],
                name: String::new(),
            },
            TileRecord {
                apps: vec![
                    "qterminal".to_string(),
                    "htop".to_string(),
                    "qterminal".to_string(),
                ],
                name: "Система".to_string(),
            },
        ];
        store.save(records).expect("save tiles");

        let reloaded = TileStore::load(path);
        let records = reloaded.records().expect("custom records");
        assert_eq!(records.len(), 2);
        assert!(!records[0].is_folder());
        assert!(records[1].is_folder());
        assert_eq!(records[1].apps, ["qterminal", "htop"]);
        assert_eq!(records[1].name, "Система");

        let text = fs::read_to_string(reloaded.path()).expect("read tiles");
        assert!(text.contains("[[tile]]"));
        assert!(text.contains("name = \"Система\""));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reset_removes_saved_layout() {
        let dir = std::env::temp_dir().join(format!("lumen-tiles-reset-{}", std::process::id()));
        let path = dir.join("launcher-tiles.toml");
        let _ = fs::remove_dir_all(&dir);

        let mut store = TileStore::load(path.clone());
        store
            .save(vec![TileRecord {
                apps: vec!["firefox".to_string()],
                name: String::new(),
            }])
            .expect("save tiles");
        assert!(path.exists());
        store.reset().expect("reset tiles");
        assert!(!path.exists());
        assert!(store.records().is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_records_are_dropped_during_normalization() {
        let records = normalize(vec![
            TileRecord::default(),
            TileRecord {
                apps: vec!["  ".to_string()],
                name: "empty".to_string(),
            },
            TileRecord {
                apps: vec!["firefox".to_string()],
                name: "  ".to_string(),
            },
        ]);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].apps, ["firefox"]);
        assert!(records[0].name.is_empty());
    }
}
