//! Kubuno FontEditor for Windows (`kubuno-paintsharp-fonteditor.exe`) - the app of desktop/common with the Windows platform registered
//! and the FontEditor window as its user interface.
//!
//! `kubuno-paintsharp-fonteditor.exe [--dark] [--culture fr|en] [--no-splash] [--sample] [--doc <id>]`

// A GUI application: no console window, in Debug too.
#![windows_subsystem = "windows"]

use kubuno_paintsharp_fonteditor::WindowsUi;

fn main() {
    let code = kubuno_paintsharp_fonteditor_common::app::run(kubuno_paintsharp_fonteditor::platform::platform(), &WindowsUi);
    std::process::exit(code);
}
