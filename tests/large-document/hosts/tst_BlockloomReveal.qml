import QtQuick
import QtTest
import com.blockworked.Blockloom 1.0 as Loom
import "HostReveal.js" as Reveal

Item {
    id: scene
    width: 1280
    height: 900

    QtObject {
        id: frontend
        property var appState
        onAppStateChanged: Loom.Blocks.appState = appState
        readonly property var openActor: Loom.Blocks.actor
        property var status: null
        property var log: ({ total: 0, lines: [] })
        property bool inspectScene: false
        property string inspectedScene: ""
        property string inspectedLighting: ""
        property var assetTargets: []
        property var assetDrag: null
        property var typeRegistry: null
        property var screenFrame: null
        property string previewLayout: ""
        function watchScreen(_serial, _width) {}
        function invoke(_command, _args, _done, _failed) {}
        function toFileUrl(path) { return "file://" + path; }
        function assetUrl(path) { return toFileUrl(appState.project_path + "/" + path); }
        function componentFields(_name) { return []; }
        function worldField(_name) { return null; }
    }

    Component {
        id: editorComponent
        Loom.EditorPage { width: scene.width; height: scene.height; app: frontend }
    }

    TestCase {
        id: test
        name: "BlockloomReveal"
        when: windowShown

        function test_actorCanvasRevealsSavedDefinition() {
            const fixture = Reveal.read(test, Qt.resolvedUrl("frontend.json"));
            frontend.appState = Reveal.read(test, Qt.resolvedUrl("blockloom-state.json"));
            const editor = createTemporaryObject(editorComponent, scene);
            verify(editor);
            const canvas = Reveal.canvasOf(editor);
            verify(canvas);
            compare(canvas.documentId, frontend.appState.selected_actor);
            const strand = Reveal.fromCall(test, canvas, fixture);
            const otherId = "header-64";
            compare(Reveal.item(canvas, otherId), null);
            verify(canvas.revealInstruction(strand.instructions[0].id));
            Reveal.verifyReveal(test, canvas, strand, otherId);
        }
    }
}
