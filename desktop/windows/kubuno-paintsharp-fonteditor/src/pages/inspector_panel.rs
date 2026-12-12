//! Code-behind of the user control `InspectorPanel` (`inspector_panel.kbcontrol`): the open glyph's advance and
//! side bearings, and the font's names and metrics. The window gives the panel the values
//! ([`InspectorPanel::show`]); what the user types leaves as ONE event, `Edited` ([`InspectorEditEventArgs`]).
//! A value written by the window (`ChangeSource::Binding`) never comes back as an edit.

use kubuno_desktop::views::events::ChangeSource;
use kubuno_desktop::views::prelude::*;

/// What the panel shows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InspectorValues {
    /// The open glyph's label (`A  U+0041`), empty when none is open.
    pub glyph_label: String,
    pub has_glyph: bool,
    pub has_outline: bool,
    pub advance: f64,
    pub lsb: f64,
    pub rsb: f64,
    pub family: String,
    pub style_name: String,
    pub upem: f64,
    pub ascender: f64,
    pub descender: f64,
    pub cap_height: f64,
    pub x_height: f64,
}

/// An edit of the panel: the field (`advance`, `lsb`, `rsb`, `family`, `style`, `upem`, `ascender`, `descender`,
/// `cap`, `xheight`) and its new value (a number, or the text for the names).
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct InspectorEditEventArgs {
    pub field: String,
    pub number: f64,
    pub text: String,
}

/// The Properties panel (see the module doc).
#[derive(UserControl)]
#[user_control(view = "inspector_panel.kbcontrol")]
#[category("FontEditor")]
#[default_event("Edited")]
pub struct InspectorPanel {
    base: UserControlCore,
    /// Occurs when the user changes a field.
    #[event]
    #[category("Action")]
    pub edited: Event<InspectorEditEventArgs>,
    #[property(bindable)]
    #[browsable(false)]
    pub glyph_label: String,
    #[property(bindable)]
    #[browsable(false)]
    pub has_glyph: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub has_outline: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub advance: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub lsb: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub rsb: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub family: String,
    #[property(bindable)]
    #[browsable(false)]
    pub style_name: String,
    #[property(bindable)]
    #[browsable(false)]
    pub upem: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub ascender: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub descender: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub cap_height: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub x_height: f32,
    shown: InspectorValues,
}

impl Default for InspectorPanel {
    fn default() -> Self {
        Self {
            base: UserControlCore::default(),
            edited: Event::default(),
            glyph_label: String::new(),
            has_glyph: false,
            has_outline: false,
            advance: 0.0,
            lsb: 0.0,
            rsb: 0.0,
            family: String::new(),
            style_name: String::new(),
            upem: 1000.0,
            ascender: 800.0,
            descender: -200.0,
            cap_height: 700.0,
            x_height: 500.0,
            shown: InspectorValues::default(),
        }
    }
}

impl InspectorPanel {
    /// Shows `v` (a no-op when nothing changed, so a field being typed in is not rewritten).
    pub fn show(&mut self, v: InspectorValues) {
        if self.shown == v {
            return;
        }
        self.glyph_label = v.glyph_label.clone();
        self.has_glyph = v.has_glyph;
        self.has_outline = v.has_outline;
        self.advance = v.advance as f32;
        self.lsb = v.lsb as f32;
        self.rsb = v.rsb as f32;
        // A name the user is typing is not replaced by an identical value.
        if self.family != v.family {
            self.family = v.family.clone();
        }
        if self.style_name != v.style_name {
            self.style_name = v.style_name.clone();
        }
        self.upem = v.upem as f32;
        self.ascender = v.ascender as f32;
        self.descender = v.descender as f32;
        self.cap_height = v.cap_height as f32;
        self.x_height = v.x_height as f32;
        self.shown = v;
    }

    fn number(&mut self, field: &str, e: &NumericValueChangedEventArgs) {
        if e.source == ChangeSource::User {
            self.raise_edited(InspectorEditEventArgs { field: field.into(), number: e.new as f64, text: String::new() });
        }
    }

    fn text(&mut self, field: &str, e: &TextChangedEventArgs) {
        if e.source == ChangeSource::User {
            self.raise_edited(InspectorEditEventArgs { field: field.into(), number: 0.0, text: e.new.clone() });
        }
    }
}

#[kubuno_desktop::views::event_handlers]
impl InspectorPanel {
    fn advance_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("advance", e);
    }
    fn lsb_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("lsb", e);
    }
    fn rsb_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("rsb", e);
    }
    fn family_changed(&mut self, e: &TextChangedEventArgs) {
        self.text("family", e);
    }
    fn style_changed(&mut self, e: &TextChangedEventArgs) {
        self.text("style", e);
    }
    fn upem_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("upem", e);
    }
    fn ascender_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("ascender", e);
    }
    fn descender_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("descender", e);
    }
    fn cap_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("cap", e);
    }
    fn xheight_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("xheight", e);
    }
}
