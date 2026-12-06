import QtQuick
import QtQuick.Controls
import QtTest
import com.blockworked.Blockstitch 1.0

// Right-clicks a grid of points over each document on a real BlockCanvas and
// records the menu that opens (its rows and where it stands), then, for every
// fifth menu, clicks one of its rows and records what the canvas sends. One
// "PARITY-MENU {json}" line.
Item {
    id: root
    width: 1000; height: 560

    property var log: []

    BlockCanvas {
        id: canvas
        width: 900; height: 560
        lazyStrands: false
        onBlockMenuAction: (action, id, path, ins) => root.log.push({ kind: "blockMenuAction", action: action, strand: id, path: path, instruction: ins ? ins.id : null })
        onInstructionDuplicated: (id, path, ins) => root.log.push({ kind: "instructionDuplicated", strand: id, path: path, instruction: ins ? ins.id : null })
        onInstructionRemoved: (id, path) => root.log.push({ kind: "instructionRemoved", strand: id, path: path })
        onCommentForInstructionRequested: ins => root.log.push({ kind: "commentForInstructionRequested", instruction: ins ? ins.id : null })
        onDetailsRequested: type => root.log.push({ kind: "detailsRequested", type: type })
        onCanvasMenuAction: (action, x, y) => root.log.push({ kind: "canvasMenuAction", action: action, x: x, y: y })
        onCanvasNoteRequested: (x, y) => root.log.push({ kind: "canvasNoteRequested", x: x, y: y })
        onClearRequested: root.log.push({ kind: "clearRequested" })
    }

    TestCase {
        name: "MenuTrace"
        when: windowShown

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }
        // The open menus' lists (a StitchListView over a Menu's contentModel).
        function menus(item, out) {
            for (const c of item.children) {
                if (c.visible && c.model && c.model.get !== undefined && c.currentIndex !== undefined)
                    out.push(c);
                else if (c.visible)
                    menus(c, out);
            }
            return out;
        }

        function test_trace() {
            Motion.durationScale = 0;
            BlockRegistry.blockMenu = [{ id: "run", icon: "play", text: "Run strand" },
                                       { id: "forget", icon: "eraser", text: "Forget", danger: true }];
            BlockRegistry.canvasMenu = [{ id: "tidy", icon: "layout-grid", text: "Tidy up" }];
            const out = [];
            let opened = 0;
            for (const name of ["basic", "pieces", "custom"]) {
                const doc = read(Qt.resolvedUrl("../docs/" + name + ".json"));
                BlockRegistry.registerRows(doc.rows || {});
                BlockRegistry.registerOperators(doc.operators || {});
                canvas.variables = doc.variables || [];
                canvas.lists = doc.lists || [];
                canvas.blockDefinitions = doc.definitions || [];
                canvas.canPaste = name === "pieces";
                canvas.strands = [];
                wait(0);
                canvas.strands = JSON.parse(JSON.stringify(doc.strands));
                wait(50);
                for (let y = 10; y < 560; y += 20) {
                    for (let x = 10; x < 900; x += 20) {
                        root.log = [];
                        const o = canvas.workspaceItem.mapToItem(root, canvas.originOffsetX, canvas.originOffsetY);
                        mouseMove(root, x, y);
                        mouseClick(root, x, y, Qt.RightButton);
                        wait(0);
                        const lists = menus(root.Overlay.overlay, []);
                        const entry = { doc: name, origin: [o.x, o.y], at: [x, y], menus: [] };
                        for (const list of lists) {
                            const rows = [];
                            const shown = [];
                            for (let i = 0; i < list.model.count; ++i) {
                                const it = list.model.get(i);
                                if (!it.visible) continue;
                                rows.push({ text: it.text, iconName: it.iconName, danger: it.danger, enabled: it.enabled });
                                shown.push(it);
                            }
                            const p = list.parent.mapToItem(root, 0, 0);
                            entry.menus.push({ x: p.x, y: p.y, rows: rows, shown: shown });
                        }
                        if (entry.menus.length) {
                            const m = entry.menus[entry.menus.length - 1];
                            if (opened++ % 5 === 0) {
                                const k = Math.floor(opened / 5) % m.shown.length;
                                const it = m.shown[k];
                                // A menu built on this click places its rows a frame later.
                                wait(20);
                                const c = it.mapToItem(root, it.width / 2, it.height / 2);
                                entry.picked = k;
                                mouseMove(root, c.x, c.y);
                                mouseClick(root, c.x, c.y);
                                wait(0);
                            }
                        }
                        // Close whatever is still open.
                        for (let i = 0; i < 3 && menus(root.Overlay.overlay, []).length; ++i) {
                            keyClick(Qt.Key_Escape);
                            wait(0);
                        }
                        for (const m of entry.menus) delete m.shown;
                        entry.sent = root.log;
                        out.push(entry);
                    }
                }
            }
            console.log("PARITY-MENU " + JSON.stringify(out));
        }
    }
}
