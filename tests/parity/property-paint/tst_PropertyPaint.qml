import QtQuick
import QtQuick.Controls
import QtTest
import com.blockworked.Blockstitch 1.0
import "../dump.js" as Dump

// A PropertyForm over fields.json in each state of states.json, printing a
// "PARITY-PROPERTY-PAINT {json}" line a state: what it painted, plus the
// fonts and Qt's widths.
Item {
    id: root
    width: 480; height: 1400

    Rectangle { anchors.fill: parent; color: Theme.panel }
    PropertyForm {
        id: form
        x: 10; y: 10
        onChanged: next => value = next
    }

    TestCase {
        name: "PropertyPaint"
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

        function test_paint() {
            Motion.durationScale = 0;
            Dump.canvases = true;
            Dump.textWraps = true;
            const all = read(Qt.resolvedUrl("fields.json"));
            const states = read(Qt.resolvedUrl("states.json"));
            for (const st of states) {
                Theme.mode = st.mode || "light";
                form.fields = [];
                form.groups = [];
                form.flipped = {};
                wait(0);
                form.width = st.width || 400;
                form.labelWidth = st.labelWidth || 78;
                form.groups = st.groups || [];
                form.value = JSON.parse(JSON.stringify(st.value));
                form.fields = all[st.fields];
                for (const label of st.flip || []) form.flip(label);
                waitForRendering(form, 200);
                for (const name of st.closeNested || []) {
                    const row = find(form, i => i.objectName === "property-row-" + name);
                    const heading = find(row, i => i.open !== undefined && i.cursorShape === Qt.PointingHandCursor);
                    mouseClick(heading, 4, 4);
                }
                waitForRendering(form, 200);
                wait(50);
                const s = Dump.scene(root, root.Window.window, [form]);
                const mt = Dump.metrics(root, s.items);
                const m = Dump.geometry(form, true).measures;
                console.log("PARITY-PROPERTY-PAINT " + JSON.stringify({ state: st, items: s.items, fonts: mt.fonts,
                    height: form.height, implicitHeight: form.implicitHeight,
                    measures: mt.measures.concat(m, texts(form, [])) }));
            }
            console.log("PARITY-PROPERTY-PAINT-DONE");
        }
    }
}
