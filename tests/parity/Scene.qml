import QtQuick
import QtQuick.Window
import com.blockworked.Blockstitch 1.0
import "dump.js" as Dump

// The G0 parity scene: a canvas with stack, header, wrap and reporter blocks.
// Run with `qml6 Scene.qml -- [dark|light]`; prints one "PARITY-DUMP {json}"
// line once it has settled, then stays open for a screenshot.
Window {
    id: win
    width: 900; height: 560
    visible: true
    color: Theme.canvas
    title: "blockstitch-qml parity"

    readonly property string mode: Qt.application.arguments.indexOf("light") >= 0 ? "light" : "dark"
    Component.onCompleted: {
        Theme.mode = mode;
        Motion.durationScale = 0;
        BlockRegistry.registerRows({
            Start: { shape: "header", icon: "play", head: [{ kind: "label", text: "when started" }] },
            Say: { icon: "message-square", head: [{ kind: "label", text: "say" }, { kind: "value", field: "SayText", key: "text" }] },
            Wait: { icon: "clock", head: [{ kind: "label", text: "wait" }, { kind: "value", field: "WaitDuration", key: "duration", unit: "ms" }] }
        });
        canvas.variables = ["score"];
        canvas.strands = sample.strands;
    }

    BlockCanvas {
        id: canvas
        anchors.fill: parent
        lazyStrands: false
    }

    QtObject {
        id: sample
        readonly property var strands: [
            { id: "a", x: -410, y: -250, instructions: [
                { id: "start", type: "Start" },
                { id: "set", type: "SetVariable", name: "score", value: { kind: "Number", value: 0 } },
                { id: "rep", type: "Repeat", count: { kind: "Number", value: 10 }, body: [
                    { id: "say", type: "Say", text: { kind: "Text", value: "Hello, world" } },
                    { id: "chg", type: "ChangeVariable", name: "score", value: { kind: "Number", value: 1 } }
                ] },
                { id: "wait", type: "Wait", duration: { kind: "Op", op: "Add", args: [
                    { kind: "Number", value: 100 }, { kind: "Number", value: 50 }], saved: { kind: "Number", value: 0 } } }
            ] },
            { id: "b", x: 20, y: -250, instructions: [
                { id: "if", type: "If", condition: { kind: "Op", op: "Gt", args: [
                    { kind: "Var", name: "score" }, { kind: "Number", value: 5 }], saved: { kind: "Bool" } }, body: [
                    { id: "say2", type: "Say", text: { kind: "Op", op: "Join", args: [
                        { kind: "Text", value: "score is " }, { kind: "Var", name: "score" }], saved: { kind: "Text", value: "" } } }
                ] },
                { id: "brk", type: "EscapeLoop" }
            ] }
        ]
    }

    Timer {
        interval: 1500; running: true
        onTriggered: console.log("PARITY-DUMP " + JSON.stringify(Dump.scene(win.contentItem, win)))
    }
}
