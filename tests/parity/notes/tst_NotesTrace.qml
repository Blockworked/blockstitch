import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0
import "../dump.js" as Dump

// Drags, clicks and right-clicks comments and floating values on a real
// BlockCanvas as notes/script.json says, and prints every signal each
// gesture sends as one "PARITY-NOTES {json}" line. Each gesture starts from
// the script's own comments and floating values.
Item {
    id: root
    width: 1000; height: 560

    property var log: []

    BlockCanvas {
        id: canvas
        width: 900; height: 560
        lazyStrands: false
        onStrandMoved: (id, x, y) => root.log.push({ kind: "strandMoved", strand: id, x: x, y: y })
        onValueMoveRequested: (from, to, x, y, origin) => root.log.push({ kind: "valueMoveRequested", from: from, to: to, x: x, y: y, origin: origin })
        onFloatingValueMoved: (id, x, y) => root.log.push({ kind: "floatingValueMoved", floating: id, x: x, y: y })
        onFloatingValueRemoved: id => root.log.push({ kind: "floatingValueRemoved", floating: id })
        onValueDragOutside: (location, value, sx, sy) => root.log.push({ kind: "valueDragOutside", location: location, value: value })
        onCommentMoved: (id, x, y) => root.log.push({ kind: "commentMoved", comment: id, x: x, y: y })
        onCommentCollapseChanged: (id, c) => root.log.push({ kind: "commentCollapseChanged", comment: id, collapsed: c })
        onCommentRemoved: id => root.log.push({ kind: "commentRemoved", comment: id })
        onCommentEdited: (id, text) => root.log.push({ kind: "commentEdited", comment: id, text: text })
        onDetailsRequested: kind => root.log.push({ kind: "detailsRequested", details: kind })
    }

    TestCase {
        name: "NotesTrace"
        when: windowShown

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }
        // The open menu's row that reads `text`, if any.
        function row(item, text) {
            if (!item) return null;
            if (item.visible && item.text === text && item.iconName !== undefined) return item;
            const kids = item.children || [];
            for (let i = 0; i < kids.length; ++i) {
                const f = row(kids[i], text);
                if (f) return f;
            }
            if (item.contentItem && item.contentItem !== item) return row(item.contentItem, text);
            return null;
        }
        function openRow(text) {
            for (const p of root.Window.window.contentItem.children) {
                const f = row(p, text);
                if (f) return f;
            }
            // Popups live in the overlay.
            return row(root.Window.window.contentItem.parent, text);
        }

        function test_trace() {
            Motion.durationScale = 0;
            const script = read(Qt.resolvedUrl("script.json"));
            const doc = read(Qt.resolvedUrl("../docs/basic.json"));
            BlockRegistry.registerRows(doc.rows || {});
            BlockRegistry.registerOperators(doc.operators || {});
            canvas.variables = doc.variables || [];
            canvas.lists = doc.lists || [];
            canvas.blockDefinitions = doc.definitions || [];
            canvas.strands = doc.strands;
            wait(50);
            for (const g of script.gestures) {
                canvas.strands = [];
                canvas.comments = [];
                canvas.floatingValues = [];
                wait(0);
                canvas.strands = JSON.parse(JSON.stringify(doc.strands));
                canvas.comments = JSON.parse(JSON.stringify(script.comments));
                canvas.floatingValues = JSON.parse(JSON.stringify(script.floating));
                canvas.endSettle();
                root.forceActiveFocus();
                waitForRendering(canvas, 200);
                root.log = [];
                const o = canvas.workspaceItem.mapToItem(root, canvas.originOffsetX, canvas.originOffsetY);
                let menu = null;
                if (g.kind === "drag") {
                    const [fx, fy] = g.from, [tx, ty] = g.to;
                    mouseMove(root, fx, fy);
                    mousePress(root, fx, fy, Qt.LeftButton);
                    for (let i = 1; i <= 8; ++i)
                        mouseMove(root, fx + (tx - fx) * i / 8, fy + (ty - fy) * i / 8, -1, Qt.LeftButton);
                    mouseRelease(root, tx, ty, Qt.LeftButton);
                } else if (g.kind === "click") {
                    mouseMove(root, g.at[0], g.at[1]);
                    mouseClick(root, g.at[0], g.at[1], Qt.LeftButton);
                } else if (g.kind === "right") {
                    mouseMove(root, g.at[0], g.at[1]);
                    mouseClick(root, g.at[0], g.at[1], Qt.RightButton);
                    wait(20);
                    const r = openRow(g.row);
                    if (r) {
                        const p = r.mapToItem(root, 0, 0);
                        menu = [p.x, p.y, r.width, r.height];
                        mouseClick(r, r.width / 2, r.height / 2, Qt.LeftButton);
                    }
                    wait(20);
                    // Close whatever is still open.
                    keyClick(Qt.Key_Escape);
                }
                wait(0);
                console.log("PARITY-NOTES " + JSON.stringify({ gesture: g, origin: [o.x, o.y], menu: menu, log: root.log }));
            }
            console.log("PARITY-NOTES-DONE");
        }
    }
}
