//! Kubuno PdfWriter for Windows (`kubuno-paintsharp-pdfwriter.exe`) - the app of desktop/common with the Windows platform registered
//! and the PdfWriter window as its user interface.
//!
//! `kubuno-paintsharp-pdfwriter.exe [--dark] [--culture fr|en] [--no-splash] [--sample] [--doc <id>]`

// A GUI application: no console window, in Debug too.
#![windows_subsystem = "windows"]

use kubuno_paintsharp_pdfwriter::WindowsUi;

fn main() {
    let code = kubuno_paintsharp_pdfwriter_common::app::run(kubuno_paintsharp_pdfwriter::platform::platform(), &WindowsUi);
    std::process::exit(code);
}
