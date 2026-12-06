.pragma library
// Walks a rendered QML tree and records what it draws: rectangles, block
// silhouettes and other shapes, text, text inputs and Lucide icons, in scene
// coordinates. The GPUI spike paints the same list, so the two can be diffed
// pixel for pixel without depending on either side's layout.

function kindOf(item) {
    const s = String(item);
    if (item.outlinePath !== undefined && item.mouthHeights !== undefined) return "surface";
    if (item.name !== undefined && item.strokeWidth !== undefined && item.filled !== undefined && item.bodyFor) return "icon";
    if (s.startsWith("QQuickRectangle")) return "rect";
    if (s.startsWith("QQuickText(") || s.startsWith("QQuickText_")) return "text";
    if (item.cursorPosition !== undefined && item.selectedText !== undefined && item.font !== undefined) return "input";
    if (s.startsWith("QQuickShape")) return "shape";
    if (s.startsWith("QQuickImage")) return "image";
    return "";
}

function col(c) { return c === undefined ? null : String(c); }

function weightOf(font) { return font.weight || (font.bold ? 700 : 400); }

function textItem(item, p, opacity) {
    const f = item.font;
    return { kind: "text", x: p.x, y: p.y, w: item.width, h: item.height, text: item.text, color: col(item.color),
        opacity: opacity, family: f.family, size: f.pixelSize > 0 ? f.pixelSize : f.pointSize * 96 / 72,
        weight: weightOf(f), italic: !!f.italic, baseline: item.baselineOffset,
        hAlign: item.horizontalAlignment, contentWidth: item.contentWidth, leftPadding: item.leftPadding || 0 };
}

function scene(root, win) {
    const out = [];
    function walk(item, opacity) {
        if (!item || !item.visible) return;
        opacity *= item.opacity;
        if (opacity <= 0.001) return;
        const p = item.mapToItem(root, 0, 0);
        const kind = kindOf(item);
        // Paint order is z first, then child order; children below z 0 (a
        // Control's background) paint before the item's own content.
        const kids = Array.prototype.slice.call(item.children).map((c, i) => ({ c: c, i: i }));
        kids.sort((a, b) => (a.c.z - b.c.z) || (a.i - b.i));
        if (kind) for (const k of kids) if (k.c.z < 0) walk(k.c, opacity);
        if (kind === "surface") {
            out.push({ kind: "path", x: p.x, y: p.y, w: item.width, h: item.height, svg: item.outlinePath,
                fill: col(item.fill), stroke: col(item.hovered ? item.hoverColor : item.outline),
                strokeWidth: item.outlineWidth, opacity: opacity, scale: item.mapToItem(root, 1, 0).x - p.x,
                surface: { shape: item.shape, width: item.width, height: item.height, headHeight: item.headHeight,
                    midHeight: item.midHeight, footHeight: item.footHeight, spine: item.spine,
                    mouthHeights: item.mouthHeights || [], headNotch: item.headNotch, footTab: item.footTab,
                    flatEnds: item.flatEnds || [], partTab: item.partTab, partMouths: item.partMouths || [] } });
        } else if (kind === "icon") {
            out.push({ kind: "icon", x: p.x, y: p.y, w: item.width, h: item.height, name: item.name,
                body: item.bodyFor(item.name), color: col(item.color), strokeWidth: item.strokeWidth,
                filled: item.filled, opacity: opacity });
            return;
        } else if (kind === "rect") {
            if (item.color.a > 0 || (item.border.width > 0 && item.border.color.a > 0))
                out.push({ kind: "rect", x: p.x, y: p.y, w: item.width, h: item.height, color: col(item.color),
                    radius: item.radius, border: col(item.border.color), borderWidth: item.border.width, opacity: opacity });
        } else if (kind === "text") {
            if (item.text.length) out.push(textItem(item, p, opacity));
        } else if (kind === "input") {
            if (item.text.length) {
                // A TextInput's baselineOffset ignores vertical centring; apply it here.
                const t = Object.assign(textItem(item, p, opacity), { kind: "text", input: true });
                const top = item.topPadding || 0, bottom = item.bottomPadding || 0;
                if (item.verticalAlignment === 0x80 /* AlignVCenter */)
                    t.baseline += (item.height - top - bottom - item.contentHeight) / 2;
                else if (item.verticalAlignment === 0x40 /* AlignBottom */)
                    t.baseline += item.height - top - bottom - item.contentHeight;
                out.push(t);
            }
        } else if (kind === "shape") {
            for (const d of item.data) {
                if (!String(d).startsWith("QQuickShapePath")) continue;
                const svg = d.pathElements.length && d.pathElements[0].path !== undefined ? d.pathElements[0].path : "";
                if (svg) out.push({ kind: "path", x: p.x, y: p.y, w: item.width, h: item.height, svg: svg,
                    fill: col(d.fillColor), stroke: col(d.strokeColor), strokeWidth: d.strokeWidth, opacity: opacity,
                    scale: item.mapToItem(root, 1, 0).x - p.x });
            }
        } else if (kind === "image") {
            const src = String(item.source);
            if (src.length) out.push({ kind: "image", x: p.x, y: p.y, w: item.width, h: item.height,
                source: src.length > 4000 ? src.slice(0, 4000) : src, fillMode: item.fillMode, opacity: opacity,
                scale: item.mapToItem(root, 1, 0).x - p.x });
        }
        if (item.clip) {
            // Children are clipped; record the box so a painter can clip too.
            out.push({ kind: "clip", x: p.x, y: p.y, w: item.width, h: item.height });
        }
        for (const k of kids) if (k.c.z >= 0 || !kind) walk(k.c, opacity);
        if (item.clip) out.push({ kind: "unclip" });
    }
    walk(root, 1);
    return { width: win.width, height: win.height, dpr: win.screen ? win.screen.devicePixelRatio : 1,
        background: col(win.color), items: out };
}
