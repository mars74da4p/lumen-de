//! Config and directory watchers for the desktop icon service.
//!
//! Each watcher runs on a dedicated OS thread with inotify through `notify`
//! and debounces bursty editor/file events before posting a message to the
//! layershellev event loop.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use layershellev::calloop::channel::Sender;
use lumen_common::motion::FRAME_INTERVAL;
use notify::event::{Event, EventKind};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use signal_hook::consts::SIGUSR1;
use signal_hook::iterator::Signals;

use crate::UserMessage;

/// Wakes the desktop animation ticker only while a transition is on screen.
#[derive(Debug, Default)]
pub struct AnimationWake {
    requested: Mutex<bool>,
    ready: Condvar,
}

impl AnimationWake {
    /// Updates whether frames are needed and wakes the ticker on a start.
    pub fn set(&self, requested: bool) {
        let mut flag = self
            .requested
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if *flag == requested {
            return;
        }
        *flag = requested;
        if requested {
            self.ready.notify_all();
        }
    }

    fn wait(&self) {
        let mut flag = self
            .requested
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        while !*flag {
            flag = self
                .ready
                .wait(flag)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }

    fn requested(&self) -> bool {
        *self
            .requested
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Spawns a thread that posts animation frames at roughly 60 fps only while
/// `wake` is requested. At rest the thread sleeps on a condition variable.
pub fn spawn_animation_ticker(sender: Sender<UserMessage>, wake: Arc<AnimationWake>) {
    thread::spawn(move || {
        loop {
            wake.wait();
            thread::sleep(FRAME_INTERVAL);
            if wake.requested() && sender.send(UserMessage::AnimationTick).is_err() {
                return;
            }
        }
    });
}

const DEBOUNCE: Duration = Duration::from_millis(150);
const RECHECK: Duration = Duration::from_millis(250);

/// Watches the config file (and its directory) and posts `ConfigChanged`.
pub fn spawn_config_watcher(config_path: PathBuf, sender: Sender<UserMessage>) {
    thread::spawn(move || {
        let config_dir = config_path.parent().map(Path::to_path_buf);
        let (event_tx, event_rx) = mpsc::channel::<()>();
        let mut watcher: Option<RecommendedWatcher> = None;
        let mut watched: Option<PathBuf> = None;

        loop {
            let target = match &config_dir {
                Some(dir) if dir.is_dir() => Some(dir.clone()),
                Some(dir) => nearest_existing_ancestor(dir),
                None => None,
            };
            if target != watched {
                watcher = None;
                watched = target.clone();
                if let Some(target) = target {
                    match build_watcher(&target, event_tx.clone(), {
                        let config_path = config_path.clone();
                        let config_dir = config_dir.clone();
                        move |event| {
                            is_relevant_config_event(event, &config_path, config_dir.as_deref())
                        }
                    }) {
                        Ok(new_watcher) => watcher = Some(new_watcher),
                        Err(err) => {
                            eprintln!(
                                "[lumen-desktop] failed to watch {}: {err}",
                                target.display()
                            );
                        }
                    }
                }
            }
            let _keep_alive = watcher.as_ref();
            if !wait_and_post(&event_rx, &sender, UserMessage::ConfigChanged) {
                return;
            }
        }
    });
}

/// Watches the desktop directory and posts `DesktopChanged`.
pub fn spawn_dir_watcher(dir: PathBuf, sender: Sender<UserMessage>) {
    thread::spawn(move || {
        let (event_tx, event_rx) = mpsc::channel::<()>();
        let mut watcher: Option<RecommendedWatcher> = None;
        let mut watched: Option<PathBuf> = None;

        loop {
            let direct = dir.is_dir();
            let target = if direct {
                Some(dir.clone())
            } else {
                nearest_existing_ancestor(&dir)
            };
            if target != watched || watcher.is_none() {
                watcher = None;
                watched = target.clone();
                if let Some(target) = target {
                    match build_watcher(&target, event_tx.clone(), {
                        let dir = dir.clone();
                        move |event| is_relevant_dir_event(event, &dir, direct)
                    }) {
                        Ok(new_watcher) => watcher = Some(new_watcher),
                        Err(err) => {
                            eprintln!(
                                "[lumen-desktop] failed to watch {}: {err}",
                                target.display()
                            );
                        }
                    }
                }
            }
            let _keep_alive = watcher.as_ref();
            if !wait_and_post(&event_rx, &sender, UserMessage::DesktopChanged) {
                return;
            }
        }
    });
}

/// Posts `ReloadSignal` on every `SIGUSR1`.
pub fn spawn_signal_watcher(sender: Sender<UserMessage>) {
    thread::spawn(move || {
        let mut signals = match Signals::new([SIGUSR1]) {
            Ok(signals) => signals,
            Err(err) => {
                eprintln!("[lumen-desktop] failed to install SIGUSR1 handler: {err}");
                return;
            }
        };
        for _ in signals.forever() {
            if sender.send(UserMessage::Signal).is_err() {
                break;
            }
        }
    });
}

fn wait_and_post(
    event_rx: &mpsc::Receiver<()>,
    sender: &Sender<UserMessage>,
    message: UserMessage,
) -> bool {
    match event_rx.recv_timeout(RECHECK) {
        Ok(()) => {
            loop {
                match event_rx.recv_timeout(DEBOUNCE) {
                    Ok(()) => continue,
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return false,
                }
            }
            sender.send(message).is_ok()
        }
        Err(RecvTimeoutError::Timeout) => true,
        Err(RecvTimeoutError::Disconnected) => false,
    }
}

fn build_watcher<F>(
    target: &Path,
    event_tx: mpsc::Sender<()>,
    relevant: F,
) -> notify::Result<RecommendedWatcher>
where
    F: Fn(&Event) -> bool + Send + 'static,
{
    let mut watcher =
        notify::recommended_watcher(move |result: notify::Result<Event>| match result {
            Ok(event) => {
                if relevant(&event) {
                    let _ = event_tx.send(());
                }
            }
            Err(err) => eprintln!("[lumen-desktop] watcher error: {err}"),
        })?;
    watcher.watch(target, RecursiveMode::NonRecursive)?;
    Ok(watcher)
}

fn is_relevant_config_event(event: &Event, config_path: &Path, config_dir: Option<&Path>) -> bool {
    if matches!(event.kind, EventKind::Access(_)) {
        return false;
    }
    event.paths.is_empty()
        || event
            .paths
            .iter()
            .any(|path| path == config_path || config_dir.is_some_and(|dir| path == dir))
}

fn is_relevant_dir_event(event: &Event, dir: &Path, direct: bool) -> bool {
    if matches!(event.kind, EventKind::Access(_)) {
        return false;
    }
    if event.paths.is_empty() {
        return true;
    }
    if direct {
        event
            .paths
            .iter()
            .any(|path| path == dir || path.parent() == Some(dir))
    } else {
        event.paths.iter().any(|path| path == dir)
    }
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
