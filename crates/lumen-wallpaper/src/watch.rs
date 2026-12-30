//! Config hot-reload watcher backed by inotify (`notify` crate).
//!
//! The watcher runs on a dedicated OS thread so the UI event loop never
//! blocks. It watches the config directory when it exists and falls back to
//! the nearest existing ancestor (for example `~/.config`) when the file or
//! its directory has not been created yet.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use iced::futures::Stream;
use iced::futures::channel::mpsc as futures_mpsc;
use iced::futures::stream::unfold;
use notify::event::{Event, EventKind};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use signal_hook::consts::SIGUSR1;
use signal_hook::iterator::Signals;

const DEBOUNCE: Duration = Duration::from_millis(150);

/// Returns a stream that yields `()` after the config file (or its directory)
/// changes. Events are debounced so editors that write in several steps
/// trigger a single reload.
pub fn watch_config(config_path: PathBuf) -> impl Stream<Item = ()> {
    let (notify_tx, notify_rx) = futures_mpsc::unbounded::<()>();

    thread::spawn(move || {
        let config_dir = config_path.parent().map(Path::to_path_buf);
        let (event_tx, event_rx) = mpsc::channel::<()>();

        let mut _watcher: Option<RecommendedWatcher> = None;
        let mut watched: Option<PathBuf> = None;

        loop {
            // Keep the watcher pointed at the config dir, or at the nearest
            // existing ancestor while the dir does not exist yet.
            let target = match &config_dir {
                Some(dir) if dir.is_dir() => Some(dir.clone()),
                Some(dir) => nearest_existing_ancestor(dir),
                None => None,
            };

            if target != watched {
                _watcher = None;
                watched = target.clone();
                if let Some(target) = target {
                    match build_watcher(
                        &target,
                        &config_path,
                        config_dir.as_deref(),
                        event_tx.clone(),
                    ) {
                        Ok(new_watcher) => _watcher = Some(new_watcher),
                        Err(err) => {
                            eprintln!(
                                "[lumen-wallpaper] failed to watch {}: {err}",
                                target.display()
                            );
                        }
                    }
                }
            }

            match event_rx.recv_timeout(Duration::from_millis(250)) {
                Ok(()) => {
                    // Coalesce bursty editor saves.
                    loop {
                        match event_rx.recv_timeout(DEBOUNCE) {
                            Ok(()) => continue,
                            Err(RecvTimeoutError::Timeout) => break,
                            Err(RecvTimeoutError::Disconnected) => return,
                        }
                    }
                    if notify_tx.unbounded_send(()).is_err() {
                        return;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    // Re-check whether the config directory appeared (or
                    // disappeared) so the watch target stays correct.
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });

    unfold(notify_rx, |mut rx| async move {
        use iced::futures::StreamExt;
        rx.next().await.map(|()| ((), rx))
    })
}

/// Returns a stream that yields `()` on every `SIGUSR1` (manual reload).
pub fn reload_signals() -> impl Stream<Item = ()> {
    let (notify_tx, notify_rx) = futures_mpsc::unbounded::<()>();

    thread::spawn(move || {
        let mut signals = match Signals::new([SIGUSR1]) {
            Ok(signals) => signals,
            Err(err) => {
                eprintln!("[lumen-wallpaper] failed to install SIGUSR1 handler: {err}");
                return;
            }
        };
        for _ in signals.forever() {
            if notify_tx.unbounded_send(()).is_err() {
                break;
            }
        }
    });

    unfold(notify_rx, |mut rx| async move {
        use iced::futures::StreamExt;
        rx.next().await.map(|()| ((), rx))
    })
}

fn nearest_existing_ancestor(dir: &Path) -> Option<PathBuf> {
    let mut current = Some(dir);
    while let Some(candidate) = current {
        if candidate.is_dir() {
            return Some(candidate.to_path_buf());
        }
        current = candidate.parent();
    }
    None
}

fn build_watcher(
    target: &Path,
    config_path: &Path,
    config_dir: Option<&Path>,
    event_tx: mpsc::Sender<()>,
) -> notify::Result<RecommendedWatcher> {
    let config_path = config_path.to_path_buf();
    let config_dir = config_dir.map(Path::to_path_buf);

    let mut watcher =
        notify::recommended_watcher(move |result: notify::Result<Event>| match result {
            Ok(event) => {
                if is_relevant_event(&event, &config_path, config_dir.as_deref()) {
                    let _ = event_tx.send(());
                }
            }
            Err(err) => eprintln!("[lumen-wallpaper] config watcher error: {err}"),
        })?;

    watcher.watch(target, RecursiveMode::NonRecursive)?;
    Ok(watcher)
}

/// Returns whether a watcher event should trigger a config reload.
///
/// Reading the config triggers access events as well; reacting to those would
/// reload the config in a loop. Only changes to the config file itself, or the
/// moment its directory appears, matter.
fn is_relevant_event(event: &Event, config_path: &Path, config_dir: Option<&Path>) -> bool {
    if matches!(event.kind, EventKind::Access(_)) {
        return false;
    }
    event.paths.is_empty()
        || event
            .paths
            .iter()
            .any(|path| path == config_path || config_dir.is_some_and(|dir| path == dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{AccessKind, AccessMode, CreateKind, ModifyKind};

    fn event(kind: EventKind, path: &str) -> Event {
        Event::new(kind).add_path(PathBuf::from(path))
    }

    #[test]
    fn ignores_access_events_to_avoid_reload_loop() {
        let config = Path::new("/tmp/lumen/config.toml");
        let dir = Path::new("/tmp/lumen");
        let read = event(
            EventKind::Access(AccessKind::Close(AccessMode::Read)),
            "/tmp/lumen/config.toml",
        );
        let open = event(
            EventKind::Access(AccessKind::Open(AccessMode::Any)),
            "/tmp/lumen/config.toml",
        );
        assert!(!is_relevant_event(&read, config, Some(dir)));
        assert!(!is_relevant_event(&open, config, Some(dir)));
    }

    #[test]
    fn accepts_config_changes_and_directory_creation() {
        let config = Path::new("/tmp/lumen/config.toml");
        let dir = Path::new("/tmp/lumen");
        let modify = event(EventKind::Modify(ModifyKind::Any), "/tmp/lumen/config.toml");
        let create_dir = event(EventKind::Create(CreateKind::Folder), "/tmp/lumen");
        let other = event(EventKind::Modify(ModifyKind::Any), "/tmp/lumen/other.txt");
        assert!(is_relevant_event(&modify, config, Some(dir)));
        assert!(is_relevant_event(&create_dir, config, Some(dir)));
        assert!(!is_relevant_event(&other, config, Some(dir)));
    }
}
