//! A local animation file (`--file <path>`): the same JSON shape as the server's `GET /animations/:id` answer, read
//! and written whole so a file round-trips with the web editor's data without loss.

use std::path::Path;

use kubuno_paintsharp_keyframe_core::{file, Keyframe};

/// Reads the animation at `path`.
pub fn load(path: &Path) -> Result<Keyframe, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    file::parse(&text)
}

/// Writes `doc` to `path` (through a temporary file, so a failed write never truncates the original).
pub fn save(path: &Path, doc: &Keyframe) -> Result<(), String> {
    let text = file::to_text(doc)?;
    let tmp = path.with_extension("kbanm.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The file name as the document's title, without its extension.
pub fn title_of(path: &Path) -> String {
    path.file_stem().and_then(|s| s.to_str()).unwrap_or("Animation").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_round_trips_through_disk() {
        let dir = std::env::temp_dir().join(format!("kf-local-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("demo.kbanm");
        let doc = file::new_document("Demo", 3);
        save(&path, &doc).expect("save");
        let back = load(&path).expect("load");
        assert_eq!(back, doc);
        assert_eq!(title_of(&path), "demo");
        assert!(load(&dir.join("missing.kbanm")).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
