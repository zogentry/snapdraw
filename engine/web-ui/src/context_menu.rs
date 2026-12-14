//! Native DOM shell for the drawer's transient atom, bond and canvas menus.
use crate::{dom_listener::Listener, element};
use js_sys::{Array, Function};
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{Document, Element, HtmlElement, KeyboardEvent};

type UiResult<T> = Result<T, JsValue>;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(typescript_type = "{x:number,y:number}")]
    pub type MenuPosition;
    #[wasm_bindgen(method, getter)]
    fn x(this: &MenuPosition) -> f64;
    #[wasm_bindgen(method, getter)]
    fn y(this: &MenuPosition) -> f64;
    #[wasm_bindgen(extends=Array,typescript_type = "ReadonlyArray<{key:string,label:string,icon?:string,vertexType?:string}>")]
    pub type MenuItems;
    #[wasm_bindgen(typescript_type = "{key:string,label:string,icon?:string,vertexType?:string}")]
    type Entry;
    #[wasm_bindgen(method, getter)]
    fn key(this: &Entry) -> String;
    #[wasm_bindgen(method, getter)]
    fn label(this: &Entry) -> String;
    #[wasm_bindgen(method, getter)]
    fn icon(this: &Entry) -> Option<String>;
    #[wasm_bindgen(method,getter,js_name=vertexType)]
    fn vertex_type(this: &Entry) -> Option<String>;
    #[wasm_bindgen(extends=Function,typescript_type = "(index?:number)=>void")]
    #[derive(Clone)]
    pub type MenuChoice;
}

#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ContextMenuKind {
    Atom,
    Bond,
    List,
}

struct Item {
    key: String,
    label: String,
    icon: String,
    kind: String,
    index: usize,
}

const TILE:&str="flex items-center justify-center w-8 h-8 rounded-sm transition-[background-color,box-shadow] duration-200 ease-in-out cursor-pointer hover:bg-[var(--hover)] active:bg-[var(--active)]";
const CHARGE:&str="text-foreground text-[16px] font-semibold hover:shadow-sm active:shadow-[inset_0_1px_1px_rgba(16,22,26,0.1)]";
const ATOM: &str = "text-foreground text-[14px] font-semibold font-mono focus:outline-none";
const BOND:&str="flex flex-col items-center justify-center gap-0.5 transition-[background-color,box-shadow] duration-200 ease-in-out text-foreground text-[10px] font-sans cursor-pointer rounded-sm hover:bg-[var(--hover)] hover:shadow-sm active:bg-[var(--active)] active:shadow-[inset_0_1px_1px_rgba(16,22,26,0.1)] px-1.5 py-1 min-w-[44px]";
const LIST:&str="flex items-center justify-between whitespace-nowrap transition-[background-color,box-shadow] duration-200 ease-in-out text-foreground text-[12px] font-sans cursor-pointer hover:bg-[var(--hover)] hover:shadow-sm active:bg-[var(--active)] active:shadow-[inset_0_1px_1px_rgba(16,22,26,0.1)] w-full px-3 py-1.5";

fn node(parent: &Element, tag: &str, class: &str, text: &str) -> UiResult<Element> {
    let doc = parent.owner_document().ok_or("No menu document")?;
    let el = element(&doc, parent, tag, text)?;
    el.set_class_name(class);
    Ok(el)
}
fn row(parent: &Element, class: &str) -> UiResult<Element> {
    node(parent, "div", class, "")
}
fn button(
    parent: &Element,
    item: &Item,
    class: &str,
    title: Option<String>,
    active: bool,
) -> UiResult<Element> {
    let b = node(parent, "button", class, "")?;
    b.set_attribute("type", "button")?;
    b.set_attribute("data-menu-action", &item.index.to_string())?;
    if let Some(title) = title {
        b.set_attribute("title", &title)?;
    }
    if active {
        b.class_list().add_1("bg-[var(--hover)]")?;
        b.set_attribute("style", "box-shadow: inset 0 0 0 1px #10b981")?;
    }
    Ok(b)
}
fn list_button(parent: &Element, item: &Item) -> UiResult<()> {
    let b = button(parent, item, LIST, None, false)?;
    node(&b, "span", "flex-1 text-left", &item.label)?;
    node(
        &b,
        "span",
        "ml-3 text-foreground-muted font-mono text-[11px]",
        &item.key,
    )?;
    Ok(())
}

const PLUS: &str = r#"<svg width="16" height="16" viewBox="0 0 16 16" stroke="currentColor" stroke-width="2" fill="none"><line x1="8" y1="3" x2="8" y2="13"/><line x1="3" y1="8" x2="13" y2="8"/></svg>"#;
const MINUS: &str = r#"<svg width="16" height="16" viewBox="0 0 16 16" stroke="currentColor" stroke-width="2" fill="none"><line x1="3" y1="8" x2="13" y2="8"/></svg>"#;
const PERIODIC: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" fill="currentColor" class="w-5 h-5"><path d="M216,48H40A16,16,0,0,0,24,64V192a16,16,0,0,0,16,16H216a16,16,0,0,0,16-16V64A16,16,0,0,0,216,48ZM104,144V112h48v32Zm48,16v32H104V160ZM40,112H88v32H40Zm64-16V64h48V96Zm64,16h48v32H168Zm48-16H168V64h48ZM88,64V96H40V64ZM40,160H88v32H40Zm176,32H168V160h48v32Z"/></svg>"#;

fn atom_menu(
    panel: &Element,
    items: &[Item],
    active: &str,
    atomic_number: u32,
) -> UiResult<HtmlElement> {
    let grid = row(panel, "px-1.5 py-1 min-w-[146px]")?;
    let charge = row(&grid, "flex gap-0.5 justify-center")?;
    for item in items
        .iter()
        .filter(|i| matches!(i.kind.as_str(), "charge-plus" | "charge-minus"))
    {
        let b = button(
            &charge,
            item,
            &format!("{TILE} {CHARGE}"),
            Some(format!("{} ({})", item.label, item.key)),
            false,
        )?;
        b.set_inner_html(if item.kind == "charge-plus" {
            PLUS
        } else {
            MINUS
        });
    }
    row(&grid, "h-px mx-1 my-1.5")?
        .set_attribute("style", "background-color:var(--frame-border)")?;
    let atoms: Vec<_> = items.iter().filter(|i| i.kind == "atom").collect();
    let first = row(&grid, "flex gap-0.5 justify-center")?;
    if let Some(item) = items.iter().find(|i| i.kind == "periodic-table") {
        let active = (1..=103).contains(&atomic_number) && !atoms.iter().any(|i| i.label == active);
        let b = button(
            &first,
            item,
            &format!("{TILE} text-foreground focus:outline-none"),
            Some(item.label.clone()),
            active,
        )?;
        b.set_inner_html(PERIODIC);
    }
    let rows = [
        first,
        row(&grid, "flex gap-0.5 justify-center mt-0.5")?,
        row(&grid, "flex gap-0.5 justify-center mt-0.5")?,
    ];
    for (i, item) in atoms.iter().take(11).enumerate() {
        let parent = &rows[if i < 3 {
            0
        } else if i < 7 {
            1
        } else {
            2
        }];
        let b = button(
            parent,
            item,
            &format!("{TILE} {ATOM}"),
            Some(item.label.clone()),
            item.label == active,
        )?;
        b.set_text_content(Some(&item.label));
    }
    let slot = row(&grid, "relative px-1")?.dyn_into::<HtmlElement>()?;
    let text_items: Vec<_> = items.iter().filter(|i| i.kind == "text").collect();
    if !text_items.is_empty() {
        row(&grid, "h-px mx-1 my-1")?
            .set_attribute("style", "background-color:var(--frame-border)")?;
        let actions_box = row(&grid, "flex flex-col")?;
        for item in text_items {
            list_button(&actions_box, item)?;
        }
    }
    Ok(slot)
}

fn bond_icon(name: &str) -> Option<&'static str> {
    match name {
        "single" => Some(r#"<line x1="4" y1="10" x2="28" y2="10" stroke-width="1.5"/>"#),
        "wedge-up" => Some(r#"<polygon points="4,10 28,6 28,14" fill="currentColor"/>"#),
        "dash-down" => Some(
            r#"<g stroke-width="1.5"><line x1="6" y1="9" x2="6" y2="11"/><line x1="10" y1="8.5" x2="10" y2="11.5"/><line x1="14" y1="8" x2="14" y2="12"/><line x1="18" y1="7.5" x2="18" y2="12.5"/><line x1="22" y1="7" x2="22" y2="13"/><line x1="26" y1="6" x2="26" y2="14"/></g>"#,
        ),
        "racemic" => Some(
            r#"<path d="M4,10 Q7,9 10,10 Q13,11 16,10 Q19,8.5 22,10 Q25,12 28,10" fill="none" stroke-width="1.5" stroke-linecap="round"/>"#,
        ),
        "double" => Some(
            r#"<g stroke-width="1.5"><line x1="4" y1="7" x2="28" y2="7"/><line x1="4" y1="13" x2="28" y2="13"/></g>"#,
        ),
        "double-left" => Some(
            r#"<g stroke-width="1.5"><line x1="4" y1="10" x2="28" y2="10"/><line x1="8" y1="6" x2="24" y2="6"/></g>"#,
        ),
        "double-right" => Some(
            r#"<g stroke-width="1.5"><line x1="4" y1="10" x2="28" y2="10"/><line x1="8" y1="14" x2="24" y2="14"/></g>"#,
        ),
        "double-either" => Some(
            r#"<g stroke-width="1.5"><line x1="4" y1="6" x2="28" y2="14"/><line x1="4" y1="14" x2="28" y2="6"/></g>"#,
        ),
        "triple" => Some(
            r#"<g stroke-width="1.5"><line x1="4" y1="5" x2="28" y2="5"/><line x1="4" y1="10" x2="28" y2="10"/><line x1="4" y1="15" x2="28" y2="15"/></g>"#,
        ),
        _ => None,
    }
}
fn bond_menu(panel: &Element, items: &[Item], active: &str) -> UiResult<()> {
    let group = row(panel, "px-1.5 py-1")?;
    let rows = [
        row(&group, "flex gap-0.5 mb-1")?,
        row(&group, "flex gap-0.5")?,
    ];
    for (i, item) in items.iter().take(9).enumerate() {
        let b = button(
            &rows[usize::from(i >= 4)],
            item,
            BOND,
            Some(format!("{} ({})", item.label, item.key)),
            item.icon == active,
        )?;
        if let Some(icon) = bond_icon(&item.icon) {
            b.set_inner_html(&format!(r#"<svg width="32" height="20" viewBox="0 0 32 20" class="text-foreground" stroke="currentColor" fill="none">{icon}</svg>"#));
        } else {
            node(&b, "span", "", &item.label)?;
        }
        node(&b, "span", "text-foreground-muted text-[9px]", &item.key)?;
    }
    Ok(())
}
#[wasm_bindgen]
pub struct DrawingContextMenu {
    root: Element,
    label: Option<HtmlElement>,
    _listeners: Vec<Listener>,
}
#[wasm_bindgen]
impl DrawingContextMenu {
    #[wasm_bindgen(constructor)]
    pub fn new(
        position: &MenuPosition,
        kind: ContextMenuKind,
        definitions: &MenuItems,
        active: &str,
        atomic_number: u32,
        choose: MenuChoice,
    ) -> UiResult<Self> {
        let win = web_sys::window().ok_or("No menu window")?;
        let doc = win.document().ok_or("No menu document")?;
        let root = doc.create_element("div")?;
        let backdrop = row(&root, "fixed inset-0 z-[60]")?;
        backdrop.set_attribute("data-testid", "context-menu-backdrop")?;
        let panel = row(
            &root,
            "fixed z-[70] py-1 bg-elevated rounded-[3px] shadow-lg",
        )?;
        panel.set_attribute("data-testid", "context-menu-panel")?;
        panel.set_attribute("role", "menu")?;
        let raw_x = if position.x().is_finite() {
            position.x()
        } else {
            16.0
        };
        let raw_y = if position.y().is_finite() {
            position.y()
        } else {
            16.0
        };
        panel.set_attribute(
            "style",
            &format!("left:{raw_x:.1}px;top:{raw_y:.1}px;border:1px solid var(--frame-border)"),
        )?;
        let array: &Array = definitions.as_ref();
        let items: Vec<_> = array
            .iter()
            .enumerate()
            .map(|(index, v)| {
                let i: Entry = v.unchecked_into();
                Item {
                    index,
                    key: i.key(),
                    label: i.label(),
                    kind: i.vertex_type().unwrap_or_default(),
                    icon: i.icon().unwrap_or_default(),
                }
            })
            .collect();
        let label = match kind {
            ContextMenuKind::Atom => Some(atom_menu(&panel, &items, active, atomic_number)?),
            ContextMenuKind::Bond => {
                bond_menu(&panel, &items, active)?;
                None
            }
            ContextMenuKind::List => {
                let list = row(&panel, "min-w-[10rem]")?;
                for item in &items {
                    list_button(&list, item)?;
                }
                None
            }
        };
        let listeners = bind(&doc, &backdrop, &panel, label.as_ref(), items, choose)?;
        doc.body().ok_or("No document body")?.append_child(&root)?;

        // Clamp panel inside viewport bounds so menus near right/bottom edges remain visible.
        let rect = panel.get_bounding_client_rect();
        let vw = win
            .inner_width()
            .ok()
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(1024.0);
        let vh = win
            .inner_height()
            .ok()
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(768.0);
        let max_left = (vw - rect.width() - 8.0).max(8.0);
        let max_top = (vh - rect.height() - 8.0).max(8.0);
        let clamped_x = raw_x.clamp(8.0, max_left);
        let clamped_y = raw_y.clamp(8.0, max_top);
        if (clamped_x - raw_x).abs() > 0.5 || (clamped_y - raw_y).abs() > 0.5 {
            panel.set_attribute(
                "style",
                &format!(
                    "left:{clamped_x:.1}px;top:{clamped_y:.1}px;border:1px solid var(--frame-border)"
                ),
            )?;
        }

        Ok(Self {
            root,
            label,
            _listeners: listeners,
        })
    }
    pub fn label_slot(&self) -> Option<HtmlElement> {
        self.label.clone()
    }
}
impl Drop for DrawingContextMenu {
    fn drop(&mut self) {
        self.root.remove();
    }
}

fn bind(
    doc: &Document,
    backdrop: &Element,
    panel: &Element,
    label: Option<&HtmlElement>,
    items: Vec<Item>,
    choose: MenuChoice,
) -> UiResult<Vec<Listener>> {
    let buttons = choose.clone();
    let click = Listener::attach(panel, "click", move |event| {
        event.stop_propagation();
        let Some(target) = event.target().and_then(|v| v.dyn_into::<Element>().ok()) else {
            return Ok(());
        };
        if let Some(index) = target
            .closest("[data-menu-action]")?
            .and_then(|b| b.get_attribute("data-menu-action"))
            .and_then(|s| s.parse::<u32>().ok())
        {
            buttons.call1(&JsValue::UNDEFINED, &index.into())?;
        }
        Ok(())
    })?;
    let panel_ctx = Listener::attach(panel, "contextmenu", |event| {
        event.prevent_default();
        event.stop_propagation();
        Ok(())
    })?;
    let mut listeners = vec![click, panel_ctx];
    for name in ["click", "contextmenu"] {
        let close = choose.clone();
        listeners.push(Listener::attach(backdrop, name, move |event| {
            event.prevent_default();
            if name == "click" {
                event.stop_propagation();
            }
            close.call0(&JsValue::UNDEFINED)?;
            Ok(())
        })?);
    }
    let label = label.cloned();
    let document = doc.clone();
    listeners.push(Listener::attach(doc, "keydown", move |event| {
        let event: KeyboardEvent = event.dyn_into()?;
        if label.as_ref().is_some_and(|slot| {
            document
                .active_element()
                .is_some_and(|focused| slot.contains(Some(&focused)))
        }) {
            return Ok(());
        }
        let key = event.key();
        if key == "Escape" {
            event.prevent_default();
            event.stop_propagation();
            choose.call0(&JsValue::UNDEFINED)?;
        } else if !event.ctrl_key() && !event.meta_key() && !event.alt_key() {
            if let Some(item) = items.iter().find(|i| {
                let expected = i.key.strip_prefix('⌘').unwrap_or(&i.key);
                if expected.is_empty() {
                    return false;
                }
                if expected.eq_ignore_ascii_case("Del") {
                    matches!(key.as_str(), "Delete" | "Backspace")
                } else {
                    expected.eq_ignore_ascii_case(&key)
                }
            }) {
                event.prevent_default();
                event.stop_propagation();
                choose.call1(&JsValue::UNDEFINED, &(item.index as u32).into())?;
            }
        }
        Ok(())
    })?);
    Ok(listeners)
}
