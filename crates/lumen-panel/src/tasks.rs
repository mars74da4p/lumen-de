//! Task list backed by `wlr-foreign-toplevel-management`.
//!
//! A dedicated Wayland connection runs in a background thread: the panel's
//! layer-shell connection stays owned by `iced_layershell`, and a lost
//! compositor or missing protocol only disables the task list.

use std::error::Error;

use calloop::EventLoop;
use calloop::channel::{Channel, Event as ChannelEvent, Sender, channel};
use calloop_wayland_source::WaylandSource;
use smol::channel::{Receiver, Sender as EventSender, unbounded};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::{
    self as toplevel_handle, ZwlrForeignToplevelHandleV1,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::{
    self as toplevel_manager, ZwlrForeignToplevelManagerV1,
};

/// A visible toplevel window as shown in the task list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskInfo {
    /// Stable id assigned for the lifetime of the toplevel handle.
    pub id: u64,
    /// Window title (may be empty).
    pub title: String,
    /// Application id reported by the compositor.
    pub app_id: String,
    /// True when the toplevel is activated.
    pub active: bool,
    /// True when the toplevel is minimized.
    pub minimized: bool,
    /// True when the toplevel is maximized.
    pub maximized: bool,
    /// True when the toplevel is fullscreen.
    pub fullscreen: bool,
}

/// Commands sent from the UI to the Wayland task-list thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Activate a task, or minimize it if it is already active.
    Activate(u64),
    /// Activate one task of a grouped app, or minimize the whole group when
    /// one of its windows is already active.
    ActivateGroup(Vec<u64>),
    /// Minimize all visible windows, or restore the windows hidden by the
    /// previous show-desktop action.
    ToggleShowDesktop,
    /// Minimize a single task.
    Minimize(u64),
    /// Maximize a task (restoring it first if it is minimized).
    Maximize(u64),
    /// Restore a maximized task to its normal size.
    Unmaximize(u64),
    /// Ask the task's window to close.
    Close(u64),
}

/// Handle to the background task-list thread.
pub struct TasksHandle {
    commands: Sender<Command>,
    events: Receiver<Vec<TaskInfo>>,
    id: u64,
}

impl TasksHandle {
    /// Starts the task-list thread. The thread exits when the panel exits.
    #[must_use]
    pub fn spawn() -> Self {
        let (commands, command_channel) = channel();
        let (event_tx, event_rx) = unbounded();
        let id = unique_id();
        let spawn_result = std::thread::Builder::new()
            .name("lumen-tasks".to_string())
            .spawn(move || {
                if let Err(err) = run(command_channel, event_tx.clone()) {
                    eprintln!("[lumen-panel] task list unavailable: {err}");
                    let _ = event_tx.try_send(Vec::new());
                }
            });
        if let Err(err) = spawn_result {
            eprintln!("[lumen-panel] failed to start task list thread: {err}");
        }
        Self {
            commands,
            events: event_rx,
            id,
        }
    }

    /// Sends a command to the task-list thread.
    pub fn send(&self, command: Command) {
        if self.commands.send(command).is_err() {
            eprintln!("[lumen-panel] task list thread is not running");
        }
    }

    /// Receiver of task-list snapshots (cloned into the subscription).
    #[must_use]
    pub fn events(&self) -> &Receiver<Vec<TaskInfo>> {
        &self.events
    }

    /// Stable id used as a subscription key.
    #[must_use]
    pub fn id(&self) -> u64 {
        self.id
    }
}

fn unique_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

struct Task {
    handle: ZwlrForeignToplevelHandleV1,
    info: TaskInfo,
}

struct WaylandState {
    connection: Connection,
    events: EventSender<Vec<TaskInfo>>,
    tasks: Vec<Task>,
    seat: Option<WlSeat>,
    next_id: u64,
    /// Tasks hidden by the last show-desktop action, restored by the next one.
    show_desktop_saved: Vec<u64>,
}

impl WaylandState {
    fn snapshot(&self) -> Vec<TaskInfo> {
        self.tasks.iter().map(|task| task.info.clone()).collect()
    }

    fn emit(&self) {
        let _ = self.events.try_send(self.snapshot());
    }

    fn task_mut(&mut self, handle: &ZwlrForeignToplevelHandleV1) -> Option<&mut TaskInfo> {
        let id = handle.id();
        self.tasks
            .iter_mut()
            .find(|task| task.handle.id() == id)
            .map(|task| &mut task.info)
    }

    fn handle_command(&mut self, command: Command) {
        match command {
            Command::Activate(id) => {
                // Picking a window leaves show-desktop mode; the next click on
                // the strip minimizes whatever is currently visible.
                self.show_desktop_saved.clear();
                let Some(task) = self.tasks.iter().find(|task| task.info.id == id) else {
                    return;
                };
                if task.info.active && !task.info.minimized {
                    task.handle.set_minimized();
                } else {
                    if task.info.minimized {
                        task.handle.unset_minimized();
                    }
                    if let Some(seat) = &self.seat {
                        task.handle.activate(seat);
                    }
                }
                let _ = self.connection.flush();
            }
            Command::ActivateGroup(ids) => {
                self.show_desktop_saved.clear();
                let group: Vec<&Task> = self
                    .tasks
                    .iter()
                    .filter(|task| ids.contains(&task.info.id))
                    .collect();
                if group.is_empty() {
                    return;
                }
                if group
                    .iter()
                    .any(|task| task.info.active && !task.info.minimized)
                {
                    for task in &group {
                        if !task.info.minimized {
                            task.handle.set_minimized();
                        }
                    }
                } else {
                    let target = group
                        .iter()
                        .find(|task| !task.info.minimized)
                        .or_else(|| group.first());
                    if let Some(task) = target {
                        if task.info.minimized {
                            task.handle.unset_minimized();
                        }
                        if let Some(seat) = &self.seat {
                            task.handle.activate(seat);
                        }
                    }
                }
                let _ = self.connection.flush();
            }
            Command::Minimize(id) => {
                if let Some(task) = self.tasks.iter().find(|task| task.info.id == id) {
                    task.handle.set_minimized();
                    let _ = self.connection.flush();
                }
            }
            Command::Maximize(id) => {
                if let Some(task) = self.tasks.iter().find(|task| task.info.id == id) {
                    if task.info.minimized {
                        task.handle.unset_minimized();
                    }
                    task.handle.set_maximized();
                    if let Some(seat) = &self.seat {
                        task.handle.activate(seat);
                    }
                    let _ = self.connection.flush();
                }
            }
            Command::Unmaximize(id) => {
                if let Some(task) = self.tasks.iter().find(|task| task.info.id == id) {
                    task.handle.unset_maximized();
                    if let Some(seat) = &self.seat {
                        task.handle.activate(seat);
                    }
                    let _ = self.connection.flush();
                }
            }
            Command::Close(id) => {
                if let Some(task) = self.tasks.iter().find(|task| task.info.id == id) {
                    self.show_desktop_saved.retain(|saved| *saved != id);
                    task.handle.close();
                    let _ = self.connection.flush();
                }
            }
            Command::ToggleShowDesktop => {
                if self.show_desktop_saved.is_empty() {
                    let mut saved = Vec::new();
                    for task in &self.tasks {
                        if !task.info.minimized {
                            task.handle.set_minimized();
                            saved.push(task.info.id);
                        }
                    }
                    self.show_desktop_saved = saved;
                } else {
                    let saved = std::mem::take(&mut self.show_desktop_saved);
                    for task in &self.tasks {
                        if saved.contains(&task.info.id) {
                            task.handle.unset_minimized();
                        }
                    }
                }
                let _ = self.connection.flush();
            }
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for WaylandState {
    fn event(
        _state: &mut Self,
        _proxy: &WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for WaylandState {
    fn event(
        _state: &mut Self,
        _proxy: &WlSeat,
        _event: <WlSeat as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for WaylandState {
    fn event(
        state: &mut Self,
        _proxy: &ZwlrForeignToplevelManagerV1,
        event: toplevel_manager::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            toplevel_manager::Event::Toplevel { toplevel } => {
                let id = state.next_id;
                state.next_id += 1;
                state.tasks.push(Task {
                    handle: toplevel,
                    info: TaskInfo {
                        id,
                        title: String::new(),
                        app_id: String::new(),
                        active: false,
                        minimized: false,
                        maximized: false,
                        fullscreen: false,
                    },
                });
            }
            toplevel_manager::Event::Finished => {
                state.tasks.clear();
                state.show_desktop_saved.clear();
                state.emit();
            }
            _ => {}
        }
    }

    event_created_child!(WaylandState, ZwlrForeignToplevelManagerV1, [
        toplevel_manager::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ())
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for WaylandState {
    fn event(
        state: &mut Self,
        handle: &ZwlrForeignToplevelHandleV1,
        event: toplevel_handle::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            toplevel_handle::Event::Title { title } => {
                if let Some(task) = state.task_mut(handle) {
                    task.title = title;
                }
            }
            toplevel_handle::Event::AppId { app_id } => {
                if let Some(task) = state.task_mut(handle) {
                    task.app_id = app_id;
                }
            }
            toplevel_handle::Event::State { state: raw } => {
                let states = parse_states(&raw);
                if let Some(task) = state.task_mut(handle) {
                    task.maximized = states.maximized;
                    task.minimized = states.minimized;
                    task.active = states.active;
                    task.fullscreen = states.fullscreen;
                }
            }
            toplevel_handle::Event::Done => {
                state.emit();
            }
            toplevel_handle::Event::Closed => {
                let handle_id = handle.id();
                let saved_id = state
                    .tasks
                    .iter()
                    .find(|task| task.handle.id() == handle_id)
                    .map(|task| task.info.id);
                state.tasks.retain(|task| task.handle.id() != handle_id);
                if let Some(saved_id) = saved_id {
                    state.show_desktop_saved.retain(|id| *id != saved_id);
                }
                handle.destroy();
                state.emit();
            }
            _ => {}
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct States {
    maximized: bool,
    minimized: bool,
    active: bool,
    fullscreen: bool,
}

fn parse_states(bytes: &[u8]) -> States {
    let mut states = States::default();
    for chunk in bytes.chunks_exact(4) {
        let value = u32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        match value {
            0 => states.maximized = true,
            1 => states.minimized = true,
            2 => states.active = true,
            3 => states.fullscreen = true,
            _ => {}
        }
    }
    states
}

fn run(
    commands: Channel<Command>,
    events: EventSender<Vec<TaskInfo>>,
) -> Result<(), Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init::<WaylandState>(&connection)?;
    let qh = queue.handle();

    let manager: ZwlrForeignToplevelManagerV1 = globals.bind(&qh, 1..=3, ())?;
    let seat: Option<WlSeat> = globals.bind(&qh, 1..=9, ()).ok();

    let mut state = WaylandState {
        connection: connection.clone(),
        events,
        tasks: Vec::new(),
        seat,
        next_id: 1,
        show_desktop_saved: Vec::new(),
    };

    let mut event_loop: EventLoop<WaylandState> = EventLoop::try_new()?;
    event_loop
        .handle()
        .insert_source(commands, |event, _, state| {
            if let ChannelEvent::Msg(command) = event {
                state.handle_command(command);
            }
        })?;
    WaylandSource::new(connection, queue).insert(event_loop.handle())?;

    // Initial snapshot and roundtrip so existing toplevels appear right away.
    let _ = manager;
    event_loop.dispatch(None, &mut state)?;
    state.emit();
    loop {
        event_loop.dispatch(None, &mut state)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_toplevel_state_bitfield() {
        let bytes = [
            0, 0, 0, 0, // maximized
            2, 0, 0, 0, // active
            9, 0, 0, 0, // unknown state is ignored
        ];
        let states = parse_states(&bytes);
        assert_eq!(
            states,
            States {
                maximized: true,
                minimized: false,
                active: true,
                fullscreen: false,
            }
        );
    }

    #[test]
    fn ignores_incomplete_state_bytes() {
        assert_eq!(parse_states(&[1, 0, 0]), States::default());
        assert_eq!(parse_states(&[]), States::default());
    }
}
