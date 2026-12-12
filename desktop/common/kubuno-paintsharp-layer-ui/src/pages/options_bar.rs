//! Code-behind of the user control `OptionsBar` (`options_bar.kbcontrol`): the colours and the sliders of the active
//! tool. It holds the values the window gives it ([`OptionsBar::show`]) and raises the user's edits as
//! `OptionChanged` (`fg` / `bg` with a `#rrggbb` value, `swap`, or a slider's key with its number).

use kubuno_desktop::views::prelude::*;

use crate::Resources;

/// What the user changed: the option's key and its value (a colour, or a number as text).
#[derive(EventArgs, Debug, Clone, Default, PartialEq)]
pub struct OptionChangedEventArgs {
    pub key: String,
    pub value: String,
}

/// The options bar (see the module doc).
#[derive(UserControl, Default)]
#[user_control(view = "options_bar.kbcontrol")]
#[category("Layer")]
#[default_event("OptionChanged")]
pub struct OptionsBar {
    base: UserControlCore,
    #[event]
    #[category("Action")]
    pub option_changed: Event<OptionChangedEventArgs>,
    #[property(bindable)]
    #[browsable(false)]
    pub fg: String,
    #[property(bindable)]
    #[browsable(false)]
    pub bg: String,
    #[property(bindable)]
    #[browsable(false)]
    pub size: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub hardness: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub opacity: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub flow: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub tolerance: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub size_text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub hardness_text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub opacity_text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub flow_text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub tolerance_text: String,
    /// The brush and the eraser use size, hardness, opacity and flow.
    #[property(bindable)]
    #[browsable(false)]
    pub show_brush: bool,
    /// The paint bucket uses the tolerance.
    #[property(bindable)]
    #[browsable(false)]
    pub show_tolerance: bool,
}

impl OptionsBar {
    /// Shows the colours and values of the canvas for `tool`.
    #[allow(clippy::too_many_arguments)]
    pub fn show(&mut self, tool: &str, fg: &str, bg: &str, size: f32, hardness: f32, opacity: f32, flow: f32, tolerance: f32) {
        self.show_brush = matches!(tool, "brush" | "eraser");
        self.show_tolerance = tool == "bucket";
        if self.fg != fg {
            self.fg = fg.to_string();
        }
        if self.bg != bg {
            self.bg = bg.to_string();
        }
        self.size = size;
        self.hardness = hardness;
        self.opacity = opacity;
        self.flow = flow;
        self.tolerance = tolerance;
        self.size_text = format!("{} {}", Resources::opt_size(), size.round());
        self.hardness_text = format!("{} {}", Resources::opt_hardness(), hardness.round());
        self.opacity_text = format!("{} {}", Resources::opt_opacity(), opacity.round());
        self.flow_text = format!("{} {}", Resources::opt_flow(), flow.round());
        self.tolerance_text = format!("{} {}", Resources::opt_tolerance(), tolerance.round());
    }

    fn emit(&mut self, key: &str, value: String) {
        self.raise_option_changed(OptionChangedEventArgs { key: key.to_string(), value });
    }

    fn slider(&mut self, key: &str, e: &NumericValueChangedEventArgs) {
        if e.source == ChangeSource::User {
            self.emit(key, format!("{}", e.new.round()));
        }
    }

    fn color(&mut self, key: &str, e: &TextChangedEventArgs) {
        if e.source == ChangeSource::User && !e.new.is_empty() {
            self.emit(key, e.new.clone());
        }
    }
}

#[kubuno_desktop::views::event_handlers]
impl OptionsBar {
    fn fg_changed(&mut self, e: &TextChangedEventArgs) {
        self.color("fg", e);
    }
    fn bg_changed(&mut self, e: &TextChangedEventArgs) {
        self.color("bg", e);
    }
    fn swap_click(&mut self) {
        self.emit("swap", String::new());
    }
    fn size_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.slider("size", e);
    }
    fn hardness_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.slider("hardness", e);
    }
    fn opacity_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.slider("opacity", e);
    }
    fn flow_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.slider("flow", e);
    }
    fn tolerance_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.slider("tolerance", e);
    }
}
