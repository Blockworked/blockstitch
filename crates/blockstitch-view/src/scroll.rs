//! Wheel, touchpad and zoom motion, ported from `SmoothScroll.qml` and
//! `CanvasZoom.qml`. Time comes in as frame steps, so a frontend drives it
//! from its own frame clock. `tests/scroll.rs` holds it to the QML.

use crate::tokens::motion;

/// What a scroll moves: a Flickable's content position inside its bounds.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct View {
    pub content_x: f64,
    pub content_y: f64,
    pub origin_x: f64,
    pub origin_y: f64,
    pub content_width: f64,
    pub content_height: f64,
    pub width: f64,
    pub height: f64,
}

impl View {
    fn clamp_x(&self, x: f64) -> f64 {
        self.origin_x
            .max((self.origin_x + 0f64.max(self.content_width - self.width)).min(x))
    }
    fn clamp_y(&self, y: f64) -> f64 {
        self.origin_y
            .max((self.origin_y + 0f64.max(self.content_height - self.height)).min(y))
    }
}

/// One axis easing from `from` to `to` along f(s) = m s + (3 - 2m) s^2 +
/// (m - 2) s^3: it starts at slope m and stops dead at 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glide {
    pub from: f64,
    pub to: f64,
    pub m: f64,
    pub time: f64,
    pub start: f64,
}

impl Glide {
    pub fn at(&self, s: f64) -> f64 {
        let m = self.m;
        self.from
            + (self.to - self.from) * (m * s + (3.0 - 2.0 * m) * s * s + (m - 2.0) * s * s * s)
    }
    /// Speed in px/s at `clock`.
    pub fn speed(&self, clock: f64) -> f64 {
        let s = 1f64.min((clock - self.start) / self.time);
        let m = self.m;
        (self.to - self.from) * (m + 2.0 * (3.0 - 2.0 * m) * s + 3.0 * (m - 2.0) * s * s)
            / self.time
    }
}

/// `SmoothScroll`: wheel notches glide, touchpad pans trail slightly.
#[derive(Debug, Clone, PartialEq)]
pub struct SmoothScroll {
    /// The animation speed setting (`Motion.durationScale`).
    pub speed: f64,
    /// Windows hands touchpad scrolls over as plain wheel events.
    pub windows: bool,
    /// `Qt.styleHints.wheelScrollLines`.
    pub wheel_lines: f64,
    pub target_x: f64,
    pub target_y: f64,
    pub gx: Option<Glide>,
    pub gy: Option<Glide>,
    pub clock: f64,
    pub follow_x: f64,
    pub follow_y: f64,
    pub following: bool,
    pub fine_until: f64,
}

impl Default for SmoothScroll {
    fn default() -> Self {
        Self {
            speed: 1.0,
            windows: cfg!(windows),
            wheel_lines: 3.0,
            target_x: 0.0,
            target_y: 0.0,
            gx: None,
            gy: None,
            clock: 0.0,
            follow_x: 0.0,
            follow_y: 0.0,
            following: false,
            fine_until: 0.0,
        }
    }
}

/// How long a fine step keeps a Windows wheel stream a touchpad, in ms.
pub const FINE_STREAM_GAP: f64 = 200.0;

impl SmoothScroll {
    fn animated(&self) -> bool {
        self.speed > 0.0
    }
    pub fn glide_time(&self) -> f64 {
        motion::dur(220.0, self.speed) / 1000.0
    }
    pub fn follow_time(&self) -> f64 {
        0.035 * self.speed
    }
    pub fn gliding(&self) -> bool {
        self.gx.is_some() || self.gy.is_some()
    }
    /// Whether a frame clock should keep ticking.
    pub fn running(&self) -> bool {
        self.gliding() || self.following
    }
    pub fn velocity_x(&self) -> f64 {
        self.gx.map_or(0.0, |g| g.speed(self.clock))
    }
    pub fn velocity_y(&self) -> f64 {
        self.gy.map_or(0.0, |g| g.speed(self.clock))
    }

    fn glide(&self, from: f64, to: f64, v0: f64) -> Glide {
        let d = to - from;
        let full = self.glide_time();
        let (mut time, mut m) = (full, 2.0);
        if v0 * d > 0.0 {
            time = full.min((full * 0.4).max(2.0 * d / v0));
            m = 1f64.max(2f64.min(v0 * time / d));
        }
        Glide {
            from,
            to,
            m,
            time,
            start: self.clock,
        }
    }

    /// One frame of `frame_time` seconds: the glider, then the follower.
    pub fn tick(&mut self, view: &mut View, frame_time: f64) {
        if self.gliding() {
            self.clock += frame_time.max(0.0);
            if let Some(g) = self.gx {
                let s = 1f64.min((self.clock - g.start) / g.time);
                view.content_x = if s >= 1.0 { g.to } else { g.at(s) };
                if s >= 1.0 {
                    self.gx = None;
                }
            }
            if let Some(g) = self.gy {
                let s = 1f64.min((self.clock - g.start) / g.time);
                view.content_y = if s >= 1.0 { g.to } else { g.at(s) };
                if s >= 1.0 {
                    self.gy = None;
                }
            }
        }
        if self.following {
            let k = 1f64.min(1.0 - (-frame_time.max(0.0) / self.follow_time().max(0.001)).exp());
            let dx = self.follow_x - view.content_x;
            let dy = self.follow_y - view.content_y;
            let done = dx.abs() < 0.5 && dy.abs() < 0.5;
            view.content_x = if done {
                self.follow_x
            } else {
                view.content_x + dx * k
            };
            view.content_y = if done {
                self.follow_y
            } else {
                view.content_y + dy * k
            };
            if done {
                self.following = false;
            }
        }
    }

    /// Windows: a step that isn't a whole notch, or any step soon after one,
    /// is a touchpad. `now` is in ms.
    pub fn windows_touchpad(&mut self, angle: (f64, f64), now: f64) -> bool {
        if angle.0 % 120.0 != 0.0 || angle.1 % 120.0 != 0.0 || now < self.fine_until {
            self.fine_until = now + FINE_STREAM_GAP;
            return true;
        }
        false
    }

    /// Pixels to pan for one axis of a wheel event: a wheel's plain step, or
    /// an accelerated touchpad pan starting at `base` px per unit.
    pub fn wheel_step(&self, angle: f64, pixel: f64, touchpad: bool, base: f64) -> f64 {
        if !touchpad || self.windows {
            return angle / 120.0 * self.wheel_lines * 24.0;
        }
        let d = if angle != 0.0 { angle / 12.0 } else { pixel };
        d * 24f64.min(base + 1.5 * d.abs())
    }

    pub fn stop(&mut self) {
        self.gx = None;
        self.gy = None;
        self.following = false;
    }

    /// Pans by (dx, dy) from a touchpad, trailing slightly behind.
    pub fn follow(&mut self, view: &mut View, dx: f64, dy: f64) {
        if !self.animated() {
            self.scroll_by(view, dx, dy, false);
            return;
        }
        self.gx = None;
        self.gy = None;
        let bx = if self.following {
            self.follow_x
        } else {
            view.content_x
        };
        let by = if self.following {
            self.follow_y
        } else {
            view.content_y
        };
        self.follow_x = view.clamp_x(bx - dx);
        self.follow_y = view.clamp_y(by - dy);
        self.following = true;
    }

    /// Scrolls by (dx, dy); positive moves the view up/left.
    pub fn scroll_by(&mut self, view: &mut View, dx: f64, dy: f64, smooth: bool) {
        let x = if dx != 0.0 {
            (if self.gx.is_some() {
                self.target_x
            } else {
                view.content_x
            }) - dx
        } else {
            f64::NAN
        };
        let y = if dy != 0.0 {
            (if self.gy.is_some() {
                self.target_y
            } else {
                view.content_y
            }) - dy
        } else {
            f64::NAN
        };
        self.scroll_to(view, x, y, smooth, 0.0, 0.0);
    }

    /// Scrolls to (x, y), clamped; NaN leaves an axis alone. (vx, vy) start a
    /// glide already moving; a running glide's own speed carries over.
    pub fn scroll_to(&mut self, view: &mut View, x: f64, y: f64, smooth: bool, vx: f64, vy: f64) {
        let glide = smooth && self.animated();
        self.following = false;
        if !x.is_nan() {
            self.target_x = view.clamp_x(x);
            let v = if self.gx.is_some() {
                self.velocity_x()
            } else {
                vx
            };
            self.gx = None;
            if !glide || (view.content_x - self.target_x).abs() < 0.5 {
                view.content_x = self.target_x;
            } else {
                self.gx = Some(self.glide(view.content_x, self.target_x, v));
            }
        }
        if !y.is_nan() {
            self.target_y = view.clamp_y(y);
            let v = if self.gy.is_some() {
                self.velocity_y()
            } else {
                vy
            };
            self.gy = None;
            if !glide || (view.content_y - self.target_y).abs() < 0.5 {
                view.content_y = self.target_y;
            } else {
                self.gy = Some(self.glide(view.content_y, self.target_y, v));
            }
        }
    }
}

pub const MIN_ZOOM: f64 = 0.5;
pub const MAX_ZOOM: f64 = 1.8;

/// Qt's `Easing.OutCubic`.
pub fn out_cubic(t: f64) -> f64 {
    let t = t - 1.0;
    t * t * t + 1.0
}

/// `CanvasZoom`: keeps one workspace point under one viewport point on every
/// frame of a zoom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zoom {
    pub zoom: f64,
    pub anchor_x: f64,
    pub anchor_y: f64,
    pub from_view_x: f64,
    pub from_view_y: f64,
    pub view_x: f64,
    pub view_y: f64,
    pub from_zoom: f64,
    pub to_zoom: f64,
    /// Glide length in ms, or None when no glide runs.
    pub glide: Option<f64>,
    pub elapsed: f64,
    /// The content's size at zoom 1, when the view's content scales with
    /// the zoom (a Flickable bound to it); None keeps it as it is.
    pub world: Option<(f64, f64)>,
}

impl Default for Zoom {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            anchor_x: 0.0,
            anchor_y: 0.0,
            from_view_x: 0.0,
            from_view_y: 0.0,
            view_x: 0.0,
            view_y: 0.0,
            from_zoom: 1.0,
            to_zoom: 1.0,
            glide: None,
            elapsed: 0.0,
            world: None,
        }
    }
}

impl Zoom {
    /// Where a glide in progress ends, else the current zoom.
    pub fn target(&self) -> f64 {
        if self.glide.is_some() {
            self.to_zoom
        } else {
            self.zoom
        }
    }

    /// Puts the view at progress `t` of the zoom (eased already).
    pub fn apply(&mut self, view: &mut View, t: f64) {
        let z = self.from_zoom + (self.to_zoom - self.from_zoom) * t;
        let vx = self.from_view_x + (self.view_x - self.from_view_x) * t;
        let vy = self.from_view_y + (self.view_y - self.from_view_y) * t;
        self.zoom = z;
        if let Some((w, h)) = self.world {
            view.content_width = w * z;
            view.content_height = h * z;
        }
        view.content_x = 0f64.max(
            0f64.max(view.content_width - view.width)
                .min(self.anchor_x * z - vx),
        );
        view.content_y = 0f64.max(
            0f64.max(view.content_height - view.height)
                .min(self.anchor_y * z - vy),
        );
    }

    /// Zooms to `zoom` while moving workspace point (ax, ay) to viewport
    /// point (vx, vy), gliding over `ms` (default `Motion.scroll`) if smooth.
    #[allow(clippy::too_many_arguments)]
    pub fn zoom_to(
        &mut self,
        view: &mut View,
        scroll: &mut SmoothScroll,
        anchor: (f64, f64),
        to: (f64, f64),
        zoom: f64,
        smooth: bool,
        ms: Option<f64>,
    ) {
        self.glide = None;
        scroll.stop();
        (self.anchor_x, self.anchor_y) = anchor;
        self.from_view_x = anchor.0 * self.zoom - view.content_x;
        self.from_view_y = anchor.1 * self.zoom - view.content_y;
        (self.view_x, self.view_y) = to;
        self.from_zoom = self.zoom;
        self.to_zoom = zoom;
        if !smooth || scroll.speed <= 0.0 {
            self.apply(view, 1.0);
            return;
        }
        let speed = scroll.speed;
        self.glide = Some(motion::dur(ms.unwrap_or(motion::SCROLL), speed));
        self.elapsed = 0.0;
    }

    /// Zooms around viewport point (vx, vy) so it stays still.
    pub fn zoom_at(
        &mut self,
        view: &mut View,
        scroll: &mut SmoothScroll,
        at: (f64, f64),
        zoom: f64,
        smooth: bool,
        ms: Option<f64>,
    ) {
        let zoom = MIN_ZOOM.max(MAX_ZOOM.min(zoom));
        if !at.0.is_finite() || !at.1.is_finite() || zoom == self.target() {
            return;
        }
        let anchor = (
            (view.content_x + at.0) / self.zoom,
            (view.content_y + at.1) / self.zoom,
        );
        self.zoom_to(view, scroll, anchor, at, zoom, smooth, ms);
    }

    /// Advances a glide by `dt` ms.
    pub fn tick(&mut self, view: &mut View, dt: f64) {
        let Some(length) = self.glide else { return };
        self.elapsed += dt;
        let t = if length <= 0.0 {
            1.0
        } else {
            (self.elapsed / length).min(1.0)
        };
        self.apply(view, out_cubic(t));
        if t >= 1.0 {
            self.glide = None;
        }
    }
}

/// One wheel or touchpad event, as Qt reports it: `angle` in eighths of a
/// degree (120 a notch), `pixel` in pixels, `at` in viewport pixels.
#[derive(Debug, Clone, Copy, Default)]
pub struct Wheel {
    pub angle: (f64, f64),
    pub pixel: (f64, f64),
    pub touchpad: bool,
    pub ctrl: bool,
    pub at: (f64, f64),
}

/// A touchpad zoom step glides this long, so the stream stays smooth.
pub const TOUCHPAD_ZOOM_MS: f64 = 80.0;

/// `BlockCanvas`'s wheel handler: Ctrl zooms 12% a notch around the
/// pointer, otherwise a wheel glides and a touchpad follows.
pub fn canvas_wheel(scroll: &mut SmoothScroll, zoom: &mut Zoom, view: &mut View, ev: &Wheel) {
    if ev.ctrl {
        let delta = if ev.angle.1 != 0.0 {
            ev.angle.1
        } else {
            ev.pixel.1 * 12.0
        };
        let factor = 1.12f64.powf(delta / if ev.touchpad { 240.0 } else { 120.0 });
        let to = zoom.target() * factor;
        let ms = ev.touchpad.then_some(TOUCHPAD_ZOOM_MS);
        zoom.zoom_at(view, scroll, ev.at, to, true, ms);
        return;
    }
    zoom.glide = None;
    let px = scroll.wheel_step(ev.angle.0, ev.pixel.0, ev.touchpad, 6.0);
    let py = scroll.wheel_step(ev.angle.1, ev.pixel.1, ev.touchpad, 6.0);
    if ev.touchpad {
        scroll.follow(view, px, py);
    } else {
        scroll.scroll_by(view, px, py, true);
    }
}
