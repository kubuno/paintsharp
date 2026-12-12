//! Code-behind of Kubuno Apex's window (`apex_window.kbview`) - Windows Forms' `Form1.cs`.
//!
//! The window reads the account's documents through the shared session (on a worker thread, the result posted
//! back to the window thread), shows them in [`DocumentsPage`], and opens a document - of the server, or a local
//! `.kbvec` file (`--file <path>`) - into the canvas, which owns the engine's `Editor`. It binds what the canvas
//! reports (`StateChanged`: zoom, tool, selection, undo state, unsaved changes), fills the layers and
//! properties panels from the editor, and turns the ribbon's commands and the panels' edits into editor calls.
//! Ctrl+S saves where the document came from (the server page, or the file), with the unsaved marker in the title.

use std::path::{Path, PathBuf};

use kubuno_desktop::forms::StartCommandEventArgs;
use kubuno_desktop::prelude::*;
use kubuno_desktop::views::component::Control;
use kubuno_desktop::views::events::{ChangeSource, FormClosingEventArgs};
use kubuno_paintsharp_apex_common::document::{self, Loaded, Origin};
use kubuno_paintsharp_apex_common::library::{self, Created, DocRow, Error, Session};
use kubuno_paintsharp_apex_core::doc::ApexFile;
use kubuno_paintsharp_apex_core::editor::{Align, Editor, Names, Reorder, Tool};
use kubuno_paintsharp_apex_core::element::Fill;
use kubuno_paintsharp_apex_core::inspect;
use kubuno_paintsharp_apex_core::svg::{page_to_svg, SvgOpts};
use kubuno_paintsharp_apex_core::tree::DropZone;

use crate::controls::apex_canvas::{tool_of, ApexCanvas, ApexStateEventArgs};
use crate::controls::layer_tree::{LayerCommandEventArgs, LayerTree};
use crate::controls::tool_column::{tool_label, ToolColumn, ToolSelectedEventArgs};
use crate::pages::documents_page::{DocumentsPage, DocumentsPageStatus};
use crate::pages::properties_panel::{PropertiesPanel, PropertyEdit, PropertyEditEventArgs};
use crate::Resources;

/// How the window starts: desktop/common's launch options.
pub use kubuno_paintsharp_apex_common::app::Options;

/// What the open document is, besides the content the canvas owns.
struct OpenDoc {
    title: String,
    origin: Origin,
    /// The local file as it was read (the other pages and unknown fields a save keeps).
    file: Option<ApexFile>,
}

/// Kubuno Apex's main window.
#[kubuno_desktop::view("apex_window.kbview")]
pub struct ApexWindow {
    #[control]
    documents: Custom<DocumentsPage>,
    #[control]
    canvas: Custom<ApexCanvas>,
    #[control]
    layers: Custom<LayerTree>,
    #[control]
    props: Custom<PropertiesPanel>,
    #[control]
    tools: Custom<ToolColumn>,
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
    zoom_percent: f32,
    // -- Tools --
    #[bind]
    tool_select: bool,
    #[bind]
    tool_node: bool,
    #[bind]
    tool_rect: bool,
    #[bind]
    tool_ellipse: bool,
    #[bind]
    tool_line: bool,
    #[bind]
    tool_polygon: bool,
    #[bind]
    tool_star: bool,
    #[bind]
    tool_pen: bool,
    #[bind]
    tool_text: bool,
    #[bind]
    tool_hand: bool,
    #[bind]
    tool_zoom: bool,
    // -- Editing --
    #[bind]
    can_undo: bool,
    #[bind]
    can_redo: bool,
    #[bind]
    has_selection: bool,
    #[bind]
    can_group: bool,
    #[bind]
    can_ungroup: bool,
    #[bind]
    snapping: bool,
    #[bind]
    fill_color: String,
    #[bind]
    stroke_color: String,
    // -- The status bar --
    #[bind]
    tool_status: String,
    #[bind]
    selection_status: String,
    #[bind]
    save_status: String,
    /// The open document.
    open_doc: Option<OpenDoc>,
    /// The unsaved changes the canvas last reported.
    dirty: bool,
    /// The last revision the panels were filled for.
    panels_revision: Option<u64>,
    /// The document the right-click menu was opened on.
    menu_target: String,
    /// A document to open as soon as the window is up (`--doc <id>`).
    pending_open: Option<String>,
    /// A local file to open as soon as the window is up (`--file <path>`).
    pending_file: Option<PathBuf>,
    /// The account's session; `None` while the Kubuno shell shows no account.
    session: Option<Session>,
}

impl ApexWindow {
    pub fn new(options: Options) -> Self {
        let session = match library::session() {
            Ok(s) => Some(s),
            Err(e) => {
                kubuno_desktop::tracing::warn!("[apex] {e}");
                None
            }
        };
        let mut window = Self {
            window_title: Resources::app_title().to_string(),
            show_documents: true,
            show_editor: false,
            active_ribbon_tab: "tab_home".into(),
            zoom_percent: 100.0,
            tool_select: true,
            snapping: true,
            fill_color: "#4a90d9".into(),
            stroke_color: "#1a1a1a".into(),
            pending_open: options.doc,
            pending_file: options.file,
            session,
            ..Self::default()
        };
        window.initialize_component();
        window
    }

    fn apex_window_load(&mut self) {
        let mut header = kubuno_desktop_header_data::FeedConfig::new("kubuno-paintsharp-apex");
        header.proxy = kubuno_desktop_sync::get_proxy();
        kubuno_desktop_header_data::start(kubuno_desktop_header_data::HeaderOptions::for_app(&["paintsharp-apex"]), header, false, self.dispatcher());
        if let Some(path) = self.pending_file.take() {
            self.open_file(&path);
            return;
        }
        self.refresh();
        if let Some(id) = self.pending_open.take() {
            self.open_document(&id);
        }
    }

    /// Asks before the window closes with unsaved changes.
    fn apex_window_closing(&mut self, e: &mut FormClosingEventArgs) {
        if self.show_editor && !self.confirm_discard() {
            e.cancel = true;
        }
    }

    /// `true` when there is nothing unsaved, or the user agreed to discard it.
    fn confirm_discard(&mut self) -> bool {
        if !self.dirty {
            return true;
        }
        ConfirmBox::new(Resources::discard_title(), Resources::discard_text()).confirm(Resources::discard_confirm()).decline(Resources::cancel()).show_owned(self) == Answer::First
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
            drop(dispatcher.begin_invoke(move |w: &mut ApexWindow| w.on_rows(rows)));
        });
    }

    fn on_rows(&mut self, rows: Result<Vec<DocRow>, Error>) {
        match rows {
            Ok(rows) => {
                self.documents.with(|d| d.show(&rows));
            }
            Err(e) => {
                kubuno_desktop::tracing::warn!("[apex] the list could not be read: {e}");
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
        kubuno_desktop::tracing::warn!("[apex] {e}");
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
            drop(dispatcher.begin_invoke(move |w: &mut ApexWindow| w.on_created(created)));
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

    /// Reads document `id` on a worker thread and opens it in the editor when it arrives.
    fn open_document(&mut self, id: &str) {
        let Some(session) = self.session.clone() else { return };
        if id.is_empty() {
            return;
        }
        let Some(dispatcher) = self.dispatcher() else { return };
        let id = id.to_string();
        std::thread::spawn(move || {
            let loaded = document::load_server(&session, &id);
            drop(dispatcher.begin_invoke(move |w: &mut ApexWindow| w.on_loaded(loaded)));
        });
    }

    /// Opens the local `.kbvec` file at `path` (`--file`, or the backstage's Open file).
    fn open_file(&mut self, path: &Path) {
        let loaded = document::load_file(path);
        self.on_loaded(loaded);
    }

    fn on_loaded(&mut self, loaded: Result<Loaded, String>) {
        match loaded {
            Ok(l) => self.begin_editing(l),
            Err(error) => {
                kubuno_desktop::tracing::warn!("[apex] {error}");
                MessageBox::show_owned(self, &Resources::open_failed().replace("{error}", &error), Resources::app_title(), MessageBoxButtons::Ok, MessageBoxIcon::Error);
                if !self.show_editor {
                    self.refresh();
                }
            }
        }
    }

    /// Shows `loaded` in the editor.
    fn begin_editing(&mut self, loaded: Loaded) {
        let Loaded { title, origin, doc, file } = loaded;
        let names = Self::layer_names();
        self.canvas.with(|c| {
            c.open(doc);
            c.editor_mut().names = names;
            c.focus();
        });
        self.open_doc = Some(OpenDoc { title, origin, file });
        self.dirty = false;
        self.panels_revision = None;
        self.show_documents = false;
        self.show_editor = true;
        self.active_ribbon_tab = "tab_home".into();
        self.update_title();
    }

    /// The names new layers get, in the UI language.
    fn layer_names() -> Names {
        Names {
            rect: Resources::layer_rect().into(),
            ellipse: Resources::layer_ellipse().into(),
            line: Resources::layer_line().into(),
            path: Resources::layer_path().into(),
            text: Resources::layer_text().into(),
            text_default: Resources::text_default().into(),
            group: Resources::layer_group().into(),
            polygon: Resources::layer_polygon().into(),
            star: Resources::layer_star().into(),
        }
    }

    fn update_title(&mut self) {
        let name = self.open_doc.as_ref().map(|d| d.title.clone()).unwrap_or_default();
        let marker = if self.dirty { " *" } else { "" };
        self.window_title = format!("{name}{marker} - {}", Resources::app_title());
        self.save_status = if self.dirty { Resources::status_modified().to_string() } else { Resources::status_saved().to_string() };
    }

    /// The backstage's Close: the start page again, with a fresh list (the document may have changed).
    fn bs_close_click(&mut self) {
        if !self.confirm_discard() {
            return;
        }
        self.open_doc = None;
        self.dirty = false;
        self.window_title = Resources::app_title().to_string();
        self.show_editor = false;
        self.show_documents = true;
        self.refresh();
    }

    // -- Save ----------------------------------------------------------------------

    fn save_execute(&mut self) {
        let Some(origin) = self.open_doc.as_ref().map(|d| d.origin.clone()) else { return };
        match origin {
            Origin::Unsaved => self.save_as_execute(),
            Origin::File { path } => self.save_to_file(&path),
            Origin::Server { project_id, page_id } => self.save_to_server(project_id, page_id),
        }
    }

    fn current_doc(&mut self) -> Option<kubuno_paintsharp_apex_core::doc::Doc> {
        self.canvas.with_ref(|c| c.editor().doc.clone())
    }

    fn save_to_file(&mut self, path: &Path) {
        let Some(doc) = self.current_doc() else { return };
        let previous = self.open_doc.as_ref().and_then(|d| d.file.clone());
        match document::save_file(path, &doc, previous.as_ref()) {
            Ok(file) => {
                if let Some(d) = self.open_doc.as_mut() {
                    d.file = Some(file);
                    d.origin = Origin::File { path: path.to_path_buf() };
                    d.title = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                }
                self.saved();
            }
            Err(e) => self.save_failed(&e),
        }
    }

    fn save_to_server(&mut self, project_id: String, page_id: String) {
        let (Some(session), Some(doc), Some(dispatcher)) = (self.session.clone(), self.current_doc(), self.dispatcher()) else {
            self.save_failed(Resources::signed_out());
            return;
        };
        self.save_status = Resources::status_saving().to_string();
        std::thread::spawn(move || {
            let done = document::save_server(&session, &project_id, &page_id, &doc);
            drop(dispatcher.begin_invoke(move |w: &mut ApexWindow| match done {
                Ok(()) => w.saved(),
                Err(e) => w.save_failed(&e),
            }));
        });
    }

    fn saved(&mut self) {
        self.canvas.with(|c| {
            c.editor_mut().mark_saved();
            c.refresh();
        });
        self.dirty = false;
        self.update_title();
    }

    fn save_failed(&mut self, error: &str) {
        kubuno_desktop::tracing::warn!("[apex] save failed: {error}");
        self.update_title();
        MessageBox::show_owned(self, &Resources::save_failed().replace("{error}", error), Resources::app_title(), MessageBoxButtons::Ok, MessageBoxIcon::Error);
    }

    /// Save as: asks for a `.kbvec` file and writes the document there.
    fn save_as_execute(&mut self) {
        let title = self.open_doc.as_ref().map(|d| d.title.clone()).unwrap_or_default();
        let mut dialog = SaveFileDialog::new();
        dialog.title = Resources::cmd_save_as().to_string();
        dialog.filter = Resources::filter_kbvec().to_string();
        dialog.default_ext = document::EXTENSION.into();
        dialog.file_name = Some(format!("{}.{}", kubuno_desktop::safe_file_name(&title, "apex"), document::EXTENSION).into());
        if dialog.show_dialog_owned(self) != DialogResult::Ok {
            return;
        }
        if let Some(path) = dialog.file_name {
            // A document of the server saved as a file keeps working as a file from now on.
            self.save_to_file(&path);
        }
    }

    /// Open file: asks for a `.kbvec` file and opens it.
    fn open_file_execute(&mut self) {
        if self.show_editor && !self.confirm_discard() {
            return;
        }
        let mut dialog = OpenFileDialog::new();
        dialog.filter = Resources::filter_kbvec().to_string();
        if dialog.show_dialog_owned(self) != DialogResult::Ok {
            return;
        }
        if let Some(path) = dialog.file_name {
            self.dirty = false;
            self.open_file(&path);
        }
    }

    // -- Export --------------------------------------------------------------------

    fn export_name(&self, ext: &str) -> String {
        let title = self.open_doc.as_ref().map(|d| d.title.clone()).unwrap_or_default();
        format!("{}.{ext}", kubuno_desktop::safe_file_name(&title, "apex"))
    }

    fn export_svg_execute(&mut self) {
        let Some(doc) = self.current_doc() else { return };
        let mut dialog = SaveFileDialog::new();
        dialog.title = Resources::cmd_export_svg().to_string();
        dialog.filter = Resources::filter_svg().to_string();
        dialog.default_ext = "svg".into();
        dialog.file_name = Some(self.export_name("svg").into());
        if dialog.show_dialog_owned(self) != DialogResult::Ok {
            return;
        }
        let Some(path) = dialog.file_name else { return };
        if let Err(e) = std::fs::write(&path, page_to_svg(&doc, SvgOpts::default())) {
            self.export_failed(&format!("{}: {e}", path.display()));
        }
    }

    fn export_png_execute(&mut self) {
        let Some(doc) = self.current_doc() else { return };
        let mut dialog = SaveFileDialog::new();
        dialog.title = Resources::cmd_export_png().to_string();
        dialog.filter = Resources::filter_png().to_string();
        dialog.default_ext = "png".into();
        dialog.file_name = Some(self.export_name("png").into());
        if dialog.show_dialog_owned(self) != DialogResult::Ok {
            return;
        }
        let Some(path) = dialog.file_name else { return };
        let result = crate::platform::png::render_png(&doc, 1.0).and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display())));
        if let Err(e) = result {
            self.export_failed(&e);
        }
    }

    fn export_failed(&mut self, error: &str) {
        kubuno_desktop::tracing::warn!("[apex] export failed: {error}");
        MessageBox::show_owned(self, &Resources::export_failed().replace("{error}", error), Resources::app_title(), MessageBoxButtons::Ok, MessageBoxIcon::Error);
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
            drop(dispatcher.begin_invoke(move |w: &mut ApexWindow| w.on_changed(done)));
        });
    }

    /// Move to trash: asks, then trashes on the server (the reversible delete of the web module).
    fn start_delete_execute(&mut self) {
        let id = self.menu_target.clone();
        let Some(session) = self.session.clone() else { return };
        let answer = ConfirmBox::new(Resources::trash_title(), Resources::trash_text()).confirm(Resources::start_delete()).decline(Resources::cancel()).show_owned(self);
        if answer != Answer::First {
            return;
        }
        let Some(dispatcher) = self.dispatcher() else { return };
        std::thread::spawn(move || {
            let done = library::library(&session).trash(&id);
            drop(dispatcher.begin_invoke(move |w: &mut ApexWindow| w.on_changed(done)));
        });
    }

    /// A rename or a trash is done: the list is read again.
    fn on_changed(&mut self, done: Result<(), Error>) {
        match done {
            Ok(()) => self.refresh(),
            Err(e) => self.on_failed(e),
        }
    }

    // -- Tools ---------------------------------------------------------------------

    fn pick_tool(&mut self, tool: Tool) {
        self.canvas.with(|c| c.set_tool(tool));
    }
    fn tool_select_execute(&mut self) {
        self.pick_tool(Tool::Select);
    }
    fn tool_node_execute(&mut self) {
        self.pick_tool(Tool::Node);
    }
    fn tool_rect_execute(&mut self) {
        self.pick_tool(Tool::Rect);
    }
    fn tool_ellipse_execute(&mut self) {
        self.pick_tool(Tool::Ellipse);
    }
    fn tool_line_execute(&mut self) {
        self.pick_tool(Tool::Line);
    }
    fn tool_polygon_execute(&mut self) {
        self.pick_tool(Tool::Polygon);
    }
    fn tool_star_execute(&mut self) {
        self.pick_tool(Tool::Star);
    }
    fn tool_pen_execute(&mut self) {
        self.pick_tool(Tool::Pen);
    }
    fn tool_text_execute(&mut self) {
        self.pick_tool(Tool::Text);
    }
    fn tool_hand_execute(&mut self) {
        self.pick_tool(Tool::Hand);
    }
    fn tool_zoom_execute(&mut self) {
        self.pick_tool(Tool::Zoom);
    }

    fn tool_column_selected(&mut self, e: &ToolSelectedEventArgs) {
        if let Some(t) = tool_of(&e.tool) {
            self.pick_tool(t);
        }
    }

    // -- Editing / arrange ---------------------------------------------------------

    fn undo_execute(&mut self) {
        self.canvas.with(|c| c.undo());
    }
    fn redo_execute(&mut self) {
        self.canvas.with(|c| c.redo());
    }
    fn copy_execute(&mut self) {
        self.canvas.with(|c| c.copy());
    }
    fn cut_execute(&mut self) {
        self.canvas.with(|c| c.cut());
    }
    fn paste_execute(&mut self) {
        self.canvas.with(|c| c.paste());
    }
    fn duplicate_execute(&mut self) {
        self.canvas.with(|c| c.duplicate());
    }
    fn delete_execute(&mut self) {
        self.canvas.with(|c| c.delete());
    }
    fn select_all_execute(&mut self) {
        self.canvas.with(|c| c.select_all());
    }
    fn front_execute(&mut self) {
        self.canvas.with(|c| c.reorder(Reorder::Front));
    }
    fn forward_execute(&mut self) {
        self.canvas.with(|c| c.reorder(Reorder::Forward));
    }
    fn backward_execute(&mut self) {
        self.canvas.with(|c| c.reorder(Reorder::Backward));
    }
    fn back_execute(&mut self) {
        self.canvas.with(|c| c.reorder(Reorder::Back));
    }
    fn group_execute(&mut self) {
        self.canvas.with(|c| c.group());
    }
    fn ungroup_execute(&mut self) {
        self.canvas.with(|c| c.ungroup());
    }
    fn lock_execute(&mut self) {
        self.canvas.with(|c| c.toggle_lock());
    }
    fn hide_execute(&mut self) {
        self.canvas.with(|c| c.hide_selection());
    }
    fn outline_execute(&mut self) {
        self.edit(|ed| {
            ed.convert_to_paths();
        });
    }
    fn al_left_execute(&mut self) {
        self.canvas.with(|c| c.align(Align::Left));
    }
    fn al_hcenter_execute(&mut self) {
        self.canvas.with(|c| c.align(Align::HCenter));
    }
    fn al_right_execute(&mut self) {
        self.canvas.with(|c| c.align(Align::Right));
    }
    fn al_top_execute(&mut self) {
        self.canvas.with(|c| c.align(Align::Top));
    }
    fn al_vcenter_execute(&mut self) {
        self.canvas.with(|c| c.align(Align::VCenter));
    }
    fn al_bottom_execute(&mut self) {
        self.canvas.with(|c| c.align(Align::Bottom));
    }

    /// Runs an edit on the editor, then repaints.
    fn edit(&mut self, f: impl FnOnce(&mut Editor)) {
        self.canvas.with(|c| {
            f(c.editor_mut());
            c.refresh();
        });
    }

    fn fill_picked(&mut self, e: &TextChangedEventArgs) {
        if e.source == ChangeSource::User && !e.new.is_empty() {
            let color = e.new.clone();
            self.edit(|ed| {
                ed.set_fill_color(&color);
            });
        }
    }

    fn stroke_picked(&mut self, e: &TextChangedEventArgs) {
        if e.source == ChangeSource::User && !e.new.is_empty() {
            let color = e.new.clone();
            self.edit(|ed| {
                ed.set_stroke_color(&color);
            });
        }
    }

    // -- View ----------------------------------------------------------------------

    fn zin_execute(&mut self) {
        self.canvas.with(|c| c.zoom_in());
    }
    fn zout_execute(&mut self) {
        self.canvas.with(|c| c.zoom_out());
    }
    fn zfit_execute(&mut self) {
        self.canvas.with(|c| c.zoom_fit());
    }
    fn zreset_execute(&mut self) {
        self.canvas.with(|c| c.zoom_reset());
    }
    fn status_zoom_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if e.source == ChangeSource::User {
            self.canvas.with(|c| c.set_zoom_percent(e.new));
        }
    }
    fn snap_execute(&mut self) {
        let on = !self.snapping;
        self.canvas.with(|c| c.set_snapping(on));
    }

    // -- What the canvas reports -----------------------------------------------------

    fn canvas_state_changed(&mut self, e: &ApexStateEventArgs) {
        self.zoom_percent = e.zoom;
        self.can_undo = e.can_undo;
        self.can_redo = e.can_redo;
        self.has_selection = e.selected > 0;
        self.snapping = e.snapping;
        let tool = e.tool.as_str();
        self.tool_select = tool == "select";
        self.tool_node = tool == "node";
        self.tool_rect = tool == "rect";
        self.tool_ellipse = tool == "ellipse";
        self.tool_line = tool == "line";
        self.tool_polygon = tool == "polygon";
        self.tool_star = tool == "star";
        self.tool_pen = tool == "pen";
        self.tool_text = tool == "text";
        self.tool_hand = tool == "hand";
        self.tool_zoom = tool == "zoom";
        self.tools.with(|t| t.set_active(tool));
        self.tool_status = tool_label(tool);
        self.selection_status = Resources::status_selected().replace("{n}", &e.selected.to_string());
        if self.dirty != e.dirty {
            self.dirty = e.dirty;
            self.update_title();
        }
        if self.panels_revision != Some(e.revision) {
            self.panels_revision = Some(e.revision);
            self.update_panels();
        }
    }

    /// Fills the layers and properties panels from the editor.
    fn update_panels(&mut self) {
        let Some((rows, insp)) = self.canvas.with_ref(|c| (inspect::layer_rows(c.editor()), inspect::inspect(c.editor()))) else { return };
        self.layers.with(|l| l.set_rows(rows));
        if let Some(i) = &insp {
            self.can_group = i.can_group;
            self.can_ungroup = i.can_ungroup;
            // The ribbon's pickers show the first object's paint, without writing it back.
            if i.has_fill && self.fill_color != i.fill_color {
                self.fill_color = i.fill_color.clone();
            }
            if i.has_stroke && self.stroke_color != i.stroke_color {
                self.stroke_color = i.stroke_color.clone();
            }
        } else {
            self.can_group = false;
            self.can_ungroup = false;
        }
        self.props.with(|p| p.set_state(insp));
    }

    // -- The layers panel ------------------------------------------------------------

    fn layers_command(&mut self, e: &LayerCommandEventArgs) {
        let id = e.id.clone();
        match e.command.as_str() {
            "select" => {
                let extend = e.extend;
                self.edit(|ed| {
                    if extend {
                        ed.toggle_selected(&id);
                    } else {
                        ed.select_only(&id);
                    }
                });
            }
            "visible" => self.edit(|ed| {
                let v = ed.get(&id).is_some_and(|x| x.visible);
                ed.set_visible(&id, !v);
            }),
            "lock" => self.edit(|ed| {
                let l = ed.get(&id).is_some_and(|x| x.locked);
                ed.set_locked(&id, !l);
            }),
            "collapse" => self.edit(|ed| {
                let c = ed.get(&id).is_some_and(|x| x.collapsed == Some(true));
                ed.set_collapsed(&id, !c);
            }),
            "rename" => {
                let current = self.canvas.with_ref(|c| c.editor().get(&id).map(|x| x.name.clone())).flatten().unwrap_or_default();
                let Some(name) = InputBox::new(Resources::rename_layer_title())
                    .message(Resources::rename_layer_message())
                    .value(current.as_str())
                    .cancel(Resources::cancel())
                    .allow_empty(false)
                    .ask_owned(self)
                else {
                    return;
                };
                self.edit(|ed| ed.rename(&id, name.trim()));
            }
            "move" => {
                let zone = match e.zone.as_str() {
                    "before" => DropZone::Before,
                    "after" => DropZone::After,
                    _ => DropZone::Inside,
                };
                let target = e.target.clone();
                self.edit(|ed| {
                    ed.move_in_tree(&id, &target, zone);
                });
            }
            _ => {}
        }
    }

    // -- The properties panel --------------------------------------------------------

    fn props_edited(&mut self, e: &PropertyEditEventArgs) {
        let Some(edit) = PropertyEdit::of(e) else { return };
        self.edit(|ed| match edit {
            PropertyEdit::X(v) => {
                ed.set_position(Some(v), None);
            }
            PropertyEdit::Y(v) => {
                ed.set_position(None, Some(v));
            }
            PropertyEdit::Width(v) => {
                ed.set_size(Some(v), None);
            }
            PropertyEdit::Height(v) => {
                ed.set_size(None, Some(v));
            }
            PropertyEdit::Rotation(v) => {
                ed.set_rotation(v);
            }
            PropertyEdit::Radius(v) => {
                ed.set_corner_radius(v);
            }
            PropertyEdit::Fill(Some(color)) => {
                ed.set_fill_color(&color);
            }
            PropertyEdit::Fill(None) => {
                ed.set_fill(Fill::None);
            }
            PropertyEdit::FillOpacity(v) => {
                ed.set_fill_opacity(v);
            }
            PropertyEdit::Stroke(Some(color)) => {
                ed.set_stroke_color(&color);
            }
            PropertyEdit::Stroke(None) => {
                ed.set_stroke_none();
            }
            PropertyEdit::StrokeWidth(v) => {
                ed.set_stroke_width(v);
            }
            PropertyEdit::StrokeOpacity(v) => {
                ed.set_stroke_opacity(v);
            }
            PropertyEdit::Cap(v) => {
                ed.set_stroke_cap(&v);
            }
            PropertyEdit::Join(v) => {
                ed.set_stroke_join(&v);
            }
            PropertyEdit::Dashed(v) => {
                ed.set_stroke_dashed(v);
            }
            PropertyEdit::Opacity(v) => {
                ed.set_opacity(v);
            }
            PropertyEdit::Text(v) => {
                ed.set_text(&v);
            }
            PropertyEdit::FontSize(v) => {
                ed.set_font_size(v);
            }
            PropertyEdit::Bold(v) => {
                let italic = ed.single_leaf().is_some_and(|x| x.italic == Some(true));
                ed.set_font_style(v, italic);
            }
            PropertyEdit::Italic(v) => {
                let bold = ed.single_leaf().is_some_and(|x| x.font_weight.unwrap_or(400.0) >= 600.0);
                ed.set_font_style(bold, v);
            }
            PropertyEdit::TextAlign(v) => {
                ed.set_text_align(&v);
            }
            PropertyEdit::Align(v) => {
                let how = match v.as_str() {
                    "left" => Align::Left,
                    "hcenter" => Align::HCenter,
                    "right" => Align::Right,
                    "top" => Align::Top,
                    "vcenter" => Align::VCenter,
                    _ => Align::Bottom,
                };
                ed.align(how);
            }
            PropertyEdit::Group => {
                ed.group_selection();
            }
            PropertyEdit::Ungroup => {
                ed.ungroup_selection();
            }
            PropertyEdit::Delete => {
                ed.delete_selection();
            }
        });
    }
}
