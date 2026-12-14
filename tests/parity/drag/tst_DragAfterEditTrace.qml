import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0
import "../dump.js" as Dump

// Run tst_DragAfterEdit's gestures on a canvas. Release reporters outside
// so the host sees the carried value before any document refresh.
Item {
    id: root
    width: 1000; height: 560
    property var edits: []

    BlockCanvas {
        id: canvas
        width: 900; height: 560
        lazyStrands: false
        onValueEdited: (location, text) => root.edits.push({ kind: "valueEdited", location, text })
        onValueDragOutside: (location, value) => root.edits.push({ kind: "valueDragOutside", location, value })
        onStrandMoved: (id, x, y) => root.edits.push({ kind: "strandMoved", strand: id, x, y })
    }

    TestCase {
        name: "DragAfterEditTrace"
        when: windowShown

        function find(item, matches) {
            if (matches(item))
                return item;
            for (const child of item.children) {
                const hit = find(child, matches);
                if (hit)
                    return hit;
            }
        }

        function at(item, x, y) {
            const p = item.mapToItem(root, x, y);
            return [Math.round(p.x), Math.round(p.y)];
        }

        function test_trace() {
            Motion.durationScale = 0;
            const rows = {
                TestSay: { icon: "cloud", head: [{ kind: "label", text: "say" }, { kind: "value", key: "text", field: "Say" }] },
                TestValue: { head: [{ kind: "label", text: "wait" }, { kind: "value", key: "value", field: "Value" }] }
            };
            BlockRegistry.registerRows(rows);
            const cases = [], measures = [];
            for (const text of ["200", "", "hi"]) {
                const block = text === "hi";
                const op = { kind: "Op", op: "Div", args: [{ kind: "Number", value: 0 }, { kind: "Number", value: 5 }] };
                const instruction = block ? { id: "b1", type: "TestSay", text: { kind: "Text", value: "hello" } }
                                          : { id: "b1", type: "TestValue", value: op };
                const strand = { id: block ? "s2" : "s1", x: 40, y: 40, instructions: [instruction] };
                canvas.strands = [];
                canvas.endSettle();
                wait(0);
                canvas.strands = [strand];
                wait(50);
                const target = find(canvas.workspaceItem, c => block ? c instanceof InstructionBlock
                    : c.isValueChip && c.valueData && c.valueData.kind === "Op");
                verify(!!target);
                if (text)
                    measures.push(...Dump.geometry(root).measures);
                const origin = at(canvas.workspaceItem, canvas.originOffsetX, canvas.originOffsetY);
                root.edits = [];
                let click = null;
                if (text) {
                    const input = find(target, c => c.canExpand !== undefined && c.selectByMouse !== undefined);
                    verify(!!input);
                    click = at(input, input.width / 2, input.height / 2);
                    mouseClick(root, click[0], click[1]);
                    keyClick(Qt.Key_A, Qt.ControlModifier);
                    for (const ch of text)
                        keyClick(ch);
                    compare(input.text, text);
                }
                compare(root.edits.length, 0);
                const from = block ? at(target, 8, 8) : at(target, 2, target.height / 2);
                const move = block ? at(target, 40, 90) : at(target, 30, 80);
                const to = block ? move : [930, 110];
                mousePress(root, from[0], from[1]);
                mouseMove(root, move[0], move[1], 20, Qt.LeftButton);
                verify(canvas.dragging);
                compare(canvas.dragIsValue, !block);
                compare(root.edits.length, text ? 1 : 0);
                const during = root.edits.slice();
                if (!block) {
                    compare(canvas.dragValue.args[0].value, Number(text));
                    compare(target.valueData.args[0].value, 0);
                    mouseMove(root, to[0], to[1], 20, Qt.LeftButton);
                }
                mouseRelease(root, to[0], to[1]);
                compare(root.edits.length, during.length + 1);
                cases.push({ strand, origin, click, text, from, move, to, during, edits: root.edits });
            }
            console.log("PARITY-DRAG-AFTER-EDIT " + JSON.stringify({ rows, measures, cases }));
        }
    }
}
