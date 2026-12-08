import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtTest
import com.blockworked.Blockstitch 1.0
import "../dump.js" as Dump

// Opens blockstitch's dialogs (NameDialog, TextEditorDialog,
// BlockSettingsDialog, a StitchScreenDialog) in each state of states.json
// and prints a "PARITY-DIALOG {json}" line a state: what the overlay
// painted, plus the fonts and Qt's widths.
Item {
    id: root
    width: 900; height: 700

    Component { id: nameDialog; NameDialog {} }
    Component { id: textDialog; TextEditorDialog {} }
    Component { id: settingsDialog; BlockSettingsDialog { fields: []; values: ({}) } }
    Component {
        id: screenDialog
        StitchScreenDialog {
            id: d
            property int count: 0
            standardButtons: Dialog.Ok | Dialog.Cancel
            Repeater {
                model: d.count
                delegate: StitchTextField { required property int index; Layout.fillWidth: true; text: "Field " + (index + 1) }
            }
        }
    }

    TestCase {
        name: "DialogsPaint"
        when: windowShown

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }
        function texts(item, out) {
            if (!item || !item.visible) return out;
            if (item.elide !== undefined && item.baselineOffset !== undefined && item.textFormat !== undefined && item.text.length)
                out.push({ kind: "text", text: item.text, size: item.font.pixelSize, weight: item.font.weight || (item.font.bold ? 700 : 400),
                    w: item.implicitWidth - item.leftPadding - item.rightPadding, h: item.implicitHeight - item.topPadding - item.bottomPadding });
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

        function test_dialogs() {
            Motion.durationScale = 0;
            Dump.textWraps = true;
            Dump.families = true;
            const overlay = root.Overlay.overlay;
            for (const st of read(Qt.resolvedUrl("states.json"))) {
                Theme.mode = st.mode || "light";
                root.width = st.width || 900;
                root.height = st.height || 700;
                root.Window.window.width = root.width;
                root.Window.window.height = root.height;
                wait(0);
                let d;
                if (st.dialog === "name") {
                    d = createTemporaryObject(nameDialog, root, { noun: st.noun, placeholder: st.placeholder || "" });
                    if (st.rename) d.openForRename(st.rename); else d.openForCreate();
                    if (st.error) d.fail(st.error);
                } else if (st.dialog === "text") {
                    d = createTemporaryObject(textDialog, root, { text: st.text, monospace: !!st.monospace, readOnly: !!st.readOnly });
                    d.open();
                } else if (st.dialog === "settings") {
                    d = createTemporaryObject(settingsDialog, root, { fields: st.fields, values: st.values });
                    if (st.error) d.errorText = st.error;
                    d.open();
                } else {
                    d = createTemporaryObject(screenDialog, root, { title: st.title || "", description: st.description || "", count: st.fields || 0 });
                    d.open();
                }
                tryCompare(d, "opened", true);
                waitForRendering(root, 200);
                wait(50);
                const s = Dump.scene(root, root.Window.window, [overlay]);
                const mt = Dump.metrics(root, s.items);
                const m = Dump.geometry(overlay, true).measures;
                console.log("PARITY-DIALOG " + JSON.stringify({ state: st, items: s.items, fonts: mt.fonts,
                    box: { x: d.x, y: d.y, w: d.width, h: d.height, implicitHeight: d.implicitHeight },
                    measures: mt.measures.concat(m, texts(overlay, [])) }));
                d.close();
                tryCompare(d, "visible", false);
                d.destroy();
                wait(0);
            }
            console.log("PARITY-DIALOG-DONE");
        }
    }
}
