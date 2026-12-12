import QtQuick
import QtTest
import com.blockworked.Blockstitch

Item {
    width: 300; height: 200

    StitchButton { id: on; x: 10; y: 10; text: "Save"; iconName: "save" }
    StitchButton { id: off; x: 10; y: 60; text: "Save"; iconName: "save"; enabled: false }

    TestCase {
        name: "StitchButton"
        when: windowShown

        function test_disabled_fades_label_and_box() {
            compare(on.contentItem.opacity, 1);
            compare(on.background.opacity, 1);
            compare(off.contentItem.opacity, 0.5);
            compare(off.background.opacity, 0.42);
        }

        function test_enabling_restores_the_label() {
            off.enabled = true;
            tryCompare(off.contentItem, "opacity", 1);
            off.enabled = false;
            tryCompare(off.contentItem, "opacity", 0.5);
        }
    }
}
