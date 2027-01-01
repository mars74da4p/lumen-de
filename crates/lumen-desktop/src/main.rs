//! `lumen-desktop` — desktop icons layer-shell service for the Lumen shell.
//!
//! Shows `.desktop` launchers found in the user's desktop directory (usually
//! `~/Desktop`) in a column-major grid on every output, on the `bottom` layer
//! above the wallpaper and below normal windows. The layer surface is rendered
//! into our own ARGB8888 shm buffers (tiny-skia) and covers the whole output,
//! so desktop clicks, rubber-band selection and the desktop/taskbar-style
//! context menus are handled here instead of falling through to labwc.
//!
//! Icons use a Windows 10 style selection: no frame at rest, a light blue
//! highlight on hover and a stronger blue selection frame for selected icons.
//! A double click launches the application. Dragging icons moves them on the
//! grid and saves positions to `desktop.toml`; dragging onto the panel pins
//! the application by writing `pinned.toml`, which the panel hot-reloads.

mod watch;

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs::{self, File};
use std::io;
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping, SwashCache, Weight};
use image::imageops::FilterType;
use layershellev::calloop::channel::channel;
use layershellev::id::Id;
use layershellev::reexport::wayland_client::WEnum;
use layershellev::reexport::{Anchor, KeyboardInteractivity, Layer};
use layershellev::{DispatchMessage, LayerShellEvent, RefreshRequest, ReturnData, WindowState};
use lumen_apps::app_icons::{self, AppIcon};
use lumen_apps::desktop::{self, DesktopEntry};
use lumen_apps::pinned::{PinnedApp, PinnedStore};
use lumen_common::motion::{Fade, ease_out_cubic};
use lumen_common::{LumenPaths, VERSION};
use lumen_config::{Config, PanelPosition};
use serde::{Deserialize, Serialize};
use tiny_skia::{
    Color, FilterQuality, Paint, PathBuilder, Pattern, Pixmap, PixmapPaint, PixmapRef, Rect,
    SpreadMode, Stroke, Transform,
};
use wayland_client::QueueHandle;
use wayland_client::protocol::wl_pointer::ButtonState;
use wayland_client::protocol::wl_shm::{Format, WlShm};

const APP_ID: &str = "lumen-desktop";
const ICON_SIZE: f32 = 48.0;
const CELL_WIDTH: f32 = 88.0;
const CELL_HEIGHT: f32 = 92.0;
const CELL_GAP: f32 = 4.0;
const DESKTOP_PADDING: f32 = 12.0;
const ICON_TOP: f32 = 8.0;
const LABEL_TOP: f32 = 60.0;
const LABEL_HEIGHT: f32 = 18.0;
const LABEL_FONT_SIZE: f32 = 12.0;
const LABEL_MARGIN: f32 = 4.0;
const DRAG_THRESHOLD: f32 = 8.0;
const SELECTION_THRESHOLD: f32 = 4.0;
const PANEL_DROP_TOLERANCE: f32 = 6.0;
const DOUBLE_CLICK_MS: u32 = 400;
/// Context menu reveal duration and subtle slide distance.
const MENU_REVEAL_DURATION: Duration = Duration::from_millis(120);
const MENU_REVEAL_SLIDE: f32 = 4.0;
const FALLBACK_ROWS: usize = 11;
const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const LABEL_INITIAL_CHARS: usize = 24;

const MENU_FONT_SIZE: f32 = 13.0;
const MENU_ITEM_HEIGHT: f32 = 28.0;
const MENU_SEPARATOR_HEIGHT: f32 = 9.0;
const MENU_PADDING_X: f32 = 16.0;
const MENU_PADDING_Y: f32 = 4.0;
const MENU_MIN_WIDTH: f32 = 220.0;
const MENU_SCREEN_MARGIN: f32 = 8.0;

type CellRect = (f32, f32, f32, f32);

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("[lumen-desktop] {err}");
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
    let desktop_dir = desktop::user_desktop_dir().unwrap_or_default();

    let state: WindowState<Desktop> = WindowState::new(APP_ID)
        .with_allscreens()
        .with_anchor(Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right)
        .with_layer(Layer::Bottom)
        .with_size((0, 0))
        .with_exclusive_zone(-1)
        .with_keyboard_interacivity(KeyboardInteractivity::None)
        .build()?;

    let app = Desktop::new(config, config_path.clone(), desktop_dir.clone())?;
    let _ = APP.set(Mutex::new(app));

    let (sender, messages) = channel::<UserMessage>();
    watch::spawn_config_watcher(config_path, sender.clone());
    watch::spawn_dir_watcher(desktop_dir, sender.clone());
    watch::spawn_signal_watcher(sender.clone());
    let wake = Arc::new(watch::AnimationWake::default());
    let _ = ANIMATION_WAKE.set(wake.clone());
    watch::spawn_animation_ticker(sender, wake);

    state.running_with_proxy(messages, event_handler)?;
    Ok(())
}

/// Single shared service state. layershellev binds data per surface, while the
/// desktop keeps one icon list, selection, drag state and font/render cache for
/// all outputs.
static APP: OnceLock<Mutex<Desktop>> = OnceLock::new();
static ANIMATION_WAKE: OnceLock<Arc<watch::AnimationWake>> = OnceLock::new();

/// Keeps the animation ticker running only while a transition is visible.
fn sync_animation_request() {
    let active = with_app(|app| app.animating()).unwrap_or(false);
    if let Some(wake) = ANIMATION_WAKE.get() {
        wake.set(active);
    }
}

fn with_app<R>(f: impl FnOnce(&mut Desktop) -> R) -> Option<R> {
    let app = APP.get()?;
    let mut guard = app.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    Some(f(&mut guard))
}

#[derive(Debug, Clone, Copy)]
enum UserMessage {
    ConfigChanged,
    DesktopChanged,
    Signal,
    AnimationTick,
}

struct DesktopItem {
    entry: DesktopEntry,
    icon: Option<AppIcon>,
    icon_key: String,
    label: String,
}

impl DesktopItem {
    fn new(entry: DesktopEntry) -> Self {
        let icon = app_icons::resolve_entry(&entry);
        let icon_key = match &icon {
            Some(AppIcon::Svg(path)) => format!("svg:{}", path.display()),
            Some(AppIcon::Png(path)) => format!("png:{}", path.display()),
            None => format!("initial:{}", entry.name),
        };
        let label = initial_label(&entry.name);
        Self {
            entry,
            icon,
            icon_key,
            label,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PositionsFile {
    #[serde(default)]
    icon: Vec<IconPosition>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IconPosition {
    desktop_id: String,
    column: u32,
    row: u32,
}

fn load_positions(path: &Path) -> HashMap<String, (u32, u32)> {
    let mut positions = HashMap::new();
    let Ok(text) = fs::read_to_string(path) else {
        return positions;
    };
    match toml::from_str::<PositionsFile>(&text) {
        Ok(file) => {
            for entry in file.icon {
                if !entry.desktop_id.trim().is_empty() {
                    positions.insert(entry.desktop_id, (entry.column, entry.row));
                }
            }
        }
        Err(err) => eprintln!(
            "[lumen-desktop] failed to parse {}: {err}; ignoring saved icon positions",
            path.display()
        ),
    }
    positions
}

fn save_positions(
    path: &Path,
    items: &[DesktopItem],
    positions: &HashMap<String, (u32, u32)>,
) -> Result<(), String> {
    let mut entries: Vec<IconPosition> = items
        .iter()
        .filter_map(|item| {
            positions
                .get(&item.entry.id)
                .map(|&(column, row)| IconPosition {
                    desktop_id: item.entry.id.clone(),
                    column,
                    row,
                })
        })
        .collect();
    entries.sort_by(|a, b| (a.column, a.row, &a.desktop_id).cmp(&(b.column, b.row, &b.desktop_id)));
    let body =
        toml::to_string_pretty(&PositionsFile { icon: entries }).map_err(|err| err.to_string())?;
    let text = format!("# Lumen desktop icon positions.\n{body}");
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|err| format!("{}: {err}", parent.display()))?;
    }
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("desktop.toml");
    let tmp = path.with_file_name(format!(".{file_name}.tmp"));
    fs::write(&tmp, text).map_err(|err| format!("{}: {err}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|err| {
        let _ = fs::remove_file(&tmp);
        format!("{}: {err}", path.display())
    })
}

struct ShmSurface {
    file: File,
    width: u32,
    height: u32,
    scale: u32,
}

struct IconPress {
    unit: Id,
    index: usize,
    start: (f32, f32),
    ctrl: bool,
}

struct EmptyPress {
    unit: Id,
    start: (f32, f32),
    /// Selection that existed before the rubber band started. Ctrl+band adds
    /// to it; a plain band replaces it with the icons currently intersected.
    base_selection: Vec<usize>,
}

enum ActivePress {
    Icon(IconPress),
    Empty(EmptyPress),
}

struct DragState {
    unit: Id,
    primary: usize,
    indices: Vec<usize>,
    grab: (f32, f32),
    pos: (f32, f32),
}

struct SelectionBox {
    unit: Id,
    start: (f32, f32),
    current: (f32, f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    Launch(usize),
    Pin(usize),
    Unpin(usize),
    OpenLocation(usize),
    Delete(usize),
    Refresh,
    AutoArrange,
    OpenTerminal,
}

#[derive(Debug, Clone)]
struct MenuEntry {
    label: Option<String>,
    action: MenuAction,
    enabled: bool,
    default: bool,
    y: f32,
    height: f32,
}

#[derive(Debug, Clone)]
struct ContextMenu {
    unit: Id,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    entries: Vec<MenuEntry>,
    hovered: Option<usize>,
}

impl ContextMenu {
    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.width && y >= self.y && y <= self.y + self.height
    }

    fn item_at(&self, x: f32, y: f32) -> Option<usize> {
        if !self.contains(x, y) {
            return None;
        }
        let local = y - self.y;
        self.entries.iter().position(|entry| {
            entry.label.is_some()
                && entry.enabled
                && local >= entry.y
                && local < entry.y + entry.height
        })
    }

    fn item_action(&self, x: f32, y: f32) -> Option<MenuAction> {
        self.item_at(x, y).map(|index| self.entries[index].action)
    }
}

enum MenuKind {
    Desktop,
    Icon(usize),
}

struct Desktop {
    config: Config,
    config_path: PathBuf,
    desktop_dir: PathBuf,
    items: Vec<DesktopItem>,
    positions: HashMap<String, (u32, u32)>,
    icon_cache: HashMap<String, Pixmap>,
    label_cache: HashMap<(usize, u32), Pixmap>,
    menu_text_cache: HashMap<(String, bool, u32), Pixmap>,
    surfaces: HashMap<Id, ShmSurface>,
    hover: HashMap<Id, (f32, f32)>,
    press: Option<ActivePress>,
    drag: Option<DragState>,
    selection: Vec<usize>,
    selection_box: Option<SelectionBox>,
    menu: Option<ContextMenu>,
    /// Smooth hover highlights for desktop icons and context menu rows.
    hover_fade: Fade<usize>,
    menu_hover_fade: Fade<usize>,
    /// Progress of the context menu reveal (`0.0`..=`1.0`).
    menu_reveal: f32,
    /// Timestamp of the previous animation frame.
    animation_last: Option<Instant>,
    last_click: Option<(Id, usize, u32)>,
    ctrl: bool,
    font_system: FontSystem,
    swash: SwashCache,
}

impl Desktop {
    fn new(config: Config, config_path: PathBuf, desktop_dir: PathBuf) -> io::Result<Self> {
        let items = load_items(&desktop_dir);
        let positions = load_positions(&positions_path(&config_path));
        let animations = config.ui.animations;
        Ok(Self {
            config,
            config_path,
            desktop_dir,
            items,
            positions,
            icon_cache: HashMap::new(),
            label_cache: HashMap::new(),
            menu_text_cache: HashMap::new(),
            surfaces: HashMap::new(),
            hover: HashMap::new(),
            press: None,
            drag: None,
            selection: Vec::new(),
            selection_box: None,
            menu: None,
            hover_fade: Fade::new(animations),
            menu_hover_fade: Fade::new(animations),
            menu_reveal: 1.0,
            animation_last: None,
            last_click: None,
            ctrl: false,
            font_system: FontSystem::new(),
            swash: SwashCache::new(),
        })
    }

    fn positions_path(&self) -> PathBuf {
        positions_path(&self.config_path)
    }

    fn store_path(&self) -> PathBuf {
        self.config_path.with_file_name("pinned.toml")
    }

    fn reload_config(&mut self) {
        match lumen_config::load(&self.config_path) {
            Ok(config) => {
                self.config = config;
                let animations = self.config.ui.animations;
                self.hover_fade.set_enabled(animations);
                self.menu_hover_fade.set_enabled(animations);
                if !animations {
                    self.menu_reveal = 1.0;
                }
                eprintln!(
                    "[lumen-desktop] configuration reloaded from {}",
                    self.config_path.display()
                );
            }
            Err(err) => eprintln!(
                "[lumen-desktop] failed to reload {}: {err}; keeping previous config",
                self.config_path.display()
            ),
        }
    }

    fn close_menu(&mut self) {
        self.menu = None;
        self.menu_hover_fade.clear();
        self.menu_reveal = 1.0;
        self.animation_last = None;
    }

    fn reload_items(&mut self) {
        self.items = load_items(&self.desktop_dir);
        self.positions = load_positions(&self.positions_path());
        self.label_cache.clear();
        self.hover.clear();
        self.hover_fade.clear();
        self.press = None;
        self.drag = None;
        self.selection.clear();
        self.selection_box = None;
        self.close_menu();
        self.last_click = None;
    }

    fn rows_for_unit(&self, unit: Id) -> usize {
        self.surfaces.get(&unit).map_or(FALLBACK_ROWS, |surface| {
            rows_for_height(surface.height as f32)
        })
    }

    fn surface_size(&self, unit: Id) -> (f32, f32) {
        self.surfaces
            .get(&unit)
            .map_or((1920.0, 1080.0), |surface| {
                (surface.width as f32, surface.height as f32)
            })
    }

    fn layout_for(&self, rows: usize) -> (Vec<(u32, u32)>, Vec<CellRect>) {
        let cells = layout_cells(&self.items, &self.positions, rows);
        let rects = cells
            .iter()
            .map(|&(col, row)| cell_rect(col, row))
            .collect();
        (cells, rects)
    }

    fn hit_test(&self, unit: Id, x: f32, y: f32) -> Option<usize> {
        let rows = self.rows_for_unit(unit);
        let (_, rects) = self.layout_for(rows);
        hit_test_rects(&rects, x, y)
    }

    fn hovered_index(&self, unit: Id) -> Option<usize> {
        let &(x, y) = self.hover.get(&unit)?;
        self.hit_test(unit, x, y)
    }

    fn is_selected(&self, index: usize) -> bool {
        self.selection.contains(&index)
    }

    fn select_only(&mut self, index: usize) {
        self.selection.clear();
        self.selection.push(index);
    }

    fn item_is_pinned(&self, index: usize) -> bool {
        let Some(item) = self.items.get(index) else {
            return false;
        };
        let pin = pin_from_entry(&item.entry);
        let store = PinnedStore::load(self.store_path());
        store.apps().iter().any(|existing| {
            existing.matches(&pin.app_id)
                || pin.desktop_id.as_deref().is_some_and(|desktop_id| {
                    existing
                        .desktop_id
                        .as_deref()
                        .is_some_and(|id| id.eq_ignore_ascii_case(desktop_id))
                })
        })
    }

    fn open_menu(&mut self, unit: Id, kind: MenuKind, pos: (f32, f32)) {
        let specs: Vec<(Option<&'static str>, MenuAction, bool)> = match kind {
            MenuKind::Desktop => vec![
                (Some("Обновить"), MenuAction::Refresh, false),
                (Some("Упорядочить значки"), MenuAction::AutoArrange, false),
                (None, MenuAction::Refresh, false),
                (Some("Открыть терминал"), MenuAction::OpenTerminal, false),
            ],
            MenuKind::Icon(index) => {
                let pinned = self.item_is_pinned(index);
                vec![
                    (Some("Открыть"), MenuAction::Launch(index), true),
                    (None, MenuAction::Launch(index), false),
                    (
                        Some(if pinned {
                            "Открепить от панели задач"
                        } else {
                            "Закрепить на панели задач"
                        }),
                        if pinned {
                            MenuAction::Unpin(index)
                        } else {
                            MenuAction::Pin(index)
                        },
                        false,
                    ),
                    (None, MenuAction::Launch(index), false),
                    (
                        Some("Открыть расположение"),
                        MenuAction::OpenLocation(index),
                        false,
                    ),
                    (None, MenuAction::Launch(index), false),
                    (
                        Some("Удалить с рабочего стола"),
                        MenuAction::Delete(index),
                        false,
                    ),
                ]
            }
        };

        let mut max_text = 0.0_f32;
        for &(label, _, default) in &specs {
            if let Some(label) = label {
                max_text = max_text.max(measure_text(
                    &mut self.font_system,
                    label,
                    MENU_FONT_SIZE,
                    default,
                ));
            }
        }
        let width = (max_text + 2.0 * MENU_PADDING_X).max(MENU_MIN_WIDTH);
        let mut y_cursor = MENU_PADDING_Y;
        let mut entries = Vec::with_capacity(specs.len());
        for (label, action, default) in specs {
            let height = if label.is_some() {
                MENU_ITEM_HEIGHT
            } else {
                MENU_SEPARATOR_HEIGHT
            };
            entries.push(MenuEntry {
                label: label.map(str::to_string),
                action,
                enabled: true,
                default,
                y: y_cursor,
                height,
            });
            y_cursor += height;
        }
        let height = y_cursor + MENU_PADDING_Y;

        let (surface_w, surface_h) = self.surface_size(unit);
        let panel = &self.config.panel;
        let panel_h = panel.height as f32 + panel.margin.max(0) as f32;
        let left = MENU_SCREEN_MARGIN;
        let right = (surface_w - MENU_SCREEN_MARGIN).max(left + width);
        let (top, bottom) = match panel.position {
            PanelPosition::Top => (panel_h + MENU_SCREEN_MARGIN, surface_h - MENU_SCREEN_MARGIN),
            PanelPosition::Bottom => (MENU_SCREEN_MARGIN, surface_h - panel_h - MENU_SCREEN_MARGIN),
        };
        let max_x = (right - width).max(left);
        let max_y = (bottom - height).max(top);
        let x = pos.0.round().clamp(left, max_x);
        let y = pos.1.round().clamp(top, max_y);

        self.menu = Some(ContextMenu {
            unit,
            x,
            y,
            width,
            height,
            entries,
            hovered: None,
        });
        self.menu_hover_fade.clear();
        if self.config.ui.animations {
            self.menu_reveal = 0.0;
            self.animation_last = Some(Instant::now());
        } else {
            self.menu_reveal = 1.0;
        }
    }

    fn execute_menu_action(&mut self, action: MenuAction) {
        match action {
            MenuAction::Launch(index) => {
                if let Some(item) = self.items.get(index)
                    && let Err(err) = desktop::launch(&item.entry)
                {
                    eprintln!("[lumen-desktop] failed to launch {}: {err}", item.entry.id);
                }
            }
            MenuAction::Pin(index) => self.pin_item(index),
            MenuAction::Unpin(index) => self.unpin_item(index),
            MenuAction::OpenLocation(index) => {
                let dir = self
                    .items
                    .get(index)
                    .and_then(|item| item.entry.path.parent())
                    .filter(|dir| dir.is_dir())
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| self.desktop_dir.clone());
                self.spawn_command(location_command(&dir), "xdg-open");
            }
            MenuAction::Delete(index) => self.delete_item(index),
            MenuAction::Refresh => self.reload_items(),
            MenuAction::AutoArrange => self.auto_arrange(),
            MenuAction::OpenTerminal => {
                let cached = env::var("TERMINAL").unwrap_or_default();
                let terminal = if cached.trim().is_empty() {
                    "qterminal".to_string()
                } else {
                    cached
                };
                let mut tokens = terminal.split_whitespace();
                let Some(program) = tokens.next() else {
                    eprintln!("[lumen-desktop] empty $TERMINAL");
                    return;
                };
                let args: Vec<&str> = tokens.collect();
                let dir = self.desktop_dir.clone();
                self.spawn_detached(program, &args, Some(&dir), program);
            }
        }
    }

    fn delete_item(&mut self, index: usize) {
        self.delete_item_with(index, trash_desktop_file);
    }

    fn delete_item_with(&mut self, index: usize, remove: impl FnOnce(&Path) -> io::Result<()>) {
        let Some(item) = self.items.get(index) else {
            return;
        };
        let path = item.entry.path.clone();
        let id = item.entry.id.clone();
        if let Err(err) = remove(&path) {
            eprintln!("[lumen-desktop] failed to remove {}: {err}", path.display());
            return;
        }

        self.items.remove(index);
        self.positions.remove(&id);
        self.label_cache.clear();
        self.hover.clear();
        self.hover_fade.clear();
        self.press = None;
        self.drag = None;
        self.selection.clear();
        self.selection_box = None;
        self.close_menu();
        self.last_click = None;
        if let Err(err) = save_positions(&self.positions_path(), &self.items, &self.positions) {
            eprintln!("[lumen-desktop] failed to save icon positions: {err}");
        }
    }

    fn spawn_detached(&self, program: &str, args: &[&str], dir: Option<&Path>, label: &str) {
        let mut command = Command::new(program);
        command.args(args);
        if let Some(dir) = dir.filter(|dir| dir.is_dir()) {
            command.current_dir(dir);
        }
        self.spawn_command(command, label);
    }

    fn spawn_command(&self, mut command: Command, label: &str) {
        match command.spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
            Err(err) => eprintln!("[lumen-desktop] failed to launch {label}: {err}"),
        }
    }

    fn auto_arrange(&mut self) {
        self.items.sort_by(|a, b| {
            a.entry
                .name
                .to_lowercase()
                .cmp(&b.entry.name.to_lowercase())
                .then_with(|| a.entry.id.cmp(&b.entry.id))
        });
        self.positions.clear();
        self.label_cache.clear();
        self.selection.clear();
        self.close_menu();
        if let Err(err) = save_positions(&self.positions_path(), &self.items, &self.positions) {
            eprintln!("[lumen-desktop] failed to save icon positions: {err}");
        }
    }

    fn apply_layout_cells(&mut self, cells: &[(u32, u32)]) {
        self.positions = self
            .items
            .iter()
            .zip(cells.iter())
            .map(|(item, &(column, row))| (item.entry.id.clone(), (column, row)))
            .collect();
        if let Err(err) = save_positions(&self.positions_path(), &self.items, &self.positions) {
            eprintln!("[lumen-desktop] failed to save icon positions: {err}");
        }
    }

    fn pointer_moved(&mut self, unit: Id, x: f32, y: f32, motion: bool) -> bool {
        let old_hover_index = self.hovered_index(unit);
        let old_menu_hover = self
            .menu
            .as_ref()
            .filter(|menu| menu.unit == unit)
            .and_then(|menu| menu.hovered);
        self.hover.insert(unit, (x, y));
        let mut redraw = false;

        if let Some(menu) = self.menu.as_mut()
            && menu.unit == unit
        {
            let hovered = menu.item_at(x, y);
            if hovered != menu.hovered {
                menu.hovered = hovered;
                redraw = true;
            }
        }

        if motion {
            let icon_press = match &self.press {
                Some(ActivePress::Icon(press)) if press.unit == unit && self.drag.is_none() => {
                    Some((press.index, press.start))
                }
                _ => None,
            };
            if let Some((index, start)) = icon_press {
                let dx = x - start.0;
                let dy = y - start.1;
                if dx * dx + dy * dy >= DRAG_THRESHOLD * DRAG_THRESHOLD {
                    let rows = self.rows_for_unit(unit);
                    let (_, rects) = self.layout_for(rows);
                    if let Some(&(cx, cy, _, _)) = rects.get(index) {
                        let indices = if self.is_selected(index) {
                            self.selection.clone()
                        } else {
                            vec![index]
                        };
                        self.drag = Some(DragState {
                            unit,
                            primary: index,
                            indices,
                            grab: (start.0 - cx, start.1 - cy),
                            pos: (x, y),
                        });
                        redraw = true;
                    }
                }
            }
            let empty_press = match &self.press {
                Some(ActivePress::Empty(press))
                    if press.unit == unit && self.selection_box.is_none() =>
                {
                    Some(press.start)
                }
                _ => None,
            };
            if let Some(start) = empty_press {
                let dx = x - start.0;
                let dy = y - start.1;
                if dx * dx + dy * dy >= SELECTION_THRESHOLD * SELECTION_THRESHOLD {
                    self.selection_box = Some(SelectionBox {
                        unit,
                        start,
                        current: (x, y),
                    });
                    redraw = true;
                }
            }
        }

        if let Some(drag) = self.drag.as_mut()
            && drag.unit == unit
        {
            drag.pos = (x, y);
            redraw = true;
        }
        if let Some(selection) = self.selection_box.as_mut()
            && selection.unit == unit
        {
            selection.current = (x, y);
            self.update_selection_preview(unit);
            redraw = true;
        }
        let new_hover_index = self.hovered_index(unit);
        if new_hover_index != old_hover_index {
            self.hover_fade.set_target(new_hover_index);
            redraw = true;
        }
        let new_menu_hover = self
            .menu
            .as_ref()
            .filter(|menu| menu.unit == unit)
            .and_then(|menu| menu.item_at(x, y));
        if new_menu_hover != old_menu_hover {
            self.menu_hover_fade.set_target(new_menu_hover);
            redraw = true;
        }
        redraw
    }

    fn pointer_left(&mut self, unit: Id) -> bool {
        let mut redraw = self.hover.remove(&unit).is_some();
        if redraw {
            self.hover_fade.set_target(None);
        }
        if let Some(menu) = self.menu.as_mut()
            && menu.unit == unit
            && menu.hovered.take().is_some()
        {
            redraw = true;
        }
        if self.menu.as_ref().is_some_and(|menu| menu.unit == unit) {
            self.menu_hover_fade.set_target(None);
        }
        redraw
            || self.drag.as_ref().is_some_and(|drag| drag.unit == unit)
            || self
                .selection_box
                .as_ref()
                .is_some_and(|selection| selection.unit == unit)
    }

    /// Updates the selection while a rubber band is being dragged so icons
    /// pick up their blue selection frames immediately, not only on release.
    fn update_selection_preview(&mut self, unit: Id) -> bool {
        let Some(selection) = self
            .selection_box
            .as_ref()
            .filter(|selection| selection.unit == unit)
        else {
            return false;
        };
        let (start, current, base) = match self.press.as_ref() {
            Some(ActivePress::Empty(press)) if press.unit == unit => (
                selection.start,
                selection.current,
                press.base_selection.as_slice(),
            ),
            _ => return false,
        };
        let rows = self.rows_for_unit(unit);
        let (_, rects) = self.layout_for(rows);
        let next = selection_result(&rects, start, current, base);
        if self.selection == next {
            return false;
        }
        self.selection = next;
        true
    }

    fn pointer_press(&mut self, unit: Id, button: u32, time: u32) -> bool {
        let Some(&pos) = self.hover.get(&unit) else {
            return false;
        };

        if let Some(menu) = self.menu.as_ref() {
            if menu.unit == unit && menu.contains(pos.0, pos.1) {
                if button == BTN_LEFT {
                    let action = menu.item_action(pos.0, pos.1);
                    if let Some(action) = action {
                        self.close_menu();
                        self.execute_menu_action(action);
                        return true;
                    }
                    return false;
                }
                if button == BTN_RIGHT {
                    self.close_menu();
                    return true;
                }
                return false;
            }
        }
        if self.menu.is_some() {
            if button == BTN_LEFT {
                self.close_menu();
                return true;
            }
            self.close_menu();
        }

        match button {
            BTN_RIGHT => {
                self.press = None;
                self.drag = None;
                self.selection_box = None;
                self.last_click = None;
                match self.hit_test(unit, pos.0, pos.1) {
                    Some(index) => {
                        self.select_only(index);
                        self.open_menu(unit, MenuKind::Icon(index), pos);
                    }
                    None => self.open_menu(unit, MenuKind::Desktop, pos),
                }
                true
            }
            BTN_LEFT => {
                if let Some(index) = self.hit_test(unit, pos.0, pos.1) {
                    let ctrl = self.ctrl;
                    if !ctrl && !self.is_selected(index) {
                        self.select_only(index);
                    }
                    self.press = Some(ActivePress::Icon(IconPress {
                        unit,
                        index,
                        start: pos,
                        ctrl,
                    }));
                    self.drag = None;
                    self.selection_box = None;
                    let _ = time;
                    true
                } else {
                    let ctrl = self.ctrl;
                    if !ctrl {
                        self.selection.clear();
                    }
                    let base_selection = self.selection.clone();
                    self.press = Some(ActivePress::Empty(EmptyPress {
                        unit,
                        start: pos,
                        base_selection,
                    }));
                    self.drag = None;
                    self.selection_box = None;
                    self.last_click = None;
                    true
                }
            }
            _ => false,
        }
    }

    fn pointer_release(&mut self, unit: Id, time: u32) -> bool {
        let Some(press) = self.press.take() else {
            return false;
        };
        let drag = self.drag.take();
        match press {
            ActivePress::Icon(press) => {
                if press.unit != unit {
                    return false;
                }
                if let Some(drag) = drag {
                    if drag.unit == unit {
                        let pos = self.hover.get(&unit).copied().unwrap_or(drag.pos);
                        let (surface_w, surface_h) = self.surface_size(unit);
                        if over_panel_at(&self.config, surface_w as u32, surface_h as u32, pos) {
                            for &index in &drag.indices {
                                self.pin_item(index);
                            }
                        } else {
                            let target = grid_cell_at(
                                self.rows_for_unit(unit),
                                surface_w,
                                surface_h,
                                pos.0,
                                pos.1,
                            );
                            let rows = self.rows_for_unit(unit);
                            let max_col = max_cols(surface_w).saturating_sub(1);
                            let (cells, _) = self.layout_for(rows);
                            let moved = move_cells(
                                rows,
                                max_col,
                                &cells,
                                &drag.indices,
                                drag.primary,
                                target,
                            );
                            self.apply_layout_cells(&moved);
                        }
                    }
                    return true;
                }

                let release_pos = self.hover.get(&unit).copied().unwrap_or(press.start);
                let same_cell =
                    self.hit_test(unit, release_pos.0, release_pos.1) == Some(press.index);
                if same_cell {
                    if press.ctrl {
                        if let Some(position) = self
                            .selection
                            .iter()
                            .position(|&index| index == press.index)
                        {
                            self.selection.remove(position);
                        } else {
                            self.selection.push(press.index);
                        }
                        self.last_click = None;
                    } else {
                        let is_double =
                            self.last_click
                                .is_some_and(|(last_unit, last_index, last_time)| {
                                    last_unit == unit
                                        && last_index == press.index
                                        && time.wrapping_sub(last_time) <= DOUBLE_CLICK_MS
                                });
                        self.select_only(press.index);
                        if is_double {
                            self.last_click = None;
                            if let Some(item) = self.items.get(press.index)
                                && let Err(err) = desktop::launch(&item.entry)
                            {
                                eprintln!(
                                    "[lumen-desktop] failed to launch {}: {err}",
                                    item.entry.id
                                );
                            }
                        } else {
                            self.last_click = Some((unit, press.index, time));
                        }
                    }
                } else {
                    self.last_click = None;
                }
                true
            }
            ActivePress::Empty(press) => {
                if press.unit != unit {
                    return false;
                }
                if let Some(selection) = self.selection_box.take() {
                    if selection.unit == unit {
                        let rows = self.rows_for_unit(unit);
                        let (_, rects) = self.layout_for(rows);
                        self.selection = selection_result(
                            &rects,
                            selection.start,
                            selection.current,
                            &press.base_selection,
                        );
                    }
                }
                self.last_click = None;
                true
            }
        }
    }

    fn pin_item(&mut self, index: usize) {
        let Some(item) = self.items.get(index) else {
            return;
        };
        let pin = pin_from_entry(&item.entry);
        let path = self.store_path();
        let mut store = PinnedStore::load(path);
        if store.apps().iter().any(|existing| {
            existing.matches(&pin.app_id)
                || pin.desktop_id.as_deref().is_some_and(|desktop_id| {
                    existing
                        .desktop_id
                        .as_deref()
                        .is_some_and(|id| id.eq_ignore_ascii_case(desktop_id))
                })
        }) {
            return;
        }
        if store.pin(pin)
            && let Err(err) = store.save()
        {
            eprintln!(
                "[lumen-desktop] failed to save {}: {err}",
                store.path().display()
            );
        }
    }

    fn unpin_item(&mut self, index: usize) {
        let Some(item) = self.items.get(index) else {
            return;
        };
        let pin = pin_from_entry(&item.entry);
        let mut store = PinnedStore::load(self.store_path());
        let matching: Vec<String> = store
            .apps()
            .iter()
            .filter(|existing| {
                existing.matches(&pin.app_id)
                    || pin.desktop_id.as_deref().is_some_and(|desktop_id| {
                        existing
                            .desktop_id
                            .as_deref()
                            .is_some_and(|id| id.eq_ignore_ascii_case(desktop_id))
                    })
            })
            .map(|existing| existing.app_id.clone())
            .collect();
        let mut changed = false;
        for app_id in matching {
            changed |= store.unpin(&app_id);
        }
        if changed && let Err(err) = store.save() {
            eprintln!(
                "[lumen-desktop] failed to save {}: {err}",
                store.path().display()
            );
        }
    }

    fn prepare_caches(&mut self, scale: u32) {
        let keys: Vec<String> = self
            .items
            .iter()
            .map(|item| item.icon_key.clone())
            .collect();
        for (index, key) in keys.iter().enumerate() {
            if !self.icon_cache.contains_key(key) {
                let icon = self.items[index].icon.clone();
                let name = self.items[index].entry.name.clone();
                let pixmap = icon.as_ref().and_then(load_icon).unwrap_or_else(|| {
                    render_initial_icon(&mut self.font_system, &mut self.swash, &name)
                });
                self.icon_cache.insert(key.clone(), pixmap);
            }
            let label_key = (index, scale);
            if !self.label_cache.contains_key(&label_key) {
                let label = self.items[index].label.clone();
                let pixmap = render_label(&mut self.font_system, &mut self.swash, &label, scale);
                self.label_cache.insert(label_key, pixmap);
            }
        }
    }

    fn prepare_menu_texts(&mut self, scale: u32) {
        let Some(menu) = self.menu.as_ref() else {
            return;
        };
        let labels: Vec<(String, bool)> = menu
            .entries
            .iter()
            .filter_map(|entry| {
                entry
                    .label
                    .as_ref()
                    .map(|label| (label.clone(), entry.default))
            })
            .collect();
        for (label, bold) in labels {
            let key = (label.clone(), bold, scale);
            if !self.menu_text_cache.contains_key(&key) {
                let pixmap =
                    render_menu_text(&mut self.font_system, &mut self.swash, &label, scale, bold);
                self.menu_text_cache.insert(key, pixmap);
            }
        }
    }

    /// True while any hover, menu hover or menu reveal transition is running.
    fn animating(&self) -> bool {
        self.hover_fade.animating()
            || self.menu_hover_fade.animating()
            || (self.menu.is_some() && self.config.ui.animations && self.menu_reveal < 1.0)
    }

    /// Advances active transitions; returns whether a frame should be drawn.
    fn advance_animation(&mut self, now: Instant) -> bool {
        if !self.config.ui.animations {
            self.animation_last = None;
            self.menu_reveal = 1.0;
            return false;
        }
        let was_animating = self.animating();
        if !was_animating {
            self.animation_last = None;
            return false;
        }
        let dt = self
            .animation_last
            .map_or(16, |last| {
                now.saturating_duration_since(last).as_millis().min(64) as u64
            })
            .max(1);
        self.animation_last = Some(now);
        let dt = Duration::from_millis(dt);
        self.hover_fade.advance(dt);
        self.menu_hover_fade.advance(dt);
        if self.menu.is_some() && self.menu_reveal < 1.0 {
            self.menu_reveal =
                (self.menu_reveal + dt.as_secs_f32() / MENU_REVEAL_DURATION.as_secs_f32()).min(1.0);
        }
        if !self.animating() {
            self.animation_last = None;
        }
        true
    }

    fn render_frame(&mut self, unit: Id, width: u32, height: u32, scale: u32) -> Pixmap {
        let s = scale.max(1) as f32;
        let px_w = (width.max(1) as f32 * s).round() as u32;
        let px_h = (height.max(1) as f32 * s).round() as u32;
        let Some(mut pixmap) = Pixmap::new(px_w, px_h) else {
            return Pixmap::new(1, 1).expect("1x1 pixmap");
        };
        pixmap.fill(Color::TRANSPARENT);
        self.prepare_caches(scale);
        self.prepare_menu_texts(scale);

        let rows = rows_for_height(height as f32);
        let (_, rects) = self.layout_for(rows);
        let drag = self.drag.as_ref().filter(|drag| drag.unit == unit);
        let selected: HashSet<usize> = self.selection.iter().copied().collect();

        for (index, item) in self.items.iter().enumerate() {
            let Some(&(x, y, w, h)) = rects.get(index) else {
                continue;
            };
            let hover = self.hover_fade.level(&index).clamp(0.0, 1.0);
            let is_selected = selected.contains(&index);
            let is_dragged = drag.is_some_and(|drag| drag.indices.contains(&index));

            if is_selected {
                let alpha = (85.0 + 25.0 * hover).round() as u8;
                fill_round_rect(
                    &mut pixmap,
                    x * s,
                    y * s,
                    w * s,
                    h * s,
                    4.0 * s,
                    Color::from_rgba8(0, 120, 215, alpha),
                );
                let border_alpha = (205.0 + 40.0 * hover).round() as u8;
                stroke_round_rect(
                    &mut pixmap,
                    x * s + 0.5,
                    y * s + 0.5,
                    (w * s - 1.0).max(0.0),
                    (h * s - 1.0).max(0.0),
                    4.0 * s,
                    1.0 * s,
                    Color::from_rgba8(130, 205, 255, border_alpha),
                );
            } else if hover > 0.001 {
                fill_round_rect(
                    &mut pixmap,
                    x * s,
                    y * s,
                    w * s,
                    h * s,
                    4.0 * s,
                    Color::from_rgba8(0, 120, 215, (45.0 * hover).round() as u8),
                );
                stroke_round_rect(
                    &mut pixmap,
                    x * s + 0.5,
                    y * s + 0.5,
                    (w * s - 1.0).max(0.0),
                    (h * s - 1.0).max(0.0),
                    4.0 * s,
                    1.0 * s,
                    Color::from_rgba8(120, 195, 255, (175.0 * hover).round() as u8),
                );
            }

            if let Some(icon) = self.icon_cache.get(&item.icon_key) {
                draw_scaled_pixmap(
                    &mut pixmap,
                    icon,
                    (x + (CELL_WIDTH - ICON_SIZE) / 2.0) * s,
                    (y + ICON_TOP) * s,
                    ICON_SIZE * s,
                    ICON_SIZE * s,
                    if is_dragged { 0.45 } else { 1.0 },
                );
            }
            if let Some(label) = self.label_cache.get(&(index, scale)) {
                let lx = ((x + LABEL_MARGIN) * s).round() as i32;
                let ly = ((y + LABEL_TOP) * s).round() as i32;
                pixmap.draw_pixmap(
                    lx,
                    ly,
                    label.as_ref(),
                    &PixmapPaint {
                        quality: FilterQuality::Nearest,
                        opacity: if is_dragged { 0.5 } else { 1.0 },
                        ..PixmapPaint::default()
                    },
                    Transform::identity(),
                    None,
                );
            }
        }

        if let Some(selection) = self
            .selection_box
            .as_ref()
            .filter(|selection| selection.unit == unit)
        {
            let x1 = selection.start.0.min(selection.current.0);
            let y1 = selection.start.1.min(selection.current.1);
            let x2 = selection.start.0.max(selection.current.0);
            let y2 = selection.start.1.max(selection.current.1);
            if let Some(rect) = Rect::from_xywh(x1 * s, y1 * s, (x2 - x1) * s, (y2 - y1) * s) {
                let mut paint = Paint {
                    anti_alias: false,
                    ..Paint::default()
                };
                paint.set_color_rgba8(0, 120, 215, 45);
                pixmap.fill_rect(rect, &paint, Transform::identity(), None);
            }
            stroke_rect(
                &mut pixmap,
                x1 * s,
                y1 * s,
                (x2 - x1) * s,
                (y2 - y1) * s,
                1.0 * s,
                Color::from_rgba8(0, 120, 215, 225),
            );
        }

        if let Some(drag) = drag {
            let over_panel = over_panel_at(&self.config, width, height, drag.pos);
            if !over_panel {
                let target =
                    grid_cell_at(rows, width as f32, height as f32, drag.pos.0, drag.pos.1);
                let (tx, ty, tw, th) = cell_rect(target.0, target.1);
                fill_round_rect(
                    &mut pixmap,
                    tx * s,
                    ty * s,
                    tw * s,
                    th * s,
                    4.0 * s,
                    Color::from_rgba8(0, 120, 215, 42),
                );
                stroke_round_rect(
                    &mut pixmap,
                    tx * s + 0.5,
                    ty * s + 0.5,
                    (tw * s - 1.0).max(0.0),
                    (th * s - 1.0).max(0.0),
                    4.0 * s,
                    1.0 * s,
                    Color::from_rgba8(120, 195, 255, 190),
                );
            }

            let primary_old = rects
                .get(drag.primary)
                .map(|rect| (rect.0, rect.1))
                .unwrap_or((0.0, 0.0));
            let ghost_primary = (drag.pos.0 - drag.grab.0, drag.pos.1 - drag.grab.1);
            for &index in &drag.indices {
                let Some(&(ix, iy, _, _)) = rects.get(index) else {
                    continue;
                };
                let gx = (ghost_primary.0 + ix - primary_old.0)
                    .clamp(0.0, (width as f32 - ICON_SIZE).max(0.0));
                let gy = (ghost_primary.1 + iy - primary_old.1)
                    .clamp(0.0, (height as f32 - ICON_SIZE).max(0.0));
                fill_round_rect(
                    &mut pixmap,
                    (gx - 6.0) * s,
                    (gy - 6.0) * s,
                    (ICON_SIZE + 12.0) * s,
                    (ICON_SIZE + 12.0) * s,
                    8.0 * s,
                    Color::from_rgba8(0, 0, 0, 95),
                );
                if let Some(item) = self.items.get(index)
                    && let Some(icon) = self.icon_cache.get(&item.icon_key)
                {
                    draw_scaled_pixmap(
                        &mut pixmap,
                        icon,
                        gx * s,
                        gy * s,
                        ICON_SIZE * s,
                        ICON_SIZE * s,
                        0.85,
                    );
                }
            }
            if over_panel {
                let bar_h = 4.0 * s;
                let bar = match self.config.panel.position {
                    PanelPosition::Bottom => (0.0, px_h as f32 - bar_h, px_w as f32, bar_h),
                    PanelPosition::Top => (0.0, 0.0, px_w as f32, bar_h),
                };
                if let Some(rect) = Rect::from_xywh(bar.0, bar.1, bar.2, bar.3) {
                    let mut paint = Paint {
                        anti_alias: false,
                        ..Paint::default()
                    };
                    paint.set_color_rgba8(0, 120, 215, 235);
                    pixmap.fill_rect(rect, &paint, Transform::identity(), None);
                }
            }
        }

        if let Some(menu) = self.menu.clone()
            && menu.unit == unit
        {
            let reveal = if self.config.ui.animations {
                ease_out_cubic(self.menu_reveal)
            } else {
                1.0
            };
            let mx = menu.x * s;
            let my = (menu.y + (1.0 - reveal) * MENU_REVEAL_SLIDE) * s;
            let mw = menu.width * s;
            let mh = menu.height * s;
            fill_round_rect(
                &mut pixmap,
                mx - 2.0 * s,
                my + 3.0 * s,
                mw + 4.0 * s,
                mh + 3.0 * s,
                5.0 * s,
                Color::from_rgba8(0, 0, 0, scaled_alpha(36, reveal)),
            );
            fill_round_rect(
                &mut pixmap,
                mx,
                my,
                mw,
                mh,
                4.0 * s,
                Color::from_rgba8(180, 180, 180, scaled_alpha(255, reveal)),
            );
            fill_round_rect(
                &mut pixmap,
                mx + 1.0 * s,
                my + 1.0 * s,
                (mw - 2.0 * s).max(0.0),
                (mh - 2.0 * s).max(0.0),
                3.0 * s,
                Color::from_rgba8(243, 243, 243, scaled_alpha(255, reveal)),
            );

            for (index, entry) in menu.entries.iter().enumerate() {
                let entry_y = my + entry.y * s;
                let entry_h = entry.height * s;
                if entry.label.is_none() {
                    let line_y = (entry_y + entry_h / 2.0 - 0.5 * s).round();
                    if let Some(rect) = Rect::from_xywh(
                        mx + 8.0 * s,
                        line_y,
                        (mw - 16.0 * s).max(0.0),
                        (1.0 * s).max(1.0),
                    ) {
                        let mut paint = Paint {
                            anti_alias: false,
                            ..Paint::default()
                        };
                        paint.set_color_rgba8(214, 214, 214, scaled_alpha(255, reveal));
                        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
                    }
                    continue;
                }
                let row_hover = self.menu_hover_fade.level(&index).clamp(0.0, 1.0) * reveal;
                if row_hover > 0.001 {
                    let alpha = scaled_alpha(255, row_hover);
                    fill_round_rect(
                        &mut pixmap,
                        mx + 3.0 * s,
                        entry_y + 1.0 * s,
                        (mw - 6.0 * s).max(0.0),
                        (entry_h - 2.0 * s).max(0.0),
                        2.0 * s,
                        Color::from_rgba8(153, 209, 255, alpha),
                    );
                    fill_round_rect(
                        &mut pixmap,
                        mx + 4.0 * s,
                        entry_y + 2.0 * s,
                        (mw - 8.0 * s).max(0.0),
                        (entry_h - 4.0 * s).max(0.0),
                        1.0 * s,
                        Color::from_rgba8(204, 232, 255, alpha),
                    );
                }
                if let Some(label) = &entry.label
                    && let Some(text) =
                        self.menu_text_cache
                            .get(&(label.clone(), entry.default, scale))
                {
                    let text_h_logical = text.height() as f32 / s;
                    let tx = (mx + MENU_PADDING_X * s).round() as i32;
                    let ty = (entry_y + (entry.height - text_h_logical) / 2.0 * s).round() as i32;
                    pixmap.draw_pixmap(
                        tx,
                        ty,
                        text.as_ref(),
                        &PixmapPaint {
                            quality: FilterQuality::Nearest,
                            opacity: reveal,
                            ..PixmapPaint::default()
                        },
                        Transform::identity(),
                        None,
                    );
                }
            }
        }

        pixmap
    }
}

fn event_handler(
    event: LayerShellEvent<'_, Desktop, UserMessage>,
    ev: &mut WindowState<Desktop>,
    unit_id: Option<Id>,
) -> ReturnData<Desktop> {
    match event {
        LayerShellEvent::InitRequest => ReturnData::RequestBind,
        LayerShellEvent::BindProvide(_globals, _qh) => ReturnData::RequestCompositor,
        LayerShellEvent::CompositorProvide(_compositor, _qh) => ReturnData::None,
        LayerShellEvent::RequestBuffer(file, shm, qh, width, height) => {
            handle_request_buffer(file, shm, qh, width, height, ev, unit_id)
        }
        LayerShellEvent::RequestMessages(message) => {
            let (data, redraw) = handle_message(message, ev, unit_id);
            if redraw {
                ev.request_refresh_all(RefreshRequest::NextFrame);
            }
            if redraw || matches!(message, DispatchMessage::Closed) {
                sync_animation_request();
            }
            // Reset the pointer shape when it enters the desktop surface: the
            // compositor may still use a resize cursor left over from a window
            // edge, and a layer surface has to request the default cursor itself.
            if let DispatchMessage::MouseEnter { pointer, .. } = message {
                return ReturnData::RequestSetCursorShape(("default".to_owned(), pointer.clone()));
            }
            data
        }
        LayerShellEvent::UserEvent(message) => {
            let redraw = match message {
                UserMessage::ConfigChanged => {
                    with_app(|app| app.reload_config());
                    true
                }
                UserMessage::DesktopChanged => {
                    with_app(|app| app.reload_items());
                    true
                }
                UserMessage::Signal => {
                    with_app(|app| {
                        app.reload_config();
                        app.reload_items();
                    });
                    true
                }
                UserMessage::AnimationTick => {
                    let now = Instant::now();
                    with_app(|app| app.advance_animation(now)).unwrap_or(false)
                }
            };
            if redraw {
                ev.request_refresh_all(RefreshRequest::NextFrame);
            }
            sync_animation_request();
            ReturnData::None
        }
        LayerShellEvent::XdgInfoChanged(_) | LayerShellEvent::NormalDispatch => ReturnData::None,
    }
}

fn handle_request_buffer(
    file: &mut File,
    shm: &WlShm,
    qh: &QueueHandle<WindowState<Desktop>>,
    width: u32,
    height: u32,
    ev: &mut WindowState<Desktop>,
    unit_id: Option<Id>,
) -> ReturnData<Desktop> {
    let Some(unit) = unit_id.and_then(|id| ev.get_window_with_id(id)) else {
        return ReturnData::None;
    };
    let id = unit.id();
    let surface = unit.get_wlsurface().clone();
    let scale = buffer_scale(unit.scale_u32());
    let Some(px_w) = width.max(1).checked_mul(scale) else {
        return ReturnData::None;
    };
    let Some(px_h) = height.max(1).checked_mul(scale) else {
        return ReturnData::None;
    };

    let pixmap = with_app(|app| app.render_frame(id, width, height, scale));
    let Some(pixmap) = pixmap else {
        return ReturnData::None;
    };
    if let Err(err) = write_pixmap(file, &pixmap) {
        eprintln!("[lumen-desktop] failed to write first frame: {err}");
    }
    let Ok(file_clone) = file.try_clone() else {
        eprintln!("[lumen-desktop] failed to duplicate shm file");
        return ReturnData::None;
    };

    with_app(|app| {
        app.surfaces.insert(
            id,
            ShmSurface {
                file: file_clone,
                width,
                height,
                scale,
            },
        );
    });
    if scale > 1 {
        surface.set_buffer_scale(scale as i32);
    }

    let stride = px_w.saturating_mul(4);
    let size = stride.saturating_mul(px_h);
    let Ok(pool_size) = i32::try_from(size) else {
        eprintln!("[lumen-desktop] frame too large: {px_w}x{px_h}");
        return ReturnData::None;
    };
    let pool = shm.create_pool(file.as_fd(), pool_size, qh, ());
    let buffer = pool.create_buffer(
        0,
        px_w as i32,
        px_h as i32,
        stride as i32,
        Format::Argb8888,
        qh,
        (),
    );
    pool.destroy();
    ReturnData::WlBuffer(buffer)
}

fn handle_message(
    message: &DispatchMessage,
    ev: &mut WindowState<Desktop>,
    unit_id: Option<Id>,
) -> (ReturnData<Desktop>, bool) {
    match message {
        DispatchMessage::RequestRefresh { .. } => {
            let Some(id) = unit_id else {
                return (ReturnData::None, false);
            };
            if ev.get_window_with_id(id).is_none() {
                return (ReturnData::None, false);
            }
            with_app(|app| {
                let Some(shm) = app.surfaces.get(&id) else {
                    return;
                };
                let (width, height, scale) = (shm.width, shm.height, shm.scale);
                let pixmap = app.render_frame(id, width, height, scale);
                if let Some(shm) = app.surfaces.get_mut(&id)
                    && let Err(err) = write_pixmap(&shm.file, &pixmap)
                {
                    eprintln!("[lumen-desktop] failed to write frame: {err}");
                }
            });
            if let Some(unit) = ev.get_window_with_id(id) {
                unit.refresh();
            }
            (ReturnData::None, false)
        }
        DispatchMessage::MouseEnter {
            surface_x,
            surface_y,
            ..
        } => {
            let redraw = unit_id.is_some_and(|id| {
                with_app(|app| app.pointer_moved(id, *surface_x as f32, *surface_y as f32, false))
                    .unwrap_or(false)
            });
            (ReturnData::None, redraw)
        }
        DispatchMessage::MouseMotion {
            surface_x,
            surface_y,
            ..
        } => {
            let redraw = unit_id.is_some_and(|id| {
                with_app(|app| app.pointer_moved(id, *surface_x as f32, *surface_y as f32, true))
                    .unwrap_or(false)
            });
            (ReturnData::None, redraw)
        }
        DispatchMessage::MouseLeave => {
            let redraw =
                unit_id.is_some_and(|id| with_app(|app| app.pointer_left(id)).unwrap_or(false));
            (ReturnData::None, redraw)
        }
        DispatchMessage::MouseButton {
            state,
            button,
            time,
            ..
        } if *button == BTN_LEFT || *button == BTN_RIGHT => {
            let pressed = matches!(state, WEnum::Value(ButtonState::Pressed));
            let redraw = unit_id.is_some_and(|id| {
                with_app(|app| {
                    if pressed {
                        app.pointer_press(id, *button, *time)
                    } else if *button == BTN_LEFT {
                        app.pointer_release(id, *time)
                    } else {
                        false
                    }
                })
                .unwrap_or(false)
            });
            (ReturnData::None, redraw)
        }
        DispatchMessage::ModifiersChanged(modifiers) => {
            let ctrl = modifiers.control_key();
            with_app(|app| app.ctrl = ctrl);
            (ReturnData::None, false)
        }
        DispatchMessage::Closed => {
            if let Some(id) = unit_id {
                with_app(|app| {
                    app.surfaces.remove(&id);
                    app.hover.remove(&id);
                    if app.press.as_ref().is_some_and(|press| match press {
                        ActivePress::Icon(press) => press.unit == id,
                        ActivePress::Empty(press) => press.unit == id,
                    }) {
                        app.press = None;
                    }
                    if app.drag.as_ref().is_some_and(|drag| drag.unit == id) {
                        app.drag = None;
                    }
                    if app
                        .selection_box
                        .as_ref()
                        .is_some_and(|selection| selection.unit == id)
                    {
                        app.selection_box = None;
                    }
                    if app.menu.as_ref().is_some_and(|menu| menu.unit == id) {
                        app.close_menu();
                    }
                    if app
                        .last_click
                        .is_some_and(|(last_unit, _, _)| last_unit == id)
                    {
                        app.last_click = None;
                    }
                });
            }
            (ReturnData::None, false)
        }
        _ => (ReturnData::None, false),
    }
}

/// Moves a desktop launcher file to the XDG trash. If `gio` is unavailable,
/// falls back to removing the launcher file directly.
fn trash_desktop_file(path: &Path) -> io::Result<()> {
    match Command::new("gio")
        .arg("trash")
        .arg("--")
        .arg(path)
        .output()
    {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = stderr.trim();
            let message = if detail.is_empty() {
                format!("gio trash exited with {}", output.status)
            } else {
                format!("gio trash: {detail}")
            };
            Err(io::Error::other(message))
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            eprintln!(
                "[lumen-desktop] gio not found; removing {} permanently",
                path.display()
            );
            fs::remove_file(path)
        }
        Err(err) => Err(err),
    }
}

/// Builds the command that opens a folder in the default file manager.
/// `xdg-open` needs the directory as an argument; setting only the working
/// directory makes it print usage and exit.
fn location_command(dir: &Path) -> Command {
    let mut command = Command::new("xdg-open");
    command.arg(dir);
    if dir.is_dir() {
        command.current_dir(dir);
    }
    command
}

fn load_items(dir: &Path) -> Vec<DesktopItem> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("desktop"))
        .collect();
    paths.sort();
    let mut items: Vec<DesktopItem> = paths
        .into_iter()
        .filter_map(|path| desktop::load_file(&path).map(DesktopItem::new))
        .collect();
    items.sort_by(|a, b| {
        a.entry
            .name
            .to_lowercase()
            .cmp(&b.entry.name.to_lowercase())
            .then_with(|| a.entry.id.cmp(&b.entry.id))
    });
    items
}

fn positions_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name("desktop.toml")
}

fn initial_label(name: &str) -> String {
    let trimmed = name.trim();
    let raw = if trimmed.is_empty() {
        "Application"
    } else {
        trimmed
    };
    let mut chars = raw.chars();
    let prefix: String = chars.by_ref().take(LABEL_INITIAL_CHARS - 1).collect();
    if chars.next().is_some() {
        let mut shortened = prefix;
        shortened.push('…');
        shortened
    } else {
        raw.to_string()
    }
}

fn load_icon(icon: &AppIcon) -> Option<Pixmap> {
    match icon {
        AppIcon::Png(path) => {
            let image = image::open(path).ok()?.to_rgba8();
            let (width, height) = (image.width() as f32, image.height() as f32);
            if width <= 0.0 || height <= 0.0 {
                return None;
            }
            let scale = (ICON_SIZE / width).min(ICON_SIZE / height);
            let new_w = ((width * scale).round() as u32).max(1);
            let new_h = ((height * scale).round() as u32).max(1);
            let resized = image::imageops::resize(&image, new_w, new_h, FilterType::Lanczos3);
            let canvas = ICON_SIZE as u32;
            let mut pixmap = Pixmap::new(canvas, canvas)?;
            let ox = ((canvas - new_w) / 2) as i32;
            let oy = ((canvas - new_h) / 2) as i32;
            blit_rgba(&mut pixmap, ox, oy, &resized);
            Some(pixmap)
        }
        AppIcon::Svg(path) => {
            let data = fs::read(path).ok()?;
            let tree =
                resvg::usvg::Tree::from_data(&data, &resvg::usvg::Options::default()).ok()?;
            let size = tree.size();
            let (width, height) = (size.width(), size.height());
            if width <= 0.0 || height <= 0.0 {
                return None;
            }
            let scale = (ICON_SIZE / width).min(ICON_SIZE / height);
            let canvas = ICON_SIZE as u32;
            let mut pixmap = Pixmap::new(canvas, canvas)?;
            let ox = (ICON_SIZE - width * scale) / 2.0;
            let oy = (ICON_SIZE - height * scale) / 2.0;
            resvg::render(
                &tree,
                Transform::from_row(scale, 0.0, 0.0, scale, ox, oy),
                &mut pixmap.as_mut(),
            );
            Some(pixmap)
        }
    }
}

fn blit_rgba(pixmap: &mut Pixmap, ox: i32, oy: i32, image: &image::RgbaImage) {
    let canvas_w = pixmap.width() as i32;
    let canvas_h = pixmap.height() as i32;
    let data = pixmap.data_mut();
    for (x, y, pixel) in image.enumerate_pixels() {
        let px = ox + x as i32;
        let py = oy + y as i32;
        if px < 0 || py < 0 || px >= canvas_w || py >= canvas_h {
            continue;
        }
        let [r, g, b, a] = pixel.0;
        let a16 = a as u32;
        let idx = ((py * canvas_w + px) * 4) as usize;
        data[idx] = ((r as u32 * a16 + 127) / 255) as u8;
        data[idx + 1] = ((g as u32 * a16 + 127) / 255) as u8;
        data[idx + 2] = ((b as u32 * a16 + 127) / 255) as u8;
        data[idx + 3] = a;
    }
}

fn measure_text(font_system: &mut FontSystem, text: &str, size: f32, bold: bool) -> f32 {
    let mut buffer = Buffer::new(font_system, Metrics::new(size, size * 1.35));
    buffer.set_size(font_system, None, None);
    let attrs = menu_attrs(bold);
    buffer.set_text(font_system, text, &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(font_system, false);
    buffer.layout_runs().next().map_or(0.0, |run| run.line_w)
}

fn menu_attrs(bold: bool) -> Attrs<'static> {
    Attrs::new().weight(if bold { Weight::BOLD } else { Weight::NORMAL })
}

fn render_menu_text(
    font_system: &mut FontSystem,
    swash: &mut SwashCache,
    text: &str,
    scale: u32,
    bold: bool,
) -> Pixmap {
    let s = scale.max(1) as f32;
    let font_size = MENU_FONT_SIZE * s;
    let mut buffer = Buffer::new(font_system, Metrics::new(font_size, font_size * 1.35));
    buffer.set_size(font_system, None, None);
    let attrs = menu_attrs(bold);
    buffer.set_text(font_system, text, &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(font_system, false);

    let (line_w, line_h) = buffer
        .layout_runs()
        .next()
        .map_or((font_size, font_size * 1.35), |run| {
            (run.line_w, run.line_height)
        });
    let pad = s.max(1.0);
    let width = ((line_w + 2.0 * pad).ceil() as u32).max(1);
    let height = ((line_h + 2.0 * pad).ceil() as u32).max(1);
    let Some(mut pixmap) = Pixmap::new(width, height) else {
        return Pixmap::new(1, 1).expect("1x1 pixmap");
    };
    for run in buffer.layout_runs().take(1) {
        let x_off = pad;
        let y_off = ((height as f32 - run.line_height) / 2.0).max(0.0);
        let line_y = run.line_y.round() as i32;
        for glyph in run.glyphs {
            let physical = glyph.physical((x_off, y_off), 1.0);
            if let Some(image) = swash.get_image(font_system, physical.cache_key).as_ref() {
                if !matches!(image.content, cosmic_text::SwashContent::Mask) {
                    continue;
                }
                let px = physical.x + image.placement.left;
                let py = physical.y - image.placement.top + line_y;
                blend_mask(
                    &mut pixmap,
                    px,
                    py,
                    image.placement.width,
                    image.placement.height,
                    &image.data,
                    [20, 20, 20],
                    1.0,
                );
            }
        }
    }
    pixmap
}

fn render_initial_icon(font_system: &mut FontSystem, swash: &mut SwashCache, name: &str) -> Pixmap {
    let canvas = ICON_SIZE as u32;
    let mut pixmap = Pixmap::new(canvas, canvas).expect("icon pixmap");
    fill_round_rect(
        &mut pixmap,
        0.0,
        0.0,
        ICON_SIZE,
        ICON_SIZE,
        10.0,
        Color::from_rgba8(0, 120, 215, 255),
    );
    let initial = name
        .chars()
        .find(|ch| ch.is_alphanumeric())
        .map(|ch| ch.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_string());
    let text = render_text(
        font_system,
        swash,
        &initial,
        ICON_SIZE as u32,
        ICON_SIZE as u32,
        22.0,
        [255, 255, 255],
        false,
    );
    pixmap.draw_pixmap(
        0,
        0,
        text.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    pixmap
}

fn render_label(
    font_system: &mut FontSystem,
    swash: &mut SwashCache,
    text: &str,
    scale: u32,
) -> Pixmap {
    let s = scale.max(1) as f32;
    let width = ((CELL_WIDTH - 2.0 * LABEL_MARGIN) * s).round() as u32;
    let height = (LABEL_HEIGHT * s).round() as u32;
    render_text(
        font_system,
        swash,
        text,
        width,
        height,
        LABEL_FONT_SIZE * s,
        [255, 255, 255],
        true,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_text(
    font_system: &mut FontSystem,
    swash: &mut SwashCache,
    text: &str,
    width: u32,
    height: u32,
    font_size: f32,
    color: [u8; 3],
    shadow: bool,
) -> Pixmap {
    let Some(mut pixmap) = Pixmap::new(width.max(1), height.max(1)) else {
        return Pixmap::new(1, 1).expect("1x1 pixmap");
    };
    let max_width = width as f32;
    let metrics = Metrics::new(font_size, font_size * 1.25);
    let mut buffer = Buffer::new(font_system, metrics);
    buffer.set_size(font_system, None, None);
    let mut candidate: String = text.chars().collect();
    loop {
        buffer.set_text(
            font_system,
            &candidate,
            &Attrs::new(),
            Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(font_system, false);
        let line_width = buffer.layout_runs().next().map_or(0.0, |run| run.line_w);
        if line_width <= max_width || candidate.chars().count() <= 1 {
            break;
        }
        let mut chars: Vec<char> = candidate.chars().collect();
        if chars.last() == Some(&'…') {
            chars.pop();
        }
        chars.pop();
        chars.push('…');
        candidate = chars.into_iter().collect();
    }

    let shadow_dy = if shadow { font_size / 12.0 } else { 0.0 };
    let passes: &[([u8; 3], f32, f32)] = if shadow {
        &[([0, 0, 0], 0.75, shadow_dy), (color, 1.0, 0.0)]
    } else {
        &[(color, 1.0, 0.0)]
    };

    for &(rgb, alpha, dy) in passes {
        for run in buffer.layout_runs().take(1) {
            let x_off = ((width as f32 - run.line_w) / 2.0).max(0.0);
            let y_off = ((height as f32 - run.line_height) / 2.0).max(0.0);
            let line_y = run.line_y.round() as i32;
            for glyph in run.glyphs {
                let physical = glyph.physical((x_off, y_off + dy), 1.0);
                if let Some(image) = swash.get_image(font_system, physical.cache_key).as_ref() {
                    if !matches!(image.content, cosmic_text::SwashContent::Mask) {
                        continue;
                    }
                    let px = physical.x + image.placement.left;
                    let py = physical.y - image.placement.top + line_y;
                    blend_mask(
                        &mut pixmap,
                        px,
                        py,
                        image.placement.width,
                        image.placement.height,
                        &image.data,
                        rgb,
                        alpha,
                    );
                }
            }
        }
    }
    pixmap
}

#[allow(clippy::too_many_arguments)]
fn blend_mask(
    pixmap: &mut Pixmap,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    mask: &[u8],
    rgb: [u8; 3],
    alpha: f32,
) {
    let canvas_w = pixmap.width() as i32;
    let canvas_h = pixmap.height() as i32;
    let data = pixmap.data_mut();
    let w = width as i32;
    let h = height as i32;
    if mask.len() < (width * height) as usize {
        return;
    }
    for gy in 0..h {
        let py = y + gy;
        if !(0..canvas_h).contains(&py) {
            continue;
        }
        for gx in 0..w {
            let px = x + gx;
            if !(0..canvas_w).contains(&px) {
                continue;
            }
            let coverage = mask[(gy * w + gx) as usize] as f32 / 255.0 * alpha;
            if coverage <= 0.0 {
                continue;
            }
            let inv = 1.0 - coverage;
            let idx = ((py * canvas_w + px) * 4) as usize;
            for channel in 0..3 {
                let src = rgb[channel] as f32 * coverage;
                let dst = data[idx + channel] as f32 * inv;
                data[idx + channel] = (src + dst).round().clamp(0.0, 255.0) as u8;
            }
            let src_a = coverage * 255.0;
            let dst_a = data[idx + 3] as f32 * inv;
            data[idx + 3] = (src_a + dst_a).round().clamp(0.0, 255.0) as u8;
        }
    }
}

fn scaled_alpha(alpha: u8, factor: f32) -> u8 {
    (f32::from(alpha) * factor.clamp(0.0, 1.0))
        .round()
        .clamp(0.0, 255.0) as u8
}

fn fill_round_rect(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    let mut builder = PathBuilder::new();
    builder.move_to(x + r, y);
    builder.line_to(x + w - r, y);
    builder.quad_to(x + w, y, x + w, y + r);
    builder.line_to(x + w, y + h - r);
    builder.quad_to(x + w, y + h, x + w - r, y + h);
    builder.line_to(x + r, y + h);
    builder.quad_to(x, y + h, x, y + h - r);
    builder.line_to(x, y + r);
    builder.quad_to(x, y, x + r, y);
    builder.close();
    if let Some(path) = builder.finish() {
        let mut paint = Paint {
            anti_alias: true,
            ..Paint::default()
        };
        paint.set_color(color);
        pixmap.fill_path(
            &path,
            &paint,
            tiny_skia::FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn stroke_round_rect(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    width: f32,
    color: Color,
) {
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    let mut builder = PathBuilder::new();
    builder.move_to(x + r, y);
    builder.line_to(x + w - r, y);
    builder.quad_to(x + w, y, x + w, y + r);
    builder.line_to(x + w, y + h - r);
    builder.quad_to(x + w, y + h, x + w - r, y + h);
    builder.line_to(x + r, y + h);
    builder.quad_to(x, y + h, x, y + h - r);
    builder.line_to(x, y + r);
    builder.quad_to(x, y, x + r, y);
    builder.close();
    if let Some(path) = builder.finish() {
        let mut paint = Paint {
            anti_alias: true,
            ..Paint::default()
        };
        paint.set_color(color);
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

#[allow(clippy::too_many_arguments)]
fn stroke_rect(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, thickness: f32, color: Color) {
    let mut paint = Paint {
        anti_alias: false,
        ..Paint::default()
    };
    paint.set_color(color);
    let parts = [
        (x, y, w, thickness),
        (x, y + h - thickness, w, thickness),
        (x, y, thickness, h),
        (x + w - thickness, y, thickness, h),
    ];
    for (px, py, pw, ph) in parts {
        if let Some(rect) = Rect::from_xywh(px, py, pw.max(0.0), ph.max(0.0)) {
            pixmap.fill_rect(rect, &paint, Transform::identity(), None);
        }
    }
}

fn draw_scaled_pixmap(
    frame: &mut Pixmap,
    source: &Pixmap,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    opacity: f32,
) {
    let Some(rect) = Rect::from_xywh(x, y, width, height) else {
        return;
    };
    let sx = width / source.width() as f32;
    let sy = height / source.height() as f32;
    let paint = Paint {
        shader: Pattern::new(
            source.as_ref() as PixmapRef<'_>,
            SpreadMode::Pad,
            FilterQuality::Bilinear,
            opacity,
            Transform::from_row(sx, 0.0, 0.0, sy, x, y),
        ),
        anti_alias: true,
        ..Paint::default()
    };
    frame.fill_rect(rect, &paint, Transform::identity(), None);
}

fn write_pixmap(file: &File, pixmap: &Pixmap) -> io::Result<()> {
    let data = pixmap.data();
    let mut out = Vec::with_capacity(data.len());
    for pixel in data.chunks_exact(4) {
        out.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
    }
    file.write_all_at(&out, 0)
}

fn pin_from_entry(entry: &DesktopEntry) -> PinnedApp {
    let app_id = entry
        .startup_wm_class
        .as_deref()
        .map(str::trim)
        .filter(|class| !class.is_empty())
        .unwrap_or(&entry.id);
    PinnedApp::new(
        app_id,
        Some(entry.id.clone()),
        Some(entry.name.clone()).filter(|name| !name.trim().is_empty()),
    )
    .unwrap_or_else(|| PinnedApp {
        app_id: entry.id.clone(),
        desktop_id: Some(entry.id.clone()),
        name: Some(entry.name.clone()),
    })
}

fn buffer_scale(scale_u32: u32) -> u32 {
    let integer = (scale_u32 / 120).max(1);
    if scale_u32 >= 240 { integer } else { 1 }
}

fn rows_for_height(height: f32) -> usize {
    if height <= 0.0 {
        return FALLBACK_ROWS;
    }
    let usable = height - 2.0 * DESKTOP_PADDING + CELL_GAP;
    ((usable / (CELL_HEIGHT + CELL_GAP)).floor() as usize).max(1)
}

fn cell_rect(column: u32, row: u32) -> CellRect {
    let stride_x = CELL_WIDTH + CELL_GAP;
    let stride_y = CELL_HEIGHT + CELL_GAP;
    (
        DESKTOP_PADDING + column as f32 * stride_x,
        DESKTOP_PADDING + row as f32 * stride_y,
        CELL_WIDTH,
        CELL_HEIGHT,
    )
}

fn layout_cells(
    items: &[DesktopItem],
    saved: &HashMap<String, (u32, u32)>,
    rows: usize,
) -> Vec<(u32, u32)> {
    let rows = rows.max(1);
    let rows_u32 = rows as u32;
    let mut cells = vec![(0, 0); items.len()];
    let mut occupied: HashSet<(u32, u32)> = HashSet::new();
    let mut placed = vec![false; items.len()];

    for (index, item) in items.iter().enumerate() {
        if let Some(&(column, row)) = saved.get(&item.entry.id) {
            let column = column.min(512);
            let mut cell = (column, row.min(rows_u32 - 1));
            if occupied.contains(&cell) {
                cell = next_free(&occupied, cell, rows);
            }
            occupied.insert(cell);
            cells[index] = cell;
            placed[index] = true;
        }
    }
    for (index, _) in items.iter().enumerate() {
        if placed[index] {
            continue;
        }
        let cell = next_free(&occupied, (0, 0), rows);
        occupied.insert(cell);
        cells[index] = cell;
    }
    cells
}

fn next_free(occupied: &HashSet<(u32, u32)>, start: (u32, u32), rows: usize) -> (u32, u32) {
    let rows_u32 = rows.max(1) as u32;
    let mut linear = start
        .0
        .saturating_mul(rows_u32)
        .saturating_add(start.1.min(rows_u32 - 1));
    loop {
        let cell = (linear / rows_u32, linear % rows_u32);
        if !occupied.contains(&cell) {
            return cell;
        }
        linear = linear.saturating_add(1);
    }
}

fn max_cols(width: f32) -> u32 {
    let stride_x = CELL_WIDTH + CELL_GAP;
    let usable = width - 2.0 * DESKTOP_PADDING + CELL_GAP;
    ((usable / stride_x).floor().max(1.0)) as u32
}

fn grid_cell_at(rows: usize, width: f32, _height: f32, x: f32, y: f32) -> (u32, u32) {
    let stride_x = CELL_WIDTH + CELL_GAP;
    let stride_y = CELL_HEIGHT + CELL_GAP;
    let rows = rows.max(1);
    let col = ((x - DESKTOP_PADDING - CELL_WIDTH / 2.0) / stride_x)
        .round()
        .max(0.0) as u32;
    let row = ((y - DESKTOP_PADDING - CELL_HEIGHT / 2.0) / stride_y)
        .round()
        .clamp(0.0, (rows - 1) as f32) as u32;
    (col.min(max_cols(width).saturating_sub(1)), row)
}

fn hit_test_rects(rects: &[(f32, f32, f32, f32)], x: f32, y: f32) -> Option<usize> {
    rects
        .iter()
        .position(|&(rx, ry, rw, rh)| x >= rx && x < rx + rw && y >= ry && y < ry + rh)
}

fn selection_result(
    rects: &[(f32, f32, f32, f32)],
    start: (f32, f32),
    current: (f32, f32),
    base: &[usize],
) -> Vec<usize> {
    let mut result = base.to_vec();
    for index in selection_in_rect(rects, start, current) {
        if !result.contains(&index) {
            result.push(index);
        }
    }
    result.sort_unstable();
    result.dedup();
    result
}

fn selection_in_rect(
    rects: &[(f32, f32, f32, f32)],
    start: (f32, f32),
    current: (f32, f32),
) -> Vec<usize> {
    let x1 = start.0.min(current.0);
    let x2 = start.0.max(current.0);
    let y1 = start.1.min(current.1);
    let y2 = start.1.max(current.1);
    rects
        .iter()
        .enumerate()
        .filter_map(|(index, rect)| {
            let (rx, ry, rw, rh) = *rect;
            (rx < x2 && rx + rw > x1 && ry < y2 && ry + rh > y1).then_some(index)
        })
        .collect()
}

fn move_cells(
    rows: usize,
    max_col: u32,
    cells: &[(u32, u32)],
    selected: &[usize],
    primary: usize,
    target: (u32, u32),
) -> Vec<(u32, u32)> {
    let mut result = cells.to_vec();
    let Some(&old_primary) = cells.get(primary) else {
        return result;
    };
    let rows_i32 = rows.max(1) as i32;
    let max_col_i32 = max_col as i32;
    let mut indices: Vec<usize> = selected
        .iter()
        .copied()
        .filter(|&index| index < cells.len())
        .collect();
    if !indices.contains(&primary) {
        indices.push(primary);
    }
    indices.sort_unstable();
    indices.dedup();

    let min_col = indices
        .iter()
        .map(|&i| cells[i].0 as i32)
        .min()
        .unwrap_or(0);
    let max_sel_col = indices
        .iter()
        .map(|&i| cells[i].0 as i32)
        .max()
        .unwrap_or(0);
    let min_row = indices
        .iter()
        .map(|&i| cells[i].1 as i32)
        .min()
        .unwrap_or(0);
    let max_sel_row = indices
        .iter()
        .map(|&i| cells[i].1 as i32)
        .max()
        .unwrap_or(0);

    let mut dcol = target.0 as i32 - old_primary.0 as i32;
    let mut drow = target.1 as i32 - old_primary.1 as i32;
    dcol = dcol.max(-min_col).min((max_col_i32 - max_sel_col).max(0));
    drow = drow.max(-min_row).min((rows_i32 - 1 - max_sel_row).max(0));

    let selected_set: HashSet<usize> = indices.iter().copied().collect();
    let mut new_selected_cells: HashSet<(u32, u32)> = HashSet::new();
    for &index in &indices {
        let (column, row) = cells[index];
        let new_column = (column as i32 + dcol).clamp(0, max_col_i32) as u32;
        let new_row = (row as i32 + drow).clamp(0, rows_i32 - 1) as u32;
        result[index] = (new_column, new_row);
        new_selected_cells.insert((new_column, new_row));
    }

    let mut occupied = new_selected_cells;
    let mut displaced = Vec::new();
    for (index, &(column, row)) in cells.iter().enumerate() {
        if selected_set.contains(&index) {
            continue;
        }
        let cell = (column, row);
        if occupied.contains(&cell) {
            displaced.push(index);
        } else {
            result[index] = cell;
            occupied.insert(cell);
        }
    }

    let mut primary_old_free = Some(old_primary);
    for index in displaced {
        let cell = if let Some(cell) = primary_old_free
            .take()
            .filter(|cell| !occupied.contains(cell))
        {
            cell
        } else {
            next_free(&occupied, cells[index], rows.max(1))
        };
        result[index] = cell;
        occupied.insert(cell);
    }
    result
}

/// True when `position` lies on the configured panel edge strip.
fn over_panel_at(config: &Config, width: u32, height: u32, position: (f32, f32)) -> bool {
    if position.0 < 0.0
        || position.0 > width as f32
        || position.1 < 0.0
        || position.1 > height as f32
    {
        return false;
    }
    let panel = &config.panel;
    let edge = panel.margin.max(0) as f32 + panel.height as f32 + PANEL_DROP_TOLERANCE;
    match panel.position {
        PanelPosition::Top => position.1 <= edge,
        PanelPosition::Bottom => position.1 >= height as f32 - edge,
    }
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
                println!("lumen-desktop {VERSION}");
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
        "lumen-desktop {VERSION} — desktop icons service for Lumen\n\
         \n\
         USAGE:\n  lumen-desktop [OPTIONS]\n\
         \n\
         OPTIONS:\n\
         \x20 --config <PATH>   Use a custom config file instead of the XDG default\n\
         \x20 --check-config    Validate the config and exit\n\
         \x20 -V, --version     Print version and exit\n\
         \x20 -h, --help        Print this help and exit\n\
         \n\
         ACTIONS:\n\
         \x20 Double-click an icon       Launch the application\n\
         \x20 Drag an icon                Move it on the desktop grid\n\
         \x20 Drag an icon onto the panel Pin the application to the taskbar\n\
         \x20 Left-drag empty desktop     Select icons with a rubber band\n\
         \x20 Right-click                Open the desktop or icon context menu\n\
         \n\
         SIGNALS:\n\
         \x20 SIGUSR1            Reload the configuration and desktop entries"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, name: &str) -> DesktopEntry {
        DesktopEntry {
            id: id.to_string(),
            path: PathBuf::from(format!("/tmp/{id}.desktop")),
            entry_type: Some("Application".to_string()),
            name: name.to_string(),
            exec: format!("/usr/bin/{id}"),
            icon: None,
            startup_wm_class: None,
            terminal: false,
            working_dir: None,
            hidden: false,
            no_display: false,
        }
    }

    fn items(ids: &[&str]) -> Vec<DesktopItem> {
        ids.iter()
            .map(|id| DesktopItem::new(entry(id, &id.to_uppercase())))
            .collect()
    }

    #[test]
    fn computes_rows_and_cell_rects() {
        assert_eq!(rows_for_height(1080.0), 11);
        assert_eq!(rows_for_height(720.0), 7);
        assert_eq!(rows_for_height(10.0), 1);
        assert_eq!(rows_for_height(0.0), FALLBACK_ROWS);
        assert_eq!(cell_rect(0, 0), (12.0, 12.0, 88.0, 92.0));
        assert_eq!(cell_rect(0, 1), (12.0, 108.0, 88.0, 92.0));
        assert_eq!(cell_rect(1, 0), (104.0, 12.0, 88.0, 92.0));
    }

    #[test]
    fn hit_test_finds_cells_and_ignores_gaps() {
        let rects: Vec<_> = [(0, 0), (0, 1), (1, 0)]
            .into_iter()
            .map(|(c, r)| cell_rect(c, r))
            .collect();
        assert_eq!(hit_test_rects(&rects, 20.0, 20.0), Some(0));
        assert_eq!(hit_test_rects(&rects, 20.0, 150.0), Some(1));
        assert_eq!(hit_test_rects(&rects, 150.0, 20.0), Some(2));
        assert_eq!(hit_test_rects(&rects, 102.0, 20.0), None);
        assert_eq!(hit_test_rects(&rects, 500.0, 500.0), None);
    }

    #[test]
    fn layout_places_new_items_column_major_and_skips_occupied_cells() {
        let items = items(&["a", "b", "c"]);
        let mut saved = HashMap::new();
        saved.insert("c".to_string(), (0, 0));
        let cells = layout_cells(&items, &saved, 2);
        assert_eq!(cells, vec![(0, 1), (1, 0), (0, 0)]);
    }

    #[test]
    fn layout_clamps_saved_rows_and_resolves_duplicates() {
        let items = items(&["a", "b", "c"]);
        let mut saved = HashMap::new();
        saved.insert("a".to_string(), (2, 99));
        saved.insert("b".to_string(), (2, 99));
        let cells = layout_cells(&items, &saved, 3);
        assert_eq!(cells, vec![(2, 2), (3, 0), (0, 0)]);
        assert!(cells.iter().collect::<HashSet<_>>().len() == 3);
    }

    #[test]
    fn grid_cell_at_rounds_to_nearest_cell_and_clamps() {
        assert_eq!(grid_cell_at(4, 800.0, 600.0, 20.0, 20.0), (0, 0));
        assert_eq!(grid_cell_at(4, 800.0, 600.0, 150.0, 150.0), (1, 1));
        assert_eq!(grid_cell_at(4, 800.0, 600.0, -50.0, -50.0), (0, 0));
        assert_eq!(grid_cell_at(4, 800.0, 600.0, 5000.0, 5000.0), (7, 3));
        assert_eq!(max_cols(800.0), 8);
        assert_eq!(max_cols(50.0), 1);
    }

    #[test]
    fn selection_rect_picks_intersecting_icons() {
        let rects: Vec<_> = [(0, 0), (1, 0), (2, 0)]
            .into_iter()
            .map(|(c, r)| cell_rect(c, r))
            .collect();
        let picked = selection_in_rect(&rects, (90.0, 5.0), (190.0, 90.0));
        assert_eq!(picked, vec![0, 1]);
        let picked = selection_in_rect(&rects, (500.0, 500.0), (510.0, 510.0));
        assert!(picked.is_empty());
    }

    #[test]
    fn live_selection_preview_merges_base_and_current_band() {
        let rects: Vec<_> = [(0, 0), (1, 0), (2, 0)]
            .into_iter()
            .map(|(c, r)| cell_rect(c, r))
            .collect();
        // A plain band replaces the selection with what it currently covers.
        assert_eq!(
            selection_result(&rects, (90.0, 5.0), (190.0, 90.0), &[]),
            vec![0, 1]
        );
        assert_eq!(
            selection_result(&rects, (0.0, 0.0), (20.0, 20.0), &[]),
            vec![0]
        );
        // Ctrl+band keeps the pre-existing selection and adds covered icons.
        assert_eq!(
            selection_result(&rects, (90.0, 5.0), (190.0, 90.0), &[2]),
            vec![0, 1, 2]
        );
        // Shrinking the band drops icons it no longer covers.
        assert_eq!(
            selection_result(&rects, (90.0, 5.0), (100.0, 90.0), &[2]),
            vec![0, 2]
        );
    }

    #[test]
    fn move_cells_shifts_dragged_icon_and_displaces_occupant() {
        let cells = vec![(0, 0), (0, 1), (0, 2)];
        let moved = move_cells(4, 4, &cells, &[0], 0, (0, 1));
        assert_eq!(moved[0], (0, 1));
        assert_eq!(moved[1], (0, 0));
        assert_eq!(moved[2], (0, 2));
    }

    #[test]
    fn move_cells_moves_selection_group_within_bounds() {
        let cells = vec![(0, 0), (0, 1), (1, 1)];
        let moved = move_cells(2, 2, &cells, &[0, 1], 0, (3, 5));
        assert_eq!(moved[0], (2, 0));
        assert_eq!(moved[1], (2, 1));
        // Dropping onto an occupied cell pushes the other icon to a free cell.
        let moved = move_cells(2, 2, &cells, &[0, 1], 0, (1, 1));
        assert_eq!(moved[0], (1, 0));
        assert_eq!(moved[1], (1, 1));
        assert_eq!(moved[2], (0, 0));
        assert_eq!(moved.iter().collect::<HashSet<_>>().len(), 3);
    }

    #[test]
    fn positions_round_trip_through_desktop_toml() {
        let dir =
            std::env::temp_dir().join(format!("lumen-desktop-positions-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("desktop.toml");
        let items = items(&["a", "b"]);
        let positions = HashMap::from([("a".to_string(), (2, 1)), ("b".to_string(), (0, 3))]);
        save_positions(&path, &items, &positions).unwrap();
        let loaded = load_positions(&path);
        assert_eq!(loaded, positions);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# Lumen desktop icon positions."));
        let _ = fs::remove_dir_all(&dir);
    }

    fn desktop_with_animations(label: &str, animations: bool) -> (Desktop, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("lumen-desktop-anim-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        let mut config = Config::default();
        config.ui.animations = animations;
        let mut desktop = Desktop::new(config, dir.join("config.toml"), dir.join("Desktop"))
            .expect("desktop state");
        desktop.items = items(&["a", "b"]);
        (desktop, dir)
    }

    #[test]
    fn animations_advance_hover_and_menu_then_stop() {
        let (mut desktop, dir) = desktop_with_animations("on", true);
        let unit = Id::MAIN;
        assert!(desktop.pointer_moved(unit, 20.0, 20.0, false));
        assert!(desktop.animating());
        assert_eq!(desktop.hover_fade.level(&0), 0.0);

        let base = Instant::now();
        let mut now = base;
        for _ in 0..240 {
            if !desktop.animating() {
                break;
            }
            now += Duration::from_millis(16);
            assert!(desktop.advance_animation(now));
        }
        assert!(!desktop.animating());
        assert_eq!(desktop.hover_fade.level(&0), 1.0);
        assert!(!desktop.advance_animation(now + Duration::from_millis(16)));

        desktop.open_menu(unit, MenuKind::Desktop, (100.0, 100.0));
        assert_eq!(desktop.menu_reveal, 0.0);
        assert!(desktop.animating());
        for _ in 0..240 {
            if !desktop.animating() {
                break;
            }
            now += Duration::from_millis(16);
            desktop.advance_animation(now);
        }
        assert!(!desktop.animating());
        assert_eq!(desktop.menu_reveal, 1.0);
        assert!(!desktop.advance_animation(now + Duration::from_millis(16)));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn disabled_animations_snap_hover_and_menu() {
        let (mut desktop, dir) = desktop_with_animations("off", false);
        let unit = Id::MAIN;
        assert!(desktop.pointer_moved(unit, 20.0, 20.0, false));
        assert_eq!(desktop.hover_fade.level(&0), 1.0);
        assert!(!desktop.animating());
        assert!(!desktop.advance_animation(Instant::now()));

        desktop.open_menu(unit, MenuKind::Desktop, (100.0, 100.0));
        assert_eq!(desktop.menu_reveal, 1.0);
        assert!(!desktop.animating());
        desktop.close_menu();
        assert!(!desktop.animating());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn icon_menu_offers_delete_from_desktop() {
        let (mut desktop, dir) = desktop_with_animations("menu-delete", false);
        desktop.open_menu(Id::MAIN, MenuKind::Icon(1), (100.0, 100.0));
        let menu = desktop.menu.as_ref().expect("icon menu");
        let entry = menu
            .entries
            .iter()
            .find(|entry| entry.label.as_deref() == Some("Удалить с рабочего стола"))
            .expect("delete action in icon menu");
        assert_eq!(entry.action, MenuAction::Delete(1));
        assert!(entry.enabled);
        assert!(!entry.default);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn deleting_desktop_icon_trashes_file_and_updates_state() {
        let dir = std::env::temp_dir().join(format!("lumen-desktop-delete-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let desktop_dir = dir.join("Desktop");
        fs::create_dir_all(&desktop_dir).unwrap();
        for (name, label) in [("alpha", "Alpha"), ("beta", "Beta")] {
            fs::write(
                desktop_dir.join(format!("{name}.desktop")),
                format!("[Desktop Entry]\nType=Application\nName={label}\nExec=true\n"),
            )
            .unwrap();
        }
        let mut config = Config::default();
        config.ui.animations = false;
        let mut desktop =
            Desktop::new(config, dir.join("config.toml"), desktop_dir.clone()).unwrap();
        assert_eq!(
            desktop
                .items
                .iter()
                .map(|item| item.entry.id.as_str())
                .collect::<Vec<_>>(),
            ["alpha", "beta"]
        );
        desktop.positions.insert("alpha".to_string(), (1, 2));
        desktop.positions.insert("beta".to_string(), (0, 0));
        desktop.select_only(0);
        desktop.open_menu(Id::MAIN, MenuKind::Icon(0), (100.0, 100.0));

        desktop.delete_item_with(0, |path| fs::remove_file(path));

        assert!(!desktop_dir.join("alpha.desktop").exists());
        assert!(desktop_dir.join("beta.desktop").exists());
        assert_eq!(desktop.items.len(), 1);
        assert_eq!(desktop.items[0].entry.id, "beta");
        assert!(desktop.selection.is_empty());
        assert!(desktop.menu.is_none());
        assert!(!desktop.positions.contains_key("alpha"));
        assert_eq!(desktop.positions.get("beta"), Some(&(0, 0)));
        let saved = load_positions(&desktop.positions_path());
        assert!(saved.contains_key("beta"));
        assert!(!saved.contains_key("alpha"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_desktop_icon_delete_keeps_item() {
        let (mut desktop, dir) = desktop_with_animations("delete-fail", false);
        desktop.select_only(0);
        desktop.delete_item_with(0, |_| Err(io::Error::other("permission denied")));
        assert_eq!(desktop.items.len(), 2);
        assert_eq!(desktop.selection, vec![0]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_location_passes_directory_to_xdg_open() {
        let dir = Path::new("/tmp");
        let command = location_command(dir);
        assert_eq!(command.get_program(), "xdg-open");
        let args: Vec<&str> = command
            .get_args()
            .map(|arg| arg.to_str().expect("utf-8 argument"))
            .collect();
        assert_eq!(args, ["/tmp"]);
        assert_eq!(
            command.get_current_dir(),
            Some(std::path::Path::new("/tmp"))
        );
    }

    #[test]
    fn detects_bottom_and_top_panel_drop_zones() {
        let mut config = Config::default();
        assert!(over_panel_at(&config, 1920, 1080, (900.0, 1060.0)));
        assert!(over_panel_at(&config, 1920, 1080, (900.0, 1038.0)));
        assert!(!over_panel_at(&config, 1920, 1080, (900.0, 900.0)));
        assert!(!over_panel_at(&config, 1920, 1080, (1925.0, 1060.0)));

        config.panel.position = PanelPosition::Top;
        config.panel.margin = 4;
        assert!(over_panel_at(&config, 1920, 1080, (900.0, 40.0)));
        assert!(!over_panel_at(&config, 1920, 1080, (900.0, 1060.0)));
    }

    #[test]
    fn truncates_initial_labels() {
        assert_eq!(initial_label("QTerminal"), "QTerminal");
        assert_eq!(initial_label("   "), "Application");
        assert_eq!(
            initial_label("VeryLongApplicationName"),
            "VeryLongApplicationName"
        );
        assert_eq!(
            initial_label("1234567890123456789012345"),
            "12345678901234567890123…"
        );
        assert_eq!(
            initial_label("12345678901234567890123456789")
                .chars()
                .count(),
            24
        );
    }

    #[test]
    fn buffer_scale_is_integer_only() {
        assert_eq!(buffer_scale(120), 1);
        assert_eq!(buffer_scale(180), 1);
        assert_eq!(buffer_scale(240), 2);
        assert_eq!(buffer_scale(360), 3);
    }

    #[test]
    fn pin_uses_startup_wm_class_and_desktop_id() {
        let entry = DesktopEntry {
            startup_wm_class: Some("VSCodium".to_string()),
            ..entry("codium", "VSCodium")
        };
        let pin = pin_from_entry(&entry);
        assert_eq!(pin.app_id, "VSCodium");
        assert_eq!(pin.desktop_id.as_deref(), Some("codium"));
        assert_eq!(pin.name.as_deref(), Some("VSCodium"));

        let plain = DesktopEntry {
            id: "qterminal".to_string(),
            startup_wm_class: None,
            name: String::new(),
            ..entry
        };
        let pin = pin_from_entry(&plain);
        assert_eq!(pin.app_id, "qterminal");
        assert_eq!(pin.name, None);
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
