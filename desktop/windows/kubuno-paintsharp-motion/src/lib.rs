//! Kubuno Motion - the window of Paintsharp's video projects editor, written like a Windows Forms application, over
//! the portable app of `desktop/common` (`kubuno-paintsharp-motion-common`) and the document model every client shares
//! (`kubuno-paintsharp-motion-core`, common/motion-core).
//!
//! The library holds everything the Visual Studio designer links to render the views:
//!
//! - `views/` - the window (`motion_window`): the shell's title bar (waffle and account), the start page of the
//!   account's documents while none is open, then the editor area of the open one;
//! - `pages/` - the user controls: [`DocumentsPage`] (the framework's `<StartPage>` over the account's documents:
//!   recent files, browser, New / Open / Rename / Delete), [`InspectorPanel`] (the selected clip's properties) and
//!   [`BackstageInfo`] (File > Information);
//! - `controls/` - the custom-drawn controls: [`TimelineCanvas`], [`MonitorCanvas`] and [`MediaList`];
//! - `resources/` - the strings (`resources.kbres`, `resources.fr.kbres`) and the application icon.

pub mod controls;
pub mod pages;
pub mod platform;
mod shared;
pub mod views;
mod windows_ui;
pub use pages::documents_page::{DocumentsPage, DocumentsPageStatus};
pub use controls::media_list::MediaList;
pub use controls::monitor_canvas::MonitorCanvas;
pub use controls::timeline_canvas::TimelineCanvas;
pub use pages::backstage_info::BackstageInfo;
pub use pages::inspector_panel::InspectorPanel;
pub use views::motion_window::{Options, MotionWindow};
pub use windows_ui::WindowsUi;

// `Resources::app_title()`... - the strings of `resources/resources.kbres` (neutral English) and
// `resources/resources.fr.kbres`, in the current UI culture; `{Res key}` in the views.
kubuno_desktop::resources!(pub Resources, "resources/resources.kbres");
