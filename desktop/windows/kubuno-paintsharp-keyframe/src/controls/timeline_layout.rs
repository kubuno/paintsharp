//! The geometry of the timeline: its rows, the frame <-> pixel mapping and hit-testing. Pure, so it is tested
//! without a window; `TimelineView` paints and handles input with it.

use kubuno_paintsharp_keyframe_core::{Layer, TrackKey};

/// The height of the ruler.
pub const RULER_H: f32 = 28.0;
/// The height of a layer row.
pub const ROW_H: f32 = 28.0;
/// The height of a property track row.
pub const TRACK_H: f32 = 22.0;
/// The width of the names column.
pub const NAME_W: f32 = 230.0;
/// The half-size of a keyframe diamond.
pub const KEY_R: f32 = 5.0;
/// The bounds of the horizontal zoom (pixels per frame).
pub const MIN_PPF: f32 = 1.0;
pub const MAX_PPF: f32 = 40.0;

/// What a row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    /// A layer (index in the document's list).
    Layer(usize),
    /// A property track of the layer at that index.
    Track(usize, TrackKey),
}

/// A row and where it sits (content coordinates, below the ruler, before the vertical scroll).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row {
    pub kind: RowKind,
    pub top: f32,
    pub height: f32,
}

/// The rows: every layer, and under the selected one its property tracks.
pub fn rows(layers: &[Layer], selected: Option<&str>) -> Vec<Row> {
    let mut out = Vec::new();
    let mut y = 0.0;
    for (i, l) in layers.iter().enumerate() {
        out.push(Row { kind: RowKind::Layer(i), top: y, height: ROW_H });
        y += ROW_H;
        if selected == Some(l.id.as_str()) {
            for t in TrackKey::TIMELINE {
                out.push(Row { kind: RowKind::Track(i, t), top: y, height: TRACK_H });
                y += TRACK_H;
            }
        }
    }
    out
}

/// The total height of the rows.
pub fn content_height(rows: &[Row]) -> f32 {
    rows.last().map_or(0.0, |r| r.top + r.height)
}

/// The view of the timeline: zoom and scrolling.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub ppf: f32,
    pub scroll_x: f32,
    pub scroll_y: f32,
}

impl Default for View {
    fn default() -> Self {
        Self { ppf: 6.0, scroll_x: 0.0, scroll_y: 0.0 }
    }
}

impl View {
    /// The x (control coordinates) of `frame`.
    pub fn frame_x(&self, frame: f64) -> f32 {
        NAME_W + frame as f32 * self.ppf - self.scroll_x
    }

    /// The frame at control x, rounded to a whole frame.
    pub fn x_frame(&self, x: f32) -> f64 {
        f64::from(((x - NAME_W + self.scroll_x) / self.ppf).round())
    }

    /// The row under control y (below the ruler), with the row's top in control coordinates.
    pub fn row_at<'a>(&self, rows: &'a [Row], y: f32) -> Option<&'a Row> {
        let cy = y - RULER_H + self.scroll_y;
        rows.iter().find(|r| cy >= r.top && cy < r.top + r.height)
    }

    /// The top of a row in control coordinates.
    pub fn row_top(&self, r: &Row) -> f32 {
        RULER_H + r.top - self.scroll_y
    }

    /// Clamps the scrolling to the content (`width`, `height` = the control's size).
    pub fn clamp(&mut self, duration: f64, content_h: f32, width: f32, height: f32) {
        let max_x = (duration as f32 * self.ppf - (width - NAME_W) + 40.0).max(0.0);
        let max_y = (content_h - (height - RULER_H)).max(0.0);
        self.scroll_x = self.scroll_x.clamp(0.0, max_x);
        self.scroll_y = self.scroll_y.clamp(0.0, max_y);
    }

    /// The step of the ruler's labels (frames), so they stay about 60 px apart.
    pub fn label_step(&self) -> u32 {
        let raw = (60.0 / self.ppf).ceil().max(1.0) as u32;
        [1, 2, 5, 10, 20, 25, 50, 100, 200, 500].into_iter().find(|s| *s >= raw).unwrap_or(1000)
    }
}

/// Whether a point is on a keyframe diamond centred at `(cx, cy)`.
pub fn on_diamond(cx: f32, cy: f32, x: f32, y: f32) -> bool {
    (x - cx).abs() + (y - cy).abs() <= KEY_R + 2.5
}

#[cfg(test)]
mod tests {
    use super::*;
    use kubuno_paintsharp_keyframe_core::file::new_document;

    #[test]
    fn the_selected_layer_expands_into_its_tracks() {
        let doc = new_document("T", 1);
        let layers = &doc.anim_data.layers;
        let flat = rows(layers, None);
        assert_eq!(flat.len(), 2);
        let id = layers[0].id.clone();
        let open = rows(layers, Some(&id));
        assert_eq!(open.len(), 2 + TrackKey::TIMELINE.len());
        assert_eq!(open[1].kind, RowKind::Track(0, TrackKey::TIMELINE[0]));
        assert_eq!(open[1].top, ROW_H);
        // The layer below is pushed down by the tracks.
        assert_eq!(open.last().map(|r| r.top), Some(ROW_H + TRACK_H * TrackKey::TIMELINE.len() as f32));
        assert_eq!(content_height(&flat), 2.0 * ROW_H);
    }

    #[test]
    fn frames_and_pixels_map_both_ways() {
        let v = View { ppf: 4.0, scroll_x: 20.0, scroll_y: 0.0 };
        assert_eq!(v.frame_x(0.0), NAME_W - 20.0);
        let x = v.frame_x(30.0);
        assert_eq!(v.x_frame(x), 30.0);
        assert_eq!(v.x_frame(x + 1.9), 30.0, "snaps to the nearest frame");
        assert_eq!(v.x_frame(x + 2.1), 31.0);
    }

    #[test]
    fn rows_are_found_below_the_ruler_with_the_scroll() {
        let doc = new_document("T", 1);
        let r = rows(&doc.anim_data.layers, None);
        let mut v = View::default();
        assert_eq!(v.row_at(&r, RULER_H + 5.0).map(|x| x.kind), Some(RowKind::Layer(0)));
        assert_eq!(v.row_at(&r, RULER_H + ROW_H + 5.0).map(|x| x.kind), Some(RowKind::Layer(1)));
        assert!(v.row_at(&r, 5.0).is_none(), "the ruler is not a row");
        v.scroll_y = ROW_H;
        assert_eq!(v.row_at(&r, RULER_H + 5.0).map(|x| x.kind), Some(RowKind::Layer(1)));
    }

    #[test]
    fn scrolling_is_clamped_and_labels_stay_apart() {
        let mut v = View { ppf: 6.0, scroll_x: 9999.0, scroll_y: 9999.0 };
        v.clamp(120.0, 100.0, 800.0, 300.0);
        assert!(v.scroll_x <= 120.0 * 6.0 && v.scroll_y == 0.0);
        assert_eq!(View { ppf: 6.0, ..View::default() }.label_step(), 10);
        assert_eq!(View { ppf: 40.0, ..View::default() }.label_step(), 2);
        assert!(on_diamond(10.0, 10.0, 12.0, 11.0));
        assert!(!on_diamond(10.0, 10.0, 20.0, 10.0));
    }
}
