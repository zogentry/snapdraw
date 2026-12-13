#![deny(clippy::all)]
#![forbid(unsafe_code)]

pub mod examples;
pub mod theme;

pub const DEFAULT_SAVE_FILENAME: &str = "snapdraw-scene.snapdraw";

/// Normalize a user-provided `.snapdraw` filename:
/// trim whitespace, strip `/` and `\` path separators, fall back to
/// `"snapdraw-scene"` if empty, and append `.snapdraw` unless it already
/// ends with `.snapdraw` or `.json` (case-insensitive).
#[must_use]
pub fn normalize_save_filename(raw: &str) -> String {
    let stripped: String = raw
        .trim()
        .chars()
        .filter(|&c| c != '/' && c != '\\')
        .collect();
    let trimmed = stripped.trim();
    let base = if trimmed.is_empty() {
        "snapdraw-scene"
    } else {
        trimmed
    };
    let lower = base.to_ascii_lowercase();
    if lower.ends_with(".snapdraw") || lower.ends_with(".json") {
        base.to_owned()
    } else {
        format!("{base}.snapdraw")
    }
}

#[cfg(target_arch = "wasm32")]
mod web_app {
    use crate::examples::{build_example_scene, ExamplePicker};
    use crate::theme::{
        apply_theme_vars, ensure_shell_styles, normalize_theme_mode, system_prefers_dark,
        ThemeSwitcher,
    };
    use js_sys::{Array, Reflect, JSON};
    use serde_json::Value;
    use snapdraw_drawer::{DrawerOptions, SnapChemDrawer};
    use snapdraw_ui_primitives::ui::icons::{
        render_svg_class, render_svg_icon, ICON_FLOPPY_DISK, ICON_FOLDER_OPEN, ICON_GITHUB_LOGO,
        ICON_SNAPCHEM_TREE,
    };
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use wasm_bindgen::{prelude::*, JsCast};
    use web_sys::{
        Blob, BlobPropertyBag, Document, Element, Event, FileReader, HtmlAnchorElement,
        HtmlButtonElement, HtmlElement, HtmlInputElement, KeyboardEvent, Storage, Url,
        UrlSearchParams, Window,
    };

    const SCENE_STORAGE_KEY: &str = "snapdraw.scene.v3";
    const THEME_STORAGE_KEY: &str = "snapdraw.theme";

    fn local_storage(win: &Window) -> Option<Storage> {
        win.local_storage().ok().flatten()
    }

    fn query_param_is_truthy(win: &Window, name: &str) -> bool {
        let Ok(search) = win.location().search() else {
            return false;
        };
        let Ok(params) = UrlSearchParams::new_with_str(&search) else {
            return false;
        };
        matches!(params.get(name).as_deref(), Some("1" | "true" | "yes"))
    }

    fn download_text_file(doc: &Document, filename: &str, mime: &str, content: &str) {
        let parts = Array::new();
        parts.push(&JsValue::from_str(content));
        let bag = BlobPropertyBag::new();
        bag.set_type(mime);
        let Ok(blob) = Blob::new_with_str_sequence_and_options(&parts, &bag) else {
            return;
        };
        let Ok(url) = Url::create_object_url_with_blob(&blob) else {
            return;
        };
        if let Ok(el) = doc.create_element("a") {
            if let Ok(a) = el.dyn_into::<HtmlAnchorElement>() {
                a.set_href(&url);
                a.set_download(filename);
                a.set_attribute("style", "display:none").ok();
                if let Some(body) = doc.body() {
                    let _ = body.append_child(&a);
                    a.click();
                    let _ = body.remove_child(&a);
                }
            }
        }
        if let Some(win) = web_sys::window() {
            let revoke = Closure::once(move || {
                let _ = Url::revoke_object_url(&url);
            });
            let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
                revoke.as_ref().unchecked_ref(),
                10_000,
            );
            revoke.forget();
        } else {
            let _ = Url::revoke_object_url(&url);
        }
    }

    fn apply_theme_mode(drawer: &SnapChemDrawer, win: &Window, raw_id: &str) -> bool {
        let mode = normalize_theme_mode(raw_id);
        drawer.set_system_prefers_dark(system_prefers_dark());
        if drawer.set_theme(mode).is_ok() {
            if let Some(ls) = local_storage(win) {
                let _ = ls.set_item(THEME_STORAGE_KEY, mode);
            }
            true
        } else {
            false
        }
    }

    fn serde_to_js(value: &Value) -> JsValue {
        serde_json::to_string(value)
            .ok()
            .and_then(|s| JSON::parse(&s).ok())
            .unwrap_or(JsValue::NULL)
    }

    fn js_to_serde(val: &JsValue) -> Value {
        if val.is_undefined() || val.is_null() {
            return Value::Object(serde_json::Map::new());
        }
        JSON::stringify(val)
            .ok()
            .and_then(|s| s.as_string())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| Value::Object(serde_json::Map::new()))
    }

    fn install_window_bridge(
        win: &Window,
        drawer: SnapChemDrawer,
        theme_ui: ThemeSwitcher,
        example_ui: ExamplePicker,
        suppress_save: Rc<Cell<bool>>,
    ) -> Result<(), JsValue> {
        let obj = js_sys::Object::new();
        Reflect::set(&obj, &JsValue::from_str("ready"), &JsValue::TRUE)?;

        {
            let d = drawer.clone();
            let cb = Closure::wrap(Box::new(move |command: String, args: JsValue| {
                let res = d.execute_drawer_command(&command, js_to_serde(&args));
                serde_to_js(&serde_json::to_value(res).unwrap_or(Value::Null))
            }) as Box<dyn FnMut(String, JsValue) -> JsValue>);
            Reflect::set(&obj, &JsValue::from_str("execute"), cb.as_ref())?;
            cb.forget();
        }
        {
            let d = drawer.clone();
            let cb = Closure::wrap(Box::new(move || {
                serde_to_js(&serde_json::to_value(d.drawer_manifest()).unwrap_or(Value::Null))
            }) as Box<dyn FnMut() -> JsValue>);
            Reflect::set(&obj, &JsValue::from_str("manifest"), cb.as_ref())?;
            cb.forget();
        }
        {
            let d = drawer.clone();
            let cb =
                Closure::wrap(Box::new(move || serde_to_js(&d.snapshot_json()))
                    as Box<dyn FnMut() -> JsValue>);
            Reflect::set(&obj, &JsValue::from_str("snapshot"), cb.as_ref())?;
            cb.forget();
        }
        {
            let d = drawer.clone();
            let cb = Closure::wrap(Box::new(move || {
                serde_to_js(&serde_json::to_value(d.hover_summary()).unwrap_or(Value::Null))
            }) as Box<dyn FnMut() -> JsValue>);
            Reflect::set(&obj, &JsValue::from_str("hover"), cb.as_ref())?;
            cb.forget();
        }
        {
            let d = drawer.clone();
            let cb = Closure::wrap(Box::new(move |raw: String| match d.import_v3(&raw) {
                Ok(()) => JsValue::TRUE,
                Err(err) => {
                    web_sys::console::error_1(&JsValue::from_str(&err.to_string()));
                    JsValue::FALSE
                }
            }) as Box<dyn FnMut(String) -> JsValue>);
            Reflect::set(&obj, &JsValue::from_str("importV3"), cb.as_ref())?;
            cb.forget();
        }
        {
            let d = drawer.clone();
            let cb = Closure::wrap(Box::new(move || match d.export_v3() {
                Ok(v3) => JsValue::from_str(&v3),
                Err(_) => JsValue::from_str("{}"),
            }) as Box<dyn FnMut() -> JsValue>);
            Reflect::set(&obj, &JsValue::from_str("exportV3"), cb.as_ref())?;
            cb.forget();
        }
        {
            let d = drawer.clone();
            let tui = theme_ui;
            let w = win.clone();
            let cb = Closure::wrap(Box::new(move |id: String| {
                if apply_theme_mode(&d, &w, &id) {
                    tui.sync_active(&d.theme_mode());
                    JsValue::TRUE
                } else {
                    JsValue::FALSE
                }
            }) as Box<dyn FnMut(String) -> JsValue>);
            Reflect::set(&obj, &JsValue::from_str("setTheme"), cb.as_ref())?;
            cb.forget();
        }
        {
            let d = drawer.clone();
            let cb = Closure::wrap(Box::new(move || {
                let arr = Array::new();
                for id in d.list_themes() {
                    arr.push(&JsValue::from_str(&id));
                }
                arr.push(&JsValue::from_str("system"));
                arr.into()
            }) as Box<dyn FnMut() -> JsValue>);
            Reflect::set(&obj, &JsValue::from_str("listThemes"), cb.as_ref())?;
            cb.forget();
        }
        {
            let d = drawer.clone();
            let cb = Closure::wrap(Box::new(move |tool: String| d.set_tool(&tool).is_ok())
                as Box<dyn FnMut(String) -> bool>);
            Reflect::set(&obj, &JsValue::from_str("setTool"), cb.as_ref())?;
            cb.forget();
        }
        {
            let d = drawer.clone();
            let cb = Closure::wrap(Box::new(move || {
                d.render_now();
            }) as Box<dyn FnMut()>);
            Reflect::set(&obj, &JsValue::from_str("renderNow"), cb.as_ref())?;
            cb.forget();
        }
        {
            let d = drawer.clone();
            let ex_ui = example_ui;
            let sup = suppress_save.clone();
            let cb = Closure::wrap(Box::new(move |id: String| {
                if let Some(scene) = build_example_scene(&id) {
                    sup.set(true);
                    d.load_scene(scene, true, true);
                    d.zoom_to_fit_max(1.0);
                    d.render_now();
                    sup.set(false);
                    ex_ui.sync_active(Some(&id));
                    true
                } else {
                    false
                }
            }) as Box<dyn FnMut(String) -> bool>);
            Reflect::set(&obj, &JsValue::from_str("loadExample"), cb.as_ref())?;
            cb.forget();
        }
        {
            let d = drawer.clone();
            let cb = Closure::wrap(Box::new(move || d.export_svg()) as Box<dyn FnMut() -> String>);
            Reflect::set(&obj, &JsValue::from_str("exportSvg"), cb.as_ref())?;
            cb.forget();
        }
        {
            let d = drawer.clone();
            let cb =
                Closure::wrap(Box::new(move || d.export_smiles()) as Box<dyn FnMut() -> String>);
            Reflect::set(&obj, &JsValue::from_str("exportSmiles"), cb.as_ref())?;
            cb.forget();
        }
        {
            let d = drawer.clone();
            let cb = Closure::wrap(Box::new(move || d.export_mol()) as Box<dyn FnMut() -> String>);
            Reflect::set(&obj, &JsValue::from_str("exportMol"), cb.as_ref())?;
            cb.forget();
        }
        {
            let d = drawer.clone();
            let cb = Closure::wrap(Box::new(move || d.export_sdf()) as Box<dyn FnMut() -> String>);
            Reflect::set(&obj, &JsValue::from_str("exportSdf"), cb.as_ref())?;
            cb.forget();
        }
        {
            let d = drawer;
            let cb = Closure::wrap(Box::new(move || d.export_cdxml().unwrap_or_default())
                as Box<dyn FnMut() -> String>);
            Reflect::set(&obj, &JsValue::from_str("exportCdxml"), cb.as_ref())?;
            cb.forget();
        }

        Reflect::set(win.as_ref(), &JsValue::from_str("snapdraw"), &obj)?;
        Ok(())
    }

    fn wire_header_menus(
        win: &Window,
        doc: &Document,
        header: &Element,
        drawer: &SnapChemDrawer,
        theme_ui: &ThemeSwitcher,
        example_ui: &ExamplePicker,
        suppress_save: &Rc<Cell<bool>>,
    ) -> Result<(), JsValue> {
        {
            let tui = theme_ui.clone();
            let eui = example_ui.clone();
            let w = win.clone();
            let cb = Closure::wrap(Box::new(move |_: Event| {
                let next = !tui.is_open();
                if next && eui.is_open() {
                    eui.set_open(&w, false);
                }
                tui.set_open(&w, next);
            }) as Box<dyn FnMut(Event)>);
            theme_ui
                .trigger_btn
                .add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }
        {
            let tui = theme_ui.clone();
            let eui = example_ui.clone();
            let w = win.clone();
            let cb = Closure::wrap(Box::new(move |_: Event| {
                let next = !eui.is_open();
                if next && tui.is_open() {
                    tui.set_open(&w, false);
                }
                eui.set_open(&w, next);
            }) as Box<dyn FnMut(Event)>);
            example_ui
                .trigger_btn
                .add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }
        for &(mode, ref btn) in &theme_ui.items {
            let d = drawer.clone();
            let w = win.clone();
            let tui = theme_ui.clone();
            let btn_c = btn.clone();
            let cb = Closure::wrap(Box::new(move |_: Event| {
                apply_theme_mode(&d, &w, mode);
                tui.set_open(&w, false);
                let _ = btn_c.blur();
            }) as Box<dyn FnMut(Event)>);
            btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }
        for &(example_id, ref btn) in &example_ui.items {
            let d = drawer.clone();
            let w = win.clone();
            let eui = example_ui.clone();
            let sup = Rc::clone(suppress_save);
            let btn_c = btn.clone();
            let cb = Closure::wrap(Box::new(move |_: Event| {
                if let Some(scene) = build_example_scene(example_id) {
                    sup.set(true);
                    d.load_scene(scene, true, true);
                    d.zoom_to_fit_max(1.0);
                    d.render_now();
                    sup.set(false);
                    eui.sync_active(Some(example_id));
                    if example_id == "blank" {
                        if let Some(ls) = local_storage(&w) {
                            let _ = ls.remove_item(SCENE_STORAGE_KEY);
                        }
                    } else if let (Some(ls), Ok(v3)) = (local_storage(&w), d.export_v3()) {
                        let _ = ls.set_item(SCENE_STORAGE_KEY, &v3);
                    }
                }
                eui.set_open(&w, false);
                let _ = btn_c.blur();
            }) as Box<dyn FnMut(Event)>);
            btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }
        for ev_name in ["pointerdown", "click"] {
            let tui = theme_ui.clone();
            let eui = example_ui.clone();
            let w = win.clone();
            let cb = Closure::wrap(Box::new(move |ev: Event| {
                let target = ev.target();
                if tui.is_open() && !tui.contains_target(target.clone()) {
                    tui.set_open(&w, false);
                }
                if eui.is_open() && !eui.contains_target(target) {
                    eui.set_open(&w, false);
                }
            }) as Box<dyn FnMut(Event)>);
            doc.add_event_listener_with_callback_and_bool(
                ev_name,
                cb.as_ref().unchecked_ref(),
                true,
            )?;
            cb.forget();
        }
        {
            let tui = theme_ui.clone();
            let eui = example_ui.clone();
            let w = win.clone();
            let doc_c = doc.clone();
            let cb = Closure::wrap(Box::new(move |ev: Event| {
                let Ok(ke) = ev.dyn_into::<KeyboardEvent>() else {
                    return;
                };
                if ke.key() != "Escape" {
                    return;
                }
                if tui.is_open() {
                    ke.prevent_default();
                    ke.stop_propagation();
                    let focus_back = doc_c
                        .active_element()
                        .is_some_and(|el| tui.menu.contains(Some(&el)));
                    tui.set_open(&w, false);
                    if focus_back {
                        let _ = tui.trigger_btn.focus();
                    }
                }
                if eui.is_open() {
                    ke.prevent_default();
                    ke.stop_propagation();
                    let focus_back = doc_c
                        .active_element()
                        .is_some_and(|el| eui.menu.contains(Some(&el)));
                    eui.set_open(&w, false);
                    if focus_back {
                        let _ = eui.trigger_btn.focus();
                    }
                }
            }) as Box<dyn FnMut(Event)>);
            win.add_event_listener_with_callback_and_bool(
                "keydown",
                cb.as_ref().unchecked_ref(),
                true,
            )?;
            cb.forget();
        }
        {
            let tui = theme_ui.clone();
            let eui = example_ui.clone();
            let w = win.clone();
            let cb = Closure::wrap(Box::new(move |_: Event| {
                tui.reposition(&w);
                eui.reposition(&w);
            }) as Box<dyn FnMut(Event)>);
            win.add_event_listener_with_callback("resize", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }
        {
            let tui = theme_ui.clone();
            let eui = example_ui.clone();
            let w = win.clone();
            let cb = Closure::wrap(Box::new(move |_: Event| {
                tui.reposition(&w);
                eui.reposition(&w);
            }) as Box<dyn FnMut(Event)>);
            header.add_event_listener_with_callback("scroll", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }
        Ok(())
    }

    struct SaveDialogDom {
        backdrop: HtmlElement,
        form: Element,
        input: HtmlInputElement,
        cancel_btn: HtmlButtonElement,
    }

    fn build_save_dialog(doc: &Document, shell: &Element) -> Result<SaveDialogDom, JsValue> {
        let backdrop: HtmlElement = doc.create_element("div")?.dyn_into()?;
        backdrop.set_class_name("sd-save-backdrop");
        backdrop.set_attribute("data-testid", "snapdraw-save-dialog")?;
        backdrop.set_attribute("role", "dialog")?;
        backdrop.set_attribute("aria-modal", "true")?;
        backdrop.set_attribute("aria-labelledby", "snapdraw-save-title")?;
        backdrop.set_attribute("tabindex", "-1")?;
        backdrop.set_attribute("style", "display:none;")?;

        let card = doc.create_element("div")?;
        card.set_class_name("sd-save-dialog");
        backdrop.append_child(&card)?;

        let title = doc.create_element("h2")?;
        title.set_id("snapdraw-save-title");
        title.set_class_name("sd-save-title");
        title.set_text_content(Some("Save .snapdraw File"));
        card.append_child(&title)?;

        let form = doc.create_element("form")?;
        card.append_child(&form)?;

        let label = doc.create_element("label")?;
        label.set_class_name("sd-save-label");
        label.set_attribute("for", "snapdraw-save-filename")?;
        label.set_text_content(Some("Filename"));
        form.append_child(&label)?;

        let input: HtmlInputElement = doc.create_element("input")?.dyn_into()?;
        input.set_id("snapdraw-save-filename");
        input.set_type("text");
        input.set_class_name("sd-save-input");
        input.set_attribute("data-testid", "snapdraw-save-filename-input")?;
        input.set_attribute("aria-label", "Filename")?;
        input.set_attribute("autocomplete", "off")?;
        input.set_attribute("spellcheck", "false")?;
        form.append_child(&input)?;

        let hint = doc.create_element("p")?;
        hint.set_class_name("sd-save-hint");
        hint.set_text_content(Some(
            "Appends .snapdraw automatically unless .json is specified.",
        ));
        form.append_child(&hint)?;

        let actions = doc.create_element("div")?;
        actions.set_class_name("sd-save-actions");
        form.append_child(&actions)?;

        let cancel_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
        cancel_btn.set_type("button");
        cancel_btn.set_class_name("sd-save-btn");
        cancel_btn.set_attribute("data-testid", "snapdraw-save-cancel-btn")?;
        cancel_btn.set_text_content(Some("Cancel"));
        actions.append_child(&cancel_btn)?;

        let confirm_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
        confirm_btn.set_type("submit");
        confirm_btn.set_class_name("sd-save-btn sd-save-btn-primary");
        confirm_btn.set_attribute("data-testid", "snapdraw-save-confirm-btn")?;
        confirm_btn.set_text_content(Some("Save"));
        actions.append_child(&confirm_btn)?;

        shell.append_child(&backdrop)?;
        Ok(SaveDialogDom {
            backdrop,
            form,
            input,
            cancel_btn,
        })
    }

    fn wire_save_dialog(
        win: &Window,
        doc: &Document,
        save_btn: &HtmlButtonElement,
        save_dom: &SaveDialogDom,
        drawer: &SnapChemDrawer,
        last_save_filename: &Rc<RefCell<String>>,
    ) -> Result<(), JsValue> {
        {
            let backdrop = save_dom.backdrop.clone();
            let input = save_dom.input.clone();
            let last_save = Rc::clone(last_save_filename);
            let cb = Closure::wrap(Box::new(move |_: Event| {
                input.set_value(&last_save.borrow());
                let _ = backdrop.style().set_property("display", "flex");
                let _ = input.focus();
                input.select();
            }) as Box<dyn FnMut(Event)>);
            save_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        {
            let d = drawer.clone();
            let doc_c = doc.clone();
            let backdrop = save_dom.backdrop.clone();
            let input = save_dom.input.clone();
            let last_save = Rc::clone(last_save_filename);
            let btn = save_btn.clone();
            let cb = Closure::wrap(Box::new(move |e: Event| {
                e.prevent_default();
                let filename = crate::normalize_save_filename(&input.value());
                if let Ok(v3) = d.export_v3() {
                    download_text_file(&doc_c, &filename, "application/json", &v3);
                    *last_save.borrow_mut() = filename.clone();
                    let _ = backdrop.style().set_property("display", "none");
                    let _ = btn.focus();
                    d.show_toast(&format!("Saved {filename}"));
                }
            }) as Box<dyn FnMut(Event)>);
            save_dom
                .form
                .add_event_listener_with_callback("submit", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        {
            let backdrop = save_dom.backdrop.clone();
            let btn = save_btn.clone();
            let cb = Closure::wrap(Box::new(move |_: Event| {
                let _ = backdrop.style().set_property("display", "none");
                let _ = btn.focus();
            }) as Box<dyn FnMut(Event)>);
            save_dom
                .cancel_btn
                .add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        {
            let backdrop = save_dom.backdrop.clone();
            let btn = save_btn.clone();
            let cb = Closure::wrap(Box::new(move |e: Event| {
                if e.target().as_ref() == Some(backdrop.as_ref()) {
                    let _ = backdrop.style().set_property("display", "none");
                    let _ = btn.focus();
                }
            }) as Box<dyn FnMut(Event)>);
            save_dom
                .backdrop
                .add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        {
            let backdrop = save_dom.backdrop.clone();
            let btn = save_btn.clone();
            let cb = Closure::wrap(Box::new(move |e: Event| {
                let open = backdrop
                    .style()
                    .get_property_value("display")
                    .ok()
                    .is_some_and(|v| v != "none" && !v.is_empty());
                if open {
                    if let Some(ke) = e.dyn_ref::<KeyboardEvent>() {
                        if ke.key() == "Escape" {
                            ke.prevent_default();
                            ke.stop_propagation();
                            ke.stop_immediate_propagation();
                            let _ = backdrop.style().set_property("display", "none");
                            let _ = btn.focus();
                        }
                    }
                }
            }) as Box<dyn FnMut(Event)>);
            win.add_event_listener_with_callback_and_bool(
                "keydown",
                cb.as_ref().unchecked_ref(),
                true,
            )?;
            cb.forget();
        }
        Ok(())
    }

    #[wasm_bindgen]
    pub fn boot_snapdraw() -> Result<(), JsValue> {
        let win = web_sys::window().ok_or_else(|| JsValue::from_str("No window"))?;
        let doc = win
            .document()
            .ok_or_else(|| JsValue::from_str("No document"))?;
        let root = doc
            .get_element_by_id("root")
            .ok_or_else(|| JsValue::from_str("Missing #root mount element"))?;
        root.set_inner_html("");
        ensure_shell_styles(&doc);

        let shell: HtmlElement = doc.create_element("div")?.dyn_into()?;
        shell.set_class_name("sd-shell");
        root.append_child(&shell)?;

        let header = doc.create_element("header")?;
        header.set_class_name("sd-header");
        header.set_attribute("data-testid", "snapdraw-header")?;
        shell.append_child(&header)?;

        let brand = doc.create_element("div")?;
        brand.set_class_name("sd-brand");
        brand.set_inner_html(&render_svg_class(ICON_SNAPCHEM_TREE, ""));
        let brand_lbl = doc.create_element("span")?;
        brand_lbl.set_text_content(Some("SnapDraw"));
        brand.append_child(&brand_lbl)?;
        header.append_child(&brand)?;

        let controls = doc.create_element("div")?;
        controls.set_class_name("sd-controls");
        header.append_child(&controls)?;

        let example_ui = ExamplePicker::mount(&doc, &controls, None)?;

        let file_input: HtmlInputElement = doc.create_element("input")?.dyn_into()?;
        file_input.set_type("file");
        file_input.set_accept(".snapdraw,.json,.mol,.sdf,.cdxml,.smi");
        file_input.set_attribute("style", "display:none")?;
        file_input.set_attribute("data-testid", "snapdraw-file-input")?;
        controls.append_child(&file_input)?;

        let open_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
        open_btn.set_type("button");
        open_btn.set_class_name("sd-icon-btn");
        open_btn.set_attribute("data-testid", "snapdraw-open-btn")?;
        open_btn.set_attribute("title", "Open file (.snapdraw, .mol, .sdf, .cdxml, .smi)")?;
        open_btn.set_attribute("aria-label", "Open file")?;
        open_btn.set_inner_html(&render_svg_icon(ICON_FOLDER_OPEN, 18));
        controls.append_child(&open_btn)?;

        let save_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
        save_btn.set_type("button");
        save_btn.set_class_name("sd-icon-btn");
        save_btn.set_attribute("data-testid", "snapdraw-save-btn")?;
        save_btn.set_attribute("title", "Save .snapdraw")?;
        save_btn.set_attribute("aria-label", "Save .snapdraw")?;
        save_btn.set_attribute("aria-haspopup", "dialog")?;
        save_btn.set_inner_html(&render_svg_icon(ICON_FLOPPY_DISK, 18));
        controls.append_child(&save_btn)?;

        let saved_theme = local_storage(&win)
            .and_then(|s| s.get_item(THEME_STORAGE_KEY).ok().flatten())
            .map(|t| normalize_theme_mode(&t).to_owned())
            .unwrap_or_else(|| "light".to_owned());

        let theme_ui = ThemeSwitcher::mount(&doc, &controls, &saved_theme)?;

        let gh_link = doc.create_element("a")?;
        gh_link.set_class_name("sd-icon-btn");
        gh_link.set_attribute("data-testid", "snapdraw-github-link")?;
        gh_link.set_attribute("href", "https://github.com/zogentry/snapdraw")?;
        gh_link.set_attribute("target", "_blank")?;
        gh_link.set_attribute("rel", "noopener noreferrer")?;
        gh_link.set_attribute("title", "View on GitHub")?;
        gh_link.set_attribute("aria-label", "SnapDraw on GitHub")?;
        gh_link.set_inner_html(&render_svg_icon(ICON_GITHUB_LOGO, 18));
        controls.append_child(&gh_link)?;

        let stage = doc.create_element("main")?;
        stage.set_class_name("sd-stage");
        shell.append_child(&stage)?;

        let drawer_host = doc.create_element("div")?;
        drawer_host.set_class_name("sd-drawer-host");
        stage.append_child(&drawer_host)?;

        let save_dom = build_save_dialog(&doc, &shell)?;
        let last_save_filename = Rc::new(RefCell::new(crate::DEFAULT_SAVE_FILENAME.to_owned()));

        let drawer = SnapChemDrawer::new(DrawerOptions {
            initial_theme_id: saved_theme.clone(),
            ..DrawerOptions::default()
        });
        drawer.set_system_prefers_dark(system_prefers_dark());
        drawer
            .mount(&drawer_host)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;

        theme_ui.sync_active(&drawer.theme_mode());
        apply_theme_vars(&doc, &drawer.active_theme());

        let suppress_save = Rc::new(Cell::new(true));

        // Initial scene restore unless `?blank=1` is requested
        let start_blank = query_param_is_truthy(&win, "blank");
        if start_blank {
            example_ui.sync_active(Some("blank"));
        } else if let Some(saved_v3) =
            local_storage(&win).and_then(|s| s.get_item(SCENE_STORAGE_KEY).ok().flatten())
        {
            if drawer.import_v3(&saved_v3).is_ok() {
                drawer.render_now();
                example_ui.sync_active(None);
            }
        } else if let Some(caffeine) = build_example_scene("caffeine") {
            drawer.load_scene(caffeine, true, false);
            drawer.zoom_to_fit_max(1.0);
            drawer.render_now();
            example_ui.sync_active(Some("caffeine"));
        }
        suppress_save.set(false);

        // Persist scene changes locally in localStorage
        {
            let d = drawer.clone();
            let w = win.clone();
            let sup = suppress_save.clone();
            drawer.on_scene_change(move |_| {
                if sup.get() {
                    return;
                }
                if let (Some(ls), Ok(v3)) = (local_storage(&w), d.export_v3()) {
                    let _ = ls.set_item(SCENE_STORAGE_KEY, &v3);
                }
            });
        }

        // Sync theme switcher UI + document variables on theme change
        {
            let doc_c = doc.clone();
            let d_c = drawer.clone();
            let tui = theme_ui.clone();
            drawer.on_theme_change(move |active| {
                apply_theme_vars(&doc_c, active);
                tui.sync_active(&d_c.theme_mode());
            });
        }

        // Open button + file input handler
        {
            let fi = file_input.clone();
            let cb = Closure::wrap(Box::new(move |_: Event| {
                fi.click();
            }) as Box<dyn FnMut(Event)>);
            open_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }
        {
            let d = drawer.clone();
            let fi = file_input.clone();
            let w = win.clone();
            let ex_ui = example_ui.clone();
            let last_save_c = Rc::clone(&last_save_filename);
            let sup = Rc::clone(&suppress_save);
            let cb = Closure::wrap(Box::new(move |_: Event| {
                let Some(files) = fi.files() else { return };
                let Some(file) = files.item(0) else { return };
                let file_name = file.name();
                let Ok(reader) = FileReader::new() else {
                    return;
                };
                let reader_c = reader.clone();
                let d_c = d.clone();
                let w_c = w.clone();
                let ex_c = ex_ui.clone();
                let last_c = Rc::clone(&last_save_c);
                let sup_c = Rc::clone(&sup);
                let onload = Closure::wrap(Box::new(move |_: Event| {
                    let Some(text) = reader_c.result().ok().and_then(|res| res.as_string()) else {
                        return;
                    };
                    sup_c.set(true);
                    let imported = d_c.import_text_auto(&text, Some(&file_name), true).is_ok()
                        || d_c.import_v3(&text).is_ok();
                    if imported {
                        d_c.select_atoms(&[]);
                        d_c.zoom_to_fit_max(1.0);
                        d_c.render_now();
                        ex_c.sync_active(None);
                        if let (Some(ls), Ok(v3)) = (local_storage(&w_c), d_c.export_v3()) {
                            let _ = ls.set_item(SCENE_STORAGE_KEY, &v3);
                        }
                        let lower = file_name.to_ascii_lowercase();
                        if lower.ends_with(".snapdraw") || lower.ends_with(".json") {
                            *last_c.borrow_mut() = crate::normalize_save_filename(&file_name);
                        }
                        d_c.show_toast(&format!("Opened {file_name}"));
                    } else {
                        d_c.show_toast(&format!("Could not open {file_name}"));
                    }
                    sup_c.set(false);
                }) as Box<dyn FnMut(Event)>);
                reader.set_onload(Some(onload.as_ref().unchecked_ref()));
                onload.forget();
                let _ = reader.read_as_text(&file);
                fi.set_value("");
            }) as Box<dyn FnMut(Event)>);
            file_input.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }

        // Named Save .snapdraw dialog handler
        wire_save_dialog(
            &win,
            &doc,
            &save_btn,
            &save_dom,
            &drawer,
            &last_save_filename,
        )?;

        wire_header_menus(
            &win,
            &doc,
            &header,
            &drawer,
            &theme_ui,
            &example_ui,
            &suppress_save,
        )?;

        // System dark mode listener
        if let Ok(Some(mql)) = win.match_media("(prefers-color-scheme: dark)") {
            let d = drawer.clone();
            let cb = Closure::wrap(Box::new(move |_: Event| {
                d.set_system_prefers_dark(system_prefers_dark());
            }) as Box<dyn FnMut(Event)>);
            let _ = mql.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref());
            cb.forget();
        }

        install_window_bridge(&win, drawer, theme_ui, example_ui, suppress_save)?;
        Ok(())
    }
}

#[cfg(target_arch = "wasm32")]
pub use web_app::boot_snapdraw;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_save_filename_handles_whitespace_separators_defaults_and_extensions() {
        assert_eq!(normalize_save_filename(""), "snapdraw-scene.snapdraw");
        assert_eq!(
            normalize_save_filename("   \t  "),
            "snapdraw-scene.snapdraw"
        );
        assert_eq!(
            normalize_save_filename("///\\\\\\"),
            "snapdraw-scene.snapdraw"
        );
        assert_eq!(
            normalize_save_filename("  my-reaction  "),
            "my-reaction.snapdraw"
        );
        assert_eq!(
            normalize_save_filename("dir/sub\\my-reaction"),
            "dirsubmy-reaction.snapdraw"
        );
        assert_eq!(
            normalize_save_filename("aspirin.snapdraw"),
            "aspirin.snapdraw"
        );
        assert_eq!(
            normalize_save_filename("aspirin.SNAPDRAW"),
            "aspirin.SNAPDRAW"
        );
        assert_eq!(normalize_save_filename("aspirin.json"), "aspirin.json");
        assert_eq!(normalize_save_filename("aspirin.JSON"), "aspirin.JSON");
        assert_eq!(
            normalize_save_filename("step.1.product"),
            "step.1.product.snapdraw"
        );
    }
}
