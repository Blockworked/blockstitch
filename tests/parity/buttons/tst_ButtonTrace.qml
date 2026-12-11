import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0

// Clicks and drags every action button piece (BlockPiece's buttonPiece, no
// custom screen) on a real BlockCanvas, at two zooms, and records the signals
// each gesture sent. One "PARITY-BUTTONS {json}" line per zoom.
Item {
    id: root
    width: 1000; height: 700

    BlockCanvas {
        id: canvas
        width: 900; height: 700
        lazyStrands: false
    }

    TestCase {
        name: "ButtonTrace"
        when: windowShown

        property var sent: []

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }
        function plain(v) { return JSON.parse(JSON.stringify(v)); }
        function buttons() {
            const out = [];
            (function walk(item) {
                if (!item || !item.visible) return;
                if (String(item.objectName).startsWith("blockScreenButton_") && item.activate !== undefined)
                    out.push(item);
                for (let i = 0; i < item.children.length; ++i) walk(item.children[i]);
            })(canvas.workspaceItem);
            return out;
        }

        function test_trace() {
            Motion.durationScale = 0;
            canvas.pieceActionRequested.connect((a, s, p, i) => sent.push(["pieceActionRequested", a, s, plain(p), plain(i)]));
            canvas.strandMoved.connect((s, x, y) => sent.push(["strandMoved", s, x, y]));
            canvas.instructionSplit.connect((s, p, x, y) => sent.push(["instructionSplit", s, plain(p), x, y]));
            canvas.blockDragOutside.connect((s, p, n, x, y) => sent.push(["blockDragOutside", s, plain(p), n, x, y]));
            const doc = read(Qt.resolvedUrl("../docs/pieces.json"));
            BlockRegistry.registerRows(doc.rows || {});
            BlockRegistry.registerOperators(doc.operators || {});
            canvas.variables = doc.variables || [];
            canvas.lists = doc.lists || [];
            for (const zoom of [1, 0.6]) {
                canvas.strands = [];
                wait(0);
                canvas.zoom = zoom;
                canvas.strands = JSON.parse(JSON.stringify(doc.strands));
                wait(50);
                const o = canvas.workspaceItem.mapToItem(root, canvas.originOffsetX, canvas.originOffsetY);
                const gestures = [];
                for (const it of buttons()) {
                    const c = it.mapToItem(root, it.width / 2, it.height / 2);
                    const at = [Math.round(c.x), Math.round(c.y)];
                    if (at[0] < 2 || at[1] < 2 || at[0] > 898 || at[1] > 698) continue;
                    // A click, a move inside it, a drag off it, and off and back.
                    const runs = [
                        { name: "tap", path: [at] },
                        { name: "inside", path: [at, [at[0] + 3, at[1] + 2], [at[0] + 6, at[1] + 3]] },
                        { name: "off", path: [at, [at[0] + 30, at[1] + 20], [at[0] + 120, at[1] + 90]] },
                        { name: "back", path: [at, [at[0] + 60, at[1] + 40], [at[0] + 1, at[1]]] }
                    ];
                    for (const g of runs) {
                        sent = [];
                        mouseMove(root, g.path[0][0], g.path[0][1]);
                        mousePress(root, g.path[0][0], g.path[0][1]);
                        for (const p of g.path.slice(1)) mouseMove(root, p[0], p[1]);
                        const end = g.path[g.path.length - 1];
                        mouseRelease(root, end[0], end[1]);
                        wait(0);
                        mouseMove(root, 950, 650);
                        const after = canvas.workspaceItem.mapToItem(root, canvas.originOffsetX, canvas.originOffsetY);
                        // A tap moves nothing, but a gesture may have: start fresh.
                        canvas.strands = JSON.parse(JSON.stringify(doc.strands));
                        wait(0);
                        gestures.push({ name: String(it.objectName), gesture: g.name, path: g.path, sent: sent, origin: [after.x, after.y] });
                    }
                }
                console.log("PARITY-BUTTONS " + JSON.stringify({ zoom: zoom, origin: [o.x, o.y], gestures: gestures }));
            }
            canvas.zoom = 1;
        }
    }
}
