import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0

// Drives a StitchTextField through text/script.json with real key events and
// prints its text, cursor and selection after every step as one
// "PARITY-TEXT {json}" line, for the Rust editing model to replay.
Item {
    width: 400; height: 100
    StitchTextField { id: field; width: 300 }

    TestCase {
        name: "TextTrace"
        when: windowShown

        function keyOf(name) {
            return { Left: Qt.Key_Left, Right: Qt.Key_Right, Up: Qt.Key_Up, Down: Qt.Key_Down,
                Home: Qt.Key_Home, End: Qt.Key_End, Backspace: Qt.Key_Backspace, Delete: Qt.Key_Delete,
                Z: Qt.Key_Z, Y: Qt.Key_Y, A: Qt.Key_A, C: Qt.Key_C, V: Qt.Key_V, X: Qt.Key_X }[name];
        }
        function state() {
            return { text: field.text, cursor: field.cursorPosition,
                start: field.selectionStart, end: field.selectionEnd, selected: field.selectedText,
                canUndo: field.canUndo, canRedo: field.canRedo };
        }

        function test_trace() {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", Qt.resolvedUrl("script.json"), false);
            xhr.send();
            const steps = JSON.parse(xhr.responseText);
            field.forceActiveFocus();
            verify(field.activeFocus);
            const states = [state()];
            for (const s of steps) {
                if (s.type !== undefined) {
                    for (const ch of s.type) keyClick(ch);
                } else if (s.insert !== undefined) {
                    // keyClick only types ASCII; this is what an input method commit does.
                    field.insert(field.cursorPosition, s.insert);
                } else {
                    let mods = Qt.NoModifier;
                    if (s.shift) mods |= Qt.ShiftModifier;
                    if (s.ctrl) mods |= Qt.ControlModifier;
                    keyClick(keyOf(s.key), mods);
                }
                states.push(state());
            }
            console.log("PARITY-TEXT " + JSON.stringify({ steps: steps, states: states }));
        }
    }
}
