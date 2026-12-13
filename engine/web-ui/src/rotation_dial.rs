use wasm_bindgen::prelude::*;
use web_sys::{Document, Element};

type UiResult<T> = Result<T, JsValue>;
const SVG: &str = "http://www.w3.org/2000/svg";
const RADIUS: f64 = 100.0;

fn attributes(node: &Element, attrs: &[(&str, &str)]) -> UiResult<()> {
    for (name, value) in attrs {
        node.set_attribute(name, value)?;
    }
    Ok(())
}

fn child(doc: &Document, svg: &Element, tag: &str, attrs: &[(&str, &str)]) -> UiResult<Element> {
    let node = doc.create_element_ns(Some(SVG), tag)?;
    attributes(&node, attrs)?;
    svg.append_child(&node)?;
    Ok(node)
}

fn point(node: &Element, x: &str, y: &str, direction: (f64, f64), radius: f64) -> UiResult<()> {
    node.set_attribute(x, &(direction.0 * radius).to_string())?;
    node.set_attribute(y, &(direction.1 * radius).to_string())?;
    Ok(())
}

fn direction(angle: f64) -> (f64, f64) {
    let radians = (angle - 90.0) * (std::f64::consts::PI / 180.0);
    (js_sys::Math::cos(radians), js_sys::Math::sin(radians))
}

#[wasm_bindgen]
pub struct RotationDial {
    svg: Element,
    pointer: Element,
    knob: Element,
    rim: Element,
    value: Element,
}

#[wasm_bindgen]
impl RotationDial {
    #[wasm_bindgen(constructor)]
    pub fn new(svg: &Element) -> UiResult<RotationDial> {
        let doc = svg
            .owner_document()
            .ok_or("Missing rotation dial document")?;
        attributes(
            svg,
            &[
                ("width", "240"),
                ("height", "240"),
                ("viewBox", "-120 -120 240 240"),
            ],
        )?;
        child(
            &doc,
            svg,
            "circle",
            &[
                ("cx", "0"),
                ("cy", "0"),
                ("r", "100"),
                ("fill", "none"),
                ("stroke", "var(--foreground-muted)"),
                ("stroke-width", "1"),
                ("stroke-dasharray", "4 4"),
                ("opacity", "0.5"),
            ],
        )?;
        for degrees in (-165..=180).step_by(15) {
            let axis = direction(f64::from(degrees));
            let major = degrees % 45 == 0;
            let tick = child(
                &doc,
                svg,
                "line",
                &[
                    ("stroke", "var(--foreground-muted)"),
                    ("stroke-width", if major { "2" } else { "1" }),
                    ("opacity", if major { "0.8" } else { "0.4" }),
                ],
            )?;
            point(&tick, "x1", "y1", axis, RADIUS - 8.0)?;
            point(&tick, "x2", "y2", axis, RADIUS + 2.0)?;
            if major {
                let label = child(
                    &doc,
                    svg,
                    "text",
                    &[
                        ("text-anchor", "middle"),
                        ("dominant-baseline", "middle"),
                        ("fill", "var(--foreground-muted)"),
                        ("font-size", "10"),
                        ("opacity", "0.7"),
                    ],
                )?;
                point(&label, "x", "y", axis, RADIUS + 14.0)?;
                label.append_with_str_2(&degrees.to_string(), "°")?;
            }
        }
        let pointer = child(
            &doc,
            svg,
            "line",
            &[
                ("x1", "0"),
                ("y1", "0"),
                ("stroke", "currentColor"),
                ("stroke-width", "2"),
                ("stroke-linecap", "round"),
                ("class", "text-accent"),
            ],
        )?;
        let knob = child(
            &doc,
            svg,
            "circle",
            &[
                ("r", "8"),
                ("fill", "currentColor"),
                ("class", "text-accent"),
            ],
        )?;
        let rim = child(
            &doc,
            svg,
            "circle",
            &[
                ("r", "8"),
                ("fill", "none"),
                ("stroke", "currentColor"),
                ("stroke-width", "2"),
                ("class", "text-foreground"),
                ("opacity", "0.3"),
            ],
        )?;
        let value = child(
            &doc,
            svg,
            "text",
            &[
                ("x", "0"),
                ("y", "-72"),
                ("text-anchor", "middle"),
                ("fill", "currentColor"),
                ("font-size", "14"),
                ("font-weight", "600"),
                ("class", "text-foreground"),
            ],
        )?;
        let dial = Self {
            svg: svg.clone(),
            pointer,
            knob,
            rim,
            value,
        };
        dial.set_angle(0.0)?;
        Ok(dial)
    }

    pub fn set_angle(&self, angle: f64) -> UiResult<()> {
        if !angle.is_finite() {
            return Err("Invalid rotation angle".into());
        }
        let axis = direction(angle);
        point(&self.pointer, "x2", "y2", axis, RADIUS)?;
        point(&self.knob, "cx", "cy", axis, RADIUS)?;
        point(&self.rim, "cx", "cy", axis, RADIUS)?;
        let angle = if angle == 0.0 { 0.0 } else { angle };
        self.value.set_text_content(Some(&angle.to_string()));
        self.value.append_with_str_1("°")?;
        Ok(())
    }
}

impl Drop for RotationDial {
    fn drop(&mut self) {
        self.svg.set_text_content(None);
    }
}
