//! Lumen brand mark: a stylized "L" with a diagonal light-beam cut on top.
//!
//! The geometry mirrors `assets/logo/lumen-mark.svg` (viewBox `0 0 24 24`)
//! so the panel, documentation and future components share one mark.

use iced::widget::canvas::{self, Frame, Geometry, Path};
use iced::{Color, Point, Rectangle, Renderer, Theme, mouse};

/// Width and height of the design grid (`viewBox` of the SVG asset).
pub const VIEWBOX: f32 = 24.0;

/// Rendered mark size on the panel, in logical pixels.
pub const MARK_SIZE: f32 = 24.0;

/// Outline of the mark in `VIEWBOX` coordinates.
const POINTS: [(f32, f32); 6] = [
    (4.0, 8.5),
    (10.0, 2.5),
    (10.0, 15.5),
    (20.0, 15.5),
    (20.0, 21.5),
    (4.0, 21.5),
];

/// A canvas program that draws the Lumen mark in a single flat color.
#[derive(Debug, Clone, Copy)]
pub struct LumenMark {
    color: Color,
}

impl LumenMark {
    /// Creates a mark drawn with `color`.
    #[must_use]
    pub const fn new(color: Color) -> Self {
        Self { color }
    }
}

impl<Message> canvas::Program<Message> for LumenMark {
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

        let offset = Point::new((bounds.width - size) / 2.0, (bounds.height - size) / 2.0);
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill(&mark_path(size, offset), self.color);
        vec![frame.into_geometry()]
    }
}

/// Builds the mark outline scaled to `size` (square) and shifted by `offset`.
#[must_use]
pub fn mark_path(size: f32, offset: Point) -> Path {
    let scale = size / VIEWBOX;
    let point = |(x, y): (f32, f32)| Point::new(offset.x + x * scale, offset.y + y * scale);

    Path::new(|builder| {
        let mut outline = POINTS.iter().copied().map(point);
        if let Some(first) = outline.next() {
            builder.move_to(first);
            for point in outline {
                builder.line_to(point);
            }
            builder.close();
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_is_centered_in_viewbox() {
        let min_x = POINTS.iter().map(|(x, _)| *x).fold(f32::INFINITY, f32::min);
        let max_x = POINTS
            .iter()
            .map(|(x, _)| *x)
            .fold(f32::NEG_INFINITY, f32::max);
        let min_y = POINTS.iter().map(|(_, y)| *y).fold(f32::INFINITY, f32::min);
        let max_y = POINTS
            .iter()
            .map(|(_, y)| *y)
            .fold(f32::NEG_INFINITY, f32::max);

        let mid_x = (min_x + max_x) / 2.0;
        let mid_y = (min_y + max_y) / 2.0;
        assert!((mid_x - VIEWBOX / 2.0).abs() < f32::EPSILON);
        assert!((mid_y - VIEWBOX / 2.0).abs() < f32::EPSILON);
        assert!(min_x >= 0.0 && max_x <= VIEWBOX);
        assert!(min_y >= 0.0 && max_y <= VIEWBOX);
    }
}
