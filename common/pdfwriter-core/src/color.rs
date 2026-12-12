//! Colours as the web editor stores them (`#rgb`, `#rrggbb`, `#rrggbbaa`, a few CSS names).

/// A colour with straight alpha, every channel in `0..=1`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const BLACK: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    pub const WHITE: Rgba = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };

    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub fn from_bytes(r: u8, g: u8, b: u8) -> Self {
        Self { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
    }

    /// Parses `#rgb`, `#rrggbb`, `#rrggbbaa` (the `#` is optional) and `transparent` / `none`.
    pub fn parse(text: &str) -> Option<Rgba> {
        let t = text.trim();
        match t.to_ascii_lowercase().as_str() {
            "" | "none" => return None,
            "transparent" => return Some(Rgba::new(0.0, 0.0, 0.0, 0.0)),
            "black" => return Some(Rgba::BLACK),
            "white" => return Some(Rgba::WHITE),
            "red" => return Some(Rgba::from_bytes(255, 0, 0)),
            "blue" => return Some(Rgba::from_bytes(0, 0, 255)),
            "yellow" => return Some(Rgba::from_bytes(255, 255, 0)),
            "green" => return Some(Rgba::from_bytes(0, 128, 0)),
            _ => {}
        }
        let hex = t.trim_start_matches('#');
        let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
        match hex.len() {
            3 => {
                let n = |i: usize| u8::from_str_radix(hex.get(i..i + 1)?, 16).ok().map(|v| v * 17);
                Some(Rgba::from_bytes(n(0)?, n(1)?, n(2)?))
            }
            6 => Some(Rgba::from_bytes(byte(0)?, byte(2)?, byte(4)?)),
            8 => {
                let mut c = Rgba::from_bytes(byte(0)?, byte(2)?, byte(4)?);
                c.a = byte(6)? as f32 / 255.0;
                Some(c)
            }
            _ => None,
        }
    }

    /// The same colour with its alpha multiplied by `factor`.
    pub fn faded(self, factor: f64) -> Rgba {
        Rgba { a: (self.a as f64 * factor.clamp(0.0, 1.0)) as f32, ..self }
    }

    /// `#rrggbb` (alpha dropped).
    pub fn to_hex(self) -> String {
        let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", b(self.r), b(self.g), b(self.b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_forms_the_web_stores() {
        assert_eq!(Rgba::parse("#ff0000"), Some(Rgba::from_bytes(255, 0, 0)));
        assert_eq!(Rgba::parse("#0f0"), Some(Rgba::from_bytes(0, 255, 0)));
        assert_eq!(Rgba::parse("1a73e8").map(Rgba::to_hex).as_deref(), Some("#1a73e8"));
        assert_eq!(Rgba::parse("#00000080").map(|c| (c.a * 255.0).round() as u8), Some(128));
        assert_eq!(Rgba::parse("none"), None);
        assert_eq!(Rgba::parse("#12"), None);
    }
}
