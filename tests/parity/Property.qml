import QtQuick
import QtQuick.Controls
import QtQuick.Window
import com.blockworked.Blockstitch 1.0

// A PropertyForm for a screenshot: `shot=<state json>` as in
// property-paint/states.json, over its fields.json schema, at (10, 10) on
// the panel color; prints "PARITY-READY" once laid out.
Window {
    id: win
    width: 480; height: 800
    visible: true
    color: Theme.panel
    readonly property var shot: {
        const arg = Qt.application.arguments.find(a => a.startsWith("shot="));
        return arg ? JSON.parse(arg.slice(5)) : ({});
    }
    PropertyForm {
        id: form
        x: 10; y: 10
        onChanged: next => value = next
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
        const xhr = new XMLHttpRequest();
        xhr.open("GET", Qt.resolvedUrl("property-paint/fields.json"), false);
        xhr.send();
        const all = JSON.parse(xhr.responseText);
        form.width = shot.width || 400;
        form.labelWidth = shot.labelWidth || 78;
        form.groups = shot.groups || [];
        form.value = shot.value || ({});
        form.fields = all[shot.fields || "light"];
        for (const label of shot.flip || []) form.flip(label);
    }
    Timer {
        interval: 200; running: true
        onTriggered: {
            for (const name of shot.closeNested || []) {
                const row = win.find(form, i => i.objectName === "property-row-" + name);
                const heading = win.find(row, i => i.open !== undefined && i.cursorShape === Qt.PointingHandCursor);
                heading.clicked(null);
            }
            ready.start();
        }
    }
    Timer { id: ready; interval: 300; onTriggered: console.log("PARITY-READY") }
}
