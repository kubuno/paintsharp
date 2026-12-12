//! Code-behind of the user control `LayersPanel` (`layers_panel.kbcontrol`): the blend mode and the opacity of the
//! active layer, and the layer buttons. The user's edits are raised as `PanelCommand` (`add`, `duplicate`, `up`,
//! `down`, `delete`, `blend` with a key, `opacity` with a number).

use kubuno_desktop::views::prelude::*;
use kubuno_desktop::{Row, Rows, Value as BValue};
use kubuno_paintsharp_layer_core::blend::BlendMode;

use crate::Resources;

/// What the user asked of the layers.
#[derive(EventArgs, Debug, Clone, Default, PartialEq)]
pub struct PanelCommandEventArgs {
    pub command: String,
    pub value: String,
}

/// The localised name of a blend mode.
pub fn blend_label(mode: BlendMode) -> String {
    let key = mode.key();
    match key {
        "normal" => Resources::blend_normal(),
        "multiply" => Resources::blend_multiply(),
        "screen" => Resources::blend_screen(),
        "overlay" => Resources::blend_overlay(),
        _ => return key.replace('-', " "),
    }
    .to_string()
}

/// The blend modes as the dropdown's rows (`Value` the stored key, `Label` its name).
pub fn blend_rows() -> Rows {
    Rows::from(kubuno_paintsharp_layer_core::blend::ALL.iter().map(|m| Row::new().with("Value", BValue::Str(m.key().into())).with("Label", BValue::Str(blend_label(*m)))).collect::<Vec<_>>())
}

/// The Layers panel's head (see the module doc).
#[derive(UserControl, Default)]
#[user_control(view = "layers_panel.kbcontrol")]
#[category("Layer")]
#[default_event("PanelCommand")]
pub struct LayersPanel {
    base: UserControlCore,
    #[event]
    #[category("Action")]
    pub panel_command: Event<PanelCommandEventArgs>,
    #[property(bindable)]
    #[browsable(false)]
    pub blend: String,
    #[property(bindable)]
    #[browsable(false)]
    pub blends: Rows,
    #[property(bindable)]
    #[browsable(false)]
    pub opacity: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub opacity_text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub has_active: bool,
}

impl LayersPanel {
    /// Shows the active layer's blend mode and opacity (`None` when no layer is active).
    pub fn show(&mut self, active: Option<(&str, f32)>) {
        if self.blends.is_empty() {
            self.blends = blend_rows();
        }
        self.has_active = active.is_some();
        let (blend, opacity) = active.unwrap_or(("normal", 100.0));
        if self.blend != blend {
            self.blend = blend.to_string();
        }
        self.opacity = opacity;
        self.opacity_text = format!("{} {}", Resources::opt_opacity(), opacity.round());
    }

    fn emit(&mut self, command: &str, value: String) {
        self.raise_panel_command(PanelCommandEventArgs { command: command.to_string(), value });
    }
}

#[kubuno_desktop::views::event_handlers]
impl LayersPanel {
    fn blend_changed(&mut self, e: &TextChangedEventArgs) {
        if e.source == ChangeSource::User && !e.new.is_empty() {
            self.emit("blend", e.new.clone());
        }
    }
    fn opacity_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if e.source == ChangeSource::User {
            self.emit("opacity", format!("{}", e.new.round()));
        }
    }
    fn add_click(&mut self) {
        self.emit("add", String::new());
    }
    fn duplicate_click(&mut self) {
        self.emit("duplicate", String::new());
    }
    fn up_click(&mut self) {
        self.emit("up", String::new());
    }
    fn down_click(&mut self) {
        self.emit("down", String::new());
    }
    fn delete_click(&mut self) {
        self.emit("delete", String::new());
    }
}
