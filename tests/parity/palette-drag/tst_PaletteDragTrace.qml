import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0
import "../dump.js" as Dump

// Drags palette entries onto a real BlockCanvas through PaletteDragController,
// as palette-drag/script.json says (begin right of the canvas, eight moves,
// end), and prints the edit each drop submits as one "PARITY-PALETTE-DRAG
// {json}" line a gesture. The document never changes, so each gesture starts afresh.
Item {
    id: root
    width: 1000; height: 560

    property var edits: []
    property var reply: null
    property bool deferReply: false

    BlockCanvas {
        id: canvas
        width: 900; height: 560
        lazyStrands: false
    }
    PaletteDragController {
        id: controller
        anchors.fill: parent
        canvas: canvas
        holdLanding: false
        document: canvas.strands
        variables: canvas.variables
        lists: canvas.lists
        blockDefinitions: canvas.blockDefinitions
        submit: (edit, reply) => {
            root.edits.push(JSON.parse(JSON.stringify(edit)));
            if (root.deferReply) root.reply = reply;
            else reply(true);
        }
    }

    TestCase {
        name: "PaletteDragTrace"
        when: windowShown

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }
        function find(item, name) {
            if (item.objectName === name) return item;
            for (const c of item.children) {
                const f = find(c, name);
                if (f) return f;
            }
            return null;
        }
        // The palette's spec for an entry name: a block type, or "value:<json>".
        function specFor(name, doc) {
            if (name.indexOf("value:") === 0)
                return { kind: "value", value: JSON.parse(name.slice(6)) };
            if (name.indexOf("call:") === 0) {
                const def = (doc.definitions || []).find(d => d.id === name.slice(5));
                const args = BlockRegistry.freshCallArgs(def);
                const branches = (def.pieces || []).filter(p => p.kind === "Branch").length;
                const i = { id: "palette-call", type: branches ? "BranchCallBlock" : "CallBlock", block_id: def.id, args: args };
                if (branches) i.branches = Array.from({ length: branches }, () => []);
                return { kind: "custom", definition: def, instruction: i, color: def.color || Theme.block };
            }
            const ins = BlockRegistry.prefab(name) || BlockRegistry.builtinPrefab(name, doc.variables || [], doc.lists || []);
            return { kind: "instruction", type: name, instruction: ins };
        }

        function test_trace() {
            Motion.durationScale = 0;
            const script = read(Qt.resolvedUrl("script.json"));
            let n = 0;
            const ghost = find(controller, "paletteGhost");
            for (const run of script) {
                const doc = read(Qt.resolvedUrl("../docs/" + run.doc + ".json"));
                BlockRegistry.registerRows(doc.rows || {});
                BlockRegistry.registerOperators(doc.operators || {});
                canvas.variables = doc.variables || [];
                canvas.lists = doc.lists || [];
                canvas.blockDefinitions = doc.definitions || [];
                canvas.strands = doc.strands;
                wait(50);
                for (const g of run.gestures) {
                    canvas.strands = JSON.parse(JSON.stringify(doc.strands));
                    canvas.endSettle();
                    wait(0);
                    root.edits = [];
                    const spec = specFor(g.entry, doc);
                    const o = canvas.workspaceItem.mapToItem(root, canvas.originOffsetX, canvas.originOffsetY);
                    const [fx, fy] = g.from, [tx, ty] = g.to;
                    controller.begin(spec, fx, fy, g.offset[0], g.offset[1]);
                    // A real drag gets a frame before it moves: the ghost's
                    // rows lay out at polish.
                    waitForRendering(ghost, 200);
                    const steps = 8;
                    for (let i = 1; i <= steps; ++i)
                        controller.move(fx + (tx - fx) * i / steps, fy + (ty - fy) * i / steps);
                    let scene = null, at = null;
                    if (n++ % 23 === 0) {
                        waitForRendering(canvas, 200);
                        scene = Dump.scene(root, root.Window.window, [canvas.workspaceItem]).items
                            .filter(i => i.kind !== "image");
                    }
                    at = { x: ghost.x, y: ghost.y, w: ghost.width, h: ghost.height };
                    // Qt's widths for what the ghost shows.
                    const measures = Dump.geometry(ghost, true).measures;
                    controller.end(tx, ty);
                    // A dropped block's id is fresh each time.
                    const edits = root.edits.map(e => {
                        if (e.instruction) e.instruction.id = "new";
                        return e;
                    });
                    // One line a gesture: a log line has a length limit.
                    console.log("PARITY-PALETTE-DRAG " + JSON.stringify({ doc: run.doc, entry: g.entry, spec: spec, origin: [o.x, o.y], from: g.from, to: g.to,
                        offset: g.offset, ghost: at, measures: measures, edits: edits, scene: scene }));
                    wait(0);
                }
            }
            console.log("PARITY-PALETTE-DRAG-DONE");
        }

        function test_host_variable_fields() {
            const fields = { TestResponse: ["destination"] };
            const row = { head: [{ kind: "label", text: "response" }] };
            const authoredRow = JSON.parse(JSON.stringify(row));
            BlockRegistry.registerVariableFields(fields);
            BlockRegistry.registerRows({ TestResponse: row });
            const spec = { kind: "instruction", instruction: { type: "TestResponse", destination: "my variable" } };
            const from = [580, 360];
            const offset = [6, 6];
            root.edits = [];
            controller.locked = true;
            controller.begin(spec, ...from, ...offset);
            verify(!controller.active);
            verify(!controller.addAtView(spec));
            controller.locked = false;
            controller.begin(spec, ...from, ...offset);
            verify(controller.active);
            controller.locked = true;
            verify(!controller.active);
            controller.end(...from);
            compare(root.edits.length, 0);
            controller.locked = false;
            const origin = canvas.workspaceItem.mapToItem(root, canvas.originOffsetX, canvas.originOffsetY);
            verify(controller.addAtView(spec));
            canvas.variables = ["my variable"];
            verify(controller.addAtView(spec));
            compare(root.edits[0].variableToCreate, "my variable");
            compare(root.edits[1].variableToCreate, undefined);
            for (const edit of root.edits) edit.instruction.id = "new";
            console.log("PARITY-PALETTE-VARIABLE " + JSON.stringify({
                row: authoredRow, fields: fields, spec: spec, from: from, offset: offset,
                origin: [origin.x, origin.y], edits: root.edits
            }));
            canvas.variables = [];
        }

        function test_landing() {
            Motion.durationScale = 0;
            const doc = read(Qt.resolvedUrl("../docs/basic.json"));
            BlockRegistry.registerRows(doc.rows || {});
            canvas.strands = doc.strands;
            controller.holdLanding = true;
            controller.holdTimeout = 100;
            root.deferReply = true;
            const spec = specFor("Wait", doc);
            const to = [780, 480];
            const offset = [6, 6];
            const trials = [
                ["same", "accept", "publish"],
                ["publish", "accept"],
                ["reject"],
                ["switch", "accept"],
                ["timeout", "accept"]
            ];
            const traces = [];
            waitForRendering(canvas);
            const o = canvas.workspaceItem.mapToItem(root, canvas.originOffsetX, canvas.originOffsetY);
            for (const actions of trials) {
                canvas.strands = doc.strands;
                controller.documentId = "original";
                root.edits = [];
                controller.begin(spec, ...to, ...offset);
                controller.end(...to);
                compare(root.edits.length, 1);
                const edit = root.edits[0];
                compare(edit.kind, "add_strand");
                const held = [controller.holding];
                for (const action of actions) {
                    switch (action) {
                    case "same": canvas.strands = JSON.parse(JSON.stringify(doc.strands)); break;
                    case "accept": root.reply(true); break;
                    case "reject": root.reply(false); break;
                    case "publish":
                        canvas.strands = doc.strands.concat([{
                            id: "inserted", x: edit.x, y: edit.y, instructions: [edit.instruction]
                        }]);
                        break;
                    case "switch": controller.documentId = "other"; break;
                    case "timeout": tryVerify(() => !controller.holding, 1000); break;
                    }
                    held.push(controller.holding);
                }
                verify(!controller.holding);
                edit.instruction.id = "new";
                traces.push({ actions: actions, held: held, edit: edit });
            }
            root.deferReply = false;
            controller.holdLanding = false;
            controller.holdTimeout = 1500;
            console.log("PARITY-PALETTE-LANDING " + JSON.stringify({
                spec: spec, to: to, offset: offset, origin: [o.x, o.y], traces: traces
            }));
        }
    }
}
