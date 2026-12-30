//! `lumen-wallpaper` — layer-shell wallpaper daemon for the Lumen shell.
//!
//! Renders the configured image (fill, fit or stretch) or a solid color on a
//! full-output background layer surface of every output. With `daemon` +
//! `StartMode::AllScreens` outputs connected later are covered automatically.
//! The config file (`[wallpaper]`) is watched for hot reload; the image is
//! opened with the `image` crate (PNG/JPEG) and if it is missing or invalid the
//! solid color stays visible and the error is logged without exiting.

mod watch;

use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use iced::widget::{container, image, space};
use iced::{Background, ContentFit, Element, Length, Subscription, Task};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;
use lumen_common::{LumenPaths, VERSION};
use lumen_config::{Config, Rgb, WallpaperMode};

const APP_ID: &str = "lumen-wallpaper";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("[lumen-wallpaper] {err}");
            ExitCode::FAILURE
        }
    }
}

enum Invocation {
    Run { config_path: PathBuf },
    CheckConfig { config_path: PathBuf },
    Exit,
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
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
    iced_layershell::disable_clipboard();
    let boot_config = config.clone();
    let boot_path = config_path.clone();

    iced_layershell::daemon(
        move || Wallpaper::new(boot_config.clone(), boot_path.clone()),
        APP_ID,
        Wallpaper::update,
        Wallpaper::view,
    )
    .style(
        |state: &Wallpaper, _theme: &iced::Theme| iced::theme::Style {
            background_color: to_color(state.config().wallpaper.color),
            text_color: iced::Color::WHITE,
        },
    )
    .subscription(Wallpaper::subscription)
    .settings(Settings {
        id: Some(APP_ID.to_string()),
        layer_settings: layer_settings(),
        ..Settings::default()
    })
    .run()?;

    Ok(())
}

#[must_use]
fn layer_settings() -> LayerShellSettings {
    LayerShellSettings {
        anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
        layer: Layer::Background,
        exclusive_zone: -1,
        size: Some((0, 0)),
        margin: (0, 0, 0, 0),
        keyboard_interactivity: KeyboardInteractivity::None,
        start_mode: StartMode::AllScreens,
        events_transparent: true,
    }
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    /// The config file changed on disk or SIGUSR1 arrived.
    ConfigChanged,
}

struct Wallpaper {
    config: Config,
    config_path: PathBuf,
    handle: Option<image::Handle>,
}

impl Wallpaper {
    fn new(config: Config, config_path: PathBuf) -> Self {
        let handle = resolve_image(&config, &config_path);
        Self {
            config,
            config_path,
            handle,
        }
    }

    fn config(&self) -> &Config {
        &self.config
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::ConfigChanged => self.reload_config(),
            _ => Task::none(),
        }
    }

    fn reload_config(&mut self) -> Task<Message> {
        let new_config = match lumen_config::load(&self.config_path) {
            Ok(config) => config,
            Err(err) => {
                eprintln!(
                    "[lumen-wallpaper] failed to reload {}: {err}; keeping previous config",
                    self.config_path.display()
                );
                return Task::none();
            }
        };
        let image_changed = new_config.wallpaper.image != self.config.wallpaper.image
            || new_config.wallpaper.color != self.config.wallpaper.color;
        self.config = new_config;
        if image_changed {
            self.handle = resolve_image(&self.config, &self.config_path);
        }
        eprintln!(
            "[lumen-wallpaper] configuration reloaded from {}",
            self.config_path.display()
        );
        Task::none()
    }

    fn view(&self, _window: iced::window::Id) -> Element<'_, Message> {
        let background = to_color(self.config.wallpaper.color);
        let style = move |_theme: &iced::Theme| container::Style {
            background: Some(Background::Color(background)),
            ..container::Style::default()
        };
        let content: Element<'_, Message> = match &self.handle {
            Some(handle) => image(handle.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(content_fit(self.config.wallpaper.mode))
                .into(),
            None => space().into(),
        };
        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(style)
            .into()
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            Subscription::run_with(self.config_path.clone(), |path: &PathBuf| {
                config_stream(path)
            }),
            Subscription::run(signal_stream),
        ])
    }
}

fn content_fit(mode: WallpaperMode) -> ContentFit {
    match mode {
        WallpaperMode::Fill => ContentFit::Cover,
        WallpaperMode::Fit => ContentFit::Contain,
        WallpaperMode::Stretch => ContentFit::Fill,
    }
}

fn to_color(rgb: Rgb) -> iced::Color {
    iced::Color::from_rgb8(rgb.r, rgb.g, rgb.b)
}

/// Resolves `[wallpaper] image` relative to the config directory, expanding a
/// leading `~`. Returns `None` for an empty/missing path and logs problems;
/// the caller then paints only the background color.
fn resolve_image(config: &Config, config_path: &Path) -> Option<image::Handle> {
    let raw = config.wallpaper.image.trim();
    if raw.is_empty() {
        return None;
    }
    let path = expand_image_path(raw, config_path);
    if !path.is_file() {
        eprintln!(
            "[lumen-wallpaper] wallpaper image not found: {}; using color",
            path.display()
        );
        return None;
    }
    // Validate decodable PNG/JPEG eagerly so a corrupt file logs one clear
    // error instead of failing silently in the renderer.
    if let Err(err) = ::image::image_dimensions(&path) {
        eprintln!(
            "[lumen-wallpaper] cannot decode wallpaper {}: {err}; using color",
            path.display()
        );
        return None;
    }
    Some(image::Handle::from_path(path))
}

fn expand_image_path(raw: &str, config_path: &Path) -> PathBuf {
    if raw == "~" {
        return env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    }
    if let Some(rest) = raw.strip_prefix("~/") {
        if let Some(home) = env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    let path = PathBuf::from(raw);
    if path.is_absolute() {
        path
    } else {
        config_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(path)
    }
}

fn config_stream(path: &Path) -> iced::futures::stream::BoxStream<'static, Message> {
    use iced::futures::StreamExt;

    watch::watch_config(path.to_path_buf())
        .map(|()| Message::ConfigChanged)
        .boxed()
}

fn signal_stream() -> iced::futures::stream::BoxStream<'static, Message> {
    use iced::futures::StreamExt;

    watch::reload_signals()
        .map(|()| Message::ConfigChanged)
        .boxed()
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
                println!("lumen-wallpaper {VERSION}");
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
        "lumen-wallpaper {VERSION} — layer-shell wallpaper daemon for Lumen\n\
         \n\
         USAGE:\n  lumen-wallpaper [OPTIONS]\n\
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

    #[test]
    fn background_layer_is_full_output_and_click_through() {
        let settings = layer_settings();
        assert_eq!(
            settings.anchor,
            Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right
        );
        assert_eq!(settings.layer, Layer::Background);
        assert_eq!(settings.exclusive_zone, -1);
        assert_eq!(settings.keyboard_interactivity, KeyboardInteractivity::None);
        assert_eq!(settings.start_mode, StartMode::AllScreens);
        assert!(settings.events_transparent);
    }

    #[test]
    fn maps_modes_to_content_fit() {
        assert_eq!(content_fit(WallpaperMode::Fill), ContentFit::Cover);
        assert_eq!(content_fit(WallpaperMode::Fit), ContentFit::Contain);
        assert_eq!(content_fit(WallpaperMode::Stretch), ContentFit::Fill);
    }

    #[test]
    fn expands_tilde_and_relative_image_paths() {
        let config_path = Path::new("/tmp/lumen/config.toml");
        assert_eq!(
            expand_image_path("~/Pictures/wall.png", config_path),
            PathBuf::from(env::var_os("HOME").unwrap_or_default()).join("Pictures/wall.png")
        );
        assert_eq!(
            expand_image_path("wall.png", config_path),
            PathBuf::from("/tmp/lumen/wall.png")
        );
        assert_eq!(
            expand_image_path("/srv/wall.jpg", config_path),
            PathBuf::from("/srv/wall.jpg")
        );
    }

    #[test]
    fn empty_or_missing_image_falls_back_to_color() {
        let config = Config::default();
        let config_path = Path::new("/tmp/lumen/config.toml");
        assert!(resolve_image(&config, config_path).is_none());

        let mut with_image = Config::default();
        with_image.wallpaper.image = "/definitely/missing/wallpaper.png".to_string();
        assert!(resolve_image(&with_image, config_path).is_none());
    }

    #[test]
    fn parses_cli_flags() {
        let default = PathBuf::from("/tmp/lumen/config.toml");
        assert!(matches!(
            parse_args(["--check-config".to_string()], default.clone()),
            Ok(Invocation::CheckConfig { .. })
        ));
        assert!(parse_args(["--bogus".to_string()], default.clone()).is_err());
        assert!(matches!(
            parse_args(["--version".to_string()], default),
            Ok(Invocation::Exit)
        ));
    }
}
