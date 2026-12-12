//! Local `.kblay` files: what `--file <path>` opens and Ctrl+S writes back. The content is the very file the
//! server keeps for a document (`{ version, layers_structure, view_settings, command_history }`), plus the size of
//! the document, which the server keeps in its row instead.

use std::fmt;
use std::path::Path;

use kubuno_paintsharp_layer_core::editor::Editor;

/// What went wrong reading or writing a local file.
#[derive(Debug)]
pub enum LocalError {
    Io(std::io::Error),
    Document(String),
}

impl fmt::Display for LocalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LocalError::Io(e) => write!(f, "{e}"),
            LocalError::Document(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for LocalError {}

impl From<std::io::Error> for LocalError {
    fn from(e: std::io::Error) -> Self {
        LocalError::Io(e)
    }
}

/// The title a file stands for: its name without the extension.
pub fn title_of(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Opens a local `.kblay` file.
pub fn open(path: &Path) -> Result<Editor, LocalError> {
    let text = std::fs::read_to_string(path)?;
    Editor::open_file(&text, None).map_err(|e| LocalError::Document(e.to_string()))
}

/// Writes the document to `path`: to a sibling temporary file first, so a failed write never destroys the previous
/// version.
pub fn save(path: &Path, editor: &mut Editor) -> Result<(), LocalError> {
    let text = editor.to_file().and_then(|f| f.to_json()).map_err(|e| LocalError::Document(e.to_string()))?;
    let tmp = path.with_extension("kblay.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)?;
    editor.mark_saved();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kubuno_paintsharp_layer_core::brush::BrushParams;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("kubuno-layer-{}-{name}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir.join(name)
    }

    #[test]
    fn a_document_round_trips_through_a_local_file() {
        let path = temp("round.kblay");
        let mut e = Editor::new_blank(64, 48, [255, 255, 255, 255]).expect("editor");
        e.add_layer("Paint");
        e.begin_stroke(BrushParams { size: 10.0, hardness: 100.0, opacity: 100.0, flow: 100.0, color: [0, 128, 0, 255] }, false, 20.0, 20.0);
        e.end_stroke();
        e.set_blend(&e.rows()[0].id.clone(), "multiply");
        assert!(e.is_dirty());
        save(&path, &mut e).expect("save");
        assert!(!e.is_dirty());
        let mut back = open(&path).expect("open");
        assert_eq!((back.width(), back.height()), (64, 48));
        assert_eq!(back.rows()[0].blend, "multiply");
        assert_eq!(back.flat().get(20, 20), e.flat().get(20, 20));
        assert_eq!(title_of(&path), "round");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_broken_file_is_an_error_not_a_panic() {
        let path = temp("broken.kblay");
        std::fs::write(&path, "{ not json").expect("write");
        assert!(matches!(open(&path), Err(LocalError::Document(_))));
        assert!(matches!(open(&temp("missing.kblay")), Err(LocalError::Io(_))));
        let _ = std::fs::remove_file(&path);
    }
}
