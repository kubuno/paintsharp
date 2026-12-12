# Kubuno Paintsharp for Windows

The Windows apps of the Paintsharp module: `kubuno-paintsharp-layer.exe`, `-apex.exe`, `-vertex.exe`, `-keyframe.exe`,
`-motion.exe`, `-pdfwriter.exe` and `-fonteditor.exe`, each the app of [`../common`](../common/README.md) with the
Windows platform registered. This folder holds ONLY what Windows does differently.

| Crate | Role |
|---|---|
| `kubuno-paintsharp-layer` | The entry point of Layer (`src/main.rs`, `src/platform.rs`, manifest and icon in `build.rs`); its window is the portable `kubuno-paintsharp-layer-ui` |
| `kubuno-paintsharp-{apex,vertex,keyframe,motion,pdfwriter,fonteditor}` | The entry point and, for now, the window library: `src/views/*.kbview`, `src/pages/*.kbcontrol`, `src/resources/` (neutral English and French `.kbres`), `src/platform/`, `build.rs` (manifest, icon from the module's web logo) |

The libraries are what the Visual Studio designer links to render the views. Layer is the portable one (like Office
Documents); the others move to `common/` the day a second OS needs them.
