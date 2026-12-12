//! Kubuno Vertex for Windows (`kubuno-paintsharp-vertex.exe`) - the app of desktop/common with the Windows platform registered
//! and the Vertex window as its user interface.
//!
//! `kubuno-paintsharp-vertex.exe [--dark] [--culture fr|en] [--no-splash] [--sample] [--doc <id>]`

// A GUI application: no console window, in Debug too.
#![windows_subsystem = "windows"]

use kubuno_paintsharp_vertex::WindowsUi;

fn main() {
    let code = kubuno_paintsharp_vertex_common::app::run(kubuno_paintsharp_vertex::platform::platform(), &WindowsUi);
    std::process::exit(code);
}
