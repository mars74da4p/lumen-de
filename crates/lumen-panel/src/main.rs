//! `lumen-panel` — layer-shell panel for the Lumen desktop shell.
//!
//! Phase 1 POC: a bottom (or top) anchored bar with a menu button and a
//! minute-aligned clock. Configuration is read from
//! `${XDG_CONFIG_HOME:-~/.config}/lumen/config.toml` and hot-reloaded.

mod app;
mod app_icons;
mod clock;
mod desktop;
mod icons;
mod logo;
mod pinned;
mod status;
mod tasks;
mod watch;
mod workspaces;

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use iced_layershell::reexport::KeyboardInteractivity;
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use lumen_common::{LumenPaths, VERSION};
use lumen_config::Config;

use crate::app::{Panel, anchor_for};

const APP_ID: &str = "lumen-panel";

fn main() -> ExitCode {
    let started = Instant::now();
    match run(started) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("[lumen-panel] {err}");
            ExitCode::FAILURE
        }
    }
}

enum Invocation {
    Run { config_path: PathBuf },
    CheckConfig { config_path: PathBuf },
    Exit,
}

fn run(started: Instant) -> Result<(), Box<dyn std::error::Error>> {
    let paths = LumenPaths::from_env();
    let invocation = parse_args(env::args().skip(1), paths.config_file())?;
    let config_path = match invocation {
        Invocation::Run { config_path } => config_path,
        Invocation::CheckConfig { config_path } => {
            lumen_config::load(&config_path)?;
            println!("config ok: {}", config_path.display());
            return Ok(());
        }
        Invocation::Exit => return Ok(()),
    };

    let config = lumen_config::load_or_default(&config_path);
    // The panel has no text input; skip the clipboard worker thread.
    iced_layershell::disable_clipboard();

    let layer_settings = layer_settings(&config);
    let boot_config = config.clone();
    let boot_path = config_path.clone();

    iced_layershell::daemon(
        move || Panel::new(boot_config.clone(), boot_path.clone(), started),
        APP_ID,
        Panel::update,
        Panel::view,
    )
    .style(|state: &Panel, _theme: &iced::Theme| iced::theme::Style {
        background_color: app::to_color(state.config().panel.background),
        text_color: app::to_color(state.config().panel.foreground),
    })
    .subscription(Panel::subscription)
    .settings(Settings {
        id: Some(APP_ID.to_string()),
        layer_settings,
        default_text_size: 14.into(),
        ..Settings::default()
    })
    .run()?;

    Ok(())
}

/// Builds layer-shell settings for the current config (shared with tests).
#[must_use]
pub fn layer_settings(config: &Config) -> LayerShellSettings {
    let panel = &config.panel;
    let height = panel.height.max(1);
    let margin = panel.margin.max(0);
    LayerShellSettings {
        anchor: anchor_for(panel.position),
        exclusive_zone: height as i32,
        size: Some((0, height)),
        margin: (margin, margin, margin, margin),
        keyboard_interactivity: KeyboardInteractivity::None,
        // One panel surface per output, including outputs connected later.
        start_mode: StartMode::AllScreens,
        ..LayerShellSettings::default()
    }
}

fn parse_args<I>(args: I, default_config: PathBuf) -> Result<Invocation, String>
where
    I: IntoIterator<Item = String>,
{
    let mut config_path = default_config;
    let mut check_config = false;
    let mut args = args.into_iter();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("lumen-panel {VERSION}");
                return Ok(Invocation::Exit);
            }
            "--help" | "-h" => {
                print_help();
                return Ok(Invocation::Exit);
            }
            "--check-config" => check_config = true,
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
        Ok(Invocation::Run { config_path })
    }
}

fn print_help() {
    println!(
        "lumen-panel {VERSION} — layer-shell panel for Lumen\n\
         \n\
         USAGE:\n  lumen-panel [OPTIONS]\n\
         \n\
         OPTIONS:\n\
         \x20 --config <PATH>   Use a custom config file instead of the XDG default\n\
         \x20 --check-config    Validate the config and exit\n\
         \x20 -V, --version     Print version and exit\n\
         \x20 -h, --help        Print this help and exit\n\
         \n\
         SIGNALS:\n\
         \x20 SIGUSR1            Reload the configuration file"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_layershell::reexport::Anchor;
    use lumen_config::PanelPosition;

    #[test]
    fn default_layer_settings_fill_bottom_edge() {
        let settings = layer_settings(&Config::default());
        assert_eq!(
            settings.anchor,
            Anchor::Bottom | Anchor::Left | Anchor::Right
        );
        assert_eq!(settings.size, Some((0, 40)));
        assert_eq!(settings.exclusive_zone, 40);
        assert_eq!(settings.margin, (0, 0, 0, 0));
        assert_eq!(settings.keyboard_interactivity, KeyboardInteractivity::None);
        assert_eq!(settings.start_mode, StartMode::AllScreens);
    }

    #[test]
    fn layer_settings_follow_config() {
        let mut config = Config::default();
        config.panel.position = PanelPosition::Top;
        config.panel.height = 40;
        config.panel.margin = 4;
        let settings = layer_settings(&config);
        assert_eq!(settings.anchor, Anchor::Top | Anchor::Left | Anchor::Right);
        assert_eq!(settings.size, Some((0, 40)));
        assert_eq!(settings.exclusive_zone, 40);
        assert_eq!(settings.margin, (4, 4, 4, 4));
    }

    #[test]
    fn parses_cli_flags() {
        let default = PathBuf::from("/tmp/lumen/config.toml");
        assert!(matches!(
            parse_args(["--check-config".to_string()], default.clone()),
            Ok(Invocation::CheckConfig { .. })
        ));
        let parsed = parse_args(
            ["--config".to_string(), "/tmp/custom.toml".to_string()],
            default,
        );
        match parsed {
            Ok(Invocation::Run { config_path }) => {
                assert_eq!(config_path, PathBuf::from("/tmp/custom.toml"));
            }
            _ => panic!("expected run invocation"),
        }
        assert!(parse_args(["--bogus".to_string()], PathBuf::from("x")).is_err());
        assert!(matches!(
            parse_args(["--version".to_string()], PathBuf::from("x")),
            Ok(Invocation::Exit)
        ));
    }
}
