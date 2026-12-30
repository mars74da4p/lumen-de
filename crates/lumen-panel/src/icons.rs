//! Small status icons drawn on the panel canvas (16×16 design grid).

use iced::widget::canvas::{self, Frame, Geometry, LineCap, LineJoin, Path, Stroke, path};
use iced::{Color, Point, Radians, Rectangle, Renderer, Size, Theme, mouse};
use std::f32::consts::PI;

use crate::status::{BatteryState, NetworkKind};

/// Design grid size and rendered size of status icons, in logical pixels.
pub const ICON_SIZE: f32 = 16.0;

/// Colour of the charging bolt on the battery icon.
const CHARGING_GREEN: Color = Color {
    r: 0.13,
    g: 0.77,
    b: 0.37,
    a: 1.0,
};

/// Kind of icon to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    /// Battery with fill proportional to `percent`.
    Battery {
        /// Charge percentage (0–100).
        percent: u8,
        /// Charging state.
        state: BatteryState,
    },
    /// Speaker with waves (or a cross when muted).
    Volume {
        /// True when the sink is muted.
        muted: bool,
    },
    /// Wi-Fi arcs, an Ethernet monitor, or a generic connection.
    Network {
        /// Active connection kind.
        kind: NetworkKind,
        /// Wi-Fi signal strength (0–100), if known.
        strength: Option<u8>,
    },
    /// Beamed music note for the MPRIS "now playing" widget.
    Media,
}

/// A canvas program that draws a status icon in a single colour.
#[derive(Debug, Clone, Copy)]
pub struct StatusIcon {
    kind: IconKind,
    color: Color,
    background: Color,
}

impl StatusIcon {
    /// Creates an icon of `kind` drawn with `color`; `background` is used for
    /// the outline around the green charging bolt on the battery.
    #[must_use]
    pub const fn new(kind: IconKind, color: Color, background: Color) -> Self {
        Self {
            kind,
            color,
            background,
        }
    }
}

impl<Message> canvas::Program<Message> for StatusIcon {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let size = bounds.width.min(bounds.height);
        if size <= 0.0 {
            return Vec::new();
        }
        let scale = size / ICON_SIZE;
        let offset = Point::new((bounds.width - size) / 2.0, (bounds.height - size) / 2.0);
        let p = |x: f32, y: f32| Point::new(offset.x + x * scale, offset.y + y * scale);
        let mut frame = Frame::new(renderer, bounds.size());
        // Transparent full-bounds fill: iced's tiny-skia damage tracking uses
        // path bounds for strokes without the stroke width, so a moved icon
        // could leave stale edge pixels behind. A primitive covering the whole
        // canvas makes the damage region include the old and new icon bounds.
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), Color::TRANSPARENT);
        let stroke = Stroke {
            width: 1.3 * scale,
            style: self.color.into(),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };

        match self.kind {
            IconKind::Battery { percent, state } => {
                let body = Path::rectangle(p(1.8, 4.5), Size::new(11.2 * scale, 7.0 * scale));
                frame.stroke(&body, stroke);
                frame.fill_rectangle(
                    p(13.3, 6.8),
                    Size::new(1.5 * scale, 2.4 * scale),
                    self.color,
                );
                let fill_w = battery_fill_width(percent) * scale;
                if fill_w > 0.0 {
                    frame.fill_rectangle(p(2.9, 5.6), Size::new(fill_w, 4.8 * scale), self.color);
                }
                if is_charging(state) {
                    // Green lightning bolt centred on the battery and sticking
                    // out slightly above and below it while the charger is
                    // connected (charging or full on AC). The background-
                    // coloured outline keeps it readable over the white fill.
                    let bolt = Path::new(|builder| {
                        builder.move_to(p(9.6, 2.2));
                        builder.line_to(p(4.6, 8.6));
                        builder.line_to(p(8.3, 8.6));
                        builder.line_to(p(7.9, 13.8));
                        builder.line_to(p(12.2, 7.2));
                        builder.line_to(p(8.5, 7.2));
                        builder.close();
                    });
                    let bolt_outline = Stroke {
                        width: 1.1 * scale,
                        style: self.background.into(),
                        line_cap: LineCap::Round,
                        line_join: LineJoin::Round,
                        ..Stroke::default()
                    };
                    frame.stroke(&bolt, bolt_outline);
                    frame.fill(&bolt, CHARGING_GREEN);
                }
            }
            IconKind::Volume { muted } => {
                let speaker = Path::new(|builder| {
                    builder.move_to(p(1.8, 6.2));
                    builder.line_to(p(4.6, 6.2));
                    builder.line_to(p(8.0, 3.4));
                    builder.line_to(p(8.0, 12.6));
                    builder.line_to(p(4.6, 9.8));
                    builder.line_to(p(1.8, 9.8));
                    builder.close();
                });
                frame.fill(&speaker, self.color);
                if muted {
                    let cross_a = Path::line(p(10.2, 5.8), p(14.0, 9.6));
                    let cross_b = Path::line(p(14.0, 5.8), p(10.2, 9.6));
                    frame.stroke(&cross_a, stroke);
                    frame.stroke(&cross_b, stroke);
                } else {
                    for radius in [2.6_f32, 4.6] {
                        let arc = Path::new(|builder| {
                            builder.arc(path::Arc {
                                center: p(8.2, 8.0),
                                radius: radius * scale,
                                start_angle: Radians(-PI / 4.0),
                                end_angle: Radians(PI / 4.0),
                            });
                        });
                        frame.stroke(&arc, stroke);
                    }
                }
            }
            IconKind::Network { kind, strength } => match kind {
                NetworkKind::Wifi => {
                    // Always draw the full three-arc glyph so the icon keeps
                    // the same size and vertical alignment as the neighbouring
                    // status icons; weaker signal dims the outer arcs.
                    let arcs = wifi_arc_count(strength);
                    let center = p(8.0, 11.2);
                    let radii = [2.5_f32, 4.55, 6.6];
                    for (index, radius) in radii.into_iter().enumerate() {
                        let arc = Path::new(|builder| {
                            builder.arc(path::Arc {
                                center,
                                radius: radius * scale,
                                start_angle: Radians(1.25 * PI),
                                end_angle: Radians(1.75 * PI),
                            });
                        });
                        let active = index < arcs;
                        let arc_stroke = Stroke {
                            style: if active {
                                self.color.into()
                            } else {
                                Color {
                                    a: self.color.a * 0.35,
                                    ..self.color
                                }
                                .into()
                            },
                            ..stroke
                        };
                        frame.stroke(&arc, arc_stroke);
                    }
                    frame.fill(&Path::circle(center, 1.25 * scale), self.color);
                }
                NetworkKind::Ethernet | NetworkKind::Other => {
                    let screen = Path::rectangle(p(1.6, 3.2), Size::new(12.8 * scale, 8.2 * scale));
                    frame.stroke(&screen, stroke);
                    let stand = Path::line(p(8.0, 11.4), p(8.0, 13.4));
                    let base = Path::line(p(5.4, 13.4), p(10.6, 13.4));
                    frame.stroke(&stand, stroke);
                    frame.stroke(&base, stroke);
                }
            },
            IconKind::Media => {
                let first_stem = Path::line(p(6.3, 11.5), p(6.3, 4.4));
                let second_stem = Path::line(p(12.4, 10.3), p(12.4, 3.2));
                frame.stroke(&first_stem, stroke);
                frame.stroke(&second_stem, stroke);
                let beam = Path::new(|builder| {
                    builder.move_to(p(6.3, 4.4));
                    builder.line_to(p(12.4, 3.2));
                    builder.line_to(p(12.4, 5.4));
                    builder.line_to(p(6.3, 6.6));
                    builder.close();
                });
                frame.fill(&beam, self.color);
                frame.fill(&Path::circle(p(4.8, 11.8), 1.8 * scale), self.color);
                frame.fill(&Path::circle(p(10.9, 10.6), 1.8 * scale), self.color);
            }
        }

        vec![frame.into_geometry()]
    }
}

/// Returns true while the charger is connected: actively charging or full on
/// AC. Discharging (on battery) never shows the bolt.
fn is_charging(state: BatteryState) -> bool {
    matches!(state, BatteryState::Charging | BatteryState::Full)
}

/// Design grid size and rendered size of task-menu icons, in logical pixels.
pub const MENU_ICON_SIZE: f32 = 12.0;

/// Kind of glyph shown next to a task context-menu entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuIconKind {
    /// Horizontal bar (minimize).
    Minimize,
    /// Single square outline (maximize).
    Maximize,
    /// Two overlapping squares (restore).
    Restore,
    /// Diagonal cross (close).
    Close,
    /// Pushpin (pin to the panel).
    Pin,
    /// Pushpin with a slash (unpin from the panel).
    Unpin,
    /// Right-pointing triangle (launch).
    Launch,
}

/// A canvas program that draws a small context-menu glyph.
#[derive(Debug, Clone, Copy)]
pub struct MenuIcon {
    kind: MenuIconKind,
    color: Color,
    background: Color,
}

impl MenuIcon {
    /// Creates a menu glyph of `kind` drawn with `color`; `background` fills
    /// the front square of the restore glyph so the two outlines stay clear.
    #[must_use]
    pub const fn new(kind: MenuIconKind, color: Color, background: Color) -> Self {
        Self {
            kind,
            color,
            background,
        }
    }
}

impl<Message> canvas::Program<Message> for MenuIcon {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let size = bounds.width.min(bounds.height);
        if size <= 0.0 {
            return Vec::new();
        }
        let scale = size / MENU_ICON_SIZE;
        let offset = Point::new((bounds.width - size) / 2.0, (bounds.height - size) / 2.0);
        let p = |x: f32, y: f32| Point::new(offset.x + x * scale, offset.y + y * scale);
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), Color::TRANSPARENT);
        let stroke = Stroke {
            width: 1.15 * scale,
            style: self.color.into(),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        match self.kind {
            MenuIconKind::Minimize => {
                let bar = Path::line(p(1.6, 9.6), p(10.4, 9.6));
                frame.stroke(&bar, stroke);
            }
            MenuIconKind::Maximize => {
                let window = Path::rectangle(p(1.8, 1.8), Size::new(8.4 * scale, 8.4 * scale));
                frame.stroke(&window, stroke);
            }
            MenuIconKind::Restore => {
                let back = Path::rectangle(p(0.8, 3.4), Size::new(6.6 * scale, 6.6 * scale));
                frame.stroke(&back, stroke);
                frame.fill_rectangle(
                    p(3.4, 1.2),
                    Size::new(6.6 * scale, 6.6 * scale),
                    self.background,
                );
                let front = Path::rectangle(p(3.4, 1.2), Size::new(6.6 * scale, 6.6 * scale));
                frame.stroke(&front, stroke);
            }
            MenuIconKind::Close => {
                let a = Path::line(p(1.8, 1.8), p(10.2, 10.2));
                let b = Path::line(p(10.2, 1.8), p(1.8, 10.2));
                frame.stroke(&a, stroke);
                frame.stroke(&b, stroke);
            }
            MenuIconKind::Pin | MenuIconKind::Unpin => {
                frame.fill(&Path::circle(p(3.6, 3.6), 1.9 * scale), self.color);
                let shaft = Path::line(p(4.8, 4.8), p(10.4, 10.4));
                let collar = Path::line(p(3.0, 6.6), p(6.6, 3.0));
                frame.stroke(&shaft, stroke);
                frame.stroke(&collar, stroke);
                if self.kind == MenuIconKind::Unpin {
                    let slash = Path::line(p(1.4, 10.6), p(10.6, 1.4));
                    frame.stroke(&slash, stroke);
                }
            }
            MenuIconKind::Launch => {
                let triangle = Path::new(|builder| {
                    builder.move_to(p(3.2, 2.0));
                    builder.line_to(p(10.0, 6.0));
                    builder.line_to(p(3.2, 10.0));
                    builder.close();
                });
                frame.fill(&triangle, self.color);
            }
        }
        vec![frame.into_geometry()]
    }
}

/// Generic placeholder used when an application has no theme icon: a small
/// rounded window outline in the foreground colour.
#[derive(Debug, Clone, Copy)]
pub struct AppPlaceholder {
    color: Color,
}

impl AppPlaceholder {
    /// Creates a placeholder drawn with `color`.
    #[must_use]
    pub const fn new(color: Color) -> Self {
        Self { color }
    }
}

impl<Message> canvas::Program<Message> for AppPlaceholder {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let size = bounds.width.min(bounds.height);
        if size <= 0.0 {
            return Vec::new();
        }
        let scale = size / ICON_SIZE;
        let offset = Point::new((bounds.width - size) / 2.0, (bounds.height - size) / 2.0);
        let p = |x: f32, y: f32| Point::new(offset.x + x * scale, offset.y + y * scale);
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), Color::TRANSPARENT);
        let window = Path::new(|builder| {
            builder.rounded_rectangle(
                p(2.2, 2.6),
                Size::new(11.6 * scale, 10.8 * scale),
                (2.4 * scale).into(),
            );
        });
        let stroke = Stroke {
            width: 1.3 * scale,
            style: self.color.into(),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        frame.stroke(&window, stroke);
        let bar = Path::line(p(2.6, 6.2), p(13.4, 6.2));
        frame.stroke(
            &bar,
            Stroke {
                width: 1.0 * scale,
                style: self.color.into(),
                ..Stroke::default()
            },
        );
        vec![frame.into_geometry()]
    }
}

fn battery_fill_width(percent: u8) -> f32 {
    9.2 * f32::from(percent.min(100)) / 100.0
}

fn wifi_arc_count(strength: Option<u8>) -> usize {
    match strength {
        Some(value) => 1 + (usize::from(value.min(100)) * 3 / 100).min(2),
        None => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_fill_scales_with_percent() {
        assert_eq!(battery_fill_width(0), 0.0);
        assert!((battery_fill_width(100) - 9.2).abs() < f32::EPSILON);
        assert!((battery_fill_width(50) - 4.6).abs() < 1e-4);
        assert!((battery_fill_width(250) - 9.2).abs() < f32::EPSILON);
    }

    #[test]
    fn plugged_in_states_show_bolt() {
        assert!(is_charging(BatteryState::Charging));
        assert!(is_charging(BatteryState::Full));
        assert!(!is_charging(BatteryState::Discharging));
        assert!(!is_charging(BatteryState::Unknown));
    }

    #[test]
    fn wifi_arc_count_follows_strength() {
        assert_eq!(wifi_arc_count(None), 3);
        assert_eq!(wifi_arc_count(Some(0)), 1);
        assert_eq!(wifi_arc_count(Some(50)), 2);
        assert_eq!(wifi_arc_count(Some(100)), 3);
    }
}
