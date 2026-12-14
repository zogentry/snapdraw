use super::shape_tuning::{
    append_divider, attach_number_input_commit, make_color_swatch, make_compact_btn,
    make_number_input, normalize_hex_color, sync_number_field,
};
use super::TextStyleCb;
use crate::session::{ShapeFieldValue, TextStylePatch, TextTuningState};
use snapdraw_web_ui::dom_listener::Listener;
use std::cell::Cell;
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    Document, Element, Event, HtmlButtonElement, HtmlElement, HtmlInputElement, HtmlOptionElement,
    HtmlSelectElement, KeyboardEvent,
};

const FONT_SANS: &str = "Inter, system-ui, sans-serif";
const FONT_MONO: &str = "ui-monospace, SFMono-Regular, Menlo, monospace";
const FONT_SERIF: &str = r#"Georgia, "Times New Roman", serif"#;

pub struct TextTuningBarDom {
    pub root: HtmlElement,
    pub color_input: HtmlInputElement,
    pub color_mixed_badge: HtmlElement,
    pub color_clear_btn: HtmlButtonElement,
    pub size_dec_btn: HtmlButtonElement,
    pub size_input: HtmlInputElement,
    pub size_inc_btn: HtmlButtonElement,
    pub font_select: HtmlSelectElement,
    pub font_mixed_opt: HtmlOptionElement,
    pub bold_btn: HtmlButtonElement,
    pub italic_btn: HtmlButtonElement,
    pub underline_btn: HtmlButtonElement,
    pub size_state: Rc<Cell<Option<f64>>>,
    pub bold_state: Rc<Cell<Option<bool>>>,
    pub italic_state: Rc<Cell<Option<bool>>>,
    pub underline_state: Rc<Cell<Option<bool>>>,
}

fn make_style_toggle_btn(
    doc: &Document,
    testid: &str,
    title: &str,
    label: &str,
    extra_css: &str,
) -> Result<HtmlButtonElement, JsValue> {
    let btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    btn.set_type("button");
    btn.set_attribute("data-testid", testid)?;
    btn.set_title(title);
    btn.set_attribute("aria-label", title)?;
    btn.set_class_name(
        "inline-flex items-center justify-center px-1.5 py-0.5 rounded text-[11px] leading-tight cursor-pointer hover:opacity-85",
    );
    btn.set_attribute(
        "style",
        &format!(
            "min-width:22px;box-sizing:border-box;background:var(--surface, var(--input-bg));color:var(--text-primary, var(--foreground));border:1px solid var(--frame-border);{extra_css}"
        ),
    )?;
    btn.set_text_content(Some(label));
    Ok(btn)
}

pub fn build_text_tuning_bar(
    doc: &Document,
    stack_mount: &HtmlElement,
) -> Result<TextTuningBarDom, JsValue> {
    let root: HtmlElement = doc.create_element("div")?.dyn_into()?;
    root.set_attribute("data-testid", "text-tuning-bar")?;
    root.set_attribute("role", "toolbar")?;
    root.set_attribute("aria-label", "Text Formatting Controls")?;
    root.set_class_name(
        "items-center gap-1.5 px-2 py-1 bg-elevated text-foreground rounded-md text-[11px] shadow-sm whitespace-nowrap",
    );
    root.set_attribute(
        "style",
        "display:none;pointer-events:auto;background:var(--bg-elevated, var(--elevated));color:var(--text-primary, var(--foreground));border:1px solid var(--frame-border);",
    )?;

    // 1. Text color + Auto reset button
    let color_group = doc.create_element("div")?;
    color_group.set_class_name("inline-flex items-center gap-1");
    let color_lbl = doc.create_element("span")?;
    color_lbl.set_class_name("opacity-75 font-medium select-none");
    color_lbl.set_text_content(Some("Color"));
    let (color_wrap, color_input, color_mixed_badge) = make_color_swatch(
        doc,
        "text-tune-color",
        Some("text-tune-color-mixed"),
        "Text Color",
    )?;
    let color_clear_btn =
        make_compact_btn(doc, "text-tune-color-clear", "Reset text color (Auto)", "×")?;
    color_group.append_child(&color_lbl)?;
    color_group.append_child(&color_wrap)?;
    color_group.append_child(&color_clear_btn)?;
    root.append_child(&color_group)?;
    append_divider(doc, &root)?;

    // 2. Font size (- / number / +)
    let size_group = doc.create_element("div")?;
    size_group.set_class_name("inline-flex items-center gap-1");
    let size_lbl = doc.create_element("span")?;
    size_lbl.set_class_name("opacity-75 font-medium select-none");
    size_lbl.set_text_content(Some("Size"));
    let size_dec_btn = make_compact_btn(doc, "text-tune-size-dec", "Decrease font size", "−")?;
    let size_input =
        make_number_input(doc, "text-tune-size", "Font Size (px)", "8", "72", "1", 42)?;
    let size_inc_btn = make_compact_btn(doc, "text-tune-size-inc", "Increase font size", "+")?;
    size_group.append_child(&size_lbl)?;
    size_group.append_child(&size_dec_btn)?;
    size_group.append_child(&size_input)?;
    size_group.append_child(&size_inc_btn)?;
    root.append_child(&size_group)?;
    append_divider(doc, &root)?;

    // 3. Font family select
    let font_select: HtmlSelectElement = doc.create_element("select")?.dyn_into()?;
    font_select.set_attribute("data-testid", "text-tune-font")?;
    font_select.set_title("Font Family");
    font_select.set_attribute("aria-label", "Font Family")?;
    font_select.set_class_name(
        "px-1 py-0.5 rounded text-[11px] leading-tight bg-surface text-foreground border border-[var(--frame-border)] cursor-pointer",
    );
    font_select.set_attribute(
        "style",
        "width:76px;box-sizing:border-box;background:var(--surface, var(--input-bg));color:var(--text-primary, var(--foreground));border:1px solid var(--frame-border);",
    )?;
    let font_mixed_opt: HtmlOptionElement = doc.create_element("option")?.dyn_into()?;
    font_mixed_opt.set_value("");
    font_mixed_opt.set_text_content(Some("—"));
    font_mixed_opt.set_hidden(true);
    font_mixed_opt.set_disabled(true);
    font_select.append_child(&font_mixed_opt)?;
    for (val, label) in [
        (FONT_SANS, "Sans"),
        (FONT_MONO, "Mono"),
        (FONT_SERIF, "Serif"),
    ] {
        let opt: HtmlOptionElement = doc.create_element("option")?.dyn_into()?;
        opt.set_value(val);
        opt.set_text_content(Some(label));
        font_select.append_child(&opt)?;
    }
    root.append_child(&font_select)?;
    append_divider(doc, &root)?;

    // 4. Bold / Italic / Underline toggles
    let style_group = doc.create_element("div")?;
    style_group.set_class_name("inline-flex items-center gap-1");
    let bold_btn = make_style_toggle_btn(doc, "text-tune-bold", "Bold", "B", "font-weight:700;")?;
    let italic_btn =
        make_style_toggle_btn(doc, "text-tune-italic", "Italic", "I", "font-style:italic;")?;
    let underline_btn = make_style_toggle_btn(
        doc,
        "text-tune-underline",
        "Underline",
        "U",
        "text-decoration:underline;",
    )?;
    style_group.append_child(&bold_btn)?;
    style_group.append_child(&italic_btn)?;
    style_group.append_child(&underline_btn)?;
    root.append_child(&style_group)?;

    stack_mount.append_child(&root)?;

    Ok(TextTuningBarDom {
        root,
        color_input,
        color_mixed_badge,
        color_clear_btn,
        size_dec_btn,
        size_input,
        size_inc_btn,
        font_select,
        font_mixed_opt,
        bold_btn,
        italic_btn,
        underline_btn,
        size_state: Rc::new(Cell::new(Some(16.0))),
        bold_state: Rc::new(Cell::new(Some(false))),
        italic_state: Rc::new(Cell::new(Some(false))),
        underline_state: Rc::new(Cell::new(Some(false))),
    })
}

pub fn wire_text_tuning_listeners(
    dom: &TextTuningBarDom,
    on_patch: &TextStyleCb,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    // Text color live + change
    for ev in ["input", "change"] {
        let inp = dom.color_input.clone();
        let cb = Rc::clone(on_patch);
        listeners.push(Listener::attach(
            dom.color_input.as_ref(),
            ev,
            move |_: Event| {
                cb(TextStylePatch {
                    fill: Some(Some(inp.value())),
                    ..Default::default()
                });
                Ok(())
            },
        )?);
    }

    // Color reset (Auto)
    {
        let cb = Rc::clone(on_patch);
        listeners.push(Listener::attach(
            dom.color_clear_btn.as_ref(),
            "click",
            move |_: Event| {
                cb(TextStylePatch {
                    fill: Some(None),
                    ..Default::default()
                });
                Ok(())
            },
        )?);
    }

    // Font size - / + buttons
    {
        let cb = Rc::clone(on_patch);
        let sz_state = Rc::clone(&dom.size_state);
        listeners.push(Listener::attach(
            dom.size_dec_btn.as_ref(),
            "click",
            move |_: Event| {
                let base = sz_state.get().unwrap_or(16.0);
                let next = (base - 1.0).clamp(8.0, 72.0);
                cb(TextStylePatch {
                    font_size: Some(next),
                    ..Default::default()
                });
                Ok(())
            },
        )?);
    }
    {
        let cb = Rc::clone(on_patch);
        let sz_state = Rc::clone(&dom.size_state);
        listeners.push(Listener::attach(
            dom.size_inc_btn.as_ref(),
            "click",
            move |_: Event| {
                let base = sz_state.get().unwrap_or(16.0);
                let next = (base + 1.0).clamp(8.0, 72.0);
                cb(TextStylePatch {
                    font_size: Some(next),
                    ..Default::default()
                });
                Ok(())
            },
        )?);
    }

    // Font size number input
    {
        let cb = Rc::clone(on_patch);
        attach_number_input_commit(
            &dom.size_input,
            move |v| {
                cb(TextStylePatch {
                    font_size: Some(v.clamp(8.0, 72.0)),
                    ..Default::default()
                });
            },
            listeners,
        )?;
    }

    // Font family select
    {
        let sel = dom.font_select.clone();
        let cb = Rc::clone(on_patch);
        listeners.push(Listener::attach(
            dom.font_select.as_ref(),
            "change",
            move |_: Event| {
                let val = sel.value();
                if !val.trim().is_empty() {
                    cb(TextStylePatch {
                        font_family: Some(val),
                        ..Default::default()
                    });
                }
                Ok(())
            },
        )?);
    }
    {
        let sel = dom.font_select.clone();
        listeners.push(Listener::attach(
            dom.font_select.as_ref(),
            "keydown",
            move |ev: Event| {
                ev.stop_propagation();
                if let Ok(ke) = ev.dyn_into::<KeyboardEvent>() {
                    if ke.key() == "Escape" {
                        ke.prevent_default();
                        let _ = sel.blur();
                    }
                }
                Ok(())
            },
        )?);
    }

    // Bold / Italic / Underline toggles (clicking Mixed aligns all selected texts to true)
    {
        let cb = Rc::clone(on_patch);
        let state = Rc::clone(&dom.bold_state);
        listeners.push(Listener::attach(
            dom.bold_btn.as_ref(),
            "click",
            move |_: Event| {
                let next = match state.get() {
                    Some(cur) => !cur,
                    None => true,
                };
                cb(TextStylePatch {
                    bold: Some(next),
                    ..Default::default()
                });
                Ok(())
            },
        )?);
    }
    {
        let cb = Rc::clone(on_patch);
        let state = Rc::clone(&dom.italic_state);
        listeners.push(Listener::attach(
            dom.italic_btn.as_ref(),
            "click",
            move |_: Event| {
                let next = match state.get() {
                    Some(cur) => !cur,
                    None => true,
                };
                cb(TextStylePatch {
                    italic: Some(next),
                    ..Default::default()
                });
                Ok(())
            },
        )?);
    }
    {
        let cb = Rc::clone(on_patch);
        let state = Rc::clone(&dom.underline_state);
        listeners.push(Listener::attach(
            dom.underline_btn.as_ref(),
            "click",
            move |_: Event| {
                let next = match state.get() {
                    Some(cur) => !cur,
                    None => true,
                };
                cb(TextStylePatch {
                    underline: Some(next),
                    ..Default::default()
                });
                Ok(())
            },
        )?);
    }

    Ok(())
}

fn map_font_family_to_option(raw: &str) -> &'static str {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.contains("mono") || lower.contains("menlo") || lower.contains("courier") {
        FONT_MONO
    } else if lower.contains("georgia")
        || lower.contains("times")
        || (lower.contains("serif") && !lower.contains("sans-serif"))
    {
        FONT_SERIF
    } else {
        FONT_SANS
    }
}

fn sync_style_toggle(
    btn: &HtmlButtonElement,
    field: &ShapeFieldValue<bool>,
    extra_css: &str,
) -> Option<bool> {
    let base = "min-width:22px;box-sizing:border-box;";
    match field {
        ShapeFieldValue::Same(true) => {
            let _ = btn.set_attribute("aria-pressed", "true");
            let _ = btn.set_attribute("data-mixed", "false");
            let _ = btn.set_attribute(
                "style",
                &format!(
                    "{base}background:var(--accent-primary-soft, var(--selected));color:var(--accent-on-soft, var(--accent-primary));border:1px solid var(--accent-primary);{extra_css}"
                ),
            );
            Some(true)
        }
        ShapeFieldValue::Same(false) => {
            let _ = btn.set_attribute("aria-pressed", "false");
            let _ = btn.set_attribute("data-mixed", "false");
            let _ = btn.set_attribute(
                "style",
                &format!(
                    "{base}background:var(--surface, var(--input-bg));color:var(--text-primary, var(--foreground));border:1px solid var(--frame-border);{extra_css}"
                ),
            );
            Some(false)
        }
        ShapeFieldValue::Mixed => {
            let _ = btn.set_attribute("aria-pressed", "mixed");
            let _ = btn.set_attribute("data-mixed", "true");
            let _ = btn.set_attribute(
                "style",
                &format!(
                    "{base}background:var(--surface, var(--input-bg));color:var(--text-primary, var(--foreground));border:1px dashed var(--frame-border);opacity:0.85;{extra_css}"
                ),
            );
            None
        }
    }
}

pub fn sync_text_tuning_bar(
    doc: &Document,
    dom: &TextTuningBarDom,
    state: Option<&TextTuningState>,
    default_color: &str,
) {
    let Some(st) = state else {
        let _ = dom.root.style().set_property("display", "none");
        return;
    };

    let _ = dom.root.style().set_property("display", "flex");
    let active_el = doc.active_element();
    let is_focused = |el: &Element| active_el.as_ref().is_some_and(|a| a == el);

    // 1. Color swatch + Auto clear toggle
    match &st.fill {
        ShapeFieldValue::Same(Some(col)) => {
            let hex = normalize_hex_color(Some(col.as_str()), default_color);
            if !is_focused(dom.color_input.as_ref()) {
                dom.color_input.set_value(&hex);
            }
            let _ = dom.color_input.set_attribute("data-mixed", "false");
            let _ = dom.color_input.style().set_property("opacity", "1");
            let _ = dom
                .color_input
                .style()
                .set_property("border-style", "solid");
            dom.color_input.set_title("Text Color");
            let _ = dom
                .color_mixed_badge
                .style()
                .set_property("display", "none");
            let _ = dom.color_clear_btn.set_attribute("aria-pressed", "false");
            let _ = dom.color_clear_btn.style().set_property("opacity", "0.7");
        }
        ShapeFieldValue::Same(None) => {
            let hex = normalize_hex_color(None, default_color);
            if !is_focused(dom.color_input.as_ref()) {
                dom.color_input.set_value(&hex);
            }
            let _ = dom.color_input.set_attribute("data-mixed", "false");
            let _ = dom.color_input.style().set_property("opacity", "0.35");
            let _ = dom
                .color_input
                .style()
                .set_property("border-style", "solid");
            dom.color_input.set_title("Text Color (Auto)");
            let _ = dom
                .color_mixed_badge
                .style()
                .set_property("display", "none");
            let _ = dom.color_clear_btn.set_attribute("aria-pressed", "true");
            let _ = dom.color_clear_btn.style().set_property("opacity", "1");
        }
        ShapeFieldValue::Mixed => {
            if !is_focused(dom.color_input.as_ref()) {
                dom.color_input.set_value("#808080");
            }
            let _ = dom.color_input.set_attribute("data-mixed", "true");
            let _ = dom.color_input.style().set_property("opacity", "0.15");
            let _ = dom
                .color_input
                .style()
                .set_property("border-style", "dashed");
            dom.color_input
                .set_title("Text Color (mixed — pick to align all)");
            let _ = dom
                .color_mixed_badge
                .style()
                .set_property("display", "flex");
            let _ = dom.color_clear_btn.set_attribute("aria-pressed", "false");
            let _ = dom.color_clear_btn.style().set_property("opacity", "0.7");
        }
    }

    // 2. Font size
    let sz_opt = match st.font_size {
        ShapeFieldValue::Same(v) => Some(v),
        ShapeFieldValue::Mixed => None,
    };
    dom.size_state.set(sz_opt);
    sync_number_field(
        &dom.size_input,
        is_focused(dom.size_input.as_ref()),
        &st.font_size,
        0,
    );

    // 3. Font family select
    match &st.font_family {
        ShapeFieldValue::Same(fam) => {
            let _ = dom.font_select.set_attribute("data-mixed", "false");
            let _ = dom
                .font_select
                .style()
                .set_property("border-style", "solid");
            dom.font_mixed_opt.set_hidden(true);
            if !is_focused(dom.font_select.as_ref()) {
                dom.font_select.set_value(map_font_family_to_option(fam));
            }
        }
        ShapeFieldValue::Mixed => {
            let _ = dom.font_select.set_attribute("data-mixed", "true");
            let _ = dom
                .font_select
                .style()
                .set_property("border-style", "dashed");
            dom.font_mixed_opt.set_hidden(false);
            if !is_focused(dom.font_select.as_ref()) {
                dom.font_select.set_value("");
            }
        }
    }

    // 4. Bold / Italic / Underline
    dom.bold_state.set(sync_style_toggle(
        &dom.bold_btn,
        &st.bold,
        "font-weight:700;",
    ));
    dom.italic_state.set(sync_style_toggle(
        &dom.italic_btn,
        &st.italic,
        "font-style:italic;",
    ));
    dom.underline_state.set(sync_style_toggle(
        &dom.underline_btn,
        &st.underline,
        "text-decoration:underline;",
    ));
}
