//! Kubuno PdfWriter - the window of Paintsharp's PDF documents editor, written like a Windows Forms application, over
//! the portable app of `desktop/common` (`kubuno-paintsharp-pdfwriter-common`) and the document model every client shares
//! (`kubuno-paintsharp-pdfwriter-core`, common/pdfwriter-core).
//!
//! The library holds everything the Visual Studio designer links to render the views:
//!
//! - `views/` - the window (`pdfwriter_window`): the shell's title bar (waffle and account), the start page of the
//!   account's documents while none is open, then the editor (ribbon, pages, page view, properties, status bar); and
//!   the signature dialog;
//! - `controls/` - the custom-drawn controls: the page view ([`PageCanvas`]), the thumbnails ([`PageList`]), the
//!   signature pad ([`SignaturePad`]) and the surface the shared painters draw on;
//! - `pages/` - the user controls: [`DocumentsPage`] (the framework's `<StartPage>` over the account's documents) and
//!   [`PropertiesPanel`] (the selected annotation's properties);
//! - `resources/` - the strings (`resources.kbres`, `resources.fr.kbres`) and the application icon.

pub mod controls;
pub mod pages;
pub mod platform;
pub mod views;
mod windows_ui;
pub use pages::documents_page::{DocumentsPage, DocumentsPageStatus};
pub use controls::page_canvas::PageCanvas;
pub use controls::page_list::PageList;
pub use controls::signature_pad::SignaturePad;
pub use pages::properties_panel::PropertiesPanel;
pub use views::pdfwriter_window::{Options, PdfWriterWindow};
pub use windows_ui::WindowsUi;

// `Resources::app_title()`... - the strings of `resources/resources.kbres` (neutral English) and
// `resources/resources.fr.kbres`, in the current UI culture; `{Res key}` in the views.
kubuno_desktop::resources!(pub Resources, "resources/resources.kbres");
