//! Code-behind of the user control `BackstageInfo` (`backstage_info.kbcontrol`): « File > Information ».
//! It has no state of its own: the window binds its properties to the editing session.

use kubuno_desktop::views::prelude::*;

/// « File > Information » (see the module doc).
#[derive(UserControl, Default)]
#[user_control(view = "backstage_info.kbcontrol")]
#[category("Motion")]
pub struct BackstageInfo {
    base: UserControlCore,
    /// The project's title.
    #[property(bindable)]
    #[category("Data")]
    pub document_title: String,
    /// Where the project lives: its server id, or the path of its file.
    #[property(bindable)]
    #[category("Data")]
    pub source: String,
    /// « 1920 x 1080, 25 fps ».
    #[property(bindable)]
    #[category("Data")]
    pub format: String,
    /// The length as a timecode.
    #[property(bindable)]
    #[category("Data")]
    pub length: String,
    #[property(bindable)]
    #[category("Data")]
    pub tracks: String,
    #[property(bindable)]
    #[category("Data")]
    pub clips: String,
    #[property(bindable)]
    #[category("Data")]
    pub media: String,
}
