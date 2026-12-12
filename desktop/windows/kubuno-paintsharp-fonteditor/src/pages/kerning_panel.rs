//! Code-behind of the user control `KerningPanel` (`kerning_panel.kbcontrol`): the kerning pairs of the font and
//! the form that adds, changes or deletes one. The window gives the panel the pairs
//! ([`KerningPanel::show`]); the user's actions leave as `Action` ([`KerningActionEventArgs`]).

use kubuno_desktop::views::events::ChangeSource;
use kubuno_desktop::views::prelude::*;
use kubuno_desktop::{Row, Rows, Value as BValue};

use crate::Resources;

/// What the user asked for: `set` (add or change the pair `left` / `right` to `value`), `delete` (the pair
/// `index`) or `select` (the pair `index` was chosen: its values go to the form).
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct KerningActionEventArgs {
    pub action: String,
    pub index: i32,
    pub left: String,
    pub right: String,
    pub value: f64,
}

/// The Kerning panel (see the module doc).
#[derive(UserControl)]
#[user_control(view = "kerning_panel.kbcontrol")]
#[category("FontEditor")]
#[default_event("Action")]
pub struct KerningPanel {
    base: UserControlCore,
    /// Occurs when the user adds, changes, deletes or selects a pair.
    #[event]
    #[category("Action")]
    pub action: Event<KerningActionEventArgs>,
    #[property(bindable)]
    #[browsable(false)]
    pub pairs: Rows,
    #[property(bindable)]
    #[browsable(false)]
    pub pair_index: f64,
    #[property(bindable)]
    #[browsable(false)]
    pub left_text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub right_text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub pair_value: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub can_set: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub has_selection: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub count_text: String,
}

impl Default for KerningPanel {
    fn default() -> Self {
        Self {
            base: UserControlCore::default(),
            action: Event::default(),
            pairs: Rows::default(),
            pair_index: -1.0,
            left_text: String::new(),
            right_text: String::new(),
            pair_value: -20.0,
            can_set: false,
            has_selection: false,
            count_text: Resources::kern_count().replace("{n}", "0"),
        }
    }
}

impl KerningPanel {
    /// Shows the pairs, as `(left character, right character, value)`.
    pub fn show(&mut self, pairs: &[(String, String, f64)]) {
        self.pairs = Rows::from(
            pairs
                .iter()
                .map(|(l, r, v)| Row::new().with("Text", BValue::Str(format!("{l}  {r}    {}", *v as i64))))
                .collect::<Vec<_>>(),
        );
        self.count_text = Resources::kern_count().replace("{n}", &pairs.len().to_string());
        if self.pair_index >= pairs.len() as f64 {
            self.pair_index = -1.0;
        }
        self.has_selection = self.pair_index >= 0.0;
    }

    /// Fills the form with a pair (the one just selected).
    pub fn set_form(&mut self, left: &str, right: &str, value: f64) {
        self.left_text = left.to_string();
        self.right_text = right.to_string();
        self.pair_value = value as f32;
        self.can_set = true;
    }

    fn update_can_set(&mut self) {
        self.can_set = self.left_text.chars().count() == 1 && self.right_text.chars().count() == 1;
    }
}

#[kubuno_desktop::views::event_handlers]
impl KerningPanel {
    fn left_changed(&mut self, e: &TextChangedEventArgs) {
        if e.source == ChangeSource::User {
            self.left_text = e.new.chars().take(1).collect();
            self.update_can_set();
        }
    }

    fn right_changed(&mut self, e: &TextChangedEventArgs) {
        if e.source == ChangeSource::User {
            self.right_text = e.new.chars().take(1).collect();
            self.update_can_set();
        }
    }

    fn value_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if e.source == ChangeSource::User {
            self.pair_value = e.new;
        }
    }

    fn set_click(&mut self) {
        let a = KerningActionEventArgs { action: "set".into(), index: self.pair_index as i32, left: self.left_text.clone(), right: self.right_text.clone(), value: f64::from(self.pair_value) };
        self.raise_action(a);
    }

    fn delete_click(&mut self) {
        let a = KerningActionEventArgs { action: "delete".into(), index: self.pair_index as i32, ..Default::default() };
        self.raise_action(a);
        self.pair_index = -1.0;
        self.has_selection = false;
    }

    fn pair_selected(&mut self, _e: &SelectionChangedEventArgs) {
        self.has_selection = self.pair_index >= 0.0;
        let a = KerningActionEventArgs { action: "select".into(), index: self.pair_index as i32, ..Default::default() };
        self.raise_action(a);
    }
}
