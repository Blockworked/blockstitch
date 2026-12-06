import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0
import "../dump.js" as Dump

// Drags values (reporters) around a real BlockCanvas as value/script.json
// says and prints every signal each gesture sends as one "PARITY-VALUE
// {json}" line. The document never changes, so each gesture starts from the
// same canvas.
Item {
    id: root
    // Wider than the canvas, so a drop outside it still lands in the window.
    width: 1000; height: 560

    property var doc: null
    property var log: []

    BlockCanvas {
        id: canvas
        width: 900; height: 560
        lazyStrands: false
        onStrandMoved: (id, x, y) => root.log.push({ kind: "strandMoved", strand: id, x: x, y: y })
        onInstructionSplit: (id, path, x, y) => root.log.push({ kind: "instructionSplit", strand: id, path: path, x: x, y: y })
        onValueMoveRequested: (from, to, x, y, origin) => root.log.push({ kind: "valueMoveRequested", from: from, to: to, x: x, y: y, origin: origin })
        onFloatingValueMoved: (id, x, y) => root.log.push({ kind: "floatingValueMoved", floating: id, x: x, y: y })
        onValueDragOutside: (location, value, sx, sy) => root.log.push({ kind: "valueDragOutside", location: location, value: value })
    }

    TestCase {
        name: "ValueTrace"
        when: windowShown

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }

        function test_trace() {
            Motion.durationScale = 0;
            const script = read(Qt.resolvedUrl("script.json"));
            const out = [];
            let n = 0;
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
                    // Fresh blocks each time, so a settling drop lets go and
                    // no text field keeps its focus or scroll from the last one.
                    canvas.strands = [];
                    wait(0);
                    canvas.strands = JSON.parse(JSON.stringify(doc.strands));
                    canvas.endSettle();
                    // A field typed into by the last gesture lets go.
                    root.forceActiveFocus();
                    wait(300);
                    root.log = [];
                    const [fx, fy] = g.from, [tx, ty] = g.to;
                    // Where document (0, 0) sits in the window as the press lands.
                    const o = canvas.workspaceItem.mapToItem(root, canvas.originOffsetX, canvas.originOffsetY);
                    // Hover the press point first, so no block stays hovered
                    // from the last gesture.
                    mouseMove(root, fx, fy);
                    mousePress(root, fx, fy, Qt.LeftButton);
                    const steps = 8;
                    for (let i = 1; i <= steps; ++i)
                        mouseMove(root, fx + (tx - fx) * i / steps, fy + (ty - fy) * i / steps, -1, Qt.LeftButton);
                    // Every few gestures, what the canvas paints mid-drag.
                    let scene = null;
                    if (n++ % 7 === 0) {
                        wait(0);
                        scene = Dump.scene(root, root.Window.window, [canvas.workspaceItem]).items
                            .filter(i => i.kind !== "image");
                    }
                    mouseRelease(root, tx, ty, Qt.LeftButton);
                    out.push({ doc: run.doc, origin: [o.x, o.y], from: g.from, to: g.to, edits: root.log, scene: scene });
                    wait(0);
                }
            }
            console.log("PARITY-VALUE " + JSON.stringify(out));
        }
    }
}
