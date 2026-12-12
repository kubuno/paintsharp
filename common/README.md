# Kubuno Paintsharp - shared engines

Portable Rust crates shared by every Paintsharp client (server, desktop, mobile, and later the web through WASM),
one per editor. Each is a standalone crate (its own `Cargo.toml`, `Cargo.lock` and `.rsproj`), platform-neutral on
purpose: no UI, no Windows API, no clock, no I/O - it must keep building for `wasm32-unknown-unknown`, Linux and macOS.

| Crate | Folder | Editor | Document model (what the server stores and returns) |
|---|---|---|---|
| `kubuno-paintsharp-layer-core` | `layer-core/` | Layer (raster) | `layer-docs`: the row, the layer tree (`.kblay`), view settings |
| `kubuno-paintsharp-apex-core` | `apex-core/` | Apex (vector) | `vectors`: the project, its pages, a page's artboards / elements / guides (`.kbvec`) |
| `kubuno-paintsharp-vertex-core` | `vertex-core/` | Vertex (3D) | `scenes`: the row and its Three.js scene JSON (`.kbscn`) |
| `kubuno-paintsharp-keyframe-core` | `keyframe-core/` | Keyframe (animation) | `animations`: the composition and the layers / bones data (`.kbanm`) |
| `kubuno-paintsharp-motion-core` | `motion-core/` | Motion (video) | `video-projects`: the composition, the timeline and the render settings (`.kbmot`) |
| `kubuno-paintsharp-pdfwriter-core` | `pdfwriter-core/` | PdfWriter (PDF) | `pdf-docs`: the document, its pages, the per-page annotations and form data (`.kbpdf`) |
| `kubuno-paintsharp-fonteditor-core` | `fonteditor-core/` | FontEditor (fonts) | `fonts`: the project and the font definition: metrics, glyph contours, kerning (`.kbfnt`) |

Today each crate holds the serde document model (with its tests); the editing engines of the web editors
(`web/src/**`) will be ported into them in the desktop phase 2. Parts the model does not know yet are carried as
`serde_json::Value`, so a document read and written back loses nothing. Identifiers and timestamps are the strings
the server sends.

```sh
cd common/layer-core && cargo test && cargo clippy --all-targets -- -D warnings
```

The desktop workspace (`../desktop`) depends on them by path.
