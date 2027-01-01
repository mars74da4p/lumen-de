//! Shared paths, constants and helpers for the Lumen desktop shell.
//!
//! Phase 0: intentionally dependency-free so every component builds fast
//! and the workspace stays ultra-light.

pub mod motion;

use std::env;
use std::path::PathBuf;

/// Human-readable project name.
pub const APP_NAME: &str = "Lumen";
/// XDG session desktop name.
pub const SESSION_DESKTOP: &str = "Lumen";
/// Current shell version (from Cargo).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// XDG paths used by Lumen and its labwc integration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LumenPaths {
    /// User home directory (`$HOME`).
    pub home_dir: PathBuf,
    /// `${XDG_CONFIG_HOME:-$HOME/.config}`.
    pub config_home: PathBuf,
    /// `${XDG_DATA_HOME:-$HOME/.local/share}`.
    pub data_home: PathBuf,
    /// `${XDG_STATE_HOME:-$HOME/.local/state}`.
    pub state_home: PathBuf,
    /// Lumen's own config directory (`<config_home>/lumen`).
    pub config_dir: PathBuf,
    /// labwc config directory (`<config_home>/labwc`).
    pub labwc_config_dir: PathBuf,
    /// labwc theme directory for the Lumen theme.
    pub theme_dir: PathBuf,
    /// Lumen state directory (`<state_home>/lumen`), holds logs.
    pub state_dir: PathBuf,
}

impl LumenPaths {
    /// Resolve paths from the current environment, following the XDG Base
    /// Directory specification (relative XDG values are ignored).
    #[must_use]
    pub fn from_env() -> Self {
        let home_dir = env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let config_home = xdg_dir("XDG_CONFIG_HOME").unwrap_or_else(|| home_dir.join(".config"));
        let data_home = xdg_dir("XDG_DATA_HOME").unwrap_or_else(|| home_dir.join(".local/share"));
        let state_home = xdg_dir("XDG_STATE_HOME").unwrap_or_else(|| home_dir.join(".local/state"));

        let config_dir = config_home.join("lumen");
        let labwc_config_dir = config_home.join("labwc");
        let theme_dir = data_home.join("themes").join(SESSION_DESKTOP).join("labwc");
        let state_dir = state_home.join("lumen");

        Self {
            home_dir,
            config_home,
            data_home,
            state_home,
            config_dir,
            labwc_config_dir,
            theme_dir,
            state_dir,
        }
    }

    /// Path to the main Lumen config file.
    #[must_use]
    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    /// Path to the session supervisor log file.
    #[must_use]
    pub fn session_log(&self) -> PathBuf {
        self.state_dir.join("session.log")
    }
}

fn xdg_dir(var: &str) -> Option<PathBuf> {
    env::var_os(var)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// Returns `true` when a colon-separated desktop list (e.g.
/// `XDG_CURRENT_DESKTOP`) contains `name`, case-insensitively.
#[must_use]
pub fn desktop_list_contains(desktop_list: &str, name: &str) -> bool {
    desktop_list
        .split(':')
        .any(|entry| entry.eq_ignore_ascii_case(name))
}

/// Returns `true` when the current process is running inside a labwc session.
#[must_use]
pub fn is_labwc_session() -> bool {
    env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| desktop_list_contains(&desktop, "labwc"))
}

/// One-line project banner.
#[must_use]
pub fn banner() -> String {
    format!("{APP_NAME} v{VERSION} — ultralight Rust shell for labwc")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xdg_paths_are_derived_from_config_and_data_homes() {
        let paths = LumenPaths {
            home_dir: PathBuf::from("/home/user"),
            config_home: PathBuf::from("/home/user/.config"),
            data_home: PathBuf::from("/home/user/.local/share"),
            state_home: PathBuf::from("/home/user/.local/state"),
            config_dir: PathBuf::from("/home/user/.config/lumen"),
            labwc_config_dir: PathBuf::from("/home/user/.config/labwc"),
            theme_dir: PathBuf::from("/home/user/.local/share/themes/Lumen/labwc"),
            state_dir: PathBuf::from("/home/user/.local/state/lumen"),
        };
        assert_eq!(
            paths.config_file(),
            PathBuf::from("/home/user/.config/lumen/config.toml")
        );
        assert_eq!(
            paths.session_log(),
            PathBuf::from("/home/user/.local/state/lumen/session.log")
        );
        let from_env = LumenPaths::from_env();
        assert_eq!(
            from_env.config_file(),
            from_env.config_dir.join("config.toml")
        );
    }

    #[test]
    fn detects_labwc_in_desktop_list() {
        assert!(desktop_list_contains("labwc", "labwc"));
        assert!(desktop_list_contains("Lumen:labwc", "labwc"));
        assert!(desktop_list_contains("LABWC", "labwc"));
        assert!(!desktop_list_contains("sway", "labwc"));
        assert!(!desktop_list_contains("", "labwc"));
    }

    #[test]
    fn banner_contains_name_and_version() {
        let banner = banner();
        assert!(banner.contains(APP_NAME));
        assert!(banner.contains(VERSION));
        assert!(banner.contains("labwc"));
    }
}
