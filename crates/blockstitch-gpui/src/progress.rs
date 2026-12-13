//! StitchProgress: a progress bar with an `accent` fill, easing between
//! values, or sliding while indeterminate. `Look` picks the macro form's
//! 8 px bar or the 4 px meter beside a list row.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{Context, Div, Render, Role, Window, div, prelude::*, px};

use crate::access::AccessNode;
use crate::controls::Kit;

/// `Motion.normal`: how long a new value takes to ease in.
const EASE: Duration = Duration::from_millis(170);
/// One pass of the indeterminate segment across the track.
const SWEEP: Duration = Duration::from_millis(1400);
/// The indeterminate segment's share of the track.
const SEGMENT: f64 = 0.3;

fn out_cubic(t: f64) -> f64 {
    1.0 - (1.0 - t).powi(3)
}

fn in_out_cubic(t: f64) -> f64 {
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// The fill's x and width in a track `w` wide: `value` (0 to 1) from the
/// left, or with None the moving segment `phase` (0 to 1) through a sweep.
pub fn fill(value: Option<f64>, w: f64, phase: f64) -> (f64, f64) {
    match value {
        Some(v) => (0.0, v.clamp(0.0, 1.0) * w),
        None => {
            let seg = SEGMENT * w;
            let x = -seg + in_out_cubic(phase.clamp(0.0, 1.0)) * (w + seg);
            let (l, r) = (x.max(0.0), (x + seg).min(w));
            (l, (r - l).max(0.0))
        }
    }
}

/// A bar's height and track token.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub height: f64,
    pub track: &'static str,
}

impl Look {
    /// The macro form's progress part: 8 px on `panelRaised`.
    pub const FORM: Look = Look {
        height: 8.0,
        track: "panelRaised",
    };
    /// A list row's meter (the language list's completeness): 4 px on `borderSoft`.
    pub const METER: Look = Look {
        height: 4.0,
        track: "borderSoft",
    };
}

/// A bar `w` wide with its fill at `x`, `fw` wide. No node: hosts drawing
/// many (one per list row) describe the value on the row instead.
pub fn track(kit: &Kit, (x, fw): (f64, f64), w: f64, look: Look) -> Div {
    let h = look.height;
    div()
        .relative()
        .flex_none()
        .w(px(w as f32))
        .h(px(h as f32))
        .rounded(px((h / 2.0) as f32))
        .overflow_hidden()
        .bg(kit.c(look.track))
        .when(fw > 0.0, |d| {
            d.child(
                div()
                    .absolute()
                    .left(px(x as f32))
                    .top_0()
                    .w(px(fw as f32))
                    .h_full()
                    .rounded(px((fw.min(h) / 2.0) as f32))
                    .bg(kit.c("accent")),
            )
        })
}

/// A still bar at `value` (0 to 1), as `track` draws it.
pub fn bar(kit: &Kit, value: f64, w: f64, look: Look) -> Div {
    track(kit, fill(Some(value), w, 0.0), w, look)
}

pub struct StitchProgress {
    kit: Rc<Kit>,
    /// 0 to 1, or None while it can't tell (indeterminate).
    value: Option<f64>,
    pub size: (f64, f64),
    /// The track's token; `with_look` sets it with the height.
    pub track: &'static str,
    /// Motion's speed: 0 (Instant) jumps and holds the segment still.
    pub duration_scale: f64,
    /// The value it eases from, and when it started.
    from: Option<(f64, Instant)>,
    started: Instant,
    /// What it measures, for assistive technology ("Downloading update").
    pub accessible_name: Option<String>,
}

impl StitchProgress {
    pub fn new(kit: Rc<Kit>, value: Option<f64>, width: f64) -> Self {
        StitchProgress {
            kit,
            value: value.map(|v| v.clamp(0.0, 1.0)),
            size: (width, Look::FORM.height),
            track: Look::FORM.track,
            duration_scale: 1.0,
            from: None,
            started: Instant::now(),
            accessible_name: None,
        }
    }

    /// Takes `look`'s height and track.
    pub fn with_look(mut self, look: Look) -> Self {
        self.size.1 = look.height;
        self.track = look.track;
        self
    }

    pub fn look(&self) -> Look {
        Look {
            height: self.size.1,
            track: self.track,
        }
    }

    pub fn value(&self) -> Option<f64> {
        self.value
    }

    /// Moves to `value` (0 to 1), easing from where it shows now; None
    /// makes it indeterminate.
    pub fn set_value(&mut self, value: Option<f64>, cx: &mut Context<Self>) {
        let value = value.map(|v| v.clamp(0.0, 1.0));
        if value == self.value {
            return;
        }
        let now = Instant::now();
        self.from = match (self.shown(now), value) {
            (Some(at), Some(_)) if self.duration_scale > 0.0 => Some((at, now)),
            _ => None,
        };
        if self.value.is_some() && value.is_none() {
            self.started = now;
        }
        self.value = value;
        cx.notify();
    }

    /// The value drawn at `now`, mid-ease included; None while indeterminate.
    pub fn shown(&self, now: Instant) -> Option<f64> {
        let to = self.value?;
        let Some((from, start)) = self.from else {
            return Some(to);
        };
        let span = EASE.as_secs_f64() * self.duration_scale;
        let t = (now - start).as_secs_f64() / span;
        Some(if t >= 1.0 {
            to
        } else {
            from + (to - from) * out_cubic(t)
        })
    }

    /// The fill's x and width at `now`, and whether it is still moving.
    pub fn fill_at(&self, now: Instant) -> ((f64, f64), bool) {
        let w = self.size.0;
        match self.shown(now) {
            Some(v) => {
                let easing = self.from.is_some_and(|_| Some(v) != self.value);
                (fill(Some(v), w, 0.0), easing)
            }
            None if self.duration_scale <= 0.0 => ((0.0, SEGMENT * w), false),
            None => {
                let sweep = SWEEP.as_secs_f64() * self.duration_scale;
                let phase = ((now - self.started).as_secs_f64() / sweep).fract();
                (fill(None, w, phase), true)
            }
        }
    }
}

impl Render for StitchProgress {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let ((x, fw), moving) = self.fill_at(Instant::now());
        if moving {
            window.request_animation_frame();
        } else {
            self.from = None;
        }
        let (w, h) = self.size;
        let mut node = AccessNode::new(
            Role::ProgressIndicator,
            self.accessible_name.clone().unwrap_or_default(),
        );
        // A bar that can't tell has no value, as an indeterminate one.
        node.range = self.value.map(|v| (v * 100.0, 0.0, 100.0, 0.0));
        let bar = track(&self.kit, (x, fw), w, self.look());
        node.apply(div().id("stitch-progress"))
            .flex_none()
            .w(px(w as f32))
            .h(px(h as f32))
            .child(bar)
    }
}
