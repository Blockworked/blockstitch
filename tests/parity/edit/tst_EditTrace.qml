import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0
import "../dump.js" as Dump

// Types into every one-line value field of each document on a real
// BlockCanvas: a click in the field, select all, a few keys, then Enter (or a
// click on the empty canvas). Prints the valueEdited each one sends, and what
// the canvas paints while typing, as one "PARITY-EDIT {json}" line.
Item {
    id: root
    width: 1000; height: 560

    property var log: []

    BlockCanvas {
        id: canvas
        width: 900; height: 560
        lazyStrands: false
        onValueEdited: (location, text) => root.log.push({ kind: "valueEdited", location: location, text: text })
        onInstructionEdited: (id, path, ins) => root.log.push({ kind: "instructionEdited", strand: id, path: path })
    }

    TestCase {
        name: "EditTrace"
        when: windowShown

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }
        // Every one-line field typed in place: a StitchTextField in a TextLeaf.
        function leaves(item, out) {
            for (const c of item.children) {
                if (c.chip !== undefined && c.chip && c.chip.isValueChip && c.children.length
                        && c.children[0].selectByMouse !== undefined && c.chip.location && c.visible)
                    out.push(c.children[0]);
                leaves(c, out);
            }
            return out;
        }

        function test_trace() {
            Motion.durationScale = 0;
            const out = [];
            const typed = ["7", "hello there", ""];
            let n = 0;
            for (const name of ["basic", "pieces"]) {
                const doc = read(Qt.resolvedUrl("../docs/" + name + ".json"));
                BlockRegistry.registerRows(doc.rows || {});
                BlockRegistry.registerOperators(doc.operators || {});
                canvas.variables = doc.variables || [];
                canvas.lists = doc.lists || [];
                canvas.blockDefinitions = doc.definitions || [];
                canvas.strands = JSON.parse(JSON.stringify(doc.strands));
                wait(50);
                const count = leaves(canvas.workspaceItem, []).length;
                for (let i = 0; i < count; ++i) {
                    for (let k = 0; k < typed.length; ++k) {
                        canvas.strands = [];
                        wait(0);
                        canvas.strands = JSON.parse(JSON.stringify(doc.strands));
                        root.forceActiveFocus();
                        wait(50);
                        const field = leaves(canvas.workspaceItem, [])[i];
                        const c = field.mapToItem(root, field.width / 2, field.height / 2);
                        const o = canvas.workspaceItem.mapToItem(root, canvas.originOffsetX, canvas.originOffsetY);
                        root.log = [];
                        mouseClick(root, c.x, c.y);
                        keyClick(Qt.Key_A, Qt.ControlModifier);
                        if (typed[k].length) {
                            for (const ch of typed[k])
                                keyClick(ch);
                        } else {
                            keyClick(Qt.Key_Backspace);
                        }
                        // Rows place their children at the next frame's polish.
                        waitForRendering(canvas);
                        wait(50);
                        const scene = Dump.scene(root, root.Window.window, [canvas.workspaceItem]).items
                            .filter(i => i.kind !== "image");
                        // Enter commits, and so does focus moving away.
                        if (k === 1)
                            root.forceActiveFocus();
                        else
                            keyClick(Qt.Key_Return);
                        wait(0);
                        out.push({ doc: name, origin: [o.x, o.y], at: [c.x, c.y], typed: typed[k],
                            blur: k === 1, edits: root.log, scene: scene });
                        n++;
                    }
                }
            }
            console.log("PARITY-EDIT " + JSON.stringify(out));
        }
    }
}
