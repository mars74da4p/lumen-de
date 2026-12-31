//! XDG application catalog for the launcher.
//!
//! Desktop entries are collected from `$XDG_DATA_HOME/applications` and each
//! `$XDG_DATA_DIRS/applications` directory in precedence order. The first
//! directory that provides a desktop file id wins, even when its entry is
//! hidden: a `Hidden=true` override in `~/.local/share/applications` must
//! shadow the system copy. `NoDisplay`, `OnlyShowIn` and `NotShowIn` decide
//! whether an entry appears in the launcher, and `Name[locale]` is preferred
//! over the untranslated `Name`.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use lumen_apps::desktop::{self, DesktopEntry};

/// Maximum directory depth scanned below an `applications` directory.
const MAX_SCAN_DEPTH: usize = 8;

/// A launcher entry.
///
/// Icons are intentionally resolved later, only for the rows that are
/// actually shown: looking up an icon in an icon theme means many filesystem
/// probes, so doing it for every `.desktop` file would stall startup.
#[derive(Debug, Clone)]
pub struct LauncherApp {
    /// Parsed `.desktop` entry with its localized display name.
    pub entry: DesktopEntry,
}

/// Loads the catalog for the current environment.
#[must_use]
pub fn load_catalog() -> Vec<LauncherApp> {
    let dirs = application_dirs();
    let desktops = current_desktops();
    let locales = locale_candidates_from_env();
    load_catalog_from(&dirs, &desktops, &locales)
}

/// XDG application directories in precedence order.
#[must_use]
pub fn application_dirs() -> Vec<PathBuf> {
    let home = env::var_os("HOME").map(PathBuf::from);
    let data_home = env::var_os("XDG_DATA_HOME")
        .filter(|value| Path::new(value).is_absolute())
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|home| home.join(".local/share")));
    let mut dirs = Vec::new();
    if let Some(data_home) = data_home {
        dirs.push(data_home.join("applications"));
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

/// Desktop names from `XDG_CURRENT_DESKTOP` and `XDG_SESSION_DESKTOP`.
#[must_use]
pub fn current_desktops() -> Vec<String> {
    let mut names = Vec::new();
    for var in ["XDG_CURRENT_DESKTOP", "XDG_SESSION_DESKTOP"] {
        let Ok(value) = env::var(var) else {
            continue;
        };
        for name in value
            .split(':')
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            if !names
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(name))
            {
                names.push(name.to_string());
            }
        }
    }
    names
}

/// Locale candidates from the usual POSIX locale variables, most specific
/// first (for example `ru_RU`, then `ru`).
#[must_use]
pub fn locale_candidates_from_env() -> Vec<String> {
    let mut raw = Vec::new();
    for var in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        if let Ok(value) = env::var(var)
            && !value.trim().is_empty()
        {
            raw.push(value);
        }
    }
    locale_candidates(&raw)
}

/// Expands raw locale strings such as `ru_RU.UTF-8` into desktop-entry
/// locale suffixes (`ru_RU`, `ru`), skipping the `C`/`POSIX` locales.
#[must_use]
pub fn locale_candidates(raw: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    let mut push = |value: String| {
        if !value.is_empty() && !result.contains(&value) {
            result.push(value);
        }
    };
    for item in raw {
        for part in item.split(':') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let base = part
                .split(['.', '@'])
                .next()
                .unwrap_or(part)
                .replace('-', "_");
            if base.is_empty() || base == "C" || base == "POSIX" || base == "C.UTF-8" {
                continue;
            }
            if let Some((language, _)) = base.split_once('_') {
                // Prefer the exact `ru_RU` translation over the generic `ru`.
                let language = language.to_string();
                push(base);
                push(language);
            } else {
                push(base);
            }
        }
    }
    result
}

/// Loads a catalog from explicit directories, desktop names and locale
/// candidates. Split out from [`load_catalog`] so it can be tested without
/// mutating the process environment.
#[must_use]
pub fn load_catalog_from(
    dirs: &[PathBuf],
    desktops: &[String],
    locales: &[String],
) -> Vec<LauncherApp> {
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    for dir in dirs {
        let mut files = Vec::new();
        collect_desktop_files(dir, dir, 0, &mut files);
        files.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));
        for (id, path) in files {
            // The first directory with this desktop file id shadows lower
            // priority copies, even if the entry is hidden or filtered out.
            if !seen.insert(id.clone()) {
                continue;
            }
            let Ok(contents) = fs::read_to_string(&path) else {
                continue;
            };
            let Some(mut entry) = desktop::load_file(&path) else {
                continue;
            };
            if entry.no_display || !is_shown_in(&contents, desktops) {
                continue;
            }
            let name = localized_name(&contents, locales)
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| entry.name.clone());
            if name.trim().is_empty() {
                continue;
            }
            entry.id = id;
            entry.name = name;
            apps.push(LauncherApp { entry });
        }
    }
    apps.sort_by(|left, right| {
        left.entry
            .name
            .to_lowercase()
            .cmp(&right.entry.name.to_lowercase())
            .then_with(|| left.entry.id.cmp(&right.entry.id))
    });
    apps
}

fn collect_desktop_files(root: &Path, dir: &Path, depth: usize, out: &mut Vec<(String, PathBuf)>) {
    if depth > MAX_SCAN_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect_desktop_files(root, &path, depth + 1, out);
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some("desktop") {
            continue;
        }
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let Some(stem) = relative.to_str().map(|rel| rel.replace('/', "-")) else {
            continue;
        };
        let Some(id) = stem.strip_suffix(".desktop") else {
            continue;
        };
        if !id.is_empty() {
            out.push((id.to_string(), path));
        }
    }
}

/// Applies the `OnlyShowIn` / `NotShowIn` visibility rules from the
/// `[Desktop Entry]` group.
#[must_use]
pub fn is_shown_in(contents: &str, desktops: &[String]) -> bool {
    let matches = |value: &str| {
        desktop_list(value).iter().any(|wanted| {
            desktops
                .iter()
                .any(|current| current.eq_ignore_ascii_case(wanted))
        })
    };
    if let Some(only) = main_section_value(contents, "OnlyShowIn")
        && !desktop_list(&only).is_empty()
        && !matches(&only)
    {
        return false;
    }
    if let Some(not_show) = main_section_value(contents, "NotShowIn")
        && matches(&not_show)
    {
        return false;
    }
    true
}

fn desktop_list(value: &str) -> Vec<&str> {
    value
        .split(';')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .collect()
}

/// Picks `Name[locale]` for the first matching locale, falling back to the
/// untranslated `Name`, from the `[Desktop Entry]` group.
#[must_use]
pub fn localized_name(contents: &str, locales: &[String]) -> Option<String> {
    for locale in locales {
        let key = format!("Name[{locale}]");
        if let Some(value) = main_section_value(contents, &key)
            && !value.trim().is_empty()
        {
            return Some(value);
        }
    }
    main_section_value(contents, "Name").filter(|name| !name.trim().is_empty())
}

/// Returns the first value of `key` in the `[Desktop Entry]` group.
fn main_section_value(contents: &str, key: &str) -> Option<String> {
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
        let Some((candidate, value)) = line.split_once('=') else {
            continue;
        };
        if candidate.trim() == key {
            return Some(unescape_string(value.trim()));
        }
    }
    None
}

fn unescape_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!(
            "lumen-launcher-catalog-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn write_app(dir: &Path, name: &str, contents: &str) -> PathBuf {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create app subdir");
        }
        fs::write(&path, contents).expect("write desktop file");
        path
    }

    #[test]
    fn expands_locale_candidates() {
        assert_eq!(
            locale_candidates(&["ru_RU.UTF-8".to_string()]),
            vec!["ru_RU".to_string(), "ru".to_string()]
        );
        assert_eq!(
            locale_candidates(&["C".to_string(), "en_US.UTF-8@euro".to_string()]),
            vec!["en_US".to_string(), "en".to_string()]
        );
        assert_eq!(
            locale_candidates(&["de_DE.UTF-8:fr_FR".to_string()]),
            vec![
                "de_DE".to_string(),
                "de".to_string(),
                "fr_FR".to_string(),
                "fr".to_string()
            ]
        );
    }

    #[test]
    fn picks_localized_name_with_fallbacks() {
        let desktop = "[Desktop Entry]\nType=Application\nName=Files\n\
                       Name[ru]=Файлы\nName[ru_RU]=Файлы RU\nExec=files\n";
        assert_eq!(
            localized_name(desktop, &["ru_RU".to_string(), "ru".to_string()]),
            Some("Файлы RU".to_string())
        );
        assert_eq!(
            localized_name(desktop, &["ru".to_string()]),
            Some("Файлы".to_string())
        );
        assert_eq!(localized_name(desktop, &[]), Some("Files".to_string()));
        assert_eq!(
            localized_name(
                "[Desktop Entry]\nName=Only\nName[de]=\n",
                &["de".to_string()]
            ),
            Some("Only".to_string())
        );
    }

    #[test]
    fn applies_only_show_in_and_not_show_in() {
        let desktops = vec!["labwc".to_string()];
        assert!(is_shown_in("[Desktop Entry]\nName=Any\n", &desktops));
        assert!(is_shown_in(
            "[Desktop Entry]\nName=A\nOnlyShowIn=GNOME;labwc;\n",
            &desktops
        ));
        assert!(!is_shown_in(
            "[Desktop Entry]\nName=A\nOnlyShowIn=GNOME;KDE;\n",
            &desktops
        ));
        assert!(!is_shown_in(
            "[Desktop Entry]\nName=A\nNotShowIn=labwc;\n",
            &desktops
        ));
        assert!(is_shown_in(
            "[Desktop Entry]\nName=A\nNotShowIn=GNOME;\n",
            &desktops
        ));
        // Keys in action groups must not leak into visibility decisions.
        assert!(!is_shown_in(
            "[Desktop Entry]\nName=A\nOnlyShowIn=labwc;\nNotShowIn=labwc;\n\
             \n[Desktop Action x]\nOnlyShowIn=labwc;\n",
            &desktops
        ));
    }

    #[test]
    fn filters_hidden_nodisplay_and_desktop_visibility() {
        let dir = temp_dir("filter");
        write_app(
            &dir,
            "visible.desktop",
            "[Desktop Entry]\nType=Application\nName=Visible\nExec=true\n",
        );
        write_app(
            &dir,
            "nodisplay.desktop",
            "[Desktop Entry]\nType=Application\nName=Hidden Menu\nExec=true\nNoDisplay=true\n",
        );
        write_app(
            &dir,
            "hidden.desktop",
            "[Desktop Entry]\nType=Application\nName=Deleted\nExec=true\nHidden=true\n",
        );
        write_app(
            &dir,
            "other-de.desktop",
            "[Desktop Entry]\nType=Application\nName=Other DE\nExec=true\nOnlyShowIn=GNOME;\n",
        );
        write_app(
            &dir,
            "link.desktop",
            "[Desktop Entry]\nType=Link\nName=A Link\nExec=true\n",
        );
        let apps = load_catalog_from(std::slice::from_ref(&dir), &["labwc".to_string()], &[]);
        let ids: Vec<&str> = apps.iter().map(|app| app.entry.id.as_str()).collect();
        assert_eq!(ids, vec!["visible"]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn higher_priority_directory_shadows_lower_copy_even_when_hidden() {
        let user = temp_dir("user");
        let system = temp_dir("system");
        write_app(
            &user,
            "shadowed.desktop",
            "[Desktop Entry]\nType=Application\nName=Hidden override\nExec=true\nHidden=true\n",
        );
        write_app(
            &system,
            "shadowed.desktop",
            "[Desktop Entry]\nType=Application\nName=System Copy\nExec=true\n",
        );
        write_app(
            &system,
            "nested/tool.desktop",
            "[Desktop Entry]\nType=Application\nName=Nested Tool\nExec=true\n",
        );
        write_app(
            &system,
            "only-system.desktop",
            "[Desktop Entry]\nType=Application\nName=Only System\nExec=true\n",
        );
        let apps = load_catalog_from(&[user.clone(), system.clone()], &["labwc".to_string()], &[]);
        let ids: Vec<&str> = apps.iter().map(|app| app.entry.id.as_str()).collect();
        assert_eq!(ids, vec!["nested-tool", "only-system"]);
        assert_eq!(apps[0].entry.name, "Nested Tool");

        let _ = fs::remove_dir_all(&user);
        let _ = fs::remove_dir_all(&system);
    }

    #[test]
    fn uses_localized_name_in_catalog() {
        let dir = temp_dir("locale");
        write_app(
            &dir,
            "files.desktop",
            "[Desktop Entry]\nType=Application\nName=Files\nName[ru]=Файлы\nExec=true\n",
        );
        let apps = load_catalog_from(
            std::slice::from_ref(&dir),
            &["labwc".to_string()],
            &["ru".to_string()],
        );
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].entry.name, "Файлы");

        let _ = fs::remove_dir_all(&dir);
    }
}
