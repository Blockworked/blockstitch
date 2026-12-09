import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0

Item {
    id: scene
    width: 900; height: 600

    readonly property var row: ({ icon: "play", head: [{ kind: "label", text: "menu test" }] })

    InstructionBlock {
        id: top
        x: 20; y: 20
        strandId: "s1"; path: [{ index: 0 }]
        instruction: ({ id: "a", type: "MenuTest" })
    }
    InstructionBlock {
        id: below
        x: 20; y: 120
        strandId: "s1"; path: [{ index: 1 }]
        instruction: ({ id: "b", type: "MenuTest" })
    }
    PalettePanel {
        id: palette
        x: 300; width: 580; height: 600
        variables: ["score"]
    }
    SignalSpy { id: setSpy; target: palette; signalName: "setVariableValueRequested" }

    TestCase {
        name: "BlockMenu"
        when: windowShown

        function initTestCase() {
            BlockRegistry.registerRows({ MenuTest: scene.row });
            BlockRegistry.blockMenu = [{ id: "top", text: "Top only", when: (ins, sid, path) => path.length === 1 && path[0].index === 0 },
                                       { id: "all", text: "Everywhere" }];
        }
        function cleanupTestCase() { BlockRegistry.blockMenu = []; }

        function descendants(item) {
            let result = [item];
            for (const child of item.children || []) result = result.concat(descendants(child));
            return result;
        }
        function hostRows(block, choose) {
            block.openMenu(0, 0);
            const menu = block.contextMenu;
            const rows = [];
            for (let i = 0; i < menu.count; ++i) {
                const item = menu.itemAt(i);
                if (!item || !item.visible || !["Top only", "Everywhere"].includes(item.text))
                    continue;
                rows.push(item.text);
                if (item.text === choose)
                    item.triggered();
            }
            menu.close();
            return rows;
        }

        function test_hostEntriesFollowTheirWhen() {
            const edits = [];
            const sent = (action, strand, path, instruction) => edits.push({
                kind: "blockMenuAction", action: action, strand: strand,
                path: path, instruction: instruction
            });
            top.menuActionRequested.connect(sent);
            const rows = [hostRows(top, "Top only"), hostRows(below, "")];
            top.menuActionRequested.disconnect(sent);
            compare(rows, [["Top only", "Everywhere"], ["Everywhere"]]);
            compare(edits.length, 1);
            console.log("PARITY-HOST-MENU " + JSON.stringify({
                row: scene.row, strand: top.strandId,
                instructions: [top.instruction, below.instruction], rows: rows, edits: edits
            }));
        }

        function test_setValueIsOptIn() {
            tryCompare(palette, "pendingEntries", 0);
            const chip = () => descendants(palette).find(o => o.valueData && o.valueData.kind === "Var" && o.valueData.name === "score");
            verify(!!chip());
            verify(!chip().extraMenu.some(e => e.id === "set"));
            palette.offerSetVariableValue = true;
            const entry = chip().extraMenu.find(e => e.id === "set");
            verify(!!entry);
            chip().extraMenuTriggered("set");
            compare(setSpy.count, 1);
            compare(setSpy.signalArguments[0][0], "score");
        }
    }
}
