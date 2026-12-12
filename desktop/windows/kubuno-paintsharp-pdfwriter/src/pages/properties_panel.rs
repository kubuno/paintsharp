//! Code-behind of the user control `PropertiesPanel` (`properties_panel.kbcontrol`): the Properties panel of the web
//! editor. The window hands it the selection ([`PropertiesPanel::set_selection`]); what the user changes leaves as ONE
//! event, `PropEdited` ([`PropEditEventArgs`]), which the window applies to the document. A value written by the window
//! (`ChangeSource::Binding`) never comes back as an edit.

use kubuno_desktop::views::events::ChangeSource;
use kubuno_desktop::views::prelude::*;
use kubuno_paintsharp_pdfwriter_core::{Annotation, Kind};
use serde_json::Value;

use crate::Resources;

/// One edit of the panel: the annotation field (or a pseudo field: `geom:x`, `order`, `delete`) and its JSON value.
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct PropEditEventArgs {
    pub key: String,
    pub value: String,
}

impl PropEditEventArgs {
    pub fn new(key: &str, value: Value) -> Self {
        Self { key: key.into(), value: value.to_string() }
    }

    /// The value, decoded.
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.value).unwrap_or(Value::Null)
    }
}

/// The colour field an annotation of `kind` is coloured with, and whether it has a stroke width and a fill.
pub fn style_fields(kind: Kind) -> (Option<&'static str>, bool, bool) {
    match kind {
        Kind::Rect | Kind::Ellipse => (Some("strokeColor"), true, true),
        Kind::Line | Kind::Arrow => (Some("strokeColor"), true, false),
        Kind::Freehand => (Some("color"), true, false),
        Kind::Text | Kind::Highlight | Kind::Underline | Kind::Strikethrough | Kind::StickyNote | Kind::Stamp | Kind::Signature => (Some("color"), false, false),
        _ => (None, false, false),
    }
}

/// The `#rrggbb` a colour field shows: `none` / unparsable values show white.
fn swatch(value: &str, fallback: &str) -> String {
    match kubuno_paintsharp_pdfwriter_core::Rgba::parse(value) {
        Some(c) if c.a > 0.0 => c.to_hex(),
        _ => fallback.to_string(),
    }
}

/// The Properties panel (see the module doc).
#[derive(UserControl)]
#[user_control(view = "properties_panel.kbcontrol")]
#[category("PdfWriter")]
#[default_event("PropEdited")]
pub struct PropertiesPanel {
    base: UserControlCore,
    /// Occurs when the user changes a property of the selection.
    #[event]
    #[category("Action")]
    pub prop_edited: Event<PropEditEventArgs>,
    #[property(bindable)]
    #[browsable(false)]
    pub show_hint: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub hint_text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub show_props: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub kind_text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub show_color: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub show_stroke: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub show_fill: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub show_text: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub show_size: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub color: String,
    #[property(bindable)]
    #[browsable(false)]
    pub fill_color: String,
    #[property(bindable)]
    #[browsable(false)]
    pub stroke_width: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub opacity: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub opacity_text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub content: String,
    #[property(bindable)]
    #[browsable(false)]
    pub font_family: String,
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
    /// The annotation shown, to skip a refresh that would change nothing.
    shown: Option<Value>,
    /// The kind of the annotation shown (the fields an edit of the colour goes to).
    kind: Option<Kind>,
}

impl Default for PropertiesPanel {
    fn default() -> Self {
        Self {
            base: UserControlCore::default(),
            prop_edited: Event::default(),
            show_hint: true,
            hint_text: Resources::props_hint().to_string(),
            show_props: false,
            kind_text: String::new(),
            show_color: false,
            show_stroke: false,
            show_fill: false,
            show_text: false,
            show_size: true,
            color: "#000000".into(),
            fill_color: "#ffffff".into(),
            stroke_width: 2.0,
            opacity: 100.0,
            opacity_text: Resources::props_opacity().replace("{value}", "100"),
            content: String::new(),
            font_family: "Helvetica".into(),
            font_size: 14.0,
            bold: false,
            italic: false,
            pos_x: 0.0,
            pos_y: 0.0,
            pos_w: 0.0,
            pos_h: 0.0,
            rotation: 0.0,
            shown: None,
            kind: None,
        }
    }
}

/// The localized name of a kind.
pub fn kind_label(kind: Kind) -> String {
    match kind {
        Kind::Text => Resources::kind_text(),
        Kind::Highlight => Resources::kind_highlight(),
        Kind::Underline => Resources::kind_underline(),
        Kind::Strikethrough => Resources::kind_strikethrough(),
        Kind::StickyNote => Resources::kind_sticky(),
        Kind::Freehand => Resources::kind_freehand(),
        Kind::Rect => Resources::kind_rect(),
        Kind::Ellipse => Resources::kind_ellipse(),
        Kind::Line => Resources::kind_line(),
        Kind::Arrow => Resources::kind_arrow(),
        Kind::Stamp => Resources::kind_stamp(),
        Kind::Signature => Resources::kind_signature(),
        _ => Resources::kind_other(),
    }
    .to_string()
}

impl PropertiesPanel {
    /// Shows `selection`: one annotation (its properties), several (a count hint) or none (the hint).
    pub fn set_selection(&mut self, selection: &[Annotation]) {
        match selection {
            [] => self.show_hint_text(Resources::props_hint().to_string()),
            [a] => {
                let v = a.to_value();
                if self.shown.as_ref() == Some(&v) {
                    return;
                }
                self.shown = Some(v);
                self.show_one(a);
            }
            many => self.show_hint_text(Resources::props_many().replace("{n}", &many.len().to_string())),
        }
    }

    fn show_hint_text(&mut self, text: String) {
        self.shown = None;
        self.kind = None;
        self.hint_text = text;
        self.show_hint = true;
        self.show_props = false;
    }

    fn show_one(&mut self, a: &Annotation) {
        let kind = a.kind();
        self.kind = Some(kind);
        let (color_field, stroke, fill) = style_fields(kind);
        self.show_hint = false;
        self.show_props = true;
        self.kind_text = kind_label(kind);
        self.show_color = color_field.is_some();
        self.show_stroke = stroke;
        self.show_fill = fill;
        self.show_text = kind == Kind::Text;
        self.show_size = !kind.is_segment();
        if let Some(f) = color_field {
            self.color = swatch(a.string(f).unwrap_or(""), "#000000");
        }
        self.fill_color = swatch(a.string("fillColor").unwrap_or(""), "#ffffff");
        self.stroke_width = a.num_or("strokeWidth", 2.0) as f32;
        let opacity = (a.num_or("opacity", 1.0) * 100.0).round();
        self.opacity = opacity as f32;
        self.opacity_text = Resources::props_opacity().replace("{value}", &opacity.to_string());
        self.content = a.string("content").unwrap_or("").to_string();
        self.font_family = a.string("fontFamily").unwrap_or("Helvetica").to_string();
        self.font_size = a.num_or("fontSize", 14.0) as f32;
        self.bold = a.flag("bold");
        self.italic = a.flag("italic");
        let b = a.bbox();
        self.pos_x = b.x.round() as f32;
        self.pos_y = b.y.round() as f32;
        self.pos_w = b.w.round() as f32;
        self.pos_h = b.h.round() as f32;
        self.rotation = a.rotation().round() as f32;
    }

    fn emit(&mut self, key: &str, value: Value) {
        self.raise_prop_edited(PropEditEventArgs::new(key, value));
    }

    fn by_user(source: ChangeSource) -> bool {
        source == ChangeSource::User
    }

    fn color_key(&self) -> &'static str {
        self.kind.and_then(|k| style_fields(k).0).unwrap_or("color")
    }
}

#[kubuno_desktop::views::event_handlers]
impl PropertiesPanel {
    fn color_changed(&mut self, e: &TextChangedEventArgs) {
        if Self::by_user(e.source) && !e.new.is_empty() {
            let key = self.color_key();
            self.emit(key, Value::String(e.new.clone()));
        }
    }

    fn fill_changed(&mut self, e: &TextChangedEventArgs) {
        if Self::by_user(e.source) && !e.new.is_empty() {
            self.emit("fillColor", Value::String(e.new.clone()));
        }
    }

    fn no_fill_click(&mut self) {
        self.emit("fillColor", Value::String("none".into()));
    }

    fn stroke_width_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("strokeWidth", Value::from(e.new as f64));
        }
    }

    fn opacity_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("opacity", Value::from((e.new.round() / 100.0) as f64));
        }
    }

    fn content_changed(&mut self, e: &TextChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("content", Value::String(e.new.clone()));
        }
    }

    fn font_family_changed(&mut self, e: &TextChangedEventArgs) {
        if Self::by_user(e.source) && !e.new.is_empty() {
            self.emit("fontFamily", Value::String(e.new.clone()));
        }
    }

    fn font_size_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("fontSize", Value::from(e.new.round() as f64));
        }
    }

    fn bold_changed(&mut self, e: &CheckedChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("bold", Value::Bool(e.new));
        }
    }

    fn italic_changed(&mut self, e: &CheckedChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("italic", Value::Bool(e.new));
        }
    }

    fn pos_x_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("geom:x", Value::from(e.new as f64));
        }
    }

    fn pos_y_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("geom:y", Value::from(e.new as f64));
        }
    }

    fn pos_w_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("geom:w", Value::from(e.new as f64));
        }
    }

    fn pos_h_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("geom:h", Value::from(e.new as f64));
        }
    }

    fn rotation_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("geom:rotation", Value::from(e.new as f64));
        }
    }

    fn front_click(&mut self) {
        self.emit("order", Value::String("front".into()));
    }

    fn back_click(&mut self) {
        self.emit("order", Value::String("back".into()));
    }

    fn delete_click(&mut self) {
        self.emit("delete", Value::Null);
    }
}
