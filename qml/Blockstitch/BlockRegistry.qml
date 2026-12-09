pragma Singleton
import QtQuick

// What a host's blocks look like, as data. Built-in tables cover
// blockstitch's own operators and control blocks; a host adds its vocabulary
// with `registerRows`/`registerOperators`/`registerIcons`/`registerDescriptors`.
// A statement type with no registered row draws as its icon alone.
QtObject {
    id: registry

    // Names the list/dict reporters and name dropdowns offer. BlockCanvas
    // keeps these in step with the document it shows.
    property var listNames: []
    // Optional host dialog for creating and selecting a list.
    property var listCreationHandler: null
    property var dictNames: []
    property var variableNames: []
    // Bump to re-evaluate option lists that read host state through a function.
    property int revision: 0
    // A host's summary of the state its option lists read (names, say). Bind
    // it and the registry bumps `revision` whenever it changes.
    property string optionKey: ""
    onOptionKeyChanged: revision++
    // The badge on the marked strand's first block (BlockCanvas.markedStrandId):
    // its tooltip, and a color ("" for Theme.danger).
    property var strandMark: ({ text: "", color: "" })
    // Key-order-independent JSON for a value location, so copies compare equal.
    function locationKey(loc) {
        const canon = v => Array.isArray(v) ? v.map(canon)
            : (v && typeof v === "object") ? Object.keys(v).sort().reduce((o, k) => { o[k] = canon(v[k]); return o; }, {})
            : v;
        return JSON.stringify(canon(loc));
    }
    // Extra right-click entries a host adds: [{id, text, icon, danger}]. A
    // block entry may add `when(instruction, strandId, path)` to show only
    // where it returns true, and its `text` may be a function of the same
    // three. A choice comes back as
    // BlockCanvas.blockMenuAction / canvasMenuAction.
    property var blockMenu: []
    property var canvasMenu: []

    // Click-to-preview: a click on a reporter calls `previewHandler(key, value)`
    // and the host answers with `deliverPreview(key, text, isError)`. The
    // result shows beside the chip that asked, then clears itself.
    property var previewHandler: null
    property var preview: null   // {key, text, error}
    property int previewSerial: 0
    function requestPreview(key, value) { if (previewHandler) previewHandler(key, value); }
    // A button beside an operator's `pickArg` slot, or a value piece's
    // `pick` leaf, calls `pickHandler(action, location, value, anchor)`,
    // `location` being that slot's and `anchor` the item clicked (when there
    // is one), so the host can open its own picker beside it and edit the
    // slot with the result.
    property var pickHandler: null
    function requestPick(action, location, value, anchor) { if (pickHandler) pickHandler(action, location, value, anchor || null); }
    // A reporter's key slot (an operator's `keyArg`) asks the host to record
    // a key into its value location; the host sets `capturingKey` to that
    // location's locationKey while it listens.
    property var keyCaptureHandler: null
    property string capturingKey: ""
    // While the host captures a key, the combo built so far spelled for
    // display ("Ctrl +", "Copilot + A"); "" when nothing is held yet. A
    // capturing key field shows it in place of its hint.
    property string capturePreview: ""
    function requestKeyCapture(location) { if (keyCaptureHandler) keyCaptureHandler(location); }
    function deliverPreview(key, text, isError) {
        preview = { key: key, text: text, error: !!isError };
        previewTimer.restart();
    }
    function nextPreviewKey() { return "preview-" + (++previewSerial); }
    property var previewTimer: Timer { interval: 2500; onTriggered: registry.preview = null }

    // type -> { shape, icon, head: [piece], mouths: [key], separators: [text] }
    // `shape` may be a function(instruction) for a conditional cap.
    // `head` may be a function(instruction) -> [piece] for a type whose row
    // depends on the instruction. Return the same piece objects each time:
    // a changed array rebuilds the row's controls.
    // piece: {kind:"label",text} | {kind:"value",field,key,index,bool,pick,options,placeholder,unit,keyCapture}
    //      | {kind:"dropdown",key,index,options,placeholder,encode,decode}
    //      | {kind:"text",key,index,placeholder}
    //      | {kind:"button",action,text,icon,image,palette} (see BlockPiece.qml)
    // The registry adds "component", "addComponent" and "removeComponent"
    // pieces itself for a row's optional components; a host never writes them.
    // A piece's `index`, when set, picks one entry of the array held under
    // `key`; without it `key` holds the value itself. A value piece's `pick`
    // shows typed text as a picker button (see ValueChip.pick); `options`
    // gives its Text leaf a dropdown while still accepting reporters, `unit`
    // frames the slot with a small caption ("ms", "x"), and `keyCapture` makes
    // a click on its Text leaf ask the host to record a key (keyCaptureRequested). A dropdown's
    // `encode(chosen, instruction)` turns the choice into what's stored.
    // Any piece may carry `when: function(instruction) -> bool`.
    // A row may also list `components`: optional groups of pieces the user
    // adds from the row's "+" button and takes off with each group's "x".
    // component: {key, label, icon, fresh, pieces, present?}. It is on while
    // the instruction holds `key`; adding sets `key` to `fresh` (a value, or
    // function(instruction) -> value), removing deletes it. `present(instruction)`
    // overrides that test. Components follow the head in declared order, or
    // stand where the head has a {kind:"components"} piece.
    // `options` is an array of {value,label}, a function(instruction), or
    // "lists"/"dicts"/"variables" for the document's names. A choice may carry
    // `action(select)` to open a host picker and call select(value) later.
    property var rows: ({})
    // Rows for the shared variable, list and loop blocks; a host's own row
    // for the same type wins.
    property var builtinRows: defaultRows()
    // Blockstitch's own C-shaped control blocks and the bodies ("mouths")
    // each wraps, top to bottom. The one list of them; other files read it.
    readonly property var controlBlocks: ({
        If: ["body"], IfElse: ["then_body", "else_body"], Repeat: ["body"],
        Forever: ["body"], While: ["body"]
    })
    function isControlBlock(type) { return !!type && controlBlocks.hasOwnProperty(type); }
    // The custom block definition with this id in `definitions`, or null.
    function definitionById(definitions, id) {
        return (definitions || []).find(d => d.id === id) || null;
    }
    function definitionLabel(definition, includeBranches) {
        return ((definition && definition.pieces) || []).filter(p => includeBranches || p.kind !== "Branch")
            .map(p => p.kind === "Label" || p.kind === "Button" ? p.text : "(" + p.name + ")").join(" ");
    }
    // Types InstructionBlock draws itself, with no row: the control blocks
    // and custom block headers, calls and branch slots.
    readonly property var selfDrawnTypes: Object.keys(controlBlocks).concat(
        ["BlockHeader", "CallBlock", "BranchCallBlock", "RunBranch"])
    function defaultRows() {
        const label = text => ({ kind: "label", text: text });
        const value = (field, key) => ({ kind: "value", field: field, key: key });
        const variable = { kind: "dropdown", key: "name", options: "variables" };
        const list = { kind: "dropdown", key: "name", options: "lists", placeholder: qsTr("Choose list") };
        return {
            SetVariable: { head: [label(qsTr("set")), variable, label(qsTr("to")), value("SetVariableValue", "value")] },
            ChangeVariable: { head: [label(qsTr("change")), variable, label(qsTr("by")), value("ChangeVariableValue", "value")] },
            AddToList: { head: [label(qsTr("add")), value("AddToListValue", "value"), label(qsTr("to")), list] },
            DeleteOfList: { head: [label(qsTr("delete")), value("DeleteOfListIndex", "index"), label(qsTr("of")), list] },
            DeleteAllOfList: { head: [label(qsTr("delete all of")), list] },
            ShiftList: { head: [label(qsTr("shift")), list, label(qsTr("by")), value("ShiftListAmount", "amount")] },
            InsertIntoList: { head: [label(qsTr("insert")), value("InsertIntoListValue", "value"), label(qsTr("at")),
                value("InsertIntoListIndex", "index"), label(qsTr("of")), list] },
            ReplaceItemOfList: { head: [label(qsTr("replace item")), value("ReplaceItemOfListIndex", "index"), label(qsTr("of")), list,
                label(qsTr("with")), value("ReplaceItemOfListValue", "value")] },
            ReverseList: { head: [label(qsTr("reverse")), list] },
            Return: { shape: "cap", head: [label(qsTr("return")), value("ReturnValue", "value")] },
            EscapeLoop: { shape: "cap", head: [label(qsTr("break loop"))] },
            ContinueLoop: { shape: "cap", head: [label(qsTr("continue loop"))] }
        };
    }
    // op -> { prefix, infix (one label, or a list: one per gap), suffix, result, enumArg: {index, options|source}, oneBased: [index],
    //        pickArg: {index, action, icon} (a button after that arg's text field, see pickHandler),
    //        keyArg: {index} (that arg's text drawn as keycaps that record a key, see keyCaptureHandler),
    //        pickOp: {action, icon, tip} (a button after the whole operator; pickHandler gets its own location) }
    // An operator may instead give `layout`: [piece] or function(value) -> [piece],
    // piece {label, arg: -1} | {arg, bool}, `arg` indexing the value's args. Args no
    // piece names are not drawn (a host's generic operator keeps its
    // identity there). Return the same objects each time.
    property var operators: defaultOperators()
    // type -> instruction fields a fresh palette block starts with
    property var prefabs: ({})

    // id -> live non-palette InstructionBlocks showing it (they keep it
    // current themselves). Plain JS, not notifying: nothing binds to it.
    property var blockItems: ({})
    // Bumped as blocks come and go, so a cached layout knows to look again.
    property int indexSerial: 0
    function indexBlock(id, item) {
        ++indexSerial;
        const list = blockItems[id];
        if (!list) blockItems[id] = [item];
        else if (list.indexOf(item) < 0) list.push(item);
    }
    function unindexBlock(id, item) {
        ++indexSerial;
        const list = blockItems[id];
        if (!list) return;
        const at = list.indexOf(item);
        if (at >= 0) list.splice(at, 1);
        if (!list.length) delete blockItems[id];
    }
    // Every live reporter-branch mouth (ValueChip's branchItem), so a canvas
    // can list its branches without walking its tree.
    property var branchItems: []
    function indexBranch(item) { if (branchItems.indexOf(item) < 0) branchItems.push(item); }
    function unindexBranch(item) {
        const at = branchItems.indexOf(item);
        if (at >= 0) branchItems.splice(at, 1);
    }
    function registerRows(map) { rows = Object.assign({}, rows, map); }
    function registerOperators(map) { operators = Object.assign({}, operators, map); }
    // Back to the built-in operators and rows, labelled in the current
    // language; a host re-registers its own after this.
    function resetOperators() { operators = defaultOperators(); builtinRows = defaultRows(); }
    function registerPrefabs(map) { prefabs = Object.assign({}, prefabs, map); }

    // Hosts register the variable targets used by their own instruction types.
    property var variableFields: ({ SetVariable: ["name"], ChangeVariable: ["name"] })
    readonly property string defaultVariable: "my variable"
    function registerVariableFields(map) { variableFields = Object.assign({}, variableFields, map); }
    function sortedVariables(variables) { return Array.from(variables || []).sort((a, b) => a.localeCompare(b)); }
    function defaultVariableName(variables) { return sortedVariables(variables)[0] || defaultVariable; }
    function variableChoices(variables) {
        const names = sortedVariables(variables);
        return (names.length ? names : [defaultVariable]).map(name => ({ value: name, label: name }));
    }
    function variableToCreate(instruction, variables) {
        return instruction && (variableFields[instruction.type] || []).some(key => instruction[key] === defaultVariable)
            && !Array.from(variables || []).includes(defaultVariable) ? defaultVariable : null;
    }


    function defaultOperators() {
        const mathOptions = [
            {value:"Abs",label:qsTr("abs")},{value:"Floor",label:qsTr("floor")},{value:"Ceiling",label:qsTr("ceiling")},{value:"Sign",label:qsTr("sign")},
            {value:"Sqrt",label:qsTr("sqrt")},{value:"Sin",label:qsTr("sin")},{value:"Cos",label:qsTr("cos")},{value:"Tan",label:qsTr("tan")},
            {value:"Asin",label:qsTr("asin")},{value:"Acos",label:qsTr("acos")},{value:"Atan",label:qsTr("atan")},{value:"Ln",label:qsTr("ln")},
            {value:"Log",label:qsTr("log")},{value:"Log2",label:qsTr("log2")},{value:"EPower",label:qsTr("e ^")},{value:"TenPower",label:"10 ^"}
        ];
        const caseOptions = [{value:"Upper",label:qsTr("uppercase")},{value:"Lower",label:qsTr("lowercase")}];
        const timeOptions = [
            {value:"Year",label:qsTr("year")},{value:"Month",label:qsTr("month")},{value:"Date",label:qsTr("date")},{value:"DayOfWeek",label:qsTr("day of week")},
            {value:"Hour",label:qsTr("hour")},{value:"Minute",label:qsTr("minute")},{value:"Second",label:qsTr("second")}
        ];
        const n = "number", t = "text", b = "bool";
        return {
            Add:{infix:"+",result:n}, Sub:{infix:"−",result:n}, Mul:{infix:"×",result:n}, Div:{infix:"/",result:n}, Mod:{infix:qsTr("mod"),result:n},
            Round:{prefix:qsTr("round"),result:n}, Math:{infix:qsTr("of"),result:n,enumArg:{index:0,options:mathOptions}},
            Random:{prefix:qsTr("pick random"),infix:qsTr("to"),result:n},
            Join:{prefix:qsTr("join"),result:t}, NewLine:{prefix:qsTr("new line"),result:t}, Tab:{prefix:qsTr("tab character"),result:t},
            IndexOf:{prefix:qsTr("index of"),infix:qsTr("in"),result:n}, LastIndexOf:{prefix:qsTr("last index of"),infix:qsTr("in"),result:n},
            LetterOf:{prefix:qsTr("letter"),infix:qsTr("of"),result:t}, Length:{prefix:qsTr("length of"),result:n},
            Case:{infix:qsTr("to"),result:t,enumArg:{index:1,options:caseOptions}},
            Eq:{infix:"=",result:b}, Neq:{infix:"≠",result:b}, Gt:{infix:">",result:b}, Lt:{infix:"<",result:b},
            Gte:{infix:"≥",result:b}, Lte:{infix:"≤",result:b}, And:{infix:qsTr("and"),result:b}, Or:{infix:qsTr("or"),result:b},
            Not:{prefix:qsTr("not"),result:b}, True:{prefix:qsTr("true"),result:b}, False:{prefix:qsTr("false"),result:b},
            CurrentTime:{prefix:qsTr("current"),result:n,enumArg:{index:0,options:timeOptions}},
            ListItem:{prefix:qsTr("item"),infix:qsTr("of"),result:t,enumArg:{index:1,source:"lists"},oneBased:[0]},
            ListItemNumber:{prefix:qsTr("item # of"),infix:qsTr("in"),result:n,enumArg:{index:1,source:"lists"}},
            ListAmount:{prefix:qsTr("amount of"),infix:qsTr("in"),result:n,enumArg:{index:1,source:"lists"}},
            ListLength:{prefix:qsTr("length of"),result:n,enumArg:{index:0,source:"lists"}},
            ListContains:{infix:qsTr("contains"),result:b,enumArg:{index:0,source:"lists"}},
            ListItemExists:{prefix:qsTr("item"),infix:qsTr("exists in"),result:b,enumArg:{index:1,source:"lists"},oneBased:[0]},
            ListIsEmpty:{prefix:qsTr("is"),suffix:qsTr("empty?"),result:b,enumArg:{index:0,source:"lists"}},
            ListAsJson:{suffix:qsTr("as JSON"),result:t,enumArg:{index:0,source:"lists"}},
            DictValue:{prefix:qsTr("value"),infix:qsTr("in"),result:t,enumArg:{index:1,source:"dicts"}},
            DictHasKey:{infix:qsTr("has key"),result:b,enumArg:{index:0,source:"dicts"}},
            DictSize:{prefix:qsTr("size of"),result:n,enumArg:{index:0,source:"dicts"}},
            DictKeys:{prefix:qsTr("keys of"),result:t,enumArg:{index:0,source:"dicts"}},
            DictAsJson:{suffix:qsTr("as JSON"),result:t,enumArg:{index:0,source:"dicts"}},
            DictIsEmpty:{prefix:qsTr("is"),suffix:qsTr("empty?"),result:b,enumArg:{index:0,source:"dicts"}},
            RecordField:{prefix:qsTr("field"),infix:qsTr("of record"),result:"any"},
            RecordHasField:{prefix:qsTr("has field"),infix:qsTr("in record"),result:b},
            StructuredListItem:{prefix:qsTr("item"),infix:qsTr("of list value"),result:"any",oneBased:[0]},
            StructuredListLength:{prefix:qsTr("length of list value"),result:n}
        };
    }

    // kind -> operator descriptor from blockstitch-core: arity, each slot's
    // type and default, and the result. The built-ins are generated below;
    // a host adds its registered operators with registerDescriptors.
    property var descriptors: indexDescriptors(builtinDescriptors)
    function indexDescriptors(list) {
        const map = {};
        for (const d of list || []) map[d.kind] = d;
        return map;
    }
    function registerDescriptors(list) { descriptors = Object.assign({}, descriptors, indexDescriptors(list)); }
    function descriptor(kind) { return (kind && descriptors[kind]) || null; }
    // A fresh operator value for a palette entry, or null for a kind with no
    // descriptor. An empty list/dict slot takes the first name (from `names`,
    // {lists, dicts}, when given), and an empty dropdown slot its first choice.
    function freshValue(kind, names) {
        const d = descriptor(kind);
        if (!d) return null;
        const spec = operator(d.op);
        const enumArg = spec && spec.enumArg;
        const args = d.args.map((arg, i) => {
            const v = JSON.parse(JSON.stringify(arg.default));
            if (v.kind !== "Text" || v.value !== "") return v;
            if (arg.names === "list" || arg.names === "dict")
                return { kind: "Text", value: ((arg.names === "list" ? (names && names.lists) || listNames
                                                                     : (names && names.dicts) || dictNames)[0]) || "" };
            if (enumArg && enumArg.index === i)
                return { kind: "Text", value: (enumChoices(enumArg)[0] || { value: "" }).value };
            return v;
        });
        return { kind: "Op", op: d.op, args: args, saved: { kind: "Number", value: 0 } };
    }
    // A fresh call's arguments for a custom block definition: each input's
    // default, else its typed blank. A boolean default becomes True/False.
    // Optional custom groups use ordinary boolean arguments, visible to the body.
    function componentEnabled(value) {
        return !!value && ((value.kind === "Op" && value.op === "True")
            || (value.kind === "Number" && value.value !== 0));
    }
    function componentValue(enabled) {
        return {kind: "Op", op: enabled ? "True" : "False", args: [], saved: {kind: "Bool"}};
    }
    property var valueReplacementHandler: null
    function replaceValue(location, value) {
        if (valueReplacementHandler) valueReplacementHandler(location, value);
    }
    property var customRowCache: ({})
    function customCallRow(definition) {
        // Plain definitions draw from their pieces; components and
        // multi-line boxes need a registered-style row.
        if (!definition || !(definition.pieces || []).some(p => p.component || p.kind === "Button" || (p.kind === "Input" && (p.multiline || p.ui)))) return null;
        const key = JSON.stringify(definition.pieces);
        if (customRowCache[key]) return customRowCache[key];
        if (Object.keys(customRowCache).length > 256) delete customRowCache[Object.keys(customRowCache)[0]];
        const spec = {head: [], components: []};
        let group = null, arg = 0, branched = false;
        for (const p of definition.pieces || []) {
            if (p.kind === "Branch") { group = null; branched = true; continue; }
            if (p.kind === "Input" && p.component) {
                const index = arg++;
                group = {key: p.id, index: index, label: p.name, pieces: [{kind: "label", text: p.name}],
                    present: instruction => registry.componentEnabled((instruction.args || [])[index])};
                spec.components.push(group);
                continue;
            }
            const index = p.kind === "Input" ? arg++ : -1;
            if (p.kind === "Input" && p.ui && p.ui.screen_only) continue;
            const piece = p.kind === "Button" ? {kind: "button", text: p.text, icon: "settings-2", screen: p.id}
                : p.kind === "Input"
                ? Object.assign({kind: "value", key: "args", index: index, field: "CallArg:" + index, options: p.ui && (p.ui.choices || []).length ? p.ui.choices : null, bool: p.value_type === "Bool"},
                    p.multiline && p.value_type !== "Bool" ? {box: true, boxLabel: p.name} : {})
                : p.kind === "Label" && !branched ? {kind: "label", text: p.text} : null;
            if (piece) (group ? group.pieces : spec.head).push(piece);
        }
        customRowCache[key] = spec;
        return spec;
    }
    function freshCallArgs(definition) {
        return ((definition && definition.pieces) || []).filter(p => p.kind === "Input").map(p => {
            const d = p.default_value || (p.ui && p.ui.choices && p.ui.choices.length ? {kind: "Text", value: p.ui.choices[0].value} : null), bool = p.value_type === "Bool";
            if (d && bool && d.kind === "Bool" && typeof d.value === "boolean")
                return { kind: "Op", op: d.value ? "True" : "False", args: [], saved: { kind: "Number", value: 0 } };
            if (d && !bool && ((d.kind === "Number" && typeof d.value === "number" && isFinite(d.value))
                               || (d.kind === "Text" && typeof d.value === "string")))
                return JSON.parse(JSON.stringify(d));
            return bool ? { kind: "Bool" } : p.multiline ? { kind: "Text", value: "" } : { kind: "Number", value: 0 };
        });
    }
    // BEGIN GENERATED operator descriptors (blockstitch-core tests/descriptors.rs; BLESS=1 rewrites)
    readonly property var builtinDescriptors: [
        {"kind":"Add","op":"Add","arity":2,"result":"number","args":[{"type":"number","default":{"kind":"Number","value":0.0}},{"type":"number","default":{"kind":"Number","value":0.0}}]},
        {"kind":"Sub","op":"Sub","arity":2,"result":"number","args":[{"type":"number","default":{"kind":"Number","value":0.0}},{"type":"number","default":{"kind":"Number","value":0.0}}]},
        {"kind":"Mul","op":"Mul","arity":2,"result":"number","args":[{"type":"number","default":{"kind":"Number","value":0.0}},{"type":"number","default":{"kind":"Number","value":0.0}}]},
        {"kind":"Div","op":"Div","arity":2,"result":"number","args":[{"type":"number","default":{"kind":"Number","value":0.0}},{"type":"number","default":{"kind":"Number","value":0.0}}]},
        {"kind":"Mod","op":"Mod","arity":2,"result":"number","args":[{"type":"number","default":{"kind":"Number","value":0.0}},{"type":"number","default":{"kind":"Number","value":0.0}}]},
        {"kind":"Round","op":"Round","arity":1,"result":"number","args":[{"type":"number","default":{"kind":"Number","value":0.0}}]},
        {"kind":"Math","op":"Math","arity":2,"result":"number","args":[{"type":"text","default":{"kind":"Text","value":"Abs"},"choices":["Abs","Floor","Ceiling","Sign","Sqrt","Sin","Cos","Tan","Asin","Acos","Atan","Ln","Log","Log2","EPower","TenPower"]},{"type":"number","default":{"kind":"Number","value":0.0}}]},
        {"kind":"Random","op":"Random","arity":2,"result":"number","args":[{"type":"number","default":{"kind":"Number","value":0.0}},{"type":"number","default":{"kind":"Number","value":0.0}}]},
        {"kind":"Join","op":"Join","arity":2,"result":"text","args":[{"type":"text","default":{"kind":"Text","value":""}},{"type":"text","default":{"kind":"Text","value":""}}]},
        {"kind":"Join3","op":"Join","arity":3,"result":"text","args":[{"type":"text","default":{"kind":"Text","value":""}},{"type":"text","default":{"kind":"Text","value":""}},{"type":"text","default":{"kind":"Text","value":""}}]},
        {"kind":"NewLine","op":"NewLine","arity":0,"result":"text","args":[]},
        {"kind":"Tab","op":"Tab","arity":0,"result":"text","args":[]},
        {"kind":"IndexOf","op":"IndexOf","arity":2,"result":"number","args":[{"type":"text","default":{"kind":"Text","value":""}},{"type":"text","default":{"kind":"Text","value":""}}]},
        {"kind":"LastIndexOf","op":"LastIndexOf","arity":2,"result":"number","args":[{"type":"text","default":{"kind":"Text","value":""}},{"type":"text","default":{"kind":"Text","value":""}}]},
        {"kind":"LetterOf","op":"LetterOf","arity":2,"result":"text","args":[{"type":"number","default":{"kind":"Number","value":1.0},"one_based":true},{"type":"text","default":{"kind":"Text","value":""}}]},
        {"kind":"Length","op":"Length","arity":1,"result":"number","args":[{"type":"text","default":{"kind":"Text","value":""}}]},
        {"kind":"Case","op":"Case","arity":2,"result":"text","args":[{"type":"text","default":{"kind":"Text","value":""}},{"type":"text","default":{"kind":"Text","value":"Upper"},"choices":["Upper","Lower"]}]},
        {"kind":"Eq","op":"Eq","arity":2,"result":"bool","args":[{"type":"number","default":{"kind":"Number","value":0.0}},{"type":"number","default":{"kind":"Number","value":0.0}}]},
        {"kind":"Neq","op":"Neq","arity":2,"result":"bool","args":[{"type":"number","default":{"kind":"Number","value":0.0}},{"type":"number","default":{"kind":"Number","value":0.0}}]},
        {"kind":"Gt","op":"Gt","arity":2,"result":"bool","args":[{"type":"number","default":{"kind":"Number","value":0.0}},{"type":"number","default":{"kind":"Number","value":0.0}}]},
        {"kind":"Lt","op":"Lt","arity":2,"result":"bool","args":[{"type":"number","default":{"kind":"Number","value":0.0}},{"type":"number","default":{"kind":"Number","value":0.0}}]},
        {"kind":"Gte","op":"Gte","arity":2,"result":"bool","args":[{"type":"number","default":{"kind":"Number","value":0.0}},{"type":"number","default":{"kind":"Number","value":0.0}}]},
        {"kind":"Lte","op":"Lte","arity":2,"result":"bool","args":[{"type":"number","default":{"kind":"Number","value":0.0}},{"type":"number","default":{"kind":"Number","value":0.0}}]},
        {"kind":"And","op":"And","arity":2,"result":"bool","args":[{"type":"bool","default":{"kind":"Bool"}},{"type":"bool","default":{"kind":"Bool"}}]},
        {"kind":"Or","op":"Or","arity":2,"result":"bool","args":[{"type":"bool","default":{"kind":"Bool"}},{"type":"bool","default":{"kind":"Bool"}}]},
        {"kind":"Not","op":"Not","arity":1,"result":"bool","args":[{"type":"bool","default":{"kind":"Bool"}}]},
        {"kind":"True","op":"True","arity":0,"result":"bool","args":[]},
        {"kind":"False","op":"False","arity":0,"result":"bool","args":[]},
        {"kind":"CurrentTime","op":"CurrentTime","arity":1,"result":"number","args":[{"type":"text","default":{"kind":"Text","value":"Year"},"choices":["Year","Month","Date","DayOfWeek","Hour","Minute","Second"]}]},
        {"kind":"ListItem","op":"ListItem","arity":2,"result":"text","args":[{"type":"number","default":{"kind":"Number","value":1.0},"one_based":true},{"type":"text","default":{"kind":"Text","value":""},"names":"list"}]},
        {"kind":"ListItemNumber","op":"ListItemNumber","arity":2,"result":"number","args":[{"type":"text","default":{"kind":"Text","value":"thing"}},{"type":"text","default":{"kind":"Text","value":""},"names":"list"}]},
        {"kind":"ListAmount","op":"ListAmount","arity":2,"result":"number","args":[{"type":"text","default":{"kind":"Text","value":"thing"}},{"type":"text","default":{"kind":"Text","value":""},"names":"list"}]},
        {"kind":"ListLength","op":"ListLength","arity":1,"result":"number","args":[{"type":"text","default":{"kind":"Text","value":""},"names":"list"}]},
        {"kind":"ListContains","op":"ListContains","arity":2,"result":"bool","args":[{"type":"text","default":{"kind":"Text","value":""},"names":"list"},{"type":"text","default":{"kind":"Text","value":"thing"}}]},
        {"kind":"ListItemExists","op":"ListItemExists","arity":2,"result":"bool","args":[{"type":"number","default":{"kind":"Number","value":1.0},"one_based":true},{"type":"text","default":{"kind":"Text","value":""},"names":"list"}]},
        {"kind":"ListIsEmpty","op":"ListIsEmpty","arity":1,"result":"bool","args":[{"type":"text","default":{"kind":"Text","value":""},"names":"list"}]},
        {"kind":"ListAsJson","op":"ListAsJson","arity":1,"result":"text","args":[{"type":"text","default":{"kind":"Text","value":""},"names":"list"}]},
        {"kind":"DictValue","op":"DictValue","arity":2,"result":"text","args":[{"type":"text","default":{"kind":"Text","value":"key"}},{"type":"text","default":{"kind":"Text","value":""},"names":"dict"}]},
        {"kind":"DictHasKey","op":"DictHasKey","arity":2,"result":"bool","args":[{"type":"text","default":{"kind":"Text","value":""},"names":"dict"},{"type":"text","default":{"kind":"Text","value":"key"}}]},
        {"kind":"DictSize","op":"DictSize","arity":1,"result":"number","args":[{"type":"text","default":{"kind":"Text","value":""},"names":"dict"}]},
        {"kind":"DictKeys","op":"DictKeys","arity":1,"result":"text","args":[{"type":"text","default":{"kind":"Text","value":""},"names":"dict"}]},
        {"kind":"DictAsJson","op":"DictAsJson","arity":1,"result":"text","args":[{"type":"text","default":{"kind":"Text","value":""},"names":"dict"}]},
        {"kind":"DictIsEmpty","op":"DictIsEmpty","arity":1,"result":"bool","args":[{"type":"text","default":{"kind":"Text","value":""},"names":"dict"}]},
        {"kind":"RecordField","op":"RecordField","arity":2,"result":"any","args":[{"type":"text","default":{"kind":"Text","value":"field"}},{"type":"record","default":{"kind":"Structured","value":{}}}]},
        {"kind":"RecordHasField","op":"RecordHasField","arity":2,"result":"bool","args":[{"type":"text","default":{"kind":"Text","value":"field"}},{"type":"record","default":{"kind":"Structured","value":{}}}]},
        {"kind":"StructuredListItem","op":"StructuredListItem","arity":2,"result":"any","args":[{"type":"number","default":{"kind":"Number","value":1.0},"one_based":true},{"type":"list","default":{"kind":"Structured","value":[]}}]},
        {"kind":"StructuredListLength","op":"StructuredListLength","arity":1,"result":"number","args":[{"type":"list","default":{"kind":"Structured","value":[]}}]}
    ]
    // END GENERATED operator descriptors

    function operator(op) { return (op && operators[op]) || null; }
    // `result` may be a function(value) for an operator whose type depends on
    // the value (a host's generic operator).
    function isBoolOp(op, value) {
        const s = operator(op);
        if (!s) return false;
        return (typeof s.result === "function" ? s.result(value) : s.result) === "bool";
    }

    // The {value,label} choices an enum slot offers right now.
    function choices(options, instruction) {
        revision;
        if (options === "lists") return listChoices(listNames);
        if (options === "dicts") return nameChoices(dictNames, "dict");
        if (options === "variables") return variableChoices(variableNames);
        return BlockUi.choices(options, instruction);
    }
    function listChoices(names) {
        const options = nameChoices(names, "list");
        return listCreationHandler ? options.concat([{ label: qsTr("Make a List…"), action: listCreationHandler }]) : options;
    }
    function nameChoices(names, fallback) {
        const list = (names || []).map(n => ({ value: n, label: n }));
        return list.length ? list : [{ value: "", label: fallback }];
    }
    function enumChoices(enumArg) {
        if (!enumArg) return [];
        return choices(enumArg.source || enumArg.options, null);
    }

    function row(type) { return rows[type] || builtinRows[type] || null; }

    // Components, see `rows`. Pieces are cached on the spec so a row keeps
    // the same piece objects, and so its controls, between edits.
    function hasComponent(component, instruction) {
        if (!instruction) return false;
        if (component.present) return !!component.present(instruction);
        const v = instruction[component.key];
        return v !== undefined && v !== null;
    }
    function missingComponents(spec, instruction) {
        return ((spec && spec.components) || []).filter(c => !hasComponent(c, instruction)
            && !(c.conflicts || []).some(key => instruction && instruction[key] !== undefined && instruction[key] !== null));
    }
    function componentPieces(component) {
        if (!component._pieces) component._pieces = (component.pieces || []).concat([{ kind: "removeComponent", component: component }]);
        return component._pieces;
    }
    function addComponentPiece(spec) {
        if (!spec._addPiece) spec._addPiece = { kind: "addComponent" };
        return spec._addPiece;
    }
    // The pieces a row draws for one instruction, components included.
    function rowPieces(spec, instruction, palette) {
        if (!spec || !spec.head) return [];
        const head = typeof spec.head === "function" ? spec.head(instruction) : spec.head;
        const comps = spec.components || [];
        let extra = [];
        for (const c of comps) if (hasComponent(c, instruction)) extra = extra.concat(componentPieces(c));
        if (comps.length && missingComponents(spec, instruction).length) extra.push(addComponentPiece(spec));
        const all = [];
        let placed = false;
        for (const p of (head || [])) {
            if (p.kind === "components") { all.push(...extra); placed = true; }
            else all.push(p);
        }
        if (!placed) all.push(...extra);
        return all.filter(p => !p.when || p.when(instruction));
    }
    // The instruction with a component added or taken off.
    function withComponent(component, instruction) {
        const n = JSON.parse(JSON.stringify(instruction));
        if (component.index !== undefined) {
            n.args[component.index] = componentValue(true);
            return n;
        }
        for (const key of (component.conflicts || [])) delete n[key];
        n[component.key] = typeof component.fresh === "function" ? component.fresh(instruction) : JSON.parse(JSON.stringify(component.fresh === undefined ? "" : component.fresh));
        return n;
    }
    function withoutComponent(component, instruction) {
        const n = JSON.parse(JSON.stringify(instruction));
        if (component.index !== undefined) n.args[component.index] = componentValue(false);
        else delete n[component.key];
        return n;
    }
    // type -> Lucide icon for a type drawn without a registered row.
    property var icons: ({})
    function registerIcons(map) { icons = Object.assign({}, icons, map); }
    readonly property var builtinIcons: ({SetVariable:"equal",ChangeVariable:"trending-up",AddToList:"plus",DeleteOfList:"trash",DeleteAllOfList:"trash",ShiftList:"arrow-left",InsertIntoList:"plus",ReplaceItemOfList:"repeat",ReverseList:"rotate",Return:"undo",If:"git-branch",IfElse:"git-fork",Repeat:"repeat",Forever:"infinity",While:"rotate",EscapeLoop:"log-out",ContinueLoop:"skip-forward",BlockHeader:"blocks",CallBlock:"blocks",BranchCallBlock:"blocks",RunBranch:"git-branch"})
    function iconFor(type) {
        const r = row(type);
        if (r && r.icon) return r.icon;
        return icons[type] || builtinIcons[type] || "blocks";
    }

    // ---- shapes ----
    function mouthKeys(type) {
        const r = row(type);
        if (r && r.mouths) return r.mouths;
        return isControlBlock(type) ? controlBlocks[type] : [];
    }
    function isWrap(type) { return type === "BranchCallBlock" || mouthKeys(type).length > 0; }
    // A row's `connector: "part"` gives its block a square tab: it only stacks
    // with other parts, inside a mouth its owner's row marks "part" in
    // `mouthConnectors` (one entry per mouth). "" is the usual tab.
    function connector(type) {
        const r = row(type);
        return (r && r.connector) || "";
    }
    function mouthConnector(type, slot) {
        const r = row(type);
        return (r && r.mouthConnectors && r.mouthConnectors[slot]) || "";
    }
    function isHeader(type) {
        const r = row(type);
        if (r && r.shape) return r.shape === "header";
        return type === "BlockHeader";
    }
    function isCapType(type) {
        const r = row(type);
        if (r && r.shape) return r.shape === "cap";
        return ["Return", "EscapeLoop", "ContinueLoop"].indexOf(type) >= 0;
    }
    // A call to a custom block shaped "Ending" also ends its stack.
    function isCap(ins, defs) {
        if (!ins) return false;
        const r = row(ins.type);
        if (r && typeof r.shape === "function") return r.shape(ins) === "cap";
        if (isCapType(ins.type)) return true;
        if ((ins.type === "CallBlock" || ins.type === "BranchCallBlock") && defs) {
            for (let i = 0; i < defs.length; ++i)
                if (defs[i].id === ins.block_id) return defs[i].shape === "Ending";
        }
        return false;
    }
    function slotCount(ins) {
        if (!ins) return 0;
        if (ins.type === "BranchCallBlock") return (ins.branches || []).length;
        return mouthKeys(ins.type).length;
    }
    function body(ins, slot) {
        if (!ins) return [];
        if (ins.type === "BranchCallBlock") return (ins.branches || [])[slot] || [];
        const key = mouthKeys(ins.type)[slot || 0];
        return (key && ins[key]) || [];
    }
    function separator(type, slot) {
        const r = row(type);
        if (r && r.separators) return r.separators[slot] || "";
        return type === "IfElse" ? "else" : "";
    }

    // A random v4-style id for a new block, piece or strand.
    function newId() {
        return "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, c => {
            const r = Math.random() * 16 | 0;
            return (c === "x" ? r : (r & 3 | 8)).toString(16);
        });
    }
    // A fresh instruction of `type` for the palette, or null when the host
    // registered none.
    function prefab(type) {
        const p = prefabs[type];
        if (!p) return null;
        const i = JSON.parse(JSON.stringify(typeof p === "function" ? p() : p));
        i.type = type;
        if (!i.id) i.id = "palette-" + type;
        return i;
    }
    // A fresh instruction for one of blockstitch's own control, variable and
    // list blocks, named after the first variable or list.
    function builtinPrefab(type, variables, lists) {
        const n = v => ({ kind: "Number", value: v });
        const t = v => ({ kind: "Text", value: v });
        const list = lists && lists.length ? lists[0].name : "";
        const i = { id: "palette-" + type, type: type };
        if (type === "AddToList") {
            i.name = list;
            i.value = t("thing");
        } else if (type === "DeleteOfList") {
            i.name = list;
            i.index = n(1);
        } else if (type === "DeleteAllOfList" || type === "ReverseList")
            i.name = list;
        else if (type === "ShiftList") {
            i.name = list;
            i.amount = n(1);
        } else if (type === "InsertIntoList") {
            i.name = list;
            i.value = t("thing");
            i.index = n(1);
        } else if (type === "ReplaceItemOfList") {
            i.name = list;
            i.index = n(1);
            i.value = t("thing");
        } else if (type === "If") {
            i.condition = {
                kind: "Bool"
            };
            i.body = [];
        } else if (type === "IfElse") {
            i.condition = {
                kind: "Bool"
            };
            i.then_body = [];
            i.else_body = [];
        } else if (type === "Repeat") {
            i.count = n(10);
            i.body = [];
        } else if (type === "Forever") {
            i.body = [];
        } else if (type === "While") {
            i.condition = {
                kind: "Bool"
            };
            i.body = [];
        } else if (type === "Return")
            i.value = n(0);
        else if (type === "SetVariable") {
            i.name = defaultVariableName(variables);
            i.value = n(0);
        } else if (type === "ChangeVariable") {
            i.name = defaultVariableName(variables);
            i.value = n(1);
        }
        return i;
    }
}
