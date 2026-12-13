#[cfg(target_arch = "wasm32")]
use snapdraw_core::ThemeDefinition;
use snapdraw_ui_primitives::ui::icons::{
    render_svg_icon, ICON_COFFEE, ICON_DESKTOP, ICON_MOON, ICON_SNOWFLAKE, ICON_SUN,
};
#[cfg(target_arch = "wasm32")]
use std::cell::Cell;
#[cfg(target_arch = "wasm32")]
use std::rc::Rc;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{JsCast, JsValue};
#[cfg(target_arch = "wasm32")]
use web_sys::{Document, EventTarget, HtmlButtonElement, HtmlElement, Node, Window};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeOptionMeta {
    pub id: &'static str,
    pub label: &'static str,
    pub icon_svg: &'static str,
}

pub const THEME_OPTIONS: [ThemeOptionMeta; 5] = [
    ThemeOptionMeta {
        id: "auto",
        label: "System",
        icon_svg: ICON_DESKTOP,
    },
    ThemeOptionMeta {
        id: "light",
        label: "Light",
        icon_svg: ICON_SUN,
    },
    ThemeOptionMeta {
        id: "dark",
        label: "Dark",
        icon_svg: ICON_MOON,
    },
    ThemeOptionMeta {
        id: "nord",
        label: "Nord",
        icon_svg: ICON_SNOWFLAKE,
    },
    ThemeOptionMeta {
        id: "mocha",
        label: "Mocha",
        icon_svg: ICON_COFFEE,
    },
];

#[must_use]
pub fn normalize_theme_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "system" | "auto" => "auto",
        "dark" => "dark",
        "mocha" => "mocha",
        "nord" => "nord",
        _ => "light",
    }
}

#[must_use]
pub fn theme_option_meta(mode: &str) -> ThemeOptionMeta {
    let norm = normalize_theme_mode(mode);
    THEME_OPTIONS
        .iter()
        .copied()
        .find(|opt| opt.id == norm)
        .unwrap_or(THEME_OPTIONS[1])
}

#[must_use]
pub fn render_theme_icon_svg(icon_svg: &str) -> String {
    render_svg_icon(icon_svg, 18)
}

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
.sd-icon-btn,
.sd-theme-btn {
  width: 28px;
  height: 28px;
  padding: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-primary, var(--foreground));
  background-color: var(--elevated, var(--surface));
  border: 1px solid var(--frame-border, var(--border-default));
  border-radius: 4px;
  cursor: pointer;
  text-decoration: none;
  box-sizing: border-box;
  flex-shrink: 0;
  transition: background-color 0.15s ease, border-color 0.15s ease;
}
.sd-icon-btn:hover,
.sd-theme-btn:hover,
.sd-icon-btn[aria-expanded="true"],
.sd-theme-btn[aria-expanded="true"] {
  background-color: var(--hover);
}
.sd-icon-btn:active,
.sd-theme-btn:active {
  background-color: var(--active);
}
.sd-menu-wrap,
.sd-theme-wrap {
  position: relative;
  display: inline-flex;
  align-items: center;
}
.sd-icon-btn svg,
.sd-theme-btn svg,
.sd-theme-option svg {
  width: 18px;
  height: 18px;
  display: block;
  flex-shrink: 0;
}
.sd-theme-menu[role="menu"],
.sd-examples-menu[role="menu"] {
  position: fixed;
  z-index: 9999;
  display: none;
  flex-direction: column;
  gap: 4px;
  padding: 6px;
  background-color: var(--elevated, var(--surface));
  color: var(--text-primary, var(--foreground));
  border: 1px solid var(--frame-border, var(--border-default));
  border-radius: 8px;
  box-shadow: var(--shadow-md, 0 4px 12px color-mix(in srgb, var(--foreground) 16%, transparent));
  box-sizing: border-box;
}
.sd-examples-menu[role="menu"] {
  min-width: 196px;
}
.sd-theme-option[role="menuitem"] {
  width: 32px;
  height: 32px;
  padding: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-primary, var(--foreground));
  background-color: transparent;
  border: 1px solid transparent;
  border-radius: 3px;
  cursor: pointer;
  box-sizing: border-box;
  transition: background-color 0.15s ease, border-color 0.15s ease, color 0.15s ease;
}
.sd-examples-option[role="menuitem"] {
  height: 30px;
  padding: 0 10px 0 8px;
  display: flex;
  align-items: center;
  gap: 8px;
  font: inherit;
  font-size: 12px;
  font-weight: 500;
  color: var(--text-primary, var(--foreground));
  background-color: transparent;
  border: 1px solid transparent;
  border-radius: 4px;
  cursor: pointer;
  text-align: left;
  white-space: nowrap;
  box-sizing: border-box;
  transition: background-color 0.15s ease, border-color 0.15s ease, color 0.15s ease;
}
.sd-examples-option[role="menuitem"] svg {
  width: 16px;
  height: 16px;
  display: block;
  flex-shrink: 0;
}
.sd-theme-option[role="menuitem"]:hover,
.sd-examples-option[role="menuitem"]:hover {
  background-color: var(--hover);
}
.sd-theme-option[role="menuitem"]:active,
.sd-examples-option[role="menuitem"]:active {
  background-color: var(--active);
}
.sd-theme-option[role="menuitem"][data-active="true"],
.sd-examples-option[role="menuitem"][data-active="true"] {
  border-color: var(--accent-on-soft, var(--accent-primary));
  background-color: var(--accent-primary-soft, var(--accent-muted));
  color: var(--accent-on-soft, var(--accent-primary));
}
.sd-theme-option[role="menuitem"][data-active="true"]:hover,
.sd-examples-option[role="menuitem"][data-active="true"]:hover {
  background-color: var(--accent-primary-soft, var(--accent-muted));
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
.sd-save-backdrop {
  position: fixed;
  inset: 0;
  z-index: 1200;
  display: none;
  align-items: center;
  justify-content: center;
  padding: 16px;
  background-color: var(--overlay-backdrop);
  box-sizing: border-box;
}
.sd-save-dialog {
  width: 100%;
  max-width: 380px;
  background-color: var(--elevated, var(--surface));
  color: var(--text-primary, var(--foreground));
  border: 1px solid var(--frame-border, var(--border-default));
  border-radius: 8px;
  padding: 16px;
  box-shadow: var(--shadow-md);
  display: flex;
  flex-direction: column;
  gap: 10px;
  box-sizing: border-box;
}
.sd-save-title {
  margin: 0;
  font-size: 14px;
  font-weight: 600;
  color: var(--text-primary, var(--foreground));
}
.sd-save-label {
  display: block;
  font-size: 12px;
  font-weight: 500;
  color: var(--foreground-muted, var(--text-secondary));
  margin-bottom: 4px;
}
.sd-save-input {
  width: 100%;
  height: 32px;
  padding: 0 10px;
  font: inherit;
  font-size: 13px;
  color: var(--text-primary, var(--foreground));
  background-color: var(--input-bg, var(--surface));
  border: 1px solid var(--input-border, var(--frame-border));
  border-radius: 4px;
  box-sizing: border-box;
}
.sd-save-input:focus {
  outline: 2px solid var(--border-focus, var(--accent-primary));
  outline-offset: 1px;
}
.sd-save-hint {
  margin: 4px 0 0;
  font-size: 11px;
  color: var(--foreground-muted, var(--text-muted));
}
.sd-save-actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 6px;
}
.sd-save-btn {
  height: 30px;
  padding: 0 12px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font: inherit;
  font-size: 12px;
  font-weight: 500;
  color: var(--text-primary, var(--foreground));
  background-color: var(--surface, var(--elevated));
  border: 1px solid var(--frame-border, var(--border-default));
  border-radius: 4px;
  cursor: pointer;
  box-sizing: border-box;
}
.sd-save-btn:hover {
  background-color: var(--hover);
}
.sd-save-btn-primary {
  color: var(--accent-primary-text);
  background-color: var(--accent-primary);
  border-color: var(--accent-primary);
  font-weight: 600;
}
.sd-save-btn-primary:hover {
  background-color: var(--accent-primary-hover);
  border-color: var(--accent-primary-hover);
}
"#;

#[cfg(target_arch = "wasm32")]
#[derive(Clone)]
pub struct ThemeSwitcher {
    pub wrap: web_sys::Element,
    pub trigger_btn: HtmlButtonElement,
    pub menu: HtmlElement,
    pub items: Vec<(&'static str, HtmlButtonElement)>,
    open: Rc<Cell<bool>>,
}

#[cfg(target_arch = "wasm32")]
impl ThemeSwitcher {
    pub fn mount(
        doc: &Document,
        parent: &web_sys::Element,
        initial_mode: &str,
    ) -> Result<Self, JsValue> {
        let wrap = doc.create_element("div")?;
        wrap.set_class_name("sd-theme-wrap");

        let trigger_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
        trigger_btn.set_type("button");
        trigger_btn.set_class_name("sd-icon-btn sd-theme-btn");
        trigger_btn.set_attribute("data-testid", "snapdraw-theme-btn")?;
        trigger_btn.set_attribute("aria-label", "Color Theme")?;
        trigger_btn.set_attribute("aria-haspopup", "menu")?;
        trigger_btn.set_attribute("aria-expanded", "false")?;
        wrap.append_child(&trigger_btn)?;

        let menu: HtmlElement = doc.create_element("div")?.dyn_into()?;
        menu.set_class_name("sd-theme-menu");
        menu.set_attribute("data-testid", "snapdraw-theme-menu")?;
        menu.set_attribute("role", "menu")?;
        menu.set_attribute("aria-label", "Color Theme")?;
        let _ = menu.style().set_property("display", "none");

        let mut items = Vec::with_capacity(THEME_OPTIONS.len());
        for opt in THEME_OPTIONS {
            let item: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
            item.set_type("button");
            item.set_class_name("sd-theme-option");
            item.set_attribute("role", "menuitem")?;
            item.set_attribute("title", opt.label)?;
            item.set_attribute("aria-label", &format!("Theme: {}", opt.label))?;
            item.set_attribute("data-testid", &format!("snapdraw-theme-option-{}", opt.id))?;
            item.set_inner_html(&render_theme_icon_svg(opt.icon_svg));
            menu.append_child(&item)?;
            items.push((opt.id, item));
        }

        wrap.append_child(&menu)?;
        parent.append_child(&wrap)?;

        let switcher = Self {
            wrap,
            trigger_btn,
            menu,
            items,
            open: Rc::new(Cell::new(false)),
        };
        switcher.sync_active(initial_mode);
        Ok(switcher)
    }

    pub fn sync_active(&self, mode: &str) {
        let meta = theme_option_meta(mode);
        let icon_html = render_theme_icon_svg(meta.icon_svg);
        if self.trigger_btn.inner_html() != icon_html {
            self.trigger_btn.set_inner_html(&icon_html);
        }
        let title = format!("Theme: {}", meta.label);
        if self.trigger_btn.get_attribute("title").as_deref() != Some(title.as_str()) {
            let _ = self.trigger_btn.set_attribute("title", &title);
        }
        for (id, btn) in &self.items {
            let active = if *id == meta.id { "true" } else { "false" };
            if btn.get_attribute("data-active").as_deref() != Some(active) {
                let _ = btn.set_attribute("data-active", active);
            }
        }
    }

    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open.get()
    }

    pub fn set_open(&self, win: &Window, open: bool) {
        self.open.set(open);
        let _ = self
            .trigger_btn
            .set_attribute("aria-expanded", if open { "true" } else { "false" });
        if open {
            let _ = self.menu.style().set_property("display", "flex");
            self.reposition(win);
        } else {
            let _ = self.menu.style().set_property("display", "none");
        }
    }

    pub fn reposition(&self, win: &Window) {
        if !self.open.get() {
            return;
        }
        let btn_rect = self.trigger_btn.get_bounding_client_rect();
        let menu_rect = self.menu.get_bounding_client_rect();
        let menu_w = menu_rect.width().max(44.0);
        let menu_h = menu_rect.height().max(44.0);
        let vw = win
            .inner_width()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(1280.0);
        let vh = win
            .inner_height()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(820.0);
        let left = btn_rect.left().min((vw - menu_w - 8.0).max(8.0)).max(8.0);
        let top = if btn_rect.bottom() + 4.0 + menu_h <= vh - 8.0 {
            btn_rect.bottom() + 4.0
        } else {
            (btn_rect.top() - 4.0 - menu_h).max(8.0)
        };
        let st = self.menu.style();
        let _ = st.set_property("left", &format!("{left:.1}px"));
        let _ = st.set_property("top", &format!("{top:.1}px"));
    }

    #[must_use]
    pub fn contains_target(&self, target: Option<EventTarget>) -> bool {
        target
            .and_then(|t| t.dyn_into::<Node>().ok())
            .is_some_and(|node| self.wrap.contains(Some(&node)))
    }
}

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

    #[test]
    fn theme_options_match_main_app_modes_and_icons() {
        let expected = [
            ("auto", "System", ICON_DESKTOP),
            ("light", "Light", ICON_SUN),
            ("dark", "Dark", ICON_MOON),
            ("nord", "Nord", ICON_SNOWFLAKE),
            ("mocha", "Mocha", ICON_COFFEE),
        ];
        assert_eq!(THEME_OPTIONS.len(), expected.len());
        for (opt, (id, label, icon)) in THEME_OPTIONS.iter().zip(expected) {
            assert_eq!(opt.id, id);
            assert_eq!(opt.label, label);
            assert_eq!(opt.icon_svg, icon);
            let rendered = render_theme_icon_svg(opt.icon_svg);
            assert!(rendered.contains(r#"width="18" height="18""#));
            assert!(rendered.contains("currentColor"));
        }
    }

    #[test]
    fn normalize_and_meta_lookup_handle_aliases() {
        assert_eq!(normalize_theme_mode("system"), "auto");
        assert_eq!(normalize_theme_mode("AUTO"), "auto");
        assert_eq!(normalize_theme_mode("Mocha"), "mocha");
        assert_eq!(normalize_theme_mode("unknown"), "light");
        assert_eq!(theme_option_meta("system").icon_svg, ICON_DESKTOP);
        assert_eq!(theme_option_meta("mocha").icon_svg, ICON_COFFEE);
        assert_eq!(theme_option_meta("nord").icon_svg, ICON_SNOWFLAKE);
        assert_eq!(theme_option_meta("dark").icon_svg, ICON_MOON);
        assert_eq!(theme_option_meta("light").icon_svg, ICON_SUN);
    }
}
