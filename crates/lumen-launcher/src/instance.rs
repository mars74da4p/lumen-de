//! Single-instance toggle for the launcher.
//!
//! A second `lumen-launcher` invocation (for example pressing Super again
//! while the Start menu is open) connects to the running instance's Unix
//! socket and asks it to close instead of opening a duplicate panel.

use std::env;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::thread;

/// Removes the socket file when the launcher exits.
pub struct InstanceGuard {
    path: PathBuf,
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Per-user socket path in the Wayland runtime directory.
pub fn socket_path() -> PathBuf {
    if let Some(runtime) = env::var_os("XDG_RUNTIME_DIR") {
        return PathBuf::from(runtime).join("lumen-launcher.sock");
    }
    let uid = fs::metadata("/proc/self")
        .map(|meta| meta.uid())
        .unwrap_or(0);
    env::temp_dir().join(format!("lumen-launcher-{uid}.sock"))
}

/// Notifies a running launcher that it should close. Returns `true` when an
/// instance was reached.
pub fn notify_existing() -> bool {
    let Ok(mut stream) = UnixStream::connect(socket_path()) else {
        return false;
    };
    let _ = stream.write_all(b"toggle\n");
    let _ = stream.flush();
    true
}

/// Binds the single-instance socket and returns a dismiss signal that fires
/// when another invocation tries to open the launcher.
pub fn listen() -> io::Result<(InstanceGuard, smol::channel::Receiver<()>)> {
    let path = socket_path();
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    let listener = UnixListener::bind(&path)?;
    let (sender, receiver) = smol::channel::unbounded();
    thread::spawn(move || {
        if listener.accept().is_ok() {
            let _ = sender.send_blocking(());
        }
    });
    Ok((InstanceGuard { path }, receiver))
}
