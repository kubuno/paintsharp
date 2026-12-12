//! Kubuno Keyframe - the window of Paintsharp's 2D animations editor, written like a Windows Forms application, over
//! the portable app of `desktop/common` (`kubuno-paintsharp-keyframe-common`) and the document model every client shares
//! (`kubuno-paintsharp-keyframe-core`, common/keyframe-core).
//!
//! The library holds everything the Visual Studio designer links to render the views:
//!
//! - `views/` - the window (`keyframe_window`): the shell's title bar (waffle and account), the start page of the
//!   account's documents while none is open, then the editor area of the open one;
//! - `pages/` - the user controls: [`DocumentsPage`] (the framework's `<StartPage>` over the account's documents:
//!   recent files, browser, New / Open / Rename / Delete) and [`PropertiesPanel`] and [`BackstageInfo`];
//! - `controls/` - the custom-drawn controls: [`StageCanvas`] and [`TimelineView`];;
//! - `resources/` - the strings (`resources.kbres`, `resources.fr.kbres`) and the application icon.

pub mod controls;
pub mod pages;
pub mod platform;
pub mod state;
pub mod views;
mod windows_ui;
pub use pages::documents_page::{DocumentsPage, DocumentsPageStatus};
pub use controls::stage_canvas::StageCanvas;
pub use controls::timeline_view::TimelineView;
pub use pages::backstage_info::BackstageInfo;
pub use pages::properties_panel::PropertiesPanel;
pub use views::keyframe_window::{Options, KeyframeWindow};
pub use windows_ui::WindowsUi;

// `Resources::app_title()`... - the strings of `resources/resources.kbres` (neutral English) and
// `resources/resources.fr.kbres`, in the current UI culture; `{Res key}` in the views.
kubuno_desktop::resources!(pub Resources, "resources/resources.kbres");
