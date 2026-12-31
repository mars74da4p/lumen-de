//! Launcher state, update logic and Windows 10-style Start view.
//!
//! The surface is a compact `Layer::Overlay` panel anchored above the taskbar
//! at the left edge, sized to the classic Windows 10 Start geometry
//! (648×639 logical pixels). It is laid out like Windows 10 Start: a 48 px
//! navigation rail, a search box and alphabetical app list, and a 3-column
//! grid of medium (96×96) tiles on the right. Typing filters the catalog with
//! a short debounce, Up/Down move the selection, Enter launches, and Escape,
//! a click outside, or losing focus closes the launcher.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use iced::font::Weight;
use iced::widget::canvas;
use iced::widget::{button, column, container, image, row, space, svg, text, text_input};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Padding, Shadow, Subscription,
    Task, Theme,
};
use iced_layershell::to_layer_message;
use lumen_apps::app_icons::{self, AppIcon};
use lumen_apps::desktop;
use lumen_apps::pinned::{PinnedApp, PinnedStore};
use lumen_config::{Config, LauncherConfig, PanelPosition};
use serde::Deserialize;

use crate::catalog::LauncherApp;
use crate::history::{self, LaunchHistory};
use crate::icons::{RailIcon, RailIconKind};
use crate::search::{self, Candidate};

/// Widget id of the search field, used to focus it automatically.
const INPUT_ID: &str = "lumen-launcher-search";
/// Delay before applying typed text to the result list.
const QUERY_DEBOUNCE: Duration = Duration::from_millis(55);
/// Width of the Start panel in logical pixels (Windows 10 default).
pub(crate) const PANEL_WIDTH: f32 = 648.0;
/// Height of the Start panel in logical pixels (Windows 10 on 1080p).
pub(crate) const PANEL_HEIGHT: f32 = 639.0;
/// Width of the left navigation rail.
const RAIL_WIDTH: f32 = 48.0;
/// Width of the navigation rail button.
const RAIL_BUTTON: f32 = 48.0;
/// Side length of rail icons.
const RAIL_ICON: f32 = 20.0;
/// Width of the application list column.
const LIST_WIDTH: f32 = 296.0;
/// Height of the search area above the list.
const SEARCH_AREA_HEIGHT: f32 = 50.0;
/// Height of the search input itself.
const SEARCH_HEIGHT: f32 = 32.0;
/// Height of an application row in the list.
const ROW_HEIGHT: f32 = 34.0;
/// Height of an alphabetical section header.
const SECTION_HEIGHT: f32 = 28.0;
/// Icon edge length in application rows.
const ROW_ICON_SIZE: f32 = 24.0;
/// Height of the error strip between search and list.
const ERROR_HEIGHT: f32 = 24.0;
/// Tile side length (medium tile).
const TILE_SIZE: f32 = 96.0;
/// Gap between tiles.
const TILE_GAP: f32 = 8.0;
/// Medium tile icon size.
const TILE_ICON_SIZE: f32 = 36.0;
/// Number of tile columns when the app list is visible.
const TILE_COLUMNS: usize = 3;
/// Number of tile columns when the app list is collapsed.
const TILE_COLUMNS_WIDE: usize = 5;
/// Number of tile rows that fit in the panel.
const TILE_ROWS: usize = 6;
/// Top padding of the tile grid (23 px total vertical slack / 2, bottom 11).
const TILE_PADDING_TOP: f32 = 12.0;
/// Bottom padding of the tile grid.
const TILE_PADDING_BOTTOM: f32 = 11.0;
/// Gap between the panel and the taskbar.
const PANEL_GAP: f32 = 0.0;
/// Gap between the panel and the left screen edge.
pub(crate) const PANEL_MARGIN: f32 = 0.0;

/// Font used for all launcher text (closest installed match to Segoe UI).
const UI_FONT: Font = Font::with_name("Inter");

/// What activating a result does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Launch a catalog application by index.
    App(usize),
    /// Print a `--dmenu` line by index.
    Dmenu(usize),
}

/// Actions available from the navigation rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RailAction {
    /// Open the user's home folder.
    Home,
    /// Open the Documents folder.
    Documents,
    /// Open the Pictures folder.
    Pictures,
    /// Open the system settings application.
    Settings,
    /// Open the session power/logout helper.
    Power,
}

/// Where the launcher gets its entries from.
#[derive(Debug, Clone)]
enum Source {
    Applications,
    Dmenu(Vec<String>),
}

/// One visible result row.
#[derive(Debug, Clone, Copy)]
struct ResultRow {
    target: Target,
    section: Option<char>,
}

/// A laid-out entry in the application list.
#[derive(Debug, Clone, Copy)]
enum ListEntry {
    Section {
        label: char,
        top: f32,
        height: f32,
    },
    Row {
        index: usize,
        row: ResultRow,
        top: f32,
        height: f32,
    },
}

impl ListEntry {
    fn top(self) -> f32 {
        match self {
            Self::Section { top, .. } | Self::Row { top, .. } => top,
        }
    }

    fn height(self) -> f32 {
        match self {
            Self::Section { height, .. } | Self::Row { height, .. } => height,
        }
    }
}

/// Messages handled by the launcher.
#[to_layer_message]
#[derive(Debug, Clone)]
pub enum Message {
    /// A layer surface was created; focus the search field.
    WindowOpened,
    /// A layer surface was closed.
    WindowClosed,
    /// Focus the search field (also sent when the surface gains focus).
    FocusInput,
    /// The layer surface lost keyboard focus.
    WindowUnfocused,
    /// The search field text changed.
    QueryChanged(String),
    /// Debounced query apply with its generation number.
    QueryDebounced(u64),
    /// Move the selection up one row.
    SelectPrev,
    /// Move the selection down one row.
    SelectNext,
    /// Activate the highlighted result.
    ActivateSelected,
    /// Activate a clicked row or tile.
    Activate(Target),
    /// Collapse or expand the app list.
    ToggleList,
    /// Run a navigation rail action.
    Rail(RailAction),
    /// Scroll the app list by the given number of pixels (positive = up).
    ScrollBy(f32),
    /// Close the launcher (Escape or focus lost).
    Dismiss,
}

/// Launcher application state.
pub struct Launcher {
    launcher_config: LauncherConfig,
    source: Source,
    catalog: Vec<LauncherApp>,
    pinned_ranks: Vec<Option<usize>>,
    favorite_ids: Vec<String>,
    history: LaunchHistory,
    query: String,
    applied_query: String,
    query_generation: u64,
    selected: usize,
    selection_visible: bool,
    rows: Vec<ResultRow>,
    tile_apps: Vec<usize>,
    list_visible: bool,
    list_scroll: f32,
    error: Option<String>,
    /// Icon lookup results for desktop ids that have been shown so far.
    icons: HashMap<String, Option<AppIcon>>,
    /// Open pipe to the click-outside helper; dropping it makes the helper
    /// exit with the launcher.
    backdrop_stdin: Option<ChildStdin>,
    /// Dismiss signals from the click-outside helper and the single-instance
    /// toggle socket, keyed by subscription id.
    dismiss_events: Vec<(u64, smol::channel::Receiver<()>)>,
    /// Keeps the single-instance socket bound while the launcher runs.
    _instance: Option<crate::instance::InstanceGuard>,
    /// Whether the surface has received keyboard focus, so an initial
    /// `Unfocused` event before mapping does not close the launcher.
    focused: bool,
}

/// Generates unique subscription keys for dismiss event streams.
static NEXT_DISMISS_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Default, Deserialize)]
struct DesktopFile {
    #[serde(default)]
    icon: Vec<DesktopIcon>,
}

#[derive(Debug, Deserialize)]
struct DesktopIcon {
    desktop_id: String,
}

impl Launcher {
    /// Loads catalog, pinned apps, history and initial results for a new
    /// launcher invocation.
    #[must_use]
    pub fn load(
        config: &Config,
        config_path: &Path,
        initial_query: String,
        dmenu_lines: Option<Vec<String>>,
    ) -> Self {
        let history = LaunchHistory::load(config_path.with_file_name("launcher-history.toml"));
        let (source, catalog, pinned): (Source, Vec<LauncherApp>, Vec<PinnedApp>) =
            match dmenu_lines {
                Some(lines) => (Source::Dmenu(lines), Vec::new(), Vec::new()),
                None => (
                    Source::Applications,
                    crate::catalog::load_catalog(),
                    PinnedStore::load(config_path.with_file_name("pinned.toml"))
                        .apps()
                        .to_vec(),
                ),
            };
        let selection_visible = !initial_query.trim().is_empty();
        let mut state = Self {
            launcher_config: config.launcher.clone(),
            pinned_ranks: pinned_ranks(&catalog, &pinned),
            favorite_ids: desktop_favorite_ids(config_path),
            source,
            catalog,
            history,
            query: initial_query.clone(),
            applied_query: initial_query,
            query_generation: 0,
            selected: 0,
            selection_visible,
            rows: Vec::new(),
            tile_apps: Vec::new(),
            list_visible: true,
            list_scroll: 0.0,
            error: None,
            icons: HashMap::new(),
            backdrop_stdin: None,
            dismiss_events: Vec::new(),
            _instance: None,
            focused: false,
        };
        state.rebuild_tiles();
        state.rebuild_results();
        state
    }

    /// Initial state and focus task for `iced_layershell::application`.
    pub fn boot(
        config: &Config,
        config_path: &Path,
        initial_query: String,
        dmenu_lines: Option<Vec<String>>,
        single_instance: Option<(crate::instance::InstanceGuard, smol::channel::Receiver<()>)>,
    ) -> (Self, Task<Message>) {
        let mut state = Self::load(config, config_path, initial_query, dmenu_lines);
        if let Some((stdin, events)) = spawn_backdrop() {
            state.backdrop_stdin = Some(stdin);
            let id = NEXT_DISMISS_ID.fetch_add(1, Ordering::Relaxed);
            state.dismiss_events.push((id, events));
        }
        if let Some((guard, events)) = single_instance {
            state._instance = Some(guard);
            let id = NEXT_DISMISS_ID.fetch_add(1, Ordering::Relaxed);
            state.dismiss_events.push((id, events));
        }
        let task = iced::widget::operation::focus(INPUT_ID);
        (state, task)
    }

    /// Handles a launcher message.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::WindowOpened => iced::widget::operation::focus(INPUT_ID),
            Message::FocusInput => {
                self.focused = true;
                iced::widget::operation::focus(INPUT_ID)
            }
            Message::WindowUnfocused => {
                if self.focused {
                    self.focused = false;
                    iced::exit()
                } else {
                    Task::none()
                }
            }
            Message::WindowClosed | Message::Dismiss => iced::exit(),
            Message::QueryChanged(query) => {
                self.selection_visible = !query.trim().is_empty();
                self.on_query_changed(query)
            }
            Message::QueryDebounced(generation) => {
                if generation == self.query_generation && self.applied_query != self.query {
                    self.applied_query = self.query.clone();
                    self.selected = 0;
                    self.list_scroll = 0.0;
                    self.rebuild_results();
                }
                Task::none()
            }
            Message::SelectPrev => {
                if !self.rows.is_empty() {
                    self.selection_visible = true;
                    self.selected = if self.selected == 0 {
                        self.rows.len() - 1
                    } else {
                        self.selected - 1
                    };
                    self.ensure_selected_visible();
                }
                Task::none()
            }
            Message::SelectNext => {
                if !self.rows.is_empty() {
                    self.selection_visible = true;
                    self.selected = (self.selected + 1) % self.rows.len();
                    self.ensure_selected_visible();
                }
                Task::none()
            }
            Message::ActivateSelected => self.activate_selected(),
            Message::Activate(target) => self.activate(target),
            Message::ToggleList => {
                self.list_visible = !self.list_visible;
                self.ensure_icons();
                Task::none()
            }
            Message::Rail(action) => self.run_rail_action(action),
            Message::ScrollBy(delta) => {
                let max = self.max_scroll();
                self.list_scroll = (self.list_scroll - delta).clamp(0.0, max);
                self.ensure_icons();
                Task::none()
            }
            // Layer-shell control messages generated by `to_layer_message`
            // are handled by the runtime.
            _ => Task::none(),
        }
    }

    fn on_query_changed(&mut self, query: String) -> Task<Message> {
        self.query = query;
        self.error = None;
        self.query_generation = self.query_generation.wrapping_add(1);
        let generation = self.query_generation;
        if self.query.trim().is_empty() {
            self.applied_query = self.query.clone();
            self.selected = 0;
            self.list_scroll = 0.0;
            self.rebuild_results();
            return Task::none();
        }
        Task::perform(
            async {
                smol::Timer::after(QUERY_DEBOUNCE).await;
            },
            move |()| Message::QueryDebounced(generation),
        )
    }

    fn activate_selected(&mut self) -> Task<Message> {
        if self.applied_query != self.query {
            self.applied_query = self.query.clone();
            self.selected = 0;
            self.rebuild_results();
        }
        let Some(row) = self.rows.get(self.selected).copied() else {
            return Task::none();
        };
        self.activate(row.target)
    }

    fn activate(&mut self, target: Target) -> Task<Message> {
        match target {
            Target::App(index) => self.launch_app(index),
            Target::Dmenu(index) => self.select_dmenu(index),
        }
    }

    fn launch_app(&mut self, index: usize) -> Task<Message> {
        let Some(app) = self.catalog.get(index) else {
            return Task::none();
        };
        let configured_terminal = available_terminal(&self.launcher_config.terminal);
        if let Err(err) = desktop::launch_with_terminal(&app.entry, configured_terminal.as_deref())
        {
            eprintln!("[lumen-launcher] {err}");
            self.error = Some(err);
            return Task::none();
        }
        let now = history::unix_now();
        self.history.record(&app.entry.id, now);
        if let Err(err) = self.history.save() {
            eprintln!("[lumen-launcher] failed to save launch history: {err}");
        }
        iced::exit()
    }

    fn select_dmenu(&mut self, index: usize) -> Task<Message> {
        let Source::Dmenu(lines) = &self.source else {
            return Task::none();
        };
        let Some(line) = lines.get(index) else {
            return Task::none();
        };
        println!("{line}");
        iced::exit()
    }

    fn run_rail_action(&mut self, action: RailAction) -> Task<Message> {
        match action {
            RailAction::Home => {
                let Some(home) = env::var_os("HOME").map(std::path::PathBuf::from) else {
                    return Task::none();
                };
                self.open_path(home)
            }
            RailAction::Documents => {
                self.open_user_folder(desktop::user_documents_dir(), "Documents")
            }
            RailAction::Pictures => self.open_user_folder(desktop::user_pictures_dir(), "Pictures"),
            RailAction::Settings => {
                let Some(index) = self.settings_app() else {
                    return Task::none();
                };
                self.launch_app(index)
            }
            RailAction::Power => self.open_power_menu(),
        }
    }

    /// Opens an XDG user folder, falling back to the home directory when it
    /// has not been created yet.
    fn open_user_folder(
        &mut self,
        preferred: Option<std::path::PathBuf>,
        fallback_name: &str,
    ) -> Task<Message> {
        let Some(home) = env::var_os("HOME").map(std::path::PathBuf::from) else {
            return Task::none();
        };
        let path = folder_target(&home, preferred, fallback_name);
        self.open_path(path)
    }

    fn open_path(&self, path: std::path::PathBuf) -> Task<Message> {
        if let Err(err) = Command::new("xdg-open").arg(&path).spawn() {
            eprintln!("[lumen-launcher] failed to open {}: {err}", path.display());
            return Task::none();
        }
        iced::exit()
    }

    /// Opens the first available session/logout dialog. Falls back to asking
    /// labwc to end the session when no helper is installed.
    fn open_power_menu(&self) -> Task<Message> {
        for program in ["wlogout", "lxqt-leave"] {
            match Command::new(program).spawn() {
                Ok(_) => return iced::exit(),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                Err(err) => {
                    eprintln!("[lumen-launcher] failed to start {program}: {err}");
                    return Task::none();
                }
            }
        }
        match Command::new("labwc").arg("--exit").spawn() {
            Ok(_) => iced::exit(),
            Err(err) => {
                eprintln!("[lumen-launcher] failed to end session: {err}");
                Task::none()
            }
        }
    }

    fn settings_app(&self) -> Option<usize> {
        const ID_HINTS: [&str; 7] = [
            "systemsettings",
            "lxqt-config",
            "gnome-control-center",
            "xfce-settings",
            "mate-control-center",
            "cinnamon-settings",
            "plasma-workspace",
        ];
        const NAME_HINTS: [&str; 6] = [
            "настройк",
            "параметры",
            "панель управления",
            "settings",
            "control center",
            "control panel",
        ];
        let by_id = self.catalog.iter().position(|app| {
            let id = app.entry.id.to_ascii_lowercase();
            ID_HINTS.iter().any(|hint| id.contains(hint))
        });
        by_id.or_else(|| {
            self.catalog.iter().position(|app| {
                let name = app.entry.name.to_lowercase();
                NAME_HINTS.iter().any(|hint| name.contains(hint))
            })
        })
    }

    fn max_results(&self) -> usize {
        self.launcher_config.max_results.clamp(1, 50)
    }

    fn rebuild_tiles(&mut self) {
        if !matches!(self.source, Source::Applications) {
            self.tile_apps.clear();
            return;
        }
        let mut order = Vec::new();
        // 1. Apps pinned to the taskbar, in pin order.
        let mut pinned: Vec<(usize, usize)> = self
            .pinned_ranks
            .iter()
            .enumerate()
            .filter_map(|(index, rank)| rank.map(|rank| (rank, index)))
            .collect();
        pinned.sort_unstable();
        order.extend(pinned.into_iter().map(|(_, index)| index));
        // 2. Favorites placed on the desktop, matching the desktop layout order.
        for id in &self.favorite_ids {
            if let Some(index) = self
                .catalog
                .iter()
                .position(|app| app.entry.id.eq_ignore_ascii_case(id))
                && !order.contains(&index)
            {
                order.push(index);
            }
        }
        // 3. Recently used apps, then the remaining catalog alphabetically.
        let now = history::unix_now();
        let candidates: Vec<Candidate<'_>> = self
            .catalog
            .iter()
            .enumerate()
            .map(|(index, app)| Candidate {
                id: &app.entry.id,
                name: &app.entry.name,
                pinned_rank: self.pinned_ranks[index],
                history_score: self.history.score(&app.entry.id, now),
            })
            .collect();
        let ranked = search::rank("", &candidates, self.launcher_config.fuzzy, usize::MAX);
        for index in ranked {
            if !order.contains(&index) {
                order.push(index);
            }
        }
        self.tile_apps = order;
    }

    fn rebuild_results(&mut self) {
        let now = history::unix_now();
        let rows = match &self.source {
            Source::Applications => {
                if self.applied_query.trim().is_empty() {
                    let mut indices: Vec<usize> = (0..self.catalog.len()).collect();
                    indices.sort_by(|&left, &right| {
                        let left_app = &self.catalog[left];
                        let right_app = &self.catalog[right];
                        section_key(&left_app.entry.name)
                            .cmp(&section_key(&right_app.entry.name))
                            .then_with(|| {
                                left_app
                                    .entry
                                    .name
                                    .to_lowercase()
                                    .cmp(&right_app.entry.name.to_lowercase())
                            })
                            .then_with(|| left_app.entry.id.cmp(&right_app.entry.id))
                    });
                    indices
                        .into_iter()
                        .map(|index| ResultRow {
                            target: Target::App(index),
                            section: Some(section_key(&self.catalog[index].entry.name)),
                        })
                        .collect()
                } else {
                    let candidates: Vec<Candidate<'_>> = self
                        .catalog
                        .iter()
                        .enumerate()
                        .map(|(index, app)| Candidate {
                            id: &app.entry.id,
                            name: &app.entry.name,
                            pinned_rank: self.pinned_ranks[index],
                            history_score: self.history.score(&app.entry.id, now),
                        })
                        .collect();
                    search::rank(
                        &self.applied_query,
                        &candidates,
                        self.launcher_config.fuzzy,
                        self.max_results(),
                    )
                    .into_iter()
                    .map(|index| ResultRow {
                        target: Target::App(index),
                        section: None,
                    })
                    .collect()
                }
            }
            Source::Dmenu(lines) => {
                let candidates: Vec<Candidate<'_>> = lines
                    .iter()
                    .map(|line| Candidate {
                        id: line,
                        name: line,
                        pinned_rank: None,
                        history_score: 0.0,
                    })
                    .collect();
                search::rank(
                    &self.applied_query,
                    &candidates,
                    self.launcher_config.fuzzy,
                    self.max_results(),
                )
                .into_iter()
                .map(|index| ResultRow {
                    target: Target::Dmenu(index),
                    section: None,
                })
                .collect()
            }
        };
        self.rows = rows;
        if self.selected >= self.rows.len() {
            self.selected = self.rows.len().saturating_sub(1);
        }
        self.ensure_icons();
    }

    /// Builds the flattened, positioned list entries used by layout, hit
    /// rendering, scrolling and icon prefetching.
    fn list_layout(&self) -> (Vec<ListEntry>, f32) {
        let mut entries = Vec::with_capacity(self.rows.len() + 8);
        let mut y = 0.0;
        let mut current: Option<char> = None;
        for (index, row) in self.rows.iter().enumerate() {
            if row.section != current {
                current = row.section;
                if let Some(label) = row.section {
                    entries.push(ListEntry::Section {
                        label,
                        top: y,
                        height: SECTION_HEIGHT,
                    });
                    y += SECTION_HEIGHT;
                }
            }
            entries.push(ListEntry::Row {
                index,
                row: *row,
                top: y,
                height: ROW_HEIGHT,
            });
            y += ROW_HEIGHT;
        }
        (entries, y)
    }

    fn list_viewport_height(&self) -> f32 {
        let error = if self.error.is_some() {
            ERROR_HEIGHT
        } else {
            0.0
        };
        (PANEL_HEIGHT - SEARCH_AREA_HEIGHT - error).max(0.0)
    }

    fn max_scroll(&self) -> f32 {
        let (_, total) = self.list_layout();
        (total - self.list_viewport_height()).max(0.0)
    }

    fn visible_entries(&self) -> Vec<ListEntry> {
        let (entries, _) = self.list_layout();
        let viewport = self.list_viewport_height();
        let scroll = self.list_scroll;
        entries
            .into_iter()
            .filter(|entry| {
                entry.top() + entry.height() > scroll && entry.top() < scroll + viewport
            })
            .collect()
    }

    fn ensure_selected_visible(&mut self) {
        let (entries, _) = self.list_layout();
        let Some(entry) = entries
            .into_iter()
            .find(|entry| matches!(entry, ListEntry::Row { index, .. } if *index == self.selected))
        else {
            return;
        };
        let viewport = self.list_viewport_height();
        let top = entry.top();
        let bottom = top + entry.height();
        if top < self.list_scroll {
            self.list_scroll = top;
        } else if bottom > self.list_scroll + viewport {
            self.list_scroll = bottom - viewport;
        }
        let max = self.max_scroll();
        self.list_scroll = self.list_scroll.clamp(0.0, max);
        self.ensure_icons();
    }

    /// Resolves and caches icons only for rows and tiles currently visible.
    fn ensure_icons(&mut self) {
        let mut ids: Vec<String> = Vec::new();
        for entry in self.visible_entries() {
            if let ListEntry::Row { row, .. } = entry
                && let Target::App(index) = row.target
                && let Some(app) = self.catalog.get(index)
            {
                ids.push(app.entry.id.clone());
            }
        }
        let tile_limit = self.tile_limit();
        for &index in self.tile_apps.iter().take(tile_limit) {
            if let Some(app) = self.catalog.get(index) {
                ids.push(app.entry.id.clone());
            }
        }
        for id in ids {
            if self.icons.contains_key(&id) {
                continue;
            }
            let icon = self
                .catalog
                .iter()
                .find(|app| app.entry.id == id)
                .and_then(|app| app_icons::resolve_entry(&app.entry));
            self.icons.insert(id, icon);
        }
    }

    fn tile_limit(&self) -> usize {
        if self.list_visible {
            TILE_COLUMNS * TILE_ROWS
        } else {
            TILE_COLUMNS_WIDE * TILE_ROWS
        }
    }

    fn tile_columns(&self) -> usize {
        if self.list_visible {
            TILE_COLUMNS
        } else {
            TILE_COLUMNS_WIDE
        }
    }

    /// Subscriptions: runtime events (window lifecycle, keyboard, wheel) and
    /// dismiss signals from the backdrop helper and single-instance socket.
    pub fn subscription(&self) -> Subscription<Message> {
        let mut subscriptions: Vec<Subscription<Message>> =
            vec![iced::event::listen_with(window_event)];
        for (id, events) in &self.dismiss_events {
            subscriptions.push(Subscription::run_with(
                DismissSubscription {
                    id: *id,
                    events: events.clone(),
                },
                |key| dismiss_stream(key.events.clone()),
            ));
        }
        Subscription::batch(subscriptions)
    }

    /// Builds the Start panel view filling the layer surface.
    pub fn view(&self) -> Element<'_, Message> {
        let body: Element<'_, Message> = match &self.source {
            Source::Applications => {
                let mut main = row![].width(Length::Fill).height(Length::Fill);
                if self.list_visible {
                    main = main.push(self.app_list_column());
                }
                main = main.push(self.tile_area());
                row![self.rail(), main]
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            }
            Source::Dmenu(_) => {
                let list = container(self.app_list_column())
                    .width(Length::Fill)
                    .height(Length::Fill);
                row![self.rail(), list]
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            }
        };
        container(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(panel_style)
            .into()
    }

    fn rail(&self) -> Element<'_, Message> {
        let icon_color = Color::from_rgb8(0xe6, 0xe6, 0xe6);
        let hamburger = rail_button(
            RailIconKind::Menu,
            "Свернуть или развернуть список приложений",
            Message::ToggleList,
            icon_color,
        );
        let bottom = column![
            rail_button(
                RailIconKind::User,
                "Домашняя папка",
                Message::Rail(RailAction::Home),
                icon_color,
            ),
            rail_button(
                RailIconKind::Documents,
                "Документы",
                Message::Rail(RailAction::Documents),
                icon_color,
            ),
            rail_button(
                RailIconKind::Pictures,
                "Изображения",
                Message::Rail(RailAction::Pictures),
                icon_color,
            ),
            rail_button(
                RailIconKind::Settings,
                "Параметры",
                Message::Rail(RailAction::Settings),
                icon_color,
            ),
            rail_button(
                RailIconKind::Power,
                "Питание",
                Message::Rail(RailAction::Power),
                icon_color,
            ),
        ]
        .spacing(0);
        let content = column![hamburger, space(), bottom]
            .width(Length::Fill)
            .height(Length::Fill);
        container(content)
            .width(Length::Fixed(RAIL_WIDTH))
            .height(Length::Fill)
            .style(rail_style)
            .into()
    }

    fn app_list_column(&self) -> Element<'_, Message> {
        let search = container(
            container(
                text_input("Введите здесь текст для поиска", &self.query)
                    .id(INPUT_ID)
                    .on_input(Message::QueryChanged)
                    .padding(Padding {
                        top: 6.0,
                        right: 0.0,
                        bottom: 6.0,
                        left: 0.0,
                    })
                    .size(13)
                    .font(UI_FONT)
                    .width(Length::Fill)
                    .style(search_style),
            )
            .width(Length::Fill)
            .height(Length::Fixed(SEARCH_HEIGHT))
            .padding(Padding {
                top: 0.0,
                right: 10.0,
                bottom: 0.0,
                left: 10.0,
            })
            .align_y(Alignment::Center)
            .style(search_box_style),
        )
        .width(Length::Fill)
        .height(Length::Fixed(SEARCH_AREA_HEIGHT))
        .padding(Padding {
            top: 10.0,
            right: 12.0,
            bottom: 8.0,
            left: 12.0,
        });

        let mut column = column![search].width(Length::Fill).height(Length::Fill);
        if let Some(error) = &self.error {
            column = column.push(
                container(text(error).size(12).font(UI_FONT).color(danger()))
                    .width(Length::Fill)
                    .height(Length::Fixed(ERROR_HEIGHT))
                    .padding(Padding {
                        top: 0.0,
                        right: 12.0,
                        bottom: 0.0,
                        left: 12.0,
                    })
                    .align_y(Alignment::Center)
                    .clip(true),
            );
        }
        if self.rows.is_empty() {
            let message = if self.applied_query.trim().is_empty() {
                "Нет доступных приложений или строк"
            } else {
                "Ничего не найдено"
            };
            column = column.push(
                container(text(message).size(13).font(UI_FONT).color(muted()))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            );
        } else {
            column = column.push(self.app_list());
        }
        container(column)
            .width(Length::Fixed(LIST_WIDTH))
            .height(Length::Fill)
            .into()
    }

    fn app_list(&self) -> Element<'_, Message> {
        let entries = self.visible_entries();
        let leading = entries
            .first()
            .map(|entry| (entry.top() - self.list_scroll).max(0.0))
            .unwrap_or(0.0);
        let mut list = column![].width(Length::Fill).spacing(0);
        if leading > 0.5 {
            list = list.push(space().height(Length::Fixed(leading)));
        }
        for entry in entries {
            match entry {
                ListEntry::Section { label, .. } => list = list.push(section_label(label)),
                ListEntry::Row { index, row, .. } => list = list.push(self.result_row(index, row)),
            }
        }
        container(list)
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .into()
    }

    fn tile_area(&self) -> Element<'_, Message> {
        let columns = self.tile_columns();
        let limit = self.tile_limit();
        let indices: Vec<usize> = self.tile_apps.iter().copied().take(limit).collect();
        let mut grid = column![].width(Length::Fill).spacing(TILE_GAP);
        for chunk in indices.chunks(columns) {
            let mut tile_row = row![].width(Length::Fill).spacing(TILE_GAP);
            for column in 0..columns {
                match chunk.get(column) {
                    Some(&app_index) => tile_row = tile_row.push(self.tile(app_index)),
                    None => {
                        tile_row = tile_row.push(
                            space()
                                .width(Length::Fixed(TILE_SIZE))
                                .height(Length::Fixed(TILE_SIZE)),
                        );
                    }
                }
            }
            grid = grid.push(tile_row);
        }
        container(grid)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding {
                top: TILE_PADDING_TOP,
                right: 0.0,
                bottom: TILE_PADDING_BOTTOM,
                left: 0.0,
            })
            .align_x(if self.list_visible {
                Alignment::Start
            } else {
                Alignment::Center
            })
            .into()
    }

    fn tile(&self, app_index: usize) -> Element<'_, Message> {
        let Some(app) = self.catalog.get(app_index) else {
            return space().into();
        };
        let icon = self.icons.get(&app.entry.id).and_then(Option::as_ref);
        let label = app.entry.name.as_str();
        let inner = column![
            container(app_icon_element(
                icon,
                label,
                TILE_ICON_SIZE,
                TILE_ICON_SIZE * 0.42,
                2.0,
            ))
            .width(Length::Fill)
            .height(Length::Fixed(52.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
            container(
                text(label)
                    .size(11)
                    .font(UI_FONT)
                    .line_height(iced::Pixels(14.0))
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .color(Color::WHITE)
            )
            .width(Length::Fill)
            .height(Length::Fixed(40.0))
            .padding(Padding {
                top: 0.0,
                right: 6.0,
                bottom: 4.0,
                left: 10.0,
            })
            .align_y(Alignment::Start)
            .clip(true),
        ]
        .width(Length::Fill)
        .height(Length::Fill);
        button(inner)
            .width(Length::Fixed(TILE_SIZE))
            .height(Length::Fixed(TILE_SIZE))
            .padding(Padding::ZERO)
            .on_press(Message::Activate(Target::App(app_index)))
            .style(tile_style)
            .into()
    }

    fn result_row(&self, row_index: usize, result: ResultRow) -> Element<'_, Message> {
        let is_selected = self.selection_visible && row_index == self.selected;
        let (title, icon, fallback) = match result.target {
            Target::App(index) => {
                let Some(app) = self.catalog.get(index) else {
                    return space().into();
                };
                (
                    app.entry.name.as_str(),
                    self.icons.get(&app.entry.id).and_then(Option::as_ref),
                    Some(app.entry.name.as_str()),
                )
            }
            Target::Dmenu(index) => {
                let Source::Dmenu(lines) = &self.source else {
                    return space().into();
                };
                let Some(line) = lines.get(index) else {
                    return space().into();
                };
                (line.as_str(), None, None)
            }
        };

        let leading: Element<'_, Message> = match fallback {
            Some(name) => app_icon_element(icon, name, ROW_ICON_SIZE, 11.0, 3.0),
            None => container(space())
                .width(Length::Fixed(ROW_ICON_SIZE))
                .height(Length::Fixed(ROW_ICON_SIZE))
                .into(),
        };
        let content = container(
            row![leading, text(title).size(13).font(UI_FONT)]
                .spacing(12)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: 0.0,
            right: 12.0,
            bottom: 0.0,
            left: 12.0,
        });

        button(content)
            .width(Length::Fill)
            .height(Length::Fixed(ROW_HEIGHT))
            .padding(Padding::ZERO)
            .on_press(Message::Activate(result.target))
            .style(move |_theme: &Theme, status| row_style(is_selected, status))
            .into()
    }
}

fn section_key(name: &str) -> char {
    let trimmed = name.trim_start();
    let Some(first) = trimmed.chars().next() else {
        return '#';
    };
    if first.is_alphabetic() {
        first.to_uppercase().next().unwrap_or(first)
    } else {
        '#'
    }
}

fn rail_button(
    kind: RailIconKind,
    _tooltip: &'static str,
    message: Message,
    color: Color,
) -> Element<'static, Message> {
    let icon = canvas(RailIcon::new(kind, color))
        .width(Length::Fixed(RAIL_ICON))
        .height(Length::Fixed(RAIL_ICON));
    button(
        container(icon)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(RAIL_BUTTON))
    .height(Length::Fixed(RAIL_BUTTON))
    .padding(Padding::ZERO)
    .on_press(message)
    .style(rail_button_style)
    .into()
}

/// Subscription key carrying a dismiss receiver without hashing it.
struct DismissSubscription {
    id: u64,
    events: smol::channel::Receiver<()>,
}

impl Hash for DismissSubscription {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

fn dismiss_stream(
    events: smol::channel::Receiver<()>,
) -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::stream::unfold;

    unfold(events, |events| async {
        events.recv().await.ok()?;
        Some((Message::Dismiss, events))
    })
}

/// Spawns the transparent click-outside capture helper. Its stdin stays open
/// in the launcher state so the helper exits when the launcher exits, and its
/// first outside click arrives through the returned channel.
fn spawn_backdrop() -> Option<(ChildStdin, smol::channel::Receiver<()>)> {
    let exe = env::current_exe().ok()?;
    let mut child = Command::new(exe)
        .arg("--backdrop")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|err| eprintln!("[lumen-launcher] failed to start click-outside backdrop: {err}"))
        .ok()?;
    let stdin = child.stdin.take()?;
    let mut stdout = child.stdout.take()?;
    let (sender, receiver) = smol::channel::unbounded();
    std::thread::spawn(move || {
        use std::io::Read;

        let mut buf = [0u8; 32];
        if matches!(stdout.read(&mut buf), Ok(n) if n > 0) {
            let _ = sender.send_blocking(());
        }
        let _ = child.wait();
    });
    Some((stdin, receiver))
}

/// Resolves the directory opened by a rail shortcut: the configured XDG
/// user directory when it exists, otherwise the home directory.
fn folder_target(
    home: &Path,
    preferred: Option<std::path::PathBuf>,
    fallback_name: &str,
) -> std::path::PathBuf {
    let preferred = preferred.unwrap_or_else(|| home.join(fallback_name));
    if preferred.is_dir() {
        preferred
    } else {
        home.to_path_buf()
    }
}

fn window_event(
    event: iced::Event,
    _status: iced::event::Status,
    _window: iced::window::Id,
) -> Option<Message> {
    use iced::keyboard::Key;
    use iced::keyboard::key::Named;
    use iced::mouse::{self, ScrollDelta};

    match event {
        iced::Event::Window(iced::window::Event::Opened { .. }) => Some(Message::WindowOpened),
        iced::Event::Window(iced::window::Event::Focused) => Some(Message::FocusInput),
        iced::Event::Window(iced::window::Event::Unfocused) => Some(Message::WindowUnfocused),
        iced::Event::Window(iced::window::Event::Closed) => Some(Message::WindowClosed),
        iced::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
            let y = match delta {
                ScrollDelta::Lines { y, .. } => y * ROW_HEIGHT * 3.0,
                ScrollDelta::Pixels { y, .. } => y,
            };
            Some(Message::ScrollBy(y))
        }
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, .. }) => {
            match key.as_ref() {
                Key::Named(Named::Escape) => Some(Message::Dismiss),
                Key::Named(Named::ArrowUp) => Some(Message::SelectPrev),
                Key::Named(Named::ArrowDown) => Some(Message::SelectNext),
                Key::Named(Named::Enter) => Some(Message::ActivateSelected),
                _ => None,
            }
        }
        _ => None,
    }
}

fn pinned_ranks(catalog: &[LauncherApp], pinned: &[PinnedApp]) -> Vec<Option<usize>> {
    let mut ranks = vec![None; catalog.len()];
    for (rank, pinned_app) in pinned.iter().enumerate() {
        let by_desktop = pinned_app.desktop_id.as_deref().and_then(|desktop_id| {
            catalog
                .iter()
                .position(|app| app.entry.id.eq_ignore_ascii_case(desktop_id))
        });
        let by_app = catalog.iter().position(|app| {
            app.entry.id.eq_ignore_ascii_case(&pinned_app.app_id)
                || app
                    .entry
                    .startup_wm_class
                    .as_deref()
                    .is_some_and(|class| class.eq_ignore_ascii_case(&pinned_app.app_id))
        });
        if let Some(index) = by_desktop.or(by_app)
            && ranks[index].is_none()
        {
            ranks[index] = Some(rank);
        }
    }
    ranks
}

fn desktop_favorite_ids(config_path: &Path) -> Vec<String> {
    let path = config_path.with_file_name("desktop.toml");
    let Ok(contents) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let Ok(file) = toml::from_str::<DesktopFile>(&contents) else {
        return Vec::new();
    };
    file.icon
        .into_iter()
        .map(|icon| icon.desktop_id)
        .filter(|id| !id.trim().is_empty())
        .collect()
}

/// Vertical margin between the launcher panel and the screen edge, leaving
/// no gap above the taskbar so the Start panel sits flush on it.
pub(crate) fn bottom_inset(config: &Config) -> f32 {
    match config.panel.position {
        PanelPosition::Bottom => {
            config.panel.height as f32 + config.panel.margin.max(0) as f32 + PANEL_GAP
        }
        PanelPosition::Top => PANEL_GAP,
    }
}

/// Returns the configured terminal command when the executable exists,
/// otherwise `None` so `desktop::launch` can fall back to `$TERMINAL` and
/// `qterminal`.
fn available_terminal(configured: &str) -> Option<String> {
    let configured = configured.trim();
    if configured.is_empty() || !terminal_available(configured) {
        return None;
    }
    Some(configured.to_string())
}

fn terminal_available(command: &str) -> bool {
    let Some(program) = command.split_whitespace().next() else {
        return false;
    };
    if program.contains('/') {
        return Path::new(program).is_file();
    }
    let Some(path) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&path).any(|dir| dir.join(program).is_file())
}

fn accent() -> Color {
    Color::from_rgb8(0x00, 0x78, 0xd4)
}

fn muted() -> Color {
    Color::from_rgb8(0xa0, 0xa0, 0xa0)
}

fn danger() -> Color {
    Color::from_rgb8(0xff, 0x8a, 0x80)
}

fn panel_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgb8(0x24, 0x24, 0x24))),
        text_color: Some(Color::WHITE),
        border: Border {
            color: Color::from_rgb8(0x38, 0x38, 0x38),
            width: 1.0,
            radius: 0.0.into(),
        },
        ..container::Style::default()
    }
}

fn rail_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgb8(0x24, 0x24, 0x24))),
        ..container::Style::default()
    }
}

fn rail_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered => Some(Background::Color(Color::from_rgb8(0x33, 0x33, 0x33))),
        button::Status::Pressed => Some(Background::Color(Color::from_rgb8(0x40, 0x40, 0x40))),
        button::Status::Active | button::Status::Disabled => None,
    };
    button::Style {
        background,
        text_color: Color::WHITE,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 0.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

fn search_box_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgb8(0x1c, 0x1c, 0x1c))),
        border: Border {
            color: Color::from_rgb8(0x3c, 0x3c, 0x3c),
            width: 1.0,
            radius: 0.0.into(),
        },
        ..container::Style::default()
    }
}

fn search_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border {
            color: if focused {
                accent()
            } else {
                Color::TRANSPARENT
            },
            width: 0.0,
            radius: 0.0.into(),
        },
        icon: muted(),
        placeholder: Color::from_rgb8(0x9d, 0x9d, 0x9d),
        value: Color::from_rgb8(0xf5, 0xf5, 0xf5),
        selection: Color::from_rgba(0.0, 0.47, 0.83, 0.55),
    }
}

fn row_style(selected: bool, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered if selected => {
            Some(Background::Color(Color::from_rgb8(0x00, 0x66, 0xb8)))
        }
        button::Status::Hovered => Some(Background::Color(Color::from_rgb8(0x33, 0x33, 0x33))),
        button::Status::Pressed => Some(Background::Color(Color::from_rgb8(0x00, 0x5a, 0xa8))),
        button::Status::Active if selected => Some(Background::Color(accent())),
        button::Status::Active | button::Status::Disabled => None,
    };
    button::Style {
        background,
        text_color: Color::WHITE,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 0.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

fn tile_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered => Some(Background::Color(Color::from_rgb8(0x3c, 0x3c, 0x3c))),
        button::Status::Pressed => Some(Background::Color(Color::from_rgb8(0x48, 0x48, 0x48))),
        button::Status::Active | button::Status::Disabled => {
            Some(Background::Color(Color::from_rgb8(0x2f, 0x2f, 0x2f)))
        }
    };
    button::Style {
        background,
        text_color: Color::WHITE,
        border: Border {
            color: Color::from_rgb8(0x38, 0x38, 0x38),
            width: 1.0,
            radius: 0.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

fn section_label(label: char) -> Element<'static, Message> {
    container(
        text(label.to_string())
            .size(13)
            .font(Font {
                weight: Weight::Semibold,
                ..UI_FONT
            })
            .color(Color::WHITE),
    )
    .width(Length::Fill)
    .height(Length::Fixed(SECTION_HEIGHT))
    .padding(Padding {
        top: 0.0,
        right: 12.0,
        bottom: 3.0,
        left: 12.0,
    })
    .align_y(Alignment::End)
    .into()
}

fn app_icon_element(
    icon: Option<&AppIcon>,
    fallback_name: &str,
    size: f32,
    letter_size: f32,
    radius: f32,
) -> Element<'static, Message> {
    match icon {
        Some(AppIcon::Svg(path)) => svg(svg::Handle::from_path(path))
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .into(),
        Some(AppIcon::Png(path)) => image(image::Handle::from_path(path))
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .content_fit(iced::ContentFit::Contain)
            .into(),
        None => {
            let letter = fallback_name
                .chars()
                .find(|ch| !ch.is_whitespace())
                .map(|ch| ch.to_uppercase().collect::<String>())
                .unwrap_or_else(|| "?".to_string());
            container(
                text(letter)
                    .size(letter_size)
                    .font(UI_FONT)
                    .color(Color::WHITE),
            )
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_theme: &Theme| container::Style {
                background: Some(Background::Color(accent())),
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: radius.into(),
                },
                ..container::Style::default()
            })
            .into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use lumen_apps::desktop::DesktopEntry;

    fn app(id: &str, name: &str) -> LauncherApp {
        LauncherApp {
            entry: DesktopEntry {
                id: id.to_string(),
                path: PathBuf::from(format!("/tmp/{id}.desktop")),
                entry_type: Some("Application".to_string()),
                name: name.to_string(),
                exec: "true".to_string(),
                icon: None,
                startup_wm_class: None,
                terminal: false,
                working_dir: None,
                hidden: false,
                no_display: false,
            },
        }
    }

    fn temp_history(label: &str) -> LaunchHistory {
        let path = env::temp_dir().join(format!(
            "lumen-launcher-app-{label}-{}/launcher-history.toml",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(path.parent().expect("temp dir"));
        LaunchHistory::load(path)
    }

    fn state_with(
        catalog: Vec<LauncherApp>,
        pinned: &[PinnedApp],
        query: &str,
        label: &str,
    ) -> Launcher {
        let config = Config::default();
        let mut state = Launcher {
            launcher_config: config.launcher.clone(),
            source: Source::Applications,
            pinned_ranks: pinned_ranks(&catalog, pinned),
            favorite_ids: Vec::new(),
            catalog,
            history: temp_history(label),
            query: query.to_string(),
            applied_query: query.to_string(),
            query_generation: 0,
            selected: 0,
            selection_visible: !query.trim().is_empty(),
            rows: Vec::new(),
            tile_apps: Vec::new(),
            list_visible: true,
            list_scroll: 0.0,
            error: None,
            icons: HashMap::new(),
            backdrop_stdin: None,
            dismiss_events: Vec::new(),
            _instance: None,
            focused: false,
        };
        state.rebuild_tiles();
        state.rebuild_results();
        state
    }

    #[test]
    fn pinned_ranks_match_desktop_id_then_app_id_and_deduplicate() {
        let catalog = vec![
            app("firefox", "Firefox"),
            app("org.gnome.Nautilus", "Files"),
            app("qterminal", "QTerminal"),
        ];
        let pinned = vec![
            PinnedApp::new(
                "org.gnome.Nautilus",
                Some("org.gnome.Nautilus".to_string()),
                None,
            )
            .expect("pinned"),
            PinnedApp::new("qterminal", None, None).expect("pinned"),
            PinnedApp::new("QTerminal", None, None).expect("pinned"),
            PinnedApp::new("legacy-name", Some("firefox".to_string()), None).expect("pinned"),
        ];
        let ranks = pinned_ranks(&catalog, &pinned);
        assert_eq!(ranks[0], Some(3));
        assert_eq!(ranks[1], Some(0));
        assert_eq!(ranks[2], Some(1));
    }

    #[test]
    fn empty_query_uses_alphabetical_sections_and_pinned_first_tiles() {
        let now = history::unix_now();
        let catalog = vec![
            app("alpha", "Alpha"),
            app("recent", "Recent"),
            app("pinned", "Pinned"),
            app("numeric", "7-Zip"),
        ];
        let pinned = [PinnedApp::new("pinned", None, None).expect("pinned")];
        let mut state = state_with(catalog, &pinned, "", "sections");
        state.history.record("recent", now);
        state.rebuild_tiles();
        state.rebuild_results();
        let ids: Vec<&str> = state
            .rows
            .iter()
            .map(|row| match row.target {
                Target::App(index) => state.catalog[index].entry.id.as_str(),
                Target::Dmenu(_) => "",
            })
            .collect();
        assert_eq!(ids, vec!["numeric", "alpha", "pinned", "recent"]);
        assert_eq!(state.rows[0].section, Some('#'));
        assert_eq!(state.rows[1].section, Some('A'));
        assert_eq!(state.rows[2].section, Some('P'));
        assert_eq!(state.rows[3].section, Some('R'));
        assert_eq!(state.tile_apps[0], 2);
        assert_eq!(state.tile_apps[1], 1);
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
    }

    #[test]
    fn desktop_favorites_follow_pinned_apps_in_the_tile_grid() {
        let catalog = vec![
            app("alpha", "Alpha"),
            app("favorite", "Favorite"),
            app("pinned", "Pinned"),
        ];
        let pinned = [PinnedApp::new("pinned", None, None).expect("pinned")];
        let mut state = state_with(catalog, &pinned, "", "favorites");
        state.favorite_ids = vec!["favorite".to_string()];
        state.rebuild_tiles();
        assert_eq!(state.tile_apps[0], 2);
        assert_eq!(state.tile_apps[1], 1);
        assert_eq!(state.tile_apps[2], 0);
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
    }

    #[test]
    fn query_results_are_ranked_without_sections() {
        let config = Config::default();
        let catalog = vec![app("qterminal", "QTerminal"), app("files", "Files")];
        let state = state_with(catalog, &[], "term", "query");
        assert_eq!(
            state.launcher_config.max_results,
            config.launcher.max_results
        );
        assert_eq!(state.rows.len(), 1);
        assert!(state.rows.iter().all(|row| row.section.is_none()));
        assert!(matches!(state.rows[0].target, Target::App(0)));
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
    }

    #[test]
    fn dmenu_source_filters_and_maps_targets() {
        let config = Config::default();
        let mut state = Launcher {
            launcher_config: config.launcher.clone(),
            source: Source::Dmenu(vec![
                "first line".to_string(),
                "second line".to_string(),
                "other".to_string(),
            ]),
            catalog: Vec::new(),
            pinned_ranks: Vec::new(),
            favorite_ids: Vec::new(),
            history: temp_history("dmenu"),
            query: "line".to_string(),
            applied_query: "line".to_string(),
            query_generation: 0,
            selected: 0,
            selection_visible: true,
            rows: Vec::new(),
            tile_apps: Vec::new(),
            list_visible: true,
            list_scroll: 0.0,
            error: None,
            icons: HashMap::new(),
            backdrop_stdin: None,
            dismiss_events: Vec::new(),
            _instance: None,
            focused: false,
        };
        state.rebuild_results();
        assert_eq!(state.rows.len(), 2);
        assert!(state.rows.iter().all(|row| row.section.is_none()));
        assert!(matches!(state.rows[0].target, Target::Dmenu(0 | 1)));
        assert!(state.tile_apps.is_empty());
    }

    #[test]
    fn terminal_availability_checks_path_and_absolute_files() {
        assert!(terminal_available("/bin/sh"));
        assert!(!terminal_available("/definitely/not/a/lumen-terminal"));
        assert!(!terminal_available("definitely-not-a-lumen-terminal"));
        assert!(!terminal_available("   "));
    }

    #[test]
    fn bottom_inset_sits_flush_on_the_taskbar() {
        let mut config = Config::default();
        assert_eq!(bottom_inset(&config), 40.0);
        config.panel.margin = 4;
        assert_eq!(bottom_inset(&config), 44.0);
        config.panel.position = PanelPosition::Top;
        assert_eq!(bottom_inset(&config), 0.0);
    }

    #[test]
    fn panel_geometry_matches_windows10_start() {
        assert_eq!((PANEL_WIDTH, PANEL_HEIGHT), (648.0, 639.0));
    }

    #[test]
    fn scrolling_keeps_selection_visible_and_clamps_to_content() {
        let catalog: Vec<LauncherApp> = (0..60)
            .map(|index| app(&format!("app-{index}"), &format!("App {index:02}")))
            .collect();
        let mut state = state_with(catalog, &[], "", "scroll");
        assert!(state.max_scroll() > 0.0);
        state.selected = 59;
        state.ensure_selected_visible();
        assert!(state.list_scroll > 0.0);
        let max = state.max_scroll();
        let _ = state.update(Message::ScrollBy(-100_000.0));
        assert_eq!(state.list_scroll, max);
        let _ = state.update(Message::ScrollBy(100_000.0));
        assert_eq!(state.list_scroll, 0.0);
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
    }

    #[test]
    fn section_key_handles_cyrillic_digits_and_symbols() {
        assert_eq!(section_key("Firefox"), 'F');
        assert_eq!(section_key("терминал"), 'Т');
        assert_eq!(section_key("7-Zip"), '#');
        assert_eq!(section_key("  (Test)"), '#');
    }
    #[test]
    fn folder_target_prefers_existing_xdg_dir_and_falls_back_home() {
        let base =
            std::env::temp_dir().join(format!("lumen-launcher-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let home = base.join("home");
        let documents = base.join("docs");
        std::fs::create_dir_all(&home).expect("create home");
        std::fs::create_dir_all(&documents).expect("create docs");
        assert_eq!(
            folder_target(&home, Some(documents.clone()), "Documents"),
            documents
        );
        assert_eq!(
            folder_target(&home, Some(base.join("missing")), "Documents"),
            home
        );
        assert_eq!(folder_target(&home, None, "Pictures"), home);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn settings_lookup_prefers_known_ids_then_localized_names() {
        let catalog = vec![
            app("firefox", "Firefox"),
            app("org.lxqt.lxqt-config", "LXQt Configuration Center"),
            app("org.gnome.Settings", "Настройки"),
        ];
        let state = state_with(catalog, &[], "", "settings-id");
        assert_eq!(state.settings_app(), Some(1));

        let catalog = vec![
            app("firefox", "Firefox"),
            app("custom.settings", "Параметры системы"),
        ];
        let state = state_with(catalog, &[], "", "settings-name");
        assert_eq!(state.settings_app(), Some(1));

        let catalog = vec![app("firefox", "Firefox")];
        let state = state_with(catalog, &[], "", "settings-none");
        assert_eq!(state.settings_app(), None);
    }
}
