import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0

// Clicks, drags, types into and scrolls list and dict editor cards on a real
// BlockCanvas as collections/script.json says, and prints the signals each
// gesture sends as one "PARITY-CARDS {json}" line. Each gesture starts from
// the script's own lists and dicts.
Item {
    id: root
    width: 900; height: 560

    property var log: []

    BlockCanvas {
        id: canvas
        anchors.fill: parent
        lazyStrands: false
        onListItemsEdited: (name, items) => root.log.push({ kind: "listItemsEdited", name: name, items: items })
        onListEditorStateChanged: (name, visible, x, y) => root.log.push({ kind: "listEditorStateChanged", name: name, visible: visible, x: x, y: y })
        onDictEntriesEdited: (name, entries) => root.log.push({ kind: "dictEntriesEdited", name: name, entries: entries })
        onDictEditorStateChanged: (name, visible, x, y) => root.log.push({ kind: "dictEditorStateChanged", name: name, visible: visible, x: x, y: y })
    }

    TestCase {
        name: "CollectionsTrace"
        when: windowShown

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }

        // Each card's scroll, as its Flickable has it.
        function scrolls(item, out) {
            for (const c of item.children) {
                if (c.contentY !== undefined && c.flickableDirection !== undefined && c.height < 420) out.push(c.contentY);
                else scrolls(c, out);
            }
            return out;
        }

        function test_trace() {
            Motion.durationScale = 0;
            for (const g of read(Qt.resolvedUrl("script.json")).gestures) {
                canvas.lists = [];
                canvas.dicts = [];
                wait(0);
                canvas.lists = JSON.parse(JSON.stringify(g.lists || []));
                canvas.dicts = JSON.parse(JSON.stringify(g.dicts || []));
                root.forceActiveFocus();
                waitForRendering(canvas, 200);
                root.log = [];
                for (const s of g.steps) {
                    if (s[0] === "drag") {
                        const [, fx, fy, tx, ty] = s;
                        mouseMove(root, fx, fy);
                        mousePress(root, fx, fy, Qt.LeftButton);
                        for (let i = 1; i <= 8; ++i)
                            mouseMove(root, fx + (tx - fx) * i / 8, fy + (ty - fy) * i / 8, -1, Qt.LeftButton);
                        mouseRelease(root, tx, ty, Qt.LeftButton);
                    } else if (s[0] === "click") {
                        mouseMove(root, s[1], s[2]);
                        mouseClick(root, s[1], s[2], Qt.LeftButton);
                    } else if (s[0] === "type") {
                        for (const ch of s[1]) keyClick(ch);
                    } else if (s[0] === "key") {
                        if (s[1] === "selectAll") keyClick(Qt.Key_A, Qt.ControlModifier);
                        else if (s[1] === "Return") keyClick(Qt.Key_Return);
                        else if (s[1] === "End") keyClick(Qt.Key_End);
                    } else if (s[0] === "wait") {
                        wait(s[1]);
                    } else if (s[0] === "wheel") {
                        mouseMove(root, s[1], s[2]);
                        mouseWheel(root, s[1], s[2], 0, s[3]);
                    }
                    wait(20);
                }
                wait(0);
                console.log("PARITY-CARDS " + JSON.stringify({ name: g.name, log: root.log, scrolls: scrolls(canvas, []) }));
            }
            console.log("PARITY-CARDS-DONE");
        }
    }
}
