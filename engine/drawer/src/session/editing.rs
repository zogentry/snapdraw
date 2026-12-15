use super::{BondStyleName, DrawerError, DrawerSession};
use crate::render_cache::estimate_text_box_size_styled;
use serde_json::{json, Value};
use snapdraw_core::codec::ChemicalFormat;
use snapdraw_core::ionic::{
    counterion_key, next_counterion, parent_charge_for_counterion, preferred_charge_mode,
    ChargeMode, COUNTERION_CYCLE,
};
use snapdraw_core::layout::clean_scene_2d_with_bond_length;
use snapdraw_core::model::{
    ArrowNode, AtomId, AtomNode, BondEdge, BondId, BondOrder, BondStereo, DoubleOrient, MoleculeId,
    Point, SceneSnapshot, TextNode, VisualRectNode,
};
use snapdraw_core::scene::{
    delete_atoms, delete_bond, delete_molecule, duplicate_atoms, flip_atoms, nudge_atoms,
    optimal_extension_angle, regular_polygon_blank, resolve_transform_plan,
    resolve_transform_plans, rotate_atoms, FlipAxis, HoverPlan, TransformPlan,
};
use snapdraw_core::stereo::{perceive_stereochemistry, StereoAnnotation};
use snapdraw_web_ui::ring_templates::RING_TEMPLATES;
use std::collections::{BTreeSet, HashMap, HashSet};

impl DrawerSession {
    pub fn select_atoms(&mut self, ids: &[AtomId]) {
        self.selected_atom_ids = ids.iter().copied().collect();
        self.selected_text_ids.clear();
        self.selected_arrow_ids.clear();
        self.selected_rect_ids.clear();
        self.prune_selection();
        self.selection_version = self.selection_version.wrapping_add(1);
    }

    pub fn select_texts(&mut self, ids: &[String]) {
        self.selected_atom_ids.clear();
        self.selected_text_ids = ids.iter().cloned().collect();
        self.selected_arrow_ids.clear();
        self.selected_rect_ids.clear();
        self.prune_selection();
        self.selection_version = self.selection_version.wrapping_add(1);
    }

    pub fn select_arrows(&mut self, ids: &[String]) {
        self.selected_atom_ids.clear();
        self.selected_text_ids.clear();
        self.selected_arrow_ids = ids.iter().cloned().collect();
        self.selected_rect_ids.clear();
        self.prune_selection();
        self.selection_version = self.selection_version.wrapping_add(1);
    }

    pub fn select_rects(&mut self, ids: &[String]) {
        self.selected_atom_ids.clear();
        self.selected_text_ids.clear();
        self.selected_arrow_ids.clear();
        self.selected_rect_ids = ids.iter().cloned().collect();
        self.prune_selection();
        self.selection_version = self.selection_version.wrapping_add(1);
    }

    #[must_use]
    pub fn selected_atom_ids(&self) -> Vec<AtomId> {
        self.selected_atom_ids.iter().copied().collect()
    }

    pub fn clear_selection(&mut self) {
        self.hovered_mol_id = None;
        self.hovered_text_id = None;
        self.hovered_arrow_id = None;
        self.hovered_rect_id = None;
        self.hovered_shape_handle = None;
        self.sidebar_select_anchor = None;
        if self.has_any_selection() || self.custom_pivot.is_some() {
            self.selected_atom_ids.clear();
            self.selected_text_ids.clear();
            self.selected_arrow_ids.clear();
            self.selected_rect_ids.clear();
            self.custom_pivot = None;
            self.selection_version = self.selection_version.wrapping_add(1);
        }
    }

    pub fn select_all(&mut self) {
        self.selected_atom_ids = self
            .scene
            .atoms
            .iter()
            .filter(|a| !self.hidden_molecules.contains(a.molecule_id.as_str()))
            .map(|a| a.id)
            .collect();
        self.selected_text_ids = self
            .scene
            .texts
            .iter()
            .filter(|t| !self.hidden_molecules.contains(&t.id))
            .map(|t| t.id.clone())
            .collect();
        self.selected_arrow_ids = self
            .scene
            .arrows
            .iter()
            .filter(|a| !self.hidden_molecules.contains(&a.id))
            .map(|a| a.id.clone())
            .collect();
        self.selected_rect_ids = self
            .scene
            .rects
            .iter()
            .filter(|r| !self.hidden_molecules.contains(&r.id))
            .map(|r| r.id.clone())
            .collect();
        self.selection_version = self.selection_version.wrapping_add(1);
    }

    pub fn clear_canvas(&mut self) {
        if self.scene.atoms.is_empty()
            && self.scene.arrows.is_empty()
            && self.scene.texts.is_empty()
            && self.scene.rects.is_empty()
        {
            return;
        }
        self.selected_atom_ids.clear();
        self.selected_text_ids.clear();
        self.selected_arrow_ids.clear();
        self.selected_rect_ids.clear();
        self.hidden_molecules.clear();
        self.sidebar_select_anchor = None;
        self.custom_pivot = None;
        self.bond_cycle_start.clear();
        self.paste_count = 0;
        self.text_editor_open = false;
        self.active_editing_text_id = None;
        self.hover = HoverPlan::empty();
        self.selection_version = self.selection_version.wrapping_add(1);
        self.commit_mutation(|draft| {
            draft.atoms.clear();
            draft.bonds.clear();
            draft.arrows.clear();
            draft.texts.clear();
            draft.rects.clear();
            draft.molecule_safety.clear();
        });
    }

    pub fn delete_molecule(&mut self, mol_id: &MoleculeId) {
        if self.scene.atoms.iter().any(|a| &a.molecule_id == mol_id) {
            self.commit_mutation(|draft| delete_molecule(draft, mol_id));
        } else if self.scene.arrows.iter().any(|r| r.id == mol_id.as_str()) {
            let target = mol_id.as_str().to_owned();
            self.commit_mutation(|draft| draft.arrows.retain(|r| r.id != target));
        } else if self.scene.texts.iter().any(|t| t.id == mol_id.as_str()) {
            let target = mol_id.as_str().to_owned();
            self.commit_mutation(|draft| draft.texts.retain(|t| t.id != target));
        } else if self.scene.rects.iter().any(|r| r.id == mol_id.as_str()) {
            let target = mol_id.as_str().to_owned();
            self.commit_mutation(|draft| draft.rects.retain(|r| r.id != target));
        }
    }

    pub(super) fn delete_ids_atomic(
        &mut self,
        remove_atoms: &[AtomId],
        remove_texts: &HashSet<String>,
        remove_arrows: &HashSet<String>,
        remove_rects: &HashSet<String>,
    ) -> bool {
        if remove_atoms.is_empty()
            && remove_texts.is_empty()
            && remove_arrows.is_empty()
            && remove_rects.is_empty()
        {
            return false;
        }
        self.clear_selection();
        self.commit_mutation(|draft| {
            if !remove_atoms.is_empty() {
                delete_atoms(draft, remove_atoms);
            }
            if !remove_texts.is_empty() {
                draft.texts.retain(|t| !remove_texts.contains(&t.id));
            }
            if !remove_arrows.is_empty() {
                draft.arrows.retain(|a| !remove_arrows.contains(&a.id));
            }
            if !remove_rects.is_empty() {
                draft.rects.retain(|r| !remove_rects.contains(&r.id));
            }
        });
        true
    }

    pub fn delete_selected_atoms(&mut self) {
        if !self.has_any_selection() {
            return;
        }
        let remove_atoms: Vec<AtomId> = self.selected_atom_ids.iter().copied().collect();
        let remove_texts: HashSet<String> = self.selected_text_ids.iter().cloned().collect();
        let remove_arrows: HashSet<String> = self.selected_arrow_ids.iter().cloned().collect();
        let remove_rects: HashSet<String> = self.selected_rect_ids.iter().cloned().collect();
        let _ = self.delete_ids_atomic(&remove_atoms, &remove_texts, &remove_arrows, &remove_rects);
    }

    pub fn delete_hovered_target(&mut self) -> bool {
        let hovered_atom = self
            .hover
            .target_atom_id
            .filter(|aid| {
                self.scene.atoms.iter().any(|a| {
                    a.id == *aid && !self.hidden_molecules.contains(a.molecule_id.as_str())
                })
            })
            .or_else(|| {
                self.last_pointer_world
                    .and_then(|p| self.hit_visible_atom_at(p.x, p.y, &[]).map(|a| a.id))
            });
        if let Some(aid) = hovered_atom {
            self.commit_mutation(|draft| delete_atoms(draft, &[aid]));
            self.refresh_hover_at_last_pointer();
            return true;
        }

        let hovered_bond = self
            .hover
            .target_bond_id
            .filter(|bid| self.visible_bond_at_id(*bid).is_some())
            .or_else(|| {
                self.last_pointer_world
                    .and_then(|p| self.hit_visible_bond_at(p.x, p.y, None, None).map(|b| b.id))
            });
        if let Some(bid) = hovered_bond {
            self.commit_mutation(|draft| {
                let _ = delete_bond(draft, bid);
            });
            self.refresh_hover_at_last_pointer();
            return true;
        }

        let hovered_text = self
            .hovered_text_id
            .clone()
            .filter(|tid| {
                !self.hidden_molecules.contains(tid)
                    && self.scene.texts.iter().any(|t| t.id == *tid)
            })
            .or_else(|| {
                self.last_pointer_world
                    .and_then(|p| self.hit_text(p.x, p.y))
            });
        if let Some(tid) = hovered_text {
            if self.delete_text(&tid) {
                self.refresh_hover_at_last_pointer();
                return true;
            }
        }

        let hovered_arrow = self
            .hovered_arrow_id
            .clone()
            .filter(|aid| {
                !self.hidden_molecules.contains(aid)
                    && self.scene.arrows.iter().any(|a| a.id == *aid)
            })
            .or_else(|| {
                self.last_pointer_world
                    .and_then(|p| self.hit_arrow_visible(p.x, p.y))
            });
        if let Some(aid) = hovered_arrow {
            self.commit_mutation(|draft| draft.arrows.retain(|a| a.id != aid));
            self.refresh_hover_at_last_pointer();
            return true;
        }

        let hovered_rect = self
            .hovered_rect_id
            .clone()
            .filter(|rid| {
                !self.hidden_molecules.contains(rid)
                    && self.scene.rects.iter().any(|r| r.id == *rid)
            })
            .or_else(|| {
                self.last_pointer_world
                    .and_then(|p| self.hit_rect_border_visible(p.x, p.y))
            });
        if let Some(rid) = hovered_rect {
            self.commit_mutation(|draft| draft.rects.retain(|r| r.id != rid));
            self.refresh_hover_at_last_pointer();
            return true;
        }
        false
    }

    fn refresh_hover_at_last_pointer(&mut self) {
        if let Some(p) = self.last_pointer_world {
            self.hover = self.compute_hover_at(p.x, p.y);
            let clear_bond_atom =
                self.hover.target_atom_id.is_none() && self.hover.target_bond_id.is_none();
            self.hovered_text_id = if clear_bond_atom {
                self.hit_text(p.x, p.y)
            } else {
                None
            };
            self.hovered_arrow_id = if clear_bond_atom && self.hovered_text_id.is_none() {
                self.hit_arrow_visible(p.x, p.y)
            } else {
                None
            };
            self.hovered_rect_id = if clear_bond_atom
                && self.hovered_text_id.is_none()
                && self.hovered_arrow_id.is_none()
            {
                self.hit_rect_border_visible(p.x, p.y)
            } else {
                None
            };
        } else {
            self.hover = HoverPlan::empty();
            self.hovered_text_id = None;
            self.hovered_arrow_id = None;
            self.hovered_rect_id = None;
        }
    }

    #[must_use]
    pub fn active_transform_plan(&self) -> Option<TransformPlan> {
        let ids: Vec<AtomId> = self.selected_atom_ids.iter().copied().collect();
        resolve_transform_plan(&self.scene, &ids, self.custom_pivot)
    }

    fn selected_transform_pivot(&self) -> Option<Point> {
        if let Some(p) = self.custom_pivot {
            return Some(p);
        }
        let mut sx = 0.0;
        let mut sy = 0.0;
        let mut count = 0usize;
        for a in &self.scene.atoms {
            if self.selected_atom_ids.contains(&a.id) {
                sx += a.x;
                sy += a.y;
                count += 1;
            }
        }
        for t in &self.scene.texts {
            if self.selected_text_ids.contains(&t.id) {
                let [tx, ty, tw, th] = self.text_bounds(t);
                sx += tx + tw * 0.5;
                sy += ty + th * 0.5;
                count += 1;
            }
        }
        for arr in &self.scene.arrows {
            if self.selected_arrow_ids.contains(&arr.id) {
                sx += (arr.x1 + arr.x2) * 0.5;
                sy += (arr.y1 + arr.y2) * 0.5;
                count += 1;
            }
        }
        for r in &self.scene.rects {
            if self.selected_rect_ids.contains(&r.id) {
                sx += r.x + r.width * 0.5;
                sy += r.y + r.height * 0.5;
                count += 1;
            }
        }
        (count > 0).then(|| Point::new(sx / count as f64, sy / count as f64))
    }

    pub fn rotate_selected(&mut self, degrees: f64) -> bool {
        let ids: Vec<AtomId> = self.selected_atom_ids.iter().copied().collect();
        let text_ids: HashSet<String> = self.selected_text_ids.iter().cloned().collect();
        let arrow_ids: HashSet<String> = self.selected_arrow_ids.iter().cloned().collect();
        let rect_ids: HashSet<String> = self.selected_rect_ids.iter().cloned().collect();
        if text_ids.is_empty() && arrow_ids.is_empty() && rect_ids.is_empty() {
            if resolve_transform_plans(&self.scene, &ids, self.custom_pivot).is_empty() {
                return false;
            }
            let pivot = self.custom_pivot;
            return self.commit_mutation(|draft| rotate_atoms(draft, &ids, degrees, pivot));
        }
        let total = ids.len() + text_ids.len() + arrow_ids.len() + rect_ids.len();
        if total == 0 || (total < 2 && arrow_ids.is_empty() && self.custom_pivot.is_none()) {
            return false;
        }
        let Some(pivot) = self.selected_transform_pivot() else {
            return false;
        };
        let (sin, cos) = degrees.to_radians().sin_cos();
        let rot = |x: f64, y: f64| -> (f64, f64) {
            let dx = x - pivot.x;
            let dy = y - pivot.y;
            (pivot.x + dx * cos - dy * sin, pivot.y + dx * sin + dy * cos)
        };
        self.commit_mutation(|draft| {
            let mut changed = false;
            if !ids.is_empty() {
                changed |= rotate_atoms(draft, &ids, degrees, Some(pivot));
            }
            for txt in &mut draft.texts {
                if text_ids.contains(&txt.id) {
                    let (w, h) = estimate_text_box_size_styled(
                        &txt.content,
                        txt.font_size.unwrap_or(16.0),
                        txt.bold,
                    );
                    let (nx, ny) = rot(txt.x + w * 0.5, txt.y + h * 0.5);
                    txt.x = nx - w * 0.5;
                    txt.y = ny - h * 0.5;
                    changed = true;
                }
            }
            for arr in &mut draft.arrows {
                if arrow_ids.contains(&arr.id) {
                    let (nx1, ny1) = rot(arr.x1, arr.y1);
                    let (nx2, ny2) = rot(arr.x2, arr.y2);
                    arr.x1 = nx1;
                    arr.y1 = ny1;
                    arr.x2 = nx2;
                    arr.y2 = ny2;
                    changed = true;
                }
            }
            for rect in &mut draft.rects {
                if rect_ids.contains(&rect.id) {
                    let (nx, ny) = rot(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
                    rect.x = nx - rect.width * 0.5;
                    rect.y = ny - rect.height * 0.5;
                    changed = true;
                }
            }
            changed
        })
    }

    pub fn flip_selected(&mut self, axis: FlipAxis) -> bool {
        let ids: Vec<AtomId> = self.selected_atom_ids.iter().copied().collect();
        let text_ids: HashSet<String> = self.selected_text_ids.iter().cloned().collect();
        let arrow_ids: HashSet<String> = self.selected_arrow_ids.iter().cloned().collect();
        let rect_ids: HashSet<String> = self.selected_rect_ids.iter().cloned().collect();
        if text_ids.is_empty() && arrow_ids.is_empty() && rect_ids.is_empty() {
            if resolve_transform_plans(&self.scene, &ids, self.custom_pivot).is_empty() {
                return false;
            }
            let pivot = self.custom_pivot;
            return self.commit_mutation(|draft| flip_atoms(draft, &ids, axis, pivot));
        }
        let total = ids.len() + text_ids.len() + arrow_ids.len() + rect_ids.len();
        if total == 0 || (total < 2 && arrow_ids.is_empty() && self.custom_pivot.is_none()) {
            return false;
        }
        let Some(pivot) = self.selected_transform_pivot() else {
            return false;
        };
        self.commit_mutation(|draft| {
            let mut changed = false;
            if !ids.is_empty() {
                changed |= flip_atoms(draft, &ids, axis, Some(pivot));
            }
            for txt in &mut draft.texts {
                if text_ids.contains(&txt.id) {
                    let (w, h) = estimate_text_box_size_styled(
                        &txt.content,
                        txt.font_size.unwrap_or(16.0),
                        txt.bold,
                    );
                    match axis {
                        FlipAxis::Horizontal => txt.x = 2.0 * pivot.x - (txt.x + w),
                        FlipAxis::Vertical => txt.y = 2.0 * pivot.y - (txt.y + h),
                    }
                    changed = true;
                }
            }
            for arr in &mut draft.arrows {
                if arrow_ids.contains(&arr.id) {
                    match axis {
                        FlipAxis::Horizontal => {
                            arr.x1 = 2.0 * pivot.x - arr.x1;
                            arr.x2 = 2.0 * pivot.x - arr.x2;
                        }
                        FlipAxis::Vertical => {
                            arr.y1 = 2.0 * pivot.y - arr.y1;
                            arr.y2 = 2.0 * pivot.y - arr.y2;
                        }
                    }
                    changed = true;
                }
            }
            for rect in &mut draft.rects {
                if rect_ids.contains(&rect.id) {
                    match axis {
                        FlipAxis::Horizontal => rect.x = 2.0 * pivot.x - (rect.x + rect.width),
                        FlipAxis::Vertical => rect.y = 2.0 * pivot.y - (rect.y + rect.height),
                    }
                    changed = true;
                }
            }
            changed
        })
    }

    pub fn nudge_selected(&mut self, dx: f64, dy: f64) -> bool {
        if !dx.is_finite() || !dy.is_finite() {
            return false;
        }
        let ids: Vec<AtomId> = self.selected_atom_ids.iter().copied().collect();
        let text_ids: HashSet<String> = self.selected_text_ids.iter().cloned().collect();
        let arrow_ids: HashSet<String> = self.selected_arrow_ids.iter().cloned().collect();
        let rect_ids: HashSet<String> = self.selected_rect_ids.iter().cloned().collect();
        if ids.is_empty() && text_ids.is_empty() && arrow_ids.is_empty() && rect_ids.is_empty() {
            return false;
        }
        self.commit_mutation(|draft| {
            let mut moved = false;
            if !ids.is_empty() {
                moved |= nudge_atoms(draft, &ids, dx, dy);
            }
            for txt in &mut draft.texts {
                if text_ids.contains(&txt.id) {
                    txt.x += dx;
                    txt.y += dy;
                    moved = true;
                }
            }
            for arr in &mut draft.arrows {
                if arrow_ids.contains(&arr.id) {
                    arr.x1 += dx;
                    arr.y1 += dy;
                    arr.x2 += dx;
                    arr.y2 += dy;
                    moved = true;
                }
            }
            for rect in &mut draft.rects {
                if rect_ids.contains(&rect.id) {
                    rect.x += dx;
                    rect.y += dy;
                    moved = true;
                }
            }
            moved
        })
    }

    pub(super) fn duplicate_selection_into_scene(
        draft: &mut SceneSnapshot,
        sel: &super::SavedSelection,
        dx: f64,
        dy: f64,
        next_aux_seq: &mut u64,
    ) -> (Vec<AtomId>, Vec<String>, Vec<String>, Vec<String>) {
        let duplicated_atoms = if sel.atom_ids.is_empty() {
            Vec::new()
        } else {
            duplicate_atoms(draft, &sel.atom_ids, dx, dy)
        };
        let mut cloned_texts = Vec::new();
        for tid in &sel.text_ids {
            if let Some(src) = draft.texts.iter().find(|t| &t.id == tid).cloned() {
                let new_id = loop {
                    *next_aux_seq = next_aux_seq.saturating_add(1);
                    let cand = format!("text-{}", *next_aux_seq);
                    if !draft.texts.iter().any(|t| t.id == cand) {
                        break cand;
                    }
                };
                draft.texts.push(TextNode {
                    id: new_id.clone(),
                    x: src.x + dx,
                    y: src.y + dy,
                    content: src.content,
                    font_size: src.font_size,
                    font_family: src.font_family,
                    fill: src.fill,
                    bold: src.bold,
                    italic: src.italic,
                    underline: src.underline,
                });
                cloned_texts.push(new_id);
            }
        }
        let mut cloned_arrows = Vec::new();
        for aid in &sel.arrow_ids {
            if let Some(src) = draft.arrows.iter().find(|a| &a.id == aid).cloned() {
                let new_id = loop {
                    *next_aux_seq = next_aux_seq.saturating_add(1);
                    let cand = format!("arrow-{}", *next_aux_seq);
                    if !draft.arrows.iter().any(|a| a.id == cand) {
                        break cand;
                    }
                };
                draft.arrows.push(ArrowNode {
                    id: new_id.clone(),
                    x1: src.x1 + dx,
                    y1: src.y1 + dy,
                    x2: src.x2 + dx,
                    y2: src.y2 + dy,
                    ..src
                });
                cloned_arrows.push(new_id);
            }
        }
        let mut cloned_rects = Vec::new();
        for rid in &sel.rect_ids {
            if let Some(src) = draft.rects.iter().find(|r| &r.id == rid).cloned() {
                let new_id = loop {
                    *next_aux_seq = next_aux_seq.saturating_add(1);
                    let cand = format!("rect-{}", *next_aux_seq);
                    if !draft.rects.iter().any(|r| r.id == cand) {
                        break cand;
                    }
                };
                draft.rects.push(VisualRectNode {
                    id: new_id.clone(),
                    x: src.x + dx,
                    y: src.y + dy,
                    ..src
                });
                cloned_rects.push(new_id);
            }
        }
        (duplicated_atoms, cloned_texts, cloned_arrows, cloned_rects)
    }

    pub fn duplicate_selected(&mut self) -> Vec<AtomId> {
        if !self.has_any_selection() {
            return Vec::new();
        }
        let sel = super::SavedSelection {
            atom_ids: self.selected_atom_ids.iter().copied().collect(),
            text_ids: self.selected_text_ids.iter().cloned().collect(),
            arrow_ids: self.selected_arrow_ids.iter().cloned().collect(),
            rect_ids: self.selected_rect_ids.iter().cloned().collect(),
        };
        let offset = self.policy.gesture.duplicate_offset_px;
        let mut aux_seq = self.next_aux_seq;
        let (new_ids, new_texts, new_arrows, new_rects) = self.commit_mutation(|draft| {
            Self::duplicate_selection_into_scene(draft, &sel, offset, offset, &mut aux_seq)
        });
        self.next_aux_seq = aux_seq;
        self.selected_atom_ids = new_ids.iter().copied().collect();
        self.selected_text_ids = new_texts.into_iter().collect();
        self.selected_arrow_ids = new_arrows.into_iter().collect();
        self.selected_rect_ids = new_rects.into_iter().collect();
        self.custom_pivot = None;
        self.selection_version = self.selection_version.wrapping_add(1);
        new_ids
    }

    fn scene_content_bounds(scene: &SceneSnapshot) -> Option<(f64, f64, f64, f64)> {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for a in &scene.atoms {
            min_x = min_x.min(a.x);
            min_y = min_y.min(a.y);
            max_x = max_x.max(a.x);
            max_y = max_y.max(a.y);
        }
        for arr in &scene.arrows {
            min_x = min_x.min(arr.x1.min(arr.x2));
            min_y = min_y.min(arr.y1.min(arr.y2));
            max_x = max_x.max(arr.x1.max(arr.x2));
            max_y = max_y.max(arr.y1.max(arr.y2));
        }
        for txt in &scene.texts {
            min_x = min_x.min(txt.x);
            min_y = min_y.min(txt.y);
            max_x = max_x.max(txt.x);
            max_y = max_y.max(txt.y);
        }
        for rect in &scene.rects {
            min_x = min_x.min(rect.x);
            min_y = min_y.min(rect.y);
            max_x = max_x.max(rect.x + rect.width);
            max_y = max_y.max(rect.y + rect.height);
        }
        (min_x.is_finite() && max_x.is_finite() && min_y.is_finite() && max_y.is_finite())
            .then_some((min_x, min_y, max_x, max_y))
    }

    fn remap_and_merge_fragment(
        draft: &mut SceneSnapshot,
        fragment: SceneSnapshot,
        dx: f64,
        dy: f64,
        aux_seq: &mut u64,
    ) -> (Vec<AtomId>, Vec<String>, Vec<String>, Vec<String>) {
        let mut next_aid = draft
            .next_atom_id
            .max(draft.atoms.iter().map(|a| a.id.0 + 1).max().unwrap_or(1));
        let mut next_bid = draft
            .next_bond_id
            .max(draft.bonds.iter().map(|b| b.id.0 + 1).max().unwrap_or(1));
        let mut next_mseq = draft.next_molecule_seq.max(1);

        let mut atom_map: HashMap<AtomId, AtomId> = HashMap::with_capacity(fragment.atoms.len());
        let mut mol_map: HashMap<String, MoleculeId> = HashMap::new();
        let mut new_atom_ids = Vec::with_capacity(fragment.atoms.len());

        for mut atom in fragment.atoms {
            let new_aid = AtomId(next_aid);
            next_aid += 1;
            atom_map.insert(atom.id, new_aid);
            let new_mol = mol_map
                .entry(atom.molecule_id.0.clone())
                .or_insert_with(|| {
                    let m = MoleculeId::new(format!("mol-{next_mseq}"));
                    next_mseq += 1;
                    m
                })
                .clone();
            atom.id = new_aid;
            atom.x += dx;
            atom.y += dy;
            atom.molecule_id = new_mol;
            new_atom_ids.push(new_aid);
            draft.atoms.push(atom);
        }

        for mut bond in fragment.bonds {
            if let (Some(&na), Some(&nb)) = (atom_map.get(&bond.a), atom_map.get(&bond.b)) {
                bond.id = BondId(next_bid);
                next_bid += 1;
                bond.a = na;
                bond.b = nb;
                draft.bonds.push(bond);
            }
        }

        let mut new_arrow_ids = Vec::with_capacity(fragment.arrows.len());
        for mut arr in fragment.arrows {
            *aux_seq = aux_seq.saturating_add(1);
            let nid = format!("arrow-{}", *aux_seq);
            arr.id = nid.clone();
            arr.x1 += dx;
            arr.y1 += dy;
            arr.x2 += dx;
            arr.y2 += dy;
            new_arrow_ids.push(nid);
            draft.arrows.push(arr);
        }

        let mut new_text_ids = Vec::with_capacity(fragment.texts.len());
        for mut txt in fragment.texts {
            *aux_seq = aux_seq.saturating_add(1);
            let nid = format!("text-{}", *aux_seq);
            txt.id = nid.clone();
            txt.x += dx;
            txt.y += dy;
            new_text_ids.push(nid);
            draft.texts.push(txt);
        }

        let mut new_rect_ids = Vec::with_capacity(fragment.rects.len());
        for mut rect in fragment.rects {
            *aux_seq = aux_seq.saturating_add(1);
            let nid = format!("rect-{}", *aux_seq);
            rect.id = nid.clone();
            rect.x += dx;
            rect.y += dy;
            new_rect_ids.push(nid);
            draft.rects.push(rect);
        }

        for (old_mol, safety) in fragment.molecule_safety {
            if let Some(new_mol) = mol_map.get(&old_mol) {
                draft.molecule_safety.insert(new_mol.0.clone(), safety);
            }
        }

        draft.next_atom_id = next_aid;
        draft.next_bond_id = next_bid;
        draft.next_molecule_seq = next_mseq;
        (new_atom_ids, new_text_ids, new_arrow_ids, new_rect_ids)
    }

    /// Copy selected atoms, internal bonds, text annotations, arrows, and rectangles to the internal clipboard.
    pub fn copy_selection(&mut self) -> bool {
        if !self.has_any_selection() {
            return false;
        }
        let atoms: Vec<AtomNode> = self
            .scene
            .atoms
            .iter()
            .filter(|a| self.selected_atom_ids.contains(&a.id))
            .cloned()
            .collect();
        let bonds: Vec<BondEdge> = self
            .scene
            .bonds
            .iter()
            .filter(|b| {
                self.selected_atom_ids.contains(&b.a) && self.selected_atom_ids.contains(&b.b)
            })
            .cloned()
            .collect();
        let texts: Vec<TextNode> = self
            .scene
            .texts
            .iter()
            .filter(|t| self.selected_text_ids.contains(&t.id))
            .cloned()
            .collect();
        let arrows: Vec<ArrowNode> = self
            .scene
            .arrows
            .iter()
            .filter(|a| self.selected_arrow_ids.contains(&a.id))
            .cloned()
            .collect();
        let rects: Vec<VisualRectNode> = self
            .scene
            .rects
            .iter()
            .filter(|r| self.selected_rect_ids.contains(&r.id))
            .cloned()
            .collect();
        if atoms.is_empty() && texts.is_empty() && arrows.is_empty() && rects.is_empty() {
            return false;
        }
        let copied_mols: HashSet<String> = atoms.iter().map(|a| a.molecule_id.0.clone()).collect();
        let molecule_safety = self
            .scene
            .molecule_safety
            .iter()
            .filter(|(k, _)| copied_mols.contains(*k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        self.clipboard = Some(SceneSnapshot {
            atoms,
            bonds,
            arrows,
            texts,
            rects,
            molecule_safety,
            ..SceneSnapshot::empty()
        });
        self.paste_count = 0;
        true
    }

    /// Copy current selection then delete it from the scene in one undoable step.
    pub fn cut_selection(&mut self) -> bool {
        if !self.copy_selection() {
            return false;
        }
        self.delete_selected_atoms();
        true
    }

    fn compute_top_left_paste_delta(
        &self,
        min_x: f64,
        min_y: f64,
        cascade_step: u32,
    ) -> (f64, f64) {
        let step = f64::from(cascade_step % 8) * 18.0;
        let target = if self.camera.scale.is_finite() && self.camera.scale > 1e-4 {
            self.camera.screen_to_world(48.0 + step, 64.0 + step)
        } else {
            snapdraw_core::model::Point::new(48.0 + step, 64.0 + step)
        };
        (target.x - min_x, target.y - min_y)
    }

    fn paste_fragment_top_left(
        &mut self,
        fragment: SceneSnapshot,
    ) -> Result<Vec<AtomId>, DrawerError> {
        if fragment.atoms.is_empty()
            && fragment.arrows.is_empty()
            && fragment.texts.is_empty()
            && fragment.rects.is_empty()
        {
            return Err(DrawerError::InvalidInput("Clipboard is empty.".into()));
        }
        let step = self.paste_count;
        self.paste_count = self.paste_count.saturating_add(1);
        let (dx, dy) = if let Some((min_x, min_y, _, _)) = Self::scene_content_bounds(&fragment) {
            self.compute_top_left_paste_delta(min_x, min_y, step)
        } else {
            (0.0, 0.0)
        };
        let mut aux_seq = self.next_aux_seq;
        let (new_atoms, new_texts, new_arrows, new_rects) = self.commit_mutation(|draft| {
            Self::remap_and_merge_fragment(draft, fragment, dx, dy, &mut aux_seq)
        });
        self.next_aux_seq = aux_seq;
        self.selected_atom_ids = new_atoms.iter().copied().collect();
        self.selected_text_ids = new_texts.into_iter().collect();
        self.selected_arrow_ids = new_arrows.into_iter().collect();
        self.selected_rect_ids = new_rects.into_iter().collect();
        self.custom_pivot = None;
        self.selection_version = self.selection_version.wrapping_add(1);
        Ok(new_atoms)
    }

    /// Paste internal clipboard snippet into the top-left of the visible viewport (with cascade)
    /// and automatically select the pasted items as one undoable edit.
    pub fn paste_clipboard(&mut self) -> Result<Vec<AtomId>, DrawerError> {
        let Some(clip) = self.clipboard.clone() else {
            return Err(DrawerError::InvalidInput("Clipboard is empty.".into()));
        };
        self.paste_fragment_top_left(clip)
    }

    /// Parse pasted external chemical text (SMILES, MOL, SDF, CDXML, JSON) and paste it at the
    /// visible viewport top-left with progressive cascade and automatic selection.
    pub fn paste_text_auto(
        &mut self,
        text: &str,
    ) -> Result<(ChemicalFormat, Vec<AtomId>), DrawerError> {
        let (fmt, scene) = self.codec_registry.decode_auto(text, None)?;
        let ids = self.paste_fragment_top_left(scene)?;
        Ok((fmt, ids))
    }

    /// Import a decoded chemical fragment either replacing the scene (`replace = true`) or merging
    /// cleanly beside existing structures (or viewport center if blank) as one undoable edit.
    pub fn import_fragment(
        &mut self,
        fragment: SceneSnapshot,
        replace: bool,
    ) -> Result<Vec<AtomId>, DrawerError> {
        if fragment.atoms.is_empty()
            && fragment.arrows.is_empty()
            && fragment.texts.is_empty()
            && fragment.rects.is_empty()
        {
            return Err(DrawerError::InvalidInput(
                "Imported chemical snippet contains no atoms or annotations.".into(),
            ));
        }
        if replace {
            let ids: Vec<AtomId> = fragment.atoms.iter().map(|a| a.id).collect();
            let tids: BTreeSet<String> = fragment.texts.iter().map(|t| t.id.clone()).collect();
            self.commit_mutation(|draft| {
                *draft = fragment;
            });
            self.selected_atom_ids = ids.iter().copied().collect();
            self.selected_text_ids = tids;
            self.selected_arrow_ids.clear();
            self.selected_rect_ids.clear();
            self.custom_pivot = None;
            self.selection_version = self.selection_version.wrapping_add(1);
            return Ok(ids);
        }

        let (dx, dy) = if let Some((f_min_x, f_min_y, f_max_x, f_max_y)) =
            Self::scene_content_bounds(&fragment)
        {
            if let Some((_, s_min_y, s_max_x, s_max_y)) = Self::scene_content_bounds(&self.scene) {
                let target_left = s_max_x + 48.0;
                let s_cy = 0.5 * (s_min_y + s_max_y);
                let f_cy = 0.5 * (f_min_y + f_max_y);
                (target_left - f_min_x, s_cy - f_cy)
            } else {
                let vc = self
                    .camera
                    .screen_to_world(self.camera.width * 0.5, self.camera.height * 0.5);
                let f_cx = 0.5 * (f_min_x + f_max_x);
                let f_cy = 0.5 * (f_min_y + f_max_y);
                (vc.x - f_cx, vc.y - f_cy)
            }
        } else {
            (0.0, 0.0)
        };

        let mut aux_seq = self.next_aux_seq;
        let (new_atoms, new_texts, new_arrows, new_rects) = self.commit_mutation(|draft| {
            Self::remap_and_merge_fragment(draft, fragment, dx, dy, &mut aux_seq)
        });
        self.next_aux_seq = aux_seq;
        self.selected_atom_ids = new_atoms.iter().copied().collect();
        self.selected_text_ids = new_texts.into_iter().collect();
        self.selected_arrow_ids = new_arrows.into_iter().collect();
        self.selected_rect_ids = new_rects.into_iter().collect();
        self.custom_pivot = None;
        self.selection_version = self.selection_version.wrapping_add(1);
        Ok(new_atoms)
    }

    /// Detect chemical format automatically from `filename_hint` or text content and import onto canvas.
    pub fn import_text_auto(
        &mut self,
        text: &str,
        filename_hint: Option<&str>,
        replace: bool,
    ) -> Result<(ChemicalFormat, Vec<AtomId>), DrawerError> {
        let (fmt, scene) = self.codec_registry.decode_auto(text, filename_hint)?;
        if fmt == ChemicalFormat::SnapDrawV3
            && replace
            && scene.atoms.is_empty()
            && scene.arrows.is_empty()
            && scene.texts.is_empty()
            && scene.rects.is_empty()
        {
            self.clear_selection();
            self.commit_mutation(|draft| {
                *draft = scene;
            });
            return Ok((fmt, Vec::new()));
        }
        let ids = self.import_fragment(scene, replace)?;
        Ok((fmt, ids))
    }

    /// Normalize bond lengths and clean 2D coordinates on selected components (or entire scene if no selection).
    pub fn clean_selection_or_all(&mut self) -> Result<bool, DrawerError> {
        if self.scene.atoms.is_empty() {
            return Ok(false);
        }
        let sel: Option<HashSet<AtomId>> = (!self.selected_atom_ids.is_empty())
            .then(|| self.selected_atom_ids.iter().copied().collect());
        let cleaned =
            clean_scene_2d_with_bond_length(&self.scene, sel.as_ref(), self.style.bond_length_px);
        let changed = cleaned.atoms != self.scene.atoms;
        if changed {
            self.commit_mutation(|draft| {
                draft.atoms = cleaned.atoms;
            });
        }
        Ok(changed)
    }

    /// Perceive current CIP `(R)/(S)` and `(E)/(Z)` stereochemical annotations on `self.scene`.
    #[must_use]
    pub fn stereo_annotations(&self) -> Vec<StereoAnnotation> {
        perceive_stereochemistry(&self.scene)
    }

    /// Cycle an atom's formal charge + paired counterion ion (`Cl- -> Br- -> I- -> Li+ -> Na+ -> K+`)
    /// in one atomic undoable edit.
    pub fn cycle_atom_counterion(&mut self, atom_id: AtomId) -> Result<Value, DrawerError> {
        let Some(parent) = self.scene.atoms.iter().find(|a| a.id == atom_id).cloned() else {
            return Err(DrawerError::NotFound(format!("Atom {atom_id} not found.")));
        };
        self.clear_selection();

        let existing_id = self.find_nearby_counterion(atom_id, &parent);
        let (prev_key, mode) = if let Some(cid) = existing_id {
            let cur = self
                .scene
                .atoms
                .iter()
                .find(|a| a.id == cid)
                .expect("checked");
            let m = if cur.charge < 0 {
                ChargeMode::Cationic
            } else {
                ChargeMode::Anionic
            };
            (Some(counterion_key(&cur.element, cur.charge)), m)
        } else {
            (None, preferred_charge_mode(&parent.element))
        };

        let spec = next_counterion(prev_key.as_deref(), mode);
        let next_parent_charge = parent_charge_for_counterion(spec.key);
        let ext_angle = optimal_extension_angle(&self.scene, atom_id);
        let counterion_dist = self.policy.gesture.counterion_offset_px;
        let counterion_x = parent.x + counterion_dist * ext_angle.cos();
        let counterion_y = parent.y + counterion_dist * ext_angle.sin();

        let (counterion_atom_id, parent_charge) = self.commit_mutation(|draft| {
            if let Some(p) = draft.atoms.iter_mut().find(|a| a.id == atom_id) {
                p.charge = next_parent_charge;
            }
            let cid = if let Some(eid) = existing_id {
                if let Some(c) = draft.atoms.iter_mut().find(|a| a.id == eid) {
                    c.element = spec.symbol.to_owned();
                    c.label = None;
                    c.charge = i32::from(spec.charge);
                    c.isotope = None;
                }
                eid
            } else {
                let nid = draft.allocate_atom_id();
                let mol_id = draft.allocate_molecule_id();
                draft.atoms.push(AtomNode {
                    id: nid,
                    x: counterion_x,
                    y: counterion_y,
                    element: spec.symbol.to_owned(),
                    label: None,
                    charge: i32::from(spec.charge),
                    isotope: None,
                    molecule_id: mol_id,
                });
                nid
            };
            (cid, next_parent_charge)
        });

        Ok(json!({
            "atomId": atom_id.0,
            "parentCharge": parent_charge,
            "counterionAtomId": counterion_atom_id.0,
            "counterionKey": spec.key,
            "counterionSymbol": spec.symbol,
            "counterionCharge": spec.charge,
        }))
    }

    fn find_nearby_counterion(&self, atom_id: AtomId, parent: &AtomNode) -> Option<AtomId> {
        let mut bonded_deg: HashMap<AtomId, usize> = HashMap::new();
        for b in &self.scene.bonds {
            *bonded_deg.entry(b.a).or_insert(0) += 1;
            *bonded_deg.entry(b.b).or_insert(0) += 1;
        }
        self.scene
            .atoms
            .iter()
            .filter(|a| {
                a.id != atom_id
                    && bonded_deg.get(&a.id).copied().unwrap_or(0) == 0
                    && a.charge != 0
                    && COUNTERION_CYCLE.iter().any(|c| c.symbol == a.element)
                    && (a.x - parent.x).hypot(a.y - parent.y) <= 48.0
            })
            .min_by(|a, b| {
                let da = (a.x - parent.x).hypot(a.y - parent.y);
                let db = (b.x - parent.x).hypot(b.y - parent.y);
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|a| a.id)
    }

    pub fn apply_atom_label(&mut self, atom_id: AtomId, label: &str) -> Result<(), DrawerError> {
        let trimmed = label.trim();
        if trimmed.is_empty() {
            return Err(DrawerError::InvalidInput(
                "Atom label cannot be empty.".to_owned(),
            ));
        }
        if !self.scene.atoms.iter().any(|a| a.id == atom_id) {
            return Err(DrawerError::NotFound(format!("Atom {atom_id} not found.")));
        }
        self.clear_selection();
        let (el, display_lbl, iso) = snapdraw_core::normalize_atom_label_meta(trimmed);
        self.commit_mutation(|draft| {
            if let Some(target) = draft.atoms.iter_mut().find(|a| a.id == atom_id) {
                target.element = el.to_owned();
                target.label = display_lbl.clone();
                target.isotope = iso;
            }
        });
        Ok(())
    }

    pub fn apply_atom_element(
        &mut self,
        atom_id: AtomId,
        element: &str,
    ) -> Result<(), DrawerError> {
        let trimmed = element.trim();
        let Some(el) = snapdraw_core::element_by_symbol(trimmed) else {
            return Err(DrawerError::InvalidInput(format!(
                "Unknown element symbol: {trimmed}"
            )));
        };
        if !self.scene.atoms.iter().any(|a| a.id == atom_id) {
            return Err(DrawerError::NotFound(format!("Atom {atom_id} not found.")));
        }
        self.clear_selection();
        self.commit_mutation(|draft| {
            if let Some(target) = draft.atoms.iter_mut().find(|a| a.id == atom_id) {
                target.element = el.symbol.to_owned();
                target.label = None;
                target.isotope = None;
            }
        });
        Ok(())
    }

    pub fn increment_atom_charge(
        &mut self,
        atom_id: AtomId,
        delta: i32,
    ) -> Result<i32, DrawerError> {
        if !self.scene.atoms.iter().any(|a| a.id == atom_id) {
            return Err(DrawerError::NotFound(format!("Atom {atom_id} not found.")));
        }
        self.clear_selection();
        let next = self.commit_mutation(|draft| {
            let target = draft
                .atoms
                .iter_mut()
                .find(|a| a.id == atom_id)
                .expect("checked");
            target.charge = target.charge.saturating_add(delta).clamp(-4, 4);
            target.charge
        });
        Ok(next)
    }

    pub fn set_bond_style(
        &mut self,
        bond_id: BondId,
        style: BondStyleName,
    ) -> Result<(), DrawerError> {
        if !self.scene.bonds.iter().any(|b| b.id == bond_id) {
            return Err(DrawerError::NotFound(format!("Bond {bond_id} not found.")));
        }
        self.clear_selection();
        self.bond_cycle_start.remove(&bond_id);
        self.commit_mutation(|draft| {
            if let Some(target) = draft.bonds.iter_mut().find(|b| b.id == bond_id) {
                let (order, stereo, double_orient) = match style {
                    BondStyleName::Single => (BondOrder::Single, BondStereo::None, None),
                    BondStyleName::Wedge => (BondOrder::Single, BondStereo::Wedge, None),
                    BondStyleName::Dash => (BondOrder::Single, BondStereo::Dash, None),
                    BondStyleName::Racemic => (BondOrder::Single, BondStereo::Racemic, None),
                    BondStyleName::Double => (
                        BondOrder::Double,
                        BondStereo::None,
                        Some(DoubleOrient::Center),
                    ),
                    BondStyleName::DoubleLeft => (
                        BondOrder::Double,
                        BondStereo::None,
                        Some(DoubleOrient::Left),
                    ),
                    BondStyleName::DoubleRight => (
                        BondOrder::Double,
                        BondStereo::None,
                        Some(DoubleOrient::Right),
                    ),
                    BondStyleName::DoubleEither => {
                        (BondOrder::Double, BondStereo::DoubleEither, None)
                    }
                    BondStyleName::Triple => (BondOrder::Triple, BondStereo::None, None),
                };
                target.order = order;
                target.stereo = stereo;
                target.double_orient = double_orient;
            }
        });
        Ok(())
    }

    /// Place one of the 61 pure-Rust ring templates at `(x, y)` or auto-offset right of existing atoms.
    pub fn place_ring_template(
        &mut self,
        name: &str,
        target_x: Option<f64>,
        target_y: Option<f64>,
    ) -> Result<Vec<AtomId>, DrawerError> {
        let Some(tpl) = RING_TEMPLATES.iter().find(|t| t.name == name) else {
            return Err(DrawerError::NotFound(format!(
                "Unknown ring template: {name}"
            )));
        };
        self.clear_selection();

        let (cx, cy) = match (target_x, target_y) {
            (Some(x), Some(y)) if x.is_finite() && y.is_finite() => (x, y),
            _ if self.scene.atoms.is_empty() => {
                let center = self
                    .camera
                    .screen_to_world(self.camera.width * 0.5, self.camera.height * 0.5);
                (center.x, center.y)
            }
            _ => {
                let mut max_x = f64::NEG_INFINITY;
                let mut sum_y = 0.0;
                for a in &self.scene.atoms {
                    max_x = max_x.max(a.x);
                    sum_y += a.y;
                }
                (max_x + 115.0, sum_y / self.scene.atoms.len() as f64)
            }
        };

        let bond_len = self.effective_bond_length();
        let created_ids = self.commit_mutation(|draft| {
            let mol_id = draft.allocate_molecule_id();
            let mut atom_map = Vec::with_capacity(tpl.atoms.len());
            for &(el, rx, ry) in tpl.atoms {
                let id = draft.allocate_atom_id();
                atom_map.push(id);
                draft.atoms.push(AtomNode {
                    id,
                    x: cx + rx * bond_len,
                    y: cy + ry * bond_len,
                    element: el.to_owned(),
                    label: None,
                    charge: 0,
                    isotope: None,
                    molecule_id: mol_id.clone(),
                });
            }
            for &(ia, ib, order_raw) in tpl.bonds {
                let (Some(&a), Some(&b)) =
                    (atom_map.get(usize::from(ia)), atom_map.get(usize::from(ib)))
                else {
                    continue;
                };
                let order = match order_raw {
                    2 => BondOrder::Double,
                    3 => BondOrder::Triple,
                    _ => BondOrder::Single,
                };
                let bid = draft.allocate_bond_id();
                draft
                    .bonds
                    .push(BondEdge::new(bid, a, b, order, BondStereo::None, None));
            }
            atom_map
        });
        Ok(created_ids)
    }

    pub fn load_benchmark_grid(&mut self, count: usize) {
        self.clear_selection();
        let bond_len = self.effective_bond_length();
        self.commit_mutation(|draft| {
            draft.atoms.clear();
            draft.bonds.clear();
            draft.arrows.clear();
            draft.texts.clear();
            draft.rects.clear();
            draft.next_atom_id = 1;
            draft.next_bond_id = 1;
            draft.next_molecule_seq = 1;
            let cols = (count as f64).sqrt().ceil().max(1.0) as usize;
            for i in 0..count {
                let col = i % cols;
                let row = i / cols;
                let cx = 80.0 + col as f64 * 130.0;
                let cy = 80.0 + row as f64 * 130.0;
                let mol_id = MoleculeId(format!("bench-mol-{}", i + 1));
                let pts = regular_polygon_blank(cx, cy, 6, bond_len);
                let mut ids = Vec::with_capacity(6);
                for p in pts {
                    let id = draft.allocate_atom_id();
                    draft
                        .atoms
                        .push(AtomNode::carbon(id, p.x, p.y, mol_id.clone()));
                    ids.push(id);
                }
                for k in 0..6 {
                    let bid = draft.allocate_bond_id();
                    draft.bonds.push(BondEdge::new(
                        bid,
                        ids[k],
                        ids[(k + 1) % 6],
                        if k % 2 == 0 {
                            BondOrder::Double
                        } else {
                            BondOrder::Single
                        },
                        BondStereo::None,
                        None,
                    ));
                }
            }
        });
    }

    pub fn recenter_view(&mut self) {
        self.zoom_to_fit_max(1.0);
    }

    pub fn zoom_to_fit(&mut self) {
        self.zoom_to_fit_max(2.0);
    }

    pub fn zoom_to_fit_max(&mut self, max_scale: f64) {
        self.hover = super::HoverPlan::empty();
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut has_visible = false;

        for a in &self.scene.atoms {
            if self.hidden_molecules.contains(a.molecule_id.as_str())
                || !a.x.is_finite()
                || !a.y.is_finite()
            {
                continue;
            }
            has_visible = true;
            min_x = min_x.min(a.x);
            max_x = max_x.max(a.x);
            min_y = min_y.min(a.y);
            max_y = max_y.max(a.y);
        }
        for arr in &self.scene.arrows {
            if self.hidden_molecules.contains(&arr.id)
                || !arr.x1.is_finite()
                || !arr.y1.is_finite()
                || !arr.x2.is_finite()
                || !arr.y2.is_finite()
            {
                continue;
            }
            has_visible = true;
            min_x = min_x.min(arr.x1).min(arr.x2);
            max_x = max_x.max(arr.x1).max(arr.x2);
            min_y = min_y.min(arr.y1).min(arr.y2);
            max_y = max_y.max(arr.y1).max(arr.y2);
        }
        for txt in &self.scene.texts {
            if self.hidden_molecules.contains(&txt.id) {
                continue;
            }
            let [tx, ty, tw, th] = self.text_bounds(txt);
            if !tx.is_finite() || !ty.is_finite() || !tw.is_finite() || !th.is_finite() {
                continue;
            }
            has_visible = true;
            min_x = min_x.min(tx);
            max_x = max_x.max(tx + tw);
            min_y = min_y.min(ty);
            max_y = max_y.max(ty + th);
        }
        for r in &self.scene.rects {
            if self.hidden_molecules.contains(&r.id)
                || !r.x.is_finite()
                || !r.y.is_finite()
                || !r.width.is_finite()
                || !r.height.is_finite()
            {
                continue;
            }
            has_visible = true;
            let rx0 = r.x.min(r.x + r.width);
            let rx1 = r.x.max(r.x + r.width);
            let ry0 = r.y.min(r.y + r.height);
            let ry1 = r.y.max(r.y + r.height);
            min_x = min_x.min(rx0);
            max_x = max_x.max(rx1);
            min_y = min_y.min(ry0);
            max_y = max_y.max(ry1);
        }

        if !has_visible || !min_x.is_finite() || !min_y.is_finite() {
            self.camera.reset();
            return;
        }

        let w = self.camera.width.max(300.0);
        let h = self.camera.height.max(200.0);
        let pad_left = 48.0;
        let pad_right = 48.0;
        let pad_top = 56.0;
        let pad_bottom = 48.0;
        let avail_w = (w - pad_left - pad_right).max(60.0);
        let avail_h = (h - pad_top - pad_bottom).max(60.0);
        let content_w = (max_x - min_x).max(1.0);
        let content_h = (max_y - min_y).max(1.0);
        let upper = max_scale.clamp(self.policy.gesture.zoom_min, self.policy.gesture.zoom_max);
        let scale = (avail_w / content_w)
            .min(avail_h / content_h)
            .clamp(0.1, upper);
        let safe_cx = pad_left + avail_w * 0.5;
        let safe_cy = pad_top + avail_h * 0.5;
        let cx = (min_x + max_x) * 0.5;
        let cy = (min_y + max_y) * 0.5;
        self.camera.scale = scale;
        self.camera.tx = safe_cx - cx * scale;
        self.camera.ty = safe_cy - cy * scale;
    }
}
