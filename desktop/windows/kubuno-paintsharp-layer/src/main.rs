//! Kubuno Layer for Windows (`kubuno-paintsharp-layer.exe`) - `Program.cs`: the app of desktop/common with the
//! Windows platform registered and the Layer window (`kubuno-paintsharp-layer-ui`: the splash screen, then
//! `Application::run(LayerWindow)`) as its user interface.
//!
//! `kubuno-paintsharp-layer.exe [--dark] [--culture fr|en] [--no-splash] [--sample] [--doc <id>] [--file <path>]`

// A GUI application: no console window, in Debug too (like a Windows Forms `WinExe`). Its logs and panics go to
// the debugger's Output window or to %LOCALAPPDATA%\Kubuno\logs.
#![windows_subsystem = "windows"]

mod platform;

fn main() {
    let code = kubuno_paintsharp_layer_common::app::run(platform::platform(), &kubuno_paintsharp_layer_ui::WindowUi);
    std::process::exit(code);
}
