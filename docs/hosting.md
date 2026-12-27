# Hosting the block editor

How an app puts blockstitch's editor on its own blocks, and which host
features now live here (see Migration notes).
The core's own contract is in `crates/blockstitch-core/README.md`; the QML
module's in `qml/README.md`.

## Who owns what

| Layer | Lives in | A host brings |
| --- | --- | --- |
| Document, edits, undo steps, values, evaluation | `blockstitch-core` | an instruction enum (`BlockKind`), optional operators |
| Canvas, palette, palette drags, definition editor, theme | `qml/Blockstitch` (`com.blockworked.Blockstitch`) | block rows, labels, icons, the commands a drop becomes |
| Browser/C boundary | `blockstitch-ffi` | a `Host` type that dispatches commands |

Running blocks, saving files, history scope, notifications and anything
that reads the machine or the game world stay in the host.

## A minimal desktop host

Rust side: a vocabulary and a document. The crate README has the same
host as a compiled doctest.
Nested bodies are `Body` lists, an imbl tree vector, so an undo copy
shares every part an edit leaves alone; build one from a `Vec` with `.into()`.

```rust
use blockstitch_core::editor::{EditCommand, EditContext, History};
use blockstitch_core::graph::{BlockGraph, BlockKind, Body, InputValueType, Instruction, RefKind};
use blockstitch_core::value::Value;

#[derive(Debug, Clone, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type")]
enum Block {
    Start,
    Say { text: Value },
    SetVariable { name: String, value: Value },
    Repeat { count: Value, body: Body<Block> },
}

impl BlockKind for Block {
    fn visit_values_mut(&mut self, f: &mut dyn FnMut(&mut Value, InputValueType)) {
        match self {
            Block::Say { text } => f(text, InputValueType::Any),
            Block::SetVariable { value, .. } => f(value, InputValueType::Any),
            Block::Repeat { count, .. } => f(count, InputValueType::Any),
            Block::Start => {}
        }
    }
    fn is_header(&self) -> bool { matches!(self, Block::Start) }
    fn body(&self, slot: u8) -> Option<&Body<Block>> {
        match (self, slot) { (Block::Repeat { body, .. }, 0) => Some(body), _ => None }
    }
    fn body_mut(&mut self, slot: u8) -> Option<&mut Body<Block>> {
        match (self, slot) { (Block::Repeat { body, .. }, 0) => Some(body), _ => None }
    }
    // The field ids the QML rows below name, so typing and drops reach the slot.
    fn value_slot_mut(&mut self, field: &str) -> Option<&mut Value> {
        match (self, field) {
            (Block::Say { text }, "SayText") => Some(text),
            (Block::SetVariable { value, .. }, "SetVariableValue") => Some(value),
            (Block::Repeat { count, .. }, "RepeatCount") => Some(count),
            _ => None,
        }
    }
    // Every name held as text: renames, packs and usage scans read this.
    fn visit_refs_mut(&mut self, f: &mut dyn FnMut(RefKind, &mut String)) {
        if let Block::SetVariable { name, .. } = self { f(RefKind::Variable, name) }
    }
}

// One gesture, one undo step: prepare reads, commit writes, under one lock.
fn run(graph: &mut BlockGraph<Block>, history: &mut History<BlockGraph<Block>>, cmd: EditCommand<Block>) -> Result<(), String> {
    let prepared = graph.prepare_edit(cmd, &EditContext::default()).map_err(String::from)?;
    if prepared.changes() {
        history.checkpoint(graph.clone(), prepared.coalesce().cloned());
    }
    let outcome = graph.commit_edit(prepared);
    if outcome.changed { /* save and publish state */ }
    Ok(())
}
```

Send the frontend `graph::to_frontend(&doc)` and read its instructions back
with `graph::from_frontend`, so only real instruction positions are
flattened. Copy, paste and duplicate are `copy_fragment`,
`EditCommand::PasteFragment` and `EditCommand::DuplicateInstruction`; every
pasted block gets a fresh id and `outcome.ids` maps old to new.
A block put down elsewhere, by pointer or keys, is
`EditCommand::MoveInstructions` (`move_instructions` through `canvas_edit`):
one undo step that moves a block and the blocks under it into a stack or a
mouth, or onto open canvas. GPUI's `canvas::move_command` turns a canvas
`Edit` into it.

QML side: register the vocabulary once, then put the canvas, the palette and
one drag controller in a page.

```qml
import com.blockworked.Blockstitch 1.0

Item {
    id: page
    Component.onCompleted: {
        BlockRegistry.registerRows({
            Start: { shape: "header", head: [{ kind: "label", text: qsTr("when started") }] },
            Say: { icon: "message-square", head: [{ kind: "label", text: qsTr("say") }, { kind: "value", field: "SayText", key: "text" }] },
            Repeat: { icon: "repeat", head: [{ kind: "label", text: qsTr("repeat") }, { kind: "value", field: "RepeatCount", key: "count" }], mouths: ["body"] }
        });
        BlockRegistry.registerDescriptors(app.hostDescriptors) // host_operator_descriptors() as JSON, if any
    }
    PalettePanel {
        id: palette
        onDragStarted: (spec, sx, sy, ox, oy) => drags.begin(spec, sx, sy, ox, oy)
        onDragMoved: (sx, sy) => drags.move(sx, sy)
        onDragEnded: (sx, sy) => drags.end(sx, sy)
        onDragCanceled: drags.cancel()
    }
    BlockCanvas {
        id: canvas
        // strands, floatingValues, ... from the host's state. Optional run
        // marks: runningIds, breakpointIds, pausedIds, blockMarks ({id: text}),
        // answered by onMarkClicked / onBreakpointClicked.
    }
    PaletteDragController {
        id: drags
        anchors.fill: parent
        canvas: canvas
        documentId: app.currentDocumentId     // a change cancels a drag
        document: app.currentDocument.strands // the drop's ghost stays until this changes
        trashContains: (sx, sy) => palette.contains(palette.mapFromItem(null, sx, sy))
        // edit.kind is insert_instruction, add_strand, put_value,
        // create_floating_value, remove_instructions, remove_strand,
        // take_value or remove_floating_value: map it onto your commands.
        // drags.addAtView(spec) drops an entry at the view's centre (double-click).
        submit: (edit, reply) => app.invoke(edit.kind, edit, () => reply(true), e => reply(false, e))
    }
}
```

The same host on the experimental GPUI frontend is
`crates/blockstitch-gpui/examples/toy_host/`: `host.rs` maps each
`CanvasEvent` onto `EditCommand` or a `BlockGraph` edit and sends
`to_frontend` back through `StitchCanvas::set_document`.

On the GPUI canvas, Space lifts the current block, the arrow keys step
through where it can go, Enter drops it and Escape puts it back. Each step
is announced through a live region (`StitchCanvas::announcement`). Comments
are editable text nodes for readers, reached after the blocks.

On a palette drop, save `pending_palette_drop()` while handling the edit.
Call `reply_to_palette_drop(id, accepted, cx)` when it succeeds or fails.
The landing stays visible until the accepted reply and a changed document
both arrive, or the hold times out. Call `StitchEditor::switch_document`
when opening a different document.

`StitchEditor` uses its palette as the canvas trash target. Handle
`CanvasEvent::Trash` as one undoable edit. A standalone `StitchCanvas`
still emits its outside-drop events for the host to route.

Set `StitchCanvas::set_palette_factories` to customize which instruction
or value the palette inserts on drag or activation. An instruction factory
can provide its own ID. A value factory can reject an entry by returning
`None`.

Custom statement settings submit `CanvasEvent::InstructionEdited`. Reporter
settings submit `ValueEdit::ValueReplaced`; replace the value at that location
in one edit so the reporter keeps its saved value.

`StitchCanvas::set_block_menu_provider` builds a block's host rows each time
its menu opens, from the clicked instruction, strand ID and path, as a QML
`blockMenu` item's `when` and `text` functions do. Leave a row out to hide it
(Run strand only on a strand's top block, `path.len() == 1 && path[0].index
== 0`) or name it per strand ("Recording Target (current)").

The GPUI controls kit has a few hooks for host dialogs and menus:

- A text field with `password: true` shows bullets and never copies or cuts
  its value (`echoMode: TextInput.Password`). `StitchControl::can_copy`
  enables a text menu's Copy and Cut, and `edit(EditAction::Delete, cx)`
  removes the selection for its Delete.
- `StitchCanvas::reveal_instruction(id, cx)` scrolls a block into view and
  outlines it (`BlockCanvas.revealInstruction`), for run traces and errors.
- `StitchMenu::width` defaults to 220 (`MENU_WIDTH`); set it after `new`.
- `StitchDialog::set_button_enabled(index, enabled, cx)` turns a footer
  button off, so it ignores clicks (Create off until a title is typed).
  `set_show_close(show, window, cx)` hides the close button while busy.
- `StitchDialog::dim_margin` and `dim_radius` keep the dim inside a
  frame's shadow margin and corners, as Blockwork's AppDialog does.
- `StitchDialog::focus_on_open(handle)` gives a content field the keyboard
  once the dialog first paints (`onOpened: field.forceActiveFocus()`).
- `StitchDialog::set_button_danger(index, danger, cx)` paints a footer
  button in `danger` (Delete, Discard); `footer_button(index)` returns it.
- `MenuItem::separator()` is a divider row in a `StitchMenu`; it can't be
  hovered, chosen or reached with the arrow keys.
- `StitchControl::set_tooltip(Some(text), cx)` shows a hover tooltip after
  `tooltip_delay` (500 ms); a press or leave hides it.
- A combo's `placeholder_text` shows, dimmed, while nothing is chosen.
  `placeholder_rows` lists rows shown dimmed that can't be chosen ("Choose a
  window"); the keys skip them.
- `label::StitchLabel` is a text run with `.mono()` (the design language's
  monospace stack, also `label::mono_font(weight)`) and
  `.elide(Elide::Middle, width)` for long paths; `label::elide` does the
  same for any text.
- `progress::StitchProgress::new(kit, value, width)` is a progress bar:
  `Some(0.0..=1.0)` eases to the value, `None` sweeps (still at Instant
  motion). Change it with `set_value(value, cx)`. `.with_look(Look::FORM)`
  (the default, the macro form's 8 px bar on `panelRaised`) or
  `Look::METER` (4 px on `borderSoft`, a list row's meter) sets its height
  and track. `progress::bar(kit, value, width, look)` draws a still one
  with no node, for a list that shows many.
- `list::StitchList::new(kit, rows, size, cx)` is a keyboard-focusable list
  (`focus(window, cx)`): arrows, Home/End, Page Up/Down, Enter, and
  `ListRow::placeholder` rows it skips. It emits `ListEvent::CurrentChanged`
  and `Activated` (Enter or double click). `header: Some(ListHeader { text,
  detail })` adds a title row above the rows (and names the list),
  `row_end` draws a part between each row's text and its detail (a meter),
  `detail_width` lines the details up on the right, `bold_current`
  sets the current row's text in DemiBold, and `fill` sizes it to the
  room its flex column leaves instead of `size`.

The GPUI canvas has these host hooks too:

- A value piece's `pick: {icon, action, tip}`, and an operator's
  `pickArg: {index, action, icon, tip}` or `pickOp: {action, icon, tip}`,
  make a click send `CanvasEvent::PickRequested(PickRequest)`: Qt's
  `pickHandler(action, location, value, anchor)` as `action`, `location`
  (its `path` reaches into operator args), `value`, plus the value's `kind`,
  the holding `instruction` and an `anchor` box in window pixels. Open the
  picker there and write the choice back with a value edit at `location`.
- `set_marked_strand(Some(StrandMark { strand, text, color }), cx)` badges
  that strand's first block (`markedStrandId` + `strandMark`); `color: None`
  is `danger`. `block_icon(id)` says where a block's row icon sits.
- Breakpoints, markers, the strand badge, picker slots, keycaps, component
  buttons and expand buttons show Qt's tooltips after Qt's delays.
  `set_tooltip_provider(Some(Rc::new(|tip: &CanvasTip, english| ...)))`
  returns the text to show, translated, or None to hide that one.
- `node_rect(|kind| ...)` finds a laid-out piece's box in view pixels.

### Palette guidance and editable choices

A host can set `Registry.help`, `Registry.aliases` and `Registry.keywords`
by palette name. Set aliases to common names or complete phrases like
"change color". With guidance enabled, results prioritize names and aliases
and show the first sentence below each match. The full text appears on
hover in the palette and on placed blocks. Row controls keep their own
tooltips. Set `Config.wrap_entries` to reflow long previews in a narrow
palette. An ellipsis marks overflow. Separately, call
`StitchCanvas::set_wrap_rows(true)` to wrap long rows on the canvas as
well. This uses the viewport size independently of zoom. It leaves the
document coordinates and the contents of each input alone. Clients
using the view crate directly can set `Registry.row_width` in document
units. With neither option enabled, all blocks keep their original size.
List the buttons allowed to change a draft in `Config.entry_actions`.

For an exact phrase like "move left", a host can put an instruction
or operator patch in `Config.search_presets`. Borrow a static table or
use `.to_mut().insert(...)` for new entries. Use a lowercase alias with
single spaces as the key. Include `type` (instruction) or `op` (operator)
and the fields to replace on a configured prefab. Users can edit the
preview for each phrase without changing their regular palette draft.

Set `Config.search_actions` to action IDs and keywords to show matching
section buttons even before a variable, list or dictionary exists. Use
`StitchCanvas::insertion_point` for a visible, editable position when a
host wants to add a whole example stack.

Opt into `Registry.quick_add` for Enter in a filtered palette and automatic
placement on activation. A block can connect to the end of a single visible
script or fill a single empty yes/no input when compatible. Other blocks go
into open space. The user can still drag to an exact location.

To offer a searchable menu on empty yes/no slots, supply
`registry.conditions.replace(...)` with pairs of labels and complete
expression values. Share the registry between the canvas and the palette.
Refresh the choices along with the catalog when the project changes.
The condition menu uses the same value edit as dragging an expression.
With no conditions supplied, the empty hexagon keeps its original behavior.

For a keyboard-controlled picker using `ListScroll::tracked_list_scroll`,
call `list_scroll::reveal_item(&handle, index)` when the selection changes.
The index counts child elements, including headings. The next wheel
gesture starts at the revealed row.

For open-ended inputs, set `Registry.suggestions` to a callback that returns choices for
an instruction text key, value slot ID or reporter argument index. A
nonempty result adds a menu beside text and number inputs. Use numeric
strings as the keys for numeric inputs. The chosen label appears until
the user edits the value. Six-digit hex colors get a swatch. The same
location still accepts typing and expressions. Use ordinary dropdowns for closed enums.
With this callback installed, the GPUI kit offers keyboard search on long
choice lists. Menus return the original index even while filtered.
For a dropdown that selects a single keyboard key, add its instruction
or reporter name to `Registry.key_menus` to draw a keycap with a searchable
menu. Both the key and the arrow open it. Search accepts Ctrl and Spacebar. Users can
also select **Record a key** and press a key. An unsupported key leaves
the recorder open to try again. Escape cancels recording and can itself
be selected from the list.

In a GPUI host that uses guided choices, set `kit.styled_choices = true`
before sharing the kit to give form dropdowns the same menu. The check
identifies the saved value. Arrow keys move the highlight without changing
the check until Enter commits a new choice. Escape closes without writing.
A short menu opens directly at the field. Key menus and long block menus
also offer search. Choice popups flip above the field near the bottom of
the window and scroll to keep the highlighted row in view. For custom
hosts such as a property form over a native viewport, use
`dropdown::{panel, list, row}` inside the host's own bounds. Pass the
actual list height (excluding the frame and search) to `list` for the
scrollbar. Store the saved choice in the row's `AccessNode.selected`.

Set `Registry.arguments` when labels, choices or visible inputs depend on
a reporter's arguments or the project. The callback receives the whole
value and an argument index. A hidden argument still owns its original
position in the saved value and other inputs keep their wire indices.

For property forms, `ui.option_labels` maps choice keys and enum variant
names to display text. The saved value still uses the original key. A host
using a custom editor for these fields should also respect that map.

After changing the names behind the callback, invalidate the palette with
`invalidate_catalog()`, notify its view and call `refresh_suggestions(cx)`
on the canvas if the document itself hasn't changed.

### Accessibility in the GPUI kit

Each kit view puts its own nodes in GPUI's AccessKit tree, so a host
doesn't wrap them. Roles, values and states come from the control; a focus
move is announced because the node sits on the element holding the focus.

- `StitchControl` reads as a button, check box, switch, slider, combo box
  or text field. Its name is `accessible_name` if set
  (`set_accessible_name(Some(name), cx)`, Qt's `Accessible.name`), else its
  text, a field's placeholder, or its tooltip. Name every icon-only button,
  combo, slider and field that has no placeholder, translated.
  `accessible_description` is read after it, `accessible_id` is a stable id
  for automation. A password field never exposes its text.
- A disabled control is marked disabled on its node (GPUI has no setter, so
  the kit sets AccessKit's flag itself) and offers no actions. AccessKit's
  AT-SPI layer 0.19 still reads a disabled button or menu row as sensitive,
  so the kit carries a fixed copy in `vendor/`. A host workspace patches to
  it too: `[patch.crates-io] accesskit_atspi_common = { path =
  ".../blockstitch-gpui/vendor/accesskit_atspi_common" }`. A reader's
  click, expand, increment or new value runs through
  `StitchControl::accessible_action`, as the pointer would.
- `StitchMenu::accessible_name`, `StitchList::accessible_name`,
  `StitchProgress::accessible_name` and `StitchCanvas::accessible_name`
  (default "Blocks") name those. The lit menu row and the current list row
  are reported as focused.
- A dialog is named by its title, which is also a heading; its close button
  says "Close" until `close_button()` is renamed.
- `StitchLabel` stays out of the tree unless given `.id(id)` (text) or
  `.heading(id, level)`. The id must be unique among its siblings and the
  same every frame; GPUI drops a repeated id and asserts in debug builds.
- The palette's category names and section titles are headings (levels 1
  and 2), read before the blocks under them.
- The canvas lists each strand's blocks, named by their labels and slot
  values, mouth blocks a level deeper. Each block holds its value slots as
  text boxes or combo boxes, named by the label left of them, and a
  reader's click on one presses it. Up, Down, Home and End move a current
  block (`current_block`, `set_current_block`), outlined while the keyboard
  chose it, and Enter edits its first slot. Moving blocks from the keyboard
  and comments are not exposed yet.

Where the GPUI kit looks better than Qt it keeps that look: tooltips use the
theme tokens, separators use `border` (Qt's `borderSoft` vanishes on
`panelRaised`), a danger button never takes the accent fill, the progress bar
sweeps while indeterminate, and a list shows its focus ring only for the
keyboard.

The palette groups blocks by category. Give it `sections` to order them
within one: `[{category, title, action, items}]`, where `items` names
instruction types and ops plus `@variables`, `@lists` or `@dicts`, and
`action` (`makeVariable`, `makeList`, `makeDict`) puts that button by the
title. Any other `action` is the host's own: `actionText` labels the button and
a click sends `sectionActionRequested(action)`. Blocks no section names join an untitled section at the end of their
category; without `sections`, variables, lists and dicts still get their own.

The built-in categories are Events, Flow, Data and Operators, then Custom.
`appCategories: [{id, name, icon, after}]` adds the host's own: one with
`after` sits behind that category, the rest go before Custom.
`accordionCategory` names the one the accordion layout opens on.

Fresh values come from the core: `BlockRegistry.freshValue(kind, names)` for
an operator, `BlockRegistry.freshCallArgs(definition)` for a custom block
call. Don't keep operator defaults in QML; change the Rust `default_args`
and re-bless the generated tables (`BLESS=1`, see `qml/README.md`).

Make a Block is `BlockDefinitionEditor`: set `allowBranches`,
`allowReporterBranches` (off when only command blocks may have branches),
`allowDefaults`, `allowCustomColor` and `shapes` to what the runtime can
run, `load(def)` or `reset()`, and send its `createRequested(draft)` /
`editRequested(blockId, draft)` to `BlockGraph::create_block`/`update_block`
plus `set_block_details` for the identifier, description and icon. The core
reconciles every call site, branch bodies included.

## Reproducible runs

`blockstitch_core::sources` is where fresh ids, `pick random` and `current
(time)` come from. The default is a v4 uuid, the thread rng and the local
clock. A replay test or a page compared against the app installs
deterministic ones for its thread:

```rust
use blockstitch_core::sources::{Seeded, with_sources};
let clock = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap().and_hms_opt(12, 0, 0).unwrap();
let trace = with_sources(Seeded::new(42, clock), || run_the_script());
```

`set_sources(Some(Box::new(...)))` does the same until replaced, for a
session that lives across calls.

## In a browser (Qt for WebAssembly)

The page links the same core. The host crate implements
`blockstitch_ffi::Host` over its document and expands the macro once:

```rust
#[derive(Default)]
pub struct Page { doc: MyDocument, history: History<MyDocument> }

impl blockstitch_ffi::Host for Page {
    fn dispatch(&mut self, command: &str, args: &serde_json::Value) -> Result<serde_json::Value, String> {
        match command {
            "move_value" => { /* blockstitch_ffi::run_edit(&mut self.doc, ...) */ Ok(json!(null)) }
            "state" => Ok(blockstitch_core::graph::to_frontend(&self.doc).map_err(|e| e.to_string())?),
            other => Err(format!("`{other}` needs the app")), // say so, never ignore
        }
    }
}
blockstitch_ffi::export_abi!(Page);
```

Build it as a `staticlib` for `wasm32-unknown-emscripten` with
`panic = "abort"` (Qt's single-threaded wasm build uses JS exceptions, Rust's
emscripten std wasm ones; they don't link together) and link the `.a` into
the Qt executable. C++ calls `bs_session_new`, then
`bs_dispatch(handle, "{\"command\":..., \"args\":{...}}")`, which answers
`{"ok", "result", "error"}`; free every answer with `bs_string_free`
(`include/blockstitch_ffi.h`). The QML module comes from the same manifest
through `cmake/BlockstitchQml.cmake`. Blockwork's `blockwork-web` crate and
blockworked.com's `qt-demo/` (`core.cpp`, `DemoBackend.qml`) are the working
example; the site pins one Blockwork commit in `qt-demo/sources.env` and
reads blockstitch's from that commit's `Cargo.lock`.

## Names blockstitch knows

The QML draws a few instruction types itself, so a host's `InstructionKind`
must use these names (the `type` tag) and field keys for them:

| Type | Drawn as | Keys it reads |
| --- | --- | --- |
| `If`, `While` | wrap with a condition | `condition`, `body` |
| `IfElse` | two mouths, "else" between | `condition`, `then_body`, `else_body` |
| `Repeat` | wrap with a count | `count`, `body` |
| `Forever` | wrap | `body` |
| `Return`, `EscapeLoop`, `ContinueLoop` | cap (nothing snaps under) | `value` (`Return`) |
| `SetVariable`, `ChangeVariable` | the Variables palette section | `name`, `value` |
| `AddToList`, `DeleteOfList`, `DeleteAllOfList`, `ShiftList`, `InsertIntoList`, `ReplaceItemOfList`, `ReverseList` | the list blocks (rows in `defaultRows`) | `name` (the list), `value`, `index`, `amount` |
| `BlockHeader` | a custom block's definition hat | `block_id` |
| `CallBlock`, `BranchCallBlock` | a call, the second with mouths | `block_id`, `args`, `branches` |
| `RunBranch` | a call's branch placeholder | `name` |

Everything else comes from the host's rows in `BlockRegistry`, including
its triggers: a row with `shape: "header"` is a hat with nothing above it,
and the palette files it under Events unless `sections` say otherwise.
Reporters `Text`, `Number`, `Bool` and `Op` are the `Value` kinds from
`blockstitch-core`.

## Shared gestures

`editor::canvas_edit(cmd, &args)` turns the canvas commands every host spells
the same way (`CANVAS_EDIT_COMMANDS`) into an `EditCommand`. `run` hands that
command to the host's own undo-and-save edit and gives the canvas its
answer: a quiet gesture (a trash drop or keystroke aimed at a block
that is gone) answers `null`, the others pass the refusal on.
`edit_reporter_branch` uses the same translation inside a branch.

## Run marks

A host's scheduler reports what its strands do as
`diagnostics::BlockEvent`s, keyed by the authored block id and a `RunStrand`
(the document whose canvas holds the blocks, plus the host's own strand
name): `started`, `active`, `paused`, `resumed`, `error`, `ended`, `stopped`.
`BlockMarks` folds them in; `canvas(document_id)` is a `CanvasMarks` whose
JSON is what `BlockCanvas.runMarks` takes (`runningIds`, `pausedIds`,
`blockMarks`). An error mark stays until the document starts again.

### Debugger trace

Hosts can pass the same event to `diagnostics::BlockTrace::record` alongside
the caller locations and the current scope's inspector values. Use the
same runtime strand name for its checkpoints and errors, including when
several strands execute the same authored block. Each `CallSite` gives the
document id and authored instruction id of a caller, outermost first.

Entries are JSON rows, oldest first. Each has the existing `BlockEvent`
fields plus `callers` and `values`. Values use the tagged `Evaluated` form,
including the structured values the record inspector can display. Supply
redacted, JSON-compatible snapshots and keep live resources in the host.
Use the event or caller's document id to select its canvas, then pass its
block id to `revealInstruction`. Those authored ids survive saving and
reopening the document.

The host chooses the entry count and maximum UTF-8 bytes per entry. A row
that exceeds the byte limit is skipped without evicting a previous row.
The trace lives in memory and can be cleared independently of canvas
marks. Breakpoint policy, pause, stepping, time and effect cleanup stay
with the host.

## Structured reporter results

Reporters can return `Evaluated::Structured` with a `StructuredValue::Record`
or `StructuredValue::List`. The tagged wire form is
`{"kind":"Structured","value":{"label":"button","confidence":0.9}}`. Lists use
an array in `value`. Members use ordinary JSON data, so records can contain
other records and lists without a host-specific schema.

The runtime can substitute these results into value slots and pass them through
variables and reporter returns. Text slots see compact JSON. Numeric coercion
fails, empty collections are false, and equality compares structured data.
Document list and dictionary items still accept numbers and text. Keep live
resources such as frames, streams, and device handles in the host.

## Reporter branches

A custom reporter with branches (`Value::Call { branches, .. }`) draws each
branch as a mouth the user can drop blocks into. The canvas has no strand for
it, so `ValueChip.branchId` names one: `@reporter-branch:` followed by JSON
`{"location": <the reporter's ValueLocation>, "slot": <branch index>}`. That id
arrives wherever the host's command puts a strand id.

`editor::reporter_branch_ids(&args, keys)` lists them; `BranchArgKeys` names
the host's strand id arguments and the arguments that hold a `ValueLocation`
(Blockwork's are `BRANCH_ARG_KEYS` in the file below). Run the edit on a clone of
the graph between `open_reporter_branches` (each branch becomes a temporary
strand; the host's closure reads its saved JSON body as instructions) and
`close_reporter_branches` (writes each back into its reporter's
`branches[slot]`, and refuses a header there or a reporter moved into its own
branch). Commit the clone only when closing succeeds. Blockwork does this in
`blockwork-core/src/frontend/reporter_branches.rs`, which its desktop app and
its website build both call.

To read a block or value back by such an id, build a
`blockstitch_view::lookup::Lookup` over the saved strands and floating values.
Its `blocks`, `block`, `value` and `find` follow branch ids at any depth, so a
host needs no lookup of its own.

## Pins

A host pins `blockstitch-core`, `blockstitch-qml` (and `blockstitch-ffi` if
used) to one commit, and moves them together. Blockwork's
`scripts/set-blockstitch-rev.js` and Blockloom's `just blockstitch-published`
do that; Blockwork's also moves the flatpak manifest, after which its
`packaging/flatpak/cargo-sources.json` is regenerated with
`flatpak-cargo-generator`. `just blockstitch-local` builds against a sibling
checkout through an uncommitted `.cargo/config.toml`; delete it before
committing.

## Migration notes

| Old | Now |
| --- | --- |
| `BlockKind::variable_target_mut` / `list_target_mut` / `dict_target_mut` | removed; implement `visit_refs_mut` (one call per name, any number) |
| `uuid`/`rand`/`chrono::Local` called directly by the core | `blockstitch_core::sources` (default unchanged) |
| Host-side value move as take then put (two undo steps) | `EditCommand::MoveValue` (`move_value`), one step |
| One `remove_instruction` per block of a trashed tail | `RemoveInstructions { count }` |
| QML `refreshIds` / `regenerateIds` on paste | `PasteFragment` / `DuplicateInstruction` in the core, fresh ids |
| JSON heuristics flattening `{id, kind}` objects for the frontend | `graph::to_frontend` / `from_frontend` |
| Operator default args in each app's QML | `operator_descriptors()` and generated `BlockRegistry` tables |
| Battery/clipboard reporters, recording menu and automation icons in the shared registry | registered by Blockwork (`registerIcons`, `blockMenu`, `strandMark` with `BlockCanvas.markedStrandId`) |
| Icons only Blockwork's blocks drew (battery, clipboard, terminal, ...) in `Icons.qml` | the host passes its own set to `Icons.add` |
| `reporter_branch_ids(&args)` guessing Blockwork's argument names | `reporter_branch_ids(&args, BranchArgKeys { .. })` |
| `BlockRegistry.runningIds`, `breakpointIds`, `pausedIds`, `blockMarks`, `markClicked`, `breakpointClicked` | the same names on `BlockCanvas` (held per canvas in its `CanvasState`) |
| Types named `When...` drawn as headers, `Wait` as a control block | the host's row says `shape: "header"`; `sections` or `extraCategories` place `Wait` |
| `BwButton`, `BwCheckBox`, `BwComboBox`, `BwDialog`, `BwMenu`, `BwMenuItem`, `BwSlider`, `BwSwitch`, `BwTextField` | `StitchButton`, `StitchCheckBox`, ... (same API) |
| Each app's palette drag code | `PaletteDragController` |
| Each app's Make a Block dialog | `BlockDefinitionEditor` |
| Each app's custom-call argument builder | `BlockRegistry.freshCallArgs` |
| A GPUI host wrapping kit controls in its own AccessKit nodes | the kit's own nodes; name them with `set_accessible_name` and drop the wrapper |
| A GPUI host fading a disabled button's label itself | the kit fades it (and `StitchButton` in Qt); drop the extra opacity |
| QML file lists in `build.rs` and the site's CMake | `qml/module.json` |
| `blockstitch-ffi` ABI v1 (a fixed stand-in document) | ABI v2: `Host` + `export_abi!` |
| `BlockRegistry.recordingTargets`, `BlockCanvas.recordingTargetId`, `recordingTargetRequested` | a host `blockMenu` item; `BlockCanvas.markedStrandId` + `BlockRegistry.strandMark` for the badge |
| Each host deriving running, paused and error marks for its canvas | `diagnostics::BlockMarks` from `BlockEvent`s; bind `BlockCanvas.runMarks` |
| Each host parsing `remove_instruction`, `duplicate_instruction`, `edit_value_field` and `move_value` arguments | `editor::canvas_edit(cmd, &args)`: `run` it through the host's edit |

Saved files are unchanged except that custom block definitions now always
carry `identifier`, `description` and `icon` (empty when unset); files
without them load.

## Known limits

- `BlockRegistry` is one per QML engine, so two canvases in one engine share
  their vocabulary, menus, the list/variable names dropdowns offer, and
  click-to-preview (each request is keyed, so answers reach the right chip).
  Run and debug marks are per canvas (`CanvasState`).
- `Value::Call::branches` is opaque JSON; ids inside it aren't renamed on
  paste, and a host has to route reporter-branch edits itself (see above).
- A panic in the browser core aborts the module; the page offers a reload.

### Custom block UI metadata

Inputs now have an optional `ui: Option<InputUi>` field; Rust construction sites
add `ui: None` to retain previous behavior. Exhaustive `BlockPiece` matches must
handle `Button {id, text, title, inputs}`. Buttons are presentation only: keep
filtering `Input` for arguments and `Branch` for callback bodies. Existing JSON
definitions need no migration. Hosts that version saved files should advance
that version so older builds refuse new button pieces clearly.
