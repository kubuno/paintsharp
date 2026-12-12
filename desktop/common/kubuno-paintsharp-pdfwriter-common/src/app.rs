//! Starting the app: what every OS entry point does, in one place.
//!
//! `kubuno-paintsharp-pdfwriter [--dark] [--culture fr|en] [--no-splash] [--text] [--sample] [--doc <id>] [--file <path>]`

use crate::library::{self, DocRow};
use crate::platform::{self, Platform, UiHost};

/// The program's name, as the shell's token broker and the logs know it.
pub const PROGRAM: &str = "kubuno-paintsharp-pdfwriter";

/// How the app starts (its command line).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Options {
    pub dark: bool,
    pub culture: Option<String>,
    /// `--doc <id>`: a document of the server to open straight away.
    pub doc: Option<String>,
    /// `--file <path>`: a `.kbpdf` document file to open (created when it does not exist), read and written in the
    /// same format as the server's, so the editor works without a signed-in Kubuno Desktop shell.
    pub file: Option<String>,
    /// The title bar's header shows the offline sample instead of the account's.
    pub sample: bool,
    /// `--text`: the text interface, even where a window can open.
    pub text: bool,
}

impl Options {
    pub fn from_args() -> Self {
        let args: Vec<String> = std::env::args().collect();
        Self { sample: platform::current().launch.sample_requested(&args), ..Self::parse(args.into_iter().skip(1)) }
    }

    /// Parses the arguments, program name excluded. Unknown `--options` and bare words are ignored.
    pub fn parse(args: impl IntoIterator<Item = String>) -> Self {
        let mut o = Options::default();
        let mut args = args.into_iter();
        while let Some(a) = args.next() {
            match a.as_str() {
                "--dark" => o.dark = true,
                "--culture" => o.culture = args.next(),
                "--doc" => o.doc = args.next(),
                "--file" => o.file = args.next(),
                "--sample" => o.sample = true,
                "--text" => o.text = true,
                _ => {}
            }
        }
        o
    }
}

/// Registers `platform`, reads the command line, installs the shell's token broker, and runs `ui` until it
/// closes; returns the exit code.
///
/// The documents of the server are read as the account the Kubuno shell shows, with the access tokens borrowed
/// from the shell's token broker (the installed shell's, or the sandbox's under `KUBUNO_SANDBOX_DIR`): the app
/// never holds a password. Without a broker the app still starts and says it is not signed in.
pub fn run(platform: Platform, ui: &dyn UiHost) -> i32 {
    let name = platform.name;
    if !platform::install(platform) {
        tracing::warn!("[pdfwriter] a platform was already registered; `{name}` is ignored");
    }
    let options = Options::from_args();
    match kubuno_desktop_sync::tokens::BrokerProvider::for_app(PROGRAM) {
        Ok(p) => kubuno_desktop_sync::tokens::install(std::sync::Arc::new(p)),
        Err(e) => tracing::warn!("[pdfwriter] no token broker: {e}"),
    }
    ui.run(&options)
}

/// The portable user interface: the account's documents as text. What the app shows on a system without a
/// native window, and what tests run.
#[derive(Debug, Default, Clone, Copy)]
pub struct TextUi;

impl TextUi {
    /// The lines of the list.
    pub fn render(rows: &[DocRow]) -> Vec<String> {
        let mut lines = vec![format!("Kubuno PdfWriter - {} document(s)", rows.len())];
        for r in rows {
            let detail = if r.detail.is_empty() { String::new() } else { format!("  [{}]", r.detail) };
            lines.push(format!("{}  {}{}  ({})", r.modified_label(), r.title, detail, r.id));
        }
        lines
    }
}

impl UiHost for TextUi {
    fn run(&self, _options: &Options) -> i32 {
        let rows = library::session().and_then(|s| library::library(&s).rows());
        match rows {
            Ok(rows) => {
                for line in TextUi::render(&rows) {
                    println!("{line}");
                }
                0
            }
            Err(e) => {
                eprintln!("{PROGRAM}: {e}");
                1
            }
        }
    }
}

/// The user interface of the Linux and macOS entry points: the window `W`, or the text UI with `--text` and when no
/// display server is reachable (a headless shell), so the app always shows something.
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowOrText<W>(pub W);

impl<W: UiHost> UiHost for WindowOrText<W> {
    fn run(&self, options: &Options) -> i32 {
        if options.text {
            return TextUi.run(options);
        }
        if !display_available() {
            eprintln!("{PROGRAM}: no display server found (DISPLAY / WAYLAND_DISPLAY): showing the text UI (--text)");
            return TextUi.run(options);
        }
        self.0.run(options)
    }
}

/// Whether a window can be opened: always on macOS and Windows (the window server is the system); on the other
/// Unix systems an X11 or Wayland display must be named in the environment.
fn display_available() -> bool {
    if cfg!(any(target_os = "macos", windows)) {
        return true;
    }
    ["DISPLAY", "WAYLAND_DISPLAY"].iter().any(|v| std::env::var_os(v).is_some_and(|s| !s.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_names_the_switches() {
        let o = Options::parse(["--dark", "--culture", "en", "--text", "--doc", "3f2a", "--file", "C:\\x\\a.kbpdf", "--no-splash", "stray"].map(String::from));
        assert!(o.dark && o.text);
        assert_eq!((o.culture.as_deref(), o.doc.as_deref()), (Some("en"), Some("3f2a")));
        assert_eq!(o.file.as_deref(), Some("C:\\x\\a.kbpdf"));
        assert!(!Options::parse(Vec::new()).sample);
        assert!(Options::parse(["--sample".to_string()]).sample);
    }

    #[test]
    fn the_text_interface_lists_the_documents() {
        let rows = [
            DocRow { id: "d1".into(), title: "First".into(), updated_at: "2026-12-01T10:00:00Z".into(), detail: "800 x 600".into() },
            DocRow { id: "d2".into(), title: "Second".into(), updated_at: String::new(), detail: String::new() },
        ];
        let lines = TextUi::render(&rows);
        assert_eq!(lines[0], "Kubuno PdfWriter - 2 document(s)");
        assert_eq!(lines[1], "2026-12-01 10:00  First  [800 x 600]  (d1)");
        assert_eq!(lines[2], "  Second  (d2)");
    }
}
