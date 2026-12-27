//! Shared presentation for input choices on the canvas and in forms.
use crate::{
    access::AccessNode,
    controls::Kit,
    list_scroll, paint_list,
    popups::{Pointer, surface},
};
use blockstitch_view::{popups::scroll_handle, scene::Item};
use gpui::{prelude::*, *};

/// Height of one option in the list.
pub const ROW: f32 = 32.;
pub(crate) const PAD: f32 = 5.;
/// Total space for both edges of the panel, including the border.
pub const FRAME: f32 = 2. * (PAD + 1.);

/// Reserve a strip for the scrollbar so that it never covers a keycap
/// or swatch. Draw at paint time, after the list has revealed a selection.
pub fn list(
    rows: UniformList,
    scroll: &UniformListScrollHandle,
    count: usize,
    height: f32,
    kit: &Kit,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let rows = list_scroll::vertical_list(rows, scroll, window, cx);
    let body = div()
        .flex()
        .size_full()
        .child(rows.flex_1().min_w_0().h_full());
    let extent = f64::from(height);
    let content = count as f64 * f64::from(ROW);
    if content <= extent || extent <= 12. {
        return body;
    }
    let base = scroll.0.borrow().base_handle.clone();
    let visible = base.clone();
    let grip = window.use_keyed_state("dropdown-grip", cx, |_, _| None::<f64>);
    let pressed = grip.read(cx).is_some();
    let color = if pressed {
        kit.c("accent")
    } else {
        kit.c("textDim").opacity(0.55)
    };
    let thumb = move |handle: &ScrollHandle| {
        scroll_handle(
            (0., 0., 10., extent),
            content,
            -f64::from(handle.offset().y),
        )
        .unwrap()
    };
    let bar = div()
        .id("dropdown-scrollbar")
        .debug_selector(|| "dropdown-scrollbar".into())
        .relative()
        .w(px(10.))
        .h_full()
        .flex_none()
        .cursor_pointer()
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let (x, y, w, h) = thumb(&visible);
                    let rect = Bounds::new(
                        bounds.origin + point(px(x as f32), px(y as f32)),
                        size(px(w as f32), px(h as f32)),
                    );
                    window.paint_quad(quad(
                        rect,
                        Corners::all(px(3.)),
                        color,
                        Edges::all(px(0.)),
                        transparent_black(),
                        BorderStyle::Solid,
                    ));
                },
            )
            .absolute()
            .size_full(),
        )
        .child(surface(
            vec![],
            grip,
            false,
            Some(CursorStyle::PointingHand),
            move |grab, event, _, cx| {
                let (_, top, _, size) = thumb(&base);
                let y = match *event {
                    Pointer::Down {
                        at,
                        inside: true,
                        button: MouseButton::Left,
                        ..
                    } => {
                        *grab = Some(if (top..=top + size).contains(&at.1) {
                            at.1 - top
                        } else {
                            size / 2.
                        });
                        at.1
                    }
                    Pointer::Move { at, .. } if grab.is_some() => at.1,
                    Pointer::Up {
                        button: MouseButton::Left,
                        ..
                    } if grab.take().is_some() => {
                        cx.notify();
                        return;
                    }
                    _ => return,
                };
                let fraction = ((y - 2. - grab.unwrap()) / (extent - 4. - size)).clamp(0., 1.);
                base.set_offset(point(px(0.), px((-fraction * (content - extent)) as f32)));
                cx.notify();
            },
        ));
    body.child(bar)
}

/// A menu surface. Width and height include the frame.
pub fn panel(kit: &Kit, width: f32, height: f32) -> Div {
    div()
        .w(px(width))
        .h(px(height))
        .flex()
        .flex_col()
        .p(px(PAD))
        .bg(kit.c("panelRaised"))
        .text_color(kit.c("text"))
        .text_size(px(13.))
        .border_1()
        .border_color(kit.c("border"))
        .rounded(px(8.))
        .shadow_lg()
        .occlude()
}

/// The whole trigger is the anchor. Flip above it when the rows would
/// otherwise cover the field the user just opened.
pub(crate) fn popup(body: impl IntoElement, trigger: Bounds<Pixels>, local: bool) -> AnyElement {
    let mode = if local {
        AnchoredPositionMode::Local
    } else {
        AnchoredPositionMode::Window
    };
    deferred(
        anchored()
            .attach(trigger, Anchor::BottomLeft)
            .position_mode(mode)
            .offset(point(px(0.), px(4.)))
            .snap_to_window_with_margin(px(4.))
            .child(body),
    )
    .with_priority(2)
    .into_any_element()
}

pub(crate) fn icon(kit: &Kit, name: &str, tone: &str, size: f32) -> AnyElement {
    let item = Item::Icon {
        x: 0.,
        y: 0.,
        w: size.into(),
        h: size.into(),
        name: name.into(),
        body: kit.icons.body(name).into(),
        color: kit.painter().c(tone),
        stroke_width: 2.,
        filled: false,
        opacity: 1.,
        rotation: 0.,
    };
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            paint_list(std::slice::from_ref(&item), bounds.origin, window, cx)
        },
    )
    .size(px(size))
    .flex_none()
    .into_any_element()
}

/// Keep the check on the saved value, even when a different match is
/// highlighted for Enter. No label shifts when hover or focus changes.
pub fn row(
    kit: &Kit,
    node: AccessNode,
    index: usize,
    label: String,
    active: bool,
    trailing: Option<AnyElement>,
) -> Stateful<Div> {
    let chosen = node.selected == Some(true);
    let enabled = !node.disabled;
    let hover = kit.c("text").opacity(if kit.dark { 0.08 } else { 0.06 });
    let tint = kit.c("accent").opacity(if kit.dark { 0.18 } else { 0.12 });
    let accent = kit.c("accent");
    node.apply(div().id(("dropdown-row", index)))
        .flex()
        .items_center()
        .w_full()
        .h(px(ROW))
        .px(px(8.))
        .gap(px(7.))
        .rounded(px(5.))
        .border_1()
        .border_color(transparent_black())
        .when(chosen, |el| el.bg(tint))
        .when(active, |el| {
            el.aria_active_descendant().when(!chosen, |el| {
                el.bg(hover).border_color(accent.opacity(0.65))
            })
        })
        .when(enabled, |el| {
            el.cursor_pointer()
                .hover(move |s| s.bg(if chosen { accent.opacity(0.24) } else { hover }))
        })
        .when(!enabled, |el| el.text_color(kit.c("textDim")))
        .child(
            div()
                .size(px(14.))
                .flex_none()
                .when(chosen, |el| el.child(icon(kit, "check", "accent", 14.))),
        )
        .child(div().min_w_0().flex_1().truncate().child(label))
        .children(trailing)
}
