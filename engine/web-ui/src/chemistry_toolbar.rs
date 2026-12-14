//! The chemical toolbar uses native buttons. The host receives requests to edit,
//! open notebook dialogs or change the selection method.
use crate::dom_listener::Listener as DomListener;
use crate::drawing_tools::{DrawingTools, Tool};
use js_sys::{Array, Function};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{
    Document, Element, Event, HtmlButtonElement, HtmlElement, HtmlTemplateElement, KeyboardEvent,
    Node, ResizeObserver,
};

type UiResult<T> = Result<T, JsValue>;
const BUTTON: &str = "flex items-center justify-center rounded-sm w-8 h-8 transition-[background-color,box-shadow] duration-200 ease-in-out cursor-pointer hover:bg-[var(--hover)] active:bg-[var(--active)]";
const OVERFLOW_BUTTON: &str = "flex items-center justify-center rounded-sm w-8 h-8 shrink-0 ml-auto transition-[background-color,box-shadow] duration-200 ease-in-out cursor-pointer hover:bg-[var(--hover)] active:bg-[var(--active)]";
const DOTS_THREE_SVG: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 256 256\" fill=\"currentColor\" width=\"20\" height=\"20\" class=\"w-5 h-5\" aria-hidden=\"true\"><circle cx=\"60\" cy=\"128\" r=\"16\"/><circle cx=\"128\" cy=\"128\" r=\"16\"/><circle cx=\"196\" cy=\"128\" r=\"16\"/></svg>";

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(extends=Function,typescript_type="(tool: DrawingToolName) => void")]
    pub type ChooseTool;
    #[wasm_bindgen(extends=Function,typescript_type="(action: 'periodic-table' | 'ring-templates' | 'select-box' | 'select-lasso' | 'create-arrow' | 'create-visual-arrow' | 'create-visual-rect') => void")]
    pub type ToolbarAction;
    #[wasm_bindgen(extends=Function,typescript_type="(element: string, dark: boolean) => string")]
    pub type AtomColor;
}
fn find(parent: &Element, selector: &str) -> UiResult<Element> {
    parent
        .query_selector(selector)?
        .ok_or_else(|| format!("Missing toolbar control {selector}").into())
}

fn build_visual_shapes_menu(doc: &Document) -> UiResult<HtmlElement> {
    let menu: HtmlElement = doc.create_element("div")?.dyn_into()?;
    menu.set_attribute("role", "menu")?;
    menu.set_attribute("aria-label", "Visual Shapes")?;
    menu.set_attribute("data-testid", "visual-shapes-menu")?;
    menu.set_class_name(
        "absolute top-full left-0 mt-1 bg-elevated border border-frame rounded-md shadow-lg z-[60] py-1 min-w-[164px]",
    );
    menu.set_attribute(
        "style",
        "display: none; min-width: 164px; background-color: var(--elevated); border-color: var(--frame-border); color: var(--foreground, var(--text-primary));",
    )?;
    for (testid, action, label, icon_svg) in [
        (
            "shape-insert-arrow",
            "create-visual-arrow",
            "Reaction Arrow",
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><line x1="3" y1="12" x2="20" y2="12"/><polyline points="15 7 20 12 15 17"/></svg>"#,
        ),
        (
            "shape-insert-rect",
            "create-visual-rect",
            "Highlight Box",
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-dasharray="4 2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3.5" y="5.5" width="17" height="13" rx="2"/></svg>"#,
        ),
    ] {
        let item: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
        item.set_type("button");
        item.set_attribute("role", "menuitem")?;
        item.set_attribute("data-testid", testid)?;
        item.set_attribute("data-shape-action", action)?;
        item.set_class_name(
            "w-full px-3 py-1.5 text-left text-xs hover:bg-muted/50 flex items-center gap-2 cursor-pointer text-foreground",
        );
        let icon = doc.create_element("span")?;
        icon.set_class_name("inline-flex items-center flex-shrink-0 text-accent");
        icon.set_inner_html(icon_svg);
        let text = doc.create_element("span")?;
        text.set_text_content(Some(label));
        item.append_child(&icon)?;
        item.append_child(&text)?;
        menu.append_child(&item)?;
    }
    Ok(menu)
}

fn mark_with_base(button: &Element, base_cls: &str, active: bool) -> UiResult<()> {
    let pressed = if active { "true" } else { "false" };
    if button.get_attribute("aria-pressed").as_deref() != Some(pressed) {
        button.set_attribute("aria-pressed", pressed)?;
        if active {
            button.set_class_name(&format!("{base_cls} bg-[var(--hover)]"));
        } else {
            button.set_class_name(base_cls);
        }
        button.set_attribute(
            "style",
            if active {
                "box-shadow: inset 0 0 0 1px #10b981"
            } else {
                "box-shadow: none"
            },
        )?;
    }
    Ok(())
}
fn mark(button: &Element, active: bool) -> UiResult<()> {
    mark_with_base(button, BUTTON, active)
}
fn slot(row: &Element, node: &Element, visible: bool, before: &mut Option<Node>) -> UiResult<()> {
    if visible {
        if node.parent_node().is_none() {
            row.insert_before(node, before.as_ref())?;
        }
        *before = Some(node.clone().into());
    } else {
        node.remove();
    }
    Ok(())
}
fn dispatch_control_click(
    button: &Element,
    active: &Rc<RefCell<Option<Tool>>>,
    choose: &Function,
    action: &Function,
) {
    if let Some(tool) = button.get_attribute("data-tool") {
        let next = if active.borrow().as_ref().is_some_and(|v| v.name() == tool) {
            "single"
        } else {
            tool.as_str()
        };
        choose
            .call1(&JsValue::UNDEFINED, &next.into())
            .unwrap_throw();
    } else if let Some(id) = button.get_attribute("data-action") {
        let requested = match id.as_str() {
            "selection" if button.get_attribute("data-method").as_deref() == Some("lasso") => {
                "select-box"
            }
            "selection" => "select-lasso",
            "arrow" => "create-arrow",
            other => other,
        };
        action
            .call1(&JsValue::UNDEFINED, &requested.into())
            .unwrap_throw();
    }
}

struct OverflowState {
    doc: Document,
    strip: Element,
    items: Vec<Element>,
    overflow_btn: HtmlButtonElement,
    overflow_panel: HtmlElement,
    overflow_grid: HtmlElement,
    visible_count: usize,
    open: bool,
    dark: bool,
}

impl OverflowState {
    fn sync_theme_vars(&self) {
        let list = self.overflow_panel.class_list();
        if self.dark {
            let _ = list.add_1("dark");
        } else {
            let _ = list.remove_1("dark");
        }
        let st = self.overflow_panel.style();
        let _ = st.set_property("--positive", if self.dark { "#89b4fa" } else { "#0040ff" });
        let _ = st.set_property("--negative", if self.dark { "#f38ba8" } else { "#cc0000" });
        let _ = st.set_property(
            "--ionic-line",
            if self.dark { "#6c7086" } else { "#888888" },
        );
    }

    fn sync_overflow_highlight(&self) -> UiResult<()> {
        let any_active = self.items[self.visible_count..]
            .iter()
            .any(|b| b.get_attribute("aria-pressed").as_deref() == Some("true"));
        mark_with_base(self.overflow_btn.as_ref(), OVERFLOW_BUTTON, any_active)
    }

    fn close_menu(&mut self) {
        self.open = false;
        let _ = self.overflow_btn.set_attribute("aria-expanded", "false");
        self.overflow_panel.remove();
    }

    fn open_menu(&mut self) -> UiResult<()> {
        if self.visible_count >= self.items.len() {
            self.close_menu();
            return Ok(());
        }
        let Some(body) = self.doc.body() else {
            return Ok(());
        };
        self.sync_theme_vars();
        let hidden = self.items.len() - self.visible_count;
        let cols = hidden.clamp(1, 6);
        let rows = hidden.div_ceil(cols);
        let _ = self
            .overflow_grid
            .style()
            .set_property("grid-template-columns", &format!("repeat({cols}, 32px)"));
        if self.overflow_panel.parent_node().is_none() {
            body.append_child(&self.overflow_panel)?;
        }
        self.open = true;
        let _ = self.overflow_btn.set_attribute("aria-expanded", "true");

        let btn_rect = self.overflow_btn.get_bounding_client_rect();
        let panel_rect = self.overflow_panel.get_bounding_client_rect();
        let est_w = (cols as f64) * 32.0 + (cols.saturating_sub(1) as f64) * 4.0 + 14.0;
        let est_h = (rows as f64) * 32.0 + (rows.saturating_sub(1) as f64) * 4.0 + 14.0;
        let panel_w = panel_rect.width().max(est_w);
        let panel_h = panel_rect.height().max(est_h);
        let (vw, vh) = self
            .doc
            .default_view()
            .map(|w| {
                let vw = w
                    .inner_width()
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1440.0);
                let vh = w
                    .inner_height()
                    .ok()
                    .and_then(|v| v.as_f64())
                    .unwrap_or(900.0);
                (vw, vh)
            })
            .unwrap_or((1440.0, 900.0));
        let left = (btn_rect.right() - panel_w)
            .min((vw - panel_w - 8.0).max(8.0))
            .max(8.0);
        let top = if btn_rect.bottom() + 4.0 + panel_h <= vh - 8.0 {
            btn_rect.bottom() + 4.0
        } else {
            (btn_rect.top() - 4.0 - panel_h).max(8.0)
        };
        let st = self.overflow_panel.style();
        let _ = st.set_property("left", &format!("{left:.1}px"));
        let _ = st.set_property("top", &format!("{top:.1}px"));
        Ok(())
    }

    fn reflow(&mut self) -> UiResult<()> {
        let avail = self.strip.client_width() as f64;
        if avail <= 0.0 {
            return Ok(());
        }
        let n = self.items.len();
        let pad_x = 16.0;
        let gap = 4.0;
        let min_full_btn_w = 28.5;
        let full_fit_w = pad_x + (n as f64) * min_full_btn_w + (n.saturating_sub(1) as f64) * gap;
        let target_visible = if avail >= full_fit_w - 0.5 {
            n
        } else {
            (((avail - (pad_x + 32.0)) / (32.0 + gap)).floor() as isize)
                .clamp(0, (n.saturating_sub(1)) as isize) as usize
        };

        if target_visible != self.visible_count {
            self.visible_count = target_visible;
            if self.open {
                self.close_menu();
            }
            for item in &self.items[..target_visible] {
                self.strip.append_child(item)?;
            }
            if target_visible < n {
                for item in &self.items[target_visible..] {
                    self.overflow_grid.append_child(item)?;
                }
                let cols = (n - target_visible).clamp(1, 6);
                let _ = self
                    .overflow_grid
                    .style()
                    .set_property("grid-template-columns", &format!("repeat({cols}, 32px)"));
                self.strip.append_child(self.overflow_btn.as_ref())?;
            } else {
                self.overflow_btn.remove();
            }
        }
        self.sync_overflow_highlight()
    }
}

#[wasm_bindgen]
pub struct ChemistryToolbar {
    root: Element,
    row: Element,
    buttons: Vec<(String, Element)>,
    atoms: Vec<(String, Element)>,
    picker: Element,
    grid_icon: Element,
    selection: Element,
    box_icon: Element,
    lasso_icon: Element,
    arrow: Element,
    placeholder: Element,
    shapes_btn: HtmlButtonElement,
    shapes_menu: HtmlElement,
    overflow: Rc<RefCell<OverflowState>>,
    resize_observer: Option<ResizeObserver>,
    _resize_closure: Closure<dyn FnMut(Array)>,
    _listeners: Vec<DomListener>,
    act: Rc<RefCell<Option<Tool>>>,
    color: AtomColor,
    last_dark: Option<bool>,
}
#[wasm_bindgen]
impl ChemistryToolbar {
    #[wasm_bindgen(constructor)]
    pub fn new(
        root: &Element,
        tools: &DrawingTools,
        choose: ChooseTool,
        action: ToolbarAction,
        color: AtomColor,
    ) -> UiResult<Self> {
        let doc = root.owner_document().ok_or("Toolbar has no document")?;
        root.set_class_name("relative bg-elevated");
        root.set_inner_html(include_str!("chemistry_toolbar.html"));
        let strip = find(root, "[data-tool-strip]")?;
        let selection = find(root, "[data-action=selection]")?;
        let picker = find(root, "[data-action=periodic-table]")?;
        let arrow = find(root, "[data-action=arrow]")?;
        let placeholder = find(root, "[data-placeholder]")?;
        let tmpl: HtmlTemplateElement = find(root, "template[data-lasso]")?.dyn_into()?;
        let lasso_icon = tmpl
            .content()
            .first_element_child()
            .ok_or("Missing lasso icon")?;
        tmpl.remove();
        let mut buttons = Vec::new();
        let mut atoms = Vec::new();
        let controls = root.query_selector_all("button")?;
        for i in 0..controls.length() {
            let button: Element = controls
                .item(i)
                .ok_or("Missing toolbar button")?
                .dyn_into()?;
            button.set_class_name(BUTTON);
            button.set_attribute("style", "box-shadow: none")?;
            if let Some(tool) = button.get_attribute("data-tool") {
                if let Some(symbol) = tool.strip_prefix("atom-") {
                    atoms.push((symbol.to_owned(), find(&button, "span")?));
                }
                buttons.push((tool, button));
            }
        }
        let strip_list = strip.query_selector_all("button")?;
        let mut strip_items = Vec::with_capacity(strip_list.length() as usize);
        for i in 0..strip_list.length() {
            if let Some(node) = strip_list.item(i) {
                if let Ok(el) = node.dyn_into::<Element>() {
                    strip_items.push(el);
                }
            }
        }
        let overflow_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
        overflow_btn.set_type("button");
        overflow_btn.set_title("More tools");
        overflow_btn.set_attribute("aria-label", "More tools")?;
        overflow_btn.set_attribute("aria-haspopup", "menu")?;
        overflow_btn.set_attribute("aria-expanded", "false")?;
        overflow_btn.set_attribute("data-testid", "chemistry-toolbar-overflow-btn")?;
        overflow_btn.set_class_name(OVERFLOW_BUTTON);
        overflow_btn.set_attribute("style", "box-shadow: none")?;
        overflow_btn.set_inner_html(DOTS_THREE_SVG);

        let overflow_panel: HtmlElement = doc.create_element("div")?.dyn_into()?;
        overflow_panel.set_attribute("role", "menu")?;
        overflow_panel.set_attribute("aria-label", "More tools")?;
        overflow_panel.set_attribute("data-testid", "chemistry-toolbar-overflow-menu")?;
        overflow_panel.set_class_name("fixed z-[9999] bg-elevated rounded-md shadow-lg");
        overflow_panel.set_attribute(
            "style",
            "position:fixed;z-index:9999;padding:6px;border:1px solid var(--frame-border);background-color:var(--elevated);color:var(--foreground,var(--text-primary));",
        )?;
        let overflow_grid: HtmlElement = doc.create_element("div")?.dyn_into()?;
        overflow_grid.set_attribute(
            "style",
            "display:grid;grid-template-columns:repeat(6,32px);gap:4px;",
        )?;
        overflow_panel.append_child(&overflow_grid)?;

        let visible_count = strip_items.len();
        let overflow = Rc::new(RefCell::new(OverflowState {
            doc: doc.clone(),
            strip: strip.clone(),
            items: strip_items,
            overflow_btn: overflow_btn.clone(),
            overflow_panel: overflow_panel.clone(),
            overflow_grid,
            visible_count,
            open: false,
            dark: false,
        }));

        let mut listeners = Vec::new();
        {
            let active = tools.active.clone();
            let choose_c = choose.clone();
            let action_c = action.clone();
            listeners.push(DomListener::attach(
                root.as_ref(),
                "click",
                move |e: Event| {
                    let Some(target) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                        return Ok(());
                    };
                    let Some(button) = target.closest("button")? else {
                        return Ok(());
                    };
                    dispatch_control_click(&button, &active, &choose_c, &action_c);
                    Ok(())
                },
            )?);
        }
        {
            let ov = Rc::clone(&overflow);
            listeners.push(DomListener::attach(
                overflow_btn.as_ref(),
                "click",
                move |e: Event| {
                    e.stop_propagation();
                    let mut st = ov.borrow_mut();
                    if st.open {
                        st.close_menu();
                    } else {
                        let _ = st.open_menu();
                    }
                    Ok(())
                },
            )?);
        }
        {
            let ov = Rc::clone(&overflow);
            let active = tools.active.clone();
            let choose_c = choose.clone();
            let action_c = action.clone();
            listeners.push(DomListener::attach(
                overflow_panel.as_ref(),
                "click",
                move |e: Event| {
                    e.stop_propagation();
                    let Some(target) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                        return Ok(());
                    };
                    let Some(button) = target.closest("button")? else {
                        return Ok(());
                    };
                    ov.borrow_mut().close_menu();
                    dispatch_control_click(&button, &active, &choose_c, &action_c);
                    if e.dyn_ref::<web_sys::MouseEvent>()
                        .is_some_and(|me| me.detail() > 0)
                    {
                        if let Ok(hb) = button.dyn_into::<HtmlElement>() {
                            let _ = hb.blur();
                        }
                    }
                    Ok(())
                },
            )?);
        }
        {
            let ov = Rc::clone(&overflow);
            let obtn: Element = overflow_btn.clone().into();
            let opanel: Element = overflow_panel.clone().into();
            listeners.push(DomListener::capture(
                doc.as_ref(),
                "pointerdown",
                move |e: Event| {
                    let inside = e
                        .target()
                        .and_then(|t| t.dyn_into::<Node>().ok())
                        .is_some_and(|node| {
                            obtn.contains(Some(&node)) || opanel.contains(Some(&node))
                        });
                    if !inside {
                        let mut st = ov.borrow_mut();
                        if st.open {
                            st.close_menu();
                        }
                    }
                    Ok(())
                },
            )?);
        }
        let shapes_btn: HtmlButtonElement =
            find(&placeholder, "[data-visual-shapes-trigger]")?.dyn_into()?;
        let shapes_menu = build_visual_shapes_menu(&doc)?;
        placeholder.append_child(&shapes_menu)?;
        {
            let sm = shapes_menu.clone();
            let sb = shapes_btn.clone();
            listeners.push(DomListener::attach(
                shapes_btn.as_ref(),
                "click",
                move |e: Event| {
                    e.stop_propagation();
                    let is_open = sm.style().get_property_value("display").as_deref() != Ok("none");
                    let next = !is_open;
                    let _ = sm
                        .style()
                        .set_property("display", if next { "block" } else { "none" });
                    let _ = sb.set_attribute("aria-expanded", if next { "true" } else { "false" });
                    Ok(())
                },
            )?);
        }
        {
            let sm = shapes_menu.clone();
            let sb = shapes_btn.clone();
            let action_c = action.clone();
            listeners.push(DomListener::attach(
                shapes_menu.as_ref(),
                "click",
                move |e: Event| {
                    e.stop_propagation();
                    let Some(target) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                        return Ok(());
                    };
                    let Some(btn) = target.closest("[data-shape-action]")? else {
                        return Ok(());
                    };
                    let _ = sm.style().set_property("display", "none");
                    let _ = sb.set_attribute("aria-expanded", "false");
                    if let Some(act) = btn.get_attribute("data-shape-action") {
                        let _ = action_c.call1(&JsValue::UNDEFINED, &act.into());
                    }
                    Ok(())
                },
            )?);
        }
        {
            let sb_el: Element = shapes_btn.clone().into();
            let sm_el: Element = shapes_menu.clone().into();
            let sm = shapes_menu.clone();
            let sb = shapes_btn.clone();
            listeners.push(DomListener::capture(
                doc.as_ref(),
                "pointerdown",
                move |e: Event| {
                    let inside = e
                        .target()
                        .and_then(|t| t.dyn_into::<Node>().ok())
                        .is_some_and(|node| {
                            sb_el.contains(Some(&node)) || sm_el.contains(Some(&node))
                        });
                    if !inside && sm.style().get_property_value("display").as_deref() != Ok("none")
                    {
                        let _ = sm.style().set_property("display", "none");
                        let _ = sb.set_attribute("aria-expanded", "false");
                    }
                    Ok(())
                },
            )?);
        }
        {
            let ov = Rc::clone(&overflow);
            let sm = shapes_menu.clone();
            let sb = shapes_btn.clone();
            listeners.push(DomListener::capture(
                doc.as_ref(),
                "keydown",
                move |e: Event| {
                    if let Some(ke) = e.dyn_ref::<KeyboardEvent>() {
                        if ke.key() == "Escape" {
                            if sm.style().get_property_value("display").as_deref() != Ok("none") {
                                let _ = sm.style().set_property("display", "none");
                                let _ = sb.set_attribute("aria-expanded", "false");
                                ke.prevent_default();
                                ke.stop_propagation();
                                ke.stop_immediate_propagation();
                                return Ok(());
                            }
                            let mut st = ov.borrow_mut();
                            if st.open {
                                st.close_menu();
                                drop(st);
                                ke.prevent_default();
                                ke.stop_propagation();
                                ke.stop_immediate_propagation();
                            }
                        }
                    }
                    Ok(())
                },
            )?);
        }

        let resize_closure = Closure::wrap(Box::new({
            let ov = Rc::clone(&overflow);
            move |_entries: Array| {
                if let Ok(mut st) = ov.try_borrow_mut() {
                    let _ = st.reflow();
                }
            }
        }) as Box<dyn FnMut(Array)>);
        let observer = ResizeObserver::new(resize_closure.as_ref().unchecked_ref())?;
        observer.observe(&strip);

        overflow.borrow_mut().reflow()?;

        Ok(Self {
            root: root.clone(),
            row: find(root, "[data-canvas-tools]")?,
            grid_icon: find(&picker, "svg")?,
            box_icon: find(&selection, "svg")?,
            overflow,
            resize_observer: Some(observer),
            _resize_closure: resize_closure,
            _listeners: listeners,
            buttons,
            atoms,
            picker,
            arrow,
            selection,
            lasso_icon,
            placeholder,
            shapes_btn,
            shapes_menu,
            act: tools.active.clone(),
            color,
            last_dark: None,
        })
    }
    pub fn update(
        &mut self,
        dark: bool,
        lasso: bool,
        selectable: bool,
        show_arrow: bool,
        has_arrow: bool,
        show_placeholder: bool,
    ) -> UiResult<()> {
        let theme_changed = self.last_dark != Some(dark);
        if theme_changed {
            self.root.set_attribute(
                "style",
                if dark {
                    "--positive:#89b4fa;--negative:#f38ba8;--ionic-line:#6c7086"
                } else {
                    "--positive:#0040ff;--negative:#cc0000;--ionic-line:#888888"
                },
            )?;
            for (symbol, label) in &self.atoms {
                self.color_label(label, symbol, dark)?;
            }
            self.last_dark = Some(dark);
            let mut ov = self.overflow.borrow_mut();
            ov.dark = dark;
            ov.sync_theme_vars();
        }
        let mode = self.act.borrow().as_ref().map(Tool::name);
        for (name, button) in &self.buttons {
            mark(button, mode.as_ref() == Some(name))?;
        }
        let exotic = mode
            .as_deref()
            .and_then(|m| m.strip_prefix("atom-"))
            .filter(|symbol| !self.atoms.iter().any(|(s, _)| s == symbol));
        mark(&self.picker, exotic.is_some())?;
        if let Some(symbol) = exotic {
            let doc = self
                .root
                .owner_document()
                .ok_or("Missing toolbar document")?;
            let label = match self.picker.query_selector("span")? {
                Some(label) => label,
                None => {
                    let label = doc.create_element("span")?;
                    self.picker.replace_children_with_node_1(&label);
                    label
                }
            };
            if label.text_content().as_deref() != Some(symbol) || theme_changed {
                label.set_class_name(if symbol.len() > 1 {
                    "text-[13px] font-mono font-semibold"
                } else {
                    "text-[15px] font-mono font-semibold"
                });
                label.set_text_content(Some(symbol));
                self.color_label(&label, symbol, dark)?;
            }
        } else if self.grid_icon.parent_node().is_none() {
            self.picker.replace_children_with_node_1(&self.grid_icon);
        }
        let icon = if lasso {
            &self.lasso_icon
        } else {
            &self.box_icon
        };
        if icon.parent_element().as_ref() != Some(&self.selection) {
            self.selection.replace_children_with_node_1(icon);
        }
        self.selection
            .set_attribute("data-method", if lasso { "lasso" } else { "box" })?;
        self.selection.set_attribute(
            "title",
            if lasso {
                "Lasso Select (click to switch to Box)"
            } else {
                "Box Select (click to switch to Lasso)"
            },
        )?;
        self.arrow.set_attribute(
            "title",
            if has_arrow {
                "Arrow already exists"
            } else {
                "Add Reaction Arrow"
            },
        )?;
        let arrow_button: &web_sys::HtmlButtonElement = self.arrow.unchecked_ref();
        arrow_button.set_disabled(has_arrow);
        find(&self.arrow, "span")?.set_class_name(if has_arrow { "opacity-40" } else { "" });
        if !show_placeholder {
            let _ = self.shapes_menu.style().set_property("display", "none");
            let _ = self.shapes_btn.set_attribute("aria-expanded", "false");
        }
        let mut before = None;
        slot(&self.row, &self.placeholder, show_placeholder, &mut before)?;
        slot(&self.row, &self.arrow, show_arrow, &mut before)?;
        slot(&self.row, &self.selection, selectable, &mut before)?;
        self.overflow.borrow_mut().reflow()?;
        Ok(())
    }
}
impl ChemistryToolbar {
    pub fn set_template_active(&self, active: bool) -> UiResult<()> {
        for btn in &self.overflow.borrow().items {
            if btn.get_attribute("data-action").as_deref() == Some("ring-templates") {
                mark(btn, active)?;
            }
        }
        self.overflow.borrow().sync_overflow_highlight()?;
        Ok(())
    }

    fn color_label(&self, label: &Element, symbol: &str, dark: bool) -> UiResult<()> {
        let css = self
            .color
            .call2(&JsValue::UNDEFINED, &symbol.into(), &dark.into())?
            .as_string()
            .ok_or("Invalid element color")?;
        label.set_attribute("style", &format!("color:{css}"))
    }
}
impl Drop for ChemistryToolbar {
    fn drop(&mut self) {
        if let Some(obs) = self.resize_observer.take() {
            obs.disconnect();
        }
        if let Ok(mut ov) = self.overflow.try_borrow_mut() {
            ov.close_menu();
        }
        self._listeners.clear();
        self.root.set_text_content(None);
    }
}
