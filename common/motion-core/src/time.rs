//! Time, ruler and zoom arithmetic of the timeline.

/// The frame as the web shows it: `mm:ss:ff` (`hh:mm:ss:ff` from one hour).
pub fn frame_to_time(frame: f64, fps: f64) -> String {
    let fps_i = fps.round().max(1.0) as i64;
    let f = frame.floor().max(0.0) as i64;
    let secs = f / fps_i;
    let frs = f % fps_i;
    let (h, m, s) = (secs / 3600, (secs / 60) % 60, secs % 60);
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}:{frs:02}")
    } else {
        format!("{m:02}:{s:02}:{frs:02}")
    }
}

/// The frame count of `seconds` at `fps`, rounded.
pub fn seconds_to_frames(seconds: f64, fps: f64) -> f64 {
    (seconds * fps).round()
}

/// A readable duration: `1:23` or `0:05.4` for short ones.
pub fn format_duration(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return String::new();
    }
    let total = seconds.round() as i64;
    if seconds < 10.0 {
        return format!("0:{:04.1}", seconds);
    }
    let (h, m, s) = (total / 3600, (total / 60) % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// The distance between two ruler ticks, in frames, so that ticks are at least `min_px` apart: a round number
/// of frames below one second, a round number of seconds above.
pub fn ruler_step(px_per_frame: f64, fps: f64, min_px: f64) -> f64 {
    let fps = fps.max(1.0);
    let mut steps: Vec<f64> = vec![1.0, 2.0, 5.0, 10.0];
    for s in [1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1800.0, 3600.0] {
        steps.push((s * fps).round());
    }
    steps.sort_by(f64::total_cmp);
    steps.dedup();
    let ppf = px_per_frame.max(1e-6);
    for s in &steps {
        if s * ppf >= min_px {
            return *s;
        }
    }
    steps.last().copied().unwrap_or(1.0)
}

/// The label of a ruler tick at `frame` for a ruler whose ticks are `step` frames apart.
pub fn ruler_label(frame: f64, fps: f64, step: f64) -> String {
    let fps_i = fps.round().max(1.0) as i64;
    let f = frame.max(0.0) as i64;
    if (step as i64) < fps_i {
        let (s, ff) = (f / fps_i, f % fps_i);
        format!("{}:{:02}", s, ff)
    } else {
        let secs = f / fps_i;
        let (h, m, s) = (secs / 3600, (secs / 60) % 60, secs % 60);
        if h > 0 {
            format!("{h}:{m:02}:{s:02}")
        } else {
            format!("{m}:{s:02}")
        }
    }
}

/// The horizontal mapping of the timeline: pixels per frame and the scroll offset (pixels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeView {
    pub px_per_frame: f64,
    pub scroll_x: f64,
}

impl TimeView {
    pub const MIN_PX_PER_FRAME: f64 = 0.05;
    pub const MAX_PX_PER_FRAME: f64 = 80.0;

    pub fn new() -> TimeView {
        TimeView { px_per_frame: 2.0, scroll_x: 0.0 }
    }

    pub fn frame_to_x(&self, frame: f64) -> f64 {
        frame * self.px_per_frame - self.scroll_x
    }

    pub fn x_to_frame(&self, x: f64) -> f64 {
        (x + self.scroll_x) / self.px_per_frame
    }

    /// Zooms by `factor` keeping the frame under `anchor_x` still.
    pub fn zoom_at(&mut self, factor: f64, anchor_x: f64) {
        let frame = self.x_to_frame(anchor_x);
        self.px_per_frame = (self.px_per_frame * factor).clamp(Self::MIN_PX_PER_FRAME, Self::MAX_PX_PER_FRAME);
        self.scroll_x = (frame * self.px_per_frame - anchor_x).max(0.0);
    }

    /// Fits `frames` in `width` pixels.
    pub fn fit(&mut self, frames: f64, width: f64) {
        self.px_per_frame = (width / frames.max(1.0)).clamp(Self::MIN_PX_PER_FRAME, Self::MAX_PX_PER_FRAME);
        self.scroll_x = 0.0;
    }

    /// Scrolls so that `frame` is visible in a viewport `width` pixels wide.
    pub fn reveal(&mut self, frame: f64, width: f64) {
        let x = frame * self.px_per_frame;
        if x < self.scroll_x {
            self.scroll_x = (x - 20.0).max(0.0);
        } else if x > self.scroll_x + width - 20.0 {
            self.scroll_x = x - width + 40.0;
        }
    }
}

impl Default for TimeView {
    fn default() -> Self {
        TimeView::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_read_as_the_web_writes_them() {
        assert_eq!(frame_to_time(0.0, 25.0), "00:00:00");
        assert_eq!(frame_to_time(26.0, 25.0), "00:01:01");
        assert_eq!(frame_to_time(25.0 * 61.0 + 3.0, 25.0), "01:01:03");
        assert_eq!(frame_to_time(25.0 * 3600.0, 25.0), "01:00:00:00");
        assert_eq!(frame_to_time(-5.0, 25.0), "00:00:00");
    }

    #[test]
    fn the_ruler_keeps_its_ticks_apart() {
        // 2 px a frame at 25 fps: 1 s = 50 px, so 80 px asks for 2 s.
        assert_eq!(ruler_step(2.0, 25.0, 80.0), 50.0);
        // Zoomed far in: single frames.
        assert_eq!(ruler_step(100.0, 25.0, 80.0), 1.0);
        // Zoomed far out: minutes.
        assert!(ruler_step(0.05, 25.0, 80.0) >= 25.0 * 60.0);
        assert_eq!(ruler_label(50.0, 25.0, 50.0), "0:02");
        assert_eq!(ruler_label(27.0, 25.0, 5.0), "1:02");
    }

    #[test]
    fn zooming_keeps_the_anchor_frame_still() {
        let mut v = TimeView { px_per_frame: 2.0, scroll_x: 100.0 };
        let before = v.x_to_frame(300.0);
        v.zoom_at(2.0, 300.0);
        assert!((v.x_to_frame(300.0) - before).abs() < 1e-9);
        assert_eq!(v.px_per_frame, 4.0);
        v.zoom_at(1e9, 0.0);
        assert_eq!(v.px_per_frame, TimeView::MAX_PX_PER_FRAME);
    }

    #[test]
    fn fit_and_reveal() {
        let mut v = TimeView::new();
        v.fit(1000.0, 500.0);
        assert_eq!(v.px_per_frame, 0.5);
        v.px_per_frame = 2.0;
        v.reveal(900.0, 400.0);
        assert!(v.frame_to_x(900.0) < 400.0 && v.frame_to_x(900.0) > 0.0);
    }

    #[test]
    fn durations_are_short() {
        assert_eq!(format_duration(5.4), "0:05.4");
        assert_eq!(format_duration(83.0), "1:23");
        assert_eq!(format_duration(3725.0), "1:02:05");
        assert_eq!(format_duration(f64::NAN), "");
    }
}
