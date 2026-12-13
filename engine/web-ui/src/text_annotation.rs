//! Rust model and Canvas2D painter for free text annotations on the drawing canvas.
//! Mirrors `reaction_arrow.rs`: Rust owns the annotation's stable ID, content,
//! position, typography, fill, hover color state, and Canvas2D drawing.
use wasm_bindgen::prelude::*;
use web_sys::CanvasRenderingContext2d;

const HOVER_COLOR: &str = "#10B981";
const DEFAULT_FONT_SIZE: f64 = 16.0;
const DEFAULT_FONT_FAMILY: &str = "Inter, system-ui, -apple-system, sans-serif";

#[wasm_bindgen]
pub struct TextAnnotation {
    id: String,
    content: String,
    x: f64,
    y: f64,
    font_size: f64,
    font_family: String,
    fill: String,
    hovered: bool,
}

#[wasm_bindgen]
impl TextAnnotation {
    #[wasm_bindgen(constructor)]
    pub fn new(
        id: &str,
        content: &str,
        x: f64,
        y: f64,
        font_size: f64,
        font_family: &str,
        fill: &str,
    ) -> Result<TextAnnotation, JsValue> {
        if id.trim().is_empty() {
            return Err(JsValue::from_str("Text annotation requires a nonempty ID."));
        }
        if !x.is_finite() || !y.is_finite() {
            return Err(JsValue::from_str(
                "Text annotation coordinates must be finite.",
            ));
        }
        let size = if font_size.is_finite() && font_size > 0.0 {
            font_size
        } else {
            DEFAULT_FONT_SIZE
        };
        let family = if font_family.trim().is_empty() {
            DEFAULT_FONT_FAMILY
        } else {
            font_family
        };
        Ok(Self {
            id: id.to_owned(),
            content: content.to_owned(),
            x,
            y,
            font_size: size,
            font_family: family.to_owned(),
            fill: fill.to_owned(),
            hovered: false,
        })
    }

    pub fn id(&self) -> String {
        self.id.clone()
    }

    pub fn content(&self) -> String {
        self.content.clone()
    }

    pub fn set_content(&mut self, content: &str) {
        self.content.clear();
        self.content.push_str(content);
    }

    pub fn x(&self) -> f64 {
        self.x
    }

    pub fn y(&self) -> f64 {
        self.y
    }

    pub fn set_position(&mut self, x: f64, y: f64) -> Result<(), JsValue> {
        if !x.is_finite() || !y.is_finite() {
            return Err(JsValue::from_str(
                "Text annotation coordinates must be finite.",
            ));
        }
        self.x = x;
        self.y = y;
        Ok(())
    }

    pub fn font_size(&self) -> f64 {
        self.font_size
    }

    pub fn font_family(&self) -> String {
        self.font_family.clone()
    }

    pub fn fill(&self) -> String {
        self.fill.clone()
    }

    pub fn set_fill(&mut self, fill: &str) {
        self.fill.clear();
        self.fill.push_str(fill);
    }

    pub fn active_fill(&self) -> String {
        if self.hovered {
            HOVER_COLOR.to_owned()
        } else {
            self.fill.clone()
        }
    }

    pub fn set_hovered(&mut self, hovered: bool) {
        self.hovered = hovered;
    }

    pub fn css_font(&self) -> String {
        format!("normal normal {}px {}", self.font_size, self.font_family)
    }

    /// Paint the text annotation at local (0, 0) using the Rust-owned font and active fill.
    pub fn paint(&self, ctx: &CanvasRenderingContext2d) {
        ctx.save();
        ctx.set_font(&self.css_font());
        ctx.set_text_baseline("top");
        ctx.set_fill_style_str(&self.active_fill());
        for (i, line) in self.content.split('\n').enumerate() {
            let _ = ctx.fill_text(line, 0.0, i as f64 * self.font_size * 1.2);
        }
        ctx.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_identity_position_and_hover_color() {
        let mut t =
            TextAnnotation::new("t1", "rt, 12 h", 120.0, 80.0, 16.0, "Inter", "#111827").unwrap();
        assert_eq!(t.id(), "t1");
        assert_eq!(t.content(), "rt, 12 h");
        assert_eq!(t.active_fill(), "#111827");
        t.set_hovered(true);
        assert_eq!(t.active_fill(), "#10B981");
        t.set_hovered(false);
        assert_eq!(t.active_fill(), "#111827");
        t.set_content("reflux, 2 h");
        t.set_position(200.5, 95.25).unwrap();
        assert_eq!(t.content(), "reflux, 2 h");
        assert_eq!((t.x(), t.y()), (200.5, 95.25));
    }

    #[test]
    fn defaults_invalid_font_size_and_family() {
        let t = TextAnnotation::new("t2", "THF", 0.0, 0.0, -4.0, "  ", "#000").unwrap();
        assert_eq!(t.font_size(), DEFAULT_FONT_SIZE);
        assert_eq!(t.font_family(), DEFAULT_FONT_FAMILY);
    }
}
