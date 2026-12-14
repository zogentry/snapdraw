use super::{BondStyleName, DrawerSession};
use snapdraw_core::model::{BondOrder, BondStereo};
use snapdraw_core::scene::{
    apply_hover_plan_with_cycle, plan_hover_with_cycle_state, DrawingTool, FlipAxis, HoverMode,
};

impl DrawerSession {
    fn refresh_hover_at_key(&mut self) {
        if let Some(p) = self.last_pointer_world {
            self.hover = self.compute_hover_at(p.x, p.y);
        }
    }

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
            if ctrl_or_meta || alt {
                return false;
            }
            if !self.interaction.is_panning() {
                if let Some(aid) = self.hovered_atom_for_key() {
                    self.space_held = false;
                    return self.request_context_menu_for(Some(aid), None);
                }
            }
            self.space_held = true;
            return true;
        }
        if key == "Shift" {
            self.refresh_hover_at_key();
            return false;
        }

        let lower = key.to_ascii_lowercase();
        if ctrl_or_meta {
            return self.handle_ctrl_shortcut(&lower, shift);
        }
        if key == "Delete" || key == "Backspace" {
            if self.has_any_selection() {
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
        if key == "Enter" {
            if let Some(aid) = self.hovered_atom_for_key() {
                return self.request_context_menu_for(Some(aid), None);
            }
            return false;
        }
        if matches!(key, "+" | "-" | "=") {
            if let Some(aid) = self.hovered_atom_for_key() {
                let delta = if key == "-" { -1 } else { 1 };
                let _ = self.increment_atom_charge(aid, delta);
                self.refresh_hover_at_key();
                return true;
            }
            return false;
        }
        if matches!(key, "1" | "2") && self.handle_bond_or_extend_hotkey(key) {
            return true;
        }
        if matches!(key, "0" | "3" | "4" | "5" | "6" | "7" | "8") && self.handle_ring_hotkey(key) {
            return true;
        }
        if self.handle_selection_key(key, &lower, shift) {
            return true;
        }
        if let Some(tool) = tool_shortcut_for(&lower, !self.has_any_selection()) {
            let _ = self.set_tool(tool);
            self.refresh_hover_at_key();
            return false;
        }
        if let Some(el) = element_hotkey_for(&lower) {
            if let Some(aid) = self.hovered_atom_for_key() {
                let _ = self.apply_atom_element(aid, el);
                self.refresh_hover_at_key();
            } else {
                let _ = self.set_tool(&format!("atom-{el}"));
                self.refresh_hover_at_key();
            }
            return false;
        }
        false
    }

    fn handle_ring_hotkey(&mut self, key: &str) -> bool {
        let (sides, aromatic) = match key {
            "0" => (6, true),
            "3" => (3, false),
            "4" => (4, false),
            "5" => (5, false),
            "6" => (6, false),
            "7" => (7, false),
            "8" => (8, false),
            _ => return false,
        };
        let tool = DrawingTool::Ring { sides, aromatic };
        let bond_len = self.effective_bond_length();
        if let Some(aid) = self.hovered_atom_for_key() {
            let Some(atom_pos) = self
                .scene
                .atoms
                .iter()
                .find(|a| a.id == aid)
                .map(|a| a.pos())
            else {
                return false;
            };
            let plan = plan_hover_with_cycle_state(
                &self.scene,
                &tool,
                atom_pos.x,
                atom_pos.y,
                bond_len,
                None,
            );
            if plan.mode != HoverMode::None {
                self.clear_selection();
                self.commit_mutation(|draft| {
                    let _ = apply_hover_plan_with_cycle(draft, &plan, &tool, None);
                });
                self.refresh_hover_at_key();
            }
            return true;
        }
        if let Some(bid) = self.hovered_bond_for_key() {
            let Some(bond) = self.scene.bonds.iter().find(|b| b.id == bid).cloned() else {
                return false;
            };
            let (Some(a1), Some(a2)) = (
                self.scene.atoms.iter().find(|a| a.id == bond.a),
                self.scene.atoms.iter().find(|a| a.id == bond.b),
            ) else {
                return false;
            };
            let pt = self.last_pointer_world.unwrap_or_else(|| {
                snapdraw_core::model::Point::new(0.5 * (a1.x + a2.x), 0.5 * (a1.y + a2.y))
            });
            let plan = plan_hover_with_cycle_state(&self.scene, &tool, pt.x, pt.y, bond_len, None);
            if plan.mode != HoverMode::None {
                self.clear_selection();
                self.commit_mutation(|draft| {
                    let _ = apply_hover_plan_with_cycle(draft, &plan, &tool, None);
                });
                self.refresh_hover_at_key();
            }
            return true;
        }
        false
    }

    fn handle_bond_or_extend_hotkey(&mut self, key: &str) -> bool {
        if let Some(aid) = self.hovered_atom_for_key() {
            let Some(atom_pos) = self
                .scene
                .atoms
                .iter()
                .find(|a| a.id == aid)
                .map(|a| a.pos())
            else {
                return false;
            };
            let tool = if key == "1" {
                DrawingTool::SingleBond
            } else {
                DrawingTool::DoubleBond
            };
            let bond_len = self.effective_bond_length();
            let plan = plan_hover_with_cycle_state(
                &self.scene,
                &tool,
                atom_pos.x,
                atom_pos.y,
                bond_len,
                None,
            );
            if plan.mode != HoverMode::None {
                self.clear_selection();
                self.commit_mutation(|draft| {
                    let _ = apply_hover_plan_with_cycle(draft, &plan, &tool, None);
                });
                self.refresh_hover_at_key();
            }
            return true;
        }
        if let Some(bid) = self.hovered_bond_for_key() {
            let Some(bond) = self.scene.bonds.iter().find(|b| b.id == bid).cloned() else {
                return false;
            };
            if key == "1" {
                self.clear_selection();
                if bond.order != BondOrder::Single || bond.stereo != BondStereo::None {
                    let _ = self.set_bond_style(bid, BondStyleName::Single);
                }
                self.bond_cycle_start.remove(&bid);
                self.refresh_hover_at_key();
                return true;
            }
            let (Some(a1), Some(a2)) = (
                self.scene.atoms.iter().find(|a| a.id == bond.a),
                self.scene.atoms.iter().find(|a| a.id == bond.b),
            ) else {
                return false;
            };
            let mx = 0.5 * (a1.x + a2.x);
            let my = 0.5 * (a1.y + a2.y);
            let tool = DrawingTool::DoubleBond;
            let bond_len = self.effective_bond_length();
            let plan = plan_hover_with_cycle_state(&self.scene, &tool, mx, my, bond_len, None);
            if plan.mode != HoverMode::None {
                self.clear_selection();
                self.commit_mutation(|draft| {
                    let _ = apply_hover_plan_with_cycle(draft, &plan, &tool, None);
                });
                self.bond_cycle_start.remove(&bid);
                self.refresh_hover_at_key();
            }
            return true;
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
            "+" | "=" => {
                self.zoom_in();
                true
            }
            "-" | "_" => {
                self.zoom_out();
                true
            }
            "0" => {
                self.zoom_reset();
                true
            }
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
        if self.has_any_selection() {
            self.clear_selection();
            return true;
        }
        if self.active_tool != "single" {
            let _ = self.set_tool("single");
            if let Some(p) = self.last_pointer_world {
                self.hover = self.compute_hover_at(p.x, p.y);
            }
            return true;
        }
        true
    }

    fn handle_selection_key(&mut self, key: &str, lower: &str, shift: bool) -> bool {
        if !self.has_any_selection() {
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
