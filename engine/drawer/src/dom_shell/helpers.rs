use crate::session::DrawerSession;
use js_sys::{Array, Object, Reflect};
use snapdraw_ui_primitives::ui::components::navbar_icon_btn_classes;
use snapdraw_ui_primitives::ui::icons::{
    render_svg_class, render_svg_em, ICON_CLOUD_ARROW_UP, ICON_FILE_TEXT, ICON_FLASK,
    ICON_FOLDER_OPEN, ICON_KEYBOARD, ICON_LIGHTBULB, ICON_PENCIL_SIMPLE, ICON_WRENCH,
};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    Blob, BlobPropertyBag, Document, Element, HtmlAnchorElement, HtmlButtonElement, HtmlElement,
    Url, Window,
};

pub(super) fn doc_and_win() -> Result<(Document, Window), JsValue> {
    let win = web_sys::window().ok_or_else(|| JsValue::from_str("Missing window"))?;
    let doc = win
        .document()
        .ok_or_else(|| JsValue::from_str("Missing document"))?;
    Ok((doc, win))
}

pub(super) fn css_var(doc: &Document, win: &Window, name: &str, fallback: &str) -> String {
    let Some(el) = doc.document_element() else {
        return fallback.to_owned();
    };
    if let Ok(Some(cs)) = win.get_computed_style(&el) {
        if let Ok(val) = cs.get_property_value(name) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        }
    }
    fallback.to_owned()
}

pub(super) fn apply_theme_to_document(doc: &Document, session: &DrawerSession) {
    if !session.bind_document_theme {
        return;
    }
    let Some(el) = doc.document_element() else {
        return;
    };
    let active = session.theme_registry.active();
    let _ = el.set_attribute("data-theme", &active.id);
    let list = el.class_list();
    for t in session.theme_registry.list() {
        if let Some(cls) = &t.root_class {
            let _ = list.remove_1(cls);
        }
    }
    if active.is_dark {
        let _ = list.add_1("dark");
    } else {
        let _ = list.remove_1("dark");
    }
    if let Some(cls) = &active.root_class {
        let _ = list.add_1(cls);
    }
    if let Ok(html_el) = el.clone().dyn_into::<HtmlElement>() {
        let style = html_el.style();
        let _ = style.set_property(
            "color-scheme",
            if active.is_dark { "dark" } else { "light" },
        );
        for (k, v) in &active.css_vars {
            let _ = style.set_property(k, v);
        }
    }
}

pub(super) fn make_navbar_btn(
    doc: &Document,
    svg: &str,
    icon_class: &str,
    title: &str,
    test_id: &str,
) -> Result<HtmlButtonElement, JsValue> {
    let btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
    btn.set_type("button");
    btn.set_title(title);
    btn.set_attribute("data-testid", test_id)?;
    btn.set_attribute("aria-label", title)?;
    btn.set_class_name(&navbar_icon_btn_classes());
    btn.set_inner_html(&render_svg_class(svg, icon_class));
    Ok(btn)
}

pub(super) fn make_navbar_divider(doc: &Document) -> Result<HtmlElement, JsValue> {
    let div: HtmlElement = doc.create_element("div")?.dyn_into()?;
    div.set_class_name("w-px self-stretch mx-3");
    div.set_attribute("style", "background-color: transparent;")?;
    Ok(div)
}

pub(super) fn wrap_inline_flex(doc: &Document, child: Element) -> Result<Element, JsValue> {
    let wrap = doc.create_element("div")?;
    wrap.set_class_name("relative inline-flex");
    let inner = doc.create_element("div")?;
    inner.append_child(&child)?;
    wrap.append_child(&inner)?;
    Ok(wrap)
}

pub(super) fn help_category_icon(name: &str) -> &'static str {
    match name {
        "lightbulb" => ICON_LIGHTBULB,
        "pencil-simple" => ICON_PENCIL_SIMPLE,
        "flask" => ICON_FLASK,
        "file-text" => ICON_FILE_TEXT,
        "folder-open" => ICON_FOLDER_OPEN,
        "cloud-arrow-up" => ICON_CLOUD_ARROW_UP,
        "keyboard" => ICON_KEYBOARD,
        _ => ICON_WRENCH,
    }
}

pub(super) fn make_phosphor_em_icon(doc: &Document, icon_svg: &str) -> Result<Element, JsValue> {
    let wrap = doc.create_element("div")?;
    wrap.set_inner_html(&render_svg_em(icon_svg));
    wrap.first_element_child()
        .ok_or_else(|| JsValue::from_str("Missing SVG icon element"))
}

pub(super) fn js_point(x: f64, y: f64) -> Result<JsValue, JsValue> {
    let obj = Object::new();
    Reflect::set(&obj, &"x".into(), &JsValue::from_f64(x))?;
    Reflect::set(&obj, &"y".into(), &JsValue::from_f64(y))?;
    Ok(obj.into())
}

pub(super) fn copy_text_to_clipboard(win: &Window, doc: &Document, text: &str) {
    let fallback_doc = doc.clone();
    let fallback_text = text.to_owned();
    let clip = win.navigator().clipboard();
    let promise = clip.write_text(text);
    let on_err = wasm_bindgen::closure::Closure::once(move |_err: JsValue| {
        copy_text_via_textarea(&fallback_doc, &fallback_text);
    });
    let _ = promise.catch(&on_err);
    on_err.forget();
}

fn copy_text_via_textarea(doc: &Document, text: &str) {
    let Some(body) = doc.body() else { return };
    let Ok(el) = doc.create_element("textarea") else {
        return;
    };
    let Ok(ta) = el.dyn_into::<web_sys::HtmlTextAreaElement>() else {
        return;
    };
    ta.set_value(text);
    let _ = ta.set_attribute(
        "style",
        "position:fixed;top:-9999px;left:-9999px;opacity:0;pointer-events:none;",
    );
    if body.append_child(&ta).is_ok() {
        ta.focus().ok();
        ta.select();
        if let Ok(exec_fn) = Reflect::get(doc.as_ref(), &JsValue::from_str("execCommand"))
            .and_then(JsCast::dyn_into::<js_sys::Function>)
        {
            let _ = exec_fn.call1(doc.as_ref(), &JsValue::from_str("copy"));
        }
        ta.remove();
    }
}

pub(super) fn download_text_file(
    win: &Window,
    doc: &Document,
    filename: &str,
    mime: &str,
    content: &str,
) {
    let parts = Array::of1(&JsValue::from_str(content));
    let props = BlobPropertyBag::new();
    props.set_type(mime);
    let Ok(blob) = Blob::new_with_str_sequence_and_options(&parts, &props) else {
        return;
    };
    let Ok(url) = Url::create_object_url_with_blob(&blob) else {
        return;
    };
    if let Ok(el) = doc.create_element("a") {
        if let Ok(anchor) = el.dyn_into::<HtmlAnchorElement>() {
            anchor.set_href(&url);
            anchor.set_download(filename);
            if let Some(body) = doc.body() {
                let _ = body.append_child(&anchor);
                anchor.click();
                anchor.remove();
            }
        }
    }
    defer_revoke_object_url(win, url);
}

fn defer_revoke_object_url(win: &Window, url: String) {
    let revoke = wasm_bindgen::closure::Closure::once(move || {
        let _ = Url::revoke_object_url(&url);
    });
    let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
        revoke.as_ref().unchecked_ref(),
        10_000,
    );
    revoke.forget();
}

pub(super) fn download_data_url(doc: &Document, filename: &str, data_url: &str) {
    if let Ok(el) = doc.create_element("a") {
        if let Ok(anchor) = el.dyn_into::<HtmlAnchorElement>() {
            anchor.set_href(data_url);
            anchor.set_download(filename);
            if let Some(body) = doc.body() {
                let _ = body.append_child(&anchor);
                anchor.click();
                anchor.remove();
            }
        }
    }
}

fn parse_svg_dimensions(svg: &str) -> (f64, f64) {
    let extract = |attr: &str| -> Option<f64> {
        let needle = format!(r#"{attr}=""#);
        let rest = svg.split(&needle).nth(1)?;
        rest.split('"').next()?.parse::<f64>().ok()
    };
    let w = extract("width").unwrap_or(240.0).clamp(40.0, 2400.0);
    let h = extract("height").unwrap_or(180.0).clamp(40.0, 2400.0);
    (w, h)
}

/// Rasterize a tightly-cropped SVG onto a 3x HiDPI offscreen canvas and either
/// copy a real `image/png` `ClipboardItem` or download a crisp PNG file.
pub(super) fn export_svg_as_png(
    win: &Window,
    doc: &Document,
    svg: &str,
    filename: &str,
    copy_to_clipboard: bool,
) {
    let (svg_w, svg_h) = parse_svg_dimensions(svg);
    let scale = (3.0_f64)
        .min(4096.0 / svg_w.max(1.0))
        .min(4096.0 / svg_h.max(1.0))
        .max(1.0);
    let px_w = (svg_w * scale).round().max(1.0) as u32;
    let px_h = (svg_h * scale).round().max(1.0) as u32;

    let parts = Array::of1(&JsValue::from_str(svg));
    let props = BlobPropertyBag::new();
    props.set_type("image/svg+xml;charset=utf-8");
    let Ok(svg_blob) = Blob::new_with_str_sequence_and_options(&parts, &props) else {
        return;
    };
    let Ok(svg_url) = Url::create_object_url_with_blob(&svg_blob) else {
        return;
    };
    let Ok(img) = web_sys::HtmlImageElement::new() else {
        let _ = Url::revoke_object_url(&svg_url);
        return;
    };

    let img_c = img.clone();
    let doc_c = doc.clone();
    let win_c = win.clone();
    let url_ok = svg_url.clone();
    let fname = filename.to_owned();
    let on_load = wasm_bindgen::closure::Closure::once(move || {
        let _ = Url::revoke_object_url(&url_ok);
        let Ok(el) = doc_c.create_element("canvas") else {
            return;
        };
        let Ok(canvas) = el.dyn_into::<web_sys::HtmlCanvasElement>() else {
            return;
        };
        canvas.set_width(px_w);
        canvas.set_height(px_h);
        let Ok(Some(ctx_obj)) = canvas.get_context("2d") else {
            return;
        };
        let Ok(ctx) = ctx_obj.dyn_into::<web_sys::CanvasRenderingContext2d>() else {
            return;
        };
        let _ = ctx.scale(scale, scale);
        if ctx
            .draw_image_with_html_image_element_and_dw_and_dh(&img_c, 0.0, 0.0, svg_w, svg_h)
            .is_err()
        {
            return;
        }
        if !copy_to_clipboard {
            if let Ok(data_url) = canvas.to_data_url_with_type("image/png") {
                download_data_url(&doc_c, &fname, &data_url);
                show_toast(&doc_c, &win_c, &format!("Saved {fname}"));
            }
            return;
        }

        let win_blob = win_c.clone();
        let doc_blob = doc_c.clone();
        let fname_fallback = fname.clone();
        let canvas_fallback = canvas.clone();
        let blob_cb = wasm_bindgen::closure::Closure::once(move |blob_opt: Option<Blob>| {
            let Some(png_blob) = blob_opt else { return };
            if write_png_blob_to_clipboard(&win_blob, &png_blob) {
                show_toast(&doc_blob, &win_blob, "Copied PNG image to clipboard");
            } else if let Ok(data_url) = canvas_fallback.to_data_url_with_type("image/png") {
                download_data_url(&doc_blob, &fname_fallback, &data_url);
                show_toast(&doc_blob, &win_blob, &format!("Saved {fname_fallback}"));
            }
        });
        let _ = canvas.to_blob_with_type(blob_cb.as_ref().unchecked_ref(), "image/png");
        blob_cb.forget();
    });

    let url_err = svg_url.clone();
    let on_err = wasm_bindgen::closure::Closure::once(move || {
        let _ = Url::revoke_object_url(&url_err);
    });
    img.set_onload(Some(on_load.as_ref().unchecked_ref()));
    img.set_onerror(Some(on_err.as_ref().unchecked_ref()));
    on_load.forget();
    on_err.forget();
    img.set_src(&svg_url);
}

fn write_png_blob_to_clipboard(win: &Window, blob: &Blob) -> bool {
    let Ok(ci_ctor) = Reflect::get(win.as_ref(), &JsValue::from_str("ClipboardItem"))
        .and_then(JsCast::dyn_into::<js_sys::Function>)
    else {
        return false;
    };
    let map = Object::new();
    if Reflect::set(&map, &JsValue::from_str("image/png"), blob.as_ref()).is_err() {
        return false;
    }
    let Ok(item) = Reflect::construct(&ci_ctor, &Array::of1(&map)) else {
        return false;
    };
    let clip = win.navigator().clipboard();
    let Ok(write_fn) = Reflect::get(clip.as_ref(), &JsValue::from_str("write"))
        .and_then(JsCast::dyn_into::<js_sys::Function>)
    else {
        return false;
    };
    write_fn.call1(clip.as_ref(), &Array::of1(&item)).is_ok()
}

/// Show a transient, non-blocking bottom-center toast confirmation pill (`1.8 s`).
pub(super) fn show_toast(doc: &Document, win: &Window, message: &str) {
    let Some(body) = doc.body() else { return };
    let toast = if let Some(existing) = doc.get_element_by_id("snapdraw-toast") {
        existing
    } else {
        let Ok(el) = doc.create_element("div") else {
            return;
        };
        el.set_id("snapdraw-toast");
        let _ = el.set_attribute("data-testid", "drawer-toast");
        let _ = el.set_attribute("role", "status");
        let _ = el.set_attribute("aria-live", "polite");
        let _ = body.append_child(&el);
        el
    };
    toast.set_text_content(Some(message));
    let seq = TOAST_SEQ.with(|c| {
        let next = c.get().wrapping_add(1);
        c.set(next);
        next
    });
    let _ = toast.set_attribute(
        "style",
        "position:fixed;bottom:18px;left:50%;transform:translateX(-50%);z-index:2000;\
         padding:6px 12px;border-radius:6px;font-size:12px;font-weight:500;\
         background-color:var(--elevated);color:var(--foreground,var(--text-primary));\
         border:1px solid var(--frame-border);box-shadow:0 4px 16px rgba(0,0,0,0.16);\
         pointer-events:none;opacity:1;transition:opacity 180ms ease;",
    );
    let toast_hide = toast;
    let hide_cb = wasm_bindgen::closure::Closure::once(move || {
        let current = TOAST_SEQ.with(std::cell::Cell::get);
        if current == seq {
            let _ = toast_hide.set_attribute(
                "style",
                "position:fixed;bottom:18px;left:50%;transform:translateX(-50%);z-index:2000;\
                 padding:6px 12px;border-radius:6px;font-size:12px;font-weight:500;\
                 pointer-events:none;opacity:0;transition:opacity 180ms ease;",
            );
        }
    });
    let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
        hide_cb.as_ref().unchecked_ref(),
        1800,
    );
    hide_cb.forget();
}

thread_local! {
    static TOAST_SEQ: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

pub(super) fn is_el_displayed(el: &HtmlElement) -> bool {
    el.style()
        .get_property_value("display")
        .ok()
        .is_some_and(|v| v != "none")
}

pub(super) fn set_import_error_state(err_el: &Element, msg: Option<&str>) {
    match msg {
        Some(text) => {
            err_el.set_text_content(Some(text));
            let _ = err_el.set_attribute("style", "display:block;color:var(--accent-error);");
        }
        None => {
            let _ = err_el.set_attribute("style", "display:none;color:var(--accent-error);");
            err_el.set_text_content(Some(""));
        }
    }
}
