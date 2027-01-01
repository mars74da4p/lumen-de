//! `lumen-launcher` — application launcher for the Lumen desktop shell.
//!
//! Phase 3: a Windows 10-style Start menu on `Layer::Overlay` with exclusive
//! keyboard focus. It searches `.desktop` applications from the XDG data directories
//! (fuzzy or substring, localized names, visibility rules), shows an
//! alphabetical app list and a grid of pinned/favorite tiles, launches the
//! chosen entry with `Exec` field-code expansion, and closes with Escape, a
//! click outside the panel, or after launching. `--dmenu` provides a simple
//! line-oriented picker for scripts and menus.

mod app;
mod backdrop;
mod catalog;
mod history;
mod icons;
mod instance;
mod search;
mod tiles;

use std::env;
use std::io::{self, BufRead};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Mutex;

use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use lumen_common::{LumenPaths, VERSION};

use crate::app::Launcher;

const APP_ID: &str = "lumen-launcher";

fn main() -> ExitCode {
    if env::args().skip(1).any(|arg| arg == "--backdrop") {
        return backdrop::run();
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("[lumen-launcher] {err}");
            ExitCode::FAILURE
        }
    }
}

enum Invocation {
    Run {
        config_path: PathBuf,
        query: Option<String>,
        dmenu: bool,
    },
    CheckConfig {
        config_path: PathBuf,
    },
    Exit,
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let paths = LumenPaths::from_env();
    let invocation = parse_args(env::args().skip(1), paths.config_file())?;
    let (config_path, query, dmenu) = match invocation {
        Invocation::Run {
            config_path,
            query,
            dmenu,
        } => (config_path, query, dmenu),
        Invocation::CheckConfig { config_path } => {
            lumen_config::load(&config_path)?;
            println!("config ok: {}", config_path.display());
            return Ok(());
        }
        Invocation::Exit => return Ok(()),
    };

    let config = lumen_config::load_or_default(&config_path);
    let dmenu_lines = if dmenu {
        let mut lines = Vec::new();
        for line in io::stdin().lock().lines() {
            let line = line?;
            if !line.is_empty() {
                lines.push(line);
            }
        }
        Some(lines)
    } else {
        None
    };
    if !dmenu && instance::notify_existing() {
        return Ok(());
    }
    let single_instance = Mutex::new(if dmenu {
        None
    } else {
        match instance::listen() {
            Ok((guard, events)) => Some((guard, events)),
            Err(err) => {
                eprintln!("[lumen-launcher] single-instance socket unavailable: {err}");
                None
            }
        }
    });
    let initial_query = query.unwrap_or_default();
    let layer_settings = layer_settings(&config);
    let boot_config = config.clone();
    let boot_path = config_path.clone();

    iced_layershell::application(
        move || {
            Launcher::boot(
                &boot_config,
                &boot_path,
                initial_query.clone(),
                dmenu_lines.clone(),
                single_instance
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .take(),
            )
        },
        APP_ID,
        Launcher::update,
        Launcher::view,
    )
    .style(
        |_state: &Launcher, _theme: &iced::Theme| iced::theme::Style {
            background_color: iced::Color::from_rgb8(0x24, 0x24, 0x24),
            text_color: iced::Color::WHITE,
        },
    )
    .subscription(Launcher::subscription)
    .settings(Settings {
        id: Some(APP_ID.to_string()),
        layer_settings,
        default_text_size: 14.into(),
        ..Settings::default()
    })
    .run()?;
    Ok(())
}

/// Builds the Windows 10 Start layer-shell settings: a panel anchored flush
/// above the taskbar at the left edge, on the overlay layer with exclusive
/// keyboard focus. Click-outside dismissal is handled by a transparent
/// companion surface created by the launcher.
#[must_use]
pub fn layer_settings(config: &lumen_config::Config) -> LayerShellSettings {
    LayerShellSettings {
        anchor: Anchor::Bottom | Anchor::Left,
        layer: Layer::Overlay,
        exclusive_zone: -1,
        size: Some((
            app::PANEL_WIDTH as u32,
            if config.ui.animations {
                app::PANEL_START_HEIGHT as u32
            } else {
                app::PANEL_HEIGHT as u32
            },
        )),
        margin: (
            0,
            0,
            app::bottom_inset(config).round() as i32,
            app::PANEL_MARGIN.round() as i32,
        ),
        keyboard_interactivity: KeyboardInteractivity::Exclusive,
        start_mode: StartMode::Active,
        events_transparent: false,
    }
}

fn parse_args<I>(args: I, default_config: PathBuf) -> Result<Invocation, String>
where
    I: IntoIterator<Item = String>,
{
    let mut config_path = default_config;
    let mut query = None;
    let mut dmenu = false;
    let mut check_config = false;
    let mut args = args.into_iter();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("lumen-launcher {VERSION}");
                return Ok(Invocation::Exit);
            }
            "--help" | "-h" => {
                print_help();
                return Ok(Invocation::Exit);
            }
            "--check-config" => check_config = true,
            "--dmenu" => dmenu = true,
            "--query" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--query requires a value".to_string())?;
                query = Some(value);
            }
            "--config" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--config requires a path".to_string())?;
                config_path = PathBuf::from(value);
            }
            other => return Err(format!("unknown argument: {other} (try --help)")),
        }
    }

    if config_path.is_relative() {
        if let Ok(cwd) = env::current_dir() {
            config_path = cwd.join(config_path);
        }
    }

    if check_config {
        Ok(Invocation::CheckConfig { config_path })
    } else {
        Ok(Invocation::Run {
            config_path,
            query,
            dmenu,
        })
    }
}

fn print_help() {
    println!(
        "lumen-launcher {VERSION} — application launcher for Lumen\n\
         \n\
         USAGE:\n  lumen-launcher [OPTIONS]\n\
         \n\
         OPTIONS:\n\
         \x20 --query <TEXT>     Open with the search field prefilled\n\
         \x20 --dmenu            Read candidate lines from stdin and print the selection\n\
         \x20 --config <PATH>    Use a custom config file instead of the XDG default\n\
         \x20 --check-config     Validate the config and exit\n\
         \x20 -V, --version      Print version and exit\n\
         \x20 -h, --help         Print this help and exit\n\
         \n\
         KEYS:\n\
         \x20 Type to search, ↑/↓ select, Enter launch, Esc close"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_settings_are_bottom_left_panel_with_exclusive_keyboard() {
        let settings = layer_settings(&lumen_config::Config::default());
        assert_eq!(settings.anchor, Anchor::Bottom | Anchor::Left);
        assert_eq!(settings.layer, Layer::Overlay);
        assert_eq!(settings.exclusive_zone, -1);
        assert_eq!(
            settings.size,
            Some((app::PANEL_WIDTH as u32, app::PANEL_START_HEIGHT as u32))
        );
        assert_eq!(settings.margin, (0, 0, 40, 0));
        assert_eq!(
            settings.keyboard_interactivity,
            KeyboardInteractivity::Exclusive
        );
        assert!(!settings.events_transparent);
        assert!(matches!(settings.start_mode, StartMode::Active));
    }

    #[test]
    fn layer_settings_ignore_panel_position() {
        let mut config = lumen_config::Config::default();
        config.panel.position = lumen_config::PanelPosition::Top;
        let settings = layer_settings(&config);
        assert_eq!(settings.margin, (0, 0, 0, 0));
    }

    #[test]
    fn parses_query_config_and_dmenu() {
        let invocation = parse_args(
            [
                "--query".to_string(),
                "fire fox".to_string(),
                "--dmenu".to_string(),
                "--config".to_string(),
                "/tmp/lumen-test.toml".to_string(),
            ],
            PathBuf::from("/default/config.toml"),
        )
        .expect("arguments should parse");
        match invocation {
            Invocation::Run {
                config_path,
                query,
                dmenu,
            } => {
                assert_eq!(config_path, PathBuf::from("/tmp/lumen-test.toml"));
                assert_eq!(query.as_deref(), Some("fire fox"));
                assert!(dmenu);
            }
            _ => panic!("expected Run"),
        }
    }

    #[test]
    fn check_config_and_errors() {
        let invocation = parse_args(
            ["--check-config".to_string()],
            PathBuf::from("/tmp/lumen-config.toml"),
        )
        .expect("check-config should parse");
        assert!(matches!(invocation, Invocation::CheckConfig { .. }));

        assert!(parse_args(["--query".to_string()], PathBuf::from("x")).is_err());
        assert!(parse_args(["--config".to_string()], PathBuf::from("x")).is_err());
        assert!(parse_args(["--bogus".to_string()], PathBuf::from("x")).is_err());
    }
}
