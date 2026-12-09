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
    }
}
