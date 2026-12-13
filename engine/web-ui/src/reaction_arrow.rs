//! One primary reaction arrow per drawing. A history entry retains the same
//! geometry through detachment so later edits and redo refer to the same arrow.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use wasm_bindgen::prelude::*;
use web_sys::CanvasRenderingContext2d;

#[derive(Default)]
struct ArrowCollection {
    primary: Option<Rc<Drawing>>,
    visuals: Vec<Rc<Drawing>>,
}
type Slot = Rc<RefCell<ArrowCollection>>;
type Origin = [f64; 2];

struct Drawing {
    id: String,
    primary: bool,
    origin: Cell<Origin>,
    points: Vec<f64>,
    stroke: String,
    fill: String,
    width: f64,
    head: [f64; 2],
}

#[wasm_bindgen]
pub struct ReactionArrow {
    inner: Rc<Drawing>,
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(
        typescript_type = "{ primary: boolean, id: string, stroke: string, fill: string, strokeWidth: number, pointerLength: number, pointerWidth: number }"
    )]
    pub type ArrowStyle;
    #[wasm_bindgen(method, getter)]
    fn id(this: &ArrowStyle) -> String;
    #[wasm_bindgen(method, getter)]
    fn primary(this: &ArrowStyle) -> bool;
    #[wasm_bindgen(method, getter)]
    fn stroke(this: &ArrowStyle) -> String;
    #[wasm_bindgen(method, getter)]
    fn fill(this: &ArrowStyle) -> String;
    #[wasm_bindgen(method,getter,js_name=strokeWidth)]
    fn width(this: &ArrowStyle) -> f64;
    #[wasm_bindgen(method,getter,js_name=pointerLength)]
    fn length(this: &ArrowStyle) -> f64;
    #[wasm_bindgen(method,getter,js_name=pointerWidth)]
    fn head_width(this: &ArrowStyle) -> f64;
}

#[wasm_bindgen]
impl ReactionArrow {
    #[wasm_bindgen(constructor)]
    pub fn new(
        x: f64,
        y: f64,
        points: &[f64],
        style: &ArrowStyle,
    ) -> Result<ReactionArrow, JsValue> {
        let width = style.width();
        let head = [style.length(), style.head_width()];
        if points.len() < 4
            || !points.len().is_multiple_of(2)
            || !points.iter().all(|v| v.is_finite())
            || ![x, y].iter().all(|v| v.is_finite())
            || ![width, head[0], head[1]]
                .iter()
                .all(|v| v.is_finite() && *v >= 0.)
        {
            return Err("Invalid reaction arrow geometry".into());
        }
        Ok(Self {
            inner: Rc::new(Drawing {
                id: style.id(),
                primary: style.primary(),
                origin: Cell::new([x, y]),
                points: points.to_vec(),
                stroke: style.stroke(),
                fill: style.fill(),
                width,
                head,
            }),
        })
    }
    pub fn id(&self) -> String {
        self.inner.id.clone()
    }
    pub fn primary(&self) -> bool {
        self.inner.primary
    }
    pub fn x(&self) -> f64 {
        self.inner.origin.get()[0]
    }
    pub fn y(&self) -> f64 {
        self.inner.origin.get()[1]
    }
    pub fn points(&self) -> Vec<f64> {
        self.inner.points.clone()
    }
    pub fn stroke(&self) -> String {
        self.inner.stroke.clone()
    }
    pub fn fill(&self) -> String {
        self.inner.fill.clone()
    }
    pub fn stroke_width(&self) -> f64 {
        self.inner.width
    }
    pub fn pointer_length(&self) -> f64 {
        self.inner.head[0]
    }
    pub fn pointer_width(&self) -> f64 {
        self.inner.head[1]
    }
    pub fn position(&self, x: f64, y: f64) {
        if x.is_finite() && y.is_finite() {
            self.inner.origin.set([x, y]);
        }
    }
    pub fn endpoints(&self) -> Vec<f64> {
        let [x, y] = self.inner.origin.get();
        let p = &self.inner.points;
        let last = p.len() - 2;
        vec![x + p[0], y + p[1], x + p[last], y + p[last + 1]]
    }
    pub fn motion(&self, from_x: f64, from_y: f64, to_x: f64, to_y: f64) -> ArrowMotion {
        ArrowMotion {
            arrow: self.inner.clone(),
            before: [from_x, from_y],
            after: [to_x, to_y],
        }
    }
    pub fn paint(
        &self,
        ctx: &CanvasRenderingContext2d,
        stroke: &str,
        fill: &str,
    ) -> Result<(), JsValue> {
        let p = &self.inner.points;
        ctx.set_stroke_style_str(stroke);
        ctx.set_line_width(self.inner.width);
        ctx.begin_path();
        ctx.move_to(p[0], p[1]);
        for pair in p[2..].as_chunks::<2>().0 {
            ctx.line_to(pair[0], pair[1]);
        }
        if self.inner.width > 0. {
            ctx.stroke();
        }
        let last = p.len() - 2;
        let angle = (p[last + 1] - p[last - 1]).atan2(p[last] - p[last - 2]);
        let [length, width] = self.inner.head;
        ctx.save();
        ctx.begin_path();
        ctx.translate(p[last], p[last + 1])?;
        ctx.rotate((angle + std::f64::consts::TAU) % std::f64::consts::TAU)?;
        ctx.move_to(0., 0.);
        ctx.line_to(-length, width / 2.);
        ctx.line_to(-length, -width / 2.);
        ctx.close_path();
        ctx.restore();
        ctx.set_fill_style_str(fill);
        ctx.fill();
        if self.inner.width > 0. {
            ctx.stroke();
        }
        Ok(())
    }
}

#[wasm_bindgen]
#[derive(Default)]
pub struct ReactionArrows {
    slot: Slot,
}

#[wasm_bindgen]
impl ReactionArrows {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }
    pub fn occupied(&self) -> bool {
        self.slot.borrow().primary.is_some()
    }
    pub fn addition(&self, arrow: &ReactionArrow) -> Option<ArrowPresence> {
        (!arrow.inner.primary || !self.occupied()).then(|| ArrowPresence {
            slot: self.slot.clone(),
            arrow: arrow.inner.clone(),
        })
    }
}

#[wasm_bindgen]
pub struct ArrowPresence {
    slot: Slot,
    arrow: Rc<Drawing>,
}

#[wasm_bindgen]
impl ArrowPresence {
    pub fn attach(&self) -> bool {
        let mut slot = self.slot.borrow_mut();
        if !self.arrow.primary {
            if !slot.visuals.iter().any(|s| Rc::ptr_eq(s, &self.arrow)) {
                slot.visuals.push(self.arrow.clone());
            }
            return true;
        }
        if let Some(existing) = slot.primary.as_ref() {
            return Rc::ptr_eq(existing, &self.arrow);
        }
        slot.primary = Some(self.arrow.clone());
        true
    }
    pub fn detach(&self) {
        let mut slot = self.slot.borrow_mut();
        if !self.arrow.primary {
            slot.visuals.retain(|s| !Rc::ptr_eq(s, &self.arrow));
        } else if slot
            .primary
            .as_ref()
            .is_some_and(|s| Rc::ptr_eq(s, &self.arrow))
        {
            slot.primary = None
        }
    }
}

#[wasm_bindgen]
pub struct ArrowMotion {
    arrow: Rc<Drawing>,
    before: Origin,
    after: Origin,
}

#[wasm_bindgen]
impl ArrowMotion {
    pub fn restore(&self, forward: bool) {
        self.arrow
            .origin
            .set(if forward { self.after } else { self.before });
    }
}

/// The nearest eligible molecule to each end wins. The original drawer uses a
/// 50-unit midpoint radius and also accepts a facing edge within 80 screen pixels.
#[wasm_bindgen]
pub fn reaction_arrow_roles(
    tail_x: f64,
    tail_y: f64,
    head_x: f64,
    head_y: f64,
    zoom: f64,
    boxes: &[f64],
) -> Vec<u8> {
    if !boxes.len().is_multiple_of(4) {
        return vec![];
    }
    let mut roles = vec![0; boxes.len() / 4];
    let dx = head_x - tail_x;
    let dy = head_y - tail_y;
    let length = dx.hypot(dy);
    if !length.is_finite() || length == 0. {
        return roles;
    }
    let (ux, uy) = (dx / length, dy / length);
    let threshold = 80.
        / if zoom.is_finite() && zoom > 0. {
            zoom
        } else {
            1.
        };
    let mut winners = [None, None];
    let mut best = [f64::INFINITY; 2];
    for (i, b) in boxes.as_chunks::<4>().0.iter().enumerate() {
        if !b.iter().all(|v| v.is_finite()) {
            continue;
        }
        let (cx, cy) = ((b[0] + b[2]) / 2. - tail_x, (b[1] + b[3]) / 2. - tail_y);
        let (hx, hy) = ((b[2] - b[0]) / 2., (b[3] - b[1]) / 2.);
        let along = cx * ux + cy * uy;
        let across = -cx * uy + cy * ux;
        let extent = hx * ux.abs() + hy * uy.abs();
        let edge = if along < length / 2. {
            along + extent
        } else {
            along - extent
        };
        let side = usize::from((edge - length).abs() <= edge.abs());
        let distance = (if side == 0 { edge } else { edge - length }).hypot(across);
        let gap = if side == 0 { -edge } else { edge - length };
        let in_line = across.abs() <= hx * uy.abs() + hy * ux.abs();
        if (distance <= 50. || (in_line && gap >= 0. && gap <= threshold)) && distance < best[side]
        {
            winners[side] = Some(i);
            best[side] = distance;
        }
    }
    for (side, winner) in winners.into_iter().enumerate() {
        if let Some(i) = winner {
            roles[i] = side as u8 + 1;
        }
    }
    roles
}

#[cfg(test)]
mod tests {
    use super::*;
    fn arrow(primary: bool) -> ReactionArrow {
        ReactionArrow {
            inner: Rc::new(Drawing {
                id: "a".into(),
                primary,
                origin: Cell::new([4., 5.]),
                points: vec![30., 0., -10., 0.],
                stroke: "black".into(),
                fill: "black".into(),
                width: 2.,
                head: [8., 6.],
            }),
        }
    }
    #[test]
    fn one_primary_arrow_and_unrelated_detachment() {
        let document = ReactionArrows::new();
        let a = arrow(true);
        let b = arrow(true);
        let first = document.addition(&a).unwrap();
        assert!(first.attach());
        assert!(document.addition(&b).is_none());
        first.detach();
        let next = document.addition(&b).unwrap();
        assert!(next.attach());
        assert!(!first.attach());
        first.detach();
        assert!(document.occupied());
        next.detach();
        assert!(first.attach());
    }
    #[test]
    fn direction_and_history() {
        let a = arrow(true);
        let movement = a.motion(4., 5., 14., 25.);
        movement.restore(true);
        assert_eq!(a.endpoints(), [44., 25., 4., 25.]);
        movement.restore(false);
        assert_eq!(a.endpoints(), [34., 5., -6., 5.]);
        movement.restore(true);
        assert_eq!(a.endpoints(), [44., 25., 4., 25.]);
    }
    #[test]
    fn visual_annotations_do_not_take_the_primary_slot() {
        let doc = ReactionArrows::new();
        let visual = doc.addition(&arrow(false)).unwrap();
        assert!(visual.attach());
        assert!(visual.attach());
        assert!(!doc.occupied());
        assert_eq!(doc.slot.borrow().visuals.len(), 1);
        let primary = doc.addition(&arrow(true)).unwrap();
        assert!(primary.attach());
        visual.detach();
        assert!(doc.occupied());
        assert!(visual.attach());
        primary.detach();
        assert!(!doc.occupied());
        assert_eq!(doc.slot.borrow().visuals.len(), 1);
    }

    #[test]
    fn roles_follow_direction_nearest_bounds_and_zoom() {
        let boxes = [
            20.,
            0.,
            40.,
            0.,
            185.,
            0.,
            210.,
            0.,
            205.,
            0.,
            220.,
            0.,
            f64::NAN,
            0.,
            0.,
            0.,
        ];
        assert_eq!(
            reaction_arrow_roles(100., 0., 165., 0., 1., &boxes),
            [1, 2, 0, 0]
        );
        assert_eq!(
            reaction_arrow_roles(165., 0., 100., 0., 1., &boxes),
            [2, 1, 0, 0]
        );
        assert_eq!(
            reaction_arrow_roles(100., 0., 165., 0., 2., &boxes),
            [0, 2, 0, 0]
        );
        assert_eq!(reaction_arrow_roles(0., 0., 0., 0., 1., &boxes), [0; 4]);
    }
}
