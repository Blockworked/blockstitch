import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0
import "../dump.js" as Dump

// Paints the real BlockDefinitionEditor in each state of states.json and
// prints a "PARITY-DEFINITION-PAINT {json}" line a state: what it painted,
// plus the fonts and Qt's widths.
Item {
    id: root
    width: 1000; height: 800

    BlockDefinitionEditor {
        id: editor
        width: 760; height: 620
    }

    TestCase {
        name: "DefinitionPaint"
        when: windowShown

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }

        // Every Text's implicit size, hidden ones too: a piece being edited
        // still sizes itself by its hidden label.
        function texts(item, out) {
            if (item.elide !== undefined && item.baselineOffset !== undefined && item.textFormat !== undefined && item.text.length)
                out.push({ kind: "text", text: item.text, size: item.font.pixelSize, weight: item.font.weight || (item.font.bold ? 700 : 400),
                    w: item.implicitWidth - item.leftPadding - item.rightPadding, h: item.implicitHeight - item.topPadding - item.bottomPadding });
            for (const c of item.children) texts(c, out);
            return out;
        }

        function test_paint() {
            Motion.durationScale = 0;
            Dump.canvases = true;
            const states = read(Qt.resolvedUrl("states.json"));
            for (const st of states) {
                Theme.mode = st.mode || "light";
                editor.allowBranches = st.allowBranches !== false;
                editor.allowReporterBranches = st.allowReporterBranches !== false;
                editor.allowCustomColor = st.allowCustomColor !== false;
                editor.shapes = st.shapes || ["Normal", "Ending", "ReturnsValue", "ReturnsBool"];
                editor.width = st.width || 760;
                editor.height = st.height || 620;
                if (st.def) editor.load(JSON.parse(JSON.stringify(st.def)));
                else editor.reset();
                if (st.shape) editor.blockShape = st.shape;
                if (st.color) editor.blockColor = st.color;
                if (st.icon) editor.blockIcon = st.icon;
                wait(0);
                if (st.selected !== undefined) editor.selectedPiece = st.selected;
                if (st.edit !== undefined) {
                    editor.focusPiece(st.edit);
                    wait(0);
                    if (st.text !== undefined) editor.activeEditor.text = st.text;
                }
                if (st.error) editor.fail(st.error);
                waitForRendering(editor, 200);
                wait(50);
                const s = Dump.scene(root, root.Window.window, [editor]);
                const mt = Dump.metrics(root, s.items);
                const m = Dump.geometry(editor, true).measures;
                console.log("PARITY-DEFINITION-PAINT " + JSON.stringify({ state: st, items: s.items, fonts: mt.fonts, measures: mt.measures.concat(m, texts(editor, [])) }));
            }
            console.log("PARITY-DEFINITION-PAINT-DONE");
        }
    }
}
