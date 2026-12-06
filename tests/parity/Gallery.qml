import QtQuick
import QtQuick.Window
import com.blockworked.Blockstitch 1.0
import "dump.js" as Dump

// Every Stitch control in a spread of states, for the G3 controls kit.
// Run with `SCENE=Gallery.qml qml.sh [dark|light] [dump]`: `dump` prints one
// "PARITY-CONTROLS {json}" line (each control's spec, box and paint list) and
// quits; without it, it prints "PARITY-DUMP" and stays open for a screenshot.
Window {
    id: win
    width: 900; height: 600
    visible: true
    color: Theme.window
    title: "blockstitch-qml gallery"

    readonly property string mode: Qt.application.arguments.indexOf("light") >= 0 ? "light" : "dark"

    // Each control: its type and the properties set on it. The Rust side
    // reads these from the dump, so they are the one list of cases.
    readonly property var specs: [
        { type: "button", props: { text: "Save" } },
        { type: "button", props: { text: "Save", primary: true } },
        { type: "button", props: { text: "Delete", danger: true } },
        { type: "button", props: { text: "More", flat: true } },
        { type: "button", props: { text: "Add block", iconName: "plus" } },
        { type: "button", props: { text: "", iconName: "zoom-in", implicitWidth: 40, implicitHeight: 40, radius: 20 } },
        { type: "button", props: { text: "Pressed", down: true } },
        { type: "button", props: { text: "Pressed", primary: true, down: true } },
        { type: "button", props: { text: "Disabled", enabled: false } },
        { type: "button", props: { text: "Run", iconName: "play", iconFilled: true, iconColor: "#1597ff" } },
        { type: "check", props: { text: "Show grid" } },
        { type: "check", props: { text: "Show grid", checked: true } },
        { type: "check", props: { text: "Disabled", enabled: false } },
        { type: "check", props: { text: "Disabled on", checked: true, enabled: false } },
        { type: "switch", props: { name: "Snap to grid" } },
        { type: "switch", props: { name: "Snap to grid", checked: true } },
        { type: "switch", props: { name: "Locked", checked: true, enabled: false } },
        { type: "slider", props: { value: 0.3 } },
        { type: "slider", props: { value: 0.5, stepSize: 0.25, ticks: true } },
        { type: "slider", props: { value: 0 } },
        { type: "slider", props: { value: 1, enabled: false } },
        { type: "combo", props: { model: ["Linear", "Ease in", "Ease out"], width: 160 } },
        { type: "combo", props: { model: ["Linear", "Ease in"], down: true, width: 160 } },
        { type: "combo", props: { model: ["Disabled"], enabled: false, width: 160 } },
        { type: "combo", props: { model: ["Part style"], partStyle: true, width: 160 } },
        { type: "combo", props: { model: ["A long entry that will not fit"], width: 130 } },
        { type: "field", props: { placeholderText: "Search blocks", width: 200 } },
        { type: "field", props: { text: "Hello world", width: 200 } },
        { type: "field", props: { text: "Read only", enabled: false, width: 200 } },
        { type: "field", props: { text: "part", partStyle: true, width: 200 } },
        { type: "field", props: { placeholderText: "A placeholder longer than the field", width: 140 } }
    ]

    Component { id: button; StitchButton {} }
    Component { id: check; StitchCheckBox {} }
    Component { id: toggle; StitchSwitch {} }
    Component { id: slider; StitchSlider {} }
    Component { id: combo; StitchComboBox {} }
    Component { id: field; StitchTextField {} }
    readonly property var components: ({ button: button, check: check, "switch": toggle, slider: slider, combo: combo, field: field })

    Flow {
        id: flow
        x: 20; y: 20; width: win.width - 40
        spacing: 16
        Repeater {
            model: win.specs
            Loader {
                required property var modelData
                required property int index
                objectName: "control" + index
                sourceComponent: win.components[modelData.type]
                onLoaded: {
                    for (const k in modelData.props) {
                        if (k === "name") item.Accessible.name = modelData.props[k];
                        else item[k] = modelData.props[k];
                    }
                }
            }
        }
    }

    Component.onCompleted: {
        Theme.mode = mode;
        Motion.durationScale = 0;
    }

    Timer {
        interval: 800; running: true
        onTriggered: {
            if (Qt.application.arguments.indexOf("dump") >= 0) {
                try {
                    const controls = [];
                    for (let i = 0; i < flow.children.length; ++i) {
                        const l = flow.children[i];
                        if (!l.item) continue;
                        const c = l.item, p = c.mapToItem(null, 0, 0);
                        const s = Dump.scene(win.contentItem, win, [c]);
                        controls.push({ spec: win.specs[l.index], x: p.x, y: p.y, w: c.width, h: c.height,
                            implicitWidth: c.implicitWidth, implicitHeight: c.implicitHeight, items: s.items });
                    }
                    console.log("PARITY-CONTROLS " + JSON.stringify(Object.assign({ mode: win.mode, controls: controls },
                        Dump.metrics(win.contentItem, [].concat.apply([], controls.map(c => c.items))))));
                } finally {
                    Qt.quit();
                }
            } else
                console.log("PARITY-DUMP " + JSON.stringify(Dump.scene(win.contentItem, win)));
        }
    }
}
