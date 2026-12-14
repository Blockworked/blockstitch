import QtQuick
import QtQuick.Controls
import QtTest
import com.blockworked.Blockstitch 1.0

// Record the canvas editor's click points, initial text and emitted edits.
// Structured previews stay read-only through attempted edits.
Item {
    id: root
    width: 900; height: 560

    property var log: []

    BlockCanvas {
        id: canvas
        anchors.fill: parent
        lazyStrands: false
        onValueEdited: (location, text) => root.log.push({ kind: "valueEdited", location: location, text: text })
    }

    TestCase {
        name: "ExpandTrace"
        when: windowShown

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }
        function find(item, test) {
            for (const c of item.children) {
                if (c.visible && test(c)) return c;
                const f = find(c, test);
                if (f) return f;
            }
            return null;
        }
        function editor() {
            return find(root.Overlay.overlay, i => i.objectName === "textEditorArea");
        }
        function target(name) {
            const ov = root.Overlay.overlay;
            switch (name) {
            case "leaf": return find(canvas, i => i.chip !== undefined && i.chip && i.chip.isValueChip && i.children.length
                && i.children[0].selectByMouse !== undefined && i.children[0].text === "cat").children[0];
            case "expand": return find(canvas, i => i.objectName === "expandTextButton");
            case "box": return find(find(canvas, i => i.objectName === "multilineBox"), i => i.children.length === 2 && i.width === 21);
            case "summary": return find(canvas, i => i.objectName === "multilineSummary");
            case "record":
            case "list": return find(canvas, i => i.objectName === "structuredValueChip");
            case "close": return find(ov, i => i.text === "Close" && i.primary !== undefined);
            case "done": return find(ov, i => i.text === "Done" && i.primary !== undefined);
            case "cancel": return find(ov, i => i.text === "Cancel" && i.primary !== undefined);
            }
            return null;
        }

        function test_trace() {
            Motion.durationScale = 0;
            const script = read(Qt.resolvedUrl("script.json"));
            const doc = read(Qt.resolvedUrl("../docs/custom.json"));
            BlockRegistry.registerRows(doc.rows || {});
            BlockRegistry.registerOperators(doc.operators || {});
            canvas.variables = doc.variables || [];
            canvas.blockDefinitions = doc.definitions || [];
            // The first strand only, moved into view.
            const first = Object.assign({}, doc.strands[0], { x: script.at[0], y: script.at[1] });
            const strands = JSON.stringify([first]).replace('"value":"dog"', '"value":' + JSON.stringify(script.summary));
            for (const g of script.gestures) {
                canvas.strands = [];
                wait(0);
                const data = JSON.parse(strands);
                const chip = g[0].click;
                const inspect = chip === "record" || chip === "list";
                if (inspect) {
                    const value = chip === "record" ? script.record : [script.listPrefix + "x".repeat(script.listLength)];
                    data[0].instructions[2].args[0] = { kind: "Structured", value: value };
                }
                canvas.strands = data;
                root.forceActiveFocus();
                waitForRendering(canvas, 200);
                root.log = [];
                const actions = [];
                let opened = null;
                for (const a of g) {
                    const done = Object.assign({}, a);
                    if (a.click === "outside") {
                        done.at = [5, 5];
                    } else if (a.click) {
                        const t = target(a.click);
                        verify(t, "no " + a.click);
                        const p = t.mapToItem(root, t.width / 2, t.height / 2);
                        done.at = [Math.round(p.x), Math.round(p.y)];
                    }
                    if (done.at) mouseClick(root, done.at[0], done.at[1], Qt.LeftButton);
                    else if (a.type) { for (const ch of a.type) keyClick(ch); }
                    else if (a.key === "ShiftReturn") keyClick(Qt.Key_Return, Qt.ShiftModifier);
                    else if (a.key === "CtrlReturn") keyClick(Qt.Key_Return, Qt.ControlModifier);
                    else if (a.key === "Escape") keyClick(Qt.Key_Escape);
                    else if (a.key === "Backspace") keyClick(Qt.Key_Backspace);
                    else if (a.key === "End") keyClick(Qt.Key_End);
                    waitForRendering(root, 200);
                    wait(20);
                    const e = editor();
                    if (e && opened === null) opened = e.text;
                    if (inspect && a.click !== "close" && a.key !== "Escape") {
                        verify(e);
                        verify(e.readOnly);
                        compare(e.cursorPosition, 0);
                        compare(e.text, opened);
                    }
                    actions.push(done);
                }
                if (inspect) {
                    verify(!editor());
                    compare(root.log.length, 0);
                }
                console.log("PARITY-EXPAND " + JSON.stringify({ actions: actions, opened: opened, open: !!editor(), log: root.log }));
                const e = editor();
                if (e) keyClick(Qt.Key_Escape);
                wait(20);
            }
            console.log("PARITY-EXPAND-DONE");
        }
    }
}
