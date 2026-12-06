import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Window
import com.blockworked.Blockstitch 1.0
import "dump.js" as Dump

// The Stitch popups open, one per run, for the G3 popups.
// `SCENE=Popups.qml qml.sh [dark|light] case=<combo|menu|dialog|page|scroll> [dump]`:
// `dump` prints "PARITY-POPUP {json}" (the case, every item the window
// paints and Qt's text measures) and quits; without it, it prints
// "PARITY-DUMP" and stays open for a screenshot.
Window {
    id: win
    width: 900; height: 600
    visible: true
    color: Theme.window
    title: "blockstitch-qml popups"

    readonly property string mode: Qt.application.arguments.indexOf("light") >= 0 ? "light" : "dark"
    readonly property string which: {
        for (const a of Qt.application.arguments)
            if (a.startsWith("case=")) return a.slice(5);
        return "combo";
    }

    StitchComboBox {
        id: combo
        x: 20; y: 20; width: 160
        visible: win.which === "combo"
        model: ["Linear", "Ease in", "Ease out", "Step"]
        currentIndex: 1
    }

    StitchMenu {
        id: menu
        x: 40; y: 40
        StitchMenuItem { text: "Copy"; iconName: "copy"; shortcutText: "Ctrl+C" }
        StitchMenuItem { text: "Paste"; iconName: "clipboard"; shortcutText: "Ctrl+V"; enabled: false }
        StitchMenuItem { text: "Rename" }
        StitchMenuItem { text: "Delete block"; iconName: "trash-2"; danger: true; shortcutText: "Del" }
    }

    StitchDialog {
        id: dialog
        title: "Rename block"
        width: 380
        standardButtons: Dialog.Ok | Dialog.Cancel
        StitchTextField { width: parent.width; text: "Move forward" }
    }

    StitchListView {
        id: list
        visible: win.which === "scroll"
        x: 20; y: 20; width: 200; height: 160
        model: 20
        delegate: Text {
            required property int index
            width: 200; height: 32
            text: "Row " + index
            color: Theme.text; font.pixelSize: 13
            verticalAlignment: Text.AlignVCenter
        }
    }

    StitchPage {
        id: page
        visible: win.which === "page"
        width: 420; height: 320
        title: "Settings"
        description: "How the canvas looks and behaves."
        StitchSwitch { Accessible.name: "Snap to grid"; checked: true }
        StitchTextField { Layout.fillWidth: true; text: "Untitled" }
    }

    Component.onCompleted: {
        Theme.mode = mode;
        Motion.durationScale = 0;
        if (which === "combo") combo.popup.open();
        else if (which === "menu") { menu.open(); menu.currentIndex = 0; }
        else if (which === "dialog") dialog.open();
        else if (which === "scroll") {
            // A bar shows only while scrolling; hold it on for the dump.
            list.ScrollBar.vertical.policy = ScrollBar.AlwaysOn;
            list.contentY = 100;
        }
    }

    Timer {
        interval: 800; running: true
        onTriggered: {
            // The overlay, where popups live, is the content's last child.
            const root = win.contentItem;
            if (Qt.application.arguments.indexOf("dump") >= 0) {
                try {
                    const s = Dump.scene(root, win);
                    console.log("PARITY-POPUP " + JSON.stringify(Object.assign({ mode: win.mode, which: win.which, items: s.items },
                        Dump.metrics(root, s.items))));
                } finally {
                    Qt.quit();
                }
            } else
                console.log("PARITY-DUMP " + JSON.stringify(Dump.scene(root, win)));
        }
    }
}
