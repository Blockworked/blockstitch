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

## Targeted strand-head reveal

A cold reveal looks up a matching first instruction in the projected strands
and loads that strand and its first block. Definition headers occupy this slot.
Its position remains stable as the remaining blocks load in the background.
Cold lookups for later slots, nested instructions and other unresolved IDs can
still use the full-build fallback.

Five fresh Qt Quick Test processes per version used the same fixture, machine
and offscreen Qt version listed above. The cold and warm times cover the same
operations defined in Timing boundaries.

| Measurement | Before (0463aab) | With targeted reveal |
| --- | ---: | ---: |
| Cold reveal median (range), ms | 4853 (4673–4949) | 5 (4–28) |
| Warm reveal median (range), ms | 0 (0–0) | 0 (0–0) |
| Pending builds immediately after cold reveal | 0 in every run | 126 in every run |

The shared QML regression checks that the matching header flashes and scrolls
into view, with the other definition and the target's body still pending at
the end of the reveal call. It also checks that background loading completes.
The benchmark uses a command call. Host keyboard navigation, reporter
callbacks and presentation latency are outside this timing sample.

## Host qualification

Use the `targeted-definition-host-qualification` branch for hosts that pin
`efc9544`. It carries the same targeted reveal on that shared revision so
the hosts can still use its run marks, execution and value APIs. The original
timing samples above used the standalone reveal branch.

The probe was exercised with Blockwork `8fba53f` and Blockloom `9bb017b`.
Use isolated host worktrees. Point both at the qualification checkout with
`just blockstitch-local /path/to/blockstitch`. Blockwork's source test runner
expects its usual staged QML icons in `blockwork-qt/qml/Lucide`. In the
Blockloom worktree, run `just prepare-patched-deps` if its Cargo patches
have not been staged.

```sh
QMLTESTRUNNER=/usr/lib/qt6/bin/qmltestrunner tests/large-document/run-hosts.sh \
    /path/to/Blockwork /path/to/Blockloom /tmp/host-reveal-new-run
```

The probe creates a versioned Blockwork macro and a Blockloom project with
scene assets, reloads them through the hosts' file APIs, and feeds real
frontend projections into their `EditorPage` components. Blockloom also
opens, selects the actor, saves and reopens through its backend commands.
The probe checks the persisted graph and the shared call-to-header IDs.

The offscreen Blockwork test clicks an error link in the real Activity
panel using a fixture log entry. Blockloom has no corresponding editor
action, so the test calls the shared reveal method on its selected actor's
canvas. Both check the header flash, scroll position, and an unrelated
header that is still unloaded when the reveal returns. Both hosts can
already have strand delegates in place with their block slots pending.
The probe uses source QML with native bridge fixtures and covers neither
native editor startup nor keyboard and on-screen presentation behavior.
