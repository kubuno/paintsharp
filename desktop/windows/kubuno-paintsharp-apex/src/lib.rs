//! Kubuno Apex - the window of Paintsharp's vector projects editor, written like a Windows Forms application, over
//! the portable app of `desktop/common` (`kubuno-paintsharp-apex-common`) and the document model every client shares
//! (`kubuno-paintsharp-apex-core`, common/apex-core).
//!
//! The library holds everything the Visual Studio designer links to render the views:
//!
//! - `views/` - the window (`apex_window`): the shell's title bar (waffle and account), the start page of the
//!   account's documents while none is open, then the editor area of the open one;
//! - `pages/` - the user controls: [`DocumentsPage`] (the framework's `<StartPage>` over the account's documents:
//!   recent files, browser, New / Open / Rename / Delete) and [`PropertiesPanel`] (the selection's properties);
//! - `controls/` - the owner-drawn editor controls: [`ApexCanvas`] (the infinite canvas over the engine's editor),
//!   [`LayerTree`] (the layers panel) and [`ToolColumn`] (the tools);
//! - `resources/` - the strings (`resources.kbres`, `resources.fr.kbres`) and the application icon.

pub mod controls;
pub mod pages;
pub mod platform;
pub mod views;
mod windows_ui;
pub use pages::documents_page::{DocumentsPage, DocumentsPageStatus};
pub use controls::apex_canvas::ApexCanvas;
pub use controls::layer_tree::LayerTree;
pub use controls::tool_column::ToolColumn;
pub use pages::properties_panel::PropertiesPanel;
pub use views::apex_window::{Options, ApexWindow};
pub use windows_ui::WindowsUi;

// `Resources::app_title()`... - the strings of `resources/resources.kbres` (neutral English) and
// `resources/resources.fr.kbres`, in the current UI culture; `{Res key}` in the views.
kubuno_desktop::resources!(pub Resources, "resources/resources.kbres");
