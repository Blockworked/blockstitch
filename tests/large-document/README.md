# Large-document authoring baseline

Run from the repository with Qt 6.10 or newer's `qmltestrunner` on PATH or
set `QMLTESTRUNNER` to its path.

```sh
tests/large-document/run.sh /tmp/blockstitch-large-document 5
```

The runner writes both graph formats and the raw logs to the output directory.
It takes seven release-mode Rust samples in one process and starts a fresh Qt
Quick Test process per QML sample. It uses the same module setup as the QML test
suite and defaults to the offscreen Qt platform. The tests assert document and
editor behavior. Timings have no pass thresholds.

## Fixture

The generator follows the neutral host example in [Hosting](../../docs/hosting.md).
It creates 128 custom procedures, one strand per definition, with two nested
Repeat wrappers and 1,400 instructions. A visible nested call points to the
last definition, outside the initial viewport. Calls use a single ordinary
value input. The test edits that argument from 0 to 42, undoes the change,
redoes it and reopens the persisted graph. It checks the complete stored
graph, including IDs and references. The QML probe also types the edit with
real key events and checks the emitted field path and republished value.

`frontend.json` contains the exact scene used by QML and can also be used by a
host test at the editor boundary. `document.json` contains the fixture's neutral
BlockGraph encoding. Blockwork and Blockloom use the same block vocabulary
here and have different host file wrappers and instruction encodings.

## Timing boundaries

- Core load and save cover in-memory graph decoding and encoding. Projection
  uses `to_frontend`. Reference lookup walks shared instructions and resolves
  the target body with `block_body`.
- Core edit covers prepare, the host-style snapshot checkpoint and commit.
  Undo and redo swap snapshots. Serialization and assertions are separate.
- QML load starts at model assignment. The first measurement ends when the
  visible nested call's item exists. Drain ends when all pending canvas builds
  complete. Both measurements precede any claim about presented frames.
- Palette search covers assigning an exact query and applying the palette's
  filter to every custom definition.
- Reference navigation starts from a rendered call, resolves its destination
  header and invokes `revealInstruction`. The cold destination begins
  unloaded. The warm measurement repeats the reveal after the item exists.
- QML edit, undo and redo cover assigning the published state and observing the
  changed call item. They exclude the key events, host processing and painting.
  QML timings have millisecond resolution.

The remaining acceptance checks cover importing and reopening this scene in
Blockwork and Blockloom, keyboard navigation to definitions, drag latency
and first presented frames. The fixture uses command calls, so reporter
arguments and custom callback branches fall outside this sample. The shared
reporter-branch tests cover their editing behavior separately.

## Baseline on Blockstitch dev at 1f2b087

2026-11-30, Intel Core Ultra 9 275HX, CachyOS Linux 7.3.6 x86-64,
Rust 1.102.0-nightly (release build) and Qt 6.12.1 offscreen. These are
medians and observed ranges in milliseconds.

| Operation | Median | Range | Samples |
| --- | ---: | ---: | ---: |
| Decode saved core graph | 1.483 | 1.436–1.554 | 7 |
| Project graph to QML data | 1.647 | 1.600–2.119 | 7 |
| Scan references and resolve definition | 0.011 | 0.006–0.026 | 7 |
| Apply core field edit and checkpoint | 0.108 | 0.094–0.119 | 7 |
| Undo / redo core snapshot | <0.001 each | <0.002 each | 7 |
| Encode edited core graph | 0.146 | 0.143–0.161 | 7 |
| Build the visible nested call | 97 | 96–106 | 5 |
| Drain pending canvas builds | 5387 | 5270–5517 | 5 |
| Exact custom-definition palette search | 6 | 6–7 | 5 |
| Reveal an unloaded definition | 4809 | 4553–4937 | 5 |
| Reveal an already built definition | <1 | 0–1 | 5 |
| Publish edit to canvas | 21 | 18–25 | 5 |
| Publish undo to canvas | 17 | 11–22 | 5 |
| Publish redo to canvas | 14 | 10–19 | 5 |

Cold reveal drained every pending build in all five runs. When the target
item is missing, `BlockCanvas.revealInstruction` calls
`StrandBuilder.buildAllStrands` synchronously. A first navigation change can
resolve a custom call's definition header from the document and load only the
destination strand and header slot. Keep ordinary background loading active.
Check that the jump selects and reveals the correct header while unrelated
strands remain pending, and measure the same cold/warm pair again.
