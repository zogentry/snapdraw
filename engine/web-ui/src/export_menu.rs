//! Native Rust dropdown menu for exporting a molecule as SVG, PNG, MOL, SMILES, or CDXML.
//! Owns the trigger button, fixed-position popover, backdrop, Escape dismissal,
//! and 1.5s checkmark feedback state; the host supplies format export callbacks.
use std::cell::RefCell;
use std::rc::Rc;

use js_sys::Function;
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{Element, Event, HtmlButtonElement, KeyboardEvent};

use crate::dom_listener::Listener;

struct FormatSpec {
    id: &'static str,
    label: &'static str,
    ext: &'static str,
}

const FORMATS: &[FormatSpec] = &[
    FormatSpec {
        id: "svg",
        label: "SVG",
        ext: ".svg",
    },
    FormatSpec {
        id: "png",
        label: "PNG",
        ext: ".png",
    },
    FormatSpec {
        id: "mol",
        label: "MOL",
        ext: ".mol",
    },
    FormatSpec {
        id: "smiles",
        label: "SMILES",
        ext: ".smi",
    },
    FormatSpec {
        id: "cdxml",
        label: "CDXML",
        ext: ".cdxml",
    },
];

const ICON_EXPORT: &str = r#"<svg width="1em" height="1em" viewBox="0 0 256 256" fill="currentColor" aria-hidden="true"><path d="M216,112v96a16,16,0,0,1-16,16H56a16,16,0,0,1-16-16V112A16,16,0,0,1,56,96H80a8,8,0,0,1,0,16H56v96H200V112H176a8,8,0,0,1,0-16h24A16,16,0,0,1,216,112ZM93.66,69.66,120,43.31V136a8,8,0,0,0,16,0V43.31l26.34,26.35a8,8,0,0,0,11.32-11.32l-40-40a8,8,0,0,0-11.32,0l-40,40A8,8,0,0,0,93.66,69.66Z"/></svg>"#;
const ICON_COPY: &str = r#"<svg width="1em" height="1em" viewBox="0 0 256 256" fill="currentColor" aria-hidden="true"><path d="M216,32H88a8,8,0,0,0-8,8V80H40a8,8,0,0,0-8,8V216a8,8,0,0,0,8,8H168a8,8,0,0,0,8-8V176h40a8,8,0,0,0,8-8V40A8,8,0,0,0,216,32ZM160,208H48V96H160Zm48-48H176V88a8,8,0,0,0-8-8H96V48H208Z"/></svg>"#;
const ICON_SAVE: &str = r#"<svg width="1em" height="1em" viewBox="0 0 256 256" fill="currentColor" aria-hidden="true"><path d="M219.31,72,184,36.69A15.86,15.86,0,0,0,172.69,32H48A16,16,0,0,0,32,48V208a16,16,0,0,0,16,16H208a16,16,0,0,0,16-16V83.31A15.86,15.86,0,0,0,219.31,72ZM168,208H88V152h80Zm40,0H184V152a16,16,0,0,0-16-16H88a16,16,0,0,0-16,16v56H48V48H172.69L208,83.31ZM160,72a8,8,0,0,1-8,8H96a8,8,0,0,1,0-16h56A8,8,0,0,1,160,72Z"/></svg>"#;
const ICON_CHECK: &str = r#"<svg width="1em" height="1em" viewBox="0 0 256 256" fill="currentColor" class="animate-scale-in" aria-hidden="true"><path d="M229.66,77.66l-128,128a8,8,0,0,1-11.32,0l-56-56a8,8,0,0,1,11.32-11.32L96,188.69,218.34,66.34a8,8,0,0,1,11.32,11.32Z"/></svg>"#;

struct MenuState {
    root: Element,
    trigger: HtmlButtonElement,
    on_action: Function,
    can_cdxml: bool,
    open: bool,
    feedback: Option<(String, String)>,
    popover: Option<PopoverNodes>,
}

struct PopoverNodes {
    backdrop: Element,
    panel: Element,
    rows: Vec<RowButtons>,
    _listeners: Vec<Listener>,
}

struct RowButtons {
    id: &'static str,
    copy_btn: HtmlButtonElement,
    save_btn: HtmlButtonElement,
}

impl MenuState {
    fn close(&mut self) {
        self.open = false;
        if let Some(pop) = self.popover.take() {
            pop.backdrop.remove();
            pop.panel.remove();
        }
    }

    fn sync_feedback(&self) {
        let Some(pop) = &self.popover else { return };
        for row in &pop.rows {
            let disabled = row.id == "cdxml" && !self.can_cdxml;
            let copy_active = self
                .feedback
                .as_ref()
                .is_some_and(|(id, act)| id == row.id && act == "copy");
            let save_active = self
                .feedback
                .as_ref()
                .is_some_and(|(id, act)| id == row.id && act == "save");
            row.copy_btn
                .set_inner_html(if copy_active { ICON_CHECK } else { ICON_COPY });
            row.save_btn
                .set_inner_html(if save_active { ICON_CHECK } else { ICON_SAVE });
            row.copy_btn
                .set_class_name(button_class(disabled, copy_active));
            row.save_btn
                .set_class_name(button_class(disabled, save_active));
        }
    }

    fn open_menu(rc: &Rc<RefCell<Self>>) -> Result<(), JsValue> {
        let (doc, rect, can_cdxml) = {
            let mut st = rc.borrow_mut();
            st.close();
            let doc = st
                .trigger
                .owner_document()
                .ok_or_else(|| JsValue::from_str("Detached export menu"))?;
            let rect = st.trigger.get_bounding_client_rect();
            st.open = true;
            (doc, rect, st.can_cdxml)
        };

        let (win_w, win_h) = web_sys::window()
            .map(|w| {
                let ww = w
                    .inner_width()
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1024.0);
                let wh = w
                    .inner_height()
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(768.0);
                (ww, wh)
            })
            .unwrap_or((1024.0, 768.0));
        let menu_w = 158.0;
        let menu_h = (FORMATS.len() as f64) * 30.0 + 14.0;
        let left = (rect.right() - menu_w).clamp(8.0, (win_w - menu_w - 8.0).max(8.0));
        let top = if rect.bottom() + 4.0 + menu_h <= win_h - 8.0 {
            rect.bottom() + 4.0
        } else {
            (rect.top() - menu_h - 4.0).max(8.0)
        };

        let backdrop = doc.create_element("div")?;
        backdrop.set_class_name("fixed inset-0 z-[1000]");
        backdrop.set_attribute("style", "position: fixed; inset: 0; z-index: 1000;")?;

        let panel = doc.create_element("div")?;
        panel.set_class_name("fixed z-[1001] p-1 rounded-lg bg-elevated shadow-lg min-w-[152px]");
        panel.set_attribute("data-testid", "export-menu-dropdown")?;
        panel.set_attribute(
            "style",
            &format!(
                "position: fixed; z-index: 1001; border: 1px solid var(--frame-border); top: {top:.1}px; left: {left:.1}px; background-color: var(--elevated); color: var(--foreground, var(--text-primary));",
            ),
        )?;

        let mut listeners = Vec::new();
        {
            let rc_bg = Rc::clone(rc);
            listeners.push(Listener::attach(
                backdrop.as_ref(),
                "click",
                move |e: Event| {
                    e.stop_propagation();
                    rc_bg.borrow_mut().close();
                    Ok(())
                },
            )?);
        }
        {
            let rc_key = Rc::clone(rc);
            listeners.push(Listener::capture(
                doc.as_ref(),
                "keydown",
                move |e: Event| {
                    if let Some(ke) = e.dyn_ref::<KeyboardEvent>() {
                        if ke.key() == "Escape" {
                            ke.stop_propagation();
                            rc_key.borrow_mut().close();
                        }
                    }
                    Ok(())
                },
            )?);
        }

        let mut rows = Vec::with_capacity(FORMATS.len());
        for spec in FORMATS {
            let disabled = spec.id == "cdxml" && !can_cdxml;
            let row = doc.create_element("div")?;
            row.set_class_name(if disabled {
                "flex items-center gap-1 px-2 py-1 rounded opacity-50 cursor-not-allowed"
            } else {
                "flex items-center gap-1 px-2 py-1 rounded"
            });
            if disabled {
                row.set_attribute("title", "Not available")?;
            }

            let label = doc.create_element("span")?;
            label.set_class_name(if disabled {
                "text-xs flex-1 text-muted-foreground"
            } else {
                "text-xs flex-1 text-foreground"
            });
            label.set_text_content(Some(spec.label));
            row.append_child(&label)?;

            let copy_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
            copy_btn.set_type("button");
            copy_btn.set_disabled(disabled);
            copy_btn.set_attribute("data-testid", &format!("export-row-copy-{}", spec.id))?;
            copy_btn.set_class_name(button_class(disabled, false));
            copy_btn.set_attribute(
                "title",
                if disabled {
                    "Not available".to_string()
                } else {
                    format!("Copy {} to clipboard", spec.label)
                }
                .as_str(),
            )?;
            copy_btn.set_inner_html(ICON_COPY);
            row.append_child(&copy_btn)?;

            let save_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
            save_btn.set_type("button");
            save_btn.set_disabled(disabled);
            save_btn.set_attribute("data-testid", &format!("export-row-save-{}", spec.id))?;
            save_btn.set_class_name(button_class(disabled, false));
            save_btn.set_attribute(
                "title",
                if disabled {
                    "Not available".to_string()
                } else {
                    format!("Save as {}", spec.ext)
                }
                .as_str(),
            )?;
            save_btn.set_inner_html(ICON_SAVE);
            row.append_child(&save_btn)?;

            let id = spec.id;
            {
                let rc_act = Rc::clone(rc);
                listeners.push(Listener::attach(
                    copy_btn.as_ref(),
                    "click",
                    move |e: Event| {
                        e.stop_propagation();
                        let cb = {
                            let mut st = rc_act.borrow_mut();
                            st.feedback = Some((id.to_owned(), "copy".to_owned()));
                            st.sync_feedback();
                            st.on_action.clone()
                        };
                        schedule_clear_feedback(&rc_act);
                        cb.call2(&JsValue::UNDEFINED, &id.into(), &"copy".into())?;
                        Ok(())
                    },
                )?);
            }
            {
                let rc_act = Rc::clone(rc);
                listeners.push(Listener::attach(
                    save_btn.as_ref(),
                    "click",
                    move |e: Event| {
                        e.stop_propagation();
                        let cb = {
                            let mut st = rc_act.borrow_mut();
                            st.feedback = Some((id.to_owned(), "save".to_owned()));
                            st.sync_feedback();
                            st.on_action.clone()
                        };
                        schedule_clear_feedback(&rc_act);
                        cb.call2(&JsValue::UNDEFINED, &id.into(), &"save".into())?;
                        Ok(())
                    },
                )?);
            }

            panel.append_child(&row)?;
            rows.push(RowButtons {
                id: spec.id,
                copy_btn,
                save_btn,
            });
        }

        let mut st = rc.borrow_mut();
        if let Some(body) = doc.body() {
            body.append_child(&backdrop)?;
            body.append_child(&panel)?;
        } else {
            st.root.append_child(&backdrop)?;
            st.root.append_child(&panel)?;
        }
        st.popover = Some(PopoverNodes {
            backdrop,
            panel,
            rows,
            _listeners: listeners,
        });
        st.sync_feedback();
        Ok(())
    }
}

fn schedule_clear_feedback(rc: &Rc<RefCell<MenuState>>) {
    if let Some(win) = web_sys::window() {
        let rc_c = Rc::clone(rc);
        let cb = Closure::once(move || {
            let mut st = rc_c.borrow_mut();
            st.feedback = None;
            st.sync_feedback();
        });
        let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
            cb.as_ref().unchecked_ref(),
            1200,
        );
        cb.forget();
    }
}

fn button_class(disabled: bool, active: bool) -> &'static str {
    if disabled {
        "p-1 rounded transition-colors cursor-not-allowed"
    } else if active {
        "p-1 rounded transition-colors hover:bg-[var(--hover)] active:bg-[var(--active)] cursor-pointer text-success"
    } else {
        "p-1 rounded transition-colors hover:bg-[var(--hover)] active:bg-[var(--active)] cursor-pointer text-muted-foreground hover:text-foreground"
    }
}

#[wasm_bindgen]
pub struct ExportMenuControl {
    state: Rc<RefCell<MenuState>>,
    _trigger_listener: Listener,
}

#[wasm_bindgen]
impl ExportMenuControl {
    #[wasm_bindgen(constructor)]
    pub fn new(
        mount: &Element,
        size: u32,
        minimal: bool,
        can_cdxml: bool,
        on_action: Function,
    ) -> Result<ExportMenuControl, JsValue> {
        let doc = mount
            .owner_document()
            .ok_or_else(|| JsValue::from_str("Export menu host has no document"))?;
        let root = doc.create_element("div")?;
        root.set_class_name("relative");

        let trigger: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
        trigger.set_type("button");
        trigger.set_class_name(if minimal {
            "flex items-center justify-center rounded text-muted-foreground hover:text-foreground transition-colors cursor-pointer bg-transparent hover:bg-muted/30"
        } else {
            "flex items-center justify-center rounded text-muted-foreground hover:text-foreground transition-colors cursor-pointer bg-elevated hover:bg-muted/50 shadow-sm"
        });
        trigger.set_attribute(
            "style",
            &format!(
                "width: {size}px; height: {size}px; border: {};",
                if minimal {
                    "none"
                } else {
                    "1px solid var(--frame-border)"
                }
            ),
        )?;
        trigger.set_attribute("title", "Export molecule")?;
        trigger.set_inner_html(ICON_EXPORT);
        root.append_child(&trigger)?;
        mount.append_child(&root)?;

        let state = Rc::new(RefCell::new(MenuState {
            root,
            trigger: trigger.clone(),
            on_action,
            can_cdxml,
            open: false,
            feedback: None,
            popover: None,
        }));

        let rc_click = Rc::clone(&state);
        let trigger_listener = Listener::attach(trigger.as_ref(), "click", move |e: Event| {
            e.stop_propagation();
            let is_open = rc_click.borrow().open;
            if is_open {
                rc_click.borrow_mut().close();
            } else {
                MenuState::open_menu(&rc_click)?;
            }
            Ok(())
        })?;

        Ok(Self {
            state,
            _trigger_listener: trigger_listener,
        })
    }

    pub fn set_can_cdxml(&self, can_cdxml: bool) {
        let mut st = self.state.borrow_mut();
        st.can_cdxml = can_cdxml;
        st.sync_feedback();
    }

    pub fn set_feedback(&self, format_id: Option<String>, action: Option<String>) {
        let mut st = self.state.borrow_mut();
        st.feedback = format_id.zip(action);
        st.sync_feedback();
    }
}

impl Drop for ExportMenuControl {
    fn drop(&mut self) {
        let mut st = self.state.borrow_mut();
        st.close();
        st.root.remove();
    }
}
