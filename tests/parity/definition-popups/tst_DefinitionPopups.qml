import QtQuick
import QtQuick.Controls
import QtTest
import com.blockworked.Blockstitch 1.0
import "../dump.js" as Dump

// Opens BlockDefinitionEditor's popups (Appearance, icon picker, Inputs,
// Details) in each state of states.json and prints a
// "PARITY-DEFINITION-POPUP {json}" line a state: what the overlay painted,
// plus the fonts and Qt's widths.
Item {
    id: root
    width: 1000; height: 800

    BlockDefinitionEditor {
        id: editor
        width: 760; height: 620
    }

    TestCase {
        name: "DefinitionPopups"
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
            return null;
        }
        function texts(item, out) {
            if (!item) return out;
            if (item.elide !== undefined && item.baselineOffset !== undefined && item.textFormat !== undefined && item.text.length)
                out.push({ kind: "text", text: item.text, size: item.font.pixelSize, weight: item.font.weight || (item.font.bold ? 700 : 400),
                    w: item.implicitWidth - item.leftPadding - item.rightPadding, h: item.implicitHeight - item.topPadding - item.bottomPadding });
            // A wrapped text's lines, and a text area's (contentWidth, lines).
            if (item.text !== undefined && item.wrapMode && item.lineCount > 1 && item.text.length)
                out.push({ kind: "wrap", text: item.text, size: item.font.pixelSize, weight: item.font.weight || (item.font.bold ? 700 : 400),
                    w: item.contentWidth, h: item.contentHeight,
                    breaks: item.textDocument === undefined ? Dump.textBreaks(item) : Dump.wrapBreaks(item) });
            if (item.textDocument !== undefined && item.text !== undefined && item.text.length)
                out.push({ kind: "edit", text: item.text, size: item.font.pixelSize, weight: item.font.weight || (item.font.bold ? 700 : 400),
                    w: item.contentWidth, h: item.lineCount });
            for (const c of item.children) texts(c, out);
            return out;
        }

        function test_popups() {
            Motion.durationScale = 0;
            Dump.canvases = true;
            Dump.gradients = true;
            Dump.textWraps = true;
            Dump.families = true;
            const overlay = root.Overlay.overlay;
            const states = read(Qt.resolvedUrl("states.json"));
            for (const st of states) {
                Theme.mode = st.mode || "light";
                editor.closePopups();
                editor.allowDefaults = st.allowDefaults !== false;
                editor.allowCustomColor = st.allowCustomColor !== false;
                root.width = st.width || 1000;
                root.height = st.height || 800;
                root.Window.window.width = root.width;
                root.Window.window.height = root.height;
                if (st.def) editor.load(JSON.parse(JSON.stringify(st.def)));
                else editor.reset();
                if (st.color) editor.blockColor = st.color;
                if (st.icon) editor.blockIcon = st.icon;
                if (st.identifier !== undefined) editor.blockIdentifier = st.identifier;
                if (st.description !== undefined) editor.blockDescription = st.description;
                wait(0);
                const button = name => find(editor, i => i.objectName === name);
                if (st.popup === "appearance") {
                    button("appearanceButton").clicked();
                    if (st.custom) { wait(0); editor.toggleCustomPicker(); }
                } else if (st.popup === "icon") {
                    editor.iconSearch = st.search || "";
                    editor.openIconPicker();
                } else if (st.popup === "inputs") {
                    button("defaultParametersButton").clicked();
                } else if (st.popup === "details") {
                    button("detailsButton").clicked();
                }
                waitForRendering(editor, 200);
                wait(50);
                const s = Dump.scene(root, root.Window.window, [overlay]);
                const mt = Dump.metrics(root, s.items);
                const m = Dump.geometry(overlay, true).measures;
                console.log("PARITY-DEFINITION-POPUP " + JSON.stringify({ state: st, items: s.items, fonts: mt.fonts,
                    measures: mt.measures.concat(m, texts(overlay, [])) }));
            }
            console.log("PARITY-DEFINITION-POPUP-DONE");
        }
    }
}
