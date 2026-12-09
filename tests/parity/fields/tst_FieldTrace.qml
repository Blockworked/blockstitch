import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0

Item {
    id: root
    width: 900
    height: 560
    property var block: ({ id: "field-block", type: "TestFields" })
    property var edits: []
    property var paletteEdits: []
    property var paletteDrag: null
    property var paletteActivation: null
    property var keyRequests: []
    property int paletteKeyRequests: 0
    readonly property var row: ({
        head: [{ kind: "label", text: "find" }],
        components: [{ key: "pick", label: "which match", icon: "list-ordered",
            fresh: { mode: "Nth", index: { kind: "Number", value: 1 } },
            pieces: [{ kind: "dropdown", key: "pick", index: "mode", options: [
                { value: "Nth", label: "number" }, { value: "NearMouse", label: "nearest mouse" }
            ] }, { kind: "text", key: "pick", index: "note", placeholder: "Note" }]
        }]
    })

    BlockCanvas {
        id: canvas
        anchors.fill: parent
        lazyStrands: false
        strands: [{ id: "strand", x: 40, y: 40, instructions: [root.block] }]
        onInstructionEdited: (strand, path, instruction) => {
            root.edits.push({ strand: strand, path: path, instruction: instruction });
            Qt.callLater(() => root.block = instruction);
        }
        onKeyCaptureRequested: (strand, path, field) => root.keyRequests.push({
            kind: "Field", strand_id: strand, index: path, field_id: field, path: []
        })
    }

    PaletteBlock {
        id: entry
        x: 50
        y: 430
        instruction: ({ type: "TestFields" })
        spec: ({ kind: "instruction", type: "TestFields", instruction: instruction })
        onInstructionEdited: instruction => root.paletteEdits.push(instruction)
        onDragStarted: (spec, x, y, offsetX, offsetY) => root.paletteDrag = spec.instruction
        onActivated: root.paletteActivation = instruction
        onKeyCaptureRequested: ++root.paletteKeyRequests
    }

    PaletteValue {
        id: operatorEntry
        x: 420
        y: 430
        visible: false
        spec: ({ kind: "value", value: valueData })
        onDragStarted: spec => root.paletteDrag = spec.value
        onActivated: root.paletteActivation = valueData
    }

    TestCase {
        name: "FieldTrace"
        when: windowShown

        function test_instruction_value_draft_reaches_drag_and_activation() {
            const row = { head: [{ kind: "label", text: "wait" },
                { kind: "value", key: "time", field: "Time" }] };
            const authoredRow = JSON.parse(JSON.stringify(row));
            const before = { id: "palette-TestInlineValue", type: "TestInlineValue", time: { kind: "Number", value: 7 } };
            BlockRegistry.registerRows({ TestInlineValue: row });
            entry.instruction = before;
            root.paletteEdits = [];
            root.paletteDrag = null;
            root.paletteActivation = null;
            const leaf = () => find(entry, child => child.visible && child.text === "7"
                && typeof child.selectAll === "function");
            tryVerify(() => !!leaf());
            const input = leaf();
            input.forceActiveFocus();
            input.selectAll();
            keyClick(Qt.Key_2);
            keyClick(Qt.Key_1);
            keyClick(Qt.Key_Return);
            tryCompare(root.paletteEdits, "length", 1);
            mousePress(entry, 10, entry.height / 2);
            mouseMove(entry, 420, -30, 20);
            mouseRelease(entry, 420, -30);
            tryVerify(() => root.paletteDrag !== null);
            mouseDoubleClickSequence(entry, 10, entry.height / 2);
            tryVerify(() => root.paletteActivation !== null);
            compare(before.time.value, 7);
            compare(root.paletteDrag.time.value, 21);
            compare(root.paletteActivation, root.paletteDrag);
            console.log("PARITY-INSTRUCTION-DRAFT " + JSON.stringify({
                row: authoredRow, before: before, change: "21", dragged: root.paletteDrag,
                activated: root.paletteActivation, changes: root.paletteEdits
            }));
            entry.instruction = { type: "TestFields" };
            root.paletteEdits = [];
            root.paletteDrag = null;
            root.paletteActivation = null;
        }

        function test_operator_draft_reaches_drag_and_activation() {
            const before = { kind: "Op", op: "Div", args: [
                { kind: "Number", value: 0 }, { kind: "Number", value: 5 }
            ], saved: { kind: "Number", value: 42 } };
            operatorEntry.valueData = before;
            operatorEntry.visible = true;
            const leaf = () => find(operatorEntry, child => child.visible && child.text === "0"
                && typeof child.selectAll === "function");
            tryVerify(() => !!leaf());
            const input = leaf();
            const changes = [];
            const changed = value => changes.push(value);
            operatorEntry.valueEdited.connect(changed);
            input.forceActiveFocus();
            input.selectAll();
            keyClick(Qt.Key_2);
            keyClick(Qt.Key_0);
            keyClick(Qt.Key_0);
            keyClick(Qt.Key_Return);
            tryCompare(changes, "length", 1);
            root.paletteDrag = null;
            root.paletteActivation = null;
            mousePress(operatorEntry, 2, operatorEntry.height / 2);
            mouseMove(operatorEntry, 190, -40, 20);
            mouseRelease(operatorEntry, 190, -40);
            tryVerify(() => root.paletteDrag !== null);
            mouseDoubleClickSequence(operatorEntry, 2, operatorEntry.height / 2);
            tryVerify(() => root.paletteActivation !== null);
            operatorEntry.valueEdited.disconnect(changed);
            operatorEntry.visible = false;
            compare(before.args[0].value, 0);
            compare(root.paletteDrag.args[0].value, 200);
            compare(root.paletteActivation, root.paletteDrag);
            console.log("PARITY-OPERATOR-DRAFT " + JSON.stringify({
                before: before, change: "200", dragged: root.paletteDrag,
                activated: root.paletteActivation, changes: changes
            }));
        }

        function find(item, matches) {
            if (matches(item)) return item;
            for (const child of item.children || []) {
                const found = find(child, matches);
                if (found) return found;
            }
            return null;
        }

        function test_add_change_and_remove_component() {
            Motion.durationScale = 0;
            const authoredRow = JSON.parse(JSON.stringify(root.row));
            BlockRegistry.registerRows({ TestFields: root.row });
            tryVerify(() => !!findChild(canvas, "addComponentButton"));
            const plus = findChild(canvas, "addComponentButton");
            mouseClick(plus);
            const menu = findChild(plus, "addComponentMenu");
            tryCompare(menu, "opened", true);
            mouseClick(menu.itemAt(0));
            tryCompare(root.edits, "length", 1);
            tryVerify(() => !!find(canvas, child => child.choices && child.chosen === 0));
            const dropdown = find(canvas, child => child.choices && child.chosen === 0);
            mouseClick(dropdown);
            tryCompare(dropdown.popup, "opened", true);
            keyClick(Qt.Key_Down);
            keyClick(Qt.Key_Return);
            tryCompare(root.edits, "length", 2);
            verify(root.block.pick.mode === "NearMouse");
            const text = find(canvas, child => child.placeholderText === "Note");
            verify(text);
            mouseClick(text);
            keyClick(Qt.Key_Z);
            mouseClick(root, 800, 440);
            tryCompare(root.edits, "length", 3);
            mouseClick(findChild(canvas, "removeComponentButton"));
            tryCompare(root.edits, "length", 4);
            console.log("PARITY-FIELDS " + JSON.stringify({ row: authoredRow, edits: root.edits }));
        }

        function test_palette_draft_is_used_for_drag_and_activation() {
            Motion.durationScale = 0;
            BlockRegistry.registerRows({ TestFields: root.row });
            tryVerify(() => !!findChild(entry, "addComponentButton"));
            const plus = findChild(entry, "addComponentButton");
            mouseClick(plus);
            const menu = findChild(plus, "addComponentMenu");
            tryCompare(menu, "opened", true);
            mouseClick(menu.itemAt(0));
            tryCompare(root.paletteEdits, "length", 1);
            const text = find(entry, child => child.placeholderText === "Note");
            verify(text);
            mouseClick(text);
            keyClick(Qt.Key_Z);
            compare(root.paletteEdits.length, 1);
            mousePress(entry, 10, entry.height / 2);
            mouseMove(entry, 420, -30, 20);
            mouseRelease(entry, 420, -30);
            tryVerify(() => root.paletteDrag !== null);
            tryCompare(root.paletteEdits, "length", 2);
            mouseDoubleClickSequence(entry, 10, entry.height / 2);
            tryVerify(() => root.paletteActivation !== null);
            console.log("PARITY-PALETTE-FIELDS " + JSON.stringify({
                edits: root.paletteEdits, dragged: root.paletteDrag, activated: root.paletteActivation
            }));
        }

        function test_z_key_capture_owns_the_press() {
            const row = { head: [{ kind: "label", text: "key" },
                { kind: "value", key: "key", field: "Key", keyCapture: true }] };
            const authoredRow = JSON.parse(JSON.stringify(row));
            const instruction = { id: "field-block", type: "TestKey", key: { kind: "Text", value: "a" } };
            BlockRegistry.registerRows({ TestKey: row });
            root.block = instruction;
            entry.instruction = instruction;
            const moves = [[80, 80], [-80, -80], [0, 0]];
            const gestures = [];
            tryVerify(() => !!find(canvas, child => child.chip && child.chip.keyMode));
            for (const move of moves) {
                root.paletteKeyRequests = 0;
                for (const target of [canvas, entry]) {
                    const key = find(target, child => child.chip && child.chip.keyMode);
                    verify(key);
                    const x = key.width / 2;
                    const y = key.height / 2;
                    if (move[0] || move[1])
                        mouseDrag(key, x, y, move[0], move[1], Qt.LeftButton, Qt.NoModifier, 20);
                    else
                        mouseClick(key, x, y);
                }
                gestures.push({ move: move, canvas: root.keyRequests.splice(0), palette: root.paletteKeyRequests });
            }
            compare(gestures[0].canvas.length, 0);
            compare(gestures[1].palette, 0);
            compare(gestures[2].canvas.length, 1);
            compare(gestures[2].palette, 1);
            console.log("PARITY-KEY-FIELDS " + JSON.stringify({
                row: authoredRow, instruction: instruction, gestures: gestures
            }));
        }

        function test_z_text_selection_and_background_pan() {
            const row = { head: [{ kind: "label", text: "text" }, { kind: "text", key: "text", placeholder: "Selection" }] };
            const authoredRow = JSON.parse(JSON.stringify(row));
            const instruction = { id: "field-block", type: "TestSelection", text: "hello there world" };
            BlockRegistry.registerRows({ TestSelection: row });
            root.block = instruction;
            tryVerify(() => !!find(canvas, child => child.placeholderText === "Selection"));
            const text = find(canvas, child => child.placeholderText === "Selection");
            const flick = find(canvas, child => child.flickableDirection !== undefined && child.contentY !== undefined);
            const before = { x: flick.contentX, y: flick.contentY, edits: root.edits.length };
            const selection = { start: [10, text.height / 2], step: [4, 8], count: 10 };
            mousePress(text, ...selection.start);
            for (let i = 1; i <= selection.count; ++i)
                mouseMove(text, selection.start[0] + i * selection.step[0], selection.start[1] + i * selection.step[1]);
            mouseRelease(text, 50, selection.start[1] + 80);
            selection.selected = text.selectedText.length > 0;
            selection.panned = flick.contentX !== before.x || flick.contentY !== before.y;
            const pan = { start: [600, 480], step: [0, -10], count: 10 };
            mousePress(canvas, ...pan.start);
            for (let i = 1; i <= pan.count; ++i)
                mouseMove(canvas, pan.start[0] + i * pan.step[0], pan.start[1] + i * pan.step[1]);
            mouseRelease(canvas, 600, 380);
            pan.direction = Math.sign(flick.contentY - before.y);
            verify(selection.selected);
            verify(!selection.panned);
            compare(pan.direction, 1);
            console.log("PARITY-FIELD-PAN " + JSON.stringify({
                row: authoredRow, instruction: instruction, selection: selection, pan: pan,
                edits: root.edits.slice(before.edits)
            }));
        }

        function test_z_settings_draft() {
            const definition = { id: "settings-call", shape: "Normal", pieces: [
                { kind: "Label", id: "label", text: "configure" },
                { kind: "Input", id: "mode", name: "Mode" },
                { kind: "Input", id: "count", name: "Count", ui: { screen_only: true } },
                { kind: "Button", id: "options", text: "Options", title: "Configure", inputs: ["count"] }
            ] };
            const instruction = { id: "field-block", type: "CallBlock", block_id: definition.id, args: [
                { kind: "Text", value: "before" }, { kind: "Number", value: 5 }
            ] };
            canvas.blockDefinitions = [definition];
            root.block = instruction;
            tryVerify(() => !!findChild(canvas, "blockScreenButton_options"));
            const owner = find(canvas, child => child.instruction && child.instruction.id === instruction.id
                && typeof child.openCustomScreen === "function");
            verify(owner);
            const start = root.edits.length;
            mouseClick(findChild(owner, "blockScreenButton_options"));
            tryVerify(() => !!findChild(owner, "blockSettingsDialog"));
            const screen = findChild(owner, "blockSettingsDialog");
            tryCompare(screen, "opened", true);
            screen.setValue("count", { kind: "Number", value: 12 });
            const updated = JSON.parse(JSON.stringify(instruction));
            updated.args[1].value = 7;
            root.block = updated;
            tryVerify(() => !!findChild(screen, "applyBlockSettings"));
            mouseClick(findChild(screen, "applyBlockSettings"));
            verify(screen.errorText.length > 0);
            compare(root.edits.length, start);
            const unrelated = JSON.parse(JSON.stringify(instruction));
            unrelated.args[0].value = "unrelated";
            root.block = unrelated;
            mouseClick(findChild(screen, "applyBlockSettings"));
            tryCompare(root.edits, "length", start + 1);
            console.log("PARITY-SETTINGS " + JSON.stringify({
                definition: definition, instruction: instruction, stale: updated, unrelated: unrelated,
                error: screen.errorText, change: "12", edits: root.edits.slice(start)
            }));
            tryVerify(() => !findChild(owner, "blockSettingsDialog"));
        }

        function test_z_settings_nested_reporter() {
            const definition = { id: "nested-settings", shape: "Normal", pieces: [
                { kind: "Label", id: "label", text: "configure" },
                { kind: "Input", id: "count", name: "Count", ui: { screen_only: true } },
                { kind: "Button", id: "options", text: "Options", title: "Configure", inputs: ["count"] }
            ] };
            const number = n => ({ kind: "Number", value: n });
            const instruction = { id: "field-block", type: "CallBlock", block_id: definition.id, args: [{
                kind: "Op", op: "Add", args: [
                    { kind: "Op", op: "Mul", args: [number(1), number(2)], saved: number(40) }, number(3)
                ], saved: number(99)
            }] };
            canvas.blockDefinitions = [definition];
            root.block = instruction;
            tryVerify(() => !!findChild(canvas, "blockScreenButton_options"));
            const owner = find(canvas, child => child.instruction && child.instruction.id === instruction.id
                && typeof child.openCustomScreen === "function");
            verify(owner);
            const start = root.edits.length;
            mouseClick(findChild(owner, "blockScreenButton_options"));
            tryVerify(() => !!findChild(owner, "blockSettingsDialog"));
            const screen = findChild(owner, "blockSettingsDialog");
            tryCompare(screen, "opened", true);
            const leaf = () => find(screen.contentItem, child => child.visible && child.text === "2"
                && typeof child.selectAll === "function");
            tryVerify(() => !!leaf());
            const input = leaf();
            input.forceActiveFocus();
            tryCompare(input, "activeFocus", true);
            input.selectAll();
            keyClick(Qt.Key_8);
            compare(input.text, "8");
            compare(root.edits.length, start);
            mouseClick(findChild(screen, "applyBlockSettings"));
            tryCompare(root.edits, "length", start + 1);
            compare(root.edits[start].instruction.args[0].args[0].args[1].value, 8);
            console.log("PARITY-NESTED-SETTINGS " + JSON.stringify({
                definition: definition, instruction: instruction, path: [0, 1], change: "8",
                edits: root.edits.slice(start)
            }));
            tryVerify(() => !findChild(owner, "blockSettingsDialog"));
        }

        function test_z_reporter_settings() {
            const definition = { id: "reporter-call", shape: "ReturnsValue", pieces: [
                { kind: "Label", id: "label", text: "reporter" },
                { kind: "Input", id: "enabled", name: "Enabled", value_type: "Bool" },
                { kind: "Input", id: "mode", name: "Mode", ui: { choices: [
                    {label: "Fast", value: "fast"}, {label: "Careful", value: "careful"}
                ] } },
                { kind: "Button", id: "options", text: "Options", title: "Configure", inputs: ["enabled", "mode"] }
            ] };
            const floating = { id: "reporter", x: 40, y: 100, value: {
                kind: "Call", block_id: definition.id, saved: { kind: "Number", value: 99 },
                args: [BlockRegistry.componentValue(false), { kind: "Text", value: "fast" }]
            } };
            canvas.blockDefinitions = [definition];
            canvas.floatingValues = [floating];
            const edits = [];
            BlockRegistry.valueReplacementHandler = (location, value) => edits.push({ location: location, value: value });
            tryVerify(() => !!findChild(canvas, "customSettingsButton"));
            const owner = find(canvas, child => child.valueData && child.valueData.block_id === definition.id
                && typeof child.openCustomScreen === "function");
            verify(owner);
            mouseClick(findChild(owner, "customSettingsButton"));
            tryVerify(() => !!findChild(owner, "blockSettingsDialog"));
            const screen = findChild(owner, "blockSettingsDialog");
            tryCompare(screen, "opened", true);
            const control = name => find(screen.contentItem, child => child.visible && child.objectName === name);
            tryVerify(() => !!control("blockSettingsBoolean"));
            mouseClick(control("blockSettingsBoolean"));
            const choices = control("blockSettingsChoice");
            mouseClick(choices);
            tryCompare(choices.popup, "opened", true);
            keyClick(Qt.Key_Down);
            keyClick(Qt.Key_Return);
            mouseClick(findChild(screen, "applyBlockSettings"));
            tryCompare(edits, "length", 1);
            BlockRegistry.valueReplacementHandler = null;
            compare(edits[0].value.saved.value, 99);
            compare(edits[0].value.args[0].op, "True");
            compare(edits[0].value.args[1].value, "careful");
            console.log("PARITY-REPORTER-SETTINGS " + JSON.stringify({ definition: definition, floating: floating, edits: edits }));
            canvas.floatingValues = [];
        }
    }
}
