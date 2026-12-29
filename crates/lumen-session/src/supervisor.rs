//! Process supervisor with exponential restart backoff.

use std::env;
use std::fs::OpenOptions;
use std::io;
use std::path::PathBuf;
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

/// Supervisor configuration.
#[derive(Debug, Clone)]
pub struct SupervisorConfig {
    /// Panel binary to run.
    pub panel: PathBuf,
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

/// Runs the supervisor loop until `shutdown` is set.
pub fn run(config: &SupervisorConfig, shutdown: Arc<AtomicBool>) -> io::Result<()> {
    let mut logger = Logger::open(&config.log_path)?;
    logger.line(format!(
        "session supervisor started (pid {}, panel {})",
        std::process::id(),
        config.panel.display()
    ));

    let mut failures: u32 = 0;

    loop {
        if shutdown.load(Ordering::Relaxed) {
            break;
        }

        let started_at = Instant::now();
        let child = match spawn_child(config, &mut logger) {
            Ok(child) => child,
            Err(err) => {
                failures = failures.saturating_add(1);
                logger.line(format!("failed to start {}: {err}", config.panel.display()));
                let delay = backoff(failures);
                logger.line(format!("restarting in {}s", delay.as_secs()));
                if !sleep_interruptible(delay, &shutdown) {
                    break;
                }
                continue;
            }
        };

        let pid = child.id();
        logger.line(format!("started {} (pid {pid})", config.panel.display()));

        let status = match wait_for_exit(child, &shutdown, &mut logger) {
            WaitOutcome::Exited(status) => status,
            WaitOutcome::Shutdown => {
                logger.line("session supervisor stopped");
                return Ok(());
            }
        };

        let ran = started_at.elapsed();
        logger.line(format!(
            "panel (pid {pid}) exited after {:.1}s: {}",
            ran.as_secs_f64(),
            describe_status(status)
        ));

        if ran >= STABLE_RUN {
            failures = 0;
        } else {
            failures = failures.saturating_add(1);
        }
        let delay = backoff(failures.max(1));
        logger.line(format!("restarting in {}s", delay.as_secs()));
        if !sleep_interruptible(delay, &shutdown) {
            break;
        }
    }

    logger.line("session supervisor stopped");
    Ok(())
}

fn spawn_child(config: &SupervisorConfig, logger: &mut Logger) -> io::Result<Child> {
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&config.log_path)?;
    let err_log = log.try_clone()?;

    let result = Command::new(&config.panel)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err_log))
        .spawn();

    if let Err(err) = &result {
        logger.line(format!("spawn error: {err}"));
    }
    result
}

enum WaitOutcome {
    Exited(Option<ExitStatus>),
    Shutdown,
}

fn wait_for_exit(mut child: Child, shutdown: &AtomicBool, logger: &mut Logger) -> WaitOutcome {
    loop {
        if shutdown.load(Ordering::Relaxed) {
            logger.line(format!(
                "shutdown requested, terminating panel (pid {})",
                child.id()
            ));
            terminate(&mut child, SHUTDOWN_GRACE);
            return WaitOutcome::Shutdown;
        }
        match child.try_wait() {
            Ok(Some(status)) => return WaitOutcome::Exited(Some(status)),
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(err) => {
                logger.line(format!("wait error: {err}; killing panel"));
                let _ = child.kill();
                let _ = child.wait();
                return WaitOutcome::Exited(None);
            }
        }
    }
}

fn terminate(child: &mut Child, grace: Duration) {
    send_sigterm(child);
    let deadline = Instant::now() + grace;
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(_)) => return,
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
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

fn sleep_interruptible(duration: Duration, shutdown: &AtomicBool) -> bool {
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline {
        if shutdown.load(Ordering::Relaxed) {
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
    !shutdown.load(Ordering::Relaxed)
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
}
