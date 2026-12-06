import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0
import "../dump.js" as Dump

// Paints canvas comments and floating values in the states of
// comments/states.json over the basic document, and prints what the canvas
// draws in each as one "PARITY-COMMENTS-STATE {json}" line.
Item {
    id: root
    width: 900; height: 560

    BlockCanvas {
        id: canvas
        anchors.fill: parent
        lazyStrands: false
    }

    TestCase {
        name: "CommentsPaint"
        when: windowShown

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }

        function test_states() {
            Motion.durationScale = 0;
            const doc = read(Qt.resolvedUrl("../docs/basic.json"));
            BlockRegistry.registerRows(doc.rows || {});
            BlockRegistry.registerOperators(doc.operators || {});
            canvas.variables = doc.variables || [];
            canvas.lists = doc.lists || [];
            canvas.blockDefinitions = doc.definitions || [];
            canvas.strands = doc.strands;
            for (const st of read(Qt.resolvedUrl("states.json"))) {
                Theme.mode = st.mode || "dark";
                canvas.comments = st.comments || [];
                canvas.floatingValues = st.floating || [];
                waitForRendering(canvas, 200);
                const o = canvas.workspaceItem.mapToItem(root, canvas.originOffsetX, canvas.originOffsetY);
                const s = Dump.scene(root, root.Window.window, [canvas.workspaceItem]);
                const m = Dump.metrics(root, s.items);
                const geo = Dump.geometry(canvas.workspaceItem, true);
                // Where Qt wrapped each comment's text.
                for (const i of s.items)
                    if (i.breaks) geo.measures.push({ kind: "wrap", text: i.text, size: i.size, weight: i.weight, w: 0, breaks: i.breaks });
                console.log("PARITY-COMMENTS-STATE " + JSON.stringify({ state: st, origin: [o.x, o.y],
                    items: s.items.filter(i => i.kind !== "image"), fonts: m.fonts,
                    measures: m.measures.concat(geo.measures) }));
            }
            console.log("PARITY-COMMENTS-DONE");
        }
    }
}
