//! The kit's host widgets: StitchLabel's monospace and elision, the
//! progress bar, and StitchList's keyboard.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use blockstitch_gpui::controls::Kit;
use blockstitch_gpui::label::{Elide, MONO_STACK, StitchLabel, elide, mono_family, mono_font};
use blockstitch_gpui::list::{ListEvent, ListRow, StitchList};
use blockstitch_gpui::progress::{StitchProgress, fill};
use gpui::{
    AppContext, Entity, Focusable, Modifiers, TestAppContext, VisualTestContext, point, px,
};

/// Every character 7 px wide, the ellipsis too.
fn fixed(s: &str) -> f64 {
    s.chars().count() as f64 * 7.0
}

#[test]
fn middle_elision_keeps_both_ends_of_a_path() {
    let path = "/home/me/projects/blockwork/macros/farm.json";
    assert_eq!(elide(path, 1000.0, Elide::Middle, fixed), path);
    let cut = elide(path, 21.0 * 7.0, Elide::Middle, fixed);
    assert_eq!(cut.chars().count(), 21);
    assert_eq!(cut, "/home/me/p\u{2026}/farm.json");
    assert!(cut.starts_with("/home/me/") && cut.ends_with("farm.json"));
    assert_eq!(
        elide(path, 10.0 * 7.0, Elide::Right, fixed),
        "/home/me/\u{2026}"
    );
    assert_eq!(elide(path, 10.0, Elide::None, fixed), path);
    // Too narrow for anything but the ellipsis.
    assert_eq!(elide(path, 7.0, Elide::Middle, fixed), "\u{2026}");
}

#[gpui::test]
fn the_monospace_family_comes_from_the_design_stack(cx: &mut TestAppContext) {
    cx.update(|cx| Kit::new(cx, true, None, vec![]));
    let family = mono_family();
    assert!(MONO_STACK.contains(&family.as_ref()), "{family}");
    assert_eq!(mono_font(600).family, family);
}

#[gpui::test]
fn a_label_elides_in_the_middle_at_its_width(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
    let shown = cx.update(|window, cx| {
        let kit = Kit::new(cx, true, None, vec![]);
        let long = "/home/me/projects/blockwork/macros/farm.json";
        let label = StitchLabel::new(&kit, long)
            .mono()
            .elide(Elide::Middle, 120.0);
        (
            label.shown(window),
            StitchLabel::new(&kit, long).shown(window),
        )
    });
    assert!(
        shown.0.contains('\u{2026}') && shown.0.ends_with(".json"),
        "{}",
        shown.0
    );
    assert!(!shown.1.contains('\u{2026}'), "no width, no elision");
}

#[test]
fn progress_fills_from_the_left_or_sweeps() {
    assert_eq!(fill(Some(0.25), 200.0, 0.0), (0.0, 50.0));
    assert_eq!(fill(Some(2.0), 200.0, 0.0), (0.0, 200.0));
    // The indeterminate segment enters from the left and leaves on the right.
    assert_eq!(fill(None, 200.0, 0.0), (0.0, 0.0));
    let (x, w) = fill(None, 200.0, 0.5);
    assert_eq!((x, w), (70.0, 60.0));
    let (x, w) = fill(None, 200.0, 1.0);
    assert_eq!((x, w), (200.0, 0.0));
}

#[gpui::test]
fn progress_eases_to_a_new_value(cx: &mut TestAppContext) {
    let (bar, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        StitchProgress::new(kit, Some(0.0), 100.0)
    });
    bar.update(cx, |b, cx| b.set_value(Some(1.0), cx));
    let now = Instant::now();
    let (mid, moving) = bar.read_with(cx, |b, _| b.fill_at(now + Duration::from_millis(60)));
    assert!(moving && mid.1 > 0.0 && mid.1 < 100.0, "{mid:?}");
    let (end, moving) = bar.read_with(cx, |b, _| b.fill_at(now + Duration::from_millis(400)));
    assert_eq!((end, moving), ((0.0, 100.0), false));
    // Instant motion jumps, and an indeterminate bar holds still.
    bar.update(cx, |b, cx| {
        b.duration_scale = 0.0;
        b.set_value(Some(0.5), cx);
    });
    assert_eq!(
        bar.read_with(cx, |b, _| b.fill_at(now)),
        ((0.0, 50.0), false)
    );
    bar.update(cx, |b, cx| b.set_value(None, cx));
    assert_eq!(
        bar.read_with(cx, |b, _| b.fill_at(now)),
        ((0.0, 30.0), false)
    );
}

fn list(
    cx: &mut TestAppContext,
) -> (
    Entity<StitchList>,
    Rc<RefCell<Vec<ListEvent>>>,
    &mut VisualTestContext,
) {
    let rows = vec![
        ListRow::placeholder("Pick a language"),
        ListRow::new("System default"),
        ListRow {
            detail: "92.0%".into(),
            ..ListRow::new("Deutsch")
        },
        ListRow::placeholder("More soon"),
        ListRow::new("Español"),
    ];
    let (view, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        StitchList::new(kit, rows, (300.0, 210.0), cx)
    });
    let seen = Rc::new(RefCell::new(vec![]));
    let s = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, ev: &ListEvent, _| {
            s.borrow_mut().push(ev.clone())
        })
        .detach();
    });
    cx.run_until_parked();
    (view, seen, cx)
}

#[gpui::test]
fn a_list_takes_the_keyboard_and_skips_hint_rows(cx: &mut TestAppContext) {
    let (view, seen, cx) = list(cx);
    view.update_in(cx, |l, window, cx| l.focus(window, cx));
    let focused = cx.update(|window, cx| view.focus_handle(cx).is_focused(window));
    assert!(focused);
    cx.simulate_keystrokes("down down down up end home enter");
    assert_eq!(
        *seen.borrow(),
        [
            ListEvent::CurrentChanged(1),
            ListEvent::CurrentChanged(2),
            ListEvent::CurrentChanged(4),
            ListEvent::CurrentChanged(2),
            ListEvent::CurrentChanged(4),
            ListEvent::CurrentChanged(1),
            ListEvent::Activated(1),
        ]
    );
}

#[gpui::test]
fn a_click_chooses_a_row_and_focuses_the_list(cx: &mut TestAppContext) {
    let (view, seen, cx) = list(cx);
    // Row 2 is 42 px rows down, inside the 1 px frame.
    let at = point(px(60.0), px(1.0 + 2.0 * 42.0 + 20.0));
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_click(at, Modifiers::none());
    assert_eq!(*seen.borrow(), [ListEvent::CurrentChanged(2)]);
    let focused = cx.update(|window, cx| view.focus_handle(cx).is_focused(window));
    assert!(focused);
    // A hint row ignores the click.
    let at = point(px(60.0), px(1.0 + 20.0));
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_click(at, Modifiers::none());
    assert_eq!(view.read_with(cx, |l, _| l.current()), Some(2));
}

#[gpui::test]
fn a_list_header_and_row_ends(cx: &mut TestAppContext) {
    use blockstitch_gpui::list::ListHeader;
    use blockstitch_gpui::progress::{Look, bar};
    use gpui::IntoElement;
    let drawn = Rc::new(RefCell::new(vec![]));
    let d = drawn.clone();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        let mut l = StitchList::new(
            kit.clone(),
            vec![
                ListRow::new("System default"),
                ListRow {
                    detail: "92.0%".into(),
                    ..ListRow::new("Deutsch")
                },
            ],
            (300.0, 300.0),
            cx,
        );
        l.header = Some(ListHeader {
            text: "Language".into(),
            detail: "Completeness".into(),
        });
        l.detail_width = Some(54.0);
        l.bold_current = true;
        l.row_end = Some(Rc::new(move |i, row: &ListRow, on| {
            d.borrow_mut().push((i, row.text.clone(), on));
            bar(&kit, 0.92, 68.0, Look::METER).into_any_element()
        }));
        l
    });
    cx.simulate_accessibility_activation();
    view.update_in(cx, |l, window, cx| l.focus(window, cx));
    cx.simulate_keystrokes("down");
    let t = crate::access::tree(cx);
    let list = crate::access::named(&t, "ListBox", "Language").expect("the header names it");
    assert_eq!(list["aria"]["description"], "Completeness");
    {
        let drawn = drawn.borrow();
        assert!(drawn.contains(&(1, "Deutsch".into(), false)), "{drawn:?}");
        assert!(
            drawn.contains(&(0, "System default".into(), true)),
            "{drawn:?}"
        );
    }
    // Rows sit under the header: the second row is below 42 + 1 + 42.
    let at = point(px(60.0), px(1.0 + 43.0 + 42.0 + 30.0));
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_click(at, Modifiers::none());
    assert_eq!(view.read_with(cx, |l, _| l.current()), Some(1));
}

#[gpui::test]
fn progress_looks_follow_the_theme(cx: &mut TestAppContext) {
    use blockstitch_gpui::progress::Look;
    assert_eq!((Look::FORM.height, Look::FORM.track), (8.0, "panelRaised"));
    assert_eq!((Look::METER.height, Look::METER.track), (4.0, "borderSoft"));
    let (bar, _cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        StitchProgress::new(kit, Some(0.5), 68.0).with_look(Look::METER)
    });
    let (size, look) = bar.read_with(_cx, |b, _| (b.size, b.look()));
    assert_eq!(size, (68.0, 4.0));
    assert_eq!(look, Look::METER);
}

struct Holder(Entity<StitchList>);

impl gpui::Render for Holder {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use gpui::{ParentElement, Styled};
        gpui::div()
            .w(px(300.0))
            .h(px(200.0))
            .flex()
            .flex_col()
            .child(self.0.clone())
    }
}

#[gpui::test]
fn a_filling_list_pages_by_the_rows_it_shows(cx: &mut TestAppContext) {
    let (holder, cx) = cx.add_window_view(|_, cx| {
        let kit = Rc::new(Kit::new(cx, true, None, vec![]));
        let rows = (0..12).map(|i| ListRow::new(format!("Row {i}"))).collect();
        let list = cx.new(|cx| {
            let mut l = StitchList::new(kit, rows, (0.0, 0.0), cx);
            l.fill = true;
            l
        });
        Holder(list)
    });
    let list = holder.read_with(cx, |h, _| h.0.clone());
    cx.run_until_parked();
    list.update_in(cx, |l, window, cx| l.focus(window, cx));
    // 198 px inside the frame hold four 42 px rows.
    cx.simulate_keystrokes("home pagedown");
    assert_eq!(list.read_with(cx, |l, _| l.current()), Some(4));
}
