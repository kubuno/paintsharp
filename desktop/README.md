# Kubuno Paintsharp - desktop apps

The native desktop apps of the Paintsharp module, one per editor: **Layer** (raster), **Apex** (vector), **Vertex**
(3D), **Keyframe** (animation), **Motion** (video), **PdfWriter** (PDF) and **FontEditor** (fonts). One Cargo workspace
for every operating system (`Cargo.toml` here), independent of the server's (`../server`), organised like the Office
module's (`office/desktop`).

```
desktop/
  common/    the portable apps: the server session every editor shares, per editor its launch options and document
             library, and Layer's window
  windows/   ONLY what Windows does differently: the kubuno-paintsharp-<editor>.exe entry points (and, for the six
             editors other than Layer, their window)
  linux/     the Linux entry point (Layer): the common app with the portable platform
  macos/     the macOS entry point (Layer): the common app with the portable platform
```

| Crate | Folder | Role |
|---|---|---|
| `kubuno-paintsharp-desktop-shared` | `common/` | The server session: the token broker, the routes of the seven document kinds (list, create, rename, trash, restore, delete, duplicate, open, save) built and parsed by pure functions, typed with the cores |
| `kubuno-paintsharp-<editor>-common` | `common/` | The portable app of an editor: `app` (launch options, `run`, the text interface), `library` (the account's documents of that kind) and `platform` (extension points with portable defaults) |
| `kubuno-paintsharp-layer-ui` | `common/` | Layer's window, portable: the `.kbview` start window, the `DocumentsPage` and `EditorPage` user controls, the resources |
| `kubuno-paintsharp-<editor>` | `windows/` | `kubuno-paintsharp-<editor>.exe`: the entry point (splash, manifest, icon) and, except for Layer, the window library |
| `kubuno-paintsharp-layer-linux`, `kubuno-paintsharp-layer-macos` | `linux/`, `macos/` | `kubuno-paintsharp-layer`: Layer with the portable defaults |

The document models are the module's shared cores (`../common/<editor>-core`). The Kubuno desktop framework and the
Kubuno Desktop common crates (sync, account) come from the core repository by git tag (`desktop-v0.1.15-alpha`), never
by path: the app builds from this repository alone and links the framework statically.

## What the apps do today

Each window has the shell's title bar (waffle and account), the framework's start page listing the account's
documents of that kind (name, date) with **New**, **Open**, and a right-click menu **Open / Rename / Move to trash**,
all wired to the server through the shared session, then an empty editor area for the opened document. The editing
surfaces are phase 2. Without a signed-in Kubuno Desktop shell the window opens and says so.

## Build

```sh
cargo build                      # the default members (everything but the Linux and macOS entry points)
cargo test
cargo clippy --all-targets -- -D warnings
cargo run -p kubuno-paintsharp-layer -- --culture en       # Windows
cargo run -p kubuno-paintsharp-layer-linux                 # Linux (macOS: -p kubuno-paintsharp-layer-macos)
```

On Windows the Perl of Strawberry Perl must come first in the `PATH` (the TLS stack builds OpenSSL). Visual Studio
builds the same workspace through `../Kubuno.Paintsharp.slnx` (`CargoBuildScope=Workspace`); `Directory.Build.props`
leaves the Linux and macOS entry points out of that build, as they share the binary name of the Windows one.
