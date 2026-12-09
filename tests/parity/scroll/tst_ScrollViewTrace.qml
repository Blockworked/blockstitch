import QtQuick
import QtTest
import com.blockworked.Blockstitch

Item {
    width: 400
    height: 300
    StitchScrollView {
        id: scroll
        width: 200
        height: 150
        Rectangle { implicitWidth: 900; implicitHeight: 600 }
    }
    Component {
        id: pageComponent
        StitchPage {
            width: 360
            height: 260
            title: "A long heading which wraps on a narrow screen"
            description: "A description of this screen."
            Rectangle { implicitHeight: 500; implicitWidth: 1 }
            StitchTextField { objectName: "lastField" }
            footer: StitchButton { text: "Save" }
        }
    }
    TestCase {
        name: "ScrollViewTrace"
        when: windowShown

        function test_both_axes() {
            Motion.durationScale = 0;
            const flick = scroll.contentItem;
            tryCompare(flick, "contentWidth", 900);
            tryCompare(flick, "contentHeight", 600);
            const wheel = [[-120, -120], [-120, 0], [0, 120], [1200, 1200]];
            const states = [];
            for (const delta of wheel) {
                mouseWheel(scroll, 80, 70, ...delta);
                states.push([flick.contentX, flick.contentY]);
            }
            verify(states[0][0] > 0 && states[0][1] > 0);
            console.log("PARITY-SCROLL-VIEW " + JSON.stringify({wheel: wheel, states: states}));
        }

        function test_page() {
            Motion.durationScale = 0;
            const page = createTemporaryObject(pageComponent, parent);
            verify(page);
            const view = page.scrollView;
            const flick = view.contentItem;
            const headerY = page.header.y, footerY = page.footer.y;
            const wide = page.header.height;
            mouseWheel(view, view.width / 2, view.height / 2, 0, -120);
            const offset = flick.contentY;
            const fixed = page.header.y === headerY && page.footer.y === footerY;
            page.width = 220;
            tryVerify(() => page.header.height > wide);
            const field = findChild(page, "lastField");
            field.forceActiveFocus();
            const reveal = () => {
                const p = field.mapToItem(view, 0, 0);
                return p.y >= -1 && p.y + field.height <= view.height + 1;
            };
            tryVerify(reveal);
            console.log("PARITY-PAGE " + JSON.stringify({
                title: page.title, description: page.description, footer: page.footer.height,
                offset: offset, fixed: fixed, wrapped: page.header.height > wide,
                revealed: reveal()
            }));
        }
    }
}
