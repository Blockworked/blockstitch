import QtQuick
import QtQuick.Window
import com.blockworked.Blockstitch 1.0

// Plays a script (scroll/<name>.json) of wheel steps, glides, touchpad
// follows, frames and zooms through the real SmoothScroll and CanvasZoom, and
// prints the state after every step as one "PARITY-SCROLL {json}" line.
// Frames run the FrameAnimations' own step by hand, at the script's times.
Window {
    id: win
    width: 400; height: 300
    visible: true
    readonly property var doc: {
        const arg = Qt.application.arguments.find(a => a.startsWith("doc="));
        const xhr = new XMLHttpRequest();
        xhr.open("GET", "file://" + arg.slice(4), false);
        xhr.send();
        return JSON.parse(xhr.responseText);
    }
    Item {
        id: canvas
        property real zoom: 1
    }
    Flickable {
        id: flick
        width: 400; height: 300
        contentWidth: 2000; contentHeight: 1500
        interactive: false
    }
    SmoothScroll { id: smooth; flickable: flick }
    CanvasZoom { id: zoomer; canvas: canvas; flick: flick; scroll: smooth }

    function frame(dt) {
        const s = smooth;
        if (s._gx !== null || s._gy !== null) {
            s._clock += Math.max(0, dt);
            const gx = s._gx, gy = s._gy;
            if (gx) {
                const t = Math.min(1, (s._clock - gx.start) / gx.time);
                flick.contentX = t >= 1 ? gx.to : s._at(gx, t);
                if (t >= 1) s._gx = null;
            }
            if (gy) {
                const t = Math.min(1, (s._clock - gy.start) / gy.time);
                flick.contentY = t >= 1 ? gy.to : s._at(gy, t);
                if (t >= 1) s._gy = null;
            }
        }
        if (s.following) {
            const k = Math.min(1, 1 - Math.exp(-Math.max(0, dt) / Math.max(0.001, s.followTime)));
            const dx = s.followX - flick.contentX, dy = s.followY - flick.contentY;
            const done = Math.abs(dx) < 0.5 && Math.abs(dy) < 0.5;
            flick.contentX = done ? s.followX : flick.contentX + dx * k;
            flick.contentY = done ? s.followY : flick.contentY + dy * k;
            if (done) s.following = false;
        }
    }
    function num(v) { return v === null || v === undefined ? NaN : v; }
    function state(result) {
        const g = v => v ? { from: v.from, to: v.to, m: v.m, time: v.time, start: v.start } : null;
        return { cx: flick.contentX, cy: flick.contentY, tx: smooth.targetX, ty: smooth.targetY,
            gx: g(smooth._gx), gy: g(smooth._gy), vx: smooth.velocityX, vy: smooth.velocityY,
            following: smooth.following, fx: smooth.followX, fy: smooth.followY, clock: smooth._clock,
            zoom: canvas.zoom, zoomTarget: zoomer.target, zoomGlide: zoomer.gliding ? zoomer.glide.duration : null,
            anchor: [zoomer.anchorX, zoomer.anchorY], fromView: [zoomer.fromViewX, zoomer.fromViewY],
            view: [zoomer.viewX, zoomer.viewY], fromZoom: zoomer.fromZoom, toZoom: zoomer.toZoom,
            result: result === undefined ? null : result };
    }
    Timer {
        interval: 100; running: true
        onTriggered: {
            try {
                const out = [];
                for (const st of win.doc.steps) {
                    let result;
                    switch (st.op) {
                    case "view":
                        flick.width = st.width; flick.height = st.height;
                        flick.contentWidth = st.contentWidth; flick.contentHeight = st.contentHeight;
                        flick.contentX = st.x; flick.contentY = st.y;
                        break;
                    case "speed": Motion.durationScale = st.scale; break;
                    case "windows": smooth.windows = st.on; break;
                    case "scrollBy": smooth.scrollBy(st.dx, st.dy, st.smooth); break;
                    case "scrollTo": smooth.scrollTo(num(st.x), num(st.y), st.smooth, st.vx, st.vy); break;
                    case "follow": smooth.follow(st.dx, st.dy); break;
                    case "stop": smooth.stop(); break;
                    case "frame": win.frame(st.dt); break;
                    case "wheel": result = smooth.wheelStep(st.angle, st.pixel, st.touchpad, st.base); break;
                    case "zoomAt": zoomer.zoomAt(st.vx, st.vy, st.zoom, st.smooth, st.ms); break;
                    case "zoomApply": zoomer.glide.stop(); zoomer.apply(st.t); break;
                    }
                    out.push(win.state(result));
                }
                console.log("PARITY-SCROLL " + JSON.stringify({ wheelLines: Qt.styleHints.wheelScrollLines,
                    steps: win.doc.steps, states: out }));
            } finally {
                Qt.quit();
            }
        }
    }
}
