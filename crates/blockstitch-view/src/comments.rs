//! What sits loose on the canvas beside strands, ported from `CommentCard.qml`
//! and `FloatingValue.qml`: comment cards (a header that drags and collapses
//! the card, a wrapping text body, a line to the block it notes) and values
//! left on the canvas. `tests/comments.rs` holds the paint to
//! `tests/parity/comments.sh`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::layout::{Context, HEAD_HEIGHT, Kind, Node, Out};
use crate::measure::NORMAL;
use crate::paint::Painter;
use crate::scene::{Item, Text};

pub const CARD_WIDTH: f64 = 220.0;
pub const HEADER_HEIGHT: f64 = 38.0;
const BODY_MIN: f64 = 74.0;
const BODY_MAX: f64 = 240.0;
const TEXT_SIZE: f64 = 12.0;
const LABEL_WEIGHT: u16 = 500;
/// The body's TextArea: `padding: 7`, and the Basic style's 4 more on the left.
const PAD: f64 = 7.0;
const PAD_LEFT: f64 = 11.0;
const BUTTON: f64 = 24.0;

/// One comment as the host gives the canvas (`comments`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comment {
    pub id: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub collapsed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attached_to: Option<String>,
}

/// A value left on the canvas (`floatingValues`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Floating {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub value: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_block_id: Option<String>,
}

/// A comment card laid out, in view coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// The collapse button.
    pub button: (f64, f64, f64, f64),
    /// The body's viewport, unless collapsed, and its text area's height.
    pub body: Option<(f64, f64, f64, f64)>,
    pub text_height: f64,
    /// Where the text wraps (`TextMeasure::wrap`).
    pub breaks: Vec<usize>,
}

impl Card {
    /// The header, which drags the card.
    pub fn header(&self) -> (f64, f64, f64, f64) {
        (self.x, self.y, self.w, HEADER_HEIGHT)
    }
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

/// `CommentCard`'s size: the header, and a body as tall as its text within
/// limits.
pub fn card(cx: &Context, painter: &Painter, c: &Comment, origin: (f64, f64)) -> Card {
    let (x, y) = (c.x + origin.0, c.y + origin.1);
    let breaks = cx
        .measure
        .wrap(&c.text, TEXT_SIZE, NORMAL, CARD_WIDTH - PAD_LEFT - PAD);
    let line = painter.line(TEXT_SIZE, NORMAL);
    let implicit = (breaks.len() + 1) as f64 * line + 2.0 * PAD;
    let view = BODY_MAX.min(BODY_MIN.max(implicit + 14.0));
    let h = if c.collapsed {
        HEADER_HEIGHT
    } else {
        HEADER_HEIGHT + 1.0 + view
    };
    Card {
        id: c.id.clone(),
        x,
        y,
        w: CARD_WIDTH,
        h,
        button: (
            x + CARD_WIDTH - 4.0 - BUTTON,
            y + (HEADER_HEIGHT - BUTTON) / 2.0,
            BUTTON,
            BUTTON,
        ),
        body: (!c.collapsed).then_some((x, y + HEADER_HEIGHT + 1.0, CARD_WIDTH, view)),
        text_height: view.max(implicit),
        breaks,
    }
}

/// Where a comment's line meets its block: the middle of its head.
pub fn anchor(nodes: &[Node], id: &str) -> Option<(f64, f64)> {
    let mut found = None;
    for n in nodes {
        n.walk(0.0, 0.0, &mut |node, x, y| {
            if let Kind::Block { id: i, .. } = &node.kind
                && i == id
                && found.is_none()
            {
                // `InstructionBlock.headHeight` is 50 whatever the block.
                found = Some((x + node.w / 2.0, y + node.h.min(HEAD_HEIGHT) / 2.0));
            }
        });
    }
    found
}

/// The lines from each attached comment's block to its card's middle,
/// painted under the strands.
pub fn connectors(painter: &Painter, cards: &[(Card, &Comment)], nodes: &[Node]) -> Vec<Item> {
    cards
        .iter()
        .filter_map(|(card, c)| {
            let (ax, ay) = anchor(nodes, c.attached_to.as_deref()?)?;
            let (cx, cy) = (card.x + card.w / 2.0, card.y + card.h / 2.0);
            Some(Item::Path {
                x: 0.0,
                y: 0.0,
                svg: format!("M{ax} {ay} L{cx} {cy}"),
                fill: Some("#00000000".into()),
                stroke: Some(painter.c("textDim")),
                stroke_width: 1.5,
                opacity: 1.0,
                scale: 1.0,
                surface: None,
            })
        })
        .collect()
}

/// A card as `CommentCard` paints it.
pub fn paint_card(cx: &Context, painter: &Painter, card: &Card, c: &Comment, out: &mut Vec<Item>) {
    let (x, y) = (card.x, card.y);
    out.push(Item::Rect {
        x,
        y,
        w: card.w,
        h: card.h,
        color: painter.c("panelRaised"),
        radius: 6.0,
        border: Some(painter.c("border")),
        border_width: 1.0,
        opacity: 1.0,
    });
    out.push(Item::Clip {
        x,
        y,
        w: card.w,
        h: card.h,
    });
    let dim = painter.c("textDim");
    out.push(painter.glyph(
        "message-square",
        x + 8.0,
        y + 12.0,
        14.0,
        dim.clone(),
        2.0,
        false,
    ));
    let (lw, lh) = cx.measure.text("Comment", TEXT_SIZE, LABEL_WEIGHT);
    out.push(Item::Text(Text {
        x: x + 29.0,
        y: y + ((HEADER_HEIGHT - lh) / 2.0).round(),
        w: lw,
        h: lh,
        text: "Comment".into(),
        color: dim.clone(),
        opacity: 1.0,
        size: TEXT_SIZE,
        weight: f64::from(LABEL_WEIGHT),
        italic: false,
        baseline: painter.font(TEXT_SIZE, LABEL_WEIGHT).ascent,
        h_align: 1,
        left_padding: 0.0,
        content_width: lw,
        elide: false,
        line_height: 0.0,
        breaks: vec![],
        family: None,
    }));
    let (bx, by, _, _) = card.button;
    let chevron = if c.collapsed {
        "chevron-down"
    } else {
        "chevron-up"
    };
    out.push(painter.glyph(chevron, bx + 4.0, by + 4.0, 16.0, dim, 2.0, false));
    if let Some((vx, vy, vw, vh)) = card.body {
        out.push(Item::Rect {
            x,
            y: y + HEADER_HEIGHT,
            w: card.w,
            h: 1.0,
            color: painter.c("borderSoft"),
            radius: 0.0,
            border: None,
            border_width: 0.0,
            opacity: 1.0,
        });
        // The scroll view clips, and so does its flickable.
        for _ in 0..2 {
            out.push(Item::Clip {
                x: vx,
                y: vy,
                w: vw,
                h: vh,
            });
        }
        if !c.text.is_empty() {
            out.push(Item::Text(Text {
                x: vx,
                y: vy,
                w: vw,
                h: card.text_height,
                text: c.text.clone(),
                color: painter.c("text"),
                opacity: 1.0,
                size: TEXT_SIZE,
                weight: f64::from(NORMAL),
                italic: false,
                baseline: PAD + painter.font(TEXT_SIZE, NORMAL).ascent,
                h_align: 1,
                left_padding: PAD_LEFT,
                content_width: cx.measure.input(&c.text, TEXT_SIZE, NORMAL),
                elide: false,
                line_height: painter.line(TEXT_SIZE, NORMAL),
                breaks: card.breaks.clone(),
                family: None,
            }));
        }
        out.push(Item::Unclip);
        out.push(Item::Unclip);
    }
    out.push(Item::Unclip);
}

/// A floating value's chip, laid out where it sits.
pub fn floating(cx: &Context, f: &Floating, origin: (f64, f64)) -> Out<Node> {
    floating_at(cx, f, origin)
}

/// Floating values laid out with `look`, as a drag shows them.
pub fn lay_out_floating(
    cx: &Context,
    floating: &[Floating],
    origin: (f64, f64),
    look: Option<&crate::drag::Look>,
) -> Out<Vec<Node>> {
    let cx = Context {
        registry: cx.registry,
        measure: cx.measure,
        variables: cx.variables,
        lists: cx.lists,
        dicts: cx.dicts,
        definitions: cx.definitions,
        origin: Default::default(),
        look,
        trail: Default::default(),
    };
    floating
        .iter()
        .map(|f| floating_at(&cx, f, origin))
        .collect()
}

fn floating_at(cx: &Context, f: &Floating, origin: (f64, f64)) -> Out<Node> {
    cx.floating(&f.id, &f.value, f.x + origin.0, f.y + origin.1)
}

/// What part of a card a point is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The collapse button.
    Button,
    /// The header, which drags the card.
    Header,
    /// The text body.
    Body,
}

/// The topmost card under `(x, y)`, and where on it.
pub fn hit(cards: &[Card], x: f64, y: f64) -> Option<(usize, Part)> {
    let i = cards.iter().rposition(|c| c.contains(x, y))?;
    let c = &cards[i];
    let (bx, by, bw, bh) = c.button;
    let part = if x >= bx && y >= by && x < bx + bw && y < by + bh {
        Part::Button
    } else if y < c.y + HEADER_HEIGHT {
        Part::Header
    } else {
        Part::Body
    };
    Some((i, part))
}

/// What a comment gesture sends, named for the canvas's signals.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NoteEdit {
    CommentMoved { comment: String, x: f64, y: f64 },
    CommentCollapseChanged { comment: String, collapsed: bool },
    CommentEdited { comment: String, text: String },
}

/// A card dragged by its header (`DragHandler` on `headerRow`).
#[derive(Debug, Clone, PartialEq)]
pub struct CommentDrag {
    pub id: String,
    /// The card's document position at the press, and the press.
    pub from: (f64, f64),
    pub press: (f64, f64),
    pub d: (f64, f64),
    /// Past the drag threshold.
    pub active: bool,
}

/// `Qt.styleHints.startDragDistance`, which a DragHandler waits for.
pub const DRAG_THRESHOLD: f64 = 10.0;

impl CommentDrag {
    pub fn press(c: &Comment, x: f64, y: f64) -> Self {
        Self {
            id: c.id.clone(),
            from: (c.x, c.y),
            press: (x, y),
            d: (0.0, 0.0),
            active: false,
        }
    }

    pub fn move_to(&mut self, x: f64, y: f64) {
        let d = (x - self.press.0, y - self.press.1);
        if !self.active && d.0.abs().max(d.1.abs()) > DRAG_THRESHOLD {
            self.active = true;
        }
        if self.active {
            self.d = d;
        }
    }

    /// The card's document position now.
    pub fn at(&self) -> (f64, f64) {
        (self.from.0 + self.d.0, self.from.1 + self.d.1)
    }

    /// The release: the card's new place, if it moved.
    pub fn end(self) -> Option<NoteEdit> {
        let (x, y) = self.at();
        self.active.then(|| NoteEdit::CommentMoved {
            comment: self.id,
            x: crate::layout::js_round(x),
            y: crate::layout::js_round(y),
        })
    }
}
