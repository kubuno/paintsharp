//! Code-behind of Kubuno Vertex's window (`vertex_window.kbview`) - Windows Forms' `Form1.cs`.
//!
//! The window has two states. The start page lists the account's scenes through the shared session (on a worker
//! thread, the result posted back to the window thread) and turns its commands (New, Open, and the right-click
//! menu's Open / Rename / Move to trash) into server calls. An opened scene - from the account (`--doc`, the list)
//! or from a local `.kbscn` file (`--file <path>`) - shows the editor: the viewport owns the open scene (the
//! engine's [`Editor`](kubuno_paintsharp_vertex_core::Editor), camera and renderer); the window binds what it
//! reports (`StateChanged`: counts, history, selection, tool, zoom), fills the scene tree and the Properties panel
//! from it, turns the ribbon's and the tool column's commands into the viewport's operations, and saves (Ctrl+S)
//! to the account or the file.

use kubuno_desktop::forms::StartCommandEventArgs;
use kubuno_desktop::prelude::*;
use kubuno_paintsharp_vertex_common::library::{self, Created, DocRow, Error, Opened, Session};
use kubuno_paintsharp_vertex_common::local::LocalScene;
use kubuno_paintsharp_vertex_common::props::ObjectProps;
use kubuno_paintsharp_vertex_core::{Prim, Scene, ViewPreset};

use crate::controls::scene_tree::{SceneTree, TreeClickEventArgs, TreeRow};
use crate::controls::viewport::{SceneViewport, Tool, ViewportState};
use crate::pages::documents_page::{DocumentsPage, DocumentsPageStatus};
use crate::pages::properties_page::{PropertiesPage, PropertyEditEventArgs};
use crate::Resources;

/// How the window starts: desktop/common's launch options.
pub use kubuno_paintsharp_vertex_common::app::Options;

/// The ribbon's content tabs are shown once a scene is open (the File backstage is the active tab before).
fn ribbon_tabs(has_document: bool) -> (bool, String) {
    (has_document, if has_document { "tab_home" } else { "backstage" }.to_string())
}

/// Where the open scene is stored.
#[derive(Debug, Clone, PartialEq, Default)]
enum Source {
    /// A scene of the account (its id).
    Server(String),
    /// A local `.kbscn` file.
    File,
    /// Nothing open.
    #[default]
    None,
}

/// Kubuno Vertex's main window.
#[kubuno_desktop::view("vertex_window.kbview")]
pub struct VertexWindow {
    #[control]
    documents: Custom<DocumentsPage>,
    #[control]
    viewport: Custom<SceneViewport>,
    #[control]
    scene_tree: Custom<SceneTree>,
    #[control]
    properties: Custom<PropertiesPage>,
    #[bind]
    window_title: String,
    /// The start page is shown while no document is open.
    #[bind]
    show_documents: bool,
    #[bind]
    show_editor: bool,
    /// Whether the ribbon's content tabs are shown: hidden until a scene is open.
    #[bind]
    show_content_tabs: bool,
    #[bind]
    active_ribbon_tab: String,
    #[bind]
    zoom_percent: f32,
    // -- Tools and view ---
    #[bind]
    tool_select: bool,
    #[bind]
    tool_move: bool,
    #[bind]
    tool_rotate: bool,
    #[bind]
    tool_scale: bool,
    #[bind]
    show_grid: bool,
    #[bind]
    wireframe: bool,
    #[bind]
    snap: bool,
    // -- Editing ---
    #[bind]
    can_undo: bool,
    #[bind]
    can_redo: bool,
    #[bind]
    has_selection: bool,
    #[bind]
    has_objects: bool,
    #[bind]
    can_save: bool,
    // -- The Backstage and the status bar ---
    #[bind]
    doc_title: String,
    #[bind]
    location_text: String,
    #[bind]
    objects_text: String,
    #[bind]
    vertices_text: String,
    #[bind]
    faces_text: String,
    #[bind]
    objects_status: String,
    #[bind]
    counts_status: String,
    #[bind]
    selection_status: String,
    #[bind]
    saved_status: String,
    /// The document the right-click menu was opened on.
    menu_target: String,
    /// A document to open as soon as the window is up (`--doc <id>`).
    pending_open: Option<String>,
    /// A local file to open as soon as the window is up (`--file <path>`).
    pending_file: Option<std::path::PathBuf>,
    /// The account's session; `None` while the Kubuno shell shows no account.
    session: Option<Session>,
    source: Source,
    local: Option<LocalScene>,
    /// The title of the open scene, without the dirty marker.
    title: String,
    dirty: bool,
    /// The last state the viewport reported (to refresh the panels only when the objects changed).
    last_revision: Option<u64>,
    /// A save to the account is under way.
    saving: bool,
}

impl VertexWindow {
    pub fn new(options: Options) -> Self {
        let session = match library::session() {
            Ok(s) => Some(s),
            Err(e) => {
                kubuno_desktop::tracing::warn!("[vertex] {e}");
                None
            }
        };
        let tabs = ribbon_tabs(options.file.is_some());
        let mut window = Self {
            window_title: Resources::app_title().to_string(),
            show_documents: options.file.is_none(),
            show_editor: options.file.is_some(),
            show_content_tabs: tabs.0,
            active_ribbon_tab: tabs.1,
            zoom_percent: 100.0,
            tool_move: true,
            show_grid: true,
            pending_open: options.doc,
            pending_file: options.file,
            session,
            source: Source::None,
            ..Self::default()
        };
        window.initialize_component();
        window
    }

    fn vertex_window_load(&mut self) {
        let mut header = kubuno_desktop_header_data::FeedConfig::new("kubuno-paintsharp-vertex");
        header.proxy = kubuno_desktop_sync::get_proxy();
        kubuno_desktop_header_data::start(kubuno_desktop_header_data::HeaderOptions::for_app(&["paintsharp-vertex"]), header, false, self.dispatcher());
        if let Some(path) = self.pending_file.take() {
            self.open_file(&path);
            return;
        }
        self.refresh();
        if let Some(id) = self.pending_open.take() {
            self.open_document(&id);
        }
    }

    /// Asks to save a dirty scene before the window closes.
    fn vertex_window_closing(&mut self, e: &mut kubuno_desktop::views::events::FormClosingEventArgs) {
        if !self.dirty || self.source == Source::None {
            return;
        }
        let answer = ConfirmBox::new(Resources::unsaved_title(), Resources::unsaved_text().replace("{title}", &self.title))
            .confirm(Resources::cmd_save())
            .decline(Resources::unsaved_discard())
            .other(Resources::cancel())
            .show_owned(self);
        match answer {
            Answer::First => {
                if let Err(message) = self.save_blocking() {
                    kubuno_desktop::tracing::warn!("[vertex] {message}");
                    e.cancel = true;
                    self.saved_status = message;
                }
            }
            Answer::Second => {}
            _ => e.cancel = true,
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
            drop(dispatcher.begin_invoke(move |w: &mut VertexWindow| w.on_rows(rows)));
        });
    }

    fn on_rows(&mut self, rows: Result<Vec<DocRow>, Error>) {
        match rows {
            Ok(rows) => {
                self.documents.with(|d| {
                    d.show(&rows);
                });
            }
            Err(e) => {
                kubuno_desktop::tracing::warn!("[vertex] the list could not be read: {e}");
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
        kubuno_desktop::tracing::warn!("[vertex] {e}");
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
            drop(dispatcher.begin_invoke(move |w: &mut VertexWindow| w.on_created(created)));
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

    /// Reads document `id` on a worker thread and shows it in the editor when it arrives.
    fn open_document(&mut self, id: &str) {
        let Some(session) = self.session.clone() else { return };
        if id.is_empty() {
            return;
        }
        let Some(dispatcher) = self.dispatcher() else { return };
        let id = id.to_string();
        std::thread::spawn(move || {
            let opened = library::open(&session, &id);
            drop(dispatcher.begin_invoke(move |w: &mut VertexWindow| w.on_opened(opened)));
        });
    }

    fn on_opened(&mut self, opened: Result<Opened, Error>) {
        match opened {
            Ok(doc) => {
                self.source = Source::Server(doc.id.clone());
                self.local = None;
                self.location_text = Resources::location_account().to_string();
                self.show_scene(&doc.title, doc.scene);
            }
            Err(e) => self.on_failed(e),
        }
    }

    /// Opens a local `.kbscn` file (`--file`).
    fn open_file(&mut self, path: &std::path::Path) {
        match LocalScene::read(path) {
            Ok(local) => {
                let (title, scene) = (local.title(), local.scene.clone());
                self.source = Source::File;
                self.location_text = path.display().to_string();
                self.local = Some(local);
                self.show_scene(&title, scene);
            }
            Err(message) => {
                kubuno_desktop::tracing::error!("[vertex] {message}");
                MessageBox::show_owned(self, &message, Resources::app_title(), MessageBoxButtons::Ok, MessageBoxIcon::Error);
                self.show_editor = false;
                self.show_documents = true;
                self.refresh();
            }
        }
    }

    /// Puts a scene on screen.
    fn show_scene(&mut self, title: &str, scene: Scene) {
        self.title = title.to_string();
        self.doc_title = title.to_string();
        self.dirty = false;
        self.last_revision = None;
        self.viewport.with(|v| {
            v.open(scene);
            v.focus();
        });
        self.show_documents = false;
        self.show_editor = true;
        let tabs = ribbon_tabs(true);
        self.show_content_tabs = tabs.0;
        self.active_ribbon_tab = tabs.1;
        self.update_title();
        self.saved_status = String::new();
        self.update_panels();
        // The keyboard shortcuts of the viewport need the focus.
        self.viewport.with(|v| v.focus());
    }

    fn update_title(&mut self) {
        let mark = if self.dirty { "*" } else { "" };
        self.window_title = if self.source == Source::None { Resources::app_title().to_string() } else { format!("{}{mark} - {}", self.title, Resources::app_title()) };
    }

    /// The editor's Back: the start page again, with a fresh list.
    fn back_to_list(&mut self) {
        if self.dirty && !self.confirm_discard() {
            return;
        }
        self.source = Source::None;
        self.local = None;
        self.dirty = false;
        self.update_title();
        self.show_editor = false;
        self.show_documents = true;
        self.show_content_tabs = false;
        self.refresh();
    }

    /// « Save changes? » for a dirty scene: true when it may be left (saved or discarded).
    fn confirm_discard(&mut self) -> bool {
        let answer = ConfirmBox::new(Resources::unsaved_title(), Resources::unsaved_text().replace("{title}", &self.title))
            .confirm(Resources::cmd_save())
            .decline(Resources::unsaved_discard())
            .other(Resources::cancel())
            .show_owned(self);
        match answer {
            Answer::First => self.save_blocking().is_ok(),
            Answer::Second => true,
            _ => false,
        }
    }

    // -- Save --------------------------------------------------------------------

    /// The scene being edited.
    fn current_scene(&self) -> Option<Scene> {
        self.viewport.with_ref(|v| v.editor().scene().clone())
    }

    /// Saves and waits (a local file, or the account on the calling thread); `Err` is a message to show.
    fn save_blocking(&mut self) -> Result<(), String> {
        let Some(scene) = self.current_scene() else { return Ok(()) };
        match self.source.clone() {
            Source::File => {
                let local = self.local.as_mut().ok_or_else(|| "no file".to_string())?;
                local.write(&scene)?;
            }
            Source::Server(id) => {
                let session = self.session.clone().ok_or_else(|| Error::NotSignedIn.to_string())?;
                library::save(&session, &id, &scene).map_err(|e| e.to_string())?;
            }
            Source::None => return Ok(()),
        }
        self.viewport.with(|v| v.mark_saved());
        self.dirty = false;
        self.update_title();
        self.saved_status = Resources::saved().to_string();
        Ok(())
    }

    /// Ctrl+S: saves a local file at once, an account scene on a worker thread.
    fn save_execute(&mut self) {
        let Some(scene) = self.current_scene() else { return };
        match self.source.clone() {
            Source::File => match self.save_blocking() {
                Ok(()) => {}
                Err(message) => {
                    kubuno_desktop::tracing::warn!("[vertex] {message}");
                    self.saved_status = Resources::save_failed().replace("{error}", &message);
                }
            },
            Source::Server(id) => {
                let (Some(session), Some(dispatcher)) = (self.session.clone(), self.dispatcher()) else { return };
                if self.saving {
                    return;
                }
                self.saving = true;
                self.saved_status = Resources::saving().to_string();
                let revision = self.viewport.with_ref(|v| v.editor().revision()).unwrap_or(0);
                std::thread::spawn(move || {
                    let done = library::save(&session, &id, &scene);
                    drop(dispatcher.begin_invoke(move |w: &mut VertexWindow| w.on_saved(done, revision)));
                });
            }
            Source::None => {}
        }
    }

    fn on_saved(&mut self, done: Result<(), Error>, revision: u64) {
        self.saving = false;
        match done {
            Ok(()) => {
                // Edits made while the save was under way keep the scene dirty.
                let unchanged = self.viewport.with_ref(|v| v.editor().revision()) == Some(revision);
                if unchanged {
                    self.viewport.with(|v| v.mark_saved());
                    self.dirty = false;
                    self.update_title();
                }
                self.saved_status = Resources::saved().to_string();
            }
            Err(e) => {
                kubuno_desktop::tracing::warn!("[vertex] {e}");
                self.saved_status = Resources::save_failed().replace("{error}", &e.to_string());
            }
        }
    }

    fn bs_save_click(&mut self) {
        self.save_execute();
    }

    /// Export OBJ: asks where, then writes the OBJ and its MTL.
    fn export_obj_execute(&mut self) {
        let mut dialog = SaveFileDialog::new();
        dialog.filter = format!("{}|*.obj", Resources::obj_filter());
        dialog.default_ext = "obj".to_string();
        dialog.file_name = Some(format!("{}.obj", kubuno_desktop::safe_file_name(&self.title, "scene")).into());
        if dialog.show_dialog_owned(self) != DialogResult::Ok {
            return;
        }
        let Some(path) = dialog.file_name else { return };
        let mtl_path = path.with_extension("mtl");
        let mtl_name = mtl_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "scene.mtl".to_string());
        let Some((obj, mtl)) = self.viewport.with(|v| v.export_obj(&mtl_name)) else { return };
        let result = std::fs::write(&path, obj).and_then(|()| std::fs::write(&mtl_path, mtl));
        self.saved_status = match result {
            Ok(()) => Resources::exported().replace("{file}", &path.display().to_string()),
            Err(e) => Resources::save_failed().replace("{error}", &e.to_string()),
        };
    }

    fn bs_export_click(&mut self) {
        self.export_obj_execute();
    }

    fn bs_close_click(&mut self) {
        if self.source == Source::File || !self.show_editor {
            self.close();
        } else {
            self.back_to_list();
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
            drop(dispatcher.begin_invoke(move |w: &mut VertexWindow| w.on_changed(done)));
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
            drop(dispatcher.begin_invoke(move |w: &mut VertexWindow| w.on_changed(done)));
        });
    }

    /// A rename or a trash is done: the list is read again.
    fn on_changed(&mut self, done: Result<(), Error>) {
        match done {
            Ok(()) => self.refresh(),
            Err(e) => self.on_failed(e),
        }
    }

    // -- Tools -------------------------------------------------------------------

    fn set_tool(&mut self, tool: Tool) {
        self.viewport.with(|v| v.set_tool(tool));
        self.apply_tool_flags(tool);
    }

    fn apply_tool_flags(&mut self, tool: Tool) {
        self.tool_select = tool == Tool::Select;
        self.tool_move = tool == Tool::Move;
        self.tool_rotate = tool == Tool::Rotate;
        self.tool_scale = tool == Tool::Scale;
    }

    fn tool_select_execute(&mut self) {
        self.set_tool(Tool::Select);
    }
    fn tool_move_execute(&mut self) {
        self.set_tool(Tool::Move);
    }
    fn tool_rotate_execute(&mut self) {
        self.set_tool(Tool::Rotate);
    }
    fn tool_scale_execute(&mut self) {
        self.set_tool(Tool::Scale);
    }

    // -- Add ---------------------------------------------------------------------

    fn add(&mut self, prim: Prim) {
        self.viewport.with(|v| v.add_primitive(prim));
    }
    fn add_box_execute(&mut self) {
        self.add(Prim::Box);
    }
    fn add_sphere_execute(&mut self) {
        self.add(Prim::Sphere);
    }
    fn add_cylinder_execute(&mut self) {
        self.add(Prim::Cylinder);
    }
    fn add_plane_execute(&mut self) {
        self.add(Prim::Plane);
    }
    fn add_cone_execute(&mut self) {
        self.add(Prim::Cone);
    }

    // -- Editing -----------------------------------------------------------------

    fn undo_execute(&mut self) {
        self.viewport.with(|v| v.undo());
    }
    fn redo_execute(&mut self) {
        self.viewport.with(|v| v.redo());
    }
    fn delete_execute(&mut self) {
        self.viewport.with(|v| v.delete_selection());
    }
    fn duplicate_execute(&mut self) {
        self.viewport.with(|v| v.duplicate_selection());
    }
    fn select_all_execute(&mut self) {
        self.viewport.with(|v| v.select_all());
    }
    fn hide_execute(&mut self) {
        self.viewport.with(|v| v.hide_selected());
    }
    fn show_all_execute(&mut self) {
        self.viewport.with(|v| v.show_all());
    }

    // -- View --------------------------------------------------------------------

    fn grid_execute(&mut self) {
        let on = !self.show_grid;
        self.show_grid = on;
        self.viewport.with(|v| v.set_grid(on));
    }
    fn wireframe_execute(&mut self) {
        let on = !self.wireframe;
        self.wireframe = on;
        self.viewport.with(|v| v.set_wireframe(on));
    }
    fn snap_execute(&mut self) {
        let on = !self.snap;
        self.snap = on;
        self.viewport.with(|v| v.set_snap(on));
    }
    fn view_front_execute(&mut self) {
        self.viewport.with(|v| v.view_preset(ViewPreset::Front));
    }
    fn view_right_execute(&mut self) {
        self.viewport.with(|v| v.view_preset(ViewPreset::Right));
    }
    fn view_top_execute(&mut self) {
        self.viewport.with(|v| v.view_preset(ViewPreset::Top));
    }
    fn view_iso_execute(&mut self) {
        self.viewport.with(|v| v.view_preset(ViewPreset::Iso));
    }
    fn focus_execute(&mut self) {
        self.viewport.with(|v| v.focus());
    }
    fn zin_execute(&mut self) {
        self.viewport.with(|v| v.zoom_in());
    }
    fn zout_execute(&mut self) {
        self.viewport.with(|v| v.zoom_out());
    }
    fn zreset_execute(&mut self) {
        self.viewport.with(|v| v.zoom_reset());
    }
    fn status_zoom_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if e.source == kubuno_desktop::views::events::ChangeSource::User {
            self.viewport.with(|v| v.set_zoom_percent(e.new));
        }
    }

    // -- What the viewport reports ----------------------------------------------

    fn viewport_state_changed(&mut self, e: &ViewportState) {
        self.zoom_percent = e.zoom;
        self.can_undo = e.can_undo;
        self.can_redo = e.can_redo;
        self.has_selection = e.selected > 0;
        self.has_objects = e.objects > 0;
        self.can_save = self.source != Source::None;
        self.show_grid = e.grid;
        self.wireframe = e.wireframe;
        self.snap = e.snap;
        let tool = match e.tool.as_str() {
            "select" => Tool::Select,
            "rotate" => Tool::Rotate,
            "scale" => Tool::Scale,
            _ => Tool::Move,
        };
        self.apply_tool_flags(tool);
        if self.dirty != e.dirty {
            self.dirty = e.dirty;
            self.update_title();
        }
        self.objects_text = e.objects.to_string();
        self.vertices_text = e.vertices.to_string();
        self.faces_text = e.faces.to_string();
        self.objects_status = Resources::status_objects().replace("{n}", &e.objects.to_string());
        self.counts_status = Resources::status_counts().replace("{v}", &e.vertices.to_string()).replace("{f}", &e.faces.to_string());
        self.selection_status = if e.selected == 0 { String::new() } else { Resources::status_selected().replace("{n}", &e.selected.to_string()) };
        if self.last_revision != Some(e.revision) {
            self.last_revision = Some(e.revision);
            self.update_panels();
        } else {
            self.update_selection_rows();
        }
    }

    // -- Panels ------------------------------------------------------------------

    /// The scene tree rows and the Properties panel, from the viewport's editor.
    fn update_panels(&mut self) {
        self.update_selection_rows();
        let props = self.viewport.with_ref(|v| v.active_object()).flatten().map(|o| ObjectProps::of(&o));
        self.properties.with(|p| p.set_object(props));
    }

    fn update_selection_rows(&mut self) {
        let rows: Vec<TreeRow> = self
            .viewport
            .with_ref(|v| {
                let ed = v.editor();
                ed.objects()
                    .iter()
                    .map(|o| TreeRow { id: o.id.clone(), name: o.name.clone(), kind: o.prim_type.clone(), visible: o.visible, locked: o.is_locked(), selected: ed.is_selected(&o.id) })
                    .collect()
            })
            .unwrap_or_default();
        self.scene_tree.with(|t| t.set_rows(rows));
    }

    fn tree_row_clicked(&mut self, e: &TreeClickEventArgs) {
        let (id, toggle, additive) = (e.id.clone(), e.toggle_visible, e.additive);
        self.viewport.with(|v| {
            if toggle {
                v.toggle_visible(&id);
            } else {
                v.select_id(&id, additive);
            }
        });
    }

    fn property_edited(&mut self, e: &PropertyEditEventArgs) {
        let (key, text) = (e.key.clone(), e.text.clone());
        self.viewport.with(|v| v.edit_property(&key, &text));
    }
}
