# Kubuno Paintsharp desktop - the portable apps

The portable part of the desktop apps, for every operating system; the OS folders (`../windows`, `../linux`,
`../macos`) only override its platform extension points and start it.

| Crate | Role |
|---|---|
| `kubuno-paintsharp-desktop-shared` | The server session shared by every editor: `wire` (the shell's token broker, `Wire` trait, typed errors), `kind` (the seven document kinds), `routes` (every URL built and parsed), `docs` (`DocKind`: a kind tied to its core's models), `library` (`Session` and `Library<K>`) |
| `kubuno-paintsharp-layer-common`, `-apex-`, `-vertex-`, `-keyframe-`, `-motion-`, `-pdfwriter-`, `-fonteditor-common` | One per editor: `app` (launch options, `run`, `TextUi`, `WindowOrText`), `library` (the account's documents of that kind, open) and `platform` (`LaunchRules`, `UiHost`, `Platform`) |
| `kubuno-paintsharp-layer-ui` | Layer's window, portable (`.kbview`, `.kbcontrol`, resources), run by the Windows, Linux and macOS entry points |

No `windows` crate here except what the framework itself pulls: the common apps build and their tests pass on Windows,
Linux and macOS. The document models are `../../common/<editor>-core`.
