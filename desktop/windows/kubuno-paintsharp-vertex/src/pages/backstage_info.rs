//! Code-behind of the user control `BackstageInfo` (`backstage_info.kbcontrol`): the File backstage's
//! « Information » page - the scene's title, where it is stored and its counts. The window binds the values.

use kubuno_desktop::views::prelude::*;

/// The Information page of the backstage.
#[derive(UserControl, Default)]
#[user_control(view = "backstage_info.kbcontrol")]
#[category("Vertex")]
pub struct BackstageInfo {
    base: UserControlCore,
    #[property(bindable)]
    pub scene_title: String,
    #[property(bindable)]
    pub location: String,
    #[property(bindable)]
    pub objects: String,
    #[property(bindable)]
    pub vertices: String,
    #[property(bindable)]
    pub faces: String,
}
