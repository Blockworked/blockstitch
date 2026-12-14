//! The block canvas as a GPUI view: the shared layout painted like the QML
//! canvas, panned and zoomed with the shared scroll maths, and blocks dragged
//! with the shared drag rules. A drop doesn't change the document: it sends
//! the edit, and the host answers with `set_document`, as hosts of the QML
//! canvas do.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

use blockstitch_core::diagnostics::CanvasMarks;
use blockstitch_view::area::{Area, AreaKey, Lines};
use blockstitch_view::collections::{CollectionEdit, DictData, ListData};
use blockstitch_view::comments::{self, Card, Comment, CommentDrag, Floating, NoteEdit, Part};
use blockstitch_view::dialogs::{Dialog, SettingsDraft, Signal};
use blockstitch_view::drag::{BlockDrag, Board, Edit, Frame, HeaderPiece, HeaderSource, Press};
use blockstitch_view::drag::{Editing, InstructionEditing, Look};
use blockstitch_view::edit::{Key, LineEdit};
use blockstitch_view::layout::{Context as Layout, Kind, Node};
pub use blockstitch_view::marks::StrandMark;
use blockstitch_view::marks::{MarkHit, RunState, mark_at};
use blockstitch_view::measure::NORMAL;
use blockstitch_view::menus::{self, HostItem, Menu, MenuSetup, Sent, Target};
use blockstitch_view::motion::Behaviors;
use blockstitch_view::paint::{grid, theme, zoom_button_at, zoom_buttons};
use blockstitch_view::palette_drag::{Entry, PaletteDrag, PaletteEdit};
use blockstitch_view::rows::Registry;
use blockstitch_view::scene::{Item, transform};
use blockstitch_view::scroll::{SmoothScroll, View, Wheel, Zoom, canvas_wheel};
use blockstitch_view::snap::{Step, StrandRef};
/// A canvas piece that shows a hover tooltip.
pub use blockstitch_view::tips::TipTarget as CanvasTip;
use blockstitch_view::value_drag::{
    self, Expand, LeafAt, SlotRect, ValueDrag, ValueEdit, ValueFrame,
};
use gpui::{
    App, BackgroundExecutor, Bounds, ClipboardItem, Context, CursorStyle, ElementInputHandler,
    Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    Pixels, Point, Render, ScrollDelta, ScrollEvent, Subscription, Task, UTF16Selection, Window,
    canvas, div, point, prelude::*, px, size,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod access;
mod key_move;
pub use access::BlockEntry;
pub use key_move::move_command;

use crate::RowPress;
use crate::collections::{Collection, CollectionCard};
use crate::controls::Kit;
use crate::dialog::{DialogEvent, ReporterContext, StitchDialog};
use crate::palette::StitchPalette;
use crate::popups::{MenuEvent, Pointer, StitchMenu, surface};
use crate::text_input::{AreaPaint, FieldPaint, FieldState, Preedit, byte_of, utf16_of};

/// Room around the document, in world pixels, like the QML canvas pads it.
pub const WORLD_PAD: f64 = 2000.0;
/// Glows and outlines reach a little past a strand's box.
const STRAND_BLEED: f64 = 12.0;
/// How long a revealed block stays outlined (`CanvasState.flashTimer`).
const FLASH: Duration = Duration::from_millis(1600);

/// What a canvas shows: strands plus the names its dropdowns offer.
#[derive(Debug, Clone, Default)]
pub struct Document {
    pub strands: Vec<Value>,
    pub comments: Vec<Comment>,
    pub floating: Vec<Floating>,
    pub variables: Vec<String>,
    pub lists: Vec<String>,
    pub definitions: Vec<Value>,
    /// The lists and dicts whose editor cards the canvas shows.
    pub list_editors: Vec<ListData>,
    pub dict_editors: Vec<DictData>,
}

/// Produces the host menu rows for an instruction at the given strand and path.
/// Canvas tooltip text from the piece and Qt's English text (None: hide).
pub type TooltipProvider = Rc<dyn Fn(&CanvasTip, Option<&str>) -> Option<String>>;

pub type BlockMenuProvider = Box<dyn Fn(&Value, &str, &[Step]) -> Vec<HostItem>>;

type PaletteFactory = Box<dyn Fn(&Value) -> Option<Value>>;

/// Optional factories for materializing the palette's next insertion.
#[derive(Default)]
pub struct PaletteFactories {
    /// Returns the exact instruction to insert. None uses the palette prefab.
    pub instruction: Option<PaletteFactory>,
    /// Returns the value to insert. None from a configured factory cancels.
    pub value: Option<PaletteFactory>,
}

impl PaletteFactories {
    fn entry(&self, spec: &Value, id: &str) -> Option<Entry> {
        if spec["kind"] == "value" {
            if let Some(factory) = &self.value {
                return Some(Entry::Value {
                    value: factory(spec).filter(|value| !value.is_null())?,
                    origin: spec["originBlockId"]
                        .as_str()
                        .filter(|id| !id.is_empty())
                        .map(str::to_owned),
                });
            }
        } else if let Some(instruction) = self
            .instruction
            .as_ref()
            .and_then(|factory| factory(spec))
            .filter(Value::is_object)
        {
            return Some(Entry::Instruction(instruction));
        }
        Entry::of(spec, id)
    }
}

/// What the canvas asks its host for.
#[derive(Debug, Clone, PartialEq)]
pub enum CanvasEvent {
    Edit(Edit),
    Value(ValueEdit),
    /// A row control changed the instruction in place.
    InstructionEdited(value_drag::InstructionAt),
    /// A key field asks the host to start recording a shortcut.
    KeyCaptureRequested(value_drag::Location),
    /// A right-click menu's row was chosen.
    Menu(Sent),
    /// A palette entry was dropped on the canvas.
    Palette(PaletteEdit),
    Trash(TrashEdit),
    /// A list or dict editor card sent an edit.
    Collection(CollectionEdit),
    /// A comment was moved, collapsed or typed into.
    Note(NoteEdit),
    /// A block's breakpoint bar was clicked (to remove it).
    BreakpointClicked(String),
    /// A block's marker was clicked.
    MarkClicked(String),
    /// A header's branch piece or parameter is dragged out as a palette
    /// entry (`paletteDragStarted`): its spec, the press in window
    /// coordinates and where in the piece it was held. The host runs it as
    /// a palette drag, as `StitchEditor` does.
    PaletteDragStarted {
        spec: Value,
        at: (f64, f64),
        offset: (f64, f64),
    },
    PaletteDragMoved((f64, f64)),
    PaletteDragEnded((f64, f64)),
    PaletteDragCanceled,
    /// A click on a button piece without a screen (`pieceActionRequested`).
    PieceActionRequested {
        action: String,
        at: value_drag::InstructionAt,
    },
    /// A click on a header's branch piece (`runBranchRequested`).
    RunBranchRequested {
        strand: String,
        path: Vec<Step>,
        name: String,
    },
    /// A click on a picker slot or button (`BlockRegistry.pickHandler`):
    /// the host opens its picker and writes the choice back to the slot.
    PickRequested(PickRequest),
}

/// What a picker slot asks the host for: Qt's `pickHandler(action,
/// location, value, anchor)`, plus the block holding the slot.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PickRequest {
    /// The host's picker (`pickSchedule`, `pickTime`, `pickWindow`...).
    pub action: String,
    /// The slot, its argument path included (`location.path`).
    pub location: value_drag::Location,
    /// What the slot holds now (`valueData`).
    pub value: Value,
    /// That value's kind: `Text`, `Number`, `Op`...
    pub kind: String,
    /// The block whose field holds the slot; None for a floating value.
    pub instruction: Option<value_drag::InstructionAt>,
    /// The clicked button's box in window pixels, to open a picker beside.
    pub anchor: (f64, f64, f64, f64),
}

/// Deletion commands sent when the editor's palette receives a canvas drag.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum TrashEdit {
    RemoveStrand {
        strand_id: String,
    },
    RemoveInstructions {
        strand_id: String,
        path: Vec<blockstitch_view::snap::Step>,
        count: usize,
    },
    RemoveFloatingValue {
        floating_id: String,
    },
    TakeValue {
        location: value_drag::Location,
    },
}

/// A right-click menu, open on what it was opened for.
struct OpenMenu {
    entity: Entity<StitchMenu>,
    target: Target,
    rows: Menu,
    _events: Subscription,
}

struct Strand {
    node: Node,
    items: Vec<Item>,
}

/// A press waiting to pass the threshold, in view pixels.
struct Held {
    press: Press,
    at: (f64, f64),
}

struct PanPress {
    start: (f64, f64),
    content: (f64, f64),
    moving: bool,
    /// An action button under the press, clicked unless the pan steals it.
    click: Option<ButtonClick>,
}

struct ButtonClick {
    action: String,
    at: value_drag::InstructionAt,
    /// The button's box, world pixels.
    rect: (f64, f64, f64, f64),
}

struct PaletteLanding {
    id: u64,
    accepted: bool,
    strands: Vec<Value>,
    floating: Vec<Floating>,
    items: Vec<Item>,
}

impl PaletteLanding {
    fn confirmed(&self, doc: &Document) -> bool {
        self.accepted && (self.strands != doc.strands || self.floating != doc.floating)
    }
}

enum PressedRow {
    Pick {
        location: value_drag::Location,
        action: String,
        value: Value,
        /// World pixels.
        rect: (f64, f64, f64, f64),
    },
    Key(value_drag::Location),
    Settings(SettingsTarget, String),
}

enum SettingsTarget {
    Statement(value_drag::InstructionAt),
    Reporter(value_drag::Location),
}

/// A value field or a comment's text being typed into.
struct Typing {
    target: Writes,
    field: FieldState,
    /// Where the field is laid out now, in world pixels.
    rect: Option<(f64, f64, f64, f64)>,
    /// Up and Down's remembered x, in a text box or a comment.
    area: Area,
    /// A text slot, which shows the expand button and takes Shift+Enter.
    expand: bool,
    /// How far a text box's Flickable is scrolled (`contentY`).
    scroll: f64,
}

/// A box in view or world pixels.
type Rect = (f64, f64, f64, f64);

/// What typing edits.
enum Writes {
    Leaf(LeafAt),
    Instruction {
        at: value_drag::InstructionAt,
        key: String,
        index: Option<blockstitch_view::rows::PieceIndex>,
        text: String,
    },
    /// A comment's text, and what it held before.
    Comment {
        id: String,
        text: String,
    },
}

impl Typing {
    fn monospace(&self) -> bool {
        matches!(&self.target, Writes::Leaf(leaf) if leaf.monospace)
    }

    fn multiline(&self) -> bool {
        match &self.target {
            Writes::Leaf(l) => l.multiline,
            Writes::Instruction { .. } => false,
            Writes::Comment { .. } => true,
        }
    }
}

/// A text box's and a comment's text: size, wrap width and inset from the
/// box (`BoxLeaf`'s TextEdit at 7, 6 in a Flickable inset by 1; the
/// comment's TextArea padding).
const BOX_TEXT: f64 = 13.0;
const BOX_INSET: (f64, f64) = (8.0, 7.0);
const NOTE_TEXT: f64 = 12.0;
const NOTE_INSET: (f64, f64) = (11.0, 7.0);
const NOTE_WRAP: f64 = comments::CARD_WIDTH - 18.0;

/// The value fields' text size and padding (`TextLeaf`).
const LEAF_TEXT: f64 = 13.0;
const LEAF_PAD: f64 = 7.0;
/// Half of Qt's default cursorFlashTime.
const BLINK: std::time::Duration = std::time::Duration::from_millis(500);

/// A press on a header's branch piece or parameter (`BlockDragArea`).
struct HeaderPress {
    source: HeaderSource,
    /// View pixels, and world pixels within the piece.
    at: (f64, f64),
    offset: (f64, f64),
    dragging: bool,
}

/// A press on a value block, waiting to pass the threshold.
struct HeldValue {
    source: SlotRect,
    world: (f64, f64),
    at: (f64, f64),
}

pub struct StitchCanvas {
    kit: Rc<Kit>,
    registry: Rc<Registry>,
    doc: Document,
    document_generation: u64,
    strands: Vec<Strand>,
    view: View,
    scroll: SmoothScroll,
    zoom: Zoom,
    last_frame: Option<Instant>,
    hovered: Option<blockstitch_view::drag::Hover>,
    held: Option<Held>,
    pan_press: Option<PanPress>,
    drag: Option<BlockDrag>,
    /// The value chip under the pointer, outlined as QML hovers it.
    hovered_chip: Option<blockstitch_view::layout::ChipAt>,
    held_value: Option<HeldValue>,
    row_press: Option<RowPress<PressedRow>>,
    zoom_press: Option<usize>,
    value_drag: Option<ValueDrag>,
    /// A palette entry dragged over the canvas.
    palette: Option<PaletteDrag>,
    palette_locked: bool,
    palette_factories: PaletteFactories,
    trash_target: Option<gpui::WeakEntity<StitchPalette>>,
    pointer_at: (f64, f64),
    /// Comment cards as laid out, their paint, and their lines to blocks.
    cards: Vec<Card>,
    card_items: Vec<Item>,
    connector_items: Vec<Item>,
    comment_drag: Option<CommentDrag>,
    /// A press on a card's collapse button, waiting for its release.
    button_press: Option<usize>,
    /// The value drag's frame, painted.
    value_items: Vec<Item>,
    /// The list and dict editor cards over the canvas.
    collections: Vec<Entity<CollectionCard>>,
    _collection_events: Vec<Subscription>,
    /// The pointer is over a field it can type into.
    over_leaf: bool,
    typing: Option<Typing>,
    /// The bigger text editor (`TextEditorDialog`), open on a slot.
    text_editor: Option<(Entity<StitchDialog>, Subscription)>,
    settings_dialog: Option<(Entity<StitchDialog>, Subscription)>,
    block_settings_locked: bool,
    /// What the menus offer, and which blocks have a comment.
    menu_setup: MenuSetup,
    block_menu_provider: Option<BlockMenuProvider>,
    tooltip_provider: Option<TooltipProvider>,
    tip: crate::tooltip::Tip,
    commented: HashSet<String>,
    /// Run and debug marks, and a press on a breakpoint bar or marker.
    run: RunState,
    mark_press: Option<(MarkHit, (f64, f64))>,
    /// A press on a header piece, until it drags or lets go.
    header_press: Option<HeaderPress>,
    _flash: Option<Task<()>>,
    menu: Option<OpenMenu>,
    choice_menu: Option<(Entity<StitchMenu>, Subscription)>,
    /// What a right press landed on, for the menus that open on release.
    right_press: Option<Target>,
    /// The canvas's top left in the window, as last painted.
    window_origin: Rc<Cell<Point<Pixels>>>,
    focus: FocusHandle,
    _blink: Task<()>,
    _blur: Option<Subscription>,
    /// The drag's look, laid out again whenever its snap changes.
    frame: Option<(Frame, Vec<Item>)>,
    frame_easing: bool,
    settled_block: Option<BlockDrag>,
    settled_trash: bool,
    palette_landing: Option<PaletteLanding>,
    next_landing_id: u64,
    settle_timeout: Option<Task<()>>,
    /// The drag's gap, mouths and wrap widths easing (`Motion.dur(140)`).
    motion: Motion,
    duration_scale: f64,
    clock: BackgroundExecutor,
    born: Instant,
    /// Its name for assistive technology; "Blocks" unless a host sets one.
    pub accessible_name: Option<String>,
    /// The block a reader or the arrow keys are on.
    current: Option<String>,
    /// The arrow keys (not a press) chose it, so it shows a ring.
    keyboard_current: bool,
    /// The canvas has the keyboard, so the ring may show.
    ring: bool,
    /// A block lifted with Space, moving between drop targets.
    key_move: Option<key_move::KeyMove>,
    /// The last thing said to a reader (a live region).
    announcement: Option<String>,
}

#[derive(Default)]
struct Motion {
    shifts: Behaviors,
    mouths: Behaviors,
    widths: Behaviors,
}

impl Motion {
    fn new(scale: f64) -> Self {
        let dur = (140.0 * scale).round();
        Self {
            shifts: Behaviors::new(dur),
            mouths: Behaviors::new(dur),
            widths: Behaviors::new(dur),
        }
    }
    fn running(&self, now: f64) -> bool {
        self.shifts.running(now) || self.mouths.running(now) || self.widths.running(now)
    }
}

impl EventEmitter<CanvasEvent> for StitchCanvas {}

impl StitchCanvas {
    /// A canvas `w` by `h` with document (0, 0) at `origin` in the view.
    pub fn new(
        kit: Rc<Kit>,
        registry: Rc<Registry>,
        doc: Document,
        (w, h): (f64, f64),
        origin: (f64, f64),
        cx: &mut Context<Self>,
    ) -> Self {
        // The caret blinks while a field is typed into.
        let blink = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BLINK).await;
                let alive = this.update(cx, |this, cx| {
                    if this.typing.is_some() {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        let mut c = Self {
            kit,
            registry,
            doc: Document::default(),
            document_generation: 0,
            strands: vec![],
            view: View {
                content_x: WORLD_PAD - origin.0,
                content_y: WORLD_PAD - origin.1,
                width: w,
                height: h,
                ..View::default()
            },
            scroll: SmoothScroll::default(),
            zoom: Zoom::default(),
            last_frame: None,
            hovered: None,
            held: None,
            pan_press: None,
            drag: None,
            hovered_chip: None,
            held_value: None,
            row_press: None,
            zoom_press: None,
            value_drag: None,
            palette: None,
            palette_locked: false,
            palette_factories: PaletteFactories::default(),
            trash_target: None,
            pointer_at: (0.0, 0.0),
            cards: vec![],
            card_items: vec![],
            connector_items: vec![],
            comment_drag: None,
            button_press: None,
            value_items: vec![],
            collections: vec![],
            _collection_events: vec![],
            over_leaf: false,
            typing: None,
            text_editor: None,
            settings_dialog: None,
            block_settings_locked: false,
            menu_setup: MenuSetup::default(),
            block_menu_provider: None,
            tooltip_provider: None,
            tip: Default::default(),
            commented: HashSet::new(),
            run: RunState::default(),
            mark_press: None,
            header_press: None,
            _flash: None,
            menu: None,
            choice_menu: None,
            right_press: None,
            window_origin: Rc::default(),
            focus: cx.focus_handle(),
            _blink: blink,
            _blur: None,
            frame: None,
            frame_easing: false,
            settled_block: None,
            settled_trash: false,
            palette_landing: None,
            next_landing_id: 0,
            settle_timeout: None,
            motion: Motion::default(),
            duration_scale: 1.0,
            clock: cx.background_executor().clone(),
            born: cx.background_executor().now(),
            accessible_name: None,
            current: None,
            keyboard_current: false,
            ring: false,
            key_move: None,
            announcement: None,
        };
        c.set_document(doc);
        c
    }

    /// The host's document after an edit (or anything else).
    pub fn set_document(&mut self, doc: Document) {
        let same_blocks = self.doc.strands == doc.strands;
        if self.key_move_document(same_blocks) {
            self.doc = doc;
            self.lay_out();
            return;
        }
        let confirms_drop = match &self.palette_landing {
            Some(landing) => landing.confirmed(&doc),
            None => self.doc.strands != doc.strands || self.doc.floating != doc.floating,
        };
        let previous_drag = self.drag.take().filter(|drag| {
            let source = |doc: &Document| doc.strands.iter().position(|s| s["id"] == drag.strand);
            source(&self.doc)
                .zip(source(&doc))
                .is_some_and(|(old, new)| self.doc.strands[old] == doc.strands[new])
        });
        self.doc = doc;
        if let Some(previous) = previous_drag {
            self.lay_out();
            if let Some(mut drag) = self.drag_from_held() {
                let (x, y) = self.world(self.pointer_at);
                drag.snap = previous.snap;
                drag.move_to(x, y);
                if self.trash_target.is_some() && !self.contains(self.pointer_at) {
                    drag.snap = None;
                }
                self.drag = Some(drag);
                self.refresh_frame();
                return;
            }
        }
        if self.settle_timeout.is_some() && !confirms_drop {
            self.lay_out();
            return;
        }
        self.clear_settle();
        self.drag = None;
        self.held = None;
        self.pan_press = None;
        self.held_value = None;
        self.row_press = None;
        self.value_drag = None;
        self.palette = None;
        self.comment_drag = None;
        self.button_press = None;
        // The fields are built again, so none keeps the keyboard.
        self.typing = None;
        // A new document lands where it is, without easing.
        self.motion = Motion::new(self.duration_scale);
        self.lay_out();
    }

    /// Opens another document and cancels gestures and outstanding drops in this one.
    pub fn switch_document(&mut self, doc: Document, cx: &mut Context<Self>) {
        self.document_generation += 1;
        self.key_move = None;
        self.drag = None;
        self.zoom_press = None;
        self.clear_settle();
        self.set_document(doc);
        cx.notify();
    }

    fn clear_settle(&mut self) {
        self.settle_timeout = None;
        self.settled_block = None;
        self.settled_trash = false;
        self.palette_landing = None;
        self.frame = None;
        self.frame_easing = false;
        self.value_items.clear();
    }

    fn arm_settle(&mut self, cx: &mut Context<Self>) {
        self.settle_timeout = Some(cx.spawn(async |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.clear_settle();
                this.motion = Motion::new(this.duration_scale);
                cx.notify();
            });
        }));
    }

    /// The host's menu entries and options (`BlockRegistry.blockMenu`,
    /// `canvasMenu`, `offerClear`, `canPaste`, ...).
    pub fn set_menu_setup(&mut self, setup: MenuSetup) {
        self.menu_setup = setup;
    }

    /// Supplies the block-specific host rows when the menu opens.
    /// Passing None restores the static rows from MenuSetup.
    pub fn set_block_menu_provider(&mut self, provider: Option<BlockMenuProvider>) {
        self.block_menu_provider = provider;
    }

    /// Sets the canvas tooltips' text: called with the piece and Qt's
    /// English text, it returns the text to show (translated), or None to
    /// show nothing. Without one the English text shows.
    pub fn set_tooltip_provider(&mut self, provider: Option<TooltipProvider>) {
        self.tooltip_provider = provider;
    }

    /// The canvas tooltip showing now, once its delay has passed.
    pub fn shown_tooltip(&self) -> Option<&str> {
        self.tip.shown()
    }

    /// Points the tooltip at what sits under `at` (view pixels), or hides it.
    fn hover_tip(&mut self, at: Option<(f64, f64)>, cx: &mut Context<Self>) {
        let target = at.and_then(|at| {
            let (x, y) = self.world(at);
            let nodes: Vec<&Node> = self.strands.iter().map(|s| &s.node).collect();
            let target = blockstitch_view::tips::tip_at(&nodes, x, y)?;
            let strand = self.run.strand_mark.as_ref().map(|m| m.text.as_str());
            let english = target.default_text(strand);
            let text = match &self.tooltip_provider {
                Some(provider) => provider(&target, english.as_deref()),
                None => english,
            }?;
            let o = self.window_origin.get();
            let point = o + point(px(at.0 as f32), px(at.1 as f32));
            Some((text, point, target.delay()))
        });
        self.tip.hover(target, |c: &mut Self| &mut c.tip, cx);
    }

    /// The blocks with a comment, whose menu offers "Comment".
    pub fn set_commented(&mut self, ids: HashSet<String>) {
        self.commented = ids;
    }

    /// Running, paused and marked blocks from the host's run diagnostics
    /// (`BlockCanvas.runMarks`).
    pub fn set_run_marks(&mut self, marks: &CanvasMarks, cx: &mut Context<Self>) {
        self.run.running = marks.running_ids.iter().cloned().collect();
        self.run.paused = marks.paused_ids.iter().cloned().collect();
        self.run.marks = marks.block_marks.clone();
        self.repaint();
        cx.notify();
    }

    /// The blocks with a breakpoint (`BlockCanvas.breakpointIds`).
    pub fn set_breakpoints(&mut self, ids: HashSet<String>, cx: &mut Context<Self>) {
        self.run.breakpoints = ids;
        self.repaint();
        cx.notify();
    }

    /// Badges a strand's first block, or clears it with None
    /// (`BlockCanvas.markedStrandId` with `BlockRegistry.strandMark`).
    pub fn set_marked_strand(&mut self, mark: Option<StrandMark>, cx: &mut Context<Self>) {
        if self.run.strand_mark != mark {
            self.run.strand_mark = mark;
            self.repaint();
            cx.notify();
        }
    }

    /// Where block `id`'s row icon sits, in view pixels.
    pub fn block_icon(&self, id: &str) -> Option<(f64, f64)> {
        fn find(node: &Node, ox: f64, oy: f64, id: &str) -> Option<(f64, f64)> {
            let (x, y) = (ox + node.x, oy + node.y);
            if matches!(&node.kind, Kind::Block { id: b, .. } if b == id) {
                let (ix, iy) = blockstitch_view::marks::row_icon(node)?;
                return Some((x + ix, y + iy));
            }
            node.children.iter().find_map(|c| find(c, x, y, id))
        }
        let (wx, wy) = self
            .strands
            .iter()
            .find_map(|s| find(&s.node, 0.0, 0.0, id))?;
        let k = self.zoom.zoom;
        Some((wx * k - self.view.content_x, wy * k - self.view.content_y))
    }

    /// The first laid-out piece whose kind passes `pred`, as (x, y, w, h) in
    /// view pixels.
    pub fn node_rect(&self, pred: impl Fn(&Kind) -> bool) -> Option<(f64, f64, f64, f64)> {
        fn find(
            node: &Node,
            ox: f64,
            oy: f64,
            pred: &dyn Fn(&Kind) -> bool,
        ) -> Option<(f64, f64, f64, f64)> {
            let (x, y) = (ox + node.x, oy + node.y);
            if pred(&node.kind) {
                return Some((x, y, node.w, node.h));
            }
            node.children.iter().find_map(|c| find(c, x, y, pred))
        }
        let (x, y, w, h) = self
            .strands
            .iter()
            .find_map(|s| find(&s.node, 0.0, 0.0, &pred))?;
        let k = self.zoom.zoom;
        Some((
            x * k - self.view.content_x,
            y * k - self.view.content_y,
            w * k,
            h * k,
        ))
    }

    /// The marks shown now.
    pub fn run_state(&self) -> &RunState {
        &self.run
    }

    /// Outlines block `id` for a moment (`CanvasState.flash`).
    pub fn flash(&mut self, id: &str, cx: &mut Context<Self>) {
        self.run.flash = Some(id.into());
        self.repaint();
        cx.notify();
        let wait = self.clock.timer(FLASH);
        self._flash = Some(cx.spawn(async move |this, cx| {
            wait.await;
            let _ = this.update(cx, |this, cx| {
                this.run.flash = None;
                this.repaint();
                cx.notify();
            });
        }));
    }

    /// Scrolls block `id` into view and outlines it
    /// (`BlockCanvas.revealInstruction`). False when no block has that id.
    pub fn reveal_instruction(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let mut found = None;
        for s in &self.strands {
            s.node.walk(0.0, 0.0, &mut |n, x, y| {
                if found.is_none()
                    && let Kind::Block { id: block, .. } = &n.kind
                    && block == id
                {
                    found = Some((x, y, n.w, n.h));
                }
            });
        }
        let Some((x, y, w, h)) = found else {
            return false;
        };
        let k = self.zoom.zoom;
        let center_x = (x + w.min(self.view.width / k) / 2.0) * k;
        let center_y = (y + h.min(60.0) / 2.0) * k;
        let (left, top) = (
            center_x - self.view.width / 2.0,
            center_y - self.view.height / 2.0,
        );
        self.zoom.glide = None;
        self.scroll
            .scroll_to(&mut self.view, left, top, true, 0.0, 0.0);
        self.last_frame = None;
        self.flash(id, cx);
        true
    }

    /// Stops a flash early.
    pub fn clear_flash(&mut self, cx: &mut Context<Self>) {
        self._flash = None;
        if self.run.flash.take().is_some() {
            self.repaint();
            cx.notify();
        }
    }

    /// A press, drag or release on a header's branch piece or parameter,
    /// which `BlockDragArea` sends as a palette drag or a tap. True when it
    /// took the pointer.
    fn header_pointer(&mut self, p: &Pointer, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match *p {
            Pointer::Down {
                at,
                inside: true,
                button: MouseButton::Left,
                ..
            } => {
                let refs = self.refs();
                let nodes = self.board_nodes();
                let board = Board {
                    strands: &refs,
                    nodes: &nodes,
                    origin: (WORLD_PAD, WORLD_PAD),
                };
                let (x, y) = self.world(at);
                let Some(source) = board.header_source(&self.layout(), x, y) else {
                    return false;
                };
                drop(refs);
                if !self.focus.is_focused(window) {
                    window.focus(&self.focus, cx);
                }
                self.commit(cx);
                self.header_press = Some(HeaderPress {
                    offset: (x - source.x, y - source.y),
                    source,
                    at,
                    dragging: false,
                });
                true
            }
            Pointer::Move { at, .. } => {
                let Some(press) = &mut self.header_press else {
                    return false;
                };
                let window_at = |p: (f64, f64)| {
                    let o = self.window_origin.get();
                    (p.0 + f64::from(o.x), p.1 + f64::from(o.y))
                };
                if !press.dragging {
                    if (at.0 - press.at.0).hypot(at.1 - press.at.1)
                        < blockstitch_view::drag::DRAG_THRESHOLD
                    {
                        return true;
                    }
                    press.dragging = true;
                    let (from, offset) = (press.at, press.offset);
                    let spec = self.header_spec(&self.header_press.as_ref().unwrap().source);
                    cx.emit(CanvasEvent::PaletteDragStarted {
                        spec,
                        at: window_at(from),
                        offset,
                    });
                }
                cx.emit(CanvasEvent::PaletteDragMoved(window_at(at)));
                true
            }
            Pointer::Up {
                at,
                button: MouseButton::Left,
                ..
            } => {
                let Some(press) = self.header_press.take() else {
                    return false;
                };
                let o = self.window_origin.get();
                if press.dragging {
                    cx.emit(CanvasEvent::PaletteDragEnded((
                        at.0 + f64::from(o.x),
                        at.1 + f64::from(o.y),
                    )));
                } else if let HeaderPiece::Branch(name) = press.source.kind {
                    cx.emit(CanvasEvent::RunBranchRequested {
                        strand: press.source.strand,
                        path: press.source.path,
                        name,
                    });
                }
                true
            }
            _ => false,
        }
    }

    /// The action button (no screen) under `at`, view pixels.
    fn action_button(&self, at: (f64, f64)) -> Option<ButtonClick> {
        let refs = self.refs();
        let nodes = self.board_nodes();
        let board = Board {
            strands: &refs,
            nodes: &nodes,
            origin: (WORLD_PAD, WORLD_PAD),
        };
        let (x, y) = self.world(at);
        let hit = value_drag::pick_row_control(&self.layout(), &board, x, y)?;
        let value_drag::RowControl::Action { at, action } = hit.target else {
            return None;
        };
        Some(ButtonClick {
            action,
            at,
            rect: (hit.x, hit.y, hit.width, hit.bottom - hit.y),
        })
    }

    /// The palette spec a header piece drags out (`BranchHeaderPreview`'s
    /// pvDrag, the header's `PaletteValue`s).
    fn header_spec(&self, source: &HeaderSource) -> Value {
        let header = self
            .doc
            .strands
            .iter()
            .find(|s| s["id"] == source.strand.as_str())
            .and_then(|s| {
                let blocks = s["instructions"].as_array()?;
                let (last, base) = source.path.split_last()?;
                blockstitch_view::drag::list_for(&self.layout(), blocks, base).get(last.index)
            });
        let block_id = header.map(|h| h["block_id"].clone()).unwrap_or(Value::Null);
        let def = block_id
            .as_str()
            .and_then(|id| self.doc.definitions.iter().find(|d| d["id"] == id));
        // InstructionBlock.customColor: the definition's, else the accent.
        let color = def
            .and_then(|d| d["color"].as_str())
            .filter(|c| !c.is_empty())
            .map_or_else(
                || theme("accent", self.kit.dark).to_string(),
                str::to_lowercase,
            );
        match &source.kind {
            HeaderPiece::Branch(name) => serde_json::json!({
                "kind": "branch",
                "color": color,
                "instruction": {"id": "palette-branch", "type": "RunBranch", "name": name},
            }),
            HeaderPiece::Param(value) => {
                let boolean = def
                    .and_then(|d| d["pieces"].as_array())
                    .into_iter()
                    .flatten()
                    .any(|p| {
                        p["kind"] == "Input"
                            && p["name"] == value["name"]
                            && p["value_type"] == "Bool"
                    });
                serde_json::json!({
                    "kind": "value",
                    "value": value,
                    "forceBoolean": boolean,
                    "color": color,
                    "originBlockId": block_id,
                })
            }
        }
    }

    /// The breakpoint bar or marker a click at `at` (view pixels) lands on.
    fn mark_at(&self, at: (f64, f64)) -> Option<MarkHit> {
        if self.run.breakpoints.is_empty() && self.run.marks.is_empty() {
            return None;
        }
        let (x, y) = self.world(at);
        mark_at(self.strands.iter().map(|s| &s.node), x, y)
    }

    /// The open right-click menu, if any.
    pub fn open_menu(&self) -> Option<Entity<StitchMenu>> {
        self.menu.as_ref().map(|m| m.entity.clone())
    }

    /// What a right click at `at` lands on.
    fn menu_target(&self, at: (f64, f64)) -> Target {
        if zoom_button_at(self.view.width, self.view.height, at.0, at.1).is_some() {
            return Target::Nothing;
        }
        let refs = self.refs();
        let nodes = self.board_nodes();
        let board = Board {
            strands: &refs,
            nodes: &nodes,
            origin: (WORLD_PAD, WORLD_PAD),
        };
        let (x, y) = self.world(at);
        let t = menus::target(&self.layout(), &board, x, y);
        if matches!(t, Target::Floating { .. }) {
            return t;
        }
        match comments::hit(&self.cards, x, y) {
            // The collapse button and the text keep a right click.
            Some((i, Part::Header)) => Target::Comment(self.cards[i].id.clone()),
            Some(_) => Target::Nothing,
            None => t,
        }
    }

    /// The card under view point `at`, unless a floating value is over it.
    fn card_at(&self, at: (f64, f64)) -> Option<(usize, Part)> {
        let (x, y) = self.world(at);
        let hit = comments::hit(&self.cards, x, y)?;
        let over_floating = self.strands.iter().any(|s| {
            let n = &s.node;
            matches!(n.kind, Kind::Floating { .. })
                && x >= n.x
                && y >= n.y
                && x < n.x + n.w
                && y < n.y + n.h
        });
        (!over_floating).then_some(hit)
    }

    /// Opens `target`'s menu at view point `at`, as `Menu.popup()` does.
    fn popup(
        &mut self,
        target: Target,
        at: (f64, f64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let has_comment = match &target {
            Target::Block { instruction, .. } => instruction["id"]
                .as_str()
                .is_some_and(|id| self.commented.contains(id)),
            _ => false,
        };
        let mut setup = Cow::Borrowed(&self.menu_setup);
        if let (
            Some(provider),
            Target::Block {
                strand,
                path,
                instruction,
            },
        ) = (&self.block_menu_provider, &target)
        {
            setup.to_mut().block_menu = provider(instruction, strand, path);
        }
        let rows = menus::menu(&target, &setup, has_comment);
        if rows.is_empty() {
            return;
        }
        // The menu takes the keyboard, so a field being typed in finishes.
        self.commit(cx);
        let o = self.window_origin.get();
        let pos = o + point(px(at.0 as f32), px(at.1 as f32));
        let items = rows.iter().map(|(m, _)| m.clone()).collect();
        let kit = self.kit.clone();
        let entity = cx.new(|cx| StitchMenu::new(kit, items, pos, window, cx));
        let events = cx.subscribe_in(
            &entity,
            window,
            |this, _, ev: &MenuEvent, window, cx| match ev {
                MenuEvent::Triggered(i) => {
                    let sent = this
                        .menu
                        .as_ref()
                        .and_then(|m| menus::sent(&m.target, &m.rows.get(*i)?.1));
                    if let Some(sent) = sent {
                        cx.emit(CanvasEvent::Menu(sent));
                    }
                }
                MenuEvent::Closed => {
                    this.menu = None;
                    window.focus(&this.focus, cx);
                    cx.notify();
                }
            },
        );
        self.menu = Some(OpenMenu {
            entity,
            target,
            rows,
            _events: events,
        });
        cx.notify();
    }

    /// Multiplies every duration, as `Motion.durationScale`: 0 is instant.
    pub fn set_duration_scale(&mut self, scale: f64) {
        self.duration_scale = scale;
        self.scroll.speed = scale;
        self.motion = Motion::new(scale);
    }

    /// Zooms around the viewport center without animation.
    pub fn set_zoom(&mut self, zoom: f64) {
        self.zoom_at_center(zoom, false);
    }

    fn zoom_at_center(&mut self, zoom: f64, smooth: bool) {
        let center = (self.view.width / 2.0, self.view.height / 2.0);
        self.zoom
            .zoom_at(&mut self.view, &mut self.scroll, center, zoom, smooth, None);
        self.last_frame = None;
    }

    fn activate_zoom_button(&mut self, button: usize) {
        if button == 2 {
            let center = (self.view.width / 2.0, self.view.height / 2.0);
            self.zoom.zoom_to(
                &mut self.view,
                &mut self.scroll,
                (WORLD_PAD, WORLD_PAD),
                center,
                1.0,
                true,
                None,
            );
            self.last_frame = None;
        } else {
            let step = if button == 0 { 0.1 } else { -0.1 };
            self.zoom_at_center(self.zoom.target() + step, true);
        }
    }

    /// Scrolls so document (0, 0) shows at `origin` in the view.
    pub fn show_origin(&mut self, origin: (f64, f64)) {
        self.view.content_x = WORLD_PAD * self.zoom.zoom - origin.0;
        self.view.content_y = WORLD_PAD * self.zoom.zoom - origin.1;
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    pub fn layout(&self) -> Layout<'_> {
        Layout {
            registry: &self.registry,
            measure: &self.kit.measure,
            variables: &self.doc.variables,
            lists: &self.doc.lists,
            dicts: &[],
            definitions: &self.doc.definitions,
            origin: Default::default(),
            look: None,
            trail: Default::default(),
        }
    }

    fn refs(&self) -> Vec<StrandRef<'_>> {
        self.doc
            .strands
            .iter()
            .map(|s| StrandRef {
                id: s["id"].as_str().unwrap_or(""),
                x: s["x"].as_f64().unwrap_or(0.0),
                y: s["y"].as_f64().unwrap_or(0.0),
                blocks: s["instructions"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default(),
            })
            .collect()
    }

    fn lay_out(&mut self) {
        let look = Look {
            lit: self.hovered_chip.clone(),
            target: self.palette.as_ref().and_then(|p| p.target_at.clone()),
            editing: self.typing.as_ref().and_then(|t| match &t.target {
                Writes::Leaf(l) => Some(Editing {
                    at: l.at.clone(),
                    text: t.field.display(),
                }),
                _ => None,
            }),
            instruction_editing: self.typing.as_ref().and_then(|t| match &t.target {
                Writes::Instruction { at, key, index, .. } => Some(InstructionEditing {
                    block: at.instruction["id"].as_str()?.into(),
                    key: key.clone(),
                    index: index.clone(),
                    text: t.field.display(),
                }),
                _ => None,
            }),
            ..Default::default()
        };
        let layout = Layout {
            look: Some(&look),
            ..self.layout()
        };
        let mut strands = vec![];
        let mut far = (WORLD_PAD, WORLD_PAD);
        for s in self.refs() {
            // A strand layout can't draw yet is left out rather than drawn wrong.
            let Ok(node) = layout.strand(s.id, s.x + WORLD_PAD, s.y + WORLD_PAD, s.blocks) else {
                continue;
            };
            far = (far.0.max(node.x + node.w), far.1.max(node.y + node.h));
            strands.push(Strand {
                node,
                items: vec![],
            });
        }
        // Floating values ride along as strands of their own, after the rest.
        for f in &self.doc.floating {
            if let Ok(node) = comments::floating(&layout, f, (WORLD_PAD, WORLD_PAD)) {
                far = (far.0.max(node.x + node.w), far.1.max(node.y + node.h));
                strands.push(Strand {
                    node,
                    items: vec![],
                });
            }
        }
        let world = (far.0 + WORLD_PAD, far.1 + WORLD_PAD);
        self.view.content_width = world.0 * self.zoom.zoom;
        self.view.content_height = world.1 * self.zoom.zoom;
        self.zoom.world = Some(world);
        if let Some(t) = &mut self.typing
            && !matches!(t.target, Writes::Comment { .. })
        {
            t.rect = None;
            t.expand = false;
            for s in &strands {
                s.node.walk(0.0, 0.0, &mut |n, x, y| {
                    if let Kind::Leaf { focused: true, .. }
                    | Kind::BoxLeaf { focused: true, .. }
                    | Kind::TextField { focused: true, .. } = n.kind
                    {
                        t.rect = Some((x, y, n.w, n.h));
                        t.expand = matches!(n.kind, Kind::Leaf { expand: true, .. });
                    }
                });
            }
        }
        self.strands = strands;
        self.repaint();
        self.lay_out_notes();
    }

    /// Lays the comment cards out and paints them and their lines.
    fn lay_out_notes(&mut self) {
        let kit = self.kit.clone();
        let painter = blockstitch_view::paint::Painter {
            registry: Some(&self.registry),
            ..kit.painter()
        };
        let layout = self.layout();
        // The comment being typed into sizes to its live text, which it draws itself.
        let writing = self.typing.as_ref().and_then(|t| match &t.target {
            Writes::Comment { id, .. } => Some((id.clone(), t.field.display())),
            _ => None,
        });
        let shown: Vec<Comment> = self
            .doc
            .comments
            .iter()
            .map(|c| {
                let mut c = c.clone();
                if let Some(d) = self.comment_drag.as_ref().filter(|d| d.id == c.id) {
                    (c.x, c.y) = d.at();
                }
                if let Some((_, text)) = writing.as_ref().filter(|(id, _)| *id == c.id) {
                    c.text = text.clone();
                }
                c
            })
            .collect();
        let cards: Vec<(Card, &Comment)> = shown
            .iter()
            .map(|c| {
                (
                    comments::card(&layout, &painter, c, (WORLD_PAD, WORLD_PAD)),
                    c,
                )
            })
            .collect();
        let nodes: Vec<Node> = self
            .strands
            .iter()
            .filter(|s| matches!(s.node.kind, Kind::Strand { .. }))
            .map(|s| s.node.clone())
            .collect();
        let connectors = comments::connectors(&painter, &cards, &nodes);
        let mut items = vec![];
        for (card, c) in &cards {
            if writing.as_ref().is_some_and(|(id, _)| *id == c.id) {
                let blank = Comment {
                    text: String::new(),
                    ..(*c).clone()
                };
                comments::paint_card(&layout, &painter, card, &blank, &mut items);
            } else {
                comments::paint_card(&layout, &painter, card, c, &mut items);
            }
        }
        let cards: Vec<Card> = cards.into_iter().map(|(c, _)| c).collect();
        if let Some(t) = &mut self.typing
            && let Writes::Comment { id, .. } = &t.target
        {
            t.rect = cards.iter().find(|c| &c.id == id).and_then(|c| c.body);
        }
        self.cards = cards;
        self.card_items = items;
        self.connector_items = connectors;
    }

    /// Paints every strand again, with the hovered block outlined.
    fn repaint(&mut self) {
        let kit = self.kit.clone();
        let painter = blockstitch_view::paint::Painter {
            registry: Some(&self.registry),
            ..kit.painter()
        };
        let hovered = self.hovered.clone();
        for s in &mut self.strands {
            self.run.apply(&mut s.node);
            let mut node = s.node.clone();
            if let Some(h) = &hovered {
                light(&mut node, h);
            }
            s.items.clear();
            painter.paint(&node, 0.0, 0.0, &mut s.items);
            // The field being typed into draws its own text, caret and selection.
            if let Some((x, y, _, _)) = self.typing.as_ref().and_then(|t| t.rect) {
                s.items.retain(|i| {
                    !matches!(i, Item::Text(t) if t.x == x && t.y == y && t.left_padding == LEAF_PAD)
                });
            }
        }
    }

    fn board_nodes(&self) -> Vec<Node> {
        self.strands.iter().map(|s| s.node.clone()).collect()
    }

    /// View pixels to world pixels.
    fn world(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let k = self.zoom.zoom;
        ((x + self.view.content_x) / k, (y + self.view.content_y) / k)
    }

    /// The block a press at `at` (view pixels) would pick up.
    pub fn pick_block(&self, at: (f64, f64)) -> Option<blockstitch_view::drag::Picked> {
        let refs = self.refs();
        let nodes = self.board_nodes();
        let board = Board {
            strands: &refs,
            nodes: &nodes,
            origin: (WORLD_PAD, WORLD_PAD),
        };
        let (x, y) = self.world(at);
        board.pick(&self.layout(), x, y)
    }

    /// The one-line field a click at `at` lands in.
    pub fn pick_leaf(&self, at: (f64, f64)) -> Option<LeafAt> {
        let refs = self.refs();
        let nodes = self.board_nodes();
        let board = Board {
            strands: &refs,
            nodes: &nodes,
            origin: (WORLD_PAD, WORLD_PAD),
        };
        let (x, y) = self.world(at);
        value_drag::pick_leaf(&self.layout(), &board, x, y)
    }

    fn pick_expand(&self, at: (f64, f64)) -> Option<Expand> {
        let refs = self.refs();
        let nodes = self.board_nodes();
        let board = Board {
            strands: &refs,
            nodes: &nodes,
            origin: (WORLD_PAD, WORLD_PAD),
        };
        let (x, y) = self.world(at);
        value_drag::pick_expand(&self.layout(), &board, x, y)
    }

    /// Opens `text` in the bigger editor over the canvas; Done edits `leaf`.
    pub fn open_text_editor(
        &mut self,
        leaf: LeafAt,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let model = Dialog::text(&text, leaf.monospace, false);
        self.show_text_dialog(Some(leaf), model, window, cx);
    }

    fn show_text_dialog(
        &mut self,
        leaf: Option<LeafAt>,
        model: Dialog,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let kit = self.kit.clone();
        let size = (self.view.width, self.view.height);
        let dialog = cx.new(|cx| StitchDialog::new(kit, model, size, cx));
        let sub = cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, _, ev: &DialogEvent, window, cx| {
                let DialogEvent::Signal(s) = ev;
                match s {
                    Signal::TextAccepted(text) => {
                        if let Some(edit) = leaf.as_ref().and_then(|l| l.commit(text)) {
                            cx.emit(CanvasEvent::Value(edit));
                        }
                    }
                    Signal::Accepted | Signal::Rejected => {
                        this.text_editor = None;
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }
                    _ => {}
                }
            },
        );
        self.text_editor = Some((dialog, sub));
        cx.notify();
    }

    /// The open text editor, if any.
    pub fn text_editor(&self) -> Option<Entity<StitchDialog>> {
        self.text_editor.as_ref().map(|e| e.0.clone())
    }

    /// Keeps a settings draft open so it can report why an apply was refused.
    pub fn set_block_settings_locked(&mut self, locked: bool) {
        self.block_settings_locked = locked;
    }

    pub fn settings_dialog(&self) -> Option<Entity<StitchDialog>> {
        self.settings_dialog
            .as_ref()
            .map(|(dialog, _)| dialog.clone())
    }

    fn settings_definition(&self, instruction: &Value) -> Option<&Value> {
        let block = instruction["block_id"].as_str()?;
        self.doc.definitions.iter().find(|def| def["id"] == block)
    }

    fn reporter_at(&self, location: &value_drag::Location) -> Option<&Value> {
        match location {
            value_drag::Location::Field { .. } => {
                value_drag::value_at(&self.layout(), &self.doc.strands, location)
            }
            value_drag::Location::Floating { floating_id, path } => {
                let floating = self
                    .doc
                    .floating
                    .iter()
                    .find(|value| &value.id == floating_id)?;
                value_drag::value_argument(&floating.value, path)
            }
        }
    }

    fn open_block_settings(
        &mut self,
        target: SettingsTarget,
        button: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.block_settings_locked {
            return;
        }
        let before = match &target {
            SettingsTarget::Statement(at) => &at.instruction,
            SettingsTarget::Reporter(location) => {
                let Some(reporter) = self.reporter_at(location) else {
                    return;
                };
                reporter
            }
        };
        let Some(definition) = self.settings_definition(before) else {
            return;
        };
        let Some((draft, dialog)) = SettingsDraft::open(definition, button, before) else {
            return;
        };
        let generation = self.document_generation;
        let block_id = before["block_id"].clone();
        let size = (self.view.width, self.view.height);
        let kit = self.kit.clone();
        let dialog = cx.new(|cx| {
            let mut dialog = StitchDialog::new(kit, dialog, size, cx);
            dialog.reporter_context = Some(ReporterContext {
                registry: self.registry.clone(),
                definitions: self.doc.definitions.clone(),
                variables: self.doc.variables.clone(),
                lists: self.doc.lists.clone(),
                dicts: vec![],
            });
            dialog
        });
        let sub = cx.subscribe_in(
            &dialog,
            window,
            move |this, dialog, event: &DialogEvent, window, cx| {
                match event {
                    DialogEvent::Signal(Signal::ApplyRequested(Value::Object(changes)))
                        if !changes.is_empty() =>
                    {
                        let result = (|| {
                            let changed = "The block changed. Reopen its settings.";
                            if this.block_settings_locked || generation != this.document_generation
                            {
                                return Err(changed);
                            }
                            let apply = |current: &Value| {
                                if current["block_id"] != block_id {
                                    return Err(changed);
                                }
                                let definition =
                                    this.settings_definition(current).ok_or(changed)?;
                                draft.apply(definition, current, changes)
                            };
                            match &target {
                                SettingsTarget::Statement(at) => {
                                    let mut current =
                                        this.current_instruction(at).ok_or(changed)?;
                                    Ok(apply(&current.instruction)?.map(|instruction| {
                                        current.instruction = instruction;
                                        CanvasEvent::InstructionEdited(current)
                                    }))
                                }
                                SettingsTarget::Reporter(location) => {
                                    let value = this
                                        .reporter_at(location)
                                        .filter(|value| value["kind"] == "Call")
                                        .ok_or(changed)?;
                                    Ok(apply(value)?.map(|value| {
                                        CanvasEvent::Value(ValueEdit::ValueReplaced {
                                            location: location.clone(),
                                            value,
                                        })
                                    }))
                                }
                            }
                        })();
                        match result {
                            Ok(Some(edit)) => cx.emit(edit),
                            Ok(None) => {}
                            Err(error) => {
                                dialog.update(cx, |d, cx| {
                                    d.dialog.fail(error);
                                    cx.notify();
                                });
                                return;
                            }
                        }
                    }
                    DialogEvent::Signal(
                        Signal::ApplyRequested(_) | Signal::Rejected | Signal::Accepted,
                    ) => {}
                    _ => return,
                }
                this.settings_dialog = None;
                window.focus(&this.focus, cx);
                cx.notify();
            },
        );
        self.settings_dialog = Some((dialog, sub));
        cx.notify();
    }

    /// The text position nearest view point `at` in the field being typed into.
    fn leaf_position(&self, at: (f64, f64), window: &mut Window) -> usize {
        if let Some((lines, origin, size)) = self.area_lines() {
            let (x, y) = self.world(at);
            let mono = self.typing.as_ref().is_some_and(Typing::monospace);
            let lh = self.kit.painter().font_in(mono, size, NORMAL).height.ceil();
            let line = (((y - origin.1) / lh).floor().max(0.0) as usize).min(lines.count() - 1);
            let width = |s: &str| self.kit.measure.area_width(s, size, mono);
            return lines.at_x(line, x - origin.0, &width);
        }
        let Some(t) = &self.typing else { return 0 };
        let Some((x, ..)) = t.rect else { return 0 };
        let text = t.field.display();
        let runs = [crate::controls::run(text.len(), NORMAL, gpui::black())];
        let line = window
            .text_system()
            .layout_line(&text, px(LEAF_TEXT as f32), &runs, None);
        let dx = self.world(at).0 - x - LEAF_PAD;
        let i = line.closest_index_for_x(px(dx as f32));
        utf16_of(&text, i).min(t.field.edit.len())
    }

    /// Sends what the field being typed into now holds, and lets it go.
    fn commit(&mut self, cx: &mut Context<Self>) {
        let Some(mut t) = self.typing.take() else {
            return;
        };
        t.field.commit_preedit();
        let typed = t.field.edit.text();
        match t.target {
            Writes::Leaf(l) => {
                if let Some(edit) = l.commit(&typed) {
                    cx.emit(CanvasEvent::Value(edit));
                }
            }
            Writes::Instruction {
                at,
                key,
                index,
                text,
            } => {
                if typed != text
                    && let Some(mut at) = self.current_instruction(&at)
                {
                    at.set_text(&key, index.as_ref(), typed);
                    cx.emit(CanvasEvent::InstructionEdited(at));
                }
            }
            Writes::Comment { id, text } => {
                if typed != text {
                    cx.emit(CanvasEvent::Note(NoteEdit::CommentEdited {
                        comment: id,
                        text: typed,
                    }));
                }
            }
        }
        self.lay_out();
        cx.notify();
    }

    /// The field's text changed: lay it out again and show the caret.
    fn typed(&mut self, cx: &mut Context<Self>) {
        if let Some(t) = &mut self.typing {
            t.field.shown = Some(Instant::now());
        }
        self.lay_out();
        self.follow_cursor();
        cx.notify();
    }

    /// Scrolls a text box to keep the cursor's line in view, as BoxLeaf's
    /// `onCursorRectangleChanged` moves its Flickable.
    fn follow_cursor(&mut self) {
        let line = self
            .area_lines()
            .zip(self.typing.as_ref())
            .map(|((l, _, _), t)| l.line_of(t.field.caret()));
        let Some(t) = &mut self.typing else { return };
        let lh = self
            .kit
            .painter()
            .font_in(t.monospace(), BOX_TEXT, NORMAL)
            .height
            .ceil();
        let (Some(line), Writes::Leaf(_), Some((_, _, _, h))) = (line, &t.target, t.rect) else {
            return;
        };
        let top = line as f64 * lh;
        let view = h - 2.0;
        if top < t.scroll {
            t.scroll = top;
        } else if top + lh + 12.0 > t.scroll + view {
            t.scroll = top + lh + 12.0 - view;
        }
    }

    /// How far the text box being typed into is scrolled.
    pub fn box_scroll(&self) -> Option<f64> {
        let t = self.typing.as_ref()?;
        matches!(t.target, Writes::Leaf(_))
            .then_some(t.scroll)
            .filter(|_| t.multiline())
    }

    /// A press on a field: focus it, then place the caret or select.
    fn press_leaf(
        &mut self,
        target: Writes,
        at: (f64, f64),
        count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let same = |t: &Typing| match (&t.target, &target) {
            (Writes::Leaf(a), Writes::Leaf(b)) => a.at == b.at,
            (Writes::Comment { id: a, .. }, Writes::Comment { id: b, .. }) => a == b,
            (
                Writes::Instruction {
                    at: a,
                    key: ka,
                    index: ia,
                    ..
                },
                Writes::Instruction {
                    at: b,
                    key: kb,
                    index: ib,
                    ..
                },
            ) => a.instruction["id"] == b.instruction["id"] && ka == kb && ia == ib,
            _ => false,
        };
        if self.typing.as_ref().is_none_or(|t| !same(t)) {
            self.commit(cx);
            let (text, multiline) = match &target {
                Writes::Leaf(l) => (l.text.clone(), l.multiline),
                Writes::Instruction { text, .. } => (text.clone(), false),
                Writes::Comment { text, .. } => (text.clone(), true),
            };
            self.typing = Some(Typing {
                field: FieldState {
                    edit: LineEdit::new(&text),
                    multiline,
                    ..FieldState::default()
                },
                target,
                rect: None,
                area: Area::default(),
                expand: false,
                scroll: 0.0,
            });
            self.hovered = None;
            self.hovered_chip = None;
            self.lay_out();
        }
        window.focus(&self.focus, cx);
        let pos = self.leaf_position(at, window);
        let shift = window.modifiers().shift;
        if let Some(t) = &mut self.typing {
            t.field.commit_preedit();
            t.area.forget();
            match count {
                2 => t.field.edit.select_word_at(pos),
                n if n >= 3 => t.field.edit.key(Key::SelectAll, false),
                _ => t.field.edit.move_cursor(pos, shift),
            }
            t.field.selecting = true;
        }
        self.typed(cx);
    }

    fn key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.key_move.is_some() {
            let k = &ev.keystroke;
            if !k.modifiers.modified() && self.key_move_key(&k.key, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if self.typing.as_ref().is_some_and(Typing::multiline) {
            if self.area_key(ev, cx) {
                cx.stop_propagation();
            }
            return;
        }
        let Some(t) = &mut self.typing else {
            let k = &ev.keystroke;
            if !k.modifiers.modified() && self.block_key(&k.key, window, cx) {
                cx.stop_propagation();
            }
            return;
        };
        if ev.keystroke.key == "enter"
            && ev.keystroke.modifiers.shift
            && t.expand
            && t.field.preedit.is_none()
            && let Writes::Leaf(leaf) = &t.target
        {
            // Shift+Enter starts a second line, in the bigger editor.
            let leaf = leaf.clone();
            let mut lines = t.field.edit.clone();
            lines.insert("\n");
            self.commit(cx);
            self.open_text_editor(leaf, lines.text(), window, cx);
        } else if ev.keystroke.key == "enter" && t.field.preedit.is_none() {
            self.commit(cx);
        } else if t.field.key(ev, cx) {
            self.typed(cx);
        } else {
            return;
        }
        cx.stop_propagation();
    }

    /// A pick's request, with the block holding the slot as it is now.
    fn pick_request(
        &self,
        location: value_drag::Location,
        action: String,
        value: Value,
        (x, y, w, h): (f64, f64, f64, f64),
    ) -> PickRequest {
        let instruction = match &location {
            value_drag::Location::Field {
                strand_id, index, ..
            } => self
                .refs()
                .into_iter()
                .find(|s| s.id == strand_id)
                .and_then(|strand| {
                    let (last, base) = index.split_last()?;
                    let list =
                        blockstitch_view::drag::list_for(&self.layout(), strand.blocks, base);
                    Some(value_drag::InstructionAt {
                        strand: strand_id.clone(),
                        path: index.clone(),
                        instruction: list.get(last.index)?.clone(),
                    })
                }),
            value_drag::Location::Floating { .. } => None,
        };
        let k = self.zoom.zoom;
        let origin = self.window_origin.get();
        let anchor = (
            f64::from(origin.x) + x * k - self.view.content_x,
            f64::from(origin.y) + y * k - self.view.content_y,
            w * k,
            h * k,
        );
        PickRequest {
            kind: value["kind"].as_str().unwrap_or_default().to_string(),
            action,
            location,
            value,
            instruction,
            anchor,
        }
    }

    fn current_instruction(
        &self,
        original: &value_drag::InstructionAt,
    ) -> Option<value_drag::InstructionAt> {
        let strand = self.refs().into_iter().find(|s| s.id == original.strand)?;
        let (last, base) = original.path.split_last()?;
        let siblings = blockstitch_view::drag::list_for(&self.layout(), strand.blocks, base);
        let instruction = siblings.get(last.index)?;
        if original.instruction["id"] != instruction["id"] {
            return None;
        }
        Some(value_drag::InstructionAt {
            instruction: instruction.clone(),
            strand: original.strand.clone(),
            path: original.path.clone(),
        })
    }

    fn press_row_control(
        &mut self,
        at: (f64, f64),
        count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use blockstitch_view::popups::MenuItem;
        use value_drag::RowControl;

        let refs = self.refs();
        let nodes = self.board_nodes();
        let board = Board {
            strands: &refs,
            nodes: &nodes,
            origin: (WORLD_PAD, WORLD_PAD),
        };
        let (x, y) = self.world(at);
        let Some(choice) = value_drag::pick_row_control(&self.layout(), &board, x, y) else {
            return false;
        };
        if let RowControl::TextField {
            at: address,
            key,
            index,
            text,
            ..
        } = choice.target
        {
            self.press_leaf(
                Writes::Instruction {
                    at: address,
                    key,
                    index,
                    text,
                },
                at,
                count,
                window,
                cx,
            );
            return true;
        }
        // An action button clicks on release, unless the canvas pans first.
        if let RowControl::Action { .. } = choice.target {
            return false;
        }
        self.commit(cx);
        if let RowControl::Screen {
            at: address,
            button,
        } = choice.target
        {
            self.row_press = Some(RowPress::new(
                at,
                PressedRow::Settings(SettingsTarget::Statement(address), button),
            ));
            return true;
        }
        if let RowControl::ReporterScreen { location, button } = choice.target {
            self.row_press = Some(RowPress::new(
                at,
                PressedRow::Settings(SettingsTarget::Reporter(location), button),
            ));
            return true;
        }
        if let RowControl::KeyCapture(location) = choice.target {
            self.row_press = Some(RowPress::new(at, PressedRow::Key(location)));
            return true;
        }
        // A pick clicks on release, as its TapHandler does.
        if let RowControl::Pick {
            location,
            action,
            value,
            ..
        } = choice.target
        {
            let rect = (choice.x, choice.y, choice.width, choice.bottom - choice.y);
            self.row_press = Some(RowPress::new(
                at,
                PressedRow::Pick {
                    location,
                    action,
                    value,
                    rect,
                },
            ));
            return true;
        }
        if let RowControl::RemoveComponent { mut at, component } = choice.target {
            component.set(&mut at.instruction, false);
            cx.emit(CanvasEvent::InstructionEdited(at));
            return true;
        }
        if choice.choices.is_empty() {
            return true;
        }
        let pos = self.window_origin.get()
            + point(
                px((choice.x * self.zoom.zoom - self.view.content_x) as f32),
                px((choice.bottom * self.zoom.zoom - self.view.content_y) as f32),
            );
        let items = choice
            .choices
            .iter()
            .map(|option| MenuItem {
                text: option.label.clone(),
                enabled: true,
                ..MenuItem::default()
            })
            .collect();
        let kit = self.kit.clone();
        let entity = cx.new(|cx| StitchMenu::new(kit, items, pos, window, cx));
        let events = cx.subscribe_in(
            &entity,
            window,
            move |this, _, ev: &MenuEvent, window, cx| match ev {
                MenuEvent::Triggered(index) => {
                    let value = choice.choices[*index].value.clone();
                    let edit = match &choice.target {
                        RowControl::Instruction { at, key, index } => {
                            let Some(mut at) = this.current_instruction(at) else {
                                return;
                            };
                            at.set_text(key, index.as_ref(), value);
                            CanvasEvent::InstructionEdited(at)
                        }
                        RowControl::Components { at, options } => {
                            let Some(mut at) = this.current_instruction(at) else {
                                return;
                            };
                            options[*index].set(&mut at.instruction, true);
                            CanvasEvent::InstructionEdited(at)
                        }
                        RowControl::RemoveComponent { .. }
                        | RowControl::TextField { .. }
                        | RowControl::KeyCapture(_)
                        | RowControl::Screen { .. }
                        | RowControl::ReporterScreen { .. }
                        | RowControl::Pick { .. }
                        | RowControl::Action { .. } => {
                            return;
                        }
                        RowControl::Value(location) => CanvasEvent::Value(ValueEdit::ValueEdited {
                            location: location.clone(),
                            text: value,
                        }),
                    };
                    cx.emit(edit);
                }
                MenuEvent::Closed => {
                    this.choice_menu = None;
                    window.focus(&this.focus, cx);
                    cx.notify();
                }
            },
        );
        self.choice_menu = Some((entity, events));
        cx.notify();
        true
    }

    /// The value block a press at `at` would pick up.
    fn pick_value(&self, at: (f64, f64)) -> Option<SlotRect> {
        let refs = self.refs();
        let nodes = self.board_nodes();
        let board = Board {
            strands: &refs,
            nodes: &nodes,
            origin: (WORLD_PAD, WORLD_PAD),
        };
        let (x, y) = self.world(at);
        value_drag::pick(&self.layout(), &board, x, y)
    }

    /// Every value slot as the value drag lays the canvas out now.
    fn value_slots(&self, d: &ValueDrag) -> Vec<SlotRect> {
        let refs = self.refs();
        let board = Board {
            strands: &refs,
            nodes: &[],
            origin: (WORLD_PAD, WORLD_PAD),
        };
        let look = d.look();
        let Ok(mut nodes) = value_drag::lay_out(&self.layout(), &board, &look) else {
            return vec![];
        };
        let floating = comments::lay_out_floating(
            &self.layout(),
            &self.doc.floating,
            (WORLD_PAD, WORLD_PAD),
            Some(&look),
        );
        nodes.extend(floating.unwrap_or_default());
        let board = Board {
            nodes: &nodes,
            ..board
        };
        value_drag::slots(&self.layout(), &board)
    }

    /// Paints the value drag as it looks now.
    fn refresh_value(&mut self, hide_ghost: bool) {
        let Some(d) = &self.value_drag else {
            self.value_items.clear();
            return;
        };
        let refs = self.refs();
        let board = Board {
            strands: &refs,
            nodes: &[],
            origin: (WORLD_PAD, WORLD_PAD),
        };
        let layout = self.layout();
        let look = d.look();
        let (Ok(mut strands), Ok(ghost), Ok(floating)) = (
            value_drag::lay_out(&layout, &board, &look),
            d.ghost_node(&layout),
            comments::lay_out_floating(
                &layout,
                &self.doc.floating,
                (WORLD_PAD, WORLD_PAD),
                Some(&look),
            ),
        ) else {
            return;
        };
        strands.extend(floating);
        if hide_ghost
            && let value_drag::Location::Floating { floating_id, path } = &d.source.location
            && path.is_empty()
        {
            strands
                .retain(|node| !matches!(&node.kind, Kind::Floating { id } if id == floating_id));
        }
        let painter = blockstitch_view::paint::Painter {
            registry: Some(&self.registry),
            ..self.kit.painter()
        };
        let mut items = vec![];
        if hide_ghost {
            for strand in &strands {
                painter.paint(strand, 0.0, 0.0, &mut items);
            }
        } else {
            painter.paint_value_frame(&ValueFrame { strands, ghost }, &mut items);
        }
        self.value_items = items;
    }

    fn pick(&self, at: (f64, f64)) -> Option<blockstitch_view::drag::Picked> {
        let refs = self.refs();
        let nodes = self.board_nodes();
        let board = Board {
            strands: &refs,
            nodes: &nodes,
            origin: (WORLD_PAD, WORLD_PAD),
        };
        let (x, y) = self.world(at);
        board.pick(&self.layout(), x, y)
    }

    /// The block lit under the pointer at `at` (view pixels).
    fn pick_hover(&self, at: (f64, f64)) -> Option<blockstitch_view::drag::Hover> {
        let refs = self.refs();
        let nodes = self.board_nodes();
        let board = Board {
            strands: &refs,
            nodes: &nodes,
            origin: (WORLD_PAD, WORLD_PAD),
        };
        // A breakpoint bar or marker takes hover from its block.
        if self.mark_at(at).is_some() {
            return None;
        }
        let (x, y) = self.world(at);
        board.hover(x, y)
    }

    /// The value chip outlined under the pointer at `at` (view pixels).
    fn pick_hover_chip(&self, at: (f64, f64)) -> Option<blockstitch_view::layout::ChipAt> {
        if self.mark_at(at).is_some() {
            return None;
        }
        let refs = self.refs();
        let nodes = self.board_nodes();
        let board = Board {
            strands: &refs,
            nodes: &nodes,
            origin: (WORLD_PAD, WORLD_PAD),
        };
        let (x, y) = self.world(at);
        value_drag::hover_chip(&board, x, y)
    }

    /// What the pointer did, in view pixels.
    pub fn pointer(&mut self, p: &Pointer, window: &mut Window, cx: &mut Context<Self>) {
        if let Pointer::Move { at, .. } = *p {
            self.pointer_at = at;
        }
        // Tooltips show over an idle canvas and go on any press.
        let idle = self.text_editor.is_none()
            && self.settings_dialog.is_none()
            && self.choice_menu.is_none()
            && self.menu.is_none()
            && self.held.is_none()
            && self.drag.is_none()
            && self.held_value.is_none()
            && self.value_drag.is_none()
            && self.palette.is_none()
            && self.row_press.is_none()
            && self.pan_press.is_none()
            && self.mark_press.is_none()
            && self.header_press.is_none()
            && self.comment_drag.is_none()
            && self.zoom_press.is_none();
        match *p {
            Pointer::Move { at, inside: true } if idle => self.hover_tip(Some(at), cx),
            _ => self.hover_tip(None, cx),
        }
        // A press ends a keyboard move; the pointer leaves the lifted tail alone.
        if self.key_move.is_some() {
            if !matches!(p, Pointer::Down { .. }) {
                return;
            }
            self.cancel_key_move(cx);
        }
        // The text editor is modal.
        if self.text_editor.is_some()
            || self.settings_dialog.is_some()
            || self.choice_menu.is_some()
        {
            return;
        }
        match *p {
            Pointer::Move { at, .. } if let Some(press) = &mut self.row_press => {
                press.moved(at);
                return;
            }
            Pointer::Up {
                at,
                inside,
                button: MouseButton::Left,
            } if let Some(press) = self.row_press.take() => {
                match press.release(at, inside) {
                    Some(PressedRow::Key(location)) => {
                        cx.emit(CanvasEvent::KeyCaptureRequested(location))
                    }
                    Some(PressedRow::Settings(target, button)) => {
                        self.open_block_settings(target, &button, window, cx)
                    }
                    Some(PressedRow::Pick {
                        location,
                        action,
                        value,
                        rect,
                    }) => {
                        let request = self.pick_request(location, action, value, rect);
                        cx.emit(CanvasEvent::PickRequested(request));
                    }
                    None => {}
                }
                return;
            }
            Pointer::Down {
                button: MouseButton::Left,
                ..
            } => self.row_press = None,
            _ => {}
        }
        if let Pointer::Down {
            at,
            inside: true,
            button: MouseButton::Left,
            ..
        } = *p
        {
            self.press_current(at);
        }
        // A press on the canvas takes the keyboard from a card's field.
        if let Pointer::Down { inside: true, .. } = p
            && !self.focus.is_focused(window)
        {
            window.focus(&self.focus, cx);
        }
        if self.header_pointer(p, window, cx) {
            return;
        }
        // TapHandler on a breakpoint bar or marker: a click that doesn't drag.
        match *p {
            Pointer::Down {
                at,
                inside: true,
                button: MouseButton::Left,
                ..
            } => self.mark_press = self.mark_at(at).map(|m| (m, at)),
            Pointer::Move { at, .. } => {
                if self.mark_press.as_ref().is_some_and(|(_, from)| {
                    (at.0 - from.0).hypot(at.1 - from.1) >= blockstitch_view::drag::DRAG_THRESHOLD
                }) {
                    self.mark_press = None;
                }
            }
            Pointer::Up {
                at,
                button: MouseButton::Left,
                ..
            } => {
                if let Some((m, _)) = self.mark_press.take()
                    && self.mark_at(at).as_ref() == Some(&m)
                {
                    cx.emit(match m {
                        MarkHit::Breakpoint(id) => CanvasEvent::BreakpointClicked(id),
                        MarkHit::Marker(id) => CanvasEvent::MarkClicked(id),
                    });
                }
            }
            _ => {}
        }
        if matches!(p, Pointer::Down { inside: true, .. }) && self.settle_timeout.is_some() {
            self.clear_settle();
            self.motion = Motion::new(self.duration_scale);
            cx.notify();
        }
        match *p {
            Pointer::Down {
                at,
                inside: true,
                button: MouseButton::Left,
                ..
            } => {
                self.zoom_press = zoom_button_at(self.view.width, self.view.height, at.0, at.1);
                if self.zoom_press.is_some() {
                    self.commit(cx);
                    return;
                }
            }
            Pointer::Move { .. } if self.zoom_press.is_some() => return,
            Pointer::Up {
                at,
                inside,
                button: MouseButton::Left,
            } => {
                if let Some(pressed) = self.zoom_press.take() {
                    if inside
                        && zoom_button_at(self.view.width, self.view.height, at.0, at.1)
                            == Some(pressed)
                    {
                        self.activate_zoom_button(pressed);
                        cx.notify();
                    }
                    return;
                }
            }
            _ => {}
        }
        match *p {
            // A block's menu opens on the press (BlockDragArea), a chip's
            // and the canvas's on the release (TapHandler, MouseArea.clicked).
            Pointer::Down {
                at,
                inside,
                button: MouseButton::Right,
                ..
            } => {
                self.right_press = None;
                if !inside || self.menu.is_some() {
                    return;
                }
                match self.menu_target(at) {
                    t @ Target::Block { .. } => self.popup(t, at, window, cx),
                    t => self.right_press = Some(t),
                }
                return;
            }
            Pointer::Up {
                at,
                inside,
                button: MouseButton::Right,
            } => {
                if let Some(t) = self.right_press.take()
                    && inside
                    && self.menu_target(at) == t
                {
                    self.popup(t, at, window, cx);
                }
                return;
            }
            _ => {}
        }
        let mut flushed = None;
        match *p {
            Pointer::Down {
                at,
                inside: true,
                button: MouseButton::Left,
                ..
            } if self.card_at(at).is_some() => {
                if let Some((i, Part::Body)) = self.card_at(at) {
                    let id = self.cards[i].id.clone();
                    if let Some(c) = self.doc.comments.iter().find(|c| c.id == id) {
                        let target = Writes::Comment {
                            id,
                            text: c.text.clone(),
                        };
                        self.press_leaf(target, at, 1, window, cx);
                    }
                    return;
                }
                self.commit(cx);
                let (x, y) = self.world(at);
                match self.card_at(at) {
                    Some((i, Part::Button)) => self.button_press = Some(i),
                    Some((i, Part::Header)) => {
                        let id = &self.cards[i].id;
                        if let Some(c) = self.doc.comments.iter().find(|c| &c.id == id) {
                            self.comment_drag = Some(CommentDrag::press(c, x, y));
                        }
                    }
                    _ => {}
                }
                return;
            }
            Pointer::Move { at, .. } if self.comment_drag.is_some() => {
                let (x, y) = self.world(at);
                if let Some(d) = &mut self.comment_drag {
                    d.move_to(x, y);
                }
                self.lay_out_notes();
                cx.notify();
                return;
            }
            Pointer::Up {
                at,
                button: MouseButton::Left,
                ..
            } if self.comment_drag.is_some() || self.button_press.is_some() => {
                if let Some(edit) = self.comment_drag.take().and_then(CommentDrag::end) {
                    cx.emit(CanvasEvent::Note(edit));
                }
                if let Some(i) = self.button_press.take()
                    && self.card_at(at) == Some((i, Part::Button))
                    && let Some(c) = self.doc.comments.iter().find(|c| c.id == self.cards[i].id)
                {
                    cx.emit(CanvasEvent::Note(NoteEdit::CommentCollapseChanged {
                        comment: c.id.clone(),
                        collapsed: !c.collapsed,
                    }));
                }
                self.lay_out_notes();
                cx.notify();
                return;
            }
            Pointer::Down {
                at,
                inside,
                count,
                button: MouseButton::Left,
            } => {
                if inside && self.press_row_control(at, count, window, cx) {
                    return;
                }
                if let Some(target) = inside.then(|| self.pick_expand(at)).flatten() {
                    let leaf = match target {
                        Expand::Inspect(location) => {
                            if let Some(value) =
                                self.reporter_at(&location).and_then(|v| v.get("value"))
                            {
                                let preview = structured_preview(value);
                                self.commit(cx);
                                self.show_text_dialog(
                                    None,
                                    Dialog::text(&preview, true, true),
                                    window,
                                    cx,
                                );
                            }
                            return;
                        }
                        Expand::Edit(leaf) => leaf,
                    };
                    // The typed text, as the field holds it when it lets go.
                    let text = match &self.typing {
                        Some(Typing {
                            target: Writes::Leaf(l),
                            field,
                            ..
                        }) if l.at == leaf.at => field.edit.text(),
                        _ => leaf.text.clone(),
                    };
                    self.commit(cx);
                    self.open_text_editor(leaf, text, window, cx);
                    return;
                }
                if let Some(leaf) = inside.then(|| self.pick_leaf(at)).flatten() {
                    self.press_leaf(Writes::Leaf(leaf), at, count, window, cx);
                    return;
                }
                // A press anywhere else finishes typing, as losing focus does.
                if let Some(Typing {
                    target: Writes::Leaf(leaf),
                    field,
                    ..
                }) = &self.typing
                {
                    flushed = leaf.commit(&field.display());
                }
                self.commit(cx);
            }
            Pointer::Move { at, .. } if self.typing.as_ref().is_some_and(|t| t.field.selecting) => {
                let pos = self.leaf_position(at, window);
                if let Some(t) = &mut self.typing {
                    t.field.edit.move_cursor(pos, true);
                }
                self.typed(cx);
                return;
            }
            Pointer::Up {
                button: MouseButton::Left,
                ..
            } if self.typing.as_ref().is_some_and(|t| t.field.selecting) => {
                if let Some(t) = &mut self.typing {
                    t.field.selecting = false;
                    // X11 and Wayland's primary selection, as Qt keeps it.
                    if let Some(s) = t.field.edit.copy() {
                        cx.write_to_primary(ClipboardItem::new_string(s));
                    }
                }
                return;
            }
            _ => {}
        }
        match *p {
            Pointer::Down {
                at,
                inside: true,
                button: MouseButton::Left,
                ..
            } => {
                if let Some(mut source) = self.pick_value(at) {
                    if let Some(ValueEdit::ValueEdited { location, text }) = flushed {
                        source.carry_edit(&location, &text);
                    }
                    self.held_value = Some(HeldValue {
                        source,
                        world: self.world(at),
                        at,
                    });
                } else if let Some(picked) = self.pick(at) {
                    let (x, y) = self.world(at);
                    self.held = Some(Held {
                        press: Press { picked, x, y },
                        at,
                    });
                } else {
                    self.pan_press = Some(PanPress {
                        start: at,
                        content: (self.view.content_x, self.view.content_y),
                        moving: false,
                        click: self.action_button(at),
                    });
                }
            }
            Pointer::Move { at, .. } if let Some(pan) = &mut self.pan_press => {
                let (dx, dy) = (at.0 - pan.start.0, at.1 - pan.start.1);
                if pan.moving || dx.hypot(dy) >= 10.0 {
                    if !pan.moving {
                        pan.moving = true;
                        pan.content = (self.view.content_x, self.view.content_y);
                        self.scroll.stop();
                        self.zoom.glide = None;
                    }
                    self.scroll.scroll_to(
                        &mut self.view,
                        pan.content.0 - dx,
                        pan.content.1 - dy,
                        false,
                        0.0,
                        0.0,
                    );
                    cx.notify();
                }
            }
            Pointer::Move { at, .. } if self.held_value.is_some() => {
                let view_inside = self.accepts_drop(at, cx);
                if self.value_drag.is_none()
                    && let Some(h) = &self.held_value
                    && (at.0 - h.at.0).hypot(at.1 - h.at.1)
                        >= blockstitch_view::drag::DRAG_THRESHOLD
                {
                    let refs = self.refs();
                    let board = Board {
                        strands: &refs,
                        nodes: &[],
                        origin: (WORLD_PAD, WORLD_PAD),
                    };
                    let mut d = ValueDrag::begin(&board, h.source.clone(), h.world.0, h.world.1);
                    drop(refs);
                    let slots = self.value_slots(&d);
                    d.move_to(&slots, h.world.0, h.world.1, true);
                    self.value_drag = Some(d);
                    self.hovered = None;
                    if self.hovered_chip.take().is_some() {
                        self.lay_out();
                    }
                }
                if let Some(mut d) = self.value_drag.take() {
                    let (x, y) = self.world(at);
                    let slots = self.value_slots(&d);
                    d.move_to(&slots, x, y, view_inside);
                    self.value_drag = Some(d);
                    self.refresh_value(false);
                    cx.notify();
                }
            }
            Pointer::Up {
                at,
                button: MouseButton::Left,
                ..
            } if self.held_value.is_some() => {
                self.held_value = None;
                if let Some(mut d) = self.value_drag.take() {
                    let (x, y) = self.world(at);
                    let inside = self.accepts_drop(at, cx);
                    let slots = self.value_slots(&d);
                    d.move_to(&slots, x, y, inside);
                    let edit = d.clone().end(&slots, x, y, inside, (WORLD_PAD, WORLD_PAD));
                    self.value_items.clear();
                    if let Some(edit) = edit {
                        if inside {
                            d.settle();
                            self.value_drag = Some(d);
                            self.refresh_value(false);
                            self.value_drag = None;
                            self.arm_settle(cx);
                            cx.emit(CanvasEvent::Value(edit));
                        } else if self.trash_target.is_none() {
                            cx.emit(CanvasEvent::Value(edit));
                        } else if !self.palette_locked && self.over_trash(at, cx) {
                            use value_drag::Location;
                            let location = d.source.location.clone();
                            let edit = match location {
                                Location::Floating {
                                    floating_id,
                                    ref path,
                                } if path.is_empty() => {
                                    TrashEdit::RemoveFloatingValue { floating_id }
                                }
                                location => TrashEdit::TakeValue { location },
                            };
                            self.value_drag = Some(d);
                            self.refresh_value(true);
                            self.value_drag = None;
                            self.arm_settle(cx);
                            cx.emit(CanvasEvent::Trash(edit));
                        }
                    }
                    cx.notify();
                }
            }
            Pointer::Move { at, inside } => {
                if let Some(held) = &self.held
                    && self.drag.is_none()
                    && (at.0 - held.at.0).hypot(at.1 - held.at.1)
                        >= blockstitch_view::drag::DRAG_THRESHOLD
                {
                    self.begin_drag(cx);
                }
                if self.drag.is_some() {
                    let (x, y) = self.world(at);
                    let clear_snap = self.trash_target.is_some() && !self.accepts_drop(at, cx);
                    if let Some(d) = self.drag.as_mut() {
                        d.move_to(x, y);
                        if clear_snap {
                            d.snap = None;
                        }
                    }
                    self.refresh_frame();
                    cx.notify();
                } else if self.held.is_none() {
                    let over_leaf = inside && self.pick_leaf(at).is_some();
                    if over_leaf != self.over_leaf {
                        self.over_leaf = over_leaf;
                        cx.notify();
                    }
                    let chip = inside.then(|| self.pick_hover_chip(at)).flatten();
                    if chip != self.hovered_chip {
                        self.hovered_chip = chip;
                        self.lay_out();
                        cx.notify();
                    }
                    let id = inside.then(|| self.pick_hover(at)).flatten();
                    if id != self.hovered {
                        self.hovered = id;
                        self.repaint();
                        cx.notify();
                    }
                }
            }
            Pointer::Up {
                at,
                button: MouseButton::Left,
                ..
            } => {
                match self.pan_press.take() {
                    Some(pan) if pan.moving => cx.notify(),
                    // MouseArea's clicked: released over the button.
                    Some(PanPress {
                        click: Some(click), ..
                    }) => {
                        let (x, y) = self.world(at);
                        let (l, t, w, h) = click.rect;
                        if x >= l && y >= t && x < l + w && y < t + h {
                            cx.emit(CanvasEvent::PieceActionRequested {
                                action: click.action,
                                at: click.at,
                            });
                        }
                    }
                    _ => {}
                }
                self.held = None;
                if let Some(mut d) = self.drag.take() {
                    let (x, y) = self.world(at);
                    let inside = self.accepts_drop(at, cx);
                    let edit = d.clone().end(x, y, inside);
                    if inside {
                        d.move_to(x, y);
                        if let Some(snap) = d.snap.as_ref().filter(|snap| !snap.target.is_empty()) {
                            d.d = (snap.x - d.origin.0, snap.y - d.origin.1);
                        } else {
                            d.snap = None;
                        }
                        self.settled_block = Some(d);
                        self.refresh_frame();
                        self.arm_settle(cx);
                        cx.emit(CanvasEvent::Edit(edit));
                    } else if !self.palette_locked && self.over_trash(at, cx) {
                        let trash = if d.path.len() == 1 && d.path[0].index == 0 {
                            TrashEdit::RemoveStrand {
                                strand_id: d.strand.clone(),
                            }
                        } else {
                            TrashEdit::RemoveInstructions {
                                strand_id: d.strand.clone(),
                                path: d.path.clone(),
                                count: d.tail.max(1),
                            }
                        };
                        d.snap = None;
                        self.settled_block = Some(d);
                        self.settled_trash = true;
                        self.refresh_frame();
                        self.arm_settle(cx);
                        cx.emit(CanvasEvent::Trash(trash));
                    } else {
                        self.frame = None;
                        if self.trash_target.is_none() {
                            cx.emit(CanvasEvent::Edit(edit));
                        }
                    }
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    fn drag_from_held(&self) -> Option<BlockDrag> {
        let held = self.held.as_ref()?;
        let refs = self.refs();
        let nodes = self.board_nodes();
        let board = Board {
            strands: &refs,
            nodes: &nodes,
            origin: (WORLD_PAD, WORLD_PAD),
        };
        BlockDrag::begin(&self.layout(), &board, &held.press)
            .ok()
            .flatten()
    }

    fn begin_drag(&mut self, cx: &mut Context<Self>) {
        self.drag = self.drag_from_held();
        if self.hovered.take().is_some() {
            self.repaint();
        }
        self.refresh_frame();
        cx.notify();
    }

    /// The block being dragged: one off the canvas, or a palette entry.
    fn block_drag(&self) -> Option<&BlockDrag> {
        self.drag
            .as_ref()
            .or_else(|| self.palette.as_ref()?.block.as_ref())
            .or(self.settled_block.as_ref())
    }

    /// The rows and operators it lays blocks out with.
    pub fn registry(&self) -> Rc<Registry> {
        self.registry.clone()
    }

    /// The view's size, in pixels.
    pub fn set_size(&mut self, (w, h): (f64, f64)) {
        self.view.width = w;
        self.view.height = h;
    }

    /// The field being typed into: its cursor, selection and text.
    pub fn typing_state(&self) -> Option<(usize, std::ops::Range<usize>, String)> {
        let f = &self.typing.as_ref()?.field;
        Some((f.edit.cursor(), f.edit.selection(), f.edit.text()))
    }

    /// The canvas's zoom, which a palette ghost over it takes on.
    pub fn zoom(&self) -> f64 {
        self.zoom.zoom
    }

    /// A window point in view pixels.
    pub fn to_view(&self, p: Point<Pixels>) -> (f64, f64) {
        let o = self.window_origin.get();
        (f64::from(p.x - o.x), f64::from(p.y - o.y))
    }

    /// Whether view point `at` is over the canvas.
    pub fn contains(&self, at: (f64, f64)) -> bool {
        (0.0..self.view.width).contains(&at.0) && (0.0..self.view.height).contains(&at.1)
    }

    // Hosts can overlay the palette without moving the canvas.
    fn accepts_drop(&self, at: (f64, f64), cx: &App) -> bool {
        self.contains(at) && !self.over_trash(at, cx)
    }

    pub(crate) fn set_trash_target(&mut self, palette: gpui::WeakEntity<StitchPalette>) {
        self.trash_target = Some(palette);
    }

    fn over_trash(&self, at: (f64, f64), cx: &App) -> bool {
        self.trash_target
            .as_ref()
            .and_then(gpui::WeakEntity::upgrade)
            .is_some_and(|palette| {
                let origin = self.window_origin.get();
                palette
                    .read(cx)
                    .contains_window_point(origin + point(px(at.0 as f32), px(at.1 as f32)))
            })
    }

    pub(crate) fn trash_state(&self, cx: &App) -> blockstitch_view::palette_panel::Trash {
        use blockstitch_view::palette_panel::Trash;
        if self.drag.is_none() && self.value_drag.is_none() {
            Trash::Off
        } else if self.over_trash(self.pointer_at, cx) {
            Trash::Armed
        } else {
            Trash::Active
        }
    }
    /// Refuses new palette drags and cancels any palette drag in progress.
    pub fn set_palette_locked(&mut self, locked: bool, cx: &mut Context<Self>) {
        self.palette_locked = locked;
        if locked && self.palette.is_some() {
            self.palette_cancel(cx);
        }
        cx.notify();
    }

    /// Adds a palette entry near the top-left of the current viewport.
    pub fn palette_activate(&mut self, spec: &Value, id: &str, cx: &mut Context<Self>) {
        if self.palette_locked {
            return;
        }
        self.commit(cx);
        if self.palette_landing.is_some() {
            self.clear_settle();
            cx.notify();
        }
        let Some(entry) = self.palette_factories.entry(spec, id) else {
            return;
        };
        let (x, y) = self.world((80.0, 80.0));
        let mut edit = entry.add_at(x - WORLD_PAD, y - WORLD_PAD, &self.doc.variables);
        edit.resolve_variable_fields(&self.registry, &self.doc.variables);
        cx.emit(CanvasEvent::Palette(edit));
    }

    /// `PaletteDragController.begin`: a palette entry held `offset` from its
    /// ghost's top left. False when the spec drops nothing.
    pub fn palette_begin(
        &mut self,
        spec: &Value,
        offset: (f64, f64),
        id: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.palette_locked {
            return false;
        }
        self.commit(cx);
        if self.settle_timeout.is_some() {
            self.clear_settle();
            self.motion = Motion::new(self.duration_scale);
        }
        let Some(entry) = self.palette_factories.entry(spec, id) else {
            self.palette_cancel(cx);
            return false;
        };
        let refs = self.refs();
        let nodes = self.board_nodes();
        let board = Board {
            strands: &refs,
            nodes: &nodes,
            origin: (WORLD_PAD, WORLD_PAD),
        };
        let drag = PaletteDrag::begin_entry(&self.layout(), &board, spec, offset, entry).ok();
        drop(refs);
        self.palette = drag;
        self.palette.is_some()
    }

    pub fn set_palette_factories(&mut self, factories: PaletteFactories) {
        self.palette_factories = factories;
    }

    /// The palette ghost, laid out, and the dragged entry's spec.
    pub fn palette_ghost(&self) -> Option<&Node> {
        self.palette.as_ref().map(|p| &p.ghost)
    }

    /// The palette drag moved to view point `at`.
    pub fn palette_move(&mut self, at: (f64, f64), cx: &mut Context<Self>) {
        let Some(mut d) = self.palette.take() else {
            return;
        };
        let inside = self.accepts_drop(at, cx);
        let (x, y) = self.world(at);
        let slots = if d.block.is_none() {
            let refs = self.refs();
            let nodes = self.board_nodes();
            let board = Board {
                strands: &refs,
                nodes: &nodes,
                origin: (WORLD_PAD, WORLD_PAD),
            };
            value_drag::slots(&self.layout(), &board)
        } else {
            vec![]
        };
        let was = d.target_at.clone();
        d.move_to(&slots, x, y, inside);
        let relit = d.target_at != was;
        self.palette = Some(d);
        if relit {
            self.lay_out();
        }
        self.refresh_frame();
        cx.notify();
    }

    /// `end`: the drop at view point `at`, sent as `CanvasEvent::Palette`.
    pub fn palette_end(&mut self, at: (f64, f64), cx: &mut Context<Self>) {
        let Some(d) = self.palette.take() else {
            return;
        };
        let (x, y) = self.world(at);
        // A release can skip the last move and still have a slot targeted.
        let edit = if self.over_trash(at, cx) {
            None
        } else {
            d.clone().end(x, y, self.contains(at), &self.doc.variables)
        };
        let landing = edit.as_ref().map(|edit| match edit {
            PaletteEdit::InsertInstruction { .. } => d
                .block
                .as_ref()
                .and_then(|block| block.snap.as_ref())
                .map_or(d.at, |snap| (snap.x, snap.y)),
            PaletteEdit::PutValue { location, .. } => {
                let refs = self.refs();
                let nodes = self.board_nodes();
                let board = Board {
                    strands: &refs,
                    nodes: &nodes,
                    origin: (WORLD_PAD, WORLD_PAD),
                };
                value_drag::slots(&self.layout(), &board)
                    .into_iter()
                    .find(|slot| &slot.location == location)
                    .map_or(d.at, |slot| (slot.x, slot.y))
            }
            PaletteEdit::AddStrand { x, y, .. } | PaletteEdit::CreateFloatingValue { x, y, .. } => {
                (x + WORLD_PAD, y + WORLD_PAD)
            }
        });
        self.lay_out();
        if let Some((mut edit, (x, y))) = edit.zip(landing) {
            edit.resolve_variable_fields(&self.registry, &self.doc.variables);
            let painter = blockstitch_view::paint::Painter {
                registry: Some(&self.registry),
                ..self.kit.painter()
            };
            let mut items = vec![];
            painter.paint(&d.ghost, x, y, &mut items);
            for item in &mut items {
                item.fade(0.92);
            }
            if matches!(edit, PaletteEdit::InsertInstruction { .. }) {
                self.settled_block = d.block;
                self.refresh_frame();
            } else {
                self.frame = None;
            }
            self.next_landing_id += 1;
            self.palette_landing = Some(PaletteLanding {
                id: self.next_landing_id,
                accepted: false,
                strands: self.doc.strands.clone(),
                floating: self.doc.floating.clone(),
                items,
            });
            self.arm_settle(cx);
            cx.emit(CanvasEvent::Palette(edit));
        } else {
            self.frame = None;
        }
        cx.notify();
    }

    /// The pending drop's ID, available when the host receives its palette edit.
    pub fn pending_palette_drop(&self) -> Option<u64> {
        self.palette_landing.as_ref().map(|landing| landing.id)
    }

    /// Accepts or rejects that drop. A reply to an older drop is ignored.
    pub fn reply_to_palette_drop(&mut self, id: u64, accepted: bool, cx: &mut Context<Self>) {
        let Some(landing) = self
            .palette_landing
            .as_mut()
            .filter(|landing| landing.id == id)
        else {
            return;
        };
        landing.accepted = accepted;
        if !accepted || landing.confirmed(&self.doc) {
            self.clear_settle();
            self.motion = Motion::new(self.duration_scale);
            cx.notify();
        }
    }

    /// Drops the palette drag without an edit.
    pub fn palette_cancel(&mut self, cx: &mut Context<Self>) {
        if self.palette.take().is_some() || self.palette_landing.is_some() {
            self.clear_settle();
            self.lay_out();
            cx.notify();
        }
    }

    /// Lays the canvas out as the drag shows it now.
    fn refresh_frame(&mut self) {
        let now = (self.clock.now() - self.born).as_secs_f64() * 1000.0;
        let mut motion = std::mem::take(&mut self.motion);
        let frame = self.ease(&mut motion, now);
        self.frame_easing = frame.is_some() && self.settled_block.is_none() && motion.running(now);
        self.motion = motion;
        self.frame = frame.map(|frame| {
            let painter = blockstitch_view::paint::Painter {
                registry: Some(&self.registry),
                ..self.kit.painter()
            };
            let mut items = vec![];
            painter.paint_frame(&frame, &mut items);
            (frame, items)
        });
    }

    /// The drag's frame with its gap, mouths and widths as they show now.
    fn ease(&self, motion: &mut Motion, now: f64) -> Option<Frame> {
        let d = self.block_drag()?;
        let refs = self.refs();
        let nodes = self.board_nodes();
        let board = Board {
            strands: &refs,
            nodes: &nodes,
            origin: (WORLD_PAD, WORLD_PAD),
        };
        let layout = self.layout();
        let target = d.look(&layout, &board);
        // Where everything is heading, for the wrap widths it gives.
        let mut aim = d.frame_with(&layout, &board, &target, &mut |_, t| t).ok()?;
        // Qt disables layout behaviors at release while the host confirms.
        if self.settled_block.is_some() {
            aim.preview = None;
            if self.settled_trash {
                aim.above = None;
            }
            return Some(aim);
        }
        let mut shown = Look {
            mouths: target.mouths.clone(),
            ..Default::default()
        };
        let mut keys: Vec<String> = motion.mouths.keys().cloned().collect();
        keys.extend(target.mouths.keys().map(|(id, k)| format!("{id}#{k}")));
        for key in keys {
            let Some((id, k)) = key.rsplit_once('#') else {
                continue;
            };
            let at = (id.to_string(), k.parse().unwrap_or(0));
            let goal = target.mouths.get(&at).map_or(0.0, |m| m.delta);
            let delta = motion.mouths.value(&key, goal, 0.0, now);
            shown.mouths.entry(at).or_default().delta = delta;
        }
        let mut was = std::collections::HashMap::new();
        for n in &nodes {
            wraps(n, &mut |id, w| {
                was.insert(id.to_string(), w);
            });
        }
        for n in aim.below.iter().chain(&aim.above) {
            wraps(n, &mut |id, w| {
                let first = was.get(id).copied().unwrap_or(w);
                let v = motion.widths.value(id, w, first, now);
                if v != w {
                    shown.widths.insert(id.to_string(), v);
                }
            });
        }
        let shifts = &mut motion.shifts;
        d.frame_with(&layout, &board, &shown, &mut |id, t| {
            shifts.value(id, t, 0.0, now)
        })
        .ok()
    }

    fn on_scroll(&mut self, ev: &ScrollEvent, cx: &mut Context<Self>) {
        self.tip.clear(cx);
        let (angle, pixel, touchpad) = match ev.delta {
            ScrollDelta::Lines(d) => (
                (f64::from(d.x) * 120.0, f64::from(d.y) * 120.0),
                (0.0, 0.0),
                false,
            ),
            ScrollDelta::Pixels(d) => {
                let (x, y) = (f64::from(d.x), f64::from(d.y));
                ((x * 12.0, y * 12.0), (x, y), true)
            }
        };
        let wheel = Wheel {
            angle,
            pixel,
            touchpad,
            ctrl: ev.modifiers.control,
            at: (f64::from(ev.position.x), f64::from(ev.position.y)),
        };
        canvas_wheel(&mut self.scroll, &mut self.zoom, &mut self.view, &wheel);
        self.last_frame = None;
        cx.notify();
    }

    /// Advances glides by the time since the last frame.
    fn tick(&mut self) -> bool {
        let now = Instant::now();
        let dt = self
            .last_frame
            .map_or(1.0 / 60.0, |t| (now - t).as_secs_f64());
        self.last_frame = Some(now);
        let moving = self.scroll.running() || self.zoom.glide.is_some();
        if self.zoom.glide.is_some() {
            self.zoom.tick(&mut self.view, dt * 1000.0);
        }
        if self.scroll.running() {
            self.scroll.tick(&mut self.view, dt);
        }
        if !moving {
            self.last_frame = None;
        }
        moving
    }

    /// The field being typed into, scaled to the view, and its view box.
    fn field_paint(&self, window: &Window) -> Option<(FieldPaint, (f64, f64, f64, f64))> {
        let t = self.typing.as_ref().filter(|t| !t.multiline())?;
        let (x, y, w, h) = t.rect?;
        let k = self.zoom.zoom;
        let fm = self.kit.font(LEAF_TEXT, NORMAL);
        let blink_on = t
            .field
            .shown
            .is_none_or(|s| (s.elapsed().as_millis() / BLINK.as_millis()).is_multiple_of(2));
        let focused = self.focus.is_focused(window);
        let sel = t.field.edit.selection();
        // TextLeaf: 2 px top and bottom padding, the line centred between.
        let baseline = 2.0 + (h - 4.0 - fm.height.ceil()) / 2.0 + fm.ascent;
        Some((
            FieldPaint {
                mono: false,
                size: LEAF_TEXT * k,
                weight: NORMAL,
                text: t.field.display(),
                start: LEAF_PAD * k,
                baseline: baseline * k,
                ascent: fm.ascent * k,
                height: fm.height * k,
                selection: if t.field.preedit.is_some() { 0..0 } else { sel },
                preedit: t.field.preedit_range(),
                caret: (focused && blink_on).then(|| t.field.caret()),
                color: self.kit.c("text"),
                selection_color: self.kit.c("accent"),
            },
            (
                x * k - self.view.content_x,
                y * k - self.view.content_y,
                w * k,
                h * k,
            ),
        ))
    }

    /// What the view shows now, in view pixels.
    pub fn items(&self) -> Vec<Item> {
        let (k, x0, y0) = (self.zoom.zoom, self.view.content_x, self.view.content_y);
        let (world_width, world_height) = self.zoom.world.unwrap_or_default();
        let mut items = transform(
            &[grid(
                (WORLD_PAD, WORLD_PAD),
                world_width,
                world_height,
                self.kit.dark,
            )],
            k,
            -x0,
            -y0,
        );
        // Comments' lines under the strands, cards over them, floating
        // values over those (`CommentCard` z 4, `FloatingValue` z 5).
        items.extend(transform(&self.connector_items, k, -x0, -y0));
        let (vx0, vy0) = (x0 / k, y0 / k);
        let (vx1, vy1) = (vx0 + self.view.width / k, vy0 + self.view.height / k);
        let shown = |n: &Node| {
            let b = STRAND_BLEED;
            n.x - b < vx1 && n.x + n.w + b > vx0 && n.y - b < vy1 && n.y + n.h + b > vy0
        };
        let floating = |s: &&Strand| matches!(s.node.kind, Kind::Floating { .. });
        if !self.value_items.is_empty() {
            items.extend(transform(&self.value_items, k, -x0, -y0));
        } else if let Some((_, drawn)) = &self.frame {
            items.extend(transform(drawn, k, -x0, -y0));
        } else {
            for s in self.strands.iter().filter(|s| !floating(s)) {
                if shown(&s.node) {
                    items.extend(transform(&s.items, k, -x0, -y0));
                }
            }
        }
        items.extend(transform(&self.card_items, k, -x0, -y0));
        if self.value_items.is_empty() {
            for s in self.strands.iter().filter(floating) {
                if shown(&s.node) {
                    items.extend(transform(&s.items, k, -x0, -y0));
                }
            }
        }
        if let Some(landing) = &self.palette_landing {
            items.extend(transform(&landing.items, k, -x0, -y0));
        }
        items.extend(self.current_ring());
        items.extend(zoom_buttons(
            self.view.width,
            self.view.height,
            self.kit.dark,
        ));
        items
    }
}

/// Every wrap block's id and width.
fn wraps(node: &Node, f: &mut impl FnMut(&str, f64)) {
    if let Kind::Block { id, surface, .. } = &node.kind
        && surface.shape == "wrap"
    {
        f(id, node.w);
    }
    for c in &node.children {
        wraps(c, f);
    }
}

/// Outlines the hovered block and lifts it over its siblings, as hovering
/// does; a hovered preview piece lights alone.
fn light(node: &mut Node, h: &blockstitch_view::drag::Hover) -> bool {
    if let Kind::Block { id, lit, .. } = &mut node.kind
        && *id == h.block
    {
        match (h.piece, h.param) {
            (Some(i), _) => {
                let mut n = 0;
                light_piece(node, i, &mut n);
            }
            (None, Some(i)) => {
                let mut n = 0;
                light_param(node, i, &mut n);
            }
            (None, None) => {
                *lit = true;
                node.z = node.z.max(2.0);
            }
        }
        return true;
    }
    node.children.iter_mut().any(|c| light(c, h))
}

/// Outlines header parameter chip `i`, counting chips in `n`.
fn light_param(node: &mut Node, i: usize, n: &mut usize) -> bool {
    if let Kind::Chip { edge, .. } = &mut node.kind {
        *n += 1;
        if *n == i + 1 {
            *edge = blockstitch_view::layout::Edge::Lit;
            return true;
        }
        return false;
    }
    node.children.iter_mut().any(|c| light_param(c, i, n))
}

/// Lights preview piece `i`, counting pieces in `n`.
fn light_piece(node: &mut Node, i: usize, n: &mut usize) -> bool {
    if let Kind::PreviewPiece { lit, .. } = &mut node.kind {
        *n += 1;
        if *n == i + 1 {
            *lit = true;
            return true;
        }
        return false;
    }
    node.children.iter_mut().any(|c| light_piece(c, i, n))
}

impl Render for StitchCanvas {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.tick() {
            window.request_animation_frame();
        }
        // Draw the final frame even when the clock has already passed the tween.
        if self.block_drag().is_some() && self.frame_easing {
            self.refresh_frame();
            if self.frame_easing {
                window.request_animation_frame();
            }
        }
        if self._blur.is_none() {
            self._blur = Some(cx.on_blur(&self.focus, window, |this, _, cx| {
                this.cancel_key_move(cx);
                this.pan_press = None;
                this.row_press = None;
                this.commit(cx);
                cx.notify();
            }));
        }
        let cursor = if self.drag.is_some()
            || self.value_drag.is_some()
            || self.palette.is_some()
            || self.pan_press.as_ref().is_some_and(|pan| pan.moving)
        {
            CursorStyle::ClosedHand
        } else if self.over_leaf {
            CursorStyle::IBeam
        } else if self.hovered.is_some() || self.hovered_chip.is_some() {
            CursorStyle::OpenHand
        } else {
            CursorStyle::Arrow
        };
        let background = theme("canvas", self.kit.dark);
        let field = self.field_paint(window);
        let area = self.area_paint(window);
        let (entity, focus) = (cx.entity(), self.focus.clone());
        let typing = self.typing.is_some();
        let origin = self.window_origin.clone();
        let menu = self
            .menu
            .as_ref()
            .map(|m| m.entity.clone())
            .or_else(|| self.choice_menu.as_ref().map(|(entity, _)| entity.clone()));
        self.sync_collections(window, cx);
        self.ring = self.focus.is_focused(window);
        let spots = if window.is_a11y_active() {
            let mut spots = self.access_spots(cx);
            spots.extend(self.comment_spots(cx));
            spots.extend(self.status_spot());
            spots
        } else {
            vec![]
        };
        let node = crate::access::AccessNode::new(
            gpui::Role::Group,
            self.accessible_name
                .clone()
                .unwrap_or_else(|| "Blocks".into()),
        );
        node.apply(div().id("stitch-canvas"))
            .relative()
            .size_full()
            .children(spots)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .bg(crate::color(background, 1.0))
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| this.on_scroll(ev, cx)))
            .child(
                div()
                    .size_full()
                    .child(surface(
                        self.items(),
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
                                if let Some((f, (x, y, w, h))) = &field {
                                    let clip = Bounds::new(
                                        bounds.origin + point(px(*x as f32), px(*y as f32)),
                                        size(px(*w as f32), px(*h as f32)),
                                    );
                                    window.with_content_mask(
                                        Some(gpui::ContentMask { bounds: clip }),
                                        |window| {
                                            f.paint(clip.origin, window, cx);
                                        },
                                    );
                                }
                                if let Some((a, (ox, oy), (x, y, w, h))) = &area {
                                    let clip = Bounds::new(
                                        bounds.origin + point(px(*x as f32), px(*y as f32)),
                                        size(px(*w as f32), px(*h as f32)),
                                    );
                                    let at = bounds.origin + point(px(*ox as f32), px(*oy as f32));
                                    window.with_content_mask(
                                        Some(gpui::ContentMask { bounds: clip }),
                                        |window| a.paint(at, window, cx),
                                    );
                                }
                                if typing {
                                    window.handle_input(
                                        &focus,
                                        ElementInputHandler::new(bounds, entity.clone()),
                                        cx,
                                    );
                                }
                            },
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    ),
            )
            .children(self.collections.clone())
            .children(self.tip.element(&self.kit))
            .children(menu)
            .children(
                self.text_editor
                    .as_ref()
                    .or(self.settings_dialog.as_ref())
                    .map(|e| {
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .child(e.0.clone())
                    }),
            )
    }
}

impl StitchCanvas {
    /// The visual lines of the box or comment being typed into, its text's
    /// top left in world pixels, and its text size.
    fn area_lines(&self) -> Option<(Lines, (f64, f64), f64)> {
        let t = self.typing.as_ref().filter(|t| t.multiline())?;
        let (x, y, _, _) = t.rect?;
        let text = t.field.display();
        let (size, inset, wrap) = match t.target {
            Writes::Leaf(_) => (BOX_TEXT, BOX_INSET, None),
            Writes::Instruction { .. } => return None,
            Writes::Comment { .. } => (NOTE_TEXT, NOTE_INSET, Some(NOTE_WRAP)),
        };
        let breaks = wrap.map_or_else(Vec::new, |w| {
            self.kit.painter().measure.wrap(&text, size, NORMAL, w)
        });
        let scroll = if matches!(t.target, Writes::Leaf(_)) {
            t.scroll
        } else {
            0.0
        };
        Some((
            Lines::new(&text, &breaks),
            (x + inset.0, y + inset.1 - scroll),
            size,
        ))
    }

    /// A key in a text box or a comment. False if it isn't one they take.
    fn area_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some((lines, _, size)) = self.area_lines() else {
            return false;
        };
        let k = &ev.keystroke;
        let m = k.modifiers;
        let mac = cfg!(target_os = "macos");
        let (cmd, shift) = (if mac { m.platform } else { m.control }, m.shift);
        let Some(t) = &mut self.typing else {
            return false;
        };
        if t.field.preedit.is_some() {
            return false;
        }
        let key = match k.key.as_str() {
            "up" if mac && m.platform => Some(AreaKey::Start),
            "down" if mac && m.platform => Some(AreaKey::End),
            "up" => Some(AreaKey::Up),
            "down" => Some(AreaKey::Down),
            "home" if cmd => Some(AreaKey::Start),
            "end" if cmd => Some(AreaKey::End),
            "home" => Some(AreaKey::Line(Key::Home)),
            "end" => Some(AreaKey::Line(Key::End)),
            "left" if mac && m.platform => Some(AreaKey::Line(Key::Home)),
            "right" if mac && m.platform => Some(AreaKey::Line(Key::End)),
            "enter" => Some(AreaKey::Newline),
            // A text box lets go of the keyboard; a comment keeps Escape for nobody.
            "escape" if matches!(t.target, Writes::Leaf(_)) => {
                self.commit(cx);
                return true;
            }
            // Page keys belong to the scroll view around the text.
            "pageup" | "pagedown" => return true,
            _ => None,
        };
        if let Some(key) = key {
            let mono = t.monospace();
            let width = |s: &str| self.kit.measure.area_width(s, size, mono);
            t.area.key(&mut t.field.edit, key, shift, &lines, &width);
        } else if t.field.key(ev, cx) {
            t.area.forget();
        } else {
            return false;
        }
        self.typed(cx);
        true
    }

    /// What the box or comment being typed into draws, and where it clips.
    fn area_paint(&self, window: &Window) -> Option<(AreaPaint, (f64, f64), Rect)> {
        let (lines, (ox, oy), size) = self.area_lines()?;
        let t = self.typing.as_ref()?;
        let (x, y, w, h) = t.rect?;
        let k = self.zoom.zoom;
        let fm = self.kit.painter().font_in(t.monospace(), size, NORMAL);
        let blink_on = t
            .field
            .shown
            .is_none_or(|s| (s.elapsed().as_millis() / BLINK.as_millis()).is_multiple_of(2));
        let focused = self.focus.is_focused(window);
        let clip = match t.target {
            Writes::Leaf(_) => (x + 1.0, y + 1.0, w - 25.0, h - 2.0),
            Writes::Instruction { .. } => (x, y, w, h),
            Writes::Comment { .. } => (x, y, w, h),
        };
        let view = |(a, b): (f64, f64)| (a * k - self.view.content_x, b * k - self.view.content_y);
        let (cx0, cy0) = view((clip.0, clip.1));
        Some((
            AreaPaint {
                mono: t.monospace(),
                size: size * k,
                text: t.field.display(),
                starts: (0..lines.count()).map(|i| lines.start(i)).collect(),
                line_height: fm.height.ceil() * k,
                ascent: fm.ascent * k,
                selection: if t.field.preedit.is_some() {
                    0..0
                } else {
                    t.field.edit.selection()
                },
                preedit: t.field.preedit_range(),
                caret: (focused && blink_on).then(|| t.field.caret()),
                color: self.kit.c("text"),
                selection_color: self.kit.c("accent"),
            },
            view((ox, oy)),
            (cx0, cy0, clip.2 * k, clip.3 * k),
        ))
    }

    /// Makes, updates and drops editor cards to match the document.
    fn sync_collections(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted: Vec<Collection> = self
            .doc
            .list_editors
            .iter()
            .cloned()
            .map(Collection::List)
            .chain(self.doc.dict_editors.iter().cloned().map(Collection::Dict))
            .collect();
        let overlay = (self.view.width, self.view.height);
        let same = |a: &Collection, b: &Collection| {
            a.name() == b.name()
                && matches!(a, Collection::List(_)) == matches!(b, Collection::List(_))
        };
        let mut old = std::mem::take(&mut self.collections);
        let mut cards = vec![];
        for data in wanted {
            if let Some(i) = old.iter().position(|c| same(&c.read(cx).data, &data)) {
                let card = old.remove(i);
                card.update(cx, |c, cx| {
                    c.set_overlay(overlay, cx);
                    c.set_data(data, window, cx);
                });
                cards.push(card);
            } else {
                let kit = self.kit.clone();
                let card = cx.new(|cx| CollectionCard::new(kit, data, overlay, window, cx));
                self._collection_events.push(
                    cx.subscribe(&card, |_, _, ev: &CollectionEdit, cx| {
                        cx.emit(CanvasEvent::Collection(ev.clone()))
                    }),
                );
                cards.push(card);
            }
        }
        self.collections = cards;
    }
}

impl Focusable for StitchCanvas {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// The input method's view of the field being typed into.
impl EntityInputHandler for StitchCanvas {
    fn text_for_range(
        &mut self,
        range: std::ops::Range<usize>,
        actual: &mut Option<std::ops::Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let text = self.typing.as_ref()?.field.display();
        let n = text.encode_utf16().count();
        let r = range.start.min(n)..range.end.min(n);
        *actual = Some(r.clone());
        Some(text[byte_of(&text, r.start)..byte_of(&text, r.end)].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let f = &self.typing.as_ref()?.field;
        if f.preedit.is_some() {
            let c = f.caret();
            return Some(UTF16Selection {
                range: c..c,
                reversed: false,
            });
        }
        let range = f.edit.selection();
        Some(UTF16Selection {
            reversed: !range.is_empty() && f.edit.cursor() == range.start,
            range,
        })
    }

    fn marked_text_range(
        &self,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<std::ops::Range<usize>> {
        self.typing.as_ref()?.field.preedit_range()
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(t) = &mut self.typing
            && t.field.commit_preedit()
        {
            self.typed(cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<std::ops::Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(t) = &mut self.typing else { return };
        let f = &mut t.field;
        if f.preedit.take().is_none()
            && let Some(r) = range
            && r != f.edit.selection()
        {
            f.edit.select(r.start, r.end);
        }
        if f.multiline {
            f.edit
                .insert(&text.replace("\r\n", "\n").replace('\r', "\n"));
        } else {
            // One line, as TextInput keeps it.
            f.edit.insert(&text.replace(['\r', '\n'], ""));
        }
        self.typed(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<std::ops::Range<usize>>,
        text: &str,
        selected: Option<std::ops::Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(t) = &mut self.typing else { return };
        let f = &mut t.field;
        if f.preedit.is_none() {
            if let Some(r) = range
                && r != f.edit.selection()
            {
                f.edit.select(r.start, r.end);
            }
            // A composition replaces the selection, as Qt's does.
            if !f.edit.selection().is_empty() {
                f.edit.insert("");
            }
        }
        let len = text.encode_utf16().count();
        f.preedit = (!text.is_empty()).then(|| Preedit {
            text: text.to_string(),
            cursor: selected.map_or(len, |s| s.end.min(len)),
        });
        self.typed(cx);
    }

    fn bounds_for_range(
        &mut self,
        range: std::ops::Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (f, (x, y, _, _)) = self.field_paint(window)?;
        let runs = [crate::controls::run(f.text.len(), NORMAL, gpui::black())];
        let line = window
            .text_system()
            .layout_line(&f.text, px(f.size as f32), &runs, None);
        let at = |i: usize| x + f.start + f64::from(line.x_for_index(byte_of(&f.text, i)));
        let (x0, x1) = (at(range.start), at(range.end));
        let top = y + f.baseline - f.ascent;
        Some(Bounds::new(
            bounds.origin + point(px(x0 as f32), px(top as f32)),
            size(px((x1 - x0).max(1.0) as f32), px(f.height as f32)),
        ))
    }

    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        self.typing.as_ref()?;
        Some(self.leaf_position((f64::from(p.x), f64::from(p.y)), window))
    }

    fn set_selected_text_range(
        &mut self,
        range: std::ops::Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(t) = &mut self.typing {
            t.field.edit.select(range.start, range.end);
            self.typed(cx);
        }
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        self.typing
            .as_ref()
            .map(|t| t.field.display().encode_utf16().count())
    }
}

// ValueChip.inspectStructured counts UTF-16 code units like JavaScript.
fn structured_preview(value: &Value) -> String {
    let json = serde_json::to_string_pretty(value).expect("JSON value");
    let mut units = json.encode_utf16();
    let prefix: Vec<_> = units.by_ref().take(8192).collect();
    if units.next().is_none() {
        return json;
    }
    format!("{}\nPreview truncated.", String::from_utf16_lossy(&prefix))
}
