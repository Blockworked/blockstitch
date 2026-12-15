//! A palette beside a canvas, joined the way `PaletteDragController` joins
//! them in a QML host: an entry dragged off the palette follows the pointer
//! as a ghost at the canvas's zoom, snaps or targets a slot over the canvas,
//! and its drop reaches the host as `CanvasEvent::Palette`.

use std::rc::Rc;

use blockstitch_view::layout::Kind;
use blockstitch_view::scene::{Item, transform};
use gpui::{
    App, Context, Entity, EventEmitter, Pixels, Point, Render, Subscription, Window, canvas, div,
    point, prelude::*, px,
};

use crate::canvas::{CanvasEvent, Document, StitchCanvas};
use crate::controls::Kit;
use crate::palette::{PaletteEvent, StitchPalette};

/// The ghost's opacity (`paletteGhost`).
const GHOST_OPACITY: f64 = 0.92;

/// An entry being dragged off the palette.
struct Ghost {
    items: Vec<Item>,
    offset: (f64, f64),
    /// The pointer, in window pixels.
    at: (f64, f64),
}

pub struct StitchEditor {
    kit: Rc<Kit>,
    pub palette: Entity<StitchPalette>,
    pub canvas: Entity<StitchCanvas>,
    ghost: Option<Ghost>,
    _events: Vec<Subscription>,
}

impl EventEmitter<CanvasEvent> for StitchEditor {}

impl StitchEditor {
    /// Opens a different document and drops any ghost from the previous one.
    pub fn switch_document(&mut self, doc: Document, cx: &mut Context<Self>) {
        self.ghost = None;
        self.palette.update(cx, |p, cx| p.cancel_drag(cx));
        self.canvas.update(cx, |c, cx| c.switch_document(doc, cx));
        cx.notify();
    }

    /// Locks palette placement while the host temporarily disallows edits.
    pub fn set_palette_locked(&mut self, locked: bool, cx: &mut Context<Self>) {
        if locked {
            self.ghost = None;
            self.palette.update(cx, |p, cx| p.cancel_drag(cx));
        }
        self.canvas
            .update(cx, |c, cx| c.set_palette_locked(locked, cx));
        cx.notify();
    }

    pub fn new(
        kit: Rc<Kit>,
        palette: Entity<StitchPalette>,
        canvas: Entity<StitchCanvas>,
        cx: &mut Context<Self>,
    ) -> Self {
        let from_palette = cx.subscribe(&palette, |this, _, ev: &PaletteEvent, cx| {
            this.on_palette(ev, cx)
        });
        // The canvas's events reach the host from here.
        // A header piece dragged off the canvas runs as a palette drag.
        let from_canvas = cx.subscribe(&canvas, |this, _, ev: &CanvasEvent, cx| {
            match ev {
                CanvasEvent::PaletteDragStarted { spec, at, offset } => {
                    this.begin_ghost(spec, *at, *offset, false, cx)
                }
                CanvasEvent::PaletteDragMoved(at) => this.move_ghost(*at, cx),
                CanvasEvent::PaletteDragEnded(at) => this.end_ghost(*at, cx),
                CanvasEvent::PaletteDragCanceled => {
                    this.cancel_ghost(cx);
                    this.palette.update(cx, |p, cx| p.cancel_drag(cx));
                }
                _ => {}
            }
            cx.emit(ev.clone());
        });
        canvas.update(cx, |canvas, _| canvas.set_trash_target(palette.downgrade()));
        let track_trash = cx.observe(&canvas, |this, canvas, cx| {
            let trash = canvas.read(cx).trash_state(cx);
            this.palette
                .update(cx, |palette, cx| palette.set_trash(trash, cx));
        });
        Self {
            kit,
            palette,
            canvas,
            ghost: None,
            _events: vec![from_palette, from_canvas, track_trash],
        }
    }

    fn on_palette(&mut self, ev: &PaletteEvent, cx: &mut Context<Self>) {
        match ev {
            PaletteEvent::DragStarted {
                spec, at, offset, ..
            } => return self.begin_ghost(spec, *at, *offset, true, cx),
            PaletteEvent::DragMoved(at) => return self.move_ghost(*at, cx),
            PaletteEvent::DragEnded(at) => return self.end_ghost(*at, cx),
            PaletteEvent::Activated(spec) => {
                let id = blockstitch_core::graph::new_id();
                self.canvas
                    .update(cx, |c, cx| c.palette_activate(spec, &id, cx));
            }
            PaletteEvent::DragCanceled => return self.cancel_ghost(cx),
            _ => return,
        }
        cx.notify();
    }

    /// A palette drag picked up at window point `at`, `offset` into its entry.
    fn begin_ghost(
        &mut self,
        spec: &serde_json::Value,
        at: (f64, f64),
        offset: (f64, f64),
        from_palette: bool,
        cx: &mut Context<Self>,
    ) {
        let id = blockstitch_core::graph::new_id();
        let node = self.canvas.update(cx, |c, cx| {
            c.palette_begin(spec, offset, &id, cx)
                .then(|| c.palette_ghost().cloned())
                .flatten()
        });
        if node.is_none() && from_palette {
            self.palette.update(cx, |p, cx| p.cancel_drag(cx));
        }
        self.ghost = node.map(|mut node| {
            // Paint the outlined ghost once. Motion only changes its transform.
            if let Kind::Block { lit, .. } = &mut node.kind {
                *lit = true;
            }
            let mut items = Vec::new();
            let registry = self.canvas.read(cx).registry();
            let painter = blockstitch_view::paint::Painter {
                registry: Some(&registry),
                ..self.kit.painter()
            };
            painter.paint(&node, 0.0, 0.0, &mut items);
            for item in &mut items {
                item.fade(GHOST_OPACITY);
            }
            Ghost { items, offset, at }
        });
        cx.notify();
    }

    fn move_ghost(&mut self, at: (f64, f64), cx: &mut Context<Self>) {
        if let Some(g) = &mut self.ghost {
            g.at = at;
            let p = self.to_canvas(at, cx);
            self.canvas.update(cx, |c, cx| c.palette_move(p, cx));
            cx.notify();
        }
    }

    fn end_ghost(&mut self, at: (f64, f64), cx: &mut Context<Self>) {
        if self.ghost.take().is_some() {
            let p = self.to_canvas(at, cx);
            self.canvas.update(cx, |c, cx| c.palette_end(p, cx));
            cx.notify();
        }
    }

    fn cancel_ghost(&mut self, cx: &mut Context<Self>) {
        if self.ghost.take().is_some() {
            self.canvas.update(cx, |c, cx| c.palette_cancel(cx));
            cx.notify();
        }
    }

    fn to_canvas(&self, (x, y): (f64, f64), cx: &App) -> (f64, f64) {
        let p: Point<Pixels> = point(px(x as f32), px(y as f32));
        self.canvas.read(cx).to_view(p)
    }

    /// Paint over both cached siblings. Only exposed option buttons take clicks.
    /// A collapsed or animating sidebar must hide its preview.
    pub fn overlay(&self, show_preview: bool, cx: &App) -> impl IntoElement + use<> {
        let ghost = self.ghost_items(cx);
        let palette = self.palette.clone();
        let source = palette.clone();
        let interactive = show_preview && ghost.is_empty();
        let kit = self.kit.clone();
        canvas(
            move |bounds, window, cx| {
                if interactive && let Some(preview) = &source.read(cx).preview {
                    return preview.hitboxes(bounds, window);
                }
                Vec::new()
            },
            move |bounds, buttons, window, cx| {
                for button in &buttons {
                    window.set_cursor_style(gpui::CursorStyle::PointingHand, button);
                }
                if ghost.is_empty() {
                    if show_preview && let Some(preview) = palette.read(cx).preview.clone() {
                        preview.paint(palette.read(cx).component, &kit, bounds, window, cx);
                    }
                } else {
                    crate::paint_list(&ghost, point(px(0.0), px(0.0)), window, cx);
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// The ghost as it shows now, in window pixels.
    pub fn ghost_items(&self, cx: &App) -> Vec<Item> {
        let Some(g) = &self.ghost else {
            return vec![];
        };
        let k = self.canvas.read(cx).zoom();
        transform(
            &g.items,
            k,
            g.at.0 - g.offset.0 * k,
            g.at.1 - g.offset.1 * k,
        )
    }
}

impl Render for StitchEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = &self.palette.read(cx).state;
        let palette = gpui::StyleRefinement::default()
            .w(px(state.width as f32))
            .h(px(state.height as f32))
            .flex_shrink_0();
        let canvas_style = gpui::StyleRefinement::default().flex_1().min_w_0().h_full();
        div()
            .relative()
            .size_full()
            .flex()
            .flex_row()
            .child(self.palette.clone().cached(palette))
            .child(self.canvas.clone().cached(canvas_style))
            .child(self.overlay(true, cx))
    }
}
