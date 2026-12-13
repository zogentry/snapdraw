use super::{DrawerError, DrawerSession, InteractionState, OverlayRequest, RotateSession};
use crate::render_cache::estimate_text_box_size;
use snapdraw_core::ghs::{
    derive_ghs_from_metadata, derive_ghs_pictograms, derive_signal_word, GhsSafetyData,
};
use snapdraw_core::model::{ArrowKind, ArrowNode, AtomNode, Point, TextNode, VisualRectNode};
use snapdraw_core::scene::hit_atom;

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
            let max_x = self
                .scene
                .atoms
                .iter()
                .map(|a| a.x)
                .fold(f64::NEG_INFINITY, f64::max);
            let min_y = self
                .scene
                .atoms
                .iter()
                .map(|a| a.y)
                .fold(f64::INFINITY, f64::min);
            let max_y = self
                .scene
                .atoms
                .iter()
                .map(|a| a.y)
                .fold(f64::NEG_INFINITY, f64::max);
            return Ok((max_x + 32.0, (min_y + max_y) * 0.5 + visual_offset));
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
        self.commit_new_text(x, y, content, size, family, fill)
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
        let (w, h) = estimate_text_box_size(&txt.content, txt.font_size.unwrap_or(16.0));
        [txt.x, txt.y, w, h]
    }

    /// Hit-test free-text annotations at world coordinates `(wx, wy)`.
    #[must_use]
    pub fn hit_text(&self, wx: f64, wy: f64) -> Option<String> {
        let pad = 4.0;
        for txt in self.scene.texts.iter().rev() {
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
        };
        self.active_editing_text_id = None;
        self.commit_mutation(|draft| draft.texts.push(node));
        Ok(id)
    }

    /// Update an existing [`TextNode`]'s text content as one atomic undoable edit.
    pub fn commit_edit_text(&mut self, id: &str, content: &str) -> Result<bool, DrawerError> {
        let trimmed = content.trim();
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
        self.active_editing_text_id = None;
        self.pending_overlay = OverlayRequest::TextEditor {
            text_id: None,
            wx,
            wy,
        };
    }

    /// Handle canvas double-click (`true` if an existing text annotation opened inline editing).
    pub fn handle_double_click(&mut self, wx: f64, wy: f64) -> bool {
        if hit_atom(&self.scene, wx, wy).is_some() {
            return false;
        }
        if let Some(tid) = self.hit_text(wx, wy) {
            return self.open_text_editor_for(&tid);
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
        let selected: Vec<&AtomNode> = self
            .scene
            .atoms
            .iter()
            .filter(|a| self.selected_atom_ids.contains(&a.id))
            .collect();
        if selected.len() < 2 && self.custom_pivot.is_none() {
            return false;
        }
        if selected.is_empty() {
            return false;
        }
        let center = self.custom_pivot.unwrap_or_else(|| {
            let sx: f64 = selected.iter().map(|a| a.x).sum();
            let sy: f64 = selected.iter().map(|a| a.y).sum();
            Point::new(sx / selected.len() as f64, sy / selected.len() as f64)
        });
        self.interaction = InteractionState::Rotating(RotateSession {
            before: self.scene.clone(),
            origin_atoms: selected.iter().map(|a| (a.id, a.pos())).collect(),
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
        for atom in &mut self.scene.atoms {
            if let Some(orig) = session.origin_atoms.get(&atom.id) {
                let dx = orig.x - session.center.x;
                let dy = orig.y - session.center.y;
                atom.x = session.center.x + dx * cos - dy * sin;
                atom.y = session.center.y + dx * sin + dy * cos;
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
}
