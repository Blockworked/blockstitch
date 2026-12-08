import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtTest
import com.blockworked.Blockstitch 1.0

// Opens the dialogs of ../dialogs-paint/states.json and drives them through
// script.json (typing, keys, buttons, the checkbox, a press outside),
// printing a "PARITY-DIALOG-GESTURE {json}" line a step: what the dialog
// emitted, whether it is open, and its fields' texts and drafts after.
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
        name: "DialogsGestures"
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
            for (let i = item; i; i = i.parent) if (!i.visible) return false;
            return true;
        }
        function isField(i) { return i.editingFinished !== undefined && i.selectByMouse !== undefined && i.text !== undefined && i.textDocument === undefined; }
        function isArea(i) { return i.textDocument !== undefined && i.wrapMode !== undefined && i.selectByMouse !== undefined; }
        function find(d, st, s) {
            const content = d.contentItem;
            if (s.click === "ok") return d.standardButton(st.readOnly ? Dialog.Close : Dialog.Ok);
            if (s.click === "cancel") {
                if (st.dialog === "settings") return all(content, i => i.text === "Cancel" && i.primary !== undefined, [])[0];
                return d.standardButton(Dialog.Cancel);
            }
            if (s.click === "apply") return all(content, i => i.objectName === "applyBlockSettings", [])[0];
            if (s.click === "x") return all(d.header, i => i.iconName === "x", [])[0];
            const id = st.fields && st.fields[s.index] ? st.fields[s.index].id : null;
            const own = i => i.parent && i.parent.modelData && i.parent.modelData.id === id;
            if (s.click === "check") return all(content, i => i.objectName === "blockSettingsBoolean" && own(i), [])[0];
            if (s.click === "area") {
                if (st.dialog === "settings") return all(content, i => i.objectName === "blockSettingsMultiline" && own(i), [])[0];
                return all(content, isArea, [])[0];
            }
            if (s.click === "field") {
                if (st.dialog === "settings") return all(content, i => i.objectName === "blockSettingsText" && own(i), [])[0];
                return all(content, i => isField(i) && shows(i), [])[s.index || 0];
            }
            return null;
        }
        function typeText(text) {
            for (const ch of text) {
                if (ch === "\n") keyClick(Qt.Key_Return);
                else keyClick(ch);
            }
        }
        function press(key) {
            const parts = key.split("+");
            const name = parts.pop();
            const mods = parts.includes("Ctrl") ? Qt.ControlModifier : Qt.NoModifier;
            const keys = { Return: Qt.Key_Return, Escape: Qt.Key_Escape, A: Qt.Key_A, End: Qt.Key_End, Backspace: Qt.Key_Backspace };
            keyClick(keys[name], mods);
        }

        function test_gestures() {
            Motion.durationScale = 0;
            const states = read(Qt.resolvedUrl("../dialogs-paint/states.json"));
            for (const c of read(Qt.resolvedUrl("script.json"))) {
                const st = states[c.state];
                Theme.mode = st.mode || "light";
                root.width = st.width || 900;
                root.height = st.height || 700;
                root.Window.window.width = root.width;
                root.Window.window.height = root.height;
                wait(0);
                let d;
                if (st.dialog === "name") {
                    d = createTemporaryObject(nameDialog, root, { noun: st.noun, placeholder: st.placeholder || "" });
                } else if (st.dialog === "text") {
                    d = createTemporaryObject(textDialog, root, { text: st.text, monospace: !!st.monospace, readOnly: !!st.readOnly });
                } else if (st.dialog === "settings") {
                    d = createTemporaryObject(settingsDialog, root, { fields: st.fields, values: st.values });
                } else {
                    d = createTemporaryObject(screenDialog, root, { title: st.title || "", description: st.description || "", count: st.fields || 0 });
                }
                const signals = [];
                d.accepted.connect(() => signals.push({ accepted: true }));
                d.rejected.connect(() => signals.push({ rejected: true }));
                if (d.submitted) d.submitted.connect((name, target) => signals.push({ submitted: name, renameTarget: target }));
                if (d.textAccepted) d.textAccepted.connect(text => signals.push({ textAccepted: text }));
                if (d.applyRequested) d.applyRequested.connect(changes => signals.push({ applyRequested: JSON.parse(JSON.stringify(changes)) }));
                if (st.dialog === "name") {
                    if (st.rename) d.openForRename(st.rename); else d.openForCreate();
                    if (st.error) d.fail(st.error);
                } else {
                    if (st.error) d.errorText = st.error;
                    d.open();
                }
                tryCompare(d, "opened", true);
                waitForRendering(root, 200);
                c.steps.forEach((s, n) => {
                    signals.length = 0;
                    if (s.click === "outside") {
                        mouseClick(root, 5, 5);
                    } else if (s.click) {
                        const item = find(d, st, s);
                        verify(item, "no " + JSON.stringify(s));
                        mouseClick(item);
                    } else if (s.key) {
                        press(s.key);
                    } else if (s.type !== undefined) {
                        typeText(s.type);
                    }
                    waitForRendering(root, 200);
                    wait(20);
                    const fields = all(d.contentItem, i => isField(i) && shows(i), []).map(i => i.text);
                    const areas = all(d.contentItem, i => isArea(i) && shows(i), []).map(i => i.text);
                    console.log("PARITY-DIALOG-GESTURE " + JSON.stringify({ case: c.case, step: n, did: s, signals: signals.slice(),
                        visible: d.visible, error: d.error !== undefined ? d.error : null,
                        errorText: d.errorText !== undefined ? d.errorText : null,
                        valid: d.valid !== undefined ? d.valid : null,
                        changes: d.changes !== undefined ? JSON.parse(JSON.stringify(d.changes)) : null,
                        fields: fields, areas: areas }));
                });
                d.close();
                tryCompare(d, "visible", false);
                d.destroy();
                wait(0);
            }
            console.log("PARITY-DIALOG-GESTURE-DONE");
        }
    }
}
