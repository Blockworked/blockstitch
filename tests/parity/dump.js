.pragma library
// Walks a rendered QML tree and records what it draws: rectangles, block
// silhouettes and other shapes, text, text inputs and Lucide icons, in scene
// coordinates. The GPUI spike paints the same list, so the two can be diffed
// pixel for pixel without depending on either side's layout.

// Set to record each Canvas as a box: what it draws is up to its script.
var canvases = false;
// Set to record a Rectangle's gradient, as a "gradient" item.
var gradients = false;
// Set to give a wrapping Text its line height and breaks, as a text area has.
var textWraps = false;
// Set to record font metrics per family where a text names its own.
var families = false;

function kindOf(item) {
    if (canvases && item.getContext !== undefined && item.requestPaint !== undefined) return "canvas";
    // By what an item can do rather than its type name: a QML type built on
    // a Rectangle, Text or Shape (BoxLeaf, BooleanSlot) names itself.
    if (item.outlinePath !== undefined && item.mouthHeights !== undefined) return "surface";
    if (item.name !== undefined && item.strokeWidth !== undefined && item.filled !== undefined && item.bodyFor) return "icon";
    if (item.border !== undefined && item.border.width !== undefined && item.radius !== undefined) return "rect";
    if (item.cursorPosition !== undefined && item.selectedText !== undefined && item.font !== undefined) return "input";
    if (item.elide !== undefined && item.baselineOffset !== undefined && item.textFormat !== undefined) return "text";
    if (item.preferredRendererType !== undefined && item.containsMode !== undefined) return "shape";
    if (item.fillMode !== undefined && item.sourceSize !== undefined && item.mipmap !== undefined) return "image";
    return "";
}

function col(c) { return c === undefined ? null : String(c); }

function weightOf(font) { return font.weight || (font.bold ? 700 : 400); }

function textItem(item, p, opacity) {
    const f = item.font;
    return { kind: "text", x: p.x, y: p.y, w: item.width, h: item.height, text: item.text, color: col(item.color),
        opacity: opacity, family: f.family, size: f.pixelSize > 0 ? f.pixelSize : f.pointSize * 96 / 72,
        weight: weightOf(f), italic: !!f.italic, baseline: item.baselineOffset,
        hAlign: item.horizontalAlignment,
        // An elided Text's contentWidth is what's left after eliding; keep the full width.
        contentWidth: item.elide === 1 ? item.implicitWidth - (item.leftPadding || 0) - (item.rightPadding || 0) : item.contentWidth, contentHeight: item.contentHeight, leftPadding: item.leftPadding || 0,
        elide: item.elide === 1 /* ElideRight */,
        lineHeight: item.textDocument !== undefined || wrappedText(item) ? item.contentHeight / Math.max(1, item.lineCount) : 0,
        breaks: wrappedText(item) ? textBreaks(item) : wrapBreaks(item) };
}

function wrappedText(item) {
    return textWraps && item.textDocument === undefined && item.wrapMode && item.lineCount > 1;
}

// A Text has no positionAt: lay the same text out in a TextEdit as wide.
function textBreaks(item) {
    const e = Qt.createQmlObject("import QtQuick; TextEdit { textFormat: TextEdit.PlainText }", item);
    e.font = item.font;
    e.wrapMode = item.wrapMode;
    e.width = item.width - (item.leftPadding || 0) - (item.rightPadding || 0);
    e.text = item.text;
    const out = wrapBreaks(e) || [];
    if (e.lineCount !== item.lineCount) console.warn("textBreaks: " + e.lineCount + " lines, Text has " + item.lineCount);
    e.destroy();
    return out;
}

// Where a wrapping text area's lines start, past the first (the newlines
// it holds count too), so a painter wraps where Qt did.
function wrapBreaks(item) {
    if (item.textDocument === undefined || !item.wrapMode || item.lineCount < 2) return undefined;
    const line = item.contentHeight / item.lineCount, out = [];
    for (let i = 1; i < item.lineCount; ++i)
        out.push(item.positionAt(item.leftPadding, item.topPadding + line * (i + 0.5)));
    return out;
}

function scene(root, win, starts) {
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
            // A turned icon: its box before turning, and the angle.
            const at = item.rotation && item.parent ? item.parent.mapToItem(root, item.x, item.y) : p;
            out.push({ kind: "icon", x: at.x, y: at.y, w: item.width, h: item.height, name: item.name,
                body: item.bodyFor(item.name), color: col(item.color), strokeWidth: item.strokeWidth,
                filled: item.filled, opacity: opacity, rotation: item.rotation || 0 });
            return;
        } else if (kind === "rect" && gradients && item.gradient) {
            const g = item.gradient;
            const unset = String(item.border.color) === "#000000";
            out.push({ kind: "gradient", x: p.x, y: p.y, w: item.width, h: item.height, radius: item.radius,
                border: unset ? null : col(item.border.color), borderWidth: unset ? 0 : item.border.width, opacity: opacity,
                horizontal: g.orientation === 1 /* Gradient.Horizontal */,
                stops: Array.from(g.stops).map(s => ({ position: s.position, color: col(s.color) })) });
        } else if (kind === "rect") {
            if (item.color.a > 0 || (item.border.width > 0 && item.border.color.a > 0)) {
                // An unset border reads as 1 px black but isn't drawn; no theme border is black.
                const unset = String(item.border.color) === "#000000";
                out.push({ kind: "rect", x: p.x, y: p.y, w: item.width, h: item.height, color: col(item.color),
                    radius: item.radius, border: unset ? null : col(item.border.color), borderWidth: unset ? 0 : item.border.width,
                    opacity: opacity });
            }
        } else if (kind === "text") {
            if (item.text.length) out.push(textItem(item, p, opacity));
        } else if (kind === "input") {
            if (item.text.length) {
                // A TextInput's baselineOffset can be stale; its line sits where
                // its cursor does, so the baseline is that plus the ascent.
                const t = Object.assign(textItem(item, p, opacity), { kind: "text", input: true });
                const fm = Qt.createQmlObject("import QtQuick; FontMetrics {}", item);
                fm.font = item.font;
                t.baseline = item.cursorRectangle.y + fm.ascent;
                fm.destroy();
                out.push(t);
            }
        } else if (kind === "shape") {
            for (const d of item.data) {
                if (!String(d).startsWith("QQuickShapePath")) continue;
                let svg = d.pathElements.length && d.pathElements[0].path !== undefined ? d.pathElements[0].path : "";
                // Straight lines from a start point, as a comment's connector.
                if (!svg && d.pathElements.length && d.pathElements[0].relativeX !== undefined)
                    svg = "M" + d.startX + " " + d.startY + Array.from(d.pathElements).map(e => " L" + e.x + " " + e.y).join("");
                if (svg) out.push({ kind: "path", x: p.x, y: p.y, w: item.width, h: item.height, svg: svg,
                    fill: col(d.fillColor), stroke: col(d.strokeColor), strokeWidth: d.strokeWidth, opacity: opacity,
                    scale: item.mapToItem(root, 1, 0).x - p.x });
            }
        } else if (kind === "canvas") {
            out.push({ kind: "canvas", x: p.x, y: p.y, w: item.width, h: item.height, opacity: opacity });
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
    if (starts) for (const s of starts) walk(s, 1);
    else walk(root, 1);
    return { width: win.width, height: win.height, dpr: win.screen ? win.screen.devicePixelRatio : 1,
        background: col(win.color), items: out };
}

// What the strands alone paint, in scene coordinates, plus the font
// metrics behind every text baseline in it.
function strandScene(root, win) {
    const starts = [];
    (function find(item) {
        if (!item || !item.visible) return;
        if (item.sid !== undefined && item.blockList !== undefined) { starts.push(item); return; }
        for (let i = 0; i < item.children.length; ++i) find(item.children[i]);
    })(root);
    const s = scene(root, win, starts);
    return Object.assign({ items: s.items }, metrics(root, s.items));
}

// The font metrics behind every text baseline in `items`, and how Qt
// measured each painted string, for texts the geometry skips.
function metrics(root, items) {
    const fonts = [], seen = {};
    const fm = Qt.createQmlObject("import QtQuick; FontMetrics {}", root);
    for (const it of items) {
        if (it.kind !== "text") continue;
        const own = families && it.family !== "Sans Serif";
        const key = it.size + "/" + it.weight + (own ? "/" + it.family : "");
        if (seen[key]) continue;
        seen[key] = true;
        const m = own ? Qt.createQmlObject("import QtQuick; FontMetrics {}", root) : fm;
        if (own) m.font.family = it.family;
        m.font.pixelSize = it.size;
        m.font.weight = it.weight;
        const f = { size: it.size, weight: it.weight, ascent: m.ascent, height: m.height, descent: m.descent };
        if (own) { f.family = it.family; m.destroy(); }
        fonts.push(f);
    }
    fm.destroy();
    const measures = [], had = {};
    for (const it of items) {
        if (it.kind !== "text") continue;
        const m = it.input ? { kind: "input", text: it.text, size: it.size, weight: it.weight, w: it.contentWidth }
            : { kind: "text", text: it.text, size: it.size, weight: it.weight, w: it.contentWidth, h: it.contentHeight };
        const key = JSON.stringify(m);
        if (!had[key]) { had[key] = true; measures.push(m); }
    }
    return { fonts: fonts, measures: measures };
}

// The layout the Rust engine reproduces: every block, mouth, value chip,
// leaf, dropdown, icon and text under a strand, in scene coordinates, plus
// how Qt measured each string so the engine can be fed the same widths.
function typeName(item) {
    return String(item).split("(")[0].replace(/(_QMLTYPE_\d+)?(_QML_\d+)?$/, "");
}

const geometryTypes = { InstructionBlock: 1, BlockMouth: 1, ValueChip: 1, TextLeaf: 1, StitchComboBox: 1, LucideIcon: 1, QQuickText: 1,
    StitchTextField: 1, EnumLeaf: 1, KeycapLeaf: 1, PickLeaf: 1, SummaryLeaf: 1, BoxLeaf: 1, BlockSurface: 1 };
// Plain items that matter, by objectName.
const namedTypes = { componentCapsule: "ComponentCapsule", addComponentButton: "AddComponent",
    removeComponentButton: "RemoveComponent", multilineBadge: "Badge", blockBoxes: "Boxes",
    definitionComponentGroup: "DefinitionGroup", definitionBasePiece: "DefinitionGroup" };
// Leaves and controls that draw their own insides.
const opaqueTypes = { BlockSurface: 1, TextLeaf: 1, StitchComboBox: 1, EnumLeaf: 1, LucideIcon: 1, StitchTextField: 1, BoxLeaf: 1 };

function findNamed(item, name) {
    if (item.objectName === name) return item;
    for (let i = 0; i < item.children.length; ++i) {
        const f = findNamed(item.children[i], name);
        if (f) return f;
    }
    return null;
}

// `all`: measure every item, not just those under a strand (the palette).
function geometry(root, all) {
    const strands = [], boxes = [], measures = [], seen = {};
    let metrics = null;
    function measure(m) {
        const key = JSON.stringify(m);
        if (!seen[key]) { seen[key] = true; measures.push(m); }
    }
    function advance(font, text) {
        if (!metrics) metrics = Qt.createQmlObject("import QtQuick; TextMetrics {}", root);
        metrics.font = font;
        metrics.text = text;
        return metrics.advanceWidth;
    }
    function walk(item, inStrand) {
        if (!item || !item.visible) return;
        const p = item.mapToItem(null, 0, 0);
        if (item.sid !== undefined && item.blockList !== undefined) {
            strands.push({ id: item.sid, x: p.x, y: p.y, sx: item.sx, sy: item.sy });
            inStrand = true;
        }
        let type = typeName(item);
        const named = item.objectName || "";
        if (namedTypes[named]) type = namedTypes[named];
        else if (named.indexOf("blockScreenButton_") === 0) type = "PieceButton";
        if (inStrand && (geometryTypes[type] || named && type !== typeName(item))) {
            const box = { type: type, x: p.x, y: p.y, w: item.width, h: item.height };
            if (type === "InstructionBlock") box.id = item.instruction ? String(item.instruction.id) : "";
            if (type === "BlockSurface") {
                box.svg = item.outlinePath;
                box.surface = { shape: item.shape, width: item.width, height: item.height, headHeight: item.headHeight,
                    midHeight: item.midHeight, footHeight: item.footHeight, spine: item.spine,
                    mouthHeights: Array.from(item.mouthHeights || []), headNotch: item.headNotch, footTab: item.footTab,
                    flatEnds: Array.from(item.flatEnds || []), partTab: item.partTab, partMouths: Array.from(item.partMouths || []) };
            }
            if (type === "LucideIcon") box.name = item.name;
            if (type === "QQuickText") {
                box.text = item.text;
                measure({ kind: "text", text: item.text, size: item.font.pixelSize, weight: weightOf(item.font),
                    w: item.implicitWidth - item.leftPadding - item.rightPadding, h: item.implicitHeight - item.topPadding - item.bottomPadding });
                measure({ kind: "advance", text: item.text, size: item.font.pixelSize, weight: weightOf(item.font), w: advance(item.font, item.text) });
            }
            if (type === "StitchComboBox" || type === "EnumLeaf") {
                box.text = item.displayText;
                measure({ kind: "advance", text: item.displayText, size: item.font.pixelSize, weight: weightOf(item.font), w: advance(item.font, item.displayText) });
            }
            if (type === "TextLeaf" || type === "StitchTextField") {
                const input = type === "TextLeaf" ? item.children[0] : item;
                box.text = input.text;
                measure({ kind: "input", text: input.text, size: input.font.pixelSize, weight: weightOf(input.font), w: input.contentWidth });
            }
            if (type === "BoxLeaf") {
                const area = findNamed(item, "multilineBoxArea");
                box.text = area.text;
                measure({ kind: "edit", text: area.text, size: area.font.pixelSize, weight: weightOf(area.font), w: area.contentWidth, h: area.lineCount });
                measure({ kind: "lineHeight", text: "", size: area.font.pixelSize, weight: weightOf(area.font), w: item.lineHeight });
            }
            boxes.push(box);
            if (opaqueTypes[type]) return;
        }
        for (let i = 0; i < item.children.length; ++i) walk(item.children[i], inStrand);
    }
    walk(root, !!all);
    return { strands: strands, boxes: boxes, measures: measures };
}
