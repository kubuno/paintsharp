//! The windowed user interface of desktop/common's app ([`UiHost`]): the splash screen (Windows only), then
//! `Application::run(LayerWindow)`.

#[cfg(windows)]
use kubuno_desktop::View;
use kubuno_paintsharp_layer_common::app::Options;
use kubuno_paintsharp_layer_common::platform::UiHost;

use crate::LayerWindow;

/// The Layer window, on every operating system: the Win32 window painted with Direct2D on Windows, the
/// framework's platform host and CPU renderer elsewhere.
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowUi;

impl UiHost for WindowUi {
    fn run(&self, options: &Options) -> i32 {
        match run_window(options.clone()) {
            Ok(()) => 0,
            Err(e) => {
                kubuno_desktop::tracing::error!("[layer] {e:?}");
                1
            }
        }
    }
}

fn run_window(options: Options) -> kubuno_desktop::Result {
    kubuno_desktop::ui::diagnostics::set_display_name("Kubuno Layer");
    if let Some(culture) = &options.culture {
        kubuno_desktop::resources::set_culture(culture);
    }
    // Paintsharp is dark only: there is no light theme for its editors.
    kubuno_desktop::Application::set_theme(kubuno_desktop::ui::Theme::dark());
    // The framework's splash window exists on Windows only: elsewhere the app goes straight to its window.
    #[cfg(windows)]
    let splash = kubuno_desktop::SplashScreen::new()
        .artwork(kubuno_desktop::Artwork::Kubuno)
        .product("Kubuno Layer")
        .version(env!("CARGO_PKG_VERSION"))
        .license(env!("CARGO_PKG_LICENSE"))
        .show();
    #[cfg(windows)]
    splash.step("Preparing the window...", 0.5);
    // The `.kbres` set registers on its first accessor call: read the title before the view is built, else the
    // title bar of the portable window shows the executable's name.
    let _ = crate::Resources::app_title();
    let window = LayerWindow::new(options);
    #[cfg(windows)]
    splash.close_when(window.form());
    kubuno_desktop::Application::run(window)
}
