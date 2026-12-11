//! The canvas's right-click menus (BlockMenu, a ValueChip's menu, CanvasMenu):
//! what a right click at a point opens, the rows it shows, and what each row
//! sends. Held to the QML by `tests/parity/menu.sh`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use std::collections::HashMap;

use crate::drag::{Board, hit_test};
use crate::layout::{Context, FLOATING, Kind, str_of};
use crate::popups::{MENU_WIDTH, MenuItem};
use crate::snap::Step;
use crate::value_drag::{Location, location, walk};

const MENU_ROW: f64 = 34.0;
const MENU_PADDING: f64 = 5.0;

/// A host's own menu entry (`BlockRegistry.blockMenu`/`canvasMenu`, a chip's
/// `extraMenu`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct HostItem {
    pub id: String,
    pub icon: String,
    pub text: String,
    pub danger: bool,
}

/// What a right click lands on.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// A block: its strand, path and instruction.
    Block {
        strand: String,
        path: Vec<Step>,
        instruction: Value,
    },
    /// A value chip, holding this value.
    Value(Value),
    /// A floating value's own chip (`FloatingValue`'s `extraMenu`).
    Floating { id: String, value: Value },
    /// A comment card (`CommentCard`'s menu).
    Comment(String),
    /// The canvas background, at this canvas point.
    Canvas(i64, i64),
    /// A field or button that keeps the click to itself.
    Nothing,
}

/// What a menu row does.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Host(String),
    EditBlock,
    Copy,
    CopyAll,
    Duplicate,
    Cut,
    Comment,
    Details,
    Delete,
    Clear,
    Paste,
    AddComment,
}

/// What the canvas sends when a row is chosen, named for BlockCanvas's signals.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Sent {
    BlockMenuAction {
        action: String,
        strand: String,
        path: Vec<Step>,
        instruction: Value,
    },
    InstructionDuplicated {
        strand: String,
        path: Vec<Step>,
        instruction: Value,
    },
    InstructionRemoved {
        strand: String,
        path: Vec<Step>,
    },
    CommentForInstructionRequested {
        instruction: Value,
    },
    DetailsRequested {
        #[serde(rename = "type")]
        ty: String,
    },
    CanvasMenuAction {
        action: String,
        x: i64,
        y: i64,
    },
    CanvasNoteRequested {
        x: i64,
        y: i64,
    },
    ClearRequested,
    CommentRemoved {
        comment: String,
    },
    FloatingValueRemoved {
        floating: String,
    },
}

/// What the host puts in the menus.
#[derive(Debug, Clone)]
pub struct MenuSetup {
    pub block_menu: Vec<HostItem>,
    pub canvas_menu: Vec<HostItem>,
    pub offer_clear: bool,
    pub clear_text: String,
    pub clear_icon: String,
    pub can_paste: bool,
}

impl Default for MenuSetup {
    fn default() -> Self {
        MenuSetup {
            block_menu: vec![],
            canvas_menu: vec![],
            offer_clear: true,
            clear_text: "Delete all blocks".into(),
            clear_icon: "trash".into(),
            can_paste: false,
        }
    }
}

/// A menu's rows and what each does.
pub type Menu = Vec<(MenuItem, Action)>;

fn row(icon: &str, text: &str, action: Action) -> (MenuItem, Action) {
    (
        MenuItem {
            text: text.into(),
            icon_name: icon.into(),
            enabled: true,
            ..Default::default()
        },
        action,
    )
}

fn host_rows(items: &[HostItem]) -> Menu {
    items
        .iter()
        .map(|h| {
            let mut r = row(&h.icon, &h.text, Action::Host(h.id.clone()));
            r.0.danger = h.danger;
            r
        })
        .collect()
}

/// Fields, combo boxes and keycaps keep a right press, and so does a definition
/// header's branch piece (a BlockDragArea with no menu). Buttons don't.
fn keeps_right_click(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Leaf { .. }
            | Kind::EnumLeaf { .. }
            | Kind::Combo { .. }
            | Kind::TextField { .. }
            | Kind::Keycap
    ) || matches!(
        kind,
        Kind::Surface {
            fill: Some("panelRaised"),
            ..
        }
    )
}

/// A block's strand, path and instruction.
type Placed = (String, Vec<Step>, Value);

fn place_list(
    cx: &Context,
    strand: &str,
    list: &[Value],
    base: &[Step],
    out: &mut HashMap<String, Placed>,
) {
    for (i, ins) in list.iter().enumerate() {
        let mut path = base.to_vec();
        path.push(Step {
            index: i,
            slot: None,
        });
        out.insert(
            str_of(ins, "id").to_string(),
            (strand.to_string(), path.clone(), ins.clone()),
        );
        for (k, body) in cx.bodies(ins).into_iter().enumerate() {
            let mut p = path.clone();
            p.last_mut().unwrap().slot = Some(k);
            place_list(cx, strand, body, &p, out);
        }
    }
}

/// `ValueChip.branchId`: the strand a reporter's branch stands for.
#[derive(Serialize)]
struct BranchId<'a> {
    location: &'a Location,
    slot: usize,
}

/// Every block on the board by id, those in reporters' branches included.
fn placed(cx: &Context, board: &Board) -> HashMap<String, Placed> {
    let mut out = HashMap::new();
    for s in board.strands {
        place_list(cx, s.id, s.blocks, &[], &mut out);
    }
    // A branch's location needs its own block placed first.
    loop {
        let ids: HashMap<String, (String, Vec<Step>)> = out
            .iter()
            .map(|(k, (s, p, _))| (k.clone(), (s.clone(), p.clone())))
            .collect();
        let mut found = vec![];
        for n in board.nodes {
            walk(n, 0.0, 0.0, &mut vec![], &mut |node, _, _, at| {
                let Kind::Chip { branches: true, .. } = node.kind else {
                    return;
                };
                let (Some(at), Some(v)) = (at, node.held.as_deref()) else {
                    return;
                };
                let Some(loc) = location(&ids, &at) else {
                    return;
                };
                let lists = v.get("branches").and_then(Value::as_array);
                for (k, list) in lists.into_iter().flatten().enumerate() {
                    let id = serde_json::to_string(&BranchId {
                        location: &loc,
                        slot: k,
                    })
                    .unwrap();
                    let list = list.as_array().cloned().unwrap_or_default();
                    found.push((format!("@reporter-branch:{id}"), list));
                }
            });
        }
        let before = out.len();
        for (strand, list) in found {
            place_list(cx, &strand, &list, &[], &mut out);
        }
        if out.len() == before {
            return out;
        }
    }
}

/// What a right click at view point `(x, y)` lands on: the innermost value
/// chip, else a field that keeps it, else the topmost block, else the canvas.
pub fn target(cx: &Context, board: &Board, x: f64, y: f64) -> Target {
    let mut top: Option<Target> = None;
    let mut block: Option<String> = None;
    for n in board.nodes {
        walk(n, 0.0, 0.0, &mut vec![], &mut |node, nx, ny, at| {
            let over = x >= nx && y >= ny && x < nx + node.w && y < ny + node.h;
            match &node.kind {
                Kind::Chip { .. } if over && at.as_ref().is_some_and(|a| a.path.is_empty()) => {
                    let value = node.held.as_deref().cloned().unwrap_or(Value::Null);
                    let at = at.unwrap();
                    top = match at.block.strip_prefix(FLOATING) {
                        Some(id) => Some(Target::Floating {
                            id: id.into(),
                            value,
                        }),
                        None if str_of(&value, "kind") != "Bool" => Some(Target::Value(value)),
                        None => top.take(),
                    };
                }
                Kind::Block { surface, id, .. } if hit_test(surface, x - nx, y - ny) => {
                    block = Some(id.clone());
                    top = None;
                }
                Kind::Chip { .. } if over => {
                    // A header parameter holds its drag value but opens a bare menu.
                    let value = node
                        .held
                        .as_deref()
                        .filter(|_| node.slot.is_some())
                        .cloned()
                        .unwrap_or(Value::Null);
                    // An empty boolean slot opens nothing of its own.
                    if str_of(&value, "kind") != "Bool" {
                        top = Some(Target::Value(value));
                    }
                }
                k if over && keeps_right_click(k) => top = Some(Target::Nothing),
                _ => {}
            }
        });
    }
    if let Some(t) = top {
        return t;
    }
    if let Some(id) = block {
        let Some((strand, path, instruction)) = placed(cx, board).remove(&id) else {
            return Target::Nothing;
        };
        return Target::Block {
            strand,
            path,
            instruction,
        };
    }
    Target::Canvas(
        (x - board.origin.0).round() as i64,
        (y - board.origin.1).round() as i64,
    )
}

fn is_custom(ins: &Value) -> bool {
    matches!(
        str_of(ins, "type"),
        "CallBlock" | "BranchCallBlock" | "BlockHeader"
    )
}

/// The rows a right click on `target` shows.
pub fn menu(target: &Target, setup: &MenuSetup, has_comment: bool) -> Menu {
    match target {
        Target::Block { instruction, .. } => {
            let mut rows = host_rows(&setup.block_menu);
            if str_of(instruction, "type") == "BlockHeader" {
                rows.push(row("blocks", "Edit block", Action::EditBlock));
            }
            rows.push(row("copy", "Copy block", Action::Copy));
            rows.push(row("layers", "Copy all", Action::CopyAll));
            rows.push(row(
                "corner-down-right",
                "Duplicate block",
                Action::Duplicate,
            ));
            rows.push(row("scissors", "Cut block", Action::Cut));
            let comment = if has_comment {
                "Comment"
            } else {
                "Add Comment"
            };
            rows.push(row("message-square", comment, Action::Comment));
            rows.push(row("info", "Details", Action::Details));
            let mut delete = row("trash", "Delete block", Action::Delete);
            delete.0.danger = true;
            rows.push(delete);
            rows
        }
        Target::Value(_) => vec![row("info", "Details", Action::Details)],
        Target::Floating { .. } => {
            let mut delete = row("trash", "Delete value", Action::Delete);
            delete.0.danger = true;
            vec![row("info", "Details", Action::Details), delete]
        }
        Target::Comment(_) => {
            let mut delete = row("trash", "Delete comment", Action::Delete);
            delete.0.danger = true;
            vec![delete]
        }
        Target::Canvas(..) => {
            let mut rows = host_rows(&setup.canvas_menu);
            if setup.offer_clear {
                let mut clear = row(&setup.clear_icon, &setup.clear_text, Action::Clear);
                clear.0.danger = true;
                rows.push(clear);
            }
            let mut paste = row("clipboard-paste", "Paste", Action::Paste);
            paste.0.enabled = setup.can_paste;
            rows.push(paste);
            rows.push(row("message-square", "Add Comment", Action::AddComment));
            rows
        }
        Target::Nothing => vec![],
    }
}

/// `ValueChip.detailsRequested`'s type: a call's block, an operator, else the
/// value's kind.
fn value_type(v: &Value) -> String {
    match str_of(v, "kind") {
        "Call" => str_of(v, "block_id").into(),
        "Op" => str_of(v, "op").into(),
        "" => "Value".into(),
        k => k.into(),
    }
}

/// What choosing `action` on `target`'s menu sends.
pub fn sent(target: &Target, action: &Action) -> Option<Sent> {
    let menu_action = |name: &str| match target {
        Target::Block {
            strand,
            path,
            instruction,
        } => Some(Sent::BlockMenuAction {
            action: name.into(),
            strand: strand.clone(),
            path: path.clone(),
            instruction: instruction.clone(),
        }),
        Target::Canvas(x, y) => Some(Sent::CanvasMenuAction {
            action: name.into(),
            x: *x,
            y: *y,
        }),
        _ => None,
    };
    match (target, action) {
        (_, Action::Host(id)) => menu_action(id),
        (_, Action::EditBlock) => menu_action("edit_block"),
        (_, Action::Copy) => menu_action("copy"),
        (_, Action::CopyAll) => menu_action("copy_all"),
        (_, Action::Cut) => menu_action("cut"),
        (_, Action::Paste) => menu_action("paste"),
        (
            Target::Block {
                strand,
                path,
                instruction,
            },
            Action::Duplicate,
        ) => Some(Sent::InstructionDuplicated {
            strand: strand.clone(),
            path: path.clone(),
            instruction: instruction.clone(),
        }),
        (Target::Block { strand, path, .. }, Action::Delete) => Some(Sent::InstructionRemoved {
            strand: strand.clone(),
            path: path.clone(),
        }),
        (Target::Block { instruction, .. }, Action::Comment) => {
            Some(Sent::CommentForInstructionRequested {
                instruction: instruction.clone(),
            })
        }
        (Target::Block { instruction, .. }, Action::Details) => Some(Sent::DetailsRequested {
            ty: if is_custom(instruction) {
                str_of(instruction, "block_id").into()
            } else {
                str_of(instruction, "type").into()
            },
        }),
        // A header's own chips (parameters) aren't wired to the canvas.
        (Target::Value(Value::Null), _) => None,
        (Target::Value(v), Action::Details) => Some(Sent::DetailsRequested { ty: value_type(v) }),
        (Target::Canvas(x, y), Action::AddComment) => {
            Some(Sent::CanvasNoteRequested { x: *x, y: *y })
        }
        (Target::Canvas(..), Action::Clear) => Some(Sent::ClearRequested),
        (Target::Floating { value, .. }, Action::Details) => Some(Sent::DetailsRequested {
            ty: value_type(value),
        }),
        (Target::Floating { id, .. }, Action::Delete) => Some(Sent::FloatingValueRemoved {
            floating: id.clone(),
        }),
        (Target::Comment(id), Action::Delete) => Some(Sent::CommentRemoved {
            comment: id.clone(),
        }),
        _ => None,
    }
}

/// Where a menu with `rows` rows opened at `(x, y)` stands: Popup keeps it
/// inside a `window` sized `(w, h)`.
pub fn place(rows: usize, x: f64, y: f64, window: (f64, f64)) -> (f64, f64) {
    let h = rows as f64 * MENU_ROW + 2.0 * MENU_PADDING;
    (
        x.min(window.0 - MENU_WIDTH).max(0.0),
        y.min(window.1 - h).max(0.0),
    )
}

/// Every reporter branch on the board (`BlockCanvas.branchContainers`), in
/// tree order, with the blocks each sits in for a drag to leave alone.
pub fn branches(cx: &Context, board: &Board) -> Vec<crate::snap::BranchRef> {
    let placed = placed(cx, board);
    let ids: HashMap<String, (String, Vec<Step>)> = placed
        .iter()
        .map(|(k, (s, p, _))| (k.clone(), (s.clone(), p.clone())))
        .collect();
    // The blocks around each chip, by the chip's address.
    let mut around: HashMap<*const crate::layout::Node, Vec<String>> = HashMap::new();
    fn blocks(
        n: &crate::layout::Node,
        trail: &mut Vec<String>,
        out: &mut HashMap<*const crate::layout::Node, Vec<String>>,
    ) {
        let id = match &n.kind {
            Kind::Block { id, .. } => Some(id.clone()),
            _ => None,
        };
        if let Some(id) = &id {
            trail.push(id.clone());
        }
        if let Kind::Chip { branches: true, .. } = n.kind {
            out.insert(n as *const _, trail.clone());
        }
        for c in &n.children {
            blocks(c, trail, out);
        }
        if id.is_some() {
            trail.pop();
        }
    }
    for n in board.nodes {
        blocks(n, &mut vec![], &mut around);
    }
    let mut out = vec![];
    for n in board.nodes {
        walk(n, 0.0, 0.0, &mut vec![], &mut |node, nx, ny, at| {
            let Kind::Chip { branches: true, .. } = node.kind else {
                return;
            };
            let (Some(at), Some(v)) = (at, node.held.as_deref()) else {
                return;
            };
            let Some(loc) = location(&ids, &at) else {
                return;
            };
            let Some(body) = node.children.first() else {
                return;
            };
            let owners: Vec<(String, Vec<Step>)> = around
                .get(&(node as *const _))
                .into_iter()
                .flatten()
                .filter_map(|b| ids.get(b).cloned())
                .collect();
            let Some(Kind::Surface { surface, .. }) = body.children.first().map(|n| &n.kind) else {
                return;
            };
            for k in 0..surface.mouth_heights.len() {
                let Some(g) = body.children.get(1 + k) else {
                    continue;
                };
                let id = serde_json::to_string(&BranchId {
                    location: &loc,
                    slot: k,
                })
                .unwrap();
                out.push(crate::snap::BranchRef {
                    id: format!("@reporter-branch:{id}"),
                    x: nx + body.x + g.x,
                    y: ny + body.y + g.y,
                    list: v["branches"][k].as_array().cloned().unwrap_or_default(),
                    owners: owners.clone(),
                });
            }
        });
    }
    out
}
