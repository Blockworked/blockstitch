import QtQuick
import QtTest
import com.blockworked.Blockstitch

Item {
    id: scene
    width: 600
    height: 400
    property var edits: []

    Component {
        id: regionComponent
        DockRegion {
            width: vertical ? implicitWidth : 600
            height: vertical ? 400 : implicitHeight
            tabs: [{ title: "Assets", iconName: "folder" }, { title: "Log", iconName: "list" }]
            onTabRequested: i => { scene.edits.push({ tabRequested: i }); currentIndex = i; }
            onOpenRequested: o => { scene.edits.push({ openRequested: o }); open = o; }
            onResizeRequested: s => { scene.edits.push({ resizeRequested: s }); size = s; }
            Item { objectName: "assets" }
            Item { objectName: "log" }
        }
    }

    TestCase {
        name: "DockTrace"
        when: windowShown

        function record(region) {
            const active = ["assets", "log"].find(name => findChild(region, name).visible);
            return {
                open: region.open, selected: region.currentIndex, strip: region.stripShown,
                extent: region.vertical ? region.implicitWidth : region.implicitHeight,
                panel: active || null, edits: scene.edits.splice(0)
            };
        }

        function test_trace() {
            const cases = [
                { props: { edge: "bottom", size: 180 }, gestures: ["Log", "Log", "Assets"] },
                { props: { edge: "left", open: false }, gestures: ["Log"] },
                { props: { edge: "right", hideSingleTab: true, tabs: [{ title: "Assets", iconName: "folder" }] }, gestures: ["fold", "Assets"] },
                { props: { edge: "left", size: 200, minSize: 150, maxSize: 300 }, gestures: [50, -400, 400] }
            ];
            for (const trial of cases) {
                const region = createTemporaryObject(regionComponent, scene, trial.props);
                verify(region);
                trial.initial = record(region);
                trial.steps = [];
                for (const gesture of trial.gestures) {
                    let input;
                    if (gesture === "fold") {
                        region.open = false;
                        input = { fold: true };
                    } else if (typeof gesture === "number") {
                        const x = region.width - 1, y = 200;
                        mousePress(region, x, y);
                        mouseMove(scene, x + gesture, y);
                        mouseRelease(scene, x + gesture, y);
                        input = { drag: [[x, y], [x + gesture, y]] };
                    } else {
                        const tab = findChild(region, "dock-tab-" + gesture);
                        const p = tab.mapToItem(scene, tab.width / 2, tab.height / 2);
                        mouseClick(scene, p.x, p.y);
                        input = { click: [p.x, p.y] };
                    }
                    trial.steps.push({ input: input, state: record(region) });
                }
                region.destroy();
                delete trial.gestures;
            }
            compare(cases[3].steps.map(step => step.state.extent), [250, 150, 300]);
            console.log("PARITY-DOCK " + JSON.stringify(cases));
        }
    }
}
