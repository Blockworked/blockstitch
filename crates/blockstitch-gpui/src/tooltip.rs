//! Hover tooltips for Stitch controls and canvas pieces: Qt's
//! `ToolTip.delay` before showing, gone on leave or press. Drawn as a small
//! raised panel from the tokens rather than the platform's tooltip.

use std::time::Duration;

use gpui::{
    Anchor, AnyElement, Context, Pixels, Point, Task, anchored, deferred, div, prelude::*, px,
};

use crate::controls::Kit;

/// Qt's delay where a Stitch control or pick slot sets one (`ToolTip.delay: 500`).
pub const TOOLTIP_DELAY: Duration = Duration::from_millis(500);
const TIP_TEXT: f64 = 12.0;
const TIP_MAX: f64 = 320.0;

/// One owner's tooltip: waiting out its delay, then shown until cleared.
#[derive(Default)]
pub struct Tip {
    text: String,
    /// The window point its box sits above, centred.
    at: Option<Point<Pixels>>,
    shown: bool,
    _timer: Option<Task<()>>,
}

impl Tip {
    /// The text showing now, once the delay has passed.
    pub fn shown(&self) -> Option<&str> {
        self.shown.then_some(self.text.as_str())
    }

    /// Points the tip at `target` (its text, the window point above which it
    /// shows, and its delay), or clears it. The same text keeps its timer.
    pub fn hover<V: 'static>(
        &mut self,
        target: Option<(String, Point<Pixels>, Duration)>,
        tip: fn(&mut V) -> &mut Tip,
        cx: &mut Context<V>,
    ) {
        let Some((text, at, delay)) = target.filter(|t| !t.0.is_empty()) else {
            self.clear(cx);
            return;
        };
        if self.at.is_some() && self.text == text {
            return;
        }
        let was_shown = self.shown;
        *self = Tip {
            text,
            at: Some(at),
            shown: false,
            _timer: Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _ = this.update(cx, |v, cx| {
                    let t = tip(v);
                    if t.at.is_some() {
                        t.shown = true;
                        cx.notify();
                    }
                });
            })),
        };
        if was_shown {
            cx.notify();
        }
    }

    /// Hides it and drops any waiting timer, as a leave or press does.
    pub fn clear<V: 'static>(&mut self, cx: &mut Context<V>) {
        let was_shown = self.shown;
        *self = Tip::default();
        if was_shown {
            cx.notify();
        }
    }

    /// Its box over everything, once shown.
    pub fn element(&self, kit: &Kit) -> Option<AnyElement> {
        let at = self.at.filter(|_| self.shown)?;
        Some(
            deferred(
                anchored()
                    .anchor(Anchor::BottomCenter)
                    .position(at - gpui::point(px(0.0), px(6.0)))
                    .snap_to_window()
                    .child(
                        div()
                            .max_w(px(TIP_MAX as f32))
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(6.0))
                            .bg(kit.c("panelRaised"))
                            .border_1()
                            .border_color(kit.c("border"))
                            .shadow_sm()
                            .text_size(px(TIP_TEXT as f32))
                            .font_family(crate::FONT_FAMILY)
                            .text_color(kit.c("text"))
                            .child(self.text.clone()),
                    ),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }
}
