//! Code-behind of Kubuno PdfWriter's window (`pdfwriter_window.kbview`) - Windows Forms' `Form1.cs`.
//!
//! The window shows the account's documents on the start page ([`DocumentsPage`]) and turns its commands (New, Open,
//! and the right-click menu's Open / Rename / Move to trash) into server calls on a worker thread. A document is
//! opened from the account (`server::open_document`) or from a file (`--file <path>`, the `.kbpdf` format of
//! `kubuno-paintsharp-pdfwriter-common::files`); the editor is the ribbon, the pages panel ([`PageList`]), the page
//! view ([`PageCanvas`]), the Properties panel ([`PropertiesPanel`]) and the status bar. Ctrl+S saves (to the file, or
//! to the server's page routes) and the title shows `*` while changes are unsaved.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use kubuno_desktop::forms::StartCommandEventArgs;
use kubuno_desktop::prelude::*;
use kubuno_desktop::views::events::FormClosingEventArgs;
use kubuno_paintsharp_pdfwriter_common::ids::fresh_id;
use kubuno_paintsharp_pdfwriter_common::library::{self, Created, DocRow, Error, Session};
use kubuno_paintsharp_pdfwriter_common::server::{self, ServerDocument};
use kubuno_paintsharp_pdfwriter_common::files;
use kubuno_paintsharp_pdfwriter_core::{Annotation, Editor, Order};

use crate::controls::page_canvas::{CanvasStateEventArgs, PageCanvas};
use crate::controls::page_list::{PageList, PageListEventArgs};
use crate::controls::Shared;
use crate::pages::documents_page::{DocumentsPage, DocumentsPageStatus};
use crate::pages::properties_panel::{PropEditEventArgs, PropertiesPanel};
use crate::views::signature_dialog::SignatureDialog;
use crate::Resources;

/// How the window starts: desktop/common's launch options.
pub use kubuno_paintsharp_pdfwriter_common::app::Options;

/// The tools of the ribbon: the `x:Name` suffix of the command, and the canvas' tool.
const TOOLS: [(&str, &str); 13] = [
    ("select", "select"),
    ("hand", "hand"),
    ("text", "text"),
    ("sticky", "sticky"),
    ("highlight", "highlight"),
    ("underline", "underline"),
    ("strike", "strikethrough"),
    ("freehand", "freehand"),
    ("rect", "rect"),
    ("ellipse", "ellipse"),
    ("line", "line"),
    ("arrow", "arrow"),
    ("stamp", "stamp"),
];

/// Kubuno PdfWriter's main window.
#[kubuno_desktop::view("pdfwriter_window.kbview")]
pub struct PdfWriterWindow {
    #[control]
    documents: Custom<DocumentsPage>,
    #[control]
    canvas: Custom<PageCanvas>,
    #[control]
    pages: Custom<PageList>,
    #[control]
    props: Custom<PropertiesPanel>,
    #[bind]
    window_title: String,
    /// The start page is shown while no document is open.
    #[bind]
    show_documents: bool,
    #[bind]
    show_editor: bool,
    #[bind]
    active_ribbon_tab: String,
    #[bind]
    tool_select: bool,
    #[bind]
    tool_hand: bool,
    #[bind]
    tool_text: bool,
    #[bind]
    tool_sticky: bool,
    #[bind]
    tool_highlight: bool,
    #[bind]
    tool_underline: bool,
    #[bind]
    tool_strike: bool,
    #[bind]
    tool_freehand: bool,
    #[bind]
    tool_rect: bool,
    #[bind]
    tool_ellipse: bool,
    #[bind]
    tool_line: bool,
    #[bind]
    tool_arrow: bool,
    #[bind]
    tool_stamp: bool,
    #[bind]
    can_undo: bool,
    #[bind]
    can_redo: bool,
    #[bind]
    has_selection: bool,
    #[bind]
    can_delete_page: bool,
    #[bind]
    can_prev: bool,
    #[bind]
    can_next: bool,
    #[bind]
    zoom_percent: f32,
    #[bind]
    page_status: String,
    #[bind]
    tool_status: String,
    #[bind]
    saved_status: String,
    /// The ink colour of the next created annotation (`#rrggbb`).
    #[bind]
    ink_color: String,
    #[bind]
    stroke_width: String,
    #[bind]
    font_size: String,
    #[bind]
    stamp_type: String,
    /// The document the right-click menu was opened on.
    menu_target: String,
    /// A document to open as soon as the window is up (`--doc <id>`).
    pending_open: Option<String>,
    /// A file to open as soon as the window is up (`--file <path>`).
    pending_file: Option<String>,
    /// The account's session; `None` while the Kubuno shell shows no account.
    session: Option<Session>,
    /// The open document's editor, shared with the page view and the thumbnails.
    editor: Option<Shared>,
    /// The title of the open document.
    doc_title: String,
    /// The file the open document is saved to (`--file`, Save as); `None` for a server document.
    file: Option<PathBuf>,
    /// The open server document: its id and the page ids the server holds.
    server: Option<(String, Vec<String>)>,
    /// A save to the server is running.
    saving: bool,
    /// The last dirty flag shown in the title.
    shown_dirty: bool,
}

impl PdfWriterWindow {
    pub fn new(options: Options) -> Self {
        let session = match library::session() {
            Ok(s) => Some(s),
            Err(e) => {
                kubuno_desktop::tracing::warn!("[pdfwriter] {e}");
                None
            }
        };
        let has_file = options.file.is_some();
        let mut window = Self {
            window_title: Resources::app_title().to_string(),
            show_documents: !has_file,
            show_editor: false,
            active_ribbon_tab: "tab_home".into(),
            tool_select: true,
            zoom_percent: 100.0,
            ink_color: "#d93025".into(),
            stroke_width: "2".into(),
            font_size: "14".into(),
            stamp_type: "approved".into(),
            pending_open: options.doc,
            pending_file: options.file,
            session,
            ..Self::default()
        };
        window.initialize_component();
        window
    }

    fn pdfwriter_window_load(&mut self) {
        let mut header = kubuno_desktop_header_data::FeedConfig::new("kubuno-paintsharp-pdfwriter");
        header.proxy = kubuno_desktop_sync::get_proxy();
        kubuno_desktop_header_data::start(kubuno_desktop_header_data::HeaderOptions::for_app(&["paintsharp-pdfwriter"]), header, false, self.dispatcher());
        if let Some(path) = self.pending_file.take() {
            self.open_file(Path::new(&path));
            return;
        }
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
            drop(dispatcher.begin_invoke(move |w: &mut PdfWriterWindow| w.on_rows(rows)));
        });
    }

    fn on_rows(&mut self, rows: Result<Vec<DocRow>, Error>) {
        match rows {
            Ok(rows) => {
                self.documents.with(|d| d.show(&rows));
            }
            Err(e) => {
                kubuno_desktop::tracing::warn!("[pdfwriter] the list could not be read: {e}");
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
        kubuno_desktop::tracing::warn!("[pdfwriter] {e}");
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
            drop(dispatcher.begin_invoke(move |w: &mut PdfWriterWindow| w.on_created(created)));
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

    /// Reads document `id` and its pages on a worker thread and shows it in the editor when it arrives.
    fn open_document(&mut self, id: &str) {
        let Some(session) = self.session.clone() else { return };
        if id.is_empty() {
            return;
        }
        let Some(dispatcher) = self.dispatcher() else { return };
        let id = id.to_string();
        std::thread::spawn(move || {
            let opened = server::open_document(&session, &id);
            drop(dispatcher.begin_invoke(move |w: &mut PdfWriterWindow| w.on_opened(opened)));
        });
    }

    fn on_opened(&mut self, opened: Result<ServerDocument, Error>) {
        match opened {
            Ok(doc) => {
                self.file = None;
                self.server = Some((doc.id.clone(), doc.loaded.clone()));
                self.install(doc.document);
            }
            Err(e) => self.on_failed(e),
        }
    }

    /// Opens (or creates, when missing) the document file at `path`.
    fn open_file(&mut self, path: &Path) {
        match files::open_or_new(path) {
            Ok(doc) => {
                self.server = None;
                self.file = Some(path.to_path_buf());
                self.install(doc);
            }
            Err(e) => {
                kubuno_desktop::tracing::warn!("[pdfwriter] {e}");
                self.documents.with(|d| d.show_status(DocumentsPageStatus::Failed(e)));
                self.show_documents = true;
            }
        }
    }

    /// Shows `doc` in the editor.
    fn install(&mut self, doc: kubuno_paintsharp_pdfwriter_core::Document) {
        self.doc_title = doc.title.clone();
        let editor: Shared = Rc::new(RefCell::new(Editor::new(doc)));
        self.editor = Some(editor.clone());
        self.canvas.with(|c| c.set_editor(editor.clone()));
        self.pages.with(|p| p.set_editor(editor));
        self.shown_dirty = false;
        self.saving = false;
        self.saved_status = Resources::status_saved().to_string();
        self.show_documents = false;
        self.show_editor = true;
        self.active_ribbon_tab = "tab_home".into();
        self.apply_tool("select");
        self.update_title();
    }

    /// The editor's Back: the start page again, with a fresh list (the document may have changed).
    fn editor_back(&mut self) {
        self.editor = None;
        self.file = None;
        self.server = None;
        self.window_title = Resources::app_title().to_string();
        self.show_editor = false;
        self.show_documents = true;
        self.refresh();
    }

    fn update_title(&mut self) {
        let dirty = self.with_editor(|e| e.dirty).unwrap_or(false);
        self.shown_dirty = dirty;
        let mark = if dirty { "*" } else { "" };
        self.window_title = format!("{}{} - {}", self.doc_title, mark, Resources::app_title());
    }

    fn with_editor<R>(&self, f: impl FnOnce(&mut Editor) -> R) -> Option<R> {
        let ed = self.editor.as_ref()?;
        let mut guard = ed.try_borrow_mut().ok()?;
        Some(f(&mut guard))
    }

    // -- Save --------------------------------------------------------------------

    fn save_execute(&mut self) {
        if self.editor.is_none() {
            return;
        }
        if self.file.is_some() {
            self.save_file();
        } else if self.server.is_some() {
            self.save_server();
        } else {
            self.save_as_execute();
        }
    }

    fn save_file(&mut self) {
        let (Some(path), Some(ed)) = (self.file.clone(), self.editor.clone()) else { return };
        let result = ed.try_borrow().map_err(|e| e.to_string()).and_then(|e| files::write(&path, &e.doc));
        match result {
            Ok(()) => {
                if let Ok(mut e) = ed.try_borrow_mut() {
                    e.mark_saved();
                }
                self.saved_status = Resources::status_saved().to_string();
            }
            Err(e) => {
                kubuno_desktop::tracing::warn!("[pdfwriter] {e}");
                self.saved_status = Resources::status_save_failed().replace("{error}", &e);
            }
        }
        self.update_title();
    }

    /// Saves the document to the server's page routes on a worker thread.
    fn save_server(&mut self) {
        let (Some(session), Some((id, loaded)), Some(ed)) = (self.session.clone(), self.server.clone(), self.editor.clone()) else { return };
        if self.saving {
            return;
        }
        let Some(dispatcher) = self.dispatcher() else { return };
        let Ok(editor) = ed.try_borrow() else { return };
        let (document, revision) = (editor.doc.clone(), editor.revision);
        drop(editor);
        self.saving = true;
        self.saved_status = Resources::status_saving().to_string();
        std::thread::spawn(move || {
            let mut doc = ServerDocument { id, document, loaded };
            let result = server::save_document(&session, &mut doc).map(|()| doc);
            drop(dispatcher.begin_invoke(move |w: &mut PdfWriterWindow| w.on_saved(result, revision)));
        });
    }

    fn on_saved(&mut self, result: Result<ServerDocument, Error>, revision: u64) {
        self.saving = false;
        match result {
            Ok(doc) => {
                self.server = Some((doc.id.clone(), doc.loaded.clone()));
                if let Some(ed) = self.editor.clone() {
                    if let Ok(mut e) = ed.try_borrow_mut() {
                        // Nothing changed meanwhile: the document takes the ids the server gave the new pages.
                        if e.revision == revision {
                            let page = e.page;
                            e.doc = doc.document;
                            e.page = page.min(e.doc.pages.len().saturating_sub(1));
                            e.mark_saved();
                        }
                    }
                }
                self.saved_status = Resources::status_saved().to_string();
            }
            Err(e) => {
                kubuno_desktop::tracing::warn!("[pdfwriter] the save failed: {e}");
                self.saved_status = Resources::status_save_failed().replace("{error}", &e.to_string());
            }
        }
        self.update_title();
    }

    /// Save as: writes the document to a `.kbpdf` file; a local document then keeps that file as its target.
    fn save_as_execute(&mut self) {
        let Some(ed) = self.editor.clone() else { return };
        let mut dialog = SaveFileDialog::new();
        dialog.filter = Resources::filter_kbpdf().to_string();
        dialog.default_ext = "kbpdf".into();
        dialog.file_name = Some(kubuno_desktop::safe_file_name(&self.doc_title, "document").into());
        if dialog.show_dialog_owned(self) != DialogResult::Ok {
            return;
        }
        let Some(path) = dialog.file_name else { return };
        let result = ed.try_borrow().map_err(|e| e.to_string()).and_then(|e| files::write(&path, &e.doc));
        match result {
            Ok(()) => {
                if self.server.is_none() {
                    self.file = Some(path.clone());
                    self.doc_title = files::title_of_path(&path);
                    if let Ok(mut e) = ed.try_borrow_mut() {
                        e.doc.title = self.doc_title.clone();
                        e.mark_saved();
                    }
                }
                self.saved_status = Resources::status_saved().to_string();
            }
            Err(e) => self.saved_status = Resources::status_save_failed().replace("{error}", &e),
        }
        self.update_title();
    }

    /// Export PDF: the flattened PDF (the annotations drawn into the pages).
    fn export_pdf_execute(&mut self) {
        let Some(ed) = self.editor.clone() else { return };
        let mut dialog = SaveFileDialog::new();
        dialog.filter = Resources::filter_pdf().to_string();
        dialog.default_ext = "pdf".into();
        dialog.file_name = Some(kubuno_desktop::safe_file_name(&self.doc_title, "document").into());
        if dialog.show_dialog_owned(self) != DialogResult::Ok {
            return;
        }
        let Some(path) = dialog.file_name else { return };
        let result = ed.try_borrow().map_err(|e| e.to_string()).and_then(|e| files::write_pdf(&path, &e.doc));
        self.saved_status = match result {
            Ok(()) => Resources::status_exported().to_string(),
            Err(e) => Resources::status_save_failed().replace("{error}", &e),
        };
    }

    /// Asks what to do with unsaved changes: `true` when the caller may go on (saved or discarded).
    fn may_discard(&mut self) -> bool {
        let dirty = self.with_editor(|e| e.dirty).unwrap_or(false);
        if !dirty {
            return true;
        }
        let answer = ConfirmBox::new(Resources::unsaved_title(), Resources::unsaved_text().replace("{title}", &self.doc_title))
            .confirm(Resources::unsaved_save())
            .decline(Resources::unsaved_discard())
            .other(Resources::cancel())
            .show_owned(self);
        match answer {
            Answer::First => {
                if self.file.is_some() {
                    self.save_file();
                } else if self.server.is_some() {
                    self.save_server_blocking();
                } else {
                    self.save_as_execute();
                }
                !self.with_editor(|e| e.dirty).unwrap_or(false)
            }
            Answer::Second => true,
            Answer::Other | Answer::Dismissed => false,
        }
    }

    /// A save the caller waits for (closing the window).
    fn save_server_blocking(&mut self) {
        let (Some(session), Some((id, loaded)), Some(ed)) = (self.session.clone(), self.server.clone(), self.editor.clone()) else { return };
        let Ok(mut editor) = ed.try_borrow_mut() else { return };
        let mut doc = ServerDocument { id, document: editor.doc.clone(), loaded };
        match server::save_document(&session, &mut doc) {
            Ok(()) => {
                editor.doc = doc.document;
                editor.mark_saved();
            }
            Err(e) => kubuno_desktop::tracing::warn!("[pdfwriter] the save failed: {e}"),
        }
    }

    fn pdfwriter_window_closing(&mut self, e: &mut FormClosingEventArgs) {
        if self.show_editor && !self.may_discard() {
            e.cancel = true;
        }
    }

    fn bs_close_click(&mut self) {
        if self.show_editor && self.may_discard() {
            self.editor_back();
        }
    }

    // -- Tools -------------------------------------------------------------------

    /// Selects `tool` (the canvas' name) and checks its command.
    fn apply_tool(&mut self, tool: &str) {
        self.canvas.with(|c| c.set_tool(tool));
        self.show_tool(tool);
    }

    fn show_tool(&mut self, tool: &str) {
        self.tool_select = tool == "select";
        self.tool_hand = tool == "hand";
        self.tool_text = tool == "text";
        self.tool_sticky = tool == "sticky";
        self.tool_highlight = tool == "highlight";
        self.tool_underline = tool == "underline";
        self.tool_strike = tool == "strikethrough";
        self.tool_freehand = tool == "freehand";
        self.tool_rect = tool == "rect";
        self.tool_ellipse = tool == "ellipse";
        self.tool_line = tool == "line";
        self.tool_arrow = tool == "arrow";
        self.tool_stamp = tool == "stamp";
        let name = TOOLS.iter().find(|(_, t)| *t == tool).map(|(n, _)| *n).unwrap_or("select");
        self.tool_status = match name {
            "select" => Resources::tool_select(),
            "hand" => Resources::tool_hand(),
            "text" => Resources::tool_text(),
            "sticky" => Resources::tool_sticky(),
            "highlight" => Resources::tool_highlight(),
            "underline" => Resources::tool_underline(),
            "strike" => Resources::tool_strike(),
            "freehand" => Resources::tool_freehand(),
            "rect" => Resources::tool_rect(),
            "ellipse" => Resources::tool_ellipse(),
            "line" => Resources::tool_line(),
            "arrow" => Resources::tool_arrow(),
            _ => Resources::tool_stamp(),
        }
        .to_string();
    }

    fn tool_select_execute(&mut self) {
        self.apply_tool("select");
    }
    fn tool_hand_execute(&mut self) {
        self.apply_tool("hand");
    }
    fn tool_text_execute(&mut self) {
        self.apply_tool("text");
    }
    fn tool_sticky_execute(&mut self) {
        self.apply_tool("sticky");
    }
    fn tool_highlight_execute(&mut self) {
        self.apply_tool("highlight");
    }
    fn tool_underline_execute(&mut self) {
        self.apply_tool("underline");
    }
    fn tool_strike_execute(&mut self) {
        self.apply_tool("strikethrough");
    }
    fn tool_freehand_execute(&mut self) {
        self.apply_tool("freehand");
    }
    fn tool_rect_execute(&mut self) {
        self.apply_tool("rect");
    }
    fn tool_ellipse_execute(&mut self) {
        self.apply_tool("ellipse");
    }
    fn tool_line_execute(&mut self) {
        self.apply_tool("line");
    }
    fn tool_arrow_execute(&mut self) {
        self.apply_tool("arrow");
    }
    fn tool_stamp_execute(&mut self) {
        self.apply_tool("stamp");
    }

    /// Signature: draws it in a dialog, then the next click on the page places it.
    fn tool_signature_execute(&mut self) {
        let Some(sig) = SignatureDialog::ask(self) else { return };
        self.canvas.with(|c| c.arm_signature(sig.path, sig.color));
        self.show_tool("signature");
        self.tool_status = Resources::status_place_signature().to_string();
    }

    // -- Style -------------------------------------------------------------------

    fn ink_picked(&mut self, e: &TextChangedEventArgs) {
        if e.new.is_empty() {
            return;
        }
        let color = e.new.clone();
        self.canvas.with(|c| {
            c.set_style(|s| {
                s.color = color.clone();
                s.color_set = true;
            });
            c.apply_color_to_selection(&color);
        });
    }

    fn width_changed(&mut self, e: &TextChangedEventArgs) {
        if let Ok(w) = e.new.parse::<f64>() {
            self.canvas.with(|c| c.set_style(|s| s.stroke_width = w));
        }
    }

    fn size_changed(&mut self, e: &TextChangedEventArgs) {
        if let Ok(v) = e.new.parse::<f64>() {
            self.canvas.with(|c| c.set_style(|s| s.font_size = v));
        }
    }

    fn stamp_changed(&mut self, e: &TextChangedEventArgs) {
        if !e.new.is_empty() {
            let v = e.new.clone();
            self.canvas.with(|c| c.set_style(|s| s.stamp = v));
        }
    }

    // -- Editing -----------------------------------------------------------------

    fn undo_execute(&mut self) {
        self.canvas.with(|c| c.undo());
    }
    fn redo_execute(&mut self) {
        self.canvas.with(|c| c.redo());
    }
    fn delete_execute(&mut self) {
        self.canvas.with(|c| c.delete_selection());
    }
    fn front_execute(&mut self) {
        self.canvas.with(|c| c.reorder_selection(Order::Front));
    }
    fn back_execute(&mut self) {
        self.canvas.with(|c| c.reorder_selection(Order::Back));
    }

    // -- View --------------------------------------------------------------------

    fn zin_execute(&mut self) {
        self.canvas.with(|c| c.zoom_in());
    }
    fn zout_execute(&mut self) {
        self.canvas.with(|c| c.zoom_out());
    }
    fn zfit_execute(&mut self) {
        self.canvas.with(|c| c.zoom_fit());
    }
    fn zwidth_execute(&mut self) {
        self.canvas.with(|c| c.zoom_fit_width());
    }
    fn zreset_execute(&mut self) {
        self.canvas.with(|c| c.zoom_reset());
    }
    fn status_zoom_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.canvas.with(|c| c.set_zoom_percent(e.new));
    }

    // -- Pages -------------------------------------------------------------------

    /// Runs `f` on the editor, then repaints the page view and the thumbnails.
    fn edit_pages(&mut self, f: impl FnOnce(&mut Editor)) {
        self.with_editor(f);
        self.canvas.with(|c| c.refresh());
        self.pages.with(|p| p.refresh());
    }

    fn page_add_execute(&mut self) {
        let id = fresh_id();
        self.edit_pages(|e| {
            let after = e.page;
            e.add_page(Some(after), &id);
        });
    }

    fn page_delete_execute(&mut self) {
        let Some((index, count)) = self.with_editor(|e| (e.page, e.doc.pages.len())) else { return };
        if count < 2 {
            return;
        }
        let answer = ConfirmBox::new(Resources::page_delete_title(), Resources::page_delete_text().replace("{n}", &(index + 1).to_string()))
            .confirm(Resources::cmd_page_delete())
            .decline(Resources::cancel())
            .show_owned(self);
        if answer == Answer::First {
            self.edit_pages(|e| {
                e.delete_page(index);
            });
        }
    }

    fn page_rotate_execute(&mut self) {
        self.edit_pages(|e| {
            let page = e.page;
            e.rotate_page(page);
        });
    }

    fn page_up_execute(&mut self) {
        self.edit_pages(|e| {
            if e.page > 0 && e.move_page(e.page, e.page - 1) {
                let page = e.page - 1;
                e.set_page(page);
            }
        });
    }

    fn page_down_execute(&mut self) {
        self.edit_pages(|e| {
            if e.page + 1 < e.doc.pages.len() && e.move_page(e.page, e.page + 1) {
                let page = e.page + 1;
                e.set_page(page);
            }
        });
    }

    fn page_prev_execute(&mut self) {
        self.edit_pages(|e| {
            let page = e.page.saturating_sub(1);
            e.set_page(page);
        });
    }

    fn page_next_execute(&mut self) {
        self.edit_pages(|e| {
            let page = e.page + 1;
            e.set_page(page);
        });
    }

    fn pages_changed(&mut self, e: &PageListEventArgs) {
        match e.action.as_str() {
            "new" => self.page_add_execute(),
            "menu" => kubuno_desktop::views::window::show_context_menu("page_menu", kubuno_desktop::views::window::MenuAnchor::Point(e.x, e.y)),
            _ => {
                self.canvas.with(|c| c.refresh());
            }
        }
    }

    // -- What the canvas reports -------------------------------------------------

    fn canvas_state_changed(&mut self, e: &CanvasStateEventArgs) {
        self.zoom_percent = e.zoom;
        self.can_undo = e.can_undo;
        self.can_redo = e.can_redo;
        self.has_selection = e.selected > 0 && !e.editing;
        self.can_delete_page = e.pages > 1;
        self.can_prev = e.page > 0;
        self.can_next = e.page + 1 < e.pages;
        self.page_status = Resources::status_page().replace("{n}", &(e.page + 1).to_string()).replace("{total}", &e.pages.to_string());
        if self.tool_status.is_empty() || (e.tool != "signature" && !self.tool_matches(&e.tool)) {
            self.show_tool(&e.tool);
        }
        if e.dirty != self.shown_dirty {
            self.update_title();
            self.saved_status = if e.dirty { Resources::status_unsaved() } else { Resources::status_saved() }.to_string();
        }
        let selection: Vec<Annotation> = self.with_editor(|ed| ed.selected().into_iter().cloned().collect()).unwrap_or_default();
        self.props.with(|p| p.set_selection(&selection));
        self.pages.with(|p| p.refresh());
    }

    /// Whether the checked command is the one of `tool`.
    fn tool_matches(&self, tool: &str) -> bool {
        match tool {
            "select" => self.tool_select,
            "hand" => self.tool_hand,
            "text" => self.tool_text,
            "sticky" => self.tool_sticky,
            "highlight" => self.tool_highlight,
            "underline" => self.tool_underline,
            "strikethrough" => self.tool_strike,
            "freehand" => self.tool_freehand,
            "rect" => self.tool_rect,
            "ellipse" => self.tool_ellipse,
            "line" => self.tool_line,
            "arrow" => self.tool_arrow,
            "stamp" => self.tool_stamp,
            _ => true,
        }
    }

    /// An edit of the Properties panel.
    fn prop_edited(&mut self, e: &PropEditEventArgs) {
        let value = e.json();
        match e.key.as_str() {
            "delete" => {
                self.canvas.with(|c| c.delete_selection());
            }
            "order" => {
                let mode = if value.as_str() == Some("front") { Order::Front } else { Order::Back };
                self.canvas.with(|c| c.reorder_selection(mode));
            }
            key => {
                if let Some(field) = key.strip_prefix("geom:") {
                    let v = value.as_f64().unwrap_or(0.0);
                    self.with_editor(|ed| ed.set_geometry(field, v));
                } else {
                    self.with_editor(|ed| ed.set_prop(key, value));
                }
                self.canvas.with(|c| c.refresh());
                self.pages.with(|p| p.refresh());
            }
        }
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
            drop(dispatcher.begin_invoke(move |w: &mut PdfWriterWindow| w.on_changed(done)));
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
            drop(dispatcher.begin_invoke(move |w: &mut PdfWriterWindow| w.on_changed(done)));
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
