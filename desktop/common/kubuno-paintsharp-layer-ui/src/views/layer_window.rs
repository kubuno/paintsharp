//! Code-behind of Kubuno Layer's window (`layer_window.kbview`) - Windows Forms' `Form1.cs`.
//!
//! The canvas owns the open image (the editing session of `kubuno-paintsharp-layer-core`: layers, brushes,
//! selection, undo); the window opens an image into it, shows what it reports (`StateChanged`: tool, zoom, layers,
//! colours, undo state, unsaved changes) and turns the ribbon's commands, the tool rail, the options bar and the
//! Layers panel into the canvas' edits.
//!
//! An image comes from the account's library (the start page, `--doc <id>`, through the shared session) or from a
//! local `.kblay` file (`--file <path>`, File > Open). Ctrl+S saves it back where it came from: a server image's layer
//! tree is `PUT` (on a worker thread), a local file is rewritten. A title-bar asterisk marks unsaved changes and
//! closing with changes asks first.

use std::path::{Path, PathBuf};

use kubuno_desktop::forms::StartCommandEventArgs;
use kubuno_desktop::prelude::*;
use kubuno_desktop::views::component::Control as _;
use kubuno_desktop::views::prelude::ChangeSource;
use kubuno_paintsharp_layer_common::library::{self, Created, DocRow, Error, Opened, Session};
use kubuno_paintsharp_layer_common::local;
use kubuno_paintsharp_layer_core::doc::Document;
use kubuno_paintsharp_layer_core::editor::Editor;

use super::new_document_dialog::NewDocumentDialog;
use crate::controls::layer_canvas::{parse_hex, CanvasStateEventArgs, LayerCanvas, Tool};
use crate::controls::layer_list::{LayerList, LayerRow, LayersCommandEventArgs};
use crate::controls::tool_rail::{ToolRail, ToolSelectedEventArgs};
use crate::pages::documents_page::{DocumentsPage, DocumentsPageStatus};
use crate::pages::layers_panel::{LayersPanel, PanelCommandEventArgs};
use crate::pages::options_bar::{OptionChangedEventArgs, OptionsBar};
use crate::Resources;

/// How the window starts: desktop/common's launch options.
pub use kubuno_paintsharp_layer_common::app::Options;

/// Where the open image is saved.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Target {
    /// A new image that was never saved.
    #[default]
    None,
    /// A local `.kblay` file.
    Local(PathBuf),
    /// An image of the account.
    Server(String),
}

/// Kubuno Layer's main window.
#[kubuno_desktop::view("layer_window.kbview")]
pub struct LayerWindow {
    #[control]
    documents: Custom<DocumentsPage>,
    #[control]
    canvas: Custom<LayerCanvas>,
    #[control]
    layer_list: Custom<LayerList>,
    #[control]
    tool_rail: Custom<ToolRail>,
    #[control]
    options_bar: Custom<OptionsBar>,
    #[control]
    layers_panel: Custom<LayersPanel>,
    #[bind]
    window_title: String,
    /// The start page is shown while no image is open.
    #[bind]
    show_documents: bool,
    #[bind]
    show_editor: bool,
    /// The ribbon's active tab.
    #[bind]
    active_ribbon_tab: String,
    #[bind]
    zoom_percent: f32,
    #[bind]
    can_undo: bool,
    #[bind]
    can_redo: bool,
    #[bind]
    has_selection: bool,
    #[bind]
    can_paint: bool,
    /// Whether an account session exists (File > Save to my account).
    #[bind]
    has_session: bool,
    #[bind]
    doc_title: String,
    #[bind]
    info_size: String,
    #[bind]
    info_layers: String,
    #[bind]
    info_location: String,
    #[bind]
    message_text: String,
    #[bind]
    has_message: bool,
    #[bind]
    pointer_text: String,
    #[bind]
    selection_text: String,
    #[bind]
    size_text: String,
    /// The image's name (the title without the unsaved marker).
    title: String,
    dirty: bool,
    target: Target,
    /// The size the server knows for the open image (to `PATCH` it after a crop).
    server_size: Option<(u32, u32)>,
    /// What the canvas last reported, to react to changes only.
    layers: Vec<LayerRow>,
    active_layer: String,
    /// The document the right-click menu was opened on.
    menu_target: String,
    /// A document to open as soon as the window is up (`--doc <id>`).
    pending_open: Option<String>,
    /// A local file to open as soon as the window is up (`--file <path>`).
    pending_file: Option<PathBuf>,
    /// The account's session; `None` while the Kubuno shell shows no account.
    session: Option<Session>,
}

impl LayerWindow {
    pub fn new(options: Options) -> Self {
        let session = match library::session() {
            Ok(s) => Some(s),
            Err(e) => {
                kubuno_desktop::tracing::warn!("[layer] {e}");
                None
            }
        };
        let mut window = Self {
            window_title: Resources::app_title().to_string(),
            show_documents: true,
            show_editor: false,
            active_ribbon_tab: "tab_home".into(),
            zoom_percent: 100.0,
            has_session: session.is_some(),
            pending_open: options.doc,
            pending_file: options.file,
            session,
            ..Self::default()
        };
        window.initialize_component();
        window
    }

    fn layer_window_load(&mut self) {
        let mut header = kubuno_desktop_header_data::FeedConfig::new("kubuno-paintsharp-layer");
        header.proxy = kubuno_desktop_sync::get_proxy();
        kubuno_desktop_header_data::start(kubuno_desktop_header_data::HeaderOptions::for_app(&["paintsharp-layer"]), header, false, self.dispatcher());
        if let Some(path) = self.pending_file.take() {
            self.open_local(&path);
        } else if let Some(id) = self.pending_open.take() {
            self.refresh();
            self.open_document(&id);
        } else {
            self.refresh();
        }
    }

    /// Closing with unsaved changes asks first.
    fn layer_window_closing(&mut self, e: &mut kubuno_desktop::views::events::FormClosingEventArgs) {
        if !self.confirm_discard() {
            e.cancel = true;
        }
    }

    // -- Small helpers ---------------------------------------------------------------------

    /// Runs `f` on the open session.
    fn ed<R>(&mut self, f: impl FnOnce(&mut Editor) -> R) -> Option<R> {
        self.canvas.with(|c| c.edit(f)).flatten()
    }

    /// Whether to go on with an operation that replaces the open image: true when there are no unsaved changes or the
    /// user agrees to lose them.
    fn confirm_discard(&mut self) -> bool {
        if !self.show_editor || !self.dirty {
            return true;
        }
        let answer = ConfirmBox::new(Resources::discard_title(), Resources::discard_text().replace("{name}", &self.title))
            .confirm(Resources::discard_confirm())
            .decline(Resources::cancel())
            .show_owned(self);
        answer == Answer::First
    }

    fn refresh_title(&mut self) {
        let marker = if self.dirty { "* " } else { "" };
        self.window_title = format!("{marker}{} - {}", self.title, Resources::app_title());
        self.doc_title = self.title.clone();
    }

    fn message(&mut self, text: impl Into<String>) {
        self.message_text = text.into();
        self.has_message = !self.message_text.is_empty();
    }

    /// Puts `editor` on screen as the open image.
    fn open_editor(&mut self, editor: Editor, title: String, target: Target, server_size: Option<(u32, u32)>) {
        self.title = title;
        self.dirty = editor.is_dirty();
        self.target = target;
        self.server_size = server_size;
        self.layers.clear();
        self.active_layer.clear();
        self.canvas.with(|c| {
            c.open(editor);
            c.focus();
        });
        self.show_documents = false;
        self.show_editor = true;
        self.active_ribbon_tab = "tab_home".into();
        self.message("");
        self.refresh_title();
        self.info_location = match &self.target {
            Target::None => Resources::info_location_new().to_string(),
            Target::Local(p) => p.display().to_string(),
            Target::Server(_) => Resources::info_location_account().to_string(),
        };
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
            drop(dispatcher.begin_invoke(move |w: &mut LayerWindow| w.on_rows(rows)));
        });
    }

    fn on_rows(&mut self, rows: Result<Vec<DocRow>, Error>) {
        match rows {
            Ok(rows) => {
                self.documents.with(|d| d.show(&rows));
            }
            Err(e) => {
                kubuno_desktop::tracing::warn!("[layer] the list could not be read: {e}");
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

    /// An error of a worker thread: shown on the start page, or in the status bar while editing.
    fn on_failed(&mut self, e: Error) {
        kubuno_desktop::tracing::warn!("[layer] {e}");
        if self.show_editor {
            self.message(Resources::status_failed().replace("{error}", &e.to_string()));
        } else {
            self.documents.with(|d| d.show_status(DocumentsPageStatus::Failed(e.to_string())));
        }
    }

    fn documents_command(&mut self, e: &StartCommandEventArgs) {
        match e.command.as_str() {
            "open" => self.open_document(&e.id),
            "new" => self.new_account_document(),
            "menu" => {
                self.menu_target = e.id.clone();
                // The menu opens at the pointer (window client coordinates).
                kubuno_desktop::views::window::show_context_menu("start_menu", kubuno_desktop::views::window::MenuAnchor::Point(e.client_x, e.client_y));
            }
            _ => {}
        }
    }

    // -- New ---------------------------------------------------------------------

    /// The start page's New: asks for the name, creates the document on the server, then opens it.
    fn new_account_document(&mut self) {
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
            drop(dispatcher.begin_invoke(move |w: &mut LayerWindow| w.on_created(created)));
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

    /// File > New (Ctrl+N): a blank local image of the size and background the dialog asks.
    fn new_execute(&mut self) {
        if !self.confirm_discard() {
            return;
        }
        let Some(spec) = NewDocumentDialog::ask(self) else { return };
        match spec.editor() {
            Some(editor) => self.open_editor(editor, Resources::default_title().to_string(), Target::None, None),
            None => self.message(Resources::msg_bad_size()),
        }
    }

    // -- Open --------------------------------------------------------------------

    /// Reads document `id` on a worker thread and shows it in the editor when it arrives.
    fn open_document(&mut self, id: &str) {
        let Some(session) = self.session.clone() else { return };
        if id.is_empty() || !self.confirm_discard() {
            return;
        }
        let Some(dispatcher) = self.dispatcher() else { return };
        let id = id.to_string();
        std::thread::spawn(move || {
            let opened = library::open(&session, &id);
            drop(dispatcher.begin_invoke(move |w: &mut LayerWindow| w.on_opened(opened)));
        });
    }

    fn on_opened(&mut self, opened: Result<Opened, Error>) {
        match opened {
            Ok(o) => match Document::from_doc(&o.doc) {
                Ok(doc) => {
                    let size = (doc.width, doc.height);
                    self.open_editor(Editor::new(doc), o.title, Target::Server(o.id), Some(size));
                }
                Err(e) => {
                    kubuno_desktop::tracing::warn!("[layer] the document cannot be read: {e}");
                    self.on_failed(Error::Validation(e.to_string()));
                }
            },
            Err(e) => self.on_failed(e),
        }
    }

    /// Opens a local `.kblay` file.
    fn open_local(&mut self, path: &Path) {
        match local::open(path) {
            Ok(editor) => self.open_editor(editor, local::title_of(path), Target::Local(path.to_path_buf()), None),
            Err(e) => {
                kubuno_desktop::tracing::warn!("[layer] {}: {e}", path.display());
                self.message(Resources::status_failed().replace("{error}", &e.to_string()));
                if !self.show_editor {
                    self.documents.with(|d| d.show_status(DocumentsPageStatus::Failed(e.to_string())));
                }
            }
        }
    }

    /// File > Open (Ctrl+O): a local `.kblay` file.
    fn open_execute(&mut self) {
        if !self.confirm_discard() {
            return;
        }
        let mut dialog = OpenFileDialog::new();
        dialog.filter = Resources::file_filter_open().to_string();
        if dialog.show_dialog_owned(self) != DialogResult::Ok {
            return;
        }
        let Some(path) = dialog.file_name else { return };
        self.open_local(&path);
    }

    /// File > My images: the start page again, with a fresh list.
    fn back_to_list_click(&mut self) {
        if !self.confirm_discard() {
            return;
        }
        self.dirty = false;
        self.window_title = Resources::app_title().to_string();
        self.show_editor = false;
        self.show_documents = true;
        self.refresh();
    }

    fn bs_close_click(&mut self) {
        self.close();
    }

    // -- Save ----------------------------------------------------------------------

    /// Ctrl+S: back where the image came from; a new image asks for a file.
    fn save_execute(&mut self) {
        match self.target.clone() {
            Target::None => self.save_as_execute(),
            Target::Local(path) => self.save_local(&path),
            Target::Server(id) => self.save_server(&id),
        }
    }

    fn save_local(&mut self, path: &Path) {
        let result = self.ed(|e| local::save(path, e));
        match result {
            Some(Ok(())) => {
                self.target = Target::Local(path.to_path_buf());
                self.title = local::title_of(path);
                self.message(Resources::msg_saved());
                self.info_location = path.display().to_string();
            }
            Some(Err(e)) => {
                kubuno_desktop::tracing::warn!("[layer] {}: {e}", path.display());
                self.message(Resources::status_failed().replace("{error}", &e.to_string()));
            }
            None => {}
        }
    }

    /// Ctrl+Shift+S: a local `.kblay` file.
    fn save_as_execute(&mut self) {
        if !self.show_editor {
            return;
        }
        let mut dialog = SaveFileDialog::new();
        dialog.filter = Resources::file_filter_save().to_string();
        dialog.default_ext = "kblay".into();
        dialog.file_name = Some(kubuno_desktop::safe_file_name(&self.title, "image").into());
        if dialog.show_dialog_owned(self) != DialogResult::Ok {
            return;
        }
        let Some(mut path) = dialog.file_name else { return };
        if path.extension().is_none() {
            path.set_extension("kblay");
        }
        self.save_local(&path);
    }

    /// Saves the layer tree of server image `id` on a worker thread.
    fn save_server(&mut self, id: &str) {
        let Some(session) = self.session.clone() else {
            self.message(Resources::start_signed_out());
            return;
        };
        let Some(dispatcher) = self.dispatcher() else { return };
        let prepared = self.ed(|e| e.to_structure().map(|s| (s, (e.width(), e.height()), e.revision())));
        let (structure, size, revision) = match prepared {
            Some(Ok(p)) => p,
            Some(Err(e)) => {
                self.message(Resources::status_failed().replace("{error}", &e.to_string()));
                return;
            }
            None => return,
        };
        let patch = (self.server_size != Some(size)).then_some(size);
        self.message(Resources::msg_saving());
        let id = id.to_string();
        std::thread::spawn(move || {
            let done = library::save(&session, &id, structure, patch);
            drop(dispatcher.begin_invoke(move |w: &mut LayerWindow| w.on_saved(done, revision, size)));
        });
    }

    fn on_saved(&mut self, done: Result<(), Error>, revision: u64, size: (u32, u32)) {
        match done {
            Ok(()) => {
                self.server_size = Some(size);
                // Edits made while the request was in flight stay unsaved.
                self.ed(|e| {
                    if e.revision() == revision {
                        e.mark_saved();
                    }
                });
                self.message(Resources::msg_saved());
            }
            Err(e) => self.on_failed(e),
        }
    }

    /// File > Save to my account: creates an image of the account for a local or new image and saves it there.
    fn save_account_execute(&mut self) {
        let Some(session) = self.session.clone() else { return };
        if !self.show_editor {
            return;
        }
        let Some(title) = InputBox::new(Resources::new_title())
            .message(Resources::new_message())
            .value(self.title.as_str())
            .cancel(Resources::cancel())
            .allow_empty(false)
            .ask_owned(self)
        else {
            return;
        };
        let Some(dispatcher) = self.dispatcher() else { return };
        self.message(Resources::msg_saving());
        std::thread::spawn(move || {
            let created = library::library(&session).create_titled(title.trim());
            drop(dispatcher.begin_invoke(move |w: &mut LayerWindow| w.on_account_created(title, created)));
        });
    }

    fn on_account_created(&mut self, title: String, created: Result<Created, Error>) {
        match created {
            Ok(c) => {
                self.title = title.trim().to_string();
                self.target = Target::Server(c.id.clone());
                self.server_size = None;
                self.info_location = Resources::info_location_account().to_string();
                self.save_server(&c.id);
            }
            Err(e) => self.on_failed(e),
        }
    }

    /// File > Export PNG: the flattened image.
    fn export_execute(&mut self) {
        if !self.show_editor {
            return;
        }
        let mut dialog = SaveFileDialog::new();
        dialog.filter = Resources::file_filter_png().to_string();
        dialog.default_ext = "png".into();
        dialog.file_name = Some(kubuno_desktop::safe_file_name(&self.title, "image").into());
        if dialog.show_dialog_owned(self) != DialogResult::Ok {
            return;
        }
        let Some(mut path) = dialog.file_name else { return };
        if path.extension().is_none() {
            path.set_extension("png");
        }
        match self.ed(|e| e.export_png()) {
            Some(Ok(bytes)) => match std::fs::write(&path, bytes) {
                Ok(()) => self.message(Resources::msg_exported().replace("{path}", &path.display().to_string())),
                Err(e) => self.message(Resources::status_failed().replace("{error}", &e.to_string())),
            },
            Some(Err(e)) => self.message(Resources::status_failed().replace("{error}", &e.to_string())),
            None => {}
        }
    }

    // -- Edit ----------------------------------------------------------------------

    fn undo_execute(&mut self) {
        self.ed(|e| e.undo());
    }
    fn redo_execute(&mut self) {
        self.ed(|e| e.redo());
    }
    fn select_all_execute(&mut self) {
        self.ed(|e| e.select_all());
    }
    fn deselect_execute(&mut self) {
        self.ed(|e| e.deselect());
    }
    fn fill_fg_execute(&mut self) {
        let c = self.canvas.with(|c| c.fg()).unwrap_or([0, 0, 0, 255]);
        self.fill(c);
    }
    fn fill_bg_execute(&mut self) {
        let c = self.canvas.with(|c| c.bg()).unwrap_or([255, 255, 255, 255]);
        self.fill(c);
    }
    fn fill(&mut self, color: [u8; 4]) {
        if self.ed(|e| e.fill_selection(color)) == Some(false) {
            self.message(Resources::msg_cannot_paint());
        }
    }
    fn clear_execute(&mut self) {
        if self.ed(|e| e.clear_selection()) == Some(false) {
            self.message(Resources::msg_cannot_paint());
        }
    }
    fn crop_execute(&mut self) {
        self.ed(|e| e.crop_to_selection());
    }

    // -- Layers --------------------------------------------------------------------

    fn layer_add_execute(&mut self) {
        let name = Resources::layer_default_name().replace("{n}", &(self.layers.len() + 1).to_string());
        self.ed(|e| e.add_layer(&name));
    }
    fn layer_duplicate_execute(&mut self) {
        let suffix = Resources::layer_copy_suffix().to_string();
        self.ed(|e| e.active().map(str::to_string).and_then(|id| e.duplicate_layer(&id, &suffix)));
    }
    fn layer_delete_execute(&mut self) {
        self.ed(|e| e.active().map(str::to_string).map(|id| e.delete_layer(&id)));
    }
    fn layer_up_execute(&mut self) {
        self.ed(|e| e.active().map(str::to_string).map(|id| e.move_layer(&id, true)));
    }
    fn layer_down_execute(&mut self) {
        self.ed(|e| e.active().map(str::to_string).map(|id| e.move_layer(&id, false)));
    }
    fn layer_rename_execute(&mut self) {
        let id = self.active_layer.clone();
        self.rename_layer(&id);
    }

    fn rename_layer(&mut self, id: &str) {
        let Some(current) = self.layers.iter().find(|l| l.id == id).map(|l| l.name.clone()) else { return };
        let Some(name) = InputBox::new(Resources::rename_title())
            .message(Resources::layer_rename_message())
            .value(current.as_str())
            .cancel(Resources::cancel())
            .allow_empty(false)
            .ask_owned(self)
        else {
            return;
        };
        let name = name.trim().to_string();
        if !name.is_empty() && name != current {
            let id = id.to_string();
            self.ed(|e| e.rename(&id, &name));
        }
    }

    /// A row of the layers list: select, show/hide, lock, rename.
    fn layers_command(&mut self, e: &LayersCommandEventArgs) {
        let id = e.id.clone();
        match e.command.as_str() {
            "activate" => {
                self.ed(|ed| ed.set_active(&id));
            }
            "visible" => {
                let now = self.layers.iter().find(|l| l.id == id).is_some_and(|l| l.visible);
                self.ed(|ed| ed.set_visible(&id, !now));
            }
            "lock" => {
                let now = self.layers.iter().find(|l| l.id == id).is_some_and(|l| l.locked);
                self.ed(|ed| ed.set_locked(&id, !now));
            }
            "rename" => self.rename_layer(&id),
            _ => {}
        }
    }

    /// The Layers panel's buttons, blend mode and opacity.
    fn panel_command(&mut self, e: &PanelCommandEventArgs) {
        match e.command.as_str() {
            "add" => self.layer_add_execute(),
            "duplicate" => self.layer_duplicate_execute(),
            "delete" => self.layer_delete_execute(),
            "up" => self.layer_up_execute(),
            "down" => self.layer_down_execute(),
            "blend" => {
                let key = e.value.clone();
                self.ed(|ed| ed.active().map(str::to_string).map(|id| ed.set_blend(&id, &key)));
            }
            "opacity" => {
                let v: f64 = e.value.parse().unwrap_or(100.0);
                self.ed(|ed| ed.active().map(str::to_string).map(|id| ed.set_opacity(&id, v)));
            }
            _ => {}
        }
    }

    // -- Tools and options ---------------------------------------------------------

    fn tool_selected(&mut self, e: &ToolSelectedEventArgs) {
        if let Some(t) = Tool::from_id(&e.tool) {
            self.canvas.with(|c| {
                c.set_tool(t);
                c.focus();
            });
        }
    }

    fn option_changed(&mut self, e: &OptionChangedEventArgs) {
        let value = e.value.clone();
        match e.key.as_str() {
            "fg" => {
                if let Some(c) = parse_hex(&value) {
                    self.canvas.with(|v| v.set_colors(Some(c), None));
                }
            }
            "bg" => {
                if let Some(c) = parse_hex(&value) {
                    self.canvas.with(|v| v.set_colors(None, Some(c)));
                }
            }
            "swap" => {
                self.canvas.with(|v| v.swap_colors());
            }
            key => {
                if let Ok(n) = value.parse::<f32>() {
                    self.canvas.with(|v| v.set_option(key, n));
                }
            }
        }
    }

    // -- View ------------------------------------------------------------------------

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

    // -- What the canvas reports ----------------------------------------------------------

    fn canvas_state_changed(&mut self, e: &CanvasStateEventArgs) {
        self.zoom_percent = e.zoom;
        self.can_undo = e.can_undo;
        self.can_redo = e.can_redo;
        self.has_selection = e.has_selection;
        self.can_paint = e.can_paint;
        self.selection_text = e.selection_text.clone();
        self.size_text = format!("{} x {} px", e.width, e.height);
        self.info_size = self.size_text.clone();
        self.info_layers = e.layers.len().to_string();
        self.pointer_text = if e.has_cursor { format!("{}, {}", e.cursor_x, e.cursor_y) } else { String::new() };
        if !e.message.is_empty() {
            self.message(e.message.clone());
        }
        if e.dirty != self.dirty && e.has_document {
            if e.dirty {
                self.message("");
            }
            self.dirty = e.dirty;
            self.refresh_title();
        }
        self.tool_rail.with(|r| r.set_active(&e.tool));
        self.options_bar.with(|o| o.show(&e.tool, &e.fg, &e.bg, e.size, e.hardness, e.opacity, e.flow, e.tolerance));
        let active = (!e.active.is_empty()).then_some((e.active_blend.as_str(), e.active_opacity));
        self.layers_panel.with(|p| p.show(active));
        if self.layers != e.layers || self.active_layer != e.active {
            self.layers = e.layers.clone();
            self.active_layer = e.active.clone();
            let (rows, active) = (e.layers.clone(), e.active.clone());
            self.layer_list.with(|l| l.set_layers(rows, active));
        }
    }

    // -- The right-click menu of the start page ----------------------------------------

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
            drop(dispatcher.begin_invoke(move |w: &mut LayerWindow| w.on_changed(done)));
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
            drop(dispatcher.begin_invoke(move |w: &mut LayerWindow| w.on_changed(done)));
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
