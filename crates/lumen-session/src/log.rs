//! Append-only session log with timestamps.

use std::fs::{File, OpenOptions};
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};

use chrono::Local;

/// Writer for `~/.local/state/lumen/session.log`.
pub struct Logger {
    file: File,
    path: PathBuf,
    echo: bool,
}

impl Logger {
    /// Opens (creating if needed) the log file in append mode.
    pub fn open(path: &Path) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        Ok(Self {
            file,
            path: path.to_path_buf(),
            echo: io::stderr().is_terminal(),
        })
    }

    /// Path of the log file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes one timestamped line.
    pub fn line(&mut self, message: impl AsRef<str>) {
        let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
        let line = format!("{timestamp} [lumen-session] {}\n", message.as_ref());
        let _ = self.file.write_all(line.as_bytes());
        let _ = self.file.flush();
        if self.echo {
            eprint!("{line}");
        }
    }
}
