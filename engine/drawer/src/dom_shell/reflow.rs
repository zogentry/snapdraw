use wasm_bindgen::JsValue;
use web_sys::{Document, Element, HtmlButtonElement, HtmlElement, Window};

pub(super) const NAVBAR_DOTS_SVG: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 256 256\" fill=\"currentColor\" class=\"h-5 w-5\" width=\"20\" height=\"20\" aria-hidden=\"true\"><circle cx=\"60\" cy=\"128\" r=\"16\"/><circle cx=\"128\" cy=\"128\" r=\"16\"/><circle cx=\"196\" cy=\"128\" r=\"16\"/></svg>";

pub(super) struct NavbarOverflow {
    pub doc: Document,
    pub win: Window,
    pub top_bar: Element,
    pub nav_inner: Element,
    pub left_group: Element,
    pub settings_container: Element,
    pub help_trigger_wrap: Element,
    pub open_wrap: Element,
    pub center_group: HtmlElement,
    pub copy_wrap: Element,
    pub paste_wrap: Element,
    pub div_1: HtmlElement,
    pub undo_redo_group: Element,
    pub clear_wrap: Element,
    pub div_2: HtmlElement,
    pub cleanup_wrap: Element,
    pub recenter_wrap: Element,
    pub right_group: HtmlElement,
    pub right_div: HtmlElement,
    pub copy_menu: HtmlElement,
    pub copy_btn: HtmlButtonElement,
    pub overflow_btn: HtmlButtonElement,
    pub overflow_panel: HtmlElement,
    pub overflow_actions: HtmlElement,
    pub overflow_zoom: HtmlElement,
    pub level: u8,
    pub minimal: bool,
    pub table_expanded: bool,
    pub open: bool,
    pub dark: bool,
}

impl NavbarOverflow {
    pub(super) fn sync_theme(&self, dark: bool) {
        let list = self.overflow_panel.class_list();
        if dark {
            let _ = list.add_1("dark");
        } else {
            let _ = list.remove_1("dark");
        }
    }

    pub(super) fn close_menu(&mut self) {
        self.open = false;
        let _ = self.overflow_btn.set_attribute("aria-expanded", "false");
        if self.level >= 5 {
            let _ = self.copy_menu.style().set_property("display", "none");
            let _ = self.copy_btn.set_attribute("aria-expanded", "false");
        }
        self.overflow_panel.remove();
    }

    pub(super) fn open_menu(&mut self) -> Result<(), JsValue> {
        if self.level == 0 {
            self.close_menu();
            return Ok(());
        }
        let Some(body) = self.doc.body() else {
            return Ok(());
        };
        self.sync_theme(self.dark);
        if self.overflow_panel.parent_node().is_none() {
            body.append_child(&self.overflow_panel)?;
        }
        self.open = true;
        let _ = self.overflow_btn.set_attribute("aria-expanded", "true");

        let btn_rect = self.overflow_btn.get_bounding_client_rect();
        let panel_rect = self.overflow_panel.get_bounding_client_rect();
        let panel_w = panel_rect.width().max(48.0);
        let panel_h = panel_rect.height().max(44.0);
        let vw = self
            .win
            .inner_width()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(1440.0);
        let vh = self
            .win
            .inner_height()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(900.0);
        let left = (btn_rect.right() - panel_w)
            .min((vw - panel_w - 8.0).max(8.0))
            .max(8.0);
        let top = if btn_rect.bottom() + 4.0 + panel_h <= vh - 8.0 {
            btn_rect.bottom() + 4.0
        } else {
            (btn_rect.top() - 4.0 - panel_h).max(8.0)
        };
        let st = self.overflow_panel.style();
        let _ = st.set_property("left", &format!("{left:.1}px"));
        let _ = st.set_property("top", &format!("{top:.1}px"));
        Ok(())
    }

    fn needed_width(level: u8, minimal: bool) -> f64 {
        let mut left_w = 32.0; // settings_container always inline
        let mut left_cnt = 1usize;
        if level < 8 {
            left_w += 32.0;
            left_cnt += 1;
        }
        if level < 7 {
            left_w += 32.0;
            left_cnt += 1;
        }
        left_w += (left_cnt.saturating_sub(1) as f64) * 4.0;

        let mut center_w = 64.0; // undo_redo_group always inline
        let mut center_cnt = 1usize;
        if level < 5 {
            center_w += 46.0 + 25.0; // copy_wrap + div_1
            center_cnt += 2;
        }
        if level < 4 {
            center_w += 32.0; // paste_wrap
            center_cnt += 1;
        }
        if level < 6 {
            center_w += 32.0; // clear_wrap
            center_cnt += 1;
        }
        if level < 3 {
            center_w += 25.0 + 32.0; // div_2 + cleanup_wrap
            center_cnt += 2;
        }
        if level < 2 {
            center_w += 32.0; // recenter_wrap
            center_cnt += 1;
        }
        center_w += (center_cnt.saturating_sub(1) as f64) * 4.0;

        let show_right = !minimal && level == 0;
        let show_more = level > 0;
        let top_children = 2 + usize::from(show_right) + usize::from(show_more);
        let right_w = if show_right { 267.0 } else { 0.0 };
        let more_w = if show_more { 32.0 } else { 0.0 };
        24.0 + left_w + center_w + right_w + more_w + (top_children.saturating_sub(1) as f64) * 12.0
    }

    fn compute_target_level(&self, avail: f64) -> u8 {
        if self.table_expanded {
            return 0;
        }
        for lv in 0..=8u8 {
            if self.minimal && lv == 1 {
                continue;
            }
            if Self::needed_width(lv, self.minimal) <= avail {
                return lv;
            }
        }
        8
    }

    fn reflow_left_group(&self, target_level: u8) -> Result<(), JsValue> {
        self.left_group.append_child(&self.settings_container)?;
        if target_level < 8 {
            self.left_group.append_child(&self.help_trigger_wrap)?;
        }
        if target_level < 7 {
            self.left_group.append_child(&self.open_wrap)?;
        }
        Ok(())
    }

    fn reflow_center_group(&self, target_level: u8) -> Result<(), JsValue> {
        if target_level < 5 {
            self.center_group.append_child(&self.copy_wrap)?;
        }
        if target_level < 4 {
            self.center_group.append_child(&self.paste_wrap)?;
        }
        set_hidden(&self.div_1, target_level >= 5);
        self.center_group.append_child(&self.div_1)?;
        self.center_group.append_child(&self.undo_redo_group)?;
        if target_level < 6 {
            self.center_group.append_child(&self.clear_wrap)?;
        }
        set_hidden(&self.div_2, target_level >= 3);
        self.center_group.append_child(&self.div_2)?;
        if target_level < 3 {
            self.center_group.append_child(&self.cleanup_wrap)?;
        }
        if target_level < 2 {
            self.center_group.append_child(&self.recenter_wrap)?;
        }
        Ok(())
    }

    fn reflow_right_group(&self, target_level: u8) -> Result<(), JsValue> {
        if !self.minimal && target_level >= 1 {
            let _ = self.right_div.style().set_property("display", "none");
            self.right_group.set_class_name("flex items-center gap-1");
            let _ = self.right_group.style().remove_property("display");
            self.overflow_zoom.append_child(&self.right_group)?;
            let _ = self.overflow_zoom.style().set_property("display", "block");
        } else {
            let _ = self.overflow_zoom.style().set_property("display", "none");
            let _ = self.right_div.style().remove_property("display");
            self.right_group
                .set_class_name("flex items-center gap-1 self-stretch");
            set_hidden(&self.right_group, self.minimal);
            self.nav_inner.append_child(&self.right_group)?;
        }
        Ok(())
    }

    fn reflow_overflow_actions(&self, target_level: u8) -> Result<(), JsValue> {
        let mut action_count = 0usize;
        let overflow_items: [(u8, &Element); 7] = [
            (8, &self.help_trigger_wrap),
            (7, &self.open_wrap),
            (5, &self.copy_wrap),
            (4, &self.paste_wrap),
            (6, &self.clear_wrap),
            (3, &self.cleanup_wrap),
            (2, &self.recenter_wrap),
        ];
        for (min_lv, el) in overflow_items {
            if target_level >= min_lv {
                self.overflow_actions.append_child(el)?;
                action_count += 1;
            }
        }
        let _ = self
            .overflow_actions
            .style()
            .set_property("display", if action_count > 0 { "flex" } else { "none" });
        if target_level >= 1 {
            self.nav_inner.append_child(self.overflow_btn.as_ref())?;
        } else {
            self.overflow_btn.remove();
        }
        Ok(())
    }

    pub(super) fn reflow(&mut self) -> Result<(), JsValue> {
        let avail = self.top_bar.client_width() as f64;
        if avail <= 0.0 {
            return Ok(());
        }
        let target_level = self.compute_target_level(avail);
        if target_level == self.level {
            return Ok(());
        }
        self.level = target_level;
        if self.open {
            self.close_menu();
        }

        self.reflow_left_group(target_level)?;
        self.reflow_center_group(target_level)?;
        self.reflow_right_group(target_level)?;
        self.reflow_overflow_actions(target_level)?;
        Ok(())
    }
}

fn set_hidden(el: &HtmlElement, hidden: bool) {
    if hidden {
        let _ = el.style().set_property("display", "none");
    } else {
        let _ = el.style().remove_property("display");
    }
}
