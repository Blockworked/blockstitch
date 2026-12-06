# Parity lab

Checks that the experimental GPUI renderer (`crates/blockstitch-gpui`) draws
what the QML canvas draws. G0 covers rendering only: `dump.js` records what a
running QML canvas paints (rectangles, block outlines, text, Lucide icons, the
dot grid) and the GPUI spike paints that same list, so a difference is GPUI's
rasterizing and text, not layout.

| File | What it is |
| --- | --- |
| `Scene.qml` | The scene: header, stack, wrap, cap and reporter blocks on a canvas |
| `dump.js` | Walks the QML item tree and prints one `PARITY-DUMP {json}` line |
| `qml.sh` | Runs `Scene.qml` against `qml/Blockstitch` as a module |
| `capture.sh` | Opens a frontend on headless sway at a scale and screenshots it with grim |
| `compare.py` | Metrics (SSIM, per-pixel differences inside text, blocks, icons and the rest) and a side-by-side image |
| `run.sh` | All of the above, dark and light, at 1x and 2x |
| `fonts/` | Atkinson Hyperlegible Next (OFL), the font Blockwork ships, for both frontends |
| `fixtures/g0-dark-1x.json` | A dump the Rust silhouette test reads |

Run: `tests/parity/run.sh <out-dir>`. It needs sway, grim, Qt 6 (`qml6`),
Python 3 with numpy and Pillow, and a Vulkan driver for GPUI (lavapipe works:
`mesa-vulkan-drivers`). The spike builds from inside its crate, which pins its
own Rust version.
