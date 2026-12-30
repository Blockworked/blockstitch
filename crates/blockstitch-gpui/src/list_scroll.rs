//! Vertical GPUI lists use the same wheel step as the block palette.
use crate::scroll::{
    LINE_HEIGHT, LIST_TOUCHPAD_BASE, glide, pan, scroll_pixels_with_base,
};
use blockstitch_view::scroll::{SmoothScroll, View};
use gpui::{
    App, Div, Element, Entity, InteractiveElement, Overflow, ScrollEvent, ScrollHandle, Stateful,
    StatefulInteractiveElement, Styled, UniformList, UniformListScrollHandle, Window, px,
};
use web_time::Instant;

#[derive(Default)]
struct Motion {
    handle: ScrollHandle,
    scroll: SmoothScroll,
    frame: Option<Instant>,
    last: f32,
}

impl Motion {
    fn view(&mut self) -> View {
        let max = f32::from(self.handle.max_offset().y);
        self.view_with_max(max)
    }

    fn view_with_max(&mut self, max: f32) -> View {
        let offset = -f32::from(self.handle.offset().y);
        // A search, keyboard selection or resize can reposition the list.
        if self.last != offset || self.scroll.target_y > f64::from(max) {
            self.scroll.stop();
            // Start the next gesture at the revealed item. Otherwise its
            // first animation frame sees the same jump and cancels again.
            self.last = offset;
        }
        View {
            content_y: offset.into(),
            content_height: max.into(),
            ..View::default()
        }
    }

    fn write(&mut self, view: &View) {
        self.last = view.content_y as f32;
        let mut offset = self.handle.offset();
        offset.y = px(-self.last);
        self.handle.set_offset(offset);
    }

    fn schedule(state: &Entity<Self>, window: &Window) {
        let weak = state.downgrade();
        window.on_next_frame(move |window, cx| {
            let _ = weak.update(cx, |this, cx| {
                let Some(start) = this.frame.take() else {
                    return;
                };
                let mut view = this.view();
                if !this.scroll.running() {
                    return;
                }
                let now = Instant::now();
                this.scroll
                    .tick(&mut view, now.duration_since(start).as_secs_f64());
                this.write(&view);
                cx.notify();
                if this.scroll.running() {
                    this.frame = Some(now);
                    Self::schedule(&cx.entity(), window);
                }
            });
        });
    }

    /// Applies one scroll event; returns `(moved, running)`.
    fn apply(&mut self, event: &ScrollEvent, scale: f64, compositor: &str) -> (bool, bool) {
        let max = f32::from(self.handle.max_offset().y);
        self.apply_with_max(event, scale, compositor, max)
    }

    fn apply_with_max(
        &mut self,
        event: &ScrollEvent,
        scale: f64,
        compositor: &str,
        max: f32,
    ) -> (bool, bool) {
        let dy = f64::from(
            scroll_pixels_with_base(event, LINE_HEIGHT, compositor, LIST_TOUCHPAD_BASE).y,
        );
        if dy == 0. || !dy.is_finite() {
            return (false, false);
        }
        let mut view = self.view_with_max(max);
        let animate = glide(event, compositor) && scale > 0.;
        let before = view.content_y;
        self.scroll.speed = scale;
        pan(
            &mut self.scroll,
            &mut view,
            0.,
            dy,
            event,
            compositor,
            animate,
        );
        let moved = view.content_y != before;
        if moved {
            self.write(&view);
        }
        (moved, self.scroll.running())
    }

    fn input(
        &mut self,
        event: &ScrollEvent,
        scale: f64,
        window: &Window,
        cx: &mut gpui::Context<Self>,
    ) {
        let (moved, running) = self.apply(event, scale, cx.compositor_name());
        if !moved && !running {
            return;
        }
        if moved {
            cx.notify();
        }
        if running {
            if self.frame.is_none() {
                self.frame = Some(Instant::now());
                Self::schedule(&cx.entity(), window);
            }
        }
        cx.stop_propagation();
    }
}

/// Attach to a div with an element ID instead of calling overflow_y_scroll.
/// Clipping and keyboard reveals use GPUI's scroll handle. Only this listener
/// should apply wheel input, so the stock listener gets no scrollable axis.
pub trait ListScroll: Sized {
    fn list_scroll_y(self, window: &mut Window, cx: &mut App) -> Self {
        self.list_scroll_y_with_scale(window, cx, 1.)
    }
    fn list_scroll_y_with_scale(self, window: &mut Window, cx: &mut App, scale: f64) -> Self {
        self.tracked_list_scroll(window, cx, scale, None)
    }
    fn tracked_list_scroll(
        self,
        window: &mut Window,
        cx: &mut App,
        scale: f64,
        handle: Option<ScrollHandle>,
    ) -> Self;
}

fn motion(
    element: &impl Element,
    window: &mut Window,
    cx: &mut App,
    handle: Option<ScrollHandle>,
) -> Entity<Motion> {
    window.with_id("stitch-list-scroll", |window| {
        window.use_keyed_state(element.id().unwrap(), cx, |_, _| Motion {
            handle: handle.unwrap_or_default(),
            ..Motion::default()
        })
    })
}

impl ListScroll for Stateful<Div> {
    fn tracked_list_scroll(
        mut self,
        window: &mut Window,
        cx: &mut App,
        scale: f64,
        handle: Option<ScrollHandle>,
    ) -> Self {
        let state = motion(&self, window, cx, handle);
        self.style().overflow.y = Some(Overflow::Hidden);
        self.track_scroll(&state.read(cx).handle)
            .on_scroll(move |e, window, cx| {
                state.update(cx, |this, cx| this.input(e, scale, window, cx));
            })
    }
}

/// Show the selected child of a tracked div with the smallest scroll.
/// GPUI's scroll_to_item only works on Overflow::Scroll. These lists use
/// Overflow::Hidden so GPUI and the wheel handler never apply the same delta.
pub fn reveal_item(handle: &ScrollHandle, index: usize) {
    let Some(item) = handle.bounds_for_item(index) else {
        handle.scroll_to_top_of_item(index);
        return;
    };
    let viewport = handle.bounds();
    let mut offset = handle.offset();
    if item.top() + offset.y < viewport.top() || item.size.height > viewport.size.height {
        offset.y = viewport.top() - item.top();
    } else if item.bottom() + offset.y > viewport.bottom() {
        offset.y = viewport.bottom() - item.bottom();
    } else {
        return;
    }
    offset.y = offset.y.clamp(-handle.max_offset().y, px(0.));
    handle.set_offset(offset);
}

/// Preserve the UniformList's handle for keyboard and programmatic navigation.
pub fn vertical_list(
    mut list: UniformList,
    handle: &UniformListScrollHandle,
    window: &mut Window,
    cx: &mut App,
) -> UniformList {
    let state = motion(
        &list,
        window,
        cx,
        Some(handle.0.borrow().base_handle.clone()),
    );
    list.style().overflow.y = Some(Overflow::Hidden);
    list.track_scroll(handle).on_scroll(move |e, window, cx| {
        state.update(cx, |this, cx| this.input(e, 1., window, cx));
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_can_move_back_after_a_programmatic_reveal() {
        let mut motion = Motion::default();
        motion.handle.set_offset(gpui::point(px(0.), px(-72.)));
        let mut view = motion.view();
        assert_eq!(view.content_y, 72.);
        let wheel = ScrollEvent {
            delta: gpui::ScrollDelta::Lines(gpui::point(0., -3.)),
            ..Default::default()
        };
        crate::scroll::pan(
            &mut motion.scroll,
            &mut view,
            0.,
            72.,
            &wheel,
            "Wayland",
            true,
        );
        assert!(motion.scroll.running());
        // The first animation frame must keep the gesture alive.
        let mut frame = motion.view();
        motion.scroll.tick(&mut frame, 0.05);
        assert!(frame.content_y < 72.);
    }

    #[test]
    fn touchpad_input_writes_its_direct_motion_before_the_frame_loop() {
        let mut motion = Motion::default();
        let event = ScrollEvent {
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-24.))),
            source: gpui::ScrollSource::Pointer,
            ..Default::default()
        };
        let (moved, running) = motion.apply_with_max(&event, 1., "Wayland", 1200.);
        assert!(moved && running);
        assert_eq!(f32::from(motion.handle.offset().y), -120.);
        let mut view = motion.view();
        assert_eq!(view.content_y, 120.);
        motion.scroll.tick(&mut view, 0.016);
        assert_eq!(view.content_y, 120.);
        motion.scroll.tick(&mut view, 0.05);
        assert_eq!(view.content_y, 120.);
        assert!(!motion.scroll.running());
    }
}
