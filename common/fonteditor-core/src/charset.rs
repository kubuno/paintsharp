//! The character set of the overview grid: the FontForge-style template cells of the web editor
//! (`editor/constants.ts`, `SECTIONS`).

/// A section of the overview: a key (the resource name of its title on each client) and its code points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub key: &'static str,
    pub cps: Vec<u32>,
}

fn range(a: u32, b: u32) -> Vec<u32> {
    (a..=b).collect()
}

/// The sections, in the order of the grid.
pub fn sections() -> Vec<Section> {
    let mut punct = Vec::new();
    for r in [(32, 47), (58, 64), (91, 96), (123, 126)] {
        punct.extend(range(r.0, r.1));
    }
    punct.extend([0xA1, 0xBF, 0xAB, 0xBB, 0x2018, 0x2019, 0x201C, 0x201D, 0x2013, 0x2014, 0x2026, 0x20AC]);
    let mut accents: Vec<u32> = range(0xC0, 0xFF).into_iter().filter(|c| *c != 0xD7 && *c != 0xF7).collect();
    accents.extend([0x152, 0x153]);
    vec![
        Section { key: "upper", cps: range(65, 90) },
        Section { key: "lower", cps: range(97, 122) },
        Section { key: "digits", cps: range(48, 57) },
        Section { key: "punct", cps: punct },
        Section { key: "accents", cps: accents },
    ]
}

/// The text a cell shows for `cp` (the space is drawn as a visible mark).
pub fn char_label(cp: u32) -> String {
    if cp == 32 {
        "\u{2423}".to_string()
    } else {
        char::from_u32(cp).map(String::from).unwrap_or_default()
    }
}

/// The U+ notation of `cp` (`U+0041`).
pub fn code_label(cp: u32) -> String {
    format!("U+{cp:04X}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sections_match_the_web_template() {
        let s = sections();
        assert_eq!(s.iter().map(|s| s.key).collect::<Vec<_>>(), ["upper", "lower", "digits", "punct", "accents"]);
        assert_eq!((s[0].cps.len(), s[1].cps.len(), s[2].cps.len()), (26, 26, 10));
        assert_eq!(s[3].cps.len(), 16 + 7 + 6 + 4 + 12);
        assert_eq!(s[4].cps.len(), 62 + 2, "Latin-1 letters without the multiplication and division signs, and the ligatures");
        assert!(!s[4].cps.contains(&0xD7) && !s[4].cps.contains(&0xF7));
    }

    #[test]
    fn labels_show_the_character_and_its_code() {
        assert_eq!(char_label(65), "A");
        assert_eq!(char_label(32), "\u{2423}");
        assert_eq!(code_label(0xE9), "U+00E9");
    }
}
