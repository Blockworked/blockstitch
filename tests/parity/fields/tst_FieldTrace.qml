import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0

Item {
    id: root
    width: 900
    height: 560
    property var block: ({ id: "field-block", type: "TestFields" })
    property var edits: []
    readonly property var row: ({
        head: [{ kind: "label", text: "find" }],
        components: [{ key: "pick", label: "which match", icon: "list-ordered",
            fresh: { mode: "Nth", index: { kind: "Number", value: 1 } },
            pieces: [{ kind: "dropdown", key: "pick", index: "mode", options: [
                { value: "Nth", label: "number" }, { value: "NearMouse", label: "nearest mouse" }
            ] }, { kind: "text", key: "pick", index: "note", placeholder: "Note" }]
        }]
    })

    BlockCanvas {
        id: canvas
        anchors.fill: parent
        lazyStrands: false
        strands: [{ id: "strand", x: 40, y: 40, instructions: [root.block] }]
        onInstructionEdited: (strand, path, instruction) => {
            root.edits.push({ strand: strand, path: path, instruction: instruction });
            Qt.callLater(() => root.block = instruction);
        }
    }

    TestCase {
        name: "FieldTrace"
        when: windowShown

        function find(item, matches) {
            if (matches(item)) return item;
            for (const child of item.children || []) {
                const found = find(child, matches);
                if (found) return found;
            }
            return null;
        }

        function test_add_change_and_remove_component() {
            Motion.durationScale = 0;
            const authoredRow = JSON.parse(JSON.stringify(root.row));
            BlockRegistry.registerRows({ TestFields: root.row });
            tryVerify(() => !!findChild(canvas, "addComponentButton"));
            const plus = findChild(canvas, "addComponentButton");
            mouseClick(plus);
            const menu = findChild(plus, "addComponentMenu");
            tryCompare(menu, "opened", true);
            mouseClick(menu.itemAt(0));
            tryCompare(root.edits, "length", 1);
            tryVerify(() => !!find(canvas, child => child.choices && child.chosen === 0));
            const dropdown = find(canvas, child => child.choices && child.chosen === 0);
            mouseClick(dropdown);
            tryCompare(dropdown.popup, "opened", true);
            keyClick(Qt.Key_Down);
            keyClick(Qt.Key_Return);
            tryCompare(root.edits, "length", 2);
            verify(root.block.pick.mode === "NearMouse");
            const text = find(canvas, child => child.placeholderText === "Note");
            verify(text);
            mouseClick(text);
            keyClick(Qt.Key_Z);
            mouseClick(root, 800, 440);
            tryCompare(root.edits, "length", 3);
            mouseClick(findChild(canvas, "removeComponentButton"));
            tryCompare(root.edits, "length", 4);
            console.log("PARITY-FIELDS " + JSON.stringify({ row: authoredRow, edits: root.edits }));
        }
    }
}
