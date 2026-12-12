//! Code-behind of the user control `BackstageInfo` (`backstage_info.kbcontrol`): « File > Info » of the open
//! animation. The window sets its bindable properties.

use kubuno_desktop::views::prelude::*;

/// The Backstage's information page.
#[derive(UserControl, Default)]
#[user_control(view = "backstage_info.kbcontrol")]
#[category("Paintsharp")]
pub struct BackstageInfo {
    base: UserControlCore,
    #[property(bindable)]
    #[browsable(false)]
    pub document_title: String,
    #[property(bindable)]
    #[browsable(false)]
    pub size: String,
    #[property(bindable)]
    #[browsable(false)]
    pub length: String,
    #[property(bindable)]
    #[browsable(false)]
    pub layers: String,
    #[property(bindable)]
    #[browsable(false)]
    pub location: String,
}
