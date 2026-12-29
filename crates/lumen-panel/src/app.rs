//! Panel application state, update logic and view.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::time::Instant;

use chrono::{DateTime, Local};
use iced::widget::{button, column, container, text};
use iced::{
    Alignment, Background, Border, Color, Element, Length, Shadow, Subscription, Task, Theme,
    widget,
};
use iced_layershell::reexport::Anchor;
use iced_layershell::to_layer_message;
use lumen_config::{Config, PanelPosition, Rgb};

use crate::clock;
use crate::watch;

/// Messages handled by the panel.
#[to_layer_message]
#[derive(Debug, Clone)]
pub enum Message {
    /// Minute boundary reached: refresh the clock text.
    Tick,
    /// The config file changed on disk.
    ConfigChanged,
    /// The menu button was pressed.
    Launch,
}

/// Panel state.
pub struct Panel {
    config: Config,
    config_path: PathBuf,
    now: DateTime<Local>,
    clock_text: String,
    date_text: Option<String>,
    started: Instant,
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
                match Command::new("lumen-launcher").spawn() {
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
            Task::batch([
                Task::done(Message::AnchorSizeChange(
                    anchor_for(new_panel.position),
                    (0, height),
                )),
                Task::done(Message::MarginChange((margin, margin, margin, margin))),
                Task::done(Message::ExclusiveZoneChange(height as i32)),
            ])
        } else {
            Task::none()
        }
    }

    /// Renders the panel.
    pub fn view(&self) -> Element<'_, Message> {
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

        let start_tile = |tile_color: Color| {
            container(text(""))
                .width(8)
                .height(8)
                .style(move |_theme: &Theme| container::Style {
                    background: Some(Background::Color(tile_color)),
                    ..container::Style::default()
                })
        };
        let start_logo = column![
            widget::row![start_tile(accent), start_tile(accent)].spacing(2),
            widget::row![start_tile(accent), start_tile(accent)].spacing(2),
        ]
        .spacing(2);

        let start_button = button(start_logo)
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
            });

        let mut tray_clock = column![text(self.clock_text.as_str()).size(12).color(foreground)]
            .spacing(0)
            .align_x(Alignment::End);
        if let Some(date) = &self.date_text {
            tray_clock = tray_clock.push(text(date.as_str()).size(12).color(foreground));
        }
        let tray = container(tray_clock)
            .height(Length::Fill)
            .padding([2, 12])
            .align_y(Alignment::Center);

        let content = widget::row![
            start_button,
            container(widget::space::horizontal()).width(Length::Fill),
            tray,
        ]
        .align_y(Alignment::Center)
        .height(Length::Fill);

        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(panel_style)
            .into()
    }

    /// Subscriptions: minute-aligned clock ticks and config file changes.
    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            Subscription::run(clock_stream),
            Subscription::run_with(self.config_path.clone(), |path: &PathBuf| {
                config_stream(path)
            }),
            Subscription::run(signal_stream),
        ])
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
}
