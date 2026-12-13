//! Draw molecular bond paths onto the browser's Canvas2D display surface.
use crate::canvas_color::CanvasColor;
use snapdraw_bond_geometry::{BondKind, BondStyle};
use wasm_bindgen::prelude::*;
use web_sys::CanvasRenderingContext2d;

#[wasm_bindgen]
pub struct BondGlyph {
    kind: BondKind,
    coords: Vec<f64>,
    stride: usize,
}

#[wasm_bindgen]
impl BondGlyph {
    #[wasm_bindgen(constructor)]
    #[allow(clippy::too_many_arguments)] // Scalar parameters cross the generated WASM boundary once per bond update.
    pub fn new(
        shape: u32,
        orientation: u32,
        labels: u32,
        ends: u32,
        length: f64,
        spacing: f64,
        shortening: f64,
        wedge: f64,
        period: f64,
    ) -> Result<BondGlyph, JsValue> {
        let kind = BondKind::from(shape);
        if ![length, spacing, shortening, wedge, period]
            .iter()
            .all(|v| v.is_finite())
            || length < 0.0
        {
            return Err("Non-finite bond geometry or negative bond length".into());
        }
        let mut coords = vec![0.0; kind.coordinate_count(length)];
        kind.write(
            &mut coords,
            orientation,
            labels,
            ends,
            length,
            BondStyle {
                spacing,
                shortening,
                wedge,
                period,
            },
        );
        let stride = if matches!(kind, BondKind::Wedge | BondKind::Wavy) {
            coords.len()
        } else {
            4
        };
        Ok(Self {
            kind,
            coords,
            stride,
        })
    }
    pub fn stroke_count(&self) -> usize {
        self.coords.len() / self.stride
    }
    pub fn closed(&self) -> bool {
        self.kind == BondKind::Wedge
    }
    pub fn points(&self, index: usize) -> Result<Vec<f64>, JsValue> {
        Ok(self.path(index)?.to_vec())
    }

    pub fn paint(
        &self,
        ctx: &CanvasRenderingContext2d,
        index: usize,
        color: &CanvasColor,
        width: f64,
        fill: Option<CanvasColor>,
    ) -> Result<(), JsValue> {
        let path = self.path(index)?;
        ctx.begin_path();
        ctx.move_to(path[0], path[1]);
        for xy in path[2..].as_chunks::<2>().0 {
            ctx.line_to(xy[0], xy[1]);
        }
        if self.closed() {
            ctx.close_path();
            if let Some(fill) = fill {
                fill.set_fill(ctx)?;
                ctx.fill();
            }
        }
        if width > 0.0 {
            ctx.set_line_cap(if matches!(self.kind, BondKind::Hashed | BondKind::Wavy) {
                "round"
            } else {
                "butt"
            });
            ctx.set_line_join(if matches!(self.kind, BondKind::Wedge | BondKind::Wavy) {
                "round"
            } else {
                "miter"
            });
            ctx.set_line_width(width);
            color.set_stroke(ctx)?;
            ctx.stroke();
        }
        Ok(())
    }
}
impl BondGlyph {
    fn path(&self, index: usize) -> Result<&[f64], JsValue> {
        if index >= self.stroke_count() {
            return Err("Unknown bond stroke".into());
        }
        let offset = index * self.stride;
        Ok(&self.coords[offset..offset + self.stride])
    }
}
