//! Workspace pager backed by `ext-workspace-v1`.
//!
//! Like the task list, the pager runs on its own Wayland connection in a
//! background thread so a missing or misbehaving protocol never affects the
//! panel's layer-shell connection.

use std::error::Error;

use calloop::EventLoop;
use calloop::channel::{Channel, Event as ChannelEvent, Sender, channel};
use calloop_wayland_source::WaylandSource;
use smol::channel::{Receiver, Sender as EventSender, unbounded};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use wayland_protocols::ext::workspace::v1::client::ext_workspace_group_handle_v1::{
    self, ExtWorkspaceGroupHandleV1,
};
use wayland_protocols::ext::workspace::v1::client::ext_workspace_handle_v1::{
    self, ExtWorkspaceHandleV1,
};
use wayland_protocols::ext::workspace::v1::client::ext_workspace_manager_v1::{
    self, ExtWorkspaceManagerV1,
};

/// A workspace as shown in the panel pager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceInfo {
    /// Stable client-side id, used to activate the workspace.
    pub id: u64,
    /// Workspace name reported by the compositor (may be empty).
    pub name: String,
    /// True when the workspace is currently active.
    pub active: bool,
    /// True when the workspace requests attention.
    pub urgent: bool,
    /// True when the workspace is not visible on any output.
    pub hidden: bool,
}

/// Commands sent from the UI to the workspace thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Switch to the workspace with the given stable id.
    Activate(u64),
}

/// Handle to the background workspace thread.
pub struct WorkspacesHandle {
    commands: Sender<Command>,
    events: Receiver<Vec<WorkspaceInfo>>,
    id: u64,
}

impl WorkspacesHandle {
    /// Starts the workspace thread. The thread exits when the panel exits.
    #[must_use]
    pub fn spawn() -> Self {
        let (commands, command_channel) = channel();
        let (event_tx, event_rx) = unbounded();
        let id = unique_id();
        let spawn_result = std::thread::Builder::new()
            .name("lumen-workspaces".to_string())
            .spawn(move || {
                if let Err(err) = run(command_channel, event_tx.clone()) {
                    eprintln!("[lumen-panel] workspaces unavailable: {err}");
                    let _ = event_tx.try_send(Vec::new());
                }
            });
        if let Err(err) = spawn_result {
            eprintln!("[lumen-panel] failed to start workspace thread: {err}");
        }
        Self {
            commands,
            events: event_rx,
            id,
        }
    }

    /// Sends a command to the workspace thread.
    pub fn send(&self, command: Command) {
        if self.commands.send(command).is_err() {
            eprintln!("[lumen-panel] workspace thread is not running");
        }
    }

    /// Receiver of workspace snapshots (cloned into the subscription).
    #[must_use]
    pub fn events(&self) -> &Receiver<Vec<WorkspaceInfo>> {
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

struct Workspace {
    handle: ExtWorkspaceHandleV1,
    info: WorkspaceInfo,
    coordinates: Vec<u32>,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct States {
    active: bool,
    urgent: bool,
    hidden: bool,
}

fn parse_states(state: u32) -> States {
    States {
        active: state & 1 != 0,
        urgent: state & 2 != 0,
        hidden: state & 4 != 0,
    }
}

fn parse_coordinates(bytes: &[u8]) -> Vec<u32> {
    bytes
        .chunks_exact(4)
        .map(|chunk| u32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

struct WaylandState {
    manager: ExtWorkspaceManagerV1,
    connection: Connection,
    events: EventSender<Vec<WorkspaceInfo>>,
    workspaces: Vec<Workspace>,
    next_id: u64,
    finished: bool,
}

impl WaylandState {
    fn snapshot(&self) -> Vec<WorkspaceInfo> {
        let mut ordered: Vec<&Workspace> = self.workspaces.iter().collect();
        ordered.sort_by(|a, b| {
            a.coordinates
                .cmp(&b.coordinates)
                .then_with(|| a.info.id.cmp(&b.info.id))
        });
        ordered.iter().map(|ws| ws.info.clone()).collect()
    }

    fn emit(&self) {
        let _ = self.events.try_send(self.snapshot());
    }

    fn workspace_by_protocol_id(&mut self, id: u32) -> Option<&mut Workspace> {
        self.workspaces
            .iter_mut()
            .find(|ws| ws.handle.id().protocol_id() == id)
    }

    fn handle_command(&mut self, command: Command) {
        match command {
            Command::Activate(id) => {
                if let Some(workspace) = self.workspaces.iter().find(|ws| ws.info.id == id) {
                    workspace.handle.activate();
                    self.manager.commit();
                    let _ = self.connection.flush();
                }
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

impl Dispatch<ExtWorkspaceManagerV1, ()> for WaylandState {
    fn event(
        state: &mut Self,
        _proxy: &ExtWorkspaceManagerV1,
        event: ext_workspace_manager_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            ext_workspace_manager_v1::Event::Workspace { workspace } => {
                let id = state.next_id;
                state.next_id += 1;
                state.workspaces.push(Workspace {
                    handle: workspace,
                    info: WorkspaceInfo {
                        id,
                        name: String::new(),
                        active: false,
                        urgent: false,
                        hidden: false,
                    },
                    coordinates: Vec::new(),
                });
            }
            ext_workspace_manager_v1::Event::WorkspaceGroup { workspace_group } => {
                workspace_group.destroy();
            }
            ext_workspace_manager_v1::Event::Done => {
                state.emit();
                state.manager.commit();
            }
            ext_workspace_manager_v1::Event::Finished => {
                state.finished = true;
                state.workspaces.clear();
                state.emit();
            }
            _ => {}
        }
    }

    event_created_child!(WaylandState, ExtWorkspaceManagerV1, [
        ext_workspace_manager_v1::EVT_WORKSPACE_OPCODE => (ExtWorkspaceHandleV1, ()),
        ext_workspace_manager_v1::EVT_WORKSPACE_GROUP_OPCODE => (ExtWorkspaceGroupHandleV1, ())
    ]);
}

impl Dispatch<ExtWorkspaceGroupHandleV1, ()> for WaylandState {
    fn event(
        _state: &mut Self,
        _proxy: &ExtWorkspaceGroupHandleV1,
        _event: ext_workspace_group_handle_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtWorkspaceHandleV1, ()> for WaylandState {
    fn event(
        state: &mut Self,
        handle: &ExtWorkspaceHandleV1,
        event: ext_workspace_handle_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        let protocol_id = handle.id().protocol_id();
        match event {
            ext_workspace_handle_v1::Event::Id { .. } => {}
            ext_workspace_handle_v1::Event::Name { name } => {
                if let Some(ws) = state.workspace_by_protocol_id(protocol_id) {
                    ws.info.name = name;
                }
            }
            ext_workspace_handle_v1::Event::Coordinates { coordinates } => {
                let coordinates = parse_coordinates(&coordinates);
                if let Some(ws) = state.workspace_by_protocol_id(protocol_id) {
                    ws.coordinates = coordinates;
                }
            }
            ext_workspace_handle_v1::Event::State { state: raw } => {
                let states = parse_states(raw.into());
                if let Some(ws) = state.workspace_by_protocol_id(protocol_id) {
                    ws.info.active = states.active;
                    ws.info.urgent = states.urgent;
                    ws.info.hidden = states.hidden;
                }
            }
            ext_workspace_handle_v1::Event::Removed => {
                state
                    .workspaces
                    .retain(|ws| ws.handle.id().protocol_id() != protocol_id);
                handle.destroy();
            }
            _ => {}
        }
    }
}

fn run(
    commands: Channel<Command>,
    events: EventSender<Vec<WorkspaceInfo>>,
) -> Result<(), Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init::<WaylandState>(&connection)?;
    let qh = queue.handle();

    let manager: ExtWorkspaceManagerV1 = globals.bind(&qh, 1..=1, ())?;

    let mut state = WaylandState {
        manager: manager.clone(),
        connection: connection.clone(),
        events,
        workspaces: Vec::new(),
        next_id: 1,
        finished: false,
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

    while !state.finished {
        event_loop.dispatch(None, &mut state)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_workspace_states() {
        assert_eq!(
            parse_states(1),
            States {
                active: true,
                urgent: false,
                hidden: false,
            }
        );
        let states = parse_states(2 | 4);
        assert!(states.urgent);
        assert!(states.hidden);
        assert!(!states.active);
    }

    #[test]
    fn parses_coordinates_and_ignores_tail() {
        let mut bytes = Vec::new();
        for value in [3u32, 7u32] {
            bytes.extend_from_slice(&value.to_ne_bytes());
        }
        bytes.push(9);
        assert_eq!(parse_coordinates(&bytes), vec![3, 7]);
        assert!(parse_coordinates(&[]).is_empty());
    }
}
