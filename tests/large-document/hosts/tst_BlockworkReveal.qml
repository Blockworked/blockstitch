import QtQuick
import QtTest
import com.blockworked.Blockwork 1.0
import "HostReveal.js" as Reveal

Item {
    id: scene
    width: 1280
    height: 900
    property var state
    MockBridge { id: bridge; silent: true }

    EditorPage {
        id: editor
        anchors.fill: parent
        invoke: () => {}
        appBridge: bridge
        appState: scene.state || { current_macro: null, key_capture: null }
    }

    TestCase {
        id: test
        name: "BlockworkReveal"
        when: windowShown

        function test_activityLinkRevealsSavedDefinition() {
            const fixture = Reveal.read(test, Qt.resolvedUrl("frontend.json"));
            const reopened = Reveal.read(test, Qt.resolvedUrl("blockwork-state.json"));
            const empty = Object.assign({}, reopened.current_macro, { strands: [] });
            scene.state = Object.assign({}, reopened, { current_macro: empty });
            const list = findChild(editor, "activityList");
            verify(list);
            let activity = list.parent;
            while (activity && activity.blockRequested === undefined)
                activity = activity.parent;
            verify(activity);
            activity.expanded = true;
            tryVerify(() => list.visible && list.itemAtIndex(0) && list.itemAtIndex(0).linked);
            const row = list.itemAtIndex(0);
            const canvas = Reveal.canvasOf(editor);
            verify(canvas);

            scene.state = reopened;
            canvas.centerOnOrigin();
            compare(canvas.documentId, reopened.current_macro.id);
            const strand = Reveal.fromCall(test, canvas, fixture);
            compare(row.modelData.block_id, strand.instructions[0].id);
            const otherId = "header-64";
            compare(Reveal.item(canvas, otherId), null);
            mouseClick(row);
            Reveal.verifyReveal(test, canvas, strand, otherId);
        }
    }
}
