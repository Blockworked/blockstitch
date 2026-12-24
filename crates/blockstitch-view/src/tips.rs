//! What a canvas tooltip points at: the marks and row controls Qt gives a
//! `ToolTip`, with its default text and delay.

use std::time::Duration;

use crate::drag::{hit_test, takes_press};
use crate::layout::{Kind, Node, centred};
use crate::marks::{MarkHit, Marks, badge_at, mark_at};

/// A canvas piece that shows a tooltip on hover.
#[derive(Debug, Clone, PartialEq)]
pub enum TipTarget {
    /// Block `block`'s breakpoint bar.
    Breakpoint {
        block: String,
    },
    /// Block `block`'s marker; `text` is its message.
    Marker {
        block: String,
        text: String,
    },
    /// The marked strand's badge on block `block`.
    StrandBadge {
        block: String,
    },
    /// A picker slot or button asking for `action`, with the registry's tip.
    Pick {
        action: String,
        tip: Option<String>,
    },
    KeyCapture,
    AddComponent,
    /// A component's "x", removing `label`.
    RemoveComponent {
        label: String,
    },
    /// A focused text slot's expand button (`multiline: false`) or a text
    /// box's (`multiline: true`).
    Expand {
        multiline: bool,
    },
    /// A row's button, which has no tooltip but lights.
    Button,
}

impl TipTarget {
    /// Qt's text, before the host's translation; None shows nothing.
    pub fn default_text(&self, strand_mark: Option<&str>) -> Option<String> {
        Some(match self {
            TipTarget::Breakpoint { .. } => "Breakpoint: runs pause here. Click to remove.".into(),
            TipTarget::Marker { text, .. } => text.clone(),
            TipTarget::StrandBadge { .. } => strand_mark?.to_string(),
            TipTarget::Pick { tip, .. } => tip.clone()?,
            TipTarget::KeyCapture => "Click to set key, or drop a variable here".into(),
            TipTarget::AddComponent => "Add an option".into(),
            TipTarget::RemoveComponent { label } => format!("Remove {label}"),
            TipTarget::Expand { multiline: false } => {
                "Edit in a bigger box (Shift+Enter adds a line)".into()
            }
            TipTarget::Expand { multiline: true } => "Edit in a bigger box".into(),
            TipTarget::Button => return None,
        })
        .filter(|t: &String| !t.is_empty())
    }

    /// Qt's `ToolTip.delay` for it.
    pub fn delay(&self) -> Duration {
        Duration::from_millis(match self {
            TipTarget::Marker { .. } => 200,
            TipTarget::Breakpoint { .. } | TipTarget::StrandBadge { .. } => 300,
            TipTarget::AddComponent
            | TipTarget::RemoveComponent { .. }
            | TipTarget::Expand { .. } => 400,
            TipTarget::Pick { .. } | TipTarget::KeyCapture | TipTarget::Button => 500,
        })
    }
}

/// The tooltip target at world point (`x`, `y`) on `nodes` (painted in
/// order): marks first, as they paint on top, then the topmost row control.
pub fn tip_at(nodes: &[&Node], x: f64, y: f64) -> Option<TipTarget> {
    tip_hit(nodes, x, y).map(|hit| hit.target)
}

/// Keep the geometry from the same hit test that resolved overlapping blocks.
pub struct TipHit {
    pub target: TipTarget,
    pub rect: (f64, f64, f64, f64),
    /// The theme fill it takes while hovered, and whether its border turns
    /// to the accent.
    pub hover: Option<(&'static str, bool)>,
}

pub fn tip_hit(nodes: &[&Node], x: f64, y: f64) -> Option<TipHit> {
    let mark = |target| {
        Some(TipHit {
            target,
            rect: (x, y, 0., 0.),
            hover: None,
        })
    };
    if let Some(block) = badge_at(nodes.iter().copied(), x, y) {
        return mark(TipTarget::StrandBadge { block });
    }
    match mark_at(nodes.iter().copied(), x, y) {
        Some(MarkHit::Breakpoint(block)) => return mark(TipTarget::Breakpoint { block }),
        Some(MarkHit::Marker(block)) => {
            let text = find_marks(nodes, &block)?.mark.clone().unwrap_or_default();
            return mark(TipTarget::Marker { block, text });
        }
        None => {}
    }
    let mut top = None;
    for n in nodes {
        n.walk(0., 0., &mut |node, nx, ny| {
            control(node, nx, ny, x, y, &mut top)
        });
    }
    top
}

fn control(node: &Node, nx: f64, ny: f64, x: f64, y: f64, top: &mut Option<TipHit>) {
    let inside = |l: f64, t: f64, w: f64, h: f64| {
        x >= nx + l && y >= ny + t && x < nx + l + w && y < ny + t + h
    };
    let over = inside(0.0, 0.0, node.w, node.h);
    let hit = match &node.kind {
        Kind::Block { surface, .. } if hit_test(surface, x - nx, y - ny) => Some(None),
        Kind::Pick { action, tip } | Kind::PickButton { action, tip, .. } if over => {
            Some(Some(TipTarget::Pick {
                action: action.clone(),
                tip: tip.clone(),
            }))
        }
        Kind::Button { .. } | Kind::ReporterSettings { .. } if over => {
            Some(Some(TipTarget::Button))
        }
        Kind::Keycap if over => Some(Some(TipTarget::KeyCapture)),
        Kind::AddComponent(_) if over => Some(Some(TipTarget::AddComponent)),
        Kind::RemoveComponent(c) if over => Some(Some(TipTarget::RemoveComponent {
            label: if c.label.is_empty() {
                c.key.clone()
            } else {
                c.label.clone()
            },
        })),
        Kind::Leaf { expand: true, .. }
            if inside(node.w - 24.0, centred(node.h, 21.0).round(), 21.0, 21.0) =>
        {
            Some(Some(TipTarget::Expand { multiline: false }))
        }
        Kind::BoxLeaf { .. } if inside(node.w - 24.0, 3.0, 21.0, 21.0) => {
            Some(Some(TipTarget::Expand { multiline: true }))
        }
        Kind::Chip { .. } if over => Some(None),
        k if over && takes_press(k) => Some(None),
        _ => None,
    };
    if let Some(hit) = hit {
        *top = hit.map(|target| TipHit {
            target,
            rect: (nx, ny, node.w, node.h),
            hover: match node.kind {
                Kind::Button { .. } | Kind::PickButton { .. } | Kind::AddComponent(_) => {
                    Some(("panelRaised", true))
                }
                Kind::Pick { .. } => Some(("hover", true)),
                Kind::ReporterSettings { .. } => Some(("hover", false)),
                _ => None,
            },
        });
    }
}

fn find_marks<'a>(nodes: &[&'a Node], block: &str) -> Option<&'a Marks> {
    fn visit<'a>(node: &'a Node, block: &str) -> Option<&'a Marks> {
        match &node.kind {
            Kind::Block { id, marks, .. } if id == block => Some(marks),
            _ => node.children.iter().find_map(|c| visit(c, block)),
        }
    }
    nodes.iter().find_map(|n| visit(n, block))
}
