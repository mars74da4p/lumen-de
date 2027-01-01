//! `lumen-session` — session supervisor for the Lumen desktop shell.
//!
//! Starts `lumen-panel`, `lumen-wallpaper` and `lumen-desktop`, logs to
//! `${XDG_STATE_HOME:-~/.local/state}/lumen/session.log`, restarts each
//! component with exponential backoff if it exits, and stops all children on
//! SIGTERM/SIGINT. The full session manager (D-Bus activation, systemd)
//! lands in Phase 6.

mod instance;
mod log;
mod supervisor;

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use lumen_common::{LumenPaths, VERSION};
use signal_hook::consts::{SIGINT, SIGTERM};

use crate::supervisor::{Component, SupervisorConfig, find_binary};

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

    let lock_path = paths.state_dir.join("session.lock");
    let _session_lock = match instance::SessionLock::acquire(&lock_path)? {
        Some(lock) => lock,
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
    let mut wallpaper = find_binary("lumen-wallpaper");
    let mut desktop = find_binary("lumen-desktop");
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
            "--wallpaper" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--wallpaper requires a path".to_string())?;
                wallpaper = PathBuf::from(value);
            }
            "--desktop" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--desktop requires a path".to_string())?;
                desktop = PathBuf::from(value);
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

    let components = vec![
        Component {
            name: "panel",
            binary: panel,
            optional: false,
        },
        Component {
            name: "wallpaper",
            binary: wallpaper,
            optional: true,
        },
        Component {
            name: "desktop",
            binary: desktop,
            optional: true,
        },
    ];
    Ok(Some(SupervisorConfig {
        components,
        log_path,
    }))
}

fn print_help() {
    println!(
        "lumen-session {VERSION} — session supervisor for Lumen\n\
         \n\
         USAGE:\n  lumen-session [OPTIONS]\n\
         \n\
         OPTIONS:\n\
         \x20 --panel <PATH>      Panel binary to supervise (default: sibling or PATH)\n\
         \x20 --wallpaper <PATH>  Wallpaper service binary (optional)\n\
         \x20 --desktop <PATH>    Desktop icons service binary (optional)\n\
         \x20 --log <PATH>        Log file (default: ~/.local/state/lumen/session.log)\n\
         \x20 -V, --version       Print version and exit\n\
         \x20 -h, --help          Print this help and exit"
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
        assert_eq!(config.components[0].name, "panel");
        assert_eq!(config.components[0].binary, Path::new("/tmp/panel"));
        assert!(!config.components[0].optional);
        let names: Vec<&str> = config.components.iter().map(|c| c.name).collect();
        assert_eq!(names, ["panel", "wallpaper", "desktop"]);
        assert_eq!(config.log_path, Path::new("/tmp/session.log"));
    }

    #[test]
    fn parses_wallpaper_and_desktop_overrides() {
        let paths = LumenPaths::from_env();
        let config = parse_args(
            [
                "--wallpaper".to_string(),
                "/tmp/wallpaper".to_string(),
                "--desktop".to_string(),
                "/tmp/desktop".to_string(),
            ],
            &paths,
        )
        .expect("args should parse")
        .expect("should run");
        assert_eq!(config.components[1].binary, Path::new("/tmp/wallpaper"));
        assert_eq!(config.components[2].binary, Path::new("/tmp/desktop"));
        assert!(config.components[1].optional);
        assert!(config.components[2].optional);
    }

    #[test]
    fn rejects_unknown_flag_and_missing_value() {
        let paths = LumenPaths::from_env();
        assert!(parse_args(["--nope".to_string()], &paths).is_err());
        assert!(parse_args(["--panel".to_string()], &paths).is_err());
        assert!(parse_args(["--wallpaper".to_string()], &paths).is_err());
        assert!(parse_args(["--desktop".to_string()], &paths).is_err());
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
