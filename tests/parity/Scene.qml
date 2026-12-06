import QtQuick
import QtQuick.Window
import com.blockworked.Blockstitch 1.0
import "dump.js" as Dump
import "snap.js" as Snap

// The parity scene: one document (docs/*.json) on a canvas.
// Run with `qml6 Scene.qml -- [dark|light] [geometry] [doc=<file>] [zoom=<z>]`; prints one "PARITY-DUMP {json}"
// line once it has settled, then stays open for a screenshot.
Window {
    id: win
    width: doc.width || 900; height: doc.height || 560
    visible: true
    color: Theme.canvas
    title: "blockstitch-qml parity"

    // The document to show: `doc=<file>` (default docs/basic.json), with the
    // host rows, operators, variables and lists it needs.
    readonly property var doc: {
        const arg = Qt.application.arguments.find(a => a.startsWith("doc="));
        const xhr = new XMLHttpRequest();
        xhr.open("GET", arg ? "file://" + arg.slice(4) : Qt.resolvedUrl("docs/basic.json"), false);
        xhr.send();
        return JSON.parse(xhr.responseText);
    }
    // As read, before the registry hangs its caches on the rows.
    readonly property string docText: JSON.stringify(doc)
    readonly property string mode: Qt.application.arguments.indexOf("light") >= 0 ? "light" : "dark"
    Component.onCompleted: {
        Theme.mode = mode;
        Motion.durationScale = 0;
        BlockRegistry.registerRows(doc.rows || {});
        BlockRegistry.registerOperators(doc.operators || {});
        canvas.variables = doc.variables || [];
        canvas.lists = doc.lists || [];
        canvas.blockDefinitions = doc.definitions || [];
        canvas.strands = doc.strands;
    }

    BlockCanvas {
        id: canvas
        anchors.fill: parent
        lazyStrands: false
    }

    // `zoom=<z>` zooms about the middle of the view, without a glide.
    Timer {
        interval: 500; running: true
        onTriggered: {
            const arg = Qt.application.arguments.find(a => a.startsWith("zoom="));
            if (arg) canvas.setZoom(Number(arg.slice(5)));
        }
    }
    Timer {
        interval: 1500; running: true
        onTriggered: {
            if (Qt.application.arguments.indexOf("snap") >= 0) {
                try {
                    console.log("PARITY-SNAP " + JSON.stringify(Snap.sweep(canvas, win.doc, t => BlockRegistry.connector(t))));
                } finally {
                    Qt.quit();
                }
            } else if (Qt.application.arguments.indexOf("geometry") >= 0) {
                try {
                    console.log("PARITY-GEOMETRY " + JSON.stringify(Object.assign(Dump.geometry(win.contentItem), { mode: win.mode, scene: Dump.strandScene(win.contentItem, win), document: JSON.parse(win.docText) })));
                } finally {
                    Qt.quit();
                }
            } else
                console.log("PARITY-DUMP " + JSON.stringify(Dump.scene(win.contentItem, win)));
        }
    }
}
