import QtQuick
import QtQuick.Window
import com.blockworked.Blockstitch 1.0

// The palette's model under a set of queries: `doc=<file>` from palette/
// gives the panel's properties, the rows and operators to register, and the
// queries. Prints one "PARITY-PALETTE {json}" line and quits. With
// `shot=<state json>` (as palette-paint/states.json) it shows that state
// instead and prints "PARITY-READY", for a screenshot.
Window {
    id: win
    width: 360; height: 700
    visible: true
    readonly property var doc: {
        const arg = Qt.application.arguments.find(a => a.startsWith("doc="));
        const xhr = new XMLHttpRequest();
        xhr.open("GET", "file://" + arg.slice(4), false);
        xhr.send();
        return JSON.parse(xhr.responseText);
    }
    readonly property string docText: JSON.stringify(doc)
    readonly property var shot: {
        const arg = Qt.application.arguments.find(a => a.startsWith("shot="));
        return arg ? JSON.parse(arg.slice(5)) : null;
    }
    Component.onCompleted: {
        Motion.durationScale = 0;
        BlockRegistry.registerRows(doc.rows || {});
        BlockRegistry.registerOperators(doc.operators || {});
        for (const k in doc.config)
            panel[k] = doc.config[k];
        if (shot) {
            Theme.mode = shot.mode || "light";
            panel.layout = shot.layout || "rail";
            panel.flyoutOpen = !!shot.flyoutOpen;
            panel.category = shot.category || "all";
            panel.searchText = shot.search || "";
            panel.trashActive = !!shot.trash;
            panel.trashArmed = shot.trash === "armed";
        }
    }
    PalettePanel {
        id: panel
        anchors.fill: parent
    }
    function item(i) { return i.kind + ":" + i.name; }
    Timer {
        interval: 300; running: true
        onTriggered: {
            if (win.shot) {
                console.log("PARITY-READY");
                return;
            }
            try {
                const out = {
                    categories: panel.categories.map(c => c.id),
                    sections: panel.resolvedSections.map(s => ({ category: s.category, title: s.title, action: s.action,
                        items: s.items.map(win.item) })),
                    packs: panel.communityPacks.map(p => ({ id: p.id, name: p.name, blocks: p.blocks.map(d => d.id) })),
                    queries: []
                };
                for (const q of win.doc.queries) {
                    panel.searchText = q;
                    const shown = [];
                    for (const s of panel.resolvedSections)
                        for (const i of s.items)
                            if (panel.itemMatches(i)) shown.push(win.item(i));
                    out.queries.push({ query: q, searching: panel.searching, near: panel.nearSearch, noResults: panel.noResults,
                        items: shown,
                        variables: (panel.variables || []).filter(v => panel.matches(v)),
                        definitions: (panel.blockDefinitions || []).filter(d => panel.matches(panel.customLabel(d))).map(d => d.id),
                        packs: panel.communityPacks.filter(p => panel.matches(p.name)).map(p => p.id) });
                }
                out.document = JSON.parse(win.docText);
                console.log("PARITY-PALETTE " + JSON.stringify(out));
            } finally {
                Qt.quit();
            }
        }
    }
}
