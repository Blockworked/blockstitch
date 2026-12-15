//! Convert GPUI input once before choosing a scroll or zoom animation.

use gpui::{Pixels, Point, ScrollDelta, ScrollEvent, ScrollSource, px};

/// Qt's Flickable step per line. A standard Linux wheel notch reports three lines.
pub const LINE_HEIGHT: f32 = 24.0;

/// Signed content motion in logical pixels, preserving both axes and fractional steps.
/// Pass `cx.compositor_name()` so XWayland clients use the X11 path.
pub fn scroll_pixels(event: &ScrollEvent, line_height: f32, compositor: &str) -> Point<Pixels> {
    match event.delta {
        // GPUI 531fd5d scales wl_pointer.axis by 3 even for continuous events.
        // Its touch gesture recognizer already reports logical pixel motion.
        ScrollDelta::Pixels(delta)
            if event.source == ScrollSource::Pointer && compositor == "Wayland" =>
        {
            delta.map(|v| v / 3.0)
        }
        delta => delta.pixel_delta(px(line_height)),
    }
}
