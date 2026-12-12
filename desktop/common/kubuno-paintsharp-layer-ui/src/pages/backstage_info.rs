//! Code-behind of the user control `BackstageInfo` (`backstage_info.kbcontrol`): « File > Information ». It has no
//! state of its own: the window binds its properties to what the canvas reports.

use kubuno_desktop::views::prelude::*;

/// « File > Information » (see the module doc).
#[derive(UserControl, Default)]
#[user_control(view = "backstage_info.kbcontrol")]
#[category("Layer")]
pub struct BackstageInfo {
    base: UserControlCore,
    #[property(bindable)]
    #[category("Data")]
    pub document_title: String,
    #[property(bindable)]
    #[category("Data")]
    pub size_text: String,
    #[property(bindable)]
    #[category("Data")]
    pub layers_text: String,
    #[property(bindable)]
    #[category("Data")]
    pub location_text: String,
}
