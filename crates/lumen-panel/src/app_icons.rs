//! Application icon lookup for task buttons.
//!
//! A Wayland `app_id` is resolved to an icon file through the matching
//! `.desktop` entry (`Icon=`) or, failing that, by trying the `app_id` itself
//! as an icon name. Both SVG and PNG icons are supported; the user's icon
//! theme and its `Inherits` chain are searched before common fallbacks.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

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
    let app_id = app_id.trim();
    if app_id.is_empty() {
        return None;
    }

    let entry = find_desktop_entry(app_id);
    let desktop_icon = entry.as_ref().and_then(|entry| entry.icon.as_deref());

    if let Some(icon) = desktop_icon {
        if icon.starts_with('/') {
            return classify_path(Path::new(icon));
        }
    }

    let names = candidate_names(app_id, desktop_icon);
    let roots = icon_roots();
    let themes = theme_chain(&roots);
    for theme in &themes {
        for name in &names {
            if let Some(icon) = find_in_theme(&roots, theme, name) {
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

/// Values parsed from the `[Desktop Entry]` section of a `.desktop` file.
struct DesktopEntry {
    icon: Option<String>,
    startup_wm_class: Option<String>,
}

fn application_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = env::var_os("HOME") {
        dirs.push(PathBuf::from(&home).join(".local/share/applications"));
    }
    if let Some(data_home) = env::var_os("XDG_DATA_HOME") {
        dirs.push(PathBuf::from(data_home).join("applications"));
    }
    let data_dirs =
        env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".to_string());
    for dir in data_dirs.split(':').filter(|dir| !dir.is_empty()) {
        dirs.push(Path::new(dir).join("applications"));
    }
    let mut deduped = Vec::new();
    for dir in dirs {
        if dir.is_dir() && !deduped.contains(&dir) {
            deduped.push(dir);
        }
    }
    deduped
}

fn find_desktop_entry(app_id: &str) -> Option<DesktopEntry> {
    let app_id_lower = app_id.to_ascii_lowercase();
    for dir in application_dirs() {
        // Fast path: file named after the app id.
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("desktop") {
                    continue;
                }
                let stem = path.file_stem().and_then(|stem| stem.to_str());
                let matches_name = stem.is_some_and(|stem| {
                    stem.eq_ignore_ascii_case(app_id) || stem.eq_ignore_ascii_case(&app_id_lower)
                });
                if matches_name {
                    if let Some(parsed) = read_desktop_entry(&path) {
                        return Some(parsed);
                    }
                }
            }
            // Slow path: match StartupWMClass.
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|ext| ext.to_str()) != Some("desktop") {
                        continue;
                    }
                    if let Some(parsed) = read_desktop_entry(&path) {
                        if parsed
                            .startup_wm_class
                            .as_deref()
                            .is_some_and(|class| class.eq_ignore_ascii_case(app_id))
                        {
                            return Some(parsed);
                        }
                    }
                }
            }
        }
    }
    None
}

fn read_desktop_entry(path: &Path) -> Option<DesktopEntry> {
    let contents = fs::read_to_string(path).ok()?;
    Some(parse_desktop_entry(&contents))
}

fn parse_desktop_entry(contents: &str) -> DesktopEntry {
    let mut icon = None;
    let mut startup_wm_class = None;
    let mut in_entry = false;
    for line in contents.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Icon" if !value.is_empty() => icon = Some(value.to_string()),
            "StartupWMClass" if !value.is_empty() => {
                startup_wm_class = Some(value.to_string());
            }
            _ => {}
        }
    }
    DesktopEntry {
        icon,
        startup_wm_class,
    }
}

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
    fn parses_desktop_entry_main_section_only() {
        let entry = parse_desktop_entry(
            "[Desktop Entry]\nType=Application\nName=QTerminal\nIcon=utilities-terminal\nStartupWMClass=qterminal\n\n[Desktop Action drop]\nIcon=drop-icon\n",
        );
        assert_eq!(entry.icon.as_deref(), Some("utilities-terminal"));
        assert_eq!(entry.startup_wm_class.as_deref(), Some("qterminal"));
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
