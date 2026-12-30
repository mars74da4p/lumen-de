//! Panel application state, update logic and view.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;
use std::sync::Once;
use std::time::Instant;

use chrono::{DateTime, Local};
use iced::widget::{button, canvas, column, container, image, svg, text};
use iced::{
    Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Subscription, Task,
    Theme, widget,
};
use iced_layershell::reexport::Anchor;
use iced_layershell::to_layer_message;
use lumen_config::{Config, PanelPosition, Rgb};

use crate::app_icons::{self, AppIcon};
use crate::clock;
use crate::icons::{AppPlaceholder, ICON_SIZE, IconKind, StatusIcon};
use crate::logo::{LumenMark, MARK_SIZE};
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
    /// The workspace list changed.
    WorkspacesUpdated(Vec<WorkspaceInfo>),
    /// A workspace button was clicked.
    ActivateWorkspace(u64),
    /// The show-desktop strip at the right edge was clicked.
    ToggleShowDesktop,
    /// A system status source reported a new snapshot.
    StatusUpdated(StatusUpdate),
}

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
    workspaces_handle: WorkspacesHandle,
    workspaces: Vec<WorkspaceInfo>,
    status_handle: StatusHandle,
    battery: Option<BatteryInfo>,
    network: Option<NetworkInfo>,
    volume: Option<VolumeInfo>,
    app_icons: HashMap<String, Option<AppIcon>>,
}

impl Panel {
    /// Creates the panel state from a loaded config.
    #[must_use]
    pub fn new(config: Config, config_path: PathBuf, started: Instant) -> Self {
        let now = Local::now();
        let clock_text = clock::format_time(&now, &config.panel.clock.format);
        let date_text = format_date(&now, &config.panel.clock.date_format);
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
            workspaces_handle: WorkspacesHandle::spawn(),
            workspaces: Vec::new(),
            status_handle: StatusHandle::spawn(),
            battery: None,
            network: None,
            volume: None,
            app_icons: HashMap::new(),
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
            Message::Launch => {
                match ProcessCommand::new("lumen-launcher").spawn() {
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
                if !self.windows.contains(&id) {
                    self.windows.push(id);
                }
                Task::none()
            }
            Message::WindowClosed(id) => {
                self.windows.retain(|known| *known != id);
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
                Task::none()
            }
            Message::ActivateTask(id) => {
                self.tasks_handle.send(TaskCommand::Activate(id));
                Task::none()
            }
            Message::WorkspacesUpdated(workspaces) => {
                self.workspaces = workspaces;
                Task::none()
            }
            Message::ActivateWorkspace(id) => {
                self.workspaces_handle.send(WorkspaceCommand::Activate(id));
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
            _ => Task::none(),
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

    /// Renders the panel for `window`.
    pub fn view(&self, _window: iced::window::Id) -> Element<'_, Message> {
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
            &panel.widgets.left,
            foreground,
            accent,
            background,
            Alignment::Start,
        );
        let center = self.zone(
            &panel.widgets.center,
            foreground,
            accent,
            background,
            Alignment::Center,
        );
        let right = self.zone(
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
        let show_desktop = show_desktop_button(background, foreground);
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
                "launcher" => row = row.push(start_button(accent, foreground)),
                "workspaces" => {
                    for (index, workspace) in self.workspaces.iter().enumerate() {
                        rendered_workspaces = true;
                        row = row.push(workspace_button(workspace, index, foreground, accent));
                    }
                }
                "tasks" => {
                    if rendered_workspaces && !self.tasks.is_empty() {
                        row = row.push(zone_divider());
                    }
                    for task in &self.tasks {
                        let icon = self
                            .app_icons
                            .get(&task.app_id)
                            .and_then(|icon| icon.as_ref());
                        row = row.push(task_button(task, icon, foreground, accent));
                    }
                }
                "clock" => row = row.push(self.clock_widget(foreground, clock_align)),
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
        Subscription::batch([
            Subscription::run(clock_stream),
            Subscription::run_with(self.config_path.clone(), |path: &PathBuf| {
                config_stream(path)
            }),
            Subscription::run(signal_stream),
            Subscription::run_with(tasks_key, |key| tasks_stream(key.events.clone())),
            Subscription::run_with(workspaces_key, |key| workspaces_stream(key.events.clone())),
            Subscription::run_with(status_key, |key| status_stream(key.events.clone())),
            iced::event::listen_with(window_event),
        ])
    }
}

/// Width of a task button in the panel, in logical pixels.
const TASK_BUTTON_WIDTH: f32 = 200.0;
const TASK_LABEL_MAX_CHARS: usize = 20;
const TASK_ICON_SIZE: f32 = 16.0;
/// Width of the show-desktop strip at the far right of the panel.
const SHOW_DESKTOP_WIDTH: f32 = 24.0;
const WORKSPACE_BUTTON_WIDTH: f32 = 28.0;
const WORKSPACE_LABEL_MAX_CHARS: usize = 3;
/// Fixed width of the battery percentage slot (fits `100%`), so the tray
/// icons do not shift when the charge crosses 99/100%.
const BATTERY_LABEL_WIDTH: f32 = 32.0;
/// Fixed width of the volume percentage slot (fits `99%`), so the tray
/// icons do not shift when the volume changes digit count.
const VOLUME_LABEL_WIDTH: f32 = 25.0;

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

fn start_button(accent: Color, foreground: Color) -> Element<'static, Message> {
    let mark = canvas(LumenMark::new(accent))
        .width(Length::Fixed(MARK_SIZE))
        .height(Length::Fixed(MARK_SIZE));
    let start_logo = container(mark)
        .height(Length::Fill)
        .align_y(Alignment::Center);

    button(start_logo)
        .padding([0, 16])
        .height(Length::Fill)
        .on_press(Message::Launch)
        .style(move |_theme: &Theme, status| button::Style {
            background: match status {
                button::Status::Hovered => {
                    Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.10)))
                }
                button::Status::Pressed => {
                    Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.18)))
                }
                button::Status::Active | button::Status::Disabled => None,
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

fn bar_button_style(
    active: bool,
    foreground: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + Copy {
    move |_theme: &Theme, status| {
        let alpha = match status {
            button::Status::Hovered => {
                if active {
                    0.22
                } else {
                    0.10
                }
            }
            button::Status::Pressed => {
                if active {
                    0.26
                } else {
                    0.18
                }
            }
            button::Status::Active | button::Status::Disabled => {
                if active {
                    0.16
                } else {
                    0.0
                }
            }
        };
        let background =
            (alpha > 0.0).then_some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, alpha)));
        button::Style {
            background,
            text_color: foreground,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 0.0.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

fn show_desktop_button(background: Color, foreground: Color) -> Element<'static, Message> {
    // Slightly darker than the panel, like the Windows 10 "Show desktop"
    // strip at the far right edge.
    let strip = Color {
        r: background.r * 0.88,
        g: background.g * 0.88,
        b: background.b * 0.88,
        a: background.a,
    };
    button(widget::space::horizontal())
        .width(Length::Fixed(SHOW_DESKTOP_WIDTH))
        .height(Length::Fill)
        .padding(0)
        .on_press(Message::ToggleShowDesktop)
        .style(move |_theme: &Theme, status| button::Style {
            background: Some(Background::Color(match status {
                button::Status::Hovered => Color {
                    r: (strip.r + 0.05).min(1.0),
                    g: (strip.g + 0.05).min(1.0),
                    b: (strip.b + 0.05).min(1.0),
                    a: strip.a,
                },
                button::Status::Pressed => Color {
                    r: (strip.r + 0.09).min(1.0),
                    g: (strip.g + 0.09).min(1.0),
                    b: (strip.b + 0.09).min(1.0),
                    a: strip.a,
                },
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
        .style(bar_button_style(false, foreground))
        .into()
}

fn task_button(
    task: &TaskInfo,
    icon: Option<&AppIcon>,
    foreground: Color,
    accent: Color,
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
    button(content)
        .width(Length::Fixed(TASK_BUTTON_WIDTH))
        .height(Length::Fill)
        .padding([0, 10])
        .on_press(Message::ActivateTask(id))
        .style(bar_button_style(active, foreground))
        .into()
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
            .width(1)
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
}
