import QtQuick
import QtTest
import com.blockworked.Blockstitch

Item {
    id: scene
    width: 700; height: 700
    PalettePanel {
        id: palette
        width: 360; height: 700
        instructionTypes: ["Wait", "SetClipboard", "SetVariable", "ChangeVariable", "Key"]
        listInstructionTypes: ["AddToList"]
        variables: ["score"]
        extraCategories: ({ SetClipboard: "system" })
        appCategories: [{ id: "input", name: "Input", icon: "keyboard", after: "events" },
                        { id: "system", name: "System", icon: "settings" }]
    }
    SignalSpy { id: actionSpy; target: palette; signalName: "sectionActionRequested" }
    TestCase {
        name: "PaletteSections"
        when: windowShown

        function names(section) { return section.items.map(i => i.name); }
        function sectionsOf(category) { return palette.resolvedSections.filter(s => s.category === category); }

        function test_variable_defaults_are_shared_and_alphabetical() {
            palette.variables = [];
            compare(palette.prefab("SetVariable").name, "my variable");
            compare(palette.prefab("ChangeVariable").name, "my variable");
            compare(BlockRegistry.variableChoices(palette.variables), [{value: "my variable", label: "my variable"}]);
            const names = ["zebra", "apple", "middle"];
            palette.variables = names;
            compare(palette.prefab("SetVariable").name, "apple");
            compare(palette.prefab("ChangeVariable").name, "apple");
            compare(BlockRegistry.variableChoices(palette.variables).map(choice => choice.value), ["apple", "middle", "zebra"]);
            compare(names, ["zebra", "apple", "middle"]);
            palette.variables = ["score"];
        }

        function test_variablesSitWithMakeAVariable() {
            palette.sections = [];
            const data = sectionsOf("data");
            compare(data[0].action, "makeVariable");
            compare(names(data[0]), ["@variables", "SetVariable", "ChangeVariable"]);
            compare(data[1].action, "makeList");
            verify(names(data[1]).indexOf("AddToList") > 0);
            verify(!palette.resolvedSections.some(s => s.action === "makeDict"));
            verify(names(sectionsOf("system")[0]).indexOf("SetClipboard") >= 0);
        }

        function test_hostSectionsOrderAndLeftovers() {
            palette.sections = [{ category: "input", title: "Keyboard", items: ["Key", "Missing"] },
                                { category: "control", title: "Waiting", items: ["Wait"] }];
            const ids = palette.resolvedSections.map(s => s.category);
            verify(ids.indexOf("input") < ids.indexOf("control"));
            compare(names(sectionsOf("input")[0]), ["Key"]);
            compare(sectionsOf("control")[0].title, "Waiting");
            // Built-in operators no section names land untitled at the end of Operators.
            const operators = sectionsOf("operators");
            compare(operators.length, 2);
            compare(operators[0].title, "Structured data");
            compare(names(operators[0]), ["RecordField", "RecordHasField", "StructuredListItem", "StructuredListLength"]);
            compare(BlockRegistry.freshValue("RecordField").args[1], { kind: "Structured", value: {} });
            compare(operators[1].title, "");
            verify(names(operators[1]).indexOf("Add") >= 0);
            compare(palette.categoryCount("input"), 1);
            palette.sections = [];
        }

        function test_hostCategoriesKeepTheirPlace() {
            compare(palette.categories.map(c => c.id),
                    ["all", "events", "input", "control", "data", "operators", "system", "custom"]);
            compare(palette.operatorCategory("CurrentTime"), "operators");
        }

        function test_sectionsDecideCategories() {
            palette.sections = [{ category: "input", title: "Keyboard", items: ["Key"] }];
            compare(palette.instructionCategory("Key"), "input");
            compare(palette.instructionCategory("SetClipboard"), "system", "extraCategories still win");
            palette.sections = [];
            compare(palette.instructionCategory("Key"), "data", "no host words built in");
        }

        function test_sectionsCanListTheBlocks() {
            palette.sections = [{ category: "input", title: "Keyboard", items: ["Key", "Typing", "Add", "ListItem", "AddToList", "@variables"] }];
            compare(Array.from(palette.allInstructionTypes), Array.from(palette.instructionTypes), "off by default");
            palette.sectionsListBlocks = true;
            const all = Array.from(palette.allInstructionTypes);
            verify(all.indexOf("Typing") >= 0);
            compare(all.filter(t => t === "Key").length, 1);
            verify(all.indexOf("Add") < 0 && all.indexOf("ListItem") < 0 && all.indexOf("AddToList") < 0 && all.indexOf("@variables") < 0);
            compare(names(sectionsOf("input")[0]), ["Key", "Typing", "Add", "ListItem", "AddToList", "@variables"]);
            palette.sectionsListBlocks = false;
            palette.sections = [];
        }

        function test_registryIdsAndOptionKey() {
            const a = BlockRegistry.newId(), b = BlockRegistry.newId();
            verify(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(a));
            verify(a !== b);
            const before = BlockRegistry.revision;
            BlockRegistry.optionKey = "names:" + a;
            compare(BlockRegistry.revision, before + 1);
            BlockRegistry.optionKey = "";
        }

        function test_hostActionButton() {
            palette.sections = [{ category: "data", title: "Globals", action: "makeGlobal", actionText: "Make a Global", items: ["Wait"] }];
            const section = palette.resolvedSections.find(s => s.action === "makeGlobal");
            compare(section.actionText, "Make a Global");
            compare(palette.actionText(section.action, section.actionText), "Make a Global");
            actionSpy.clear();
            palette.sectionAction("makeGlobal");
            compare(actionSpy.count, 1);
            compare(actionSpy.signalArguments[0][0], "makeGlobal");
            palette.sections = [];
        }

        function test_searchShowsOnlyMatches() {
            palette.searchText = "clipboard";
            verify(palette.itemMatches({ kind: "instruction", name: "SetClipboard" }));
            verify(!palette.itemMatches({ kind: "instruction", name: "Wait" }));
            verify(!palette.itemMatches({ kind: "variables" }));
            palette.searchText = "sco";
            verify(palette.itemMatches({ kind: "variables" }));
            palette.searchText = "";
        }

        function test_searchFindsWordsInsideBlocks() {
            const saved = BlockRegistry.rows;
            BlockRegistry.registerRows({
                Key: { head: [{ kind: "label", text: "Key" }, { kind: "value", field: "KeyName", key: "key" },
                              { kind: "dropdown", key: "pressed", options: [{ value: "down", label: "is pressed" }, { value: "up", label: "is released" }] }] },
                Wait: { head: [{ kind: "label", text: "Wait" }, { kind: "value", field: "WaitDuration", key: "duration", unit: "ms" }] }
            });
            const key = { kind: "instruction", name: "Key" }, wait = { kind: "instruction", name: "Wait" };
            palette.searchText = "released";
            verify(palette.itemMatches(key), "a dropdown choice");
            verify(!palette.itemMatches(wait));
            palette.searchText = "key pressed";
            verify(palette.itemMatches(key), "words in any order and place");
            palette.searchText = "pick random";
            verify(palette.itemMatches({ kind: "operator", name: "Random" }), "an operator's prefix");
            palette.searchText = "contains";
            verify(palette.itemMatches({ kind: "operator", name: "ListContains" }), "an operator's infix");
            palette.searchText = "sqrt";
            verify(palette.itemMatches({ kind: "operator", name: "Math" }), "an operator's fixed choices");
            verify(!palette.noResults);
            BlockRegistry.rows = saved;
            palette.searchText = "";
        }

        function test_typosOnlyCountWhenNothingMatches() {
            palette.searchText = "clipbaord";
            verify(palette.nearSearch);
            verify(palette.itemMatches({ kind: "instruction", name: "SetClipboard" }));
            verify(!palette.itemMatches({ kind: "instruction", name: "Wait" }));
            verify(!palette.noResults);
            palette.searchText = "wiat";
            verify(palette.itemMatches({ kind: "instruction", name: "Wait" }));
            palette.searchText = "clipb";
            verify(!palette.nearSearch, "a partial word is a real match");
            palette.searchText = "wait";
            verify(!palette.nearSearch);
            verify(!palette.itemMatches({ kind: "instruction", name: "Key" }));
            palette.searchText = "qqzzxx";
            verify(palette.noResults);
            palette.searchText = "";
        }
    }
}
