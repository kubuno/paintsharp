//! Code-behind of the user control `PreviewPanel` (`preview_panel.kbcontrol`): the sample text and the size of
//! the text preview. Every change leaves as `Changed`, with the text and the size, for the window to hand to the
//! preview canvas.

use kubuno_desktop::views::events::ChangeSource;
use kubuno_desktop::views::prelude::*;

use crate::Resources;

/// The sample and the size.
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct PreviewEventArgs {
    pub text: String,
    pub size: f64,
}

/// The sample text of a new preview (the web's default).
pub const DEFAULT_SAMPLE: &str = "Hamburgefonstiv 0123456789";

/// The Preview panel's controls (see the module doc).
#[derive(UserControl)]
#[user_control(view = "preview_panel.kbcontrol")]
#[category("FontEditor")]
#[default_event("Changed")]
pub struct PreviewPanel {
    base: UserControlCore,
    /// Occurs when the sample or the size changed.
    #[event]
    #[category("Action")]
    pub changed: Event<PreviewEventArgs>,
    #[property(bindable)]
    #[browsable(false)]
    pub sample: String,
    #[property(bindable)]
    #[browsable(false)]
    pub preview_size: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub size_text: String,
}

impl Default for PreviewPanel {
    fn default() -> Self {
        Self { base: UserControlCore::default(), changed: Event::default(), sample: DEFAULT_SAMPLE.into(), preview_size: 48.0, size_text: Resources::prev_size_text().replace("{n}", "48") }
    }
}

impl PreviewPanel {
    /// The current sample and size.
    pub fn values(&self) -> PreviewEventArgs {
        PreviewEventArgs { text: self.sample.clone(), size: f64::from(self.preview_size) }
    }
}

#[kubuno_desktop::views::event_handlers]
impl PreviewPanel {
    fn sample_changed(&mut self, e: &TextChangedEventArgs) {
        if e.source == ChangeSource::User {
            let v = self.values();
            self.raise_changed(PreviewEventArgs { text: e.new.clone(), ..v });
        }
    }

    fn size_changed(&mut self, e: &NumericValueChangedEventArgs) {
        if e.source == ChangeSource::User {
            let size = (e.new as f64).round();
            self.size_text = Resources::prev_size_text().replace("{n}", &size.to_string());
            let v = self.values();
            self.raise_changed(PreviewEventArgs { size, ..v });
        }
    }
}
