//! Code-behind of the user control `EditorPage` (`editor_page.kbcontrol`): the editor area of an open document.
//! It is an empty placeholder - the title, what the server returned, and Back - until the editing surface of
//! the FontEditor engine (`kubuno-paintsharp-fonteditor-core`) is ported (desktop phase 2).

use kubuno_desktop::views::prelude::*;

/// The editor area (see the module doc).
#[derive(UserControl, Default)]
#[user_control(view = "editor_page.kbcontrol")]
#[category("Paintsharp")]
#[default_event("BackRequested")]
pub struct EditorPage {
    base: UserControlCore,
    /// Back to the list.
    #[event]
    #[category("Action")]
    pub back_requested: Event<EmptyEventArgs>,
    #[property(bindable)]
    #[browsable(false)]
    pub document_title: String,
    #[property(bindable)]
    #[browsable(false)]
    pub details: String,
}

impl EditorPage {
    /// Shows the open document: its title and the one-line description of its content.
    pub fn show(&mut self, title: &str, details: &str) {
        self.document_title = title.to_string();
        self.details = details.to_string();
    }
}

#[kubuno_desktop::views::event_handlers]
impl EditorPage {
    fn back_click(&mut self) {
        self.raise_back_requested(EmptyEventArgs);
    }
}
