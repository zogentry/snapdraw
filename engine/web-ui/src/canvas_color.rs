use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{CanvasGradient, CanvasRenderingContext2d};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "string | CanvasGradient")]
    pub type CanvasColor;
}

enum Paint<'a> {
    Css(String),
    Gradient(&'a CanvasGradient),
}

impl CanvasColor {
    fn paint(&self) -> Result<Paint<'_>, JsValue> {
        if let Some(css) = self.as_string() {
            return Ok(Paint::Css(css));
        }
        self.dyn_ref::<CanvasGradient>()
            .map(Paint::Gradient)
            .ok_or_else(|| JsValue::from_str("Expected a CSS color or a CanvasGradient"))
    }

    pub(crate) fn set_fill(&self, ctx: &CanvasRenderingContext2d) -> Result<(), JsValue> {
        match self.paint()? {
            Paint::Css(css) => ctx.set_fill_style_str(&css),
            Paint::Gradient(gradient) => ctx.set_fill_style_canvas_gradient(gradient),
        }
        Ok(())
    }

    pub(crate) fn set_stroke(&self, ctx: &CanvasRenderingContext2d) -> Result<(), JsValue> {
        match self.paint()? {
            Paint::Css(css) => ctx.set_stroke_style_str(&css),
            Paint::Gradient(gradient) => ctx.set_stroke_style_canvas_gradient(gradient),
        }
        Ok(())
    }
}
