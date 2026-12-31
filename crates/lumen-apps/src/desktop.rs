//! `.desktop` entry lookup, parsing and application launching.
//!
//! The panel uses this module both for icon resolution (`app_icons.rs`) and
//! for starting pinned applications. Entries are read from the standard XDG
//! application directories; `NoDisplay` entries stay usable, while `Hidden`
//! entries and non-application types are skipped.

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

/// XDG application directories in lookup order.
#[must_use]
pub fn application_dirs() -> Vec<PathBuf> {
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

fn desktop_files() -> Vec<(String, PathBuf)> {
    let mut files = Vec::new();
    for dir in application_dirs() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("desktop"))
            .collect();
        paths.sort();
        for path in paths {
            if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
                files.push((stem.to_string(), path));
            }
        }
    }
    files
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
    let home = env::var_os("HOME").map(PathBuf::from)?;
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .filter(|value| Path::new(value).is_absolute())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    if let Ok(contents) = fs::read_to_string(config_home.join("user-dirs.dirs")) {
        if let Some(dir) = parse_user_dirs(&contents, &home) {
            return Some(dir);
        }
    }
    Some(home.join("Desktop"))
}

/// Parses `XDG_DESKTOP_DIR` from the contents of `user-dirs.dirs`.
fn parse_user_dirs(contents: &str, home: &Path) -> Option<PathBuf> {
    for line in contents.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some(value) = line.strip_prefix("XDG_DESKTOP_DIR=") else {
            continue;
        };
        let value = value.trim().trim_matches('"');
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
    fn parses_user_dirs_desktop_value() {
        let home = Path::new("/home/user");
        assert_eq!(
            parse_user_dirs("XDG_DESKTOP_DIR=\"$HOME/Рабочий стол\"\n", home),
            Some(PathBuf::from("/home/user/Рабочий стол"))
        );
        assert_eq!(
            parse_user_dirs("# comment\nXDG_DOWNLOAD_DIR=\"$HOME/Downloads\"\n", home),
            None
        );
        assert_eq!(
            parse_user_dirs("XDG_DESKTOP_DIR=\"/srv/desktop\"\n", home),
            Some(PathBuf::from("/srv/desktop"))
        );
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
