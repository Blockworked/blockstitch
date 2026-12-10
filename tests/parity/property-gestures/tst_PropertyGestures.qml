import QtQuick
import QtQuick.Controls
import QtTest
import com.blockworked.Blockstitch 1.0

// Drives a real PropertyForm over property-paint/fields.json through the
// steps of script.json (typing, switches, combos, sliders, buttons and
// headings) and prints a "PARITY-PROPERTY-GESTURE {json}" line a step: the
// record it reported, the value after, the rows showing and every field's text.
Item {
    id: root
    width: 480; height: 1400

    Rectangle { anchors.fill: parent; color: Theme.panel }
    Item { id: elsewhere; x: 440; y: 0; width: 40; height: 40; activeFocusOnTab: true }
    PropertyForm {
        id: form
        x: 10; y: 10; width: 400
        property var last: null
        property int count: 0
        onChanged: next => { last = next; count++; value = next; }
    }

    Component {
        id: hostColor
        Item {
            objectName: "host-color"
            implicitHeight: 30
            property var field
            property var value
            signal edited(var next)
        }
    }

    Component {
        id: hostForm
        PropertyForm {
            width: 400
            fields: [{ name: "tint", type: "color", default: "#FFFFFF" }]
            value: ({})
            editors: ({ color: hostColor })
            property bool accept: false
            property var changes: []
            onChanged: next => {
                changes = changes.concat([next]);
                if (accept) value = next;
            }
        }
    }

    TestCase {
        name: "PropertyGestures"
        when: windowShown

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }
        function all(item, test, out) {
            if (!item) return out;
            for (const c of item.children) {
                if (test(c)) out.push(c);
                all(c, test, out);
            }
            return out;
        }
        function shows(item) {
            for (let i = item; i && i !== form; i = i.parent) if (!i.visible) return false;
            return true;
        }
        function rows(path) {
            let at = [form];
            for (const name of path) {
                const next = [];
                for (const a of at) all(a, i => i.objectName === "property-row-" + name && shows(i), next);
                at = next;
            }
            return at;
        }
        function isField(i) { return i.editingFinished !== undefined && i.selectByMouse !== undefined && i.text !== undefined; }
        function control(t) {
            const found = [];
            for (const r of rows(t.rows)) {
                if (t.obj === "property-vec3") all(r, i => isField(i) && i.objectName === "" && shows(i), found);
                else all(r, i => i.objectName === t.obj && shows(i), found);
            }
            const c = found[t.idx || 0];
            verify(c, "no " + JSON.stringify(t));
            return c;
        }
        function heading(at) {
            return all(at, i => i.open !== undefined && i.cursorShape === Qt.PointingHandCursor && i.text !== undefined, [])[0];
        }
        function shown() {
            const out = [];
            const walk = (item, prefix) => {
                for (const c of item.children) {
                    if (!shows(c)) continue;
                    if (String(c.objectName).startsWith("property-row-")) {
                        const p = prefix.concat([c.objectName.slice(13)]);
                        out.push(p.join("/"));
                        walk(c, p);
                    } else walk(c, prefix);
                }
            };
            walk(form, []);
            return out;
        }
        function texts() { return all(form, i => isField(i) && shows(i), []).map(i => i.text); }
        function typeText(text) {
            for (const ch of text) {
                if (ch === "\n") keyClick(Qt.Key_Return);
                else keyClick(ch);
            }
        }

        // Replay tst_PropertyForm.qml's host editor with both host responses.
        function test_hostEditorsWin() {
            const custom = createTemporaryObject(hostForm, root);
            verify(custom);
            tryVerify(() => findChild(custom, "host-color") !== null);
            const editor = findChild(custom, "host-color");
            const snapshot = () => ({
                field: editor.field,
                shown: editor.value,
                value: custom.value,
                changes: custom.changes,
                builtIn: findChild(custom, "property-text") !== null
            });
            const before = snapshot();
            compare(before.shown, "#FFFFFF");
            verify(!before.builtIn);

            editor.edited("#FF0000");
            compare(custom.changes[0].tint, "#FF0000");
            compare(editor.value, "#FFFFFF");
            const declined = snapshot();

            custom.accept = true;
            editor.edited("#FF0000");
            compare(editor.value, "#FF0000");
            console.log("PARITY-PROPERTY-HOST " + JSON.stringify({ before, declined, accepted: snapshot() }));
        }

        function test_gestures() {
            Motion.durationScale = 0;
            const fields = read(Qt.resolvedUrl("../property-paint/fields.json"));
            for (const c of read(Qt.resolvedUrl("script.json"))) {
                form.fields = [];
                form.flipped = {};
                wait(0);
                form.value = JSON.parse(JSON.stringify(c.value));
                form.fields = fields[c.fields];
                waitForRendering(form, 200);
                c.steps.forEach((s, n) => {
                    const before = form.count;
                    if (s.type) {
                        const f = control(s.type);
                        mouseClick(f, 5, 5);
                        keyClick(Qt.Key_A, Qt.ControlModifier);
                        if (s.text === "") keyClick(Qt.Key_Delete);
                        typeText(s.text);
                        if (s.type.obj === "property-multiline") mouseClick(elsewhere, 5, 5);
                        else keyClick(Qt.Key_Return);
                    } else if (s.toggle) {
                        mouseClick(control(s.toggle), 19, 14);
                    } else if (s.pick) {
                        control(s.pick).activated(s.index);
                    } else if (s.slide) {
                        const sl = control(s.slide);
                        const x = 6 + 8 + s.at * (sl.width - 12 - 16);
                        mousePress(sl, x, sl.height / 2);
                        mouseRelease(sl, x, sl.height / 2);
                    } else if (s.click) {
                        const b = control(s.click);
                        mouseClick(b, b.width / 2, b.height / 2);
                    } else if (s.heading) {
                        mouseClick(heading(rows(s.heading)[0]), 4, 4);
                    } else if (s.section) {
                        mouseClick(heading(all(form, i => i.objectName === "property-section-" + s.section, [])[0]), 4, 4);
                    }
                    mouseClick(elsewhere, 5, 5);
                    waitForRendering(form, 200);
                    console.log("PARITY-PROPERTY-GESTURE " + JSON.stringify({ case: c.case, step: n, did: s,
                        changed: form.count > before ? form.last : null, emitted: form.count - before,
                        value: form.value, rows: shown(), texts: texts() }));
                });
            }
            console.log("PARITY-PROPERTY-GESTURE-DONE");
        }
    }
}
