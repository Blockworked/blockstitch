//! What `PalettePanel.qml` paints, and where its parts answer the pointer:
//! the rail, search, the five layouts and the block list. `tests/palette_paint.rs`
//! holds it to the real panel item for item (`tests/parity/palette-paint.sh`).

use serde_json::Value;

use crate::controls::{Button, Check, Control, Field};
use crate::layout::{ChipOptions, Context, Node, Out, centred};
use crate::measure::NORMAL;
use crate::paint::{Painter, alpha};
use crate::palette::{
    self, Category, ItemKind, Palette, Search, custom_instruction, custom_value, definition_label,
};
use crate::scene::{Item, Text};

const BOLD: u16 = 700;
const DEMI: u16 = 600;
const MEDIUM: u16 = 500;
const CLEAR: &str = "#00000000";

/// `layout`: rail, chips, accordion, tiles or flyout.
#[derive(Debug, Clone)]
pub struct State {
    pub layout: String,
    pub category: String,
    pub flyout_open: bool,
    pub search: String,
    pub width: f64,
    pub height: f64,
    /// The block list's `contentY`.
    pub scroll: f64,
    pub rail_scroll: f64,
    pub trash: Trash,
    /// Where the pointer rests, in panel coordinates.
    pub hover: Option<(f64, f64)>,
    /// A palette drag is on, which hides the flyout.
    pub dragging: bool,
}

impl State {
    pub fn flyout_shown(&self) -> bool {
        self.layout == "flyout" && self.flyout_open && !self.dragging
    }
}

impl Default for State {
    fn default() -> Self {
        Self {
            layout: "rail".into(),
            category: "all".into(),
            flyout_open: false,
            search: String::new(),
            width: 318.0,
            height: 700.0,
            scroll: 0.0,
            rail_scroll: 0.0,
            trash: Trash::Off,
            hover: None,
            dragging: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trash {
    Off,
    /// A canvas block or value is being dragged.
    Active,
    /// ...and is over the panel.
    Armed,
}

/// What a spot of the panel does.
#[derive(Debug, Clone)]
pub enum Target {
    Rail(String),
    Chip(String),
    Tile(String),
    /// The tiles layout's way back to the grid.
    Back,
    /// An accordion header.
    Header(String),
    Search,
    ClearSearch,
    /// A section's button: makeVariable, makeList, makeDict or the host's.
    Action(String),
    MakeBlock,
    Browse,
    /// A block or value to drag out: the spec PaletteDragController gets,
    /// and the laid-out node, at the hit's corner.
    Entry {
        spec: Value,
        node: Box<Node>,
        operator: Option<String>,
    },
    /// A list or dict row; `check` is its checkbox.
    Collection {
        noun: String,
        name: String,
        check: bool,
        checked: bool,
    },
    /// The block list's viewport, which the wheel scrolls.
    List,
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub target: Target,
}

impl Hit {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// The trash target's dashed outline, which the item list can't carry.
#[derive(Debug, Clone)]
pub struct Dashed {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub radius: f64,
    pub stroke: String,
    pub fill: String,
    /// Drawn after this many items.
    pub after: usize,
}

/// A category name (level 1) or section title (level 2) in the block
/// list, where it paints, for assistive technology.
#[derive(Debug, Clone, PartialEq)]
pub struct Heading {
    pub text: String,
    pub level: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Default)]
pub struct Panel {
    pub items: Vec<Item>,
    /// The block list's headings, in reading order.
    pub headings: Vec<Heading>,
    /// Topmost last.
    pub hits: Vec<Hit>,
    pub rail_width: f64,
    pub content_width: f64,
    /// The block list's content height and viewport height.
    pub list_height: f64,
    pub list_viewport: f64,
    pub rail_height: f64,
    pub dashed: Option<Dashed>,
    /// The search field's box and the items that paint it, its icon last,
    /// for a frontend that puts its own text field there.
    pub search_rect: (f64, f64, f64, f64),
    pub search_items: std::ops::Range<usize>,
}

impl Panel {
    /// The topmost hit at `(x, y)`.
    pub fn hit(&self, x: f64, y: f64) -> Option<&Hit> {
        self.hits.iter().rev().find(|h| h.contains(x, y))
    }
}

pub struct View<'a> {
    pub palette: &'a Palette<'a>,
    pub cx: &'a Context<'a>,
    pub painter: &'a Painter<'a>,
}

struct Paint<'v, 'a> {
    v: &'v View<'a>,
    s: &'v State,
    search: Search,
    out: Panel,
    skip_unsupported: bool,
}

impl View<'_> {
    pub fn rail_model(&self, layout: &str) -> Vec<Category> {
        let mut cats = self.palette.categories();
        if layout == "flyout" {
            cats[0] = Category {
                id: "search".into(),
                name: "Search".into(),
                icon: "search".into(),
                after: None,
            };
        }
        cats
    }

    /// `railWidth`: the widest rail label at 10 px, plus room.
    pub fn rail_width(&self, layout: &str) -> f64 {
        let widest = self
            .rail_model(layout)
            .iter()
            .map(|c| self.cx.measure.advance(&c.name, 10.0, NORMAL))
            .fold(0.0, f64::max);
        (widest.ceil() + 20.0).clamp(54.0, 96.0)
    }

    pub fn paint(&self, s: &State) -> Out<Panel> {
        self.paint_entries(s, false)
    }

    /// Keep the rail and other entries usable if a host supplies an unsupported row.
    pub fn paint_available(&self, s: &State) -> Out<Panel> {
        self.paint_entries(s, true)
    }

    fn paint_entries(&self, s: &State, skip_unsupported: bool) -> Out<Panel> {
        let mut p = Paint {
            skip_unsupported,
            v: self,
            s,
            search: self.palette.search(&s.search),
            out: Panel::default(),
        };
        p.panel()?;
        Ok(p.out)
    }
}

impl Paint<'_, '_> {
    fn c(&self, name: &str) -> String {
        self.v.painter.c(name)
    }
    fn hovered(&self, x: f64, y: f64, w: f64, h: f64) -> bool {
        self.s
            .hover
            .is_some_and(|(px, py)| px >= x && px < x + w && py >= y && py < y + h)
    }
    fn searching(&self) -> bool {
        self.search.searching()
    }
    fn rail_visible(&self) -> bool {
        matches!(self.s.layout.as_str(), "rail" | "flyout")
    }
    fn rect(&mut self, (x, y, w, h): (f64, f64, f64, f64), color: String, radius: f64) {
        self.out.items.push(Item::Rect {
            x,
            y,
            w,
            h,
            color,
            radius,
            border: None,
            border_width: 0.0,
            opacity: 1.0,
        });
    }
    fn bordered(&mut self, at: (f64, f64, f64, f64), color: String, radius: f64, border: String) {
        self.rect(at, color, radius);
        if let Some(Item::Rect {
            border: b,
            border_width,
            ..
        }) = self.out.items.last_mut()
        {
            *b = Some(border);
            *border_width = 1.0;
        }
    }
    fn hit(&mut self, (x, y, w, h): (f64, f64, f64, f64), target: Target) {
        self.out.hits.push(Hit { x, y, w, h, target });
    }
    /// Records `t` as a heading, its top padding left out.
    fn heading(&mut self, t: &Text, level: usize) {
        let top = t.baseline - self.v.painter.font(t.size, t.weight as u16).ascent;
        self.out.headings.push(Heading {
            text: t.text.clone(),
            level,
            x: t.x,
            y: t.y + top,
            w: t.w,
            h: t.h - top,
        });
    }
    fn measure(&self, text: &str, size: f64, weight: u16) -> (f64, f64) {
        self.v.cx.measure.text(text, size, weight)
    }
    /// A Text at its implicit size, unless `w` is given.
    #[allow(clippy::too_many_arguments)]
    fn text(
        &self,
        text: &str,
        size: f64,
        weight: u16,
        color: String,
        (x, y): (f64, f64),
        w: Option<f64>,
        top: f64,
    ) -> Text {
        let (mw, mh) = self.measure(text, size, weight);
        Text {
            x,
            y,
            w: w.unwrap_or(mw),
            h: mh + top,
            text: text.into(),
            color,
            opacity: 1.0,
            size,
            weight: f64::from(weight),
            italic: false,
            baseline: top + self.v.painter.font(size, weight).ascent,
            h_align: 1,
            left_padding: 0.0,
            content_width: mw,
            elide: false,
            line_height: 0.0,
            breaks: vec![],
            family: None,
        }
    }
    fn icon(&mut self, name: &str, x: f64, y: f64, size: f64, color: String) {
        let icon = self.v.painter.glyph(name, x, y, size, color, 2.0, false);
        self.out.items.push(icon);
    }

    fn panel(&mut self) -> Out<()> {
        let (w, h) = (self.s.width, self.s.height);
        let p = self.v.palette;
        self.bordered((0.0, 0.0, w, h), self.c("panel"), 0.0, self.c("borderSoft"));
        let rail_width = self.v.rail_width(&self.s.layout);
        let rail = self.rail_visible();
        self.out.rail_width = rail_width;
        self.out.content_width =
            (w - 12.0 - if rail { rail_width + 1.0 } else { 0.0 } - 16.0).max(160.0);
        let mut x0 = 0.0;
        if rail {
            self.rail(rail_width)?;
            self.rect((rail_width, 0.0, 1.0, h), self.c("borderSoft"), 0.0);
            x0 = rail_width + 1.0;
        }
        let flyout = self.s.layout == "flyout";
        if !flyout || self.s.flyout_shown() {
            self.content(x0, w - x0)?;
        }
        let _ = p;
        self.trash();
        Ok(())
    }

    fn rail(&mut self, rw: f64) -> Out<()> {
        let s = self.s;
        let model = self.v.rail_model(&s.layout);
        self.out.items.push(Item::Clip {
            x: 0.0,
            y: 0.0,
            w: rw,
            h: s.height,
        });
        let flyout = s.layout == "flyout";
        let searching = self.searching();
        let mut y = 6.0 - s.rail_scroll;
        for c in &model {
            let current = if flyout {
                s.flyout_open
                    && !searching
                    && if c.id == "search" {
                        s.category == "all"
                    } else {
                        s.category == c.id
                    }
            } else {
                !searching && s.category == c.id
            };
            let at = (4.0, y, rw - 8.0, 46.0);
            let hovered =
                self.hovered(at.0, at.1, at.2, at.3) && self.hovered(0.0, 0.0, rw, s.height);
            let fade = if searching && s.layout == "rail" {
                0.5
            } else {
                1.0
            };
            let first = self.out.items.len();
            let color = if current {
                self.c("panelRaised")
            } else if hovered {
                self.c("field")
            } else {
                CLEAR.into()
            };
            self.rect(at, color, 6.0);
            let (cw, ch) = (
                at.2 - 8.0,
                18.0 + 3.0 + self.measure(&c.name, 10.0, NORMAL).1,
            );
            let cx = at.0 + centred(at.2, cw);
            let cy = y + centred(46.0, ch);
            let tone = if current { "accent" } else { "textDim" };
            self.icon(&c.icon, cx + centred(cw, 18.0), cy, 18.0, self.c(tone));
            let mut t = self.text(
                &c.name,
                10.0,
                NORMAL,
                self.c(if current { "text" } else { "textDim" }),
                (cx, cy + 21.0),
                Some(cw),
                0.0,
            );
            t.h_align = 4;
            t.elide = true;
            self.out.items.push(Item::Text(t));
            for i in &mut self.out.items[first..] {
                i.fade(fade);
            }
            self.hit(at, Target::Rail(c.id.clone()));
            y += 52.0;
        }
        self.out.rail_height = 6.0 + model.len() as f64 * 52.0 - 6.0;
        self.out.items.push(Item::Unclip);
        Ok(())
    }

    fn content(&mut self, x0: f64, w: f64) -> Out<()> {
        let s = self.s;
        let searching = self.searching();
        self.out.items.push(Item::Clip {
            x: x0,
            y: 0.0,
            w,
            h: s.height,
        });
        // The search field.
        let field = Field {
            text: s.search.clone(),
            placeholder_text: "Search blocks".into(),
            enabled: true,
            right_padding: Some(30.0),
            ..Default::default()
        };
        let control = Control::Field(field);
        let fh = self.v.painter.implicit_size(&control).1;
        let at = (x0 + 8.0, 8.0, w - 16.0, fh);
        let first = self.out.items.len();
        self.v
            .painter
            .paint_control(&control, at.0, at.1, at.2, at.3, &mut self.out.items);
        self.out.search_rect = at;
        self.hit(at, Target::Search);
        let ix = at.0 + at.2 - 8.0 - 14.0;
        let iy = at.1 + centred(fh, 14.0);
        self.icon(
            if searching { "x" } else { "search" },
            ix,
            iy,
            14.0,
            self.c("textDim"),
        );
        self.out.search_items = first..self.out.items.len();
        if searching {
            self.hit((ix - 4.0, iy - 4.0, 22.0, 22.0), Target::ClearSearch);
        }
        let mut y = 8.0 + fh + 4.0;
        if s.layout == "chips" {
            y = self.chips(x0 + 8.0, y, w - 16.0) + 6.0;
        }
        if s.layout == "tiles" && !searching && s.category != "all" {
            self.back((x0 + 8.0, y, w - 16.0, 30.0));
            y += 30.0 + 6.0;
        }
        // The ScrollView, and its Flickable.
        let vh = s.height - y;
        for _ in 0..2 {
            self.out.items.push(Item::Clip { x: x0, y, w, h: vh });
        }
        self.hit((x0, y, w, vh), Target::List);
        let top = y + 8.0 - s.scroll;
        // A Column with spacing 8: `next` is where the next shown child goes.
        let mut end = top;
        let mut any = false;
        let next = |end: f64, any: bool| if any { end + 8.0 } else { end };
        let cxs = x0 + 8.0;
        if s.layout == "tiles" && !searching && s.category == "all" {
            let at = next(end, any);
            let h = self.tiles(cxs, at);
            if h > 0.0 {
                (end, any) = (at + h, true);
            }
        }
        if s.layout == "accordion" && !searching {
            let at = next(end, any);
            let h = self.accordion(cxs, at)?;
            if h > 0.0 {
                (end, any) = (at + h, true);
            }
        }
        let flat =
            searching || (s.layout != "accordion" && !(s.layout == "tiles" && s.category == "all"));
        if flat {
            let only = if searching || s.category == "all" {
                ""
            } else {
                s.category.as_str()
            };
            let at = next(end, any);
            let h = self.list(cxs, at, only)?;
            if h > 0.0 {
                (end, any) = (at + h, true);
            }
        }
        let cy = next(end, any) + 8.0;
        self.out.list_height = cy + 8.0 - top + 8.0;
        self.out.list_viewport = vh;
        if !s.dragging
            && s.trash == Trash::Off
            && self.hovered(x0, y, w, vh)
            && let Some((px, py)) = s.hover
            && let Some(hit) = self.out.hits.iter().rev().find(|h| h.contains(px, py))
            && let Target::Entry { node, .. } = &hit.target
        {
            self.v
                .painter
                .highlight_entry(node, hit.x, hit.y, &mut self.out.items);
        }
        for _ in 0..3 {
            self.out.items.push(Item::Unclip);
        }
        Ok(())
    }

    /// The chips layout's Flow; answers where it ends.
    fn chips(&mut self, x: f64, y: f64, w: f64) -> f64 {
        let searching = self.searching();
        let (mut cx, mut cy, mut row) = (0.0, 0.0, 0.0f64);
        for c in self.v.palette.categories() {
            let (tw, th) = self.measure(&c.name, 12.0, NORMAL);
            let cw = tw + 20.0;
            if cx > 0.0 && cx + cw > w {
                cx = 0.0;
                cy += row + 6.0;
                row = 0.0;
            }
            let current = !searching && self.s.category == c.id;
            let at = (x + cx, y + cy, cw, 26.0);
            let fill = if current {
                self.c("panelRaised")
            } else {
                CLEAR.into()
            };
            let border = self.c(if current { "accent" } else { "borderSoft" });
            self.bordered(at, fill, 13.0, border);
            let t = self.text(
                &c.name,
                12.0,
                NORMAL,
                self.c(if current { "text" } else { "textDim" }),
                (at.0 + centred(cw, tw), at.1 + centred(26.0, th)),
                None,
                0.0,
            );
            self.out.items.push(Item::Text(t));
            self.hit(at, Target::Chip(c.id.clone()));
            cx += cw + 6.0;
            row = row.max(26.0);
        }
        y + cy + row
    }

    fn back(&mut self, at: (f64, f64, f64, f64)) {
        let color = if self.hovered(at.0, at.1, at.2, at.3) {
            self.c("field")
        } else {
            CLEAR.into()
        };
        self.rect(at, color, 6.0);
        let name = self.v.palette.category_name(&self.s.category);
        let name = if self
            .v
            .palette
            .categories()
            .iter()
            .any(|c| c.id == self.s.category)
        {
            name
        } else {
            String::new()
        };
        let (tw, th) = self.measure(&name, 13.0, MEDIUM);
        let rh = th.max(16.0);
        let ry = at.1 + centred(at.3, rh);
        self.icon(
            "chevron-left",
            at.0 + 6.0,
            ry + centred(rh, 16.0),
            16.0,
            self.c("textDim"),
        );
        let t = self.text(
            &name,
            13.0,
            MEDIUM,
            self.c("text"),
            (at.0 + 6.0 + 16.0 + 6.0, ry + centred(rh, th)),
            None,
            0.0,
        );
        let _ = tw;
        self.out.items.push(Item::Text(t));
        let label = "All categories";
        let (lw, lh) = self.measure(label, 11.0, NORMAL);
        let t = self.text(
            label,
            11.0,
            NORMAL,
            self.c("textDim"),
            (at.0 + at.2 - 8.0 - lw, at.1 + centred(at.3, lh)),
            None,
            0.0,
        );
        self.out.items.push(Item::Text(t));
        self.hit(at, Target::Back);
    }

    /// The tiles grid; answers its height.
    fn tiles(&mut self, x: f64, y: f64) -> f64 {
        let cats = self.v.palette.categories();
        let tw = ((self.out.content_width - 8.0) / 2.0).floor();
        let mut h = 0.0;
        for (i, c) in cats.iter().skip(1).enumerate() {
            let at = (
                x + (i % 2) as f64 * (tw + 8.0),
                y + (i / 2) as f64 * (74.0 + 8.0),
                tw,
                74.0,
            );
            h = at.1 + 74.0 - y;
            let fill = if self.hovered(at.0, at.1, at.2, at.3) {
                self.c("panelRaised")
            } else {
                self.c("field")
            };
            self.bordered(at, fill, 8.0, self.c("borderSoft"));
            let count = self.v.palette.category_count(&c.id);
            let blocks = format!("{count} block(s)");
            let (nw, nh) = self.measure(&c.name, 12.0, NORMAL);
            let (bw, bh) = self.measure(&blocks, 10.0, NORMAL);
            let (cw, ch) = (nw.max(bw).max(22.0), 22.0 + 3.0 + nh + 3.0 + bh);
            let cx = at.0 + centred(tw, cw);
            let cy = at.1 + centred(74.0, ch);
            self.icon(&c.icon, cx + centred(cw, 22.0), cy, 22.0, self.c("text"));
            let t = self.text(
                &c.name,
                12.0,
                NORMAL,
                self.c("text"),
                (cx + centred(cw, nw), cy + 25.0),
                None,
                0.0,
            );
            self.out.items.push(Item::Text(t));
            let t = self.text(
                &blocks,
                10.0,
                NORMAL,
                self.c("textDim"),
                (cx + centred(cw, bw), cy + 28.0 + nh),
                None,
                0.0,
            );
            self.out.items.push(Item::Text(t));
            self.hit(at, Target::Tile(c.id.clone()));
        }
        h
    }

    /// The accordion: a header per category, the open one's list under it.
    fn accordion(&mut self, x: f64, y: f64) -> Out<f64> {
        let cats = self.v.palette.categories();
        let cw = self.out.content_width;
        let mut cy = y;
        for (i, c) in cats.iter().skip(1).enumerate() {
            if i > 0 {
                cy += 4.0;
            }
            let expanded = self.s.category == c.id;
            let at = (x, cy, cw, 34.0);
            let fill = if self.hovered(at.0, at.1, at.2, at.3) {
                self.c("field")
            } else {
                CLEAR.into()
            };
            self.rect(at, fill, 6.0);
            let weight = if expanded { MEDIUM } else { NORMAL };
            let (_, th) = self.measure(&c.name, 13.0, weight);
            let rh = th.max(15.0);
            let ry = cy + centred(34.0, rh);
            self.icon(
                if expanded {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                x + 6.0,
                ry + centred(rh, 15.0),
                15.0,
                self.c("textDim"),
            );
            let t = self.text(
                &c.name,
                13.0,
                weight,
                self.c(if expanded { "text" } else { "textDim" }),
                (x + 6.0 + 15.0 + 8.0, ry + centred(rh, th)),
                None,
                0.0,
            );
            self.out.items.push(Item::Text(t));
            let count = self.v.palette.category_count(&c.id).to_string();
            let (nw, nh) = self.measure(&count, 11.0, NORMAL);
            let t = self.text(
                &count,
                11.0,
                NORMAL,
                self.c("textDim"),
                (x + cw - 8.0 - nw, cy + centred(34.0, nh)),
                None,
                0.0,
            );
            self.out.items.push(Item::Text(t));
            self.hit(at, Target::Header(c.id.clone()));
            cy += 34.0;
            if expanded {
                let h = self.list(x, cy + 6.0, &c.id)?;
                if h > 0.0 {
                    cy += 6.0 + h;
                }
            }
        }
        Ok(cy - y)
    }

    /// A section's label row (`topPadding` given) with its button; answers its height.
    fn label_row(
        &mut self,
        x: f64,
        y: f64,
        top: f64,
        label: &str,
        button: Option<(String, Option<&str>, Target)>,
    ) -> f64 {
        let (lw, lh) = if label.is_empty() {
            (0.0, 0.0)
        } else {
            self.measure(label, 13.0, DEMI)
        };
        let b = button.as_ref().map(|(text, icon, _)| Button {
            text: text.clone(),
            icon_name: icon.unwrap_or("").into(),
            enabled: true,
            implicit_height: Some(28.0),
            font_size: Some(11.0),
            ..Default::default()
        });
        let (bw, bh) = b.as_ref().map_or((0.0, 0.0), |b| {
            self.v.painter.implicit_size(&Control::Button(b.clone()))
        });
        let h = top + lh.max(bh);
        let mut bx = x;
        if !label.is_empty() {
            let t = self.text(
                label,
                13.0,
                DEMI,
                self.c("textDim"),
                (x, y + centred(h, lh)),
                None,
                0.0,
            );
            self.heading(&t, 2);
            self.out.items.push(Item::Text(t));
            bx += lw + 8.0;
        }
        if let (Some(b), Some((_, _, target))) = (b, button) {
            let at = (bx, y + top, bw, bh);
            self.v.painter.paint_control(
                &Control::Button(b),
                at.0,
                at.1,
                at.2,
                at.3,
                &mut self.out.items,
            );
            self.hit(at, target);
        }
        h
    }

    // A full-size, interactive preview opens on hover. Mark the clipped
    // edge on long entries so the visible fragment never looks complete.
    fn overflow_hint(&mut self, x: f64, y: f64, node: &Node) {
        let edge = self.s.width;
        if self.v.palette.registry.help.is_empty() || x + node.w <= edge || edge - x < 50. {
            return;
        }
        self.rect((edge - 21., y, 21., node.h), self.c("panel"), 0.);
        let (_, h) = self.measure("…", 15., BOLD);
        let t = self.text(
            "…",
            15.,
            BOLD,
            self.c("textDim"),
            (edge - 18., y + centred(node.h, h) - 2.),
            None,
            0.,
        );
        self.out.items.push(Item::Text(t));
    }

    /// Show a short explanation under the live block even on touchscreens.
    fn search_hint(&mut self, name: &str, x: f64, mut y: f64) -> f64 {
        let Some(help) = self.v.palette.registry.help.get(name) else {
            return 0.;
        };
        let max = self.s.width - x - 10.;
        if max < 75. {
            return 0.;
        }
        let start = y;
        let first = help
            .split_once(". ")
            .map_or(help.as_str(), |(s, _)| &help[..s.len() + 1]);
        let mut words = first.split_whitespace().peekable();
        for i in 0..3 {
            let Some(word) = words.next() else {
                break;
            };
            let mut line = word.to_string();
            while let Some(word) = words.peek() {
                let next = format!("{line} {word}");
                if self.v.cx.measure.advance(&next, 12., NORMAL) > max {
                    break;
                }
                line = next;
                words.next();
            }
            if i == 2 && words.peek().is_some() {
                line.push('…');
            }
            let mut t = self.text(&line, 12., NORMAL, self.c("textDim"), (x, y), Some(max), 0.);
            t.elide = true;
            y += t.h;
            self.out.items.push(Item::Text(t));
        }
        y - start + 5.
    }

    fn block_entry(&mut self, x: f64, y: f64, ins: &Value, spec: Value) -> Out<f64> {
        let width = if self.v.palette.config.wrap_entries {
            Some(self.s.width - x - 8.)
        } else {
            self.v.cx.registry.row_width
        };
        let node = match self.v.cx.block_at_width(ins, width) {
            Err(_) if self.skip_unsupported => return Ok(0.0),
            result => result?,
        };
        self.v.painter.paint(&node, x, y, &mut self.out.items);
        self.overflow_hint(x, y, &node);
        let h = node.h;
        self.hit(
            (x, y, node.w, node.h),
            Target::Entry {
                spec,
                node: Box::new(node),
                operator: None,
            },
        );
        Ok(h)
    }

    fn value_entry(
        &mut self,
        x: f64,
        y: f64,
        value: &Value,
        force_boolean: bool,
        spec: Value,
        operator: Option<String>,
    ) -> Out<f64> {
        let mut node = match self.v.cx.chip(
            value,
            &ChipOptions {
                boxed: true,
                force_boolean,
                ..Default::default()
            },
        ) {
            Err(_) if self.skip_unsupported => return Ok(0.0),
            result => result?,
        };
        if self.v.palette.config.wrap_entries {
            node.fit_row(self.s.width - x - 8., self.v.cx.measure);
        }
        self.v.painter.paint(&node, x, y, &mut self.out.items);
        self.overflow_hint(x, y, &node);
        let h = node.h;
        self.hit(
            (x, y, node.w, node.h),
            Target::Entry {
                spec,
                node: Box::new(node),
                operator,
            },
        );
        Ok(h)
    }

    /// One list or dict launcher (`CollectionPanel`); answers its height.
    fn collections(&mut self, x: f64, y: f64, list: &[Value], noun: &str, empty: &str) -> f64 {
        let row_w = (self.s.width - 28.0 - self.out.rail_width - 1.0).max(230.0);
        let mut sorted: Vec<&Value> = list.iter().collect();
        sorted.sort_by_key(|c| str_of(c, "name").to_lowercase());
        let mut cy = y;
        let mut any = false;
        if sorted.is_empty() && !empty.is_empty() {
            let mut t = self.text(
                empty,
                11.0,
                NORMAL,
                self.c("textDim"),
                (x, cy),
                Some(row_w),
                0.0,
            );
            let (lines, h) = self.wrapped(empty, 11.0, row_w);
            t.h = h;
            t.line_height = if lines > 1 {
                self.v.painter.font(11.0, NORMAL).height
            } else {
                0.0
            };
            self.out.items.push(Item::Text(t));
            cy += h;
            any = true;
        }
        for c in sorted {
            if any {
                cy += 2.0;
            }
            any = true;
            let name = str_of(c, "name").to_string();
            let at = (x, cy, row_w, 30.0);
            let fill = if self.hovered(at.0, at.1, at.2, at.3) {
                self.c("panelRaised")
            } else {
                CLEAR.into()
            };
            self.rect(at, fill, crate::tokens::RADIUS);
            let checked = c
                .get("editor_visible")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let check = Control::Check(Check {
                checked,
                enabled: true,
                ..Default::default()
            });
            let (kw, kh) = self.v.painter.implicit_size(&check);
            let kx = x + 6.0;
            let ky = cy + centred(30.0, kh);
            self.v
                .painter
                .paint_control(&check, kx, ky, kw, kh, &mut self.out.items);
            let nx = kx + kw + 7.0;
            let nw = (row_w - 100.0).max(80.0);
            let (_, nh) = self.measure(&name, 12.0, NORMAL);
            let mut t = self.text(
                &name,
                12.0,
                NORMAL,
                self.c("text"),
                (nx, cy + centred(30.0, nh)),
                Some(nw),
                0.0,
            );
            t.elide = true;
            self.out.items.push(Item::Text(t));
            let n = c
                .get("items")
                .or_else(|| c.get("entries"))
                .and_then(Value::as_array)
                .map_or(0, Vec::len)
                .to_string();
            let (_, ch) = self.measure(&n, 11.0, NORMAL);
            let t = self.text(
                &n,
                11.0,
                NORMAL,
                self.c("textDim"),
                (nx + nw + 7.0, cy + centred(30.0, ch)),
                None,
                0.0,
            );
            self.out.items.push(Item::Text(t));
            self.hit(
                at,
                Target::Collection {
                    noun: noun.into(),
                    name: name.clone(),
                    check: false,
                    checked,
                },
            );
            self.hit(
                (kx, ky, kw, kh),
                Target::Collection {
                    noun: noun.into(),
                    name,
                    check: true,
                    checked,
                },
            );
            cy += 30.0;
        }
        cy - y
    }

    /// Lines and height of a word-wrapped Text `w` wide.
    fn wrapped(&self, text: &str, size: f64, w: f64) -> (usize, f64) {
        let (tw, th) = self.measure(text, size, NORMAL);
        if tw <= w {
            return (1, th);
        }
        let mut lines = 1;
        let mut line = String::new();
        for word in text.split(' ') {
            let next = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && self.v.cx.measure.advance(&next, size, NORMAL) > w {
                lines += 1;
                line = word.into();
            } else {
                line = next;
            }
        }
        let lh = self.v.painter.font(size, NORMAL).height;
        (lines, (lh * lines as f64).ceil())
    }

    /// `PaletteBlockList` for one category (`""` = all); answers its height.
    fn list(&mut self, x: f64, y: f64, only: &str) -> Out<f64> {
        let p = self.v.palette;
        let searching = self.searching();
        let sections = p.results(&self.search);
        let actions = p.matching_actions(&self.search);
        let config = p.config;
        let mut cy = y;
        let mut any = false;
        macro_rules! child {
            ($h:expr) => {{
                let at = if any { cy + 8.0 } else { cy };
                let h: f64 = $h(at)?;
                if h > 0.0 {
                    cy = at + h;
                    any = true;
                }
            }};
        }
        for (action, label) in &actions {
            child!(|at: f64| -> Out<f64> {
                Ok(self.label_row(
                    x,
                    at,
                    0.,
                    "",
                    Some((label.clone(), Some("plus"), Target::Action(action.clone()))),
                ))
            });
        }
        for (si, sec) in sections.iter().enumerate() {
            let visible = if searching {
                sec.items.iter().any(|i| self.search.item_matches(i))
            } else {
                only.is_empty() || only == sec.category
            };
            if !visible {
                continue;
            }
            let first = si == 0 || sections[si - 1].category != sec.category;
            child!(|at: f64| -> Out<f64> {
                let mut sy = at;
                let mut sany = false;
                let put = |sy: &mut f64, h: f64, sany: &mut bool| {
                    if h > 0.0 {
                        *sy += h + 8.0;
                        *sany = true;
                    }
                };
                if only.is_empty() && !searching && first {
                    let top = if si == 0 { 0.0 } else { 12.0 };
                    let t = self.text(
                        &p.category_name(&sec.category),
                        15.0,
                        BOLD,
                        self.c("text"),
                        (x, sy),
                        None,
                        top,
                    );
                    let h = t.h;
                    self.heading(&t, 1);
                    self.out.items.push(Item::Text(t));
                    put(&mut sy, h, &mut sany);
                }
                if !searching && (!sec.title.is_empty() || !sec.action.is_empty()) {
                    let button = (!sec.action.is_empty()).then(|| {
                        (
                            Palette::action_text(&sec.action, &sec.action_text),
                            None,
                            Target::Action(sec.action.clone()),
                        )
                    });
                    let h = self.label_row(x, sy, 4.0, &sec.title, button);
                    put(&mut sy, h, &mut sany);
                }
                for item in &sec.items {
                    if searching && !self.search.item_matches(item) {
                        continue;
                    }
                    let h = match item.kind {
                        ItemKind::Instruction => {
                            let ins = p.prefab(&item.name);
                            let spec = serde_json::json!({
                                "kind": "instruction", "type": item.name, "instruction": ins,
                            });
                            self.block_entry(x, sy, &ins, spec)?
                        }
                        ItemKind::Operator => {
                            let value = p.operator_value(item.spec.as_ref().unwrap());
                            let spec = serde_json::json!({"kind": "value", "value": value});
                            self.value_entry(x, sy, &value, false, spec, Some(item.name.clone()))?
                        }
                        ItemKind::Variables => {
                            let mut vy = sy;
                            let mut vany = false;
                            for name in &config.variables {
                                if searching && !self.search.matches(name) {
                                    continue;
                                }
                                if vany {
                                    vy += 8.0;
                                }
                                let value = serde_json::json!({"kind": "Var", "name": name});
                                let spec = serde_json::json!({"kind": "value", "value": value});
                                vy += self.value_entry(x, vy, &value, false, spec, None)?;
                                vany = true;
                            }
                            vy - sy
                        }
                        ItemKind::Lists => self.collections(x, sy, &config.lists, "list", ""),
                        ItemKind::Dicts => self.collections(
                            x,
                            sy,
                            &config.dicts,
                            "dict",
                            "Make a dict, then check it to open its editor on the canvas.",
                        ),
                    };
                    let clipped = config.wrap_entries
                        && self.out.hits.last().is_some_and(|hit| {
                            matches!(hit.target, Target::Entry { .. })
                                && hit.x + hit.w > self.s.width
                        });
                    let hint = if (searching || clipped) && h > 0. {
                        self.search_hint(&item.name, x, sy + h)
                    } else {
                        0.
                    };
                    put(&mut sy, h + hint, &mut sany);
                }
                Ok(if sany { sy - 8.0 - at } else { 0.0 })
            });
        }
        let shown = |c: &str| !searching && (only.is_empty() || only == c);
        if shown("custom") {
            child!(|at: f64| -> Out<f64> {
                Ok(self.label_row(
                    x,
                    at,
                    8.0,
                    "My blocks",
                    Some(("Make a Block".into(), None, Target::MakeBlock)),
                ))
            });
        }
        let item_shown = |s: &Search, c: &str, label: &str| {
            if searching {
                s.matches(label)
            } else {
                only.is_empty() || only == c
            }
        };
        for def in config
            .block_definitions
            .iter()
            .filter(|d| !truthy(d.get("read_only")))
        {
            if !item_shown(&self.search, "custom", &definition_label(def)) {
                continue;
            }
            child!(|at: f64| self.custom_entry(x, at, def));
        }
        if config.block_library_enabled && shown("community") {
            child!(|at: f64| -> Out<f64> {
                Ok(self.label_row(
                    x,
                    at,
                    8.0,
                    "Community blocks",
                    Some(("Browse".into(), Some("book-open"), Target::Browse)),
                ))
            });
        }
        for pack in p.community_packs() {
            let matches_pack = searching && self.search.matches(&pack.name);
            let shown: Vec<&Value> = pack
                .blocks
                .iter()
                .filter(|d| {
                    matches_pack || item_shown(&self.search, "community", &definition_label(d))
                })
                .collect();
            if shown.is_empty() {
                continue;
            }
            child!(|at: f64| -> Out<f64> {
                let mut t = self.text(
                    &pack.name,
                    12.0,
                    DEMI,
                    self.c("textDim"),
                    (x, at + 6.0),
                    Some(self.out.content_width),
                    0.0,
                );
                t.elide = true;
                let mut py = at + 6.0 + t.h;
                self.out.items.push(Item::Text(t));
                for def in shown {
                    py += 8.0;
                    py += self.custom_entry(x, py, def)?;
                }
                Ok(py - at)
            });
        }
        if self.search.no_results() && actions.is_empty() {
            let text = format!("No blocks match \"{}\"", self.s.search.trim());
            child!(|at: f64| -> Out<f64> {
                let t = self.text(&text, 12.0, NORMAL, self.c("textDim"), (x, at), None, 8.0);
                let h = t.h;
                self.out.items.push(Item::Text(t));
                Ok(h)
            });
        }
        Ok(if any { cy - y } else { 0.0 })
    }

    /// A custom or community definition: a block, or a reporter.
    fn custom_entry(&mut self, x: f64, y: f64, def: &Value) -> Out<f64> {
        if palette::is_reporter(def) {
            let value = custom_value(def);
            let boolean = str_of(def, "shape") == "ReturnsBool";
            let spec = serde_json::json!({
                "kind": "value", "value": value, "forceBoolean": boolean,
                "label": definition_label(def),
            });
            self.value_entry(x, y, &value, boolean, spec, None)
        } else {
            let ins = self
                .v
                .palette
                .config
                .custom_prefabs
                .get(str_of(def, "id"))
                .cloned()
                .unwrap_or_else(|| custom_instruction(def));
            let color = def
                .get("color")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
                .map_or_else(|| self.c("block"), str::to_string);
            let spec = serde_json::json!({
                "kind": "custom", "definition": def, "instruction": ins, "color": color,
            });
            self.block_entry(x, y, &ins, spec)
        }
    }

    fn trash(&mut self) {
        let (w, h) = (self.s.width, self.s.height);
        let armed = self.s.trash == Trash::Armed;
        if self.s.trash == Trash::Off {
            return;
        }
        let bg = if armed {
            alpha(&self.c("dangerBackground"), 0.96)
        } else {
            alpha(&self.c("panel"), 0.96)
        };
        self.rect((0.0, 0.0, w, h), bg, 0.0);
        self.out.dashed = Some(Dashed {
            x: 10.0,
            y: 10.0,
            w: w - 20.0,
            h: h - 20.0,
            radius: 6.0,
            stroke: self.c(if armed { "danger" } else { "border" }),
            fill: if armed {
                "#1fff4848".into()
            } else {
                CLEAR.into()
            },
            after: self.out.items.len(),
        });
        let tone = self.c(if armed { "danger" } else { "text" });
        let label = if armed {
            "Release to delete"
        } else {
            "Drop here to delete"
        };
        let (tw, th) = self.measure(label, 14.0, NORMAL);
        let (cw, ch) = (tw.max(30.0), 30.0 + 8.0 + th);
        let cx = centred(w, cw);
        let cy = centred(h, ch);
        self.icon("trash", cx + centred(cw, 30.0), cy, 30.0, tone.clone());
        let t = self.text(
            label,
            14.0,
            NORMAL,
            tone,
            (cx + centred(cw, tw), cy + 38.0),
            None,
            0.0,
        );
        self.out.items.push(Item::Text(t));
    }
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
