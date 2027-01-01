//! Launcher state, update logic and Windows 10-style Start view.
//!
//! The surface is a compact `Layer::Overlay` panel anchored above the taskbar
//! at the left edge, sized to the classic Windows 10 Start geometry
//! (656×639 logical pixels). It is laid out like Windows 10 Start: a 48 px
//! navigation rail, a search box and alphabetical app list, and a 3-column
//! grid of medium (96×96) tiles on the right with an 8 px gap after the third
//! column before the scrollbar gutter. Typing filters the catalog with
//! a short debounce, Up/Down move the selection, Enter launches, and Escape,
//! a click outside, or losing focus closes the launcher.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use iced::advanced::Renderer as _;
use iced::advanced::widget::{Operation, Tree, Widget};
use iced::advanced::{Clipboard, Layout, Shell, layout, renderer};
use iced::font::Weight;
use iced::mouse;
use iced::widget::canvas;
use iced::widget::{
    button, column, container, image, mouse_area, opaque, row, space, stack, svg, text, text_input,
};
use iced::{
    Alignment, Background, Border, Color, Element, Event, Font, Length, Padding, Point, Rectangle,
    Renderer, Shadow, Size, Subscription, Task, Theme,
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
use crate::tiles::{TileRecord, TileStore};

/// Widget id of the search field, used to focus it automatically.
const INPUT_ID: &str = "lumen-launcher-search";
/// Widget id of the folder rename field.
const FOLDER_RENAME_ID: &str = "lumen-launcher-folder-rename";
/// Maximum folder name length in characters.
const FOLDER_NAME_MAX_CHARS: usize = 48;
/// Delay before applying typed text to the result list.
const QUERY_DEBOUNCE: Duration = Duration::from_millis(55);
/// Width of the Start panel in logical pixels (Windows 10 layout plus an
/// 8 px trailing gap to the right of the third tile column).
pub(crate) const PANEL_WIDTH: f32 = 656.0;
/// Height of the Start panel in logical pixels (Windows 10 on 1080p).
pub(crate) const PANEL_HEIGHT: f32 = 639.0;
/// Width of the left navigation rail.
const RAIL_WIDTH: f32 = 48.0;
/// Width of the navigation rail button.
const RAIL_BUTTON: f32 = 48.0;
/// Side length of rail icons.
const RAIL_ICON: f32 = 20.0;
/// Width of the application list column. Leaves a 320 px tile area:
/// three 96 px columns, two 8 px gaps, an 8 px trailing gap and an 8 px
/// scrollbar gutter.
const LIST_WIDTH: f32 = 288.0;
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
/// Horizontal and vertical distance between tile origins.
const TILE_STEP: f32 = TILE_SIZE + TILE_GAP;
/// Free space between the last tile column and the scrollbar gutter,
/// matching the gap between columns.
const TILE_TRAILING_GAP: f32 = TILE_GAP;
/// Trailing gutter reserved for the tile scrollbar.
const TILE_GUTTER: f32 = 8.0;
/// Height of the scrollable tile viewport.
const TILE_VIEW_HEIGHT: f32 = TILE_ROWS as f32 * TILE_SIZE + (TILE_ROWS - 1) as f32 * TILE_GAP;
/// Height of the folder header inside the tile area.
const FOLDER_HEADER: f32 = 44.0;
/// Square action button size in the folder header (back and delete).
const FOLDER_ACTION_SIZE: f32 = 32.0;
/// Fixed width reserved for the folder item count.
const FOLDER_COUNT_WIDTH: f32 = 20.0;
/// Horizontal padding of the folder header.
const FOLDER_HEADER_PADDING_LEFT: f32 = 4.0;
const FOLDER_HEADER_PADDING_RIGHT: f32 = 14.0;
/// Width of the scrollbar thumb.
const SCROLLBAR_WIDTH: f32 = 4.0;
/// Minimum height of the scrollbar thumb.
const SCROLLBAR_MIN_THUMB: f32 = 24.0;
/// Distance in pixels before a press becomes a drag gesture.
const DRAG_THRESHOLD: f32 = 6.0;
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
/// Frame interval for smooth scrolling and other lightweight transitions.
///
/// The transition constants below are compile-time defaults for now; once
/// `lumen-settings` exists they are intended to become configurable for a
/// performance/beauty trade-off.
const ANIMATION_FRAME: Duration = Duration::from_millis(16);
/// Exponential response rate of smooth scrolling (higher = snappier).
const SCROLL_STIFFNESS: f32 = 18.0;
/// Below this distance the scroll animation snaps to its target.
const SCROLL_SNAP_EPSILON: f32 = 0.35;
/// Duration of the Start menu slide-in on launch.
const OPEN_REVEAL_DURATION: f32 = 0.18;
/// Distance the Start menu slides up from behind the taskbar when opening.
const OPEN_SLIDE: f32 = 24.0;
/// Initial surface height while the Start menu is still sliding in.
pub(crate) const PANEL_START_HEIGHT: f32 = PANEL_HEIGHT - OPEN_SLIDE;
/// Pixel distance scrolled by one discrete wheel line.
const WHEEL_LINE_PIXELS: f32 = ROW_HEIGHT * 3.0;
/// Time window used to pair duplicate wheel pixel/line events emitted for
/// one compositor scroll notch.
const WHEEL_PAIR_WINDOW: Duration = Duration::from_millis(15);
/// Duration of the power flyout slide-in.
const POWER_REVEAL_DURATION: f32 = 0.14;
/// Distance the power flyout travels into place.
const POWER_SLIDE: f32 = 8.0;
/// Margin between the power flyout and the panel edges when settled.
const POWER_MARGIN: f32 = 8.0;
/// Width of the in-launcher context menu.
const CONTEXT_MENU_WIDTH: f32 = 208.0;
/// Height of one context menu row.
const CONTEXT_MENU_ITEM_HEIGHT: f32 = 34.0;
/// Vertical padding inside the context menu card.
const CONTEXT_MENU_PADDING: f32 = 4.0;
/// Minimum gap between the context menu and the panel edges.
const CONTEXT_MENU_MARGIN: f32 = 4.0;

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

/// Action chosen in the built-in power flyout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    /// Suspend the system.
    Sleep,
    /// Power the machine off.
    Shutdown,
    /// Reboot the machine.
    Reboot,
    /// End the current graphical session.
    Logout,
}

/// Where a drag gesture started inside the launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
enum DragSource {
    /// A row in the application list, keyed by catalog index.
    List(usize),
    /// A tile on the main tile grid, keyed by tile-record index.
    Tile(usize),
    /// An app tile inside the currently open folder, keyed by desktop id.
    FolderApp(String),
}

/// In-progress drag gesture from the list or the tile grid.
#[derive(Debug, Clone)]
struct LauncherDrag {
    source: DragSource,
    start: Point,
    current: Point,
    /// Becomes `true` once the pointer moves past `DRAG_THRESHOLD`.
    active: bool,
}

/// Recent wheel delta kept to reconcile compositor events that describe the
/// same physical scroll notch twice.
#[derive(Debug, Clone, Copy)]
struct WheelSample {
    at: Instant,
    delta: f32,
}

/// Result of hit-testing the pointer against the tile grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TileHit {
    /// Existing tile under the pointer, if any.
    existing: Option<usize>,
    /// Index where a dropped item would be inserted.
    insertion: usize,
}

/// Visible row window and pixel offset for the tile grid viewport.
#[derive(Debug, Clone, Copy, Default)]
struct TileWindow {
    start_row: usize,
    end_row: usize,
    offset: f32,
    columns: usize,
}

/// Geometry of the vertical tile scrollbar in panel coordinates.
#[derive(Debug, Clone, Copy)]
struct ScrollbarMetrics {
    track_top: f32,
    track_height: f32,
    thumb_top: f32,
    thumb_height: f32,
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

/// Inline rename state for the open folder header.
#[derive(Debug, Clone)]
struct FolderRename {
    record: usize,
    value: String,
}

/// Action chosen from a right-click context menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextAction {
    /// Launch a catalog application.
    OpenApp(usize),
    /// Open a folder tile in the tile area.
    OpenFolder(usize),
    /// Open the application's `.desktop` file location.
    OpenLocation(usize),
    /// Remove a tile record from the layout.
    DeleteTile(usize),
    /// Remove an application from the open folder.
    DeleteFolderApp { folder: usize, app_id: String },
}

/// One row of the in-launcher context menu.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ContextMenuEntry {
    label: &'static str,
    action: ContextAction,
    danger: bool,
}

/// Open right-click context menu inside the Start panel.
#[derive(Debug, Clone)]
struct ContextMenu {
    x: f32,
    y: f32,
    entries: Vec<ContextMenuEntry>,
}

impl ContextMenu {
    fn height(&self) -> f32 {
        self.entries.len() as f32 * CONTEXT_MENU_ITEM_HEIGHT + CONTEXT_MENU_PADDING * 2.0
    }

    fn contains(&self, point: Point) -> bool {
        point.x >= self.x
            && point.x <= self.x + CONTEXT_MENU_WIDTH
            && point.y >= self.y
            && point.y <= self.y + self.height()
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
    /// Scroll the list or tile area by the given number of pixels (positive = up).
    ScrollBy(f32),
    /// Continuous pointer scroll delta in surface pixels.
    WheelPixels(f32),
    /// Discrete wheel notch in lines.
    WheelLines(f32),
    /// Close the launcher, folder view or power flyout (Escape or focus lost).
    Dismiss,
    /// The pointer moved over the launcher surface.
    CursorMoved(Point),
    /// The pointer left the launcher surface.
    CursorLeft,
    /// The left pointer button was pressed on the launcher surface.
    PointerPressed,
    /// The right pointer button was pressed on the launcher surface.
    PointerPressedSecondary,
    /// The left pointer button was released on the launcher surface.
    PointerReleased,
    /// Close the right-click context menu.
    CloseContextMenu,
    /// Run an action chosen in the right-click context menu.
    ContextAction(ContextAction),
    /// Open a tile folder in the tile area.
    OpenFolder(usize),
    /// Return from the open folder to the main tile grid.
    CloseFolder,
    /// Remove the open folder record from the tile layout.
    DeleteFolder,
    /// Start editing the open folder name.
    StartFolderRename,
    /// The folder rename field changed.
    FolderRenameChanged(String),
    /// Commit the folder rename (Enter or click outside the field).
    SubmitFolderRename,
    /// Toggle the built-in power flyout.
    TogglePowerMenu,
    /// Close the power flyout without running an action.
    ClosePowerMenu,
    /// Run a power action from the flyout.
    Power(PowerAction),
    /// A system power command finished; the error is shown in the flyout.
    PowerFinished(Result<(), String>),
    /// Animation frame with the current clock instant.
    AnimationTick(Instant),
}

/// Launcher application state.
pub struct Launcher {
    launcher_config: LauncherConfig,
    /// Whether interface transitions are enabled (`[ui] animations`).
    animations: bool,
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
    /// Automatic tile order derived from pinned, favorites, recent and rest.
    tile_apps: Vec<usize>,
    /// Persistent tile layout (single tiles and folders).
    tiles: TileStore,
    tile_records: Vec<TileRecord>,
    list_visible: bool,
    list_scroll: f32,
    list_scroll_target: f32,
    tile_scroll: f32,
    tile_scroll_target: f32,
    /// Last frame instant while any UI animation is running.
    animation_tick: Option<Instant>,
    /// Folder currently opened in the tile area, as an index into `tile_records`.
    folder_open: Option<usize>,
    /// Active inline rename of the open folder.
    folder_rename: Option<FolderRename>,
    /// Whether the built-in power flyout is open.
    power_menu: bool,
    /// Right-click context menu for app rows and tiles.
    context_menu: Option<ContextMenu>,
    /// Progress of the Start menu slide-in (`0.0`..=`1.0`).
    open_reveal: f32,
    /// Set once the surface opens; the slide-in waits for that event so the
    /// animation is visible instead of finishing during startup.
    open_started: bool,
    /// Last surface height requested for the slide-in animation.
    surface_height: u32,
    /// Most recent continuous wheel pixel delta awaiting pairing with its
    /// discrete line event from the same compositor batch.
    pending_wheel_pixels: Option<WheelSample>,
    /// Most recent discrete wheel line delta, used to ignore a duplicate
    /// continuous pixel event that arrives right after it.
    recent_wheel_lines: Option<WheelSample>,
    /// Progress of the power flyout slide-in (`0.0`..=`1.0`).
    power_reveal: f32,
    /// Last power action error shown inside the flyout.
    power_error: Option<String>,
    /// Last pointer position inside the launcher surface.
    cursor: Option<Point>,
    /// Active or pending drag from the list or tile grid.
    drag: Option<LauncherDrag>,
    /// Pointer offset within the scrollbar thumb while dragging it.
    scrollbar_drag: Option<f32>,
    /// Ignore the button activation emitted right after a drag gesture.
    suppress_click: bool,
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
        let animations = config.ui.animations;
        let mut state = Self {
            launcher_config: config.launcher.clone(),
            animations,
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
            tiles: TileStore::load(config_path.with_file_name("launcher-tiles.toml")),
            tile_records: Vec::new(),
            list_visible: true,
            list_scroll: 0.0,
            list_scroll_target: 0.0,
            tile_scroll: 0.0,
            tile_scroll_target: 0.0,
            animation_tick: None,
            folder_open: None,
            folder_rename: None,
            power_menu: false,
            context_menu: None,
            open_reveal: if animations { 0.0 } else { 1.0 },
            open_started: false,
            surface_height: if animations {
                PANEL_START_HEIGHT as u32
            } else {
                PANEL_HEIGHT as u32
            },
            pending_wheel_pixels: None,
            recent_wheel_lines: None,
            power_reveal: 0.0,
            power_error: None,
            cursor: None,
            drag: None,
            scrollbar_drag: None,
            suppress_click: false,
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
        if !matches!(
            message,
            Message::Dismiss
                | Message::CursorMoved(_)
                | Message::CursorLeft
                | Message::PointerPressed
                | Message::PointerReleased
                | Message::PointerPressedSecondary
                | Message::CloseContextMenu
                | Message::ContextAction(_)
                | Message::AnimationTick(_)
                | Message::WindowOpened
                | Message::FocusInput
                | Message::WindowUnfocused
                | Message::WindowClosed
        ) {
            self.context_menu = None;
        }
        match message {
            Message::WindowOpened => {
                self.open_started = true;
                if !self.animations {
                    self.open_reveal = 1.0;
                }
                self.animation_tick = None;
                self.surface_height = self.open_surface_height();
                iced::widget::operation::focus(INPUT_ID)
            }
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
            Message::WindowClosed => iced::exit(),
            Message::Dismiss => {
                if self.context_menu.is_some() {
                    self.context_menu = None;
                    Task::none()
                } else if self.power_menu {
                    self.close_power_menu();
                    Task::none()
                } else if self.folder_rename.is_some() {
                    self.folder_rename = None;
                    iced::widget::operation::focus(INPUT_ID)
                } else if self.folder_open.is_some() {
                    self.close_folder();
                    Task::none()
                } else {
                    iced::exit()
                }
            }
            Message::QueryChanged(query) => {
                if self.power_menu {
                    return Task::none();
                }
                self.folder_rename = None;
                if !query.trim().is_empty() && self.folder_open.is_some() {
                    self.close_folder();
                }
                self.selection_visible = !query.trim().is_empty();
                self.on_query_changed(query)
            }
            Message::QueryDebounced(generation) => {
                if generation == self.query_generation && self.applied_query != self.query {
                    self.applied_query = self.query.clone();
                    self.selected = 0;
                    self.reset_list_scroll();
                    self.rebuild_results();
                }
                Task::none()
            }
            Message::SelectPrev => {
                if !self.power_menu && !self.rows.is_empty() {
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
                if !self.power_menu && !self.rows.is_empty() {
                    self.selection_visible = true;
                    self.selected = (self.selected + 1) % self.rows.len();
                    self.ensure_selected_visible();
                }
                Task::none()
            }
            Message::ActivateSelected => {
                if self.power_menu || self.folder_rename.is_some() || self.folder_open.is_some() {
                    Task::none()
                } else {
                    self.activate_selected()
                }
            }
            Message::Activate(target) => {
                if self.consume_suppressed_click() || self.power_menu {
                    Task::none()
                } else {
                    self.activate(target)
                }
            }
            Message::OpenFolder(index) => {
                if self.consume_suppressed_click() || self.power_menu {
                    return Task::none();
                }
                if self
                    .tile_records
                    .get(index)
                    .is_some_and(TileRecord::is_folder)
                {
                    self.folder_open = Some(index);
                    self.folder_rename = None;
                    self.reset_tile_scroll();
                    self.ensure_icons();
                }
                Task::none()
            }
            Message::CloseFolder => {
                if self.consume_suppressed_click() {
                    return Task::none();
                }
                self.close_folder();
                Task::none()
            }
            Message::DeleteFolder => {
                if self.consume_suppressed_click() || self.power_menu {
                    return Task::none();
                }
                self.delete_open_folder();
                Task::none()
            }
            Message::StartFolderRename => {
                if self.consume_suppressed_click() || self.power_menu {
                    return Task::none();
                }
                let Some(index) = self.active_folder() else {
                    return Task::none();
                };
                let Some(record) = self.tile_records.get(index) else {
                    return Task::none();
                };
                self.folder_rename = Some(FolderRename {
                    record: index,
                    value: record.name.clone(),
                });
                iced::widget::operation::focus(FOLDER_RENAME_ID)
            }
            Message::FolderRenameChanged(value) => {
                if let Some(rename) = &mut self.folder_rename {
                    rename.value = value.chars().take(FOLDER_NAME_MAX_CHARS).collect();
                }
                Task::none()
            }
            Message::SubmitFolderRename => {
                self.commit_folder_rename();
                iced::widget::operation::focus(INPUT_ID)
            }
            Message::ToggleList => {
                if self.consume_suppressed_click() {
                    return Task::none();
                }
                self.folder_rename = None;
                self.list_visible = !self.list_visible;
                self.clamp_tile_scroll();
                self.ensure_icons();
                Task::none()
            }
            Message::Rail(action) => {
                if self.consume_suppressed_click() {
                    Task::none()
                } else {
                    self.folder_rename = None;
                    self.run_rail_action(action)
                }
            }
            Message::ScrollBy(delta) => {
                if !self.power_menu {
                    self.scroll_by_pixels(delta);
                }
                Task::none()
            }
            Message::WheelPixels(delta) => {
                if !self.power_menu && delta != 0.0 {
                    self.handle_wheel_pixels(delta);
                }
                Task::none()
            }
            Message::WheelLines(lines) => {
                if !self.power_menu && lines != 0.0 {
                    self.handle_wheel_lines(lines);
                }
                Task::none()
            }
            Message::CursorMoved(position) => {
                self.cursor = Some(position);
                self.handle_cursor_moved(position);
                Task::none()
            }
            Message::CursorLeft => {
                self.cursor = None;
                Task::none()
            }
            Message::PointerPressed => {
                self.handle_pointer_pressed();
                Task::none()
            }
            Message::PointerReleased => {
                self.handle_pointer_released();
                Task::none()
            }
            Message::PointerPressedSecondary => {
                self.handle_secondary_pressed();
                Task::none()
            }
            Message::CloseContextMenu => {
                self.context_menu = None;
                Task::none()
            }
            Message::ContextAction(action) => {
                self.context_menu = None;
                self.execute_context_action(action)
            }
            Message::TogglePowerMenu => {
                if self.power_menu {
                    self.close_power_menu();
                } else {
                    self.open_power_menu();
                }
                Task::none()
            }
            Message::ClosePowerMenu => {
                self.close_power_menu();
                Task::none()
            }
            Message::Power(action) => self.run_power_action(action),
            Message::PowerFinished(result) => match result {
                Ok(()) => iced::exit(),
                Err(err) => {
                    eprintln!("[lumen-launcher] power action failed: {err}");
                    self.power_error = Some(err);
                    Task::none()
                }
            },
            Message::AnimationTick(_) => {
                // Use processing time, not the timestamp carried by the tick:
                // if the compositor stalled while publishing the first frame,
                // queued ticks would otherwise fast-forward the whole
                // animation in one burst as soon as the loop resumes.
                let now = Instant::now();
                let Some(last) = self.animation_tick else {
                    self.animation_tick = Some(now);
                    return Task::none();
                };
                let dt = now.saturating_duration_since(last);
                if dt < Duration::from_millis(1) {
                    return Task::none();
                }
                self.animation_tick = Some(now);
                let previous_height = self.surface_height;
                self.advance_animations(dt.min(Duration::from_millis(64)));
                if self.surface_height != previous_height {
                    Task::done(Message::SizeChange((
                        PANEL_WIDTH as u32,
                        self.surface_height,
                    )))
                } else {
                    Task::none()
                }
            }
            // Layer-shell control messages generated by `to_layer_message`
            // are handled by the runtime.
            _ => Task::none(),
        }
    }

    fn consume_suppressed_click(&mut self) -> bool {
        if self.suppress_click {
            self.suppress_click = false;
            true
        } else {
            false
        }
    }

    fn close_folder(&mut self) {
        self.folder_open = None;
        self.folder_rename = None;
        self.reset_tile_scroll();
        self.clamp_tile_scroll();
        self.ensure_icons();
    }

    /// Removes the currently open folder from the tile layout. Its apps stay
    /// in the catalog and can be pinned again from the application list.
    fn delete_open_folder(&mut self) {
        let Some(index) = self.active_folder() else {
            return;
        };
        self.remove_tile_record(index);
    }

    /// Removes a tile record from the grid and persists the new layout.
    fn remove_tile_record(&mut self, index: usize) {
        if index >= self.tile_records.len() {
            return;
        }
        self.tile_records.remove(index);
        if let Some(open) = self.folder_open {
            if open == index {
                self.close_folder();
            } else if open > index {
                self.folder_open = Some(open - 1);
            }
        }
        if self.tile_records.is_empty() {
            if let Err(err) = self.tiles.reset() {
                eprintln!(
                    "[lumen-launcher] failed to remove {}: {err}",
                    self.tiles.path().display()
                );
            }
            self.close_folder();
            self.rebuild_tiles();
        }
        self.after_tile_change();
    }

    /// Removes one application from an open folder. A folder that is left
    /// with a single application turns back into a regular tile.
    fn remove_folder_app(&mut self, folder_index: usize, app_id: &str) {
        let Some(record) = self.tile_records.get(folder_index) else {
            return;
        };
        if !record.is_folder() {
            return;
        }
        let Some(record) = self.tile_records.get_mut(folder_index) else {
            return;
        };
        let before = record.apps.len();
        record
            .apps
            .retain(|known| !known.eq_ignore_ascii_case(app_id));
        if record.apps.len() == before {
            return;
        }
        if record.apps.len() <= 1 {
            record.name.clear();
        }
        if record.apps.is_empty() {
            self.remove_tile_record(folder_index);
            return;
        }
        self.after_tile_change();
    }

    /// Handles a right click: opens a context menu for the list row or tile
    /// under the pointer, or closes an existing menu elsewhere.
    fn handle_secondary_pressed(&mut self) {
        if self.power_menu || self.folder_rename.is_some() {
            self.context_menu = None;
            return;
        }
        let Some(point) = self.cursor else {
            self.context_menu = None;
            return;
        };
        if self
            .context_menu
            .as_ref()
            .is_some_and(|menu| menu.contains(point))
        {
            return;
        }
        let entries = if let Some(row_index) = self.list_row_at(point) {
            match self.rows.get(row_index).map(|row| row.target) {
                Some(Target::App(app_index)) => Some(self.list_context_entries(app_index)),
                _ => None,
            }
        } else if let Some(hit) = self.tile_drop_target(point)
            && let Some(index) = hit.existing
        {
            if let Some(folder_index) = self.active_folder() {
                self.folder_app_context_entries(folder_index, index)
            } else {
                self.tile_context_entries(index)
            }
        } else {
            None
        };
        if let Some(entries) = entries {
            self.drag = None;
            self.scrollbar_drag = None;
            self.open_context_menu(point, entries);
        } else {
            self.context_menu = None;
        }
    }

    fn open_context_menu(&mut self, point: Point, entries: Vec<ContextMenuEntry>) {
        let height = entries.len() as f32 * CONTEXT_MENU_ITEM_HEIGHT + CONTEXT_MENU_PADDING * 2.0;
        let max_x =
            (PANEL_WIDTH - CONTEXT_MENU_WIDTH - CONTEXT_MENU_MARGIN).max(CONTEXT_MENU_MARGIN);
        let max_y = (PANEL_HEIGHT - height - CONTEXT_MENU_MARGIN).max(CONTEXT_MENU_MARGIN);
        let x = point.x.clamp(CONTEXT_MENU_MARGIN, max_x);
        let y = point.y.clamp(CONTEXT_MENU_MARGIN, max_y);
        self.context_menu = Some(ContextMenu { x, y, entries });
    }

    fn list_context_entries(&self, app_index: usize) -> Vec<ContextMenuEntry> {
        vec![
            ContextMenuEntry {
                label: "Открыть",
                action: ContextAction::OpenApp(app_index),
                danger: false,
            },
            ContextMenuEntry {
                label: "Открыть расположение",
                action: ContextAction::OpenLocation(app_index),
                danger: false,
            },
        ]
    }

    fn tile_context_entries(&self, record_index: usize) -> Option<Vec<ContextMenuEntry>> {
        let record = self.tile_records.get(record_index)?;
        if record.is_folder() {
            Some(vec![
                ContextMenuEntry {
                    label: "Открыть папку",
                    action: ContextAction::OpenFolder(record_index),
                    danger: false,
                },
                ContextMenuEntry {
                    label: "Удалить плитку",
                    action: ContextAction::DeleteTile(record_index),
                    danger: true,
                },
            ])
        } else {
            let app_index = record.apps.first().and_then(|id| self.resolve_app(id))?;
            Some(vec![
                ContextMenuEntry {
                    label: "Открыть",
                    action: ContextAction::OpenApp(app_index),
                    danger: false,
                },
                ContextMenuEntry {
                    label: "Открыть расположение",
                    action: ContextAction::OpenLocation(app_index),
                    danger: false,
                },
                ContextMenuEntry {
                    label: "Удалить плитку",
                    action: ContextAction::DeleteTile(record_index),
                    danger: true,
                },
            ])
        }
    }

    fn folder_app_context_entries(
        &self,
        folder: usize,
        resolved_index: usize,
    ) -> Option<Vec<ContextMenuEntry>> {
        let app_index = self.folder_apps().get(resolved_index).copied()?;
        let app_id = self.catalog.get(app_index)?.entry.id.clone();
        Some(vec![
            ContextMenuEntry {
                label: "Открыть",
                action: ContextAction::OpenApp(app_index),
                danger: false,
            },
            ContextMenuEntry {
                label: "Открыть расположение",
                action: ContextAction::OpenLocation(app_index),
                danger: false,
            },
            ContextMenuEntry {
                label: "Удалить плитку",
                action: ContextAction::DeleteFolderApp { folder, app_id },
                danger: true,
            },
        ])
    }

    fn execute_context_action(&mut self, action: ContextAction) -> Task<Message> {
        match action {
            ContextAction::OpenApp(index) => self.launch_app(index),
            ContextAction::OpenFolder(index) => {
                if self
                    .tile_records
                    .get(index)
                    .is_some_and(TileRecord::is_folder)
                {
                    self.folder_open = Some(index);
                    self.folder_rename = None;
                    self.reset_tile_scroll();
                    self.ensure_icons();
                }
                Task::none()
            }
            ContextAction::OpenLocation(index) => {
                let Some(app) = self.catalog.get(index) else {
                    return Task::none();
                };
                let Some(dir) = app.entry.path.parent().filter(|dir| dir.is_dir()) else {
                    eprintln!(
                        "[lumen-launcher] no location for {}",
                        app.entry.path.display()
                    );
                    return Task::none();
                };
                self.open_path(dir.to_path_buf())
            }
            ContextAction::DeleteTile(index) => {
                self.remove_tile_record(index);
                Task::none()
            }
            ContextAction::DeleteFolderApp { folder, app_id } => {
                self.remove_folder_app(folder, &app_id);
                Task::none()
            }
        }
    }

    fn commit_folder_rename(&mut self) {
        let Some(rename) = self.folder_rename.take() else {
            return;
        };
        let Some(record) = self.tile_records.get_mut(rename.record) else {
            return;
        };
        if !record.is_folder() {
            return;
        }
        let name = rename
            .value
            .trim()
            .chars()
            .take(FOLDER_NAME_MAX_CHARS)
            .collect::<String>();
        if record.name == name {
            return;
        }
        record.name = name;
        self.after_tile_change();
    }

    fn on_query_changed(&mut self, query: String) -> Task<Message> {
        self.query = query;
        self.error = None;
        self.query_generation = self.query_generation.wrapping_add(1);
        let generation = self.query_generation;
        if self.query.trim().is_empty() {
            self.applied_query = self.query.clone();
            self.selected = 0;
            self.reset_list_scroll();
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
            RailAction::Power => {
                if self.power_menu {
                    self.close_power_menu();
                } else {
                    self.open_power_menu();
                }
                Task::none()
            }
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

    /// Runs an action chosen in the built-in power flyout. System actions
    /// run `systemctl` off the UI thread and report a failure back into the
    /// flyout instead of closing the launcher silently.
    fn run_power_action(&mut self, action: PowerAction) -> Task<Message> {
        if action == PowerAction::Logout {
            return match Command::new("labwc").arg("--exit").spawn() {
                Ok(_) => iced::exit(),
                Err(err) => {
                    let err = format!("labwc --exit: {err}");
                    eprintln!("[lumen-launcher] power action failed: {err}");
                    self.power_error = Some(err);
                    Task::none()
                }
            };
        }
        let Some(verb) = system_power_verb(action) else {
            return Task::none();
        };
        self.power_error = None;
        Task::perform(
            async move { smol::unblock(move || run_system_power(verb)).await },
            Message::PowerFinished,
        )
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
            self.tile_records.clear();
            self.reset_tile_scroll();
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
        match self.tiles.records() {
            Some(records) => self.tile_records = records.to_vec(),
            None => {
                self.tile_records = self
                    .tile_apps
                    .iter()
                    .filter_map(|&index| self.catalog.get(index))
                    .map(|app| TileRecord {
                        apps: vec![app.entry.id.clone()],
                        name: String::new(),
                    })
                    .collect();
            }
        }
        if let Some(index) = self.folder_open
            && !self
                .tile_records
                .get(index)
                .is_some_and(TileRecord::is_folder)
        {
            self.folder_open = None;
        }
        self.clamp_tile_scroll();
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

    /// Visible entries plus the pixel offset of the first one relative to the
    /// top of the viewport, used to keep partially scrolled rows clipped
    /// instead of shifting the whole list down by their height.
    fn visible_list_entries(&self) -> (Vec<ListEntry>, f32) {
        let entries = self.visible_entries();
        let first_top = entries
            .first()
            .map_or(self.list_scroll, |entry| entry.top());
        let offset = (self.list_scroll - first_top).max(0.0);
        (entries, offset)
    }

    fn reset_list_scroll(&mut self) {
        self.list_scroll = 0.0;
        self.list_scroll_target = 0.0;
    }

    fn reset_tile_scroll(&mut self) {
        self.tile_scroll = 0.0;
        self.tile_scroll_target = 0.0;
    }

    fn open_power_menu(&mut self) {
        self.power_menu = true;
        self.context_menu = None;
        self.power_reveal = if self.animations { 0.0 } else { 1.0 };
        self.power_error = None;
        self.animation_tick = None;
        self.drag = None;
        self.scrollbar_drag = None;
    }

    fn close_power_menu(&mut self) {
        self.power_menu = false;
        self.power_reveal = 0.0;
        self.power_error = None;
    }

    fn scroll_animating(&self) -> bool {
        self.animations
            && ((self.list_scroll - self.list_scroll_target).abs() > f32::EPSILON
                || (self.tile_scroll - self.tile_scroll_target).abs() > f32::EPSILON)
    }

    fn power_animating(&self) -> bool {
        self.animations && self.power_menu && self.power_reveal < 1.0
    }

    fn open_animating(&self) -> bool {
        self.animations && self.open_started && self.open_reveal < 1.0
    }

    fn animation_running(&self) -> bool {
        self.scroll_animating() || self.power_animating() || self.open_animating()
    }

    fn scroll_list_by(&mut self, delta: f32) {
        let max = self.max_scroll();
        let was_idle = !self.animation_running();
        self.list_scroll_target = (self.list_scroll_target - delta).clamp(0.0, max);
        if !self.animations {
            self.list_scroll = self.list_scroll_target;
            self.animation_tick = None;
        } else if was_idle {
            self.list_scroll = self.list_scroll.clamp(0.0, max);
            self.animation_tick = None;
        }
    }

    fn scroll_tiles_by(&mut self, delta: f32) {
        let max = self.tile_max_scroll();
        let was_idle = !self.animation_running();
        self.tile_scroll_target = (self.tile_scroll_target - delta).clamp(0.0, max);
        if !self.animations {
            self.tile_scroll = self.tile_scroll_target;
            self.animation_tick = None;
        } else if was_idle {
            self.tile_scroll = self.tile_scroll.clamp(0.0, max);
            self.animation_tick = None;
        }
        self.ensure_icons();
    }

    /// Scrolls whichever pane is under the pointer by a pixel delta
    /// (positive scrolls up).
    fn scroll_by_pixels(&mut self, delta: f32) {
        if delta == 0.0 {
            return;
        }
        if self
            .cursor
            .is_some_and(|point| self.pointer_in_tile_area(point))
        {
            self.scroll_tiles_by(delta);
        } else {
            self.scroll_list_by(delta);
        }
    }

    /// Handles a continuous pixel scroll event. A pointer wheel notch also
    /// produces a continuous event alongside its discrete line event; the
    /// pixel delta is applied now and reconciled when the line arrives.
    fn handle_wheel_pixels(&mut self, delta: f32) {
        let now = Instant::now();
        if let Some(recent) = self.recent_wheel_lines {
            let elapsed = now.saturating_duration_since(recent.at);
            let duplicate = elapsed <= WHEEL_PAIR_WINDOW
                && same_sign(delta, recent.delta)
                && delta.abs() <= (recent.delta.abs() * 0.5).max(1.5);
            if duplicate {
                self.recent_wheel_lines = None;
                return;
            }
            self.recent_wheel_lines = None;
        }
        self.scroll_by_pixels(delta);
        self.pending_wheel_pixels = Some(WheelSample { at: now, delta });
    }

    /// Handles a discrete wheel notch, subtracting a matching continuous
    /// pixel delta that was already applied in the same event batch.
    fn handle_wheel_lines(&mut self, lines: f32) {
        let now = Instant::now();
        let line_delta = lines * WHEEL_LINE_PIXELS;
        let mut delta = line_delta;
        if let Some(pending) = self.pending_wheel_pixels.take() {
            let elapsed = now.saturating_duration_since(pending.at);
            if elapsed <= WHEEL_PAIR_WINDOW && same_sign(pending.delta, line_delta) {
                delta = if pending.delta.abs() < line_delta.abs() {
                    line_delta - pending.delta
                } else {
                    0.0
                };
            }
        }
        if delta != 0.0 {
            self.scroll_by_pixels(delta);
        }
        self.recent_wheel_lines = Some(WheelSample {
            at: now,
            delta: line_delta,
        });
    }

    fn open_surface_height(&self) -> u32 {
        open_surface_height(self.open_reveal)
    }

    /// Advances smooth scrolling and the flyout reveal by one frame.
    fn advance_animations(&mut self, dt: Duration) {
        let seconds = dt.as_secs_f32().clamp(0.001, 0.064);
        let response = 1.0 - (-seconds * SCROLL_STIFFNESS).exp();
        let list_moved = approach(&mut self.list_scroll, self.list_scroll_target, response);
        let tile_moved = approach(&mut self.tile_scroll, self.tile_scroll_target, response);
        if self.open_started && self.open_reveal < 1.0 {
            self.open_reveal = (self.open_reveal + seconds / OPEN_REVEAL_DURATION).min(1.0);
        }
        self.surface_height = self.open_surface_height();
        if self.power_menu && self.power_reveal < 1.0 {
            self.power_reveal = (self.power_reveal + seconds / POWER_REVEAL_DURATION).min(1.0);
        }
        if list_moved || tile_moved {
            self.ensure_icons();
        }
        if !self.animation_running() {
            self.animation_tick = None;
        }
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
        let mut target = self.list_scroll_target;
        if top < target {
            target = top;
        } else if bottom > target + viewport {
            target = bottom - viewport;
        }
        let max = self.max_scroll();
        let target = target.clamp(0.0, max);
        if target != self.list_scroll_target {
            if !self.animation_running() {
                self.animation_tick = None;
            }
            self.list_scroll_target = target;
        }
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
        let (start, end) = self.visible_tile_range();
        if self.active_folder().is_some() {
            let apps = self.folder_apps();
            for &index in apps.iter().take(end).skip(start) {
                if let Some(app) = self.catalog.get(index) {
                    ids.push(app.entry.id.clone());
                }
            }
        } else {
            for record in self.tile_records.iter().take(end).skip(start) {
                for id in &record.apps {
                    if self.resolve_app(id).is_some() {
                        ids.push(id.clone());
                    }
                }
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

    fn tile_columns(&self) -> usize {
        if self.list_visible {
            TILE_COLUMNS
        } else {
            TILE_COLUMNS_WIDE
        }
    }

    fn resolve_app(&self, id: &str) -> Option<usize> {
        self.catalog
            .iter()
            .position(|app| app.entry.id.eq_ignore_ascii_case(id))
    }

    /// Index of the folder currently shown in the tile area, if it exists.
    fn active_folder(&self) -> Option<usize> {
        self.folder_open.filter(|&index| {
            self.tile_records
                .get(index)
                .is_some_and(TileRecord::is_folder)
        })
    }

    /// Catalog indices of the applications inside the open folder.
    fn folder_apps(&self) -> Vec<usize> {
        self.active_folder()
            .and_then(|index| self.tile_records.get(index))
            .map(|record| {
                record
                    .apps
                    .iter()
                    .filter_map(|id| self.resolve_app(id))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn tile_header_height(&self) -> f32 {
        if self.active_folder().is_some() {
            FOLDER_HEADER
        } else {
            0.0
        }
    }

    fn tile_area_left(&self) -> f32 {
        RAIL_WIDTH + if self.list_visible { LIST_WIDTH } else { 0.0 }
    }

    fn tile_area_width(&self) -> f32 {
        PANEL_WIDTH - self.tile_area_left()
    }

    fn tile_grid_width(&self) -> f32 {
        let columns = self.tile_columns() as f32;
        columns * TILE_SIZE + (columns - 1.0) * TILE_GAP
    }

    fn tile_grid_x(&self) -> f32 {
        let inner_width = self.tile_area_width() - TILE_TRAILING_GAP - TILE_GUTTER;
        let offset = ((inner_width - self.tile_grid_width()) / 2.0)
            .max(0.0)
            .floor();
        self.tile_area_left() + offset
    }

    fn tile_grid_top(&self) -> f32 {
        TILE_PADDING_TOP + self.tile_header_height()
    }

    fn tile_viewport_height(&self) -> f32 {
        (TILE_VIEW_HEIGHT - self.tile_header_height()).max(1.0)
    }

    fn tile_layout_len(&self) -> usize {
        if self.active_folder().is_some() {
            self.folder_apps().len()
        } else {
            self.tile_records.len()
        }
    }

    fn tile_content_height(&self) -> f32 {
        let count = self.tile_layout_len();
        if count == 0 {
            return 0.0;
        }
        let columns = self.tile_columns().max(1);
        let rows = count.div_ceil(columns);
        rows as f32 * TILE_SIZE + (rows - 1) as f32 * TILE_GAP
    }

    fn tile_max_scroll(&self) -> f32 {
        (self.tile_content_height() - self.tile_viewport_height()).max(0.0)
    }

    fn clamp_tile_scroll(&mut self) {
        let max = self.tile_max_scroll();
        self.tile_scroll = self.tile_scroll.clamp(0.0, max);
        self.tile_scroll_target = self.tile_scroll_target.clamp(0.0, max);
    }

    fn tile_window(&self) -> TileWindow {
        let count = self.tile_layout_len();
        if count == 0 {
            return TileWindow::default();
        }
        let columns = self.tile_columns().max(1);
        let total_rows = count.div_ceil(columns);
        let start_row = ((self.tile_scroll / TILE_STEP).floor() as usize).min(total_rows - 1);
        let offset = (self.tile_scroll - start_row as f32 * TILE_STEP).max(0.0);
        let visible_rows = (self.tile_viewport_height() / TILE_STEP).ceil() as usize + 1;
        let end_row = start_row
            .saturating_add(visible_rows)
            .saturating_add(1)
            .min(total_rows);
        TileWindow {
            start_row,
            end_row,
            offset,
            columns,
        }
    }

    fn visible_tile_range(&self) -> (usize, usize) {
        let count = self.tile_layout_len();
        let window = self.tile_window();
        if count == 0 {
            return (0, 0);
        }
        let start = window.start_row.saturating_mul(window.columns).min(count);
        let end = window.end_row.saturating_mul(window.columns).min(count);
        (start, end)
    }

    fn scrollbar_metrics(&self) -> Option<ScrollbarMetrics> {
        let content = self.tile_content_height();
        let viewport = self.tile_viewport_height();
        if content <= viewport + 0.5 {
            return None;
        }
        let header = self.tile_header_height();
        let track_top = TILE_PADDING_TOP + header;
        let track_height = (TILE_VIEW_HEIGHT - header).max(1.0);
        let thumb_height = (track_height * viewport / content)
            .clamp(SCROLLBAR_MIN_THUMB.min(track_height), track_height);
        let travel = (track_height - thumb_height).max(0.0);
        let max_scroll = self.tile_max_scroll();
        let ratio = if max_scroll > 0.0 {
            (self.tile_scroll / max_scroll).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let thumb_top = track_top + travel * ratio;
        Some(ScrollbarMetrics {
            track_top,
            track_height,
            thumb_top,
            thumb_height,
        })
    }

    fn pointer_in_tile_area(&self, point: Point) -> bool {
        point.x >= self.tile_area_left()
            && point.x <= PANEL_WIDTH
            && point.y >= 0.0
            && point.y <= PANEL_HEIGHT
    }

    fn pointer_in_folder_rename_field(&self, point: Point) -> bool {
        let left = self.tile_area_left() + FOLDER_HEADER_PADDING_LEFT + FOLDER_ACTION_SIZE + 8.0;
        let right = PANEL_WIDTH
            - FOLDER_HEADER_PADDING_RIGHT
            - FOLDER_COUNT_WIDTH
            - 8.0
            - FOLDER_ACTION_SIZE
            - 8.0;
        point.x >= left && point.x <= right && point.y >= 0.0 && point.y <= FOLDER_HEADER
    }

    fn list_row_at(&self, point: Point) -> Option<usize> {
        if !self.list_visible
            || point.x < RAIL_WIDTH
            || point.x > RAIL_WIDTH + LIST_WIDTH
            || point.y < 0.0
            || point.y > PANEL_HEIGHT
        {
            return None;
        }
        let error = if self.error.is_some() {
            ERROR_HEIGHT
        } else {
            0.0
        };
        let list_top = SEARCH_AREA_HEIGHT + error;
        if point.y < list_top {
            return None;
        }
        let content_y = point.y - list_top + self.list_scroll;
        let (entries, _) = self.list_layout();
        entries.into_iter().find_map(|entry| match entry {
            ListEntry::Row {
                index, top, height, ..
            } if content_y >= top && content_y < top + height => Some(index),
            _ => None,
        })
    }

    fn tile_drop_target(&self, point: Point) -> Option<TileHit> {
        if !self.pointer_in_tile_area(point) {
            return None;
        }
        let grid_x = self.tile_grid_x();
        let grid_right = grid_x + self.tile_grid_width();
        let grid_top = self.tile_grid_top();
        let viewport = self.tile_viewport_height();
        if point.x < grid_x
            || point.x >= grid_right
            || point.y < grid_top
            || point.y >= grid_top + viewport
        {
            return None;
        }
        let count = self.tile_layout_len();
        let columns = self.tile_columns().max(1);
        let rel_x = point.x - grid_x;
        let col = ((rel_x / TILE_STEP).floor() as usize).min(columns - 1);
        let rem_x = rel_x - col as f32 * TILE_STEP;
        let inside_x = rem_x <= TILE_SIZE;
        let content_y = point.y - grid_top + self.tile_scroll;
        if content_y < 0.0 {
            return Some(TileHit {
                existing: None,
                insertion: 0,
            });
        }
        let row = (content_y / TILE_STEP).floor() as usize;
        let rem_y = content_y - row as f32 * TILE_STEP;
        let inside_y = rem_y <= TILE_SIZE;
        // The leftmost strip of the first column is a drop gap before the
        // first tile of the row, so a tile can be moved to the very front.
        if col == 0 && rel_x < TILE_GAP {
            let insertion_row = if inside_y { row } else { row + 1 };
            let insertion = insertion_row.saturating_mul(columns).min(count);
            return Some(TileHit {
                existing: None,
                insertion,
            });
        }
        let cell = row.saturating_mul(columns).saturating_add(col);
        if inside_x && inside_y && cell < count {
            return Some(TileHit {
                existing: Some(cell),
                insertion: cell,
            });
        }
        let insert_col = if inside_x { col } else { col + 1 };
        let insert_row = if inside_y { row } else { row + 1 };
        let insertion = insert_row
            .saturating_mul(columns)
            .saturating_add(insert_col)
            .min(count);
        Some(TileHit {
            existing: None,
            insertion,
        })
    }

    fn handle_cursor_moved(&mut self, position: Point) {
        if let Some(offset) = self.scrollbar_drag {
            self.scroll_from_thumb(position.y, offset);
        }
        if let Some(drag) = &mut self.drag {
            drag.current = position;
            if !drag.active {
                let dx = position.x - drag.start.x;
                let dy = position.y - drag.start.y;
                if (dx * dx + dy * dy).sqrt() >= DRAG_THRESHOLD {
                    drag.active = true;
                    self.suppress_click = true;
                }
            }
        }
    }

    fn handle_pointer_pressed(&mut self) {
        self.suppress_click = false;
        if self.context_menu.is_some() {
            let inside_menu = self
                .cursor
                .zip(self.context_menu.as_ref())
                .is_some_and(|(point, menu)| menu.contains(point));
            if !inside_menu {
                self.context_menu = None;
            }
            return;
        }
        if self.power_menu {
            return;
        }
        let Some(point) = self.cursor else {
            return;
        };
        if self.folder_rename.is_some() {
            if self.pointer_in_folder_rename_field(point) {
                return;
            }
            self.commit_folder_rename();
            self.suppress_click = true;
            return;
        }
        if let Some(metrics) = self.scrollbar_metrics()
            && point.x >= PANEL_WIDTH - TILE_GUTTER
            && point.y >= metrics.track_top
            && point.y <= metrics.track_top + metrics.track_height
        {
            let inside =
                point.y >= metrics.thumb_top && point.y <= metrics.thumb_top + metrics.thumb_height;
            let offset = if inside {
                point.y - metrics.thumb_top
            } else {
                metrics.thumb_height / 2.0
            };
            self.scrollbar_drag = Some(offset);
            if !inside {
                self.scroll_from_thumb(point.y, offset);
            }
            return;
        }
        if let Some(row_index) = self.list_row_at(point)
            && let Some(Target::App(app_index)) = self.rows.get(row_index).map(|row| row.target)
        {
            self.drag = Some(LauncherDrag {
                source: DragSource::List(app_index),
                start: point,
                current: point,
                active: false,
            });
            return;
        }
        if let Some(hit) = self.tile_drop_target(point)
            && let Some(index) = hit.existing
        {
            if self.active_folder().is_some() {
                if let Some(id) = self.folder_app_id_at(index) {
                    self.drag = Some(LauncherDrag {
                        source: DragSource::FolderApp(id),
                        start: point,
                        current: point,
                        active: false,
                    });
                }
            } else {
                self.drag = Some(LauncherDrag {
                    source: DragSource::Tile(index),
                    start: point,
                    current: point,
                    active: false,
                });
            }
        }
    }

    fn handle_pointer_released(&mut self) {
        if self.scrollbar_drag.take().is_some() {
            return;
        }
        let Some(drag) = self.drag.take() else {
            return;
        };
        if !drag.active {
            return;
        }
        let point = self.cursor.unwrap_or(drag.current);
        self.suppress_click = true;
        self.finish_drag(&drag, point);
    }

    fn scroll_from_thumb(&mut self, pointer_y: f32, grab_offset: f32) {
        let Some(metrics) = self.scrollbar_metrics() else {
            return;
        };
        let travel = (metrics.track_height - metrics.thumb_height).max(1.0);
        let ratio = ((pointer_y - grab_offset - metrics.track_top) / travel).clamp(0.0, 1.0);
        let max = self.tile_max_scroll();
        let position = ratio * max;
        let was_idle = !self.animation_running();
        self.tile_scroll_target = position;
        if was_idle {
            self.tile_scroll = self.tile_scroll.clamp(0.0, max);
            self.animation_tick = None;
        }
        self.ensure_icons();
    }

    fn finish_drag(&mut self, drag: &LauncherDrag, point: Point) {
        if !self.pointer_in_tile_area(point) {
            return;
        }
        match &drag.source {
            DragSource::List(app_index) => {
                let Some(app) = self.catalog.get(*app_index) else {
                    return;
                };
                let id = app.entry.id.clone();
                if let Some(folder_index) = self.active_folder() {
                    self.add_app_to_record(folder_index, id);
                } else if let Some(hit) = self.tile_drop_target(point) {
                    match hit.existing {
                        Some(existing) => self.add_app_to_record(existing, id),
                        None => self.insert_tile_record(hit.insertion, id),
                    }
                } else {
                    self.insert_tile_record(self.tile_records.len(), id);
                }
            }
            DragSource::Tile(record_index) => {
                if self.active_folder().is_some() || *record_index >= self.tile_records.len() {
                    return;
                }
                let Some(hit) = self.tile_drop_target(point) else {
                    self.move_tile_record(*record_index, self.tile_records.len());
                    return;
                };
                match hit.existing {
                    Some(existing) if existing != *record_index => {
                        self.merge_records(*record_index, existing);
                    }
                    Some(_) => {}
                    None => self.move_tile_record(*record_index, hit.insertion),
                }
            }
            DragSource::FolderApp(app_id) => {
                let Some(folder_index) = self.active_folder() else {
                    return;
                };
                // Dropping an app onto the folder header moves it out of the
                // folder and returns to the main tile grid.
                if point.y < FOLDER_HEADER {
                    self.extract_folder_app(folder_index, app_id);
                    return;
                }
                let Some(hit) = self.tile_drop_target(point) else {
                    let end = self.tile_layout_len();
                    self.reorder_folder_app(folder_index, app_id, "", Some(end));
                    return;
                };
                if let Some(existing) = hit.existing {
                    if let Some(target_id) = self.folder_app_id_at(existing)
                        && !target_id.eq_ignore_ascii_case(app_id)
                    {
                        self.reorder_folder_app(folder_index, app_id, &target_id, None);
                    }
                } else {
                    self.reorder_folder_app(folder_index, app_id, "", Some(hit.insertion));
                }
            }
        }
    }

    /// Desktop id of the app at `resolved_index` in the open folder, using
    /// the same resolved order as the rendered folder tiles.
    fn folder_app_id_at(&self, resolved_index: usize) -> Option<String> {
        let app_index = self.folder_apps().get(resolved_index).copied()?;
        self.catalog.get(app_index).map(|app| app.entry.id.clone())
    }

    /// Moves an app inside the open folder to another tile (or gap).
    fn reorder_folder_app(
        &mut self,
        folder_index: usize,
        app_id: &str,
        target_id: &str,
        insertion: Option<usize>,
    ) {
        let Some(record) = self.tile_records.get(folder_index) else {
            return;
        };
        let Some(from) = record
            .apps
            .iter()
            .position(|known| known.eq_ignore_ascii_case(app_id))
        else {
            return;
        };
        let len = record.apps.len();
        let to = if let Some(insertion) = insertion {
            let resolved: Vec<&String> = record
                .apps
                .iter()
                .filter(|id| self.resolve_app(id).is_some())
                .collect();
            let target_pos = resolved
                .get(insertion)
                .and_then(|id| {
                    record
                        .apps
                        .iter()
                        .position(|known| known.eq_ignore_ascii_case(id))
                })
                .unwrap_or(len);
            if from < target_pos {
                target_pos.saturating_sub(1)
            } else {
                target_pos
            }
        } else {
            record
                .apps
                .iter()
                .position(|known| known.eq_ignore_ascii_case(target_id))
                .unwrap_or(from)
        };
        let final_index = to.min(len.saturating_sub(1));
        if final_index == from {
            return;
        }
        let Some(record) = self.tile_records.get_mut(folder_index) else {
            return;
        };
        let moved = record.apps.remove(from);
        record.apps.insert(final_index, moved);
        self.after_tile_change();
    }

    /// Moves an app out of the open folder into a standalone tile right after
    /// the folder, then returns to the main grid.
    fn extract_folder_app(&mut self, folder_index: usize, app_id: &str) {
        let Some(record) = self.tile_records.get(folder_index) else {
            return;
        };
        let Some(position) = record
            .apps
            .iter()
            .position(|known| known.eq_ignore_ascii_case(app_id))
        else {
            return;
        };
        if !record.is_folder() {
            return;
        }
        let mut folder = record.clone();
        let moved = folder.apps.remove(position);
        if folder.apps.len() <= 1 {
            folder.name.clear();
        }
        self.tile_records[folder_index] = folder;
        let insert_at = (folder_index + 1).min(self.tile_records.len());
        self.tile_records.insert(
            insert_at,
            TileRecord {
                apps: vec![moved],
                name: String::new(),
            },
        );
        self.folder_open = None;
        self.folder_rename = None;
        self.reset_tile_scroll();
        self.after_tile_change();
    }

    fn add_app_to_record(&mut self, index: usize, id: String) {
        if index >= self.tile_records.len() {
            return;
        }
        if self.tile_records[index]
            .apps
            .iter()
            .any(|known| known.eq_ignore_ascii_case(&id))
        {
            return;
        }
        let mut target = self.tile_records[index].clone();
        target.apps.push(id.clone());
        let mut new_folder = self.folder_open;
        let mut records = Vec::with_capacity(self.tile_records.len());
        for (i, record) in std::mem::take(&mut self.tile_records)
            .into_iter()
            .enumerate()
        {
            if i == index {
                if new_folder == Some(index) {
                    new_folder = Some(records.len());
                }
                records.push(target.clone());
            } else {
                let mut kept = record;
                kept.apps.retain(|known| !known.eq_ignore_ascii_case(&id));
                if !kept.apps.is_empty() {
                    if kept.apps.len() <= 1 {
                        kept.name.clear();
                    }
                    if new_folder == Some(i) {
                        new_folder = Some(records.len());
                    }
                    records.push(kept);
                }
            }
        }
        self.tile_records = records;
        self.folder_open = new_folder;
        self.after_tile_change();
    }

    fn insert_tile_record(&mut self, index: usize, id: String) {
        let mut adjusted = index;
        let mut existing_single = None;
        let mut i = 0;
        while i < self.tile_records.len() {
            if let Some(position) = self.tile_records[i]
                .apps
                .iter()
                .position(|known| known.eq_ignore_ascii_case(&id))
            {
                if self.tile_records[i].apps.len() == 1 {
                    existing_single = Some(i);
                    break;
                }
                self.tile_records[i].apps.remove(position);
                if i < adjusted {
                    adjusted = adjusted.saturating_sub(1);
                }
            }
            i += 1;
        }
        if let Some(old) = existing_single {
            self.move_tile_record(old, adjusted);
            return;
        }
        let at = adjusted.min(self.tile_records.len());
        self.tile_records.insert(
            at,
            TileRecord {
                apps: vec![id],
                name: String::new(),
            },
        );
        self.after_tile_change();
    }

    fn move_tile_record(&mut self, from: usize, to: usize) {
        let len = self.tile_records.len();
        if len < 2 || from >= len {
            return;
        }
        let final_pos = if to > from { to - 1 } else { to }.min(len - 1);
        if final_pos == from {
            return;
        }
        let record = self.tile_records.remove(from);
        self.tile_records.insert(final_pos, record);
        self.after_tile_change();
    }

    fn merge_records(&mut self, source: usize, target: usize) {
        let len = self.tile_records.len();
        if source == target || source >= len || target >= len {
            return;
        }
        let mut source_record = self.tile_records[source].clone();
        let mut target_record = self.tile_records[target].clone();
        for id in source_record.apps.drain(..) {
            if !target_record
                .apps
                .iter()
                .any(|known| known.eq_ignore_ascii_case(&id))
            {
                target_record.apps.push(id);
            }
        }
        self.tile_records.remove(source);
        let target_index = if source < target { target - 1 } else { target };
        self.tile_records[target_index] = target_record;
        self.folder_open = None;
        self.after_tile_change();
    }

    fn after_tile_change(&mut self) {
        if let Some(index) = self.folder_open
            && !self
                .tile_records
                .get(index)
                .is_some_and(TileRecord::is_folder)
        {
            self.folder_open = None;
            self.reset_tile_scroll();
        }
        self.clamp_tile_scroll();
        self.ensure_icons();
        if let Err(err) = self.tiles.save(self.tile_records.clone()) {
            eprintln!(
                "[lumen-launcher] failed to save {}: {err}",
                self.tiles.path().display()
            );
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
        if self.animation_running() {
            subscriptions.push(iced::time::every(ANIMATION_FRAME).map(Message::AnimationTick));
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
        // The layer surface starts shorter and grows to PANEL_HEIGHT while
        // the menu opens. The content keeps its full height and is clipped by
        // the viewport, so the bottom-anchored surface reveals the menu from
        // behind the taskbar without exposing an unpainted strip.
        let content: Element<'_, Message> = ScrollClip::new(
            container(body)
                .width(Length::Fill)
                .height(Length::Fixed(PANEL_HEIGHT)),
            0.0,
        )
        .into();
        let panel: Element<'_, Message> = stack(vec![content, PanelBorder.into()])
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        if self.power_menu {
            let scrim = mouse_area(
                container(space())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(power_scrim_style),
            )
            .on_press(Message::ClosePowerMenu);
            // Only the card itself is opaque; the surrounding positioned
            // layer stays translucent to pointer input so outside clicks
            // reach the scrim below it.
            stack(vec![panel, scrim.into(), self.power_flyout()])
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else if self.context_menu.is_some() {
            let scrim = mouse_area(container(space()).width(Length::Fill).height(Length::Fill))
                .on_press(Message::CloseContextMenu);
            stack(vec![panel, scrim.into(), self.context_menu_overlay()])
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            panel
        }
    }

    /// Draws the right-click context menu above a transparent click-catcher
    /// that closes it on outside clicks.
    fn context_menu_overlay(&self) -> Element<'_, Message> {
        let Some(menu) = &self.context_menu else {
            return space().into();
        };
        let mut items = column![].width(Length::Fill).spacing(0);
        for entry in &menu.entries {
            let color = if entry.danger { danger() } else { Color::WHITE };
            let content = container(text(entry.label).size(13).font(UI_FONT).color(color))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding {
                    top: 0.0,
                    right: 12.0,
                    bottom: 0.0,
                    left: 12.0,
                })
                .align_y(Alignment::Center);
            items = items.push(
                button(content)
                    .width(Length::Fill)
                    .height(Length::Fixed(CONTEXT_MENU_ITEM_HEIGHT))
                    .padding(Padding::ZERO)
                    .on_press(Message::ContextAction(entry.action.clone()))
                    .style(context_menu_button_style),
            );
        }
        let card = container(items)
            .width(Length::Fixed(CONTEXT_MENU_WIDTH))
            .padding(Padding {
                top: CONTEXT_MENU_PADDING,
                right: 0.0,
                bottom: CONTEXT_MENU_PADDING,
                left: 0.0,
            })
            .style(context_menu_style);
        let positioned = container(opaque(card))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Start)
            .align_y(Alignment::Start)
            .padding(Padding {
                top: menu.y,
                right: 0.0,
                bottom: 0.0,
                left: menu.x,
            });
        positioned.into()
    }

    /// Built-in power flyout shown above the taskbar in the bottom-left
    /// corner, over a dimmed scrim that closes it on an outside click.
    fn power_flyout(&self) -> Element<'_, Message> {
        let mut items = column![
            container(
                text("Питание")
                    .size(11)
                    .font(Font {
                        weight: Weight::Semibold,
                        ..UI_FONT
                    })
                    .color(muted()),
            )
            .width(Length::Fill)
            .padding(Padding {
                top: 4.0,
                right: 12.0,
                bottom: 6.0,
                left: 14.0,
            })
        ]
        .spacing(2)
        .width(Length::Fill);
        if let Some(error) = &self.power_error {
            items = items.push(
                container(
                    text(error)
                        .size(11)
                        .font(UI_FONT)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                        .color(danger()),
                )
                .width(Length::Fill)
                .padding(Padding {
                    top: 0.0,
                    right: 12.0,
                    bottom: 4.0,
                    left: 14.0,
                })
                .clip(true),
            );
        }
        items = items
            .push(power_button(
                RailIconKind::Sleep,
                "Спящий режим",
                PowerAction::Sleep,
            ))
            .push(power_button(
                RailIconKind::Power,
                "Завершение работы",
                PowerAction::Shutdown,
            ))
            .push(power_button(
                RailIconKind::Restart,
                "Перезагрузка",
                PowerAction::Reboot,
            ))
            .push(power_button(
                RailIconKind::SignOut,
                "Выход из системы",
                PowerAction::Logout,
            ));
        let flyout = container(items)
            .width(Length::Fixed(300.0))
            .padding(Padding {
                top: 8.0,
                right: 8.0,
                bottom: 8.0,
                left: 8.0,
            })
            .style(power_flyout_style);
        let reveal = ease_out_cubic(self.power_reveal.clamp(0.0, 1.0));
        let positioned = container(opaque(flyout))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Start)
            .align_y(Alignment::End)
            .padding(Padding {
                top: 0.0,
                right: 0.0,
                bottom: POWER_MARGIN - POWER_SLIDE * (1.0 - reveal),
                left: POWER_MARGIN,
            });
        positioned.into()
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
        let content = column![hamburger, space().height(Length::Fill), bottom]
            .width(Length::Fill)
            .height(Length::Fill);
        container(content)
            .width(Length::Fixed(RAIL_WIDTH))
            .height(Length::Fill)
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
        let (entries, offset) = self.visible_list_entries();
        let mut list = column![].width(Length::Fill).spacing(0);
        for entry in entries {
            match entry {
                ListEntry::Section { label, .. } => list = list.push(section_label(label)),
                ListEntry::Row { index, row, .. } => list = list.push(self.result_row(index, row)),
            }
        }
        ScrollClip::new(list, offset).into()
    }

    fn tile_area(&self) -> Element<'_, Message> {
        let area_left = self.tile_area_left();
        let inner_width = (PANEL_WIDTH - area_left - TILE_TRAILING_GAP - TILE_GUTTER).max(0.0);
        let grid_width = self.tile_grid_width();
        let grid_offset = ((inner_width - grid_width) / 2.0).max(0.0).floor();
        let window = self.tile_window();
        let columns = window.columns.max(1);
        let count = self.tile_layout_len();
        let start_row = window.start_row;
        let end_row = window.end_row;
        let folder_mode = self.active_folder().is_some();
        let folder_apps = if folder_mode {
            self.folder_apps()
        } else {
            Vec::new()
        };
        let drag = self.drag.as_ref().filter(|drag| drag.active);

        let mut grid = column![].width(Length::Fixed(grid_width)).spacing(TILE_GAP);
        for row_index in start_row..end_row {
            let mut tile_row = row![].width(Length::Fixed(grid_width)).spacing(TILE_GAP);
            for column in 0..columns {
                let index = row_index * columns + column;
                if index >= count {
                    tile_row = tile_row.push(
                        space()
                            .width(Length::Fixed(TILE_SIZE))
                            .height(Length::Fixed(TILE_SIZE)),
                    );
                    continue;
                }
                let cell: Element<'_, Message> = if folder_mode {
                    let app_index = folder_apps[index];
                    let app_id = self
                        .catalog
                        .get(app_index)
                        .map(|app| app.entry.id.as_str())
                        .unwrap_or("");
                    let dragged = drag.is_some_and(
                        |drag| matches!(&drag.source, DragSource::FolderApp(id) if id == app_id),
                    );
                    let drop_target =
                        drag.is_some_and(|drag| self.tile_is_drop_target(index, drag));
                    self.tile(app_index, dragged, drop_target)
                } else {
                    let record = &self.tile_records[index];
                    if record.is_folder() {
                        let dragged =
                            drag.is_some_and(|drag| drag.source == DragSource::Tile(index));
                        let drop_target =
                            drag.is_some_and(|drag| self.tile_is_drop_target(index, drag));
                        self.folder_tile(index, dragged, drop_target)
                    } else if let Some(app_index) =
                        record.apps.first().and_then(|id| self.resolve_app(id))
                    {
                        let dragged =
                            drag.is_some_and(|drag| drag.source == DragSource::Tile(index));
                        let drop_target =
                            drag.is_some_and(|drag| self.tile_is_drop_target(index, drag));
                        self.tile(app_index, dragged, drop_target)
                    } else {
                        space()
                            .width(Length::Fixed(TILE_SIZE))
                            .height(Length::Fixed(TILE_SIZE))
                            .into()
                    }
                };
                tile_row = tile_row.push(cell);
            }
            grid = grid.push(tile_row);
        }

        let mut left = column![].width(Length::Fill).height(Length::Fill);
        if let Some(folder_index) = self.active_folder() {
            left = left.push(self.folder_header(folder_index));
        }
        left = left.push(
            container(ScrollClip::new(grid, window.offset))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding {
                    top: TILE_PADDING_TOP,
                    right: 0.0,
                    bottom: TILE_PADDING_BOTTOM,
                    left: grid_offset,
                })
                .align_x(Alignment::Start)
                .align_y(Alignment::Start),
        );
        let scrollbar = TileScrollbar {
            metrics: self.scrollbar_metrics(),
            active: self.scrollbar_drag.is_some(),
        };
        row![left, scrollbar]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn tile_is_drop_target(&self, index: usize, drag: &LauncherDrag) -> bool {
        if !self.pointer_in_tile_area(drag.current) {
            return false;
        }
        match &drag.source {
            DragSource::List(_) | DragSource::Tile(_) | DragSource::FolderApp(_) => {
                self.tile_drop_target(drag.current)
                    .and_then(|hit| hit.existing)
                    == Some(index)
            }
        }
    }

    fn folder_header(&self, record_index: usize) -> Element<'_, Message> {
        let Some(record) = self.tile_records.get(record_index) else {
            return space().into();
        };
        let count = record.apps.len();
        let rename_active = self
            .folder_rename
            .as_ref()
            .is_some_and(|rename| rename.record == record_index);
        let rename_value = self
            .folder_rename
            .as_ref()
            .filter(|rename| rename.record == record_index)
            .map_or("", |rename| rename.value.as_str());
        let back_icon = canvas(RailIcon::new(
            RailIconKind::Back,
            Color::from_rgb8(0xe6, 0xe6, 0xe6),
        ))
        .width(Length::Fixed(16.0))
        .height(Length::Fixed(16.0));
        let back = button(
            container(back_icon)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .width(Length::Fixed(FOLDER_ACTION_SIZE))
        .height(Length::Fixed(FOLDER_ACTION_SIZE))
        .padding(Padding::ZERO)
        .on_press(Message::CloseFolder)
        .style(rail_button_style);
        let trash_icon = canvas(RailIcon::new(
            RailIconKind::Trash,
            Color::from_rgb8(0xe6, 0xe6, 0xe6),
        ))
        .width(Length::Fixed(16.0))
        .height(Length::Fixed(16.0));
        let trash = button(
            container(trash_icon)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .width(Length::Fixed(FOLDER_ACTION_SIZE))
        .height(Length::Fixed(FOLDER_ACTION_SIZE))
        .padding(Padding::ZERO)
        .on_press(Message::DeleteFolder)
        .style(rail_button_style);
        let title: Element<'_, Message> = if rename_active {
            text_input("Папка", rename_value)
                .id(FOLDER_RENAME_ID)
                .on_input(Message::FolderRenameChanged)
                .on_submit(Message::SubmitFolderRename)
                .padding(Padding {
                    top: 5.0,
                    right: 8.0,
                    bottom: 5.0,
                    left: 8.0,
                })
                .size(13)
                .font(Font {
                    weight: Weight::Semibold,
                    ..UI_FONT
                })
                .width(Length::Fill)
                .style(folder_rename_style)
                .into()
        } else {
            button(
                text(folder_label(record))
                    .size(13)
                    .font(Font {
                        weight: Weight::Semibold,
                        ..UI_FONT
                    })
                    .color(Color::WHITE),
            )
            .padding(Padding {
                top: 4.0,
                right: 6.0,
                bottom: 4.0,
                left: 6.0,
            })
            .on_press(Message::StartFolderRename)
            .style(folder_title_style)
            .into()
        };
        let mut header_row = row![back].spacing(8).align_y(Alignment::Center);
        header_row = header_row.push(title).push(trash);
        if !rename_active {
            header_row = header_row.push(space().width(Length::Fill));
        }
        header_row = header_row.push(
            container(
                text(format!("{count}"))
                    .size(11)
                    .font(UI_FONT)
                    .color(muted()),
            )
            .width(Length::Fixed(FOLDER_COUNT_WIDTH))
            .align_x(Alignment::End),
        );
        container(header_row)
            .width(Length::Fill)
            .height(Length::Fixed(FOLDER_HEADER))
            .padding(Padding {
                top: 8.0,
                right: FOLDER_HEADER_PADDING_RIGHT,
                bottom: 0.0,
                left: FOLDER_HEADER_PADDING_LEFT,
            })
            .align_y(Alignment::Center)
            .into()
    }

    fn folder_cell(&self, app_id: Option<&str>) -> Element<'static, Message> {
        let Some(app) = app_id.and_then(|id| {
            self.catalog
                .iter()
                .find(|app| app.entry.id.eq_ignore_ascii_case(id))
        }) else {
            return container(space())
                .width(Length::Fixed(28.0))
                .height(Length::Fixed(28.0))
                .into();
        };
        let icon = self.icons.get(&app.entry.id).and_then(Option::as_ref);
        container(app_icon_element(icon, &app.entry.name, 22.0, 10.0, 3.0))
            .width(Length::Fixed(28.0))
            .height(Length::Fixed(28.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into()
    }

    fn folder_tile(
        &self,
        record_index: usize,
        dragged: bool,
        drop_target: bool,
    ) -> Element<'_, Message> {
        let Some(record) = self.tile_records.get(record_index) else {
            return space().into();
        };
        let apps: Vec<Option<&str>> = record
            .apps
            .iter()
            .map(|id| Some(id.as_str()))
            .chain(std::iter::repeat(None))
            .take(4)
            .collect();
        let mini = column![
            row![self.folder_cell(apps[0]), self.folder_cell(apps[1]),]
                .spacing(4)
                .align_y(Alignment::Center),
            row![self.folder_cell(apps[2]), self.folder_cell(apps[3]),]
                .spacing(4)
                .align_y(Alignment::Center),
        ]
        .spacing(4)
        .align_x(Alignment::Center);
        let label = folder_label(record);
        let inner = column![
            container(mini)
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
            .on_press(Message::OpenFolder(record_index))
            .style(move |theme: &Theme, status| tile_style(theme, status, dragged, drop_target))
            .into()
    }

    fn tile(&self, app_index: usize, dragged: bool, drop_target: bool) -> Element<'_, Message> {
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
            .style(move |theme: &Theme, status| tile_style(theme, status, dragged, drop_target))
            .into()
    }

    fn result_row(&self, row_index: usize, result: ResultRow) -> Element<'_, Message> {
        let is_selected = self.selection_visible && row_index == self.selected;
        let dragged = match result.target {
            Target::App(index) => self
                .drag
                .as_ref()
                .is_some_and(|drag| drag.active && drag.source == DragSource::List(index)),
            Target::Dmenu(_) => false,
        };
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
            .style(move |_theme: &Theme, status| row_style(is_selected, dragged, status))
            .into()
    }
}

/// A clipped vertical viewport that shifts its child by a pixel offset.
/// The child layout itself is translated, so pointer hit-testing matches what
/// is visible, while drawing is clipped through a renderer layer.
struct ScrollClip<'a> {
    content: Element<'a, Message>,
    offset: f32,
}

impl<'a> ScrollClip<'a> {
    fn new(content: impl Into<Element<'a, Message>>, offset: f32) -> Self {
        Self {
            content: content.into(),
            offset,
        }
    }
}

impl<'a> Widget<Message, Theme, Renderer> for ScrollClip<'a> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.resolve(Length::Fill, Length::Fill, Size::ZERO);
        let content_limits = layout::Limits::new(Size::ZERO, Size::new(size.width, f32::INFINITY));
        let content =
            self.content
                .as_widget_mut()
                .layout(&mut tree.children[0], renderer, &content_limits);
        layout::Node::with_children(size, vec![content.move_to(Point::new(0.0, -self.offset))])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(
            &mut tree.children[0],
            layout.child(0),
            renderer,
            operation,
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let cursor = if cursor.is_over(bounds) {
            cursor
        } else {
            mouse::Cursor::Unavailable
        };
        let visible = bounds.intersection(viewport).unwrap_or(bounds);
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout.child(0),
            cursor,
            renderer,
            clipboard,
            shell,
            &visible,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let bounds = layout.bounds();
        let cursor = if cursor.is_over(bounds) {
            cursor
        } else {
            mouse::Cursor::Unavailable
        };
        let visible = bounds.intersection(viewport).unwrap_or(bounds);
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout.child(0),
            cursor,
            &visible,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clipped) = bounds.intersection(viewport) else {
            return;
        };
        // iced diffs damage per primitive inside a layer. While scrolling, all
        // tiles move at once, which fragments damage into dozens of small
        // rectangles and replays the layer for each one. Nudging the clip
        // bounds by a sub-pixel amount derived from the offset makes the
        // layer bounds change each animated frame, so iced reports one damage
        // rectangle for the whole viewport instead. The rasterized clip mask
        // is unchanged.
        let clip = Rectangle::new(
            clipped.position(),
            Size::new(
                clipped.width + 0.001 * self.offset.abs().fract(),
                clipped.height,
            ),
        );
        let child_layout = layout.child(0);
        renderer.with_layer(clip, |renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                child_layout,
                cursor,
                &clipped,
            );
        });
    }
}

impl<'a> From<ScrollClip<'a>> for Element<'a, Message> {
    fn from(clip: ScrollClip<'a>) -> Self {
        Self::new(clip)
    }
}

/// Draws the 1 px Start panel frame as four thin quads. Keeping the frame as
/// small quads (instead of a full-panel styled background) keeps partial
/// repaints cheap, while the compositor clears the rest of the surface with
/// the panel colour.
struct PanelBorder;

impl Widget<Message, Theme, Renderer> for PanelBorder {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if bounds.width <= 0.0 || bounds.height <= 0.0 {
            return;
        }
        let color = Color::from_rgb8(0x38, 0x38, 0x38);
        let edges = [
            Rectangle::new(bounds.position(), Size::new(bounds.width, 1.0)),
            Rectangle::new(
                Point::new(bounds.x, bounds.y + bounds.height - 1.0),
                Size::new(bounds.width, 1.0),
            ),
            Rectangle::new(bounds.position(), Size::new(1.0, bounds.height)),
            Rectangle::new(
                Point::new(bounds.x + bounds.width - 1.0, bounds.y),
                Size::new(1.0, bounds.height),
            ),
        ];
        for edge in edges {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: edge,
                    snap: true,
                    ..renderer::Quad::default()
                },
                Background::Color(color),
            );
        }
    }
}

impl From<PanelBorder> for Element<'_, Message> {
    fn from(border: PanelBorder) -> Self {
        Self::new(border)
    }
}

fn folder_label(record: &TileRecord) -> String {
    let name = record.name.trim();
    if name.is_empty() {
        "Папка".to_string()
    } else {
        name.to_string()
    }
}

/// Canvas widget drawing the tile-area scrollbar track and thumb.
struct TileScrollbar {
    metrics: Option<ScrollbarMetrics>,
    active: bool,
}

impl Widget<Message, Theme, Renderer> for TileScrollbar {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(TILE_GUTTER), Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, self.size().width, self.size().height)
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let Some(metrics) = self.metrics else {
            return;
        };
        let bounds = layout.bounds();
        let x = bounds.x + ((bounds.width - SCROLLBAR_WIDTH) / 2.0).max(0.0);
        let track = Color::from_rgba(1.0, 1.0, 1.0, 0.07);
        let thumb = if self.active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.78)
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.42)
        };
        let bars = [
            (
                Rectangle::new(
                    Point::new(x, bounds.y + metrics.track_top),
                    Size::new(SCROLLBAR_WIDTH, metrics.track_height),
                ),
                track,
            ),
            (
                Rectangle::new(
                    Point::new(x, bounds.y + metrics.thumb_top),
                    Size::new(SCROLLBAR_WIDTH, metrics.thumb_height),
                ),
                thumb,
            ),
        ];
        for (rect, color) in bars {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: rect,
                    snap: true,
                    ..renderer::Quad::default()
                },
                Background::Color(color),
            );
        }
    }
}

impl From<TileScrollbar> for Element<'_, Message> {
    fn from(scrollbar: TileScrollbar) -> Self {
        Self::new(scrollbar)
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

/// Renders one action row inside the built-in power flyout.
fn power_button(
    kind: RailIconKind,
    label: &'static str,
    action: PowerAction,
) -> Element<'static, Message> {
    let icon = canvas(RailIcon::new(kind, Color::from_rgb8(0xe6, 0xe6, 0xe6)))
        .width(Length::Fixed(18.0))
        .height(Length::Fixed(18.0));
    let content = container(
        row![icon, text(label).size(13).font(UI_FONT).color(Color::WHITE)]
            .spacing(14)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(Padding {
        top: 0.0,
        right: 12.0,
        bottom: 0.0,
        left: 12.0,
    })
    .align_y(Alignment::Center);
    button(content)
        .width(Length::Fill)
        .height(Length::Fixed(42.0))
        .padding(Padding::ZERO)
        .on_press(Message::Power(action))
        .style(power_button_style)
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

/// Cubic ease-out for short interface transitions.
fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Height of the launcher surface for the given slide-in progress. Growing
/// the bottom-anchored layer surface reveals the menu from behind the taskbar
/// without ever exposing an unpainted strip.
fn open_surface_height(reveal: f32) -> u32 {
    let progress = ease_out_cubic(reveal);
    let height = PANEL_HEIGHT - OPEN_SLIDE * (1.0 - progress);
    (height.round() as u32).clamp(PANEL_START_HEIGHT as u32, PANEL_HEIGHT as u32)
}

fn same_sign(left: f32, right: f32) -> bool {
    (left > 0.0 && right > 0.0) || (left < 0.0 && right < 0.0)
}

/// Moves `current` toward `target`, snapping when close enough. Returns
/// `true` while a visible movement is still in progress.
fn approach(current: &mut f32, target: f32, response: f32) -> bool {
    let diff = target - *current;
    if diff.abs() <= SCROLL_SNAP_EPSILON {
        *current = target;
        false
    } else {
        *current += diff * response;
        true
    }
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
        iced::Event::Mouse(mouse::Event::CursorMoved { position }) => {
            Some(Message::CursorMoved(position))
        }
        iced::Event::Mouse(mouse::Event::CursorLeft) => Some(Message::CursorLeft),
        iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
            Some(Message::PointerPressed)
        }
        iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
            Some(Message::PointerPressedSecondary)
        }
        iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
            Some(Message::PointerReleased)
        }
        iced::Event::Mouse(mouse::Event::WheelScrolled { delta }) => match delta {
            ScrollDelta::Lines { y, .. } if y != 0.0 => Some(Message::WheelLines(y)),
            ScrollDelta::Pixels { y, .. } if y != 0.0 => Some(Message::WheelPixels(y)),
            _ => None,
        },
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

/// `systemctl` verb for a power flyout action; logout is handled separately
/// through `labwc --exit` and has no systemd verb.
fn system_power_verb(action: PowerAction) -> Option<&'static str> {
    match action {
        PowerAction::Sleep => Some("suspend"),
        PowerAction::Shutdown => Some("poweroff"),
        PowerAction::Reboot => Some("reboot"),
        PowerAction::Logout => None,
    }
}

/// Builds the non-blocking `systemctl` invocation for a power action.
/// `loginctl` in current systemd versions has no `suspend`/`poweroff`/
/// `reboot` verbs, so systemd is always addressed through `systemctl`.
fn system_power_command(verb: &str) -> Command {
    let mut command = Command::new("systemctl");
    command.args(["--no-block", "--no-ask-password", verb]);
    command
}

/// Runs a prepared power command and turns a missing binary or non-zero exit
/// status into an error suitable for the flyout.
fn run_power_command(command: &mut Command, label: &str) -> Result<(), String> {
    let status = command.status().map_err(|err| format!("{label}: {err}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{label}: {status}"))
    }
}

/// Runs a non-blocking `systemctl` power command to completion so its exit
/// status can be reported in the flyout.
fn run_system_power(verb: &'static str) -> Result<(), String> {
    let mut command = system_power_command(verb);
    run_power_command(&mut command, &format!("systemctl {verb}"))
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

fn folder_title_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered => Some(Background::Color(Color::from_rgb8(0x33, 0x33, 0x33))),
        button::Status::Pressed => Some(Background::Color(Color::from_rgb8(0x3d, 0x3d, 0x3d))),
        button::Status::Active | button::Status::Disabled => None,
    };
    button::Style {
        background,
        text_color: Color::WHITE,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 2.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

fn folder_rename_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: Background::Color(Color::from_rgb8(0x1a, 0x1a, 0x1a)),
        border: Border {
            color: if focused {
                accent()
            } else {
                Color::from_rgb8(0x55, 0x55, 0x55)
            },
            width: 1.0,
            radius: 2.0.into(),
        },
        icon: muted(),
        placeholder: Color::from_rgb8(0x8a, 0x8a, 0x8a),
        value: Color::WHITE,
        selection: Color::from_rgba(0.0, 0.47, 0.83, 0.55),
    }
}

fn row_style(selected: bool, dragged: bool, status: button::Status) -> button::Style {
    let background = if dragged {
        match status {
            button::Status::Hovered => Some(Background::Color(Color::from_rgb8(0x00, 0x66, 0xb8))),
            button::Status::Pressed => Some(Background::Color(Color::from_rgb8(0x00, 0x5a, 0xa8))),
            button::Status::Active | button::Status::Disabled => {
                Some(Background::Color(Color::from_rgb8(0x1f, 0x4f, 0x7a)))
            }
        }
    } else {
        match status {
            button::Status::Hovered if selected => {
                Some(Background::Color(Color::from_rgb8(0x00, 0x66, 0xb8)))
            }
            button::Status::Hovered => Some(Background::Color(Color::from_rgb8(0x33, 0x33, 0x33))),
            button::Status::Pressed => Some(Background::Color(Color::from_rgb8(0x00, 0x5a, 0xa8))),
            button::Status::Active if selected => Some(Background::Color(accent())),
            button::Status::Active | button::Status::Disabled => None,
        }
    };
    button::Style {
        background,
        text_color: Color::WHITE,
        border: Border {
            color: if dragged {
                Color::from_rgba(1.0, 1.0, 1.0, 0.35)
            } else {
                Color::TRANSPARENT
            },
            width: if dragged { 1.0 } else { 0.0 },
            radius: 0.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

fn tile_style(
    _theme: &Theme,
    status: button::Status,
    dragged: bool,
    drop_target: bool,
) -> button::Style {
    let background = if dragged {
        Some(Background::Color(Color::from_rgb8(0x1f, 0x45, 0x66)))
    } else if drop_target {
        Some(Background::Color(Color::from_rgb8(0x2c, 0x4a, 0x63)))
    } else {
        match status {
            button::Status::Hovered => Some(Background::Color(Color::from_rgb8(0x3c, 0x3c, 0x3c))),
            button::Status::Pressed => Some(Background::Color(Color::from_rgb8(0x48, 0x48, 0x48))),
            button::Status::Active | button::Status::Disabled => {
                Some(Background::Color(Color::from_rgb8(0x2f, 0x2f, 0x2f)))
            }
        }
    };
    button::Style {
        background,
        text_color: Color::WHITE,
        border: Border {
            color: if drop_target {
                Color::from_rgb8(0x5c, 0xa8, 0xff)
            } else if dragged {
                Color::from_rgb8(0x49, 0x8f, 0xd1)
            } else {
                Color::from_rgb8(0x38, 0x38, 0x38)
            },
            width: if drop_target { 2.0 } else { 1.0 },
            radius: 0.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

fn power_scrim_style(_theme: &Theme) -> container::Style {
    // Keep the scrim fully opaque: the stack layer can be reused between
    // frames, and a translucent scrim would accumulate darkening on redraw.
    container::Style {
        background: Some(Background::Color(Color::from_rgb8(0x18, 0x18, 0x18))),
        ..container::Style::default()
    }
}

fn power_flyout_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgb8(0x2b, 0x2b, 0x2b))),
        text_color: Some(Color::WHITE),
        border: Border {
            color: Color::from_rgb8(0x47, 0x47, 0x47),
            width: 1.0,
            radius: 4.0.into(),
        },
        // Avoid a blurred shadow here: iced_tiny_skia draws shadows without
        // clipping to the damaged region, so every hover redraw would blend
        // the shadow over the flyout again and darken it.
        shadow: Shadow::default(),
        ..container::Style::default()
    }
}

fn context_menu_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgb8(0x2b, 0x2b, 0x2b))),
        text_color: Some(Color::WHITE),
        border: Border {
            color: Color::from_rgb8(0x4a, 0x4a, 0x4a),
            width: 1.0,
            radius: 4.0.into(),
        },
        // No blurred shadow: iced_tiny_skia blends shadows without clipping
        // to the damaged region, darkening the popup on every redraw.
        shadow: Shadow::default(),
        ..container::Style::default()
    }
}

fn context_menu_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered => Some(Background::Color(Color::from_rgb8(0x3a, 0x3a, 0x3a))),
        button::Status::Pressed => Some(Background::Color(Color::from_rgb8(0x47, 0x47, 0x47))),
        button::Status::Active | button::Status::Disabled => None,
    };
    button::Style {
        background,
        text_color: Color::WHITE,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 2.0.into(),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

fn power_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered => Some(Background::Color(Color::from_rgb8(0x3a, 0x3a, 0x3a))),
        button::Status::Pressed => Some(Background::Color(Color::from_rgb8(0x47, 0x47, 0x47))),
        button::Status::Active | button::Status::Disabled => None,
    };
    button::Style {
        background,
        text_color: Color::WHITE,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 3.0.into(),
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

    fn temp_tiles(label: &str) -> TileStore {
        let path = env::temp_dir().join(format!(
            "lumen-launcher-tiles-{label}-{}/launcher-tiles.toml",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(path.parent().expect("temp dir"));
        TileStore::load(path)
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
            animations: true,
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
            tiles: temp_tiles(label),
            tile_records: Vec::new(),
            list_visible: true,
            list_scroll: 0.0,
            list_scroll_target: 0.0,
            tile_scroll: 0.0,
            tile_scroll_target: 0.0,
            animation_tick: None,
            folder_open: None,
            folder_rename: None,
            power_menu: false,
            context_menu: None,
            open_reveal: 1.0,
            open_started: true,
            surface_height: PANEL_HEIGHT as u32,
            pending_wheel_pixels: None,
            recent_wheel_lines: None,
            power_reveal: 0.0,
            power_error: None,
            cursor: None,
            drag: None,
            scrollbar_drag: None,
            suppress_click: false,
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
            animations: true,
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
            tiles: temp_tiles("dmenu"),
            tile_records: Vec::new(),
            list_visible: true,
            list_scroll: 0.0,
            list_scroll_target: 0.0,
            tile_scroll: 0.0,
            tile_scroll_target: 0.0,
            animation_tick: None,
            folder_open: None,
            folder_rename: None,
            power_menu: false,
            context_menu: None,
            open_reveal: 1.0,
            open_started: true,
            surface_height: PANEL_HEIGHT as u32,
            pending_wheel_pixels: None,
            recent_wheel_lines: None,
            power_reveal: 0.0,
            power_error: None,
            cursor: None,
            drag: None,
            scrollbar_drag: None,
            suppress_click: false,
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
        assert_eq!((PANEL_WIDTH, PANEL_HEIGHT), (656.0, 639.0));
    }

    fn settle_scroll(state: &mut Launcher) {
        for _ in 0..240 {
            if !state.scroll_animating() {
                return;
            }
            state.advance_animations(Duration::from_millis(16));
        }
        assert!(!state.scroll_animating(), "scroll animation did not settle");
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
        assert!(state.list_scroll_target > 0.0);
        settle_scroll(&mut state);
        assert!(state.list_scroll > 0.0);
        let max = state.max_scroll();
        let _ = state.update(Message::ScrollBy(-100_000.0));
        assert_eq!(state.list_scroll_target, max);
        settle_scroll(&mut state);
        assert_eq!(state.list_scroll, max);
        let _ = state.update(Message::ScrollBy(100_000.0));
        settle_scroll(&mut state);
        assert_eq!(state.list_scroll, 0.0);
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
    }

    #[test]
    fn smooth_scroll_advances_gradually_and_stops_at_rest() {
        let mut state = state_with(catalog_n(60), &[], "", "smooth-list");
        let _ = state.update(Message::ScrollBy(-102.0));
        assert_eq!(state.list_scroll, 0.0);
        assert!(state.list_scroll_target > 0.0);
        assert!(state.scroll_animating());
        let target = state.list_scroll_target;
        state.advance_animations(Duration::from_millis(16));
        assert!(state.list_scroll > 0.0 && state.list_scroll < target);
        let first = state.list_scroll;
        state.advance_animations(Duration::from_millis(16));
        assert!(state.list_scroll > first && state.list_scroll < target);
        settle_scroll(&mut state);
        assert_eq!(state.list_scroll, target);
        assert!(!state.scroll_animating());
        assert!(state.animation_tick.is_none());
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
    }

    #[test]
    fn tile_smooth_scroll_advances_gradually_and_stops_at_rest() {
        let mut state = state_with(catalog_n(30), &[], "", "smooth-tiles");
        let _ = state.update(Message::CursorMoved(Point::new(
            RAIL_WIDTH + LIST_WIDTH + 120.0,
            300.0,
        )));
        let _ = state.update(Message::ScrollBy(-104.0));
        assert_eq!(state.tile_scroll, 0.0);
        assert_eq!(state.tile_scroll_target, 104.0);
        assert!(state.scroll_animating());
        state.advance_animations(Duration::from_millis(16));
        assert!(state.tile_scroll > 0.0 && state.tile_scroll < state.tile_scroll_target);
        let first = state.tile_scroll;
        state.advance_animations(Duration::from_millis(16));
        assert!(
            state.tile_scroll > first && state.tile_scroll < state.tile_scroll_target,
            "tile scroll must keep easing toward its target"
        );
        settle_scroll(&mut state);
        assert_eq!(state.tile_scroll, state.tile_scroll_target);
        assert!(!state.scroll_animating());
        assert!(state.animation_tick.is_none());
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn open_slide_animates_surface_height_and_stops_at_rest() {
        let mut state = state_with(catalog_n(2), &[], "", "open-reveal");
        assert_eq!(state.open_reveal, 1.0);
        assert_eq!(state.surface_height, PANEL_HEIGHT as u32);
        assert!(!state.animation_running());
        state.open_started = false;
        state.open_reveal = 0.0;
        assert!(!state.animation_running());
        let _ = state.update(Message::WindowOpened);
        assert_eq!(state.open_reveal, 0.0);
        assert_eq!(state.surface_height, PANEL_START_HEIGHT as u32);
        assert_eq!(
            open_surface_height(0.0),
            app_start_height(),
            "slide-in starts at the initial surface height"
        );
        assert_eq!(open_surface_height(1.0), PANEL_HEIGHT as u32);
        state.animation_tick = None;
        assert!(state.animation_running());
        state.advance_animations(Duration::from_millis(16));
        assert!(state.open_reveal > 0.0 && state.open_reveal < 1.0);
        assert!(state.surface_height > PANEL_START_HEIGHT as u32);
        assert!(state.surface_height < PANEL_HEIGHT as u32);
        let first_reveal = state.open_reveal;
        let first_height = state.surface_height;
        state.advance_animations(Duration::from_millis(16));
        assert!(state.open_reveal > first_reveal && state.open_reveal < 1.0);
        assert!(state.surface_height >= first_height);
        assert!(state.surface_height < PANEL_HEIGHT as u32);
        for _ in 0..120 {
            if !state.animation_running() {
                break;
            }
            state.advance_animations(Duration::from_millis(16));
        }
        assert_eq!(state.open_reveal, 1.0);
        assert_eq!(state.surface_height, PANEL_HEIGHT as u32);
        assert!(!state.animation_running());
        assert!(state.animation_tick.is_none());
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
    }

    fn app_start_height() -> u32 {
        (PANEL_HEIGHT - OPEN_SLIDE) as u32
    }

    #[test]
    fn disabled_animations_open_scroll_and_power_instantly() {
        let mut state = state_with(catalog_n(40), &[], "", "no-anim");
        state.animations = false;
        state.open_started = false;
        state.open_reveal = 0.0;
        state.surface_height = PANEL_START_HEIGHT as u32;
        let _ = state.update(Message::WindowOpened);
        assert_eq!(state.open_reveal, 1.0);
        assert_eq!(state.surface_height, PANEL_HEIGHT as u32);
        assert!(!state.animation_running());

        let _ = state.update(Message::CursorMoved(Point::new(
            RAIL_WIDTH + LIST_WIDTH + 120.0,
            300.0,
        )));
        let _ = state.update(Message::ScrollBy(-180.0));
        assert_eq!(state.tile_scroll, state.tile_scroll_target);
        assert!(state.tile_scroll > 0.0);
        assert!(!state.animation_running());
        assert!(state.animation_tick.is_none());

        let _ = state.update(Message::TogglePowerMenu);
        assert!(state.power_menu);
        assert_eq!(state.power_reveal, 1.0);
        assert!(!state.animation_running());
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    fn wheel_event(delta: iced::mouse::ScrollDelta) -> Option<Message> {
        window_event(
            iced::Event::Mouse(iced::mouse::Event::WheelScrolled { delta }),
            iced::event::Status::Ignored,
            iced::window::Id::unique(),
        )
    }

    #[test]
    fn wheel_notch_deduplicates_paired_pixel_and_line_events() {
        let mut state = state_with(catalog_n(30), &[], "", "wheel-dedupe");
        let _ = state.update(Message::CursorMoved(Point::new(
            RAIL_WIDTH + LIST_WIDTH + 120.0,
            300.0,
        )));
        // One wheel notch arrives as a zero pixel event, continuous pixels and
        // a discrete line event in the same compositor batch.
        assert!(
            wheel_event(iced::mouse::ScrollDelta::Pixels { x: 0.0, y: 0.0 }).is_none(),
            "zero pixel deltas must be dropped"
        );
        let pixels = wheel_event(iced::mouse::ScrollDelta::Pixels { x: 0.0, y: -1.0 })
            .expect("continuous pixels");
        let lines =
            wheel_event(iced::mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 }).expect("discrete");
        assert!(matches!(pixels, Message::WheelPixels(_)));
        assert!(matches!(lines, Message::WheelLines(_)));
        let _ = state.update(pixels);
        let _ = state.update(lines);
        assert!(
            (state.tile_scroll_target - WHEEL_LINE_PIXELS).abs() < 0.01,
            "one notch should scroll {} px, got {}",
            WHEEL_LINE_PIXELS,
            state.tile_scroll_target
        );
        state.advance_animations(Duration::from_millis(16));
        let _ = state.update(Message::WheelPixels(-1.0));
        assert!(
            (state.tile_scroll_target - WHEEL_LINE_PIXELS).abs() < 0.01,
            "a duplicate pixel event after the line event must be ignored"
        );
        settle_scroll(&mut state);
        assert!((state.tile_scroll - WHEEL_LINE_PIXELS).abs() < 0.01);
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn touchpad_pixel_scrolling_and_expanded_columns_stay_smooth() {
        let mut state = state_with(catalog_n(60), &[], "", "wheel-pixels");
        let _ = state.update(Message::CursorMoved(Point::new(
            RAIL_WIDTH + LIST_WIDTH + 120.0,
            300.0,
        )));
        let _ = state.update(Message::WheelPixels(-3.0));
        let _ = state.update(Message::WheelPixels(-4.0));
        assert!(
            (state.tile_scroll_target - 7.0).abs() < 0.01,
            "touchpad pixels should apply directly"
        );
        settle_scroll(&mut state);
        assert!((state.tile_scroll - 7.0).abs() < 0.01);

        let _ = state.update(Message::ToggleList);
        assert_eq!(state.tile_columns(), TILE_COLUMNS_WIDE);
        state.reset_tile_scroll();
        state.animation_tick = None;
        let _ = state.update(Message::WheelPixels(-1.0));
        let _ = state.update(Message::WheelLines(-1.0));
        assert!(
            (state.tile_scroll_target - WHEEL_LINE_PIXELS).abs() < 0.01,
            "expanded columns should use the same one-notch scroll distance"
        );
        settle_scroll(&mut state);
        assert!((state.tile_scroll - WHEEL_LINE_PIXELS).abs() < 0.01);
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn bottom_list_row_is_fully_visible_at_max_scroll() {
        let mut state = state_with(catalog_n(60), &[], "", "bottom-row");
        let _ = state.update(Message::ScrollBy(-100_000.0));
        settle_scroll(&mut state);
        let viewport = state.list_viewport_height();
        let (entries, offset) = state.visible_list_entries();
        let first = entries.first().expect("visible entries");
        assert!(offset >= 0.0 && offset < first.height());
        let last = entries.last().expect("last visible entry");
        let screen_top = last.top() - state.list_scroll;
        let screen_bottom = screen_top + last.height();
        assert!(screen_top >= -0.01 && screen_top < viewport);
        assert!(
            (screen_bottom - viewport).abs() < 0.01,
            "bottom row ends at {screen_bottom}, viewport is {viewport}"
        );
        let content_height: f32 = entries.iter().map(|entry| entry.height()).sum();
        assert!((content_height - offset - viewport).abs() < 0.01);
        match last {
            ListEntry::Row { index, .. } => assert_eq!(*index, 59),
            ListEntry::Section { .. } => panic!("last entry should be a row"),
        }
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
    fn catalog_n(n: usize) -> Vec<LauncherApp> {
        (0..n)
            .map(|index| app(&format!("app-{index:02}"), &format!("App {index:02}")))
            .collect()
    }

    fn tile_center(state: &Launcher, index: usize) -> Point {
        let columns = state.tile_columns();
        let row = index / columns;
        let column = index % columns;
        Point::new(
            state.tile_grid_x() + column as f32 * TILE_STEP + TILE_SIZE / 2.0,
            state.tile_grid_top() + row as f32 * TILE_STEP + TILE_SIZE / 2.0 - state.tile_scroll,
        )
    }

    fn drag_row_to(state: &mut Launcher, row_index: usize, target: Point) {
        let (entries, _) = state.list_layout();
        let entry = entries
            .into_iter()
            .find(|entry| matches!(entry, ListEntry::Row { index, .. } if *index == row_index))
            .expect("row entry");
        let start = Point::new(
            RAIL_WIDTH + 80.0,
            SEARCH_AREA_HEIGHT + entry.top() + entry.height() / 2.0 + 5.0,
        );
        let _ = state.update(Message::CursorMoved(start));
        let _ = state.update(Message::PointerPressed);
        let _ = state.update(Message::CursorMoved(target));
        let _ = state.update(Message::PointerReleased);
    }

    #[test]
    fn tile_grid_leaves_a_trailing_gap_and_scrollbar_gutter() {
        let mut state = state_with(catalog_n(4), &[], "", "gutter");
        assert_eq!(LIST_WIDTH, 288.0);
        assert_eq!(state.tile_area_left(), RAIL_WIDTH + LIST_WIDTH);
        assert_eq!(state.tile_area_width(), 320.0);
        let grid_right = state.tile_grid_x() + state.tile_grid_width();
        assert_eq!(state.tile_grid_width(), 3.0 * TILE_SIZE + 2.0 * TILE_GAP);
        assert_eq!(TILE_TRAILING_GAP, TILE_GAP);
        assert_eq!(PANEL_WIDTH - grid_right, TILE_GAP + TILE_GUTTER);
        assert_eq!(PANEL_WIDTH - grid_right - TILE_GUTTER, TILE_GAP);
        state.list_visible = false;
        assert_eq!(state.tile_columns(), 5);
        assert_eq!(state.tile_area_left(), RAIL_WIDTH);
        assert_eq!(state.tile_grid_width(), 5.0 * TILE_SIZE + 4.0 * TILE_GAP);
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn wheel_over_tiles_scrolls_tiles_independently_of_the_list() {
        let mut state = state_with(catalog_n(30), &[], "", "tile-scroll");
        let list_max = state.max_scroll();
        let tile_max = state.tile_max_scroll();
        assert!(list_max > 0.0);
        assert!(tile_max > 0.0);

        let _ = state.update(Message::CursorMoved(Point::new(
            RAIL_WIDTH + LIST_WIDTH + 120.0,
            300.0,
        )));
        let _ = state.update(Message::ScrollBy(-120.0));
        settle_scroll(&mut state);
        assert!(state.tile_scroll > 0.0);
        assert_eq!(state.list_scroll, 0.0);
        let first_tile_scroll = state.tile_scroll;

        let _ = state.update(Message::CursorMoved(Point::new(RAIL_WIDTH + 80.0, 300.0)));
        let _ = state.update(Message::ScrollBy(-120.0));
        settle_scroll(&mut state);
        assert!(state.list_scroll > 0.0);
        assert_eq!(state.tile_scroll, first_tile_scroll);

        let _ = state.update(Message::CursorMoved(Point::new(
            RAIL_WIDTH + LIST_WIDTH + 120.0,
            300.0,
        )));
        let _ = state.update(Message::ScrollBy(-100_000.0));
        settle_scroll(&mut state);
        assert_eq!(state.tile_scroll, tile_max);
        let _ = state.update(Message::ScrollBy(100_000.0));
        settle_scroll(&mut state);
        assert_eq!(state.tile_scroll, 0.0);

        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn tile_scroll_is_pixel_smooth_and_bottom_row_is_reachable() {
        let mut state = state_with(catalog_n(30), &[], "", "tile-smooth");
        let _ = state.update(Message::CursorMoved(Point::new(
            RAIL_WIDTH + LIST_WIDTH + 120.0,
            300.0,
        )));
        let _ = state.update(Message::ScrollBy(-30.0));
        settle_scroll(&mut state);
        let window = state.tile_window();
        assert_eq!(window.start_row, 0);
        assert!((window.offset - 30.0).abs() < 0.01);
        let _ = state.update(Message::ScrollBy(-100_000.0));
        settle_scroll(&mut state);
        let window = state.tile_window();
        let total_rows = state.tile_layout_len().div_ceil(state.tile_columns());
        assert_eq!(window.end_row, total_rows);
        let last = total_rows - 1;
        let last_bottom = last as f32 * TILE_STEP - state.tile_scroll + TILE_SIZE;
        assert!((last_bottom - state.tile_viewport_height()).abs() < 0.01);

        // A header shrinks the viewport so the maximum scroll has a
        // fractional row offset, which must still end flush with the bottom.
        state.tile_records = vec![TileRecord {
            apps: (0..30).map(|index| format!("app-{index:02}")).collect(),
            name: "Все".to_string(),
        }];
        state.folder_open = Some(0);
        state.reset_tile_scroll();
        let _ = state.update(Message::ScrollBy(-100_000.0));
        settle_scroll(&mut state);
        let window = state.tile_window();
        let total_rows = state.tile_layout_len().div_ceil(state.tile_columns());
        assert_eq!(window.end_row, total_rows);
        assert!(window.offset > 0.0);
        let last_bottom = (total_rows - 1) as f32 * TILE_STEP - state.tile_scroll + TILE_SIZE;
        assert!(
            (last_bottom - state.tile_viewport_height()).abs() < 0.01,
            "last tile bottom {last_bottom}, viewport {}",
            state.tile_viewport_height()
        );
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn power_actions_use_systemctl_for_system_verbs() {
        assert_eq!(system_power_verb(PowerAction::Sleep), Some("suspend"));
        assert_eq!(system_power_verb(PowerAction::Shutdown), Some("poweroff"));
        assert_eq!(system_power_verb(PowerAction::Reboot), Some("reboot"));
        assert_eq!(system_power_verb(PowerAction::Logout), None);
        for verb in ["suspend", "poweroff", "reboot"] {
            let command = system_power_command(verb);
            assert_eq!(command.get_program(), "systemctl");
            let args: Vec<&str> = command
                .get_args()
                .map(|arg| arg.to_str().expect("utf-8 argument"))
                .collect();
            assert_eq!(args, ["--no-block", "--no-ask-password", verb]);
        }
    }

    #[test]
    fn power_flyout_slide_animates_and_stops_at_rest() {
        let mut state = state_with(catalog_n(2), &[], "", "power-reveal");
        let _ = state.update(Message::TogglePowerMenu);
        assert!(state.power_menu);
        assert_eq!(state.power_reveal, 0.0);
        assert!(state.animation_running());
        state.advance_animations(Duration::from_millis(16));
        assert!(state.power_reveal > 0.0 && state.power_reveal < 1.0);
        for _ in 0..120 {
            if !state.animation_running() {
                break;
            }
            state.advance_animations(Duration::from_millis(16));
        }
        assert_eq!(state.power_reveal, 1.0);
        assert!(!state.animation_running());
        assert!(state.animation_tick.is_none());
        let _ = state.update(Message::ClosePowerMenu);
        assert!(!state.power_menu);
        assert_eq!(state.power_reveal, 0.0);
        assert!(!state.animation_running());
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn power_command_reports_success_and_failure() {
        let mut ok = Command::new("true");
        assert!(run_power_command(&mut ok, "systemctl reboot").is_ok());
        let mut failed = Command::new("sh");
        failed.args(["-c", "exit 7"]);
        let err = run_power_command(&mut failed, "systemctl poweroff")
            .expect_err("non-zero exit must be reported");
        assert!(err.contains("systemctl poweroff"), "{err}");
        assert!(err.contains("exit status: 7"), "{err}");
        let mut missing = Command::new("/nonexistent/systemctl");
        let err = run_power_command(&mut missing, "systemctl suspend")
            .expect_err("missing command must be reported");
        assert!(err.contains("systemctl suspend"), "{err}");
    }

    #[test]
    fn power_failure_keeps_flyout_open_and_shows_error() {
        let mut state = state_with(catalog_n(2), &[], "", "power-error");
        let _ = state.update(Message::TogglePowerMenu);
        assert!(state.power_menu);
        let _ = state.update(Message::PowerFinished(Err(
            "systemctl poweroff: permission denied".to_string(),
        )));
        assert!(state.power_menu);
        assert_eq!(
            state.power_error.as_deref(),
            Some("systemctl poweroff: permission denied")
        );
        let _ = state.update(Message::ClosePowerMenu);
        assert!(!state.power_menu);
        assert!(state.power_error.is_none());
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn dragging_list_row_onto_a_tile_creates_and_persists_a_folder() {
        let catalog = catalog_n(4);
        let mut state = state_with(catalog, &[], "", "drag-list-folder");
        state.rebuild_tiles();
        let target = tile_center(&state, 0);
        // Row 3 is "App 03"; drag it onto the first tile ("App 00").
        drag_row_to(&mut state, 3, target);
        assert!(state.suppress_click);
        assert_eq!(state.tile_records.len(), 3);
        assert!(state.tile_records[0].is_folder());
        assert_eq!(state.tile_records[0].apps, ["app-00", "app-03"]);

        let saved = TileStore::load(state.tiles.path().to_path_buf());
        let records = saved.records().expect("saved tile layout");
        assert_eq!(records[0].apps, ["app-00", "app-03"]);

        // Release of the drag must not activate or open the tile underneath.
        state.folder_open = None;
        let _ = state.update(Message::OpenFolder(0));
        assert_eq!(state.folder_open, None);
        let _ = state.update(Message::OpenFolder(0));
        assert_eq!(state.folder_open, Some(0));
        let _ = state.update(Message::Dismiss);
        assert_eq!(state.folder_open, None);

        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn dragging_a_tile_onto_another_creates_a_folder_and_to_a_gap_reorders() {
        let mut state = state_with(catalog_n(3), &[], "", "drag-tile");
        state.rebuild_tiles();
        let from = tile_center(&state, 0);
        let onto = tile_center(&state, 1);
        let drag = LauncherDrag {
            source: DragSource::Tile(0),
            start: from,
            current: onto,
            active: true,
        };
        state.finish_drag(&drag, onto);
        assert_eq!(state.tile_records.len(), 2);
        assert!(state.tile_records[0].is_folder());
        assert_eq!(state.tile_records[0].apps, ["app-01", "app-00"]);
        assert_eq!(state.tile_records[1].apps, ["app-02"]);

        let mut state = state_with(catalog_n(3), &[], "", "drag-reorder");
        state.rebuild_tiles();
        let gap = Point::new(
            state.tile_grid_x() + TILE_STEP + TILE_SIZE + TILE_GAP / 2.0,
            state.tile_grid_top() + TILE_SIZE / 2.0,
        );
        let from = tile_center(&state, 0);
        let drag = LauncherDrag {
            source: DragSource::Tile(0),
            start: from,
            current: gap,
            active: true,
        };
        state.finish_drag(&drag, gap);
        let ids: Vec<&str> = state
            .tile_records
            .iter()
            .map(|record| record.apps[0].as_str())
            .collect();
        assert_eq!(ids, ["app-01", "app-00", "app-02"]);

        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn scrollbar_track_jumps_and_drag_moves_tile_scroll() {
        let mut state = state_with(catalog_n(30), &[], "", "scrollbar");
        let metrics = state.scrollbar_metrics().expect("tiles overflow viewport");
        let x = PANEL_WIDTH - TILE_GUTTER / 2.0;
        let bottom = metrics.track_top + metrics.track_height - 2.0;
        let _ = state.update(Message::CursorMoved(Point::new(x, bottom)));
        let _ = state.update(Message::PointerPressed);
        assert!(state.scrollbar_drag.is_some());
        assert!(state.tile_scroll_target > state.tile_max_scroll() * 0.9);
        assert!(state.scroll_animating());
        settle_scroll(&mut state);
        assert!(state.tile_scroll > state.tile_max_scroll() * 0.9);
        let _ = state.update(Message::CursorMoved(Point::new(x, metrics.track_top + 1.0)));
        let _ = state.update(Message::PointerReleased);
        assert!(state.scrollbar_drag.is_none());
        assert!(state.tile_scroll_target <= 2.0);
        settle_scroll(&mut state);
        assert!(state.tile_scroll <= 2.0);

        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn power_menu_toggles_and_escape_closes_it_first() {
        let mut state = state_with(catalog_n(2), &[], "", "power-menu");
        let _ = state.update(Message::Rail(RailAction::Power));
        assert!(state.power_menu);
        let _ = state.update(Message::Dismiss);
        assert!(!state.power_menu);
        let _ = state.update(Message::TogglePowerMenu);
        assert!(state.power_menu);
        let _ = state.update(Message::ClosePowerMenu);
        assert!(!state.power_menu);
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }
    #[test]
    fn dragging_inside_an_open_folder_reorders_its_apps() {
        let mut state = state_with(catalog_n(4), &[], "", "folder-reorder");
        state.tile_records = vec![TileRecord {
            apps: vec![
                "app-00".to_string(),
                "app-01".to_string(),
                "app-02".to_string(),
            ],
            name: "Папка".to_string(),
        }];
        state.folder_open = Some(0);

        // Drag the first tile onto the third: it lands at the third cell.
        let from = tile_center(&state, 0);
        let onto = tile_center(&state, 2);
        let drag = LauncherDrag {
            source: DragSource::FolderApp("app-00".to_string()),
            start: from,
            current: onto,
            active: true,
        };
        state.finish_drag(&drag, onto);
        assert_eq!(state.tile_records[0].apps, ["app-01", "app-02", "app-00"]);

        // Drop the last tile into the gap between the first two cells.
        let gap = Point::new(
            state.tile_grid_x() + TILE_SIZE + TILE_GAP / 2.0,
            state.tile_grid_top() + TILE_SIZE / 2.0,
        );
        let drag = LauncherDrag {
            source: DragSource::FolderApp("app-00".to_string()),
            start: from,
            current: gap,
            active: true,
        };
        state.finish_drag(&drag, gap);
        assert_eq!(state.tile_records[0].apps, ["app-01", "app-00", "app-02"]);

        // Drop the last tile on the left edge of the first column: it moves
        // to the very front instead of merging with the first tile.
        let front = Point::new(
            state.tile_grid_x() + 2.0,
            state.tile_grid_top() + TILE_SIZE / 2.0,
        );
        let drag = LauncherDrag {
            source: DragSource::FolderApp("app-02".to_string()),
            start: from,
            current: front,
            active: true,
        };
        state.finish_drag(&drag, front);
        assert_eq!(state.tile_records[0].apps, ["app-02", "app-01", "app-00"]);

        let saved = TileStore::load(state.tiles.path().to_path_buf());
        let records = saved.records().expect("saved tile layout");
        assert_eq!(records[0].apps, ["app-02", "app-01", "app-00"]);

        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn dragging_a_folder_app_onto_the_header_extracts_a_tile() {
        let mut state = state_with(catalog_n(4), &[], "", "folder-extract");
        state.tile_records = vec![
            TileRecord {
                apps: vec!["app-00".to_string(), "app-01".to_string()],
                name: "Работа".to_string(),
            },
            TileRecord {
                apps: vec!["app-02".to_string()],
                name: String::new(),
            },
        ];
        state.folder_open = Some(0);
        let from = tile_center(&state, 0);
        let header = Point::new(state.tile_grid_x() + 4.0, 20.0);
        let drag = LauncherDrag {
            source: DragSource::FolderApp("app-00".to_string()),
            start: from,
            current: header,
            active: true,
        };
        state.finish_drag(&drag, header);
        assert_eq!(state.folder_open, None);
        assert_eq!(state.tile_records.len(), 3);
        assert!(!state.tile_records[0].is_folder());
        assert_eq!(state.tile_records[0].apps, ["app-01"]);
        assert!(state.tile_records[0].name.is_empty());
        assert_eq!(state.tile_records[1].apps, ["app-00"]);
        assert_eq!(state.tile_records[2].apps, ["app-02"]);

        let saved = TileStore::load(state.tiles.path().to_path_buf());
        let records = saved.records().expect("saved tile layout");
        assert_eq!(records.len(), 3);
        assert_eq!(records[1].apps, ["app-00"]);

        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn removing_an_app_from_a_two_app_folder_clears_the_folder_name() {
        let mut state = state_with(catalog_n(3), &[], "", "folder-collapse");
        state.tile_records = vec![
            TileRecord {
                apps: vec!["app-00".to_string(), "app-01".to_string()],
                name: "Работа".to_string(),
            },
            TileRecord {
                apps: vec!["app-02".to_string()],
                name: String::new(),
            },
        ];
        state.folder_open = Some(0);
        state.add_app_to_record(1, "app-00".to_string());
        assert_eq!(state.tile_records.len(), 2);
        assert_eq!(state.tile_records[0].apps, ["app-01"]);
        assert!(state.tile_records[0].name.is_empty());
        assert_eq!(state.tile_records[1].apps, ["app-02", "app-00"]);
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn deleting_open_folder_removes_record_closes_view_and_persists() {
        let mut state = state_with(catalog_n(40), &[], "", "folder-delete");
        let mut records = vec![TileRecord {
            apps: (0..25).map(|index| format!("app-{index:02}")).collect(),
            name: "Работа".to_string(),
        }];
        for index in 25..40 {
            records.push(TileRecord {
                apps: vec![format!("app-{index:02}")],
                name: String::new(),
            });
        }
        state.tile_records = records;
        let _ = state.update(Message::CursorMoved(Point::new(500.0, 300.0)));
        // Open the folder to make the delete action valid, then scroll it.
        let _ = state.update(Message::OpenFolder(0));
        assert_eq!(state.folder_open, Some(0));
        let _ = state.update(Message::ScrollBy(-200.0));
        settle_scroll(&mut state);
        assert!(state.tile_scroll > 0.0);

        let _ = state.update(Message::DeleteFolder);
        assert_eq!(state.tile_records.len(), 15);
        assert!(state.tile_records.iter().all(|record| !record.is_folder()));
        assert!(state.tile_records.iter().all(|record| {
            !record
                .apps
                .iter()
                .any(|id| id == "app-00" || id == "app-24")
        }));
        assert_eq!(state.folder_open, None);
        assert!(state.folder_rename.is_none());
        assert_eq!(state.tile_scroll, 0.0);
        assert_eq!(state.tile_scroll_target, 0.0);
        // The folder's apps stay available in the catalog and application list.
        assert!(state.resolve_app("app-00").is_some());
        assert!(state.resolve_app("app-24").is_some());
        assert!(state.rows.len() >= 40);

        let saved = TileStore::load(state.tiles.path().to_path_buf());
        let records = saved.records().expect("saved tile layout");
        assert_eq!(records.len(), 15);
        assert!(records.iter().all(|record| !record.is_folder()));
        assert!(records.iter().all(|record| record.apps != ["app-00"]));

        // Deleting again without an open folder is a no-op.
        let _ = state.update(Message::DeleteFolder);
        assert_eq!(state.tile_records.len(), 15);
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn deleting_the_only_folder_returns_to_individual_tiles() {
        let mut state = state_with(catalog_n(3), &[], "", "folder-delete-only");
        state.tile_records = vec![TileRecord {
            apps: vec![
                "app-00".to_string(),
                "app-01".to_string(),
                "app-02".to_string(),
            ],
            name: "Все".to_string(),
        }];
        state.folder_open = Some(0);
        let _ = state.update(Message::DeleteFolder);
        assert_eq!(state.folder_open, None);
        assert_eq!(state.tile_records.len(), 3);
        assert!(state.tile_records.iter().all(|record| !record.is_folder()));
        let mut apps: Vec<String> = state
            .tile_records
            .iter()
            .flat_map(|record| record.apps.iter().cloned())
            .collect();
        apps.sort();
        assert_eq!(apps, ["app-00", "app-01", "app-02"]);
        let saved = TileStore::load(state.tiles.path().to_path_buf());
        assert_eq!(saved.records().expect("custom layout").len(), 3);
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn folder_title_renames_inline_and_persists() {
        let mut state = state_with(catalog_n(3), &[], "", "folder-rename");
        state.tile_records = vec![
            TileRecord {
                apps: vec!["app-00".to_string(), "app-01".to_string()],
                name: String::new(),
            },
            TileRecord {
                apps: vec!["app-02".to_string()],
                name: String::new(),
            },
        ];
        state.folder_open = Some(0);

        let _ = state.update(Message::StartFolderRename);
        let rename = state.folder_rename.as_ref().expect("rename active");
        assert_eq!(rename.record, 0);
        assert_eq!(rename.value, "");

        // Escape cancels the rename first and keeps the folder open.
        let _ = state.update(Message::Dismiss);
        assert!(state.folder_rename.is_none());
        assert_eq!(state.folder_open, Some(0));

        let _ = state.update(Message::StartFolderRename);
        let _ = state.update(Message::FolderRenameChanged("  Работа  ".to_string()));
        // Enter in the rename field must not activate a search result.
        let _ = state.update(Message::ActivateSelected);
        assert!(state.folder_rename.is_some());
        let _ = state.update(Message::SubmitFolderRename);
        assert!(state.folder_rename.is_none());
        assert_eq!(state.tile_records[0].name, "Работа");
        let _ = state.update(Message::ActivateSelected);
        assert_eq!(state.folder_open, Some(0));
        assert!(!state.history.path().exists());

        let saved = TileStore::load(state.tiles.path().to_path_buf());
        let records = saved.records().expect("saved tile layout");
        assert_eq!(records[0].name, "Работа");

        // A pointer press outside the field commits the edit.
        let _ = state.update(Message::StartFolderRename);
        let _ = state.update(Message::FolderRenameChanged("Игры".to_string()));
        let _ = state.update(Message::CursorMoved(Point::new(500.0, 300.0)));
        let _ = state.update(Message::PointerPressed);
        assert!(state.folder_rename.is_none());
        assert_eq!(state.tile_records[0].name, "Игры");

        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn right_click_list_app_opens_context_menu_and_escape_closes_it() {
        let mut state = state_with(catalog_n(3), &[], "", "context-list");
        let (entries, _) = state.list_layout();
        let row = entries
            .into_iter()
            .find_map(|entry| match entry {
                ListEntry::Row {
                    index: 0,
                    top,
                    height,
                    ..
                } => Some((top, height)),
                _ => None,
            })
            .expect("first list row");
        let point = Point::new(RAIL_WIDTH + 80.0, SEARCH_AREA_HEIGHT + row.0 + row.1 / 2.0);
        let _ = state.update(Message::CursorMoved(point));
        let _ = state.update(Message::PointerPressedSecondary);
        let menu = state.context_menu.as_ref().expect("list context menu");
        let labels: Vec<&str> = menu.entries.iter().map(|entry| entry.label).collect();
        assert_eq!(labels, ["Открыть", "Открыть расположение"]);
        assert_eq!(menu.entries[0].action, ContextAction::OpenApp(0));
        assert_eq!(menu.entries[1].action, ContextAction::OpenLocation(0));
        assert!(menu.x >= CONTEXT_MENU_MARGIN);
        assert!(menu.y >= CONTEXT_MENU_MARGIN);

        // Escape closes the menu itself and leaves the launcher open.
        let _ = state.update(Message::Dismiss);
        assert!(state.context_menu.is_none());
        assert!(state.folder_open.is_none());

        // A right click on empty rail space does not open a menu.
        let _ = state.update(Message::CursorMoved(Point::new(RAIL_WIDTH - 4.0, 300.0)));
        let _ = state.update(Message::PointerPressedSecondary);
        assert!(state.context_menu.is_none());
        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn right_click_tile_offers_delete_and_removes_tile_from_layout() {
        let mut state = state_with(catalog_n(4), &[], "", "context-tile");
        let point = tile_center(&state, 1);
        let _ = state.update(Message::CursorMoved(point));
        let _ = state.update(Message::PointerPressedSecondary);
        let menu = state.context_menu.as_ref().expect("tile context menu");
        let labels: Vec<&str> = menu.entries.iter().map(|entry| entry.label).collect();
        assert_eq!(
            labels,
            ["Открыть", "Открыть расположение", "Удалить плитку"]
        );
        let delete = menu
            .entries
            .iter()
            .find(|entry| entry.label == "Удалить плитку")
            .expect("delete tile action");
        assert!(delete.danger);
        assert_eq!(delete.action, ContextAction::DeleteTile(1));

        let _ = state.update(Message::ContextAction(delete.action.clone()));
        assert!(state.context_menu.is_none());
        assert_eq!(state.tile_records.len(), 3);
        assert!(
            state
                .tile_records
                .iter()
                .all(|record| record.apps != ["app-01"])
        );
        let saved = TileStore::load(state.tiles.path().to_path_buf());
        let records = saved.records().expect("saved tile layout");
        assert_eq!(records.len(), 3);
        assert!(records.iter().all(|record| record.apps != ["app-01"]));

        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn right_click_folder_tile_offers_open_and_delete() {
        let mut state = state_with(catalog_n(4), &[], "", "context-folder-tile");
        state.tile_records = vec![
            TileRecord {
                apps: vec!["app-00".to_string(), "app-01".to_string()],
                name: "Работа".to_string(),
            },
            TileRecord {
                apps: vec!["app-02".to_string()],
                name: String::new(),
            },
        ];
        let point = tile_center(&state, 0);
        let _ = state.update(Message::CursorMoved(point));
        let _ = state.update(Message::PointerPressedSecondary);
        let menu = state.context_menu.as_ref().expect("folder context menu");
        let labels: Vec<&str> = menu.entries.iter().map(|entry| entry.label).collect();
        assert_eq!(labels, ["Открыть папку", "Удалить плитку"]);
        assert_eq!(menu.entries[0].action, ContextAction::OpenFolder(0));

        let _ = state.update(Message::ContextAction(ContextAction::DeleteTile(0)));
        assert_eq!(state.tile_records.len(), 1);
        assert_eq!(state.tile_records[0].apps, ["app-02"]);

        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }

    #[test]
    fn right_click_folder_app_offers_delete_and_collapses_folder() {
        let mut state = state_with(catalog_n(3), &[], "", "context-folder-app");
        state.tile_records = vec![TileRecord {
            apps: vec![
                "app-00".to_string(),
                "app-01".to_string(),
                "app-02".to_string(),
            ],
            name: "Работа".to_string(),
        }];
        state.folder_open = Some(0);
        let point = tile_center(&state, 0);
        let _ = state.update(Message::CursorMoved(point));
        let _ = state.update(Message::PointerPressedSecondary);
        let menu = state
            .context_menu
            .as_ref()
            .expect("folder app context menu");
        let delete = menu
            .entries
            .iter()
            .find(|entry| entry.label == "Удалить плитку")
            .expect("delete folder app action");
        assert_eq!(
            delete.action,
            ContextAction::DeleteFolderApp {
                folder: 0,
                app_id: "app-00".to_string()
            }
        );

        let _ = state.update(Message::ContextAction(delete.action.clone()));
        assert_eq!(state.tile_records[0].apps, ["app-01", "app-02"]);
        assert_eq!(state.folder_open, Some(0));

        let _ = state.update(Message::ContextAction(ContextAction::DeleteFolderApp {
            folder: 0,
            app_id: "app-01".to_string(),
        }));
        assert_eq!(state.tile_records.len(), 1);
        assert_eq!(state.tile_records[0].apps, ["app-02"]);
        assert!(!state.tile_records[0].is_folder());
        assert!(state.tile_records[0].name.is_empty());
        assert_eq!(state.folder_open, None);

        let _ = std::fs::remove_dir_all(state.history.path().parent().expect("temp dir"));
        let _ = std::fs::remove_dir_all(state.tiles.path().parent().expect("temp dir"));
    }
}
