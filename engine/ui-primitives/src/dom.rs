//! Shared DOM builder primitives, RAII `Listener` wrapper, theme stylesheet,
//! callback types, and pure formatting/validation helpers.

use std::fmt;
use std::rc::Rc;

/// Typed error returned by `snapchem-views` constructors and state updates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewError {
    message: String,
}

impl ViewError {
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for ViewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ViewError {}

#[cfg(target_arch = "wasm32")]
impl From<wasm_bindgen::JsValue> for ViewError {
    fn from(value: wasm_bindgen::JsValue) -> Self {
        let msg = value
            .as_string()
            .or_else(|| {
                js_sys::JSON::stringify(&value)
                    .ok()
                    .and_then(|s| s.as_string())
            })
            .unwrap_or_else(|| "Browser DOM error".to_owned());
        Self { message: msg }
    }
}

#[cfg(target_arch = "wasm32")]
impl From<ViewError> for wasm_bindgen::JsValue {
    fn from(err: ViewError) -> Self {
        wasm_bindgen::JsValue::from_str(&err.message)
    }
}

pub type ViewResult<T> = Result<T, ViewError>;

pub type Callback0 = Rc<dyn Fn()>;
pub type Callback1<A> = Rc<dyn Fn(A)>;
pub type Callback2<A, B> = Rc<dyn Fn(A, B)>;

#[must_use]
pub fn noop0() -> Callback0 {
    Rc::new(|| {})
}

#[must_use]
pub fn noop1<A: 'static>() -> Callback1<A> {
    Rc::new(|_| {})
}

#[must_use]
pub fn noop2<A: 'static, B: 'static>() -> Callback2<A, B> {
    Rc::new(|_, _| {})
}

/// Parses a serialized JSON state DTO into a strongly typed view model.
pub fn parse_view_json<T: serde::de::DeserializeOwned>(json: &str) -> ViewResult<T> {
    serde_json::from_str(json).map_err(|e| ViewError::new(format!("Invalid view JSON: {e}")))
}

/// Serializes a strongly typed view model or draft DTO into JSON.
pub fn to_view_json<T: serde::Serialize>(value: &T) -> ViewResult<String> {
    serde_json::to_string(value)
        .map_err(|e| ViewError::new(format!("Failed to serialize view JSON: {e}")))
}

/// Strips any optional `sha256:` prefix and lowercases hexadecimal digests.
#[must_use]
pub fn normalize_hex_digest(raw: &str) -> String {
    let trimmed = raw.trim();
    trimmed
        .strip_prefix("sha256:")
        .or_else(|| trimmed.strip_prefix("SHA256:"))
        .unwrap_or(trimmed)
        .to_ascii_lowercase()
}

/// Abbreviates long hexadecimal digests/IDs while keeping small values intact.
#[must_use]
pub fn truncate_hash(hash: &str, prefix_len: usize, suffix_len: usize) -> String {
    let clean = hash.trim();
    let total_chars = clean.chars().count();
    if total_chars <= prefix_len.saturating_add(suffix_len).saturating_add(1) {
        return clean.to_owned();
    }
    let prefix: String = clean.chars().take(prefix_len).collect();
    let suffix: String = clean
        .chars()
        .rev()
        .take(suffix_len)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{prefix}\u{2026}{suffix}")
}

/// Formats byte counts into human-readable units (`B`, `KB`, `MB`, `GB`).
#[must_use]
pub fn format_byte_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}

/// Static audit helper ensuring stylesheets avoid hardcoded white/black literals.
#[must_use]
pub fn contains_hardcoded_bw_color(css: &str) -> bool {
    let lower = css.to_ascii_lowercase();
    let forbidden_tokens = [
        "#fff",
        "#ffffff",
        "#000",
        "#000000",
        "rgb(255",
        "rgba(255",
        "rgb(0,0,0",
        "rgb(0, 0, 0",
        "rgba(0,0,0",
        "rgba(0, 0, 0",
        ": white",
        ":white",
        ": black",
        ":black",
    ];
    forbidden_tokens.iter().any(|tok| lower.contains(tok))
}

#[cfg(target_arch = "wasm32")]
pub mod web {
    use super::*;
    use wasm_bindgen::{prelude::*, JsCast};
    use web_sys::{
        Document, Element, Event, EventTarget, HtmlButtonElement, HtmlElement, HtmlInputElement,
        HtmlTextAreaElement,
    };

    const STYLE_ELEMENT_ID: &str = "snapchem-views-styles";

    /// RAII DOM event listener modeled after `web-ui/src/dom_listener.rs`.
    /// Removes the registered browser listener automatically when dropped.
    pub struct Listener {
        node: EventTarget,
        name: &'static str,
        capture: bool,
        callback: Closure<dyn Fn(Event)>,
        detached: bool,
    }

    impl Listener {
        pub fn attach(
            node: &EventTarget,
            name: &'static str,
            handler: impl Fn(Event) -> ViewResult<()> + 'static,
        ) -> ViewResult<Self> {
            Self::with_capture(node, name, false, handler)
        }

        pub fn capture(
            node: &EventTarget,
            name: &'static str,
            handler: impl Fn(Event) -> ViewResult<()> + 'static,
        ) -> ViewResult<Self> {
            Self::with_capture(node, name, true, handler)
        }

        fn with_capture(
            node: &EventTarget,
            name: &'static str,
            capture: bool,
            handler: impl Fn(Event) -> ViewResult<()> + 'static,
        ) -> ViewResult<Self> {
            let callback = Closure::wrap(Box::new(move |event: Event| {
                if let Err(err) = handler(event) {
                    wasm_bindgen::throw_val(JsValue::from(err));
                }
            }) as Box<dyn Fn(Event)>);
            node.add_event_listener_with_callback_and_bool(
                name,
                callback.as_ref().unchecked_ref(),
                capture,
            )?;
            Ok(Self {
                node: node.clone(),
                name,
                capture,
                callback,
                detached: false,
            })
        }

        pub fn detach(&mut self) {
            if !self.detached {
                self.detached = true;
                let _ = self.node.remove_event_listener_with_callback_and_bool(
                    self.name,
                    self.callback.as_ref().unchecked_ref(),
                    self.capture,
                );
            }
        }
    }

    /// Detaches DOM listeners immediately while deferring `Closure` drops to a microtask
    /// so re-rendering from inside a dynamic listener callback never drops an executing closure.
    pub fn clear_listeners_deferred(listeners: &mut Vec<Listener>) {
        if listeners.is_empty() {
            return;
        }
        let mut stale = std::mem::take(listeners);
        for listener in &mut stale {
            listener.detach();
        }
        let promise = js_sys::Promise::resolve(&JsValue::UNDEFINED);
        let cb = Closure::once(move |_: JsValue| {
            drop(stale);
        });
        let _ = promise.then(&cb);
        cb.forget();
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            self.detach();
        }
    }

    pub fn owner_document(mount: &Element) -> ViewResult<Document> {
        mount
            .owner_document()
            .ok_or_else(|| ViewError::new("Mount element has no owner document"))
    }

    pub fn body_element(doc: &Document) -> ViewResult<Element> {
        doc.body()
            .map(Element::from)
            .ok_or_else(|| ViewError::new("Document has no body element"))
    }

    pub fn ensure_theme_styles(doc: &Document) -> ViewResult<()> {
        if doc.get_element_by_id(STYLE_ELEMENT_ID).is_some() {
            return Ok(());
        }
        let style = doc.create_element("style")?;
        style.set_attribute("id", STYLE_ELEMENT_ID)?;
        style.set_text_content(Some(crate::ui::SNAPCHEM_UI_CSS));
        if let Some(head) = doc.head() {
            head.append_child(&style)?;
        } else if let Some(body) = doc.body() {
            body.append_child(&style)?;
        }
        Ok(())
    }

    pub fn create_el(doc: &Document, tag: &str, class_name: &str) -> ViewResult<Element> {
        let el = doc.create_element(tag)?;
        if !class_name.is_empty() {
            el.set_class_name(class_name);
        }
        Ok(el)
    }

    pub fn append_el(
        doc: &Document,
        parent: &Element,
        tag: &str,
        class_name: &str,
        text: Option<&str>,
    ) -> ViewResult<Element> {
        let el = create_el(doc, tag, class_name)?;
        if let Some(t) = text {
            el.set_text_content(Some(t));
        }
        parent.append_child(&el)?;
        Ok(el)
    }

    pub fn append_button(
        doc: &Document,
        parent: &Element,
        label: &str,
        class_name: &str,
        test_id: Option<&str>,
    ) -> ViewResult<HtmlButtonElement> {
        let btn: HtmlButtonElement = doc
            .create_element("button")?
            .dyn_into()
            .map_err(|_| ViewError::new("Failed to cast button element"))?;
        btn.set_type("button");
        if !class_name.is_empty() {
            btn.set_class_name(class_name);
        }
        btn.set_text_content(Some(label));
        if let Some(id) = test_id {
            btn.set_attribute("data-testid", id)?;
        }
        parent.append_child(&btn)?;
        Ok(btn)
    }

    pub fn append_input(
        doc: &Document,
        parent: &Element,
        input_type: &str,
        class_name: &str,
        placeholder: &str,
        test_id: Option<&str>,
    ) -> ViewResult<HtmlInputElement> {
        let input: HtmlInputElement = doc
            .create_element("input")?
            .dyn_into()
            .map_err(|_| ViewError::new("Failed to cast input element"))?;
        input.set_type(input_type);
        if !class_name.is_empty() {
            input.set_class_name(class_name);
        }
        if !placeholder.is_empty() {
            input.set_placeholder(placeholder);
        }
        if let Some(id) = test_id {
            input.set_attribute("data-testid", id)?;
        }
        parent.append_child(&input)?;
        Ok(input)
    }

    pub fn set_text_if_changed(el: &Element, text: &str) {
        if el.text_content().as_deref() != Some(text) {
            el.set_text_content(Some(text));
        }
    }

    pub fn set_attr_if_changed(el: &Element, name: &str, value: &str) -> ViewResult<()> {
        if el.get_attribute(name).as_deref() != Some(value) {
            el.set_attribute(name, value)?;
        }
        Ok(())
    }

    pub fn set_visible(el: &Element, visible: bool) {
        if let Ok(html) = el.clone().dyn_into::<HtmlElement>() {
            html.set_hidden(!visible);
            if visible {
                let _ = html.style().remove_property("display");
            } else {
                let _ = html.style().set_property("display", "none");
            }
        } else if visible {
            let _ = el.remove_attribute("hidden");
        } else {
            let _ = el.set_attribute("hidden", "true");
        }
    }

    #[must_use]
    pub fn is_focused(focused: Option<&Element>, target: &Element) -> bool {
        focused.is_some_and(|el| el.is_same_node(Some(target)))
    }

    pub fn sync_input_preserving_focus(
        input: &HtmlInputElement,
        value: &str,
        disabled: bool,
        focused: Option<&Element>,
        force_sync: bool,
    ) {
        let _ = set_attr_if_changed(input.as_ref(), "data-model-value", value);
        input.set_disabled(disabled);
        if (force_sync || !is_focused(focused, input.as_ref())) && input.value() != value {
            input.set_value(value);
        }
    }

    pub fn sync_textarea_preserving_focus(
        textarea: &HtmlTextAreaElement,
        value: &str,
        disabled: bool,
        focused: Option<&Element>,
        force_sync: bool,
    ) {
        let _ = set_attr_if_changed(textarea.as_ref(), "data-model-value", value);
        textarea.set_disabled(disabled);
        if (force_sync || !is_focused(focused, textarea.as_ref())) && textarea.value() != value {
            textarea.set_value(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_truncation_and_digest_normalization() {
        let digest = "SHA256:ABCDEF0123456789abcdef0123456789";
        assert_eq!(
            normalize_hex_digest(digest),
            "abcdef0123456789abcdef0123456789"
        );
        assert_eq!(
            truncate_hash("0123456789abcdef0123456789abcdef", 8, 6),
            "01234567\u{2026}abcdef"
        );
        assert_eq!(truncate_hash("short", 8, 6), "short");
    }

    #[test]
    fn byte_size_formatting() {
        assert_eq!(format_byte_size(0), "0 B");
        assert_eq!(format_byte_size(512), "512 B");
        assert_eq!(format_byte_size(1536), "1.5 KB");
        assert_eq!(format_byte_size(2 * 1024 * 1024), "2.0 MB");
    }

    #[test]
    fn hardcoded_bw_detector_catches_bad_tokens() {
        assert!(contains_hardcoded_bw_color("background: #ffffff;"));
        assert!(contains_hardcoded_bw_color("background-color: white;"));
        assert!(contains_hardcoded_bw_color(
            "background: rgba(0, 0, 0, 0.5);"
        ));
        assert!(!contains_hardcoded_bw_color("background: var(--elevated);"));
    }
}
