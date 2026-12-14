use super::DrawerSession;
use snapdraw_core::scene::FlipAxis;

impl DrawerSession {
    /// Handle a keyboard shortcut (`true` if handled and event should `preventDefault`).
    pub fn handle_key_down(
        &mut self,
        key: &str,
        ctrl_or_meta: bool,
        shift: bool,
        alt: bool,
    ) -> bool {
        self.shift_held = shift;
        if key == " " {
            self.space_held = true;
            return false;
        }
        if key == "Shift" {
            if let Some(p) = self.last_pointer_world {
                self.hover = self.compute_hover_at(p.x, p.y);
            }
            return false;
        }

        let lower = key.to_ascii_lowercase();
        if ctrl_or_meta {
            return self.handle_ctrl_shortcut(&lower, shift);
        }
        if key == "Delete" || key == "Backspace" {
            if !self.selected_atom_ids.is_empty() || !self.selected_text_ids.is_empty() {
                self.delete_selected_atoms();
                return true;
            }
            return self.delete_hovered_target();
        }
        if key == "Escape" {
            return self.handle_escape_key();
        }
        if alt {
            return false;
        }
        if key == "?" {
            self.help_open = !self.help_open;
            return true;
        }
        if self.handle_selection_key(key, &lower, shift) {
            return true;
        }
        if let Some(tool) = tool_shortcut_for(&lower, self.selected_atom_ids.is_empty()) {
            let _ = self.set_tool(tool);
            if let Some(p) = self.last_pointer_world {
                self.hover = self.compute_hover_at(p.x, p.y);
            }
            return false;
        }
        if let Some(el) = element_hotkey_for(&lower) {
            if let Some(aid) = self.hover.target_atom_id {
                let _ = self.apply_atom_label(aid, el);
            } else {
                let _ = self.set_tool(&format!("atom-{el}"));
                if let Some(p) = self.last_pointer_world {
                    self.hover = self.compute_hover_at(p.x, p.y);
                }
            }
            return false;
        }
        false
    }

    fn handle_ctrl_shortcut(&mut self, lower: &str, shift: bool) -> bool {
        match lower {
            "z" => {
                if shift {
                    self.redo();
                } else {
                    self.undo();
                }
                true
            }
            "y" => {
                self.redo();
                true
            }
            "a" => {
                self.select_all();
                true
            }
            "d" => {
                self.duplicate_selected();
                true
            }
            "c" => self.copy_selection(),
            "x" => self.cut_selection(),
            "v" => self.clipboard.is_some() && self.paste_clipboard().is_ok(),
            _ => false,
        }
    }

    fn handle_escape_key(&mut self) -> bool {
        if self.help_open || self.settings_open || self.text_panel_open || self.tour.active {
            self.help_open = false;
            self.settings_open = false;
            self.text_panel_open = false;
            if self.tour.active {
                self.tour.close(false);
            }
            return true;
        }
        if self.cancel_interaction() {
            return true;
        }
        if !self.selected_atom_ids.is_empty() || !self.selected_text_ids.is_empty() {
            self.clear_selection();
            return true;
        }
        if self.active_tool != "single" {
            let _ = self.set_tool("single");
            return true;
        }
        true
    }

    fn handle_selection_key(&mut self, key: &str, lower: &str, shift: bool) -> bool {
        if self.selected_atom_ids.is_empty() && self.selected_text_ids.is_empty() {
            return false;
        }
        let step = if shift { 2.0 } else { 10.0 };
        match key {
            "ArrowUp" => {
                self.nudge_selected(0.0, -step);
                return true;
            }
            "ArrowDown" => {
                self.nudge_selected(0.0, step);
                return true;
            }
            "ArrowLeft" => {
                self.nudge_selected(-step, 0.0);
                return true;
            }
            "ArrowRight" => {
                self.nudge_selected(step, 0.0);
                return true;
            }
            _ => {}
        }
        if self.selected_atom_ids.is_empty() {
            return false;
        }
        match key {
            "," => {
                self.rotate_selected(-15.0);
                return true;
            }
            "." => {
                self.rotate_selected(15.0);
                return true;
            }
            "/" => {
                self.flip_selected(FlipAxis::Horizontal);
                return true;
            }
            ";" => {
                self.flip_selected(FlipAxis::Vertical);
                return true;
            }
            _ => {}
        }
        match lower {
            "h" => {
                self.flip_selected(FlipAxis::Horizontal);
                true
            }
            "v" => {
                self.flip_selected(FlipAxis::Vertical);
                true
            }
            "r" => {
                self.rotate_selected(if shift { -15.0 } else { 15.0 });
                true
            }
            _ => false,
        }
    }

    pub fn handle_key_up(&mut self, key: &str, shift: bool) {
        self.shift_held = shift;
        if key == " " {
            self.space_held = false;
        }
        if key == "Shift" {
            if let Some(p) = self.last_pointer_world {
                self.hover = self.compute_hover_at(p.x, p.y);
            }
        }
    }
}

fn tool_shortcut_for(lower: &str, no_selected_atoms: bool) -> Option<&'static str> {
    match lower {
        "1" => Some("single"),
        "2" => Some("double"),
        "3" => Some("ring-3"),
        "4" => Some("ring-4"),
        "5" => Some("ring-5"),
        "6" => Some("ring-6"),
        "7" => Some("ring-7"),
        "8" => Some("ring-8"),
        "0" => Some("phenyl"),
        "e" => Some("eraser"),
        "w" => Some("wedge"),
        "q" => Some("dash"),
        "t" => Some("text"),
        "r" if no_selected_atoms => Some("arrow"),
        _ => None,
    }
}

fn element_hotkey_for(lower: &str) -> Option<&'static str> {
    match lower {
        "c" => Some("C"),
        "n" => Some("N"),
        "o" => Some("O"),
        "s" => Some("S"),
        "f" => Some("F"),
        "p" => Some("P"),
        "i" => Some("I"),
        "l" => Some("Cl"),
        "b" => Some("Br"),
        _ => None,
    }
}
