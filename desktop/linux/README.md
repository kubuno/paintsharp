# Kubuno Layer for Linux

`kubuno-paintsharp-layer-linux` (binary `kubuno-paintsharp-layer`): the app of [`../common`](../common/README.md) with the
real Layer window (`kubuno-paintsharp-layer-ui`, on the framework's portable host: X11 or Wayland, CPU renderer) or, with
`--text` and when no display is reachable, its text interface (the account's documents as text). Linux overrides nothing
yet: its services will join this folder as implementations of the extension points of
`kubuno_paintsharp_layer_common::platform`.

```sh
cargo run -p kubuno-paintsharp-layer-linux -- --text      # from desktop/
```

The other editors have no Linux entry point yet. Not built or run on Linux from the Windows workstation that wrote it:
the CI does it.
