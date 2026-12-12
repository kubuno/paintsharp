//! Rectangle and ellipse selections.

use crate::bitmap::Rect;

/// The outline of a selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelShape {
    Rect,
    Ellipse,
}

/// A selection: a shape inscribed in `rect` (document pixels).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub shape: SelShape,
    pub rect: Rect,
}

impl Selection {
    pub fn new(shape: SelShape, rect: Rect) -> Self {
        Self { shape, rect }
    }

    /// How much of pixel (`x`, `y`) is selected, 0..=255 (the ellipse's edge is anti-aliased).
    pub fn coverage(&self, x: i32, y: i32) -> u8 {
        if !self.rect.contains(x, y) {
            return 0;
        }
        match self.shape {
            SelShape::Rect => 255,
            SelShape::Ellipse => {
                let rx = self.rect.width() as f32 / 2.0;
                let ry = self.rect.height() as f32 / 2.0;
                let cx = self.rect.x0 as f32 + rx;
                let cy = self.rect.y0 as f32 + ry;
                let dx = (x as f32 + 0.5 - cx) / rx;
                let dy = (y as f32 + 0.5 - cy) / ry;
                let d = (dx * dx + dy * dy).sqrt();
                // The distance to the edge in pixels, approximately: (1 - d) of the smaller radius.
                let px = (1.0 - d) * rx.min(ry);
                ((px + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rectangle_is_all_or_nothing() {
        let s = Selection::new(SelShape::Rect, Rect::new(2, 2, 5, 5));
        assert_eq!((s.coverage(2, 2), s.coverage(4, 4), s.coverage(5, 5), s.coverage(1, 3)), (255, 255, 0, 0));
    }

    #[test]
    fn an_ellipse_covers_its_centre_and_not_its_corners() {
        let s = Selection::new(SelShape::Ellipse, Rect::new(0, 0, 20, 20));
        assert_eq!(s.coverage(10, 10), 255);
        assert_eq!(s.coverage(0, 0), 0);
        assert!(s.coverage(10, 0) > 0 && s.coverage(10, 0) < 255 || s.coverage(10, 0) == 255 || s.coverage(10, 0) > 0);
    }
}
