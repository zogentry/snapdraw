//! Position the four glyphs of one chemical label run in logical canvas pixels.
use crate::atom_label::atom_glyph_width;
use wasm_bindgen::prelude::*;

#[derive(Default)]
struct Font {
    base: String,
    script: String,
    size: f64,
    script_size: f64,
    super_offset: f64,
    sub_offset: f64,
}
fn normalized_family(family: &str) -> String {
    family
        .split(',')
        .map(|name| {
            let name = name.trim();
            if name.contains(' ') && !name.contains(['"', '\'']) {
                format!("\"{name}\"")
            } else {
                name.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}
fn single_unit(unit: u16) -> String {
    char::from_u32(unit.into())
        .unwrap_or(char::REPLACEMENT_CHARACTER)
        .to_string()
}
fn width(font: &str, text: &str) -> Result<f64, JsValue> {
    let mut maximum: f64 = 0.;
    for line in text.split('\n') {
        if !line.is_empty() {
            maximum = maximum.max(atom_glyph_width(font, line)?);
        }
    }
    Ok(maximum)
}
#[derive(Default)]
struct Widths {
    isotope: Option<f64>,
    base: Option<(f64, f64, f64)>,
    charge: Option<f64>,
    count: Option<f64>,
}

#[wasm_bindgen]
#[derive(Default)]
pub struct AtomRunLayout {
    font: Font,
    #[wasm_bindgen(readonly)]
    pub top: f64,
    #[wasm_bindgen(readonly)]
    pub bottom: f64,
    #[wasm_bindgen(readonly)]
    pub right: f64,
    #[wasm_bindgen(readonly)]
    pub first_center: f64,
    #[wasm_bindgen(readonly)]
    pub last_center: f64,
    #[wasm_bindgen(readonly)]
    pub baseline_x: f64,
    #[wasm_bindgen(readonly)]
    pub suffix_x: f64,
    #[wasm_bindgen(readonly)]
    pub super_y: f64,
    #[wasm_bindgen(readonly)]
    pub sub_y: f64,
    #[wasm_bindgen(readonly)]
    pub width_isotope: f64,
    #[wasm_bindgen(readonly)]
    pub width_base: f64,
    #[wasm_bindgen(readonly)]
    pub width_charge: f64,
    #[wasm_bindgen(readonly)]
    pub width_count: f64,
}

#[wasm_bindgen]
impl AtomRunLayout {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }
    /// Relative script size, superscript rise and subscript drop follow the base size.
    #[allow(clippy::too_many_arguments)] // Scalar fields have names in the generated ABI and allocate no input buffer.
    pub fn set_font(
        &mut self,
        family: &str,
        weight: &str,
        script_weight: &str,
        size: f64,
        script_ratio: f64,
        super_ratio: f64,
        sub_ratio: f64,
    ) -> Result<(), JsValue> {
        let script_size = size * script_ratio;
        let super_offset = size * super_ratio;
        let sub_offset = size * sub_ratio;
        if size < 0.
            || script_ratio < 0.
            || ![size, script_size, super_offset, sub_offset]
                .iter()
                .all(|v| v.is_finite())
        {
            return Err("Invalid atom-label font metrics".into());
        }
        let family = normalized_family(family);
        self.font = Font {
            base: format!("{weight} normal {size}px {family}"),
            script: format!("{script_weight} normal {script_size}px {family}"),
            size,
            script_size,
            super_offset,
            sub_offset,
        };
        Ok(())
    }
    #[wasm_bindgen(getter)]
    pub fn script_size(&self) -> f64 {
        self.font.script_size
    }
    /// Intersect a directed bond with the first run's padded rectangle.
    pub fn boundary_offset(&self, angle: f64, x: f64, y: f64, h: f64, v: f64) -> Vec<f64> {
        let dx = js_sys::Math::cos(angle);
        let dy = js_sys::Math::sin(angle);
        let (x, y) = clip_ray(
            dx,
            dy,
            x - h,
            self.right + x + h,
            self.top + y - v,
            self.bottom + y + v,
        );
        vec![x, y]
    }
    pub fn measure(
        &mut self,
        text: &str,
        isotope: &str,
        charge: &str,
        count: &str,
    ) -> Result<(), JsValue> {
        let optional = |s: &str| {
            if s.is_empty() {
                Ok(None)
            } else {
                width(&self.font.script, s).map(Some)
            }
        };
        let base = if text.is_empty() {
            None
        } else {
            let mut units = text.encode_utf16();
            let first = single_unit(units.next().unwrap());
            let first_width = width(&self.font.base, &first)?;
            let last = units.last();
            let last_width = match last {
                Some(c) => width(&self.font.base, &single_unit(c))?,
                None => first_width,
            };
            let full_width = if last.is_some() {
                width(&self.font.base, text)?
            } else {
                first_width
            };
            Some((full_width, first_width, last_width))
        };
        let widths = Widths {
            isotope: optional(isotope)?,
            base,
            charge: optional(charge)?,
            count: optional(count)?,
        };
        self.place(widths);
        Ok(())
    }
}
impl AtomRunLayout {
    fn place(&mut self, w: Widths) {
        let f = &self.font;
        self.super_y = f.size / 2. - f.script_size - f.super_offset;
        self.sub_y = f.size / 2. + f.sub_offset;
        self.width_isotope = w.isotope.unwrap_or(0.);
        self.width_base = w.base.map_or(0., |b| b.0);
        self.width_charge = w.charge.unwrap_or(0.);
        self.width_count = w.count.unwrap_or(0.);
        self.baseline_x = self.width_isotope;
        self.suffix_x = self.baseline_x + self.width_base;
        self.top = if w.isotope.is_some() {
            self.super_y
        } else {
            0.
        };
        self.bottom = if w.isotope.is_some() {
            f.size / 2. - f.super_offset
        } else {
            0.
        };
        if let Some((_, first, last)) = w.base {
            self.first_center = self.baseline_x + first / 2.;
            self.last_center = self.suffix_x - last / 2.;
            self.bottom = f.size;
        }
        if w.charge.is_some() {
            self.top = self.top.min(self.super_y);
            self.bottom = self.bottom.max(f.size / 2. - f.super_offset);
        }
        if w.count.is_some() {
            self.top = self.top.min(self.sub_y);
            self.bottom = self.bottom.max(self.sub_y + f.script_size);
        }
        self.right = self.suffix_x + self.width_charge.max(self.width_count);
    }
}

fn clip_ray(dx: f64, dy: f64, left: f64, right: f64, top: f64, bottom: f64) -> (f64, f64) {
    if dx != 0. {
        let x = if dx > 0. { right } else { left };
        let y = dy * (x / dx);
        if y >= top && y <= bottom {
            return (x, y);
        }
    }
    if dy != 0. {
        let y = if dy > 0. { bottom } else { top };
        let x = dx * (y / dy);
        if x >= left && x <= right {
            return (x, y);
        }
    }
    (0., 0.)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directed_clearance_intersects_each_edge_and_handles_empty_rectangles() {
        let rect = |x, y| clip_ray(x, y, -5., 8., -3., 6.);
        assert_eq!(rect(1., 0.), (8., 0.));
        assert_eq!(rect(0., -1.), (0., -3.));
        assert_eq!(rect(-1., 1.), (-5., 5.));
        assert_eq!(rect(1., 1.), (6., 6.));
        assert_eq!(rect(0., 0.), (0., 0.));
    }
    #[test]
    fn scripts_share_prefix_and_suffix_boxes() {
        let mut r = AtomRunLayout::new();
        r.set_font("Open Sans, serif", "600", "500", 12., 0.5, 0.25, 0.1)
            .unwrap();
        assert_eq!(r.font.base, "600 normal 12px \"Open Sans\", serif");
        r.place(Widths {
            isotope: Some(4.),
            base: Some((12., 3., 5.)),
            charge: Some(8.),
            count: Some(5.),
        });
        assert_eq!(
            [
                r.baseline_x,
                r.suffix_x,
                r.top,
                r.super_y,
                r.right,
                r.first_center,
                r.last_center
            ],
            [4., 16., -3., -3., 24., 5.5, 13.5]
        );
        assert_eq!(r.sub_y, 7.2);
        assert_eq!(r.bottom, 13.2);
        r.place(Widths {
            count: Some(4.),
            ..Default::default()
        });
        assert_eq!(
            [r.top, r.bottom, r.right, r.first_center, r.last_center],
            [0., 13.2, 4., 5.5, 13.5]
        );
    }
    #[test]
    fn isotope_only_and_unicode_units_keep_archived_anchors() {
        let mut r = AtomRunLayout::new();
        r.set_font("'Open Sans', Arial", "normal", "bold", 16., 0.5, 0.2, 0.25)
            .unwrap();
        r.place(Widths {
            isotope: Some(7.),
            ..Default::default()
        });
        assert_eq!((r.top, r.bottom, r.right), (-3.2, 4.8, 7.));
        r.place(Widths::default());
        assert_eq!((r.top, r.bottom, r.right), (0., 0., 0.));
        assert_eq!(single_unit(0xd83d), "�");
    }
}
