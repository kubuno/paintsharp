//! Code-behind of the user control `DocumentsPage` (`documents_page.kbcontrol`): the start page of the account's
//! font projects. It holds the rows the framework's `<StartPage>` shows (`Id`, `Title`, `UpdatedAt`) and the status line,
//! and raises the page's commands (`open`, `menu`, `new`) as `CommandRequested`.

use kubuno_desktop::forms::StartCommandEventArgs;
use kubuno_desktop::views::prelude::*;
use kubuno_desktop::{Row, Rows, Value as BValue};
use kubuno_paintsharp_fonteditor_common::library::DocRow;

use crate::Resources;

/// How many documents the Recent column shows (the list comes latest first).
pub const RECENT_COUNT: usize = 8;

/// What the status line says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentsPageStatus {
    /// The list is being read.
    Loading,
    /// The Kubuno shell shows no account.
    SignedOut,
    /// The server call failed (the message).
    Failed(String),
}

/// The start page of the account's documents (see the module doc).
#[derive(UserControl, Default)]
#[user_control(view = "documents_page.kbcontrol")]
#[category("Paintsharp")]
#[default_event("CommandRequested")]
pub struct DocumentsPage {
    base: UserControlCore,
    /// The start page's command: `open` (a click on a document), `menu` (a right click) or `new`.
    #[event]
    #[category("Action")]
    pub command_requested: Event<StartCommandEventArgs>,
    #[property(bindable)]
    #[browsable(false)]
    pub recents: Rows,
    #[property(bindable)]
    #[browsable(false)]
    pub items: Rows,
    #[property(bindable)]
    #[browsable(false)]
    pub status: String,
    /// The documents shown, by id, to answer `title_of` (the rename dialog's default).
    shown: Vec<(String, String)>,
}

fn start_row(r: &DocRow) -> Row {
    Row::new()
        .with("Id", BValue::Str(r.id.clone()))
        .with("Title", BValue::Str(r.title.clone()))
        .with("UpdatedAt", BValue::Str(r.updated_at.clone()))
}

impl DocumentsPage {
    /// Shows the documents (latest first) and their count.
    pub fn show(&mut self, rows: &[DocRow]) {
        self.items = Rows::from(rows.iter().map(start_row).collect::<Vec<_>>());
        self.recents = Rows::from(rows.iter().take(RECENT_COUNT).map(start_row).collect::<Vec<_>>());
        self.shown = rows.iter().map(|r| (r.id.clone(), r.title.clone())).collect();
        self.status = Resources::status_count().replace("{n}", &rows.len().to_string());
    }

    /// Says what is going on instead of the count.
    pub fn show_status(&mut self, status: DocumentsPageStatus) {
        self.status = match status {
            DocumentsPageStatus::Loading => Resources::status_loading().to_string(),
            DocumentsPageStatus::SignedOut => Resources::start_signed_out().to_string(),
            DocumentsPageStatus::Failed(message) => Resources::status_failed().replace("{error}", &message),
        };
    }

    /// The title of shown document `id`.
    pub fn title_of(&self, id: &str) -> Option<String> {
        self.shown.iter().find(|(shown, _)| shown == id).map(|(_, title)| title.clone())
    }
}

#[kubuno_desktop::views::event_handlers]
impl DocumentsPage {
    fn start_command(&mut self, e: &StartCommandEventArgs) {
        self.raise_command_requested(e.clone());
    }
}
