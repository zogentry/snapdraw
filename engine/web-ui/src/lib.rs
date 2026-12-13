#![allow(dead_code)]

pub mod atom_label;
pub mod atom_run;
pub mod bond;
pub mod canvas_color;
pub mod canvas_viewport;
pub mod chem_naming;
pub mod chemistry_toolbar;
pub mod context_menu;
pub mod dom_listener;
pub mod drawing_tools;
pub mod element_picker;
pub mod export_menu;
pub mod ghs_pictogram;
pub mod label_editor;
pub mod molecular_info;
pub mod project_table;
pub mod reaction_arrow;
pub mod ring_template_picker;
pub mod ring_templates;
pub mod rotation_dial;
pub mod scaffold_catalog;
pub mod smarts;
pub mod text_annotation;
pub mod transform_toolbar;

use wasm_bindgen::JsValue;
use web_sys::{Document, Element};

pub(crate) fn element(
    doc: &Document,
    parent: &Element,
    name: &str,
    text: &str,
) -> Result<Element, JsValue> {
    let child = doc.create_element(name)?;
    child.set_text_content(Some(text));
    parent.append_child(&child)?;
    Ok(child)
}
