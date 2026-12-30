//! Shared application metadata for Lumen components.
//!
//! - [`desktop`] reads and launches XDG `.desktop` entries.
//! - [`app_icons`] resolves application icons from the icon theme.
//! - [`pinned`] stores the taskbar-pinned application list (`pinned.toml`).

pub mod app_icons;
pub mod desktop;
pub mod pinned;
