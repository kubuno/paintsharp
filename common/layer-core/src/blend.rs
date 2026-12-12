//! Blend modes, ported from the web editor's compositing shader (`web/src/layer/renderer/shaders.ts`,
//! `FRAG_COMPOSITE`): the same formulas, on straight colours in [0, 1].

/// A layer blend mode (`blendMode` of the layer tree).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    Difference,
    ColorDodge,
    ColorBurn,
    SoftLight,
    HardLight,
    LinearDodge,
    LinearBurn,
    VividLight,
    LinearLight,
    PinLight,
    Exclusion,
    Subtract,
    Divide,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

/// The modes in the order of the web's menu (`BLEND_KEYS`).
pub const ALL: [BlendMode; 23] = [
    BlendMode::Normal,
    BlendMode::Darken,
    BlendMode::Multiply,
    BlendMode::ColorBurn,
    BlendMode::LinearBurn,
    BlendMode::Lighten,
    BlendMode::Screen,
    BlendMode::ColorDodge,
    BlendMode::LinearDodge,
    BlendMode::Overlay,
    BlendMode::SoftLight,
    BlendMode::HardLight,
    BlendMode::VividLight,
    BlendMode::LinearLight,
    BlendMode::PinLight,
    BlendMode::Difference,
    BlendMode::Exclusion,
    BlendMode::Subtract,
    BlendMode::Divide,
    BlendMode::Hue,
    BlendMode::Saturation,
    BlendMode::Color,
    BlendMode::Luminosity,
];

impl BlendMode {
    /// The mode of a stored key; an unknown key (`pass-through`, `dissolve`...) blends as Normal, as the web does.
    pub fn from_key(key: &str) -> BlendMode {
        ALL.iter().copied().find(|m| m.key() == key).unwrap_or(BlendMode::Normal)
    }

    /// The key stored in documents.
    pub fn key(self) -> &'static str {
        match self {
            BlendMode::Normal => "normal",
            BlendMode::Multiply => "multiply",
            BlendMode::Screen => "screen",
            BlendMode::Overlay => "overlay",
            BlendMode::Darken => "darken",
            BlendMode::Lighten => "lighten",
            BlendMode::Difference => "difference",
            BlendMode::ColorDodge => "color-dodge",
            BlendMode::ColorBurn => "color-burn",
            BlendMode::SoftLight => "soft-light",
            BlendMode::HardLight => "hard-light",
            BlendMode::LinearDodge => "linear-dodge",
            BlendMode::LinearBurn => "linear-burn",
            BlendMode::VividLight => "vivid-light",
            BlendMode::LinearLight => "linear-light",
            BlendMode::PinLight => "pin-light",
            BlendMode::Exclusion => "exclusion",
            BlendMode::Subtract => "subtract",
            BlendMode::Divide => "divide",
            BlendMode::Hue => "hue",
            BlendMode::Saturation => "saturation",
            BlendMode::Color => "color",
            BlendMode::Luminosity => "luminosity",
        }
    }
}

type Rgb = [f32; 3];

fn each(b: Rgb, l: Rgb, f: impl Fn(f32, f32) -> f32) -> Rgb {
    [f(b[0], l[0]), f(b[1], l[1]), f(b[2], l[2])]
}

fn overlay(b: Rgb, l: Rgb) -> Rgb {
    each(b, l, |b, l| if b < 0.5 { 2.0 * b * l } else { 1.0 - 2.0 * (1.0 - b) * (1.0 - l) })
}

fn soft(b: Rgb, l: Rgb) -> Rgb {
    each(b, l, |b, l| if l < 0.5 { 2.0 * b * l + b * b * (1.0 - 2.0 * l) } else { 2.0 * b * (1.0 - l) + b.sqrt() * (2.0 * l - 1.0) })
}

fn vivid(b: Rgb, l: Rgb) -> Rgb {
    each(b, l, |b, l| {
        if l < 0.5 {
            1.0 - ((1.0 - b) / (2.0 * l).max(1e-4)).min(1.0)
        } else {
            (b / (2.0 * (1.0 - l)).max(1e-4)).min(1.0)
        }
    })
}

fn pin(b: Rgb, l: Rgb) -> Rgb {
    each(b, l, |b, l| if l < 0.5 { b.min(2.0 * l) } else { b.max(2.0 * (l - 0.5)) })
}

fn lum(c: Rgb) -> f32 {
    c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11
}

fn clip_color(mut c: Rgb) -> Rgb {
    let l = lum(c);
    let n = c[0].min(c[1]).min(c[2]);
    let x = c[0].max(c[1]).max(c[2]);
    if n < 0.0 {
        let d = (l - n).max(1e-5);
        c = c.map(|v| l + (v - l) * l / d);
    }
    if x > 1.0 {
        let d = (x - l).max(1e-5);
        c = c.map(|v| l + (v - l) * (1.0 - l) / d);
    }
    c
}

fn set_lum(c: Rgb, l: f32) -> Rgb {
    let d = l - lum(c);
    clip_color([c[0] + d, c[1] + d, c[2] + d])
}

fn sat(c: Rgb) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

fn set_sat(c: Rgb, s: f32) -> Rgb {
    let mn = c[0].min(c[1]).min(c[2]);
    let mx = c[0].max(c[1]).max(c[2]);
    let rg = mx - mn;
    if rg > 0.0 {
        c.map(|v| (v - mn) / rg * s)
    } else {
        [0.0; 3]
    }
}

/// The blended colour of `layer` over `base` (both straight, in [0, 1]); alpha is handled by the caller.
pub fn blend_rgb(mode: BlendMode, b: Rgb, l: Rgb) -> Rgb {
    use BlendMode::*;
    match mode {
        Normal => l,
        Multiply => each(b, l, |b, l| b * l),
        Screen => each(b, l, |b, l| b + l - b * l),
        Overlay => overlay(b, l),
        Darken => each(b, l, f32::min),
        Lighten => each(b, l, f32::max),
        Difference => each(b, l, |b, l| (b - l).abs()),
        ColorDodge => each(b, l, |b, l| (b / (1.0 - l).max(0.001)).clamp(0.0, 1.0)),
        ColorBurn => each(b, l, |b, l| 1.0 - ((1.0 - b) / l.max(0.001)).clamp(0.0, 1.0)),
        SoftLight => soft(b, l),
        HardLight => overlay(l, b),
        LinearDodge => each(b, l, |b, l| (b + l).min(1.0)),
        LinearBurn => each(b, l, |b, l| (b + l - 1.0).max(0.0)),
        VividLight => vivid(b, l),
        LinearLight => each(b, l, |b, l| (b + 2.0 * l - 1.0).clamp(0.0, 1.0)),
        PinLight => pin(b, l),
        Exclusion => each(b, l, |b, l| b + l - 2.0 * b * l),
        Subtract => each(b, l, |b, l| (b - l).max(0.0)),
        Divide => each(b, l, |b, l| (b / l.max(1e-4)).clamp(0.0, 1.0)),
        Hue => set_lum(set_sat(l, sat(b)), lum(b)),
        Saturation => set_lum(set_sat(b, sat(l)), lum(b)),
        Color => set_lum(l, lum(b)),
        Luminosity => set_lum(b, lum(l)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip_and_unknown_is_normal() {
        for m in ALL {
            assert_eq!(BlendMode::from_key(m.key()), m);
        }
        assert_eq!(BlendMode::from_key("pass-through"), BlendMode::Normal);
    }

    #[test]
    fn the_basic_modes_match_their_formulas() {
        let b = [0.5, 0.25, 1.0];
        let l = [0.5, 0.5, 0.5];
        assert_eq!(blend_rgb(BlendMode::Multiply, b, l), [0.25, 0.125, 0.5]);
        assert_eq!(blend_rgb(BlendMode::Screen, b, l), [0.75, 0.625, 1.0]);
        assert_eq!(blend_rgb(BlendMode::Normal, b, l), l);
        // Overlay: dark base multiplies, light base screens.
        let o = blend_rgb(BlendMode::Overlay, [0.25; 3], [0.5; 3]);
        assert!((o[0] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn component_modes_keep_the_luminance_of_the_base() {
        let b = [0.2, 0.4, 0.6];
        let c = blend_rgb(BlendMode::Color, b, [0.9, 0.1, 0.1]);
        assert!((lum(c) - lum(b)).abs() < 1e-4);
    }
}
