import QtQuick
import QtQuick.Controls
import QtQuick.Window
import com.blockworked.Blockstitch 1.0

// Make a Block for a screenshot: `shot=<state json>` as in
// definition-popups/states.json (popup, mode, color, icon, def, ...) shows the
// editor 760x620 in a 1000x800 window with that popup open, then prints
// "PARITY-READY".
Window {
    id: win
    width: 1000; height: 800
    visible: true
    readonly property var shot: {
        const arg = Qt.application.arguments.find(a => a.startsWith("shot="));
        return arg ? JSON.parse(arg.slice(5)) : ({});
    }
    BlockDefinitionEditor {
        id: editor
        width: 760; height: 620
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
    Component.onCompleted: {
        Motion.durationScale = 0;
        Theme.mode = shot.mode || "light";
        editor.allowDefaults = shot.allowDefaults !== false;
        editor.allowCustomColor = shot.allowCustomColor !== false;
        if (shot.def) editor.load(JSON.parse(JSON.stringify(shot.def)));
        else editor.reset();
        if (shot.color) editor.blockColor = shot.color;
        if (shot.icon) editor.blockIcon = shot.icon;
        if (shot.identifier !== undefined) editor.blockIdentifier = shot.identifier;
        if (shot.description !== undefined) editor.blockDescription = shot.description;
    }
    Timer {
        interval: 200; running: true
        onTriggered: {
            const button = name => win.find(editor, i => i.objectName === name);
            if (shot.popup === "appearance") {
                button("appearanceButton").clicked();
                if (shot.custom) editor.toggleCustomPicker();
            } else if (shot.popup === "icon") {
                editor.iconSearch = shot.search || "";
                editor.openIconPicker();
            } else if (shot.popup === "inputs") {
                button("defaultParametersButton").clicked();
            } else if (shot.popup === "details") {
                button("detailsButton").clicked();
            }
            ready.start();
        }
    }
    Timer { id: ready; interval: 300; onTriggered: console.log("PARITY-READY") }
}
