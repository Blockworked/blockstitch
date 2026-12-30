//! Wheel, touchpad and zoom motion, ported from `SmoothScroll.qml` and
//! `CanvasZoom.qml`. Time comes in as frame steps, so a frontend drives it
//! from its own frame clock. `tests/scroll.rs` holds it to the QML.

use std::collections::VecDeque;

use crate::tokens::motion;

/// How long touchpad events must stay silent before they count as a release.
const TOUCH_RELEASE_DELAY: f64 = 0.04;
/// Pauses longer than this split one touchpad gesture into two.
const TOUCH_STOPPED_GAP: f64 = 0.04;
/// How far back the release-velocity estimate looks, in seconds.
const TOUCH_VELOCITY_WINDOW: f64 = 0.10;
const TOUCH_MAX_SAMPLES: usize = 24;
/// Chromium's fling curve (`ui/events/gestures/fling_curve.cc`), which Brave
/// uses too: speed falls exponentially plus constant drag.
const FLING_ALPHA: f64 = -5707.62;
const FLING_BETA: f64 = 172.0;
const FLING_GAMMA: f64 = 3.7;
const FLING_MAX_SPEED: f64 = -FLING_ALPHA * FLING_GAMMA - FLING_BETA;
const FLING_MIN_SPEED: f64 = 80.0;

fn fling_position_at_time(t: f64) -> f64 {
    FLING_ALPHA * (-FLING_GAMMA * t).exp() - FLING_BETA * t - FLING_ALPHA
}

fn fling_time_at_velocity(v: f64) -> f64 {
    let ratio = ((v + FLING_BETA) / (-FLING_ALPHA * FLING_GAMMA)).clamp(f64::MIN_POSITIVE, 1.0);
    -ratio.ln() / FLING_GAMMA
}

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
    /// GPUI touchpad input in flight; the next tick checks for release.
    pub touch_active: bool,
    pub touch_idle: f64,
    pub touch_total_x: f64,
    pub touch_total_y: f64,
    pub touch_samples: VecDeque<(f64, f64, f64)>,
    /// Normalized fling direction while a touchpad fling coasts.
    pub fling_x: f64,
    pub fling_y: f64,
    pub fling_time: f64,
    pub fling_offset_time: f64,
    pub fling_applied: f64,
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
            touch_active: false,
            touch_idle: 0.0,
            touch_total_x: 0.0,
            touch_total_y: 0.0,
            touch_samples: VecDeque::new(),
            fling_x: 0.0,
            fling_y: 0.0,
            fling_time: 0.0,
            fling_offset_time: 0.0,
            fling_applied: 0.0,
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
        self.gliding()
            || self.following
            || self.touch_active
            || self.fling_x != 0.0
            || self.fling_y != 0.0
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
        let dt = frame_time.max(0.0);
        if self.touch_active {
            self.touch_idle += dt;
            if self.touch_idle >= TOUCH_RELEASE_DELAY {
                self.touch_active = false;
                let (mut vx, mut vy) = self.touch_velocity();
                self.touch_samples.clear();
                if self.animated() {
                    let max = vx.abs().max(vy.abs());
                    if max < FLING_MIN_SPEED {
                        vx = 0.0;
                        vy = 0.0;
                    } else if max > FLING_MAX_SPEED {
                        let k = FLING_MAX_SPEED / max;
                        vx *= k;
                        vy *= k;
                    }
                } else {
                    vx = 0.0;
                    vy = 0.0;
                }
                let max = vx.abs().max(vy.abs());
                if max > 0.0 {
                    self.fling_x = vx / max;
                    self.fling_y = vy / max;
                    self.fling_offset_time = fling_time_at_velocity(max);
                    self.fling_time = 0.0;
                    self.fling_applied = 0.0;
                }
            }
        }
        if self.fling_x != 0.0 || self.fling_y != 0.0 {
            if !self.animated() {
                self.fling_x = 0.0;
                self.fling_y = 0.0;
            } else if dt > 0.0 {
                self.fling_time += dt / self.speed;
                let end_time = fling_time_at_velocity(0.0);
                let time = self.fling_offset_time + self.fling_time;
                let done = time >= end_time;
                let at = time.min(end_time);
                let scalar =
                    fling_position_at_time(at) - fling_position_at_time(self.fling_offset_time);
                let delta = (scalar - self.fling_applied).max(0.0);
                self.fling_applied = self.fling_applied.max(scalar);
                let (ratio_x, ratio_y) = (self.fling_x, self.fling_y);
                if delta > 0.0 {
                    let want_x = view.content_x + ratio_x * delta;
                    let want_y = view.content_y + ratio_y * delta;
                    let next_x = view.clamp_x(want_x);
                    let next_y = view.clamp_y(want_y);
                    let blocked_x = ratio_x != 0.0 && (next_x - view.content_x).abs() <= 1e-9;
                    let blocked_y = ratio_y != 0.0 && (next_y - view.content_y).abs() <= 1e-9;
                    view.content_x = next_x;
                    view.content_y = next_y;
                    self.target_x = view.content_x;
                    self.target_y = view.content_y;
                    if (ratio_x == 0.0 || blocked_x) && (ratio_y == 0.0 || blocked_y) {
                        self.fling_x = 0.0;
                        self.fling_y = 0.0;
                    }
                }
                if done {
                    self.fling_x = 0.0;
                    self.fling_y = 0.0;
                }
            }
        }
    }

    /// Touchpad content moved by `(dx, dy)` at `now` seconds; starts a fling
    /// once the touchpad stream stops.
    pub fn touch(&mut self, view: &mut View, dx: f64, dy: f64, now: f64) {
        if !self.animated() {
            self.stop();
            self.scroll_by(view, dx, dy, false);
            return;
        }
        let new_gesture = !self.touch_active
            || self
                .touch_samples
                .back()
                .is_none_or(|s| now - s.0 > TOUCH_STOPPED_GAP);
        self.gx = None;
        self.gy = None;
        self.following = false;
        self.fling_x = 0.0;
        self.fling_y = 0.0;
        self.fling_applied = 0.0;
        if new_gesture {
            self.touch_samples.clear();
            self.touch_total_x = 0.0;
            self.touch_total_y = 0.0;
        }
        if dx != 0.0 {
            view.content_x = view.clamp_x(view.content_x - dx);
        }
        if dy != 0.0 {
            view.content_y = view.clamp_y(view.content_y - dy);
        }
        self.target_x = view.content_x;
        self.target_y = view.content_y;
        self.touch_total_x -= dx;
        self.touch_total_y -= dy;
        self.touch_samples
            .push_back((now, self.touch_total_x, self.touch_total_y));
        while self.touch_samples.len() > TOUCH_MAX_SAMPLES {
            self.touch_samples.pop_front();
        }
        self.touch_active = true;
        self.touch_idle = 0.0;
    }

    /// Least-squares velocity of the newest touchpad samples, in content px/s.
    fn touch_velocity(&self) -> (f64, f64) {
        let Some(&(newest_time, _, _)) = self.touch_samples.back() else {
            return (0.0, 0.0);
        };
        let mut times = Vec::new();
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        let mut previous = newest_time;
        for &(time, x, y) in self.touch_samples.iter().rev() {
            let age = newest_time - time;
            if !age.is_finite()
                || age < 0.0
                || age > TOUCH_VELOCITY_WINDOW
                || previous - time > TOUCH_STOPPED_GAP
            {
                break;
            }
            previous = time;
            times.push(-age);
            xs.push(x);
            ys.push(y);
        }
        let endpoint = |values: &[f64]| -> f64 {
            let elapsed = -times.last().copied().unwrap_or(0.0);
            if elapsed <= f64::EPSILON {
                return 0.0;
            }
            (values.first().copied().unwrap_or(0.0) - values.last().copied().unwrap_or(0.0))
                / elapsed
        };
        if times.len() < 3 {
            return (endpoint(&xs), endpoint(&ys));
        }
        (
            quadratic_velocity(&times, &xs).unwrap_or_else(|| endpoint(&xs)),
            quadratic_velocity(&times, &ys).unwrap_or_else(|| endpoint(&ys)),
        )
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
        self.touch_active = false;
        self.touch_idle = 0.0;
        self.touch_samples.clear();
        self.fling_x = 0.0;
        self.fling_y = 0.0;
        self.fling_time = 0.0;
        self.fling_offset_time = 0.0;
        self.fling_applied = 0.0;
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
        self.touch_active = false;
        self.touch_idle = 0.0;
        self.touch_samples.clear();
        self.fling_x = 0.0;
        self.fling_y = 0.0;
        self.fling_time = 0.0;
        self.fling_offset_time = 0.0;
        self.fling_applied = 0.0;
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

/// Least-squares fit of `v = a0 + a1 t + a2 t²`, returning `a1` at `t = 0`.
fn quadratic_velocity(times: &[f64], values: &[f64]) -> Option<f64> {
    let count = times.len() as f64;
    let (mut sum_t1, mut sum_t2, mut sum_t3, mut sum_t4) = (0.0, 0.0, 0.0, 0.0);
    let (mut sum_v, mut sum_vt, mut sum_vt2) = (0.0, 0.0, 0.0);
    for (&time, &value) in times.iter().zip(values) {
        let t2 = time * time;
        sum_t1 += time;
        sum_t2 += t2;
        sum_t3 += t2 * time;
        sum_t4 += t2 * t2;
        sum_v += value;
        sum_vt += value * time;
        sum_vt2 += value * t2;
    }
    let determinant = count * (sum_t2 * sum_t4 - sum_t3 * sum_t3)
        - sum_t1 * (sum_t1 * sum_t4 - sum_t3 * sum_t2)
        + sum_t2 * (sum_t1 * sum_t3 - sum_t2 * sum_t2);
    if determinant.abs() < 1e-12 {
        return None;
    }
    let linear = count * (sum_vt * sum_t4 - sum_t3 * sum_vt2)
        - sum_v * (sum_t1 * sum_t4 - sum_t3 * sum_t2)
        + sum_t2 * (sum_t1 * sum_vt2 - sum_vt * sum_t2);
    Some(linear / determinant)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> View {
        View {
            content_width: 1000.,
            content_height: 1000.,
            width: 200.,
            height: 200.,
            ..View::default()
        }
    }

    #[test]
    fn touchpad_touch_tracks_directly_and_flings_at_release() {
        let mut view = page();
        let mut scroll = SmoothScroll::default();
        let mut now = 0.0;
        for _ in 0..5 {
            scroll.touch(&mut view, -10., 0., now);
            now += 0.008;
        }
        assert_eq!(view.content_x, 50.);
        assert!(scroll.running());
        scroll.tick(&mut view, 0.01);
        assert_eq!(view.content_x, 50.);
        assert!(scroll.running());
        scroll.tick(&mut view, 0.05);
        assert!(view.content_x > 50., "release starts a fling");
        scroll.tick(&mut view, 0.05);
        assert!(view.content_x > 50.);
        scroll.stop();
        assert!(!scroll.running());
    }

    #[test]
    fn a_single_axis_fling_stops_when_it_hits_the_edge() {
        let mut view = page();
        view.content_x = 800.;
        let mut scroll = SmoothScroll::default();
        let mut now = 0.0;
        for _ in 0..5 {
            scroll.touch(&mut view, -10., 0., now);
            now += 0.008;
        }
        scroll.tick(&mut view, 0.05);
        assert_eq!(view.content_x, 800.);
        assert!(!scroll.running());
    }

    #[test]
    fn zero_animation_speed_turns_off_touchpad_flings() {
        let mut view = page();
        let mut scroll = SmoothScroll {
            speed: 0.0,
            ..SmoothScroll::default()
        };
        let mut now = 0.0;
        for _ in 0..5 {
            scroll.touch(&mut view, 0., -10., now);
            now += 0.008;
        }
        assert_eq!(view.content_y, 50.);
        assert!(!scroll.running());
        scroll.tick(&mut view, 0.1);
        assert_eq!(view.content_y, 50.);
    }

    #[test]
    fn quadratic_velocity_supports_constant_and_accelerating_samples() {
        let times: Vec<f64> = (0..5).map(|i| i as f64 * 0.01).collect();
        let constant: Vec<f64> = times.iter().map(|t| 30. * t).collect();
        assert!((quadratic_velocity(&times, &constant).unwrap() - 30.).abs() < 1e-6);
        let accelerating: Vec<f64> = times.iter().map(|t| 40. * t + 500. * t * t).collect();
        assert!((quadratic_velocity(&times, &accelerating).unwrap() - 40.).abs() < 1e-6);
    }
}
