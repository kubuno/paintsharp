//! Kubuno Motion for Windows (`kubuno-paintsharp-motion.exe`) - the app of desktop/common with the Windows platform registered
//! and the Motion window as its user interface.
//!
//! `kubuno-paintsharp-motion.exe [--dark] [--culture fr|en] [--no-splash] [--sample] [--doc <id>] [--file <path.kbmot>]`

// A GUI application: no console window, in Debug too.
#![windows_subsystem = "windows"]

use kubuno_paintsharp_motion::WindowsUi;

fn main() {
    let code = kubuno_paintsharp_motion_common::app::run(kubuno_paintsharp_motion::platform::platform(), &WindowsUi);
    std::process::exit(code);
}
