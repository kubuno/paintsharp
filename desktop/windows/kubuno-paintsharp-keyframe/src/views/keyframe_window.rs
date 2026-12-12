//! Code-behind of Kubuno Keyframe's window (`keyframe_window.kbview`) - Windows Forms' `Form1.cs`.
//!
//! The window reads the account's documents through the shared session (on a worker thread, the result posted
//! back to the window thread), shows them in [`DocumentsPage`], and opens an animation - from the server, or from
//! a local file with `--file` - into the editing session (`crate::state`) that the stage, the timeline and the
//! properties panel share. The controls edit the session and tell the window with `Changed`; the window turns
//! the ribbon's commands into edits of the session and keeps every view, the bindings and the title in step
//! ([`KeyframeWindow::sync`]). Ctrl+S saves (to the file, or to the server on a worker thread).

use std::path::PathBuf;

use kubuno_desktop::forms::StartCommandEventArgs;
use kubuno_desktop::prelude::*;
use kubuno_paintsharp_keyframe_common::library::{self, Created, DocRow, Error, Session};
use kubuno_paintsharp_keyframe_common::local;
use kubuno_paintsharp_keyframe_core::scene::{color_at, num_at};
use kubuno_paintsharp_keyframe_core::{file, AnimData, ColorKey, Easing, Editor, Keyframe, NewLayer, NumKey};

use crate::controls::stage_canvas::StageCanvas;
use crate::controls::timeline_view::TimelineView;
use crate::controls::ChangedEventArgs;
use crate::pages::documents_page::{DocumentsPage, DocumentsPageStatus};
use crate::pages::properties_panel::{PanelValues, PropertiesPanel, PropertyEditedEventArgs};
use crate::state;
use crate::Resources;

/// How the window starts: desktop/common's launch options.
pub use kubuno_paintsharp_keyframe_common::app::Options;

/// Where the open animation is stored.
#[derive(Debug, Clone, PartialEq)]
enum Source {
    Server(String),
    Local(PathBuf),
}

/// Kubuno Keyframe's main window.
#[kubuno_desktop::view("keyframe_window.kbview")]
pub struct KeyframeWindow {
    #[control]
    documents: Custom<DocumentsPage>,
    #[control]
    stage: Custom<StageCanvas>,
    #[control]
    timeline: Custom<TimelineView>,
    #[control]
    properties: Custom<PropertiesPanel>,
    #[bind]
    window_title: String,
    /// The start page is shown while no document is open.
    #[bind]
    show_documents: bool,
    #[bind]
    show_editor: bool,
    #[bind]
    active_ribbon_tab: String,
    // -- Commands' state --
    #[bind]
    tool_select: bool,
    #[bind]
    tool_hand: bool,
    #[bind]
    tool_rectangle: bool,
    #[bind]
    tool_ellipse: bool,
    #[bind]
    tool_text: bool,
    #[bind]
    can_save: bool,
    #[bind]
    has_selection: bool,
    #[bind]
    can_delete: bool,
    #[bind]
    can_undo: bool,
    #[bind]
    can_redo: bool,
    #[bind]
    playing: bool,
    #[bind]
    looping: bool,
    #[bind]
    auto_key: bool,
    #[bind]
    onion: bool,
    #[bind]
    has_keys: bool,
    #[bind]
    can_go_back: bool,
    #[bind]
    zoom_percent: f32,
    // -- Status bar and backstage --
    #[bind]
    frame_status: String,
    #[bind]
    time_status: String,
    #[bind]
    fps_status: String,
    #[bind]
    layers_status: String,
    #[bind]
    note_status: String,
    #[bind]
    doc_title: String,
    #[bind]
    info_size: String,
    #[bind]
    info_length: String,
    #[bind]
    info_layers: String,
    #[bind]
    info_location: String,
    /// The document the right-click menu was opened on.
    menu_target: String,
    /// A server document to open as soon as the window is up (`--doc <id>`).
    pending_open: Option<String>,
    /// A local file to open as soon as the window is up (`--file <path>`).
    pending_file: Option<PathBuf>,
    /// The account's session; `None` while the Kubuno shell shows no account.
    session: Option<Session>,
    /// Where the open animation is saved.
    source: Option<Source>,
    /// The playback clock: when the last tick ran, and the time not yet turned into frames.
    last_tick: u64,
    accum: f64,
}

impl KeyframeWindow {
    pub fn new(options: Options) -> Self {
        let session = match library::session() {
            Ok(s) => Some(s),
            Err(e) => {
                kubuno_desktop::tracing::warn!("[keyframe] {e}");
                None
            }
        };
        let mut window = Self {
            window_title: Resources::app_title().to_string(),
            show_documents: true,
            show_editor: false,
            active_ribbon_tab: "tab_home".into(),
            tool_select: true,
            looping: true,
            zoom_percent: 100.0,
            pending_open: options.doc,
            pending_file: options.file,
            session,
            ..Self::default()
        };
        window.initialize_component();
        window
    }

    fn keyframe_window_load(&mut self) {
        let mut header = kubuno_desktop_header_data::FeedConfig::new("kubuno-paintsharp-keyframe");
        header.proxy = kubuno_desktop_sync::get_proxy();
        kubuno_desktop_header_data::start(kubuno_desktop_header_data::HeaderOptions::for_app(&["paintsharp-keyframe"]), header, false, self.dispatcher());
        if let Some(path) = self.pending_file.take() {
            self.open_file(path);
            return;
        }
        self.refresh();
        if let Some(id) = self.pending_open.take() {
            self.open_document(&id);
        }
    }

    /// Closing keeps the work, like the web editor's autosave: unsaved changes are written first.
    fn keyframe_window_closing(&mut self, _e: &mut kubuno_desktop::views::events::FormClosingEventArgs) {
        self.play(false);
        if state::with(Editor::is_dirty).unwrap_or(false) {
            match self.source.clone() {
                Some(Source::Local(path)) => {
                    if let Some(Err(e)) = state::with(|ed| local::save(&path, &ed.doc)) {
                        kubuno_desktop::tracing::error!("[keyframe] the file could not be saved on close: {e}");
                    }
                }
                Some(Source::Server(id)) => {
                    if let (Some(session), Some(data)) = (self.session.clone(), state::with(|ed| ed.doc.anim_data.clone())) {
                        if let Err(e) = library::save_data(&session, &id, &data) {
                            kubuno_desktop::tracing::error!("[keyframe] the animation could not be saved on close: {e}");
                        }
                    }
                }
                None => {}
            }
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
            drop(dispatcher.begin_invoke(move |w: &mut KeyframeWindow| w.on_rows(rows)));
        });
    }

    fn on_rows(&mut self, rows: Result<Vec<DocRow>, Error>) {
        match rows {
            Ok(rows) => {
                self.documents.with(|d| d.show(&rows));
            }
            Err(e) => {
                kubuno_desktop::tracing::warn!("[keyframe] the list could not be read: {e}");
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
        kubuno_desktop::tracing::warn!("[keyframe] {e}");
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
            drop(dispatcher.begin_invoke(move |w: &mut KeyframeWindow| w.on_created(created)));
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
            let opened = library::open_full(&session, &id);
            drop(dispatcher.begin_invoke(move |w: &mut KeyframeWindow| w.on_opened(id, opened)));
        });
    }

    fn on_opened(&mut self, id: String, opened: Result<Keyframe, Error>) {
        match opened {
            Ok(doc) => self.open_editor(doc, Source::Server(id)),
            Err(e) => self.on_failed(e),
        }
    }

    /// Opens a local file (`--file`); a path that does not exist yet starts a new animation saved there.
    fn open_file(&mut self, path: PathBuf) {
        let doc = if path.exists() {
            match local::load(&path) {
                Ok(d) => d,
                Err(e) => {
                    kubuno_desktop::tracing::error!("[keyframe] {e}");
                    self.refresh();
                    self.documents.with(|d| d.show_status(DocumentsPageStatus::Failed(e)));
                    return;
                }
            }
        } else {
            file::new_document(&local::title_of(&path), kubuno_desktop::controls::host::now_ms())
        };
        self.open_editor(doc, Source::Local(path));
    }

    /// Puts `doc` in a fresh editing session and shows the editor.
    fn open_editor(&mut self, doc: Keyframe, source: Source) {
        let comp = &doc.summary.composition;
        self.info_size = format!("{} x {} px, {} fps", comp.width, comp.height, comp.fps);
        self.info_length = format!("{} frames ({:.1} s)", comp.duration_frames, comp.duration_seconds());
        self.info_location = match &source {
            Source::Local(p) => p.display().to_string(),
            Source::Server(_) => Resources::info_server().to_string(),
        };
        self.doc_title = doc.summary.title.clone();
        self.can_go_back = matches!(source, Source::Server(_));
        // Distinct ids per session: the seed is the host's clock.
        state::install(Editor::new(doc, kubuno_desktop::controls::host::now_ms()));
        self.source = Some(source);
        self.play(false);
        self.show_documents = false;
        self.show_editor = true;
        self.active_ribbon_tab = "tab_home".into();
        self.stage.with(|s| s.reset_view());
        self.sync();
    }

    /// Back to the start page (a server document), with a fresh list.
    fn bs_documents_click(&mut self) {
        self.go_back();
    }

    fn go_back(&mut self) {
        self.play(false);
        if state::with(Editor::is_dirty).unwrap_or(false) {
            self.save();
        }
        self.show_editor = false;
        self.show_documents = true;
        self.window_title = Resources::app_title().to_string();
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
            drop(dispatcher.begin_invoke(move |w: &mut KeyframeWindow| w.on_changed(done)));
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
            drop(dispatcher.begin_invoke(move |w: &mut KeyframeWindow| w.on_changed(done)));
        });
    }

    /// A rename or a trash is done: the list is read again.
    fn on_changed(&mut self, done: Result<(), Error>) {
        match done {
            Ok(()) => self.refresh(),
            Err(e) => self.on_failed(e),
        }
    }

    // -- Saving --------------------------------------------------------------------

    fn save_execute(&mut self) {
        self.save();
    }

    fn bs_save_click(&mut self) {
        self.save();
    }

    fn bs_close_click(&mut self) {
        self.close();
    }

    /// Saves the animation: to its file, or to the server on a worker thread.
    fn save(&mut self) {
        match self.source.clone() {
            Some(Source::Local(path)) => {
                let result = state::with(|ed| local::save(&path, &ed.doc));
                match result {
                    Some(Ok(())) => {
                        state::with_mut(Editor::mark_saved);
                        self.note_status = Resources::status_saved().to_string();
                    }
                    Some(Err(e)) => {
                        kubuno_desktop::tracing::error!("[keyframe] {e}");
                        self.note_status = Resources::status_save_failed().replace("{error}", &e);
                    }
                    None => {}
                }
            }
            Some(Source::Server(id)) => {
                let (Some(session), Some(data)) = (self.session.clone(), state::with(|ed| ed.doc.anim_data.clone())) else { return };
                let Some(dispatcher) = self.dispatcher() else { return };
                self.note_status = Resources::status_saving().to_string();
                std::thread::spawn(move || {
                    let done = library::save_data(&session, &id, &data);
                    drop(dispatcher.begin_invoke(move |w: &mut KeyframeWindow| w.on_saved(data, done)));
                });
            }
            None => {}
        }
        self.sync();
    }

    /// The server answered a save: the document is clean if nothing changed meanwhile.
    fn on_saved(&mut self, saved: AnimData, done: Result<(), Error>) {
        match done {
            Ok(()) => {
                state::with_mut(|ed| {
                    if *ed.anim() == saved {
                        ed.mark_saved();
                    }
                });
                self.note_status = Resources::status_saved().to_string();
            }
            Err(e) => {
                kubuno_desktop::tracing::error!("[keyframe] {e}");
                self.note_status = Resources::status_save_failed().replace("{error}", &e.to_string());
            }
        }
        self.sync();
    }

    // -- Keeping the views in step -------------------------------------------------

    /// Refreshes every view, the commands' state, the status bar and the title from the session.
    fn sync(&mut self) {
        let Some(snap) = state::with(|ed| {
            let comp = &ed.doc.summary.composition;
            let values = panel_values(ed);
            (
                ed.can_undo(),
                ed.can_redo(),
                ed.selected.is_some(),
                !ed.selected_keys.is_empty(),
                ed.auto_key,
                ed.is_dirty(),
                format!("{} / {}", ed.frame as i64, comp.duration_frames.saturating_sub(1)),
                format!("{:.2} s", ed.frame / ed.fps()),
                format!("{} fps", comp.fps),
                ed.layers().len(),
                ed.doc.summary.title.clone(),
                values,
            )
        }) else {
            return;
        };
        let (can_undo, can_redo, has_selection, has_keys, auto_key, dirty, frame, time, fps, layers, title, values) = snap;
        self.can_undo = can_undo;
        self.can_redo = can_redo;
        self.has_selection = has_selection;
        self.has_keys = has_keys;
        self.can_delete = has_selection || has_keys;
        self.auto_key = auto_key;
        self.can_save = true;
        self.frame_status = Resources::status_frame().replace("{frame}", &frame);
        self.time_status = time;
        self.fps_status = fps;
        self.layers_status = Resources::status_layers().replace("{n}", &layers.to_string());
        if dirty {
            self.note_status.clear();
        }
        self.window_title = format!("{}{} - {}", if dirty { "* " } else { "" }, title, Resources::app_title());
        self.stage.with(|s| s.refresh());
        self.timeline.with(|t| t.refresh());
        self.properties.with(|p| p.show(values.as_ref()));
    }

    fn stage_changed(&mut self, e: &ChangedEventArgs) {
        self.on_control(&e.command);
    }

    fn timeline_changed(&mut self, e: &ChangedEventArgs) {
        self.on_control(&e.command);
    }

    /// What a control reported: a change of the document, or a key command.
    fn on_control(&mut self, command: &str) {
        match command {
            "" => self.sync(),
            "zoom" => {
                if let Some(z) = self.stage.with_ref(|s| s.zoom_percent()) {
                    self.zoom_percent = z;
                }
            }
            "play_pause" => self.play(!self.playing),
            "first" => self.seek(|ed| ed.set_frame(0.0)),
            "last" => self.seek(|ed| ed.set_frame(f64::MAX)),
            "prev" => self.seek(|ed| ed.set_frame(ed.frame - 1.0)),
            "next" => self.seek(|ed| ed.set_frame(ed.frame + 1.0)),
            "keyframe" => self.key_execute(),
            other => {
                if let Some(tool) = other.strip_prefix("tool:") {
                    self.set_tool(tool);
                }
            }
        }
    }

    fn seek(&mut self, f: impl FnOnce(&mut Editor)) {
        state::with_mut(f);
        self.sync();
    }

    // -- Tools -----------------------------------------------------------------------

    fn set_tool(&mut self, tool: &str) {
        self.stage.with(|s| s.set_tool(tool));
        self.tool_select = tool == "select";
        self.tool_hand = tool == "hand";
        self.tool_rectangle = tool == "rectangle";
        self.tool_ellipse = tool == "ellipse";
        self.tool_text = tool == "text";
    }

    fn tool_select_execute(&mut self) {
        self.set_tool("select");
    }
    fn tool_hand_execute(&mut self) {
        self.set_tool("hand");
    }
    fn tool_rectangle_execute(&mut self) {
        self.set_tool("rectangle");
    }
    fn tool_ellipse_execute(&mut self) {
        self.set_tool("ellipse");
    }
    fn tool_text_execute(&mut self) {
        self.set_tool("text");
    }

    // -- Layers ----------------------------------------------------------------------

    /// Adds a layer in the middle of the stage.
    fn add_layer(&mut self, kind: NewLayer) {
        let (name, text) = match kind {
            NewLayer::Rectangle => (Resources::layer_rectangle(), String::new()),
            NewLayer::Ellipse => (Resources::layer_ellipse(), String::new()),
            NewLayer::Text => (Resources::layer_text(), Resources::default_text().to_string()),
        };
        state::with_mut(|ed| {
            let c = &ed.doc.summary.composition;
            let (x, y) = (f64::from(c.width) / 2.0, f64::from(c.height) / 2.0);
            ed.add_layer(kind, x, y, &text, name);
        });
        self.sync();
    }

    fn add_rect_execute(&mut self) {
        self.add_layer(NewLayer::Rectangle);
    }
    fn add_ellipse_execute(&mut self) {
        self.add_layer(NewLayer::Ellipse);
    }
    fn add_text_execute(&mut self) {
        self.add_layer(NewLayer::Text);
    }

    fn duplicate_execute(&mut self) {
        state::with_mut(|ed| {
            if let Some(id) = ed.selected.clone() {
                ed.duplicate_layer(&id);
            }
        });
        self.sync();
    }

    /// Delete: the selected keyframes when there are some, else the selected layer.
    fn delete_execute(&mut self) {
        state::with_mut(|ed| {
            if !ed.selected_keys.is_empty() {
                ed.delete_selected_keys();
            } else if let Some(id) = ed.selected.clone() {
                ed.delete_layer(&id);
            }
        });
        self.sync();
    }

    fn up_execute(&mut self) {
        self.move_selected(-1);
    }
    fn down_execute(&mut self) {
        self.move_selected(1);
    }
    fn move_selected(&mut self, dir: i32) {
        state::with_mut(|ed| {
            if let Some(id) = ed.selected.clone() {
                ed.move_layer(&id, dir);
            }
        });
        self.sync();
    }

    // -- Editing -----------------------------------------------------------------------

    fn undo_execute(&mut self) {
        state::with_mut(|ed| ed.undo());
        self.sync();
    }
    fn redo_execute(&mut self) {
        state::with_mut(|ed| ed.redo());
        self.sync();
    }

    // -- Playback ------------------------------------------------------------------------

    fn first_execute(&mut self) {
        self.seek(|ed| ed.set_frame(0.0));
    }
    fn prev_execute(&mut self) {
        self.seek(|ed| ed.set_frame(ed.frame - 1.0));
    }
    fn next_execute(&mut self) {
        self.seek(|ed| ed.set_frame(ed.frame + 1.0));
    }
    fn last_execute(&mut self) {
        self.seek(|ed| ed.set_frame(f64::MAX));
    }
    fn loop_execute(&mut self) {
        self.looping = !self.looping;
    }

    fn play_execute(&mut self) {
        // The checkable command has already toggled `playing` through its binding.
        let on = self.playing;
        self.play(on);
    }

    /// Starts or stops playback. Playing from the last frame restarts from the first.
    fn play(&mut self, on: bool) {
        if on && !self.playing {
            state::with_mut(|ed| {
                if ed.frame >= ed.duration() - 1.0 {
                    ed.set_frame(0.0);
                }
            });
        }
        self.last_tick = kubuno_desktop::controls::host::now_ms();
        self.accum = 0.0;
        self.playing = on && state::is_open();
    }

    /// The playback clock: turns the elapsed time into frames at the animation's frame rate.
    fn play_tick(&mut self) {
        if !self.playing {
            return;
        }
        let now = kubuno_desktop::controls::host::now_ms();
        self.accum += now.saturating_sub(self.last_tick) as f64 / 1000.0;
        self.last_tick = now;
        let Some(fps) = state::with(Editor::fps) else { return };
        let step = 1.0 / fps;
        let frames = (self.accum / step).floor();
        if frames < 1.0 {
            return;
        }
        self.accum -= frames * step;
        // After a stall, skip at most two seconds of frames rather than replay them.
        let n = (frames as i64).min((fps * 2.0) as i64).max(1);
        let looping = self.looping;
        let running = state::with_mut(|ed| ed.advance(n, looping)).unwrap_or(false);
        if !running {
            self.playing = false;
        }
        self.sync();
    }

    // -- Keyframes -------------------------------------------------------------------------

    /// Keys every transform property of the selected layer at the playhead.
    fn key_execute(&mut self) {
        state::with_mut(|ed| {
            if let Some(id) = ed.selected.clone() {
                ed.key_transform(&id);
            }
        });
        self.sync();
    }

    fn autokey_execute(&mut self) {
        let on = self.auto_key;
        state::with_mut(|ed| ed.auto_key = on);
    }

    fn delkey_execute(&mut self) {
        state::with_mut(Editor::delete_selected_keys);
        self.sync();
    }

    fn onion_execute(&mut self) {
        let on = self.onion;
        self.stage.with(|s| s.set_onion(on));
    }

    fn ease(&mut self, id: &str) {
        if let Some((_, e)) = Easing::presets().into_iter().find(|(i, _)| *i == id) {
            state::with_mut(|ed| ed.set_easing_selected(&e));
            self.sync();
        }
    }

    fn ease_linear_execute(&mut self) {
        self.ease("linear");
    }
    fn ease_ease_execute(&mut self) {
        self.ease("ease");
    }
    fn ease_in_execute(&mut self) {
        self.ease("ease_in");
    }
    fn ease_out_execute(&mut self) {
        self.ease("ease_out");
    }
    fn ease_inout_execute(&mut self) {
        self.ease("ease_inout");
    }
    fn ease_back_execute(&mut self) {
        self.ease("back");
    }
    fn ease_hold_execute(&mut self) {
        self.ease("hold");
    }

    // -- View ------------------------------------------------------------------------------

    fn zin_execute(&mut self) {
        self.stage.with(|s| s.zoom_in());
    }
    fn zout_execute(&mut self) {
        self.stage.with(|s| s.zoom_out());
    }
    fn zfit_execute(&mut self) {
        self.stage.with(|s| s.zoom_fit());
    }
    fn zreset_execute(&mut self) {
        self.stage.with(|s| s.zoom_reset());
    }
    fn status_zoom_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.stage.with(|s| s.set_zoom_percent(e.new));
    }

    // -- The properties panel ----------------------------------------------------------------

    /// The user edited a property: applied to the selected layer unless it already has that value (the echo of
    /// [`PropertiesPanel::show`]).
    fn property_edited(&mut self, e: &PropertyEditedEventArgs) {
        let changed = state::with_mut(|ed| apply_edit(ed, e)).unwrap_or(false);
        if changed {
            self.sync();
        }
    }
}

/// Applies a panel edit to the selected layer; `false` when it changes nothing.
pub fn apply_edit(ed: &mut Editor, e: &PropertyEditedEventArgs) -> bool {
    let Some(id) = ed.selected.clone() else { return false };
    let frame = ed.frame;
    let Some(layer) = ed.layer(&id) else { return false };
    let n = e.number;
    let differs = |a: f64| (a - n).abs() > 0.004;
    let key = match e.key.as_str() {
        "positionX" => Some(NumKey::PositionX),
        "positionY" => Some(NumKey::PositionY),
        "rotation" => Some(NumKey::Rotation),
        "scaleX" => Some(NumKey::ScaleX),
        "scaleY" => Some(NumKey::ScaleY),
        "opacity" => Some(NumKey::Opacity),
        _ => None,
    };
    if let Some(k) = key {
        if differs(num_at(layer, k, frame)) {
            ed.set_num(&id, k, n);
            return true;
        }
        return false;
    }
    match e.key.as_str() {
        "name" if layer.name != e.text => {
            ed.rename_layer(&id, &e.text);
            true
        }
        "fill" if color_at(layer, ColorKey::Fill, frame).as_deref() != Some(e.text.as_str()) && !e.text.is_empty() => {
            ed.set_color(&id, ColorKey::Fill, &e.text);
            true
        }
        "width" | "height" | "radius" => {
            let data_key = if e.key == "radius" { "cornerRadius" } else { e.key.as_str() };
            if layer.data_num(data_key).is_none_or(differs) {
                ed.set_data_num(&id, data_key, n);
                true
            } else {
                false
            }
        }
        "content" if layer.data_str("content") != Some(e.text.as_str()) => {
            ed.set_data_str(&id, "content", &e.text);
            true
        }
        "fontSize" => {
            let current = layer.data_num("fontSize").unwrap_or(0.0);
            if differs(current) || differs(num_at(layer, NumKey::FontSize, frame)) {
                ed.set_data_num(&id, "fontSize", n);
                ed.set_num(&id, NumKey::FontSize, n);
                true
            } else {
                false
            }
        }
        _ => false,
    }
}

/// What the properties panel shows for the selected layer at the playhead.
pub fn panel_values(ed: &Editor) -> Option<PanelValues> {
    let layer = ed.selected_layer()?;
    let f = ed.frame;
    let kind = layer.data_str("type").unwrap_or("");
    let hex = |c: String| kubuno_paintsharp_keyframe_core::color::parse_color(&c).map_or_else(|| "#ffffff".to_string(), |c| c.to_hex());
    let keys = ed.selected_keys.len();
    let keys_info = if keys == 0 {
        String::new()
    } else {
        let easing = ed.selected_easing().and_then(|e| e.preset_id().map(str::to_string)).unwrap_or_else(|| "custom".into());
        Resources::keys_selected().replace("{n}", &keys.to_string()).replace("{easing}", &easing)
    };
    Some(PanelValues {
        name: layer.name.clone(),
        pos_x: num_at(layer, NumKey::PositionX, f) as f32,
        pos_y: num_at(layer, NumKey::PositionY, f) as f32,
        rotation: num_at(layer, NumKey::Rotation, f) as f32,
        scale_x: num_at(layer, NumKey::ScaleX, f) as f32,
        scale_y: num_at(layer, NumKey::ScaleY, f) as f32,
        opacity: num_at(layer, NumKey::Opacity, f) as f32,
        fill: color_at(layer, ColorKey::Fill, f).map(hex),
        size: matches!(kind, "shape" | "solid").then(|| (layer.data_num("width").unwrap_or(100.0) as f32, layer.data_num("height").unwrap_or(100.0) as f32)),
        radius: (kind == "shape" && layer.data_str("shape").unwrap_or("rect") == "rect").then(|| layer.data_num("cornerRadius").unwrap_or(0.0) as f32),
        text: (kind == "text").then(|| (layer.data_str("content").unwrap_or("").to_string(), num_at(layer, NumKey::FontSize, f).max(layer.data_num("fontSize").map_or(0.0, |_| 0.0)) as f32)),
        keys_info,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edited(key: &str, number: f64, text: &str) -> PropertyEditedEventArgs {
        PropertyEditedEventArgs { key: key.into(), number, text: text.into() }
    }

    fn editor() -> Editor {
        let mut ed = Editor::new(file::new_document("T", 1), 1);
        let id = ed.layers()[0].id.clone();
        ed.select_layer(Some(&id));
        ed
    }

    #[test]
    fn the_panel_edits_the_selected_layer() {
        let mut ed = editor();
        assert!(apply_edit(&mut ed, &edited("rotation", 30.0, "")));
        assert_eq!(num_at(ed.selected_layer().expect("layer"), NumKey::Rotation, 0.0), 30.0);
        // The echo of the panel showing the same value changes nothing.
        assert!(!apply_edit(&mut ed, &edited("rotation", 30.0, "")));
        assert!(apply_edit(&mut ed, &edited("name", 0.0, "Box")));
        assert!(!apply_edit(&mut ed, &edited("name", 0.0, "Box")));
        assert!(apply_edit(&mut ed, &edited("width", 200.0, "")));
        assert_eq!(ed.selected_layer().expect("layer").data_num("width"), Some(200.0));
        assert!(apply_edit(&mut ed, &edited("fill", 0.0, "#00ff00")));
        assert!(!apply_edit(&mut ed, &edited("nonsense", 1.0, "")));
    }

    #[test]
    fn the_panel_shows_the_animated_value_at_the_playhead() {
        let mut ed = editor();
        ed.set_frame(60.0);
        let v = panel_values(&ed).expect("values");
        assert_eq!(v.pos_x, 520.0);
        assert_eq!(v.size, Some((120.0, 80.0)));
        assert_eq!(v.radius, Some(8.0));
        assert_eq!(v.fill.as_deref(), Some("#e8824a"));
        assert!(v.text.is_none());
        ed.select_layer(None);
        assert!(panel_values(&ed).is_none());
    }
}
