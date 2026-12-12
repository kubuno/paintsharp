//! CSS colours, enough for what the editor stores (`#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`,
//! `transparent` and a few names).

/// A colour with straight (non pre-multiplied) alpha, 0..=255 per channel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    /// 0.0 (transparent) to 1.0.
    pub a: f64,
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    pub const TRANSPARENT: Rgba = Rgba { r: 0, g: 0, b: 0, a: 0.0 };

    pub fn with_alpha(self, a: f64) -> Self {
        Self { a, ..self }
    }

    /// `#rrggbb` (alpha dropped).
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// Parses a CSS colour; `None` when the text is not one this editor writes.
pub fn parse_color(text: &str) -> Option<Rgba> {
    let t = text.trim().to_ascii_lowercase();
    if let Some(hex) = t.strip_prefix('#') {
        let h = |s: &str| u8::from_str_radix(s, 16).ok();
        return match hex.len() {
            3 => {
                let d = |i: usize| h(&hex[i..i + 1]).map(|v| v * 17);
                Some(Rgba::rgb(d(0)?, d(1)?, d(2)?))
            }
            6 => Some(Rgba::rgb(h(&hex[0..2])?, h(&hex[2..4])?, h(&hex[4..6])?)),
            8 => Some(Rgba { r: h(&hex[0..2])?, g: h(&hex[2..4])?, b: h(&hex[4..6])?, a: f64::from(h(&hex[6..8])?) / 255.0 }),
            _ => None,
        };
    }
    if let Some(args) = t.strip_prefix("rgba(").or_else(|| t.strip_prefix("rgb(")).and_then(|s| s.strip_suffix(')')) {
        let parts: Vec<&str> = args.split(',').map(str::trim).collect();
        if parts.len() < 3 {
            return None;
        }
        let c = |s: &str| s.parse::<f64>().ok().map(|v| v.round().clamp(0.0, 255.0) as u8);
        let a = parts.get(3).and_then(|s| s.parse::<f64>().ok()).unwrap_or(1.0).clamp(0.0, 1.0);
        return Some(Rgba { r: c(parts[0])?, g: c(parts[1])?, b: c(parts[2])?, a });
    }
    match t.as_str() {
        "transparent" | "none" => Some(Rgba::TRANSPARENT),
        "white" => Some(Rgba::rgb(255, 255, 255)),
        "black" => Some(Rgba::rgb(0, 0, 0)),
        "red" => Some(Rgba::rgb(255, 0, 0)),
        "green" => Some(Rgba::rgb(0, 128, 0)),
        "blue" => Some(Rgba::rgb(0, 0, 255)),
        "gray" | "grey" => Some(Rgba::rgb(128, 128, 128)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_rgb_and_names_parse() {
        assert_eq!(parse_color("#1a1a2e"), Some(Rgba::rgb(0x1a, 0x1a, 0x2e)));
        assert_eq!(parse_color("#fff"), Some(Rgba::rgb(255, 255, 255)));
        assert_eq!(parse_color("rgba(255, 0, 0, 0.5)"), Some(Rgba { r: 255, g: 0, b: 0, a: 0.5 }));
        assert_eq!(parse_color("transparent"), Some(Rgba::TRANSPARENT));
        assert_eq!(parse_color("#12345"), None);
        assert_eq!(parse_color("nonsense"), None);
        assert_eq!(parse_color("#4a90e8").map(Rgba::to_hex).as_deref(), Some("#4a90e8"));
    }
}
