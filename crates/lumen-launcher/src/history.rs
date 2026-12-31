//! Launch history used to rank frequently and recently used applications.
//!
//! History lives in `launcher-history.toml` next to the active `config.toml`
//! and stores a launch count plus the last launch time per desktop file id.
//! The ranking score is `count × 0.5^(age_days / 7)`: frequent apps rank
//! higher, while a week of inactivity halves the score.

use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Half-life of the recency decay, in seconds (7 days).
const RECENCY_HALF_LIFE_SECS: f64 = 7.0 * 24.0 * 60.0 * 60.0;

/// Current wall-clock time as Unix seconds (0 if the clock is before 1970).
#[must_use]
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HistoryEntry {
    desktop_id: String,
    #[serde(default)]
    count: u32,
    #[serde(default)]
    last_used: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct HistoryFile {
    #[serde(default)]
    entry: Vec<HistoryEntry>,
}

/// Persistent launch history with atomic saves.
#[derive(Debug)]
pub struct LaunchHistory {
    path: PathBuf,
    entries: Vec<HistoryEntry>,
}

impl LaunchHistory {
    /// Loads history from `path`. A missing file yields an empty history;
    /// unreadable or malformed files are logged and treated as empty.
    #[must_use]
    pub fn load(path: PathBuf) -> Self {
        let entries = match fs::read_to_string(&path) {
            Ok(text) => match toml::from_str::<HistoryFile>(&text) {
                Ok(file) => normalize(file.entry),
                Err(err) => {
                    eprintln!(
                        "[lumen-launcher] failed to parse {}: {err}; starting with empty history",
                        path.display()
                    );
                    Vec::new()
                }
            },
            Err(err) if err.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(err) => {
                eprintln!(
                    "[lumen-launcher] failed to read {}: {err}; starting with empty history",
                    path.display()
                );
                Vec::new()
            }
        };
        Self { path, entries }
    }

    /// Path of the backing `launcher-history.toml` (used by tests).
    #[cfg(test)]
    #[must_use]
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Records one launch of `desktop_id` at `now` (Unix seconds).
    pub fn record(&mut self, desktop_id: &str, now: u64) {
        let desktop_id = desktop_id.trim();
        if desktop_id.is_empty() {
            return;
        }
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|entry| entry.desktop_id.eq_ignore_ascii_case(desktop_id))
        {
            entry.count = entry.count.saturating_add(1);
            entry.last_used = now;
            return;
        }
        self.entries.push(HistoryEntry {
            desktop_id: desktop_id.to_string(),
            count: 1,
            last_used: now,
        });
    }

    /// Ranking score of `desktop_id` at `now`: launch count multiplied by a
    /// recency decay with a seven-day half-life.
    #[must_use]
    pub fn score(&self, desktop_id: &str, now: u64) -> f64 {
        let Some(entry) = self
            .entries
            .iter()
            .find(|entry| entry.desktop_id.eq_ignore_ascii_case(desktop_id))
        else {
            return 0.0;
        };
        if entry.count == 0 {
            return 0.0;
        }
        let age_secs = now.saturating_sub(entry.last_used) as f64;
        let decay = 0.5_f64.powf(age_secs / RECENCY_HALF_LIFE_SECS);
        f64::from(entry.count) * decay
    }

    /// Writes the history atomically next to the config file.
    pub fn save(&self) -> Result<(), String> {
        let file = HistoryFile {
            entry: self.entries.clone(),
        };
        let body = toml::to_string_pretty(&file).map_err(|err| err.to_string())?;
        let text = format!("# Lumen launcher launch history.\n{body}");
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
            .unwrap_or("launcher-history.toml");
        let tmp = self.path.with_file_name(format!(".{file_name}.tmp"));
        fs::write(&tmp, text).map_err(|err| format!("{}: {err}", tmp.display()))?;
        fs::rename(&tmp, &self.path).map_err(|err| {
            let _ = fs::remove_file(&tmp);
            format!("{}: {err}", self.path.display())
        })
    }
}

fn normalize(entries: Vec<HistoryEntry>) -> Vec<HistoryEntry> {
    let mut result: Vec<HistoryEntry> = Vec::new();
    for entry in entries {
        let desktop_id = entry.desktop_id.trim();
        if desktop_id.is_empty() {
            continue;
        }
        if let Some(existing) = result
            .iter_mut()
            .find(|existing| existing.desktop_id.eq_ignore_ascii_case(desktop_id))
        {
            existing.count = existing.count.saturating_add(entry.count);
            existing.last_used = existing.last_used.max(entry.last_used);
        } else {
            result.push(HistoryEntry {
                desktop_id: desktop_id.to_string(),
                count: entry.count,
                last_used: entry.last_used,
            });
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

    fn temp_path(label: &str) -> PathBuf {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "lumen-launcher-history-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir.join("launcher-history.toml")
    }

    #[test]
    fn records_counts_and_combines_frequency_with_recency() {
        let path = temp_path("scores");
        let mut history = LaunchHistory::load(path);
        let now = 1_000_000_000;
        history.record("frequent", now - 7 * 24 * 3600);
        history.record("frequent", now - 7 * 24 * 3600);
        history.record("frequent", now - 7 * 24 * 3600);
        history.record("recent", now);
        history.record("stale", now - 60 * 24 * 3600);

        assert!((history.score("frequent", now) - 1.5).abs() < 1e-9);
        assert!((history.score("recent", now) - 1.0).abs() < 1e-9);
        assert!(history.score("stale", now) < 0.1);
        assert_eq!(history.score("unknown", now), 0.0);

        // Recording again increments the count and refreshes the timestamp.
        history.record("Recent", now + 10);
        assert!((history.score("recent", now + 10) - 2.0).abs() < 1e-9);
        assert!(history.score("recent", now + 7 * 24 * 3600) < 2.0);
    }

    #[test]
    fn saves_and_reloads_history() {
        let path = temp_path("roundtrip");
        let mut history = LaunchHistory::load(path.clone());
        assert!(history.entries.is_empty());
        history.record("firefox", 1234);
        history.record("firefox", 2345);
        history.record("qterminal", 3456);
        history.save().expect("save history");

        let text = fs::read_to_string(&path).expect("history file exists");
        assert!(text.starts_with("# Lumen launcher launch history."));
        let reloaded = LaunchHistory::load(path.clone());
        assert!(reloaded.score("firefox", 2345) >= 2.0);
        assert!(reloaded.score("qterminal", 3456) >= 1.0);
        assert_eq!(reloaded.path(), path.as_path());

        let _ = fs::remove_dir_all(path.parent().expect("temp parent"));
    }

    #[test]
    fn malformed_history_is_ignored() {
        let path = temp_path("malformed");
        fs::create_dir_all(path.parent().expect("temp parent")).expect("mkdir");
        fs::write(&path, "not = [valid").expect("write invalid");
        let history = LaunchHistory::load(path.clone());
        assert_eq!(history.score("anything", 10), 0.0);
        let _ = fs::remove_dir_all(path.parent().expect("temp parent"));
    }

    #[test]
    fn future_timestamps_do_not_overboost() {
        let path = temp_path("future");
        let mut history = LaunchHistory::load(path);
        history.record("clock-skew", 2000);
        assert!((history.score("clock-skew", 1000) - 1.0).abs() < 1e-9);
    }
}
