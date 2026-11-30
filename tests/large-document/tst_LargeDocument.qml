import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0

Item {
    id: scene
    width: 1280
    height: 800

    Component {
        id: canvasComponent
        BlockCanvas { width: 960; height: scene.height }
    }
    PalettePanel {
        id: palette
        x: 960
        width: 320
        height: scene.height
        layout: "chips"
    }
    SignalSpy { id: edits; signalName: "valueEdited" }

    TestCase {
        name: "LargeDocument"
        when: windowShown

        property var fixture

        function initTestCase() {
            const request = new XMLHttpRequest();
            request.open("GET", Qt.resolvedUrl("frontend.json"), false);
            request.send();
            fixture = JSON.parse(request.responseText);
        }

        function open(canvas) {
            canvas.blockDefinitions = fixture.original.block_defs;
            canvas.strands = fixture.original.strands;
        }

        function block(canvas, id) {
            return canvas.findBlockItem(canvas.workspaceItem, id);
        }

        function nestedInput(item) {
            if (!item.visible)
                return null;
            if (item.canExpand !== undefined && item.selectByMouse !== undefined)
                return item;
            for (const child of item.children || []) {
                const input = nestedInput(child);
                if (input)
                    return input;
            }
            return null;
        }

        function test_canvasLoad() {
            const canvas = createTemporaryObject(canvasComponent, scene);
            const start = Date.now();
            open(canvas);
            verify(block(canvas, fixture.source));
            const first = Date.now() - start;
            verify(canvas.pendingBuilds() > 0);
            tryVerify(() => canvas.pendingBuilds() === 0, 30000);
            const drained = Date.now() - start;
            verify(block(canvas, fixture.header));
            console.log("qml load_visible_ms=" + first + " load_drain_ms=" + drained);
        }

        function test_referenceAndEdit() {
            const canvas = createTemporaryObject(canvasComponent, scene);
            open(canvas);
            const source = block(canvas, fixture.source);
            verify(source);
            compare(source.instruction.block_id, fixture.definition);
            compare(block(canvas, fixture.header), null);
            const coldStart = Date.now();
            const header = canvas.strands.find(s => s.instructions[0].block_id === source.instruction.block_id).instructions[0];
            verify(canvas.revealInstruction(header.id));
            const cold = Date.now() - coldStart;
            compare(header.id, fixture.header);
            verify(block(canvas, fixture.header));
            compare(canvas.canvasState.flashId, fixture.header);
            verify(canvas.pendingStrands() > 0);
            const pendingAfterReveal = canvas.pendingBuilds();
            const warmStart = Date.now();
            verify(canvas.revealInstruction(header.id));
            const warm = Date.now() - warmStart;

            verify(canvas.revealInstruction(fixture.source));
            edits.target = canvas;
            edits.clear();
            const input = nestedInput(source);
            verify(input, "typed argument in the nested call");
            input.forceActiveFocus();
            input.selectAll();
            keyClick(Qt.Key_4);
            keyClick(Qt.Key_2);
            keyClick(Qt.Key_Return);
            tryCompare(edits, "count", 1);
            const [location, text] = edits.signalArguments[0];
            compare(text, "42");
            compare(location.strand_id, "strand-0");
            compare(location.field_id, "CallArg:0");
            compare(location.index, [{index: 1, slot: 0}, {index: 0, slot: 0}, {index: 0}]);

            const edit = applyAndRead(canvas, fixture.edited, 42);
            const undo = applyAndRead(canvas, fixture.original, 0);
            const redo = applyAndRead(canvas, fixture.edited, 42);
            console.log("qml reference_cold_ms=" + cold + " reference_warm_ms=" + warm
                        + " pending_after_reveal=" + pendingAfterReveal + " edit_publish_ms=" + edit
                        + " undo_publish_ms=" + undo + " redo_publish_ms=" + redo);
        }

        function applyAndRead(canvas, document, value) {
            const start = Date.now();
            canvas.strands = document.strands;
            const item = block(canvas, fixture.source);
            compare(item.instruction.args[0].value, value);
            compare(item.instruction.block_id, fixture.definition);
            return Date.now() - start;
        }

        function test_paletteSearch() {
            palette.blockDefinitions = fixture.original.block_defs;
            tryCompare(palette, "pendingEntries", 0, 30000);
            const start = Date.now();
            palette.searchText = fixture.query;
            const matches = palette.blockDefinitions.filter(def => palette.matches(palette.customLabel(def)));
            const elapsed = Date.now() - start;
            compare(matches.map(def => def.id), [fixture.definition]);
            verify(!palette.noResults);
            console.log("qml palette_exact_ms=" + elapsed);
        }
    }
}
