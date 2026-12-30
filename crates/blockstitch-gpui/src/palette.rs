//! The block palette as a GPUI view: `PalettePanel` painted from the shared
//! panel layout, with its rail, chips, tiles, accordion, flyout, search and
//! scrolling, and blocks dragged out of it. The drag is only reported; the
//! host carries it onto the canvas, as hosts of the QML panel do.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use web_time::{Duration, Instant};

use blockstitch_view::controls::{Control, Field};
use blockstitch_view::drag::Board;
use blockstitch_view::layout::{Context as Layout, Node};
use blockstitch_view::paint::Painter;
use blockstitch_view::palette::{Config, Palette};
use blockstitch_view::palette_panel::{Panel, State, Target, Trash, View};
use blockstitch_view::popups::MenuItem;
use blockstitch_view::rows::Registry;
use blockstitch_view::scene::{Item, transform};
use blockstitch_view::scroll::{self, SmoothScroll};
use blockstitch_view::snap::StrandRef;
use blockstitch_view::tokens::BLOCK_TEXT;
use blockstitch_view::value_drag::{self, InstructionAt, Location, RowControl, pick_row_control};
use gpui::{
    AccessibleAction, Bounds, Context, CursorStyle, Div, Entity, EventEmitter, Focusable,
    MouseButton, Pixels, Point, Render, Role, ScrollEvent, Stateful, Subscription, Task, Window,
    canvas, div, point, prelude::*, px, quad, size,
};
use serde_json::Value;

use crate::RowPress;
use crate::access::AccessNode;
use crate::component::Button;
use crate::controls::{ControlEvent, Kit, StitchControl};
use crate::popups::{MenuEvent, Pointer, StitchMenu, surface};
use crate::scroll::{LINE_HEIGHT, glide, pan, scroll_pixels};

/// Pixels the pointer moves before a press becomes a drag (`BlockDragArea`).
const DRAG_THRESHOLD: f64 = 5.0;
/// How long the pointer rests on a rail entry before it switches (`hoverIntent`).
const HOVER_INTENT: Duration = Duration::from_millis(140);

/// What the panel tells its host, named after PalettePanel's signals.
#[derive(Debug, Clone)]
pub enum PaletteEvent {
    /// `dragStarted`: the spec, the laid-out entry, the window point and
    /// where in the entry it was picked up.
    DragStarted {
        spec: Value,
        node: Box<Node>,
        at: (f64, f64),
        offset: (f64, f64),
    },
    DragMoved((f64, f64)),
    DragEnded((f64, f64)),
    DragCanceled,
    /// A double click on an entry (`blockActivated`, `valueActivated`, ...).
    Activated(Value),
    /// The palette asks the host to record a standalone shortcut.
    KeyCaptureRequested,
    /// A section's button (`makeVariable`, `makeList`, `makeDict` or the
    /// host's), `makeBlock` or `browseBlocks`.
    Action(String),
    RenameVariableRequested(String),
    /// The host handles the value change after opting in through `Config`.
    SetVariableValueRequested(String),
    DeleteVariableRequested(String),
    /// A list or dict row's checkbox (`listEditorStateRequested`, ...).
    CollectionShown {
        noun: String,
        name: String,
        visible: bool,
    },
}

struct Pressed {
    at: (f64, f64),
    target: Target,
    /// The hit's corner, for an entry's pick-up offset.
    corner: (f64, f64),
    escape: Option<Subscription>,
}

const PALETTE_STRAND: &str = "palette";

struct EntryField {
    control: Entity<StitchControl>,
    _subscription: Subscription,
    rect: (f64, f64, f64, f64),
    target: DraftField,
    original: String,
}

#[derive(Clone)]
enum DraftField {
    Instruction {
        at: InstructionAt,
        key: String,
        index: Option<blockstitch_view::rows::PieceIndex>,
    },
    InstructionValue {
        instruction: Value,
        location: Location,
    },
    Operator {
        name: String,
        value: Value,
        path: Vec<usize>,
    },
}

// Hosts replace the config or edit it in place. Check the contents before reusing layout.
fn same_catalog(a: &Config, b: &Config) -> bool {
    a.variables == b.variables
        && a.lists == b.lists
        && a.dicts == b.dicts
        && a.block_definitions == b.block_definitions
        && a.instruction_types == b.instruction_types
        && a.list_instruction_types == b.list_instruction_types
        && a.dict_instruction_types == b.dict_instruction_types
        && a.sections_list_blocks == b.sections_list_blocks
        && a.dicts_enabled == b.dicts_enabled
        && a.block_library_enabled == b.block_library_enabled
        && a.extra_operators == b.extra_operators
        && a.extra_categories == b.extra_categories
        && a.app_categories == b.app_categories
        && a.sections.len() == b.sections.len()
        && a.sections.iter().zip(&b.sections).all(|(a, b)| {
            a.category == b.category
                && a.title == b.title
                && a.action == b.action
                && a.action_text == b.action_text
                && a.items == b.items
        })
        && a.wrap_entries == b.wrap_entries
        && a.entry_actions == b.entry_actions
        && a.search_actions == b.search_actions
        && a.search_presets == b.search_presets
        && a.custom_prefabs == b.custom_prefabs
        && a.prefabs == b.prefabs
        && a.operator_prefabs == b.operator_prefabs
}

/// A contiguous run of paint commands. Never split a nested clip.
struct Run {
    start: usize,
    top: f64,
    bottom: f64,
}

struct Layer {
    range: Range<usize>,
    runs: Vec<Run>,
    top: f64,
}

impl Layer {
    fn new(items: &[Item], clip: usize) -> Self {
        let Item::Clip { y: top, .. } = items[clip] else {
            unreachable!()
        };
        let mut runs = Vec::new();
        let mut start = clip + 1;
        let mut depth = 0;
        let mut low = f64::INFINITY;
        let mut high = f64::NEG_INFINITY;
        let mut end = start;
        for (i, item) in items.iter().enumerate().skip(start) {
            if depth == 0 && matches!(item, Item::Unclip) {
                break;
            }
            if depth == 0 {
                let (y, h) = match item {
                    Item::Rect { y, h, .. }
                    | Item::Image { y, h, .. }
                    | Item::Gradient { y, h, .. }
                    | Item::Icon { y, h, .. }
                    | Item::Canvas { y, h, .. }
                    | Item::Clip { y, h, .. } => (*y, *h),
                    Item::Text(t) => (t.y, t.h),
                    Item::Path {
                        y,
                        surface: Some(s),
                        ..
                    } => (*y, s.height + crate::silhouette::TAB),
                    Item::Path { y, svg, .. } => {
                        use crate::silhouette::Cmd;
                        let mut min = 0f64;
                        let mut max = 0f64;
                        for cmd in crate::silhouette::parse_svg(svg) {
                            let (a, b) = match cmd {
                                Cmd::Move(_, y) | Cmd::Line(_, y) => (y, y),
                                Cmd::Quad(_, cy, _, y) => (cy.min(y), cy.max(y)),
                                Cmd::Close => continue,
                            };
                            min = min.min(a);
                            max = max.max(b);
                        }
                        (y + min, max - min)
                    }
                    Item::Unclip => unreachable!(),
                };
                low = low.min(y);
                high = high.max(y + h);
            }
            match item {
                Item::Clip { .. } => depth += 1,
                Item::Unclip => depth -= 1,
                _ => {}
            }
            end = i + 1;
            if depth == 0 && end - start >= 32 {
                runs.push(Run {
                    start,
                    top: low,
                    bottom: high,
                });
                start = end;
                low = f64::INFINITY;
            }
        }
        if start < end {
            runs.push(Run {
                start,
                top: low,
                bottom: high,
            });
        }
        // Prefix maxima and suffix minima bound unsorted pieces within a row.
        let mut next = f64::INFINITY;
        for run in runs.iter_mut().rev() {
            next = next.min(run.top);
            run.top = next;
        }
        Self {
            range: clip + 1..end,
            runs,
            top,
        }
    }

    fn visible(&self, scroll: f64, bottom: f64) -> Range<usize> {
        // Leave room for strokes and text overhang.
        let top = self.top + scroll;
        let first = self.runs.partition_point(|r| r.bottom < top - 12.0);
        let end = self
            .runs
            .partition_point(|r| r.top <= scroll + bottom + 12.0);
        let at = |i: usize| self.runs.get(i).map_or(self.range.end, |r| r.start);
        at(first)..at(end.max(first))
    }
}

/// The shared painter lays out the catalog once at offset zero.
struct Catalog {
    state: State,
    panel: Panel,
    list_hit: Option<usize>,
    rail: Option<Layer>,
    list: Option<Layer>,
}

impl Catalog {
    fn new(state: State, panel: Panel) -> Self {
        let list_hit = panel
            .hits
            .iter()
            .position(|h| matches!(h.target, Target::List));
        let items = &panel.items;
        let rail = if panel.rail_height > 0.0 {
            items
                .iter()
                .position(|i| matches!(i, Item::Clip { .. }))
                .map(|i| Layer::new(items, i))
        } else {
            None
        };
        // ScrollView and Flickable clip to the same list viewport. Translate only their contents.
        let list = list_hit.and_then(|i| {
            let h = &panel.hits[i];
            let clip = Item::Clip {
                x: h.x,
                y: h.y,
                w: h.w,
                h: h.h,
            };
            items
                .windows(2)
                .position(|w| w[0] == clip && w[1] == clip)
                .map(|i| Layer::new(items, i + 1))
        });
        Self {
            panel,
            state,
            list_hit,
            rail,
            list,
        }
    }

    fn matches(&self, s: &State) -> bool {
        let a = &self.state;
        a.layout == s.layout
            && a.category == s.category
            && a.search == s.search
            && a.width == s.width
            && a.flyout_open == s.flyout_open
            && a.flyout_shown() == s.flyout_shown()
    }

    fn offset(&self, i: usize, s: &State) -> f64 {
        if matches!(self.panel.hits[i].target, Target::Rail(_)) {
            s.rail_scroll
        } else if self.list_hit.is_some_and(|list| i > list) {
            s.scroll
        } else {
            0.0
        }
    }

    // Rows depend on width. Height only moves the bottom of the viewport.
    fn list_viewport(&self, s: &State) -> f64 {
        self.list_hit
            .map_or(0., |i| (s.height - self.panel.hits[i].y).max(0.))
    }

    fn in_list(&self, s: &State, x: f64, y: f64) -> bool {
        self.list_hit.is_some_and(|i| {
            let hit = &self.panel.hits[i];
            (hit.x..hit.x + hit.w).contains(&x) && (hit.y..s.height).contains(&y)
        })
    }

    fn hit(&self, s: &State, (x, y): (f64, f64)) -> Option<usize> {
        let hits = &self.panel.hits;
        let fixed = if let Some(list) = self.list_hit {
            if self.in_list(s, x, y) {
                let rows = &hits[list + 1..];
                let y = y + s.scroll;
                let n = rows.partition_point(|h| h.y <= y);
                // Only the two tiles or the row and checkbox can share a line.
                let first = n.saturating_sub(2);
                return Some(
                    rows[first..n]
                        .iter()
                        .rposition(|h| h.contains(x, y))
                        .map_or(list, |i| list + 1 + first + i),
                );
            }
            &hits[..list]
        } else {
            &hits[..]
        };
        fixed
            .iter()
            .enumerate()
            .rev()
            .find(|(i, h)| h.contains(x, y + self.offset(*i, s)))
            .map(|(i, _)| i)
    }

    fn items(&self, s: &State, painter: &Painter) -> Vec<Item> {
        let panel = &self.panel;
        let mut out = Vec::new();
        let mut start = 0;
        let hovered = s.hover.and_then(|at| self.hit(s, at));
        for (layer, offset) in [(&self.rail, s.rail_scroll), (&self.list, s.scroll)] {
            let Some(layer) = layer else { continue };
            let fixed = out.len();
            out.extend_from_slice(&panel.items[start..layer.range.start]);
            if s.height != self.state.height {
                // Resize the panel, rail divider and viewport clips only.
                for item in &mut out[fixed..] {
                    match item {
                        Item::Rect { y: 0., h, .. } | Item::Clip { y: 0., h, .. }
                            if *h == self.state.height =>
                        {
                            *h = s.height
                        }
                        Item::Clip { y, h, .. } if *y == layer.top && *h == panel.list_viewport => {
                            *h = self.list_viewport(s);
                        }
                        _ => {}
                    }
                }
            }
            out.extend(transform(
                &panel.items[layer.visible(offset, s.height)],
                1.0,
                0.0,
                -offset,
            ));
            start = layer.range.end;
        }
        // The list clip is still open. Light only the visible copy of the row.
        if !s.dragging
            && s.trash == Trash::Off
            && let Some(hit) = hovered.map(|i| &panel.hits[i])
            && let Target::Entry { node, .. } = &hit.target
        {
            painter.highlight_entry(node, hit.x, hit.y - s.scroll, &mut out);
        }
        out.extend_from_slice(&panel.items[start..]);
        if s.trash == Trash::Off && !panel.search_items.is_empty() {
            let skipped = self.rail.as_ref().map_or(0, |rail| {
                rail.range.len() - rail.visible(s.rail_scroll, s.height).len()
            });
            out.drain(panel.search_items.start - skipped..panel.search_items.end - skipped);
        }
        // Hover changes the background of one control, never the row layout.
        if let Some(mut i) = hovered {
            if matches!(panel.hits[i].target, Target::Collection { check: true, .. }) {
                i -= 1;
            }
            let h = &panel.hits[i];
            let tone = match h.target {
                Target::Tile(_) | Target::Collection { .. } => "panelRaised",
                Target::Rail(_) | Target::Header(_) | Target::Back => "field",
                _ => return out,
            };
            for item in &mut out {
                if let Item::Rect {
                    x,
                    y,
                    w,
                    h: height,
                    color,
                    ..
                } = item
                    && (*x, *y, *w, *height) == (h.x, h.y - self.offset(i, s), h.w, h.h)
                    && (color == "#00000000" || matches!(h.target, Target::Tile(_)))
                {
                    *color = painter.c(tone);
                    break;
                }
            }
        }
        out
    }
}

/// The clipped entry and its option buttons, revealed on the first hover frame.
pub(crate) struct Preview {
    source: std::rc::Weak<Catalog>,
    row: usize,
    /// Outlined, as the row under it is while hovered.
    lit: bool,
    buttons: Vec<Button>,
    scale: Cell<f64>,
    items: Vec<Item>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    edge: f64,
    overflow_hint: bool,
    top: f64,
    panel: gpui::Hsla,
}

impl Preview {
    fn offset(&self) -> (f64, f64) {
        (self.x, self.y + self.height * (1. - self.scale.get()) / 2.)
    }

    // Keep a revealed option reachable across the resize strip. Only
    // the actual buttons take clicks away from the canvas.
    fn contains(&self, (x, y): (f64, f64)) -> bool {
        let scale = self.scale.get();
        let (left, top) = self.offset();
        !self.buttons.is_empty()
            && (left..left + self.width * scale).contains(&x)
            && (top.max(self.top)..top + self.height * scale).contains(&y)
    }

    pub(crate) fn hitboxes(
        &self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
    ) -> Vec<gpui::Hitbox> {
        let scale = ((f64::from(bounds.size.width) - self.x - 8.) / self.width).clamp(0., 1.);
        self.scale.set(scale);
        let (x, y) = self.offset();
        let mut buttons = Vec::new();
        for b in &self.buttons {
            let (left, top, w, h) = b.transform(scale, x, y).rect;
            if (scale == 1. && left + w <= self.edge) || top + h <= self.top || scale == 0. {
                continue;
            }
            let rect = Bounds::from_corners(
                bounds.origin + point(px(left as f32), px(top.max(self.top) as f32)),
                bounds.origin + point(px((left + w) as f32), px((top + h) as f32)),
            );
            buttons.push(window.insert_hitbox(rect, gpui::HitboxBehavior::BlockMouse));
        }
        buttons
    }

    pub(crate) fn paint(
        &self,
        button: Option<Button>,
        kit: &Kit,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) {
        let available = f64::from(bounds.size.width) - self.x - 8.;
        if available <= 0. {
            return;
        }
        let scale = self.scale.get();
        let top = bounds.top() + px(self.top as f32);
        let edge = bounds.left() + px(self.edge as f32);
        let mut origin = bounds.origin + point(px(self.x as f32), px(self.y as f32));
        // Normally paint only the missing end, keeping the original pixels
        // (including the text and outline) untouched on the palette side.
        // Include the overflow hint in the region replaced by the preview.
        let mut left = if self.overflow_hint {
            edge - px(21.)
        } else {
            edge
        };
        let scaled;
        let items = if scale < 1. {
            // A very long entry can exceed the whole editor on a narrow window.
            // Replace its row in place instead of cutting it off a second time.
            left = origin.x - px(2.);
            origin.y += px((self.height * (1. - scale) / 2.) as f32);
            scaled = transform(&self.items, scale, 0., 0.);
            &scaled
        } else {
            &self.items
        };
        if left >= bounds.right() || top >= bounds.bottom() {
            return;
        }
        let clip = Bounds::from_corners(point(left, top), bounds.bottom_right());
        window.with_content_mask(Some(gpui::ContentMask { bounds: clip }), |window| {
            if scale < 1. {
                let y = bounds.top() + px(self.y as f32);
                let cover = Bounds::from_corners(
                    point(left, y - px(2.)),
                    point(
                        edge - px(1.),
                        y + px((self.height + crate::silhouette::TAB + 1.) as f32),
                    ),
                );
                window.paint_quad(gpui::fill(cover, self.panel));
            }
            if let Some(b) = button {
                let mut active = items.clone();
                let (x, y) = self.offset();
                b.transform(1., -x, -y).highlight(&mut active, kit);
                crate::paint_list(&active, origin, window, cx);
            } else {
                crate::paint_list(items, origin, window, cx);
            }
        });
    }
}

struct OptionHit {
    row: usize,
    source: (f64, f64),
    button: Button,
    target: blockstitch_view::tips::TipTarget,
}

pub struct StitchPalette {
    pub(crate) component: Option<Button>,
    /// The "+" the open menu came from, lit until it closes.
    open_button: Option<Button>,
    option_press: Option<RowPress<OptionHit>>,
    tip: crate::tooltip::Tip,
    tooltip_provider: Option<crate::canvas::TooltipProvider>,
    pub(crate) preview: Option<Rc<Preview>>,
    kit: Rc<Kit>,
    registry: Rc<Registry>,
    pub config: Config,
    snapshot: Option<Config>,
    catalog: Option<Rc<Catalog>>,
    unfiltered: Option<Rc<Catalog>>,
    closed_rail: Option<Rc<Catalog>>,
    _activation: Subscription,
    drafts: HashMap<String, Value>,
    custom_drafts: HashMap<String, Value>,
    operator_drafts: HashMap<String, Value>,
    search_drafts: HashMap<String, Value>,
    entry_menu: Option<(Entity<StitchMenu>, Subscription)>,
    entry_field: Option<EntryField>,
    key_press: Option<RowPress<blockstitch_view::value_drag::Location>>,
    pub state: State,
    search: Entity<StitchControl>,
    pending_query: Option<(String, Task<()>)>,
    clear_pressed: bool,
    scroll: SmoothScroll,
    view: scroll::View,
    last_frame: Option<Instant>,
    pressed: Option<Pressed>,
    right_press: Option<String>,
    /// The rail entry waiting out its hover intent.
    pending: Option<String>,
    _intent: Option<Task<()>>,
    window_origin: Rc<Cell<Point<Pixels>>>,
    _search: Subscription,
}

impl EventEmitter<PaletteEvent> for StitchPalette {}

impl StitchPalette {
    pub fn new(
        kit: Rc<Kit>,
        registry: Rc<Registry>,
        config: Config,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = Control::Field(Field {
            placeholder_text: "Search blocks".into(),
            enabled: true,
            right_padding: Some(30.0),
            ..Default::default()
        });
        let search = cx.new(|cx| StitchControl::new(field, kit.clone(), window, cx));
        let sub = cx.subscribe(
            &search,
            |this: &mut Self, _, ev: &ControlEvent, cx| match ev {
                ControlEvent::Edited(text) => this.queue_search(text, cx),
                ControlEvent::Accepted if this.registry.quick_add => this.accept_search(cx),
                _ => {}
            },
        );
        StitchPalette {
            kit,
            registry,
            config,
            snapshot: None,
            preview: None,
            component: None,
            open_button: None,
            option_press: None,
            tip: Default::default(),
            tooltip_provider: None,
            catalog: None,
            unfiltered: None,
            closed_rail: None,
            _activation: cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.cancel_drag(cx);
                    this.clear_hover(cx);
                }
            }),
            drafts: HashMap::new(),
            custom_drafts: HashMap::new(),
            operator_drafts: HashMap::new(),
            search_drafts: HashMap::new(),
            entry_menu: None,
            entry_field: None,
            key_press: None,
            state: State::default(),
            search,
            pending_query: None,
            clear_pressed: false,
            scroll: SmoothScroll::default(),
            view: scroll::View::default(),
            last_frame: None,
            pressed: None,
            right_press: None,
            pending: None,
            _intent: None,
            window_origin: Rc::new(Cell::new(Point::default())),
            _search: sub,
        }
    }

    /// `layout`: clears the search, closes the flyout and picks its category.
    pub fn set_layout(&mut self, layout: &str, cx: &mut Context<Self>) {
        self.reset_scroll();
        self.hover_rail(None, cx);
        self.state.layout = layout.into();
        self.state.flyout_open = false;
        self.set_search("", cx);
        let category = if layout == "accordion" {
            self.config.accordion_category.clone()
        } else {
            "all".into()
        };
        self.set_category(&category, cx);
        cx.notify();
    }

    pub fn set_search(&mut self, text: &str, cx: &mut Context<Self>) {
        self.pending_query = None;
        self.search_changed(text, cx);
        self.search.update(cx, |s, cx| s.set_text(text, cx));
    }

    // Keep typing live in the field. Coalesce bursts on large catalogs without
    // postponing results indefinitely when keys keep arriving.
    fn queue_search(&mut self, text: &str, cx: &mut Context<Self>) {
        self.hover_rail(None, cx);
        if text.is_empty()
            || !self
                .unfiltered
                .as_ref()
                .is_some_and(|c| c.panel.hits.len() >= 256)
        {
            self.pending_query = None;
            self.search_changed(text, cx);
        } else if let Some((query, _)) = &mut self.pending_query {
            text.clone_into(query);
        } else {
            let task = cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(24))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if let Some((query, _)) = this.pending_query.take() {
                        this.search_changed(&query, cx);
                    }
                });
            });
            self.pending_query = Some((text.to_owned(), task));
        }
    }

    fn accept_search(&mut self, cx: &mut Context<Self>) {
        // A fast Enter can arrive before the last keystroke's debounce.
        if let Some((query, _)) = self.pending_query.take() {
            self.search_changed(&query, cx);
        }
        if self.state.search.trim().is_empty() {
            return;
        }
        let catalog = self.catalog();
        let first = catalog
            .panel
            .hits
            .iter()
            .filter(|h| {
                matches!(
                    h.target,
                    Target::Entry { .. } | Target::Action(_) | Target::MakeBlock
                )
            })
            .min_by(|a, b| a.y.total_cmp(&b.y));
        let Some(hit) = first else { return };
        let event = match &hit.target {
            Target::Entry { spec, .. } => PaletteEvent::Activated(spec.clone()),
            Target::Action(action) => PaletteEvent::Action(action.clone()),
            Target::MakeBlock => PaletteEvent::Action("makeBlock".into()),
            _ => return,
        };
        self.set_search("", cx);
        cx.emit(event);
    }

    fn search_changed(&mut self, text: &str, cx: &mut Context<Self>) {
        self.finish_entry_field(cx);
        if self.state.search != text {
            self.tip.clear(cx);
            self.hover_option(None, cx);
            self.hover_rail(None, cx);
            self.reset_scroll();
            self.state.search = text.into();
            cx.notify();
        }
    }

    fn reset_scroll(&mut self) {
        self.scroll.stop();
        self.last_frame = None;
        self.view.content_y = 0.0;
        self.state.scroll = 0.0;
    }

    /// Back at the top whenever the category changes.
    pub fn set_category(&mut self, category: &str, cx: &mut Context<Self>) {
        if self.state.category != category {
            self.tip.clear(cx);
            self.hover_option(None, cx);
            self.finish_entry_field(cx);
            self.state.category = category.into();
            self.reset_scroll();
            cx.notify();
        }
    }

    pub fn set_trash(&mut self, trash: Trash, cx: &mut Context<Self>) {
        if self.state.trash == trash {
            return;
        }
        self.finish_entry_field(cx);
        self.clear_hover(cx);
        self.state.trash = trash;
        cx.notify();
    }

    pub fn open_menu(&self) -> Option<Entity<StitchMenu>> {
        self.entry_menu.as_ref().map(|(menu, _)| menu.clone())
    }

    pub(crate) fn contains_window_point(&self, point: Point<Pixels>) -> bool {
        let local = point - self.window_origin.get();
        (0.0..self.state.width).contains(&f64::from(local.x))
            && (0.0..self.state.height).contains(&f64::from(local.y))
    }

    /// `flyoutShown`: the flyout's list is showing.
    pub fn flyout_shown(&self) -> bool {
        self.state.flyout_shown()
    }

    /// The width a host gives the panel, as Blockwork does: a closed flyout
    /// is as wide as its rail.
    pub fn wanted_width(&self, width: f64) -> f64 {
        if self.state.layout == "flyout" && !self.flyout_shown() {
            self.with_view(&self.config, |view| view.rail_width("flyout"))
        } else {
            width
        }
    }

    pub fn panel(&self) -> Panel {
        self.paint_panel(&self.state)
    }

    /// The visible catalog paint commands, before the search and trash overlays.
    pub fn visible_items(&self) -> Vec<Item> {
        self.displayed_catalog().map_or_else(Vec::new, |catalog| {
            catalog.items(&self.state, &self.kit.painter())
        })
    }

    /// Rebuild completion menus when project names change without a config edit.
    pub fn invalidate_catalog(&mut self) {
        self.catalog = None;
        self.unfiltered = None;
        self.closed_rail = None;
    }

    // Closing a flyout during a drag must keep both the results and the full list.
    fn displayed_catalog(&self) -> Option<&Rc<Catalog>> {
        if self.state.layout == "flyout" && !self.flyout_shown() {
            self.closed_rail.as_ref()
        } else {
            self.catalog.as_ref()
        }
    }

    fn catalog(&mut self) -> Rc<Catalog> {
        if !self
            .snapshot
            .as_ref()
            .is_some_and(|config| same_catalog(config, &self.config))
        {
            self.invalidate_catalog();
            if let Some(previous) = &self.snapshot {
                self.custom_drafts.retain(|id, _| {
                    let matches = |def: &&Value| def["id"].as_str() == Some(id.as_str());
                    self.config
                        .block_definitions
                        .iter()
                        .find(matches)
                        .is_some_and(|current| {
                            previous.block_definitions.iter().find(matches) == Some(current)
                        })
                });
            }
            self.snapshot = Some(self.config.clone());
        }
        if let Some(catalog) = self.displayed_catalog()
            && catalog.matches(&self.state)
        {
            return catalog.clone();
        }
        if let Some(catalog) = &self.unfiltered
            && catalog.matches(&self.state)
        {
            self.catalog = Some(catalog.clone());
            return catalog.clone();
        }
        let mut state = self.state.clone();
        state.scroll = 0.0;
        state.rail_scroll = 0.0;
        state.hover = None;
        state.trash = Trash::Off;
        let panel = self.paint_panel(&state);
        let catalog = Rc::new(Catalog::new(state, panel));
        if self.state.layout == "flyout" && !self.flyout_shown() {
            self.closed_rail = Some(catalog.clone());
        } else {
            if self.state.search.is_empty() && catalog.list_hit.is_some() {
                self.unfiltered = Some(catalog.clone());
            }
            self.catalog = Some(catalog.clone());
        }
        catalog
    }

    fn paint_panel(&self, state: &State) -> Panel {
        let paint = |view: &View| view.paint_available(state).unwrap_or_default();
        if state.layout == "flyout" && !state.flyout_shown() {
            // A closed flyout only needs category labels, even during a drag.
            let rail = Config {
                app_categories: self.config.app_categories.clone(),
                block_library_enabled: self.config.block_library_enabled,
                ..Default::default()
            };
            return self.with_view(&rail, paint);
        }
        let mut config = Cow::Borrowed(&self.config);
        if !self.drafts.is_empty() {
            config.to_mut().prefabs.extend(self.drafts.clone());
        }
        if !self.custom_drafts.is_empty() {
            config
                .to_mut()
                .custom_prefabs
                .extend(self.custom_drafts.clone());
        }
        if !self.operator_drafts.is_empty() {
            config
                .to_mut()
                .operator_prefabs
                .extend(self.operator_drafts.clone());
        }
        // A goal such as "move left" may need different defaults from
        // "move up". Keep edits to each phrase out of the regular palette.
        if let Some((phrase, preset)) = self.search_preset(&state.search) {
            let draft = self.search_drafts.get(phrase).unwrap_or(preset);
            let (name, base, output) = if let Some(ty) = preset["type"].as_str() {
                (ty, &self.config.prefabs, &mut config.to_mut().prefabs)
            } else if let Some(op) = preset["op"].as_str() {
                (
                    op,
                    &self.config.operator_prefabs,
                    &mut config.to_mut().operator_prefabs,
                )
            } else {
                return self.with_view(&config, paint);
            };
            if let (Some(template), Some(changes)) =
                (base.get(name).and_then(Value::as_object), draft.as_object())
            {
                let mut fields = template.clone();
                fields.extend(changes.clone());
                output.insert(name.to_string(), Value::Object(fields));
            }
        }
        self.with_view(&config, paint)
    }

    fn search_preset(&self, text: &str) -> Option<(&String, &Value)> {
        if self.config.search_presets.is_empty() || text.is_empty() {
            return None;
        }
        let query = text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        self.config.search_presets.get_key_value(&query)
    }

    fn save_operator_draft(&mut self, name: String, draft: Value) {
        if let Some((phrase, preset)) = self.search_preset(&self.state.search)
            && preset["op"] == name
        {
            self.search_drafts.insert(phrase.clone(), draft);
        } else {
            self.operator_drafts.insert(name, draft);
        }
    }

    // The shared trash overlay is independent of the catalog behind it.
    fn trash_overlay(
        &self,
        items: &mut Vec<Item>,
    ) -> Option<blockstitch_view::palette_panel::Dashed> {
        if self.state.trash == Trash::Off {
            return None;
        }
        let mut overlay = self.paint_panel(&State {
            layout: "flyout".into(),
            width: self.state.width,
            height: self.state.height,
            trash: self.state.trash,
            ..State::default()
        });
        let dashed = overlay.dashed?;
        // The full-panel wash immediately precedes the dashed outline.
        items.extend(overlay.items.drain(dashed.after - 1..));
        Some(dashed)
    }

    fn with_view<T>(&self, config: &Config, f: impl FnOnce(&View) -> T) -> T {
        let lists = names(&config.lists);
        let dicts = names(&config.dicts);
        let cx = self.layout(&lists, &dicts);
        let painter = Painter {
            registry: Some(&self.registry),
            ..self.kit.painter()
        };
        let palette = Palette {
            config,
            registry: &self.registry,
        };
        let view = View {
            palette: &palette,
            cx: &cx,
            painter: &painter,
        };
        f(&view)
    }

    fn layout<'a>(&'a self, lists: &'a [String], dicts: &'a [String]) -> Layout<'a> {
        Layout {
            registry: &self.registry,
            measure: &self.kit.measure,
            variables: &self.config.variables,
            lists,
            dicts,
            definitions: &self.config.block_definitions,
            origin: Default::default(),
            look: None,
            trail: Default::default(),
        }
    }

    fn variable_at(&mut self, at: (f64, f64)) -> Option<String> {
        let catalog = self.catalog();
        let Target::Entry {
            spec,
            operator: None,
            ..
        } = &catalog.panel.hits[catalog.hit(&self.state, at)?].target
        else {
            return None;
        };
        let value = &spec["value"];
        if spec["kind"] != "value" || value["kind"] != "Var" {
            return None;
        }
        value["name"].as_str().map(str::to_owned)
    }

    fn open_variable_menu(
        &mut self,
        name: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut actions = Vec::new();
        if self.config.offer_set_variable_value {
            actions.push((
                "Set value",
                "pencil",
                false,
                PaletteEvent::SetVariableValueRequested(name.clone()),
            ));
        }
        actions.extend([
            (
                "Rename variable",
                "equal",
                false,
                PaletteEvent::RenameVariableRequested(name.clone()),
            ),
            (
                "Delete variable",
                "trash",
                true,
                PaletteEvent::DeleteVariableRequested(name),
            ),
        ]);
        let items = actions
            .iter()
            .map(|(text, icon, danger, _)| MenuItem {
                text: (*text).into(),
                icon_name: (*icon).into(),
                danger: *danger,
                enabled: true,
                ..Default::default()
            })
            .collect();
        let kit = self.kit.clone();
        let entity = cx.new(|cx| StitchMenu::new(kit, items, at, window, cx));
        let sub = cx.subscribe(&entity, move |this, _, event: &MenuEvent, cx| match event {
            MenuEvent::Triggered(index) => {
                let (_, _, _, action) = &actions[*index];
                if this.config.offer_set_variable_value
                    || !matches!(action, PaletteEvent::SetVariableValueRequested(_))
                {
                    cx.emit(action.clone());
                }
            }
            MenuEvent::Closed => {
                this.entry_menu = None;
                cx.notify();
            }
        });
        self.entry_menu = Some((entity, sub));
        cx.notify();
    }

    fn press_entry_control(
        &mut self,
        hit: &blockstitch_view::palette_panel::Hit,
        at: (f64, f64),
        count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Target::Entry {
            spec,
            node,
            operator,
        } = &hit.target
        else {
            return false;
        };
        let instruction = spec.get("instruction");
        if instruction.is_none() && operator.is_none() {
            return false;
        }
        let lists = names(&self.config.lists);
        let dicts = names(&self.config.dicts);
        let layout = self.layout(&lists, &dicts);
        let floating = if operator.is_some() {
            let Ok(mut floating) = layout.floating(PALETTE_STRAND, &spec["value"], 0.0, 0.0) else {
                return false;
            };
            // Use the preview's wrapped coordinates with the floating
            // value's original slot address.
            if self.config.wrap_entries
                && let Some(chip) = floating.children.first_mut()
            {
                chip.children.clone_from(&node.children);
                chip.w = node.w;
                chip.h = node.h;
                floating.w = node.w;
                floating.h = node.h;
            }
            Some(floating)
        } else {
            None
        };
        let strand = instruction.map(|instruction| StrandRef {
            id: PALETTE_STRAND,
            x: 0.0,
            y: 0.0,
            blocks: std::slice::from_ref(instruction),
        });
        let board = Board {
            strands: strand.as_slice(),
            nodes: std::slice::from_ref(floating.as_ref().unwrap_or(node.as_ref())),
            origin: (0.0, 0.0),
        };
        let (x, y) = (at.0 - hit.x, at.1 - hit.y);
        let value_draft = |location: Location| match operator {
            Some(name) => Some(DraftField::Operator {
                name: name.clone(),
                value: spec["value"].clone(),
                path: location.path().to_vec(),
            }),
            None => Some(DraftField::InstructionValue {
                instruction: instruction?.clone(),
                location,
            }),
        };
        if let Some(leaf) = value_drag::pick_leaf(&layout, &board, x, y)
            && !leaf.multiline
            && let Some(target) = value_draft(leaf.location)
        {
            self.begin_entry_field(
                (hit.x + leaf.x, hit.y + leaf.y, leaf.w, leaf.h),
                at,
                count,
                target,
                leaf.text,
                String::new(),
                window,
                cx,
            );
            return true;
        }
        let Some(control) = pick_row_control(&layout, &board, x, y) else {
            return false;
        };
        if let RowControl::Action { action, .. } = &control.target
            && self.config.entry_actions.contains(action)
        {
            self.tip.clear(cx);
            self.hover_option(None, cx);
            self.invalidate_catalog();
            cx.emit(PaletteEvent::Action(action.clone()));
            cx.notify();
            return true;
        }
        if let RowControl::KeyCapture(location) = control.target {
            self.key_press = Some(RowPress::new(at, location));
            return true;
        }
        if let RowControl::TextField {
            at: address,
            key,
            index,
            text,
            placeholder,
        } = control.target
        {
            let x = hit.x + control.x;
            let y = hit.y + control.y;
            let w = control.width;
            let h = control.bottom - control.y;
            self.begin_entry_field(
                (x, y, w, h),
                at,
                count,
                DraftField::Instruction {
                    at: address,
                    key,
                    index,
                },
                text,
                placeholder,
                window,
                cx,
            );
            return true;
        }
        if let RowControl::RemoveComponent { mut at, component } = control.target {
            component.set(&mut at.instruction, false);
            self.tip.clear(cx);
            self.hover_option(None, cx);
            self.invalidate_catalog();
            self.save_draft(at.instruction);
            cx.notify();
            return true;
        }
        let draft = match &control.target {
            RowControl::Value(location) | RowControl::Condition { location, .. } => {
                value_draft(location.clone())
            }
            _ => None,
        };
        if control.choices.is_empty() {
            return draft.is_some();
        }
        if draft.is_none()
            && !matches!(
                &control.target,
                RowControl::Components { .. } | RowControl::Instruction { .. }
            )
        {
            return false;
        }
        let items = crate::component::choices(&control);
        let (x, y) = if matches!(control.target, RowControl::Components { .. }) {
            if let Some(p) = &self.preview {
                let (x, y) = p.offset();
                (
                    x + control.x * p.scale.get(),
                    y + control.bottom * p.scale.get() + 2.,
                )
            } else {
                (hit.x + control.x, hit.y + control.bottom + 2.)
            }
        } else {
            (hit.x + control.x, hit.y + control.bottom)
        };
        let pos = self.window_origin.get() + point(px(x as f32), px(y as f32));
        self.open_button = self
            .component
            .filter(|_| matches!(control.target, RowControl::Components { .. }));
        self.clear_hover(cx);
        let kit = self.kit.clone();
        let guided = self.registry.suggestions.is_some();
        let trigger = crate::popups::Trigger::from_control(&control, 1.);
        let entity =
            cx.new(|cx| StitchMenu::for_choices(kit, items, pos, guided, trigger, window, cx));
        let sub = cx.subscribe(&entity, move |this, _, event: &MenuEvent, cx| {
            match event {
                MenuEvent::Triggered(selected) => {
                    if let Some(draft) = &draft {
                        if let RowControl::Condition { expressions, .. } = &control.target {
                            this.choose_condition(draft.clone(), expressions[*selected].clone());
                        } else {
                            this.apply_draft(draft.clone(), &control.choices[*selected].value);
                        }
                        cx.notify();
                        return;
                    }
                    let changed = match &control.target {
                        RowControl::Components { at, options } => {
                            let mut at = at.clone();
                            options[*selected].set(&mut at.instruction, true);
                            at
                        }
                        RowControl::Instruction { at, key, index } => {
                            let mut at = at.clone();
                            at.set_text(
                                key,
                                index.as_ref(),
                                control.choices[*selected].value.clone(),
                            );
                            at
                        }
                        _ => return,
                    };
                    this.invalidate_catalog();
                    this.save_draft(changed.instruction);
                }
                MenuEvent::Closed => {
                    this.entry_menu = None;
                    this.open_button = None;
                }
            }
            cx.notify();
        });
        self.entry_menu = Some((entity, sub));
        cx.notify();
        true
    }

    fn begin_entry_field(
        &mut self,
        rect: (f64, f64, f64, f64),
        at: (f64, f64),
        count: usize,
        target: DraftField,
        text: String,
        placeholder: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (x, y, w, h) = rect;
        let field = Control::Field(Field {
            text: text.clone(),
            placeholder_text: placeholder,
            enabled: true,
            font_size: Some(BLOCK_TEXT),
            left_padding: Some(7.0),
            right_padding: Some(7.0),
            ..Default::default()
        });
        let editor = cx.new(|cx| StitchControl::new(field, self.kit.clone(), window, cx));
        editor.update(cx, |editor, cx| {
            editor.size = Some((w, h));
            editor.press_inline((at.0 - x, at.1 - y), count, window, cx);
        });
        let sub = cx.subscribe(&editor, |this, _, event: &ControlEvent, cx| {
            if matches!(
                event,
                ControlEvent::Accepted | ControlEvent::EditingFinished
            ) {
                this.finish_entry_field(cx);
            }
        });
        self.entry_field = Some(EntryField {
            control: editor,
            _subscription: sub,
            rect,
            target,
            original: text,
        });
        cx.notify();
    }

    fn finish_entry_field(&mut self, cx: &mut Context<Self>) {
        let Some(field) = self.entry_field.take() else {
            return;
        };
        let text = field.control.update(cx, |editor, _| editor.finish_inline());
        if text != field.original {
            self.apply_draft(field.target, &text);
        }
        cx.notify();
    }

    fn save_draft(&mut self, instruction: Value) {
        let Some(kind) = instruction["type"].as_str() else {
            return;
        };
        if let Some((phrase, preset)) = self.search_preset(&self.state.search)
            && preset["type"] == kind
        {
            self.search_drafts.insert(phrase.clone(), instruction);
        } else if matches!(kind, "CallBlock" | "BranchCallBlock")
            && let Some(id) = instruction["block_id"].as_str()
        {
            self.custom_drafts.insert(id.into(), instruction);
        } else {
            self.drafts.insert(kind.into(), instruction);
        }
    }

    fn choose_condition(&mut self, target: DraftField, value: Value) {
        use blockstitch_view::palette_drag::{PaletteEdit, apply};
        self.invalidate_catalog();
        match target {
            DraftField::InstructionValue {
                instruction,
                location,
            } => {
                let mut strands =
                    vec![serde_json::json!({"id":PALETTE_STRAND,"instructions":[instruction]})];
                let lists = names(&self.config.lists);
                let dicts = names(&self.config.dicts);
                if apply(
                    &self.layout(&lists, &dicts),
                    &mut strands,
                    &mut vec![],
                    &PaletteEdit::PutValue { location, value },
                    String::new,
                ) {
                    self.save_draft(strands[0]["instructions"][0].take());
                }
            }
            DraftField::Operator {
                name,
                value: mut draft,
                path,
            } => {
                if value_drag::fill_condition(&mut draft, &path, value) {
                    self.save_operator_draft(name, draft);
                }
            }
            DraftField::Instruction { .. } => {}
        }
    }

    fn apply_draft(&mut self, target: DraftField, text: &str) {
        self.invalidate_catalog();
        match target {
            DraftField::Instruction { mut at, key, index } => {
                at.set_text(&key, index.as_ref(), text.to_owned());
                self.save_draft(at.instruction);
            }
            DraftField::InstructionValue {
                instruction,
                location,
            } => {
                let mut strand =
                    [serde_json::json!({"id": PALETTE_STRAND, "instructions": [instruction]})];
                let lists = names(&self.config.lists);
                let dicts = names(&self.config.dicts);
                if value_drag::edit_field_text(
                    &self.layout(&lists, &dicts),
                    &mut strand,
                    &location,
                    text,
                ) {
                    let instruction = strand[0]["instructions"][0].take();
                    self.save_draft(instruction);
                }
            }
            DraftField::Operator {
                name,
                mut value,
                path,
            } => {
                if value_drag::edit_argument_text(&mut value, &path, text) {
                    self.save_operator_draft(name, value);
                }
            }
        }
    }

    fn rail_activated(&mut self, id: &str, cx: &mut Context<Self>) {
        let searching = !self.state.search.trim().is_empty();
        if self.state.layout == "flyout" {
            let target = if id == "search" { "all" } else { id };
            if self.state.flyout_open && self.state.category == target && !searching {
                self.state.flyout_open = false;
                cx.notify();
                return;
            }
            self.set_search("", cx);
            self.set_category(target, cx);
            self.state.flyout_open = true;
            cx.notify();
        } else {
            self.set_search("", cx);
            self.set_category(id, cx);
        }
    }

    fn tapped(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        match target {
            Target::Rail(id) => {
                self.rail_activated(&id, cx);
                if id == "search" && self.state.flyout_open {
                    let focus = self.search.read(cx).focus_handle(cx);
                    window.focus(&focus, cx);
                }
            }
            Target::Chip(id) => {
                self.set_search("", cx);
                self.set_category(&id, cx);
            }
            Target::Tile(id) => self.set_category(&id, cx),
            Target::Back => self.set_category("all", cx),
            Target::Header(id) => {
                let next = if self.state.category == id {
                    "all"
                } else {
                    &id
                };
                self.set_category(next, cx);
            }
            Target::ClearSearch => self.set_search("", cx),
            Target::Action(a) => cx.emit(PaletteEvent::Action(a)),
            Target::MakeBlock => cx.emit(PaletteEvent::Action("makeBlock".into())),
            Target::Browse => cx.emit(PaletteEvent::Action("browseBlocks".into())),
            Target::Collection {
                noun,
                name,
                check: true,
                checked,
            } => cx.emit(PaletteEvent::CollectionShown {
                noun,
                name,
                visible: !checked,
            }),
            _ => {}
        }
    }

    /// Hosts may use the same translations for the palette and the canvas.
    pub fn set_tooltip_provider(&mut self, provider: Option<crate::canvas::TooltipProvider>) {
        self.tooltip_provider = provider;
    }

    pub fn shown_tooltip(&self) -> Option<&str> {
        self.tip.shown()
    }

    fn option_at(&self, at: (f64, f64), inside: bool) -> Option<OptionHit> {
        let catalog = self.displayed_catalog()?;
        let (row, source, scale) = if let Some(p) = self.preview.as_ref().filter(|p| p.contains(at))
        {
            let scale = p.scale.get();
            let (x, y) = p.offset();
            (
                p.row,
                (p.x + (at.0 - x) / scale, p.y + (at.1 - y) / scale),
                scale,
            )
        } else if inside {
            (catalog.hit(&self.state, at)?, at, 1.)
        } else {
            return None;
        };
        let hit = catalog.panel.hits.get(row)?;
        let Target::Entry { node, spec, .. } = &hit.target else {
            return None;
        };
        if spec.get("instruction").is_none() {
            return None;
        }
        let y = hit.y - self.state.scroll;
        let tip = blockstitch_view::tips::tip_hit(&[node], source.0 - hit.x, source.1 - y)?;
        let button = Button::from_hit(&tip)
            .filter(|b| b.is_component())?
            .transform(scale, hit.x, y + hit.h * (1. - scale) / 2.);
        Some(OptionHit {
            row,
            source,
            button,
            target: tip.target,
        })
    }

    fn entry_help(&self, at: (f64, f64)) -> Option<(String, Point<Pixels>, std::time::Duration)> {
        let catalog = self.displayed_catalog()?;
        let hit = catalog.panel.hits.get(catalog.hit(&self.state, at)?)?;
        let Target::Entry { spec, operator, .. } = &hit.target else {
            return None;
        };
        let name = operator
            .as_deref()
            .or_else(|| spec["instruction"]["type"].as_str())?;
        let text = self.registry.help.get(name)?;
        let anchor = self.window_origin.get()
            + point(px(at.0 as f32), px((hit.y - self.state.scroll) as f32));
        let text = if self.registry.quick_add {
            format!("{text}\nDrag to place or double-click to add.")
        } else {
            text.clone()
        };
        Some((text, anchor, crate::tooltip::TOOLTIP_DELAY))
    }

    fn hover_option(&mut self, hit: Option<&OptionHit>, cx: &mut Context<Self>) {
        let button = hit.map(|h| h.button);
        if button == self.component {
            if button.is_none() && self.state.hover.is_none() {
                self.tip.clear(cx);
            }
            return;
        }
        self.component = button;
        self.tip.clear(cx);
        if let Some(hit) = hit {
            let english = hit.target.default_text(None);
            let text = match &self.tooltip_provider {
                Some(provider) => provider(&hit.target, english.as_deref()),
                None => english,
            };
            let anchor = hit.button.anchor(self.window_origin.get());
            self.tip.hover(
                text.map(|t| (t, anchor, hit.target.delay())),
                |p: &mut Self| &mut p.tip,
                cx,
            );
        }
        cx.notify();
    }

    fn preview_target(&self, catalog: &Catalog) -> Option<usize> {
        if self.state.dragging
            || self.state.trash != Trash::Off
            || self.scroll.running()
            || self.pressed.is_some()
            || self.entry_menu.is_some()
            || self.entry_field.is_some()
            || self.pending_query.is_some()
        {
            return None;
        }
        let i = catalog.hit(&self.state, self.state.hover?)?;
        let hit = &catalog.panel.hits[i];
        (matches!(hit.target, Target::Entry { .. }) && hit.x + hit.w > self.state.width)
            .then_some(i)
    }

    /// The option button to light.
    pub(crate) fn lit_button(&self) -> Option<Button> {
        self.open_button.or(self.component)
    }

    /// Whether an entry's "+" or "×" is lit.
    pub fn option_lit(&self) -> bool {
        self.lit_button().is_some()
    }

    fn update_preview(&mut self, catalog: &Rc<Catalog>) {
        // The row whose menu is open stays in full, at rest like its panel row.
        let lit = self.entry_menu.is_none();
        let target = if lit {
            self.preview_target(catalog)
        } else {
            self.preview
                .as_ref()
                .filter(|p| p.source.ptr_eq(&Rc::downgrade(catalog)))
                .map(|p| p.row)
        };
        let Some(i) = target else {
            self.preview = None;
            return;
        };
        let hit = &catalog.panel.hits[i];
        if self.preview.as_ref().is_some_and(|p| {
            p.row == i
                && p.lit == lit
                && p.y == hit.y - self.state.scroll
                && p.source.ptr_eq(&Rc::downgrade(catalog))
        }) {
            return;
        }
        let Target::Entry { node, .. } = &hit.target else {
            return;
        };
        let painter = Painter {
            registry: Some(&self.registry),
            ..self.kit.painter()
        };
        let mut items = Vec::new();
        painter.paint(node, 0., 0., &mut items);
        if lit {
            painter.highlight_entry(node, 0., 0., &mut items);
        }
        // A small shadow follows the actual block silhouette.
        if let Some(Item::Path { svg, .. }) = items.iter().find(
            |it| matches!(it, Item::Path { x:0., y:0., stroke_width, .. } if *stroke_width > 0.),
        ) {
            items.insert(
                0,
                Item::Path {
                    x: 0.,
                    y: 2.,
                    svg: svg.clone(),
                    fill: Some("#000000".into()),
                    stroke: None,
                    stroke_width: 0.,
                    opacity: 0.18,
                    scale: 1.,
                    surface: None,
                },
            );
        }
        let mut buttons = Vec::new();
        if let Target::Entry { spec, .. } = &hit.target
            && spec.get("instruction").is_some()
        {
            node.walk(0., 0., &mut |n, x, y| {
                buttons.extend(Button::from_node(n, x, y))
            });
        }
        self.preview = Some(Rc::new(Preview {
            source: Rc::downgrade(catalog),
            row: i,
            lit,
            buttons,
            scale: Cell::new(1.),
            items,
            x: hit.x,
            y: hit.y - self.state.scroll,
            width: hit.w,
            height: hit.h,
            edge: self.state.width,
            overflow_hint: !self.registry.help.is_empty(),
            top: catalog.list.as_ref().map_or(0., |list| list.top),
            panel: self.kit.c("panel"),
        }));
    }

    fn clear_hover(&mut self, cx: &mut Context<Self>) {
        self.tip.clear(cx);
        self.hover_option(None, cx);
        self.hover_rail(None, cx);
        if self.state.hover.take().is_some() {
            cx.notify();
        }
    }

    /// The rail switches once the pointer rests on an entry (rail layout only).
    fn hover_rail(&mut self, over: Option<String>, cx: &mut Context<Self>) {
        if over.is_some() && (self.state.layout != "rail" || !self.state.search.trim().is_empty()) {
            return;
        }
        if over == self.pending {
            return;
        }
        self.pending = over.clone();
        self._intent = over.map(|id| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(HOVER_INTENT).await;
                let _ = this.update(cx, |this, cx| {
                    if this.pending.as_deref() == Some(id.as_str())
                        && this.state.layout == "rail"
                        && this.state.search.trim().is_empty()
                        && !this.state.dragging
                        && this.state.trash == Trash::Off
                    {
                        this.set_category(&id, cx);
                    }
                });
            })
        });
    }

    pub fn pointer(&mut self, p: &Pointer, window: &mut Window, cx: &mut Context<Self>) {
        if self.entry_menu.is_some() || self.state.trash != Trash::Off {
            return;
        }
        match *p {
            Pointer::Move { at, .. } if let Some(press) = &mut self.option_press => {
                press.moved(at);
                return;
            }
            Pointer::Up {
                at,
                inside,
                button: MouseButton::Left,
            } if let Some(press) = self.option_press.take() => {
                if let Some(pressed) = press.release(at, true)
                    && let Some(over) = self.option_at(at, inside)
                    && pressed.row == over.row
                    && pressed.button == over.button
                {
                    let catalog = self.catalog();
                    let Some(mut hit) = catalog.panel.hits.get(pressed.row).cloned() else {
                        return;
                    };
                    hit.y -= self.state.scroll;
                    self.press_entry_control(&hit, pressed.source, 1, window, cx);
                } else {
                    let over = self.option_at(at, inside);
                    self.hover_option(over.as_ref(), cx);
                }
                return;
            }
            Pointer::Move { at, .. } if let Some(press) = &mut self.key_press => {
                press.moved(at);
                return;
            }
            Pointer::Up {
                at,
                inside,
                button: MouseButton::Left,
            } if let Some(press) = self.key_press.take() => {
                if press.release(at, inside).is_some() {
                    cx.emit(PaletteEvent::KeyCaptureRequested);
                }
                return;
            }
            Pointer::Down {
                button: MouseButton::Left,
                ..
            } => self.key_press = None,
            _ => {}
        }
        if matches!(p, Pointer::Down { .. }) {
            self.tip.clear(cx);
            self.hover_option(None, cx);
            self.option_press = None;
            self.finish_entry_field(cx);
            self.hover_rail(None, cx);
            if let Pointer::Down {
                at,
                inside,
                button: MouseButton::Left,
                ..
            } = *p
                && let Some(hit) = self.option_at(at, inside)
            {
                self.scroll.stop();
                // It stays lit while it's pressed.
                self.component = Some(hit.button);
                self.option_press = Some(RowPress::new(at, hit));
                cx.stop_propagation();
                return;
            }
        }
        let window_at =
            |at: (f64, f64), o: Point<Pixels>| (at.0 + f64::from(o.x), at.1 + f64::from(o.y));
        let origin = self.window_origin.get();
        match *p {
            Pointer::Down {
                at,
                inside,
                button: MouseButton::Right,
                ..
            } => self.right_press = inside.then(|| self.variable_at(at)).flatten(),
            Pointer::Up {
                at,
                inside,
                button: MouseButton::Right,
            } => {
                if let Some(name) = self.right_press.take()
                    && inside
                    && self.variable_at(at).as_deref() == Some(name.as_str())
                {
                    let pos = origin + point(px(at.0 as f32), px(at.1 as f32));
                    self.open_variable_menu(name, pos, window, cx);
                }
            }
            Pointer::Move { at, inside } => {
                if let Some(pr) = &mut self.pressed {
                    if pr.escape.is_some() {
                        cx.emit(PaletteEvent::DragMoved(window_at(at, origin)));
                        return;
                    }
                    if let Target::Entry { spec, node, .. } = &pr.target
                        && (at.0 - pr.at.0).hypot(at.1 - pr.at.1) >= DRAG_THRESHOLD
                    {
                        let owner = window.window_handle().window_id();
                        let palette = cx.weak_entity();
                        pr.escape = Some(cx.intercept_keystrokes(move |event, window, cx| {
                            if event.keystroke.key == "escape"
                                && window.window_handle().window_id() == owner
                            {
                                let _ = palette.update(cx, |p, cx| p.cancel_drag(cx));
                                cx.stop_propagation();
                            }
                        }));
                        let ev = PaletteEvent::DragStarted {
                            spec: spec.clone(),
                            node: node.clone(),
                            at: window_at(at, origin),
                            offset: (pr.at.0 - pr.corner.0, pr.at.1 - pr.corner.1),
                        };
                        self.state.dragging = true;
                        self.state.hover = None;
                        self.hover_rail(None, cx);
                        cx.emit(ev);
                        cx.emit(PaletteEvent::DragMoved(window_at(at, origin)));
                        cx.notify();
                        return;
                    }
                }
                let option = self.option_at(at, inside);
                self.hover_option(option.as_ref(), cx);
                if option.is_none() && !self.registry.help.is_empty() {
                    let target = if inside && self.pressed.is_none() && !self.state.dragging {
                        self.entry_help(at)
                    } else {
                        None
                    };
                    self.tip.hover(target, |p: &mut Self| &mut p.tip, cx);
                }
                let hover = if self.preview.as_ref().is_some_and(|p| p.contains(at)) {
                    self.state.hover
                } else {
                    inside.then_some(at)
                };
                if hover != self.state.hover {
                    // Use the geometry actually painted for this pointer frame.
                    let Some(catalog) = self.displayed_catalog() else {
                        return;
                    };
                    let target = |at| catalog.hit(&self.state, at);
                    let old = self.state.hover.and_then(target);
                    let new = hover.and_then(target);
                    let rail = new.filter(|_| old != new).and_then(|i| {
                        match &catalog.panel.hits[i].target {
                            Target::Rail(id) => Some(id.clone()),
                            _ => None,
                        }
                    });
                    self.state.hover = hover;
                    if old != new {
                        self.hover_rail(rail, cx);
                        cx.notify();
                    }
                }
            }
            Pointer::Down {
                at,
                inside: true,
                count,
                button: MouseButton::Left,
            } => {
                self.scroll.stop();
                let catalog = self.catalog();
                let Some(i) = catalog.hit(&self.state, at) else {
                    return;
                };
                let mut hit = catalog.panel.hits[i].clone();
                hit.y -= catalog.offset(i, &self.state);
                if self.press_entry_control(&hit, at, count, window, cx) {
                    return;
                }
                if count == 2
                    && let Target::Entry { spec, .. } = &hit.target
                {
                    cx.emit(PaletteEvent::Activated(spec.clone()));
                    return;
                }
                self.pressed = Some(Pressed {
                    at,
                    target: hit.target,
                    corner: (hit.x, hit.y),
                    escape: None,
                });
            }
            Pointer::Up {
                at,
                inside,
                button: MouseButton::Left,
            } => {
                let Some(pr) = self.pressed.take() else {
                    return;
                };
                if pr.escape.is_some() {
                    self.state.dragging = false;
                    cx.emit(PaletteEvent::DragEnded(window_at(at, origin)));
                    cx.notify();
                    return;
                }
                if !inside || matches!(pr.target, Target::Entry { .. }) {
                    return;
                }
                let catalog = self.catalog();
                if catalog
                    .hit(&self.state, at)
                    .is_some_and(|i| same_target(&catalog.panel.hits[i].target, &pr.target))
                {
                    self.tapped(pr.target, window, cx);
                }
            }
            _ => {}
        }
    }

    fn clear_pointer(&mut self, p: &Pointer, _: &mut Window, cx: &mut Context<Self>) {
        match *p {
            Pointer::Down {
                inside,
                button: MouseButton::Left,
                ..
            } => {
                self.clear_pressed = inside && !self.state.search.trim().is_empty();
            }
            Pointer::Up {
                inside,
                button: MouseButton::Left,
                ..
            } => {
                if std::mem::take(&mut self.clear_pressed) && inside {
                    self.set_search("", cx);
                }
            }
            _ => {}
        }
    }

    /// Cancels a drag in progress (Escape, a lost grab).
    pub fn cancel_drag(&mut self, cx: &mut Context<Self>) {
        self.key_press = None;
        self.option_press = None;
        self.right_press = None;
        self.clear_pressed = false;
        if self.pressed.take().is_some_and(|p| p.escape.is_some()) {
            self.state.dragging = false;
            cx.emit(PaletteEvent::DragCanceled);
            cx.notify();
        }
    }

    fn on_scroll(&mut self, ev: &ScrollEvent, cx: &mut Context<Self>) {
        if self.state.dragging || self.state.trash != Trash::Off {
            return;
        }
        let step = f64::from(scroll_pixels(ev, LINE_HEIGHT, cx.compositor_name()).y);
        if step == 0. {
            return;
        }
        let o = self.window_origin.get();
        let (x, y) = (
            f64::from(ev.position.x - o.x),
            f64::from(ev.position.y - o.y),
        );
        // Use the rendered viewport. The next render validates host config changes.
        let catalog = self
            .displayed_catalog()
            .cloned()
            .unwrap_or_else(|| self.catalog());
        let panel = &catalog.panel;

        if x < panel.rail_width && matches!(self.state.layout.as_str(), "rail" | "flyout") {
            let most = (panel.rail_height - self.state.height).max(0.0);
            let next = (self.state.rail_scroll - step).clamp(0.0, most);
            if next == self.state.rail_scroll {
                return;
            }
            self.hover_rail(None, cx);
            self.state.rail_scroll = next;
        } else if catalog.in_list(&self.state, x, y) {
            self.view.content_height = panel.list_height;
            self.view.height = catalog.list_viewport(&self.state);
            self.view.content_y = self.state.scroll;
            let compositor = cx.compositor_name();
            let animate = glide(ev, compositor);
            let was_running = self.scroll.running();
            pan(
                &mut self.scroll,
                &mut self.view,
                0.0,
                step,
                ev,
                compositor,
                animate,
            );
            if !was_running && !self.scroll.running() && self.state.scroll == self.view.content_y {
                return;
            }
            self.state.scroll = self.view.content_y;
        } else {
            return;
        }
        cx.stop_propagation();
        self.hover_option(None, cx);
        self.option_press = None;
        self.finish_entry_field(cx);
        // The press no longer points at the row that received it.
        self.cancel_drag(cx);
        cx.notify();
    }

    fn tick(&mut self) -> bool {
        if !self.scroll.running() {
            self.last_frame = None;
            return false;
        }
        let now = Instant::now();
        let dt = self
            .last_frame
            .map_or(1.0 / 60.0, |t| (now - t).as_secs_f64());
        self.last_frame = Some(now);
        self.scroll.tick(&mut self.view, dt);
        self.state.scroll = self.view.content_y;
        true
    }
}

fn names(list: &[Value]) -> Vec<String> {
    list.iter()
        .map(|v| v["name"].as_str().unwrap_or("").to_string())
        .collect()
}

fn same_target(a: &Target, b: &Target) -> bool {
    match (a, b) {
        (Target::Rail(x), Target::Rail(y))
        | (Target::Chip(x), Target::Chip(y))
        | (Target::Tile(x), Target::Tile(y))
        | (Target::Header(x), Target::Header(y))
        | (Target::Action(x), Target::Action(y)) => x == y,
        (
            Target::Collection {
                name: x, check: c, ..
            },
            Target::Collection {
                name: y, check: d, ..
            },
        ) => x == y && c == d,
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}

impl StitchPalette {
    /// Nodes for what the panel paints: categories, buttons and entries.
    /// A reader's click on an entry adds it, as a double click does.
    fn spots(&self, catalog: &Rc<Catalog>, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let panel = &catalog.panel;
        let entries = panel
            .hits
            .iter()
            .filter(|h| matches!(h.target, Target::Entry { .. }))
            .count();
        let mut entry = 0;
        let mut out = vec![];
        // Headings go in before the first list part below them, in reading order.
        let mut headings = panel.headings.iter().enumerate().peekable();
        let heading = |i: usize, h: &blockstitch_view::palette_panel::Heading| {
            let mut n = AccessNode::new(Role::Heading, h.text.clone());
            n.level = Some(h.level);
            n.apply(crate::access::spot(
                ("palette-heading", i),
                (h.x, h.y - self.state.scroll, h.w, h.h),
            ))
        };
        for (i, hit) in panel.hits.iter().enumerate() {
            let rect = (hit.x, hit.y - catalog.offset(i, &self.state), hit.w, hit.h);
            let in_list = matches!(
                hit.target,
                Target::Entry { .. }
                    | Target::Action(_)
                    | Target::Collection { .. }
                    | Target::MakeBlock
                    | Target::Browse
            );
            while in_list && let Some((j, h)) = headings.next_if(|(_, h)| h.y <= hit.y + 0.5) {
                out.push(heading(j, h));
            }
            let text = || crate::access::painted_in(&panel.items, (hit.x, hit.y, hit.w, hit.h)).0;
            let current = |id: &str| self.state.category == id;
            let mut node = match &hit.target {
                Target::Rail(id) | Target::Chip(id) | Target::Tile(id) => {
                    let mut n = AccessNode::new(Role::Tab, text());
                    n.selected = Some(current(id));
                    n
                }
                Target::Header(id) => {
                    let mut n = AccessNode::new(Role::Button, text());
                    n.expanded = Some(current(id));
                    n
                }
                Target::Back => AccessNode::new(Role::Button, "Back"),
                Target::ClearSearch => AccessNode::new(Role::Button, "Clear search"),
                Target::Action(_) | Target::MakeBlock | Target::Browse => {
                    AccessNode::new(Role::Button, text())
                }
                Target::Entry { node, .. } => {
                    entry += 1;
                    let mut n = AccessNode::new(Role::ListItem, crate::access::block_label(node));
                    n.position = Some((entry, entries));
                    n
                }
                Target::Collection {
                    name,
                    check: true,
                    checked,
                    ..
                } => {
                    let mut n = AccessNode::new(Role::CheckBox, name.clone());
                    n.toggled = Some(*checked);
                    n
                }
                Target::Collection { name, .. } => AccessNode::new(Role::Label, name.clone()),
                Target::Search | Target::List => continue,
            };
            if node.name.is_empty() {
                continue;
            }
            node.description = None;
            let catalog = catalog.clone();
            let this = cx.entity().downgrade();
            let el = node
                .apply(crate::access::spot(("palette", i), rect))
                .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                    let _ = this.update(cx, |p, cx| match &catalog.panel.hits[i].target {
                        Target::Entry { spec, .. } => {
                            cx.emit(PaletteEvent::Activated(spec.clone()))
                        }
                        t => p.tapped(t.clone(), window, cx),
                    });
                });
            out.push(el);
        }
        out.extend(headings.map(|(j, h)| heading(j, h)));
        out
    }
}

impl Render for StitchPalette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.tick() {
            window.request_animation_frame();
        }
        let catalog = self.catalog();
        let panel = &catalog.panel;
        if catalog.list_hit.is_some() {
            let max = (panel.list_height - catalog.list_viewport(&self.state)).max(0.0);
            if self.state.scroll > max || self.scroll.running() && self.scroll.target_y > max {
                self.scroll.stop();
                self.state.scroll = self.state.scroll.min(max);
                self.view.content_y = self.state.scroll;
            }
        }
        if catalog.rail.is_some() {
            self.state.rail_scroll = self
                .state
                .rail_scroll
                .min((panel.rail_height - self.state.height).max(0.0));
        }
        if self.component.is_some()
            && self
                .preview
                .as_ref()
                .is_some_and(|p| !p.source.ptr_eq(&Rc::downgrade(&catalog)))
        {
            self.tip.clear(cx);
            self.hover_option(None, cx);
        }
        self.update_preview(&catalog);
        let spots = if window.is_a11y_active() {
            self.spots(&catalog, cx)
        } else {
            Vec::new()
        };
        let search_rect = panel.search_rect;
        let searching = !panel.search_items.is_empty();
        // Under the trash target the panel paints the field itself.
        let overlay = self.state.trash == Trash::Off;
        // The field draws itself, over where the panel would, and its icon over it.
        let icon = panel
            .search_items
            .end
            .checked_sub(1)
            .and_then(|i| panel.items.get(i).cloned());
        let mut items = self.visible_items();
        if let Some(b) = self.lit_button() {
            b.highlight(&mut items, &self.kit);
        }
        let dashed = self.trash_overlay(&mut items);
        let hover_target = self
            .state
            .hover
            .and_then(|at| catalog.hit(&self.state, at))
            .map(|i| &panel.hits[i].target);
        let cursor = match (&self.pressed, hover_target) {
            (Some(p), _) if p.escape.is_some() => CursorStyle::ClosedHand,
            _ if self.component.is_some() => CursorStyle::PointingHand,
            (_, Some(Target::Entry { .. })) => CursorStyle::OpenHand,
            (
                _,
                Some(
                    Target::Chip(_)
                    | Target::Tile(_)
                    | Target::Back
                    | Target::Header(_)
                    | Target::Action(_)
                    | Target::MakeBlock
                    | Target::Browse
                    | Target::ClearSearch,
                ),
            ) => CursorStyle::PointingHand,
            _ => CursorStyle::Arrow,
        };
        self.search
            .update(cx, |s, _| s.size = Some((search_rect.2, search_rect.3)));
        let origin = self.window_origin.clone();
        let (w, h) = (self.state.width, self.state.height);
        let mut root = div()
            .relative()
            .w(px(w as f32))
            .h(px(h as f32))
            .overflow_hidden()
            .children(spots)
            .on_mouse_exit(cx.listener(|this, _, _, cx| this.clear_hover(cx)))
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| this.on_scroll(ev, cx)))
            .child(surface(
                items,
                cx.entity(),
                false,
                Some(cursor),
                Self::pointer,
            ))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        origin.set(bounds.origin);
                        if let Some(d) = &dashed {
                            paint_dashed(d, bounds, window, cx);
                        }
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );
        if searching && overlay {
            root = root.child(
                div()
                    .absolute()
                    .left(px(search_rect.0 as f32))
                    .top(px(search_rect.1 as f32))
                    .w(px(search_rect.2 as f32))
                    .h(px(search_rect.3 as f32))
                    .child(self.search.clone()),
            );
            if let Some(mut icon) = icon {
                // The icon's MouseArea reaches 4 px past it, and clears a search.
                let (ix, iy) = match &icon {
                    blockstitch_view::scene::Item::Icon { x, y, .. } => (*x - 4.0, *y - 4.0),
                    _ => (0.0, 0.0),
                };
                if let blockstitch_view::scene::Item::Icon { x, y, .. } = &mut icon {
                    *x -= ix;
                    *y -= iy;
                }
                let clearing = !self.state.search.trim().is_empty();
                let cursor = clearing.then_some(CursorStyle::PointingHand);
                root = root.child(
                    div()
                        .absolute()
                        .left(px(ix as f32))
                        .top(px(iy as f32))
                        .w(px(22.0))
                        .h(px(22.0))
                        .child(surface(
                            vec![icon],
                            cx.entity(),
                            clearing,
                            cursor,
                            Self::clear_pointer,
                        )),
                );
            }
        }
        if let Some(field) = &self.entry_field {
            let (x, y, _, _) = field.rect;
            root = root.child(
                div()
                    .absolute()
                    .left(px(x as f32))
                    .top(px(y as f32))
                    .child(field.control.clone()),
            );
        }
        div()
            .relative()
            .child(root)
            .children(self.tip.element(&self.kit))
            .children(self.entry_menu.as_ref().map(|(menu, _)| menu.clone()))
    }
}

/// The trash target's outline: 4 px dashes, 3 px gaps, 1.5 px wide.
fn paint_dashed(
    d: &blockstitch_view::palette_panel::Dashed,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    _cx: &mut gpui::App,
) {
    let (ox, oy) = (f64::from(bounds.origin.x), f64::from(bounds.origin.y));
    let color = crate::color(&d.stroke, 1.0);
    let fill = crate::color(&d.fill, 1.0);
    let at = |x: f64, y: f64| point(px((ox + x) as f32), px((oy + y) as f32));
    window.paint_quad(quad(
        Bounds::new(at(d.x, d.y), size(px(d.w as f32), px(d.h as f32))),
        px(d.radius as f32),
        fill,
        px(0.0),
        gpui::transparent_black(),
        gpui::BorderStyle::default(),
    ));
    // Qt's dash pattern is in stroke widths: 6 px on, 4.5 off, one phase
    // round the outline from just past the top-left corner.
    let (on, off, sw) = (6.0, 4.5, 1.5);
    let r = d.radius;
    let corner = std::f64::consts::FRAC_PI_2 * r;
    let edges = [
        (d.x + r, d.y, 1.0, 0.0, d.w - 2.0 * r),
        (d.x + d.w, d.y + r, 0.0, 1.0, d.h - 2.0 * r),
        (d.x + d.w - r, d.y + d.h, -1.0, 0.0, d.w - 2.0 * r),
        (d.x, d.y + d.h - r, 0.0, -1.0, d.h - 2.0 * r),
    ];
    let mut phase = 0.0f64;
    for (x0, y0, dx, dy, len) in edges {
        let mut s = 0.0;
        while s < len {
            let in_dash = phase % (on + off);
            let step = if in_dash < on {
                on - in_dash
            } else {
                on + off - in_dash
            };
            let step = step.min(len - s);
            if in_dash < on {
                let (ax, ay) = (x0 + dx * s, y0 + dy * s);
                let (bx, by) = (x0 + dx * (s + step), y0 + dy * (s + step));
                let (lx, ly) = (
                    ax.min(bx) - sw / 2.0 * dy.abs(),
                    ay.min(by) - sw / 2.0 * dx.abs(),
                );
                let (w, h) = (
                    (bx - ax).abs() + sw * dy.abs(),
                    (by - ay).abs() + sw * dx.abs(),
                );
                window.paint_quad(gpui::fill(
                    Bounds::new(at(lx, ly), size(px(w as f32), px(h as f32))),
                    color,
                ));
            }
            s += step;
            phase += step;
        }
        phase += corner;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext};
    use serde_json::json;

    #[gpui::test]
    fn clipped_rows_reveal_their_end_on_the_first_hover_frame(cx: &mut TestAppContext) {
        let mut registry = Registry::default();
        registry.register_rows(serde_json::from_value(json!({
            "Long": {"head":[{"kind":"label","text":"A longer block than the narrow sidebar can show"}]}
        })).unwrap());
        let config = serde_json::from_value(json!({
            "instructionTypes":["Long"],
            "sections":[{"category":"events","items":["Long"]}]
        }))
        .unwrap();
        let (view, cx) = cx.add_window_view(|window, cx| {
            let kit = Rc::new(Kit::new(cx, true, None, vec![]));
            let mut p = StitchPalette::new(kit, Rc::new(registry), config, window, cx);
            p.state.width = 190.;
            p.state.height = 420.;
            p.state.category = "events".into();
            p
        });
        cx.simulate_resize(size(px(700.), px(420.)));
        cx.run_until_parked();
        let at = cx.update(|_, app| {
            let p = view.read(app);
            let hit = p
                .catalog
                .as_ref()
                .unwrap()
                .panel
                .hits
                .iter()
                .find(|hit| matches!(hit.target, Target::Entry { .. }))
                .unwrap();
            point(px(hit.x as f32 + 8.), px(hit.y as f32 + 10.))
        });
        let none = Modifiers::none();
        cx.simulate_mouse_move(at, None, none);
        cx.run_until_parked();
        assert!(cx.update(|_, app| {
            view.read(app)
                .preview
                .as_ref()
                .is_some_and(|p| p.x + p.width > p.edge)
        }));
        cx.simulate_mouse_move(point(px(550.), px(150.)), None, none);
        cx.run_until_parked();
        assert!(cx.update(|_, app| view.read(app).preview.is_none()));
        view.update(cx, |p, cx| {
            p.state.width = 600.;
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_mouse_move(at, None, none);
        cx.run_until_parked();
        assert!(cx.update(|_, app| view.read(app).preview.is_none()));
    }
}
