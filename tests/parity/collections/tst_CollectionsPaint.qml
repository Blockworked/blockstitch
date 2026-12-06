import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0
import "../dump.js" as Dump

// Paints canvas comments and floating values in the states of
// collections/states.json over the basic document, and prints what the canvas
// draws in each as one "PARITY-COLLECTIONS-STATE {json}" line.
Item {
    id: root
    width: 900; height: 560

    BlockCanvas {
        id: canvas
        anchors.fill: parent
        lazyStrands: false
    }

    TestCase {
        name: "CollectionsPaint"
        when: windowShown

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }

        function test_states() {
            Motion.durationScale = 0;
            for (const st of read(Qt.resolvedUrl("states.json"))) {
                Theme.mode = st.mode || "dark";
                canvas.lists = st.lists || [];
                canvas.dicts = st.dicts || [];
                waitForRendering(canvas, 200);
                // The cards' layer, over the canvas.
                const cards = canvas.children.filter(c => c.z === 12);
                const s = Dump.scene(root, root.Window.window, cards);
                const m = Dump.metrics(root, s.items);
                console.log("PARITY-COLLECTIONS-STATE " + JSON.stringify({ state: st,
                    items: s.items.filter(i => i.kind !== "image"), fonts: m.fonts, measures: m.measures }));
            }
            console.log("PARITY-COLLECTIONS-DONE");
        }
    }
}
