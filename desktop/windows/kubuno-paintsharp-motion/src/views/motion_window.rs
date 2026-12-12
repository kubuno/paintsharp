//! Code-behind of Kubuno Motion's window (`motion_window.kbview`) - Windows Forms' `Form1.cs`.
//!
//! The window reads the account's documents through the shared session (on a worker thread, the result posted back
//! to the window thread), shows them in [`DocumentsPage`], and opens a project - from the server (`--doc`, the start
//! page) or from a local `.kbmot` file (`--file`) - into the engine's editing session
//! ([`kubuno_paintsharp_motion_core::Editor`]) that the timeline, the monitor, the media bin and the inspector all
//! share. Every change of that session comes back here (`TimelineChanged`, the inspector's `ClipEdited`) and the
//! window refreshes what it binds: undo state, timecode, status bar, panels. The timer moves the playhead while
//! playing.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use kubuno_desktop::forms::StartCommandEventArgs;
use kubuno_desktop::prelude::*;
use kubuno_desktop::views::component::Control as _;
use kubuno_desktop::views::events::ChangeSource;
use kubuno_paintsharp_motion_common::library::{self, Created, DocRow, Error, Session};
use kubuno_paintsharp_motion_common::project::{self, OpenError, Source};
use kubuno_paintsharp_motion_core::render::{clip_label, Labels};
use kubuno_paintsharp_motion_core::time::{format_duration, frame_to_time};
use kubuno_paintsharp_motion_core::{Editor, MediaKind, TrackKind};

use crate::controls::media_list::{MediaEventArgs, MediaList, MediaRow};
use crate::controls::monitor_canvas::MonitorCanvas;
use crate::controls::timeline_canvas::{TimelineCanvas, TimelineKeyEventArgs};
use crate::pages::documents_page::{DocumentsPage, DocumentsPageStatus};
use crate::pages::inspector_panel::{ClipEditEventArgs, ClipView, InspectorPanel};
use crate::shared::Shared;
use crate::Resources;

/// How the window starts: desktop/common's launch options.
pub use kubuno_paintsharp_motion_common::app::Options;

fn now() -> u64 {
    kubuno_desktop::controls::host::now_ms()
}

/// A seed for the engine's id generator: the clock and the process, so two sessions never hand out the same ids.
fn seed() -> u64 {
    now() ^ (u64::from(std::process::id()) << 32) ^ 0x9e37_79b9_7f4a_7c15
}

/// « 1.5 MB ».
fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Kubuno Motion's main window.
#[kubuno_desktop::view("motion_window.kbview")]
pub struct MotionWindow {
    #[control]
    documents: Custom<DocumentsPage>,
    #[control]
    media_list: Custom<MediaList>,
    #[control]
    inspector: Custom<InspectorPanel>,
    #[control]
    monitor: Custom<MonitorCanvas>,
    #[control]
    timeline: Custom<TimelineCanvas>,
    #[bind]
    window_title: String,
    /// The start page is shown while no document is open.
    #[bind]
    show_documents: bool,
    #[bind]
    show_editor: bool,
    #[bind]
    can_undo: bool,
    #[bind]
    can_redo: bool,
    #[bind]
    can_save: bool,
    #[bind]
    has_selection: bool,
    #[bind]
    has_media_selection: bool,
    #[bind]
    playing: bool,
    #[bind]
    snapping: bool,
    #[bind]
    play_icon: String,
    #[bind]
    zoom_percent: f32,
    #[bind]
    time_status: String,
    #[bind]
    selection_status: String,
    #[bind]
    doc_title: String,
    #[bind]
    source_text: String,
    #[bind]
    format_text: String,
    #[bind]
    length_text: String,
    #[bind]
    tracks_text: String,
    #[bind]
    clips_text: String,
    #[bind]
    media_text: String,
    /// The editing session, shared with the controls.
    shared: Option<Shared>,
    /// Where the open project lives.
    source: Option<Source>,
    /// The document the right-click menu was opened on.
    menu_target: String,
    /// A document to open as soon as the window is up (`--doc <id>`).
    pending_open: Option<String>,
    /// A local file to open as soon as the window is up (`--file <path>`).
    pending_file: Option<String>,
    /// The account's session; `None` while the Kubuno shell shows no account.
    session: Option<Session>,
    /// The clock of the last playback tick, in milliseconds.
    last_tick: u64,
}

impl MotionWindow {
    pub fn new(options: Options) -> Self {
        let session = match library::session() {
            Ok(s) => Some(s),
            Err(e) => {
                kubuno_desktop::tracing::warn!("[motion] {e}");
                None
            }
        };
        let mut window = Self {
            window_title: Resources::app_title().to_string(),
            show_documents: true,
            show_editor: false,
            snapping: true,
            play_icon: "Play".to_string(),
            zoom_percent: 100.0,
            pending_open: options.doc,
            pending_file: options.file,
            session,
            ..Self::default()
        };
        window.initialize_component();
        window
    }

    fn motion_window_load(&mut self) {
        let mut header = kubuno_desktop_header_data::FeedConfig::new("kubuno-paintsharp-motion");
        header.proxy = kubuno_desktop_sync::get_proxy();
        kubuno_desktop_header_data::start(kubuno_desktop_header_data::HeaderOptions::for_app(&["paintsharp-motion"]), header, false, self.dispatcher());
        self.refresh();
        if let Some(path) = self.pending_file.take() {
            self.open_local(PathBuf::from(path));
        } else if let Some(id) = self.pending_open.take() {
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
            drop(dispatcher.begin_invoke(move |w: &mut MotionWindow| w.on_rows(rows)));
        });
    }

    fn on_rows(&mut self, rows: Result<Vec<DocRow>, Error>) {
        match rows {
            Ok(rows) => {
                self.documents.with(|d| d.show(&rows));
            }
            Err(e) => {
                kubuno_desktop::tracing::warn!("[motion] the list could not be read: {e}");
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
        kubuno_desktop::tracing::warn!("[motion] {e}");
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
            drop(dispatcher.begin_invoke(move |w: &mut MotionWindow| w.on_created(created)));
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

    /// Reads project `id` on a worker thread and shows it in the editor when it arrives.
    fn open_document(&mut self, id: &str) {
        let Some(session) = self.session.clone() else { return };
        if id.is_empty() {
            return;
        }
        let Some(dispatcher) = self.dispatcher() else { return };
        let id = id.to_string();
        let seed = seed();
        std::thread::spawn(move || {
            let opened = project::open_server(&session, &id, seed).map_err(OpenError::from);
            drop(dispatcher.begin_invoke(move |w: &mut MotionWindow| w.on_opened(opened, Source::Server(id))));
        });
    }

    /// Opens a local `.kbmot` file (`--file`).
    fn open_local(&mut self, path: PathBuf) {
        let opened = project::open_file(&path, seed());
        self.on_opened(opened, Source::File(path));
    }

    fn on_opened(&mut self, opened: Result<Editor, OpenError>, source: Source) {
        match opened {
            Ok(editor) => self.install(editor, source),
            Err(e) => {
                kubuno_desktop::tracing::warn!("[motion] {e}");
                let message = e.to_string();
                if self.shared.is_some() {
                    let _ = MessageBox::show_owned(self, &message, Resources::open_failed_title(), MessageBoxButtons::Ok, MessageBoxIcon::Error);
                } else {
                    self.documents.with(|d| d.show_status(DocumentsPageStatus::Failed(message)));
                }
            }
        }
    }

    /// Makes `editor` the open project: hands it to every control and shows the editing area.
    fn install(&mut self, mut editor: Editor, source: Source) {
        editor.snapping = self.snapping;
        let shared: Shared = Rc::new(RefCell::new(editor));
        self.shared = Some(shared.clone());
        self.source = Some(source);
        self.playing = false;
        self.play_icon = "Play".to_string();
        self.show_documents = false;
        self.show_editor = true;
        self.timeline.with(|t| t.attach(shared.clone()));
        self.monitor.with(|m| m.attach(shared.clone()));
        self.sync_ui();
    }

    /// Back to the start page (the project is closed; the list is read again, it may have changed).
    fn close_project(&mut self) {
        self.playing = false;
        self.shared = None;
        self.source = None;
        self.show_editor = false;
        self.show_documents = true;
        self.window_title = Resources::app_title().to_string();
        self.refresh();
    }

    fn bs_close_click(&mut self) {
        if self.confirm_discard() {
            self.close_project();
        }
    }

    // -- Keeping the window in step with the session -----------------------------

    /// Refreshes everything the window binds, and the panels, from the editing session.
    fn sync_ui(&mut self) {
        let Some(shared) = self.shared.clone() else { return };
        let ed = shared.borrow();
        let fps = ed.fps();
        self.can_undo = ed.can_undo();
        self.can_redo = ed.can_redo();
        self.can_save = true;
        self.has_selection = ed.selection().is_some();
        self.time_status = Resources::time_status().replace("{now}", &frame_to_time(ed.frame(), fps)).replace("{total}", &frame_to_time(ed.duration_frames(), fps));
        self.doc_title = ed.title.clone();
        let title = if ed.is_dirty() { Resources::title_modified().replace("{title}", &ed.title) } else { ed.title.clone() };
        self.window_title = format!("{title} - {}", Resources::app_title());
        self.format_text = Resources::format_status().replace("{w}", &ed.composition.width.to_string()).replace("{h}", &ed.composition.height.to_string()).replace("{fps}", &format!("{fps}"));
        self.length_text = frame_to_time(ed.duration_frames(), fps);
        self.tracks_text = ed.timeline.tracks.len().to_string();
        self.clips_text = ed.timeline.clip_count().to_string();
        self.media_text = ed.media.len().to_string();
        self.source_text = match &self.source {
            Some(Source::File(p)) => p.display().to_string(),
            Some(Source::Server(id)) => Resources::source_server().replace("{id}", id),
            None => Resources::source_new().to_string(),
        };
        // The selection, in the status bar and the inspector.
        let labels = Labels { no_preview: "", empty_text: Resources::clip_text_default() };
        let selected = ed.selected_clip().map(|c| {
            let (track_name, kind) = ed.timeline.track_of(&c.id).map(|t| (t.name.clone(), t.track_kind())).unwrap_or((String::new(), TrackKind::Video));
            let name = clip_label(c, ed.media_item(&c.media_id), &labels);
            let track = if track_name.is_empty() { kind.as_str().to_string() } else { track_name };
            ClipView::of(c, &name, &track, fps)
        });
        self.selection_status = match &selected {
            Some(v) => Resources::sel_clip().replace("{name}", &v.name),
            None => Resources::sel_none().to_string(),
        };
        // The media bin: what each media is and how many clips use it.
        let rows: Vec<MediaRow> = ed
            .media
            .iter()
            .map(|m| {
                let (kind_key, kind_text) = match m.kind() {
                    MediaKind::Video => ("video", Resources::media_kind_video()),
                    MediaKind::Audio => ("audio", Resources::media_kind_audio()),
                    MediaKind::Image => ("image", Resources::media_kind_image()),
                    MediaKind::Other => ("other", Resources::media_kind_other()),
                };
                let used = ed.timeline.clips().filter(|c| c.media_id == m.id).count();
                let mut parts = vec![kind_text.to_string()];
                if let Some(d) = m.duration_seconds() {
                    parts.push(format_duration(d));
                }
                if m.size_bytes > 0 {
                    parts.push(human_size(m.size_bytes));
                }
                if used > 0 {
                    parts.push(Resources::media_clips().replace("{n}", &used.to_string()));
                }
                let name = if m.original_name.is_empty() { m.id.clone() } else { m.original_name.clone() };
                MediaRow { id: m.id.clone(), kind: kind_key.to_string(), name, detail: parts.join(" \u{b7} ") }
            })
            .collect();
        drop(ed);
        self.media_list.with(|l| l.set_rows(rows));
        self.has_media_selection = self.media_list.with_ref(|l| !l.selected().is_empty()).unwrap_or(false);
        self.inspector.with(|i| i.set_state(selected));
        self.monitor.with(|m| m.refresh());
        self.timeline.with(|t| t.invalidate());
        let percent = self.timeline.with_ref(|t| t.zoom_percent()).unwrap_or(100.0);
        if (percent - self.zoom_percent).abs() > 0.01 {
            self.zoom_percent = percent;
        }
        self.play_icon = if self.playing { "Pause" } else { "Play" }.to_string();
    }

    fn timeline_changed(&mut self) {
        self.sync_ui();
    }

    /// Runs an edit of the session and refreshes the window; `f` says whether anything changed.
    fn edit(&mut self, f: impl FnOnce(&mut Editor) -> bool) {
        let Some(shared) = self.shared.clone() else { return };
        let changed = f(&mut shared.borrow_mut());
        if changed {
            self.sync_ui();
        }
    }

    // -- Commands ------------------------------------------------------------------

    fn undo_execute(&mut self) {
        self.edit(|e| e.undo());
    }
    fn redo_execute(&mut self) {
        self.edit(|e| e.redo());
    }
    fn split_execute(&mut self) {
        self.edit(|e| e.split_at_playhead());
    }
    fn delete_execute(&mut self) {
        self.edit(|e| e.delete_selected(false));
    }
    fn ripple_execute(&mut self) {
        self.edit(|e| e.delete_selected(true));
    }
    fn duplicate_execute(&mut self) {
        self.edit(|e| e.duplicate_selected());
    }
    fn crossfade_execute(&mut self) {
        self.edit(|e| e.crossfade_selected());
    }
    fn add_text_execute(&mut self) {
        self.edit(|e| !e.add_text(Resources::clip_text_default(), Resources::new_track_text()).is_empty());
    }
    fn add_video_track_execute(&mut self) {
        self.edit(|e| {
            e.add_track(TrackKind::Video, Resources::new_track_video());
            true
        });
    }
    fn add_audio_track_execute(&mut self) {
        self.edit(|e| {
            e.add_track(TrackKind::Audio, Resources::new_track_audio());
            true
        });
    }
    fn add_media_execute(&mut self) {
        let id = self.media_list.with_ref(|l| l.selected().to_string()).unwrap_or_default();
        self.add_media(&id);
    }
    fn media_selected(&mut self, _e: &MediaEventArgs) {
        self.has_media_selection = true;
    }
    fn media_activated(&mut self, e: &MediaEventArgs) {
        self.add_media(&e.id);
    }
    fn add_media(&mut self, id: &str) {
        if id.is_empty() {
            return;
        }
        let id = id.to_string();
        self.edit(|e| e.add_media(&id, (Resources::new_track_video(), Resources::new_track_audio())).is_some());
    }

    fn inspector_edited(&mut self, e: &ClipEditEventArgs) {
        if e.property == "delete" {
            self.delete_execute();
            return;
        }
        let (property, value) = (e.property.clone(), e.value.clone());
        self.edit(move |ed| ed.set_clip_property(&property, &value));
    }

    // -- Playback ---------------------------------------------------------------------

    fn play_execute(&mut self) {
        if self.shared.is_none() {
            return;
        }
        self.set_playing(!self.playing);
    }

    fn set_playing(&mut self, on: bool) {
        if on {
            // Playing from the end starts again from the beginning.
            if let Some(shared) = &self.shared {
                let mut ed = shared.borrow_mut();
                if ed.playhead() >= ed.duration_frames() - 1.0 {
                    ed.set_playhead(0.0);
                }
            }
            self.last_tick = now();
        }
        self.playing = on;
        self.sync_ui();
    }

    fn play_tick(&mut self) {
        let Some(shared) = self.shared.clone() else { return };
        let t = now();
        let dt = t.saturating_sub(self.last_tick) as f64 / 1000.0;
        self.last_tick = t;
        let finished = {
            let mut ed = shared.borrow_mut();
            let end = ed.duration_frames();
            let next = ed.playhead() + dt * ed.fps();
            if next >= end {
                ed.set_playhead(end);
                true
            } else {
                ed.set_playhead(next);
                false
            }
        };
        if finished {
            self.playing = false;
        }
        self.timeline.with(|t| t.reveal_playhead());
        self.sync_ui();
    }

    fn go_start_execute(&mut self) {
        self.seek(|_| 0.0);
    }
    fn go_end_execute(&mut self) {
        self.seek(|e| e.duration_frames());
    }
    fn step_back_execute(&mut self) {
        self.seek(|e| e.playhead() - 1.0);
    }
    fn step_fwd_execute(&mut self) {
        self.seek(|e| e.playhead() + 1.0);
    }
    fn seek(&mut self, to: impl FnOnce(&Editor) -> f64) {
        let Some(shared) = self.shared.clone() else { return };
        let target = to(&shared.borrow());
        shared.borrow_mut().set_playhead(target);
        self.timeline.with(|t| t.reveal_playhead());
        self.sync_ui();
    }

    /// A key of the timeline that is the window's business (playback, and the edits the ribbon shares).
    fn timeline_key(&mut self, e: &TimelineKeyEventArgs) {
        match e.command.as_str() {
            "play" => self.play_execute(),
            "split" => self.split_execute(),
            "delete" => self.delete_execute(),
            "ripple_delete" => self.ripple_execute(),
            "start" => self.go_start_execute(),
            "end" => self.go_end_execute(),
            _ => {}
        }
    }

    // -- View -----------------------------------------------------------------------------

    fn zin_execute(&mut self) {
        self.timeline.with(|t| t.zoom_in());
        self.sync_ui();
    }
    fn zout_execute(&mut self) {
        self.timeline.with(|t| t.zoom_out());
        self.sync_ui();
    }
    fn zfit_execute(&mut self) {
        self.timeline.with(|t| t.zoom_fit());
        self.sync_ui();
    }
    fn status_zoom_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if e.source == ChangeSource::User {
            self.timeline.with(|t| t.set_zoom_percent(e.new));
        }
    }
    fn snap_execute(&mut self) {
        self.snapping = !self.snapping;
        let on = self.snapping;
        self.edit(|e| {
            e.snapping = on;
            false
        });
    }

    // -- Saving ---------------------------------------------------------------------------

    /// Save: a project of the server goes back to it, a local file to its file; a new one asks for a file.
    fn save_execute(&mut self) {
        let _ = self.save();
    }

    /// Saves and says whether the project is now saved.
    fn save(&mut self) -> bool {
        let Some(shared) = self.shared.clone() else { return true };
        match self.source.clone() {
            Some(Source::Server(id)) => self.save_to_server(&shared, &id),
            Some(Source::File(path)) => self.save_to_file(&shared, path, false),
            None => self.save_as(),
        }
    }

    /// Save a copy: asks for a `.kbmot` file and writes it (a project of the server stays where it was).
    fn save_as_execute(&mut self) {
        let _ = self.save_as();
    }

    fn save_as(&mut self) -> bool {
        let Some(shared) = self.shared.clone() else { return true };
        let title = shared.borrow().title.clone();
        let mut dialog = SaveFileDialog::new();
        dialog.filter = Resources::save_filter().to_string();
        dialog.default_ext = "kbmot".to_string();
        dialog.file_name = Some(format!("{}.kbmot", kubuno_desktop::safe_file_name(&title, "motion")).into());
        let Some(path) = (dialog.show_dialog_owned(self) == DialogResult::Ok).then_some(dialog.file_name).flatten() else {
            return false;
        };
        let copy = matches!(self.source, Some(Source::Server(_)));
        self.save_to_file(&shared, path, copy)
    }

    fn save_to_file(&mut self, shared: &Shared, path: PathBuf, copy: bool) -> bool {
        let result = project::save_file(&path, &shared.borrow());
        match result {
            Ok(()) => {
                if !copy {
                    shared.borrow_mut().mark_saved();
                    self.source = Some(Source::File(path));
                }
                self.sync_ui();
                true
            }
            Err(message) => {
                kubuno_desktop::tracing::warn!("[motion] save failed: {message}");
                let _ = MessageBox::show_owned(self, &message, Resources::save_failed_title(), MessageBoxButtons::Ok, MessageBoxIcon::Error);
                false
            }
        }
    }

    /// Writes the timeline to the server; the project is marked saved at the version that was written.
    fn save_to_server(&mut self, shared: &Shared, id: &str) -> bool {
        let Some(session) = self.session.clone() else { return false };
        let version = shared.borrow().version();
        let result = project::save_server(&session, id, &shared.borrow());
        match result {
            Ok(()) => {
                shared.borrow_mut().mark_saved_at(version);
                self.sync_ui();
                true
            }
            Err(e) => {
                kubuno_desktop::tracing::warn!("[motion] save failed: {e}");
                let _ = MessageBox::show_owned(self, &e.to_string(), Resources::save_failed_title(), MessageBoxButtons::Ok, MessageBoxIcon::Error);
                false
            }
        }
    }

    // -- Closing --------------------------------------------------------------------------

    /// Asks what to do with unsaved changes; `false` when the user cancels (or the save fails).
    fn confirm_discard(&mut self) -> bool {
        let Some(shared) = self.shared.clone() else { return true };
        let (dirty, name) = {
            let ed = shared.borrow();
            (ed.is_dirty(), ed.title.clone())
        };
        if !dirty {
            return true;
        }
        let answer = ConfirmBox::new(Resources::close_title(), Resources::close_text().replace("{name}", &name))
            .confirm(Resources::close_save())
            .other(Resources::close_discard())
            .decline(Resources::cancel())
            .show_owned(self);
        match answer {
            Answer::First => self.save(),
            Answer::Other => true,
            Answer::Second | Answer::Dismissed => false,
        }
    }

    fn motion_window_closing(&mut self, e: &mut kubuno_desktop::views::events::FormClosingEventArgs) {
        if !self.confirm_discard() {
            e.cancel = true;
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
            drop(dispatcher.begin_invoke(move |w: &mut MotionWindow| w.on_changed(done)));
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
            drop(dispatcher.begin_invoke(move |w: &mut MotionWindow| w.on_changed(done)));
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
