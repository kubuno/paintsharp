//! The Windows user interface of desktop/common's app ([`UiHost`]): the splash screen, then
//! `Application::run(FontEditorWindow)`.

use kubuno_desktop::View;
use kubuno_paintsharp_fonteditor_common::app::Options;
use kubuno_paintsharp_fonteditor_common::platform::UiHost;

use crate::FontEditorWindow;

/// The Win32 window painted with Direct2D.
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsUi;

impl UiHost for WindowsUi {
    fn run(&self, options: &Options) -> i32 {
        match run_window(options.clone()) {
            Ok(()) => 0,
            Err(e) => {
                kubuno_desktop::tracing::error!("[fonteditor] {e:?}");
                1
            }
        }
    }
}

fn run_window(options: Options) -> kubuno_desktop::Result {
    kubuno_desktop::ui::diagnostics::set_display_name("Kubuno FontEditor");
    if let Some(culture) = &options.culture {
        kubuno_desktop::resources::set_culture(culture);
    }
    // Paintsharp is dark only: there is no light theme for its editors.
    kubuno_desktop::Application::set_theme(kubuno_desktop::ui::Theme::dark());
    let splash = kubuno_desktop::SplashScreen::new()
        .artwork(kubuno_desktop::Artwork::Kubuno)
        .product("Kubuno FontEditor")
        .version(env!("CARGO_PKG_VERSION"))
        .license(env!("CARGO_PKG_LICENSE"))
        .show();
    splash.step("Preparing the window...", 0.5);
    // The `.kbres` set registers on its first accessor call: read the title before the view is built.
    let _ = crate::Resources::app_title();
    let window = FontEditorWindow::new(options);
    splash.close_when(window.form());
    kubuno_desktop::Application::run(window)
}
