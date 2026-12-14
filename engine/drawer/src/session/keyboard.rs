use super::{BondStyleName, DrawerSession, OverlayRequest};
use snapdraw_core::model::{AtomId, AtomNode, BondEdge, BondId, BondOrder, BondStereo, Point};
use snapdraw_core::registries::OverlayId;
use snapdraw_core::scene::{
    apply_hover_plan_with_cycle, dist_to_segment, plan_hover_with_cycle_state, DrawingTool,
    FlipAxis, HoverMode, HIT_ATOM_RADIUS, HIT_BOND_DISTANCE,
};
use std::collections::HashMap;

impl DrawerSession {
    fn refresh_hover_at_key(&mut self) {
        if let Some(p) = self.last_pointer_world {
            if self.interaction.is_idle() {
                self.refresh_idle_hover_targets(p.x, p.y);
            }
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
        self.alt_held = alt || key == "Alt";
        if key == " " {
            if ctrl_or_meta
                || alt
                || self.help_open
                || self.settings_open
                || self.text_panel_open
                || self.tour.active
                || self.text_editor_open
                || self.overlay_registry.is_open(OverlayId::ElementPicker)
                || self.overlay_registry.is_open(OverlayId::RingTemplatePicker)
            {
                return false;
            }
            if !self.interaction.is_panning() {
                if self.overlay_registry.is_open(OverlayId::ContextMenu) {
                    self.space_held = false;
                    self.space_pan_used = true;
                    self.close_all_overlays();
                    return true;
                }
                if let Some(aid) = self.hovered_atom_for_key() {
                    self.space_held = false;
                    self.space_pan_used = true;
                    return self.request_context_menu_for(Some(aid), None);
                }
            }
            self.space_held = true;
            self.space_pan_used = false;
            return true;
        }
        if key == "Shift" || key == "Alt" {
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
            let next = !self.help_open;
            self.set_help_open(next);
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
        if lower == "c" {
            if let Some(aid) = self.hovered_atom_for_key() {
                let _ = self.apply_atom_element(aid, "C");
                self.refresh_hover_at_key();
            } else {
                self.recenter_view();
            }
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
                self.refresh_hover_at_key();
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
        if self.help_open
            || self.settings_open
            || self.text_panel_open
            || self.tour.active
            || self.overlay_registry.is_open(OverlayId::ContextMenu)
            || self.overlay_registry.is_open(OverlayId::ElementPicker)
            || self.overlay_registry.is_open(OverlayId::RingTemplatePicker)
        {
            self.help_open = false;
            self.settings_open = false;
            self.text_panel_open = false;
            if self.tour.active {
                self.tour.close(false);
            }
            self.close_all_overlays();
            return true;
        }
        if self.cancel_interaction() {
            self.refresh_hover_at_key();
            return true;
        }
        if self.has_any_selection() {
            self.clear_selection();
            self.refresh_hover_at_key();
            return true;
        }
        if self.active_tool != "single" {
            let _ = self.set_tool("single");
            self.refresh_hover_at_key();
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
        if key == "Alt" {
            self.alt_held = false;
            self.refresh_hover_at_key();
            return;
        }
        if key == " " {
            let was_held = self.space_held;
            let was_pan = self.space_pan_used;
            self.space_held = false;
            self.space_pan_used = false;
            if was_held
                && !was_pan
                && self.interaction.is_idle()
                && !self.help_open
                && !self.settings_open
                && !self.text_panel_open
                && !self.tour.active
                && !self.text_editor_open
                && !self.overlay_registry.is_open(OverlayId::ElementPicker)
                && !self.overlay_registry.is_open(OverlayId::RingTemplatePicker)
            {
                self.trigger_space_context_menu();
            }
        }
        if key == "Shift" {
            self.refresh_hover_at_key();
        }
    }

    fn trigger_space_context_menu(&mut self) {
        if self.overlay_registry.is_open(OverlayId::ContextMenu) {
            self.close_all_overlays();
            return;
        }
        if !self.overlay_registry.is_enabled(OverlayId::ContextMenu) {
            return;
        }

        let mut atom_id = self.hover.target_atom_id.filter(|aid| {
            self.scene
                .atoms
                .iter()
                .find(|a| a.id == *aid)
                .is_some_and(|a| !self.hidden_molecules.contains(a.molecule_id.as_str()))
        });
        let mut bond_id = if atom_id.is_some() {
            None
        } else {
            self.hover
                .target_bond_id
                .filter(|bid| self.visible_bond_at_id(*bid).is_some())
        };
        let (wx, wy) = if let Some(p) = self.last_pointer_world {
            if atom_id.is_none() && bond_id.is_none() {
                atom_id = self.hit_visible_atom_id(p.x, p.y);
                if atom_id.is_none() {
                    bond_id = self.hit_visible_bond_id(p.x, p.y);
                }
            }
            (p.x, p.y)
        } else {
            if atom_id.is_none() && bond_id.is_none() && self.selected_atom_ids.len() == 1 {
                atom_id = self.selected_atom_ids.iter().copied().next().filter(|aid| {
                    self.scene
                        .atoms
                        .iter()
                        .find(|a| a.id == *aid)
                        .is_some_and(|a| !self.hidden_molecules.contains(a.molecule_id.as_str()))
                });
            }
            if let Some(aid) = atom_id {
                self.scene
                    .atoms
                    .iter()
                    .find(|a| a.id == aid)
                    .map_or((220.0, 180.0), |a| (a.x, a.y))
            } else {
                let c = self
                    .camera
                    .screen_to_world(self.camera.width * 0.5, self.camera.height * 0.5);
                (c.x, c.y)
            }
        };

        let anchor = if let Some(aid) = atom_id {
            self.scene
                .atoms
                .iter()
                .find(|a| a.id == aid)
                .map_or(Point::new(wx, wy), |a| Point::new(a.x, a.y))
        } else if let Some(bid) = bond_id {
            self.visible_bond_at_id(bid)
                .unwrap_or_else(|| Point::new(wx, wy))
        } else {
            Point::new(wx, wy)
        };
        let scr = self.camera.world_to_screen(anchor.x, anchor.y);
        self.overlay_registry.set_open(OverlayId::ContextMenu, true);
        self.pending_overlay = OverlayRequest::ContextMenu {
            atom_id,
            bond_id,
            wx: anchor.x,
            wy: anchor.y,
            client_x: scr.x,
            client_y: scr.y,
        };
    }

    pub(super) fn hit_visible_atom_id(&self, wx: f64, wy: f64) -> Option<AtomId> {
        let mut best: Option<AtomId> = None;
        let mut best_dist = HIT_ATOM_RADIUS;
        for atom in &self.scene.atoms {
            if self.hidden_molecules.contains(atom.molecule_id.as_str()) {
                continue;
            }
            let d = (atom.x - wx).hypot(atom.y - wy);
            if d <= best_dist {
                best_dist = d;
                best = Some(atom.id);
            }
        }
        best
    }

    pub(super) fn hit_visible_bond_id(&self, wx: f64, wy: f64) -> Option<BondId> {
        let by_id: HashMap<AtomId, &AtomNode> =
            self.scene.atoms.iter().map(|a| (a.id, a)).collect();
        let mut best: Option<BondId> = None;
        let mut best_dist = HIT_BOND_DISTANCE;
        for bond in &self.scene.bonds {
            let (Some(&a1), Some(&a2)) = (by_id.get(&bond.a), by_id.get(&bond.b)) else {
                continue;
            };
            if self.hidden_molecules.contains(a1.molecule_id.as_str())
                || self.hidden_molecules.contains(a2.molecule_id.as_str())
            {
                continue;
            }
            let d = dist_to_segment(wx, wy, a1.x, a1.y, a2.x, a2.y);
            if d <= best_dist {
                best_dist = d;
                best = Some(bond.id);
            }
        }
        best
    }

    pub(super) fn visible_bond_at_id(&self, bid: BondId) -> Option<Point> {
        let bond: &BondEdge = self.scene.bonds.iter().find(|b| b.id == bid)?;
        let a1 = self.scene.atoms.iter().find(|a| a.id == bond.a)?;
        let a2 = self.scene.atoms.iter().find(|a| a.id == bond.b)?;
        if self.hidden_molecules.contains(a1.molecule_id.as_str())
            || self.hidden_molecules.contains(a2.molecule_id.as_str())
        {
            return None;
        }
        Some(Point::new((a1.x + a2.x) * 0.5, (a1.y + a2.y) * 0.5))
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
