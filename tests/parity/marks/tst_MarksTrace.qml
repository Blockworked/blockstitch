import QtQuick
import QtTest
import com.blockworked.Blockstitch 1.0
import "../dump.js" as Dump

// Run and debug marks on a real BlockCanvas: each block running, paused,
// with a breakpoint, with a marker, flashed and flashed with a marker, dark
// and light, recording what each paints beyond the plain canvas (silhouettes
// and their outline widths, the breakpoint bar, the marker) and what a click
// on a bar or marker sends. Then everything at once under a coarse hover grid.
// One "PARITY-MARKS {json}" line per document and mode.
Item {
    id: root
    width: 1000; height: 560

    BlockCanvas {
        id: canvas
        width: 900; height: 560
        lazyStrands: false
    }

    TestCase {
        name: "MarksTrace"
        when: windowShown

        property var sent: []

        function read(url) {
            const xhr = new XMLHttpRequest();
            xhr.open("GET", url, false);
            xhr.send();
            return JSON.parse(xhr.responseText);
        }
        // Every block id, depth first, as the document holds them.
        function ids(list, out) {
            for (const ins of list || []) {
                out.push(ins.id);
                for (const k of Object.keys(ins)) {
                    const v = ins[k];
                    if (k === "branches")
                        for (const b of v || []) ids(b, out);
                    else if (Array.isArray(v) && v.length && v[0] && v[0].type !== undefined && v[0].id !== undefined)
                        ids(v, out);
                }
            }
            return out;
        }
        function r2(v) { return Math.round(v * 100) / 100; }
        // What shows, compactly: silhouettes with their outline width,
        // rectangles, other paths and texts.
        function painted() {
            const out = [];
            for (const i of Dump.scene(root, root.Window.window, [canvas.workspaceItem]).items) {
                if (!(i.x < canvas.width && i.y < canvas.height && i.x + i.w > 0 && i.y + i.h > 0)) continue;
                if (i.surface) out.push(["s", i.x, i.y, i.w, i.h, i.stroke, r2(i.strokeWidth)]);
                else if (i.kind === "path") out.push(["p", i.x, i.y, i.w, i.h, i.stroke, r2(i.strokeWidth), i.fill]);
                else if (i.kind === "rect") out.push(["r", i.x, i.y, i.w, i.h, i.color, i.radius, i.border, i.borderWidth]);
                else if (i.kind === "text") out.push(["t", i.x, i.y, i.w, i.h, i.text, i.color, i.size, i.weight, r2(i.baseline)]);
            }
            return out;
        }
        function diff(now, rest) {
            const still = {};
            for (const r of rest) { const k = JSON.stringify(r); still[k] = (still[k] || 0) + 1; }
            const out = [];
            now.forEach((s, i) => {
                const k = JSON.stringify(s);
                if (still[k]) still[k] -= 1;
                else out.push(s.concat([i]));
            });
            return out;
        }
        function clear() {
            canvas.runningIds = [];
            canvas.pausedIds = [];
            canvas.breakpointIds = [];
            canvas.blockMarks = {};
            canvas.canvasState.flashId = "";
            wait(0);
        }
        // Clicks the middle of the lit rectangle `w` wide and records what it sent.
        function clickMark(lit, w) {
            const r = lit.find(l => l[0] === "r" && l[3] === w);
            if (!r) return null;
            const at = [r[1] + r[3] / 2, r[2] + r[4] / 2];
            sent = [];
            mouseClick(root, at[0], at[1]);
            wait(0);
            mouseMove(root, 950, 300);
            wait(0);
            return { at: at, sent: sent };
        }

        function test_trace() {
            Motion.durationScale = 0;
            canvas.breakpointClicked.connect(id => sent.push(["breakpointClicked", id]));
            canvas.markClicked.connect(id => sent.push(["markClicked", id]));
            canvas.strandMoved.connect((s, x, y) => sent.push(["strandMoved", s, x, y]));
            canvas.instructionSplit.connect((s, p, x, y) => sent.push(["instructionSplit", s, p, x, y]));
            for (const mode of ["dark", "light"]) {
                Theme.mode = mode;
                for (const name of ["basic", "pieces", "custom", "parts"]) {
                    const doc = read(Qt.resolvedUrl("../docs/" + name + ".json"));
                    BlockRegistry.registerRows(doc.rows || {});
                    BlockRegistry.registerOperators(doc.operators || {});
                    canvas.variables = doc.variables || [];
                    canvas.lists = doc.lists || [];
                    canvas.blockDefinitions = doc.definitions || [];
                    canvas.strands = [];
                    clear();
                    canvas.strands = JSON.parse(JSON.stringify(doc.strands));
                    wait(50);
                    mouseMove(root, 950, 300);
                    wait(0);
                    const o = canvas.workspaceItem.mapToItem(root, canvas.originOffsetX, canvas.originOffsetY);
                    const rest = painted();
                    const all = [];
                    for (const s of doc.strands) ids(s.instructions, all);
                    const cases = [];
                    const lit = [];
                    const add = (c, now) => { const d = diff(now, rest); cases.push(c); lit.push(d); return d; };
                    for (const id of all) {
                        canvas.runningIds = [id]; wait(0);
                        add({ running: [id] }, painted());
                        clear();
                        canvas.pausedIds = [id]; wait(0);
                        add({ paused: [id] }, painted());
                        clear();
                        canvas.breakpointIds = [id]; wait(0);
                        let d = add({ breakpoints: [id] }, painted());
                        cases[cases.length - 1].click = clickMark(d, 4);
                        clear();
                        canvas.blockMarks = { [id]: "Stopped here" }; wait(0);
                        d = add({ marks: [id] }, painted());
                        cases[cases.length - 1].click = clickMark(d, 18);
                        clear();
                        canvas.canvasState.flashId = id; wait(0);
                        add({ flash: id }, painted());
                        canvas.blockMarks = { [id]: "Stopped here" }; wait(0);
                        add({ flash: id, marks: [id] }, painted());
                        clear();
                    }
                    // Everything at once, then the pointer over a coarse grid.
                    const every = { running: all.filter((_, i) => i % 2 === 0), paused: [all[all.length - 1]],
                        breakpoints: all.filter((_, i) => i % 3 === 0), marks: all.filter((_, i) => i % 4 === 1) };
                    canvas.runningIds = every.running;
                    canvas.pausedIds = every.paused;
                    canvas.breakpointIds = every.breakpoints;
                    const m = {};
                    for (const id of every.marks) m[id] = "Stopped here";
                    canvas.blockMarks = m;
                    wait(0);
                    const still = painted();
                    add(every, still);
                    const points = [];
                    for (let y = 10; y < 560; y += 32) {
                        for (let x = 10; x < 900; x += 32) {
                            mouseMove(root, x, y);
                            const h = diff(painted(), still);
                            points.push(h.length ? { at: [x, y], lit: h } : { at: [x, y] });
                        }
                    }
                    mouseMove(root, 950, 300);
                    clear();
                    // Metrics for the marker's text, which the documents don't hold.
                    canvas.blockMarks = { [all[0]]: "Stopped here" }; wait(0);
                    const marker = Dump.scene(root, root.Window.window, [canvas.workspaceItem]).items
                        .filter(i => i.kind === "text" && i.text === "!");
                    const metrics = Dump.metrics(root, marker);
                    clear();
                    // One line per document: a log line stops at 2 MB.
                    console.log("PARITY-MARKS " + JSON.stringify({ doc: name, mode: mode, origin: [o.x, o.y], rest: rest,
                        cases: cases, lit: lit, every: every, points: points, fonts: metrics.fonts, measures: metrics.measures }));
                }
            }
            Theme.mode = "";
        }
    }
}
