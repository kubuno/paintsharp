//! Kubuno Keyframe for Windows (`kubuno-paintsharp-keyframe.exe`) - the app of desktop/common with the Windows platform registered
//! and the Keyframe window as its user interface.
//!
//! `kubuno-paintsharp-keyframe.exe [--dark] [--culture fr|en] [--no-splash] [--sample] [--doc <id>]`

// A GUI application: no console window, in Debug too.
#![windows_subsystem = "windows"]

use kubuno_paintsharp_keyframe::WindowsUi;

fn main() {
    let code = kubuno_paintsharp_keyframe_common::app::run(kubuno_paintsharp_keyframe::platform::platform(), &WindowsUi);
    std::process::exit(code);
}
