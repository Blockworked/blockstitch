import QtQuick
import QtQuick.Controls

// Themed context menu. Sized explicitly so it never collapses to the width of
// its narrowest item, and independent of the system palette.
Menu {
    id: control
    padding: 5
    topInset: 0; bottomInset: 0; leftInset: 0; rightInset: 0
    implicitWidth: 220
    background: Rectangle { implicitWidth: 220; radius: 8; color: Theme.panelRaised; border.color: Theme.border }
    contentItem: StitchListView {
        // From the rows themselves: contentHeight lags a menu built on first
        // use, so its first popup wasn't kept inside the window.
        implicitHeight: {
            let h = 0;
            for (let i = 0; i < control.count; ++i) {
                const it = control.itemAt(i);
                if (it && it.visible)
                    h += it.height;
            }
            return h;
        }
        model: control.contentModel
        interactive: Window.window ? contentHeight + control.topPadding + control.bottomPadding > Window.window.height : false
        clip: true
        currentIndex: control.currentIndex
        boundsBehavior: Flickable.StopAtBounds
    }
    delegate: StitchMenuItem {}

    // Grows out of the corner it opened from while fading in.
    transformOrigin: Popup.TopLeft
    enter: Transition {
        enabled: Motion.enabled
        ParallelAnimation {
            NumberAnimation { property: "opacity"; from: 0; to: 1; duration: Motion.normal; easing.type: Easing.OutCubic }
            NumberAnimation { property: "scale"; from: 0.92; to: 1; duration: Motion.normal; easing.type: Easing.OutCubic }
        }
    }
    exit: Transition {
        enabled: Motion.enabled
        NumberAnimation { property: "opacity"; from: 1; to: 0; duration: Motion.quick; easing.type: Easing.InCubic }
    }
}
