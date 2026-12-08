import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0

// Clicks into a comment's text and a block's text box on a real BlockCanvas,
// presses the keys area/script.json gives, and prints where the cursor and
// selection ended, the text, and the signals sent, as one
// "PARITY-AREA {json}" line per gesture.
Item {
    id: root
    width: 900; height: 560

    property var log: []

    BlockCanvas {
        id: canvas
        anchors.fill: parent
        lazyStrands: false
        onCommentEdited: (id, text) => root.log.push({ kind: "commentEdited", comment: id, text: text })
        onValueEdited: (location, text) => root.log.push({ kind: "valueEdited", location: location, text: text })
    }

    TestCase {
        name: "AreaTrace"
        when: windowShown

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }
        function find(item, name) {
            for (const c of item.children) {
                if (c.objectName === name && c.visible) return c;
                const f = find(c, name);
                if (f) return f;
            }
            return null;
        }
        function key(k) {
            if (k.startsWith("t:")) { for (const ch of k.slice(2)) keyClick(ch); return; }
            const keys = {
                Up: [Qt.Key_Up, 0], Down: [Qt.Key_Down, 0], Left: [Qt.Key_Left, 0], Right: [Qt.Key_Right, 0],
                Home: [Qt.Key_Home, 0], End: [Qt.Key_End, 0], CtrlHome: [Qt.Key_Home, Qt.ControlModifier],
                CtrlEnd: [Qt.Key_End, Qt.ControlModifier], ShiftDown: [Qt.Key_Down, Qt.ShiftModifier],
                ShiftUp: [Qt.Key_Up, Qt.ShiftModifier], ShiftEnd: [Qt.Key_End, Qt.ShiftModifier],
                PageDown: [Qt.Key_PageDown, 0], PageUp: [Qt.Key_PageUp, 0],
                CtrlRight: [Qt.Key_Right, Qt.ControlModifier], CtrlLeft: [Qt.Key_Left, Qt.ControlModifier],
                SelectAll: [Qt.Key_A, Qt.ControlModifier], Undo: [Qt.Key_Z, Qt.ControlModifier],
                Redo: [Qt.Key_Z, Qt.ControlModifier | Qt.ShiftModifier], Return: [Qt.Key_Return, 0],
                Backspace: [Qt.Key_Backspace, 0], Delete: [Qt.Key_Delete, 0], Escape: [Qt.Key_Escape, 0]
            };
            keyClick(keys[k][0], keys[k][1]);
        }

        function test_trace() {
            Motion.durationScale = 0;
            const script = read(Qt.resolvedUrl("script.json"));
            const doc = read(Qt.resolvedUrl("../docs/custom.json"));
            BlockRegistry.registerRows(doc.rows || {});
            BlockRegistry.registerOperators(doc.operators || {});
            canvas.variables = doc.variables || [];
            canvas.blockDefinitions = doc.definitions || [];
            const strands = JSON.stringify(doc.strands).replace('"value":"a\\nb"', JSON.stringify("value") + ":" + JSON.stringify(script.box));
            const comments = [{ id: "n1", x: 100, y: -260, text: script.comment, collapsed: false }];
            for (const g of script.gestures) {
                canvas.strands = [];
                canvas.comments = [];
                wait(0);
                canvas.strands = JSON.parse(strands);
                canvas.comments = JSON.parse(JSON.stringify(comments));
                root.forceActiveFocus();
                waitForRendering(canvas, 200);
                root.log = [];
                const area = find(canvas, g.target === "comment" ? "commentText_n1" : "multilineBoxArea");
                const p = area.mapToItem(root, 0, 0);
                // Where Qt puts the cursor at each position, before any typing.
                const rects = [];
                for (let i = 0; i <= area.length; ++i) {
                    const r = area.positionToRectangle(i);
                    rects.push([r.x, r.y, r.height]);
                }
                mouseClick(root, p.x + g.at[0], p.y + g.at[1], Qt.LeftButton);
                wait(20);
                for (const k of g.keys) key(k);
                wait(20);
                const state = { cursor: area.cursorPosition, start: area.selectionStart, end: area.selectionEnd,
                    text: area.text, focus: area.activeFocus };
                // A text box's Flickable follows the cursor.
                if (g.target !== "comment") state.scroll = area.parent.parent.contentY;
                if (g.away) {
                    mouseClick(root, 450, 540, Qt.LeftButton);
                    wait(20);
                }
                const o = canvas.workspaceItem.mapToItem(root, canvas.originOffsetX, canvas.originOffsetY);
                console.log("PARITY-AREA " + JSON.stringify({ gesture: g, area: [p.x, p.y, area.width, area.height],
                    origin: [o.x, o.y], rects: rects, font: [area.font.pixelSize, area.font.family], state: state, log: root.log }));
            }
            console.log("PARITY-AREA-DONE");
        }
    }
}
