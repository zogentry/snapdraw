use super::ShapeStyleCb;
use crate::session::{ShapeStylePatch, ShapeTuningState};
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
    pub fill_clear_btn: HtmlButtonElement,
    pub stroke_input: HtmlInputElement,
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
    pub dashed_state: Rc<Cell<bool>>,
    pub stroke_width_state: Rc<Cell<f64>>,
}

fn normalize_hex_color(raw: Option<&str>, fallback: &str) -> String {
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
    let rounded = if (val - val.round()).abs() < 1e-4 {
        format!("{:.0}", val.round())
    } else {
        let s = format!("{val:.decimals$}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    rounded
}

fn append_divider(doc: &Document, parent: &Element) -> Result<(), JsValue> {
    let div = doc.create_element("span")?;
    div.set_attribute("aria-hidden", "true")?;
    div.set_attribute(
        "style",
        "width:1px;height:14px;background:var(--frame-border);display:inline-block;flex-shrink:0;",
    )?;
    parent.append_child(&div)?;
    Ok(())
}

fn make_compact_btn(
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

fn make_number_input(
    doc: &Document,
    testid: &str,
    title: &str,
    min: &str,
    max: &str,
    step: &str,
    width_cls: &str,
) -> Result<HtmlInputElement, JsValue> {
    let inp: HtmlInputElement = doc.create_element("input")?.dyn_into()?;
    inp.set_type("number");
    inp.set_attribute("data-testid", testid)?;
    inp.set_title(title);
    inp.set_attribute("aria-label", title)?;
    inp.set_min(min);
    inp.set_max(max);
    inp.set_step(step);
    inp.set_class_name(&format!(
        "{width_cls} px-1 py-0.5 rounded text-[11px] leading-tight bg-surface text-foreground border border-[var(--frame-border)] text-center tabular-nums"
    ));
    Ok(inp)
}

fn make_color_input(
    doc: &Document,
    testid: &str,
    title: &str,
) -> Result<HtmlInputElement, JsValue> {
    let inp: HtmlInputElement = doc.create_element("input")?.dyn_into()?;
    inp.set_type("color");
    inp.set_attribute("data-testid", testid)?;
    inp.set_title(title);
    inp.set_attribute("aria-label", title)?;
    inp.set_attribute(
        "style",
        "width:22px;height:20px;padding:1px;border-radius:4px;border:1px solid var(--frame-border);background:transparent;cursor:pointer;",
    )?;
    Ok(inp)
}

pub fn build_shape_tuning_bar(
    doc: &Document,
    toolbar_mount: &HtmlElement,
) -> Result<ShapeTuningBarDom, JsValue> {
    let root: HtmlElement = doc.create_element("div")?.dyn_into()?;
    root.set_attribute("data-testid", "shape-tuning-bar")?;
    root.set_attribute("role", "toolbar")?;
    root.set_attribute("aria-label", "Shape Style Controls")?;
    root.set_class_name(
        "items-center gap-1.5 px-2.5 py-1 bg-elevated text-foreground rounded-b-md text-[11px] shadow-sm whitespace-nowrap",
    );
    root.set_attribute(
        "style",
        "position:absolute;top:100%;left:50%;transform:translateX(-50%);z-index:15;display:none;border-left:1px solid var(--frame-border);border-right:1px solid var(--frame-border);border-bottom:1px solid var(--frame-border);",
    )?;

    // 1. Fill color + clear (none/transparent) toggle
    let fill_group = doc.create_element("div")?;
    fill_group.set_class_name("inline-flex items-center gap-1");
    let fill_lbl = doc.create_element("span")?;
    fill_lbl.set_class_name("opacity-75 font-medium select-none");
    fill_lbl.set_text_content(Some("Fill"));
    let fill_input = make_color_input(doc, "shape-fill-input", "Shape Fill Color")?;
    let fill_clear_btn =
        make_compact_btn(doc, "shape-fill-clear", "Clear fill (transparent)", "×")?;
    fill_group.append_child(&fill_lbl)?;
    fill_group.append_child(&fill_input)?;
    fill_group.append_child(&fill_clear_btn)?;
    root.append_child(&fill_group)?;
    append_divider(doc, &root)?;

    // 2. Stroke color
    let stroke_group = doc.create_element("div")?;
    stroke_group.set_class_name("inline-flex items-center gap-1");
    let stroke_lbl = doc.create_element("span")?;
    stroke_lbl.set_class_name("opacity-75 font-medium select-none");
    stroke_lbl.set_text_content(Some("Stroke"));
    let stroke_input = make_color_input(doc, "shape-stroke-input", "Shape Stroke Color")?;
    stroke_group.append_child(&stroke_lbl)?;
    stroke_group.append_child(&stroke_input)?;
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
        "w-11",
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
        "w-12",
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
        "w-12",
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
        "w-12",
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

    toolbar_mount.append_child(&root)?;

    Ok(ShapeTuningBarDom {
        root,
        fill_input,
        fill_clear_btn,
        stroke_input,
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
        dashed_state: Rc::new(Cell::new(true)),
        stroke_width_state: Rc::new(Cell::new(1.5)),
    })
}

fn attach_number_input_commit<F>(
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
                let next = (sw_state.get() - 0.5).clamp(0.5, 12.0);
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
                let next = (sw_state.get() + 0.5).clamp(0.5, 12.0);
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

    // Solid / Dashed toggle button
    {
        let cb = Rc::clone(on_patch);
        let dashed_state = Rc::clone(&dom.dashed_state);
        listeners.push(Listener::attach(
            dom.dashed_toggle_btn.as_ref(),
            "click",
            move |_: Event| {
                let next = !dashed_state.get();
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

    let fill_hex = normalize_hex_color(st.fill.as_deref(), &st.stroke);
    if !is_focused(dom.fill_input.as_ref()) {
        dom.fill_input.set_value(&fill_hex);
    }
    let has_no_fill = st.fill.is_none();
    let _ = dom
        .fill_input
        .style()
        .set_property("opacity", if has_no_fill { "0.45" } else { "1" });
    let _ = dom
        .fill_clear_btn
        .set_attribute("aria-pressed", if has_no_fill { "true" } else { "false" });
    let _ = dom
        .fill_clear_btn
        .style()
        .set_property("opacity", if has_no_fill { "1" } else { "0.7" });

    let stroke_hex = normalize_hex_color(Some(&st.stroke), "#10b981");
    if !is_focused(dom.stroke_input.as_ref()) {
        dom.stroke_input.set_value(&stroke_hex);
    }

    dom.stroke_width_state.set(st.stroke_width);
    if !is_focused(dom.width_input.as_ref()) {
        dom.width_input
            .set_value(&format_compact_num(st.stroke_width, 1));
    }

    let _ = dom
        .rect_size_group
        .style()
        .set_property("display", if st.has_rect { "flex" } else { "none" });
    if st.has_rect {
        if let Some(w) = st.rect_width {
            if !is_focused(dom.width_size_input.as_ref()) {
                dom.width_size_input.set_value(&format_compact_num(w, 0));
            }
        }
        if let Some(h) = st.rect_height {
            if !is_focused(dom.height_size_input.as_ref()) {
                dom.height_size_input.set_value(&format_compact_num(h, 0));
            }
        }
    }

    let _ = dom
        .arrow_size_group
        .style()
        .set_property("display", if st.has_arrow { "flex" } else { "none" });
    if st.has_arrow {
        if let Some(len) = st.arrow_length {
            if !is_focused(dom.length_size_input.as_ref()) {
                dom.length_size_input.set_value(&format_compact_num(len, 0));
            }
        }
    }

    let _ = dom
        .dashed_group
        .style()
        .set_property("display", if st.has_rect { "flex" } else { "none" });
    dom.dashed_state.set(st.dashed);
    if st.has_rect {
        let _ = dom
            .dashed_toggle_btn
            .set_attribute("aria-pressed", if st.dashed { "true" } else { "false" });
        let dash_svg = if st.dashed {
            r#"<svg viewBox="0 0 18 8" width="16" height="8" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><line x1="1" y1="4" x2="17" y2="4" stroke-dasharray="4 3"/></svg><span>Dashed</span>"#
        } else {
            r#"<svg viewBox="0 0 18 8" width="16" height="8" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><line x1="1" y1="4" x2="17" y2="4"/></svg><span>Solid</span>"#
        };
        dom.dashed_toggle_btn.set_inner_html(dash_svg);
    }
}
