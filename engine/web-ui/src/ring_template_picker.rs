//! Native Rust modal dialog for selecting complex ring templates by category.
//! Owns the backdrop, modal shell, segmented category filter, 6-column template
//! grid, Escape/backdrop dismissal, and preview rendering (SVG, PNG, or fallback).
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use js_sys::{Array, Function};
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{Document, Element, Event, HtmlButtonElement, KeyboardEvent};

use crate::dom_listener::Listener;

const CATEGORIES: &[(&str, &str)] = &[
    ("all", "All"),
    ("aromatic", "Aromatic"),
    ("heterocycle", "Hetero"),
    ("fused", "Fused"),
    ("bridged", "Bridged"),
    ("spiro", "Spiro"),
    ("cage", "Cage"),
    ("macrocycle", "Macro"),
    ("steroid", "Natural"),
];

const PLACEHOLDER_SVG: &str = r#"<svg width="32" height="32" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5"><circle cx="12" cy="12" r="3"/><circle cx="12" cy="4" r="2"/><circle cx="12" cy="20" r="2"/><circle cx="4" cy="12" r="2"/><circle cx="20" cy="12" r="2"/><line x1="12" y1="7" x2="12" y2="9"/><line x1="12" y1="15" x2="12" y2="17"/><line x1="7" y1="12" x2="9" y2="12"/><line x1="15" y1="12" x2="17" y2="12"/></svg>"#;

struct TemplateEntry {
    name: String,
    category: String,
}

struct PickerState {
    doc: Document,
    backdrop: Element,
    modal: Element,
    error_box: Element,
    grid: Element,
    category_buttons: Vec<(&'static str, HtmlButtonElement)>,
    templates: Vec<TemplateEntry>,
    svgs: HashMap<String, String>,
    pngs: HashMap<String, String>,
    selected_category: String,
    converting: bool,
    generating: bool,
    on_select: Function,
    grid_listeners: Vec<Listener>,
}

impl PickerState {
    fn sync_category_styles(&self) {
        let last = self.category_buttons.len().saturating_sub(1);
        for (i, (value, btn)) in self.category_buttons.iter().enumerate() {
            let active = *value == self.selected_category;
            let border = if i < last {
                " border-r border-frame"
            } else {
                ""
            };
            btn.set_class_name(&format!(
                "flex-1 min-h-[36px] px-3 text-sm font-semibold font-sans transition-all duration-200 focus:outline-none focus:ring-2 focus:ring-accent/50 focus:z-10 {}{}",
                if active {
                    "bg-accent-muted text-accent-on-soft cursor-default"
                } else {
                    "bg-surface hover:bg-[var(--hover)] active:bg-[var(--active)] text-foreground cursor-pointer"
                },
                border
            ));
            let _ = btn.set_attribute("aria-pressed", if active { "true" } else { "false" });
        }
    }

    fn render_grid(&mut self) -> Result<(), JsValue> {
        self.grid_listeners.clear();
        self.grid.set_inner_html("");
        for tpl in &self.templates {
            if self.selected_category != "all" && tpl.category != self.selected_category {
                continue;
            }
            let btn: HtmlButtonElement = self.doc.create_element("button")?.dyn_into()?;
            btn.set_type("button");
            btn.set_disabled(self.converting);
            btn.set_class_name(
                "flex flex-col items-center rounded-[3px] overflow-hidden bg-surface border border-frame-border hover:bg-[var(--hover)] active:bg-[var(--active)] cursor-pointer transition-all duration-150 disabled:opacity-50 disabled:cursor-wait",
            );
            btn.set_attribute("title", &tpl.name)?;
            btn.set_attribute("data-template-name", &tpl.name)?;

            let box_el = self.doc.create_element("div")?;
            box_el.set_class_name(
                "w-full aspect-square flex items-center justify-center text-foreground",
            );
            if let Some(svg) = self.svgs.get(&tpl.name) {
                let wrap = self.doc.create_element("div")?;
                wrap.set_class_name("w-full h-full flex items-center justify-center");
                wrap.set_inner_html(svg);
                box_el.append_child(&wrap)?;
            } else if let Some(png) = self.pngs.get(&tpl.name) {
                let img = self.doc.create_element("img")?;
                img.set_attribute("src", png)?;
                img.set_attribute("alt", &tpl.name)?;
                img.set_class_name("w-full h-full object-contain");
                img.set_attribute("style", "image-rendering: crisp-edges;")?;
                box_el.append_child(&img)?;
            } else {
                let ph = self.doc.create_element("div")?;
                ph.set_class_name(if self.generating {
                    "w-full h-full flex items-center justify-center text-foreground-muted animate-pulse"
                } else {
                    "w-full h-full flex items-center justify-center text-foreground-muted"
                });
                ph.set_inner_html(PLACEHOLDER_SVG);
                box_el.append_child(&ph)?;
            }
            btn.append_child(&box_el)?;

            let label = self.doc.create_element("span")?;
            label.set_class_name(
                "text-[10px] text-foreground-muted font-medium text-center leading-tight py-1 px-1 truncate w-full",
            );
            label.set_text_content(Some(&tpl.name));
            btn.append_child(&label)?;

            let name = tpl.name.clone();
            let cb = self.on_select.clone();
            self.grid_listeners
                .push(Listener::attach(btn.as_ref(), "click", move |_: Event| {
                    cb.call1(&JsValue::UNDEFINED, &name.as_str().into())?;
                    Ok(())
                })?);
            self.grid.append_child(&btn)?;
        }
        Ok(())
    }
}

#[wasm_bindgen]
pub struct RingTemplatePickerDialog {
    state: Rc<RefCell<PickerState>>,
    _listeners: Vec<Listener>,
}

#[wasm_bindgen]
impl RingTemplatePickerDialog {
    #[wasm_bindgen(constructor)]
    pub fn new(
        names: Array,
        categories: Array,
        on_select: Function,
        on_close: Function,
    ) -> Result<RingTemplatePickerDialog, JsValue> {
        if names.length() != categories.length() {
            return Err(JsValue::from_str(
                "Mismatched ring template names and categories",
            ));
        }
        let window = web_sys::window().ok_or_else(|| JsValue::from_str("Missing window"))?;
        let doc = window
            .document()
            .ok_or_else(|| JsValue::from_str("Missing document"))?;
        let body = doc
            .body()
            .ok_or_else(|| JsValue::from_str("Missing document body"))?;

        let mut templates = Vec::with_capacity(names.length() as usize);
        for i in 0..names.length() {
            let name = names.get(i).as_string().unwrap_or_default();
            let category = categories.get(i).as_string().unwrap_or_default();
            if !name.is_empty() {
                templates.push(TemplateEntry { name, category });
            }
        }

        let backdrop = doc.create_element("div")?;
        backdrop.set_class_name("fixed inset-0 z-[75] bg-black/50");
        backdrop.set_attribute("style", "position: fixed; inset: 0; z-index: 75;")?;
        backdrop.set_attribute("data-testid", "ring-template-backdrop")?;

        let modal = doc.create_element("div")?;
        modal.set_class_name(
            "fixed z-[80] p-4 bg-elevated border border-frame-border rounded-lg shadow-xl top-1/2 left-1/2 max-h-[80vh] overflow-hidden flex flex-col max-w-[750px]",
        );
        modal.set_attribute(
            "style",
            "position: fixed; z-index: 80; top: 50%; left: 50%; transform: translate(-50%, -50%); width: min(750px, calc(100vw - 24px));",
        )?;
        modal.set_attribute("role", "dialog")?;
        modal.set_attribute("aria-label", "Ring Templates")?;
        modal.set_attribute("data-testid", "ring-template-dialog")?;

        // Header
        let header = doc.create_element("div")?;
        header.set_class_name("flex items-center justify-between mb-3");
        let title = doc.create_element("h2")?;
        title.set_class_name("text-foreground text-sm font-semibold");
        title.set_text_content(Some("Ring Templates"));
        header.append_child(&title)?;
        let close_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
        close_btn.set_type("button");
        close_btn.set_class_name(
            "text-foreground-muted hover:text-foreground text-lg leading-none px-1 cursor-pointer",
        );
        close_btn.set_attribute("aria-label", "Close Ring Templates")?;
        close_btn.set_text_content(Some("×"));
        header.append_child(&close_btn)?;
        modal.append_child(&header)?;

        // Error banner
        let error_box = doc.create_element("div")?;
        error_box.set_class_name(
            "mb-3 p-2 bg-red-500/20 border border-red-500/30 rounded text-xs text-red-400",
        );
        error_box.set_attribute("role", "alert")?;
        error_box.set_attribute("style", "display: none;")?;
        modal.append_child(&error_box)?;

        // Category filter bar
        let cat_bar = doc.create_element("div")?;
        cat_bar.set_class_name("flex flex-shrink-0 rounded-[3px] shadow-sm overflow-x-auto mb-3");
        cat_bar.set_attribute("style", "border: 1px solid var(--frame-border);")?;
        let mut category_buttons = Vec::with_capacity(CATEGORIES.len());
        for &(val, label) in CATEGORIES {
            let btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
            btn.set_type("button");
            btn.set_text_content(Some(label));
            btn.set_attribute("data-category", val)?;
            cat_bar.append_child(&btn)?;
            category_buttons.push((val, btn));
        }
        modal.append_child(&cat_bar)?;

        // Grid container
        let scroll = doc.create_element("div")?;
        scroll.set_class_name("overflow-y-auto flex-1 pr-1");
        let grid = doc.create_element("div")?;
        grid.set_class_name("grid grid-cols-6 gap-2");
        grid.set_attribute("data-testid", "ring-template-grid")?;
        scroll.append_child(&grid)?;
        modal.append_child(&scroll)?;

        body.append_child(&backdrop)?;
        body.append_child(&modal)?;

        let state = Rc::new(RefCell::new(PickerState {
            doc: doc.clone(),
            backdrop: backdrop.clone(),
            modal,
            error_box,
            grid,
            category_buttons,
            templates,
            svgs: HashMap::new(),
            pngs: HashMap::new(),
            selected_category: "all".to_owned(),
            converting: false,
            generating: false,
            on_select,
            grid_listeners: Vec::new(),
        }));

        let mut listeners = Vec::new();
        {
            let close_bg = on_close.clone();
            listeners.push(Listener::attach(
                backdrop.as_ref(),
                "click",
                move |_: Event| {
                    close_bg.call0(&JsValue::UNDEFINED)?;
                    Ok(())
                },
            )?);
        }
        {
            let close_x = on_close.clone();
            listeners.push(Listener::attach(
                close_btn.as_ref(),
                "click",
                move |_: Event| {
                    close_x.call0(&JsValue::UNDEFINED)?;
                    Ok(())
                },
            )?);
        }
        {
            let close_esc = on_close;
            listeners.push(Listener::capture(
                doc.as_ref(),
                "keydown",
                move |e: Event| {
                    if let Some(ke) = e.dyn_ref::<KeyboardEvent>() {
                        if ke.key() == "Escape" {
                            ke.prevent_default();
                            ke.stop_propagation();
                            close_esc.call0(&JsValue::UNDEFINED)?;
                        }
                    }
                    Ok(())
                },
            )?);
        }

        {
            let buttons: Vec<(&'static str, HtmlButtonElement)> = state
                .borrow()
                .category_buttons
                .iter()
                .map(|(v, b)| (*v, b.clone()))
                .collect();
            for (val, btn) in buttons {
                let rc = Rc::clone(&state);
                listeners.push(Listener::attach(btn.as_ref(), "click", move |_: Event| {
                    let mut st = rc.borrow_mut();
                    st.selected_category = val.to_owned();
                    st.sync_category_styles();
                    st.render_grid()
                })?);
            }
        }

        {
            let mut st = state.borrow_mut();
            st.sync_category_styles();
            st.render_grid()?;
        }

        Ok(Self {
            state,
            _listeners: listeners,
        })
    }

    pub fn update_previews(
        &self,
        svg_names: Array,
        svg_values: Array,
        png_names: Array,
        png_values: Array,
        generating: bool,
    ) -> Result<(), JsValue> {
        let mut st = self.state.borrow_mut();
        st.svgs.clear();
        for i in 0..svg_names.length().min(svg_values.length()) {
            if let (Some(k), Some(v)) =
                (svg_names.get(i).as_string(), svg_values.get(i).as_string())
            {
                st.svgs.insert(k, v);
            }
        }
        st.pngs.clear();
        for i in 0..png_names.length().min(png_values.length()) {
            if let (Some(k), Some(v)) =
                (png_names.get(i).as_string(), png_values.get(i).as_string())
            {
                st.pngs.insert(k, v);
            }
        }
        st.generating = generating;
        st.render_grid()
    }

    pub fn set_state(&self, converting: bool, error: Option<String>) -> Result<(), JsValue> {
        let mut st = self.state.borrow_mut();
        let changed = st.converting != converting;
        st.converting = converting;
        if let Some(msg) = error.filter(|m| !m.is_empty()) {
            st.error_box.set_text_content(Some(&msg));
            let _ = st.error_box.set_attribute("style", "");
        } else {
            st.error_box.set_text_content(None);
            let _ = st.error_box.set_attribute("style", "display: none;");
        }
        if changed {
            st.render_grid()?;
        }
        Ok(())
    }
}

impl Drop for RingTemplatePickerDialog {
    fn drop(&mut self) {
        let mut st = self.state.borrow_mut();
        st.grid_listeners.clear();
        st.backdrop.remove();
        st.modal.remove();
    }
}
