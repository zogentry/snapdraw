use super::{DrawerError, DrawerSession, InteractionState, OverlayRequest, RotateSession};
use crate::render_cache::estimate_text_box_size_styled;
use snapdraw_core::ghs::{
    derive_ghs_from_metadata, derive_ghs_pictograms, derive_signal_word, GhsSafetyData,
};
use snapdraw_core::model::{ArrowKind, ArrowNode, AtomNode, Point, TextNode, VisualRectNode};
use snapdraw_core::scene::HoverPlan;

pub(super) struct VisualRectSpec {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub dashed: bool,
    pub label: Option<String>,
    pub stroke: Option<String>,
    pub fill: Option<String>,
    pub stroke_width: Option<f64>,
}

fn resolve_gap_arrow_origin(
    by_mol: &std::collections::BTreeMap<&str, (f64, f64, f64, f64)>,
    arrow_len: f64,
    visual_offset: f64,
) -> Option<(f64, f64)> {
    if by_mol.is_empty() {
        return None;
    }
    if by_mol.len() == 1 {
        let (_, min_y, max_x, max_y) = by_mol.values().next().copied()?;
        return Some((max_x + 32.0, (min_y + max_y) * 0.5 + visual_offset));
    }
    let mut boxes: Vec<(f64, f64, f64, f64)> = by_mol.values().copied().collect();
    boxes.sort_by(|a, b| {
        let ca = (a.0 + a.2) * 0.5;
        let cb = (b.0 + b.2) * 0.5;
        ca.total_cmp(&cb).then_with(|| a.0.total_cmp(&b.0))
    });
    let global_max_x = boxes.iter().map(|b| b.2).fold(f64::NEG_INFINITY, f64::max);
    let global_min_y = boxes.iter().map(|b| b.1).fold(f64::INFINITY, f64::min);
    let global_max_y = boxes.iter().map(|b| b.3).fold(f64::NEG_INFINITY, f64::max);

    let mut left_max_x = boxes[0].2;
    let mut left_mid_y = (boxes[0].1 + boxes[0].3) * 0.5;
    let mut best: Option<(f64, f64, f64, f64, f64)> = None;
    for b in &boxes[1..] {
        let gap = b.0 - left_max_x;
        let right_mid_y = (b.1 + b.3) * 0.5;
        if gap > 0.0 && best.is_none_or(|cur| gap > cur.0) {
            best = Some((gap, left_max_x, left_mid_y, b.0, right_mid_y));
        }
        if b.2 > left_max_x {
            left_max_x = b.2;
            left_mid_y = right_mid_y;
        }
    }
    if let Some((_, l_max_x, l_mid_y, r_min_x, r_mid_y)) = best {
        let mid_x = (l_max_x + r_min_x) * 0.5;
        Some((
            mid_x - arrow_len * 0.5,
            (l_mid_y + r_mid_y) * 0.5 + visual_offset,
        ))
    } else {
        Some((
            global_max_x + 32.0,
            (global_min_y + global_max_y) * 0.5 + visual_offset,
        ))
    }
}

impl DrawerSession {
    /// Create the canonical reaction arrow honoring the 1-reaction-arrow limit
    /// and [`crate::EditorStyleSettings::arrow_length_px`] / [`crate::EditorStyleSettings::arrow_head_size`].
    pub fn create_default_reaction_arrow(
        &mut self,
        wx: Option<f64>,
        wy: Option<f64>,
    ) -> Result<Option<String>, DrawerError> {
        self.clear_selection();
        if self
            .scene
            .arrows
            .iter()
            .any(|a| a.kind == ArrowKind::Reaction)
        {
            return Ok(None);
        }
        let node = self.build_arrow_node(ArrowKind::Reaction, wx, wy)?;
        let id = node.id.clone();
        self.commit_mutation(|draft| {
            draft.arrows.push(node);
        });
        Ok(Some(id))
    }

    /// Create an unlimited decorative visual arrow (`ArrowKind::Visual`).
    pub fn create_visual_arrow(
        &mut self,
        wx: Option<f64>,
        wy: Option<f64>,
    ) -> Result<String, DrawerError> {
        self.clear_selection();
        let node = self.build_arrow_node(ArrowKind::Visual, wx, wy)?;
        let id = node.id.clone();
        self.commit_mutation(|draft| {
            draft.arrows.push(node);
        });
        Ok(id)
    }

    fn build_arrow_node(
        &mut self,
        kind: ArrowKind,
        wx: Option<f64>,
        wy: Option<f64>,
    ) -> Result<ArrowNode, DrawerError> {
        let arrow_len = self.style.arrow_length_px;
        let (ptr_len, ptr_w) = self.style.arrow_head_size.dimensions();
        let visual_offset = if kind == ArrowKind::Visual {
            (self
                .scene
                .arrows
                .iter()
                .filter(|a| a.kind == ArrowKind::Visual)
                .count() as f64)
                * 18.0
        } else {
            0.0
        };
        let (sx, sy) = self.resolve_arrow_origin(wx, wy, arrow_len, visual_offset)?;
        let id = loop {
            self.next_aux_seq = self.next_aux_seq.saturating_add(1);
            let cand = format!("arrow-{}", self.next_aux_seq);
            if !self.scene.arrows.iter().any(|a| a.id == cand) {
                break cand;
            }
        };
        let mut node = ArrowNode::reaction(id, sx, sy, sx + arrow_len, sy);
        node.kind = kind;
        node.pointer_length = Some(ptr_len);
        node.pointer_width = Some(ptr_w);
        Ok(node)
    }

    fn resolve_arrow_origin(
        &self,
        wx: Option<f64>,
        wy: Option<f64>,
        arrow_len: f64,
        visual_offset: f64,
    ) -> Result<(f64, f64), DrawerError> {
        if let (Some(x), Some(y)) = (wx, wy) {
            if !x.is_finite() || !y.is_finite() {
                return Err(DrawerError::InvalidInput(
                    "Arrow coordinates must be finite.".to_owned(),
                ));
            }
            return Ok((x, y));
        }
        if !self.scene.atoms.is_empty() {
            let mut by_mol: std::collections::BTreeMap<&str, (f64, f64, f64, f64)> =
                std::collections::BTreeMap::new();
            let has_visible = self
                .scene
                .atoms
                .iter()
                .any(|a| !self.hidden_molecules.contains(a.molecule_id.as_str()));
            for a in &self.scene.atoms {
                if has_visible && self.hidden_molecules.contains(a.molecule_id.as_str()) {
                    continue;
                }
                by_mol
                    .entry(a.molecule_id.as_str())
                    .and_modify(|b| {
                        b.0 = b.0.min(a.x);
                        b.1 = b.1.min(a.y);
                        b.2 = b.2.max(a.x);
                        b.3 = b.3.max(a.y);
                    })
                    .or_insert((a.x, a.y, a.x, a.y));
            }
            if let Some((origin_x, origin_y)) =
                resolve_gap_arrow_origin(&by_mol, arrow_len, visual_offset)
            {
                return Ok((origin_x, origin_y));
            }
        }
        let center = self
            .camera
            .screen_to_world(self.camera.width * 0.5, self.camera.height * 0.5);
        Ok((center.x - arrow_len * 0.5, center.y + visual_offset))
    }

    fn alloc_rect_id(&mut self) -> String {
        loop {
            let seq = self.next_aux_seq;
            self.next_aux_seq = self.next_aux_seq.saturating_add(1);
            let candidate = format!("rect-{seq}");
            if !self.scene.rects.iter().any(|r| r.id == candidate) {
                return candidate;
            }
        }
    }

    pub(super) fn default_rect_box(&self) -> (f64, f64, f64, f64) {
        if !self.selected_atom_ids.is_empty() {
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for a in &self.scene.atoms {
                if self.selected_atom_ids.contains(&a.id) {
                    min_x = min_x.min(a.x);
                    min_y = min_y.min(a.y);
                    max_x = max_x.max(a.x);
                    max_y = max_y.max(a.y);
                }
            }
            if min_x.is_finite() && max_x.is_finite() && min_y.is_finite() && max_y.is_finite() {
                let pad = 18.0;
                return (
                    min_x - pad,
                    min_y - pad,
                    (max_x - min_x + pad * 2.0).max(36.0),
                    (max_y - min_y + pad * 2.0).max(36.0),
                );
            }
        }
        let center = self
            .camera
            .screen_to_world(self.camera.width * 0.5, self.camera.height * 0.5);
        (center.x - 70.0, center.y - 45.0, 140.0, 90.0)
    }

    pub(super) fn add_visual_rect_with_spec(&mut self, spec: VisualRectSpec) -> String {
        let w = if spec.width.is_finite() && spec.width > 0.0 {
            spec.width
        } else {
            140.0
        };
        let h = if spec.height.is_finite() && spec.height > 0.0 {
            spec.height
        } else {
            90.0
        };
        let center = self
            .camera
            .screen_to_world(self.camera.width * 0.5, self.camera.height * 0.5);
        let rx = if spec.x.is_finite() {
            spec.x
        } else {
            center.x - w * 0.5
        };
        let ry = if spec.y.is_finite() {
            spec.y
        } else {
            center.y - h * 0.5
        };
        let clean_label = spec
            .label
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let id = self.alloc_rect_id();
        let node = VisualRectNode {
            id: id.clone(),
            x: rx,
            y: ry,
            width: w,
            height: h,
            stroke: spec
                .stroke
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty()),
            fill: spec
                .fill
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty()),
            stroke_width: spec.stroke_width.filter(|v| v.is_finite() && *v > 0.0),
            dashed: spec.dashed,
            label: clean_label,
        };
        self.clear_selection();
        self.commit_mutation(|draft| {
            draft.rects.push(node);
        });
        id
    }

    /// Add a visual highlight rectangle in world coordinates as one undoable edit.
    pub fn add_visual_rect(
        &mut self,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        dashed: bool,
        label: Option<String>,
    ) -> String {
        self.add_visual_rect_with_spec(VisualRectSpec {
            x,
            y,
            width,
            height,
            dashed,
            label,
            stroke: None,
            fill: None,
            stroke_width: None,
        })
    }

    /// Clear all visual highlight rectangles in one undoable edit if any exist.
    pub fn clear_visual_rects(&mut self) -> usize {
        let cleared = self.scene.rects.len();
        if cleared == 0 {
            return 0;
        }
        self.commit_mutation(|draft| {
            draft.rects.clear();
        });
        cleared
    }

    /// Insert a styled text annotation using current [`crate::EditorStyleSettings`] font/color defaults.
    pub fn insert_styled_text(
        &mut self,
        wx: Option<f64>,
        wy: Option<f64>,
        content: &str,
    ) -> Result<String, DrawerError> {
        self.insert_styled_text_with_decorations(wx, wy, content, None, None, None)
    }

    /// Insert a styled text annotation with optional explicit `bold`/`italic`/`underline` overrides
    /// as one atomic undoable edit.
    pub fn insert_styled_text_with_decorations(
        &mut self,
        wx: Option<f64>,
        wy: Option<f64>,
        content: &str,
        bold: Option<bool>,
        italic: Option<bool>,
        underline: Option<bool>,
    ) -> Result<String, DrawerError> {
        let (x, y) = match (wx, wy) {
            (Some(px), Some(py)) => (px, py),
            _ => {
                let c = self
                    .camera
                    .screen_to_world(self.camera.width * 0.5, self.camera.height * 0.5);
                let y_off = (self.scene.texts.len() as f64) * 24.0;
                (c.x - 30.0, c.y + y_off)
            }
        };
        let size = Some(self.style.text_font_size_px);
        let family = Some(self.style.text_font_family.clone());
        let fill = self.style.text_color.clone();
        self.commit_new_text_styled(
            x,
            y,
            content,
            size,
            family,
            fill,
            bold.unwrap_or(self.style.text_bold),
            italic.unwrap_or(self.style.text_italic),
            underline.unwrap_or(false),
        )
    }

    /// Return `[x, y, width, height]` for a [`TextNode`] using `render_cache` when available
    /// or pure-Rust fallback sizing.
    #[must_use]
    pub fn text_bounds(&self, txt: &TextNode) -> [f64; 4] {
        if let Some(tb) = self
            .render_cache
            .as_ref()
            .and_then(|c| c.text_boxes.get(&txt.id))
        {
            return [txt.x, txt.y, tb.width, tb.height];
        }
        let (w, h) = estimate_text_box_size_styled(
            &txt.content,
            txt.font_size.unwrap_or(self.style.text_font_size_px),
            txt.bold,
        );
        [txt.x, txt.y, w, h]
    }

    /// Hit-test free-text annotations at world coordinates `(wx, wy)`.
    #[must_use]
    pub fn hit_text(&self, wx: f64, wy: f64) -> Option<String> {
        let pad = 4.0;
        for txt in self.scene.texts.iter().rev() {
            if self.hidden_molecules.contains(&txt.id) {
                continue;
            }
            let [x, y, w, h] = self.text_bounds(txt);
            if wx >= x - pad && wx <= x + w + pad && wy >= y - pad && wy <= y + h + pad {
                return Some(txt.id.clone());
            }
        }
        None
    }

    fn alloc_text_id(&mut self) -> String {
        loop {
            self.next_aux_seq = self.next_aux_seq.saturating_add(1);
            let candidate = format!("text-{}", self.next_aux_seq);
            if !self.scene.texts.iter().any(|t| t.id == candidate) {
                return candidate;
            }
        }
    }

    /// Create a new [`TextNode`] at `(wx, wy)` as one atomic undoable edit.
    pub fn commit_new_text(
        &mut self,
        wx: f64,
        wy: f64,
        content: &str,
        font_size: Option<f64>,
        font_family: Option<String>,
        fill: Option<String>,
    ) -> Result<String, DrawerError> {
        self.commit_new_text_styled(
            wx,
            wy,
            content,
            font_size,
            font_family,
            fill,
            false,
            false,
            false,
        )
    }

    /// Create a new [`TextNode`] with explicit `bold`/`italic`/`underline` styling at `(wx, wy)`.
    #[allow(clippy::too_many_arguments)]
    pub fn commit_new_text_styled(
        &mut self,
        wx: f64,
        wy: f64,
        content: &str,
        font_size: Option<f64>,
        font_family: Option<String>,
        fill: Option<String>,
        bold: bool,
        italic: bool,
        underline: bool,
    ) -> Result<String, DrawerError> {
        if !wx.is_finite() || !wy.is_finite() {
            return Err(DrawerError::InvalidInput(
                "Text coordinates must be finite.".to_owned(),
            ));
        }
        let trimmed = content.trim();
        if trimmed.is_empty() {
            return Err(DrawerError::InvalidInput(
                "Text annotation content cannot be empty.".to_owned(),
            ));
        }
        self.clear_selection();
        let id = self.alloc_text_id();
        let node = TextNode {
            id: id.clone(),
            x: wx,
            y: wy,
            content: trimmed.to_owned(),
            font_size: font_size.filter(|s| s.is_finite() && *s > 0.0),
            font_family: font_family
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty()),
            fill: fill.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
            bold,
            italic,
            underline,
        };
        self.text_editor_open = false;
        self.active_editing_text_id = None;
        self.commit_mutation(|draft| draft.texts.push(node));
        Ok(id)
    }

    /// Update an existing [`TextNode`]'s text content as one atomic undoable edit.
    pub fn commit_edit_text(&mut self, id: &str, content: &str) -> Result<bool, DrawerError> {
        let trimmed = content.trim();
        self.text_editor_open = false;
        self.active_editing_text_id = None;
        let Some(unchanged) = self
            .scene
            .texts
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.content == trimmed)
        else {
            return Err(DrawerError::NotFound(format!(
                "Text annotation \"{id}\" not found."
            )));
        };
        self.clear_selection();
        if trimmed.is_empty() || unchanged {
            return Ok(false);
        }
        let target_id = id.to_owned();
        let next_text = trimmed.to_owned();
        self.commit_mutation(|draft| {
            if let Some(t) = draft.texts.iter_mut().find(|t| t.id == target_id) {
                t.content = next_text;
            }
        });
        Ok(true)
    }

    /// Delete one [`TextNode`] by ID as one atomic undoable edit.
    pub fn delete_text(&mut self, id: &str) -> bool {
        if !self.scene.texts.iter().any(|t| t.id == id) {
            return false;
        }
        let target = id.to_owned();
        self.clear_selection();
        if self.hovered_text_id.as_deref() == Some(id) {
            self.hovered_text_id = None;
        }
        if self.active_editing_text_id.as_deref() == Some(id) {
            self.active_editing_text_id = None;
            self.text_editor_open = false;
        }
        self.commit_mutation(|draft| {
            draft.texts.retain(|t| t.id != target);
        });
        true
    }

    /// Request opening the inline text editor for an existing [`TextNode`].
    pub fn open_text_editor_for(&mut self, id: &str) -> bool {
        let Some(txt) = self.scene.texts.iter().find(|t| t.id == id).cloned() else {
            return false;
        };
        self.clear_selection();
        self.hover = HoverPlan::empty();
        self.text_editor_open = true;
        self.active_editing_text_id = Some(txt.id.clone());
        self.pending_overlay = OverlayRequest::TextEditor {
            text_id: Some(txt.id),
            wx: txt.x,
            wy: txt.y,
        };
        true
    }

    /// Request opening the inline text editor to create a new annotation at `(wx, wy)`.
    pub fn open_text_editor_at(&mut self, wx: f64, wy: f64) {
        self.clear_selection();
        self.hover = HoverPlan::empty();
        self.text_editor_open = true;
        self.active_editing_text_id = None;
        self.pending_overlay = OverlayRequest::TextEditor {
            text_id: None,
            wx,
            wy,
        };
    }

    /// Handle canvas double-click (`true` if a connected component was selected or an existing
    /// text annotation opened inline editing).
    pub fn handle_double_click(&mut self, wx: f64, wy: f64) -> bool {
        if let Some(atom_id) = self.hit_visible_atom_at(wx, wy, &[]).map(|a| a.id) {
            let comp = self.connected_component_of(atom_id);
            self.select_atoms(&comp);
            self.hovered_mol_id = None;
            self.hovered_text_id = None;
            self.hovered_arrow_id = None;
            self.hovered_rect_id = None;
            return true;
        }
        if let Some(tid) = self.hit_text(wx, wy) {
            return self.open_text_editor_for(&tid);
        }
        if let Some(bond_a) = self.hit_visible_bond_at(wx, wy, None, None).map(|b| b.a) {
            let comp = self.connected_component_of(bond_a);
            self.select_atoms(&comp);
            self.hovered_mol_id = None;
            self.hovered_text_id = None;
            self.hovered_arrow_id = None;
            self.hovered_rect_id = None;
            return true;
        }
        false
    }

    /// Attach explicit GHS safety H-codes / pictograms / signal word to a molecule ID (undoable).
    pub fn set_molecule_safety(
        &mut self,
        mol_id: &str,
        h_codes: Vec<String>,
        ghs_labels: Option<Vec<String>>,
        signal_word: Option<String>,
    ) -> Result<GhsSafetyData, DrawerError> {
        let has_mol = self
            .scene
            .atoms
            .iter()
            .any(|a| a.molecule_id.as_str() == mol_id);
        if !has_mol {
            return Err(DrawerError::NotFound(format!(
                "Molecule \"{mol_id}\" not found."
            )));
        }
        let cleaned_h: Vec<String> = h_codes
            .into_iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        let resolved_labels = match ghs_labels {
            Some(list) if !list.is_empty() => list
                .into_iter()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect(),
            _ => derive_ghs_pictograms(&cleaned_h),
        };
        let resolved_signal = signal_word
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .or_else(|| derive_signal_word(&cleaned_h));
        let data = GhsSafetyData {
            ghs_labels: resolved_labels,
            h_codes: cleaned_h,
            signal_word: resolved_signal,
        };
        let key = mol_id.to_owned();
        let cloned = data.clone();
        self.commit_mutation(|draft| {
            if cloned.ghs_labels.is_empty()
                && cloned.h_codes.is_empty()
                && cloned.signal_word.is_none()
            {
                draft.molecule_safety.remove(&key);
            } else {
                draft.molecule_safety.insert(key, cloned);
            }
        });
        Ok(data)
    }

    /// Resolve GHS safety metadata for a molecule ID (explicit scene metadata first, then
    /// pure-Rust chemical identity derivation).
    #[must_use]
    pub fn molecule_safety_for(
        &self,
        mol_id: &str,
        smiles: Option<&str>,
        formula: Option<&str>,
        name: Option<&str>,
    ) -> GhsSafetyData {
        if let Some(explicit) = self.scene.molecule_safety.get(mol_id) {
            if !explicit.ghs_labels.is_empty()
                || !explicit.h_codes.is_empty()
                || explicit.signal_word.is_some()
            {
                let mut out = explicit.clone();
                if out.ghs_labels.is_empty() && !out.h_codes.is_empty() {
                    out.ghs_labels = derive_ghs_pictograms(&out.h_codes);
                }
                if out.signal_word.is_none() && !out.h_codes.is_empty() {
                    out.signal_word = derive_signal_word(&out.h_codes);
                }
                return out;
            }
        }
        derive_ghs_from_metadata(smiles, formula, name, &[])
    }

    pub fn start_rotate_session(&mut self) -> bool {
        self.cancel_interaction();
        let sel_texts: Vec<&TextNode> = self
            .scene
            .texts
            .iter()
            .filter(|t| self.selected_text_ids.contains(&t.id))
            .collect();
        let sel_arrows: Vec<&ArrowNode> = self
            .scene
            .arrows
            .iter()
            .filter(|a| self.selected_arrow_ids.contains(&a.id))
            .collect();
        let sel_rects: Vec<&VisualRectNode> = self
            .scene
            .rects
            .iter()
            .filter(|r| self.selected_rect_ids.contains(&r.id))
            .collect();
        let has_non_atom = !sel_texts.is_empty() || !sel_arrows.is_empty() || !sel_rects.is_empty();
        if !has_non_atom {
            let Some(plan) = self.active_transform_plan() else {
                return false;
            };
            let move_set: std::collections::HashSet<_> =
                plan.moving_atoms.iter().copied().collect();
            let origin_atoms: std::collections::HashMap<_, _> = self
                .scene
                .atoms
                .iter()
                .filter(|a| move_set.contains(&a.id))
                .map(|a| (a.id, a.pos()))
                .collect();
            if origin_atoms.is_empty() {
                return false;
            }
            self.interaction = InteractionState::Rotating(RotateSession {
                before: self.scene.clone(),
                origin_atoms,
                origin_texts: std::collections::HashMap::new(),
                origin_arrows: std::collections::HashMap::new(),
                origin_rects: std::collections::HashMap::new(),
                center: plan.pivot,
                total_deg: 0.0,
            });
            return true;
        }
        let sel_atoms: Vec<&AtomNode> = self
            .scene
            .atoms
            .iter()
            .filter(|a| self.selected_atom_ids.contains(&a.id))
            .collect();
        let total = sel_atoms.len() + sel_texts.len() + sel_arrows.len() + sel_rects.len();
        if total < 2 && sel_arrows.is_empty() && self.custom_pivot.is_none() {
            return false;
        }
        let center = self.custom_pivot.unwrap_or_else(|| {
            let mut sx = 0.0;
            let mut sy = 0.0;
            let mut n = 0usize;
            for a in &sel_atoms {
                sx += a.x;
                sy += a.y;
                n += 1;
            }
            for t in &sel_texts {
                let [tx, ty, tw, th] = self.text_bounds(t);
                sx += tx + tw * 0.5;
                sy += ty + th * 0.5;
                n += 1;
            }
            for arr in &sel_arrows {
                sx += (arr.x1 + arr.x2) * 0.5;
                sy += (arr.y1 + arr.y2) * 0.5;
                n += 1;
            }
            for r in &sel_rects {
                sx += r.x + r.width * 0.5;
                sy += r.y + r.height * 0.5;
                n += 1;
            }
            Point::new(sx / n.max(1) as f64, sy / n.max(1) as f64)
        });
        let origin_atoms = sel_atoms.iter().map(|a| (a.id, a.pos())).collect();
        let origin_texts = sel_texts
            .iter()
            .map(|t| (t.id.clone(), Point::new(t.x, t.y)))
            .collect();
        let origin_arrows = sel_arrows
            .iter()
            .map(|a| {
                (
                    a.id.clone(),
                    (Point::new(a.x1, a.y1), Point::new(a.x2, a.y2)),
                )
            })
            .collect();
        let origin_rects = sel_rects
            .iter()
            .map(|r| (r.id.clone(), Point::new(r.x, r.y)))
            .collect();
        self.interaction = InteractionState::Rotating(RotateSession {
            before: self.scene.clone(),
            origin_atoms,
            origin_texts,
            origin_arrows,
            origin_rects,
            center,
            total_deg: 0.0,
        });
        true
    }

    pub fn step_rotate_session(&mut self, degrees: f64) {
        let InteractionState::Rotating(session) = &mut self.interaction else {
            self.rotate_selected(degrees);
            return;
        };
        session.total_deg += degrees;
        let (sin, cos) = session.total_deg.to_radians().sin_cos();
        let rotate_pt = |p: Point| {
            let dx = p.x - session.center.x;
            let dy = p.y - session.center.y;
            Point::new(
                session.center.x + dx * cos - dy * sin,
                session.center.y + dx * sin + dy * cos,
            )
        };
        for atom in &mut self.scene.atoms {
            if let Some(&orig) = session.origin_atoms.get(&atom.id) {
                let p = rotate_pt(orig);
                atom.x = p.x;
                atom.y = p.y;
            }
        }
        for txt in &mut self.scene.texts {
            if let Some(&orig) = session.origin_texts.get(&txt.id) {
                let (w, h) = estimate_text_box_size_styled(
                    &txt.content,
                    txt.font_size.unwrap_or(self.style.text_font_size_px),
                    txt.bold,
                );
                let p = rotate_pt(Point::new(orig.x + w * 0.5, orig.y + h * 0.5));
                txt.x = p.x - w * 0.5;
                txt.y = p.y - h * 0.5;
            }
        }
        for arr in &mut self.scene.arrows {
            if let Some(&(o1, o2)) = session.origin_arrows.get(&arr.id) {
                let p1 = rotate_pt(o1);
                let p2 = rotate_pt(o2);
                arr.x1 = p1.x;
                arr.y1 = p1.y;
                arr.x2 = p2.x;
                arr.y2 = p2.y;
            }
        }
        for rect in &mut self.scene.rects {
            if let Some(&orig) = session.origin_rects.get(&rect.id) {
                let p = rotate_pt(Point::new(
                    orig.x + rect.width * 0.5,
                    orig.y + rect.height * 0.5,
                ));
                rect.x = p.x - rect.width * 0.5;
                rect.y = p.y - rect.height * 0.5;
            }
        }
        self.scene_revision = self.scene_revision.wrapping_add(1);
        self.render_cache = None;
    }

    pub fn complete_rotate_session(&mut self) -> bool {
        let InteractionState::Rotating(session) = self.interaction.clone() else {
            return false;
        };
        self.interaction = InteractionState::Idle;
        if session.total_deg.abs() < 1e-6 {
            self.scene = session.before;
            self.scene_revision = self.scene_revision.wrapping_add(1);
            self.render_cache = None;
            return false;
        }
        let after = self.scene.clone();
        self.history.commit(after);
        self.after_scene_change(true);
        true
    }

    pub fn cancel_rotate_session(&mut self) {
        if matches!(self.interaction, InteractionState::Rotating(_)) {
            let _ = self.cancel_interaction();
        }
    }

    /// Apply a partial style/size update across all selected visual rectangles and arrows
    /// as one atomic undoable edit. Returns `false` if nothing changed.
    pub fn update_selected_shapes(&mut self, patch: super::ShapeStylePatch) -> bool {
        if self.selected_rect_ids.is_empty() && self.selected_arrow_ids.is_empty() {
            return false;
        }
        let clean_stroke = patch.stroke.as_ref().map(|opt| {
            opt.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        });
        let clean_fill = patch.fill.as_ref().map(|opt| {
            opt.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        });
        let clean_sw = patch
            .stroke_width
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(0.5, 12.0));
        let min_sz = self.policy.gesture.min_shape_size_px;
        let max_sz = self.policy.gesture.max_shape_size_px;
        let clean_w = patch
            .width
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(min_sz, max_sz));
        let clean_h = patch
            .height
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(min_sz, max_sz));
        let clean_len = patch
            .arrow_length
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(min_sz, max_sz));

        let mut draft = self.scene.clone();
        let mut changed = false;

        for rect in &mut draft.rects {
            if !self.selected_rect_ids.contains(&rect.id) {
                continue;
            }
            if let Some(ref next_stroke) = clean_stroke {
                if rect.stroke != *next_stroke {
                    rect.stroke.clone_from(next_stroke);
                    changed = true;
                }
            }
            if let Some(ref next_fill) = clean_fill {
                if rect.fill != *next_fill {
                    rect.fill.clone_from(next_fill);
                    changed = true;
                }
            }
            if let Some(sw) = clean_sw {
                let prev = rect.stroke_width.unwrap_or(1.5);
                if (prev - sw).abs() > 1e-6 || rect.stroke_width.is_none() {
                    rect.stroke_width = Some(sw);
                    changed = true;
                }
            }
            if let Some(dashed) = patch.dashed {
                if rect.dashed != dashed {
                    rect.dashed = dashed;
                    changed = true;
                }
            }
            if clean_w.is_some() || clean_h.is_some() {
                let nx = rect.x.min(rect.x + rect.width);
                let ny = rect.y.min(rect.y + rect.height);
                let nw = clean_w.unwrap_or_else(|| rect.width.abs());
                let nh = clean_h.unwrap_or_else(|| rect.height.abs());
                if (rect.x - nx).abs() > 1e-6
                    || (rect.y - ny).abs() > 1e-6
                    || (rect.width - nw).abs() > 1e-6
                    || (rect.height - nh).abs() > 1e-6
                {
                    rect.x = nx;
                    rect.y = ny;
                    rect.width = nw;
                    rect.height = nh;
                    changed = true;
                }
            }
        }

        for arr in &mut draft.arrows {
            if !self.selected_arrow_ids.contains(&arr.id) {
                continue;
            }
            if let Some(ref next_stroke) = clean_stroke {
                if arr.stroke != *next_stroke {
                    arr.stroke.clone_from(next_stroke);
                    changed = true;
                }
            }
            if let Some(ref next_fill) = clean_fill {
                if arr.fill != *next_fill {
                    arr.fill.clone_from(next_fill);
                    changed = true;
                }
            }
            if let Some(sw) = clean_sw {
                let prev = arr.stroke_width.unwrap_or(2.0);
                if (prev - sw).abs() > 1e-6 || arr.stroke_width.is_none() {
                    arr.stroke_width = Some(sw);
                    changed = true;
                }
            }
            if let Some(target_len) = clean_len {
                let dx = arr.x2 - arr.x1;
                let dy = arr.y2 - arr.y1;
                let cur_len = dx.hypot(dy);
                let (ux, uy) = if cur_len > 1e-4 {
                    (dx / cur_len, dy / cur_len)
                } else {
                    (1.0, 0.0)
                };
                let nx2 = arr.x1 + ux * target_len;
                let ny2 = arr.y1 + uy * target_len;
                if (arr.x2 - nx2).abs() > 1e-6 || (arr.y2 - ny2).abs() > 1e-6 {
                    arr.x2 = nx2;
                    arr.y2 = ny2;
                    changed = true;
                }
            }
        }

        if !changed {
            return false;
        }
        snapdraw_core::scene::reconcile_fragment_ownership(&mut draft);
        self.history.commit(draft.clone());
        self.scene = draft;
        self.after_scene_change(true);
        true
    }

    /// Return aggregated shape tuning controls across all selected shapes (`None` for pure atoms or text).
    ///
    /// Follows standard multi-select inspector rules: any field where all contributing selected shapes
    /// agree returns [`super::ShapeFieldValue::Same`]; any field where they disagree returns
    /// [`super::ShapeFieldValue::Mixed`].
    #[must_use]
    pub fn selected_shape_tuning_state(
        &self,
        default_rect_stroke: &str,
        default_arrow_stroke: &str,
    ) -> Option<super::ShapeTuningState> {
        use super::ShapeFieldValue;

        fn merge_eq<T: PartialEq>(acc: &mut Option<ShapeFieldValue<T>>, val: T) {
            match acc {
                None => *acc = Some(ShapeFieldValue::Same(val)),
                Some(ShapeFieldValue::Same(prev)) if *prev == val => {}
                Some(_) => *acc = Some(ShapeFieldValue::Mixed),
            }
        }

        fn merge_f64(acc: &mut Option<ShapeFieldValue<f64>>, val: f64, eps: f64) {
            match acc {
                None => *acc = Some(ShapeFieldValue::Same(val)),
                Some(ShapeFieldValue::Same(prev)) if (*prev - val).abs() <= eps => {}
                Some(_) => *acc = Some(ShapeFieldValue::Mixed),
            }
        }

        let norm_opt_color = |raw: Option<&str>| -> Option<String> {
            raw.map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_ascii_lowercase)
        };

        let mut has_rect = false;
        let mut has_arrow = false;
        let mut selected_count = 0usize;
        let mut fill_acc: Option<ShapeFieldValue<Option<String>>> = None;
        let mut stroke_acc: Option<ShapeFieldValue<String>> = None;
        let mut sw_acc: Option<ShapeFieldValue<f64>> = None;
        let mut dashed_acc: Option<ShapeFieldValue<bool>> = None;
        let mut rw_acc: Option<ShapeFieldValue<f64>> = None;
        let mut rh_acc: Option<ShapeFieldValue<f64>> = None;
        let mut alen_acc: Option<ShapeFieldValue<f64>> = None;

        for r in &self.scene.rects {
            if !self.selected_rect_ids.contains(&r.id) {
                continue;
            }
            has_rect = true;
            selected_count += 1;
            merge_eq(&mut fill_acc, norm_opt_color(r.fill.as_deref()));
            let stroke = norm_opt_color(r.stroke.as_deref())
                .unwrap_or_else(|| default_rect_stroke.to_ascii_lowercase());
            merge_eq(&mut stroke_acc, stroke);
            let sw = r
                .stroke_width
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(1.5);
            merge_f64(&mut sw_acc, sw, 1e-3);
            merge_eq(&mut dashed_acc, r.dashed);
            merge_f64(&mut rw_acc, r.width.abs(), 0.5);
            merge_f64(&mut rh_acc, r.height.abs(), 0.5);
        }

        for a in &self.scene.arrows {
            if !self.selected_arrow_ids.contains(&a.id) {
                continue;
            }
            has_arrow = true;
            selected_count += 1;
            merge_eq(&mut fill_acc, norm_opt_color(a.fill.as_deref()));
            let stroke = norm_opt_color(a.stroke.as_deref())
                .unwrap_or_else(|| default_arrow_stroke.to_ascii_lowercase());
            merge_eq(&mut stroke_acc, stroke);
            let sw = a
                .stroke_width
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(2.0);
            merge_f64(&mut sw_acc, sw, 1e-3);
            merge_f64(&mut alen_acc, (a.x2 - a.x1).hypot(a.y2 - a.y1), 0.5);
        }

        if selected_count == 0 {
            return None;
        }

        Some(super::ShapeTuningState {
            has_rect,
            has_arrow,
            selected_count,
            fill: fill_acc.unwrap_or(ShapeFieldValue::Mixed),
            stroke: stroke_acc.unwrap_or(ShapeFieldValue::Mixed),
            stroke_width: sw_acc.unwrap_or(ShapeFieldValue::Mixed),
            dashed: dashed_acc,
            rect_width: rw_acc,
            rect_height: rh_acc,
            arrow_length: alen_acc,
        })
    }

    /// Apply a partial typography/color update across all selected free-text annotations
    /// as one atomic undoable edit. Returns `false` if nothing changed.
    pub fn update_selected_texts(&mut self, patch: super::TextStylePatch) -> bool {
        if self.selected_text_ids.is_empty() {
            return false;
        }
        let clean_fill = patch.fill.as_ref().map(|opt| {
            opt.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        });
        let clean_size = patch
            .font_size
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(8.0, 72.0));
        let clean_family = patch
            .font_family
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        let mut draft = self.scene.clone();
        let mut changed = false;

        for txt in &mut draft.texts {
            if !self.selected_text_ids.contains(&txt.id) {
                continue;
            }
            if let Some(ref next_fill) = clean_fill {
                if txt.fill != *next_fill {
                    txt.fill.clone_from(next_fill);
                    changed = true;
                }
            }
            if let Some(size) = clean_size {
                let prev = txt
                    .font_size
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(self.style.text_font_size_px);
                if (prev - size).abs() > 1e-6 {
                    txt.font_size = Some(size);
                    changed = true;
                }
            }
            if let Some(ref fam) = clean_family {
                if txt.font_family.as_deref() != Some(fam.as_str()) {
                    txt.font_family = Some(fam.clone());
                    changed = true;
                }
            }
            if let Some(b) = patch.bold {
                if txt.bold != b {
                    txt.bold = b;
                    changed = true;
                }
            }
            if let Some(i) = patch.italic {
                if txt.italic != i {
                    txt.italic = i;
                    changed = true;
                }
            }
            if let Some(u) = patch.underline {
                if txt.underline != u {
                    txt.underline = u;
                    changed = true;
                }
            }
        }

        if !changed {
            return false;
        }
        snapdraw_core::scene::reconcile_fragment_ownership(&mut draft);
        self.history.commit(draft.clone());
        self.scene = draft;
        self.after_scene_change(true);
        true
    }

    /// Return aggregated text formatting controls across all selected free-text annotations
    /// (`None` when no text annotations are selected).
    #[must_use]
    pub fn selected_text_tuning_state(
        &self,
        _default_color: &str,
    ) -> Option<super::TextTuningState> {
        use super::ShapeFieldValue;

        fn merge_eq<T: PartialEq>(acc: &mut Option<ShapeFieldValue<T>>, val: T) {
            match acc {
                None => *acc = Some(ShapeFieldValue::Same(val)),
                Some(ShapeFieldValue::Same(prev)) if *prev == val => {}
                Some(_) => *acc = Some(ShapeFieldValue::Mixed),
            }
        }

        fn merge_f64(acc: &mut Option<ShapeFieldValue<f64>>, val: f64, eps: f64) {
            match acc {
                None => *acc = Some(ShapeFieldValue::Same(val)),
                Some(ShapeFieldValue::Same(prev)) if (*prev - val).abs() <= eps => {}
                Some(_) => *acc = Some(ShapeFieldValue::Mixed),
            }
        }

        let norm_opt_color = |raw: Option<&str>| -> Option<String> {
            raw.map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_ascii_lowercase)
        };

        let mut selected_count = 0usize;
        let mut fill_acc: Option<ShapeFieldValue<Option<String>>> = None;
        let mut size_acc: Option<ShapeFieldValue<f64>> = None;
        let mut family_acc: Option<ShapeFieldValue<String>> = None;
        let mut bold_acc: Option<ShapeFieldValue<bool>> = None;
        let mut italic_acc: Option<ShapeFieldValue<bool>> = None;
        let mut underline_acc: Option<ShapeFieldValue<bool>> = None;

        for t in &self.scene.texts {
            if !self.selected_text_ids.contains(&t.id) {
                continue;
            }
            selected_count += 1;
            merge_eq(&mut fill_acc, norm_opt_color(t.fill.as_deref()));
            let size = t
                .font_size
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(self.style.text_font_size_px);
            merge_f64(&mut size_acc, size, 1e-3);
            let raw_fam = t
                .font_family
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&self.style.text_font_family);
            merge_eq(&mut family_acc, canonical_text_font_family(raw_fam));
            merge_eq(&mut bold_acc, t.bold);
            merge_eq(&mut italic_acc, t.italic);
            merge_eq(&mut underline_acc, t.underline);
        }

        if selected_count == 0 {
            return None;
        }

        Some(super::TextTuningState {
            selected_count,
            fill: fill_acc.unwrap_or(ShapeFieldValue::Mixed),
            font_size: size_acc.unwrap_or(ShapeFieldValue::Mixed),
            font_family: family_acc.unwrap_or(ShapeFieldValue::Mixed),
            bold: bold_acc.unwrap_or(ShapeFieldValue::Mixed),
            italic: italic_acc.unwrap_or(ShapeFieldValue::Mixed),
            underline: underline_acc.unwrap_or(ShapeFieldValue::Mixed),
        })
    }
}

fn canonical_text_font_family(raw: &str) -> String {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower == "inter, system-ui, -apple-system, sans-serif"
        || lower == "inter, system-ui, sans-serif"
        || lower == "sans"
        || lower == "sans-serif"
    {
        "Inter, system-ui, sans-serif".to_owned()
    } else if lower == "ui-monospace, sfmono-regular, menlo, monospace"
        || lower == "mono"
        || lower == "monospace"
    {
        "ui-monospace, SFMono-Regular, Menlo, monospace".to_owned()
    } else if lower == "georgia, serif"
        || lower == r#"georgia, "times new roman", serif"#
        || lower == "serif"
    {
        r#"Georgia, "Times New Roman", serif"#.to_owned()
    } else {
        trimmed.to_owned()
    }
}
