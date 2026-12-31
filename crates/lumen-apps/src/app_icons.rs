//! Application icon lookup for task buttons and pinned apps.
//!
//! A Wayland `app_id` is resolved to an icon file through the matching
//! `.desktop` entry (`Icon=`) or, failing that, by trying the `app_id` itself
//! as an icon name. Both SVG and PNG icons are supported; the user's icon
//! theme and its `Inherits` chain are searched before common fallbacks.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::desktop::{self, DesktopEntry};

/// Environment-derived icon lookup configuration, computed once per process.
struct IconContext {
    roots: Vec<PathBuf>,
    themes: Vec<String>,
}

static ICON_CONTEXT: OnceLock<IconContext> = OnceLock::new();

fn icon_context() -> &'static IconContext {
    ICON_CONTEXT.get_or_init(|| {
        let roots = icon_roots();
        let themes = theme_chain(&roots);
        IconContext { roots, themes }
    })
}

/// Resolved icon file for an application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppIcon {
    /// Scalable vector icon.
    Svg(PathBuf),
    /// Raster PNG icon.
    Png(PathBuf),
}

/// Resolves the icon for a Wayland application id, if one can be found.
pub fn resolve(app_id: &str) -> Option<AppIcon> {
    resolve_with(app_id, None)
}

/// Resolves the icon for an application, preferring an explicit `.desktop`
/// file id (used by pinned entries that may not have a running window yet).
pub fn resolve_with(app_id: &str, desktop_id: Option<&str>) -> Option<AppIcon> {
    let app_id = app_id.trim();
    let entry = desktop_id
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .and_then(desktop::find_by_id)
        .or_else(|| desktop::find_by_app_id(app_id));
    if app_id.is_empty() && entry.is_none() {
        return None;
    }
    resolve_for(app_id, entry.as_ref())
}

/// Resolves the icon for an already parsed `.desktop` entry (desktop icons).
pub fn resolve_entry(entry: &DesktopEntry) -> Option<AppIcon> {
    resolve_for(&entry.id, Some(entry))
}

fn resolve_for(app_id: &str, entry: Option<&DesktopEntry>) -> Option<AppIcon> {
    let desktop_icon = entry.and_then(|entry| entry.icon.as_deref());
    if let Some(icon) = desktop_icon.filter(|icon| icon.starts_with('/')) {
        if let Some(found) = classify_path(Path::new(icon)) {
            return Some(found);
        }
    }

    let names = candidate_names(app_id, desktop_icon);
    let context = icon_context();
    for theme in &context.themes {
        for name in &names {
            if let Some(icon) = find_in_theme(&context.roots, theme, name) {
                return Some(icon);
            }
        }
    }
    None
}

fn classify_path(path: &Path) -> Option<AppIcon> {
    if !path.is_file() {
        return None;
    }
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("svg") => Some(AppIcon::Svg(path.to_path_buf())),
        Some("png") => Some(AppIcon::Png(path.to_path_buf())),
        _ => None,
    }
}

fn icon_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let home = env::var_os("HOME").map(PathBuf::from);
    let data_home = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|home| home.join(".local/share")));
    if let Some(home) = &home {
        roots.push(home.join(".icons"));
    }
    if let Some(data_home) = data_home {
        roots.push(data_home.join("icons"));
    }
    let data_dirs =
        env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".to_string());
    for dir in data_dirs.split(':').filter(|dir| !dir.is_empty()) {
        roots.push(Path::new(dir).join("icons"));
    }
    roots.push(PathBuf::from("/usr/share/pixmaps"));
    roots.retain(|root| root.is_dir());
    roots
}

fn config_home() -> Option<PathBuf> {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
}

fn preferred_theme() -> Option<String> {
    let config = config_home()?;
    if let Ok(contents) = fs::read_to_string(config.join("gtk-3.0/settings.ini")) {
        if let Some(theme) = parse_gtk_icon_theme(&contents) {
            return Some(theme);
        }
    }
    let lxqt = fs::read_to_string(config.join("lxqt/lxqt.conf")).ok()?;
    parse_lxqt_icon_theme(&lxqt)
}

fn theme_chain(roots: &[PathBuf]) -> Vec<String> {
    let mut chain = Vec::new();
    let mut seen = HashSet::new();
    if let Some(theme) = preferred_theme() {
        push_theme_with_inherits(roots, &theme, &mut chain, &mut seen, 0);
    }
    for fallback in [
        "Papirus-Dark",
        "Papirus",
        "breeze-dark",
        "breeze",
        "Adwaita",
        "hicolor",
    ] {
        if seen.insert(fallback.to_string()) {
            chain.push(fallback.to_string());
        }
    }
    chain
}

fn push_theme_with_inherits(
    roots: &[PathBuf],
    theme: &str,
    chain: &mut Vec<String>,
    seen: &mut HashSet<String>,
    depth: usize,
) {
    if depth > 8 || !seen.insert(theme.to_string()) {
        return;
    }
    chain.push(theme.to_string());
    for root in roots {
        let index = root.join(theme).join("index.theme");
        let Ok(contents) = fs::read_to_string(&index) else {
            continue;
        };
        for parent in parse_inherits(&contents) {
            push_theme_with_inherits(roots, &parent, chain, seen, depth + 1);
        }
        return;
    }
}

fn find_in_theme(roots: &[PathBuf], theme: &str, name: &str) -> Option<AppIcon> {
    for root in roots {
        // /usr/share/pixmaps stores unthemed icons as flat files.
        if root.ends_with("pixmaps") {
            for ext in ["svg", "png"] {
                let path = root.join(format!("{name}.{ext}"));
                if let Some(icon) = classify_path(&path) {
                    return Some(icon);
                }
            }
            continue;
        }
        let theme_dir = root.join(theme);
        if !theme_dir.is_dir() {
            continue;
        }
        for size in ICON_SIZES {
            for context in ICON_CONTEXTS {
                for ext in ["svg", "png"] {
                    let file = format!("{name}.{ext}");
                    let standard = theme_dir.join(size).join(context).join(&file);
                    if let Some(icon) = classify_path(&standard) {
                        return Some(icon);
                    }
                    let breeze_layout = theme_dir.join(context).join(size).join(&file);
                    if let Some(icon) = classify_path(&breeze_layout) {
                        return Some(icon);
                    }
                }
            }
        }
        for ext in ["svg", "png"] {
            let flat = theme_dir.join(format!("{name}.{ext}"));
            if let Some(icon) = classify_path(&flat) {
                return Some(icon);
            }
        }
    }
    None
}

const ICON_SIZES: &[&str] = &[
    "24x24", "22x22", "32x32", "48x48", "16x16", "64x64", "24", "22", "32", "48", "16", "64",
    "scalable",
];
const ICON_CONTEXTS: &[&str] = &["apps", "panel", "devices", "places", "actions", "mimetypes"];

fn candidate_names(app_id: &str, desktop_icon: Option<&str>) -> Vec<String> {
    let mut names = Vec::new();
    let mut push = |name: &str| {
        let name = name.trim();
        if !name.is_empty() && !names.iter().any(|existing| existing == name) {
            names.push(name.to_string());
        }
    };
    if let Some(icon) = desktop_icon {
        push(icon);
        if let Some(stem) = Path::new(icon).file_stem().and_then(|stem| stem.to_str()) {
            push(stem);
        }
    }
    push(app_id);
    let lower = app_id.to_ascii_lowercase();
    push(&lower);
    if let Some(last) = app_id.rsplit('.').next() {
        push(last);
        push(&last.to_ascii_lowercase());
    }
    if app_id.contains('_') {
        push(&app_id.replace('_', "-"));
    }
    names
}

fn parse_gtk_icon_theme(contents: &str) -> Option<String> {
    for line in contents.lines() {
        let line = line.trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() == "gtk-icon-theme-name" {
            let value = value.trim().trim_matches('"');
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn parse_lxqt_icon_theme(contents: &str) -> Option<String> {
    for line in contents.lines() {
        let line = line.trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() == "icon_theme" {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn parse_inherits(contents: &str) -> Vec<String> {
    let mut inherits = Vec::new();
    let mut in_theme = false;
    for line in contents.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_theme = line == "[Icon Theme]";
            continue;
        }
        if !in_theme {
            continue;
        }
        if let Some(value) = line.strip_prefix("Inherits=") {
            for parent in value.split(',').map(str::trim).filter(|p| !p.is_empty()) {
                inherits.push(parent.to_string());
            }
        }
    }
    inherits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_app_id_has_no_icon() {
        assert!(resolve("  ").is_none());
    }

    #[test]
    fn builds_icon_name_candidates() {
        let names = candidate_names("org.gnome.Nautilus", Some("nautilus"));
        assert_eq!(
            names,
            vec![
                "nautilus",
                "org.gnome.Nautilus",
                "org.gnome.nautilus",
                "Nautilus"
            ]
        );
        let names = candidate_names("qterminal", Some("utilities-terminal"));
        assert_eq!(names[0], "utilities-terminal");
        assert_eq!(names[1], "qterminal");
        assert_eq!(
            candidate_names("qterminal", Some("/usr/share/icons/foo.png")).len(),
            3
        );
    }

    #[test]
    fn parses_theme_preferences_and_inherits() {
        assert_eq!(
            parse_gtk_icon_theme(
                "[Settings]\ngtk-theme-name = Orchis-Dark\ngtk-icon-theme-name = Papirus-Dark\n"
            ),
            Some("Papirus-Dark".to_string())
        );
        assert_eq!(
            parse_gtk_icon_theme("[Settings]\ngtk-icon-theme-name = \"\"\n"),
            None
        );
        assert_eq!(
            parse_lxqt_icon_theme("[General]\nicon_theme=breeze\n"),
            Some("breeze".to_string())
        );
        assert_eq!(
            parse_inherits("[Icon Theme]\nName=Papirus-Dark\nInherits=breeze-dark,hicolor\n"),
            vec!["breeze-dark".to_string(), "hicolor".to_string()]
        );
        assert_eq!(
            parse_inherits("[Other]\nInherits=breeze\n"),
            Vec::<String>::new()
        );
    }
}
