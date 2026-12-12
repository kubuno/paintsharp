//! Kubuno Apex for Windows (`kubuno-paintsharp-apex.exe`) - the app of desktop/common with the Windows platform registered
//! and the Apex window as its user interface.
//!
//! `kubuno-paintsharp-apex.exe [--dark] [--culture fr|en] [--no-splash] [--sample] [--doc <id>]`

// A GUI application: no console window, in Debug too.
#![windows_subsystem = "windows"]

use kubuno_paintsharp_apex::WindowsUi;

fn main() {
    let code = kubuno_paintsharp_apex_common::app::run(kubuno_paintsharp_apex::platform::platform(), &WindowsUi);
    std::process::exit(code);
}
