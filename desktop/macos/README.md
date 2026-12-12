# Kubuno Layer for macOS

`kubuno-paintsharp-layer-macos` (binary `kubuno-paintsharp-layer`): the app of [`../common`](../common/README.md) with the
real Layer window (`kubuno-paintsharp-layer-ui`, on the framework's portable host: AppKit, CPU renderer) or, with
`--text`, its text interface. macOS overrides nothing yet: its services will join this folder as implementations of the
extension points of `kubuno_paintsharp_layer_common::platform`.

```sh
cargo run -p kubuno-paintsharp-layer-macos -- --text      # from desktop/
```

The other editors have no macOS entry point yet. Built by the CI only.
