.pragma library
// Sweeps a ghost over the canvas and records where BlockCanvas.findSnap
// would attach it: once as a palette drag, once as a cap, and once per
// block picked up from the document. The Rust snap rules must agree.

function paths(list, base, out) {
    for (let i = 0; i < list.length; ++i) {
        const path = base.concat([{ index: i }]);
        out.push(path);
        const ins = list[i];
        const slots = ins.type === "BranchCallBlock" ? (ins.branches || []).length : (ins.then_body ? 2 : (ins.body ? 1 : 0));
        for (let k = 0; k < slots; ++k) {
            const body = ins.type === "BranchCallBlock" ? ins.branches[k] : k === 0 ? (ins.then_body || ins.body) : ins.else_body;
            const step = base.concat([{ index: i, slot: k }]);
            paths(body || [], step, out);
        }
    }
}

function copy(v) { return JSON.parse(JSON.stringify(v)); }

function sweep(canvas, doc, connectorOf) {
    const drag = canvas.branchDragState;
    const scenarios = [{ name: "palette", height: 58, cap: false, connector: "" },
                       { name: "palette-cap", height: 50, cap: true, connector: "" }];
    for (const strand of canvas.strands) {
        const all = [];
        paths(strand.instructions || [], [], all);
        for (const p of all) scenarios.push({ name: strand.id + ":" + JSON.stringify(p), strandId: strand.id, path: p });
    }
    // Every container's left edge, from a palette drag's point of view.
    const xs = {};
    const geometry = canvas.snapGeometryHelper.snapGeometry();
    const containers = geometry.containers || (geometry.containers = canvas.snapGeometryHelper.collectContainers());
    const roots = {};
    for (const s of canvas.strands) roots[s.id] = true;
    for (const c of containers) if (roots[c.strandId]) for (const dx of [-37, -36, -12, -10, -9, 0, 9, 10, 30, 36]) xs[c.x + dx] = true;
    let y0 = 1e9, y1 = -1e9;
    for (const c of containers) if (roots[c.strandId]) { y0 = Math.min(y0, c.y); y1 = Math.max(y1, c.y + c.heights.reduce((a, h) => a + h, 0)); }
    const out = [];
    for (const sc of scenarios) {
        let height = sc.height, cap = sc.cap, connector = sc.connector, whole = false;
        if (sc.strandId) {
            const strand = canvas.strandById(sc.strandId);
            const tail = canvas.listFor(strand, sc.path.slice(0, -1)).slice(sc.path[sc.path.length - 1].index);
            height = canvas.contentHeightFor(tail);
            cap = tail.length > 0 && canvas.isCapBlock(tail[tail.length - 1]);
            const first = canvas.instructionAt(strand, sc.path);
            connector = first ? connectorOf(first.type) : "";
            whole = sc.path.length === 1 && sc.path[0].index === 0;
            drag.strandId = sc.strandId;
            drag.path = sc.path;
            drag.sourceStrandId = sc.strandId;
            drag.sourceBasePath = copy(sc.path.slice(0, -1));
            drag.active = true;
        }
        const hits = [];
        for (const x of Object.keys(xs).map(Number).sort((a, b) => a - b)) {
            let prev = null, last = "";
            for (let y = y0 - 60; y <= y1 + 60; y += 2) {
                const best = canvas.findSnap(x, y, sc.strandId || "", sc.path || null, whole, prev, height, cap, connector);
                prev = best ? { targetId: best.targetId, path: best.path } : null;
                const row = best ? [best.targetId, JSON.stringify(best.path), best.x, best.y, best.targetY, best.empty, best.atEnd] : [];
                const key = JSON.stringify(row);
                if (key !== last) hits.push([x, y].concat(row));
                last = key;
            }
        }
        drag.active = false;
        drag.strandId = "";
        drag.path = [];
        drag.sourceStrandId = "";
        drag.sourceBasePath = [];
        out.push({ name: sc.name, source: sc.strandId ? { strandId: sc.strandId, path: sc.path } : null,
            height: height, cap: cap, connector: connector, whole: whole, hits: hits });
    }
    return { origin: [canvas.originOffsetX, canvas.originOffsetY], xs: Object.keys(xs).map(Number).sort((a, b) => a - b),
        ys: [y0 - 60, y1 + 60, 2], scenarios: out };
}
