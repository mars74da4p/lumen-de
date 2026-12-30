//! `lumen-ctl` — small swiss-army knife for the Lumen desktop shell.
//!
//! Phase 0 commands: `doctor`, `version`, `help`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

use lumen_common::{APP_NAME, LumenPaths, VERSION, banner, desktop_list_contains};

const COMMANDS: &[(&str, &str)] = &[
    ("doctor", "проверить окружение, бинарники и конфиги"),
    ("version", "показать версию Lumen"),
    ("help", "эта справка"),
];

fn main() {
    let command = env::args().nth(1).unwrap_or_else(|| "help".to_owned());
    match command.as_str() {
        "doctor" => doctor(),
        "version" | "-V" | "--version" => println!("{}", banner()),
        "help" | "-h" | "--help" => help(),
        other => {
            eprintln!("lumen-ctl: неизвестная команда `{other}`\n");
            help();
            process::exit(2);
        }
    }
}

fn help() {
    println!("{}", banner());
    println!();
    println!("Использование: lumen-ctl <команда>");
    println!();
    for (name, description) in COMMANDS {
        println!("  {name:<8} {description}");
    }
}

fn doctor() {
    let paths = LumenPaths::from_env();

    println!("{APP_NAME} doctor v{VERSION}");
    println!("{}", "-".repeat(46));

    let os = os_pretty_name().unwrap_or_else(|| "unknown".to_owned());
    println!("OS: {os}");

    let session_type = env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "<unset>".to_owned());
    let desktop = env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "<unset>".to_owned());
    let wayland = env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "<unset>".to_owned());
    println!("Session: type={session_type}, desktop={desktop}, WAYLAND_DISPLAY={wayland}");

    println!();
    println!("Binaries:");
    let wanted_bins: [(&str, &str, bool); 9] = [
        ("labwc", "композитор (обязателен)", true),
        ("lumen-panel", "панель", false),
        ("lumen-wallpaper", "обои", false),
        ("lumen-desktop", "иконки рабочего стола", false),
        ("lumen-launcher", "лаунчер", false),
        ("lumen-notifyd", "демон уведомлений", false),
        ("lumen-session", "супервизор сессии", false),
        ("foot", "терминал по умолчанию", false),
        ("xdg-desktop-portal-wlr", "порталы wlroots", false),
    ];
    for (bin, role, required) in wanted_bins {
        let found = find_in_path(bin).is_some();
        let status = match (found, required) {
            (true, _) => "[ok]",
            (false, true) => "[!!]",
            (false, false) => "[--]",
        };
        if found {
            println!("  {status} {bin}");
        } else {
            println!("  {status} {bin} — {role}");
        }
    }

    println!();
    println!("Configs:");
    let checks: [(&str, PathBuf); 5] = [
        ("labwc rc.xml", paths.labwc_config_dir.join("rc.xml")),
        ("labwc menu.xml", paths.labwc_config_dir.join("menu.xml")),
        ("labwc autostart", paths.labwc_config_dir.join("autostart")),
        ("lumen config.toml", paths.config_file()),
        ("тема labwc Lumen", paths.theme_dir.join("themerc")),
    ];
    for (label, path) in checks {
        let status = if path.is_file() { "[ok]" } else { "[--]" };
        println!("  {status} {label}: {}", path.display());
    }

    let labwc_installed = find_in_path("labwc").is_some();
    let in_wayland = env::var_os("WAYLAND_DISPLAY").is_some();
    let in_labwc = in_wayland && desktop_list_contains(&desktop, "labwc");

    println!();
    if in_labwc {
        println!("Вердикт: labwc-сессия обнаружена — окружение готово.");
    } else if labwc_installed {
        println!(
            "Вердикт: labwc установлен, но текущая сессия не labwc (это нормально для разработки)."
        );
    } else {
        println!("Вердикт: labwc не установлен — это нормально для scaffold-фазы.");
        println!("Подсказка (Arch): sudo pacman -S labwc foot");
    }
}

fn os_pretty_name() -> Option<String> {
    let contents = fs::read_to_string("/etc/os-release").ok()?;
    contents.lines().find_map(|line| {
        line.strip_prefix("PRETTY_NAME=")
            .map(|value| value.trim_matches('"').to_owned())
    })
}

fn find_in_path(bin: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    env::split_paths(&path)
        .map(|dir| dir.join(bin))
        .find(|candidate| is_executable(candidate))
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;

    fs::metadata(path)
        .map(|meta| meta.is_file() && (meta.permissions().mode() & 0o111) != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}
