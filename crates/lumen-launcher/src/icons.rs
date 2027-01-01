//! Navigation rail icons drawn on the launcher canvas (24×24 design grid).

use std::cell::Cell;
use std::f32::consts::PI;

use iced::widget::canvas::{self, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, mouse};

/// Kind of icon shown in the Windows 10-style navigation rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RailIconKind {
    /// Three horizontal lines (collapse/expand the app list).
    Menu,
    /// User account avatar.
    User,
    /// Documents folder shortcut.
    Documents,
    /// Pictures folder shortcut.
    Pictures,
    /// Settings cog.
    Settings,
    /// Power button.
    Power,
    /// Left-pointing back arrow.
    Back,
    /// Crescent moon (sleep).
    Sleep,
    /// Circular arrow (restart).
    Restart,
    /// Door with an exit arrow (sign out).
    SignOut,
    /// Waste bin (delete the open folder).
    Trash,
}

/// Kind and RGBA bits that determine cached icon geometry.
type RailIconKey = (RailIconKind, u32, u32, u32, u32);

/// Cached geometry state for one rail icon canvas.
#[derive(Default)]
pub struct RailIconState {
    cache: canvas::Cache,
    key: Cell<Option<RailIconKey>>,
}

/// A canvas program that draws a navigation rail icon in one colour.
///
/// Geometry is cached per widget so stationary icons do not report damage on
/// every redraw; a colour or size change refreshes the cache.
#[derive(Debug, Clone, Copy)]
pub struct RailIcon {
    kind: RailIconKind,
    color: Color,
}

impl RailIcon {
    /// Creates an icon of `kind` drawn with `color`.
    #[must_use]
    pub const fn new(kind: RailIconKind, color: Color) -> Self {
        Self { kind, color }
    }
}

impl<Message> canvas::Program<Message> for RailIcon {
    type State = RailIconState;

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let size = bounds.width.min(bounds.height);
        if size <= 0.0 {
            return Vec::new();
        }
        let key = (
            self.kind,
            self.color.r.to_bits(),
            self.color.g.to_bits(),
            self.color.b.to_bits(),
            self.color.a.to_bits(),
        );
        if state.key.get() != Some(key) {
            state.cache.clear();
            state.key.set(Some(key));
        }
        let geometry = state.cache.draw(renderer, bounds.size(), |frame| {
            let scale = size / 24.0;
            let offset = Point::new((bounds.width - size) / 2.0, (bounds.height - size) / 2.0);
            let p = |x: f32, y: f32| Point::new(offset.x + x * scale, offset.y + y * scale);
            let stroke = Stroke {
                width: 1.4 * scale,
                style: self.color.into(),
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };

            match self.kind {
                RailIconKind::Menu => {
                    for y in [7.0, 12.0, 17.0] {
                        frame.stroke(&Path::line(p(5.0, y), p(19.0, y)), stroke);
                    }
                }
                RailIconKind::User => {
                    frame.stroke(&Path::circle(p(12.0, 12.0), 9.0 * scale), stroke);
                    frame.fill(&Path::circle(p(12.0, 9.2), 2.7 * scale), self.color);
                    let shoulders = Path::new(|builder| {
                        builder.move_to(p(6.3, 18.3));
                        builder.quadratic_curve_to(p(12.0, 13.6), p(17.7, 18.3));
                        builder.close();
                    });
                    frame.fill(&shoulders, self.color);
                }
                RailIconKind::Documents => {
                    let page = Path::new(|builder| {
                        builder.move_to(p(6.0, 3.0));
                        builder.line_to(p(13.5, 3.0));
                        builder.line_to(p(18.0, 7.5));
                        builder.line_to(p(18.0, 21.0));
                        builder.line_to(p(6.0, 21.0));
                        builder.close();
                    });
                    frame.stroke(&page, stroke);
                    frame.stroke(
                        &Path::new(|builder| {
                            builder.move_to(p(13.5, 3.0));
                            builder.line_to(p(13.5, 7.5));
                            builder.line_to(p(18.0, 7.5));
                        }),
                        stroke,
                    );
                    for y in [12.5, 16.0] {
                        frame.stroke(&Path::line(p(9.0, y), p(15.0, y)), stroke);
                    }
                }
                RailIconKind::Pictures => {
                    frame.stroke(
                        &Path::rectangle(p(3.5, 5.0), Size::new(17.0 * scale, 14.0 * scale)),
                        stroke,
                    );
                    frame.fill(&Path::circle(p(8.2, 9.3), 1.5 * scale), self.color);
                    frame.stroke(
                        &Path::new(|builder| {
                            builder.move_to(p(5.0, 17.0));
                            builder.line_to(p(10.0, 12.3));
                            builder.line_to(p(13.4, 15.2));
                            builder.line_to(p(16.2, 12.7));
                            builder.line_to(p(19.2, 16.0));
                        }),
                        stroke,
                    );
                }
                RailIconKind::Settings => {
                    frame.stroke(&Path::circle(p(12.0, 12.0), 3.2 * scale), stroke);
                    for tooth in 0..8 {
                        let angle = tooth as f32 * PI / 4.0;
                        let (sin, cos) = angle.sin_cos();
                        frame.stroke(
                            &Path::line(
                                p(12.0 + cos * 5.4, 12.0 + sin * 5.4),
                                p(12.0 + cos * 8.2, 12.0 + sin * 8.2),
                            ),
                            stroke,
                        );
                    }
                }
                RailIconKind::Power => {
                    frame.stroke(&Path::line(p(12.0, 3.5), p(12.0, 11.5)), stroke);
                    let arc = Path::new(|builder| {
                        let start = -55.0_f32.to_radians();
                        let end = 235.0_f32.to_radians();
                        let steps = 28;
                        for step in 0..=steps {
                            let angle = start + (end - start) * step as f32 / steps as f32;
                            let point = p(12.0 + angle.cos() * 6.5, 12.5 + angle.sin() * 6.5);
                            if step == 0 {
                                builder.move_to(point);
                            } else {
                                builder.line_to(point);
                            }
                        }
                    });
                    frame.stroke(&arc, stroke);
                }
                RailIconKind::Back => {
                    frame.stroke(
                        &Path::new(|builder| {
                            builder.move_to(p(14.5, 5.5));
                            builder.line_to(p(8.0, 12.0));
                            builder.line_to(p(14.5, 18.5));
                        }),
                        stroke,
                    );
                    frame.stroke(&Path::line(p(8.0, 12.0), p(20.0, 12.0)), stroke);
                }
                RailIconKind::Sleep => {
                    let crescent = Path::new(|builder| {
                        builder.move_to(p(15.2, 4.0));
                        builder.quadratic_curve_to(p(6.0, 6.0), p(6.0, 12.0));
                        builder.quadratic_curve_to(p(6.0, 18.0), p(15.2, 20.0));
                        builder.quadratic_curve_to(p(9.2, 16.2), p(9.2, 12.0));
                        builder.quadratic_curve_to(p(9.2, 7.8), p(15.2, 4.0));
                        builder.close();
                    });
                    frame.fill(&crescent, self.color);
                }
                RailIconKind::Restart => {
                    let arc = Path::new(|builder| {
                        let start = -60.0_f32.to_radians();
                        let end = 245.0_f32.to_radians();
                        let steps = 28;
                        for step in 0..=steps {
                            let angle = start + (end - start) * step as f32 / steps as f32;
                            let point = p(12.0 + angle.cos() * 6.5, 12.0 + angle.sin() * 6.5);
                            if step == 0 {
                                builder.move_to(point);
                            } else {
                                builder.line_to(point);
                            }
                        }
                    });
                    frame.stroke(&arc, stroke);
                    frame.stroke(
                        &Path::new(|builder| {
                            builder.move_to(p(13.6, 2.9));
                            builder.line_to(p(18.1, 6.5));
                            builder.line_to(p(13.6, 10.1));
                        }),
                        stroke,
                    );
                }
                RailIconKind::SignOut => {
                    frame.stroke(
                        &Path::new(|builder| {
                            builder.move_to(p(10.0, 4.0));
                            builder.line_to(p(4.5, 4.0));
                            builder.line_to(p(4.5, 20.0));
                            builder.line_to(p(10.0, 20.0));
                        }),
                        stroke,
                    );
                    frame.stroke(&Path::line(p(9.0, 12.0), p(20.0, 12.0)), stroke);
                    frame.stroke(
                        &Path::new(|builder| {
                            builder.move_to(p(16.0, 8.0));
                            builder.line_to(p(20.0, 12.0));
                            builder.line_to(p(16.0, 16.0));
                        }),
                        stroke,
                    );
                }
                RailIconKind::Trash => {
                    frame.stroke(&Path::line(p(4.5, 6.5), p(19.5, 6.5)), stroke);
                    frame.stroke(
                        &Path::new(|builder| {
                            builder.move_to(p(9.0, 6.5));
                            builder.line_to(p(9.5, 3.8));
                            builder.line_to(p(14.5, 3.8));
                            builder.line_to(p(15.0, 6.5));
                        }),
                        stroke,
                    );
                    frame.stroke(
                        &Path::new(|builder| {
                            builder.move_to(p(6.5, 6.5));
                            builder.line_to(p(7.6, 20.0));
                            builder.line_to(p(16.4, 20.0));
                            builder.line_to(p(17.5, 6.5));
                        }),
                        stroke,
                    );
                    for x in [10.2, 12.0, 13.8] {
                        frame.stroke(&Path::line(p(x, 10.0), p(x, 16.8)), stroke);
                    }
                }
            }
        });

        vec![geometry]
    }
}
