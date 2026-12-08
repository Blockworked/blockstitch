import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Window
import com.blockworked.Blockstitch 1.0

// A dialog for a screenshot: `shot=<state json>` as in
// dialogs-paint/states.json, opened over the window color; prints
// "PARITY-READY" once it has opened.
Window {
    id: win
    width: shot.width || 900; height: shot.height || 700
    visible: true
    color: Theme.window
    readonly property var shot: {
        const arg = Qt.application.arguments.find(a => a.startsWith("shot="));
        return arg ? JSON.parse(arg.slice(5)) : ({});
    }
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
    Component.onCompleted: {
        Motion.durationScale = 0;
        Theme.mode = shot.mode || "light";
        const st = shot;
        let d;
        if (st.dialog === "name") {
            d = nameDialog.createObject(win.contentItem, { noun: st.noun, placeholder: st.placeholder || "" });
            if (st.rename) d.openForRename(st.rename); else d.openForCreate();
            if (st.error) d.fail(st.error);
        } else if (st.dialog === "text") {
            d = textDialog.createObject(win.contentItem, { text: st.text, monospace: !!st.monospace, readOnly: !!st.readOnly });
            d.open();
        } else if (st.dialog === "settings") {
            d = settingsDialog.createObject(win.contentItem, { fields: st.fields, values: st.values });
            if (st.error) d.errorText = st.error;
            d.open();
        } else {
            d = screenDialog.createObject(win.contentItem, { title: st.title || "", description: st.description || "", count: st.fields || 0 });
            d.open();
        }
        ready.start();
    }
    Timer { id: ready; interval: 400; onTriggered: console.log("PARITY-READY") }
}
