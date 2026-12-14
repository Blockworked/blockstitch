import QtQuick
import QtQuick.Controls
import QtTest
import com.blockworked.Blockstitch 1.0
import "../dump.js" as Dump

Item {
    id: root
    width: 1000; height: 560
    property var edits: []

    BlockCanvas {
        id: canvas
        width: 900; height: 560
        lazyStrands: false
        onValueMoveRequested: (from, to, x, y, origin) => root.edits.push({ kind: "valueMoveRequested", from, to, x, y, origin })
        onValueDragOutside: (location, value) => root.edits.push({ kind: "valueDragOutside", location, value })
        onStrandMoved: (id, x, y) => root.edits.push({ kind: "strandMoved", strand: id, x, y })
    }

    TestCase {
        name: "BooleanSlotTrace"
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
            const blank = { kind: "Bool" };
            const no = { kind: "Op", op: "False", args: [], saved: blank };
            const variable = { kind: "Var", name: "a rather long variable name" };
            const not = arg => ({ kind: "Op", op: "Not", args: [arg], saved: blank });
            const cases = [], measures = new Map();
            for (const [name, value, nested] of [
                ["blank", blank],
                ["nested blank", not(blank)],
                ["false", no],
                ["drop into blank", no],
                ["saved text", Object.assign({}, no, { saved: { kind: "Text", value: "hello" } })],
                ["saved operator", Object.assign({}, no, { saved: Object.assign({}, no, { op: "True" }) })],
                ["empty field", variable],
                ["saved number", not(Object.assign({}, no, { saved: { kind: "Number", value: 42 } })), true],
                ["nested default", not(variable), true]
            ]) {
                const block = { type: "While", id: "while", condition: value, body: [] };
                const strands = [{ id: "main", x: 20, y: 20, instructions: [block] }];
                if (name === "drop into blank")
                    strands.push({ id: "target", x: 20, y: 160, instructions: [Object.assign({}, block, { id: "other", condition: blank })] });
                canvas.strands = [];
                canvas.endSettle();
                wait(0);
                canvas.strands = strands;
                wait(50);
                function measure() {
                    for (const m of Dump.geometry(root).measures)
                        measures.set(JSON.stringify(m), m);
                }
                measure();
                const origin = at(canvas.workspaceItem, canvas.originOffsetX, canvas.originOffsetY);
                const chip = find(canvas.workspaceItem, c => c.isValueChip && c.visible && c.location
                    && c.location.strand_id === "main" && c.location.path.length === (nested ? 1 : 0));
                verify(!!chip, name);
                const press = name === "nested blank" ? find(chip, c => c.emptyBoolean) : chip;
                const from = at(press, press.width / 2, press.height / 2);
                const move = name === "blank" ? [from[0] + 100, from[1] - 40] : [780, 120];
                let to = name === "blank" ? move : [930, 120];
                root.edits = [];
                let menu = null, hover = null, highlight = null;
                if (name === "blank") {
                    mouseMove(root, ...from);
                    wait(0);
                    compare(chip.hovered, false);
                    hover = Dump.scene(root, root.Window.window, [chip]).items;
                    mouseClick(root, ...from, Qt.RightButton);
                    wait(0);
                    const list = find(root.Overlay.overlay, c => c.visible && c.model && c.model.get !== undefined && c.currentIndex !== undefined);
                    menu = [];
                    if (list) {
                        for (let i = 0; i < list.model.count; ++i) {
                            const row = list.model.get(i);
                            if (row.visible)
                                menu.push(row.text);
                        }
                        keyClick(Qt.Key_Escape);
                        wait(0);
                    }
                }
                mousePress(root, ...from);
                mouseMove(root, ...move, 20, Qt.LeftButton);
                wait(50);
                verify(canvas.dragging, name);
                compare(canvas.dragIsValue, name !== "blank");
                measure();
                const during = root.edits.slice();
                const restored = chip.vacatedValue;
                const paint = Dump.scene(root, root.Window.window, [chip]).items;
                if (name === "drop into blank") {
                    const target = find(canvas.workspaceItem, c => c.emptyBoolean && c.location && c.location.strand_id === "target");
                    to = at(target, target.width / 2, target.height / 2);
                    mouseMove(root, ...to, 20, Qt.LeftButton);
                    wait(0);
                    verify(target.dropHighlighted);
                    highlight = Dump.scene(root, root.Window.window, [target]).items;
                } else if (to !== move)
                    mouseMove(root, ...to, 20, Qt.LeftButton);
                mouseRelease(root, ...to);
                compare(root.edits.length, 1, name);
                if (name === "drop into blank")
                    compare(root.edits[0].to.strand_id, "target");
                cases.push({ name, strands, origin, from, move, to, during, restored, hover, menu, highlight, paint, edits: root.edits });
            }
            console.log("PARITY-BOOLEAN-SLOT " + JSON.stringify({ measures: Array.from(measures.values()), cases }));
        }
    }
}
