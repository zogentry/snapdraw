use super::{BondStyleName, DrawerError, DrawerSession};
use serde_json::{json, Value};
use snapdraw_core::abbreviations::derive_element_from_label;
use snapdraw_core::codec::ChemicalFormat;
use snapdraw_core::elements::is_element_symbol;
use snapdraw_core::ionic::{
    counterion_key, next_counterion, parent_charge_for_counterion, preferred_charge_mode,
    ChargeMode, COUNTERION_CYCLE,
};
use snapdraw_core::layout::clean_scene_2d;
use snapdraw_core::model::{
    AtomId, AtomNode, BondEdge, BondId, BondOrder, BondStereo, DoubleOrient, MoleculeId,
    SceneSnapshot, TextNode,
};
use snapdraw_core::scene::{
    delete_atoms, delete_bond, delete_molecule, duplicate_atoms, flip_atoms, hit_atom, hit_bond,
    nudge_atoms, optimal_extension_angle, regular_polygon_blank, resolve_transform_plan,
    rotate_atoms, FlipAxis, HoverPlan, TransformPlan,
};
use snapdraw_core::stereo::{perceive_stereochemistry, StereoAnnotation};
use snapdraw_web_ui::ring_templates::RING_TEMPLATES;
use std::collections::{BTreeSet, HashMap, HashSet};

impl DrawerSession {
    pub fn select_atoms(&mut self, ids: &[AtomId]) {
        self.selected_atom_ids = ids.iter().copied().collect();
        self.selected_text_ids.clear();
        self.prune_selection();
        self.selection_version = self.selection_version.wrapping_add(1);
    }

    pub fn select_texts(&mut self, ids: &[String]) {
        self.selected_atom_ids.clear();
        self.selected_text_ids = ids.iter().cloned().collect();
        self.prune_selection();
        self.selection_version = self.selection_version.wrapping_add(1);
    }

    #[must_use]
    pub fn selected_atom_ids(&self) -> Vec<AtomId> {
        self.selected_atom_ids.iter().copied().collect()
    }

    pub fn clear_selection(&mut self) {
        self.hovered_mol_id = None;
        if !self.selected_atom_ids.is_empty()
            || !self.selected_text_ids.is_empty()
            || self.custom_pivot.is_some()
        {
            self.selected_atom_ids.clear();
            self.selected_text_ids.clear();
            self.custom_pivot = None;
            self.selection_version = self.selection_version.wrapping_add(1);
        }
    }

    pub fn select_all(&mut self) {
        self.selected_atom_ids = self.scene.atoms.iter().map(|a| a.id).collect();
        self.selected_text_ids = self.scene.texts.iter().map(|t| t.id.clone()).collect();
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
        self.custom_pivot = None;
        self.bond_cycle_start.clear();
        self.paste_count = 0;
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

    pub fn delete_selected_atoms(&mut self) {
        if self.selected_atom_ids.is_empty() && self.selected_text_ids.is_empty() {
            return;
        }
        let remove_atoms: Vec<AtomId> = self.selected_atom_ids.iter().copied().collect();
        let remove_texts: HashSet<String> = self.selected_text_ids.iter().cloned().collect();
        self.clear_selection();
        self.commit_mutation(|draft| {
            if !remove_atoms.is_empty() {
                delete_atoms(draft, &remove_atoms);
            }
            if !remove_texts.is_empty() {
                draft.texts.retain(|t| !remove_texts.contains(&t.id));
            }
        });
    }

    pub fn delete_hovered_target(&mut self) -> bool {
        let hovered_atom = self
            .hover
            .target_atom_id
            .filter(|aid| self.scene.atoms.iter().any(|a| a.id == *aid))
            .or_else(|| {
                self.last_pointer_world
                    .and_then(|p| hit_atom(&self.scene, p.x, p.y).map(|a| a.id))
            });
        if let Some(aid) = hovered_atom {
            self.commit_mutation(|draft| delete_atoms(draft, &[aid]));
            self.refresh_hover_at_last_pointer();
            return true;
        }

        let hovered_bond = self
            .hover
            .target_bond_id
            .filter(|bid| self.scene.bonds.iter().any(|b| b.id == *bid))
            .or_else(|| {
                self.last_pointer_world
                    .and_then(|p| hit_bond(&self.scene, p.x, p.y).map(|b| b.id))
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
            .filter(|tid| self.scene.texts.iter().any(|t| t.id == *tid))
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
        false
    }

    fn refresh_hover_at_last_pointer(&mut self) {
        if let Some(p) = self.last_pointer_world {
            self.hover = self.compute_hover_at(p.x, p.y);
            self.hovered_text_id =
                if self.hover.target_atom_id.is_none() && self.hover.target_bond_id.is_none() {
                    self.hit_text(p.x, p.y)
                } else {
                    None
                };
        } else {
            self.hover = HoverPlan::empty();
            self.hovered_text_id = None;
        }
    }

    #[must_use]
    pub fn active_transform_plan(&self) -> Option<TransformPlan> {
        let ids: Vec<AtomId> = self.selected_atom_ids.iter().copied().collect();
        resolve_transform_plan(&self.scene, &ids, self.custom_pivot)
    }

    pub fn rotate_selected(&mut self, degrees: f64) -> bool {
        if self.active_transform_plan().is_none() {
            return false;
        }
        let ids: Vec<AtomId> = self.selected_atom_ids.iter().copied().collect();
        let pivot = self.custom_pivot;
        self.commit_mutation(|draft| rotate_atoms(draft, &ids, degrees, pivot))
    }

    pub fn flip_selected(&mut self, axis: FlipAxis) -> bool {
        if self.active_transform_plan().is_none() {
            return false;
        }
        let ids: Vec<AtomId> = self.selected_atom_ids.iter().copied().collect();
        let pivot = self.custom_pivot;
        self.commit_mutation(|draft| flip_atoms(draft, &ids, axis, pivot))
    }

    pub fn nudge_selected(&mut self, dx: f64, dy: f64) -> bool {
        if !dx.is_finite() || !dy.is_finite() {
            return false;
        }
        let ids: Vec<AtomId> = self.selected_atom_ids.iter().copied().collect();
        let text_ids: HashSet<String> = self.selected_text_ids.iter().cloned().collect();
        if ids.is_empty() && text_ids.is_empty() {
            return false;
        }
        self.commit_mutation(|draft| {
            let mut moved = false;
            if !ids.is_empty() {
                moved |= nudge_atoms(draft, &ids, dx, dy);
            }
            if !text_ids.is_empty() {
                for txt in &mut draft.texts {
                    if text_ids.contains(&txt.id) {
                        txt.x += dx;
                        txt.y += dy;
                        moved = true;
                    }
                }
            }
            moved
        })
    }

    pub fn duplicate_selected(&mut self) -> Vec<AtomId> {
        let ids: Vec<AtomId> = self.selected_atom_ids.iter().copied().collect();
        let text_ids: Vec<String> = self.selected_text_ids.iter().cloned().collect();
        if ids.is_empty() && text_ids.is_empty() {
            return Vec::new();
        }
        let mut next_texts = Vec::new();
        for tid in &text_ids {
            if self.scene.texts.iter().any(|t| &t.id == tid) {
                self.next_aux_seq = self.next_aux_seq.saturating_add(1);
                next_texts.push((tid.clone(), format!("text-{}", self.next_aux_seq)));
            }
        }
        let new_ids = self.commit_mutation(|draft| {
            let duplicated_atoms = if ids.is_empty() {
                Vec::new()
            } else {
                duplicate_atoms(draft, &ids, 24.0, 24.0)
            };
            for (src_id, new_id) in &next_texts {
                if let Some(src) = draft.texts.iter().find(|t| &t.id == src_id).cloned() {
                    draft.texts.push(TextNode {
                        id: new_id.clone(),
                        x: src.x + 24.0,
                        y: src.y + 24.0,
                        content: src.content,
                        font_size: src.font_size,
                        font_family: src.font_family,
                        fill: src.fill,
                    });
                }
            }
            duplicated_atoms
        });
        self.selected_atom_ids = new_ids.iter().copied().collect();
        self.selected_text_ids = next_texts.into_iter().map(|(_, nid)| nid).collect();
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
    ) -> (Vec<AtomId>, Vec<String>) {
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

        for mut arr in fragment.arrows {
            *aux_seq = aux_seq.saturating_add(1);
            arr.id = format!("arrow-{}", *aux_seq);
            arr.x1 += dx;
            arr.y1 += dy;
            arr.x2 += dx;
            arr.y2 += dy;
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

        for mut rect in fragment.rects {
            *aux_seq = aux_seq.saturating_add(1);
            rect.id = format!("rect-{}", *aux_seq);
            rect.x += dx;
            rect.y += dy;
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
        (new_atom_ids, new_text_ids)
    }

    /// Copy selected atoms, internal bonds, and selected text annotations to the internal clipboard.
    pub fn copy_selection(&mut self) -> bool {
        if self.selected_atom_ids.is_empty() && self.selected_text_ids.is_empty() {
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
        if atoms.is_empty() && texts.is_empty() {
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
            arrows: Vec::new(),
            texts,
            rects: Vec::new(),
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
        let (new_atoms, new_texts) = self.commit_mutation(|draft| {
            Self::remap_and_merge_fragment(draft, fragment, dx, dy, &mut aux_seq)
        });
        self.next_aux_seq = aux_seq;
        self.selected_atom_ids = new_atoms.iter().copied().collect();
        self.selected_text_ids = new_texts.into_iter().collect();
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
        let (new_atoms, new_texts) = self.commit_mutation(|draft| {
            Self::remap_and_merge_fragment(draft, fragment, dx, dy, &mut aux_seq)
        });
        self.next_aux_seq = aux_seq;
        self.selected_atom_ids = new_atoms.iter().copied().collect();
        self.selected_text_ids = new_texts.into_iter().collect();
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
        let cleaned = clean_scene_2d(&self.scene, sel.as_ref());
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
        let counterion_x = parent.x + 24.0 * ext_angle.cos();
        let counterion_y = parent.y + 24.0 * ext_angle.sin();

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
        let is_el = is_element_symbol(trimmed);
        self.commit_mutation(|draft| {
            if let Some(target) = draft.atoms.iter_mut().find(|a| a.id == atom_id) {
                if is_el {
                    target.element = trimmed.to_owned();
                    target.label = None;
                } else {
                    target.element = derive_element_from_label(trimmed).to_owned();
                    target.label = Some(trimmed.to_owned());
                }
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

    pub fn zoom_to_fit(&mut self) {
        self.zoom_to_fit_max(2.0);
    }

    pub fn zoom_to_fit_max(&mut self, max_scale: f64) {
        if self.scene.atoms.is_empty() {
            self.camera.reset();
            return;
        }
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for a in &self.scene.atoms {
            min_x = min_x.min(a.x);
            max_x = max_x.max(a.x);
            min_y = min_y.min(a.y);
            max_y = max_y.max(a.y);
        }
        let w = self.camera.width.max(300.0);
        let h = self.camera.height.max(200.0);
        let span_x = (max_x - min_x + 80.0).max(60.0);
        let span_y = (max_y - min_y + 80.0).max(60.0);
        let upper = max_scale.clamp(0.25, 4.0);
        let scale = (w / span_x).min(h / span_y).clamp(0.25, upper);
        let cx = (min_x + max_x) * 0.5;
        let cy = (min_y + max_y) * 0.5;
        self.camera.scale = scale;
        self.camera.tx = w * 0.5 - cx * scale;
        self.camera.ty = h * 0.5 - cy * scale;
    }
}
