//! Native Rust overlay showing molecular formula, molecular weight, and exact mass.
use wasm_bindgen::prelude::*;
use web_sys::Element;

#[wasm_bindgen]
pub struct MolecularInfoPanel {
    panel: Element,
    formula: Element,
    mw: Element,
    exact: Element,
}

#[wasm_bindgen]
impl MolecularInfoPanel {
    #[wasm_bindgen(constructor)]
    pub fn new(mount: &Element, extra_class: &str) -> Result<MolecularInfoPanel, JsValue> {
        let doc = mount
            .owner_document()
            .ok_or_else(|| JsValue::from_str("Molecular info host has no document"))?;
        let panel = doc.create_element("div")?;
        panel.set_class_name(&format!(
            "absolute p-3 bg-surface/75 dark:bg-surface/75 backdrop-blur-sm rounded-[5px] shadow-lg text-sm text-muted border border-default/30 {extra_class}"
        ));
        panel.set_attribute(
            "style",
            "top: 10px; right: 48px; z-index: 30; font-family: 'SF Mono', Monaco, Consolas, monospace; display: none;",
        )?;
        panel.set_attribute("data-testid", "molecular-info-overlay")?;

        let stack = doc.create_element("div")?;
        stack.set_class_name("space-y-1");

        let formula = doc.create_element("div")?;
        formula.set_class_name("text-foreground font-medium");
        stack.append_child(&formula)?;

        let mw_row = doc.create_element("div")?;
        mw_row.set_text_content(Some("MW: "));
        let mw = doc.create_element("span")?;
        mw.set_class_name("text-foreground");
        mw_row.append_child(&mw)?;
        stack.append_child(&mw_row)?;

        let exact_row = doc.create_element("div")?;
        exact_row.set_text_content(Some("Exact: "));
        let exact = doc.create_element("span")?;
        exact.set_class_name("text-foreground");
        exact_row.append_child(&exact)?;
        stack.append_child(&exact_row)?;

        panel.append_child(&stack)?;
        mount.append_child(&panel)?;
        Ok(Self {
            panel,
            formula,
            mw,
            exact,
        })
    }

    pub fn update(&self, visible: bool, formula: &str, mw: f64, exact_mass: f64) {
        let display = if visible { "" } else { "display: none;" };
        let _ = self.panel.set_attribute(
            "style",
            &format!(
                "top: 10px; right: 48px; z-index: 30; font-family: 'SF Mono', Monaco, Consolas, monospace; {display}"
            ),
        );
        if visible {
            self.formula.set_text_content(Some(formula));
            let mw_text = if mw.is_finite() {
                format!("{mw:.2}")
            } else {
                String::new()
            };
            let exact_text = if exact_mass.is_finite() {
                format!("{exact_mass:.2}")
            } else {
                String::new()
            };
            self.mw.set_text_content(Some(&mw_text));
            self.exact.set_text_content(Some(&exact_text));
        }
    }
}

impl Drop for MolecularInfoPanel {
    fn drop(&mut self) {
        self.panel.remove();
    }
}
