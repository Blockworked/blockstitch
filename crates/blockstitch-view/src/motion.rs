//! QML `Behavior`s, for frontends that draw frames themselves: a value that
//! eases from wherever it shows to each new target it's given.

use std::collections::HashMap;

/// `Easing.OutCubic`.
pub fn out_cubic(t: f64) -> f64 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

#[derive(Debug, Clone, Copy)]
struct Tween {
    from: f64,
    to: f64,
    start: f64,
}

impl Tween {
    fn at(&self, now: f64, dur: f64) -> f64 {
        if dur <= 0.0 || now - self.start >= dur {
            return self.to;
        }
        self.from + (self.to - self.from) * out_cubic((now - self.start) / dur)
    }
}

/// Values by key, each easing over `dur` ms (OutCubic) toward its target.
#[derive(Debug, Clone, Default)]
pub struct Behaviors {
    dur: f64,
    tweens: HashMap<String, Tween>,
}

impl Behaviors {
    pub fn new(dur: f64) -> Self {
        Self {
            dur,
            tweens: HashMap::new(),
        }
    }

    /// What `key` shows at `now` (ms) heading for `target`. A key seen for
    /// the first time starts at `first`, and a new target starts from where
    /// the value shows, as a Behavior does.
    pub fn value(&mut self, key: &str, target: f64, first: f64, now: f64) -> f64 {
        let dur = self.dur;
        let t = self.tweens.entry(key.to_string()).or_insert(Tween {
            from: first,
            to: first,
            start: now,
        });
        if t.to != target {
            *t = Tween {
                from: t.at(now, dur),
                to: target,
                start: now,
            };
        }
        t.at(now, dur)
    }

    /// Keys with a value, so ones that lost their target can head back.
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.tweens.keys()
    }

    /// Whether anything still moves at `now`.
    pub fn running(&self, now: f64) -> bool {
        self.tweens.values().any(|t| t.at(now, self.dur) != t.to)
    }

    /// Everything jumps to its target and is forgotten.
    pub fn clear(&mut self) {
        self.tweens.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eases_out_and_restarts_from_where_it_shows() {
        let mut b = Behaviors::new(140.0);
        assert_eq!(b.value("gap", 0.0, 0.0, 0.0), 0.0);
        assert_eq!(b.value("gap", 50.0, 0.0, 0.0), 0.0);
        let half = b.value("gap", 50.0, 0.0, 70.0);
        assert!((half - 50.0 * out_cubic(0.5)).abs() < 1e-9);
        assert!(b.running(70.0));
        // Turning back mid-way starts from the shown value.
        assert_eq!(b.value("gap", 0.0, 0.0, 70.0), half);
        assert_eq!(b.value("gap", 0.0, 0.0, 210.0), 0.0);
        assert!(!b.running(210.0));
    }
}
