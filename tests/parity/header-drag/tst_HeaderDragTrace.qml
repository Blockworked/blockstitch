import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0

// Taps and drags every branch piece of a custom block header's call-site
// preview (BranchHeaderPreview's pvDrag) and every parameter chip of a
// header (PaletteValue) on a real BlockCanvas, at two zooms, and records the
// signals each gesture sent: palette drag starts, moves and ends, and Run
// branch requests. One "PARITY-HEADER-DRAG {json}" line per zoom.
Item {
    id: root
    width: 1000; height: 700

    BlockCanvas {
        id: canvas
        width: 900; height: 700
        lazyStrands: false
    }

    TestCase {
        name: "HeaderDragTrace"
        when: windowShown

        property var sent: []

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }
        function plain(v) { return JSON.parse(JSON.stringify(v)); }
        // Preview pieces and header parameters, in tree order.
        function sources() {
            const out = [];
            (function walk(item) {
                if (!item || !item.visible) return;
                if (item.pieceWidth !== undefined && item.modelData !== undefined && item.modelData.n !== undefined)
                    out.push({ kind: "piece", name: item.modelData.n, item: item });
                else if (item.spec !== undefined && item.valueData !== undefined && item.dragStarted !== undefined && item.valueData.kind === "Param")
                    out.push({ kind: "param", name: item.valueData.name, item: item });
                for (let i = 0; i < item.children.length; ++i) walk(item.children[i]);
            })(canvas.workspaceItem);
            return out;
        }

        function test_trace() {
            Motion.durationScale = 0;
            canvas.paletteDragStarted.connect((spec, sx, sy, ox, oy) => {
                const s = Object.assign({}, spec);
                if (s.color !== undefined) s.color = String(s.color);
                sent.push(["paletteDragStarted", plain(s), sx, sy, ox, oy]);
            });
            canvas.paletteDragMoved.connect((sx, sy) => sent.push(["paletteDragMoved", sx, sy]));
            canvas.paletteDragEnded.connect((sx, sy) => sent.push(["paletteDragEnded", sx, sy]));
            canvas.paletteDragCanceled.connect(() => sent.push(["paletteDragCanceled"]));
            canvas.runBranchRequested.connect((s, p, n) => sent.push(["runBranchRequested", s, plain(p), n]));
            canvas.strandMoved.connect((s, x, y) => sent.push(["strandMoved", s, x, y]));
            canvas.instructionSplit.connect((s, p, x, y) => sent.push(["instructionSplit", s, plain(p), x, y]));
            canvas.blockDragOutside.connect((s, p, n, x, y) => sent.push(["blockDragOutside", s, plain(p), n, x, y]));
            const doc = read(Qt.resolvedUrl("../docs/custom.json"));
            BlockRegistry.registerRows(doc.rows || {});
            BlockRegistry.registerOperators(doc.operators || {});
            canvas.variables = doc.variables || [];
            canvas.blockDefinitions = doc.definitions || [];
            for (const zoom of [1, 0.6]) {
                canvas.strands = [];
                wait(0);
                canvas.zoom = zoom;
                canvas.strands = JSON.parse(JSON.stringify(doc.strands));
                wait(50);
                const o = canvas.workspaceItem.mapToItem(root, canvas.originOffsetX, canvas.originOffsetY);
                const gestures = [];
                for (const src of sources()) {
                    const it = src.item;
                    const c = it.mapToItem(root, it.width / 2, it.height / 2);
                    const at = [Math.round(c.x), Math.round(c.y)];
                    if (at[0] < 2 || at[1] < 2 || at[0] > 898 || at[1] > 698) continue;
                    // A tap, a wobble under the threshold, then a drag.
                    const runs = [
                        { name: "tap", path: [at] },
                        { name: "wobble", path: [at, [at[0] + 3, at[1] + 2]] },
                        { name: "drag", path: [at, [at[0] + 3, at[1] + 2], [at[0] + 30, at[1] + 20], [at[0] + 120, at[1] + 90]] }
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
                        gestures.push({ source: src.kind, name: src.name, gesture: g.name, path: g.path, sent: sent });
                    }
                }
                console.log("PARITY-HEADER-DRAG " + JSON.stringify({ zoom: zoom, origin: [o.x, o.y], gestures: gestures }));
            }
            canvas.zoom = 1;
        }
    }
}
