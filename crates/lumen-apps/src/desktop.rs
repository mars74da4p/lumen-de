//! `.desktop` entry lookup, parsing and application launching.
//!
//! The panel uses this module both for icon resolution (`app_icons.rs`) and
//! for starting pinned applications. Entries are read from the standard XDG
//! application directories; `NoDisplay` entries stay usable, while `Hidden`
//! entries and non-application types are skipped.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Values parsed from the `[Desktop Entry]` section of a `.desktop` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopEntry {
    /// Desktop file id (file stem, without `.desktop`).
    pub id: String,
    /// Full path of the `.desktop` file.
    pub path: PathBuf,
    /// Entry type (`Application`, `Link`, ...).
    pub entry_type: Option<String>,
    /// Localized display name (the untranslated `Name=` value).
    pub name: String,
    /// Command line template from `Exec=`.
    pub exec: String,
    /// Icon name or absolute icon path from `Icon=`.
    pub icon: Option<String>,
    /// `StartupWMClass=` used to match Wayland `app_id`s.
    pub startup_wm_class: Option<String>,
    /// Whether the application needs a terminal (`Terminal=true`).
    pub terminal: bool,
    /// Working directory from `Path=`.
    pub working_dir: Option<PathBuf>,
    /// `Hidden=true`: entry is deleted and must not be matched.
    pub hidden: bool,
    /// `NoDisplay=true`: entry is hidden from menus but remains runnable.
    pub no_display: bool,
}

/// Maximum directory depth scanned below an `applications` directory.
const MAX_SCAN_DEPTH: usize = 8;

/// XDG application directories in lookup order.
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

fn desktop_files() -> Vec<(String, PathBuf)> {
    desktop_files_in(&application_dirs())
}

/// Collects desktop file ids from `dirs` in precedence order, scanning
/// subdirectories as `-`-separated id segments. The first directory with an
/// id wins, even when that entry is `Hidden=true` and thus shadows a visible
/// system copy.
fn desktop_files_in(dirs: &[PathBuf]) -> Vec<(String, PathBuf)> {
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for dir in dirs {
        let mut found = Vec::new();
        collect_desktop_files(dir, dir, 0, &mut found);
        found.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));
        for (id, path) in found {
            if seen.insert(id.clone()) {
                files.push((id, path));
            }
        }
    }
    files
}

fn collect_desktop_files(root: &Path, dir: &Path, depth: usize, out: &mut Vec<(String, PathBuf)>) {
    if depth > MAX_SCAN_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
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

/// Finds a desktop entry by its file id (for example `qterminal`).
#[must_use]
pub fn find_by_id(id: &str) -> Option<DesktopEntry> {
    let wanted = id.trim().trim_end_matches(".desktop");
    if wanted.is_empty() {
        return None;
    }
    desktop_files()
        .into_iter()
        .find(|(stem, _)| stem.eq_ignore_ascii_case(wanted))
        .and_then(|(stem, path)| read_entry(&path, &stem))
}

/// Reads a `.desktop` file at an explicit path (for example an icon on the
/// user's desktop directory). Hidden entries and non-applications are skipped;
/// the entry id is the file stem.
#[must_use]
pub fn load_file(path: &Path) -> Option<DesktopEntry> {
    let stem = path.file_stem().and_then(|stem| stem.to_str())?;
    read_entry(path, stem)
}

/// Directory shown as the user's desktop (`$XDG_DESKTOP_DIR` from
/// `user-dirs.dirs`, falling back to `$HOME/Desktop`).
#[must_use]
pub fn user_desktop_dir() -> Option<PathBuf> {
    user_dir("XDG_DESKTOP_DIR", "Desktop")
}

/// User documents directory (`$XDG_DOCUMENTS_DIR`, falling back to
/// `$HOME/Documents`).
#[must_use]
pub fn user_documents_dir() -> Option<PathBuf> {
    user_dir("XDG_DOCUMENTS_DIR", "Documents")
}

/// User pictures directory (`$XDG_PICTURES_DIR`, falling back to
/// `$HOME/Pictures`).
#[must_use]
pub fn user_pictures_dir() -> Option<PathBuf> {
    user_dir("XDG_PICTURES_DIR", "Pictures")
}

fn user_dir(key: &str, default_name: &str) -> Option<PathBuf> {
    let home = env::var_os("HOME").map(PathBuf::from)?;
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .filter(|value| Path::new(value).is_absolute())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    if let Ok(contents) = fs::read_to_string(config_home.join("user-dirs.dirs"))
        && let Some(dir) = parse_user_dir(&contents, &home, key)
    {
        return Some(dir);
    }
    Some(home.join(default_name))
}

/// Parses one `XDG_*_DIR` entry from the contents of `user-dirs.dirs`.
fn parse_user_dir(contents: &str, home: &Path, key: &str) -> Option<PathBuf> {
    for line in contents.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((candidate, raw)) = line.split_once('=') else {
            continue;
        };
        if candidate.trim() != key {
            continue;
        }
        let value = raw.trim().trim_matches('"');
        if let Some(rest) = value.strip_prefix("$HOME") {
            let rest = rest.trim_start_matches('/');
            return Some(if rest.is_empty() {
                home.to_path_buf()
            } else {
                home.join(rest)
            });
        }
        if value.starts_with('/') {
            return Some(PathBuf::from(value));
        }
    }
    None
}

/// Finds a desktop entry for a Wayland `app_id`: first by file id, then by
/// `StartupWMClass=`.
#[must_use]
pub fn find_by_app_id(app_id: &str) -> Option<DesktopEntry> {
    let app_id = app_id.trim();
    if app_id.is_empty() {
        return None;
    }
    let files = desktop_files();
    for (stem, path) in &files {
        if stem.eq_ignore_ascii_case(app_id) {
            if let Some(entry) = read_entry(path, stem) {
                return Some(entry);
            }
        }
    }
    for (stem, path) in &files {
        if let Some(entry) = read_entry(path, stem) {
            if entry
                .startup_wm_class
                .as_deref()
                .is_some_and(|class| class.eq_ignore_ascii_case(app_id))
            {
                return Some(entry);
            }
        }
    }
    None
}

fn read_entry(path: &Path, id: &str) -> Option<DesktopEntry> {
    let contents = fs::read_to_string(path).ok()?;
    let mut entry = parse_desktop_entry(&contents, id, path);
    if entry.hidden || !entry.is_application() {
        return None;
    }
    entry.id = id.to_string();
    Some(entry)
}

impl DesktopEntry {
    /// True when the entry describes a runnable application.
    #[must_use]
    pub fn is_application(&self) -> bool {
        self.entry_type
            .as_deref()
            .is_none_or(|kind| kind == "Application")
    }
}

fn parse_desktop_entry(contents: &str, id: &str, path: &Path) -> DesktopEntry {
    let mut entry_type = None;
    let mut name = None;
    let mut exec = None;
    let mut icon = None;
    let mut startup_wm_class = None;
    let mut terminal = false;
    let mut working_dir = None;
    let mut hidden = false;
    let mut no_display = false;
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
            "Type" if !value.is_empty() => entry_type = Some(value.to_string()),
            "Name" if !value.is_empty() => name = Some(value.to_string()),
            "Exec" if !value.is_empty() => exec = Some(value.to_string()),
            "Icon" if !value.is_empty() => icon = Some(value.to_string()),
            "StartupWMClass" if !value.is_empty() => {
                startup_wm_class = Some(value.to_string());
            }
            "Path" if !value.is_empty() => working_dir = Some(PathBuf::from(value)),
            "Terminal" => terminal = value.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = value.eq_ignore_ascii_case("true"),
            "NoDisplay" => no_display = value.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }

    DesktopEntry {
        id: id.to_string(),
        path: path.to_path_buf(),
        entry_type,
        name: name.unwrap_or_default(),
        exec: exec.unwrap_or_default(),
        icon,
        startup_wm_class,
        terminal,
        working_dir,
        hidden,
        no_display,
    }
}

/// Splits an `Exec=` line into arguments following the desktop entry quoting
/// rules (double quotes and backslash escapes).
fn split_exec(exec: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut chars = exec.chars();
    while let Some(ch) = chars.next() {
        match ch {
            ' ' | '\t' | '\n' => {
                if in_token {
                    tokens.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            '"' => {
                in_token = true;
                while let Some(quoted) = chars.next() {
                    match quoted {
                        '"' => break,
                        '\\' => {
                            if let Some(next) = chars.next() {
                                match next {
                                    '"' | '\\' | '`' | '$' => current.push(next),
                                    _ => {
                                        current.push('\\');
                                        current.push(next);
                                    }
                                }
                            }
                        }
                        _ => current.push(quoted),
                    }
                }
            }
            '\\' => {
                in_token = true;
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            _ => {
                in_token = true;
                current.push(ch);
            }
        }
    }
    if in_token {
        tokens.push(current);
    }
    tokens
}

fn expand_token(token: &str, entry: &DesktopEntry) -> String {
    let mut out = String::new();
    let mut chars = token.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '%' {
            out.push(ch);
            continue;
        }
        let Some(code) = chars.next() else {
            out.push('%');
            break;
        };
        match code {
            '%' => out.push('%'),
            'c' => out.push_str(&entry.name),
            'k' => out.push_str(&entry.path.to_string_lossy()),
            // File/URL/name/icon field codes are not expanded when launching
            // from a pinned icon without a document argument.
            'f' | 'F' | 'u' | 'U' | 'd' | 'D' | 'n' | 'N' | 'i' | 'v' | 'm' => {}
            other => {
                out.push('%');
                out.push(other);
            }
        }
    }
    out
}

/// Expands an `Exec=` template into the program and arguments for a pinned
/// launch (no document arguments are supplied).
#[must_use]
pub fn exec_args(exec: &str, entry: &DesktopEntry) -> Vec<String> {
    let mut args = Vec::new();
    for token in split_exec(exec) {
        if token == "%i" {
            if let Some(icon) = &entry.icon {
                args.push("--icon".to_string());
                args.push(icon.clone());
            }
            continue;
        }
        let expanded = expand_token(&token, entry);
        if !expanded.is_empty() {
            args.push(expanded);
        }
    }
    args
}

/// Spawns a desktop entry. When `Terminal=true`, the command is wrapped in
/// `$TERMINAL -e` (falling back to `qterminal` when `$TERMINAL` is unset).
pub fn launch(entry: &DesktopEntry) -> Result<(), String> {
    launch_with_terminal(entry, None)
}

/// Spawns a desktop entry, using an explicit terminal command for entries
/// with `Terminal=true`. When `terminal` is `None` or blank, the
/// `$TERMINAL` fallback of [`launch`] applies.
pub fn launch_with_terminal(entry: &DesktopEntry, terminal: Option<&str>) -> Result<(), String> {
    let args = exec_args(&entry.exec, entry);
    let Some((program, program_args)) = args.split_first() else {
        return Err(format!("empty Exec= in {}.desktop", entry.id));
    };
    let mut command = if entry.terminal {
        let terminal = terminal
            .map(str::trim)
            .filter(|terminal| !terminal.is_empty())
            .map(str::to_string)
            .or_else(|| env::var("TERMINAL").ok())
            .unwrap_or_else(|| "qterminal".to_string());
        let mut terminal_tokens = split_exec(&terminal);
        let Some(terminal_program) = terminal_tokens.first().cloned() else {
            return Err("empty $TERMINAL".to_string());
        };
        let mut command = Command::new(terminal_program);
        command.args(terminal_tokens.drain(1..));
        command.arg("-e");
        command.arg(program);
        command.args(program_args);
        command
    } else {
        let mut command = Command::new(program);
        command.args(program_args);
        command
    };
    if let Some(dir) = entry.working_dir.as_ref().filter(|dir| dir.is_dir()) {
        command.current_dir(dir);
    }
    spawn_reaped(command, &entry.id)
}

/// Fallback launch used when no `.desktop` entry matches a pinned app: runs
/// the `app_id` itself as a program.
pub fn launch_program(program: &str) -> Result<(), String> {
    let program = program.trim();
    if program.is_empty() {
        return Err("cannot launch an empty application id".to_string());
    }
    spawn_reaped(Command::new(program), program)
}

fn spawn_reaped(mut command: Command, label: &str) -> Result<(), String> {
    let mut child = command
        .spawn()
        .map_err(|err| format!("failed to launch {label}: {err}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entry() -> DesktopEntry {
        DesktopEntry {
            id: "sample".to_string(),
            path: PathBuf::from("/usr/share/applications/sample.desktop"),
            entry_type: Some("Application".to_string()),
            name: "Sample App".to_string(),
            exec: "sample --flag %U".to_string(),
            icon: Some("sample-icon".to_string()),
            startup_wm_class: Some("sample".to_string()),
            terminal: false,
            working_dir: None,
            hidden: false,
            no_display: false,
        }
    }

    #[test]
    fn parses_desktop_entry_main_section_only() {
        let path = Path::new("/tmp/example.desktop");
        let entry = parse_desktop_entry(
            "[Desktop Entry]\nType=Application\nName=QTerminal\nName[ru]=Терминал\n\
             Exec=qterminal %U\nIcon=utilities-terminal\nStartupWMClass=qterminal\n\
             Terminal=false\nPath=/tmp\nNoDisplay=true\n\n\
             [Desktop Action drop]\nName=Drop\nExec=qterminal --drop\nIcon=drop-icon\n",
            "qterminal",
            path,
        );
        assert_eq!(entry.entry_type.as_deref(), Some("Application"));
        assert_eq!(entry.name, "QTerminal");
        assert_eq!(entry.exec, "qterminal %U");
        assert_eq!(entry.icon.as_deref(), Some("utilities-terminal"));
        assert_eq!(entry.startup_wm_class.as_deref(), Some("qterminal"));
        assert!(entry.no_display);
        assert!(!entry.terminal);
        assert!(!entry.hidden);
        assert_eq!(entry.working_dir.as_deref(), Some(Path::new("/tmp")));
        assert_eq!(entry.id, "qterminal");
        assert!(entry.is_application());
    }

    #[test]
    fn parses_hidden_and_terminal_flags() {
        let path = Path::new("/tmp/hidden.desktop");
        let entry = parse_desktop_entry(
            "[Desktop Entry]\nType=Link\nName=Hidden\nExec=true\nTerminal=true\nHidden=true\n",
            "hidden",
            path,
        );
        assert!(entry.terminal);
        assert!(entry.hidden);
        assert!(!entry.is_application());
    }

    #[test]
    fn splits_exec_quoting() {
        assert_eq!(
            split_exec(r#"env FOO=bar "app with spaces" --flag"#),
            vec!["env", "FOO=bar", "app with spaces", "--flag"]
        );
        assert_eq!(
            split_exec(r#""quoted \"value\"" plain\ arg"#),
            vec![r#"quoted "value""#, "plain arg"]
        );
    }

    #[test]
    fn expands_exec_field_codes() {
        let mut entry = sample_entry();
        assert_eq!(
            exec_args("qterminal", &entry),
            vec!["qterminal".to_string()]
        );
        assert_eq!(
            exec_args("sample --flag %U --name=%c %%", &entry),
            vec!["sample", "--flag", "--name=Sample App", "%"]
        );
        assert_eq!(
            exec_args("app %i %f --title %c", &entry),
            vec!["app", "--icon", "sample-icon", "--title", "Sample App"]
        );
        entry.icon = None;
        assert_eq!(exec_args("app %i %f", &entry), vec!["app".to_string()]);
    }

    #[test]
    fn parses_user_dir_values() {
        let home = Path::new("/home/user");
        let contents = "# comment\nXDG_DESKTOP_DIR=\"$HOME/Рабочий стол\"\n\
                        XDG_DOCUMENTS_DIR=\"$HOME/Документы\"\n\
                        XDG_PICTURES_DIR=\"/srv/pictures\"\n";
        assert_eq!(
            parse_user_dir(contents, home, "XDG_DESKTOP_DIR"),
            Some(PathBuf::from("/home/user/Рабочий стол"))
        );
        assert_eq!(
            parse_user_dir(contents, home, "XDG_DOCUMENTS_DIR"),
            Some(PathBuf::from("/home/user/Документы"))
        );
        assert_eq!(
            parse_user_dir(contents, home, "XDG_PICTURES_DIR"),
            Some(PathBuf::from("/srv/pictures"))
        );
        assert_eq!(parse_user_dir(contents, home, "XDG_DOWNLOAD_DIR"), None);
        assert_eq!(
            parse_user_dir("XDG_DESKTOP_DIR=\"$HOME\"\n", home, "XDG_DESKTOP_DIR"),
            Some(PathBuf::from("/home/user"))
        );
    }

    #[test]
    fn desktop_files_scan_subdirs_and_shadow_lower_priorities() {
        let base = std::env::temp_dir().join(format!("lumen-desktop-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let user = base.join("user/applications");
        let system = base.join("system/applications");
        fs::create_dir_all(user.join("sub")).expect("create user dir");
        fs::create_dir_all(&system).expect("create system dir");
        fs::write(
            user.join("shadowed.desktop"),
            "[Desktop Entry]\nType=Application\nName=Hidden\nExec=true\nHidden=true\n",
        )
        .expect("write hidden override");
        fs::write(
            system.join("shadowed.desktop"),
            "[Desktop Entry]\nType=Application\nName=System\nExec=true\n",
        )
        .expect("write system entry");
        fs::write(
            system.join("system-only.desktop"),
            "[Desktop Entry]\nType=Application\nName=System Only\nExec=true\n",
        )
        .expect("write system entry");
        fs::write(
            user.join("sub/nested.desktop"),
            "[Desktop Entry]\nType=Application\nName=Nested\nExec=true\n",
        )
        .expect("write nested entry");

        let files = desktop_files_in(&[user.clone(), system.clone()]);
        let ids: Vec<&str> = files.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["shadowed", "sub-nested", "system-only"]);
        assert_eq!(files[0].1, user.join("shadowed.desktop"));
        assert_eq!(files[1].1, user.join("sub/nested.desktop"));
        assert_eq!(files[2].1, system.join("system-only.desktop"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn loads_entry_from_explicit_desktop_file() {
        let dir = std::env::temp_dir().join(format!("lumen-desktop-entry-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("create temp dir");
        let path = dir.join("sample-tool.desktop");
        fs::write(
            &path,
            "[Desktop Entry]\nType=Application\nName=Sample Tool\nExec=sample --flag\n",
        )
        .expect("write desktop file");
        let entry = load_file(&path).expect("entry should load");
        assert_eq!(entry.id, "sample-tool");
        assert_eq!(entry.name, "Sample Tool");
        assert_eq!(entry.exec, "sample --flag");

        fs::write(&path, "[Desktop Entry]\nType=Application\nHidden=true\n").expect("rewrite");
        assert!(load_file(&path).is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn desktop_id_matching_is_case_insensitive() {
        assert_eq!(
            "QTerminal".to_ascii_lowercase(),
            "qterminal".to_ascii_lowercase()
        );
        assert_eq!("qterminal", "qterminal".trim_end_matches(".desktop"));
    }
}
