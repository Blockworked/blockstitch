import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0
import "../dump.js" as Dump

// Moves the pointer over a grid of points on each document, dark and light,
// on a real BlockCanvas and records every block silhouette painted after each
// move (its box, outline color and paint order), so hovering lights the same
// blocks and chips and lifts them the same. One "PARITY-HOVER {json}" line per document and mode.
Item {
    id: root
    width: 1000; height: 560

    BlockCanvas {
        id: canvas
        width: 900; height: 560
        lazyStrands: false
    }

    TestCase {
        name: "HoverTrace"
        when: windowShown

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }
        function surfaces() {
            return Dump.scene(root, root.Window.window, [canvas.workspaceItem]).items
                // What shows: QML here paints off-screen strands too.
                .filter(i => i.surface && i.x < canvas.width && i.y < canvas.height && i.x + i.w > 0 && i.y + i.h > 0)
                .map(i => [i.x, i.y, i.w, i.h, i.stroke]);
        }

        function test_trace() {
            Motion.durationScale = 0;
            for (const mode of ["dark", "light"]) {
                Theme.mode = mode;
                for (const name of ["basic", "pieces", "custom"]) {
                    const doc = read(Qt.resolvedUrl("../docs/" + name + ".json"));
                    BlockRegistry.registerRows(doc.rows || {});
                    BlockRegistry.registerOperators(doc.operators || {});
                    canvas.variables = doc.variables || [];
                    canvas.lists = doc.lists || [];
                    canvas.blockDefinitions = doc.definitions || [];
                    canvas.strands = [];
                    wait(0);
                    canvas.strands = JSON.parse(JSON.stringify(doc.strands));
                    wait(50);
                    mouseMove(root, 950, 300);
                    wait(0);
                    const o = canvas.workspaceItem.mapToItem(root, canvas.originOffsetX, canvas.originOffsetY);
                    // What every move is compared against: nothing lit.
                    const rest = surfaces();
                    const points = [];
                    for (let y = 6; y < 560; y += 16) {
                        for (let x = 6; x < 900; x += 16) {
                            mouseMove(root, x, y);
                            // Only the silhouettes not painted at rest, with
                            // where each falls in paint order, to keep it small.
                            const still = new Set(rest.map(r => JSON.stringify(r)));
                            const lit = [];
                            surfaces().forEach((s, i) => { if (!still.has(JSON.stringify(s))) lit.push(s.concat([i])); });
                            points.push(lit.length ? { at: [x, y], lit: lit } : { at: [x, y] });
                        }
                    }
                    mouseMove(root, 950, 300);
                    // One line per document: a log line stops at 2 MB.
                    console.log("PARITY-HOVER " + JSON.stringify({ doc: name, mode: mode, origin: [o.x, o.y], rest: rest, points: points }));
                }
            }
            Theme.mode = "";
        }
    }
}
