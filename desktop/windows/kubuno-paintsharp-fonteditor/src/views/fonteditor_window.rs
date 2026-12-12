//! Code-behind of Kubuno FontEditor's window (`fonteditor_window.kbview`) - Windows Forms' `Form1.cs`.
//!
//! The window reads the account's documents through the shared session (on a worker thread, the result posted back
//! to the window thread), shows them in [`DocumentsPage`], and turns its commands (New, Open, and the right-click
//! menu's Open / Rename / Move to trash) into server calls. An opened document is read and described in
//! [`EditorPage`]; the editing surface itself is phase 2.

use kubuno_desktop::forms::StartCommandEventArgs;
use kubuno_desktop::prelude::*;
use kubuno_paintsharp_fonteditor_common::library::{self, Created, DocRow, Error, Opened, Session};

use crate::pages::documents_page::{DocumentsPage, DocumentsPageStatus};
use crate::pages::editor_page::EditorPage;
use crate::Resources;

/// How the window starts: desktop/common's launch options.
pub use kubuno_paintsharp_fonteditor_common::app::Options;

/// Kubuno FontEditor's main window.
#[kubuno_desktop::view("fonteditor_window.kbview")]
pub struct FontEditorWindow {
    #[control]
    documents: Custom<DocumentsPage>,
    #[control]
    editor: Custom<EditorPage>,
    #[bind]
    window_title: String,
    /// The start page is shown while no document is open.
    #[bind]
    show_documents: bool,
    #[bind]
    show_editor: bool,
    /// The document the right-click menu was opened on.
    menu_target: String,
    /// A document to open as soon as the window is up (`--doc <id>`).
    pending_open: Option<String>,
    /// The account's session; `None` while the Kubuno shell shows no account.
    session: Option<Session>,
}

impl FontEditorWindow {
    pub fn new(options: Options) -> Self {
        let session = match library::session() {
            Ok(s) => Some(s),
            Err(e) => {
                kubuno_desktop::tracing::warn!("[fonteditor] {e}");
                None
            }
        };
        let mut window = Self {
            window_title: Resources::app_title().to_string(),
            show_documents: true,
            show_editor: false,
            pending_open: options.doc,
            session,
            ..Self::default()
        };
        window.initialize_component();
        window
    }

    fn fonteditor_window_load(&mut self) {
        let mut header = kubuno_desktop_header_data::FeedConfig::new("kubuno-paintsharp-fonteditor");
        header.proxy = kubuno_desktop_sync::get_proxy();
        kubuno_desktop_header_data::start(kubuno_desktop_header_data::HeaderOptions::for_app(&["paintsharp-fonteditor"]), header, false, self.dispatcher());
        self.refresh();
        if let Some(id) = self.pending_open.take() {
            self.open_document(&id);
        }
    }

    // -- The account's documents ------------------------------------------------

    /// Reads the list on a worker thread and shows it when it arrives.
    fn refresh(&mut self) {
        let Some(session) = self.session.clone() else {
            self.documents.with(|d| d.show_status(DocumentsPageStatus::SignedOut));
            return;
        };
        let Some(dispatcher) = self.dispatcher() else { return };
        self.documents.with(|d| d.show_status(DocumentsPageStatus::Loading));
        std::thread::spawn(move || {
            let rows = library::library(&session).rows();
            drop(dispatcher.begin_invoke(move |w: &mut FontEditorWindow| w.on_rows(rows)));
        });
    }

    fn on_rows(&mut self, rows: Result<Vec<DocRow>, Error>) {
        match rows {
            Ok(rows) => {
                self.documents.with(|d| d.show(&rows));
            }
            Err(e) => {
                kubuno_desktop::tracing::warn!("[fonteditor] the list could not be read: {e}");
                let signed_out = e == Error::NotSignedIn || e == Error::Unauthorized;
                self.documents.with(|d| {
                    if signed_out {
                        d.show_status(DocumentsPageStatus::SignedOut);
                    } else {
                        d.show_status(DocumentsPageStatus::Failed(e.to_string()));
                    }
                });
            }
        }
    }

    /// An error of a worker thread, shown on the start page.
    fn on_failed(&mut self, e: Error) {
        kubuno_desktop::tracing::warn!("[fonteditor] {e}");
        self.documents.with(|d| d.show_status(DocumentsPageStatus::Failed(e.to_string())));
    }

    fn documents_command(&mut self, e: &StartCommandEventArgs) {
        match e.command.as_str() {
            "open" => self.open_document(&e.id),
            "new" => self.new_document(),
            "menu" => {
                self.menu_target = e.id.clone();
                // The menu opens at the pointer (window client coordinates).
                kubuno_desktop::views::window::show_context_menu("start_menu", kubuno_desktop::views::window::MenuAnchor::Point(e.client_x, e.client_y));
            }
            _ => {}
        }
    }

    // -- New ---------------------------------------------------------------------

    /// New: asks for the name, creates the document on the server, then opens it.
    fn new_document(&mut self) {
        let Some(session) = self.session.clone() else { return };
        let Some(title) = InputBox::new(Resources::new_title())
            .message(Resources::new_message())
            .value(Resources::default_title())
            .cancel(Resources::cancel())
            .allow_empty(false)
            .ask_owned(self)
        else {
            return;
        };
        let Some(dispatcher) = self.dispatcher() else { return };
        std::thread::spawn(move || {
            let created = library::library(&session).create_titled(title.trim());
            drop(dispatcher.begin_invoke(move |w: &mut FontEditorWindow| w.on_created(created)));
        });
    }

    fn on_created(&mut self, created: Result<Created, Error>) {
        match created {
            Ok(c) => {
                self.refresh();
                self.open_document(&c.id);
            }
            Err(e) => self.on_failed(e),
        }
    }

    // -- Open --------------------------------------------------------------------

    /// Reads document `id` on a worker thread and shows it in the editor area when it arrives.
    fn open_document(&mut self, id: &str) {
        let Some(session) = self.session.clone() else { return };
        if id.is_empty() {
            return;
        }
        let Some(dispatcher) = self.dispatcher() else { return };
        let id = id.to_string();
        std::thread::spawn(move || {
            let opened = library::open(&session, &id);
            drop(dispatcher.begin_invoke(move |w: &mut FontEditorWindow| w.on_opened(opened)));
        });
    }

    fn on_opened(&mut self, opened: Result<Opened, Error>) {
        match opened {
            Ok(doc) => {
                self.window_title = format!("{} - {}", doc.title, Resources::app_title());
                self.editor.with(|e| e.show(&doc.title, &doc.description));
                self.show_documents = false;
                self.show_editor = true;
            }
            Err(e) => self.on_failed(e),
        }
    }

    /// The editor's Back: the start page again, with a fresh list (the document may have changed).
    fn editor_back(&mut self) {
        self.window_title = Resources::app_title().to_string();
        self.show_editor = false;
        self.show_documents = true;
        self.refresh();
    }

    // -- The right-click menu ----------------------------------------------------

    fn start_open_execute(&mut self) {
        let id = self.menu_target.clone();
        self.open_document(&id);
    }

    /// Rename: asks for the new name, then renames on the server (which renames the Drive file with it).
    fn start_rename_execute(&mut self) {
        let id = self.menu_target.clone();
        let Some(session) = self.session.clone() else { return };
        let current = self.documents.with_ref(|d| d.title_of(&id)).flatten().unwrap_or_default();
        let Some(title) = InputBox::new(Resources::rename_title())
            .message(Resources::rename_message())
            .value(current.as_str())
            .cancel(Resources::cancel())
            .allow_empty(false)
            .ask_owned(self)
        else {
            return;
        };
        let title = title.trim().to_string();
        if title.is_empty() || title == current {
            return;
        }
        let Some(dispatcher) = self.dispatcher() else { return };
        std::thread::spawn(move || {
            let done = library::library(&session).rename(&id, &title);
            drop(dispatcher.begin_invoke(move |w: &mut FontEditorWindow| w.on_changed(done)));
        });
    }

    /// Move to trash: asks, then trashes on the server (the reversible delete of the web module).
    fn start_delete_execute(&mut self) {
        let id = self.menu_target.clone();
        let Some(session) = self.session.clone() else { return };
        let answer = ConfirmBox::new(Resources::trash_title(), Resources::trash_text())
            .confirm(Resources::start_delete())
            .decline(Resources::cancel())
            .show_owned(self);
        if answer != Answer::First {
            return;
        }
        let Some(dispatcher) = self.dispatcher() else { return };
        std::thread::spawn(move || {
            let done = library::library(&session).trash(&id);
            drop(dispatcher.begin_invoke(move |w: &mut FontEditorWindow| w.on_changed(done)));
        });
    }

    /// A rename or a trash is done: the list is read again.
    fn on_changed(&mut self, done: Result<(), Error>) {
        match done {
            Ok(()) => self.refresh(),
            Err(e) => self.on_failed(e),
        }
    }
}
