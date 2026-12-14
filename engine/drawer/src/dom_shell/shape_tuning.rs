use super::ShapeStyleCb;
use crate::session::{ShapeFieldValue, ShapeStylePatch, ShapeTuningState};
use snapdraw_web_ui::dom_listener::Listener;
use std::cell::Cell;
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    Document, Element, Event, HtmlButtonElement, HtmlElement, HtmlInputElement, KeyboardEvent,
};

pub struct ShapeTuningBarDom {
    pub root: HtmlElement,
    pub fill_input: HtmlInputElement,
    pub fill_mixed_badge: HtmlElement,
    pub fill_clear_btn: HtmlButtonElement,
    pub stroke_input: HtmlInputElement,
    pub stroke_mixed_badge: HtmlElement,
    pub width_dec_btn: HtmlButtonElement,
    pub width_input: HtmlInputElement,
    pub width_inc_btn: HtmlButtonElement,
    pub rect_size_group: HtmlElement,
    pub width_size_input: HtmlInputElement,
    pub height_size_input: HtmlInputElement,
    pub arrow_size_group: HtmlElement,
    pub length_size_input: HtmlInputElement,
    pub dashed_group: HtmlElement,
    pub dashed_toggle_btn: HtmlButtonElement,
    pub dashed_state: Rc<Cell<Option<bool>>>,
    pub stroke_width_state: Rc<Cell<Option<f64>>>,
}

pub(super) fn normalize_hex_color(raw: Option<&str>, fallback: &str) -> String {
    let parse = |s: &str| -> Option<String> {
        let t = s.trim();
        let hex = t.strip_prefix('#')?;
        let bytes = hex.as_bytes();
        if (bytes.len() == 6 || bytes.len() == 8) && bytes.iter().all(u8::is_ascii_hexdigit) {
            return Some(format!("#{}", hex[..6].to_ascii_lowercase()));
        }
        if bytes.len() == 3 && bytes.iter().all(u8::is_ascii_hexdigit) {
            let r = char::from(bytes[0]).to_ascii_lowercase();
            let g = char::from(bytes[1]).to_ascii_lowercase();
            let b = char::from(bytes[2]).to_ascii_lowercase();
            return Some(format!("#{r}{r}{g}{g}{b}{b}"));
        }
        None
    };
    raw.and_then(parse)
        .or_else(|| parse(fallback))
        .unwrap_or_else(|| "#10b981".to_owned())
}

fn format_compact_num(val: f64, decimals: usize) -> String {
    if !val.is_finite() {
        return String::new();
    }
    if (val - val.round()).abs() < 1e-4 {
        format!("{:.0}", val.round())
    } else {
        let s = format!("{val:.decimals$}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

pub(super) fn append_divider(doc: &Document, parent: &Element) -> Result<(), JsValue> {
    let div = doc.create_element("span")?;
    div.set_attribute("aria-hidden", "true")?;
    div.set_attribute(
        "style",
        "width:1px;height:14px;background:var(--frame-border);display:inline-block;flex-shrink:0;",
    )?;
    parent.append_child(&div)?;
    Ok(())
}

pub(super) fn make_compact_btn(
    doc: &Document,
    testid: &str,
    title: &str,
    text: &str,
) -> Result<HtmlButtonElement, JsValue> {
    let btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    btn.set_type("button");
    btn.set_attribute("data-testid", testid)?;
    btn.set_title(title);
    btn.set_attribute("aria-label", title)?;
    btn.set_class_name(
        "inline-flex items-center justify-center gap-1 px-1.5 py-0.5 rounded text-[11px] leading-tight cursor-pointer bg-surface text-foreground border border-[var(--frame-border)] hover:opacity-85",
    );
    btn.set_text_content(Some(text));
    Ok(btn)
}

pub(super) fn make_number_input(
    doc: &Document,
    testid: &str,
    title: &str,
    min: &str,
    max: &str,
    step: &str,
    width_px: u32,
) -> Result<HtmlInputElement, JsValue> {
    let inp: HtmlInputElement = doc.create_element("input")?.dyn_into()?;
    inp.set_type("number");
    inp.set_attribute("data-testid", testid)?;
    inp.set_title(title);
    inp.set_attribute("aria-label", title)?;
    inp.set_min(min);
    inp.set_max(max);
    inp.set_step(step);
    inp.set_class_name(
        "px-1 py-0.5 rounded text-[11px] leading-tight bg-surface text-foreground border border-[var(--frame-border)] text-center tabular-nums",
    );
    inp.set_attribute(
        "style",
        &format!("width:{width_px}px;box-sizing:border-box;"),
    )?;
    Ok(inp)
}

pub(super) fn make_color_swatch(
    doc: &Document,
    testid: &str,
    mixed_testid: Option<&str>,
    title: &str,
) -> Result<(Element, HtmlInputElement, HtmlElement), JsValue> {
    let wrap = doc.create_element("span")?;
    wrap.set_attribute(
        "style",
        "position:relative;display:inline-flex;align-items:center;justify-content:center;width:22px;height:20px;",
    )?;
    let inp: HtmlInputElement = doc.create_element("input")?.dyn_into()?;
    inp.set_type("color");
    inp.set_attribute("data-testid", testid)?;
    inp.set_title(title);
    inp.set_attribute("aria-label", title)?;
    inp.set_attribute(
        "style",
        "width:22px;height:20px;padding:1px;border-radius:4px;border:1px solid var(--frame-border);background:transparent;cursor:pointer;",
    )?;
    let badge: HtmlElement = doc.create_element("span")?.dyn_into()?;
    badge.set_attribute("aria-hidden", "true")?;
    if let Some(mtid) = mixed_testid {
        badge.set_attribute("data-testid", mtid)?;
    }
    badge.set_attribute(
        "style",
        "position:absolute;inset:0;display:none;align-items:center;justify-content:center;pointer-events:none;font-size:11px;font-weight:700;color:var(--foreground,var(--text-primary));opacity:0.75;",
    )?;
    badge.set_text_content(Some("—"));
    wrap.append_child(&inp)?;
    wrap.append_child(&badge)?;
    Ok((wrap, inp, badge))
}

pub fn build_shape_tuning_bar(
    doc: &Document,
    stack_mount: &HtmlElement,
) -> Result<ShapeTuningBarDom, JsValue> {
    let root: HtmlElement = doc.create_element("div")?.dyn_into()?;
    root.set_attribute("data-testid", "shape-tuning-bar")?;
    root.set_attribute("role", "toolbar")?;
    root.set_attribute("aria-label", "Shape Style Controls")?;
    root.set_class_name(
        "items-center gap-1.5 px-2 py-1 bg-elevated text-foreground rounded-md text-[11px] shadow-sm whitespace-nowrap",
    );
    root.set_attribute(
        "style",
        "display:none;pointer-events:auto;background:var(--bg-elevated, var(--elevated));color:var(--text-primary, var(--foreground));border:1px solid var(--frame-border);",
    )?;

    // 1. Fill color + clear (none/transparent) toggle
    let fill_group = doc.create_element("div")?;
    fill_group.set_class_name("inline-flex items-center gap-1");
    let fill_lbl = doc.create_element("span")?;
    fill_lbl.set_class_name("opacity-75 font-medium select-none");
    fill_lbl.set_text_content(Some("Fill"));
    let (fill_wrap, fill_input, fill_mixed_badge) =
        make_color_swatch(doc, "shape-fill-input", None, "Shape Fill Color")?;
    let fill_clear_btn =
        make_compact_btn(doc, "shape-fill-clear", "Clear fill (transparent)", "×")?;
    fill_group.append_child(&fill_lbl)?;
    fill_group.append_child(&fill_wrap)?;
    fill_group.append_child(&fill_clear_btn)?;
    root.append_child(&fill_group)?;
    append_divider(doc, &root)?;

    // 2. Stroke color
    let stroke_group = doc.create_element("div")?;
    stroke_group.set_class_name("inline-flex items-center gap-1");
    let stroke_lbl = doc.create_element("span")?;
    stroke_lbl.set_class_name("opacity-75 font-medium select-none");
    stroke_lbl.set_text_content(Some("Stroke"));
    let (stroke_wrap, stroke_input, stroke_mixed_badge) =
        make_color_swatch(doc, "shape-stroke-input", None, "Shape Stroke Color")?;
    stroke_group.append_child(&stroke_lbl)?;
    stroke_group.append_child(&stroke_wrap)?;
    root.append_child(&stroke_group)?;
    append_divider(doc, &root)?;

    // 3. Stroke width (- / number / +)
    let sw_group = doc.create_element("div")?;
    sw_group.set_class_name("inline-flex items-center gap-1");
    let sw_lbl = doc.create_element("span")?;
    sw_lbl.set_class_name("opacity-75 font-medium select-none");
    sw_lbl.set_text_content(Some("Width"));
    let width_dec_btn =
        make_compact_btn(doc, "shape-stroke-width-dec", "Decrease stroke width", "−")?;
    let width_input = make_number_input(
        doc,
        "shape-stroke-width",
        "Stroke Width (px)",
        "0.5",
        "12",
        "0.5",
        42,
    )?;
    let width_inc_btn =
        make_compact_btn(doc, "shape-stroke-width-inc", "Increase stroke width", "+")?;
    sw_group.append_child(&sw_lbl)?;
    sw_group.append_child(&width_dec_btn)?;
    sw_group.append_child(&width_input)?;
    sw_group.append_child(&width_inc_btn)?;
    root.append_child(&sw_group)?;
    append_divider(doc, &root)?;

    // 4. Size group (W × H for rect, L for arrow)
    let rect_size_group: HtmlElement = doc.create_element("div")?.dyn_into()?;
    rect_size_group.set_attribute("data-testid", "shape-size-rect-group")?;
    rect_size_group.set_class_name("items-center gap-1");
    rect_size_group.set_attribute("style", "display:none;")?;
    let w_lbl = doc.create_element("span")?;
    w_lbl.set_class_name("opacity-75 font-medium select-none");
    w_lbl.set_text_content(Some("W"));
    let width_size_input = make_number_input(
        doc,
        "shape-size-w",
        "Rectangle Width (px)",
        "16",
        "4000",
        "4",
        46,
    )?;
    let h_lbl = doc.create_element("span")?;
    h_lbl.set_class_name("opacity-75 font-medium select-none");
    h_lbl.set_text_content(Some("H"));
    let height_size_input = make_number_input(
        doc,
        "shape-size-h",
        "Rectangle Height (px)",
        "16",
        "4000",
        "4",
        46,
    )?;
    rect_size_group.append_child(&w_lbl)?;
    rect_size_group.append_child(&width_size_input)?;
    rect_size_group.append_child(&h_lbl)?;
    rect_size_group.append_child(&height_size_input)?;
    root.append_child(&rect_size_group)?;

    let arrow_size_group: HtmlElement = doc.create_element("div")?.dyn_into()?;
    arrow_size_group.set_attribute("data-testid", "shape-size-arrow-group")?;
    arrow_size_group.set_class_name("items-center gap-1");
    arrow_size_group.set_attribute("style", "display:none;")?;
    let l_lbl = doc.create_element("span")?;
    l_lbl.set_class_name("opacity-75 font-medium select-none");
    l_lbl.set_text_content(Some("L"));
    let length_size_input = make_number_input(
        doc,
        "shape-size-len",
        "Arrow Length (px)",
        "16",
        "4000",
        "4",
        46,
    )?;
    arrow_size_group.append_child(&l_lbl)?;
    arrow_size_group.append_child(&length_size_input)?;
    root.append_child(&arrow_size_group)?;

    // 5. Solid / Dashed toggle (shown when rect is selected)
    let dashed_group: HtmlElement = doc.create_element("div")?.dyn_into()?;
    dashed_group.set_attribute("data-testid", "shape-dashed-group")?;
    dashed_group.set_class_name("items-center gap-1.5");
    dashed_group.set_attribute("style", "display:none;")?;
    append_divider(doc, &dashed_group)?;
    let dashed_toggle_btn = make_compact_btn(
        doc,
        "shape-dashed-toggle",
        "Toggle Dashed / Solid Border",
        "Dashed",
    )?;
    dashed_group.append_child(&dashed_toggle_btn)?;
    root.append_child(&dashed_group)?;

    stack_mount.append_child(&root)?;

    Ok(ShapeTuningBarDom {
        root,
        fill_input,
        fill_mixed_badge,
        fill_clear_btn,
        stroke_input,
        stroke_mixed_badge,
        width_dec_btn,
        width_input,
        width_inc_btn,
        rect_size_group,
        width_size_input,
        height_size_input,
        arrow_size_group,
        length_size_input,
        dashed_group,
        dashed_toggle_btn,
        dashed_state: Rc::new(Cell::new(Some(true))),
        stroke_width_state: Rc::new(Cell::new(Some(1.5))),
    })
}

pub(super) fn attach_number_input_commit<F>(
    inp: &HtmlInputElement,
    commit_fn: F,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue>
where
    F: Fn(f64) + 'static,
{
    let commit = Rc::new(commit_fn);
    let i_chg = inp.clone();
    let c_chg = Rc::clone(&commit);
    listeners.push(Listener::attach(
        inp.as_ref(),
        "change",
        move |_e: Event| {
            if let Ok(val) = i_chg.value().trim().parse::<f64>() {
                if val.is_finite() {
                    c_chg(val);
                }
            }
            Ok(())
        },
    )?);

    let i_key = inp.clone();
    let c_key = commit;
    listeners.push(Listener::attach(
        inp.as_ref(),
        "keydown",
        move |ev: Event| {
            ev.stop_propagation();
            if let Ok(e) = ev.dyn_into::<KeyboardEvent>() {
                let k = e.key();
                if k == "Enter" {
                    e.prevent_default();
                    if let Ok(val) = i_key.value().trim().parse::<f64>() {
                        if val.is_finite() {
                            c_key(val);
                        }
                    }
                } else if k == "Escape" {
                    e.prevent_default();
                    let _ = i_key.blur();
                }
            }
            Ok(())
        },
    )?);
    Ok(())
}

pub fn wire_shape_tuning_listeners(
    dom: &ShapeTuningBarDom,
    on_patch: &ShapeStyleCb,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    // Fill color live + change
    for ev in ["input", "change"] {
        let inp = dom.fill_input.clone();
        let cb = Rc::clone(on_patch);
        listeners.push(Listener::attach(
            dom.fill_input.as_ref(),
            ev,
            move |_: Event| {
                cb(ShapeStylePatch {
                    fill: Some(Some(inp.value())),
                    ..Default::default()
                });
                Ok(())
            },
        )?);
    }

    // Fill clear button
    {
        let cb = Rc::clone(on_patch);
        listeners.push(Listener::attach(
            dom.fill_clear_btn.as_ref(),
            "click",
            move |_: Event| {
                cb(ShapeStylePatch {
                    fill: Some(None),
                    ..Default::default()
                });
                Ok(())
            },
        )?);
    }

    // Stroke color live + change
    for ev in ["input", "change"] {
        let inp = dom.stroke_input.clone();
        let cb = Rc::clone(on_patch);
        listeners.push(Listener::attach(
            dom.stroke_input.as_ref(),
            ev,
            move |_: Event| {
                cb(ShapeStylePatch {
                    stroke: Some(Some(inp.value())),
                    ..Default::default()
                });
                Ok(())
            },
        )?);
    }

    // Stroke width - / + buttons
    {
        let cb = Rc::clone(on_patch);
        let sw_state = Rc::clone(&dom.stroke_width_state);
        listeners.push(Listener::attach(
            dom.width_dec_btn.as_ref(),
            "click",
            move |_: Event| {
                let base = sw_state.get().unwrap_or(2.0);
                let next = (base - 0.5).clamp(0.5, 12.0);
                cb(ShapeStylePatch {
                    stroke_width: Some(next),
                    ..Default::default()
                });
                Ok(())
            },
        )?);
    }
    {
        let cb = Rc::clone(on_patch);
        let sw_state = Rc::clone(&dom.stroke_width_state);
        listeners.push(Listener::attach(
            dom.width_inc_btn.as_ref(),
            "click",
            move |_: Event| {
                let base = sw_state.get().unwrap_or(2.0);
                let next = (base + 0.5).clamp(0.5, 12.0);
                cb(ShapeStylePatch {
                    stroke_width: Some(next),
                    ..Default::default()
                });
                Ok(())
            },
        )?);
    }

    // Stroke width number input
    {
        let cb = Rc::clone(on_patch);
        attach_number_input_commit(
            &dom.width_input,
            move |v| {
                cb(ShapeStylePatch {
                    stroke_width: Some(v.clamp(0.5, 12.0)),
                    ..Default::default()
                });
            },
            listeners,
        )?;
    }

    // Size W, H, L inputs
    {
        let cb = Rc::clone(on_patch);
        attach_number_input_commit(
            &dom.width_size_input,
            move |v| {
                cb(ShapeStylePatch {
                    width: Some(v.clamp(16.0, 4000.0)),
                    ..Default::default()
                });
            },
            listeners,
        )?;
    }
    {
        let cb = Rc::clone(on_patch);
        attach_number_input_commit(
            &dom.height_size_input,
            move |v| {
                cb(ShapeStylePatch {
                    height: Some(v.clamp(16.0, 4000.0)),
                    ..Default::default()
                });
            },
            listeners,
        )?;
    }
    {
        let cb = Rc::clone(on_patch);
        attach_number_input_commit(
            &dom.length_size_input,
            move |v| {
                cb(ShapeStylePatch {
                    arrow_length: Some(v.clamp(16.0, 4000.0)),
                    ..Default::default()
                });
            },
            listeners,
        )?;
    }

    // Solid / Dashed toggle button (mixed aligns all selected rects to Solid; shared toggles cleanly)
    {
        let cb = Rc::clone(on_patch);
        let dashed_state = Rc::clone(&dom.dashed_state);
        listeners.push(Listener::attach(
            dom.dashed_toggle_btn.as_ref(),
            "click",
            move |_: Event| {
                let next = match dashed_state.get() {
                    Some(cur) => !cur,
                    None => false,
                };
                cb(ShapeStylePatch {
                    dashed: Some(next),
                    ..Default::default()
                });
                Ok(())
            },
        )?);
    }

    Ok(())
}

pub(super) fn sync_number_field(
    inp: &HtmlInputElement,
    is_focused: bool,
    field: &ShapeFieldValue<f64>,
    decimals: usize,
) {
    match field {
        ShapeFieldValue::Same(v) => {
            let _ = inp.set_attribute("data-mixed", "false");
            inp.set_placeholder("");
            if !is_focused {
                inp.set_value(&format_compact_num(*v, decimals));
            }
        }
        ShapeFieldValue::Mixed => {
            let _ = inp.set_attribute("data-mixed", "true");
            inp.set_placeholder("—");
            if !is_focused {
                inp.set_value("");
            }
        }
    }
}

pub fn sync_shape_tuning_bar(
    doc: &Document,
    dom: &ShapeTuningBarDom,
    state: Option<&ShapeTuningState>,
) {
    let Some(st) = state else {
        let _ = dom.root.style().set_property("display", "none");
        return;
    };

    let _ = dom.root.style().set_property("display", "flex");
    let active_el = doc.active_element();
    let is_focused = |el: &Element| active_el.as_ref().is_some_and(|a| a == el);

    let fallback_stroke = match &st.stroke {
        ShapeFieldValue::Same(s) => s.as_str(),
        ShapeFieldValue::Mixed => "#808080",
    };

    // 1. Fill swatch + clear toggle
    match &st.fill {
        ShapeFieldValue::Same(Some(col)) => {
            let fill_hex = normalize_hex_color(Some(col.as_str()), fallback_stroke);
            if !is_focused(dom.fill_input.as_ref()) {
                dom.fill_input.set_value(&fill_hex);
            }
            let _ = dom.fill_input.set_attribute("data-mixed", "false");
            let _ = dom.fill_input.style().set_property("opacity", "1");
            let _ = dom.fill_input.style().set_property("border-style", "solid");
            dom.fill_input.set_title("Shape Fill Color");
            let _ = dom.fill_mixed_badge.style().set_property("display", "none");
            let _ = dom.fill_clear_btn.set_attribute("aria-pressed", "false");
            let _ = dom.fill_clear_btn.style().set_property("opacity", "0.7");
        }
        ShapeFieldValue::Same(None) => {
            let fill_hex = normalize_hex_color(None, fallback_stroke);
            if !is_focused(dom.fill_input.as_ref()) {
                dom.fill_input.set_value(&fill_hex);
            }
            let _ = dom.fill_input.set_attribute("data-mixed", "false");
            let _ = dom.fill_input.style().set_property("opacity", "0.35");
            let _ = dom.fill_input.style().set_property("border-style", "solid");
            dom.fill_input.set_title("Shape Fill Color (none)");
            let _ = dom.fill_mixed_badge.style().set_property("display", "none");
            let _ = dom.fill_clear_btn.set_attribute("aria-pressed", "true");
            let _ = dom.fill_clear_btn.style().set_property("opacity", "1");
        }
        ShapeFieldValue::Mixed => {
            if !is_focused(dom.fill_input.as_ref()) {
                dom.fill_input.set_value("#808080");
            }
            let _ = dom.fill_input.set_attribute("data-mixed", "true");
            let _ = dom.fill_input.style().set_property("opacity", "0.15");
            let _ = dom
                .fill_input
                .style()
                .set_property("border-style", "dashed");
            dom.fill_input
                .set_title("Shape Fill Color (mixed — pick to align all)");
            let _ = dom.fill_mixed_badge.style().set_property("display", "flex");
            let _ = dom.fill_clear_btn.set_attribute("aria-pressed", "false");
            let _ = dom.fill_clear_btn.style().set_property("opacity", "0.7");
        }
    }

    // 2. Stroke swatch
    match &st.stroke {
        ShapeFieldValue::Same(col) => {
            let stroke_hex = normalize_hex_color(Some(col.as_str()), "#10b981");
            if !is_focused(dom.stroke_input.as_ref()) {
                dom.stroke_input.set_value(&stroke_hex);
            }
            let _ = dom.stroke_input.set_attribute("data-mixed", "false");
            let _ = dom.stroke_input.style().set_property("opacity", "1");
            let _ = dom
                .stroke_input
                .style()
                .set_property("border-style", "solid");
            dom.stroke_input.set_title("Shape Stroke Color");
            let _ = dom
                .stroke_mixed_badge
                .style()
                .set_property("display", "none");
        }
        ShapeFieldValue::Mixed => {
            if !is_focused(dom.stroke_input.as_ref()) {
                dom.stroke_input.set_value("#808080");
            }
            let _ = dom.stroke_input.set_attribute("data-mixed", "true");
            let _ = dom.stroke_input.style().set_property("opacity", "0.15");
            let _ = dom
                .stroke_input
                .style()
                .set_property("border-style", "dashed");
            dom.stroke_input
                .set_title("Shape Stroke Color (mixed — pick to align all)");
            let _ = dom
                .stroke_mixed_badge
                .style()
                .set_property("display", "flex");
        }
    }

    // 3. Stroke width
    let sw_opt = match st.stroke_width {
        ShapeFieldValue::Same(v) => Some(v),
        ShapeFieldValue::Mixed => None,
    };
    dom.stroke_width_state.set(sw_opt);
    sync_number_field(
        &dom.width_input,
        is_focused(dom.width_input.as_ref()),
        &st.stroke_width,
        1,
    );

    // 4. Size controls (W/H for rects, L for arrows)
    let _ = dom
        .rect_size_group
        .style()
        .set_property("display", if st.has_rect { "flex" } else { "none" });
    if st.has_rect {
        if let Some(ref wf) = st.rect_width {
            sync_number_field(
                &dom.width_size_input,
                is_focused(dom.width_size_input.as_ref()),
                wf,
                0,
            );
        }
        if let Some(ref hf) = st.rect_height {
            sync_number_field(
                &dom.height_size_input,
                is_focused(dom.height_size_input.as_ref()),
                hf,
                0,
            );
        }
    }

    let _ = dom
        .arrow_size_group
        .style()
        .set_property("display", if st.has_arrow { "flex" } else { "none" });
    if st.has_arrow {
        if let Some(ref lf) = st.arrow_length {
            sync_number_field(
                &dom.length_size_input,
                is_focused(dom.length_size_input.as_ref()),
                lf,
                0,
            );
        }
    }

    // 5. Solid / Dashed toggle
    let _ = dom
        .dashed_group
        .style()
        .set_property("display", if st.has_rect { "flex" } else { "none" });
    let dashed_opt = match st.dashed {
        Some(ShapeFieldValue::Same(d)) => Some(d),
        _ => None,
    };
    dom.dashed_state.set(dashed_opt);
    if st.has_rect {
        match st.dashed {
            Some(ShapeFieldValue::Same(true)) => {
                let _ = dom.dashed_toggle_btn.set_attribute("data-mixed", "false");
                let _ = dom.dashed_toggle_btn.set_attribute("aria-pressed", "true");
                dom.dashed_toggle_btn.set_inner_html(
                    r#"<svg viewBox="0 0 18 8" width="16" height="8" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><line x1="1" y1="4" x2="17" y2="4" stroke-dasharray="4 3"/></svg><span>Dashed</span>"#,
                );
            }
            Some(ShapeFieldValue::Same(false)) => {
                let _ = dom.dashed_toggle_btn.set_attribute("data-mixed", "false");
                let _ = dom.dashed_toggle_btn.set_attribute("aria-pressed", "false");
                dom.dashed_toggle_btn.set_inner_html(
                    r#"<svg viewBox="0 0 18 8" width="16" height="8" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><line x1="1" y1="4" x2="17" y2="4"/></svg><span>Solid</span>"#,
                );
            }
            _ => {
                let _ = dom.dashed_toggle_btn.set_attribute("data-mixed", "true");
                let _ = dom.dashed_toggle_btn.set_attribute("aria-pressed", "mixed");
                dom.dashed_toggle_btn.set_inner_html("<span>—</span>");
            }
        }
    }
}
