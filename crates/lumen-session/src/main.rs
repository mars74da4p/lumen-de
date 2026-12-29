//! `lumen-session` — session supervisor for the Lumen desktop shell.
//!
//! Phase 1 v0: starts `lumen-panel`, logs to
//! `${XDG_STATE_HOME:-~/.local/state}/lumen/session.log`, restarts the panel
//! with exponential backoff if it exits, and stops it on SIGTERM/SIGINT.
//! The full session manager (more components, D-Bus, systemd) lands in Phase 6.

mod log;
mod supervisor;

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use lumen_common::{LumenPaths, VERSION};
use signal_hook::consts::{SIGINT, SIGTERM};

use crate::supervisor::{SupervisorConfig, find_binary};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("[lumen-session] {err}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let paths = LumenPaths::from_env();
    let config = match parse_args(env::args().skip(1), &paths)? {
        Some(config) => config,
        None => return Ok(()),
    };

    let shutdown = Arc::new(AtomicBool::new(false));
    for signal in [SIGTERM, SIGINT] {
        signal_hook::flag::register(signal, Arc::clone(&shutdown))?;
    }

    supervisor::run(&config, shutdown)?;
    Ok(())
}

fn parse_args<I>(args: I, paths: &LumenPaths) -> Result<Option<SupervisorConfig>, String>
where
    I: IntoIterator<Item = String>,
{
    let mut panel = find_binary("lumen-panel");
    let mut log_path = paths.session_log();
    let mut args = args.into_iter();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("lumen-session {VERSION}");
                return Ok(None);
            }
            "--help" | "-h" => {
                print_help();
                return Ok(None);
            }
            "--panel" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--panel requires a path".to_string())?;
                panel = PathBuf::from(value);
            }
            "--log" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--log requires a path".to_string())?;
                log_path = PathBuf::from(value);
            }
            other => return Err(format!("unknown argument: {other} (try --help)")),
        }
    }

    Ok(Some(SupervisorConfig { panel, log_path }))
}

fn print_help() {
    println!(
        "lumen-session {VERSION} — session supervisor for Lumen\n\
         \n\
         USAGE:\n  lumen-session [OPTIONS]\n\
         \n\
         OPTIONS:\n\
         \x20 --panel <PATH>   Panel binary to supervise (default: sibling or PATH)\n\
         \x20 --log <PATH>     Log file (default: ~/.local/state/lumen/session.log)\n\
         \x20 -V, --version    Print version and exit\n\
         \x20 -h, --help       Print this help and exit"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn parses_panel_and_log_overrides() {
        let paths = LumenPaths::from_env();
        let config = parse_args(
            [
                "--panel".to_string(),
                "/tmp/panel".to_string(),
                "--log".to_string(),
                "/tmp/session.log".to_string(),
            ],
            &paths,
        )
        .expect("args should parse")
        .expect("should run");
        assert_eq!(config.panel, Path::new("/tmp/panel"));
        assert_eq!(config.log_path, Path::new("/tmp/session.log"));
    }

    #[test]
    fn rejects_unknown_flag_and_missing_value() {
        let paths = LumenPaths::from_env();
        assert!(parse_args(["--nope".to_string()], &paths).is_err());
        assert!(parse_args(["--panel".to_string()], &paths).is_err());
        assert!(parse_args(["--log".to_string()], &paths).is_err());
    }

    #[test]
    fn version_flag_stops_without_config() {
        let paths = LumenPaths::from_env();
        assert!(
            parse_args(["--version".to_string()], &paths)
                .unwrap()
                .is_none()
        );
    }
}
