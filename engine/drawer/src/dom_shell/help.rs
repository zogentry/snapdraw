use super::helpers::help_category_icon;
use super::{DomActions, DomShell};
use crate::help_tour::{search_help_categories, HelpCategory, HelpItem};
use snapdraw_ui_primitives::ui::components::{
    button_classes, ButtonIntent, ButtonSize, ButtonVariant, POPOVER_SURFACE_CLASS,
    TOUR_SPOTLIGHT_RING_CLASS, TOUR_TOOLTIP_CLASS,
};
use snapdraw_ui_primitives::ui::icons::{
    render_svg_class, ICON_CARET_DOWN, ICON_CARET_LEFT, ICON_CARET_RIGHT, ICON_MAGNIFYING_GLASS,
    ICON_PLAY, ICON_QUESTION, ICON_X,
};
use snapdraw_web_ui::dom_listener::Listener;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Document, Element, Event, HtmlButtonElement, HtmlElement, HtmlInputElement, Window};

pub(super) struct HelpDom {
    pub help_backdrop: HtmlElement,
    pub help_modal: HtmlElement,
    pub help_close_btn: HtmlButtonElement,
    pub help_search_input: HtmlInputElement,
    pub help_search_clear: HtmlButtonElement,
    pub help_categories_list: Element,
    pub help_no_results: HtmlElement,
    pub help_no_results_text: Element,
    pub help_no_results_clear: HtmlButtonElement,
    pub help_start_tour_btn: HtmlButtonElement,
    pub expanded_help_cats: Rc<RefCell<HashSet<String>>>,
}

pub(super) struct TourDom {
    pub tour_overlay: HtmlElement,
    pub tour_cutout: Element,
    pub tour_spotlight_ring: HtmlElement,
    pub tour_tooltip: HtmlElement,
    pub tour_step_counter: Element,
    pub tour_step_title: Element,
    pub tour_step_body: Element,
    pub tour_prev_btn: HtmlButtonElement,
    pub tour_next_btn: HtmlButtonElement,
    pub tour_skip_btn: HtmlButtonElement,
}

pub(super) fn build_help_modal(doc: &Document, portal_body: &Element) -> Result<HelpDom, JsValue> {
    let help_backdrop: HtmlElement = doc.create_element("div")?.dyn_into()?;
    help_backdrop.set_class_name("fixed inset-0 z-[99]");
    help_backdrop.set_attribute("style", "display: none;")?;
    portal_body.append_child(&help_backdrop)?;

    let help_modal: HtmlElement = doc.create_element("div")?.dyn_into()?;
    help_modal.set_attribute("data-testid", "drawer-help-modal")?;
    help_modal.set_attribute("role", "dialog")?;
    help_modal.set_attribute("aria-label", "SnapDraw Help")?;
    help_modal.set_class_name(POPOVER_SURFACE_CLASS);
    help_modal.set_attribute(
        "style",
        "display: none; top: 0px; left: 0px; border-color: var(--frame-border);",
    )?;
    let help_arrow = doc.create_element("div")?;
    help_arrow.set_class_name("absolute w-0 h-0 border-8 border-transparent top-[-16px] left-1/2 -translate-x-1/2 border-b-background-primary border-t-0");
    help_modal.append_child(&help_arrow)?;

    let help_card = doc.create_element("div")?;
    help_card.set_class_name(
        "w-[400px] max-w-[calc(100vw-16px)] max-h-[80vh] flex flex-col bg-elevated rounded-lg shadow-md overflow-hidden",
    );

    let (help_hdr, help_close_btn) = build_help_header(doc)?;
    help_card.append_child(&help_hdr)?;

    let (help_search_row, help_search_input, help_search_clear) = build_help_search_row(doc)?;
    help_card.append_child(&help_search_row)?;

    let help_scroll = doc.create_element("div")?;
    help_scroll.set_class_name("flex-1 overflow-y-auto p-4");
    let help_categories_list = doc.create_element("div")?;
    help_categories_list.set_attribute("data-testid", "help-categories-list")?;
    let help_no_results: HtmlElement = doc.create_element("div")?.dyn_into()?;
    help_no_results.set_attribute("data-testid", "help-no-results")?;
    help_no_results.set_class_name("text-center py-8");
    help_no_results.set_attribute("style", "display: none;")?;
    let help_no_results_text = doc.create_element("p")?;
    help_no_results_text.set_class_name("text-muted text-sm");
    help_no_results_text.set_text_content(Some("No results found for \"\""));
    let help_no_results_clear: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    help_no_results_clear.set_type("button");
    help_no_results_clear.set_class_name("mt-2 text-sm text-primary hover:underline");
    help_no_results_clear.set_text_content(Some("Clear search"));
    help_no_results.append_child(&help_no_results_text)?;
    help_no_results.append_child(&help_no_results_clear)?;
    help_scroll.append_child(&help_categories_list)?;
    help_scroll.append_child(&help_no_results)?;
    help_card.append_child(&help_scroll)?;

    let (help_footer, help_start_tour_btn) = build_help_footer(doc)?;
    help_card.append_child(&help_footer)?;

    help_modal.append_child(&help_card)?;
    portal_body.append_child(&help_modal)?;
    let expanded_help_cats = Rc::new(RefCell::new(HashSet::from(
        ["structure-drawing".to_owned()],
    )));

    Ok(HelpDom {
        help_backdrop,
        help_modal,
        help_close_btn,
        help_search_input,
        help_search_clear,
        help_categories_list,
        help_no_results,
        help_no_results_text,
        help_no_results_clear,
        help_start_tour_btn,
        expanded_help_cats,
    })
}

fn build_help_header(doc: &Document) -> Result<(Element, HtmlButtonElement), JsValue> {
    let help_hdr = doc.create_element("div")?;
    help_hdr.set_class_name("flex items-center justify-between px-4 py-3 border-b border-default");
    let help_hdr_left = doc.create_element("div")?;
    help_hdr_left.set_class_name("flex items-center gap-2");
    help_hdr_left.set_inner_html(&render_svg_class(ICON_QUESTION, "h-5 w-5 text-primary"));
    let help_title = doc.create_element("h2")?;
    help_title.set_class_name("font-semibold");
    help_title.set_text_content(Some("SnapDraw Help"));
    help_hdr_left.append_child(&help_title)?;
    let help_close_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    help_close_btn.set_type("button");
    help_close_btn.set_attribute("data-testid", "drawer-help-close-btn")?;
    help_close_btn.set_attribute("aria-label", "Close help")?;
    help_close_btn.set_class_name("p-1 hover:bg-frame-border rounded transition-colors");
    help_close_btn.set_inner_html(&render_svg_class(ICON_X, "h-4 w-4 text-muted"));
    help_hdr.append_child(&help_hdr_left)?;
    help_hdr.append_child(&help_close_btn)?;
    Ok((help_hdr, help_close_btn))
}

fn build_help_search_row(
    doc: &Document,
) -> Result<(Element, HtmlInputElement, HtmlButtonElement), JsValue> {
    let help_search_row = doc.create_element("div")?;
    help_search_row.set_class_name("px-4 py-3 border-b border-default");
    let help_search_rel = doc.create_element("div")?;
    help_search_rel.set_class_name("relative");
    help_search_rel.set_inner_html(&render_svg_class(
        ICON_MAGNIFYING_GLASS,
        "absolute left-3 top-1/2 -translate-y-1/2 h-4 w-4 text-muted pointer-events-none",
    ));
    let help_search_input: HtmlInputElement = doc.create_element("input")?.dyn_into()?;
    help_search_input.set_type("text");
    help_search_input.set_placeholder("Search help topics...");
    help_search_input.set_attribute("data-testid", "help-search-input")?;
    help_search_input.set_attribute("aria-label", "Search help topics")?;
    help_search_input.set_class_name("focus-custom w-full h-9 pl-9 pr-9 text-sm bg-header border border-default rounded-md focus:border-[var(--accent-primary)] transition-colors placeholder:text-muted");
    let help_search_clear: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    help_search_clear.set_type("button");
    help_search_clear.set_attribute("data-testid", "help-search-clear")?;
    help_search_clear.set_attribute("aria-label", "Clear search")?;
    help_search_clear.set_class_name("absolute right-2 top-1/2 -translate-y-1/2 p-1 hover:bg-frame-border rounded transition-colors");
    help_search_clear.set_attribute("style", "display: none;")?;
    help_search_clear.set_inner_html(&render_svg_class(ICON_X, "h-3.5 w-3.5 text-muted"));
    help_search_rel.append_child(&help_search_input)?;
    help_search_rel.append_child(&help_search_clear)?;
    help_search_row.append_child(&help_search_rel)?;
    Ok((help_search_row, help_search_input, help_search_clear))
}

fn build_help_footer(doc: &Document) -> Result<(Element, HtmlButtonElement), JsValue> {
    let help_footer = doc.create_element("div")?;
    help_footer.set_class_name("px-4 py-3 border-t border-default");
    let help_footer_row = doc.create_element("div")?;
    help_footer_row.set_class_name("flex items-center justify-between");
    let help_start_tour_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    help_start_tour_btn.set_type("button");
    help_start_tour_btn.set_attribute("data-testid", "help-start-tour-btn")?;
    help_start_tour_btn.set_class_name("flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium text-primary bg-primary/10 hover:bg-primary/20 rounded-md transition-colors");
    help_start_tour_btn.set_inner_html(&render_svg_class(ICON_PLAY, "h-3.5 w-3.5"));
    let help_tour_lbl = doc.create_element("span")?;
    help_tour_lbl.set_text_content(Some("Restart Tour"));
    help_start_tour_btn.append_child(&help_tour_lbl)?;
    let help_support_p = doc.create_element("p")?;
    help_support_p.set_class_name("text-xs text-muted");
    let help_support_a = doc.create_element("a")?;
    help_support_a.set_attribute("href", "https://github.com/zogentry/snapdraw/issues")?;
    help_support_a.set_attribute("target", "_blank")?;
    help_support_a.set_attribute("rel", "noopener noreferrer")?;
    help_support_a.set_class_name("text-primary hover:underline");
    help_support_a.set_text_content(Some("Report an issue on GitHub"));
    help_support_p.append_child(&help_support_a)?;
    help_footer_row.append_child(&help_start_tour_btn)?;
    help_footer_row.append_child(&help_support_p)?;
    help_footer.append_child(&help_footer_row)?;
    Ok((help_footer, help_start_tour_btn))
}

pub(super) fn build_tour_overlay(
    doc: &Document,
    portal_body: &Element,
) -> Result<TourDom, JsValue> {
    let tour_overlay: HtmlElement = doc.create_element("div")?.dyn_into()?;
    tour_overlay.set_attribute("data-testid", "tour-overlay")?;
    tour_overlay.set_attribute("role", "dialog")?;
    tour_overlay.set_attribute("aria-label", "SnapDraw Guided Tour")?;
    tour_overlay.set_class_name("fixed inset-0 z-[9999]");
    tour_overlay.set_attribute("style", "display: none; pointer-events: none;")?;

    const SVG_NS: &str = "http://www.w3.org/2000/svg";
    let tour_svg = doc.create_element_ns(Some(SVG_NS), "svg")?;
    tour_svg.set_attribute("class", "absolute inset-0 w-full h-full")?;
    tour_svg.set_attribute("style", "pointer-events: auto;")?;
    let tour_defs = doc.create_element_ns(Some(SVG_NS), "defs")?;
    let tour_mask = doc.create_element_ns(Some(SVG_NS), "mask")?;
    tour_mask.set_id("tour-spotlight-mask");
    let mask_bg = doc.create_element_ns(Some(SVG_NS), "rect")?;
    for (k, v) in [
        ("x", "0"),
        ("y", "0"),
        ("width", "100%"),
        ("height", "100%"),
        ("fill", "white"),
    ] {
        mask_bg.set_attribute(k, v)?;
    }
    let tour_cutout = doc.create_element_ns(Some(SVG_NS), "rect")?;
    for (k, v) in [
        ("data-tour-cutout", "true"),
        ("x", "0"),
        ("y", "0"),
        ("width", "0"),
        ("height", "0"),
        ("rx", "8"),
        ("ry", "8"),
        ("fill", "black"),
    ] {
        tour_cutout.set_attribute(k, v)?;
    }
    tour_mask.append_child(&mask_bg)?;
    tour_mask.append_child(&tour_cutout)?;
    tour_defs.append_child(&tour_mask)?;
    tour_svg.append_child(&tour_defs)?;
    let tour_scrim = doc.create_element_ns(Some(SVG_NS), "rect")?;
    for (k, v) in [
        ("x", "0"),
        ("y", "0"),
        ("width", "100%"),
        ("height", "100%"),
        ("fill", "rgba(0, 0, 0, 0.75)"),
        ("mask", "url(#tour-spotlight-mask)"),
    ] {
        tour_scrim.set_attribute(k, v)?;
    }
    tour_svg.append_child(&tour_scrim)?;
    tour_overlay.append_child(&tour_svg)?;

    let tour_spotlight_ring: HtmlElement = doc.create_element("div")?.dyn_into()?;
    tour_spotlight_ring.set_attribute("data-testid", "tour-spotlight-ring")?;
    tour_spotlight_ring.set_class_name(TOUR_SPOTLIGHT_RING_CLASS);
    tour_spotlight_ring.set_attribute("style", "display: none; pointer-events: none;")?;
    tour_overlay.append_child(&tour_spotlight_ring)?;

    let tour_tooltip: HtmlElement = doc.create_element("div")?.dyn_into()?;
    tour_tooltip.set_attribute("data-testid", "tour-tooltip")?;
    tour_tooltip.set_class_name(TOUR_TOOLTIP_CLASS);
    tour_tooltip.set_attribute(
        "style",
        "display: none; left: 16px; top: 16px; width: 320px; pointer-events: auto; z-index: 10000;",
    )?;

    let tour_hdr = doc.create_element("div")?;
    tour_hdr
        .set_class_name("flex items-center justify-between px-4 py-3 border-b border-frame-border");
    let tour_step_title = doc.create_element("h3")?;
    tour_step_title.set_class_name("font-semibold text-sm");
    tour_step_title.set_attribute("data-testid", "tour-step-title")?;
    let tour_skip_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    tour_skip_btn.set_type("button");
    tour_skip_btn.set_attribute("data-testid", "tour-skip-btn")?;
    tour_skip_btn.set_attribute("aria-label", "Skip tour")?;
    tour_skip_btn.set_class_name("p-1 hover:bg-header rounded transition-colors");
    tour_skip_btn.set_inner_html(&render_svg_class(ICON_X, "h-4 w-4 text-muted"));
    tour_hdr.append_child(&tour_step_title)?;
    tour_hdr.append_child(&tour_skip_btn)?;

    let tour_step_body = doc.create_element("div")?;
    tour_step_body.set_class_name("px-4 py-3 text-sm");
    tour_step_body.set_attribute("data-testid", "tour-step-body")?;

    let tour_footer = doc.create_element("div")?;
    tour_footer.set_class_name("flex items-center justify-between px-4 py-3 border-t border-frame-border bg-header rounded-b-lg");
    let tour_step_counter = doc.create_element("span")?;
    tour_step_counter.set_class_name("text-xs text-muted");
    tour_step_counter.set_attribute("data-testid", "tour-step-counter")?;
    tour_step_counter.set_text_content(Some("1 of 11"));

    let tour_btns = doc.create_element("div")?;
    tour_btns.set_class_name("flex items-center gap-2");
    let tour_prev_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    tour_prev_btn.set_type("button");
    tour_prev_btn.set_attribute("data-testid", "tour-prev-btn")?;
    tour_prev_btn.set_class_name(&button_classes(
        ButtonVariant::Minimal,
        ButtonIntent::None,
        ButtonSize::Icon,
        false,
        false,
        "h-8 px-3 text-xs leading-[24px]",
    ));
    tour_prev_btn.set_inner_html(&format!(
        "{}Back",
        render_svg_class(ICON_CARET_LEFT, "h-4 w-4 mr-1")
    ));
    let tour_next_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    tour_next_btn.set_type("button");
    tour_next_btn.set_attribute("data-testid", "tour-next-btn")?;
    tour_next_btn.set_class_name(&button_classes(
        ButtonVariant::Filled,
        ButtonIntent::None,
        ButtonSize::Icon,
        false,
        false,
        "h-8 px-3 text-xs leading-[24px]",
    ));
    tour_next_btn.set_inner_html(&format!(
        "Next{}",
        render_svg_class(ICON_CARET_RIGHT, "h-4 w-4 ml-1")
    ));
    tour_btns.append_child(&tour_prev_btn)?;
    tour_btns.append_child(&tour_next_btn)?;
    tour_footer.append_child(&tour_step_counter)?;
    tour_footer.append_child(&tour_btns)?;

    tour_tooltip.append_child(&tour_hdr)?;
    tour_tooltip.append_child(&tour_step_body)?;
    tour_tooltip.append_child(&tour_footer)?;
    tour_overlay.append_child(&tour_tooltip)?;
    portal_body.append_child(&tour_overlay)?;

    Ok(TourDom {
        tour_overlay,
        tour_cutout,
        tour_spotlight_ring,
        tour_tooltip,
        tour_step_counter,
        tour_step_title,
        tour_step_body,
        tour_prev_btn,
        tour_next_btn,
        tour_skip_btn,
    })
}

pub(super) fn wire_help_and_tour_listeners(
    help: &HelpDom,
    tour: &TourDom,
    help_btn: &HtmlButtonElement,
    win: &Window,
    actions: &DomActions,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    for ev_name in ["click", "pointerdown"] {
        listeners.push(Listener::attach(
            help.help_modal.as_ref(),
            ev_name,
            |e: Event| {
                e.stop_propagation();
                Ok(())
            },
        )?);
    }
    listeners.push(Listener::attach(help_btn.as_ref(), "click", {
        let cb = Rc::clone(&actions.on_toggle_help);
        move |e: Event| {
            e.stop_propagation();
            cb(None);
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(help.help_backdrop.as_ref(), "click", {
        let cb = Rc::clone(&actions.on_toggle_help);
        move |e: Event| {
            e.stop_propagation();
            cb(Some(false));
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(help.help_close_btn.as_ref(), "click", {
        let cb = Rc::clone(&actions.on_toggle_help);
        move |_: Event| {
            cb(Some(false));
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(
        help.help_search_input.as_ref(),
        "input",
        {
            let inp = help.help_search_input.clone();
            let clear_btn = help.help_search_clear.clone();
            let cb = Rc::clone(&actions.on_help_search);
            move |_: Event| {
                let q = inp.value();
                let _ = clear_btn
                    .style()
                    .set_property("display", if q.is_empty() { "none" } else { "inline-flex" });
                cb(q);
                Ok(())
            }
        },
    )?);
    for cbtn in [
        help.help_search_clear.clone(),
        help.help_no_results_clear.clone(),
    ] {
        let inp = help.help_search_input.clone();
        let clear_btn = help.help_search_clear.clone();
        let cb = Rc::clone(&actions.on_help_search);
        listeners.push(Listener::attach(
            cbtn.as_ref(),
            "click",
            move |_: Event| {
                inp.set_value("");
                let _ = clear_btn.style().set_property("display", "none");
                cb(String::new());
                Ok(())
            },
        )?);
    }
    listeners.push(Listener::attach(&help.help_categories_list, "click", {
        let expanded_cats = Rc::clone(&help.expanded_help_cats);
        move |e: Event| {
            handle_help_list_click(&e, &expanded_cats);
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(
        help.help_start_tour_btn.as_ref(),
        "click",
        {
            let hcb = Rc::clone(&actions.on_toggle_help);
            let tcb = Rc::clone(&actions.on_tour_action);
            move |_: Event| {
                hcb(Some(false));
                tcb("start");
                Ok(())
            }
        },
    )?);
    listeners.push(Listener::attach(tour.tour_prev_btn.as_ref(), "click", {
        let tcb = Rc::clone(&actions.on_tour_action);
        move |_: Event| {
            tcb("prev");
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(tour.tour_next_btn.as_ref(), "click", {
        let tcb = Rc::clone(&actions.on_tour_action);
        let btn = tour.tour_next_btn.clone();
        let w = win.clone();
        move |_: Event| {
            if btn.text_content().as_deref().map(str::trim) == Some("Finish") {
                if let Ok(Some(ls)) = w.local_storage() {
                    let _ = ls.set_item("snapdraw-tour-completed", "true");
                }
            }
            tcb("next");
            Ok(())
        }
    })?);
    listeners.push(Listener::attach(tour.tour_skip_btn.as_ref(), "click", {
        let tcb = Rc::clone(&actions.on_tour_action);
        let w = win.clone();
        move |_: Event| {
            if let Ok(Some(ls)) = w.local_storage() {
                let _ = ls.set_item("snapdraw-tour-completed", "true");
            }
            tcb("skip");
            Ok(())
        }
    })?);
    Ok(())
}

fn handle_help_list_click(e: &Event, expanded_cats: &RefCell<HashSet<String>>) {
    let Some(target) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
        return;
    };
    if let Ok(Some(item_btn)) = target.closest("[data-help-item-toggle]") {
        toggle_help_item_card(&item_btn);
    } else if let Ok(Some(cat_btn)) = target.closest("[data-help-cat-toggle]") {
        toggle_help_category_section(&cat_btn, expanded_cats);
    }
}

fn toggle_help_item_card(item_btn: &Element) {
    let Some(card) = item_btn.closest("[data-help-item]").ok().flatten() else {
        return;
    };
    let next = item_btn.get_attribute("aria-expanded").as_deref() != Some("true");
    let _ = item_btn.set_attribute("aria-expanded", if next { "true" } else { "false" });
    if let Ok(Some(body)) = card.query_selector("[data-help-item-body]") {
        if let Ok(body_el) = body.dyn_into::<HtmlElement>() {
            let _ = body_el
                .style()
                .set_property("display", if next { "block" } else { "none" });
        }
    }
    if let Ok(Some(chev)) = item_btn.query_selector("[data-help-item-chevron]") {
        let cls = if next {
            "h-4 w-4 flex-shrink-0 text-muted transition-transform duration-200 rotate-180"
        } else {
            "h-4 w-4 flex-shrink-0 text-muted transition-transform duration-200"
        };
        let _ = chev.set_attribute("class", cls);
    }
}

fn toggle_help_category_section(cat_btn: &Element, expanded_cats: &RefCell<HashSet<String>>) {
    let Some(cat_id) = cat_btn.get_attribute("data-help-cat-toggle") else {
        return;
    };
    let Some(sec) = cat_btn.closest("[data-help-category]").ok().flatten() else {
        return;
    };
    let next = cat_btn.get_attribute("aria-expanded").as_deref() != Some("true");
    {
        let mut set = expanded_cats.borrow_mut();
        if next {
            set.insert(cat_id);
        } else {
            set.remove(&cat_id);
        }
    }
    let _ = cat_btn.set_attribute("aria-expanded", if next { "true" } else { "false" });
    if let Ok(Some(items)) = sec.query_selector("[data-help-cat-items]") {
        if let Ok(items_el) = items.dyn_into::<HtmlElement>() {
            let _ = items_el
                .style()
                .set_property("display", if next { "block" } else { "none" });
        }
    }
    if let Ok(Some(chev)) = cat_btn.query_selector("[data-help-cat-chevron]") {
        let cls = if next {
            "h-4 w-4 text-muted transition-transform duration-200 rotate-180"
        } else {
            "h-4 w-4 text-muted transition-transform duration-200"
        };
        let _ = chev.set_attribute("class", cls);
    }
}

impl DomShell {
    pub(super) fn render_help_categories(&self, query: &str) {
        self.help_categories_list.set_inner_html("");
        let searching = !query.trim().is_empty();
        let _ = self.help_search_clear.style().set_property(
            "display",
            if query.is_empty() {
                "none"
            } else {
                "inline-flex"
            },
        );
        let categories = search_help_categories(query);
        let empty = categories.is_empty();
        self.help_no_results_text
            .set_text_content(Some(&format!("No results found for \"{query}\"")));
        let _ = self
            .help_no_results
            .style()
            .set_property("display", if empty { "block" } else { "none" });
        let expanded_set = self.expanded_help_cats.borrow();
        for cat in categories {
            let expanded = searching || expanded_set.contains(&cat.id);
            if let Ok(sec) = build_help_category_section(&self.doc, &cat, expanded) {
                let _ = self.help_categories_list.append_child(&sec);
            }
        }
    }
}

fn build_help_category_section(
    doc: &Document,
    cat: &HelpCategory,
    expanded: bool,
) -> Result<Element, JsValue> {
    let sec = doc.create_element("div")?;
    sec.set_class_name("mb-2");
    let _ = sec.set_attribute("data-help-category", &cat.id);

    if let Ok(trig) = build_help_category_trigger(doc, cat, expanded) {
        let _ = sec.append_child(&trig);
    }

    if let Ok(content_wrap) = doc.create_element("div") {
        let _ = content_wrap.set_attribute("data-help-cat-items", "1");
        if !expanded {
            let _ = content_wrap.set_attribute("style", "display: none;");
        }
        if let Ok(list_wrap) = doc.create_element("div") {
            list_wrap.set_class_name("space-y-2 mt-2 pl-6");
            for item in &cat.items {
                if let Ok(card) = build_help_item_card(doc, item) {
                    let _ = list_wrap.append_child(&card);
                }
            }
            let _ = content_wrap.append_child(&list_wrap);
        }
        let _ = sec.append_child(&content_wrap);
    }
    Ok(sec)
}

fn build_help_category_trigger(
    doc: &Document,
    cat: &HelpCategory,
    expanded: bool,
) -> Result<Element, JsValue> {
    let trig = doc.create_element("button")?;
    let _ = trig.set_attribute("type", "button");
    trig.set_class_name("w-full");
    let _ = trig.set_attribute("data-help-cat-toggle", &cat.id);
    let _ = trig.set_attribute("aria-expanded", if expanded { "true" } else { "false" });

    let row = doc.create_element("div")?;
    row.set_class_name(
        "flex items-center justify-between p-2 hover:bg-header rounded-md transition-colors",
    );
    let left = doc.create_element("div")?;
    left.set_class_name("flex items-center gap-2");

    if let Ok(icon_wrap) = doc.create_element("span") {
        icon_wrap.set_class_name("contents");
        icon_wrap.set_inner_html(&render_svg_class(
            help_category_icon(&cat.icon),
            "h-4 w-4 text-muted",
        ));
        if let Some(svg) = icon_wrap.first_element_child() {
            let _ = left.append_child(&svg);
        }
    }
    if let Ok(title_el) = doc.create_element("span") {
        title_el.set_class_name("font-medium text-sm");
        title_el.set_text_content(Some(&cat.title));
        let _ = left.append_child(&title_el);
    }
    if let Ok(badge) = doc.create_element("span") {
        badge.set_class_name("text-xs text-muted bg-header px-1.5 py-0.5 rounded");
        badge.set_text_content(Some(&cat.items.len().to_string()));
        let _ = left.append_child(&badge);
    }
    let _ = row.append_child(&left);

    if let Ok(chev_wrap) = doc.create_element("span") {
        chev_wrap.set_inner_html(&render_svg_class(
            ICON_CARET_DOWN,
            if expanded {
                "h-4 w-4 text-muted transition-transform duration-200 rotate-180"
            } else {
                "h-4 w-4 text-muted transition-transform duration-200"
            },
        ));
        if let Some(svg) = chev_wrap.first_element_child() {
            let _ = svg.set_attribute("data-help-cat-chevron", "1");
            let _ = row.append_child(&svg);
        }
    }
    let _ = trig.append_child(&row);
    Ok(trig)
}

fn build_help_item_card(doc: &Document, item: &HelpItem) -> Result<Element, JsValue> {
    let card = doc.create_element("div")?;
    card.set_class_name("border border-default rounded-md overflow-hidden bg-surface");
    let _ = card.set_attribute("data-help-item", &item.id);

    let btn = doc.create_element("button")?;
    let _ = btn.set_attribute("type", "button");
    btn.set_class_name("w-full p-3 text-left hover:bg-header transition-colors focus:outline-none focus:ring-2 focus:ring-primary focus:ring-inset");
    let _ = btn.set_attribute("data-help-item-toggle", &item.id);
    let _ = btn.set_attribute("aria-expanded", "false");

    let top_row = doc.create_element("div")?;
    top_row.set_class_name("flex items-start justify-between gap-2");
    let text_col = doc.create_element("div")?;
    text_col.set_class_name("flex-1 min-w-0");
    if let Ok(t) = doc.create_element("div") {
        t.set_class_name("font-medium text-sm truncate");
        t.set_text_content(Some(&item.title));
        let _ = text_col.append_child(&t);
    }
    if let Ok(d) = doc.create_element("div") {
        d.set_class_name("text-xs text-muted mt-0.5 line-clamp-2");
        d.set_text_content(Some(&item.description));
        let _ = text_col.append_child(&d);
    }
    let _ = top_row.append_child(&text_col);
    if let Ok(chev_wrap) = doc.create_element("span") {
        chev_wrap.set_inner_html(&render_svg_class(
            ICON_CARET_DOWN,
            "h-4 w-4 flex-shrink-0 text-muted transition-transform duration-200",
        ));
        if let Some(svg) = chev_wrap.first_element_child() {
            let _ = svg.set_attribute("data-help-item-chevron", "1");
            let _ = top_row.append_child(&svg);
        }
    }
    let _ = btn.append_child(&top_row);
    let _ = card.append_child(&btn);

    if let Ok(body) = build_help_item_body(doc, &item.body_lines) {
        let _ = card.append_child(&body);
    }
    Ok(card)
}

fn build_help_item_body(doc: &Document, body_lines: &[String]) -> Result<Element, JsValue> {
    let body = doc.create_element("div")?;
    body.set_class_name("p-3 bg-elevated border-t border-default text-sm space-y-1");
    let _ = body.set_attribute("data-help-item-body", "1");
    let _ = body.set_attribute("style", "display: none;");
    for line in body_lines {
        if let Some(rest) = line.strip_prefix("• ") {
            if let Ok(b_row) = doc.create_element("div") {
                b_row.set_class_name("flex items-start gap-2");
                if let (Ok(dot), Ok(txt)) = (doc.create_element("span"), doc.create_element("span"))
                {
                    dot.set_class_name("text-muted");
                    dot.set_text_content(Some("•"));
                    txt.set_text_content(Some(rest));
                    let _ = b_row.append_child(&dot);
                    let _ = b_row.append_child(&txt);
                    let _ = body.append_child(&b_row);
                }
            }
        } else if let Ok(p) = doc.create_element("div") {
            p.set_text_content(Some(line));
            let _ = body.append_child(&p);
        }
    }
    Ok(body)
}
