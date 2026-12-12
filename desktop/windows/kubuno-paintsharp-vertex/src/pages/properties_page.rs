//! Code-behind of the user control `PropertiesPage` (`properties_page.kbcontrol`): the Properties panel.
//!
//! The window hands the panel the active object ([`PropertiesPage::set_object`]); what the user changes leaves as
//! ONE event, `PropertyEdited` ([`PropertyEditEventArgs`]: the key of `kubuno_paintsharp_vertex_common::props` and
//! the text), which the window applies to the editor. A value the window writes (`ChangeSource::Binding`) never
//! comes back as an edit, and a field being typed in is not overwritten while its text already means the value.

use kubuno_desktop::views::events::ChangeSource;
use kubuno_desktop::views::prelude::*;
use kubuno_paintsharp_vertex_common::props::{parse_number, ObjectProps};

use crate::Resources;

/// An edit of the panel.
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct PropertyEditEventArgs {
    /// `name`, `pos.x`, `rot.y`, `scl.z`, `color`, `roughness`, `metalness`, `opacity`, `flat`, `visible`, `locked`.
    pub key: String,
    pub text: String,
}

/// The Properties panel (see the module doc).
#[derive(UserControl, Default)]
#[user_control(view = "properties_page.kbcontrol")]
#[category("Vertex")]
#[default_event("PropertyEdited")]
pub struct PropertiesPage {
    base: UserControlCore,
    #[event]
    #[category("Action")]
    pub property_edited: Event<PropertyEditEventArgs>,
    #[property(bindable)]
    #[browsable(false)]
    pub show_hint: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub show_object: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub show_material: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub object_name: String,
    #[property(bindable)]
    #[browsable(false)]
    pub pos_x: String,
    #[property(bindable)]
    #[browsable(false)]
    pub pos_y: String,
    #[property(bindable)]
    #[browsable(false)]
    pub pos_z: String,
    #[property(bindable)]
    #[browsable(false)]
    pub rot_x: String,
    #[property(bindable)]
    #[browsable(false)]
    pub rot_y: String,
    #[property(bindable)]
    #[browsable(false)]
    pub rot_z: String,
    #[property(bindable)]
    #[browsable(false)]
    pub scl_x: String,
    #[property(bindable)]
    #[browsable(false)]
    pub scl_y: String,
    #[property(bindable)]
    #[browsable(false)]
    pub scl_z: String,
    #[property(bindable)]
    #[browsable(false)]
    pub color_hex: String,
    #[property(bindable)]
    #[browsable(false)]
    pub color_text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub roughness: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub roughness_text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub metalness: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub metalness_text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub opacity: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub opacity_text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub flat: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub object_visible: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub object_locked: bool,
    /// What the panel shows now.
    shown: Option<ObjectProps>,
}

/// Writes `new` into the field `text` unless it already reads as the same number (the user may be mid-typing).
fn sync_number(text: &mut String, new: &str) {
    let same = match (parse_number(text), parse_number(new)) {
        (Some(a), Some(b)) => (a - b).abs() < 1e-9,
        _ => false,
    };
    if !same && text != new {
        *text = new.to_string();
    }
}

impl PropertiesPage {
    /// Shows `object` (`None`: the hint).
    pub fn set_object(&mut self, object: Option<ObjectProps>) {
        if self.shown == object {
            return;
        }
        let Some(p) = object.as_ref() else {
            self.show_hint = true;
            self.show_object = false;
            self.shown = None;
            return;
        };
        self.show_hint = false;
        self.show_object = true;
        self.show_material = p.has_material;
        if self.shown.as_ref().map(|s| s.id.as_str()) != Some(p.id.as_str()) {
            // Another object: every field is replaced, nothing is being typed.
            self.object_name = p.name.clone();
            self.pos_x = p.position[0].clone();
            self.pos_y = p.position[1].clone();
            self.pos_z = p.position[2].clone();
            self.rot_x = p.rotation[0].clone();
            self.rot_y = p.rotation[1].clone();
            self.rot_z = p.rotation[2].clone();
            self.scl_x = p.scale[0].clone();
            self.scl_y = p.scale[1].clone();
            self.scl_z = p.scale[2].clone();
            self.color_text = p.color.clone();
        } else {
            if self.object_name != p.name && self.shown.as_ref().map(|s| s.name.as_str()) != Some(p.name.as_str()) {
                self.object_name = p.name.clone();
            }
            sync_number(&mut self.pos_x, &p.position[0]);
            sync_number(&mut self.pos_y, &p.position[1]);
            sync_number(&mut self.pos_z, &p.position[2]);
            sync_number(&mut self.rot_x, &p.rotation[0]);
            sync_number(&mut self.rot_y, &p.rotation[1]);
            sync_number(&mut self.rot_z, &p.rotation[2]);
            sync_number(&mut self.scl_x, &p.scale[0]);
            sync_number(&mut self.scl_y, &p.scale[1]);
            sync_number(&mut self.scl_z, &p.scale[2]);
            if kubuno_paintsharp_vertex_core::math::parse_hex_color(&self.color_text) != kubuno_paintsharp_vertex_core::math::parse_hex_color(&p.color) {
                self.color_text = p.color.clone();
            }
        }
        self.color_hex = p.color.clone();
        self.roughness = p.roughness;
        self.metalness = p.metalness;
        self.opacity = p.opacity;
        self.roughness_text = Resources::prop_roughness().replace("{n}", &format!("{:.0}", p.roughness));
        self.metalness_text = Resources::prop_metalness().replace("{n}", &format!("{:.0}", p.metalness));
        self.opacity_text = Resources::prop_opacity().replace("{n}", &format!("{:.0}", p.opacity));
        self.flat = p.flat;
        self.object_visible = p.visible;
        self.object_locked = p.locked;
        self.shown = object;
    }

    fn emit(&mut self, key: &str, text: &str) {
        self.raise_property_edited(PropertyEditEventArgs { key: key.to_string(), text: text.to_string() });
    }

    fn by_user(source: ChangeSource) -> bool {
        source == ChangeSource::User
    }

    fn text_edit(&mut self, key: &str, e: &TextChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit(key, &e.new);
        }
    }

    fn number_edit(&mut self, key: &str, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit(key, &format!("{:.0}", e.new));
        }
    }
}

#[kubuno_desktop::views::event_handlers]
impl PropertiesPage {
    fn name_changed(&mut self, e: &TextChangedEventArgs) {
        self.text_edit("name", e);
    }
    fn pos_x_changed(&mut self, e: &TextChangedEventArgs) {
        self.text_edit("pos.x", e);
    }
    fn pos_y_changed(&mut self, e: &TextChangedEventArgs) {
        self.text_edit("pos.y", e);
    }
    fn pos_z_changed(&mut self, e: &TextChangedEventArgs) {
        self.text_edit("pos.z", e);
    }
    fn rot_x_changed(&mut self, e: &TextChangedEventArgs) {
        self.text_edit("rot.x", e);
    }
    fn rot_y_changed(&mut self, e: &TextChangedEventArgs) {
        self.text_edit("rot.y", e);
    }
    fn rot_z_changed(&mut self, e: &TextChangedEventArgs) {
        self.text_edit("rot.z", e);
    }
    fn scl_x_changed(&mut self, e: &TextChangedEventArgs) {
        self.text_edit("scl.x", e);
    }
    fn scl_y_changed(&mut self, e: &TextChangedEventArgs) {
        self.text_edit("scl.y", e);
    }
    fn scl_z_changed(&mut self, e: &TextChangedEventArgs) {
        self.text_edit("scl.z", e);
    }
    fn color_changed(&mut self, e: &TextChangedEventArgs) {
        self.text_edit("color", e);
    }
    fn color_text_changed(&mut self, e: &TextChangedEventArgs) {
        self.text_edit("color", e);
    }
    fn roughness_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number_edit("roughness", e);
    }
    fn metalness_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number_edit("metalness", e);
    }
    fn opacity_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number_edit("opacity", e);
    }
    fn flat_changed(&mut self, e: &CheckedChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("flat", if e.new { "true" } else { "false" });
        }
    }
    fn visible_changed(&mut self, e: &CheckedChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("visible", if e.new { "true" } else { "false" });
        }
    }
    fn locked_changed(&mut self, e: &CheckedChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("locked", if e.new { "true" } else { "false" });
        }
    }
}
