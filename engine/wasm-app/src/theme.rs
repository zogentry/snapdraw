#[cfg(target_arch = "wasm32")]
use snapdraw_core::ThemeDefinition;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;
#[cfg(target_arch = "wasm32")]
use web_sys::{Document, HtmlElement};

pub const SHELL_CSS: &str = r#"
html, body {
  margin: 0;
  padding: 0;
  width: 100%;
  height: 100%;
  overflow: hidden;
  font-family: Inter, system-ui, -apple-system, sans-serif;
  background-color: var(--app-backdrop, var(--background));
  color: var(--text-primary, var(--foreground));
}
#root {
  width: 100%;
  height: 100%;
}
.sd-shell {
  display: flex;
  flex-direction: column;
  width: 100vw;
  height: 100vh;
  overflow: hidden;
  background-color: var(--app-backdrop, var(--background));
  color: var(--text-primary, var(--foreground));
}
.sd-header {
  height: 44px;
  min-height: 44px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 0 12px;
  background-color: var(--surface, var(--elevated));
  border-bottom: 1px solid var(--frame-border, var(--border-default));
  box-sizing: border-box;
  flex-shrink: 0;
  overflow-x: auto;
}
.sd-brand {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-weight: 600;
  font-size: 14px;
  letter-spacing: -0.01em;
  color: var(--text-primary, var(--foreground));
  white-space: nowrap;
}
.sd-brand svg {
  width: 18px;
  height: 18px;
  color: var(--accent-primary);
}
.sd-controls {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}
.sd-control-btn,
.sd-select,
.sd-link {
  height: 28px;
  padding: 0 9px;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font: inherit;
  font-size: 12px;
  font-weight: 500;
  color: var(--text-primary, var(--foreground));
  background-color: var(--elevated, var(--surface));
  border: 1px solid var(--frame-border, var(--border-default));
  border-radius: 4px;
  cursor: pointer;
  text-decoration: none;
  box-sizing: border-box;
  white-space: nowrap;
}
.sd-control-btn:hover,
.sd-select:hover,
.sd-link:hover {
  background-color: var(--hover);
}
.sd-stage {
  flex: 1;
  min-height: 0;
  width: 100%;
  display: flex;
  flex-direction: column;
}
.sd-drawer-host {
  width: 100%;
  height: 100%;
  min-height: 0;
  display: flex;
  flex-direction: column;
}
"#;

#[cfg(target_arch = "wasm32")]
const SHELL_STYLE_ID: &str = "snapdraw-shell-styles";

#[cfg(target_arch = "wasm32")]
pub fn ensure_shell_styles(doc: &Document) {
    if doc.get_element_by_id(SHELL_STYLE_ID).is_some() {
        return;
    }
    if let Ok(style) = doc.create_element("style") {
        let _ = style.set_attribute("id", SHELL_STYLE_ID);
        style.set_text_content(Some(SHELL_CSS));
        if let Some(head) = doc.head() {
            let _ = head.append_child(&style);
        } else if let Some(body) = doc.body() {
            let _ = body.append_child(&style);
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub fn system_prefers_dark() -> bool {
    web_sys::window()
        .and_then(|w| w.match_media("(prefers-color-scheme: dark)").ok().flatten())
        .is_some_and(|mql| mql.matches())
}

#[cfg(target_arch = "wasm32")]
pub fn apply_theme_vars(doc: &Document, active: &ThemeDefinition) {
    let Some(root) = doc.document_element() else {
        return;
    };
    let _ = root.set_attribute("data-theme", &active.id);
    if let Ok(html) = root.dyn_into::<HtmlElement>() {
        let style = html.style();
        let scheme = if active.is_dark { "dark" } else { "light" };
        let _ = style.set_property("color-scheme", scheme);
        for (k, v) in &active.css_vars {
            let _ = style.set_property(k, v);
        }
        if let Some(bg) = active.css_vars.get("--app-backdrop") {
            let _ = style.set_property("--background", bg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use snapdraw_ui_primitives::contains_hardcoded_bw_color;

    #[test]
    fn shell_css_has_zero_hardcoded_black_or_white() {
        assert!(!contains_hardcoded_bw_color(SHELL_CSS));
    }
}
