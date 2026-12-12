//! Code-behind of the user control `PropertiesPanel` (`properties_panel.kbcontrol`): the properties of the
//! selection (the web editor's right panel).
//!
//! The window hands the panel what the engine reports of the selection
//! ([`PropertiesPanel::set_state`], a `kubuno_paintsharp_apex_core::inspect::Inspect`); what the user changes
//! leaves as ONE event, `PropertyEdited` ([`PropertyEditEventArgs`]: what, value), which the window turns into
//! the editor's command ([`PropertyEdit::of`]). A value written by the window (`ChangeSource::Binding`) never
//! comes back as an edit.

use kubuno_desktop::views::events::ChangeSource;
use kubuno_desktop::views::prelude::*;
use kubuno_desktop::{Row, Rows, Value as BValue};
use kubuno_paintsharp_apex_core::inspect::Inspect;

use crate::Resources;

/// An edit of the panel: `what` names the property, `value` is its text (a number, a colour, `true`).
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct PropertyEditEventArgs {
    pub what: String,
    pub value: String,
}

/// The editor command an edit stands for (pure: unit-tested).
#[derive(Debug, Clone, PartialEq)]
pub enum PropertyEdit {
    X(f64),
    Y(f64),
    Width(f64),
    Height(f64),
    Rotation(f64),
    Radius(f64),
    /// A fill colour, or `None` to remove the fill.
    Fill(Option<String>),
    FillOpacity(f64),
    /// A stroke colour, or `None` to remove the stroke.
    Stroke(Option<String>),
    StrokeWidth(f64),
    StrokeOpacity(f64),
    Cap(String),
    Join(String),
    Dashed(bool),
    Opacity(f64),
    Text(String),
    FontSize(f64),
    Bold(bool),
    Italic(bool),
    TextAlign(String),
    Align(String),
    Group,
    Ungroup,
    Delete,
}

impl PropertyEdit {
    /// The command of an edit, `None` for an edit that is not understood.
    pub fn of(e: &PropertyEditEventArgs) -> Option<PropertyEdit> {
        let n = || e.value.parse::<f64>().ok().filter(|v| v.is_finite());
        let b = || e.value == "true";
        let s = || e.value.clone();
        Some(match e.what.as_str() {
            "x" => PropertyEdit::X(n()?),
            "y" => PropertyEdit::Y(n()?),
            "w" => PropertyEdit::Width(n()?),
            "h" => PropertyEdit::Height(n()?),
            "rotation" => PropertyEdit::Rotation(n()?),
            "radius" => PropertyEdit::Radius(n()?),
            "fill" => PropertyEdit::Fill(Some(s())),
            "fill_none" => PropertyEdit::Fill(None),
            "fill_opacity" => PropertyEdit::FillOpacity(n()?),
            "stroke" => PropertyEdit::Stroke(Some(s())),
            "stroke_none" => PropertyEdit::Stroke(None),
            "stroke_width" => PropertyEdit::StrokeWidth(n()?),
            "stroke_opacity" => PropertyEdit::StrokeOpacity(n()?),
            "cap" => PropertyEdit::Cap(s()),
            "join" => PropertyEdit::Join(s()),
            "dashed" => PropertyEdit::Dashed(b()),
            "opacity" => PropertyEdit::Opacity(n()?),
            "text" => PropertyEdit::Text(s()),
            "font_size" => PropertyEdit::FontSize(n()?),
            "bold" => PropertyEdit::Bold(b()),
            "italic" => PropertyEdit::Italic(b()),
            "text_align" => PropertyEdit::TextAlign(s()),
            "align" => PropertyEdit::Align(s()),
            "group" => PropertyEdit::Group,
            "ungroup" => PropertyEdit::Ungroup,
            "delete" => PropertyEdit::Delete,
            _ => return None,
        })
    }
}

/// The rows of a list of options: `(value, label)`.
fn options(items: &[(&str, &str)]) -> Rows {
    Rows::from(items.iter().map(|(v, l)| Row::new().with("Value", BValue::Str((*v).into())).with("Label", BValue::Str((*l).into()))).collect::<Vec<_>>())
}

/// A number as the fields show it (`f32`).
fn f(v: f64) -> f32 {
    v as f32
}

/// The properties panel (see the module doc).
#[derive(UserControl)]
#[user_control(view = "properties_panel.kbcontrol")]
#[category("Apex")]
#[default_event("PropertyEdited")]
pub struct PropertiesPanel {
    base: UserControlCore,
    /// Occurs when the user changes a property of the selection.
    #[event]
    #[category("Action")]
    pub property_edited: Event<PropertyEditEventArgs>,
    #[property(bindable)]
    #[browsable(false)]
    pub show_hint: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub show_props: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub pos_x: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub pos_y: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub pos_w: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub pos_h: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub rotation: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub can_rotate: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub is_rect: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub radius: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub has_fill: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub fill_color: String,
    #[property(bindable)]
    #[browsable(false)]
    pub fill_opacity: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub has_stroke: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub stroke_color: String,
    #[property(bindable)]
    #[browsable(false)]
    pub stroke_width: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub stroke_opacity: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub cap: String,
    #[property(bindable)]
    #[browsable(false)]
    pub join: String,
    #[property(bindable)]
    #[browsable(false)]
    pub dashed: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub opacity: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub opacity_text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub is_text: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub font_size: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub bold: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub italic: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub text_align: String,
    #[property(bindable)]
    #[browsable(false)]
    pub can_group: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub can_ungroup: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub caps: Rows,
    #[property(bindable)]
    #[browsable(false)]
    pub joins: Rows,
    #[property(bindable)]
    #[browsable(false)]
    pub aligns: Rows,
    state: Option<Inspect>,
}

impl Default for PropertiesPanel {
    fn default() -> Self {
        Self {
            base: UserControlCore::default(),
            property_edited: Event::default(),
            show_hint: true,
            show_props: false,
            pos_x: 0.0,
            pos_y: 0.0,
            pos_w: 0.0,
            pos_h: 0.0,
            rotation: 0.0,
            can_rotate: false,
            is_rect: false,
            radius: 0.0,
            has_fill: true,
            fill_color: "#4a90d9".into(),
            fill_opacity: 100.0,
            has_stroke: true,
            stroke_color: "#1a1a1a".into(),
            stroke_width: 2.0,
            stroke_opacity: 100.0,
            cap: "butt".into(),
            join: "miter".into(),
            dashed: false,
            opacity: 100.0,
            opacity_text: Resources::props_opacity().replace("{value}", "100"),
            is_text: false,
            text: String::new(),
            font_size: 32.0,
            bold: false,
            italic: false,
            text_align: "left".into(),
            can_group: false,
            can_ungroup: false,
            caps: options(&[("butt", Resources::cap_butt()), ("round", Resources::cap_round()), ("square", Resources::cap_square())]),
            joins: options(&[("miter", Resources::join_miter()), ("round", Resources::join_round()), ("bevel", Resources::join_bevel())]),
            aligns: options(&[("left", Resources::text_left()), ("center", Resources::text_center()), ("right", Resources::text_right())]),
            state: None,
        }
    }
}

impl PropertiesPanel {
    /// Shows the selection's properties (`None` = nothing selected); called by the window after every change.
    pub fn set_state(&mut self, state: Option<Inspect>) {
        if self.state == state {
            return;
        }
        self.state = state.clone();
        self.show_hint = state.is_none();
        self.show_props = state.is_some();
        let Some(i) = state else { return };
        self.pos_x = f(i.x);
        self.pos_y = f(i.y);
        self.pos_w = f(i.w);
        self.pos_h = f(i.h);
        self.rotation = f(i.rotation);
        self.can_rotate = i.can_rotate;
        self.is_rect = i.is_rect;
        self.radius = f(i.radius);
        self.has_fill = i.has_fill;
        self.fill_color = i.fill_color;
        self.fill_opacity = f(i.fill_opacity);
        self.has_stroke = i.has_stroke;
        self.stroke_color = i.stroke_color;
        self.stroke_width = f(i.stroke_width);
        self.stroke_opacity = f(i.stroke_opacity);
        self.cap = i.cap;
        self.join = i.join;
        self.dashed = i.dashed;
        self.opacity = f(i.opacity);
        self.opacity_text = Resources::props_opacity().replace("{value}", &format!("{}", i.opacity.round()));
        self.is_text = i.is_text;
        self.text = i.text;
        self.font_size = f(i.font_size);
        self.bold = i.bold;
        self.italic = i.italic;
        self.text_align = i.text_align;
        self.can_group = i.can_group;
        self.can_ungroup = i.can_ungroup;
    }

    fn emit(&mut self, what: &str, value: impl ToString) {
        self.raise_property_edited(PropertyEditEventArgs { what: what.into(), value: value.to_string() });
    }

    fn by_user(source: ChangeSource) -> bool {
        source == ChangeSource::User
    }

    /// A number from a field, as its text writes it (`2.3`, not `2.299999952316284`: the field holds an `f32`).
    fn number(v: f32) -> String {
        format!("{v}")
    }
}

#[kubuno_desktop::views::event_handlers]
impl PropertiesPanel {
    fn pos_x_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("x", Self::number(e.new));
        }
    }
    fn pos_y_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("y", Self::number(e.new));
        }
    }
    fn pos_w_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("w", Self::number(e.new));
        }
    }
    fn pos_h_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("h", Self::number(e.new));
        }
    }
    fn rotation_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("rotation", Self::number(e.new));
        }
    }
    fn radius_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("radius", Self::number(e.new));
        }
    }
    fn fill_enabled_changed(&mut self, e: &CheckedChangedEventArgs) {
        if Self::by_user(e.source) {
            if e.new {
                let c = self.fill_color.clone();
                self.emit("fill", c);
            } else {
                self.emit("fill_none", "");
            }
        }
    }
    fn fill_color_changed(&mut self, e: &TextChangedEventArgs) {
        if Self::by_user(e.source) && !e.new.is_empty() {
            self.emit("fill", &e.new);
        }
    }
    fn fill_opacity_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("fill_opacity", Self::number(e.new));
        }
    }
    fn stroke_enabled_changed(&mut self, e: &CheckedChangedEventArgs) {
        if Self::by_user(e.source) {
            if e.new {
                let c = self.stroke_color.clone();
                self.emit("stroke", c);
            } else {
                self.emit("stroke_none", "");
            }
        }
    }
    fn stroke_color_changed(&mut self, e: &TextChangedEventArgs) {
        if Self::by_user(e.source) && !e.new.is_empty() {
            self.emit("stroke", &e.new);
        }
    }
    fn stroke_width_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("stroke_width", Self::number(e.new));
        }
    }
    fn stroke_opacity_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("stroke_opacity", Self::number(e.new));
        }
    }
    fn cap_changed(&mut self, e: &TextChangedEventArgs) {
        if Self::by_user(e.source) && !e.new.is_empty() {
            self.emit("cap", &e.new);
        }
    }
    fn join_changed(&mut self, e: &TextChangedEventArgs) {
        if Self::by_user(e.source) && !e.new.is_empty() {
            self.emit("join", &e.new);
        }
    }
    fn dashed_changed(&mut self, e: &CheckedChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("dashed", e.new);
        }
    }
    fn opacity_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("opacity", Self::number(e.new.round()));
        }
    }
    fn text_changed(&mut self, e: &TextChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("text", &e.new);
        }
    }
    fn font_size_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("font_size", Self::number(e.new));
        }
    }
    fn bold_changed(&mut self, e: &CheckedChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("bold", e.new);
        }
    }
    fn italic_changed(&mut self, e: &CheckedChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("italic", e.new);
        }
    }
    fn text_align_changed(&mut self, e: &TextChangedEventArgs) {
        if Self::by_user(e.source) && !e.new.is_empty() {
            self.emit("text_align", &e.new);
        }
    }
    fn align_left_click(&mut self) {
        self.emit("align", "left");
    }
    fn align_hcenter_click(&mut self) {
        self.emit("align", "hcenter");
    }
    fn align_right_click(&mut self) {
        self.emit("align", "right");
    }
    fn align_top_click(&mut self) {
        self.emit("align", "top");
    }
    fn align_vcenter_click(&mut self) {
        self.emit("align", "vcenter");
    }
    fn align_bottom_click(&mut self) {
        self.emit("align", "bottom");
    }
    fn group_click(&mut self) {
        self.emit("group", "");
    }
    fn ungroup_click(&mut self) {
        self.emit("ungroup", "");
    }
    fn delete_click(&mut self) {
        self.emit("delete", "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(what: &str, value: &str) -> Option<PropertyEdit> {
        PropertyEdit::of(&PropertyEditEventArgs { what: what.into(), value: value.into() })
    }

    #[test]
    fn edits_become_editor_commands() {
        assert_eq!(edit("x", "12.5"), Some(PropertyEdit::X(12.5)));
        assert_eq!(edit("fill", "#ff0000"), Some(PropertyEdit::Fill(Some("#ff0000".into()))));
        assert_eq!(edit("fill_none", ""), Some(PropertyEdit::Fill(None)));
        assert_eq!(edit("dashed", "true"), Some(PropertyEdit::Dashed(true)));
        assert_eq!(edit("align", "hcenter"), Some(PropertyEdit::Align("hcenter".into())));
        assert_eq!(edit("x", "nan"), None, "a number that is not finite is refused");
        assert_eq!(edit("x", "abc"), None);
        assert_eq!(edit("what", "1"), None);
    }
}
