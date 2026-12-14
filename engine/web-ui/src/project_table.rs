//! Native Rust canvas-items sidebar (`ProjectTable`).
//! Owns the container, keyed row DOM (`canvas-item-row-*`), selection/hover
//! styling, arrow/role rendering, inline Rust `ExportMenuControl`, visibility
//! toggle, delete button, and resize handle.
use std::collections::{HashMap, HashSet};

use js_sys::{Array, Function, Reflect};
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{Document, Element, Event, HtmlButtonElement, MouseEvent};

use crate::dom_listener::Listener;
use crate::export_menu::ExportMenuControl;

const ICON_TEXT_T: &str = r#"<svg width="1em" height="1em" viewBox="0 0 256 256" fill="currentColor" aria-hidden="true"><path d="M208,56V88a8,8,0,0,1-16,0V64H136V192h24a8,8,0,0,1,0,16H96a8,8,0,0,1,0-16h24V64H64V88a8,8,0,0,1-16,0V56a8,8,0,0,1,8-8H200A8,8,0,0,1,208,56Z"/></svg>"#;
const ICON_EYE: &str = r#"<svg width="1em" height="1em" viewBox="0 0 256 256" fill="currentColor" aria-hidden="true"><path d="M247.31,124.76c-.35-.79-8.82-19.58-27.65-38.41C194.57,61.26,162.88,48,128,48S61.43,61.26,36.34,86.35C17.51,105.18,9,124,8.69,124.76a8,8,0,0,0,0,6.5c.35.79,8.82,19.57,27.65,38.4C61.43,194.74,93.12,208,128,208s66.57-13.26,91.66-38.34c18.83-18.83,27.3-37.61,27.65-38.4A8,8,0,0,0,247.31,124.76ZM128,192c-30.78,0-57.67-11.19-79.93-33.25A133.47,133.47,0,0,1,25,128,133.33,133.33,0,0,1,48.07,97.25C70.33,75.19,97.22,64,128,64s57.67,11.19,79.93,33.25A133.46,133.46,0,0,1,231.05,128C223.84,141.46,192.43,192,128,192Zm0-112a48,48,0,1,0,48,48A48.05,48.05,0,0,0,128,80Zm0,80a32,32,0,1,1,32-32A32,32,0,0,1,128,160Z"/></svg>"#;
const ICON_EYE_SLASH: &str = r#"<svg width="1em" height="1em" viewBox="0 0 256 256" fill="currentColor" aria-hidden="true"><path d="M53.92,34.62A8,8,0,1,0,42.08,45.38L61.32,66.55C25,88.84,9.38,123.2,8.69,124.76a8,8,0,0,0,0,6.5c.35.79,8.82,19.57,27.65,38.4C61.43,194.74,93.12,208,128,208a127.11,127.11,0,0,0,52.07-10.83l22,24.21a8,8,0,1,0,11.84-10.76Zm47.33,75.84,41.67,45.85a32,32,0,0,1-41.67-45.85ZM128,192c-30.78,0-57.67-11.19-79.93-33.25A133.16,133.16,0,0,1,25,128c4.69-8.79,19.66-33.39,47.35-49.38l18,19.75a48,48,0,0,0,63.66,70l14.73,16.2A112,112,0,0,1,128,192Zm6-95.43a8,8,0,0,1,3-15.72,48.16,48.16,0,0,1,38.77,42.64,8,8,0,0,1-7.22,8.71,6.39,6.39,0,0,1-.75,0,8,8,0,0,1-8-7.26A32.09,32.09,0,0,0,134,96.57Zm113.28,34.69c-.42.94-10.55,23.37-33.36,43.8a8,8,0,1,1-10.67-11.92A132.77,132.77,0,0,0,231.05,128a133.15,133.15,0,0,0-23.12-30.77C185.67,75.19,158.78,64,128,64a118.37,118.37,0,0,0-19.36,1.57A8,8,0,1,1,106,49.79,134,134,0,0,1,128,48c34.88,0,66.57,13.26,91.66,38.35,18.83,18.83,27.3,37.62,27.65,38.41A8,8,0,0,1,247.31,131.26Z"/></svg>"#;
const ICON_X: &str = r#"<svg width="1em" height="1em" viewBox="0 0 256 256" fill="currentColor" aria-hidden="true"><path d="M205.66,194.34a8,8,0,0,1-11.32,11.32L128,139.31,61.66,205.66a8,8,0,0,1-11.32-11.32L116.69,128,50.34,61.66A8,8,0,0,1,61.66,50.34L128,116.69l66.34-66.35a8,8,0,0,1,11.32,11.32L139.31,128Z"/></svg>"#;
const ARROW_SVG: &str = r#"<svg class="h-4" style="width:100%;max-width:65px" viewBox="0 0 100 16" preserveAspectRatio="none"><line x1="2" y1="8" x2="90" y2="8" stroke="currentColor" stroke-width="1.5"/><polygon points="88,4 98,8 88,12" fill="currentColor"/></svg>"#;

fn get_str(obj: &JsValue, key: &str) -> String {
    Reflect::get(obj, &key.into())
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_default()
}

fn get_bool(obj: &JsValue, key: &str, default: bool) -> bool {
    Reflect::get(obj, &key.into())
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(default)
}

struct RowNodes {
    row: Element,
    indicator_slot: Element,
    label_slot: Element,
    export_slot: Element,
    export_menu: Option<ExportMenuControl>,
    vis_btn: HtmlButtonElement,
    _listeners: Vec<Listener>,
}

impl RowNodes {
    fn new(
        doc: &Document,
        id: &str,
        on_select: Function,
        on_hover: Function,
        on_leave: Function,
        on_toggle_vis: Function,
        on_delete: Function,
    ) -> Result<Self, JsValue> {
        let row = doc.create_element("div")?;
        row.set_attribute("data-testid", &format!("canvas-item-row-{id}"))?;

        let indicator_slot = doc.create_element("div")?;
        indicator_slot.set_attribute("style", "display:contents;")?;
        row.append_child(&indicator_slot)?;

        let label_slot = doc.create_element("div")?;
        label_slot.set_class_name("flex-1 min-w-0 overflow-hidden");
        row.append_child(&label_slot)?;

        let export_slot = doc.create_element("div")?;
        export_slot.set_attribute("style", "display:contents;")?;
        row.append_child(&export_slot)?;

        let vis_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
        vis_btn.set_type("button");
        vis_btn.set_attribute("data-testid", &format!("visibility-item-{id}"))?;
        row.append_child(&vis_btn)?;

        let del_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
        del_btn.set_type("button");
        del_btn.set_class_name("w-4 h-4 flex items-center justify-center rounded bg-transparent hover:bg-error/20 text-error opacity-70 hover:opacity-100 cursor-pointer");
        del_btn.set_attribute("title", "Delete item")?;
        del_btn.set_attribute("data-testid", &format!("delete-item-{id}"))?;
        del_btn.set_inner_html(ICON_X);
        row.append_child(&del_btn)?;

        let mut listeners = Vec::new();
        {
            let row_id = id.to_owned();
            listeners.push(Listener::attach(row.as_ref(), "click", move |e: Event| {
                e.stop_propagation();
                on_select.call2(&JsValue::UNDEFINED, &row_id.as_str().into(), &e)?;
                Ok(())
            })?);
        }
        {
            let row_id = id.to_owned();
            listeners.push(Listener::attach(
                row.as_ref(),
                "mouseenter",
                move |_: Event| {
                    on_hover.call1(&JsValue::UNDEFINED, &row_id.as_str().into())?;
                    Ok(())
                },
            )?);
        }
        {
            let leave = on_leave.clone();
            listeners.push(Listener::attach(
                row.as_ref(),
                "mouseleave",
                move |_: Event| {
                    leave.call0(&JsValue::UNDEFINED)?;
                    Ok(())
                },
            )?);
        }
        {
            let row_id = id.to_owned();
            listeners.push(Listener::attach(
                vis_btn.as_ref(),
                "click",
                move |e: Event| {
                    e.stop_propagation();
                    on_toggle_vis.call1(&JsValue::UNDEFINED, &row_id.as_str().into())?;
                    Ok(())
                },
            )?);
        }
        {
            let row_id = id.to_owned();
            listeners.push(Listener::attach(
                del_btn.as_ref(),
                "click",
                move |e: Event| {
                    e.stop_propagation();
                    let _ = on_leave.call0(&JsValue::UNDEFINED);
                    on_delete.call1(&JsValue::UNDEFINED, &row_id.as_str().into())?;
                    Ok(())
                },
            )?);
        }

        Ok(Self {
            row,
            indicator_slot,
            label_slot,
            export_slot,
            export_menu: None,
            vis_btn,
            _listeners: listeners,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn update(
        &mut self,
        doc: &Document,
        id: &str,
        item_type: &str,
        label: &str,
        role: &str,
        visible: bool,
        render_as_text: bool,
        has_smiles: bool,
        selected: bool,
        hovered: bool,
        on_export: &Function,
    ) -> Result<(), JsValue> {
        self.row.set_class_name(if selected {
            "h-7 px-2 flex items-center gap-2 border-b border-frame cursor-pointer bg-surface relative !bg-primary/20 hover:!bg-primary/25"
        } else {
            "h-7 px-2 flex items-center gap-2 border-b border-frame cursor-pointer bg-surface relative hover:bg-muted/40"
        });
        self.row
            .set_attribute("data-visible", if visible { "true" } else { "false" })?;
        let _ = self
            .label_slot
            .set_attribute("style", if visible { "" } else { "opacity: 0.55;" });

        // Indicator
        if render_as_text {
            self.indicator_slot.set_inner_html(&format!(
                r#"<div class="w-3 h-3 flex items-center justify-center flex-shrink-0 text-muted-foreground" title="Text-only compound (not on canvas)">{ICON_TEXT_T}</div>"#
            ));
        } else {
            let bg = if selected {
                "var(--accent-underglow)"
            } else if hovered {
                "var(--foreground-muted)"
            } else {
                "transparent"
            };
            let shadow = if hovered && !selected {
                "0 0 6px var(--foreground-muted)"
            } else {
                "none"
            };
            self.indicator_slot.set_inner_html(&format!(
                r#"<div class="w-3 h-3 rounded-full border flex-shrink-0 transition-all duration-150" style="border-color: var(--foreground-muted); background-color: {bg}; box-shadow: {shadow};"></div>"#
            ));
        }

        // Label, rect badge, or arrow SVG
        if item_type == "arrow" {
            self.label_slot.set_inner_html(ARROW_SVG);
        } else if item_type == "rect" {
            self.label_slot.set_inner_html("");
            let wrap = doc.create_element("span")?;
            wrap.set_class_name(
                "inline-flex items-center gap-1.5 text-xs font-medium whitespace-nowrap truncate text-left text-foreground max-w-full",
            );
            wrap.set_attribute("title", label)?;
            let icon = doc.create_element("span")?;
            icon.set_class_name("inline-flex items-center flex-shrink-0 text-accent");
            icon.set_inner_html(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="10" viewBox="0 0 14 10" aria-hidden="true"><rect x="1" y="1" width="12" height="8" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.3" stroke-dasharray="3 2"/></svg>"#,
            );
            let txt = doc.create_element("span")?;
            txt.set_class_name("truncate");
            txt.set_text_content(Some(label));
            wrap.append_child(&icon)?;
            wrap.append_child(&txt)?;
            self.label_slot.append_child(&wrap)?;
        } else {
            self.label_slot.set_inner_html("");
            let span = doc.create_element("span")?;
            span.set_class_name(
                "text-xs font-medium block whitespace-nowrap truncate text-left text-foreground",
            );
            span.set_attribute("title", label)?;
            let display = match role {
                "starting" => "S.M.".to_owned(),
                "product" => "Product".to_owned(),
                _ => label.to_owned(),
            };
            span.set_text_content(Some(&display));
            self.label_slot.append_child(&span)?;
        }

        // Inline Rust ExportMenuControl for molecules with SMILES
        let show_export = item_type == "molecule" && has_smiles;
        if show_export && self.export_menu.is_none() {
            let row_id = id.to_owned();
            let cb = on_export.clone();
            let bridge = Closure::wrap(Box::new(move |fmt: JsValue, act: JsValue| {
                let _ = cb.call3(&JsValue::UNDEFINED, &row_id.as_str().into(), &fmt, &act);
            }) as Box<dyn FnMut(JsValue, JsValue)>);
            let fn_ref: &Function = bridge.as_ref().unchecked_ref();
            let menu = ExportMenuControl::new(&self.export_slot, 16, true, true, fn_ref.clone())?;
            bridge.forget();
            self.export_menu = Some(menu);
        } else if !show_export && self.export_menu.is_some() {
            self.export_menu.take();
        }

        // Visibility toggle (molecules, arrows, texts, and visual rectangles)
        let show_vis = (item_type == "molecule" && !render_as_text)
            || matches!(item_type, "arrow" | "text" | "rect");
        self.vis_btn.set_hidden(!show_vis);
        if show_vis {
            self.vis_btn.set_class_name(if visible {
                "w-4 h-4 flex items-center justify-center rounded bg-transparent transition-all cursor-pointer hover:bg-muted/30 text-muted-foreground opacity-70 hover:opacity-100"
            } else {
                "w-4 h-4 flex items-center justify-center rounded bg-transparent transition-all cursor-pointer hover:bg-accent/20 text-accent opacity-70 hover:opacity-100"
            });
            self.vis_btn.set_attribute(
                "title",
                if visible {
                    "Hide from canvas"
                } else {
                    "Show on canvas"
                },
            )?;
            self.vis_btn
                .set_inner_html(if visible { ICON_EYE } else { ICON_EYE_SLASH });
        }

        Ok(())
    }
}

#[wasm_bindgen]
pub struct ProjectTableList {
    container: Element,
    list: Element,
    empty: Element,
    rows: HashMap<String, RowNodes>,
    on_select: Function,
    on_hover: Function,
    on_leave: Function,
    on_toggle_vis: Function,
    on_delete: Function,
    on_export: Function,
    _listeners: Vec<Listener>,
}

#[wasm_bindgen]
impl ProjectTableList {
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(constructor)]
    pub fn new(
        mount: &Element,
        width: u32,
        on_select: Function,
        on_hover: Function,
        on_leave: Function,
        on_toggle_vis: Function,
        on_delete: Function,
        on_clear: Function,
        on_resize_start: Function,
        on_export: Function,
    ) -> Result<ProjectTableList, JsValue> {
        let doc = mount
            .owner_document()
            .ok_or_else(|| JsValue::from_str("ProjectTable host has no document"))?;

        let container = doc.create_element("div")?;
        container.set_class_name(
            "relative flex-1 bg-elevated flex flex-col focus:outline-none overflow-hidden",
        );
        container.set_attribute("style", &format!("width: {width}px;"))?;
        container.set_attribute("tabindex", "0")?;
        container.set_attribute("role", "table")?;
        container.set_attribute(
            "aria-label",
            "Canvas items. Press Delete to remove selected.",
        )?;
        container.set_attribute("data-testid", "project-table")?;
        container.set_attribute("data-tour", "reaction-table")?;

        let list = doc.create_element("div")?;
        list.set_class_name("flex-1 overflow-y-auto min-h-0");
        container.append_child(&list)?;

        let empty = doc.create_element("div")?;
        empty.set_class_name("h-7 px-2 flex items-center text-xs text-muted-foreground");
        empty.set_text_content(Some("No items"));
        list.append_child(&empty)?;

        let resizer = doc.create_element("div")?;
        resizer.set_class_name("absolute top-0 left-0 w-1 h-full cursor-col-resize hover:bg-primary active:bg-primary/70");
        resizer.set_attribute("data-testid", "project-table-resizer")?;
        container.append_child(&resizer)?;

        let mut listeners = Vec::new();
        {
            let list_el = list.clone();
            let cont_el = container.clone();
            listeners.push(Listener::attach(
                container.as_ref(),
                "click",
                move |e: Event| {
                    let target = e.target().and_then(|t| t.dyn_into::<Element>().ok());
                    if target.as_ref() == Some(&cont_el) || target.as_ref() == Some(&list_el) {
                        on_clear.call0(&JsValue::UNDEFINED)?;
                    }
                    Ok(())
                },
            )?);
        }
        {
            listeners.push(Listener::attach(
                resizer.as_ref(),
                "mousedown",
                move |e: Event| {
                    if let Some(me) = e.dyn_ref::<MouseEvent>() {
                        on_resize_start.call1(&JsValue::UNDEFINED, me)?;
                    }
                    Ok(())
                },
            )?);
        }

        mount.append_child(&container)?;
        Ok(Self {
            container,
            list,
            empty,
            rows: HashMap::new(),
            on_select,
            on_hover,
            on_leave,
            on_toggle_vis,
            on_delete,
            on_export,
            _listeners: listeners,
        })
    }

    pub fn set_width(&self, width: u32) {
        let _ = self
            .container
            .set_attribute("style", &format!("width: {width}px;"));
    }

    pub fn update(
        &mut self,
        items: Array,
        selected_ids: Array,
        hovered_id: Option<String>,
    ) -> Result<(), JsValue> {
        let doc = self
            .container
            .owner_document()
            .ok_or_else(|| JsValue::from_str("Detached ProjectTable"))?;

        let selected: HashSet<String> = selected_ids.iter().filter_map(|v| v.as_string()).collect();

        if items.length() == 0 {
            for (_, r) in self.rows.drain() {
                r.row.remove();
            }
            if self.empty.parent_node().is_none() {
                self.list.append_child(&self.empty)?;
            }
            return Ok(());
        }
        if self.empty.parent_node().is_some() {
            self.empty.remove();
        }

        let mut ordered = Vec::with_capacity(items.length() as usize);
        for item in items.iter() {
            let id = get_str(&item, "id");
            if id.is_empty() {
                continue;
            }
            let item_type = get_str(&item, "type");
            let label = get_str(&item, "label");
            let role = get_str(&item, "role");
            let visible = get_bool(&item, "visible", true);
            let render_as_text = get_bool(&item, "renderAsText", false);
            let has_smiles = !get_str(&item, "smiles").is_empty();

            if !self.rows.contains_key(&id) {
                let row = RowNodes::new(
                    &doc,
                    &id,
                    self.on_select.clone(),
                    self.on_hover.clone(),
                    self.on_leave.clone(),
                    self.on_toggle_vis.clone(),
                    self.on_delete.clone(),
                )?;
                self.rows.insert(id.clone(), row);
            }
            let is_sel = selected.contains(&id);
            let is_hov = hovered_id.as_deref() == Some(id.as_str());
            self.rows.get_mut(&id).unwrap().update(
                &doc,
                &id,
                &item_type,
                &label,
                &role,
                visible,
                render_as_text,
                has_smiles,
                is_sel,
                is_hov,
                &self.on_export,
            )?;
            ordered.push(id);
        }

        let alive: HashSet<&str> = ordered.iter().map(String::as_str).collect();
        self.rows.retain(|id, r| {
            if alive.contains(id.as_str()) {
                true
            } else {
                r.row.remove();
                false
            }
        });

        let mut prev_el: Option<Element> = None;
        for id in &ordered {
            let el = &self.rows[id].row;
            if el.parent_element().as_ref() != Some(&self.list)
                || el.previous_element_sibling().as_ref() != prev_el.as_ref()
            {
                let next_ref = match prev_el.as_ref() {
                    Some(p) => p.next_element_sibling(),
                    None => self.list.first_element_child(),
                };
                if next_ref.as_ref() != Some(el) {
                    self.list
                        .insert_before(el, next_ref.as_ref().map(|n| n.as_ref()))?;
                }
            }
            prev_el = Some(el.clone());
        }
        Ok(())
    }
}

impl Drop for ProjectTableList {
    fn drop(&mut self) {
        self.rows.clear();
        self.container.remove();
    }
}
