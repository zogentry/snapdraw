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

pub(super) fn copy_text_to_clipboard(win: &Window, text: &str) {
    let clip = win.navigator().clipboard();
    let _ = clip.write_text(text);
}

pub(super) fn download_text_file(doc: &Document, filename: &str, mime: &str, content: &str) {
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
    let _ = Url::revoke_object_url(&url);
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
