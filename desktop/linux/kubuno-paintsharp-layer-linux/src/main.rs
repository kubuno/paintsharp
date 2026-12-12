//! Kubuno Layer for Linux: the app of desktop/common with the real Layer window
//! (`kubuno-paintsharp-layer-ui`, run by the framework's portable host: its own title bar, the CPU renderer, the
//! X11 or Wayland backend). `--text` keeps the text user interface (the account's documents as text), which is also what
//! the app shows when no display server is reachable.
//!
//! `kubuno-paintsharp-layer [--dark] [--culture fr|en] [--text] [--sample] [--doc <id>]`

#[cfg(unix)]
use kubuno_paintsharp_layer_common::{app, platform::Platform};
#[cfg(unix)]
use kubuno_paintsharp_layer_ui::WindowUi;

#[cfg(unix)]
fn main() {
    let mut platform = Platform::portable();
    platform.name = "linux";
    std::process::exit(app::run(platform, &app::WindowOrText(WindowUi)));
}

/// The workspace is also compiled on other systems (one cargo build of every project); this entry point is not
/// for them.
#[cfg(not(unix))]
fn main() {
    eprintln!("kubuno-paintsharp-layer is the linux entry point: on Windows run kubuno-paintsharp-layer.exe");
    std::process::exit(2);
}
