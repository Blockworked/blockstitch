//! The block palette as a GPUI view: `PalettePanel` painted from the shared
//! panel layout, with its rail, chips, tiles, accordion, flyout, search and
//! scrolling, and blocks dragged out of it. The drag is only reported; the
//! host carries it onto the canvas, as hosts of the QML panel do.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use blockstitch_view::controls::{Control, Field};
use blockstitch_view::drag::Board;
use blockstitch_view::layout::{Context as Layout, Node};
use blockstitch_view::paint::Painter;
use blockstitch_view::palette::{Config, Palette};
use blockstitch_view::palette_panel::{Panel, State, Target, Trash, View};
use blockstitch_view::popups::MenuItem;
use blockstitch_view::rows::Registry;
use blockstitch_view::scroll::{self, SmoothScroll};
use blockstitch_view::snap::StrandRef;
use blockstitch_view::tokens::BLOCK_TEXT;
use blockstitch_view::value_drag::{self, InstructionAt, Location, RowControl, pick_row_control};
use gpui::{
    AccessibleAction, Bounds, Context, CursorStyle, Div, Entity, EventEmitter, Focusable,
    MouseButton, Pixels, Point, Render, Role, ScrollDelta, ScrollEvent, Stateful, Subscription,
    Task, Window, canvas, div, point, prelude::*, px, quad, size,
};
use serde_json::Value;

use crate::RowPress;
use crate::access::AccessNode;
use crate::controls::{ControlEvent, Kit, StitchControl};
use crate::popups::{MenuEvent, Pointer, StitchMenu, surface};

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
    dragging: bool,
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
        kind: String,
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

pub struct StitchPalette {
    kit: Rc<Kit>,
    registry: Rc<Registry>,
    pub config: Config,
    drafts: HashMap<String, Value>,
    operator_drafts: HashMap<String, Value>,
    entry_menu: Option<(Entity<StitchMenu>, Subscription)>,
    entry_field: Option<EntryField>,
    key_press: Option<RowPress<blockstitch_view::value_drag::Location>>,
    pub state: State,
    search: Entity<StitchControl>,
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
        let sub = cx.subscribe(&search, |this: &mut Self, _, ev: &ControlEvent, cx| {
            if let ControlEvent::Edited(text) = ev {
                this.finish_entry_field(cx);
                this.state.search = text.clone();
                cx.notify();
            }
        });
        StitchPalette {
            kit,
            registry,
            config,
            drafts: HashMap::new(),
            operator_drafts: HashMap::new(),
            entry_menu: None,
            entry_field: None,
            key_press: None,
            state: State::default(),
            search,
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
        self.state.layout = layout.into();
        self.state.flyout_open = false;
        self.set_search("", cx);
        let category = if layout == "accordion" {
            self.config.accordion_category.clone()
        } else {
            "all".into()
        };
        self.set_category(&category, cx);
    }

    pub fn set_search(&mut self, text: &str, cx: &mut Context<Self>) {
        self.finish_entry_field(cx);
        self.state.search = text.into();
        self.search.update(cx, |s, cx| s.set_text(text, cx));
        cx.notify();
    }

    /// Back at the top whenever the category changes.
    pub fn set_category(&mut self, category: &str, cx: &mut Context<Self>) {
        if self.state.category != category {
            self.finish_entry_field(cx);
            self.state.category = category.into();
            self.scroll.stop();
            self.view.content_y = 0.0;
            self.state.scroll = 0.0;
        }
        cx.notify();
    }

    pub fn set_trash(&mut self, trash: Trash, cx: &mut Context<Self>) {
        if self.state.trash == trash {
            return;
        }
        self.finish_entry_field(cx);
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
        self.state.layout == "flyout" && self.state.flyout_open && !self.state.dragging
    }

    /// The width a host gives the panel, as Blockwork does: a closed flyout
    /// is as wide as its rail.
    pub fn wanted_width(&self, width: f64) -> f64 {
        if self.state.layout == "flyout" && !self.flyout_shown() {
            self.panel().rail_width
        } else {
            width
        }
    }

    pub fn panel(&self) -> Panel {
        let lists = names(&self.config.lists);
        let dicts = names(&self.config.dicts);
        let cx = self.layout(&lists, &dicts);
        let painter = Painter {
            dark: self.kit.dark,
            registry: Some(&self.registry),
            measure: &self.kit.measure,
            fonts: &self.kit.fonts,
            icons: &self.kit.icons,
        };
        let mut config = Cow::Borrowed(&self.config);
        if !self.drafts.is_empty() {
            config.to_mut().prefabs.extend(self.drafts.clone());
        }
        if !self.operator_drafts.is_empty() {
            config
                .to_mut()
                .operator_prefabs
                .extend(self.operator_drafts.clone());
        }
        let palette = Palette {
            config: &config,
            registry: &self.registry,
        };
        let view = View {
            palette: &palette,
            cx: &cx,
            painter: &painter,
        };
        view.paint(&self.state).unwrap_or_default()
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

    fn variable_at(&self, at: (f64, f64)) -> Option<String> {
        let panel = self.panel();
        let Target::Entry {
            spec,
            operator: None,
            ..
        } = &panel.hit(at.0, at.1)?.target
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
        // Custom entries have separate definitions and prefabs.
        if spec["kind"] == "custom" {
            return false;
        }
        let instruction = spec.get("instruction");
        if instruction.is_none() && operator.is_none() {
            return false;
        }
        let lists = names(&self.config.lists);
        let dicts = names(&self.config.dicts);
        let layout = self.layout(&lists, &dicts);
        let floating = if operator.is_some() {
            let Ok(node) = layout.floating(PALETTE_STRAND, &spec["value"], 0.0, 0.0) else {
                return false;
            };
            Some(node)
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
        let kind = instruction
            .and_then(|value| value["type"].as_str())
            .unwrap_or_default();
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
                    kind: kind.to_owned(),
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
            self.drafts.insert(kind.to_owned(), at.instruction);
            cx.notify();
            return true;
        }
        let draft = match &control.target {
            RowControl::Value(location) => value_draft(location.clone()),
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
        let items = control
            .choices
            .iter()
            .map(|choice| MenuItem {
                text: choice.label.clone(),
                enabled: true,
                ..Default::default()
            })
            .collect();
        let pos = self.window_origin.get()
            + point(
                px((hit.x + control.x) as f32),
                px((hit.y + control.bottom) as f32),
            );
        let kit = self.kit.clone();
        let entity = cx.new(|cx| StitchMenu::new(kit, items, pos, window, cx));
        let kind = kind.to_owned();
        let sub = cx.subscribe(&entity, move |this, _, event: &MenuEvent, cx| {
            match event {
                MenuEvent::Triggered(selected) => {
                    if let Some(draft) = &draft {
                        this.apply_draft(draft.clone(), &control.choices[*selected].value);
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
                    this.drafts.insert(kind.clone(), changed.instruction);
                }
                MenuEvent::Closed => this.entry_menu = None,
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

    fn apply_draft(&mut self, target: DraftField, text: &str) {
        match target {
            DraftField::Instruction {
                kind,
                mut at,
                key,
                index,
            } => {
                at.set_text(&key, index.as_ref(), text.to_owned());
                self.drafts.insert(kind, at.instruction);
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
                    if let Some(kind) = instruction["type"].as_str() {
                        self.drafts.insert(kind.into(), instruction);
                    }
                }
            }
            DraftField::Operator {
                name,
                mut value,
                path,
            } => {
                if value_drag::edit_argument_text(&mut value, &path, text) {
                    self.operator_drafts.insert(name, value);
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

    /// The rail switches once the pointer rests on an entry (rail layout only).
    fn hover_rail(&mut self, over: Option<String>, cx: &mut Context<Self>) {
        if self.state.layout != "rail" || !self.state.search.trim().is_empty() {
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
                    if this.pending.as_deref() == Some(id.as_str()) && this.state.layout == "rail" {
                        this.set_category(&id, cx);
                    }
                });
            })
        });
    }

    pub fn pointer(&mut self, p: &Pointer, window: &mut Window, cx: &mut Context<Self>) {
        if self.entry_menu.is_some() {
            return;
        }
        match *p {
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
            self.finish_entry_field(cx);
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
                    if pr.dragging {
                        cx.emit(PaletteEvent::DragMoved(window_at(at, origin)));
                        return;
                    }
                    if let Target::Entry { spec, node, .. } = &pr.target
                        && (at.0 - pr.at.0).hypot(at.1 - pr.at.1) >= DRAG_THRESHOLD
                    {
                        pr.dragging = true;
                        let ev = PaletteEvent::DragStarted {
                            spec: spec.clone(),
                            node: node.clone(),
                            at: window_at(at, origin),
                            offset: (pr.at.0 - pr.corner.0, pr.at.1 - pr.corner.1),
                        };
                        self.state.dragging = true;
                        cx.emit(ev);
                        cx.emit(PaletteEvent::DragMoved(window_at(at, origin)));
                        cx.notify();
                        return;
                    }
                }
                let hover = inside.then_some(at);
                if hover != self.state.hover {
                    self.state.hover = hover;
                    let panel = self.panel();
                    let rail =
                        hover
                            .and_then(|(x, y)| panel.hit(x, y))
                            .and_then(|h| match &h.target {
                                Target::Rail(id) => Some(id.clone()),
                                _ => None,
                            });
                    self.hover_rail(rail, cx);
                    cx.notify();
                }
            }
            Pointer::Down {
                at,
                inside: true,
                count,
                button: MouseButton::Left,
            } => {
                let panel = self.panel();
                let Some(hit) = panel.hit(at.0, at.1) else {
                    return;
                };
                if self.press_entry_control(hit, at, count, window, cx) {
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
                    target: hit.target.clone(),
                    corner: (hit.x, hit.y),
                    dragging: false,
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
                if pr.dragging {
                    self.state.dragging = false;
                    cx.emit(PaletteEvent::DragEnded(window_at(at, origin)));
                    cx.notify();
                    return;
                }
                let panel = self.panel();
                let same = inside
                    && panel
                        .hit(at.0, at.1)
                        .is_some_and(|h| same_target(&h.target, &pr.target));
                if same {
                    self.tapped(pr.target, window, cx);
                }
            }
            _ => {}
        }
    }

    fn clear_pointer(&mut self, p: &Pointer, _: &mut Window, cx: &mut Context<Self>) {
        if let Pointer::Up {
            inside: true,
            button: MouseButton::Left,
            ..
        } = p
            && !self.state.search.trim().is_empty()
        {
            self.set_search("", cx);
        }
    }

    /// Cancels a drag in progress (Escape, a lost grab).
    pub fn cancel_drag(&mut self, cx: &mut Context<Self>) {
        self.key_press = None;
        if self.pressed.take().is_some_and(|p| p.dragging) {
            self.state.dragging = false;
            cx.emit(PaletteEvent::DragCanceled);
            cx.notify();
        }
    }

    fn on_scroll(&mut self, ev: &ScrollEvent, cx: &mut Context<Self>) {
        self.finish_entry_field(cx);
        let (angle, pixel, touchpad) = match ev.delta {
            ScrollDelta::Lines(d) => (f64::from(d.y) * 120.0, 0.0, false),
            ScrollDelta::Pixels(d) => (f64::from(d.y) * 12.0, f64::from(d.y), true),
        };
        let o = self.window_origin.get();
        let (x, y) = (
            f64::from(ev.position.x - o.x),
            f64::from(ev.position.y - o.y),
        );
        let panel = self.panel();
        let step = self.scroll.wheel_step(angle, pixel, touchpad, 6.0);
        if x < panel.rail_width && matches!(self.state.layout.as_str(), "rail" | "flyout") {
            let most = (panel.rail_height - self.state.height).max(0.0);
            self.state.rail_scroll = (self.state.rail_scroll - step).clamp(0.0, most);
        } else if panel
            .hits
            .iter()
            .any(|h| matches!(h.target, Target::List) && h.contains(x, y))
        {
            self.view.content_height = panel.list_height;
            self.view.height = panel.list_viewport;
            self.view.content_y = self.state.scroll;
            self.scroll.scroll_by(&mut self.view, 0.0, step, !touchpad);
            self.state.scroll = self.view.content_y;
        }
        self.last_frame = None;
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
    fn spots(&self, panel: &Panel, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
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
                (h.x, h.y, h.w, h.h),
            ))
        };
        for (i, hit) in panel.hits.iter().enumerate() {
            let rect = (hit.x, hit.y, hit.w, hit.h);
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
            let (text, _, ticked) = crate::access::painted_in(&panel.items, rect);
            let current = |id: &str| self.state.category == id;
            let mut node = match &hit.target {
                Target::Rail(id) | Target::Chip(id) | Target::Tile(id) => {
                    let mut n = AccessNode::new(Role::Tab, text);
                    n.selected = Some(current(id));
                    n
                }
                Target::Header(id) => {
                    let mut n = AccessNode::new(Role::Button, text);
                    n.expanded = Some(current(id));
                    n
                }
                Target::Back => AccessNode::new(Role::Button, "Back"),
                Target::ClearSearch => AccessNode::new(Role::Button, "Clear search"),
                Target::Action(_) | Target::MakeBlock | Target::Browse => {
                    AccessNode::new(Role::Button, text)
                }
                Target::Entry { node, .. } => {
                    entry += 1;
                    let mut n = AccessNode::new(Role::ListItem, crate::access::block_label(node));
                    n.position = Some((entry, entries));
                    n
                }
                Target::Collection {
                    name, check: true, ..
                } => {
                    let mut n = AccessNode::new(Role::CheckBox, name.clone());
                    n.toggled = Some(ticked);
                    n
                }
                Target::Collection { name, .. } => AccessNode::new(Role::Label, name.clone()),
                Target::Search | Target::List => continue,
            };
            if node.name.is_empty() {
                continue;
            }
            node.description = None;
            let target = hit.target.clone();
            let this = cx.entity().downgrade();
            let el = node
                .apply(crate::access::spot(("palette", i), rect))
                .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                    let _ = this.update(cx, |p, cx| match &target {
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
        let mut panel = self.panel();
        let spots = self.spots(&panel, cx);
        let search_rect = panel.search_rect;
        let searching = !panel.search_items.is_empty()
            && (self.state.layout != "flyout" || self.state.flyout_open);
        // Under the trash target the panel paints the field itself.
        let overlay = self.state.trash == Trash::Off;
        // The field draws itself, over where the panel would, and its icon over it.
        let icon = panel
            .search_items
            .end
            .checked_sub(1)
            .and_then(|i| panel.items.get(i).cloned());
        let items: Vec<_> = panel
            .items
            .drain(..)
            .enumerate()
            .filter(|(i, _)| !(searching && overlay && panel.search_items.contains(i)))
            .map(|(_, it)| it)
            .collect();
        let dashed = panel.dashed.clone();
        let hover_target = self
            .state
            .hover
            .and_then(|(x, y)| panel.hit(x, y))
            .map(|h| h.target.clone());
        let cursor = match (&self.pressed, &hover_target) {
            (Some(p), _) if p.dragging => CursorStyle::ClosedHand,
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
