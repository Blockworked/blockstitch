import QtQuick
import QtQuick.Controls
import QtTest
import com.blockworked.Blockstitch 1.0

// Clicks, types and presses keys on a real BlockDefinitionEditor (its
// popups included) as definition-gestures/script.json says, and prints one
// "PARITY-DEFINITION-GESTURE {json}" line a case: where each gesture landed
// and the editor's state after it, for the GPUI editor to replay.
Item {
    id: root
    width: 1000; height: 800

    property var sent: []

    BlockDefinitionEditor {
        id: editor
        width: 760; height: 620
        onCreateRequested: draft => root.sent.push({ kind: "create", draft: draft })
        onEditRequested: (id, draft) => root.sent.push({ kind: "edit", blockId: id, draft: draft })
        onCancelled: root.sent.push({ kind: "cancel" })
    }

    TestCase {
        name: "DefinitionGestures"
        when: windowShown

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }
        function shown(item) {
            for (let i = item; i; i = i.parent) if (!i.visible) return false;
            return true;
        }
        function all(item, test, out) {
            if (!item) return out;
            if (item.visible === false) return out;
            if (test(item)) out.push(item);
            for (const c of item.children) all(c, test, out);
            return out;
        }
        function roots() {
            return [editor, root.Overlay.overlay];
        }
        function findAll(test) {
            let out = [];
            for (const r of roots()) out = out.concat(all(r, test, []));
            return out;
        }
        function separators() {
            const out = all(editor, i => i.placeholderText === "Add label", []);
            out.sort((a, b) => a.mapToItem(null, 0, 0).y - b.mapToItem(null, 0, 0).y);
            return out;
        }
        function typeOf(item) { return String(item).split("(")[0].replace(/(_QMLTYPE_\d+)?(_QML_\d+)?$/, ""); }
        // The item a target names, and the point in it to click.
        function target(t) {
            const [kind, a, b] = t.split(":");
            const one = list => {
                if (!list.length) fail("nothing for " + t);
                return list[Number(b || 0)];
            };
            if (kind === "name") return one(findAll(i => i.objectName === a));
            if (kind === "text") return one(findAll(i => i.clicked !== undefined && i.text === a));
            if (kind === "add") return one(findAll(i => i.clicked !== undefined && i.modelData && i.modelData.title === a));
            if (kind === "piece") return one(findAll(i => typeOf(i) === "DefinitionPiece" && i.pieceIndex === Number(a) && i.pieceKind !== "Branch"));
            if (kind === "branchName") return one(findAll(i => typeOf(i) === "DefinitionPiece" && i.pieceIndex === Number(a) && i.pieceKind === "Branch"));
            if (kind === "action") return one(findAll(i => i.clicked !== undefined && i.modelData && i.modelData.direction === Number(a) && i.modelData.tip.indexOf("branch") < 0));
            if (kind === "branchAction") return one(findAll(i => i.clicked !== undefined && i.modelData && i.modelData.direction === Number(a) && i.modelData.tip.indexOf("branch") >= 0));
            if (kind === "sep") return separators()[Number(a)];
            if (kind === "swatch") return one(findAll(i => i.modelData === a && i.radius === 15));
            if (kind === "custom") return one(findAll(i => i.name === "pipette")).parent;
            if (kind === "tile") return one(findAll(i => i.modelData === a && i.width > 40 && i.height === 52));
            if (kind === "check") return one(findAll(i => i.checked !== undefined && i.text === a));
            if (kind === "hex") return one(findAll(i => i.font !== undefined && i.font.family === "monospace" && i.placeholderText !== undefined));
            if (kind === "field") return one(findAll(i => i.placeholderText === a));
            fail("unknown target " + t);
        }
        function popups() {
            const out = [];
            for (const p of root.Overlay.overlay.children)
                if (p.visible && p.width > 0) out.push(p.objectName || typeOf(p));
            return out;
        }
        function state(step) {
            const pieces = [];
            for (let i = 0; i < editor.pieceModel.count; ++i) {
                const p = editor.pieceModel.get(i);
                pieces.push({ component: p.component, kind: p.pieceKind, name: p.pieceName, valueType: p.valueType,
                    id: p.pieceId, defaultKind: p.defaultKind, defaultText: p.defaultText,
                    json: p.pieceJson ? JSON.parse(p.pieceJson) : null, multiline: p.multiline });
            }
            return { step: step, popups: popups(), pieces: pieces, selected: editor.selectedPiece, editing: editor.editingPiece,
                editorText: editor.activeEditor ? editor.activeEditor.text : null,
                shape: editor.blockShape, color: editor.blockColor, icon: editor.blockIcon,
                identifier: editor.blockIdentifier, description: editor.blockDescription,
                branches: editor.branchInfo, groups: editor.previewGroups,
                separators: separators().map(f => f.text),
                custom: { open: editor.customPickerOpen, hue: editor.customHue, saturation: editor.customSaturation, value: editor.customValue },
                validation: editor.validationError, validate: editor.validate(), draft: editor.draft(),
                defaultsValid: editor.defaultsValid(), sent: JSON.parse(JSON.stringify(root.sent)) };
        }

        function keyOf(name) {
            return { Return: Qt.Key_Return, Escape: Qt.Key_Escape, Tab: Qt.Key_Tab, Backspace: Qt.Key_Backspace,
                Left: Qt.Key_Left, Right: Qt.Key_Right, Home: Qt.Key_Home, End: Qt.Key_End }[name];
        }
        function gesture(g) {
            const out = {};
            if (g.at !== undefined) {
                let x, y;
                if (Array.isArray(g.at)) { x = g.at[0]; y = g.at[1]; }
                else {
                    const item = target(g.at);
                    const dx = g.dx === undefined ? 0.5 : g.dx, dy = g.dy === undefined ? 0.5 : g.dy;
                    const p = item.mapToItem(root, item.width * dx, item.height * dy);
                    x = Math.round(p.x); y = Math.round(p.y);
                }
                out.at = [x, y];
                mouseMove(root, x, y);
                if (g.count === 2) mouseDoubleClickSequence(root, x, y);
                else mouseClick(root, x, y);
            }
            if (g.type !== undefined) for (const ch of g.type) keyClick(ch);
            if (g.key !== undefined) keyClick(keyOf(g.key));
            if (g.wheel !== undefined) {
                out.at = [g.wheel[0], g.wheel[1]];
                mouseWheel(root, g.wheel[0], g.wheel[1], 0, g.wheel[2]);
            }
            return out;
        }

        function test_gestures() {
            Motion.durationScale = 0;
            const script = read(Qt.resolvedUrl("script.json"));
            for (const c of script.cases) {
                editor.allowBranches = true;
                editor.allowReporterBranches = true;
                editor.allowDefaults = true;
                editor.allowCustomColor = true;
                editor.shapes = ["Normal", "Ending", "ReturnsValue", "ReturnsBool"];
                editor.closePopups();
                if (c.def) editor.load(JSON.parse(JSON.stringify(c.def)));
                else editor.reset();
                mouseMove(root, 999, 799);
                waitForRendering(editor, 200);
                root.sent = [];
                const steps = [{ state: state(null) }];
                for (const g of c.gestures) {
                    let done;
                    try { done = gesture(g); } catch (e) { console.log("THREW " + c.name + " " + JSON.stringify(g) + " " + e); break; }
                    waitForRendering(editor, 200);
                    wait(20);
                    steps.push({ gesture: g, at: done.at || null, state: state(g) });
                }
                console.log("PARITY-DEFINITION-GESTURE " + JSON.stringify({ name: c.name, def: c.def || null, steps: steps }));
            }
            console.log("PARITY-DEFINITION-GESTURE-DONE");
        }
    }
}
