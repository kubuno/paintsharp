//! The program monitor's renderer: composes the frame at the playhead through a [`Surface`].
//!
//! The engine has no decoder (no process, no codec): what it can draw natively is the title clips (text, outline,
//! background box, fades) and, for a media clip, a poster frame that names the clip. Layers are composed in track
//! order, bottom to top, as the web's `paintFrame` does, and the clip fades (`fadeIn` / `fadeOut`, which the
//! crossfade transition sets) drive the opacity. A [`Surface`] is the few drawing primitives this needs: the
//! desktop implements it over the framework's canvas, tests over a recording surface.

use crate::edit::fade_multiplier;
use crate::media::{MediaItem, MediaKind};
use crate::timeline::{Clip, ClipText, Timeline, TrackKind};

/// A colour: 8-bit channels and a float alpha (0..=1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f32,
}

impl Rgba {
    pub const BLACK: Rgba = Rgba { r: 0, g: 0, b: 0, a: 1.0 };
    pub const WHITE: Rgba = Rgba { r: 255, g: 255, b: 255, a: 1.0 };

    pub const fn new(r: u8, g: u8, b: u8, a: f32) -> Rgba {
        Rgba { r, g, b, a }
    }

    /// Parses `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb(r, g, b)`, `rgba(r, g, b, a)` and a few names.
    pub fn parse(s: &str) -> Option<Rgba> {
        let s = s.trim();
        if let Some(hex) = s.strip_prefix('#') {
            let digit = |c: char| c.to_digit(16).map(|d| d as u8);
            let ds: Option<Vec<u8>> = hex.chars().map(digit).collect();
            let ds = ds?;
            return match ds.len() {
                3 => Some(Rgba::new(ds[0] * 17, ds[1] * 17, ds[2] * 17, 1.0)),
                6 => Some(Rgba::new(ds[0] * 16 + ds[1], ds[2] * 16 + ds[3], ds[4] * 16 + ds[5], 1.0)),
                8 => Some(Rgba::new(ds[0] * 16 + ds[1], ds[2] * 16 + ds[3], ds[4] * 16 + ds[5], f32::from(ds[6] * 16 + ds[7]) / 255.0)),
                _ => None,
            };
        }
        let lower = s.to_ascii_lowercase();
        if let Some(args) = lower.strip_prefix("rgba(").or_else(|| lower.strip_prefix("rgb(")).and_then(|r| r.strip_suffix(')')) {
            let parts: Vec<&str> = args.split(',').map(str::trim).collect();
            if parts.len() < 3 {
                return None;
            }
            let ch = |i: usize| parts[i].parse::<f32>().ok().map(|v| v.clamp(0.0, 255.0).round() as u8);
            let a = parts.get(3).and_then(|a| a.parse::<f32>().ok()).unwrap_or(1.0).clamp(0.0, 1.0);
            return Some(Rgba::new(ch(0)?, ch(1)?, ch(2)?, a));
        }
        match lower.as_str() {
            "white" => Some(Rgba::WHITE),
            "black" => Some(Rgba::BLACK),
            "red" => Some(Rgba::new(255, 0, 0, 1.0)),
            "green" => Some(Rgba::new(0, 128, 0, 1.0)),
            "blue" => Some(Rgba::new(0, 0, 255, 1.0)),
            "yellow" => Some(Rgba::new(255, 255, 0, 1.0)),
            "transparent" => Some(Rgba::new(0, 0, 0, 0.0)),
            _ => None,
        }
    }

    /// The same colour with its alpha multiplied by `factor`.
    pub fn faded(self, factor: f64) -> Rgba {
        Rgba { a: (f64::from(self.a) * factor).clamp(0.0, 1.0) as f32, ..self }
    }
}

/// The horizontal anchoring of drawn text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HAlign {
    Left,
    Center,
    Right,
}

impl HAlign {
    pub fn parse(s: &str) -> HAlign {
        match s {
            "left" => HAlign::Left,
            "right" => HAlign::Right,
            _ => HAlign::Center,
        }
    }
}

/// How a line of text is drawn.
#[derive(Debug, Clone, Copy)]
pub struct TextStyle<'a> {
    pub family: &'a str,
    /// Size in surface units.
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    pub color: Rgba,
    pub align: HAlign,
}

/// The drawing primitives the renderer needs.
pub trait Surface {
    fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: Rgba);
    fn stroke_rect(&mut self, x: f64, y: f64, w: f64, h: f64, line: f64, color: Rgba);
    /// Draws one line of text: `x` is its left edge, centre or right edge (`style.align`), `y` its vertical centre.
    fn draw_text(&mut self, text: &str, x: f64, y: f64, style: &TextStyle);
    /// The width of one line of text.
    fn measure_text(&mut self, text: &str, style: &TextStyle) -> f64;
    /// Restricts the drawing to a rectangle until [`Surface::pop_clip`].
    fn push_clip(&mut self, x: f64, y: f64, w: f64, h: f64);
    fn pop_clip(&mut self);
}

/// A rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The largest rectangle with the aspect ratio of a `comp_w` x `comp_h` composition that fits in the
/// `avail_w` x `avail_h` area at `(x, y)`, centred, leaving `margin` around it.
pub fn fit_rect(x: f64, y: f64, avail_w: f64, avail_h: f64, comp_w: f64, comp_h: f64, margin: f64) -> Rect {
    let aw = (avail_w - 2.0 * margin).max(1.0);
    let ah = (avail_h - 2.0 * margin).max(1.0);
    let scale = (aw / comp_w.max(1.0)).min(ah / comp_h.max(1.0));
    let (w, h) = (comp_w * scale, comp_h * scale);
    Rect { x: x + (avail_w - w) / 2.0, y: y + (avail_h - h) / 2.0, w, h }
}

/// The strings of the placeholder frame (the engine has no resources of its own).
#[derive(Debug, Clone, Copy)]
pub struct Labels<'a> {
    /// Shown under the name of a video clip: « Preview unavailable ».
    pub no_preview: &'a str,
    /// The name of a title clip without text.
    pub empty_text: &'a str,
}

impl Default for Labels<'_> {
    fn default() -> Self {
        Labels { no_preview: "No video preview", empty_text: "Text" }
    }
}

/// The clips on screen at `frame`, bottom layer first, with their track kind.
pub fn visible_clips(tl: &Timeline, frame: f64) -> Vec<(&Clip, TrackKind)> {
    let mut out = Vec::new();
    for t in &tl.tracks {
        let kind = t.track_kind();
        if kind != TrackKind::Video && kind != TrackKind::Subtitle {
            continue;
        }
        for c in &t.clips {
            if c.covers(frame) {
                out.push((c, kind));
            }
        }
    }
    out
}

/// Draws the frame at `frame` into `dest`, the box the composition (`comp_w` x `comp_h` pixels) is scaled into.
pub fn render_frame(s: &mut dyn Surface, dest: Rect, comp: (f64, f64), tl: &Timeline, media: &[MediaItem], frame: f64, labels: &Labels) {
    let scale = dest.w / comp.0.max(1.0);
    s.fill_rect(dest.x, dest.y, dest.w, dest.h, Rgba::BLACK);
    s.push_clip(dest.x, dest.y, dest.w, dest.h);
    let mut poster_row = 0usize;
    for (clip, _kind) in visible_clips(tl, frame) {
        let opacity = clip.transform.as_ref().map_or(100.0, |t| t.opacity) / 100.0;
        let alpha = (opacity * fade_multiplier(clip, frame)).clamp(0.0, 1.0);
        if alpha <= 0.0 {
            continue;
        }
        match &clip.text {
            Some(text) => draw_text_clip(s, text, dest, comp, scale, alpha, labels),
            None => {
                let item = media.iter().find(|m| m.id == clip.media_id);
                draw_poster(s, &Poster { clip, item, dest, scale, alpha, row: poster_row }, labels);
                poster_row += 1;
            }
        }
    }
    s.pop_clip();
}

/// Draws a title clip: centred on the composition plus its offset, a box behind it, an outline, then the fill.
fn draw_text_clip(s: &mut dyn Surface, t: &ClipText, dest: Rect, comp: (f64, f64), scale: f64, alpha: f64, labels: &Labels) {
    let size = if t.font_size > 0.0 { t.font_size } else { 48.0 } * scale;
    let family = if t.font_family.is_empty() { "sans-serif" } else { t.font_family.as_str() };
    let align = HAlign::parse(&t.align);
    let color = Rgba::parse(&t.color).unwrap_or(Rgba::WHITE).faded(alpha);
    let style = TextStyle { family, size, bold: t.bold, italic: t.italic, color, align };
    let cx = dest.x + comp.0 * scale / 2.0 + t.x * scale;
    let cy = dest.y + comp.1 * scale / 2.0 + t.y * scale;
    let content = if t.content.is_empty() { labels.empty_text } else { t.content.as_str() };
    let lines: Vec<&str> = content.split('\n').collect();
    let lh = size * 1.2;
    if let Some(bg) = t.background.as_deref().and_then(Rgba::parse) {
        let max_w = lines.iter().map(|l| s.measure_text(l, &style)).fold(0.0, f64::max);
        let (pad_x, pad_y) = (size * 0.4, size * 0.25);
        let (bw, bh) = (max_w + pad_x * 2.0, lines.len() as f64 * lh + pad_y * 2.0);
        let bx = match align {
            HAlign::Left => cx - pad_x,
            HAlign::Right => cx - bw + pad_x,
            HAlign::Center => cx - bw / 2.0,
        };
        s.fill_rect(bx, cy - bh / 2.0, bw, bh, bg.faded(alpha));
    }
    let outline = t.stroke_width.unwrap_or(0.0) * scale;
    let stroke_color = t.stroke_color.as_deref().and_then(Rgba::parse).unwrap_or(Rgba::BLACK).faded(alpha);
    let n = lines.len() as f64;
    for (i, line) in lines.iter().enumerate() {
        let ly = cy + (i as f64 - (n - 1.0) / 2.0) * lh;
        if outline > 0.0 {
            // The surface has no text stroke: the outline is the line drawn around the glyphs at eight offsets.
            let r = outline / 2.0;
            let d = r * std::f64::consts::FRAC_1_SQRT_2;
            let ring = [(r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r), (d, d), (-d, d), (d, -d), (-d, -d)];
            let outline_style = TextStyle { color: stroke_color, ..style };
            for (dx, dy) in ring {
                s.draw_text(line, cx + dx, ly + dy, &outline_style);
            }
        }
        s.draw_text(line, cx, ly, &style);
    }
}

/// What [`draw_poster`] draws: the clip and its bin entry, the frame box, the scale, the opacity, and which
/// stacked poster this is (their labels are drawn one under the other).
#[derive(Clone, Copy)]
struct Poster<'a> {
    clip: &'a Clip,
    item: Option<&'a MediaItem>,
    dest: Rect,
    scale: f64,
    alpha: f64,
    row: usize,
}

/// The poster frame of a media clip: a panel over the whole frame (scaled and moved by the clip's transform)
/// that names the clip and says why there is no picture.
fn draw_poster(s: &mut dyn Surface, p: &Poster, labels: &Labels) {
    let Poster { clip, item, dest, scale, alpha, row } = *p;
    let tf = clip.transform.as_ref();
    let k = tf.map_or(1.0, |t| t.scale).max(0.01);
    let (ox, oy) = tf.map_or((0.0, 0.0), |t| (t.x * scale, t.y * scale));
    let (w, h) = (dest.w * k, dest.h * k);
    let (x, y) = (dest.x + (dest.w - w) / 2.0 + ox, dest.y + (dest.h - h) / 2.0 + oy);
    let kind = item.map_or(MediaKind::Video, MediaItem::kind);
    let (fill, edge) = match kind {
        MediaKind::Image => (Rgba::new(0x2d, 0x3b, 0x2d, 1.0), Rgba::new(0x5f, 0x8f, 0x5f, 1.0)),
        _ => (Rgba::new(0x1e, 0x29, 0x42, 1.0), Rgba::new(0x4a, 0x5f, 0x8f, 1.0)),
    };
    s.fill_rect(x, y, w, h, fill.faded(alpha));
    s.stroke_rect(x, y, w, h, 1.0, edge.faded(alpha));
    let name = clip_label(clip, item, labels);
    let size = (dest.h * 0.07).clamp(10.0, 40.0);
    let cy = y + h / 2.0 + row as f64 * size * 2.6;
    let name_style = TextStyle { family: "sans-serif", size, bold: true, italic: false, color: Rgba::WHITE.faded(alpha), align: HAlign::Center };
    s.draw_text(&name, x + w / 2.0, cy, &name_style);
    let note_style = TextStyle { family: "sans-serif", size: size * 0.6, bold: false, italic: true, color: Rgba::new(0xb8, 0xc4, 0xe0, 1.0).faded(alpha), align: HAlign::Center };
    s.draw_text(labels.no_preview, x + w / 2.0, cy + size * 1.1, &note_style);
}

/// The name a clip shows on the timeline: its text, its media's name, or the start of its id.
pub fn clip_label(clip: &Clip, item: Option<&MediaItem>, labels: &Labels) -> String {
    if let Some(t) = &clip.text {
        let first = t.content.lines().next().unwrap_or("").trim();
        return if first.is_empty() { labels.empty_text.to_string() } else { first.to_string() };
    }
    match item {
        Some(m) if !m.original_name.is_empty() => m.original_name.clone(),
        _ => clip.id.chars().take(8).collect(),
    }
}

/// A deterministic waveform for an audio clip: `n` peaks in 0.12..=1.0 derived from `seed` (the engine cannot
/// decode the audio, so the timeline shows a stand-in that is stable from one paint to the next).
pub fn waveform_placeholder(seed: &str, n: usize) -> Vec<f32> {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in seed.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    let phase = (h % 1000) as f64 / 1000.0 * std::f64::consts::TAU;
    (0..n)
        .map(|i| {
            let t = i as f64;
            let v = 0.55 + 0.25 * (t * 0.35 + phase).sin() + 0.15 * (t * 0.91 + phase * 2.0).sin() + 0.1 * (t * 2.3 + phase * 3.0).sin();
            v.clamp(0.12, 1.0) as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::{Track, TrackKind};

    #[derive(Default)]
    struct Rec {
        ops: Vec<String>,
    }

    impl Surface for Rec {
        fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64, c: Rgba) {
            self.ops.push(format!("fill {x:.0},{y:.0} {w:.0}x{h:.0} #{:02x}{:02x}{:02x} a{:.2}", c.r, c.g, c.b, c.a));
        }
        fn stroke_rect(&mut self, _x: f64, _y: f64, _w: f64, _h: f64, _l: f64, _c: Rgba) {
            self.ops.push("stroke".into());
        }
        fn draw_text(&mut self, text: &str, x: f64, y: f64, st: &TextStyle) {
            self.ops.push(format!("text '{text}' {x:.0},{y:.0} size{:.0} a{:.2}", st.size, st.color.a));
        }
        fn measure_text(&mut self, text: &str, st: &TextStyle) -> f64 {
            text.chars().count() as f64 * st.size * 0.5
        }
        fn push_clip(&mut self, _x: f64, _y: f64, _w: f64, _h: f64) {
            self.ops.push("push".into());
        }
        fn pop_clip(&mut self) {
            self.ops.push("pop".into());
        }
    }

    fn timeline() -> Timeline {
        let mut tl = Timeline::default();
        let mut v = Track::new("v", TrackKind::Video, "Video");
        v.clips.push(Clip::media("c1", "m1", "v", 0.0, 100.0));
        let mut sub = Track::new("s", TrackKind::Subtitle, "Titles");
        let mut t = Clip::media("t1", "", "s", 20.0, 40.0);
        t.text = Some(ClipText::titled("Hello"));
        sub.clips.push(t);
        let mut a = Track::new("a", TrackKind::Audio, "Audio");
        a.clips.push(Clip::media("au", "m2", "a", 0.0, 100.0));
        tl.tracks = vec![v, sub, a];
        tl
    }

    fn media() -> Vec<MediaItem> {
        vec![MediaItem { original_name: "intro.mp4".into(), ..MediaItem::placeholder("m1", MediaKind::Video) }]
    }

    #[test]
    fn colours_parse_like_css() {
        assert_eq!(Rgba::parse("#fff"), Some(Rgba::WHITE));
        assert_eq!(Rgba::parse("#1a73e8"), Some(Rgba::new(0x1a, 0x73, 0xe8, 1.0)));
        assert_eq!(Rgba::parse("#00000080").map(|c| (c.a * 100.0).round()), Some(50.0));
        assert_eq!(Rgba::parse("rgba(255, 0, 0, 0.5)"), Some(Rgba::new(255, 0, 0, 0.5)));
        assert_eq!(Rgba::parse("rgb(1,2,3)"), Some(Rgba::new(1, 2, 3, 1.0)));
        assert_eq!(Rgba::parse("white"), Some(Rgba::WHITE));
        assert_eq!(Rgba::parse("#12"), None);
        assert_eq!(Rgba::parse("nonsense"), None);
    }

    #[test]
    fn the_composition_fits_the_monitor() {
        let r = fit_rect(0.0, 0.0, 800.0, 400.0, 1920.0, 1080.0, 10.0);
        assert!((r.h - 380.0).abs() < 1e-9, "height-bound: {r:?}");
        assert!((r.w / r.h - 1920.0 / 1080.0).abs() < 1e-9);
        assert!((r.x - (800.0 - r.w) / 2.0).abs() < 1e-9);
        let r = fit_rect(0.0, 0.0, 200.0, 800.0, 1920.0, 1080.0, 0.0);
        assert!((r.w - 200.0).abs() < 1e-9);
    }

    #[test]
    fn only_the_layers_on_screen_are_drawn_bottom_first() {
        let tl = timeline();
        let at = |f: f64| visible_clips(&tl, f).iter().map(|(c, _)| c.id.clone()).collect::<Vec<_>>();
        assert_eq!(at(10.0), ["c1"]);
        assert_eq!(at(30.0), ["c1", "t1"]);
        assert_eq!(at(60.0), ["c1"], "the end frame is exclusive");
        assert!(at(100.0).is_empty());
    }

    #[test]
    fn a_video_clip_shows_its_poster_and_a_title_its_text() {
        let tl = timeline();
        let mut rec = Rec::default();
        render_frame(&mut rec, Rect { x: 0.0, y: 0.0, w: 960.0, h: 540.0 }, (1920.0, 1080.0), &tl, &media(), 30.0, &Labels::default());
        let ops = rec.ops.join("\n");
        assert!(ops.starts_with("fill 0,0 960x540 #000000 a1.00\npush"));
        assert!(ops.contains("text 'intro.mp4' 480,270"), "{ops}");
        assert!(ops.contains("text 'No video preview'"));
        // The outline: eight offset copies in the stroke colour, then the fill (at the exact centre).
        assert_eq!(ops.matches("text 'Hello'").count(), 9);
        assert!(ops.contains("text 'Hello' 480,270 size36"), "{ops}");
        assert!(ops.ends_with("pop"));
    }

    #[test]
    fn fades_and_opacity_drive_the_alpha() {
        let mut tl = timeline();
        tl.clip_mut("t1").unwrap().fade_in = Some(10.0);
        let mut rec = Rec::default();
        render_frame(&mut rec, Rect { x: 0.0, y: 0.0, w: 960.0, h: 540.0 }, (1920.0, 1080.0), &tl, &media(), 25.0, &Labels::default());
        assert!(rec.ops.iter().any(|o| o.starts_with("text 'Hello' 480,270") && o.ends_with("a0.50")), "{:?}", rec.ops);
        // Fully transparent clips are skipped.
        tl.clip_mut("c1").unwrap().transform = Some(crate::timeline::Transform { opacity: 0.0, ..Default::default() });
        let mut rec = Rec::default();
        render_frame(&mut rec, Rect { x: 0.0, y: 0.0, w: 960.0, h: 540.0 }, (1920.0, 1080.0), &tl, &media(), 25.0, &Labels::default());
        assert!(!rec.ops.iter().any(|o| o.contains("intro.mp4")));
    }

    #[test]
    fn a_title_with_a_box_measures_its_lines() {
        let mut tl = Timeline::default();
        let mut s = Track::new("s", TrackKind::Subtitle, "T");
        let mut c = Clip::media("t", "", "s", 0.0, 10.0);
        let mut text = ClipText::titled("ab\nabcdef");
        text.stroke_width = None;
        text.background = Some("#000000".into());
        c.text = Some(text);
        s.clips.push(c);
        tl.tracks.push(s);
        let mut rec = Rec::default();
        render_frame(&mut rec, Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1080.0 }, (1920.0, 1080.0), &tl, &[], 0.0, &Labels::default());
        // Two lines, no outline: black frame, the box, two texts.
        assert_eq!(rec.ops.iter().filter(|o| o.starts_with("fill")).count(), 2);
        assert_eq!(rec.ops.iter().filter(|o| o.starts_with("text")).count(), 2);
    }

    #[test]
    fn labels_and_waveforms_are_stable() {
        let tl = timeline();
        let l = Labels::default();
        assert_eq!(clip_label(tl.clip("t1").unwrap(), None, &l), "Hello");
        assert_eq!(clip_label(tl.clip("c1").unwrap(), media().first(), &l), "intro.mp4");
        assert_eq!(clip_label(tl.clip("au").unwrap(), None, &l), "au");
        let a = waveform_placeholder("clip-1", 64);
        assert_eq!(a, waveform_placeholder("clip-1", 64));
        assert_ne!(a, waveform_placeholder("clip-2", 64));
        assert!(a.iter().all(|v| (0.12..=1.0).contains(v)));
    }
}
