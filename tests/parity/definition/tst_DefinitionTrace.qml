import QtQuick
import QtQuick.Controls
import QtTest
import com.blockworked.Blockstitch 1.0

// Runs the cases of definition/script.json against a real
// BlockDefinitionEditor and prints, after every step, the editor's state as
// one "PARITY-DEFINITION {json}" line: pieces, selection, branches, preview
// groups, appearance, validate(), draft() and the signals it sent.
Item {
    id: root
    width: 1000; height: 760

    property var sent: []

    BlockDefinitionEditor {
        id: editor
        width: 1000; height: 760
        onCreateRequested: draft => root.sent.push({ kind: "create", draft: draft })
        onEditRequested: (id, draft) => root.sent.push({ kind: "edit", blockId: id, draft: draft })
        onCancelled: root.sent.push({ kind: "cancel" })
    }

    TestCase {
        name: "DefinitionTrace"
        when: windowShown

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }
        function find(item, test) {
            if (!item) return null;
            if (test(item)) return item;
            for (const c of item.children) {
                const f = find(c, test);
                if (f) return f;
            }
            if (item.contentItem && item.contentItem !== item && item.children.indexOf(item.contentItem) < 0) {
                const f = find(item.contentItem, test);
                if (f) return f;
            }
            return null;
        }
        // The visible separator fields, in branch order.
        function separators() {
            const out = [];
            (function walk(item) {
                if (!item) return;
                if (item.placeholderText === "Add label" && item.visible) out.push(item);
                for (const c of item.children) walk(c);
            })(editor);
            out.sort((a, b) => a.mapToItem(null, 0, 0).y - b.mapToItem(null, 0, 0).y);
            return out;
        }
        function hexField() {
            return find(Overlay.overlay, i => i.font !== undefined && i.font.family === "monospace" && i.placeholderText !== undefined);
        }
        function state(step) {
            const pieces = [];
            for (let i = 0; i < editor.pieceModel.count; ++i) {
                const p = editor.pieceModel.get(i);
                pieces.push({ component: p.component, kind: p.pieceKind, name: p.pieceName, valueType: p.valueType,
                    id: p.pieceId, defaultKind: p.defaultKind, defaultText: p.defaultText,
                    json: p.pieceJson ? JSON.parse(p.pieceJson) : null, multiline: p.multiline });
            }
            return { step: step, pieces: pieces, selected: editor.selectedPiece, editing: editor.editingPiece,
                editorText: editor.activeEditor ? editor.activeEditor.text : null,
                shape: editor.blockShape, color: editor.blockColor, icon: editor.blockIcon,
                identifier: editor.blockIdentifier, description: editor.blockDescription,
                branches: editor.branchInfo, groups: editor.previewGroups,
                separators: separators().map(f => f.text),
                custom: { open: editor.customPickerOpen, hue: editor.customHue, saturation: editor.customSaturation, value: editor.customValue },
                validation: editor.validationError, validate: editor.validate(), draft: editor.draft(),
                defaultsValid: editor.defaultsValid(), sent: JSON.parse(JSON.stringify(root.sent)) };
        }
        function run(s) {
            const op = s.op;
            if (op === "load") editor.load(JSON.parse(JSON.stringify(s.def)));
            else if (op === "reset") editor.reset();
            else if (op === "config") { for (const k in s.set) editor[k] = s.set[k]; }
            else if (op === "add") editor.addPiece(s.kind, s.valueType || "Any");
            else if (op === "addComponent") editor.addComponent();
            else if (op === "edit") {
                editor.focusPiece(s.piece);
                wait(0);
                if (s.text !== undefined) editor.activeEditor.text = s.text;
            } else if (op === "type") editor.activeEditor.text = s.text;
            else if (op === "commit") editor.commitPiece();
            else if (op === "escape") { editor.activeEditor = null; editor.editingPiece = -1; }
            else if (op === "canvas") { editor.commitPiece(); editor.commitSeparatorEdits(); editor.selectedPiece = -1; }
            else if (op === "move") editor.moveSelected(s.delta);
            else if (op === "remove") editor.removeSelected();
            else if (op === "moveBranch") editor.moveBranch(s.ordinal, s.delta);
            else if (op === "removeBranch") editor.removeBranch(s.ordinal);
            else if (op === "sepType") separators()[s.ordinal].text = s.text;
            else if (op === "sepFocus") { const f = separators()[s.ordinal]; f.forceActiveFocus(); }
            else if (op === "sepCommit") separators()[s.ordinal].editingFinished();
            else if (op === "default") editor.setInputDefault(s.piece, s.kind, s.text);
            else if (op === "choices") editor.setChoices(s.piece, s.text);
            else if (op === "ui") editor.updatePieceUi(s.piece, s.patch);
            else if (op === "button") editor.updateButton(s.piece, s.patch);
            else if (op === "multiline") editor.pieceModel.setProperty(s.piece, "multiline", s.on);
            else if (op === "shape") editor.blockShape = s.shape;
            else if (op === "returns") editor.blockShape = s.on ? editor.firstShape(["ReturnsValue", "ReturnsBool"]) : editor.firstShape(["Normal", "Ending"]);
            else if (op === "color") { editor.blockColor = s.color; editor.customPickerOpen = false; }
            else if (op === "custom") editor.toggleCustomPicker();
            else if (op === "pickField") { editor.customSaturation = s.s; editor.customValue = s.v; editor.updateCustomColor(); }
            else if (op === "pickHue") { editor.customHue = s.h; editor.updateCustomColor(); }
            else if (op === "hex") {
                find(editor, i => i.objectName === "appearanceButton").clicked();
                wait(0);
                const f = hexField();
                f.text = s.text;
                f.editingFinished();
                editor.closePopups();
            }
            else if (op === "icon") editor.blockIcon = s.name;
            else if (op === "details") { editor.blockIdentifier = s.identifier; editor.blockDescription = s.description; }
            else if (op === "submit") editor.submit();
            else if (op === "fail") editor.fail(s.message);
            else fail("unknown op " + op);
        }

        function test_trace() {
            Motion.durationScale = 0;
            const script = read(Qt.resolvedUrl("script.json"));
            for (const c of script.cases) {
                editor.allowBranches = true;
                editor.allowReporterBranches = true;
                editor.allowDefaults = true;
                editor.allowCustomColor = true;
                editor.shapes = ["Normal", "Ending", "ReturnsValue", "ReturnsBool"];
                editor.closePopups();
                if (c.config) for (const k in c.config) editor[k] = c.config[k];
                if (c.def) editor.load(JSON.parse(JSON.stringify(c.def)));
                else editor.reset();
                wait(0);
                root.sent = [];
                const states = [state(null)];
                for (const s of c.steps) {
                    // An op QML throws on (a removal with nothing selected) just stops there.
                    try { run(s); } catch (e) { console.log("THREW " + c.name + " " + JSON.stringify(s) + " " + e); }
                    wait(0);
                    states.push(state(s));
                }
                console.log("PARITY-DEFINITION " + JSON.stringify({ name: c.name, config: c.config || {}, def: c.def || null, states: states }));
            }
            console.log("PARITY-DEFINITION-DONE");
        }
    }
}
