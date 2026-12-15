//! A right-edge splitter for host-owned sidebars.
use gpui::{
    Context, CursorStyle, DispatchPhase, Div, Hsla, MouseButton, MouseMoveEvent, MouseUpEvent,
    Window, canvas, div, prelude::*, px,
};

/// Keep the chosen size when the window shrinks or the sidebar closes.
#[derive(Default)]
pub struct SidebarWidth {
    preferred: Option<f64>,
    drag: Option<(f64, f64)>,
}

impl SidebarWidth {
    pub fn width(&self, default: f64, min: f64, max: f64) -> f64 {
        self.preferred.unwrap_or(default).clamp(min, max.max(min))
    }

    fn resize(&mut self, x: f64, min: f64, max: f64) -> bool {
        let Some((start, width)) = self.drag else {
            return false;
        };
        let next = (width + x - start).round().clamp(min, max.max(min));
        if self.preferred == Some(next) {
            return false;
        }
        self.preferred = Some(next);
        true
    }

    /// Place inside a relative container at the actual panel edge. Use window
    /// coordinates so moving the edge never adds its own offset to the drag.
    pub fn handle<V: 'static>(
        &self,
        width: f64,
        limits: (f64, f64),
        accent: Hsla,
        field: fn(&mut V) -> &mut Self,
        cx: &Context<V>,
    ) -> Div {
        let (min, max) = limits;
        let owner = cx.entity();
        let active = self.drag.is_some();
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(px(6.))
            .occlude()
            .cursor(CursorStyle::ResizeLeftRight)
            .hover(|s| s.bg(accent.opacity(0.45)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    let state = field(this);
                    if event.click_count == 2 {
                        *state = Self::default();
                    } else {
                        state.drag = Some((f64::from(event.position.x), width));
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .when(active, |d| {
                d.bg(accent.opacity(0.5)).child(
                    canvas(
                        |_, _, _| (),
                        move |_, _, window: &mut Window, _| {
                            let moving = owner.clone();
                            window.on_mouse_event(
                                move |event: &MouseMoveEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Capture {
                                        return;
                                    }
                                    moving.update(cx, |this, cx| {
                                        let state = field(this);
                                        if event.pressed_button != Some(MouseButton::Left)
                                            || !window.is_window_active()
                                        {
                                            state.drag = None;
                                        } else {
                                            cx.stop_propagation();
                                            if !state.resize(f64::from(event.position.x), min, max)
                                            {
                                                return;
                                            }
                                        }
                                        cx.notify();
                                    });
                                },
                            );
                            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                                if phase == DispatchPhase::Capture
                                    && event.button == MouseButton::Left
                                {
                                    owner.update(cx, |this, cx| {
                                        let state = field(this);
                                        state.resize(f64::from(event.position.x), min, max);
                                        state.drag = None;
                                        cx.notify();
                                    });
                                }
                            });
                        },
                    )
                    .size_full(),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_tracks_window_delta_even_after_a_limit_or_temporary_shrink() {
        let mut panel = SidebarWidth::default();
        panel.drag = Some((761., 304.));
        for (x, want) in [(100., 180.), (780., 323.), (1300., 600.), (901., 444.)] {
            assert!(panel.resize(x, 180., 600.));
            assert_eq!(panel.width(304., 180., 600.), want);
        }
        assert_eq!(panel.width(304., 180., 250.), 250.);
        assert_eq!(panel.width(304., 180., 600.), 444.);
    }
}
