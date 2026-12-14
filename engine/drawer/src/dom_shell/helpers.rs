use crate::session::DrawerSession;
use js_sys::{Array, Function, Object, Promise, Reflect};
use snapdraw_ui_primitives::ui::components::navbar_icon_btn_classes;
use snapdraw_ui_primitives::ui::icons::{
    render_svg_class, render_svg_em, ICON_CLOUD_ARROW_UP, ICON_FILE_TEXT, ICON_FLASK,
    ICON_FOLDER_OPEN, ICON_KEYBOARD, ICON_LIGHTBULB, ICON_PENCIL_SIMPLE, ICON_WRENCH,
};
use wasm_bindgen::{prelude::Closure, JsCast, JsValue};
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
            .and_then(JsCast::dyn_into::<Function>)
        {
            let _ = exec_fn.call1(doc.as_ref(), &JsValue::from_str("copy"));
        }
        ta.remove();
    }
}

fn trigger_blob_download(win: &Window, doc: &Document, filename: &str, blob: &Blob) {
    let Ok(url) = Url::create_object_url_with_blob(blob) else {
        return;
    };
    if let Ok(el) = doc.create_element("a") {
        if let Ok(anchor) = el.dyn_into::<HtmlAnchorElement>() {
            anchor.set_href(&url);
            anchor.set_download(filename);
            if let Some(body) = doc.body() {
                let stop = Closure::<dyn FnMut(web_sys::Event)>::new(|e: web_sys::Event| {
                    e.stop_propagation();
                });
                let _ =
                    anchor.add_event_listener_with_callback("click", stop.as_ref().unchecked_ref());
                let _ = body.append_child(&anchor);
                anchor.click();
                let _ = anchor
                    .remove_event_listener_with_callback("click", stop.as_ref().unchecked_ref());
                anchor.remove();
            }
        }
    }
    defer_revoke_object_url(win, url);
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
    trigger_blob_download(win, doc, filename, &blob);
}

fn defer_revoke_object_url(win: &Window, url: String) {
    let revoke = Closure::once(move || {
        let _ = Url::revoke_object_url(&url);
    });
    let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
        revoke.as_ref().unchecked_ref(),
        10_000,
    );
    revoke.forget();
}

fn parse_svg_dimensions(svg: &str) -> (f64, f64) {
    let tag = svg.split('>').next().unwrap_or(svg);
    let extract = |attr: &str| -> Option<f64> {
        let needle = format!(r#" {attr}=""#);
        let rest = tag.split(&needle).nth(1)?;
        rest.split('"').next()?.parse::<f64>().ok()
    };
    let w = extract("width").unwrap_or(240.0).clamp(40.0, 2400.0);
    let h = extract("height").unwrap_or(180.0).clamp(40.0, 2400.0);
    (w, h)
}

#[derive(Clone, Copy)]
struct PngRasterSize {
    px_w: u32,
    px_h: u32,
    scale: f64,
    svg_w: f64,
    svg_h: f64,
}

fn compute_png_raster_size(svg: &str) -> PngRasterSize {
    let (svg_w, svg_h) = parse_svg_dimensions(svg);
    let scale = (3.0_f64)
        .min(4096.0 / svg_w.max(1.0))
        .min(4096.0 / svg_h.max(1.0))
        .max(1.0);
    PngRasterSize {
        px_w: (svg_w * scale).round().max(1.0) as u32,
        px_h: (svg_h * scale).round().max(1.0) as u32,
        scale,
        svg_w,
        svg_h,
    }
}

fn reject_with_message(reject: &Function, msg: &str) {
    let _ = reject.call1(&JsValue::UNDEFINED, &JsValue::from_str(msg));
}

fn rasterize_loaded_svg_to_blob(
    doc: &Document,
    img: &web_sys::HtmlImageElement,
    size: PngRasterSize,
    resolve: Function,
    reject: Function,
) {
    let Ok(el) = doc.create_element("canvas") else {
        reject_with_message(&reject, "Failed to create offscreen canvas");
        return;
    };
    let Ok(canvas) = el.dyn_into::<web_sys::HtmlCanvasElement>() else {
        reject_with_message(&reject, "Offscreen element is not a canvas");
        return;
    };
    canvas.set_width(size.px_w);
    canvas.set_height(size.px_h);
    let Ok(Some(ctx_obj)) = canvas.get_context("2d") else {
        reject_with_message(&reject, "Failed to acquire 2D canvas context");
        return;
    };
    let Ok(ctx) = ctx_obj.dyn_into::<web_sys::CanvasRenderingContext2d>() else {
        reject_with_message(&reject, "Invalid 2D canvas context");
        return;
    };
    ctx.clear_rect(0.0, 0.0, f64::from(size.px_w), f64::from(size.px_h));
    if ctx.scale(size.scale, size.scale).is_err()
        || ctx
            .draw_image_with_html_image_element_and_dw_and_dh(img, 0.0, 0.0, size.svg_w, size.svg_h)
            .is_err()
    {
        reject_with_message(&reject, "Failed to draw SVG onto offscreen canvas");
        return;
    }
    let rej_blob = reject.clone();
    let blob_cb = Closure::once(move |blob_opt: Option<Blob>| {
        if let Some(png_blob) = blob_opt {
            let _ = resolve.call1(&JsValue::UNDEFINED, png_blob.as_ref());
        } else {
            reject_with_message(&rej_blob, "Canvas PNG encoding returned empty blob");
        }
    });
    if let Err(err) = canvas.to_blob_with_type(blob_cb.as_ref().unchecked_ref(), "image/png") {
        let _ = reject.call1(&JsValue::UNDEFINED, &err);
    }
    blob_cb.forget();
}

fn svg_to_png_blob_promise(doc: &Document, svg: &str) -> Promise {
    let size = compute_png_raster_size(svg);
    let doc_c = doc.clone();
    let svg_owned = svg.to_owned();
    Promise::new(&mut move |resolve, reject| {
        let parts = Array::of1(&JsValue::from_str(&svg_owned));
        let props = BlobPropertyBag::new();
        props.set_type("image/svg+xml;charset=utf-8");
        let Ok(svg_blob) = Blob::new_with_str_sequence_and_options(&parts, &props) else {
            reject_with_message(&reject, "Failed to allocate SVG blob");
            return;
        };
        let Ok(svg_url) = Url::create_object_url_with_blob(&svg_blob) else {
            reject_with_message(&reject, "Failed to create SVG object URL");
            return;
        };
        let Ok(img) = web_sys::HtmlImageElement::new() else {
            let _ = Url::revoke_object_url(&svg_url);
            reject_with_message(&reject, "Failed to create SVG image decoder");
            return;
        };

        let img_c = img.clone();
        let doc_ok = doc_c.clone();
        let url_ok = svg_url.clone();
        let res_ok = resolve.clone();
        let rej_ok = reject.clone();
        let on_load = Closure::once(move || {
            img_c.set_onload(None);
            img_c.set_onerror(None);
            let _ = Url::revoke_object_url(&url_ok);
            rasterize_loaded_svg_to_blob(&doc_ok, &img_c, size, res_ok, rej_ok);
        });

        let img_err = img.clone();
        let url_err = svg_url.clone();
        let rej_err = reject;
        let on_err = Closure::once(move || {
            img_err.set_onload(None);
            img_err.set_onerror(None);
            let _ = Url::revoke_object_url(&url_err);
            reject_with_message(&rej_err, "Failed to decode SVG for PNG export");
        });
        img.set_onload(Some(on_load.as_ref().unchecked_ref()));
        img.set_onerror(Some(on_err.as_ref().unchecked_ref()));
        on_load.forget();
        on_err.forget();
        img.set_src(&svg_url);
    })
}

fn format_js_error(val: &JsValue, fallback: &str) -> String {
    if let Some(s) = val.as_string().filter(|s| !s.trim().is_empty()) {
        return s;
    }
    if let Some(msg) = Reflect::get(val, &JsValue::from_str("message"))
        .ok()
        .and_then(|v| v.as_string())
        .filter(|s| !s.trim().is_empty())
    {
        return msg;
    }
    fallback.to_owned()
}

fn start_clipboard_png_write(win: &Window, blob_promise: &Promise) -> Result<Promise, String> {
    let ci_ctor = Reflect::get(win.as_ref(), &JsValue::from_str("ClipboardItem"))
        .ok()
        .and_then(|v| v.dyn_into::<Function>().ok())
        .ok_or_else(|| "ClipboardItem API is unavailable".to_owned())?;
    let map = Object::new();
    Reflect::set(&map, &JsValue::from_str("image/png"), blob_promise.as_ref())
        .map_err(|_| "Failed to prepare image/png clipboard payload".to_owned())?;
    let item = Reflect::construct(&ci_ctor, &Array::of1(&map))
        .map_err(|err| format_js_error(&err, "Failed to construct image/png ClipboardItem"))?;
    let clip = win.navigator().clipboard();
    if clip.is_undefined() || clip.is_null() {
        return Err("Clipboard API is unavailable in this context".to_owned());
    }
    let write_fn = Reflect::get(clip.as_ref(), &JsValue::from_str("write"))
        .ok()
        .and_then(|v| v.dyn_into::<Function>().ok())
        .ok_or_else(|| "navigator.clipboard.write is unavailable".to_owned())?;
    let promise_val = write_fn
        .call1(clip.as_ref(), &Array::of1(&item))
        .map_err(|err| format_js_error(&err, "Clipboard image write failed"))?;
    promise_val
        .dyn_into::<Promise>()
        .map_err(|_| "navigator.clipboard.write did not return a Promise".to_owned())
}

/// Rasterize a tightly-cropped SVG onto a 3x HiDPI transparent offscreen canvas and either
/// copy a real `image/png` `ClipboardItem` (using a Promise-backed `ClipboardItem` inside
/// the synchronous user activation) or download a crisp PNG file.
pub(super) fn export_svg_as_png(
    win: &Window,
    doc: &Document,
    svg: &str,
    filename: &str,
    copy_to_clipboard: bool,
    copied_toast: &str,
) {
    let blob_promise = svg_to_png_blob_promise(doc, svg);
    if copy_to_clipboard {
        match start_clipboard_png_write(win, &blob_promise) {
            Ok(write_promise) => {
                let doc_ok = doc.clone();
                let win_ok = win.clone();
                let ok_msg = copied_toast.to_owned();
                let on_ok = Closure::once(move |_: JsValue| {
                    show_toast(&doc_ok, &win_ok, &ok_msg);
                });
                let doc_err = doc.clone();
                let win_err = win.clone();
                let on_err = Closure::once(move |err: JsValue| {
                    let msg = format_js_error(&err, "Clipboard image write was rejected");
                    show_toast(&doc_err, &win_err, &format!("Copy PNG failed: {msg}"));
                });
                let _ = write_promise.then2(&on_ok, &on_err);
                on_ok.forget();
                on_err.forget();
            }
            Err(msg) => {
                show_toast(doc, win, &format!("Copy PNG failed: {msg}"));
            }
        }
        return;
    }

    let win_ok = win.clone();
    let doc_ok = doc.clone();
    let fname = filename.to_owned();
    let on_ok = Closure::once(move |blob_val: JsValue| {
        if let Ok(blob) = blob_val.dyn_into::<Blob>() {
            trigger_blob_download(&win_ok, &doc_ok, &fname, &blob);
            show_toast(&doc_ok, &win_ok, &format!("Saved {fname}"));
        }
    });
    let win_err = win.clone();
    let doc_err = doc.clone();
    let on_err = Closure::once(move |err: JsValue| {
        let msg = format_js_error(&err, "Failed to render PNG image");
        show_toast(&doc_err, &win_err, &format!("Save PNG failed: {msg}"));
    });
    let _ = blob_promise.then2(&on_ok, &on_err);
    on_ok.forget();
    on_err.forget();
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
