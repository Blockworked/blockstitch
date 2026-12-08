# blockstitch-gpui (experimental)

GPUI renderer for blockstitch's canvas, beside the QML one. Not used by any
host yet; Qt stays the production frontend.

It is its own Cargo workspace with its own `rust-toolchain.toml`, because it
pins GPUI to a Zed commit that needs a newer Rust than the core crates. Build
and test from this folder: `cargo build`, `cargo test`.

- `src/silhouette.rs`: block outlines, ported from `BlockSurface.qml`; a test
  holds them to the exact path text QML draws.
- `src/scene.rs`, `src/lib.rs`: paint a scene dumped from the QML canvas
  (see `tests/parity/`).
- `spike <scene.json>`: a window that paints one dump, for pixel comparison.
- `examples/toy_host/`: `docs/hosting.md`'s toy host on GPUI. A palette and
  a canvas over a real `blockstitch-core` document; every canvas event becomes
  a core edit, one undo step each (Ctrl+Z, Ctrl+Shift+Z). `cargo run --example
  toy_host`. `tests/toy_host.rs` drives it with pointer and key events.
