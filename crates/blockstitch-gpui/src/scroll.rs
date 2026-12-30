//! Convert GPUI input once before choosing a scroll or zoom animation.

use std::sync::OnceLock;

use blockstitch_view::scroll::{SmoothScroll, View, Zoom};
use gpui::{Pixels, Point, ScrollDelta, ScrollEvent, ScrollSource, point, px};
use web_time::Instant;

/// Qt's Flickable step per line. A standard Linux wheel notch reports three lines.
pub const LINE_HEIGHT: f32 = 24.0;

// QML's touchpad acceleration (`SmoothScroll.wheelStep`): WheelPan starts
// lists at 3x finger speed; canvases and the palette start at 6x. Both cap
// at 24x on quick swipes.
pub const LIST_TOUCHPAD_BASE: f32 = 3.0;
pub const CANVAS_TOUCHPAD_BASE: f32 = 6.0;
const TOUCHPAD_GAIN_ACCEL: f32 = 1.5;
const TOUCHPAD_GAIN_MAX: f32 = 24.0;

fn touchpad_gain(units: f32, base: f32) -> f32 {
    (base + TOUCHPAD_GAIN_ACCEL * units.abs()).min(TOUCHPAD_GAIN_MAX)
}

fn now_secs() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// Linux touchpads arrive as continuous Wayland pixels or fractional X11 lines.
/// macOS sends its own momentum and Windows hand-scrolls as wheel lines.
pub fn is_touchpad(event: &ScrollEvent, compositor: &str) -> bool {
    if event.source != ScrollSource::Pointer {
        return false;
    }
    match compositor {
        "Wayland" => matches!(event.delta, ScrollDelta::Pixels(_)),
        "X11" => matches!(event.delta, ScrollDelta::Lines(_)) && !glide(event, compositor),
        _ => false,
    }
}

/// Signed content motion in logical pixels, preserving both axes and fractional steps.
/// Pass `cx.compositor_name()`; canvases and the palette use the 6x touchpad base.
pub fn scroll_pixels(event: &ScrollEvent, line_height: f32, compositor: &str) -> Point<Pixels> {
    scroll_pixels_with_base(event, line_height, compositor, CANVAS_TOUCHPAD_BASE)
}

/// [`scroll_pixels`] with the QML `wheelStep` touchpad base (lists use 3x).
pub fn scroll_pixels_with_base(
    event: &ScrollEvent,
    line_height: f32,
    compositor: &str,
    touchpad_base: f32,
) -> Point<Pixels> {
    let pixels = event.delta.pixel_delta(px(line_height));
    if event.source != ScrollSource::Pointer {
        return pixels;
    }
    let (x, y) = (f32::from(pixels.x), f32::from(pixels.y));
    let zoom = event.modifiers.control || event.modifiers.platform;
    match (compositor, event.delta) {
        // GPUI 531fd5d multiplies continuous wl_pointer.axis values by three.
        ("Wayland", ScrollDelta::Pixels(_)) => {
            let (x, y) = (x / 3.0, y / 3.0);
            if zoom {
                point(px(x), px(y))
            } else {
                point(
                    px(x * touchpad_gain(x, touchpad_base)),
                    px(y * touchpad_gain(y, touchpad_base)),
                )
            }
        }
        // On X11 only fractional lines distinguish a touchpad from wheel ticks.
        ("X11", ScrollDelta::Lines(d)) if !glide(event, compositor) => {
            if zoom {
                point(px(x), px(y))
            } else {
                point(
                    px(x * touchpad_gain(d.x, touchpad_base)),
                    px(y * touchpad_gain(d.y, touchpad_base)),
                )
            }
        }
        _ => pixels,
    }
}

/// Wheel notches glide for a fixed time; touchpads track directly and coast
/// through `SmoothScroll::touch`.
pub(crate) fn glide(event: &ScrollEvent, compositor: &str) -> bool {
    let ScrollDelta::Lines(d) = event.delta else {
        return false;
    };
    compositor != "X11" || (d.x % 3.0 == 0. && d.y % 3.0 == 0.)
}

/// Pan with GPUI units, sending Linux touchpads through the inertia tracker.
pub(crate) fn pan(
    scroll: &mut SmoothScroll,
    view: &mut View,
    x: f64,
    y: f64,
    event: &ScrollEvent,
    compositor: &str,
    animate: bool,
) {
    if is_touchpad(event, compositor) {
        scroll.touch(view, x, y, now_secs());
        return;
    }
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
        let animate = glide(event, compositor);
        if !animate || y * (zoom.target() - zoom.zoom) < 0. {
            zoom.glide = None;
        }
        let target = zoom.target() * 1.12f64.powf(y / step);
        zoom.zoom_at(view, scroll, at, target, animate, None);
        return true;
    }
    if event.modifiers.shift && x == 0. {
        (x, y) = (y, 0.);
    }
    zoom.glide = None;
    let animate = glide(event, compositor);
    pan(scroll, view, x, y, event, compositor, animate);
    true
}
