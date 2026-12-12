//! A font project in a local `.kbfnt` file (`--file <path>`): read and written in the format the server stores
//! in Drive, so a file saved here opens in the web editor and the reverse.

use std::path::Path;

use kubuno_paintsharp_fonteditor_core::KbfntFile;

/// Reads a `.kbfnt` file.
pub fn read(path: &Path) -> Result<KbfntFile, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    KbfntFile::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes a `.kbfnt` file: to a sibling temporary file first, then renamed over the target, so a failure never
/// leaves a half-written font.
pub fn write(path: &Path, file: &KbfntFile) -> Result<(), String> {
    let text = file.to_text()?;
    let tmp = path.with_extension("kbfnt.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", path.display())
    })
}

/// The document name of a file: its name without the extension.
pub fn title_of(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kubuno_paintsharp_fonteditor_core::{FontData, FontGlyph};

    fn temp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("kubuno-fonteditor-{}-{name}", std::process::id()))
    }

    #[test]
    fn a_file_is_written_and_read_back_with_its_unknown_fields() {
        let path = temp("a.kbfnt");
        std::fs::write(&path, r#"{"version":1,"app":"web","font":{"familyName":"F","styleName":"Regular","unitsPerEm":1000,"ascender":800,"descender":-200,"capHeight":700,"xHeight":500,"glyphs":{},"kerning":[],"note":"keep me"}}"#).expect("seed");
        let mut f = read(&path).expect("read");
        let mut g = FontGlyph::new(65, 600.0);
        g.contours.push(vec![kubuno_paintsharp_fonteditor_core::FontPoint::corner(0.0, 0.0)]);
        f.font.glyphs.insert("65".into(), g);
        write(&path, &f).expect("write");
        let back = read(&path).expect("again");
        assert_eq!(back.font.glyph(65).map(|g| g.advance), Some(600.0));
        assert_eq!(back.extra["app"], "web");
        assert_eq!(back.font.extra["note"], "keep me");
        assert!(!path.with_extension("kbfnt.tmp").exists());
        assert!(title_of(&path).starts_with("kubuno-fonteditor-"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_missing_or_broken_file_is_an_error_with_its_path() {
        let missing = temp("missing.kbfnt");
        assert!(read(&missing).expect_err("missing").contains("missing.kbfnt"));
        let bad = temp("bad.kbfnt");
        std::fs::write(&bad, "nope").expect("seed");
        assert!(read(&bad).is_err());
        let _ = std::fs::remove_file(&bad);
        let _ = KbfntFile::new(FontData::empty("x"));
    }
}
