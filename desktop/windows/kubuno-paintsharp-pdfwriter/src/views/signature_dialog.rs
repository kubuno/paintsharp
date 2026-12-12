//! Code-behind of « Draw your signature » (`signature_dialog.kbview`, the web's `PdfSignatureDialog`): the drawing
//! comes back as an SVG path and the ink colour.

use kubuno_desktop::prelude::*;

use crate::controls::signature_pad::SignaturePad;

#[kubuno_desktop::view("signature_dialog.kbview")]
pub struct SignatureDialog {
    #[control]
    pad: Custom<SignaturePad>,
    #[bind]
    ink: String,
    #[bind]
    can_use: bool,
}

/// What the dialog returns: the SVG path of the strokes and the ink colour.
#[derive(Debug, Clone, PartialEq)]
pub struct Signature {
    pub path: String,
    pub color: String,
}

impl SignatureDialog {
    pub fn new() -> Self {
        let mut dialog = Self { ink: "#000000".into(), can_use: false, ..Self::default() };
        dialog.initialize_component();
        dialog
    }

    /// Asks the user to draw; `None` when cancelled.
    pub fn ask(owner: &dyn AsForm) -> Option<Signature> {
        let mut d = Self::new();
        if d.show_dialog(owner) != DialogResult::Ok {
            return None;
        }
        let path = d.pad.with_ref(|p| p.path()).flatten()?;
        Some(Signature { path, color: d.ink.clone() })
    }

    fn pad_changed(&mut self) {
        self.can_use = self.pad.with_ref(|p| p.has_ink()).unwrap_or(false);
    }

    fn ink_changed(&mut self, e: &TextChangedEventArgs) {
        if !e.new.is_empty() {
            self.ink = e.new.clone();
            let ink = self.ink.clone();
            self.pad.with(|p| p.set_ink(&ink));
        }
    }

    fn clear_click(&mut self) {
        self.pad.with(|p| p.clear());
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
