//! Picking up blocks on the canvas and where they land, ported from
//! `BlockDragArea.qml` (press, threshold) and `BlockDrag.qml` (the drag
//! session and the edit a drop sends). `tests/drag.rs` holds it to a trace of
//! the real canvas. Points are in view coordinates, with document (0, 0) at
//! `origin`.

use std::borrow::Cow;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::layout::{
    Context, EMPTY_MOUTH, FLOATING, FOOT_HEIGHT, HEAD_HEIGHT, Kind, MID_HEIGHT, Node, Out, SPINE,
    TAB_DEPTH, chip_key, js_round, str_of,
};
use crate::silhouette::Surface;
use crate::snap::{self, Container, Snap, Source, Stack, Step, StrandRef};
use crate::value_drag::{self, Location};

/// How far a press moves before it becomes a drag.
pub const DRAG_THRESHOLD: f64 = 5.0;

/// The edit a drop asks the host for, named as the canvas signals are.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Edit {
    StrandMoved {
        strand: String,
        x: f64,
        y: f64,
    },
    InstructionSplit {
        strand: String,
        path: Vec<Step>,
        x: f64,
        y: f64,
    },
    StrandsMerged {
        strand: String,
        target: String,
        path: Vec<Step>,
        #[serde(rename = "targetY")]
        target_y: Option<f64>,
    },
    TailMerged {
        strand: String,
        path: Vec<Step>,
        target: String,
        #[serde(rename = "targetPath")]
        target_path: Vec<Step>,
        #[serde(rename = "targetY")]
        target_y: Option<f64>,
    },
    /// Dropped outside the canvas: the host decides (a trash, another window).
    #[serde(rename = "blockDragOutside")]
    Outside {
        strand: String,
        path: Vec<Step>,
        tail: usize,
    },
}

/// How one mouth looks while a drag is on: `delta` grows it around a snap
/// preview or shrinks it as its tail leaves, rows from `keep` on are
/// dragged out (no width), and `min_width` makes room for a preview.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MouthLook {
    pub delta: f64,
    pub keep: Option<usize>,
    pub min_width: f64,
}

/// What a drag changes in layout, keyed by wrap block id and mouth.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Look {
    pub mouths: HashMap<(String, usize), MouthLook>,
    /// Wrap blocks shown at another width than their own, while it eases.
    pub widths: HashMap<String, f64>,
    /// The chip a value drag carries away, shown blank meanwhile.
    pub vacated: Option<crate::layout::ChipAt>,
    /// The slot a dragged value would drop into.
    pub target: Option<crate::layout::ChipAt>,
    /// A hovered chip.
    pub lit: Option<crate::layout::ChipAt>,
    /// A one-line field being typed into, and its text so far.
    pub editing: Option<Editing>,
    pub instruction_editing: Option<InstructionEditing>,
}

/// A field with the keyboard (`TextLeaf` with active focus).
#[derive(Debug, Clone, PartialEq)]
pub struct Editing {
    pub at: crate::layout::ChipAt,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InstructionEditing {
    pub block: String,
    pub key: String,
    pub index: Option<crate::rows::PieceIndex>,
    pub text: String,
}

/// The attach preview: the dragged block's silhouette where it would land.
#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    pub surface: Surface,
    pub x: f64,
    pub y: f64,
}

/// The canvas mid-drag, in paint order: the other strands, the preview,
/// then the strand the tail came from.
#[derive(Debug, Clone)]
pub struct Frame {
    pub below: Vec<Node>,
    pub preview: Option<Preview>,
    pub above: Option<Node>,
}

/// A block under the pointer.
#[derive(Debug, Clone, PartialEq)]
pub struct Picked {
    pub strand: String,
    pub path: Vec<Step>,
    /// The block's top-left in view coordinates.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The canvas's laid-out strands, with what a drag needs to know about them.
pub struct Board<'a> {
    pub strands: &'a [StrandRef<'a>],
    pub nodes: &'a [Node],
    pub origin: (f64, f64),
}

/// `InstructionBlock.hitTest`: the silhouette, without the notch cut out of
/// its top and with the tab hanging off its bottom.
pub fn hit_test(s: &Surface, x: f64, y: f64) -> bool {
    let inside = |x0: f64, y0: f64, w: f64, h: f64| x >= x0 && y >= y0 && x < x0 + w && y < y0 + h;
    let (w, t) = (s.width, TAB_DEPTH);
    if s.shape != "wrap" {
        let tab = s.shape != "cap";
        let body = if tab { s.height - t } else { s.height };
        if inside(0.0, 0.0, w, body) {
            return !(s.shape != "header" && inside(13.0, 0.0, 30.0, t));
        }
        return tab && inside(13.0, body, 30.0, t);
    }
    if inside(0.0, 0.0, w, s.head_height) {
        return !inside(13.0, 0.0, 30.0, t);
    }
    if inside(s.spine + 13.0, s.head_height, 30.0, t) {
        return true;
    }
    let n = s.mouth_heights.len().max(1);
    let mut top = s.head_height;
    for k in 0..n {
        let mh = s
            .mouth_heights
            .get(k)
            .copied()
            .unwrap_or(crate::layout::EMPTY_MOUTH);
        let bar = top + mh;
        let foot = k == n - 1;
        if inside(0.0, top, s.spine, mh) {
            return true;
        }
        let bar_h = if foot { s.foot_height } else { s.mid_height };
        if inside(0.0, bar, w, bar_h) {
            let flat = s.flat_ends.get(k).copied().unwrap_or(false);
            return !(inside(s.spine + 13.0, bar, 30.0, t) && !flat);
        }
        let tab_x = if foot { 13.0 } else { s.spine + 13.0 };
        if !(foot && !s.foot_tab) && inside(tab_x, bar + bar_h, 30.0, t) {
            return true;
        }
        top = bar + bar_h;
    }
    false
}

/// What takes a press before the block under it does.
pub(crate) fn takes_press(kind: &Kind) -> bool {
    matches!(
        kind,
        // A chip that can't be dragged lets the press through.
        Kind::Chip {
            draggable: true,
            ..
        } | Kind::Leaf { .. }
            | Kind::Combo { .. }
            | Kind::Field
            | Kind::TextField { .. }
            | Kind::Button { .. }
            | Kind::ReporterSettings { .. }
            | Kind::AddComponent(_)
            | Kind::RemoveComponent(_)
            | Kind::EnumLeaf { .. }
            | Kind::Keycap
            | Kind::Pick { .. }
            | Kind::PickButton { .. }
            | Kind::BoxLeaf { .. }
    )
}

/// What hovering lights: block `block`, or only branch piece `piece` of
/// its header's preview, or only parameter `param` of its header.
#[derive(Debug, Clone, PartialEq)]
pub struct Hover {
    pub block: String,
    pub piece: Option<usize>,
    pub param: Option<usize>,
}

/// What a custom block header lets the pointer drag out as a palette entry.
#[derive(Debug, Clone, PartialEq)]
pub enum HeaderPiece {
    /// A branch of its call-site preview, by name (a `RunBranch`).
    Branch(String),
    /// A parameter chip, holding its `Param` value.
    Param(Value),
}

/// A header piece under the pointer, with its header block and box.
#[derive(Debug, Clone, PartialEq)]
pub struct HeaderSource {
    pub kind: HeaderPiece,
    /// The header block's id, strand and path.
    pub block: String,
    pub strand: String,
    pub path: Vec<Step>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Whether a node of `kind` (`w` by `h`) takes hover at (`x`, `y`) from the
/// block under it, as a hover-enabled control does in QML; a plain text field
/// lets it through.
pub(crate) fn takes_hover(kind: &Kind, x: f64, y: f64, w: f64, h: f64) -> bool {
    let inside = |l: f64, t: f64, w: f64, h: f64| x >= l && y >= t && x < l + w && y < t + h;
    match kind {
        // `BoxLeaf`: its text area and its expand button, not the padding.
        Kind::BoxLeaf { .. } => {
            inside(8.0, 7.0, w - 39.0, h - 14.0) || inside(w - 24.0, 3.0, 21.0, 21.0)
        }
        Kind::Chip {
            draggable: true, ..
        }
        | Kind::Combo { .. }
        | Kind::Button { .. }
        | Kind::ReporterSettings { .. }
        | Kind::AddComponent(_)
        | Kind::RemoveComponent(_)
        | Kind::EnumLeaf { .. }
        | Kind::Keycap
        | Kind::Pick { .. }
        | Kind::PickButton { .. }
        | Kind::Structured { .. }
        | Kind::Summary { .. } => inside(0.0, 0.0, w, h),
        _ => false,
    }
}

/// Every block's strand and path in it, by id.
pub(crate) type Paths = HashMap<String, (String, Vec<Step>)>;

fn list_paths(cx: &Context, strand: &str, list: &[Value], base: &[Step], out: &mut Paths) {
    for (i, ins) in list.iter().enumerate() {
        let mut path = base.to_vec();
        path.push(Step {
            index: i,
            slot: None,
        });
        out.insert(
            str_of(ins, "id").to_string(),
            (strand.to_string(), path.clone()),
        );
        for (k, body) in cx.bodies(ins).into_iter().enumerate() {
            if body.is_empty() {
                continue;
            }
            let mut p = path.clone();
            p.last_mut().unwrap().slot = Some(k);
            list_paths(cx, strand, body, &p, out);
        }
    }
}

/// What a reporter branch's strand id starts with (`ValueChip.branchId`).
const BRANCH_PREFIX: &str = "@reporter-branch:";

/// A reporter's branch, which its strand id names.
#[derive(Serialize, Deserialize)]
pub struct Branch {
    pub location: Location,
    pub slot: usize,
}

impl Branch {
    pub fn parse(id: &str) -> Option<Self> {
        serde_json::from_str(id.strip_prefix(BRANCH_PREFIX)?).ok()
    }
}

/// `ValueChip.branchId`: the strand branch `slot` of the reporter at
/// `location` stands for.
pub(crate) fn branch_id(location: Location, slot: usize) -> String {
    let json = serde_json::to_string(&Branch { location, slot }).unwrap();
    format!("{BRANCH_PREFIX}{json}")
}

pub(crate) fn is_branch(strand: &str) -> bool {
    strand.starts_with(BRANCH_PREFIX)
}

/// Where the reporter around branch `strand` sits.
pub(crate) fn branch_owner(strand: &str) -> Option<Location> {
    Branch::parse(strand).map(|b| b.location)
}

/// The canvas item `strand` draws in: itself, or for a reporter's branch the
/// strand or floating value (`FLOATING` and its id) around it.
pub fn root(strand: &str) -> Cow<'_, str> {
    match branch_owner(strand) {
        Some(Location::Field { strand_id, .. }) => root(&strand_id).into_owned().into(),
        Some(Location::Floating { floating_id, .. }) => format!("{FLOATING}{floating_id}").into(),
        None => strand.into(),
    }
}

/// Whether a reporter with branches sits in `node`.
fn has_branches(node: &Node) -> bool {
    matches!(node.kind, Kind::Chip { branches: true, .. }) || node.children.iter().any(has_branches)
}

impl<'a> Board<'a> {
    /// Every block's strand and path, those in reporters' branches included.
    pub(crate) fn paths(&self, cx: &Context) -> Paths {
        let mut out = HashMap::new();
        for s in self.strands {
            list_paths(cx, s.id, s.blocks, &[], &mut out);
        }
        for n in self.nodes.iter().filter(|n| has_branches(n)) {
            // An outer branch's blocks are placed before the reporters in them.
            value_drag::walk(n, 0.0, 0.0, &mut vec![], &mut |node, _, _, at| {
                let Kind::Chip { branches: true, .. } = node.kind else {
                    return;
                };
                let Some((location, value)) = at
                    .and_then(|at| value_drag::location(&out, &at))
                    .zip(node.held.as_deref())
                else {
                    return;
                };
                let lists = value.get("branches").and_then(Value::as_array);
                for (k, list) in lists.into_iter().flatten().enumerate() {
                    if let Some(list) = list.as_array().filter(|l| !l.is_empty()) {
                        let id = branch_id(location.clone(), k);
                        list_paths(cx, &id, list, &[], &mut out);
                    }
                }
            });
        }
        out
    }

    /// Strand `id`'s blocks, or a reporter branch's.
    pub fn blocks(&self, cx: &Context, id: &str) -> Option<&'a [Value]> {
        if !is_branch(id) {
            return self.strands.iter().find(|s| s.id == id).map(|s| s.blocks);
        }
        let Branch { location, slot } = Branch::parse(id)?;
        let value = match &location {
            Location::Floating { floating_id, .. } => {
                let node = self
                    .nodes
                    .iter()
                    .find(|n| matches!(&n.kind, Kind::Floating { id } if id == floating_id))?;
                node.children.first()?.held.as_deref()?
            }
            Location::Field {
                strand_id,
                index,
                field_id,
                ..
            } => {
                let (last, base) = index.split_last()?;
                let list = list_for(cx, self.blocks(cx, strand_id)?, base);
                value_drag::field_value(cx.registry, list.get(last.index)?, field_id)?
            }
        };
        let branches = value_drag::value_argument(value, location.path())?.get("branches");
        // A branch nothing was dropped into yet isn't saved.
        Some(
            branches
                .and_then(|b| b.get(slot)?.as_array())
                .map(Vec::as_slice)
                .unwrap_or_default(),
        )
    }

    /// Block `id` as a press on it would pick it up, wherever it is.
    pub fn picked(&self, cx: &Context, id: &str) -> Option<Picked> {
        let mut hit = None;
        for n in self.nodes {
            n.walk(0.0, 0.0, &mut |node, nx, ny| {
                if matches!(&node.kind, Kind::Block { id: i, .. } if i == id) {
                    hit = Some((nx, ny, node.w, node.h));
                }
            });
        }
        let (x, y, w, h) = hit?;
        let (strand, path) = self.paths(cx).remove(id)?;
        Some(Picked {
            strand,
            path,
            x,
            y,
            w,
            h,
        })
    }

    /// The block a press at `(x, y)` picks up: the topmost one whose
    /// silhouette holds it, unless a value or field on it takes the press.
    pub fn pick(&self, cx: &Context, x: f64, y: f64) -> Option<Picked> {
        let mut hit: Option<(&Node, f64, f64)> = None;
        let mut piece = false;
        for n in self.nodes {
            n.walk(0.0, 0.0, &mut |node, nx, ny| match &node.kind {
                Kind::Block { surface, .. } if hit_test(surface, x - nx, y - ny) => {
                    hit = Some((node, nx, ny));
                    piece = false;
                }
                k if takes_press(k) && x >= nx && y >= ny && x < nx + node.w && y < ny + node.h => {
                    piece = true;
                }
                _ => {}
            });
        }
        let (node, nx, ny) = hit.filter(|_| !piece)?;
        let Kind::Block { id, .. } = &node.kind else {
            unreachable!()
        };
        let (strand, path) = self.paths(cx).remove(id)?;
        Some(Picked {
            strand,
            path,
            x: nx,
            y: ny,
            w: node.w,
            h: node.h,
        })
    }

    /// What the pointer at (`x`, `y`) lights: the top block under it, or a
    /// piece of its header's preview, unless a control that takes hover
    /// (`takes_hover`) sits over it.
    pub fn hover(&self, x: f64, y: f64) -> Option<Hover> {
        let mut hit: Option<Hover> = None;
        let mut piece = 0;
        // The header whose parameter chips the walk is in (`PaletteValue`s).
        let mut header: Option<&str> = None;
        let mut param = 0;
        for n in self.nodes {
            n.walk(0.0, 0.0, &mut |node, nx, ny| match &node.kind {
                Kind::Block {
                    id, ty, surface, ..
                } => {
                    piece = 0;
                    param = 0;
                    header = (ty == "BlockHeader").then_some(id.as_str());
                    if hit_test(surface, x - nx, y - ny) {
                        hit = Some(Hover {
                            block: id.clone(),
                            piece: None,
                            param: None,
                        });
                    }
                }
                Kind::Chip { .. } if header.is_some() => {
                    let over = x >= nx && y >= ny && x < nx + node.w && y < ny + node.h;
                    if over && let Some(block) = header {
                        hit = Some(Hover {
                            block: block.into(),
                            piece: None,
                            param: Some(param),
                        });
                    }
                    param += 1;
                }
                Kind::PreviewPiece { .. } => {
                    let over = x >= nx && y >= ny && x < nx + node.w && y < ny + node.h;
                    if let Some(h) = hit.as_mut().filter(|_| over) {
                        h.piece = Some(piece);
                    }
                    piece += 1;
                }
                k if takes_hover(k, x - nx, y - ny, node.w, node.h) => hit = None,
                _ => {}
            });
        }
        hit
    }

    /// The header piece a press at (`x`, `y`) starts a palette drag from:
    /// a branch piece of its call-site preview or a parameter chip, when
    /// it is on top there.
    pub fn header_source(&self, cx: &Context, x: f64, y: f64) -> Option<HeaderSource> {
        let mut hit: Option<HeaderSource> = None;
        let mut header: Option<&str> = None;
        for n in self.nodes {
            n.walk(0.0, 0.0, &mut |node, nx, ny| {
                let over = x >= nx && y >= ny && x < nx + node.w && y < ny + node.h;
                let at = |kind| HeaderSource {
                    kind,
                    block: header.unwrap_or_default().into(),
                    strand: String::new(),
                    path: vec![],
                    x: nx,
                    y: ny,
                    w: node.w,
                    h: node.h,
                };
                match &node.kind {
                    Kind::Block {
                        id, ty, surface, ..
                    } => {
                        header = (ty == "BlockHeader").then_some(id.as_str());
                        if hit_test(surface, x - nx, y - ny) {
                            hit = None;
                        }
                    }
                    Kind::PreviewPiece { .. } if over && header.is_some() => {
                        let mut name = None;
                        node.walk(0.0, 0.0, &mut |n, _, _| {
                            if let (None, Kind::Text { text, .. }) = (&name, &n.kind) {
                                name = Some(text.clone());
                            }
                        });
                        hit = Some(at(HeaderPiece::Branch(name.unwrap_or_default())));
                    }
                    Kind::Chip { .. } if over && header.is_some() => {
                        if let Some(value) = &node.held {
                            hit = Some(at(HeaderPiece::Param((**value).clone())));
                        }
                    }
                    _ => {}
                }
            });
        }
        let mut hit = hit?;
        (hit.strand, hit.path) = self.paths(cx).remove(&hit.block)?;
        Some(hit)
    }

    pub(crate) fn strand(&self, id: &str) -> Option<&StrandRef<'_>> {
        self.strands.iter().find(|s| s.id == id)
    }
}

/// The list a path's last step indexes into.
pub fn list_for<'v>(cx: &Context, blocks: &'v [Value], base: &[Step]) -> &'v [Value] {
    let mut list = blocks;
    for step in base {
        let Some(ins) = list.get(step.index) else {
            return &[];
        };
        list = cx
            .bodies(ins)
            .get(step.slot.unwrap_or(0))
            .copied()
            .unwrap_or_default();
    }
    list
}

fn p_surface(p: &Picked) -> Surface {
    Surface {
        shape: "stack".into(),
        width: p.w,
        height: p.h,
        head_height: HEAD_HEIGHT,
        mid_height: MID_HEIGHT,
        foot_height: FOOT_HEIGHT,
        spine: SPINE,
        mouth_heights: vec![],
        head_notch: true,
        foot_tab: true,
        flat_ends: vec![],
        part_tab: false,
        part_mouths: vec![],
    }
}

/// Moves every block down by what `shift` shows for it.
fn shift_blocks(
    node: &mut Node,
    targets: &HashMap<String, f64>,
    shift: &mut dyn FnMut(&str, f64) -> f64,
) {
    if let Kind::Block { id, .. } = &node.kind {
        node.y += shift(id, targets.get(id).copied().unwrap_or(0.0));
    }
    for c in &mut node.children {
        shift_blocks(c, targets, shift);
    }
}

/// Hands the block `id` under `node` to `f`, with its parent's position.
fn place(
    node: &mut Node,
    x: f64,
    y: f64,
    id: &str,
    f: &mut impl FnMut(&mut Node, f64, f64),
) -> bool {
    let (x, y) = (x + node.x, y + node.y);
    if matches!(&node.kind, Kind::Block { id: i, .. } if i == id) {
        f(node, x - node.x, y - node.y);
        return true;
    }
    node.children.iter_mut().any(|c| place(c, x, y, id, f))
}

/// A left press on the canvas, until it moves far enough to drag.
#[derive(Debug, Clone)]
pub struct Press {
    pub picked: Picked,
    pub x: f64,
    pub y: f64,
}

impl Press {
    /// Whether the pointer at `(x, y)` has gone far enough to start a drag.
    pub fn past_threshold(&self, x: f64, y: f64) -> bool {
        (x - self.x).hypot(y - self.y) >= DRAG_THRESHOLD
    }
}

/// A tail of blocks being dragged: `BlockDrag.qml` between begin and end.
#[derive(Debug, Clone)]
pub struct BlockDrag {
    pub strand: String,
    pub path: Vec<Step>,
    pub tail: usize,
    pub whole: bool,
    /// Pointer and block top-left at pick-up.
    pub start: (f64, f64),
    pub origin: (f64, f64),
    pub d: (f64, f64),
    pub width: f64,
    pub height: f64,
    /// The whole tail's height, which is what snaps.
    pub tail_height: f64,
    pub ends_cap: bool,
    pub connector: String,
    /// Strands that start with a header block never attach.
    pub fixed: bool,
    pub snap: Option<Snap>,
    /// How much the mouth the tail leaves shrinks.
    pub source_shrink: f64,
    /// The tail's top-level blocks where they were picked up.
    pickup: Vec<(String, f64, f64)>,
    surface: Surface,
    doc_origin: (f64, f64),
    strand_x: f64,
    strand_y: f64,
    containers: Vec<Container>,
}

impl BlockDrag {
    /// Picks `press` up, measuring every container with the tail gone.
    pub fn begin(cx: &Context, board: &Board, press: &Press) -> Out<Option<Self>> {
        let p = &press.picked;
        let branches = crate::menus::branches(cx, board);
        let at = match board.strand(&p.strand) {
            Some(s) => Some((s.x, s.y)),
            None => branches
                .iter()
                .find(|b| b.id == p.strand)
                .map(|b| (b.x - board.origin.0, b.y - board.origin.1)),
        };
        let Some(((strand_x, strand_y), blocks)) = at.zip(board.blocks(cx, &p.strand)) else {
            return Ok(None);
        };
        let (base, last) = p.path.split_at(p.path.len() - 1);
        let list = list_for(cx, blocks, base);
        let tail = &list[last[0].index.min(list.len())..];
        let Some(first) = tail.first() else {
            return Ok(None);
        };
        let whole = p.path.len() == 1 && p.path[0].index == 0;
        let mut heights = HashMap::new();
        let mut widths = HashMap::new();
        for n in board.nodes {
            n.walk(0.0, 0.0, &mut |node, _, _| {
                if let Kind::Block { id, .. } = &node.kind {
                    heights.insert(id.clone(), node.h);
                    widths.insert(id.clone(), node.w);
                }
            });
        }
        let mut surfaces = HashMap::new();
        let mut at = HashMap::new();
        for n in board.nodes {
            n.walk(0.0, 0.0, &mut |node, x, y| {
                if let Kind::Block { id, surface, .. } = &node.kind {
                    surfaces.insert(id.clone(), surface.clone());
                    at.insert(id.clone(), (x, y));
                }
            });
        }
        let pickup = tail
            .iter()
            .filter_map(|b| {
                let id = str_of(b, "id");
                at.get(id).map(|&(x, y)| (id.to_string(), x, y))
            })
            .collect();
        // `mouthHeightFor` over the live heights.
        let mouth = |list: &[Value]| {
            if list.is_empty() {
                return EMPTY_MOUTH;
            }
            let ch: f64 = list
                .iter()
                .map(|b| heights.get(str_of(b, "id")).copied().unwrap_or(58.0))
                .sum::<f64>()
                - TAB_DEPTH * (list.len() as f64 - 1.0);
            let cap = list.last().is_some_and(|b| cx.is_cap(b));
            EMPTY_MOUTH.max(ch - if cap { 0.0 } else { TAB_DEPTH })
        };
        let source_shrink = if p.path.len() > 1 || is_branch(&p.strand) {
            (mouth(list) - mouth(&list[..last[0].index.min(list.len())])).max(0.0)
        } else {
            0.0
        };
        let mut width = p.w;
        let mut tail_height = 0.0;
        for ins in tail {
            let id = str_of(ins, "id");
            width = width.max(widths.get(id).copied().unwrap_or(0.0));
            tail_height += heights.get(id).copied().unwrap_or(58.0);
        }
        tail_height -= TAB_DEPTH * (tail.len() as f64 - 1.0);
        let source = Source {
            strand: &p.strand,
            path: &p.path,
            whole: whole && !is_branch(&p.strand),
        };
        let containers =
            snap::containers(cx, board.strands, &branches, board.origin, Some(source))?;
        Ok(Some(Self {
            strand: p.strand.clone(),
            path: p.path.clone(),
            tail: tail.len(),
            whole,
            start: (press.x, press.y),
            origin: (p.x, p.y),
            d: (0.0, 0.0),
            width,
            height: p.h,
            tail_height,
            ends_cap: tail.last().is_some_and(|b| cx.is_cap(b)),
            connector: cx.registry.connector(str_of(first, "type")).to_string(),
            fixed: cx.registry.is_header(str_of(first, "type")),
            snap: None,
            source_shrink,
            pickup,
            surface: surfaces
                .remove(str_of(first, "id"))
                .unwrap_or_else(|| p_surface(p)),
            doc_origin: board.origin,
            strand_x,
            strand_y,
            containers,
        }))
    }

    /// A fresh block from the palette (`updatePaletteSnap`): no source in
    /// the canvas, the ghost's own size and silhouette, picked up `offset`
    /// from its corner. Its `strand` is empty.
    pub fn palette(
        cx: &Context,
        board: &Board,
        instruction: &Value,
        ghost: &Node,
        offset: (f64, f64),
    ) -> Out<Self> {
        let ty = str_of(instruction, "type");
        let surface = match &ghost.kind {
            Kind::Block { surface, .. } => surface.clone(),
            _ => p_surface(&Picked {
                strand: String::new(),
                path: vec![],
                x: 0.0,
                y: 0.0,
                w: ghost.w,
                h: ghost.h,
            }),
        };
        Ok(Self {
            strand: String::new(),
            path: vec![],
            tail: 1,
            whole: false,
            start: (0.0, 0.0),
            origin: (-offset.0, -offset.1),
            d: (0.0, 0.0),
            width: if ghost.w > 0.0 { ghost.w } else { 200.0 },
            height: ghost.h,
            tail_height: if ghost.h > 0.0 { ghost.h } else { 58.0 },
            ends_cap: cx.is_cap(instruction),
            connector: cx.registry.connector(ty).to_string(),
            fixed: cx.registry.is_header(ty),
            snap: None,
            source_shrink: 0.0,
            pickup: vec![],
            surface,
            doc_origin: board.origin,
            strand_x: 0.0,
            strand_y: 0.0,
            containers: snap::containers(
                cx,
                board.strands,
                &crate::menus::branches(cx, board),
                board.origin,
                None,
            )?,
        })
    }

    /// Where the tail left. A branch emptied by it still takes it back.
    fn source(&self) -> Source<'_> {
        Source {
            strand: &self.strand,
            path: &self.path,
            whole: self.whole && !is_branch(&self.strand),
        }
    }

    /// Whether a drop here puts a branch's tail back where it came from.
    pub fn put_back(&self) -> bool {
        is_branch(&self.strand)
            && self
                .snap
                .as_ref()
                .is_some_and(|s| s.target == self.strand && s.path == self.path)
    }

    /// The dragged block's top-left now.
    pub fn ghost(&self) -> (f64, f64) {
        (self.origin.0 + self.d.0, self.origin.1 + self.d.1)
    }

    pub fn move_to(&mut self, x: f64, y: f64) {
        self.d = (x - self.start.0, y - self.start.1);
        if self.fixed {
            self.snap = None;
            return;
        }
        let prev = self
            .snap
            .as_ref()
            .map(|s| (s.target.as_str(), s.path.as_slice()));
        let snap = snap::find_snap(
            &self.containers,
            self.ghost(),
            self.doc_origin.1,
            Some(self.source()),
            prev,
            Stack {
                height: self.tail_height,
                ends_cap: self.ends_cap,
                connector: &self.connector,
            },
        );
        self.snap = snap;
    }

    /// Every spot the tail could snap to, in container order. None for a
    /// stack that starts with a header.
    pub fn drop_targets(&self) -> Vec<Snap> {
        if self.fixed {
            return vec![];
        }
        snap::drop_targets(
            &self.containers,
            self.doc_origin.1,
            Some(self.source()),
            Stack {
                height: self.tail_height,
                ends_cap: self.ends_cap,
                connector: &self.connector,
            },
        )
    }

    /// Puts the tail at `ghost` (its top-left) aiming at `snap`, as the
    /// keyboard moves it rather than the pointer.
    pub fn aim(&mut self, snap: Option<Snap>, ghost: (f64, f64)) {
        self.d = (ghost.0 - self.origin.0, ghost.1 - self.origin.1);
        self.snap = snap.filter(|_| !self.fixed);
    }

    /// `applySnap`: how far rows after the insertion point move down, and
    /// how much a mouth it lands in grows.
    fn gap(&self, s: &Snap) -> (f64, f64) {
        let g = self.tail_height;
        let shift = if s.target_y.is_some() {
            0.0
        } else {
            (g - TAB_DEPTH).max(0.0)
        };
        let grow = if s.empty {
            (EMPTY_MOUTH.max(g - if self.ends_cap { 0.0 } else { TAB_DEPTH }) - EMPTY_MOUTH)
                .max(0.0)
        } else if s.at_end && self.ends_cap {
            g.max(0.0)
        } else {
            (g - TAB_DEPTH).max(0.0)
        };
        (shift, grow)
    }

    /// The mouths this drag changes: the one the tail leaves, and the one
    /// the preview snaps into.
    pub fn look(&self, cx: &Context, board: &Board) -> Look {
        let mut look = Look::default();
        let id_at = |strand: &str, path: &[Step]| -> Option<String> {
            let (last, base) = path.split_last()?;
            list_for(cx, board.blocks(cx, strand)?, base)
                .get(last.index)
                .map(|b| str_of(b, "id").to_string())
        };
        // The mouth around `path`: a wrap block's, or a reporter's branch.
        let mouth = |strand: &str, path: &[Step]| -> Option<(String, usize)> {
            let (_, wrap) = path.split_last()?;
            if let Some(last) = wrap.last() {
                return Some((id_at(strand, wrap)?, last.slot.unwrap_or(0)));
            }
            let Branch { location, slot } = Branch::parse(strand)?;
            let key = match &location {
                Location::Floating { floating_id, path } => {
                    chip_key(&format!("{FLOATING}{floating_id}"), "", path)
                }
                Location::Field {
                    strand_id,
                    index,
                    field_id,
                    path,
                } => chip_key(&id_at(strand_id, index)?, field_id, path),
            };
            Some((key, slot))
        };
        if let Some(at) = mouth(&self.strand, &self.path) {
            let m = look.mouths.entry(at).or_default();
            m.delta -= self.source_shrink;
            m.keep = self.path.last().map(|s| s.index);
        }
        if let Some(s) = &self.snap
            && let Some(at) = mouth(&s.target, &s.path)
        {
            let m = look.mouths.entry(at).or_default();
            m.delta += self.gap(s).1;
            m.min_width = self.width;
        }
        look
    }

    /// Lays the canvas out as it looks now: mouths opened and closed, rows
    /// after the snap moved down, the tail under the pointer and outlined.
    pub fn frame(&self, cx: &Context, board: &Board) -> Out<Frame> {
        self.frame_with(cx, board, &self.look(cx, board), &mut |_, t| t)
    }

    /// How far each block after the snap point moves down, by id.
    pub fn shifts(&self, cx: &Context, board: &Board) -> HashMap<String, f64> {
        let mut out = HashMap::new();
        let Some(snap) = &self.snap else {
            return out;
        };
        let Some(blocks) = board.blocks(cx, &snap.target) else {
            return out;
        };
        let (base, last) = snap.path.split_at(snap.path.len() - 1);
        let shift = self.gap(snap).0;
        for (i, b) in list_for(cx, blocks, base)
            .iter()
            .enumerate()
            .skip(last[0].index)
        {
            if !self.path.is_empty() && snap.target == self.strand && self.dragged(base, i) {
                continue;
            }
            out.insert(str_of(b, "id").to_string(), shift);
        }
        out
    }

    /// `frame` laid out with `look`, and each block's shift as `shift`
    /// shows it (id, target): how a frontend eases the gap.
    pub fn frame_with(
        &self,
        cx: &Context,
        board: &Board,
        look: &Look,
        shift: &mut dyn FnMut(&str, f64) -> f64,
    ) -> Out<Frame> {
        let targets = self.shifts(cx, board);
        let cx = Context {
            registry: cx.registry,
            measure: cx.measure,
            variables: cx.variables,
            lists: cx.lists,
            dicts: cx.dicts,
            definitions: cx.definitions,
            origin: Default::default(),
            look: Some(look),
            trail: Default::default(),
        };
        let mut nodes = vec![];
        for s in board.strands {
            let (x, y) = (s.x + board.origin.0, s.y + board.origin.1);
            nodes.push((Cow::from(s.id), cx.strand(s.id, x, y, s.blocks)?));
        }
        // Floating reporters too, where a branch can open or close.
        for n in board.nodes {
            if let Kind::Floating { id } = &n.kind
                && has_branches(n)
                && let Some(value) = n.children.first().and_then(|c| c.held.as_deref())
            {
                let node = cx.floating(id, value, n.x, n.y)?;
                nodes.push((format!("{FLOATING}{id}").into(), node));
            }
        }
        let source = root(&self.strand);
        let blocks = board.blocks(&cx, &self.strand).unwrap_or_default();
        let mut below = vec![];
        let mut above = None;
        for (id, mut node) in nodes {
            shift_blocks(&mut node, &targets, shift);
            if id == source {
                // The blocks holding the tail sit over their later siblings.
                for k in 1..self.path.len() {
                    let (base, last) = self.path[..k].split_at(k - 1);
                    if let Some(b) = list_for(&cx, blocks, base).get(last[0].index) {
                        place(&mut node, 0.0, 0.0, str_of(b, "id"), &mut |n, _, _| {
                            n.z = 50.0
                        });
                    }
                }
                for (id, px, py) in &self.pickup {
                    let (tx, ty) = (px + self.d.0, py + self.d.1);
                    place(&mut node, 0.0, 0.0, id, &mut |n, x, y| {
                        n.x = tx - x;
                        n.y = ty - y;
                        n.z = 50.0;
                        if let Kind::Block { lit, .. } = &mut n.kind {
                            *lit = true;
                        }
                    });
                }
                above = Some(node);
            } else {
                below.push(node);
            }
        }
        // A reporter moves its branches as it grows, so the preview follows.
        let moved = self.snap.as_ref().filter(|s| is_branch(&s.target));
        let (dx, dy) = moved
            .and_then(|s| {
                let was = self
                    .containers
                    .iter()
                    .find(|c| c.strand == s.target && c.base.is_empty())?;
                let nodes: Vec<Node> = below.iter().chain(&above).cloned().collect();
                let now = crate::menus::branches(
                    &cx,
                    &Board {
                        nodes: &nodes,
                        ..*board
                    },
                );
                let now = now.iter().find(|b| b.id == s.target)?;
                Some((now.x - was.x, now.y - was.y))
            })
            .unwrap_or_default();
        let preview = self.snap.as_ref().map(|s| Preview {
            surface: Surface {
                width: self.width.max(120.0),
                height: self.height.max(20.0),
                head_notch: true,
                foot_tab: true,
                // `shapeInfoFor` names mouth connectors only for a wrap.
                part_mouths: if self.surface.shape == "wrap" {
                    self.surface.part_mouths.clone()
                } else {
                    vec![]
                },
                ..self.surface.clone()
            },
            x: s.x + dx,
            y: s.y + dy,
        });
        Ok(Frame {
            below,
            preview,
            above,
        })
    }

    /// Whether row `i` of the list at `base` in the source strand moves
    /// with the pointer.
    fn dragged(&self, base: &[Step], i: usize) -> bool {
        let (src, last) = self.path.split_at(self.path.len() - 1);
        base == src && i >= last[0].index
    }

    /// The drop at `(x, y)`; `inside` says whether that is still over the canvas.
    pub fn end(mut self, x: f64, y: f64, inside: bool) -> Edit {
        self.move_to(x, y);
        if !inside {
            return Edit::Outside {
                strand: self.strand,
                path: self.path,
                tail: self.tail,
            };
        }
        self.finish()
    }

    /// The drop where the tail is now, its snap as it stands.
    pub fn finish(mut self) -> Edit {
        if let Some(s) = self.snap.take().filter(|s| !s.target.is_empty()) {
            return if self.whole {
                Edit::StrandsMerged {
                    strand: self.strand,
                    target: s.target,
                    path: s.path,
                    target_y: s.target_y,
                }
            } else {
                Edit::TailMerged {
                    strand: self.strand,
                    path: self.path,
                    target: s.target,
                    target_path: s.path,
                    target_y: s.target_y,
                }
            };
        }
        let (dx, dy) = self.d;
        if self.whole {
            Edit::StrandMoved {
                strand: self.strand,
                x: js_round(self.strand_x + dx),
                y: js_round(self.strand_y + dy),
            }
        } else {
            let (gx, gy) = self.ghost();
            Edit::InstructionSplit {
                strand: self.strand,
                path: self.path,
                x: js_round(gx - self.doc_origin.0),
                y: js_round(gy - self.doc_origin.1),
            }
        }
    }
}

/// The list `base` names inside `blocks`, to change.
pub(crate) fn list_mut<'v>(
    cx: &Context,
    blocks: &'v mut Vec<Value>,
    base: &[Step],
) -> Option<&'v mut Vec<Value>> {
    let Some((step, rest)) = base.split_first() else {
        return Some(blocks);
    };
    let ins = blocks.get_mut(step.index)?;
    let slot = step.slot.unwrap_or(0);
    let body = if str_of(ins, "type") == "BranchCallBlock" {
        ins.get_mut("branches")?.as_array_mut()?.get_mut(slot)?
    } else {
        let key = cx
            .registry
            .mouth_keys(str_of(ins, "type"))
            .get(slot)?
            .clone();
        let o = ins.as_object_mut()?;
        o.entry(key).or_insert_with(|| Value::Array(vec![]))
    };
    list_mut(cx, body.as_array_mut()?, rest)
}

/// Applies `edit` to a document's strands as JSON: what a host does with
/// the core's edit operations, for hosts and tools that keep JSON. `id`
/// names a strand a split makes. False if the edit no longer fits.
pub fn apply(
    cx: &Context,
    strands: &mut Vec<Value>,
    edit: &Edit,
    id: impl FnOnce() -> String,
) -> bool {
    let find = |strands: &[Value], id: &str| strands.iter().position(|s| str_of(s, "id") == id);
    fn blocks(s: &mut Value) -> Option<&mut Vec<Value>> {
        s.get_mut("instructions")?.as_array_mut()
    }
    // Takes the tail at `path` out of strand `i`.
    let take = |strands: &mut Vec<Value>, i: usize, path: &[Step]| -> Option<Vec<Value>> {
        let (base, last) = path.split_at(path.len().checked_sub(1)?);
        let list = list_mut(cx, blocks(&mut strands[i])?, base)?;
        let at = last[0].index;
        (at < list.len()).then(|| list.split_off(at))
    };
    let put = |strands: &mut Vec<Value>, i: usize, path: &[Step], tail: Vec<Value>| -> bool {
        let Some((base, last)) = path.split_last().map(|(l, b)| (b, l)) else {
            return false;
        };
        let Some(list) = blocks(&mut strands[i]).and_then(|b| list_mut(cx, b, base)) else {
            return false;
        };
        let at = last.index.min(list.len());
        list.splice(at..at, tail);
        true
    };
    match edit {
        Edit::StrandMoved { strand, x, y } => {
            let Some(i) = find(strands, strand) else {
                return false;
            };
            strands[i]["x"] = (*x).into();
            strands[i]["y"] = (*y).into();
            true
        }
        Edit::InstructionSplit { strand, path, x, y } => {
            let Some(i) = find(strands, strand) else {
                return false;
            };
            let Some(tail) = take(strands, i, path) else {
                return false;
            };
            strands.push(serde_json::json!({"id": id(), "x": x, "y": y, "instructions": tail}));
            true
        }
        Edit::StrandsMerged {
            strand,
            target,
            path,
            target_y,
        } => {
            let (Some(i), Some(_)) = (find(strands, strand), find(strands, target)) else {
                return false;
            };
            if strand == target {
                return false;
            }
            let dragged = strands.remove(i);
            let t = find(strands, target).unwrap();
            let tail = dragged["instructions"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            if let Some(y) = target_y {
                strands[t]["y"] = (*y).into();
            }
            put(strands, t, path, tail)
        }
        Edit::TailMerged {
            strand,
            path,
            target,
            target_path,
            target_y,
        } => {
            let (Some(i), Some(t)) = (find(strands, strand), find(strands, target)) else {
                return false;
            };
            // Snap targets in the tail's own list all lie before it, so
            // taking it first moves none of them.
            let Some(tail) = take(strands, i, path) else {
                return false;
            };
            if let Some(y) = target_y {
                strands[t]["y"] = (*y).into();
            }
            put(strands, t, target_path, tail)
        }
        Edit::Outside { .. } => false,
    }
}
