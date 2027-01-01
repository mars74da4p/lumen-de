//! Configuration schema and loader for the Lumen desktop shell.
//!
//! Loads `${XDG_CONFIG_HOME:-~/.config}/lumen/config.toml` using `serde` and
//! `toml`. Unknown keys are ignored so configs written for newer versions
//! remain readable. Invalid values are reported as errors instead of panicking.

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;
use std::str::FromStr;

use serde::Deserialize;

/// Upper bound on the size of a config file (256 KiB). Protects the shell
/// from accidentally reading huge files.
pub const MAX_CONFIG_BYTES: u64 = 256 * 1024;

/// Top-level Lumen configuration.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Panel settings (`[panel]`).
    pub panel: PanelConfig,
    /// Wallpaper settings (`[wallpaper]`).
    pub wallpaper: WallpaperConfig,
    /// Application launcher settings (`[launcher]`).
    pub launcher: LauncherConfig,
    /// Interface motion settings (`[ui]`).
    pub ui: UiConfig,
}

/// Panel geometry and appearance (`[panel]`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct PanelConfig {
    /// Panel height in logical pixels.
    pub height: u32,
    /// Screen edge the panel is anchored to.
    pub position: PanelPosition,
    /// Gap between the panel and the screen edge in logical pixels.
    pub margin: i32,
    /// Panel background color (`#rrggbb`).
    pub background: Rgb,
    /// Primary foreground/text color (`#rrggbb`).
    pub foreground: Rgb,
    /// Accent color (`#rrggbb`).
    pub accent: Rgb,
    /// Widget placement (`[panel.widgets]`).
    pub widgets: WidgetsConfig,
    /// Clock settings (`[panel.clock]`).
    pub clock: ClockConfig,
}

impl Default for PanelConfig {
    fn default() -> Self {
        Self {
            height: 40,
            position: PanelPosition::Bottom,
            margin: 0,
            background: Rgb::new(0x20, 0x20, 0x20),
            foreground: Rgb::new(0xff, 0xff, 0xff),
            accent: Rgb::new(0x00, 0x78, 0xd7),
            widgets: WidgetsConfig::default(),
            clock: ClockConfig::default(),
        }
    }
}

/// Wallpaper settings (`[wallpaper]`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct WallpaperConfig {
    /// Image path (PNG/JPEG); supports `~`. Empty means a solid color.
    pub image: String,
    /// Solid background color, also used when the image cannot be loaded.
    pub color: Rgb,
    /// How the image is scaled to the output.
    pub mode: WallpaperMode,
}

impl Default for WallpaperConfig {
    fn default() -> Self {
        Self {
            image: String::new(),
            color: Rgb::new(0x1e, 0x1e, 0x2e),
            mode: WallpaperMode::Fill,
        }
    }
}

/// Application launcher settings (`[launcher]`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct LauncherConfig {
    /// Preferred terminal for `.desktop` entries with `Terminal=true`
    /// (falls back to `$TERMINAL`, then `qterminal`).
    pub terminal: String,
    /// Maximum number of results shown in the launcher.
    pub max_results: usize,
    /// Enable fuzzy subsequence matching (otherwise substring only).
    pub fuzzy: bool,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            terminal: "foot".into(),
            max_results: 12,
            fuzzy: true,
        }
    }
}

/// Interface behaviour shared by panel, desktop and launcher (`[ui]`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    /// Enable short hover, menu and launch transitions. Set to `false` for
    /// an instant, low-overhead desktop.
    pub animations: bool,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self { animations: true }
    }
}

/// How the wallpaper image fills the output (`[wallpaper] mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperMode {
    /// Scale to cover the whole output, cropping the excess.
    #[default]
    Fill,
    /// Scale to fit inside the output, letterboxing if needed.
    Fit,
    /// Stretch to the exact output size.
    Stretch,
}

/// Screen edge for the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelPosition {
    /// Top edge of the output.
    Top,
    /// Bottom edge of the output.
    #[default]
    Bottom,
}

/// Widget lists for the left, center and right panel zones (`[panel.widgets]`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct WidgetsConfig {
    /// Widgets on the left side.
    pub left: Vec<String>,
    /// Widgets in the center.
    pub center: Vec<String>,
    /// Widgets on the right side.
    pub right: Vec<String>,
}

impl Default for WidgetsConfig {
    fn default() -> Self {
        Self {
            left: vec!["launcher".into(), "workspaces".into(), "tasks".into()],
            // Windows 10-style taskbar: the clock lives in the right tray.
            center: Vec::new(),
            right: vec![
                "mpris".into(),
                "network".into(),
                "volume".into(),
                "battery".into(),
                "clock".into(),
            ],
        }
    }
}

/// Clock formatting (`[panel.clock]`), using `strftime`-style specifiers.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ClockConfig {
    /// Main clock text format (tray top line).
    pub format: String,
    /// Date format shown under the time; empty string hides the date.
    pub date_format: String,
    /// Tooltip format (reserved for later).
    pub tooltip_format: String,
}

impl Default for ClockConfig {
    fn default() -> Self {
        Self {
            format: "%H:%M".into(),
            date_format: "%d.%m.%Y".into(),
            tooltip_format: "%A, %d %B %Y".into(),
        }
    }
}

/// 24-bit RGB color parsed from `#rrggbb` (or short `#rgb`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
}

impl Rgb {
    /// Creates an RGB color from its components.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

impl FromStr for Rgb {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let hex = value
            .trim()
            .strip_prefix('#')
            .ok_or_else(|| format!("color must start with '#': {value:?}"))?;
        let parse = |part: &str| {
            u8::from_str_radix(part, 16).map_err(|_| format!("invalid color: {value:?}"))
        };
        match hex.len() {
            6 => Ok(Self::new(
                parse(&hex[0..2])?,
                parse(&hex[2..4])?,
                parse(&hex[4..6])?,
            )),
            3 => {
                let part = |i: usize| {
                    u8::from_str_radix(&hex[i..=i], 16)
                        .map(|nibble| nibble * 0x11)
                        .map_err(|_| format!("invalid color: {value:?}"))
                };
                Ok(Self::new(part(0)?, part(1)?, part(2)?))
            }
            _ => Err(format!("invalid color: {value:?}")),
        }
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        value.parse().map_err(serde::de::Error::custom)
    }
}

/// Errors that can happen while loading a config file.
#[derive(Debug)]
pub enum ConfigError {
    /// The file could not be read.
    Io(io::Error),
    /// The file exceeds [`MAX_CONFIG_BYTES`].
    TooLarge(u64),
    /// The TOML syntax or a value is invalid.
    Parse(toml::de::Error),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "failed to read config: {err}"),
            Self::TooLarge(size) => write!(
                f,
                "config is too large ({size} bytes, limit {MAX_CONFIG_BYTES})"
            ),
            Self::Parse(err) => write!(f, "failed to parse config: {err}"),
        }
    }
}

impl std::error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::TooLarge(_) => None,
            Self::Parse(err) => Some(err),
        }
    }
}

/// Parses a config from a TOML string.
pub fn from_toml(text: &str) -> Result<Config, ConfigError> {
    toml::from_str(text).map_err(ConfigError::Parse)
}

/// Loads a config from `path`. Missing fields use their defaults; unknown
/// fields are ignored.
pub fn load(path: &Path) -> Result<Config, ConfigError> {
    let meta = fs::metadata(path).map_err(ConfigError::Io)?;
    if meta.len() > MAX_CONFIG_BYTES {
        return Err(ConfigError::TooLarge(meta.len()));
    }
    let text = fs::read_to_string(path).map_err(ConfigError::Io)?;
    if text.len() as u64 > MAX_CONFIG_BYTES {
        return Err(ConfigError::TooLarge(text.len() as u64));
    }
    from_toml(&text)
}

/// Loads a config or falls back to defaults. A missing file silently selects
/// defaults (the config is optional); read, size and parse errors are logged
/// to stderr.
#[must_use]
pub fn load_or_default(path: &Path) -> Config {
    match load(path) {
        Ok(config) => config,
        Err(ConfigError::Io(err)) if err.kind() == io::ErrorKind::NotFound => Config::default(),
        Err(err) => {
            eprintln!("[lumen-config] {}: {err}; using defaults", path.display());
            Config::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_contract() {
        let config = Config::default();
        assert_eq!(config.panel.height, 40);
        assert_eq!(config.panel.position, PanelPosition::Bottom);
        assert_eq!(config.panel.background, Rgb::new(0x20, 0x20, 0x20));
        assert_eq!(config.panel.foreground, Rgb::new(0xff, 0xff, 0xff));
        assert_eq!(config.panel.accent, Rgb::new(0x00, 0x78, 0xd7));
        assert_eq!(config.panel.clock.format, "%H:%M");
        assert_eq!(config.panel.clock.date_format, "%d.%m.%Y");
        assert!(config.panel.widgets.center.is_empty());
        assert_eq!(
            config.panel.widgets.left,
            vec!["launcher", "workspaces", "tasks"]
        );
        assert_eq!(
            config.panel.widgets.right,
            vec!["mpris", "network", "volume", "battery", "clock"]
        );
        assert_eq!(config.wallpaper.image, "");
        assert_eq!(config.wallpaper.color, Rgb::new(0x1e, 0x1e, 0x2e));
        assert_eq!(config.wallpaper.mode, WallpaperMode::Fill);
        assert_eq!(config.launcher.terminal, "foot");
        assert_eq!(config.launcher.max_results, 12);
        assert!(config.launcher.fuzzy);
        assert!(config.ui.animations);
    }

    #[test]
    fn parses_ui_animations_toggle() {
        let config = from_toml("[ui]\nanimations = false\n").expect("ui config should parse");
        assert!(!config.ui.animations);
        assert_eq!(from_toml("").expect("empty config").ui, UiConfig::default());
    }

    #[test]
    fn parses_wallpaper_section() {
        let config = from_toml(
            r##"
            [wallpaper]
            image = "~/Pictures/wall.png"
            color = "#101820"
            mode = "fit"
            "##,
        )
        .expect("wallpaper config should parse");
        assert_eq!(config.wallpaper.image, "~/Pictures/wall.png");
        assert_eq!(config.wallpaper.color, Rgb::new(0x10, 0x18, 0x20));
        assert_eq!(config.wallpaper.mode, WallpaperMode::Fit);

        let err = from_toml("[wallpaper]\nmode = \"zoom\"\n").unwrap_err();
        assert!(matches!(err, ConfigError::Parse(_)));
        assert!(from_toml("[wallpaper]\nmode = \"zoom\"\n").is_err());
    }

    #[test]
    fn parses_launcher_section() {
        let config = from_toml(
            r#"
            [launcher]
            terminal = "qterminal"
            max_results = 8
            fuzzy = false
            "#,
        )
        .expect("launcher config should parse");
        assert_eq!(config.launcher.terminal, "qterminal");
        assert_eq!(config.launcher.max_results, 8);
        assert!(!config.launcher.fuzzy);
    }

    #[test]
    fn parses_partial_config_and_ignores_unknown_keys() {
        let config = from_toml(
            r##"
            [panel]
            height = 40
            position = "top"
            background = "#112233"

            [panel.clock]
            format = "%H:%M:%S"

            [mystery]
            enabled = true
            "##,
        )
        .expect("partial config should parse");

        assert_eq!(config.panel.height, 40);
        assert_eq!(config.panel.position, PanelPosition::Top);
        assert_eq!(config.panel.background, Rgb::new(0x11, 0x22, 0x33));
        assert_eq!(config.panel.foreground, Rgb::new(0xff, 0xff, 0xff));
        assert_eq!(config.panel.clock.format, "%H:%M:%S");
        assert_eq!(config.panel.clock.date_format, "%d.%m.%Y");
        assert_eq!(config.launcher, LauncherConfig::default());
    }

    #[test]
    fn parses_repository_example_config() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../configs/lumen/config.toml");
        let config = load(&path).expect("example config should load");
        assert_eq!(config.panel.height, 40);
        assert_eq!(config.panel.position, PanelPosition::Bottom);
        assert_eq!(config.panel.clock.format, "%H:%M");
        assert_eq!(config.panel.clock.date_format, "%d.%m.%Y");
        assert_eq!(config.launcher.terminal, "foot");
        assert_eq!(config.launcher.max_results, 12);
        assert!(config.launcher.fuzzy);
        assert!(config.ui.animations);
    }

    #[test]
    fn rejects_invalid_color() {
        assert!("ff0000".parse::<Rgb>().is_err());
        assert!("#ff00".parse::<Rgb>().is_err());
        assert!("#gggggg".parse::<Rgb>().is_err());
        assert!("".parse::<Rgb>().is_err());
        let err = from_toml("[panel]\nbackground = \"nope\"\n").unwrap_err();
        assert!(matches!(err, ConfigError::Parse(_)));
    }

    #[test]
    fn accepts_short_and_case_insensitive_colors() {
        assert_eq!("#abc".parse::<Rgb>().unwrap(), Rgb::new(0xaa, 0xbb, 0xcc));
        assert_eq!(
            "#A1B2C3".parse::<Rgb>().unwrap(),
            Rgb::new(0xa1, 0xb2, 0xc3)
        );
    }

    #[test]
    fn rejects_invalid_toml_and_oversized_files() {
        assert!(from_toml("[panel\nheight = 1").is_err());

        let path = std::env::temp_dir().join(format!(
            "lumen-config-oversized-{}.toml",
            std::process::id()
        ));
        let big = "#".repeat(MAX_CONFIG_BYTES as usize + 1);
        fs::write(&path, big).unwrap();
        let result = load(&path);
        let _ = fs::remove_file(&path);
        assert!(matches!(result, Err(ConfigError::TooLarge(_))));
    }
}
