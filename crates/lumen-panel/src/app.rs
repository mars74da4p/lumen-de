//! Panel application state, update logic and view.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;
use std::sync::Once;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local};
use iced::widget::{button, canvas, column, container, image, mouse_area, svg, text};
use iced::{
    Alignment, Background, Border, Color, Element, Length, Padding, Point, Shadow, Subscription,
    Task, Theme, widget,
};
use iced_layershell::actions::IcedNewPopupSettings;
use iced_layershell::reexport::{Anchor, PopupAnchor, PopupGravity};
use iced_layershell::to_layer_message;
use lumen_config::{Config, PanelPosition, Rgb};

use lumen_apps::app_icons::{self, AppIcon};
use lumen_apps::desktop;
use lumen_apps::pinned::{PinnedApp, PinnedStore};
use lumen_common::motion::{FRAME_INTERVAL, Fade};

use crate::clock;
use crate::icons::{
    AppPlaceholder, ICON_SIZE, IconKind, MENU_ICON_SIZE, MenuIcon, MenuIconKind, StatusIcon,
};
use crate::logo::{LumenMark, MARK_SIZE};
use crate::mpris::{self, MediaInfo, MprisHandle};
use crate::status::{BatteryInfo, NetworkInfo, StatusHandle, StatusUpdate, VolumeInfo};
use crate::tasks::{Command as TaskCommand, TaskInfo, TasksHandle};
use crate::watch;
use crate::workspaces::{Command as WorkspaceCommand, WorkspaceInfo, WorkspacesHandle};

/// Messages handled by the panel.
#[to_layer_message(multi)]
#[derive(Debug, Clone)]
pub enum Message {
    /// Minute boundary reached: refresh the clock text.
    Tick,
    /// The config file changed on disk.
    ConfigChanged,
    /// `pinned.toml` changed on disk (for example after a desktop drag).
    PinnedChanged,
    /// The menu button was pressed.
    Launch,
    /// A layer surface was created for an output.
    WindowOpened(iced::window::Id),
    /// A layer surface was closed (output removed).
    WindowClosed(iced::window::Id),
    /// The task list changed.
    TasksUpdated(Vec<TaskInfo>),
    /// A task button was clicked.
    ActivateTask(u64),
    /// Pointer moved inside a panel surface (used to anchor popups).
    CursorMoved {
        /// Panel surface the pointer is over.
        window: iced::window::Id,
        /// Pointer position in logical surface coordinates.
        position: Point,
    },
    /// A task button was right-clicked.
    OpenTaskMenu {
        /// Panel surface that owns the popup.
        window: iced::window::Id,
        /// Task whose context menu should open.
        task: u64,
    },
    /// A pinned taskbar button was right-clicked.
    OpenPinnedMenu {
        /// Panel surface that owns the popup.
        window: iced::window::Id,
        /// Application id of the pinned entry.
        app_id: String,
    },
    /// A pinned taskbar button was clicked.
    ActivatePinned(String),
    /// Launch a pinned application from its context menu.
    LaunchPinned(String),
    /// Pin the running application of a task to the taskbar.
    PinTask(u64),
    /// Remove an application from the pinned list.
    UnpinApp(String),
    /// Close all windows of a grouped application.
    CloseTasks(Vec<u64>),
    /// Pointer left a panel surface.
    CursorLeft {
        /// Panel surface the pointer left.
        window: iced::window::Id,
    },
    /// Frame of a running hover transition.
    AnimationTick,
    /// A pointer button was pressed on a panel surface.
    PanelPointerPressed {
        /// Surface that received the press.
        window: iced::window::Id,
        /// Whether the left button was pressed.
        left: bool,
    },
    /// The left pointer button was released on a panel surface.
    PointerReleased {
        /// Surface that received the release.
        window: iced::window::Id,
    },
    /// Restore a minimized or maximized task from its context menu.
    RestoreTask(u64),
    /// Minimize a task from its context menu.
    MinimizeTask(u64),
    /// Maximize a task from its context menu.
    MaximizeTask(u64),
    /// Close a task from its context menu.
    CloseTask(u64),
    /// The workspace list changed.
    WorkspacesUpdated(Vec<WorkspaceInfo>),
    /// A workspace button was clicked.
    ActivateWorkspace(u64),
    /// Delayed reconciliation of task workspace membership after a switch.
    ReconcileWorkspaces,
    /// The show-desktop strip at the right edge was clicked.
    ToggleShowDesktop,
    /// A system status source reported a new snapshot.
    StatusUpdated(StatusUpdate),
    /// The MPRIS now-playing snapshot changed.
    MediaUpdated(Option<MediaInfo>),
    /// The now-playing widget was clicked.
    ToggleMedia,
}

/// What a popped-up context menu was opened for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum MenuTarget {
    /// A regular (unpinned) task button.
    Task(u64),
    /// A pinned taskbar entry, keyed by its application id.
    Pinned(String),
}

/// One row of a task context menu.
struct MenuItem {
    label: &'static str,
    icon: MenuIconKind,
    message: Message,
}

/// State of the task context-menu popup.
struct TaskMenu {
    /// Iced window id of the popup surface.
    window: iced::window::Id,
    /// Target the menu was opened for.
    target: MenuTarget,
    /// Entries captured when the menu opened.
    items: Vec<MenuItem>,
}

/// A taskbar button that can be dragged to a new position.
#[derive(Debug, Clone, PartialEq, Eq)]
enum DragItem {
    /// A pinned application, keyed by its application id.
    Pinned(String),
    /// An unpinned running task, keyed by its toplevel id.
    Task(u64),
}

/// Group of taskbar buttons that share an order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragGroup {
    Pinned,
    Task,
}

/// Positioned taskbar button used for pointer hit-testing.
#[derive(Debug, Clone)]
struct PanelSlot {
    group: DragGroup,
    /// Index inside the pinned list or the ordered unpinned task list.
    index: usize,
    /// Horizontal bounds on the panel surface.
    x: f32,
    width: f32,
    /// The item occupying this slot.
    item: DragItem,
}

/// Stable identity of a panel element that supports an animated hover fade.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum HoverId {
    Start,
    Workspace(u64),
    Pinned(String),
    Task(u64),
    MenuItem(usize),
}

/// In-progress taskbar drag gesture.
#[derive(Debug, Clone)]
struct PanelDrag {
    item: DragItem,
    window: iced::window::Id,
    start_x: f32,
    current_x: f32,
    /// Becomes `true` after the pointer moves past the drag threshold.
    active: bool,
}

/// Taskbar order group that owns a dragged item.
fn drag_group(item: &DragItem) -> DragGroup {
    match item {
        DragItem::Pinned(_) => DragGroup::Pinned,
        DragItem::Task(_) => DragGroup::Task,
    }
}

/// Moves a running task to `to` (clamped), returning whether the order changed.
fn reorder_task_ids(ids: &mut Vec<u64>, task_id: u64, to: usize) -> bool {
    let Some(from) = ids.iter().position(|id| *id == task_id) else {
        return false;
    };
    let to = to.min(ids.len().saturating_sub(1));
    if from == to {
        return false;
    }
    let id = ids.remove(from);
    ids.insert(to, id);
    true
}

/// Distance in logical pixels before a press turns into a drag.
const DRAG_THRESHOLD: f32 = 8.0;
/// Width of the Start button in the panel.
const START_BUTTON_WIDTH: f32 = MARK_SIZE + 32.0;

/// Panel state.
pub struct Panel {
    config: Config,
    config_path: PathBuf,
    now: DateTime<Local>,
    clock_text: String,
    date_text: Option<String>,
    started: Instant,
    windows: Vec<iced::window::Id>,
    tasks_handle: TasksHandle,
    tasks: Vec<TaskInfo>,
    /// User-defined order of unpinned running tasks on the panel.
    task_order: Vec<u64>,
    /// Smooth hover highlight levels for bar and popup entries.
    hover_fade: Fade<HoverId>,
    /// Surface that currently owns the pointer, so hover keys ignore stale
    /// cursor positions left behind on other outputs.
    pointer_window: Option<iced::window::Id>,
    /// Instant of the previous hover animation frame.
    animation_tick: Option<Instant>,
    pinned: PinnedStore,
    /// Workspace each task belongs to, tracked from creation and activation
    /// (wlr-foreign-toplevel does not report the workspace directly).
    task_workspaces: HashMap<u64, u64>,
    workspaces_handle: WorkspacesHandle,
    workspaces: Vec<WorkspaceInfo>,
    cursor: HashMap<iced::window::Id, Point>,
    menu: Option<TaskMenu>,
    /// The right press that opened `menu` also reaches `PanelPointerPressed`;
    /// skip that one press so the fresh menu is not closed immediately.
    skip_menu_close: bool,
    /// Active or pending taskbar drag gesture.
    drag: Option<PanelDrag>,
    /// Ignore a button activation released right after a drag.
    suppress_click: bool,
    workspace_sync_scheduled: bool,
    status_handle: StatusHandle,
    battery: Option<BatteryInfo>,
    network: Option<NetworkInfo>,
    volume: Option<VolumeInfo>,
    media_handle: MprisHandle,
    media: Option<MediaInfo>,
    app_icons: HashMap<String, Option<AppIcon>>,
}

impl Panel {
    /// Creates the panel state from a loaded config.
    #[must_use]
    pub fn new(config: Config, config_path: PathBuf, started: Instant) -> Self {
        let now = Local::now();
        let clock_text = clock::format_time(&now, &config.panel.clock.format);
        let date_text = format_date(&now, &config.panel.clock.date_format);
        let pinned = PinnedStore::load(config_path.with_file_name("pinned.toml"));
        let animations = config.ui.animations;
        let mut app_icons = HashMap::new();
        for pin in pinned.apps() {
            let icon = app_icons::resolve_with(&pin.app_id, pin.desktop_id.as_deref());
            app_icons.insert(pin.app_id.clone(), icon);
        }
        Self {
            config,
            config_path,
            now,
            clock_text,
            date_text,
            started,
            windows: Vec::new(),
            tasks_handle: TasksHandle::spawn(),
            tasks: Vec::new(),
            task_order: Vec::new(),
            hover_fade: Fade::new(animations),
            pointer_window: None,
            animation_tick: None,
            pinned,
            task_workspaces: HashMap::new(),
            workspaces_handle: WorkspacesHandle::spawn(),
            workspaces: Vec::new(),
            cursor: HashMap::new(),
            menu: None,
            skip_menu_close: false,
            drag: None,
            suppress_click: false,
            workspace_sync_scheduled: false,
            status_handle: StatusHandle::spawn(),
            battery: None,
            network: None,
            volume: None,
            media_handle: MprisHandle::spawn(),
            media: None,
            app_icons,
        }
    }

    fn refresh_clock(&mut self) {
        self.now = Local::now();
        let clock = &self.config.panel.clock;
        self.clock_text = clock::format_time(&self.now, &clock.format);
        self.date_text = format_date(&self.now, &clock.date_format);
    }

    /// Current panel configuration.
    #[must_use]
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Handles a message and returns follow-up tasks.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => {
                self.refresh_clock();
                Task::none()
            }
            Message::ConfigChanged => self.reload_config(),
            Message::PinnedChanged => {
                let task = self.reload_pinned();
                self.refresh_hover();
                task
            }
            Message::Launch => {
                match spawn_launcher() {
                    Ok(mut child) => {
                        // Reap the child so short-lived launchers do not stay
                        // around as zombies.
                        std::thread::spawn(move || {
                            let _ = child.wait();
                        });
                    }
                    Err(err) => {
                        eprintln!("[lumen-panel] failed to start lumen-launcher: {err}");
                    }
                }
                Task::none()
            }
            Message::WindowOpened(id) => {
                let is_menu = self.menu.as_ref().is_some_and(|menu| menu.window == id);
                if !is_menu && !self.windows.contains(&id) {
                    self.windows.push(id);
                }
                self.refresh_hover();
                Task::none()
            }
            Message::WindowClosed(id) => {
                self.windows.retain(|known| *known != id);
                self.cursor.remove(&id);
                if self.pointer_window == Some(id) {
                    self.pointer_window = None;
                }
                if self.menu.as_ref().is_some_and(|menu| menu.window == id) {
                    self.menu = None;
                }
                self.refresh_hover();
                Task::none()
            }
            Message::TasksUpdated(tasks) => {
                for task in &tasks {
                    if !self.app_icons.contains_key(&task.app_id) {
                        let icon = app_icons::resolve(&task.app_id);
                        self.app_icons.insert(task.app_id.clone(), icon);
                    }
                }
                self.tasks = tasks;
                let live: HashSet<u64> = self.tasks.iter().map(|task| task.id).collect();
                self.task_order.retain(|id| live.contains(id));
                self.prune_task_workspaces();
                self.reconcile_task_workspaces(false);
                let menu_missing = self.menu.as_ref().is_some_and(|menu| match &menu.target {
                    MenuTarget::Task(id) => !self.tasks.iter().any(|task| task.id == *id),
                    MenuTarget::Pinned(app_id) => !self.pinned.is_pinned(app_id),
                });
                let sync = self.schedule_workspace_sync();
                self.refresh_hover();
                if menu_missing {
                    Task::batch(vec![sync, self.close_task_menu()])
                } else {
                    sync
                }
            }
            Message::ActivateTask(id) => {
                if self.suppress_click {
                    return Task::none();
                }
                self.tasks_handle.send(TaskCommand::Activate(id));
                Task::none()
            }
            Message::CursorMoved { window, position } => {
                self.cursor.insert(window, position);
                self.pointer_window = Some(window);
                if let Some(drag) = &mut self.drag
                    && drag.window == window
                {
                    drag.current_x = position.x;
                    if !drag.active && (position.x - drag.start_x).abs() >= DRAG_THRESHOLD {
                        drag.active = true;
                        self.suppress_click = true;
                    }
                }
                self.refresh_hover();
                Task::none()
            }
            Message::CursorLeft { window } => {
                self.cursor.remove(&window);
                if self.pointer_window == Some(window) {
                    self.pointer_window = None;
                }
                self.refresh_hover();
                Task::none()
            }
            Message::AnimationTick => {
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
                self.hover_fade.advance(dt.min(Duration::from_millis(64)));
                if !self.hover_fade.animating() {
                    self.animation_tick = None;
                }
                Task::none()
            }
            Message::OpenTaskMenu { window, task } => self.open_task_menu(window, task),
            Message::OpenPinnedMenu { window, app_id } => self.open_pinned_menu(window, app_id),
            Message::ActivatePinned(app_id) => {
                if self.suppress_click {
                    return Task::none();
                }
                self.activate_pinned(&app_id);
                Task::none()
            }
            Message::LaunchPinned(app_id) => {
                self.launch_pinned(&app_id);
                self.close_task_menu()
            }
            Message::PinTask(id) => {
                self.pin_task(id);
                self.close_task_menu()
            }
            Message::UnpinApp(app_id) => {
                self.unpin_app(&app_id);
                self.close_task_menu()
            }
            Message::CloseTasks(ids) => {
                for id in ids {
                    self.tasks_handle.send(TaskCommand::Close(id));
                }
                self.close_task_menu()
            }
            Message::PanelPointerPressed { window, left } => {
                let task = if self.skip_menu_close {
                    self.skip_menu_close = false;
                    Task::none()
                } else if self.menu.as_ref().is_some_and(|menu| menu.window != window) {
                    self.close_task_menu()
                } else {
                    Task::none()
                };
                if left {
                    self.suppress_click = false;
                    if self.menu.is_none()
                        && let Some(position) = self.cursor.get(&window).copied()
                        && let Some(slot) = self.slot_at(position.x, position.y)
                    {
                        self.drag = Some(PanelDrag {
                            item: slot.item,
                            window,
                            start_x: position.x,
                            current_x: position.x,
                            active: false,
                        });
                    }
                }
                task
            }
            Message::PointerReleased { window } => {
                if let Some(drag) = self.drag.take()
                    && drag.window == window
                    && drag.active
                {
                    self.suppress_click = true;
                    let x = self
                        .cursor
                        .get(&window)
                        .map_or(drag.current_x, |point| point.x);
                    self.finish_drag(&drag, x);
                }
                Task::none()
            }
            Message::RestoreTask(id) => {
                if let Some(task) = self.tasks.iter().find(|task| task.id == id) {
                    if task.minimized {
                        self.tasks_handle.send(TaskCommand::Activate(id));
                    } else {
                        self.tasks_handle.send(TaskCommand::Unmaximize(id));
                    }
                }
                self.close_task_menu()
            }
            Message::MinimizeTask(id) => {
                self.tasks_handle.send(TaskCommand::Minimize(id));
                self.close_task_menu()
            }
            Message::MaximizeTask(id) => {
                self.tasks_handle.send(TaskCommand::Maximize(id));
                self.close_task_menu()
            }
            Message::CloseTask(id) => {
                self.tasks_handle.send(TaskCommand::Close(id));
                self.close_task_menu()
            }
            Message::WorkspacesUpdated(workspaces) => {
                self.workspaces = workspaces;
                self.reconcile_task_workspaces(false);
                self.refresh_hover();
                self.schedule_workspace_sync()
            }
            Message::ActivateWorkspace(id) => {
                self.workspaces_handle.send(WorkspaceCommand::Activate(id));
                Task::none()
            }
            Message::ReconcileWorkspaces => {
                self.workspace_sync_scheduled = false;
                self.reconcile_task_workspaces(true);
                Task::none()
            }
            Message::ToggleShowDesktop => {
                self.tasks_handle.send(TaskCommand::ToggleShowDesktop);
                Task::none()
            }
            Message::StatusUpdated(update) => {
                match update {
                    StatusUpdate::Battery(info) => self.battery = info,
                    StatusUpdate::Network(info) => self.network = info,
                    StatusUpdate::Volume(info) => self.volume = info,
                }
                Task::none()
            }
            Message::MediaUpdated(media) => {
                self.media = media;
                Task::none()
            }
            Message::ToggleMedia => {
                self.media_handle.send(mpris::Command::PlayPause);
                Task::none()
            }
            _ => Task::none(),
        }
    }

    fn active_workspace(&self) -> Option<u64> {
        self.workspaces
            .iter()
            .find(|workspace| workspace.active)
            .map(|workspace| workspace.id)
    }

    fn prune_task_workspaces(&mut self) {
        let live: HashSet<u64> = self.tasks.iter().map(|task| task.id).collect();
        self.task_workspaces.retain(|id, _| live.contains(id));
    }

    /// Assigns new tasks to the current workspace and, after a short settle
    /// delay, moves the active task to the workspace that just became active.
    fn reconcile_task_workspaces(&mut self, reassign_active: bool) {
        let Some(active) = self.active_workspace() else {
            return;
        };
        for task in &self.tasks {
            self.task_workspaces.entry(task.id).or_insert(active);
        }
        if reassign_active {
            for task in &self.tasks {
                if task.active && !task.minimized {
                    self.task_workspaces.insert(task.id, active);
                }
            }
        }
    }

    fn schedule_workspace_sync(&mut self) -> Task<Message> {
        if self.workspace_sync_scheduled {
            return Task::none();
        }
        self.workspace_sync_scheduled = true;
        Task::perform(
            async {
                smol::Timer::after(Duration::from_millis(40)).await;
            },
            |()| Message::ReconcileWorkspaces,
        )
    }

    fn close_task_menu(&mut self) -> Task<Message> {
        let task = match self.menu.take() {
            Some(menu) => Task::done(Message::RemoveWindow(menu.window)),
            None => Task::none(),
        };
        self.refresh_hover();
        task
    }

    /// Recomputes the hovered bar/popup element from the latest pointer state.
    fn refresh_hover(&mut self) {
        let hovered = if let Some(menu) = &self.menu {
            self.pointer_window
                .filter(|window| *window == menu.window)
                .and_then(|window| self.cursor.get(&window).copied())
                .and_then(|position| self.menu_hover_at(menu, position))
        } else {
            self.pointer_window
                .and_then(|window| self.cursor.get(&window).copied())
                .and_then(|position| self.bar_hover_at(position))
        };
        self.hover_fade.set_target(hovered);
        if self.hover_fade.animating() {
            if self.animation_tick.is_none() {
                self.animation_tick = Some(Instant::now());
            }
        } else {
            self.animation_tick = None;
        }
    }

    fn menu_hover_at(&self, menu: &TaskMenu, position: Point) -> Option<HoverId> {
        if position.x < 0.0 || position.x > TASK_MENU_WIDTH || position.y < 0.0 {
            return None;
        }
        let local = position.y - TASK_MENU_PADDING;
        if local < 0.0 {
            return None;
        }
        let index = (local / TASK_MENU_ITEM_HEIGHT).floor() as usize;
        (index < menu.items.len()).then_some(HoverId::MenuItem(index))
    }

    fn bar_hover_at(&self, position: Point) -> Option<HoverId> {
        if !(0.0..=self.config.panel.height as f32).contains(&position.y) {
            return None;
        }
        let active_workspace = self.active_workspace();
        let visible: Vec<&TaskInfo> = self
            .tasks
            .iter()
            .filter(|task| {
                task_on_active_workspace(task.id, active_workspace, &self.task_workspaces)
            })
            .collect();
        let unpinned = self.ordered_unpinned(&visible);
        let mut x = 0.0_f32;
        let mut rendered_workspaces = false;
        for name in &self.config.panel.widgets.left {
            match name.as_str() {
                "launcher" => {
                    if position.x >= x && position.x < x + START_BUTTON_WIDTH {
                        return Some(HoverId::Start);
                    }
                    x += START_BUTTON_WIDTH;
                }
                "workspaces" => {
                    if !self.workspaces.is_empty() {
                        rendered_workspaces = true;
                    }
                    for workspace in &self.workspaces {
                        if position.x >= x && position.x < x + WORKSPACE_BUTTON_WIDTH {
                            return Some(HoverId::Workspace(workspace.id));
                        }
                        x += WORKSPACE_BUTTON_WIDTH;
                    }
                }
                "tasks" => {
                    let has_items = !self.pinned.apps().is_empty() || !unpinned.is_empty();
                    if rendered_workspaces && has_items {
                        x += ZONE_DIVIDER_WIDTH;
                    }
                    for pin in self.pinned.apps() {
                        let running = visible.iter().any(|task| pin_matches_task(pin, task));
                        let width = if running {
                            TASK_BUTTON_WIDTH
                        } else {
                            PINNED_BUTTON_WIDTH
                        };
                        if position.x >= x && position.x < x + width {
                            return Some(HoverId::Pinned(pin.app_id.clone()));
                        }
                        x += width;
                    }
                    for task in &unpinned {
                        if position.x >= x && position.x < x + TASK_BUTTON_WIDTH {
                            return Some(HoverId::Task(task.id));
                        }
                        x += TASK_BUTTON_WIDTH;
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// Tasks on the active workspace, in compositor order.
    fn visible_tasks(&self) -> Vec<&TaskInfo> {
        let active = self.active_workspace();
        self.tasks
            .iter()
            .filter(|task| task_on_active_workspace(task.id, active, &self.task_workspaces))
            .collect()
    }

    /// Visible unpinned tasks in the panel's user-defined order, followed by
    /// newly opened windows in compositor order.
    fn ordered_unpinned<'a>(&'a self, visible: &[&'a TaskInfo]) -> Vec<&'a TaskInfo> {
        let mut ordered: Vec<&TaskInfo> = Vec::new();
        for id in &self.task_order {
            if let Some(task) = visible
                .iter()
                .copied()
                .find(|task| task.id == *id && !task_is_pinned(task, &self.pinned))
            {
                ordered.push(task);
            }
        }
        for task in visible {
            if !task_is_pinned(task, &self.pinned)
                && !ordered.iter().any(|known| known.id == task.id)
            {
                ordered.push(task);
            }
        }
        ordered
    }

    /// Horizontal offset of the task button row inside the left panel zone.
    fn tasks_zone_x(&self) -> Option<f32> {
        let mut x = 0.0_f32;
        let mut rendered_workspaces = false;
        for name in &self.config.panel.widgets.left {
            match name.as_str() {
                "launcher" => x += START_BUTTON_WIDTH,
                "workspaces" => {
                    if !self.workspaces.is_empty() {
                        rendered_workspaces = true;
                        x += self.workspaces.len() as f32 * WORKSPACE_BUTTON_WIDTH;
                    }
                }
                "tasks" => {
                    let has_unpinned = self
                        .visible_tasks()
                        .iter()
                        .any(|task| !task_is_pinned(task, &self.pinned));
                    let has_items = !self.pinned.apps().is_empty() || has_unpinned;
                    if rendered_workspaces && has_items {
                        x += ZONE_DIVIDER_WIDTH;
                    }
                    return Some(x);
                }
                _ => return None,
            }
        }
        None
    }

    /// Positioned taskbar buttons in the same order as the rendered row.
    fn task_slots(&self) -> Vec<PanelSlot> {
        let Some(origin) = self.tasks_zone_x() else {
            return Vec::new();
        };
        let visible = self.visible_tasks();
        let unpinned = self.ordered_unpinned(&visible);
        let mut slots = Vec::with_capacity(self.pinned.apps().len() + unpinned.len());
        let mut x = origin;
        for (index, pin) in self.pinned.apps().iter().enumerate() {
            let running = visible.iter().any(|task| pin_matches_task(pin, task));
            let width = if running {
                TASK_BUTTON_WIDTH
            } else {
                PINNED_BUTTON_WIDTH
            };
            slots.push(PanelSlot {
                group: DragGroup::Pinned,
                index,
                x,
                width,
                item: DragItem::Pinned(pin.app_id.clone()),
            });
            x += width;
        }
        for (index, task) in unpinned.iter().enumerate() {
            slots.push(PanelSlot {
                group: DragGroup::Task,
                index,
                x,
                width: TASK_BUTTON_WIDTH,
                item: DragItem::Task(task.id),
            });
            x += TASK_BUTTON_WIDTH;
        }
        slots
    }

    fn slot_at(&self, x: f32, y: f32) -> Option<PanelSlot> {
        if !(0.0..=self.config.panel.height as f32).contains(&y) {
            return None;
        }
        self.task_slots()
            .into_iter()
            .find(|slot| x >= slot.x && x < slot.x + slot.width)
    }

    /// Taskbar button under the dragged pointer of the same kind.
    fn drop_target(&self, drag: &PanelDrag) -> Option<PanelSlot> {
        let slot = self.slot_at(drag.current_x, self.config.panel.height as f32 / 2.0)?;
        if slot.group != drag_group(&drag.item) || slot.item == drag.item {
            return None;
        }
        Some(slot)
    }

    fn finish_drag(&mut self, drag: &PanelDrag, x: f32) {
        let Some(slot) = self.slot_at(x, self.config.panel.height as f32 / 2.0) else {
            return;
        };
        match (&drag.item, slot.group) {
            (DragItem::Pinned(app_id), DragGroup::Pinned) => {
                if self.pinned.move_app(app_id, slot.index)
                    && let Err(err) = self.pinned.save()
                {
                    eprintln!(
                        "[lumen-panel] failed to save {}: {err}",
                        self.pinned.path().display()
                    );
                }
            }
            (DragItem::Task(task_id), DragGroup::Task) => {
                let visible = self.visible_tasks();
                let mut ids: Vec<u64> = self
                    .ordered_unpinned(&visible)
                    .into_iter()
                    .map(|task| task.id)
                    .collect();
                if reorder_task_ids(&mut ids, *task_id, slot.index) {
                    self.task_order = ids;
                }
            }
            _ => {}
        }
    }

    fn visible_tasks_for_pin<'a>(&'a self, pin: &PinnedApp) -> Vec<&'a TaskInfo> {
        let active = self.active_workspace();
        self.tasks
            .iter()
            .filter(|task| {
                task_on_active_workspace(task.id, active, &self.task_workspaces)
                    && pin_matches_task(pin, task)
            })
            .collect()
    }

    fn activate_pinned(&self, app_id: &str) {
        let Some(pin) = self.pinned.get(app_id) else {
            return;
        };
        let ids: Vec<u64> = self
            .visible_tasks_for_pin(pin)
            .into_iter()
            .map(|task| task.id)
            .collect();
        if ids.is_empty() {
            self.launch_pinned(app_id);
        } else {
            self.tasks_handle.send(TaskCommand::ActivateGroup(ids));
        }
    }

    fn launch_pinned(&self, app_id: &str) {
        let Some(pin) = self.pinned.get(app_id) else {
            return;
        };
        let entry = pin
            .desktop_id
            .as_deref()
            .and_then(desktop::find_by_id)
            .or_else(|| desktop::find_by_app_id(&pin.app_id));
        let result = match entry {
            Some(entry) => desktop::launch(&entry),
            None => desktop::launch_program(&pin.app_id),
        };
        if let Err(err) = result {
            eprintln!(
                "[lumen-panel] failed to launch pinned {}: {err}",
                pin.app_id
            );
        }
    }

    fn pin_task(&mut self, task_id: u64) {
        let Some(task) = self.tasks.iter().find(|task| task.id == task_id) else {
            return;
        };
        let app_id = task.app_id.trim();
        if app_id.is_empty() || self.pinned.is_pinned(app_id) {
            return;
        }
        let entry = desktop::find_by_app_id(app_id);
        let desktop_id = entry.as_ref().map(|entry| entry.id.clone());
        let name = entry
            .as_ref()
            .map(|entry| entry.name.clone())
            .filter(|name| !name.trim().is_empty())
            .or_else(|| Some(task.title.clone()).filter(|title| !title.trim().is_empty()));
        let Some(pin) = PinnedApp::new(app_id, desktop_id, name) else {
            return;
        };
        let pin_app_id = pin.app_id.clone();
        let desktop_icon = pin.desktop_id.clone();
        if self.pinned.pin(pin) {
            let icon = app_icons::resolve_with(&pin_app_id, desktop_icon.as_deref());
            self.app_icons.entry(pin_app_id).or_insert(icon);
            if let Err(err) = self.pinned.save() {
                eprintln!(
                    "[lumen-panel] failed to save {}: {err}",
                    self.pinned.path().display()
                );
            }
        }
    }

    fn unpin_app(&mut self, app_id: &str) {
        if self.pinned.unpin(app_id) {
            if let Err(err) = self.pinned.save() {
                eprintln!(
                    "[lumen-panel] failed to save {}: {err}",
                    self.pinned.path().display()
                );
            }
        }
    }

    fn task_menu_items(&self, task_id: u64) -> Vec<MenuItem> {
        let Some(task) = self.tasks.iter().find(|task| task.id == task_id) else {
            return Vec::new();
        };
        let mut items = window_menu_items(task);
        if !task.app_id.trim().is_empty() {
            if let Some(pin) = pin_for_task(&self.pinned, task) {
                items.push(MenuItem {
                    label: "Открепить от панели",
                    icon: MenuIconKind::Unpin,
                    message: Message::UnpinApp(pin.app_id.clone()),
                });
            } else {
                items.push(MenuItem {
                    label: "Закрепить на панели",
                    icon: MenuIconKind::Pin,
                    message: Message::PinTask(task_id),
                });
            }
        }
        items
    }

    fn pinned_menu_items(&self, app_id: &str) -> Vec<MenuItem> {
        let Some(pin) = self.pinned.get(app_id) else {
            return Vec::new();
        };
        let tasks = self.visible_tasks_for_pin(pin);
        let mut items = Vec::new();
        if tasks.is_empty() {
            items.push(MenuItem {
                label: "Запустить",
                icon: MenuIconKind::Launch,
                message: Message::LaunchPinned(pin.app_id.clone()),
            });
        } else {
            let representative = tasks
                .iter()
                .find(|task| task.active && !task.minimized)
                .copied()
                .unwrap_or(tasks[0]);
            items.extend(window_menu_items(representative));
            if tasks.len() > 1 {
                let ids: Vec<u64> = tasks.iter().map(|task| task.id).collect();
                items.push(MenuItem {
                    label: "Закрыть все окна",
                    icon: MenuIconKind::Close,
                    message: Message::CloseTasks(ids),
                });
            }
        }
        items.push(MenuItem {
            label: "Открепить от панели",
            icon: MenuIconKind::Unpin,
            message: Message::UnpinApp(pin.app_id.clone()),
        });
        items
    }

    fn open_task_menu(&mut self, window: iced::window::Id, task_id: u64) -> Task<Message> {
        let items = self.task_menu_items(task_id);
        self.open_menu(window, MenuTarget::Task(task_id), items)
    }

    fn open_pinned_menu(&mut self, window: iced::window::Id, app_id: String) -> Task<Message> {
        let items = self.pinned_menu_items(&app_id);
        self.open_menu(window, MenuTarget::Pinned(app_id), items)
    }

    fn open_menu(
        &mut self,
        window: iced::window::Id,
        target: MenuTarget,
        items: Vec<MenuItem>,
    ) -> Task<Message> {
        let mut tasks = Vec::new();
        if self.menu.is_some() {
            tasks.push(self.close_task_menu());
        }
        if items.is_empty() {
            return Task::batch(tasks);
        }
        let height = task_menu_height(items.len());
        let cursor = self
            .cursor
            .get(&window)
            .copied()
            .unwrap_or(Point::new(24.0, self.config.panel.height as f32));
        let x = (cursor.x.round() as i32 - 10).max(0);
        let panel_height = self.config.panel.height as i32;
        let size = (TASK_MENU_WIDTH as u32, height);
        let settings = match self.config.panel.position {
            PanelPosition::Bottom => IcedNewPopupSettings::new(window, size, (x, 0, 1, 1))
                .anchor(PopupAnchor::TopLeft)
                .gravity(PopupGravity::TopRight),
            PanelPosition::Top => IcedNewPopupSettings::new(window, size, (x, panel_height, 1, 1))
                .anchor(PopupAnchor::BottomLeft)
                .gravity(PopupGravity::BottomRight),
        };
        let popup_id = iced::window::Id::unique();
        self.menu = Some(TaskMenu {
            window: popup_id,
            target,
            items,
        });
        self.skip_menu_close = true;
        self.refresh_hover();
        tasks.push(Task::done(Message::NewPopUp {
            settings,
            id: popup_id,
        }));
        Task::batch(tasks)
    }

    fn task_menu_view(&self, menu: &TaskMenu) -> Element<'_, Message> {
        let background = to_color(self.config.panel.background);
        let foreground = to_color(self.config.panel.foreground);
        let menu_background = Color {
            r: (background.r + 0.04).min(1.0),
            g: (background.g + 0.04).min(1.0),
            b: (background.b + 0.04).min(1.0),
            a: background.a,
        };
        let menu_style = move |_theme: &Theme| container::Style {
            text_color: Some(foreground),
            background: Some(Background::Color(menu_background)),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.16),
                width: 1.0,
                radius: 0.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        };
        let mut items = column![].width(Length::Fill);
        for (index, item) in menu.items.iter().enumerate() {
            let hover = self.hover_fade.level(&HoverId::MenuItem(index));
            items = items.push(task_menu_item(item, foreground, menu_background, hover));
        }
        container(items)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(TASK_MENU_PADDING)
            .style(menu_style)
            .into()
    }

    /// Reloads `pinned.toml` after an external change (desktop drag-and-drop)
    /// and resolves icons for newly pinned applications.
    fn reload_pinned(&mut self) -> Task<Message> {
        let path = self.config_path.with_file_name("pinned.toml");
        self.pinned = PinnedStore::load(path);
        for pin in self.pinned.apps() {
            if !self.app_icons.contains_key(&pin.app_id) {
                let icon = app_icons::resolve_with(&pin.app_id, pin.desktop_id.as_deref());
                self.app_icons.insert(pin.app_id.clone(), icon);
            }
        }
        let menu_missing = self.menu.as_ref().is_some_and(|menu| match &menu.target {
            MenuTarget::Pinned(app_id) => !self.pinned.is_pinned(app_id),
            MenuTarget::Task(id) => !self.tasks.iter().any(|task| task.id == *id),
        });
        if menu_missing {
            self.close_task_menu()
        } else {
            Task::none()
        }
    }

    fn reload_config(&mut self) -> Task<Message> {
        let new_config = match lumen_config::load(&self.config_path) {
            Ok(config) => config,
            Err(err) => {
                eprintln!(
                    "[lumen-panel] failed to reload {}: {err}; keeping previous config",
                    self.config_path.display()
                );
                return Task::none();
            }
        };

        let old = std::mem::replace(&mut self.config, new_config);
        eprintln!(
            "[lumen-panel] configuration reloaded from {}",
            self.config_path.display()
        );
        self.refresh_clock();

        self.hover_fade.set_enabled(self.config.ui.animations);
        self.refresh_hover();
        let old_panel = &old.panel;
        let new_panel = &self.config.panel;
        if old_panel.height != new_panel.height
            || old_panel.position != new_panel.position
            || old_panel.margin != new_panel.margin
        {
            let height = new_panel.height;
            let margin = new_panel.margin;
            let anchor = anchor_for(new_panel.position);
            let mut tasks = Vec::with_capacity(self.windows.len() * 3);
            for &id in &self.windows {
                tasks.push(Task::done(Message::AnchorSizeChange {
                    id,
                    anchor,
                    size: (0, height),
                }));
                tasks.push(Task::done(Message::MarginChange {
                    id,
                    margin: (margin, margin, margin, margin),
                }));
                tasks.push(Task::done(Message::ExclusiveZoneChange {
                    id,
                    zone_size: height as i32,
                }));
            }
            Task::batch(tasks)
        } else {
            Task::none()
        }
    }

    /// Renders the panel (or its context-menu popup) for `window`.
    pub fn view(&self, window: iced::window::Id) -> Element<'_, Message> {
        if let Some(menu) = &self.menu
            && menu.window == window
        {
            return self.task_menu_view(menu);
        }
        static FIRST_VIEW: Once = Once::new();
        FIRST_VIEW.call_once(|| {
            eprintln!(
                "[lumen-panel] first view after {:.1} ms",
                self.started.elapsed().as_secs_f64() * 1000.0
            );
        });

        let panel = &self.config.panel;
        let background = to_color(panel.background);
        let foreground = to_color(panel.foreground);
        let accent = to_color(panel.accent);

        // Windows 10-like taskbar: flat dark bar, Start button on the left,
        // system tray with time/date on the right.
        let panel_style = move |_theme: &Theme| container::Style {
            text_color: Some(foreground),
            background: Some(Background::Color(background)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 0.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        };

        // Windows 10-like taskbar: flat dark bar with widgets arranged into
        // left, center and right zones from `[panel.widgets]`.
        let left = self.zone(
            window,
            &panel.widgets.left,
            foreground,
            accent,
            background,
            Alignment::Start,
        );
        let center = self.zone(
            window,
            &panel.widgets.center,
            foreground,
            accent,
            background,
            Alignment::Center,
        );
        let right = self.zone(
            window,
            &panel.widgets.right,
            foreground,
            accent,
            background,
            Alignment::End,
        );
        let center_slot = container(center)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center);
        let right_slot = container(right)
            .padding([0, 0])
            .height(Length::Fill)
            .align_y(Alignment::Center);
        let show_desktop = show_desktop_button(accent, foreground);
        let content = widget::row![left, center_slot, right_slot, show_desktop]
            .align_y(Alignment::Center)
            .height(Length::Fill);

        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(panel_style)
            .into()
    }

    /// Builds a row of the named widgets for one panel zone.
    fn zone<'a>(
        &'a self,
        window: iced::window::Id,
        names: &[String],
        foreground: Color,
        accent: Color,
        background: Color,
        clock_align: Alignment,
    ) -> iced::widget::Row<'a, Message> {
        let mut row = widget::row![]
            .align_y(Alignment::Center)
            .height(Length::Fill);
        let mut rendered_workspaces = false;
        for name in names {
            match name.as_str() {
                "launcher" => {
                    let hover = self.hover_fade.level(&HoverId::Start);
                    row = row.push(start_button(accent, foreground, hover));
                }
                "workspaces" => {
                    for (index, workspace) in self.workspaces.iter().enumerate() {
                        rendered_workspaces = true;
                        let hover = self.hover_fade.level(&HoverId::Workspace(workspace.id));
                        row = row.push(workspace_button(
                            workspace, index, foreground, accent, hover,
                        ));
                    }
                }
                "tasks" => {
                    let active_workspace = self.active_workspace();
                    let visible: Vec<&TaskInfo> = self
                        .tasks
                        .iter()
                        .filter(|task| {
                            task_on_active_workspace(
                                task.id,
                                active_workspace,
                                &self.task_workspaces,
                            )
                        })
                        .collect();
                    let unpinned = self.ordered_unpinned(&visible);
                    if rendered_workspaces
                        && (!self.pinned.apps().is_empty() || !unpinned.is_empty())
                    {
                        row = row.push(zone_divider());
                    }
                    let drag = self.drag.as_ref().filter(|drag| drag.active);
                    let drop_item = drag
                        .and_then(|drag| self.drop_target(drag))
                        .map(|slot| slot.item);
                    for pin in self.pinned.apps() {
                        let pin_tasks: Vec<&TaskInfo> = visible
                            .iter()
                            .copied()
                            .filter(|task| pin_matches_task(pin, task))
                            .collect();
                        let icon = self
                            .app_icons
                            .get(&pin.app_id)
                            .and_then(|icon| icon.as_ref());
                        let item = DragItem::Pinned(pin.app_id.clone());
                        let hover = self.hover_fade.level(&HoverId::Pinned(pin.app_id.clone()));
                        row = row.push(pinned_button(
                            window,
                            pin,
                            &pin_tasks,
                            icon,
                            foreground,
                            accent,
                            drag.is_none(),
                            drag.is_some_and(|drag| drag.item == item),
                            drop_item.as_ref() == Some(&item),
                            hover,
                        ));
                    }
                    for task in unpinned {
                        let icon = self
                            .app_icons
                            .get(&task.app_id)
                            .and_then(|icon| icon.as_ref());
                        let item = DragItem::Task(task.id);
                        let hover = self.hover_fade.level(&HoverId::Task(task.id));
                        row = row.push(task_button(
                            window,
                            task,
                            icon,
                            foreground,
                            accent,
                            drag.is_none(),
                            drag.is_some_and(|drag| drag.item == item),
                            drop_item.as_ref() == Some(&item),
                            hover,
                        ));
                    }
                }
                "clock" => row = row.push(self.clock_widget(foreground, clock_align)),
                "mpris" => {
                    if let Some(media) = &self.media {
                        row = row.push(media_button(media, foreground, accent, background));
                    }
                }
                "network" => {
                    if let Some(network) = &self.network {
                        row = row.push(status_pill(
                            status_icon(
                                IconKind::Network {
                                    kind: network.kind,
                                    strength: network.strength,
                                },
                                foreground,
                                background,
                            ),
                            None,
                            0.0,
                            foreground,
                        ));
                    }
                }
                "volume" => {
                    if let Some(volume) = &self.volume {
                        let label = (!volume.muted && volume.percent != 100)
                            .then(|| format!("{}%", volume.percent));
                        row = row.push(status_pill(
                            status_icon(
                                IconKind::Volume {
                                    muted: volume.muted,
                                },
                                foreground,
                                background,
                            ),
                            label,
                            VOLUME_LABEL_WIDTH,
                            foreground,
                        ));
                    }
                }
                "battery" => {
                    if let Some(battery) = &self.battery {
                        row = row.push(status_pill(
                            status_icon(
                                IconKind::Battery {
                                    percent: battery.percent,
                                    state: battery.state,
                                },
                                foreground,
                                background,
                            ),
                            Some(format!("{}%", battery.percent)),
                            BATTERY_LABEL_WIDTH,
                            foreground,
                        ));
                    }
                }
                // Unknown widget names are ignored so configs can carry
                // entries for future panel components.
                _ => {}
            }
        }
        row
    }

    fn clock_widget(&self, foreground: Color, align: Alignment) -> Element<'_, Message> {
        let mut clock = column![text(self.clock_text.as_str()).size(12).color(foreground)]
            .spacing(0)
            .align_x(align);
        if let Some(date) = &self.date_text {
            clock = clock.push(text(date.as_str()).size(12).color(foreground));
        }
        container(clock)
            .height(Length::Fill)
            .padding([2, 12])
            .align_y(Alignment::Center)
            .into()
    }

    /// Subscriptions: minute-aligned clock ticks, config file changes,
    /// layer-surface lifecycle (one panel surface per output) and the task list.
    pub fn subscription(&self) -> Subscription<Message> {
        let tasks_key = TasksSubscription {
            id: self.tasks_handle.id(),
            events: self.tasks_handle.events().clone(),
        };
        let workspaces_key = WorkspacesSubscription {
            id: self.workspaces_handle.id(),
            events: self.workspaces_handle.events().clone(),
        };
        let status_key = StatusSubscription {
            id: self.status_handle.id(),
            events: self.status_handle.events().clone(),
        };
        let media_key = MediaSubscription {
            id: self.media_handle.id(),
            events: self.media_handle.events().clone(),
        };
        let mut subscriptions = vec![
            Subscription::run(clock_stream),
            Subscription::run_with(self.config_path.clone(), |path: &PathBuf| {
                config_stream(path)
            }),
            Subscription::run_with(
                self.config_path.with_file_name("pinned.toml"),
                |path: &PathBuf| pinned_stream(path),
            ),
            Subscription::run(signal_stream),
            Subscription::run_with(tasks_key, |key| tasks_stream(key.events.clone())),
            Subscription::run_with(workspaces_key, |key| workspaces_stream(key.events.clone())),
            Subscription::run_with(status_key, |key| status_stream(key.events.clone())),
            Subscription::run_with(media_key, |key| media_stream(key.events.clone())),
            iced::event::listen_with(window_event),
        ];
        if self.hover_fade.animating() {
            subscriptions.push(iced::time::every(FRAME_INTERVAL).map(|_| Message::AnimationTick));
        }
        Subscription::batch(subscriptions)
    }
}

/// Width of a task button in the panel, in logical pixels.
const TASK_BUTTON_WIDTH: f32 = 200.0;
/// Width of an idle pinned-app button (icon only), in logical pixels.
const PINNED_BUTTON_WIDTH: f32 = 48.0;
const TASK_LABEL_MAX_CHARS: usize = 20;
const TASK_ICON_SIZE: f32 = 16.0;
/// Task context-menu geometry, in logical pixels.
const TASK_MENU_WIDTH: f32 = 190.0;
const TASK_MENU_ITEM_HEIGHT: f32 = 34.0;
const TASK_MENU_PADDING: f32 = 4.0;
/// Width of the show-desktop strip at the far right of the panel.
const SHOW_DESKTOP_WIDTH: f32 = 12.0;
/// Total width of the divider between workspaces and task buttons.
const ZONE_DIVIDER_WIDTH: f32 = 17.0;
const WORKSPACE_BUTTON_WIDTH: f32 = 28.0;
const WORKSPACE_LABEL_MAX_CHARS: usize = 3;
/// Fixed width of the battery percentage slot (fits `100%`), so the tray
/// icons do not shift when the charge crosses 99/100%.
const BATTERY_LABEL_WIDTH: f32 = 32.0;
/// Fixed width of the volume percentage slot (fits `99%`), so the tray
/// icons do not shift when the volume changes digit count.
const VOLUME_LABEL_WIDTH: f32 = 25.0;
/// Maximum characters of the MPRIS now-playing label (including ellipsis).
const MEDIA_LABEL_MAX_CHARS: usize = 24;
/// Fixed width of the now-playing label slot, so changes do not shift the tray.
const MEDIA_LABEL_WIDTH: f32 = 170.0;

/// Subscription key carrying the task-list receiver without hashing the channel.
struct TasksSubscription {
    id: u64,
    events: smol::channel::Receiver<Vec<TaskInfo>>,
}

impl Hash for TasksSubscription {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

fn tasks_stream(
    events: smol::channel::Receiver<Vec<TaskInfo>>,
) -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::stream::unfold;

    unfold(events, |events| async {
        let tasks = events.recv().await.ok()?;
        Some((Message::TasksUpdated(tasks), events))
    })
}

/// Subscription key carrying the workspace receiver without hashing the channel.
struct WorkspacesSubscription {
    id: u64,
    events: smol::channel::Receiver<Vec<WorkspaceInfo>>,
}

impl Hash for WorkspacesSubscription {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

fn workspaces_stream(
    events: smol::channel::Receiver<Vec<WorkspaceInfo>>,
) -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::stream::unfold;

    unfold(events, |events| async {
        let workspaces = events.recv().await.ok()?;
        Some((Message::WorkspacesUpdated(workspaces), events))
    })
}

/// Subscription key carrying the status receiver without hashing the channel.
struct StatusSubscription {
    id: u64,
    events: smol::channel::Receiver<StatusUpdate>,
}

impl Hash for StatusSubscription {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

fn status_stream(
    events: smol::channel::Receiver<StatusUpdate>,
) -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::stream::unfold;

    unfold(events, |events| async {
        let update = events.recv().await.ok()?;
        Some((Message::StatusUpdated(update), events))
    })
}

/// Subscription key carrying the MPRIS receiver without hashing the channel.
struct MediaSubscription {
    id: u64,
    events: smol::channel::Receiver<Option<MediaInfo>>,
}

impl Hash for MediaSubscription {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

fn media_stream(
    events: smol::channel::Receiver<Option<MediaInfo>>,
) -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::stream::unfold;

    unfold(events, |events| async {
        let media = events.recv().await.ok()?;
        Some((Message::MediaUpdated(media), events))
    })
}

fn start_button(accent: Color, foreground: Color, hover: f32) -> Element<'static, Message> {
    let mark = canvas(LumenMark::new(accent))
        .width(Length::Fixed(MARK_SIZE))
        .height(Length::Fixed(MARK_SIZE));
    let start_logo = container(mark)
        .height(Length::Fill)
        .align_y(Alignment::Center);
    let hover = hover.clamp(0.0, 1.0);

    button(start_logo)
        .padding([0, 16])
        .height(Length::Fill)
        .on_press(Message::Launch)
        .style(move |_theme: &Theme, status| button::Style {
            background: match status {
                button::Status::Pressed => {
                    Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.18)))
                }
                button::Status::Hovered | button::Status::Active | button::Status::Disabled => {
                    (hover > 0.0).then_some(Background::Color(Color::from_rgba(
                        1.0,
                        1.0,
                        1.0,
                        0.10 * hover,
                    )))
                }
            },
            text_color: foreground,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 0.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        })
        .into()
}

/// Spawns `lumen-launcher` from `PATH`, falling back to the per-user install
/// location and the directory of the running panel binary. Layer-shell
/// compositors often start the panel with a minimal `PATH`.
fn spawn_launcher() -> std::io::Result<std::process::Child> {
    match ProcessCommand::new("lumen-launcher").spawn() {
        Ok(child) => Ok(child),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            let mut candidates = Vec::new();
            if let Some(home) = std::env::var_os("HOME") {
                candidates.push(PathBuf::from(home).join(".local/bin/lumen-launcher"));
            }
            if let Ok(exe) = std::env::current_exe()
                && let Some(dir) = exe.parent()
            {
                candidates.push(dir.join("lumen-launcher"));
            }
            let mut last_err = err;
            for candidate in candidates {
                if !candidate.is_file() {
                    continue;
                }
                match ProcessCommand::new(&candidate).spawn() {
                    Ok(child) => return Ok(child),
                    Err(err) => last_err = err,
                }
            }
            Err(last_err)
        }
        Err(err) => Err(err),
    }
}

fn bar_button_style(
    active: bool,
    foreground: Color,
    dragged: bool,
    drop_target: bool,
    hover: Option<f32>,
) -> impl Fn(&Theme, button::Status) -> button::Style + Copy {
    move |_theme: &Theme, status| {
        let mut alpha: f32 = match status {
            button::Status::Pressed => {
                if active {
                    0.26
                } else {
                    0.18
                }
            }
            _ => match hover {
                Some(level) => {
                    let level = level.clamp(0.0, 1.0);
                    let base = if active { 0.16 } else { 0.0 };
                    let hot = if active { 0.22 } else { 0.10 };
                    base + (hot - base) * level
                }
                None => match status {
                    button::Status::Hovered => {
                        if active {
                            0.22
                        } else {
                            0.10
                        }
                    }
                    button::Status::Active | button::Status::Disabled => {
                        if active {
                            0.16
                        } else {
                            0.0
                        }
                    }
                    button::Status::Pressed => unreachable!("pressed handled above"),
                },
            },
        };
        if dragged {
            alpha = alpha.max(0.30);
        }
        if drop_target {
            alpha = alpha.max(0.40);
        }
        let background =
            (alpha > 0.0).then_some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, alpha)));
        button::Style {
            background,
            text_color: foreground,
            border: Border {
                color: if drop_target {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.65)
                } else {
                    Color::TRANSPARENT
                },
                width: if drop_target { 1.0 } else { 0.0 },
                radius: 0.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

fn show_desktop_button(accent: Color, foreground: Color) -> Element<'static, Message> {
    // Slightly darkened Lumen accent so the "Show desktop" strip stays visible
    // against the dark panel without being too bright.
    let strip = Color {
        r: accent.r * 0.85,
        g: accent.g * 0.85,
        b: accent.b * 0.85,
        a: accent.a,
    };
    let lighten = move |amount: f32| Color {
        r: (strip.r + amount).min(1.0),
        g: (strip.g + amount).min(1.0),
        b: (strip.b + amount).min(1.0),
        a: strip.a,
    };
    button(widget::space::horizontal())
        .width(Length::Fixed(SHOW_DESKTOP_WIDTH))
        .height(Length::Fill)
        .padding(0)
        .on_press(Message::ToggleShowDesktop)
        .style(move |_theme: &Theme, status| button::Style {
            background: Some(Background::Color(match status {
                button::Status::Hovered => lighten(0.06),
                button::Status::Pressed => lighten(0.12),
                button::Status::Active | button::Status::Disabled => strip,
            })),
            text_color: foreground,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 0.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        })
        .into()
}

fn workspace_button(
    workspace: &WorkspaceInfo,
    index: usize,
    foreground: Color,
    accent: Color,
    hover: f32,
) -> Element<'static, Message> {
    let active = workspace.active;
    let label_color = if workspace.urgent {
        accent
    } else if workspace.hidden {
        Color {
            a: 0.55,
            ..foreground
        }
    } else {
        foreground
    };
    let content = column![
        container(
            text(workspace_label(workspace, index))
                .size(12)
                .color(label_color)
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center),
        container(widget::space::horizontal())
            .height(2)
            .width(Length::Fill)
            .style(move |_theme: &Theme| container::Style {
                background: active.then_some(Background::Color(foreground)),
                ..container::Style::default()
            }),
    ]
    .width(Length::Fill)
    .padding(Padding {
        top: 2.0,
        ..Padding::default()
    });
    let id = workspace.id;
    button(content)
        .width(Length::Fixed(WORKSPACE_BUTTON_WIDTH))
        .height(Length::Fill)
        .padding([0, 0])
        .on_press(Message::ActivateWorkspace(id))
        .style(bar_button_style(
            false,
            foreground,
            false,
            false,
            Some(hover),
        ))
        .into()
}

#[allow(clippy::too_many_arguments)]
fn task_button(
    window: iced::window::Id,
    task: &TaskInfo,
    icon: Option<&AppIcon>,
    foreground: Color,
    accent: Color,
    interactive: bool,
    dragged: bool,
    drop_target: bool,
    hover: f32,
) -> Element<'static, Message> {
    let active = task.active && !task.minimized;
    let label_color = if task.minimized && !active {
        Color {
            a: 0.65,
            ..foreground
        }
    } else {
        foreground
    };
    let content = column![
        container(
            widget::row![
                app_icon_element(icon, foreground),
                text(task_label(task)).size(12).color(label_color),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
        )
        .height(Length::Fill)
        .align_y(Alignment::Center),
        container(widget::space::horizontal())
            .height(2)
            .width(Length::Fill)
            .style(move |_theme: &Theme| container::Style {
                background: active.then_some(Background::Color(accent)),
                ..container::Style::default()
            }),
    ];
    let id = task.id;
    let task_button = button(content)
        .width(Length::Fixed(TASK_BUTTON_WIDTH))
        .height(Length::Fill)
        .padding([0, 10])
        .on_press_maybe(interactive.then_some(Message::ActivateTask(id)))
        .style(bar_button_style(
            active,
            foreground,
            dragged,
            drop_target,
            Some(hover),
        ));
    mouse_area(task_button)
        .on_right_press(Message::OpenTaskMenu { window, task: id })
        .into()
}

/// Renders a pinned application: icon-only while idle, expanding into a
/// labelled running button when the app has windows on the active workspace.
#[allow(clippy::too_many_arguments)]
fn pinned_button(
    window: iced::window::Id,
    pin: &PinnedApp,
    tasks: &[&TaskInfo],
    icon: Option<&AppIcon>,
    foreground: Color,
    accent: Color,
    interactive: bool,
    dragged: bool,
    drop_target: bool,
    hover: f32,
) -> Element<'static, Message> {
    let app_id = pin.app_id.clone();
    let running = !tasks.is_empty();
    let active = tasks.iter().any(|task| task.active && !task.minimized);
    if !running {
        let content = container(app_icon_element(icon, foreground))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center);
        let button = button(content)
            .width(Length::Fixed(PINNED_BUTTON_WIDTH))
            .height(Length::Fill)
            .padding([0, 0])
            .on_press_maybe(interactive.then_some(Message::ActivatePinned(app_id.clone())))
            .style(bar_button_style(
                false,
                foreground,
                dragged,
                drop_target,
                Some(hover),
            ));
        return mouse_area(button)
            .on_right_press(Message::OpenPinnedMenu { window, app_id })
            .into();
    }
    let representative = tasks
        .iter()
        .find(|task| task.active && !task.minimized)
        .copied()
        .unwrap_or(tasks[0]);
    let all_minimized = tasks.iter().all(|task| task.minimized);
    let label_color = if all_minimized && !active {
        Color {
            a: 0.65,
            ..foreground
        }
    } else {
        foreground
    };
    let indicator = if active {
        accent
    } else {
        Color {
            a: 0.45,
            ..foreground
        }
    };
    let content = column![
        container(
            widget::row![
                app_icon_element(icon, foreground),
                text(task_label(representative)).size(12).color(label_color),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
        )
        .height(Length::Fill)
        .align_y(Alignment::Center),
        container(widget::space::horizontal())
            .height(2)
            .width(Length::Fill)
            .style(move |_theme: &Theme| container::Style {
                background: Some(Background::Color(indicator)),
                ..container::Style::default()
            }),
    ];
    let button = button(content)
        .width(Length::Fixed(TASK_BUTTON_WIDTH))
        .height(Length::Fill)
        .padding([0, 10])
        .on_press_maybe(interactive.then_some(Message::ActivatePinned(app_id.clone())))
        .style(bar_button_style(
            active,
            foreground,
            dragged,
            drop_target,
            Some(hover),
        ));
    mouse_area(button)
        .on_right_press(Message::OpenPinnedMenu { window, app_id })
        .into()
}

/// True when a pinned app and a running window belong to the same app.
fn pin_matches_task(pin: &PinnedApp, task: &TaskInfo) -> bool {
    let app_id = task.app_id.trim();
    if app_id.is_empty() {
        return false;
    }
    pin.matches(app_id)
        || pin
            .desktop_id
            .as_deref()
            .is_some_and(|id| id.eq_ignore_ascii_case(app_id))
}

fn pin_for_task<'a>(pinned: &'a PinnedStore, task: &TaskInfo) -> Option<&'a PinnedApp> {
    pinned.apps().iter().find(|pin| pin_matches_task(pin, task))
}

fn task_is_pinned(task: &TaskInfo, pinned: &PinnedStore) -> bool {
    pin_for_task(pinned, task).is_some()
}

/// Actions available in the task context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TaskMenuAction {
    Restore,
    Minimize,
    Maximize,
    Close,
}

impl TaskMenuAction {
    fn label(self) -> &'static str {
        match self {
            Self::Restore => "Восстановить",
            Self::Minimize => "Свернуть",
            Self::Maximize => "Развернуть",
            Self::Close => "Закрыть",
        }
    }

    fn icon(self) -> MenuIconKind {
        match self {
            Self::Restore => MenuIconKind::Restore,
            Self::Minimize => MenuIconKind::Minimize,
            Self::Maximize => MenuIconKind::Maximize,
            Self::Close => MenuIconKind::Close,
        }
    }

    fn message(self, task: u64) -> Message {
        match self {
            Self::Restore => Message::RestoreTask(task),
            Self::Minimize => Message::MinimizeTask(task),
            Self::Maximize => Message::MaximizeTask(task),
            Self::Close => Message::CloseTask(task),
        }
    }
}

/// Windows 10-style task menu entries for the current window state.
fn task_menu_actions(task: &TaskInfo) -> Vec<TaskMenuAction> {
    let mut actions = Vec::with_capacity(3);
    if task.minimized {
        actions.push(TaskMenuAction::Restore);
        if !task.maximized {
            actions.push(TaskMenuAction::Maximize);
        }
    } else {
        actions.push(TaskMenuAction::Minimize);
        if task.maximized {
            actions.push(TaskMenuAction::Restore);
        } else {
            actions.push(TaskMenuAction::Maximize);
        }
    }
    actions.push(TaskMenuAction::Close);
    actions
}

fn window_menu_items(task: &TaskInfo) -> Vec<MenuItem> {
    task_menu_actions(task)
        .into_iter()
        .map(|action| MenuItem {
            label: action.label(),
            icon: action.icon(),
            message: action.message(task.id),
        })
        .collect()
}

fn task_menu_height(action_count: usize) -> u32 {
    (TASK_MENU_PADDING * 2.0 + TASK_MENU_ITEM_HEIGHT * action_count as f32).round() as u32
}

fn task_menu_item(
    item: &MenuItem,
    foreground: Color,
    menu_background: Color,
    hover: f32,
) -> Element<'static, Message> {
    let hover = hover.clamp(0.0, 1.0);
    let icon = canvas(MenuIcon::new(item.icon, foreground, menu_background))
        .width(Length::Fixed(MENU_ICON_SIZE))
        .height(Length::Fixed(MENU_ICON_SIZE));
    let content = widget::row![
        container(icon)
            .width(Length::Fixed(18.0))
            .align_x(Alignment::Center),
        text(item.label).size(13).color(foreground),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    button(content)
        .width(Length::Fill)
        .height(Length::Fixed(TASK_MENU_ITEM_HEIGHT))
        .padding([0, 10])
        .on_press(item.message.clone())
        .style(move |_theme: &Theme, status| button::Style {
            background: match status {
                button::Status::Pressed => {
                    Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.18)))
                }
                button::Status::Hovered | button::Status::Active | button::Status::Disabled => {
                    (hover > 0.0).then_some(Background::Color(Color::from_rgba(
                        1.0,
                        1.0,
                        1.0,
                        0.10 * hover,
                    )))
                }
            },
            text_color: foreground,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 0.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        })
        .into()
}

fn task_on_active_workspace(
    task_id: u64,
    active_workspace: Option<u64>,
    task_workspaces: &HashMap<u64, u64>,
) -> bool {
    match (active_workspace, task_workspaces.get(&task_id)) {
        (Some(active), Some(workspace)) => *workspace == active,
        // Until both workspace and task snapshots arrive, keep all tasks
        // visible instead of hiding every window.
        _ => true,
    }
}

fn app_icon_element(icon: Option<&AppIcon>, foreground: Color) -> Element<'static, Message> {
    match icon {
        Some(AppIcon::Svg(path)) => svg(svg::Handle::from_path(path))
            .width(Length::Fixed(TASK_ICON_SIZE))
            .height(Length::Fixed(TASK_ICON_SIZE))
            .into(),
        Some(AppIcon::Png(path)) => image(image::Handle::from_path(path))
            .width(Length::Fixed(TASK_ICON_SIZE))
            .height(Length::Fixed(TASK_ICON_SIZE))
            .content_fit(iced::ContentFit::Contain)
            .into(),
        None => canvas(AppPlaceholder::new(foreground))
            .width(Length::Fixed(TASK_ICON_SIZE))
            .height(Length::Fixed(TASK_ICON_SIZE))
            .into(),
    }
}

/// Thin vertical rule separating the workspace pager from task buttons.
fn zone_divider() -> Element<'static, Message> {
    widget::row![
        widget::space::horizontal().width(8),
        container(widget::space::horizontal())
            .width(ZONE_DIVIDER_WIDTH - 16.0)
            .height(18)
            .style(|_theme: &Theme| container::Style {
                background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.18))),
                ..container::Style::default()
            }),
        widget::space::horizontal().width(8),
    ]
    .align_y(Alignment::Center)
    .height(Length::Fill)
    .into()
}

fn status_pill<'a>(
    icon: Element<'a, Message>,
    label: Option<String>,
    label_width: f32,
    foreground: Color,
) -> Element<'a, Message> {
    let mut content = widget::row![icon].spacing(5).align_y(Alignment::Center);
    if let Some(label) = label {
        content = content.push(
            container(text(label).size(12).color(foreground))
                .width(Length::Fixed(label_width))
                .align_x(Alignment::Start),
        );
    }
    container(content)
        .padding([0, 4])
        .height(Length::Fill)
        .align_y(Alignment::Center)
        .into()
}

fn status_icon(kind: IconKind, color: Color, background: Color) -> Element<'static, Message> {
    canvas(StatusIcon::new(kind, color, background))
        .width(Length::Fixed(ICON_SIZE))
        .height(Length::Fixed(ICON_SIZE))
        .into()
}

fn media_button(
    media: &MediaInfo,
    foreground: Color,
    accent: Color,
    background: Color,
) -> Element<'static, Message> {
    let label = mpris::truncate(&media.label(), MEDIA_LABEL_MAX_CHARS);
    let (icon_color, text_color) = if media.playing {
        (accent, foreground)
    } else {
        (
            Color {
                a: foreground.a * 0.55,
                ..foreground
            },
            Color {
                a: foreground.a * 0.65,
                ..foreground
            },
        )
    };
    let content = container(
        widget::row![
            status_icon(IconKind::Media, icon_color, background),
            container(text(label).size(12).color(text_color))
                .width(Length::Fixed(MEDIA_LABEL_WIDTH))
                .align_x(Alignment::Start),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([0, 4])
    .height(Length::Fill)
    .align_y(Alignment::Center);

    button(content)
        .padding(0)
        .height(Length::Fill)
        .on_press(Message::ToggleMedia)
        .style(bar_button_style(false, foreground, false, false, None))
        .into()
}

fn workspace_label(workspace: &WorkspaceInfo, index: usize) -> String {
    let name_chars = workspace.name.chars().count();
    if (1..=WORKSPACE_LABEL_MAX_CHARS).contains(&name_chars) {
        workspace.name.clone()
    } else {
        // Default labwc names are localized and long ("Workspace 1",
        // "Рабочее пространство 1"); show the position instead.
        (index + 1).to_string()
    }
}

fn task_label(task: &TaskInfo) -> String {
    let raw = if !task.title.is_empty() {
        task.title.as_str()
    } else if !task.app_id.is_empty() {
        task.app_id.as_str()
    } else {
        "window"
    };
    let mut chars = raw.chars();
    let prefix: String = chars.by_ref().take(TASK_LABEL_MAX_CHARS).collect();
    if chars.next().is_some() {
        let mut shortened: String = prefix
            .chars()
            .take(TASK_LABEL_MAX_CHARS.saturating_sub(1))
            .collect();
        shortened.push('…');
        shortened
    } else {
        prefix
    }
}

/// Anchor for the configured panel edge.
#[must_use]
pub fn anchor_for(position: PanelPosition) -> Anchor {
    match position {
        PanelPosition::Top => Anchor::Top | Anchor::Left | Anchor::Right,
        PanelPosition::Bottom => Anchor::Bottom | Anchor::Left | Anchor::Right,
    }
}

/// Converts a config color into an iced color.
#[must_use]
pub fn to_color(rgb: Rgb) -> Color {
    Color::from_rgb8(rgb.r, rgb.g, rgb.b)
}

fn window_event(
    event: iced::Event,
    _status: iced::event::Status,
    window: iced::window::Id,
) -> Option<Message> {
    match event {
        iced::Event::Window(iced::window::Event::Opened { .. }) => {
            Some(Message::WindowOpened(window))
        }
        iced::Event::Window(iced::window::Event::Closed) => Some(Message::WindowClosed(window)),
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            Some(Message::CursorMoved { window, position })
        }
        iced::Event::Mouse(iced::mouse::Event::CursorLeft) => Some(Message::CursorLeft { window }),
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(button)) => {
            Some(Message::PanelPointerPressed {
                window,
                left: matches!(button, iced::mouse::Button::Left),
            })
        }
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => {
            Some(Message::PointerReleased { window })
        }
        _ => None,
    }
}

fn clock_stream() -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::stream::unfold;

    unfold((), |()| async {
        let deadline = clock::next_deadline(&Local::now());
        smol::Timer::at(deadline).await;
        Some((Message::Tick, ()))
    })
}

fn format_date(now: &DateTime<Local>, format: &str) -> Option<String> {
    if format.is_empty() {
        None
    } else {
        Some(clock::format_with_fallback(
            now,
            format,
            clock::DEFAULT_DATE_FORMAT,
        ))
    }
}

fn config_stream(path: &Path) -> iced::futures::stream::BoxStream<'static, Message> {
    use iced::futures::StreamExt;

    watch::watch_config(path.to_path_buf())
        .map(|()| Message::ConfigChanged)
        .boxed()
}

fn pinned_stream(path: &Path) -> iced::futures::stream::BoxStream<'static, Message> {
    use iced::futures::StreamExt;

    watch::watch_config(path.to_path_buf())
        .map(|()| Message::PinnedChanged)
        .boxed()
}

fn signal_stream() -> iced::futures::stream::BoxStream<'static, Message> {
    use iced::futures::StreamExt;

    watch::reload_signals()
        .map(|()| Message::ConfigChanged)
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchors_match_panel_position() {
        assert_eq!(
            anchor_for(PanelPosition::Bottom),
            Anchor::Bottom | Anchor::Left | Anchor::Right
        );
        assert_eq!(
            anchor_for(PanelPosition::Top),
            Anchor::Top | Anchor::Left | Anchor::Right
        );
    }

    #[test]
    fn converts_rgb_to_iced_color() {
        let color = to_color(Rgb::new(0x20, 0x20, 0x20));
        assert_eq!(color, Color::from_rgb8(0x20, 0x20, 0x20));
    }

    #[test]
    fn empty_date_format_hides_date() {
        let now = Local::now();
        assert!(format_date(&now, "").is_none());
        assert!(format_date(&now, "%d.%m.%Y").is_some());
    }

    #[test]
    fn task_label_falls_back_and_truncates() {
        let idle = TaskInfo {
            id: 1,
            title: String::new(),
            app_id: "qterminal".to_string(),
            active: false,
            minimized: false,
            maximized: false,
            fullscreen: false,
        };
        assert_eq!(task_label(&idle), "qterminal");

        let long = TaskInfo {
            title: "a very long window title that does not fit".to_string(),
            ..idle
        };
        let label = task_label(&long);
        assert_eq!(label.chars().count(), TASK_LABEL_MAX_CHARS);
        assert!(label.ends_with('…'));
    }

    #[test]
    fn workspace_label_falls_back_and_truncates() {
        let unnamed = WorkspaceInfo {
            id: 7,
            name: String::new(),
            active: false,
            urgent: false,
            hidden: false,
        };
        assert_eq!(workspace_label(&unnamed, 0), "1");
        assert_eq!(workspace_label(&unnamed, 9), "10");

        let short = WorkspaceInfo {
            name: "web".to_string(),
            ..unnamed
        };
        assert_eq!(workspace_label(&short, 0), "web");

        let long = WorkspaceInfo {
            name: "Рабочее пространство 1".to_string(),
            ..unnamed
        };
        assert_eq!(workspace_label(&long, 2), "3");
    }

    fn task(id: u64) -> TaskInfo {
        TaskInfo {
            id,
            title: "window".to_string(),
            app_id: "app".to_string(),
            active: false,
            minimized: false,
            maximized: false,
            fullscreen: false,
        }
    }

    #[test]
    fn task_menu_actions_follow_window_state() {
        let normal = task(1);
        assert_eq!(
            task_menu_actions(&normal),
            vec![
                TaskMenuAction::Minimize,
                TaskMenuAction::Maximize,
                TaskMenuAction::Close
            ]
        );

        let maximized = TaskInfo {
            maximized: true,
            ..normal.clone()
        };
        assert_eq!(
            task_menu_actions(&maximized),
            vec![
                TaskMenuAction::Minimize,
                TaskMenuAction::Restore,
                TaskMenuAction::Close
            ]
        );

        let minimized = TaskInfo {
            minimized: true,
            ..normal
        };
        assert_eq!(
            task_menu_actions(&minimized),
            vec![
                TaskMenuAction::Restore,
                TaskMenuAction::Maximize,
                TaskMenuAction::Close
            ]
        );

        let minimized_maximized = TaskInfo {
            minimized: true,
            maximized: true,
            ..minimized
        };
        assert_eq!(
            task_menu_actions(&minimized_maximized),
            vec![TaskMenuAction::Restore, TaskMenuAction::Close]
        );
    }

    #[test]
    fn filters_tasks_by_active_workspace() {
        let mut assignments = HashMap::new();
        assignments.insert(1, 10);
        assignments.insert(2, 20);

        assert!(task_on_active_workspace(1, Some(10), &assignments));
        assert!(!task_on_active_workspace(2, Some(10), &assignments));
        assert!(task_on_active_workspace(2, Some(20), &assignments));
        // Missing workspace or unassigned task: show rather than hide all.
        assert!(task_on_active_workspace(2, None, &assignments));
        assert!(task_on_active_workspace(3, Some(10), &assignments));
    }

    #[test]
    fn task_menu_height_covers_all_items() {
        assert_eq!(
            task_menu_height(3),
            (TASK_MENU_PADDING * 2.0 + TASK_MENU_ITEM_HEIGHT * 3.0) as u32
        );
    }

    #[test]
    fn pinned_app_matches_task_by_app_id_or_desktop_id() {
        let pin = PinnedApp::new(
            "qterminal",
            Some("qterminal".to_string()),
            Some("QTerminal".to_string()),
        )
        .expect("valid pin");
        let mut running = task(1);
        assert!(!pin_matches_task(&pin, &running));
        running.app_id = "QTerminal".to_string();
        assert!(pin_matches_task(&pin, &running));

        let by_desktop_id =
            PinnedApp::new("org.example.Terminal", Some("qterminal".to_string()), None)
                .expect("valid pin");
        running.app_id = "qterminal".to_string();
        assert!(pin_matches_task(&by_desktop_id, &running));

        running.app_id = String::new();
        assert!(!pin_matches_task(&by_desktop_id, &running));
    }

    #[test]
    fn dragged_items_only_drop_within_their_own_group() {
        assert_eq!(
            drag_group(&DragItem::Pinned("app".into())),
            DragGroup::Pinned
        );
        assert_eq!(drag_group(&DragItem::Task(7)), DragGroup::Task);

        let pinned_slot = PanelSlot {
            group: DragGroup::Pinned,
            index: 0,
            x: 0.0,
            width: 48.0,
            item: DragItem::Pinned("other".into()),
        };
        let task_slot = PanelSlot {
            group: DragGroup::Task,
            index: 0,
            x: 48.0,
            width: 200.0,
            item: DragItem::Task(8),
        };
        assert_ne!(drag_group(&DragItem::Pinned("app".into())), task_slot.group);
        assert_eq!(
            drag_group(&DragItem::Pinned("app".into())),
            pinned_slot.group
        );
    }

    #[test]
    fn reorder_task_ids_moves_and_clamps() {
        let mut ids = vec![1, 2, 3];
        assert!(reorder_task_ids(&mut ids, 1, 2));
        assert_eq!(ids, [2, 3, 1]);
        assert!(reorder_task_ids(&mut ids, 3, 0));
        assert_eq!(ids, [3, 2, 1]);
        assert!(!reorder_task_ids(&mut ids, 3, 0));
        assert!(!reorder_task_ids(&mut ids, 99, 1));
        assert!(reorder_task_ids(&mut ids, 3, 99));
        assert_eq!(ids, [2, 1, 3]);
    }
}
