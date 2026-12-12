//! Code-behind of the New image dialog (`new_document_dialog.kbview`): the size in pixels and the background of a
//! blank document.

use kubuno_desktop::prelude::*;
use kubuno_paintsharp_layer_core::editor::Editor;

use crate::Resources;

/// What the dialog returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDocument {
    pub width: u32,
    pub height: u32,
    /// `white`, `black` or `transparent`.
    pub background: String,
}

impl NewDocument {
    /// The background as the first layer's colour (straight RGBA).
    pub fn color(&self) -> [u8; 4] {
        match self.background.as_str() {
            "black" => [0, 0, 0, 255],
            "transparent" => [0, 0, 0, 0],
            _ => [255, 255, 255, 255],
        }
    }

    /// A blank document of this size and background (`None` when the size is out of range).
    pub fn editor(&self) -> Option<Editor> {
        Editor::new_blank(self.width, self.height, self.color()).ok()
    }
}

#[kubuno_desktop::view("new_document_dialog.kbview")]
pub struct NewDocumentDialog {
    #[bind]
    doc_width: f64,
    #[bind]
    doc_height: f64,
    #[bind]
    background: String,
    #[bind]
    backgrounds: Rows,
}

impl NewDocumentDialog {
    pub fn new() -> Self {
        let rows = [("white", Resources::new_doc_white()), ("black", Resources::new_doc_black()), ("transparent", Resources::new_doc_transparent())];
        let mut dialog = Self {
            doc_width: 1280.0,
            doc_height: 720.0,
            background: "white".into(),
            backgrounds: Rows::from(rows.iter().map(|(v, l)| Row::new().with("Value", Value::Str((*v).into())).with("Label", Value::Str(l.to_string()))).collect::<Vec<_>>()),
            ..Self::default()
        };
        dialog.initialize_component();
        dialog
    }

    /// Asks; `None` when cancelled.
    pub fn ask(owner: &dyn AsForm) -> Option<NewDocument> {
        let mut d = Self::new();
        (d.show_dialog(owner) == DialogResult::Ok).then(|| NewDocument {
            width: d.doc_width.round().clamp(1.0, 16000.0) as u32,
            height: d.doc_height.round().clamp(1.0, 16000.0) as u32,
            background: d.background.clone(),
        })
    }

    fn ok_click(&mut self) {
        self.set_dialog_result(DialogResult::Ok);
        self.close();
    }

    fn cancel_click(&mut self) {
        self.set_dialog_result(DialogResult::Cancel);
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_background_picks_the_first_layer_colour() {
        let d = |b: &str| NewDocument { width: 8, height: 4, background: b.into() };
        assert_eq!(d("white").color(), [255, 255, 255, 255]);
        assert_eq!(d("black").color(), [0, 0, 0, 255]);
        assert_eq!(d("transparent").color()[3], 0);
        let e = d("white").editor().expect("editor");
        assert_eq!((e.width(), e.height()), (8, 4));
    }
}
