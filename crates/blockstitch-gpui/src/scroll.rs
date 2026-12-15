//! Convert GPUI input once before choosing a scroll or zoom animation.

use blockstitch_view::scroll::{SmoothScroll, View, Zoom};
use gpui::{Pixels, Point, ScrollDelta, ScrollEvent, ScrollSource, px};

/// Qt's Flickable step per line. A standard Linux wheel notch reports three lines.
pub const LINE_HEIGHT: f32 = 24.0;

// Keep fine motion linear and immediate, even on direction changes.
const TOUCHPAD_SPEED: f32 = 2.0;

/// Signed content motion in logical pixels, preserving both axes and fractional steps.
/// Pass `cx.compositor_name()` so XWayland clients use the X11 path.
pub fn scroll_pixels(event: &ScrollEvent, line_height: f32, compositor: &str) -> Point<Pixels> {
    let pixels = event.delta.pixel_delta(px(line_height));
    if event.source != ScrollSource::Pointer {
        return pixels;
    }
    // GPUI 531fd5d multiplies continuous wl_pointer.axis values by three.
    // On X11 only fractional lines distinguish a touchpad from wheel ticks.
    let units = match (compositor, event.delta) {
        ("Wayland", ScrollDelta::Pixels(_)) => 3.0,
        ("X11", ScrollDelta::Lines(_)) if !glide(event, compositor) => 1.0,
        _ => return pixels,
    };
    let speed = if event.modifiers.control || event.modifiers.platform {
        1.0 // Zoom has its own sensitivity.
    } else {
        TOUCHPAD_SPEED
    };
    pixels.map(|v| v / units * speed)
}

/// The X11 platform delivers touchpads as fractional wheel lines too.
/// Leave those and pixel gestures under direct control of the device.
pub(crate) fn glide(event: &ScrollEvent, compositor: &str) -> bool {
    let ScrollDelta::Lines(d) = event.delta else {
        return false;
    };
    compositor != "X11" || (d.x % 3.0 == 0. && d.y % 3.0 == 0.)
}

/// Accumulate repeated wheel notches, but reverse from the displayed position.
/// Use the target rather than velocity so this also works before the first frame.
pub(crate) fn pan(scroll: &mut SmoothScroll, view: &mut View, x: f64, y: f64, animate: bool) {
    if !animate {
        scroll.stop();
    } else {
        if x * (scroll.target_x - view.content_x) > 0. {
            scroll.gx = None;
        }
        if y * (scroll.target_y - view.content_y) > 0. {
            scroll.gy = None;
        }
    }
    scroll.scroll_by(view, x, y, animate);
}

/// Pan or zoom with GPUI units. The read-only fixture and editor must agree.
pub fn scroll_canvas(
    scroll: &mut SmoothScroll,
    zoom: &mut Zoom,
    view: &mut View,
    event: &ScrollEvent,
    at: (f64, f64),
    compositor: &str,
) -> bool {
    let delta = scroll_pixels(event, LINE_HEIGHT, compositor);
    let (mut x, mut y) = (f64::from(delta.x), f64::from(delta.y));
    if x == 0. && y == 0. {
        return false;
    }
    let animate = glide(event, compositor);
    if event.modifiers.control {
        // GPUI already moves Shift+wheel to x on Linux and Windows.
        if event.modifiers.shift && y == 0. {
            y = x;
        }
        if y == 0. {
            return false;
        }
        // BlockCanvas.qml zooms 12% per notch or per 20 pixels of finger travel.
        let step = if event.delta.precise() {
            20.
        } else {
            f64::from(LINE_HEIGHT) * 3.
        };
        if !animate || y * (zoom.target() - zoom.zoom) < 0. {
            zoom.glide = None;
        }
        let target = zoom.target() * 1.12f64.powf(y / step);
        zoom.zoom_at(view, scroll, at, target, animate, None);
    } else {
        if event.modifiers.shift && x == 0. {
            (x, y) = (y, 0.);
        }
        zoom.glide = None;
        pan(scroll, view, x, y, animate);
    }
    true
}
