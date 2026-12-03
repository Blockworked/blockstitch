import QtQuick
import QtQuick.Controls
import QtTest
import com.blockworked.Blockstitch 1.0

TestCase {
    name: "StitchDialogSizing"
    when: windowShown

    Component {
        id: windowComponent
        ApplicationWindow {
            width: 1000
            height: 480
            visible: true
            property alias dialog: message
            StitchDialog {
                id: message
                title: "Confirm"
                standardButtons: Dialog.Ok | Dialog.Cancel
                contentItem: Text {
                    text: "A long confirmation message should wrap at the dialog width. ".repeat(8)
                    wrapMode: Text.WordWrap
                }
            }
        }
    }

    function test_text_wraps_inside_viewport() {
        const host = createTemporaryObject(windowComponent, null);
        const dialog = host.dialog;
        dialog.open();
        tryCompare(dialog, "opened", true);
        compare(dialog.width, 444);
        compare(dialog.contentItem.width, dialog.availableWidth);
        const originalHeight = dialog.height;

        host.width = 360;
        tryCompare(dialog, "width", 328);
        compare(dialog.contentItem.width, dialog.availableWidth);
        tryVerify(() => dialog.height > originalHeight);

        host.width = 1000;
        dialog.preferredWidth = 680;
        tryCompare(dialog, "width", 680);
    }
}
