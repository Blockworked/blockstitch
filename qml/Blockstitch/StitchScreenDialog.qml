import QtQuick
import QtQuick.Controls

// A bounded form dialog. StitchDialog keeps its title and actions outside the scroll area.
StitchDialog {
    id: control
    default property alias content: page.content
    property alias description: page.description
    property alias contentSpacing: page.contentSpacing
    readonly property alias scrollView: page.scrollView
    preferredWidth: 560
    height: Math.max(0, Math.min(implicitHeight, parent ? parent.height - windowMargin * 2 : implicitHeight))
    contentItem: StitchPage {
        id: page
        padding: 0
        background: null
    }
}
