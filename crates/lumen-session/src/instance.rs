//! Single-instance guard for the session supervisor.
//!
//! The guard is an advisory `flock` on a lock file in the Lumen state
//! directory. The kernel releases it automatically when the supervisor exits,
//! so a stale file never blocks the next session.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::path::Path;

/// Held for the lifetime of the running session supervisor.
pub struct SessionLock {
    _file: File,
}

impl SessionLock {
    /// Tries to take the session lock at `path`.
    ///
    /// Returns `Ok(None)` when another live supervisor already holds it.
    pub fn acquire(path: &Path) -> io::Result<Option<Self>> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)?;
        // SAFETY: `file` is a valid open descriptor and `LOCK_EX | LOCK_NB`
        // only inspects or sets the advisory lock on that open file.
        let result = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if result == 0 {
            return Ok(Some(Self { _file: file }));
        }
        let err = io::Error::last_os_error();
        if err.kind() == io::ErrorKind::WouldBlock {
            Ok(None)
        } else {
            Err(err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_lock(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        std::env::temp_dir()
            .join(format!(
                "lumen-session-lock-{label}-{}-{nanos}",
                std::process::id()
            ))
            .join("session.lock")
    }

    #[test]
    fn second_acquire_is_rejected_until_first_is_dropped() {
        let path = temp_lock("double");
        let first = SessionLock::acquire(&path)
            .expect("lock file should open")
            .expect("first lock should succeed");
        assert!(
            SessionLock::acquire(&path)
                .expect("second open should work")
                .is_none(),
            "second supervisor must not start"
        );
        drop(first);
        assert!(
            SessionLock::acquire(&path)
                .expect("open after drop should work")
                .is_some(),
            "lock must be reusable after the owner exits"
        );
        let _ = fs::remove_dir_all(path.parent().expect("temp dir"));
    }
}
