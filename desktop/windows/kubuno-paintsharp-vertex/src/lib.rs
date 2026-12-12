//! Kubuno Vertex - the window of Paintsharp's 3D scenes editor, written like a Windows Forms application, over
//! the portable app of `desktop/common` (`kubuno-paintsharp-vertex-common`) and the document model every client shares
//! (`kubuno-paintsharp-vertex-core`, common/vertex-core).
//!
//! The library holds everything the Visual Studio designer links to render the views:
//!
//! - `views/` - the window (`vertex_window`): the shell's title bar (waffle and account), the start page of the
//!   account's documents while none is open, then the editor of the open one (ribbon, tool column, the 3D
//!   viewport, the scene tree and properties panels, the status bar);
//! - `pages/` - the user controls: [`DocumentsPage`] (the framework's `<StartPage>` over the account's documents:
//!   recent files, browser, New / Open / Rename / Delete), [`PropertiesPage`] (the active object's properties)
//!   and [`BackstageInfo`] (the File backstage's Information page);
//! - `controls/` - the custom-drawn controls: [`SceneViewport`] (the 3D view, painted by the portable software
//!   renderer of `kubuno-paintsharp-vertex-core`) and [`SceneTree`] (the outliner);
//! - `resources/` - the strings (`resources.kbres`, `resources.fr.kbres`) and the application icon.

pub mod controls;
pub mod pages;
pub mod platform;
pub mod views;
mod windows_ui;
pub use controls::scene_tree::SceneTree;
pub use controls::viewport::SceneViewport;
pub use pages::backstage_info::BackstageInfo;
pub use pages::documents_page::{DocumentsPage, DocumentsPageStatus};
pub use pages::properties_page::PropertiesPage;
pub use views::vertex_window::{Options, VertexWindow};
pub use windows_ui::WindowsUi;

// `Resources::app_title()`... - the strings of `resources/resources.kbres` (neutral English) and
// `resources/resources.fr.kbres`, in the current UI culture; `{Res key}` in the views.
kubuno_desktop::resources!(pub Resources, "resources/resources.kbres");
