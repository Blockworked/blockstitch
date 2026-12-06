import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0
import "../dump.js" as Dump

// Paints the real PalettePanel in each state of states.json, for the config
// palette-paint.sh copies to .doc.json, and prints a "PARITY-PALETTE-STATE
// {json}" line a state: what the panel painted, plus the fonts and Qt's widths.
Item {
    id: root
    width: 360; height: 700

    PalettePanel {
        id: panel
        width: 318; height: 700
    }

    TestCase {
        name: "PalettePaint"
        when: windowShown

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }
        // The panel's scrolling list.
        function flick(item) {
            for (const c of item.children) {
                if (c.contentY !== undefined && c.contentHeight !== undefined && String(c.parent).indexOf("ScrollView") >= 0)
                    return c;
                const f = flick(c);
                if (f) return f;
            }
            return null;
        }

        function test_paint() {
            Motion.durationScale = 0;
            const doc = read(Qt.resolvedUrl(".doc.json"));
            const states = read(Qt.resolvedUrl("states.json"));
            BlockRegistry.registerRows(doc.rows || {});
            BlockRegistry.registerOperators(doc.operators || {});
            for (const k in doc.config)
                panel[k] = doc.config[k];
            for (const st of states) {
                Theme.mode = st.mode || "light";
                panel.layout = st.layout;
                panel.width = st.width || 318;
                panel.height = st.height || 700;
                panel.flyoutOpen = !!st.flyoutOpen;
                panel.category = st.category || "all";
                panel.searchText = st.search || "";
                // A closed flyout is as wide as its rail, as Blockwork sizes it.
                if (st.layout === "flyout" && !st.flyoutOpen && !st.width)
                    panel.width = panel.railWidth;
                panel.trashActive = !!st.trash;
                panel.trashArmed = st.trash === "armed";
                wait(50);
                tryCompare(panel, "pendingEntries", 0, 5000);
                wait(50);
                const f = flick(panel);
                if (f) {
                    f.contentY = Math.min(st.scroll || 0, Math.max(0, f.contentHeight - f.height));
                    wait(0);
                }
                wait(50);
                const s = Dump.scene(root, root.Window.window, [panel]);
                const mt = Dump.metrics(root, s.items);
                const m = Dump.geometry(panel, true).measures;
                // One line a state: a log line has a length limit.
                console.log("PARITY-PALETTE-STATE " + JSON.stringify({ state: st, items: s.items, fonts: mt.fonts, measures: mt.measures.concat(m),
                    railWidth: panel.railWidth, contentWidth: panel.contentWidth, scrolled: f ? f.contentY : 0 }));
            }
            console.log("PARITY-PALETTE-DONE");
        }
    }
}
