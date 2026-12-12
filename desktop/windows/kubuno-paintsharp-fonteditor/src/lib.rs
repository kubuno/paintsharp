//! Kubuno FontEditor - the window of Paintsharp's font projects editor, written like a Windows Forms application, over
//! the portable app of `desktop/common` (`kubuno-paintsharp-fonteditor-common`) and the document model every client shares
//! (`kubuno-paintsharp-fonteditor-core`, common/fonteditor-core).
//!
//! The library holds everything the Visual Studio designer links to render the views:
//!
//! - `views/` - the window (`fonteditor_window`): the shell's title bar (waffle and account), the start page of the
//!   account's documents while none is open, then the editor area of the open one;
//! - `pages/` - the user controls: [`DocumentsPage`] (the framework's `<StartPage>` over the account's documents:
//!   recent files, browser, New / Open / Rename / Delete), [`InspectorPanel`] (glyph and font metrics),
//!   [`PreviewPanel`] (sample text and size) and [`KerningPanel`] (the pairs);
//! - `controls/` - the owner-drawn controls: [`GlyphCanvas`] (the glyph editor), [`GlyphGrid`] (the character
//!   set overview) and [`PreviewCanvas`] (the text preview), over the engine's session (`shared`);
//! - `resources/` - the strings (`resources.kbres`, `resources.fr.kbres`) and the application icon.

pub mod controls;
pub mod pages;
pub mod platform;
pub mod shared;
pub mod views;
mod windows_ui;
pub use pages::documents_page::{DocumentsPage, DocumentsPageStatus};
pub use pages::inspector_panel::InspectorPanel;
pub use pages::kerning_panel::KerningPanel;
pub use pages::preview_panel::PreviewPanel;
pub use controls::glyph_canvas::GlyphCanvas;
pub use controls::glyph_grid::GlyphGrid;
pub use controls::preview_canvas::PreviewCanvas;
pub use views::fonteditor_window::{Options, FontEditorWindow};
pub use windows_ui::WindowsUi;

// `Resources::app_title()`... - the strings of `resources/resources.kbres` (neutral English) and
// `resources/resources.fr.kbres`, in the current UI culture; `{Res key}` in the views.
kubuno_desktop::resources!(pub Resources, "resources/resources.kbres");
