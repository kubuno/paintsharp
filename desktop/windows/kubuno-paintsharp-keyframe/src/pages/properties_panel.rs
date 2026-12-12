//! Code-behind of the user control `PropertiesPanel` (`properties_panel.kbcontrol`): the properties of the
//! selected layer. The window shows the layer's values with [`PropertiesPanel::show`]; what the user edits is
//! raised as [`PropertyEditedEventArgs`] (the window applies it to the document, ignoring echoes of its own
//! `show`).

use kubuno_desktop::views::prelude::*;

/// A property the user changed: its key (`name`, `positionX`, `positionY`, `rotation`, `scaleX`, `scaleY`,
/// `opacity`, `fill`, `width`, `height`, `radius`, `content`, `fontSize`), the new number and the new text.
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct PropertyEditedEventArgs {
    pub key: String,
    pub number: f64,
    pub text: String,
}

/// What the panel shows of the selected layer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PanelValues {
    pub name: String,
    pub pos_x: f32,
    pub pos_y: f32,
    pub rotation: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub opacity: f32,
    pub fill: Option<String>,
    /// `(width, height)` of a shape or solid.
    pub size: Option<(f32, f32)>,
    /// The corner radius of a rectangle.
    pub radius: Option<f32>,
    /// `(text, font size)` of a text layer.
    pub text: Option<(String, f32)>,
    pub keys_info: String,
}

/// The properties panel (see the module doc).
#[derive(UserControl, Default)]
#[user_control(view = "properties_panel.kbcontrol")]
#[category("Paintsharp")]
#[default_event("PropertyEdited")]
pub struct PropertiesPanel {
    base: UserControlCore,
    /// The user changed a property.
    #[event]
    #[category("Action")]
    pub property_edited: Event<PropertyEditedEventArgs>,
    #[property(bindable)]
    #[browsable(false)]
    pub has_layer: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub no_layer: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub layer_name: String,
    #[property(bindable)]
    #[browsable(false)]
    pub pos_x: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub pos_y: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub rotation: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub scale_x: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub scale_y: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub opacity: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub has_fill: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub fill_color: String,
    #[property(bindable)]
    #[browsable(false)]
    pub is_box: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub is_rect: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub is_text: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub box_width: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub box_height: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub radius: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub content: String,
    #[property(bindable)]
    #[browsable(false)]
    pub font_size: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub keys_info: String,
}

/// Assigns `value` when it differs (a binding is only invalidated by a real change).
fn set<T: PartialEq>(slot: &mut T, value: T) {
    if *slot != value {
        *slot = value;
    }
}

impl PropertiesPanel {
    /// Shows the values of the selected layer, or the hint when `values` is `None`.
    pub fn show(&mut self, values: Option<&PanelValues>) {
        let Some(v) = values else {
            set(&mut self.has_layer, false);
            set(&mut self.no_layer, true);
            return;
        };
        set(&mut self.has_layer, true);
        set(&mut self.no_layer, false);
        set(&mut self.layer_name, v.name.clone());
        set(&mut self.pos_x, v.pos_x);
        set(&mut self.pos_y, v.pos_y);
        set(&mut self.rotation, v.rotation);
        set(&mut self.scale_x, v.scale_x);
        set(&mut self.scale_y, v.scale_y);
        set(&mut self.opacity, v.opacity);
        set(&mut self.has_fill, v.fill.is_some());
        if let Some(f) = &v.fill {
            set(&mut self.fill_color, f.clone());
        }
        set(&mut self.is_box, v.size.is_some());
        if let Some((w, h)) = v.size {
            set(&mut self.box_width, w);
            set(&mut self.box_height, h);
        }
        set(&mut self.is_rect, v.radius.is_some());
        if let Some(r) = v.radius {
            set(&mut self.radius, r);
        }
        set(&mut self.is_text, v.text.is_some());
        if let Some((t, s)) = &v.text {
            set(&mut self.content, t.clone());
            set(&mut self.font_size, *s);
        }
        set(&mut self.keys_info, v.keys_info.clone());
    }

    fn edited(&mut self, key: &str, number: f32, text: &str) {
        self.raise_property_edited(PropertyEditedEventArgs { key: key.to_string(), number: f64::from(number), text: text.to_string() });
    }
}

#[kubuno_desktop::views::event_handlers]
impl PropertiesPanel {
    fn name_changed(&mut self) {
        let t = self.layer_name.clone();
        self.edited("name", 0.0, &t);
    }
    fn pos_x_changed(&mut self) {
        self.edited("positionX", self.pos_x, "");
    }
    fn pos_y_changed(&mut self) {
        self.edited("positionY", self.pos_y, "");
    }
    fn rotation_changed(&mut self) {
        self.edited("rotation", self.rotation, "");
    }
    fn scale_x_changed(&mut self) {
        self.edited("scaleX", self.scale_x, "");
    }
    fn scale_y_changed(&mut self) {
        self.edited("scaleY", self.scale_y, "");
    }
    fn opacity_changed(&mut self) {
        self.edited("opacity", self.opacity, "");
    }
    fn fill_changed(&mut self) {
        let t = self.fill_color.clone();
        self.edited("fill", 0.0, &t);
    }
    fn width_changed(&mut self) {
        self.edited("width", self.box_width, "");
    }
    fn height_changed(&mut self) {
        self.edited("height", self.box_height, "");
    }
    fn radius_changed(&mut self) {
        self.edited("radius", self.radius, "");
    }
    fn content_changed(&mut self) {
        let t = self.content.clone();
        self.edited("content", 0.0, &t);
    }
    fn font_size_changed(&mut self) {
        self.edited("fontSize", self.font_size, "");
    }
}
