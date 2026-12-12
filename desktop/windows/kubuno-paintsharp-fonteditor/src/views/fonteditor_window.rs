//! Code-behind of Kubuno FontEditor's window (`fonteditor_window.kbview`) - Windows Forms' `Form1.cs`.
//!
//! The window reads the account's documents through the shared session (on a worker thread, the result posted back
//! to the window thread), shows them in [`DocumentsPage`], and opens a font in the editor: the glyph grid, the glyph
//! canvas, the properties, preview and kerning panels, all over ONE editing session (`crate::shared`,
//! `kubuno_paintsharp_fonteditor_core::FontSession`). A font also opens from a local `.kbfnt` file
//! (`--file <path>`). Ctrl+S saves it (to the server or to the file), and the title carries a marker while it has
//! unsaved changes.

use std::path::PathBuf;

use kubuno_desktop::forms::StartCommandEventArgs;
use kubuno_desktop::prelude::*;
use kubuno_desktop::views::component::Control;
use kubuno_desktop::views::events::{ChangeSource, EmptyEventArgs, FormClosingEventArgs};
use kubuno_paintsharp_fonteditor_common::library::{self, Created, DocRow, Error, Opened, Session};
use kubuno_paintsharp_fonteditor_common::local;
use kubuno_paintsharp_fonteditor_core::charset::{char_label, code_label};
use kubuno_paintsharp_fonteditor_core::interaction::Axis;
use kubuno_paintsharp_fonteditor_core::ttf::build_ttf;
use kubuno_paintsharp_fonteditor_core::{FontData, KbfntFile, Scope, Tool};

use crate::controls::glyph_canvas::GlyphCanvas;
use crate::controls::glyph_grid::{GlyphChosenEventArgs, GlyphGrid};
use crate::controls::preview_canvas::PreviewCanvas;
use crate::pages::documents_page::{DocumentsPage, DocumentsPageStatus};
use crate::pages::inspector_panel::{InspectorEditEventArgs, InspectorPanel, InspectorValues};
use crate::pages::kerning_panel::{KerningActionEventArgs, KerningPanel};
use crate::pages::preview_panel::{PreviewEventArgs, PreviewPanel, DEFAULT_SAMPLE};
use crate::shared;
use crate::Resources;

/// How the window starts: desktop/common's launch options.
pub use kubuno_paintsharp_fonteditor_common::app::Options;

/// Where the open font is saved.
#[derive(Debug, Clone, Default)]
enum Target {
    #[default]
    None,
    /// A document of the account (its id).
    Server(String),
    /// A local `.kbfnt` file, with the envelope it was read from (its unknown fields are written back).
    Local(PathBuf, Box<KbfntFile>),
}

/// Kubuno FontEditor's main window.
#[kubuno_desktop::view("fonteditor_window.kbview")]
pub struct FontEditorWindow {
    #[control]
    documents: Custom<DocumentsPage>,
    #[control]
    canvas: Custom<GlyphCanvas>,
    #[control]
    grid: Custom<GlyphGrid>,
    #[control]
    inspector: Custom<InspectorPanel>,
    #[control]
    preview_panel: Custom<PreviewPanel>,
    #[control]
    preview_canvas: Custom<PreviewCanvas>,
    #[control]
    kerning: Custom<KerningPanel>,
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
    #[bind]
    tool_select: bool,
    #[bind]
    tool_node: bool,
    #[bind]
    tool_pen: bool,
    #[bind]
    tool_pencil: bool,
    #[bind]
    tool_rect: bool,
    #[bind]
    tool_ellipse: bool,
    #[bind]
    tool_hand: bool,
    #[bind]
    tool_zoom: bool,
    #[bind]
    show_fill: bool,
    #[bind]
    show_grid: bool,
    #[bind]
    snap: bool,
    #[bind]
    can_undo: bool,
    #[bind]
    can_redo: bool,
    #[bind]
    has_selection: bool,
    #[bind]
    has_glyph: bool,
    #[bind]
    glyph_status: String,
    #[bind]
    contours_status: String,
    #[bind]
    drawn_status: String,
    #[bind]
    save_status: String,
    /// The document the right-click menu was opened on.
    menu_target: String,
    /// A document to open as soon as the window is up (`--doc <id>`).
    pending_open: Option<String>,
    /// A local file to open as soon as the window is up (`--file <path>`).
    pending_file: Option<PathBuf>,
    /// The name of the open font (the title).
    doc_title: String,
    target: Target,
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
            active_ribbon_tab: "tab_home".into(),
            zoom_percent: 100.0,
            tool_select: true,
            show_fill: true,
            show_grid: false,
            snap: false,
            pending_open: options.doc,
            pending_file: options.file.map(PathBuf::from),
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
        self.preview_canvas.with(|c| c.show(DEFAULT_SAMPLE, 48.0));
        if let Some(path) = self.pending_file.take() {
            self.open_file(path);
            return;
        }
        self.refresh();
        if let Some(id) = self.pending_open.take() {
            self.open_document(&id);
        }
    }

    /// Asks before the window closes with unsaved changes.
    fn fonteditor_window_closing(&mut self, e: &mut FormClosingEventArgs) {
        if self.show_editor && !self.confirm_discard() {
            e.cancel = true;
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
            drop(dispatcher.begin_invoke(move |w: &mut FontEditorWindow| w.on_opened(opened)));
        });
    }

    fn on_opened(&mut self, opened: Result<Opened, Error>) {
        match opened {
            Ok(doc) => {
                self.target = Target::Server(doc.id.clone());
                self.begin_editing(&doc.title, doc.data);
            }
            Err(e) => self.on_failed(e),
        }
    }

    /// Opens the local `.kbfnt` file at `path` (`--file`).
    fn open_file(&mut self, path: PathBuf) {
        match local::read(&path) {
            Ok(file) => {
                let title = local::title_of(&path);
                let font = file.font.clone();
                self.target = Target::Local(path, Box::new(file));
                self.begin_editing(&title, font);
            }
            Err(error) => {
                kubuno_desktop::tracing::warn!("[fonteditor] {error}");
                MessageBox::show_owned(self, &Resources::file_failed().replace("{error}", &error), Resources::app_title(), MessageBoxButtons::Ok, MessageBoxIcon::Error);
                self.refresh();
            }
        }
    }

    /// Shows `font` in the editor: the first drawn glyph (or `A`) is open.
    fn begin_editing(&mut self, title: &str, font: FontData) {
        self.doc_title = title.to_string();
        let first = {
            let mut drawn: Vec<u32> = font.glyphs.values().filter(|g| !g.contours.is_empty()).map(|g| g.unicode).collect();
            drawn.sort_unstable();
            drawn.first().copied().unwrap_or(65)
        };
        shared::with(|s| {
            s.load(font);
            s.open_glyph(first);
        });
        self.show_documents = false;
        self.show_editor = true;
        self.active_ribbon_tab = "tab_home".into();
        self.sync();
        self.canvas.with(|c| c.focus());
    }

    // -- Closing -------------------------------------------------------------------

    /// `true` when there is nothing unsaved, or the user agreed to discard it.
    fn confirm_discard(&mut self) -> bool {
        if !shared::with(|s| s.editor.is_dirty()) {
            return true;
        }
        ConfirmBox::new(Resources::discard_title(), Resources::discard_text()).confirm(Resources::discard_confirm()).decline(Resources::cancel()).show_owned(self) == Answer::First
    }

    /// Closing the font (Backstage): back to the start page, with a fresh list.
    fn bs_close_click(&mut self) {
        if !self.confirm_discard() {
            return;
        }
        self.target = Target::None;
        self.window_title = Resources::app_title().to_string();
        self.show_editor = false;
        self.show_documents = true;
        self.refresh();
    }

    // -- Saving --------------------------------------------------------------------

    fn save_execute(&mut self) {
        let font = shared::with(|s| s.font().clone());
        match self.target.clone() {
            Target::None => {}
            Target::Local(path, mut file) => {
                file.font = font;
                match local::write(&path, &file) {
                    Ok(()) => {
                        self.target = Target::Local(path, file);
                        self.saved();
                    }
                    Err(error) => self.save_failed(&error),
                }
            }
            Target::Server(id) => {
                let (Some(session), Some(dispatcher)) = (self.session.clone(), self.dispatcher()) else { return };
                std::thread::spawn(move || {
                    let done = library::save(&session, &id, &font);
                    drop(dispatcher.begin_invoke(move |w: &mut FontEditorWindow| match done {
                        Ok(()) => w.saved(),
                        Err(e) => w.save_failed(&e.to_string()),
                    }));
                });
            }
        }
    }

    fn saved(&mut self) {
        shared::with(|s| s.editor.mark_saved());
        self.sync();
    }

    fn save_failed(&mut self, error: &str) {
        kubuno_desktop::tracing::warn!("[fonteditor] save failed: {error}");
        MessageBox::show_owned(self, error, Resources::save_title(), MessageBoxButtons::Ok, MessageBoxIcon::Error);
    }

    /// Export TrueType: asks for the file, builds the font and writes it.
    fn export_execute(&mut self) {
        let mut dialog = SaveFileDialog::new();
        dialog.title = Resources::export_title().to_string();
        dialog.filter = Resources::export_filter().to_string();
        dialog.default_ext = "ttf".into();
        dialog.file_name = Some(format!("{}.ttf", kubuno_desktop::safe_file_name(&self.doc_title, "font")).into());
        if dialog.show_dialog_owned(self) != DialogResult::Ok {
            return;
        }
        let Some(path) = dialog.file_name else { return };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let bytes = shared::with(|s| build_ttf(s.font(), now));
        if let Err(e) = std::fs::write(&path, bytes) {
            MessageBox::show_owned(self, &Resources::export_failed().replace("{error}", &format!("{}: {e}", path.display())), Resources::export_title(), MessageBoxButtons::Ok, MessageBoxIcon::Error);
        }
    }

    // -- The editing session -------------------------------------------------------

    /// Runs an edit on the session, then refreshes every panel.
    fn run(&mut self, f: impl FnOnce(&mut kubuno_paintsharp_fonteditor_core::FontSession)) {
        shared::with(f);
        self.sync();
    }

    /// Brings the ribbon, the panels and the status bar up to date with the session.
    fn sync(&mut self) {
        let (info, tool, flags, values, pairs, label) = shared::with(|s| {
            let info = s.info();
            let font = s.font();
            let g = s.glyph();
            let values = InspectorValues {
                glyph_label: s.cp.map(|cp| format!("{}  {}", char_label(cp), code_label(cp))).unwrap_or_default(),
                has_glyph: s.cp.is_some(),
                has_outline: g.is_some_and(|g| !g.contours.is_empty()),
                advance: s.advance(),
                lsb: s.lsb(),
                rsb: s.rsb(),
                family: font.family_name.clone(),
                style_name: font.style_name.clone(),
                upem: font.units_per_em,
                ascender: font.ascender,
                descender: font.descender,
                cap_height: font.cap_height,
                x_height: font.x_height,
            };
            let pairs: Vec<(String, String, f64)> = font.kerning.iter().map(|k| (char_label(k.left), char_label(k.right), k.value)).collect();
            let label = s.cp.map(|cp| format!("{} ({})", char_label(cp), code_label(cp)));
            (info, s.tool, (s.show_fill, s.show_grid, s.snap), values, pairs, label)
        });
        self.tool_select = tool == Tool::Select;
        self.tool_node = tool == Tool::Node;
        self.tool_pen = tool == Tool::Pen;
        self.tool_pencil = tool == Tool::Pencil;
        self.tool_rect = tool == Tool::Rect;
        self.tool_ellipse = tool == Tool::Ellipse;
        self.tool_hand = tool == Tool::Hand;
        self.tool_zoom = tool == Tool::Zoom;
        (self.show_fill, self.show_grid, self.snap) = flags;
        self.zoom_percent = info.zoom_percent as f32;
        self.can_undo = info.can_undo;
        self.can_redo = info.can_redo;
        self.has_selection = info.selected > 0;
        self.has_glyph = info.cp.is_some();
        self.glyph_status = label.map_or_else(|| Resources::status_none().to_string(), |l| Resources::status_glyph().replace("{name}", &l));
        self.contours_status = Resources::status_contours().replace("{n}", &info.contours.to_string()) + &if info.selected > 0 { Resources::status_selected().replace("{n}", &info.selected.to_string()) } else { String::new() };
        self.drawn_status = Resources::status_drawn().replace("{n}", &info.drawn.to_string());
        self.save_status = if info.dirty { Resources::status_modified() } else { Resources::status_saved() }.to_string();
        self.window_title = format!("{}{} - {}", if info.dirty { "* " } else { "" }, self.doc_title, Resources::app_title());
        self.inspector.with(|p| p.show(values));
        self.kerning.with(|k| k.show(&pairs));
        self.canvas.with(|c| c.refresh());
        self.grid.with(|g| g.refresh());
        self.preview_canvas.with(|p| p.refresh());
    }

    fn choose_tool(&mut self, tool: Tool) {
        self.run(|s| s.set_tool(tool));
    }

    /// The canvas edited the session.
    fn canvas_changed(&mut self, _e: &EmptyEventArgs) {
        self.sync();
    }

    /// A cell of the grid: the glyph opens in the editor.
    fn grid_chosen(&mut self, e: &GlyphChosenEventArgs) {
        let cp = e.cp;
        self.run(|s| s.open_glyph(cp));
        self.canvas.with(|c| c.focus());
    }

    fn status_zoom_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if e.source != ChangeSource::User {
            return;
        }
        let percent = f64::from(e.new);
        self.run(|s| {
            let target = (percent / 100.0).clamp(0.03, 12.0);
            let factor = target / s.view.zoom.max(0.001);
            s.view.zoom_at(s.size.0 / 2.0, s.size.1 / 2.0, factor);
        });
    }

    fn inspector_edited(&mut self, e: &InspectorEditEventArgs) {
        let (n, text) = (e.number, e.text.clone());
        let field = e.field.clone();
        self.run(|s| match field.as_str() {
            "advance" => {
                s.set_advance(n);
            }
            "lsb" => {
                s.set_lsb(n);
            }
            "rsb" => {
                s.set_rsb(n);
            }
            "family" => s.editor.edit(Scope::Meta, |f| f.family_name = text),
            "style" => s.editor.edit(Scope::Meta, |f| f.style_name = text),
            "upem" => s.editor.edit(Scope::Meta, |f| f.units_per_em = n.round().max(16.0)),
            "ascender" => s.editor.edit(Scope::Meta, |f| f.ascender = n.round()),
            "descender" => s.editor.edit(Scope::Meta, |f| f.descender = -n.abs().round()),
            "cap" => s.editor.edit(Scope::Meta, |f| f.cap_height = n.round()),
            "xheight" => s.editor.edit(Scope::Meta, |f| f.x_height = n.round()),
            _ => {}
        });
    }

    fn preview_changed(&mut self, e: &PreviewEventArgs) {
        self.preview_canvas.with(|c| c.show(&e.text, e.size));
    }

    fn kerning_action(&mut self, e: &KerningActionEventArgs) {
        match e.action.as_str() {
            "set" => {
                let (Some(l), Some(r)) = (e.left.chars().next(), e.right.chars().next()) else { return };
                let v = e.value;
                self.run(|s| s.set_kern(l as u32, r as u32, v));
            }
            "delete" => {
                if let Ok(i) = usize::try_from(e.index) {
                    self.run(|s| s.remove_kern(i));
                }
            }
            "select" => {
                let pair = usize::try_from(e.index).ok().and_then(|i| shared::with(|s| s.font().kerning.get(i).cloned()));
                if let Some(k) = pair {
                    self.kerning.with(|p| p.set_form(&char_label(k.left), &char_label(k.right), k.value));
                }
            }
            _ => {}
        }
    }

    // -- The ribbon's commands -------------------------------------------------------

    fn tool_select_execute(&mut self) {
        self.choose_tool(Tool::Select);
    }
    fn tool_node_execute(&mut self) {
        self.choose_tool(Tool::Node);
    }
    fn tool_pen_execute(&mut self) {
        self.choose_tool(Tool::Pen);
    }
    fn tool_pencil_execute(&mut self) {
        self.choose_tool(Tool::Pencil);
    }
    fn tool_rect_execute(&mut self) {
        self.choose_tool(Tool::Rect);
    }
    fn tool_ellipse_execute(&mut self) {
        self.choose_tool(Tool::Ellipse);
    }
    fn tool_hand_execute(&mut self) {
        self.choose_tool(Tool::Hand);
    }
    fn tool_zoom_execute(&mut self) {
        self.choose_tool(Tool::Zoom);
    }

    fn undo_execute(&mut self) {
        self.run(|s| {
            s.undo();
        });
    }
    fn redo_execute(&mut self) {
        self.run(|s| {
            s.redo();
        });
    }
    fn delete_execute(&mut self) {
        self.run(|s| {
            s.delete_selection();
        });
    }
    fn select_all_execute(&mut self) {
        self.run(|s| {
            s.select_all();
        });
    }
    fn copy_execute(&mut self) {
        self.run(|s| {
            s.copy_selection();
        });
    }
    fn cut_execute(&mut self) {
        self.run(|s| {
            s.cut_selection();
        });
    }
    fn paste_execute(&mut self) {
        self.run(|s| {
            s.paste();
        });
    }
    fn duplicate_execute(&mut self) {
        self.run(|s| {
            s.duplicate_selection();
        });
    }
    fn flip_h_execute(&mut self) {
        self.run(|s| {
            s.flip(Axis::Horizontal);
        });
    }
    fn flip_v_execute(&mut self) {
        self.run(|s| {
            s.flip(Axis::Vertical);
        });
    }
    fn reverse_execute(&mut self) {
        self.run(|s| {
            s.reverse();
        });
    }
    fn rot_cw_execute(&mut self) {
        self.run(|s| {
            s.rotate(true);
        });
    }
    fn rot_ccw_execute(&mut self) {
        self.run(|s| {
            s.rotate(false);
        });
    }
    fn simplify_execute(&mut self) {
        self.run(|s| {
            s.simplify();
        });
    }
    fn smooth_execute(&mut self) {
        self.run(|s| {
            s.smooth();
        });
    }
    fn grow_execute(&mut self) {
        self.run(|s| {
            s.offset(10.0);
        });
    }
    fn shrink_execute(&mut self) {
        self.run(|s| {
            s.offset(-10.0);
        });
    }

    fn clear_execute(&mut self) {
        self.run(|s| {
            if let Some(cp) = s.cp {
                s.clear_glyph(cp);
            }
        });
    }
    fn zin_execute(&mut self) {
        self.run(|s| s.zoom_by(1.25));
    }
    fn zout_execute(&mut self) {
        self.run(|s| s.zoom_by(0.8));
    }
    fn zfit_execute(&mut self) {
        self.run(|s| s.fit());
    }
    fn fill_execute(&mut self) {
        self.run(|s| s.show_fill = !s.show_fill);
    }
    fn grid_execute(&mut self) {
        self.run(|s| s.show_grid = !s.show_grid);
    }
    fn snap_execute(&mut self) {
        self.run(|s| s.snap = !s.snap);
    }

    // -- The right-click menu --------------------------------------------------------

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
