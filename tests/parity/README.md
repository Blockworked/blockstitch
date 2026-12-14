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
| `docs/`, `geometry.sh`, `fixtures/geometry/` | G1: where QML lays out each document (and what it paints there), which `blockstitch-view`'s layout and paint tests must match |
| `snap.sh`, `palette.sh`, `scroll.sh` | G1: QML's snapping, palette search and scroll/zoom maths, replayed by the Rust tests |
| `canvas.sh` | G2: the GPUI canvas against the QML canvas on the same document, zoomed too, plus the large document's frame times |
| `fixtures/large/` | 360 strands (basic tiled 12 by 10) for `canvas <fixture> bench` |
| `Gallery.qml`, `controls.sh`, `fixtures/controls/` | G3: every Stitch control in a spread of states (Basic style), which `blockstitch-view`'s controls test must paint item for item |
| `Popups.qml`, `popups.sh`, `fixtures/popups/` | G3: the combo list, a menu, a dialog and a page, each open, which `blockstitch-view`'s popups test must paint item for item |
| `popups-gpui.sh` | G3: `blockstitch-gpui`'s live popups (`bin/popups`) screenshotted against `Popups.qml`, every case dark and light at 1x and 2x |
| `gallery.sh` | G3: `blockstitch-gpui`'s live controls (`bin/gallery`) screenshotted against `Gallery.qml`, dark and light at 1x and 2x |
| `text/`, `text.sh`, `fixtures/text/` | G3: a key script run through a real StitchTextField (qmltestrunner); `edit::LineEdit` must end each step with Qt's text, cursor, selection and undo state |
| `value/`, `value.sh`, `fixtures/value/` | G4: value (reporter) drags on a real BlockCanvas, recording valueMoveRequested / valueDragOutside (and the block drags a press on a non-draggable chip starts), with every seventh gesture's mid-drag scene |
| `boolean-slot.sh`, `fixtures/value/boolean-slot.json` | G4: replay blank socket hover, block menu and drag, nested and explicit boolean drags, and a drop into a blank. Check the painted source during the drag, ordered edits and restored values after applying them. |
| `drag/`, `drag.sh`, `fixtures/drag/` | G4: block drags (press, eight moves, release) on a real BlockCanvas; `drag::BlockDrag` replaying the same pointer must send the same edit signal, and every seventh gesture paint the same frame mid-drag (gap, mouths, preview, lifted tail) |
| `source-collapse.sh`, `fixtures/drag/source-collapse.json` | G4: replay attach and detach edits and the collapsed source mouth through confirmation |
| `drag-resize.sh`, `fixtures/drag/resize.json` | G4: replay the pointer landing and edit after a document refresh grows the canvas during a drag |
| `drag-after-edit.sh`, `fixtures/drag/after-edit.json` | G4: replay typed and untouched operator drags and a block drag immediately after typing, checking edit order at drag start and release |
| `snap-gap-resize.sh`, `drag-release.sh`, `fixtures/drag/` | G4: replay snap preview and landing at half scale, and block and palette handoffs at three zoom levels and the canvas edge |
| `drop-confirmation.sh`, `fixtures/drag/drop-confirmation.json` | G4: blockstitch-gpui's `tests/kit/canvas.rs` replays Qt's immediate, mid-animation and fully collapsed branch detachments, plus deferred nested detach and attach, comparing the edit, landing and painted mouth heights |
| `zoom-buttons.sh`, `fixtures/scroll-view/zoom-buttons.json` | G4: replay zoom button clicks and the reset to the document origin |
| `edit/`, `edit.sh`, `fixtures/edit/` | G4: typing into value fields on a real BlockCanvas; `blockstitch-view`'s field edit test and the GPUI canvas must send the same edits |
| `fields/`, `fields.sh`, `fixtures/fields/` | G4: replay canvas component edits, instruction and operator palette drafts, key capture, selection versus panning, and custom settings including nested reporter edits |
| `menu/`, `menu.sh`, `fixtures/menu/` | G4: right clicks on a 20 px grid over three documents, with the menu QML opened (rows, place) and what picking each row sent; `menus.rs` and the GPUI canvas must match |
| `host-menu.sh`, `fixtures/menu/host.json` | G4: replay the host rows shown for each block and the selected row action |
| `palette-paint/`, `palette-paint.sh`, `fixtures/palette-paint/` | G4: what PalettePanel paints in 41 states (five layouts, search, scroll, dark, trash) for each `palette/` config; `palette_panel.rs` must paint the same items, and the GPUI palette must reach them through clicks and typing |
| `palette-gpui.sh` | G4: `blockstitch-gpui`'s live palette (`bin/palette`) screenshotted against `Palette.qml` (its `shot=` mode) in a spread of those states |
| `palette-drag/`, `palette-drag.sh`, `fixtures/palette-drag/` | G4: replay palette drop edits, preview gaps, landing holds, cancellation on lock and document switch, host-supplied instruction and value factories, and the host's variable creation policy |
| `fixtures/palette-drag/trash.json` | G4: replay whole-strand, tail, field and floating-value trash drops, with outside and locked releases |
| `reporter-branch.sh`, `fixtures/palette-drag/reporter-branch.json` | G4: replay a palette instruction dropped into an empty reporter branch |
| `dock/`, `dock.sh`, `fixtures/dock/` | G4: replay dock tab selection, folding, single-tab strip visibility and inner-edge resizing at both limits |
| `scroll/tst_ScrollViewTrace.qml`, `fixtures/scroll-view/` | G4: replay two-axis scrolling, fixed page chrome, title wrapping and reveal on focus |
| `comments/`, `comments.sh`, `fixtures/comments/` | G4: comment cards (attached, collapsed, wrapped, tall, light) and floating values over the basic document; `tests/comments.rs` must paint the same, connectors and wrap points included |
| `notes/`, `notes.sh`, `fixtures/notes/` | G4: comment cards dragged by their header, collapsed, deleted from their menu, and floating values dragged into slots, across the canvas or out of it; the GPUI canvas (`tests/kit/notes.rs`) must send the same signals |
| `collections/`, `collections.sh`, `collections-trace.sh`, `fixtures/collections/` | G4: list and dict editor cards; `collections.sh` paints them in a few states for `tests/collections.rs`, `collections-trace.sh` drags, clicks, types into and scrolls them for the GPUI canvas (`tests/kit/collections.rs`) |
| `area/`, `area.sh`, `fixtures/area/` | G4: clicks into a comment's text and a block's text box, then keys (arrows, Home/End, word moves, Enter, typing, undo); `tests/area.rs` must leave the cursor, selection and text where Qt did, measuring with Qt's own cursor rectangles; a text box's scroll (`contentY`) past 10 lines is held by the GPUI test |
| `definition/`, `definition.sh`, `fixtures/definition/` | G4: Make a Block's model; scripted edits (add, rename, move and remove pieces and branches, separators, defaults, choices, settings buttons, shapes, colors, submit) on a real `BlockDefinitionEditor`, whose state after each step `tests/definition.rs` must match |
| `definition-paint/`, `definition-paint.sh`, `fixtures/definition-paint/` | G4: Make a Block painted in 26 states (shapes, branches, components, selection, typing, errors, narrow widths, limited hosts), Canvas items as boxes; `tests/definition_paint.rs` must paint the same list, Qt Quick Layouts included (`qlayout.rs`) |
| `definition-popups/`, `definition-popups.sh`, `fixtures/definition-popups/` | G4: Make a Block's Appearance, icon picker, Inputs and Details popups in 19 states, with gradients, monospace font metrics and wrapped labels (`Dump.gradients`, `families`, `textWraps`); `tests/definition_popups.rs` must paint the same list |
| `definition-gestures/`, `definition-gestures.sh`, `fixtures/definition-gestures/` | G4: 95 clicks and keystrokes through Make a Block and its popups (pieces, branches, shapes, appearance, inputs, details); `blockstitch-gpui`'s `tests/kit/definition.rs` replays them on `StitchDefinition` and must reach the same state after each |
| `definition-gpui.sh` | G4: `blockstitch-gpui`'s Make a Block (`bin/definition`) screenshotted against `Definition.qml` with each popup open |
| `property-paint/`, `property-paint.sh`, `fixtures/property-paint/` | G4: `PropertyForm` over two schemas (`fields.json`: every field type, conditions, groups, nesting, enums, lists) in 12 states; `tests/property_paint.rs` must paint the same list, layouts included |
| `property-gestures/`, `property-gestures.sh`, `fixtures/property-gestures/` | G4: 62 typings, toggles, picks, slides, clicks and headings through `PropertyForm`, with the record each reports (a focused field commits again when it loses focus) and the rows and texts after; `tests/property_gestures.rs` must match, and `blockstitch-gpui`'s `tests/kit/property_form.rs` replays them as pointer and key events. The host editor trace checks type overrides, default values and the host accepting or declining an edit |
| `property-gpui.sh` | G4: `blockstitch-gpui`'s property form (`bin/property`) screenshotted against `Property.qml` in property-paint states |
| `dialogs-paint/`, `dialogs-paint.sh`, `fixtures/dialogs-paint/` | G4: NameDialog, TextEditorDialog, BlockSettingsDialog and a StitchScreenDialog in 12 states; `tests/dialogs.rs` must paint the same list |
| `dialogs-gestures/`, `dialogs-gestures.sh`, `fixtures/dialogs-gestures/` | G4: 53 steps of typing, keys, buttons, the checkbox and presses outside, with the signals each dialog emits and its texts and changes after; `tests/dialog_gestures.rs` must match, and `blockstitch-gpui`'s `tests/kit/dialog.rs` replays them as events |
| `dialogs-gpui.sh` | G4: `blockstitch-gpui`'s dialogs (`bin/dialog`) screenshotted against `Dialogs.qml` in dialogs-paint states |
| `hover/`, `hover.sh`, `fixtures/hover/` | G4: the pointer over a 16 px grid on three documents, dark and light, with every block silhouette painted after each move (box, outline color, paint order); `blockstitch-gpui`'s `tests/kit/hover.rs` must light and lift the same, including controls that take hover from their block and a header preview's pieces |
| `expand/`, `expand.sh`, `fixtures/expand/` | G4: the bigger text editor opened from a `BlockCanvas` (a text slot's expand button, Shift+Enter, a text box's button, a multi-line summary, Record and List chips). Ten gestures cover editing, read-only inspection and truncation. `blockstitch-gpui`'s `tests/kit/expand.rs` clicks the same points |
| `marks/`, `marks.sh`, `fixtures/marks/`, `docs/parts.json` | G4: each block running, paused, on a breakpoint, under a marker and flashed (with a marker too), dark and light over four documents (`parts.json` has misplaced part blocks), recording what paints beyond the plain canvas (outline colors and widths, the bar, the marker, lifts) and what a click on a bar or marker sends, then everything at once under a hover grid; `blockstitch-gpui`'s `tests/kit/marks.rs` sets the same marks through `set_run_marks`, `set_breakpoints` and `flash` |
| `header-drag/`, `header-drag.sh`, `fixtures/header-drag/` | G4: taps, wobbles under the threshold and drags on each branch piece of a custom block header's call-site preview and each header parameter, at zoom 1 and 0.6, with the palette drag and Run branch signals sent; `blockstitch-gpui`'s `tests/kit/header_drag.rs` must send the same, and `StitchEditor` must drop a dragged branch piece as a Run branch |
| `buttons/`, `buttons.sh`, `fixtures/buttons/` | G4: clicks, small moves, and drags off and back on each action button piece (no custom screen) of `pieces.json` at zoom 1 and 0.6, with the `pieceActionRequested` sent and where the view ended; `blockstitch-gpui`'s `tests/kit/buttons.rs` must send the same, with no click once a drag pans the canvas. How far Qt's Flickable pans after stealing the press depends on event timing, so the test starts each gesture where Qt's view was |

Run: `tests/parity/run.sh <out-dir>`. It needs sway, grim, Qt 6 (`qml6`),
Python 3 with numpy and Pillow, and a Vulkan driver for GPUI (lavapipe works:
`mesa-vulkan-drivers`). The spike builds from inside its crate, which pins its
own Rust version.

`Scene.qml` takes `doc=<file>` and `zoom=<z>`; the GPUI canvas takes the
geometry fixture (the document plus Qt's text widths) and the same `zoom=<z>`,
or `bench` to scroll down 9 px a frame for 600 frames and print the frame
interval and its own build and paint time. Regenerate the large fixture with
`tests/parity/geometry.sh fixtures/large/doc.json` and move the output from
`fixtures/geometry/` to `fixtures/large/large.json`: the QML dump only records
the strands in its window, so it can't serve the layout test.
