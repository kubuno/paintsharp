//! Kubuno Layer - the window of Paintsharp's raster images editor, written like a Windows Forms application, over
//! the portable app of `desktop/common` (`kubuno-paintsharp-layer-common`) and the document model every client shares
//! (`kubuno-paintsharp-layer-core`, common/layer-core).
//!
//! The library holds everything the Visual Studio designer links to render the views:
//!
//! - `views/` - the window (`layer_window`): the shell's title bar (waffle and account), the start page of the
//!   account's documents while none is open, then the editor area of the open one;
//! - `pages/` - the user controls: [`DocumentsPage`] (the framework's `<StartPage>` over the account's documents:
//!   recent files, browser, New / Open / Rename / Delete) and [`EditorPage`] (the empty editor area, a
//!   placeholder until the editing surface is ported);
//! - `resources/` - the strings (`resources.kbres`, `resources.fr.kbres`) and the application icon.
//!
//! This window holds no operating-system code: the Windows, Linux and macOS entry points all run `WindowUi`, and the
//! framework puts the window on screen (Win32 + Direct2D on Windows, the platform layer and the CPU renderer elsewhere).

pub mod pages;
pub mod views;
mod window_ui;
pub use pages::documents_page::{DocumentsPage, DocumentsPageStatus};
pub use pages::editor_page::EditorPage;
pub use views::layer_window::{Options, LayerWindow};
pub use window_ui::WindowUi;

// `Resources::app_title()`... - the strings of `resources/resources.kbres` (neutral English) and
// `resources/resources.fr.kbres`, in the current UI culture; `{Res key}` in the views.
kubuno_desktop::resources!(pub Resources, "resources/resources.kbres");
