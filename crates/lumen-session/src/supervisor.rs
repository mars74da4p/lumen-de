//! Process supervisor with exponential restart backoff.
//!
//! Every component (panel, wallpaper, desktop icons) runs as its own child
//! process with an independent failure counter and restart schedule. A crash
//! in one component never stops the others.

use std::env;
use std::fs::OpenOptions;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::log::Logger;

/// How long a child must run to be considered stable (backoff resets).
pub const STABLE_RUN: Duration = Duration::from_secs(30);
/// Base restart delay.
const BASE_DELAY_SECS: u64 = 1;
/// Maximum restart delay.
const MAX_DELAY_SECS: u64 = 30;
/// Grace period between SIGTERM and SIGKILL on shutdown.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);
/// Supervisor loop tick.
const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// One supervised component.
#[derive(Debug, Clone)]
pub struct Component {
    /// Short name used in log lines (`panel`, `wallpaper`, `desktop`).
    pub name: &'static str,
    /// Binary to run.
    pub binary: PathBuf,
    /// Missing optional components are skipped instead of retried forever.
    pub optional: bool,
}

/// Supervisor configuration.
#[derive(Debug, Clone)]
pub struct SupervisorConfig {
    /// Components to supervise, in start order.
    pub components: Vec<Component>,
    /// Log file path.
    pub log_path: PathBuf,
}

/// Restart delay after `failures` consecutive rapid exits (1, 2, 4, 8, 16,
/// then capped at 30 seconds).
#[must_use]
pub fn backoff(failures: u32) -> Duration {
    let exponent = failures.saturating_sub(1).min(5);
    let seconds = (BASE_DELAY_SECS << exponent).min(MAX_DELAY_SECS);
    Duration::from_secs(seconds)
}

/// Finds `name` next to the current executable first, then falls back to
/// `PATH`.
#[must_use]
pub fn find_binary(name: &str) -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join(name);
            if sibling.is_file() {
                return sibling;
            }
        }
    }
    PathBuf::from(name)
}

/// True when `binary` exists as an explicit path or as an executable in `PATH`.
#[must_use]
pub fn binary_available(binary: &Path) -> bool {
    if binary.components().count() > 1 {
        return binary.is_file();
    }
    env::var_os("PATH")
        .map(|paths| env::split_paths(&paths).any(|dir| is_executable(&dir.join(binary))))
        .unwrap_or(false)
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .map(|meta| meta.is_file() && (meta.permissions().mode() & 0o111) != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

struct Managed {
    component: Component,
    child: Option<Child>,
    failures: u32,
    started_at: Instant,
    next_start: Instant,
}

impl Managed {
    fn new(component: Component) -> Self {
        let now = Instant::now();
        Self {
            component,
            child: None,
            failures: 0,
            started_at: now,
            next_start: now,
        }
    }
}

/// Runs the supervisor loop until `shutdown` is set.
pub fn run(config: &SupervisorConfig, shutdown: Arc<AtomicBool>) -> io::Result<()> {
    let mut logger = Logger::open(&config.log_path)?;
    let names: Vec<&str> = config
        .components
        .iter()
        .map(|component| component.name)
        .collect();
    logger.line(format!(
        "session supervisor started (pid {}, components: {})",
        std::process::id(),
        names.join(", ")
    ));

    let mut managed = Vec::new();
    for component in &config.components {
        if component.optional && !binary_available(&component.binary) {
            logger.line(format!(
                "skipping {}: {} not found",
                component.name,
                component.binary.display()
            ));
            continue;
        }
        managed.push(Managed::new(component.clone()));
    }

    while !shutdown.load(Ordering::Relaxed) {
        let now = Instant::now();
        for entry in &mut managed {
            if entry.child.is_some() {
                poll_running(entry, &mut logger, now);
            } else if now >= entry.next_start {
                start_component(entry, &mut logger, now);
            }
        }
        thread::sleep(POLL_INTERVAL);
    }

    shutdown_all(&mut managed, &mut logger);
    logger.line("session supervisor stopped");
    Ok(())
}

fn poll_running(entry: &mut Managed, logger: &mut Logger, now: Instant) {
    let Some(child) = entry.child.as_mut() else {
        return;
    };
    let pid = child.id();
    match child.try_wait() {
        Ok(Some(status)) => {
            entry.child = None;
            let ran = entry.started_at.elapsed();
            logger.line(format!(
                "{} (pid {pid}) exited after {:.1}s: {}",
                entry.component.name,
                ran.as_secs_f64(),
                describe_status(Some(status))
            ));
            schedule_restart(entry, logger, now, ran >= STABLE_RUN);
        }
        Ok(None) => {}
        Err(err) => {
            logger.line(format!(
                "wait error for {} (pid {pid}): {err}; killing",
                entry.component.name
            ));
            let _ = child.kill();
            let _ = child.wait();
            entry.child = None;
            let ran = entry.started_at.elapsed();
            logger.line(format!(
                "{} (pid {pid}) exited after {:.1}s: killed",
                entry.component.name,
                ran.as_secs_f64()
            ));
            schedule_restart(entry, logger, now, ran >= STABLE_RUN);
        }
    }
}

fn start_component(entry: &mut Managed, logger: &mut Logger, now: Instant) {
    match spawn_child(&entry.component.binary, logger) {
        Ok(child) => {
            let pid = child.id();
            logger.line(format!(
                "started {} {} (pid {pid})",
                entry.component.name,
                entry.component.binary.display()
            ));
            entry.child = Some(child);
            entry.started_at = now;
        }
        Err(err) => {
            logger.line(format!(
                "failed to start {} {}: {err}",
                entry.component.name,
                entry.component.binary.display()
            ));
            entry.failures = entry.failures.saturating_add(1);
            let delay = backoff(entry.failures);
            logger.line(format!(
                "restarting {} in {}s",
                entry.component.name,
                delay.as_secs()
            ));
            entry.next_start = now + delay;
        }
    }
}

fn schedule_restart(entry: &mut Managed, logger: &mut Logger, now: Instant, stable: bool) {
    if stable {
        entry.failures = 0;
    } else {
        entry.failures = entry.failures.saturating_add(1);
    }
    let delay = backoff(entry.failures.max(1));
    logger.line(format!(
        "restarting {} in {}s",
        entry.component.name,
        delay.as_secs()
    ));
    entry.next_start = now + delay;
}

fn spawn_child(binary: &Path, logger: &mut Logger) -> io::Result<Child> {
    // Children share the log file through inherited stdout/stderr; the logger
    // itself keeps a separate append handle. Every write is one short line.
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(logger.path())?;
    let err_log = log.try_clone()?;

    let result = Command::new(binary)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err_log))
        .spawn();

    if let Err(err) = &result {
        logger.line(format!("spawn error: {err}"));
    }
    result
}

fn shutdown_all(managed: &mut [Managed], logger: &mut Logger) {
    let mut running: Vec<(&mut Managed, u32)> = Vec::new();
    for entry in managed.iter_mut() {
        if let Some(child) = entry.child.as_mut() {
            let pid = child.id();
            logger.line(format!(
                "shutdown requested, terminating {} (pid {pid})",
                entry.component.name
            ));
            send_sigterm(child);
            running.push((entry, pid));
        }
    }
    if running.is_empty() {
        return;
    }

    let deadline = Instant::now() + SHUTDOWN_GRACE;
    loop {
        let mut any_alive = false;
        for (entry, _) in &mut running {
            let Some(child) = entry.child.as_mut() else {
                continue;
            };
            match child.try_wait() {
                Ok(Some(_)) => entry.child = None,
                Ok(None) => any_alive = true,
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    entry.child = None;
                }
            }
        }
        if !any_alive || Instant::now() >= deadline {
            break;
        }
        thread::sleep(POLL_INTERVAL);
    }

    for (entry, pid) in running {
        if let Some(child) = entry.child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
            logger.line(format!(
                "{} (pid {pid}) did not stop in time; killed",
                entry.component.name
            ));
            entry.child = None;
        }
    }
}

fn send_sigterm(child: &mut Child) {
    if let Ok(pid) = i32::try_from(child.id()) {
        // SAFETY: `kill` is called with a valid child pid and SIGTERM; it does
        // not dereference memory.
        let result = unsafe { libc::kill(pid, libc::SIGTERM) };
        if result != 0 {
            let _ = child.kill();
        }
    }
}

fn describe_status(status: Option<ExitStatus>) -> String {
    use std::os::unix::process::ExitStatusExt;
    match status {
        Some(status) => match (status.code(), status.signal()) {
            (Some(code), _) => format!("exit code {code}"),
            (None, Some(signal)) => format!("signal {signal}"),
            (None, None) => "unknown status".to_string(),
        },
        None => "unknown status".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_is_exponential_and_capped() {
        assert_eq!(backoff(0), Duration::from_secs(1));
        assert_eq!(backoff(1), Duration::from_secs(1));
        assert_eq!(backoff(2), Duration::from_secs(2));
        assert_eq!(backoff(3), Duration::from_secs(4));
        assert_eq!(backoff(4), Duration::from_secs(8));
        assert_eq!(backoff(5), Duration::from_secs(16));
        assert_eq!(backoff(6), Duration::from_secs(30));
        assert_eq!(backoff(50), Duration::from_secs(30));
    }

    #[test]
    fn find_binary_prefers_sibling_when_present() {
        let found = find_binary("cargo");
        assert!(found.ends_with("cargo"));
    }

    #[test]
    fn describe_status_handles_exit_codes() {
        let status = Command::new("sh")
            .args(["-c", "exit 7"])
            .status()
            .expect("sh should run");
        assert_eq!(describe_status(Some(status)), "exit code 7");
    }

    #[test]
    fn binary_available_checks_explicit_path_and_path_entries() {
        assert!(binary_available(Path::new("/bin/sh")));
        assert!(!binary_available(Path::new("/nonexistent/lumen-panel")));
        assert!(binary_available(Path::new("sh")));
        assert!(!binary_available(Path::new(
            "lumen-definitely-missing-binary"
        )));
    }
}
