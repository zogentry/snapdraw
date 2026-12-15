use super::{
    AlignmentAxis, AlignmentEdge, AlignmentGuide, CameraState, DragGrowKind, DragGrowState,
    DrawerSession, HoveredShapeHandle, InteractionState, PendingDuplicateDragSession,
    PendingDuplicateTarget, PendingShiftDragSession, PendingShiftTarget, SavedSelection,
    SelectionDragSession, SelectionMode, ShapeHandleDragSession, ShapeHandleTarget,
    TextDragSession,
};
use crate::render_cache::{estimate_text_box_size_styled, RenderCache};
use snapdraw_core::model::{
    ArrowKind, AtomId, AtomNode, BondEdge, BondId, DoubleOrient, MoleculeId, Point, SceneSnapshot,
    TextNode,
};
use snapdraw_core::policy::{ChainDragPolicy, DynamicRingPolicy, GesturePolicy, HitTestPolicy};
use snapdraw_core::scene::{
    apply_hover_plan, apply_hover_plan_with_cycle, box_select, connected_components,
    dist_to_segment, hit_arrow_endpoint_within, hit_rect_corner_within, lasso_select,
    plan_bridge_edge_to_edge, plan_bridge_vertex_to_edge, plan_bridge_vertex_to_vertex,
    plan_drag_grow_bond_with_policy, plan_drag_grow_ring_with_policy, plan_hover_with_policy,
    plan_template_drag_grow_with_policy, plan_template_hover_with_policy,
    reconcile_fragment_ownership, ArrowEndpoint, ChainDragSticky, DrawingTool, HoverKind,
    HoverMode, HoverPlan, RectCorner, RingTemplateGeometry,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::f64::consts::PI;

pub(crate) fn hit_visible_atom_within<'a>(
    scene: &'a SceneSnapshot,
    hidden_molecules: &HashSet<String>,
    wx: f64,
    wy: f64,
    radius: f64,
    exclude_atom_ids: &[AtomId],
) -> Option<&'a AtomNode> {
    let mut best: Option<&AtomNode> = None;
    let mut best_dist = radius;
    for atom in &scene.atoms {
        if exclude_atom_ids.contains(&atom.id)
            || hidden_molecules.contains(atom.molecule_id.as_str())
        {
            continue;
        }
        let d = (atom.x - wx).hypot(atom.y - wy);
        if d <= best_dist {
            best_dist = d;
            best = Some(atom);
        }
    }
    best
}

pub(crate) fn hit_visible_bond_within<'a>(
    scene: &'a SceneSnapshot,
    hidden_molecules: &HashSet<String>,
    wx: f64,
    wy: f64,
    max_dist: f64,
    exclude_bond_id: Option<BondId>,
    exclude_incident_atom_id: Option<AtomId>,
) -> Option<&'a BondEdge> {
    let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();
    let mut best: Option<&BondEdge> = None;
    let mut best_dist = max_dist;
    for bond in &scene.bonds {
        if exclude_bond_id == Some(bond.id) {
            continue;
        }
        if let Some(ex_aid) = exclude_incident_atom_id {
            if bond.a == ex_aid || bond.b == ex_aid {
                continue;
            }
        }
        let (Some(&a1), Some(&a2)) = (by_id.get(&bond.a), by_id.get(&bond.b)) else {
            continue;
        };
        if hidden_molecules.contains(a1.molecule_id.as_str())
            || hidden_molecules.contains(a2.molecule_id.as_str())
        {
            continue;
        }
        let d = dist_to_segment(wx, wy, a1.x, a1.y, a2.x, a2.y);
        if d <= best_dist {
            best_dist = d;
            best = Some(bond);
        }
    }
    best
}

fn visible_scene_without_hidden(
    scene: &SceneSnapshot,
    hidden_molecules: &HashSet<String>,
) -> SceneSnapshot {
    let mut visible = scene.clone();
    visible
        .atoms
        .retain(|a| !hidden_molecules.contains(a.molecule_id.as_str()));
    let valid_atoms: HashSet<AtomId> = visible.atoms.iter().map(|a| a.id).collect();
    visible
        .bonds
        .retain(|b| valid_atoms.contains(&b.a) && valid_atoms.contains(&b.b));
    visible
}

impl DrawerSession {
    fn cycle_start_at(&self, wx: f64, wy: f64) -> Option<DoubleOrient> {
        if self.hit_visible_atom_at(wx, wy, &[]).is_some() {
            return None;
        }
        self.hit_visible_bond_at(wx, wy, None, None)
            .and_then(|b| self.bond_cycle_start.get(&b.id).copied())
    }

    #[must_use]
    pub fn compute_hover_at(&self, wx: f64, wy: f64) -> HoverPlan {
        if (self.shift_held && !matches!(self.active_tool.as_str(), "select" | "lasso"))
            || !self.interaction.is_idle()
        {
            return HoverPlan::empty();
        }
        let atom = self.hit_visible_atom_at(wx, wy, &[]);
        let bond = if atom.is_some() {
            None
        } else {
            self.hit_visible_bond_at(wx, wy, None, None)
        };
        if !matches!(self.active_tool.as_str(), "eraser" | "pan") {
            if !self.shift_held
                && !self.alt_held
                && self.hit_selected_shape_handle(wx, wy).is_some()
            {
                return HoverPlan::empty();
            }
            let atom_selected = atom.is_some_and(|a| self.selected_atom_ids.contains(&a.id));
            let bond_selected = bond.is_some_and(|b| {
                self.selected_atom_ids.contains(&b.a) && self.selected_atom_ids.contains(&b.b)
            });
            if atom_selected || bond_selected {
                return HoverPlan {
                    kind: if atom.is_some() {
                        HoverKind::Atom
                    } else {
                        HoverKind::None
                    },
                    mode: HoverMode::None,
                    target_atom_id: atom.map(|a| a.id),
                    target_bond_id: bond.map(|b| b.id),
                    ..HoverPlan::empty()
                };
            }
            if atom.is_none()
                && bond.is_none()
                && (self.hit_text(wx, wy).is_some()
                    || self.hit_arrow_visible(wx, wy).is_some()
                    || self.hit_rect_border_visible(wx, wy).is_some())
            {
                return HoverPlan::empty();
            }
        }
        if atom.is_none()
            && bond.is_none()
            && self.has_any_selection()
            && !matches!(
                self.active_tool.as_str(),
                "eraser" | "pan" | "select" | "lasso"
            )
        {
            return HoverPlan::empty();
        }
        if self.active_tool == "arrow" {
            if atom.is_some() || bond.is_some() {
                return HoverPlan {
                    kind: if atom.is_some() {
                        HoverKind::Atom
                    } else {
                        HoverKind::None
                    },
                    mode: HoverMode::None,
                    target_atom_id: atom.map(|a| a.id),
                    target_bond_id: bond.map(|b| b.id),
                    ..HoverPlan::empty()
                };
            }
            if self.hit_text(wx, wy).is_some()
                || self.hit_arrow_visible(wx, wy).is_some()
                || self.hit_rect_border_visible(wx, wy).is_some()
                || self
                    .scene
                    .arrows
                    .iter()
                    .any(|a| a.kind == ArrowKind::Reaction)
            {
                return HoverPlan::empty();
            }
            let half_len = self.style.arrow_length_px * 0.5;
            return HoverPlan {
                kind: HoverKind::Arrow,
                mode: HoverMode::PlaceArrow,
                segments: vec![[wx - half_len, wy, wx + half_len, wy]],
                ..HoverPlan::empty()
            };
        }
        if self.active_tool == "text" {
            if atom.is_some() || bond.is_some() {
                return HoverPlan {
                    kind: if atom.is_some() {
                        HoverKind::Atom
                    } else {
                        HoverKind::None
                    },
                    mode: HoverMode::None,
                    target_atom_id: atom.map(|a| a.id),
                    target_bond_id: bond.map(|b| b.id),
                    ..HoverPlan::empty()
                };
            }
            if self.active_editing_text_id.is_none()
                && !self.text_editor_open
                && self.hit_text(wx, wy).is_none()
            {
                return HoverPlan {
                    kind: HoverKind::Text,
                    mode: HoverMode::PlaceText,
                    new_atoms: vec![Point::new(wx, wy)],
                    ..HoverPlan::empty()
                };
            }
            return HoverPlan::empty();
        }
        if let Some(tpl) = self.template_geometry() {
            let bond_len = self.effective_bond_length();
            return if self.hidden_molecules.is_empty() {
                plan_template_hover_with_policy(
                    &self.scene,
                    &tpl,
                    wx,
                    wy,
                    bond_len,
                    &self.policy.hit_test,
                )
            } else {
                let visible = visible_scene_without_hidden(&self.scene, &self.hidden_molecules);
                plan_template_hover_with_policy(
                    &visible,
                    &tpl,
                    wx,
                    wy,
                    bond_len,
                    &self.policy.hit_test,
                )
            };
        }
        let Some(tool) = self.core_drawing_tool() else {
            return HoverPlan {
                kind: if atom.is_some() {
                    HoverKind::Atom
                } else {
                    HoverKind::None
                },
                mode: HoverMode::None,
                target_atom_id: atom.map(|a| a.id),
                target_bond_id: bond.map(|b| b.id),
                ..HoverPlan::empty()
            };
        };
        let cycle_start = self.cycle_start_at(wx, wy);
        if self.hidden_molecules.is_empty() {
            plan_hover_with_policy(
                &self.scene,
                &tool,
                wx,
                wy,
                self.effective_bond_length(),
                cycle_start,
                &self.policy.hit_test,
            )
        } else {
            let visible = visible_scene_without_hidden(&self.scene, &self.hidden_molecules);
            plan_hover_with_policy(
                &visible,
                &tool,
                wx,
                wy,
                self.effective_bond_length(),
                cycle_start,
                &self.policy.hit_test,
            )
        }
    }

    fn lasso_poly_points(pts: &[f64]) -> Option<Vec<Point>> {
        if pts.len() < 6 {
            return None;
        }
        Some(
            pts.as_chunks::<2>()
                .0
                .iter()
                .map(|xy| Point::new(xy[0], xy[1]))
                .collect(),
        )
    }

    fn texts_in_rect(&self, [x1, y1, x2, y2]: [f64; 4]) -> Vec<String> {
        let min_x = x1.min(x2);
        let max_x = x1.max(x2);
        let min_y = y1.min(y2);
        let max_y = y1.max(y2);
        self.scene
            .texts
            .iter()
            .filter(|t| !self.hidden_molecules.contains(&t.id))
            .filter(|t| {
                let [tx, ty, tw, th] = self.text_bounds(t);
                tx + tw >= min_x && tx <= max_x && ty + th >= min_y && ty <= max_y
            })
            .map(|t| t.id.clone())
            .collect()
    }

    fn texts_in_lasso(&self, pts: &[f64]) -> Vec<String> {
        let Some(poly) = Self::lasso_poly_points(pts) else {
            return Vec::new();
        };
        self.scene
            .texts
            .iter()
            .filter(|t| !self.hidden_molecules.contains(&t.id))
            .filter(|t| {
                let [tx, ty, tw, th] = self.text_bounds(t);
                point_in_polygon(tx + tw * 0.5, ty + th * 0.5, &poly)
            })
            .map(|t| t.id.clone())
            .collect()
    }

    fn arrows_in_rect(&self, [x1, y1, x2, y2]: [f64; 4]) -> Vec<String> {
        let min_x = x1.min(x2);
        let max_x = x1.max(x2);
        let min_y = y1.min(y2);
        let max_y = y1.max(y2);
        self.scene
            .arrows
            .iter()
            .filter(|a| !self.hidden_molecules.contains(&a.id))
            .filter(|a| {
                a.x1.max(a.x2) >= min_x
                    && a.x1.min(a.x2) <= max_x
                    && a.y1.max(a.y2) >= min_y
                    && a.y1.min(a.y2) <= max_y
            })
            .map(|a| a.id.clone())
            .collect()
    }

    fn rects_in_rect(&self, [x1, y1, x2, y2]: [f64; 4]) -> Vec<String> {
        let min_x = x1.min(x2);
        let max_x = x1.max(x2);
        let min_y = y1.min(y2);
        let max_y = y1.max(y2);
        self.scene
            .rects
            .iter()
            .filter(|r| !self.hidden_molecules.contains(&r.id))
            .filter(|r| {
                let rx0 = r.x.min(r.x + r.width);
                let rx1 = r.x.max(r.x + r.width);
                let ry0 = r.y.min(r.y + r.height);
                let ry1 = r.y.max(r.y + r.height);
                rx1 >= min_x && rx0 <= max_x && ry1 >= min_y && ry0 <= max_y
            })
            .map(|r| r.id.clone())
            .collect()
    }

    fn arrows_in_lasso(&self, pts: &[f64]) -> Vec<String> {
        let Some(poly) = Self::lasso_poly_points(pts) else {
            return Vec::new();
        };
        self.scene
            .arrows
            .iter()
            .filter(|a| !self.hidden_molecules.contains(&a.id))
            .filter(|a| {
                let mx = 0.5 * (a.x1 + a.x2);
                let my = 0.5 * (a.y1 + a.y2);
                point_in_polygon(mx, my, &poly)
                    || point_in_polygon(a.x1, a.y1, &poly)
                    || point_in_polygon(a.x2, a.y2, &poly)
            })
            .map(|a| a.id.clone())
            .collect()
    }

    fn rects_in_lasso(&self, pts: &[f64]) -> Vec<String> {
        let Some(poly) = Self::lasso_poly_points(pts) else {
            return Vec::new();
        };
        self.scene
            .rects
            .iter()
            .filter(|r| !self.hidden_molecules.contains(&r.id))
            .filter(|r| {
                let rx0 = r.x.min(r.x + r.width);
                let rx1 = r.x.max(r.x + r.width);
                let ry0 = r.y.min(r.y + r.height);
                let ry1 = r.y.max(r.y + r.height);
                let cx = 0.5 * (rx0 + rx1);
                let cy = 0.5 * (ry0 + ry1);
                point_in_polygon(cx, cy, &poly)
                    || point_in_polygon(rx0, ry0, &poly)
                    || point_in_polygon(rx1, ry0, &poly)
                    || point_in_polygon(rx1, ry1, &poly)
                    || point_in_polygon(rx0, ry1, &poly)
            })
            .map(|r| r.id.clone())
            .collect()
    }

    fn filter_visible_atoms(&self, atoms: Vec<AtomId>) -> Vec<AtomId> {
        if self.hidden_molecules.is_empty() {
            return atoms;
        }
        let by_id: HashMap<AtomId, &str> = self
            .scene
            .atoms
            .iter()
            .map(|a| (a.id, a.molecule_id.as_str()))
            .collect();
        atoms
            .into_iter()
            .filter(|id| {
                by_id
                    .get(id)
                    .is_some_and(|mol_id| !self.hidden_molecules.contains(*mol_id))
            })
            .collect()
    }

    fn apply_enclosed_selection(
        &mut self,
        enclosed_atoms: Vec<AtomId>,
        enclosed_texts: Vec<String>,
        enclosed_arrows: Vec<String>,
        enclosed_rects: Vec<String>,
        shift: bool,
    ) {
        if !shift {
            self.clear_selection();
        }
        for id in self.filter_visible_atoms(enclosed_atoms) {
            self.selected_atom_ids.insert(id);
        }
        for tid in enclosed_texts {
            if !self.hidden_molecules.contains(&tid) {
                self.selected_text_ids.insert(tid);
            }
        }
        for aid in enclosed_arrows {
            if !self.hidden_molecules.contains(&aid) {
                self.selected_arrow_ids.insert(aid);
            }
        }
        for rid in enclosed_rects {
            if !self.hidden_molecules.contains(&rid) {
                self.selected_rect_ids.insert(rid);
            }
        }
        self.selection_version = self.selection_version.wrapping_add(1);
    }

    #[must_use]
    pub fn atoms_inside_drag_selection(&self) -> Vec<AtomId> {
        let raw = match &self.interaction {
            InteractionState::Marquee {
                rect: [x1, y1, x2, y2],
                ..
            } => box_select(&self.scene, *x1, *y1, *x2, *y2),
            InteractionState::Lasso { points, .. } => Self::lasso_poly_points(points)
                .map_or_else(Vec::new, |poly| lasso_select(&self.scene, &poly)),
            _ => Vec::new(),
        };
        self.filter_visible_atoms(raw)
    }

    #[must_use]
    pub fn texts_inside_drag_selection(&self) -> Vec<String> {
        match &self.interaction {
            InteractionState::Marquee { rect, .. } => self.texts_in_rect(*rect),
            InteractionState::Lasso { points, .. } => self.texts_in_lasso(points),
            _ => Vec::new(),
        }
    }

    #[must_use]
    pub fn arrows_inside_drag_selection(&self) -> Vec<String> {
        match &self.interaction {
            InteractionState::Marquee { rect, .. } => self.arrows_in_rect(*rect),
            InteractionState::Lasso { points, .. } => self.arrows_in_lasso(points),
            _ => Vec::new(),
        }
    }

    #[must_use]
    pub fn rects_inside_drag_selection(&self) -> Vec<String> {
        match &self.interaction {
            InteractionState::Marquee { rect, .. } => self.rects_in_rect(*rect),
            InteractionState::Lasso { points, .. } => self.rects_in_lasso(points),
            _ => Vec::new(),
        }
    }

    pub(super) fn connected_component_of(&self, atom_id: AtomId) -> Vec<AtomId> {
        for comp in connected_components(&self.scene) {
            if comp.contains(&atom_id) {
                return comp;
            }
        }
        vec![atom_id]
    }

    fn handle_modifier_atom_click(&mut self, atom_id: AtomId, shift: bool, ctrl_or_meta: bool) {
        if ctrl_or_meta {
            if !self.selected_atom_ids.remove(&atom_id) {
                self.selected_atom_ids.insert(atom_id);
            }
            if !self.has_any_selection() {
                self.custom_pivot = None;
            }
            self.selection_version = self.selection_version.wrapping_add(1);
            return;
        }
        if shift {
            let comp = self.connected_component_of(atom_id);
            let comp_set: BTreeSet<AtomId> = comp.iter().copied().collect();
            if self.selected_atom_ids == comp_set {
                self.selected_atom_ids.clear();
                if !self.has_any_selection() {
                    self.custom_pivot = None;
                }
            } else {
                self.selected_atom_ids = comp_set;
            }
            self.selection_version = self.selection_version.wrapping_add(1);
        }
    }

    fn handle_modifier_text_click(&mut self, text_id: &str, shift: bool, ctrl_or_meta: bool) {
        if ctrl_or_meta || shift {
            if !self.selected_text_ids.remove(text_id) {
                self.selected_text_ids.insert(text_id.to_owned());
            }
            if !self.has_any_selection() {
                self.custom_pivot = None;
            }
            self.selection_version = self.selection_version.wrapping_add(1);
        }
    }

    fn handle_modifier_shape_click(
        &mut self,
        id: &str,
        is_arrow: bool,
        shift: bool,
        ctrl_or_meta: bool,
    ) {
        if ctrl_or_meta || shift {
            let set = if is_arrow {
                &mut self.selected_arrow_ids
            } else {
                &mut self.selected_rect_ids
            };
            if !set.remove(id) {
                set.insert(id.to_owned());
            }
            if !self.has_any_selection() {
                self.custom_pivot = None;
            }
            self.selection_version = self.selection_version.wrapping_add(1);
        }
    }

    fn begin_selection_drag(&mut self, wx: f64, wy: f64) {
        self.begin_selection_drag_with_fallback(wx, wy, None, None);
    }

    fn begin_selection_drag_with_cancel(
        &mut self,
        wx: f64,
        wy: f64,
        cancel_selection: Option<SavedSelection>,
    ) {
        self.begin_selection_drag_with_fallback(wx, wy, cancel_selection, None);
    }

    fn begin_selection_drag_with_fallback(
        &mut self,
        wx: f64,
        wy: f64,
        cancel_selection: Option<SavedSelection>,
        click_fallback: Option<Point>,
    ) {
        self.hover = HoverPlan::empty();
        let origin_atoms = self
            .scene
            .atoms
            .iter()
            .filter(|a| self.selected_atom_ids.contains(&a.id))
            .map(|a| (a.id, a.pos()))
            .collect();
        let origin_texts = self
            .scene
            .texts
            .iter()
            .filter(|t| self.selected_text_ids.contains(&t.id))
            .map(|t| (t.id.clone(), Point::new(t.x, t.y)))
            .collect();
        let origin_arrows = self
            .scene
            .arrows
            .iter()
            .filter(|a| self.selected_arrow_ids.contains(&a.id))
            .map(|a| {
                (
                    a.id.clone(),
                    (Point::new(a.x1, a.y1), Point::new(a.x2, a.y2)),
                )
            })
            .collect();
        let origin_rects = self
            .scene
            .rects
            .iter()
            .filter(|r| self.selected_rect_ids.contains(&r.id))
            .map(|r| (r.id.clone(), Point::new(r.x, r.y)))
            .collect();
        self.interaction = InteractionState::SelectionDrag(SelectionDragSession {
            start_x: wx,
            start_y: wy,
            origin_atoms,
            origin_texts,
            origin_arrows,
            origin_rects,
            moved: false,
            alignment_guides: Vec::new(),
            cancel_selection,
            click_fallback,
        });
    }

    fn commit_single_click(&mut self, wx: f64, wy: f64) {
        self.clear_selection();
        if self.try_commit_special_click(wx, wy) {
            return;
        }
        if let Some(tool) = self.core_drawing_tool() {
            let saved_shift = self.shift_held;
            self.shift_held = false;
            let bond_len = self.effective_bond_length();
            let cycle_start = self.cycle_start_at(wx, wy);
            let plan = if let Some(tpl) = self.template_geometry() {
                if self.hidden_molecules.is_empty() {
                    plan_template_hover_with_policy(
                        &self.scene,
                        &tpl,
                        wx,
                        wy,
                        bond_len,
                        &self.policy.hit_test,
                    )
                } else {
                    let visible = visible_scene_without_hidden(&self.scene, &self.hidden_molecules);
                    plan_template_hover_with_policy(
                        &visible,
                        &tpl,
                        wx,
                        wy,
                        bond_len,
                        &self.policy.hit_test,
                    )
                }
            } else if self.hidden_molecules.is_empty() {
                plan_hover_with_policy(
                    &self.scene,
                    &tool,
                    wx,
                    wy,
                    bond_len,
                    cycle_start,
                    &self.policy.hit_test,
                )
            } else {
                let visible = visible_scene_without_hidden(&self.scene, &self.hidden_molecules);
                plan_hover_with_policy(
                    &visible,
                    &tool,
                    wx,
                    wy,
                    bond_len,
                    cycle_start,
                    &self.policy.hit_test,
                )
            };
            self.shift_held = saved_shift;
            if plan.mode != HoverMode::None {
                let (_, next_start) = self.commit_mutation(|draft| {
                    apply_hover_plan_with_cycle(draft, &plan, &tool, cycle_start)
                        .unwrap_or((Vec::new(), None))
                });
                if plan.mode == HoverMode::Cycle {
                    if let Some(bid) = plan.target_bond_id {
                        if let Some(start) = next_start {
                            self.bond_cycle_start.insert(bid, start);
                        } else {
                            self.bond_cycle_start.remove(&bid);
                        }
                    }
                }
                return;
            }
            if matches!(tool, DrawingTool::Eraser) {
                if let Some(tid) = self.hit_text(wx, wy) {
                    let _ = self.delete_text(&tid);
                } else if let Some(aid) = self.hit_arrow_visible(wx, wy) {
                    self.delete_molecule(&MoleculeId::new(&aid));
                } else if let Some(rid) = self.hit_rect_border_visible(wx, wy) {
                    self.delete_molecule(&MoleculeId::new(&rid));
                }
            }
        }
    }

    fn try_commit_special_click(&mut self, wx: f64, wy: f64) -> bool {
        match self.active_tool.as_str() {
            "charge-plus" | "charge-minus" => {
                let delta = if self.active_tool == "charge-plus" {
                    1
                } else {
                    -1
                };
                if let Some(atom_id) = self.hit_visible_atom_at(wx, wy, &[]).map(|a| a.id) {
                    let _ = self.increment_atom_charge(atom_id, delta);
                }
                true
            }
            "arrow" => {
                let half_len = self.style.arrow_length_px * 0.5;
                let _ = self.create_default_reaction_arrow(Some(wx - half_len), Some(wy));
                true
            }
            "text" => {
                if let Some(tid) = self.hit_text(wx, wy) {
                    let _ = self.open_text_editor_for(&tid);
                } else if self.has_dom_text_editor {
                    self.open_text_editor_at(wx, wy);
                } else {
                    let _ = self.insert_styled_text(Some(wx), Some(wy), "rt, 12 h");
                }
                true
            }
            "ionic" => self.try_commit_ionic_click(wx, wy),
            _ => false,
        }
    }

    fn try_commit_ionic_click(&mut self, wx: f64, wy: f64) -> bool {
        if let Some(atom_id) = self.hit_visible_atom_at(wx, wy, &[]).map(|a| a.id) {
            let _ = self.cycle_atom_counterion(atom_id);
            return true;
        }
        self.hit_visible_bond_at(wx, wy, None, None).is_some()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer(
        &mut self,
        kind: super::PointerKind,
        sx: f64,
        sy: f64,
        wx: f64,
        wy: f64,
        button: i32,
        shift: bool,
        ctrl_or_meta: bool,
    ) {
        self.handle_pointer_with_modifiers(
            kind,
            sx,
            sy,
            wx,
            wy,
            button,
            shift,
            ctrl_or_meta,
            false,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_pointer_with_modifiers(
        &mut self,
        kind: super::PointerKind,
        sx: f64,
        sy: f64,
        wx: f64,
        wy: f64,
        button: i32,
        shift: bool,
        ctrl_or_meta: bool,
        alt: bool,
    ) {
        if kind == super::PointerKind::Leave {
            if self.interaction.is_idle() {
                self.hover = HoverPlan::empty();
                self.hovered_mol_id = None;
                self.hovered_text_id = None;
                self.hovered_arrow_id = None;
                self.hovered_rect_id = None;
                self.hovered_shape_handle = None;
                self.last_pointer_world = None;
            }
            return;
        }
        self.shift_held = shift;
        self.alt_held = alt;
        self.last_pointer_world = Some(Point::new(wx, wy));
        self.hovered_mol_id = None;

        match kind {
            super::PointerKind::Move => self.handle_pointer_move(sx, sy, wx, wy, shift),
            super::PointerKind::Up | super::PointerKind::Cancel => {
                self.handle_pointer_release(kind, wx, wy, shift, ctrl_or_meta);
            }
            super::PointerKind::Down => {
                self.handle_pointer_down(
                    Point::new(sx, sy),
                    Point::new(wx, wy),
                    button,
                    shift,
                    ctrl_or_meta,
                    alt,
                );
            }
            super::PointerKind::Leave => {}
        }
    }

    fn hit_selected_shape_handle(&self, wx: f64, wy: f64) -> Option<HoveredShapeHandle> {
        let tol = self
            .policy
            .hit_test
            .handle_tolerance_at_zoom(self.camera.scale);
        for rect in self.scene.rects.iter().rev() {
            if self.selected_rect_ids.contains(&rect.id)
                && !self.hidden_molecules.contains(&rect.id)
            {
                if let Some(corner) = hit_rect_corner_within(rect, wx, wy, tol) {
                    return Some(HoveredShapeHandle::RectCorner(corner));
                }
            }
        }
        for arr in self.scene.arrows.iter().rev() {
            if self.selected_arrow_ids.contains(&arr.id) && !self.hidden_molecules.contains(&arr.id)
            {
                if let Some(endpoint) = hit_arrow_endpoint_within(arr, wx, wy, tol) {
                    return Some(HoveredShapeHandle::ArrowEndpoint(endpoint));
                }
            }
        }
        None
    }

    pub(super) fn refresh_idle_hover_targets(&mut self, wx: f64, wy: f64) {
        self.hovered_shape_handle = if !self.shift_held
            && !self.alt_held
            && !matches!(self.active_tool.as_str(), "eraser" | "pan")
        {
            self.hit_selected_shape_handle(wx, wy)
        } else {
            None
        };
        self.hover = self.compute_hover_at(wx, wy);
        let no_mol_target =
            self.hover.target_atom_id.is_none() && self.hover.target_bond_id.is_none();
        self.hovered_text_id = if no_mol_target && self.hovered_shape_handle.is_none() {
            self.hit_text(wx, wy)
        } else {
            None
        };
        self.hovered_arrow_id = if no_mol_target
            && self.hovered_shape_handle.is_none()
            && self.hovered_text_id.is_none()
        {
            self.hit_arrow_visible(wx, wy)
        } else {
            None
        };
        self.hovered_rect_id = if no_mol_target
            && self.hovered_shape_handle.is_none()
            && self.hovered_text_id.is_none()
            && self.hovered_arrow_id.is_none()
        {
            self.hit_rect_border_visible(wx, wy)
        } else {
            None
        };
        if self.active_tool == "eraser"
            && (self.hovered_text_id.is_some()
                || self.hovered_arrow_id.is_some()
                || self.hovered_rect_id.is_some())
        {
            self.hover.kind = HoverKind::Eraser;
        }
    }

    fn handle_pointer_move(&mut self, sx: f64, sy: f64, wx: f64, wy: f64, shift: bool) {
        if self.step_active_interaction(sx, sy, wx, wy, shift) {
            return;
        }
        self.refresh_idle_hover_targets(wx, wy);
    }

    fn step_active_interaction(&mut self, sx: f64, sy: f64, wx: f64, wy: f64, shift: bool) -> bool {
        if let InteractionState::PendingDuplicateDrag(pd) = &self.interaction {
            if (wx - pd.start_x).hypot(wy - pd.start_y) < self.policy.gesture.drag_activation_px {
                return true;
            }
            let pd = pd.clone();
            let cancel_sel = SavedSelection {
                atom_ids: self.selected_atom_ids.iter().copied().collect(),
                text_ids: self.selected_text_ids.iter().cloned().collect(),
                arrow_ids: self.selected_arrow_ids.iter().cloned().collect(),
                rect_ids: self.selected_rect_ids.iter().cloned().collect(),
            };
            let (new_atoms, new_texts, new_arrows, new_rects) =
                Self::duplicate_selection_into_scene(
                    &mut self.scene,
                    &cancel_sel,
                    0.0,
                    0.0,
                    &mut self.next_aux_seq,
                );
            reconcile_fragment_ownership(&mut self.scene);
            self.scene_revision = self.scene_revision.wrapping_add(1);
            self.render_cache = None;
            self.selected_atom_ids = new_atoms.into_iter().collect();
            self.selected_text_ids = new_texts.into_iter().collect();
            self.selected_arrow_ids = new_arrows.into_iter().collect();
            self.selected_rect_ids = new_rects.into_iter().collect();
            self.custom_pivot = None;
            self.sidebar_select_anchor = None;
            self.selection_version = self.selection_version.wrapping_add(1);
            self.begin_selection_drag_with_cancel(pd.start_x, pd.start_y, Some(cancel_sel));
            if let InteractionState::SelectionDrag(sel_drag) = &mut self.interaction {
                if step_selection_drag(
                    sel_drag,
                    &mut self.scene,
                    &mut self.scene_revision,
                    &mut self.render_cache,
                    &self.hidden_molecules,
                    self.style.text_font_size_px,
                    wx,
                    wy,
                    shift || pd.shift,
                    &self.policy.gesture,
                ) {
                    apply_drag_edge_auto_zoom(&mut self.camera, &self.policy.gesture, sx, sy);
                }
            }
            return true;
        }
        if let InteractionState::PendingShiftDrag(ps) = &self.interaction {
            if (wx - ps.start_x).hypot(wy - ps.start_y) < self.policy.gesture.drag_activation_px {
                return true;
            }
            let ps = ps.clone();
            let cancel_sel = if !ps.was_selected {
                Some(SavedSelection {
                    atom_ids: self.selected_atom_ids.iter().copied().collect(),
                    text_ids: self.selected_text_ids.iter().cloned().collect(),
                    arrow_ids: self.selected_arrow_ids.iter().cloned().collect(),
                    rect_ids: self.selected_rect_ids.iter().cloned().collect(),
                })
            } else {
                None
            };
            if !ps.was_selected {
                match &ps.target {
                    PendingShiftTarget::Atom(aid) => {
                        self.handle_modifier_atom_click(*aid, true, false);
                    }
                    PendingShiftTarget::Bond(a, _) => {
                        self.handle_modifier_atom_click(*a, true, false);
                    }
                    PendingShiftTarget::Text(tid) => {
                        self.handle_modifier_text_click(tid, true, false);
                    }
                    PendingShiftTarget::Arrow(aid) => {
                        self.handle_modifier_shape_click(aid, true, true, false);
                    }
                    PendingShiftTarget::Rect(rid) => {
                        self.handle_modifier_shape_click(rid, false, true, false);
                    }
                }
            }
            self.begin_selection_drag_with_cancel(ps.start_x, ps.start_y, cancel_sel);
            if let InteractionState::SelectionDrag(sel_drag) = &mut self.interaction {
                if step_selection_drag(
                    sel_drag,
                    &mut self.scene,
                    &mut self.scene_revision,
                    &mut self.render_cache,
                    &self.hidden_molecules,
                    self.style.text_font_size_px,
                    wx,
                    wy,
                    true,
                    &self.policy.gesture,
                ) {
                    apply_drag_edge_auto_zoom(&mut self.camera, &self.policy.gesture, sx, sy);
                }
            }
            return true;
        }
        let tpl_geom = self.template_geometry();
        let drag_activation_px = self.policy.gesture.drag_activation_px;
        let lasso_spacing_px = self.policy.gesture.lasso_point_spacing_px;
        let bond_len = self.style.bond_length_px;
        let active_tool = self.active_tool.clone();
        let uses_lasso = self.uses_lasso_selection();
        let hit_policy = &self.policy.hit_test;
        let chain_policy = &self.policy.chain_drag;
        let ring_policy = &self.policy.dynamic_ring;
        let gesture_policy = &self.policy.gesture;
        let hidden_molecules = &self.hidden_molecules;
        let text_font_size = self.style.text_font_size_px;
        let camera = &mut self.camera;
        match &mut self.interaction {
            InteractionState::Panning { start_screen } => {
                camera.pan_by(sx - start_screen.x, sy - start_screen.y);
                *start_screen = Point::new(sx, sy);
                true
            }
            InteractionState::TextDrag(td) => {
                if step_text_drag(
                    td,
                    &mut self.scene,
                    &mut self.scene_revision,
                    &mut self.render_cache,
                    hidden_molecules,
                    text_font_size,
                    wx,
                    wy,
                    shift,
                    gesture_policy,
                ) {
                    apply_drag_edge_auto_zoom(camera, gesture_policy, sx, sy);
                }
                true
            }
            InteractionState::SelectionDrag(sel_drag) => {
                if step_selection_drag(
                    sel_drag,
                    &mut self.scene,
                    &mut self.scene_revision,
                    &mut self.render_cache,
                    hidden_molecules,
                    text_font_size,
                    wx,
                    wy,
                    shift,
                    gesture_policy,
                ) {
                    apply_drag_edge_auto_zoom(camera, gesture_policy, sx, sy);
                }
                true
            }
            InteractionState::PendingEmptyCanvasDrag {
                start, additive, ..
            } => {
                let origin = *start;
                let additive = *additive;
                if (wx - origin.x).hypot(wy - origin.y) >= drag_activation_px {
                    self.hover = HoverPlan::empty();
                    self.interaction = if uses_lasso {
                        InteractionState::Lasso {
                            points: vec![origin.x, origin.y, wx, wy],
                            additive,
                        }
                    } else {
                        InteractionState::Marquee {
                            rect: [origin.x, origin.y, wx, wy],
                            additive,
                        }
                    };
                }
                true
            }
            InteractionState::Marquee { rect, .. } => {
                rect[2] = wx;
                rect[3] = wy;
                true
            }
            InteractionState::Lasso { points, .. } => {
                let n = points.len();
                if n >= 2 && (wx - points[n - 2]).hypot(wy - points[n - 1]) >= lasso_spacing_px {
                    points.push(wx);
                    points.push(wy);
                }
                true
            }
            InteractionState::DragGrow(drag) => {
                if hidden_molecules.is_empty() {
                    step_drag_grow(
                        drag,
                        &self.scene,
                        hidden_molecules,
                        &active_tool,
                        tpl_geom,
                        bond_len,
                        shift,
                        &mut self.hover,
                        wx,
                        wy,
                        hit_policy,
                        chain_policy,
                        ring_policy,
                        gesture_policy,
                    );
                } else {
                    let visible = visible_scene_without_hidden(&self.scene, hidden_molecules);
                    step_drag_grow(
                        drag,
                        &visible,
                        hidden_molecules,
                        &active_tool,
                        tpl_geom,
                        bond_len,
                        shift,
                        &mut self.hover,
                        wx,
                        wy,
                        hit_policy,
                        chain_policy,
                        ring_policy,
                        gesture_policy,
                    );
                }
                true
            }
            InteractionState::ShapeHandleDrag(shd) => {
                step_shape_handle_drag(
                    shd,
                    &mut self.scene,
                    &mut self.scene_revision,
                    &mut self.render_cache,
                    wx,
                    wy,
                    shift,
                    gesture_policy,
                );
                true
            }
            InteractionState::Idle
            | InteractionState::PendingDuplicateDrag(_)
            | InteractionState::PendingShiftDrag(_)
            | InteractionState::Rotating(_) => false,
        }
    }

    #[must_use]
    fn uses_lasso_selection(&self) -> bool {
        self.selection_mode == SelectionMode::Lasso || self.active_tool == "lasso"
    }

    fn finish_drag_selection_release(
        &mut self,
        enclosed_atoms: Vec<AtomId>,
        enclosed_texts: Vec<String>,
        enclosed_arrows: Vec<String>,
        enclosed_rects: Vec<String>,
        shift: bool,
    ) {
        if self.active_tool == "eraser" {
            let vis_atoms = self.filter_visible_atoms(enclosed_atoms);
            let text_set: HashSet<String> = enclosed_texts
                .into_iter()
                .filter(|id| !self.hidden_molecules.contains(id))
                .collect();
            let arrow_set: HashSet<String> = enclosed_arrows
                .into_iter()
                .filter(|id| !self.hidden_molecules.contains(id))
                .collect();
            let rect_set: HashSet<String> = enclosed_rects
                .into_iter()
                .filter(|id| !self.hidden_molecules.contains(id))
                .collect();
            if !self.delete_ids_atomic(&vis_atoms, &text_set, &arrow_set, &rect_set) {
                self.clear_selection();
            }
        } else {
            self.apply_enclosed_selection(
                enclosed_atoms,
                enclosed_texts,
                enclosed_arrows,
                enclosed_rects,
                shift,
            );
        }
    }

    fn handle_pointer_release(
        &mut self,
        kind: super::PointerKind,
        wx: f64,
        wy: f64,
        shift: bool,
        ctrl_or_meta: bool,
    ) {
        if matches!(
            self.interaction,
            InteractionState::Idle | InteractionState::Rotating(_)
        ) {
            return;
        }
        let is_up = kind == super::PointerKind::Up;
        match std::mem::take(&mut self.interaction) {
            InteractionState::Idle | InteractionState::Rotating(_) => {}
            InteractionState::Panning { .. } => {
                self.refresh_idle_hover_targets(wx, wy);
            }
            InteractionState::PendingEmptyCanvasDrag {
                start,
                had_selection_on_down,
                additive,
            } => {
                if is_up {
                    if self.active_tool == "eraser" && had_selection_on_down {
                        self.delete_selected_atoms();
                    } else if !had_selection_on_down && !additive {
                        self.commit_single_click(start.x, start.y);
                    }
                }
                if !self.text_editor_open {
                    self.refresh_idle_hover_targets(wx, wy);
                }
            }
            InteractionState::PendingDuplicateDrag(pd) => {
                if is_up && pd.ctrl_or_meta {
                    match pd.target {
                        PendingDuplicateTarget::Atom(aid) => {
                            self.handle_modifier_atom_click(aid, false, true);
                        }
                        PendingDuplicateTarget::Bond(a, b) => {
                            if self.selected_atom_ids.contains(&a)
                                && self.selected_atom_ids.contains(&b)
                            {
                                self.selected_atom_ids.remove(&a);
                                self.selected_atom_ids.remove(&b);
                            }
                            if !self.has_any_selection() {
                                self.custom_pivot = None;
                            }
                            self.selection_version = self.selection_version.wrapping_add(1);
                        }
                        PendingDuplicateTarget::Text(tid) => {
                            self.handle_modifier_text_click(&tid, false, true);
                        }
                        PendingDuplicateTarget::Arrow(aid) => {
                            self.handle_modifier_shape_click(&aid, true, false, true);
                        }
                        PendingDuplicateTarget::Rect(rid) => {
                            self.handle_modifier_shape_click(&rid, false, false, true);
                        }
                    }
                }
                self.refresh_idle_hover_targets(wx, wy);
            }
            InteractionState::PendingShiftDrag(ps) => {
                if is_up {
                    match ps.target {
                        PendingShiftTarget::Atom(aid) => {
                            self.handle_modifier_atom_click(aid, true, false);
                        }
                        PendingShiftTarget::Bond(a, _) => {
                            self.handle_modifier_atom_click(a, true, false);
                        }
                        PendingShiftTarget::Text(tid) => {
                            self.handle_modifier_text_click(&tid, true, false);
                        }
                        PendingShiftTarget::Arrow(aid) => {
                            self.handle_modifier_shape_click(&aid, true, true, false);
                        }
                        PendingShiftTarget::Rect(rid) => {
                            self.handle_modifier_shape_click(&rid, false, true, false);
                        }
                    }
                }
                self.refresh_idle_hover_targets(wx, wy);
            }
            InteractionState::TextDrag(td) => {
                self.finish_text_drag(td, is_up);
                if !self.text_editor_open {
                    self.refresh_idle_hover_targets(wx, wy);
                }
            }
            InteractionState::SelectionDrag(sd) => {
                self.finish_selection_drag(sd, is_up);
                self.refresh_idle_hover_targets(wx, wy);
            }
            InteractionState::ShapeHandleDrag(shd) => {
                self.finish_shape_handle_drag(shd, is_up);
                self.refresh_idle_hover_targets(wx, wy);
            }
            InteractionState::DragGrow(drag) => self.finish_drag_grow(drag, is_up, wx, wy),
            InteractionState::Marquee { rect, additive } => {
                if is_up {
                    let enclosed_atoms =
                        box_select(&self.scene, rect[0], rect[1], rect[2], rect[3]);
                    let enclosed_texts = self.texts_in_rect(rect);
                    let enclosed_arrows = self.arrows_in_rect(rect);
                    let enclosed_rects = self.rects_in_rect(rect);
                    self.finish_drag_selection_release(
                        enclosed_atoms,
                        enclosed_texts,
                        enclosed_arrows,
                        enclosed_rects,
                        additive || shift || ctrl_or_meta,
                    );
                }
                self.refresh_idle_hover_targets(wx, wy);
            }
            InteractionState::Lasso { points, additive } => {
                if is_up {
                    let enclosed_atoms = Self::lasso_poly_points(&points)
                        .map_or_else(Vec::new, |poly| lasso_select(&self.scene, &poly));
                    let enclosed_texts = self.texts_in_lasso(&points);
                    let enclosed_arrows = self.arrows_in_lasso(&points);
                    let enclosed_rects = self.rects_in_lasso(&points);
                    self.finish_drag_selection_release(
                        enclosed_atoms,
                        enclosed_texts,
                        enclosed_arrows,
                        enclosed_rects,
                        additive || shift || ctrl_or_meta,
                    );
                }
                self.refresh_idle_hover_targets(wx, wy);
            }
        }
    }

    fn finish_text_drag(&mut self, td: TextDragSession, is_up: bool) {
        if is_up && td.moved {
            let after = self.scene.clone();
            self.history.commit(after);
            self.after_scene_change(true);
        } else if td.moved {
            self.scene = self.history.current().clone();
            self.scene_revision = self.scene_revision.wrapping_add(1);
            self.render_cache = None;
        } else if is_up {
            let _ = self.open_text_editor_for(&td.text_id);
        }
    }

    fn finish_selection_drag(&mut self, sel_drag: SelectionDragSession, is_up: bool) {
        if is_up && sel_drag.moved {
            let after = self.scene.clone();
            self.history.commit(after);
            self.after_scene_change(true);
        } else if sel_drag.moved || sel_drag.cancel_selection.is_some() {
            self.scene = self.history.current().clone();
            self.scene_revision = self.scene_revision.wrapping_add(1);
            self.render_cache = None;
            if let Some(saved) = sel_drag.cancel_selection {
                self.selected_atom_ids = saved.atom_ids.into_iter().collect();
                self.selected_text_ids = saved.text_ids.into_iter().collect();
                self.selected_arrow_ids = saved.arrow_ids.into_iter().collect();
                self.selected_rect_ids = saved.rect_ids.into_iter().collect();
                self.custom_pivot = None;
                self.selection_version = self.selection_version.wrapping_add(1);
            }
        } else if is_up {
            if let Some(click_at) = sel_drag.click_fallback {
                self.commit_single_click(click_at.x, click_at.y);
            }
        }
    }

    fn finish_shape_handle_drag(&mut self, shd: ShapeHandleDragSession, is_up: bool) {
        if is_up && shd.moved {
            let after = self.scene.clone();
            self.history.commit(after);
            self.after_scene_change(true);
        } else if shd.moved {
            self.scene = self.history.current().clone();
            self.scene_revision = self.scene_revision.wrapping_add(1);
            self.render_cache = None;
        }
    }

    fn finish_drag_grow(&mut self, drag: DragGrowState, is_up: bool, wx: f64, wy: f64) {
        if is_up {
            if drag.moved {
                if let Some(plan) = drag.preview {
                    let commit_tool = match drag.kind {
                        DragGrowKind::Ring {
                            sides, aromatic, ..
                        } => DrawingTool::Ring { sides, aromatic },
                        DragGrowKind::Chain => active_bond_tool_or_single(&self.active_tool),
                        DragGrowKind::Template => DrawingTool::Template(
                            self.active_tool
                                .strip_prefix("template:")
                                .unwrap_or_default()
                                .to_owned(),
                        ),
                    };
                    self.commit_mutation(|draft| {
                        let _ = apply_hover_plan(draft, &plan, &commit_tool);
                    });
                }
            } else {
                self.commit_single_click(drag.start_x, drag.start_y);
            }
        }
        self.refresh_idle_hover_targets(wx, wy);
    }

    fn handle_pointer_down(
        &mut self,
        screen: Point,
        world: Point,
        button: i32,
        shift: bool,
        ctrl_or_meta: bool,
        alt: bool,
    ) {
        if button == 1 || self.active_tool == "pan" || self.space_held {
            self.hovered_text_id = None;
            self.hovered_arrow_id = None;
            self.hovered_rect_id = None;
            self.hovered_shape_handle = None;
            if self.space_held {
                self.space_pan_used = true;
            }
            self.hover = HoverPlan::empty();
            self.interaction = InteractionState::Panning {
                start_screen: screen,
            };
            return;
        }
        if button != 0 {
            return;
        }
        self.hovered_text_id = None;
        self.hovered_arrow_id = None;
        self.hovered_rect_id = None;
        self.hovered_shape_handle = None;
        let (wx, wy) = (world.x, world.y);
        if !shift
            && !ctrl_or_meta
            && !alt
            && !matches!(self.active_tool.as_str(), "eraser" | "pan")
            && self.try_start_shape_handle_drag(wx, wy)
        {
            return;
        }
        if self.try_pointer_down_select(wx, wy, shift, ctrl_or_meta, alt) {
            return;
        }
        if self.try_pointer_down_text(wx, wy) {
            return;
        }
        if self.try_pointer_down_drag_grow(wx, wy) {
            return;
        }
        // Empty-canvas drag in any remaining mode triggers the user's active selection mode
        // (Box or Lasso), while a plain click (< 6 px drag) still runs commit_single_click.
        let eraser_hits_shape = self.active_tool == "eraser"
            && (self.hit_arrow_visible(wx, wy).is_some()
                || self.hit_rect_border_visible(wx, wy).is_some());
        if self.hit_visible_atom_at(wx, wy, &[]).is_none()
            && self.hit_visible_bond_at(wx, wy, None, None).is_none()
            && self.hit_text(wx, wy).is_none()
            && !eraser_hits_shape
        {
            let had_selection_on_down = self.has_any_selection();
            if had_selection_on_down && self.active_tool != "eraser" {
                self.clear_selection();
            }
            self.hover = HoverPlan::empty();
            self.interaction = InteractionState::PendingEmptyCanvasDrag {
                start: Point::new(wx, wy),
                had_selection_on_down,
                additive: false,
            };
            return;
        }
        self.commit_single_click(wx, wy);
        self.refresh_idle_hover_targets(wx, wy);
    }

    fn try_start_shape_handle_drag(&mut self, wx: f64, wy: f64) -> bool {
        let tol = self
            .policy
            .hit_test
            .handle_tolerance_at_zoom(self.camera.scale);
        for rect in self.scene.rects.iter().rev() {
            if self.selected_rect_ids.contains(&rect.id)
                && !self.hidden_molecules.contains(&rect.id)
            {
                if let Some(corner) = hit_rect_corner_within(rect, wx, wy, tol) {
                    self.hover = HoverPlan::empty();
                    self.interaction = InteractionState::ShapeHandleDrag(ShapeHandleDragSession {
                        target: ShapeHandleTarget::RectCorner {
                            rect_id: rect.id.clone(),
                            corner,
                            initial: rect.clone(),
                        },
                        start_world: Point::new(wx, wy),
                        moved: false,
                    });
                    return true;
                }
            }
        }
        for arr in self.scene.arrows.iter().rev() {
            if self.selected_arrow_ids.contains(&arr.id) && !self.hidden_molecules.contains(&arr.id)
            {
                if let Some(endpoint) = hit_arrow_endpoint_within(arr, wx, wy, tol) {
                    self.hover = HoverPlan::empty();
                    self.interaction = InteractionState::ShapeHandleDrag(ShapeHandleDragSession {
                        target: ShapeHandleTarget::ArrowEndpoint {
                            arrow_id: arr.id.clone(),
                            endpoint,
                            initial: arr.clone(),
                        },
                        start_world: Point::new(wx, wy),
                        moved: false,
                    });
                    return true;
                }
            }
        }
        false
    }

    fn try_pointer_down_select(
        &mut self,
        wx: f64,
        wy: f64,
        shift: bool,
        ctrl_or_meta: bool,
        alt: bool,
    ) -> bool {
        let is_select_tool = matches!(self.active_tool.as_str(), "select" | "lasso");
        let is_eraser = self.active_tool == "eraser";
        let has_select_or_mod = is_select_tool || shift || ctrl_or_meta;
        let allow_alt_dup = alt && !is_eraser;
        let allow_unmod_drag = !is_eraser && !shift && !ctrl_or_meta && !alt;
        if !has_select_or_mod && !allow_alt_dup && !allow_unmod_drag {
            return false;
        }
        if let Some(atom_id) = self.hit_visible_atom_at(wx, wy, &[]).map(|a| a.id) {
            if (ctrl_or_meta || allow_alt_dup) && self.selected_atom_ids.contains(&atom_id) {
                self.hover = HoverPlan::empty();
                self.interaction =
                    InteractionState::PendingDuplicateDrag(PendingDuplicateDragSession {
                        start_x: wx,
                        start_y: wy,
                        target: PendingDuplicateTarget::Atom(atom_id),
                        ctrl_or_meta,
                        shift,
                    });
                return true;
            }
            if shift && !ctrl_or_meta && !alt {
                let was_selected = self.selected_atom_ids.contains(&atom_id);
                self.hover = HoverPlan::empty();
                self.interaction = InteractionState::PendingShiftDrag(PendingShiftDragSession {
                    start_x: wx,
                    start_y: wy,
                    target: PendingShiftTarget::Atom(atom_id),
                    was_selected,
                });
                return true;
            }
            if has_select_or_mod {
                self.handle_select_atom_down(atom_id, wx, wy, shift, ctrl_or_meta);
                return true;
            }
            if allow_unmod_drag && self.selected_atom_ids.contains(&atom_id) {
                self.begin_selection_drag_with_fallback(wx, wy, None, Some(Point::new(wx, wy)));
                return true;
            }
            return false;
        }
        if let Some(text_id) = self.hit_text(wx, wy) {
            if (ctrl_or_meta || allow_alt_dup) && self.selected_text_ids.contains(&text_id) {
                self.hover = HoverPlan::empty();
                self.interaction =
                    InteractionState::PendingDuplicateDrag(PendingDuplicateDragSession {
                        start_x: wx,
                        start_y: wy,
                        target: PendingDuplicateTarget::Text(text_id),
                        ctrl_or_meta,
                        shift,
                    });
                return true;
            }
            if shift && !ctrl_or_meta && !alt {
                let was_selected = self.selected_text_ids.contains(&text_id);
                self.hover = HoverPlan::empty();
                self.interaction = InteractionState::PendingShiftDrag(PendingShiftDragSession {
                    start_x: wx,
                    start_y: wy,
                    target: PendingShiftTarget::Text(text_id),
                    was_selected,
                });
                return true;
            }
            if has_select_or_mod {
                self.handle_select_text_down(text_id, wx, wy, shift, ctrl_or_meta);
                return true;
            }
            if allow_unmod_drag {
                if self.active_tool == "text" {
                    if self.selected_text_ids.contains(&text_id) {
                        self.begin_selection_drag_with_fallback(
                            wx,
                            wy,
                            None,
                            Some(Point::new(wx, wy)),
                        );
                        return true;
                    }
                    return false;
                }
                self.handle_select_text_down(text_id, wx, wy, false, false);
                return true;
            }
            return false;
        }
        if let Some(arrow_id) = self.hit_arrow_visible(wx, wy) {
            if (ctrl_or_meta || allow_alt_dup) && self.selected_arrow_ids.contains(&arrow_id) {
                self.hover = HoverPlan::empty();
                self.interaction =
                    InteractionState::PendingDuplicateDrag(PendingDuplicateDragSession {
                        start_x: wx,
                        start_y: wy,
                        target: PendingDuplicateTarget::Arrow(arrow_id),
                        ctrl_or_meta,
                        shift,
                    });
                return true;
            }
            if shift && !ctrl_or_meta && !alt {
                let was_selected = self.selected_arrow_ids.contains(&arrow_id);
                self.hover = HoverPlan::empty();
                self.interaction = InteractionState::PendingShiftDrag(PendingShiftDragSession {
                    start_x: wx,
                    start_y: wy,
                    target: PendingShiftTarget::Arrow(arrow_id),
                    was_selected,
                });
                return true;
            }
            if has_select_or_mod {
                self.handle_select_shape_down(arrow_id, true, wx, wy, shift, ctrl_or_meta);
                return true;
            }
            if allow_unmod_drag {
                self.handle_select_shape_down(arrow_id, true, wx, wy, false, false);
                return true;
            }
            return false;
        }
        if let Some(rect_id) = self.hit_rect_border_visible(wx, wy) {
            if (ctrl_or_meta || allow_alt_dup) && self.selected_rect_ids.contains(&rect_id) {
                self.hover = HoverPlan::empty();
                self.interaction =
                    InteractionState::PendingDuplicateDrag(PendingDuplicateDragSession {
                        start_x: wx,
                        start_y: wy,
                        target: PendingDuplicateTarget::Rect(rect_id),
                        ctrl_or_meta,
                        shift,
                    });
                return true;
            }
            if shift && !ctrl_or_meta && !alt {
                let was_selected = self.selected_rect_ids.contains(&rect_id);
                self.hover = HoverPlan::empty();
                self.interaction = InteractionState::PendingShiftDrag(PendingShiftDragSession {
                    start_x: wx,
                    start_y: wy,
                    target: PendingShiftTarget::Rect(rect_id),
                    was_selected,
                });
                return true;
            }
            if has_select_or_mod {
                self.handle_select_shape_down(rect_id, false, wx, wy, shift, ctrl_or_meta);
                return true;
            }
            if allow_unmod_drag {
                self.handle_select_shape_down(rect_id, false, wx, wy, false, false);
                return true;
            }
            return false;
        }
        if let Some(bond) = self.hit_visible_bond_at(wx, wy, None, None).cloned() {
            if (ctrl_or_meta || allow_alt_dup)
                && self.selected_atom_ids.contains(&bond.a)
                && self.selected_atom_ids.contains(&bond.b)
            {
                self.hover = HoverPlan::empty();
                self.interaction =
                    InteractionState::PendingDuplicateDrag(PendingDuplicateDragSession {
                        start_x: wx,
                        start_y: wy,
                        target: PendingDuplicateTarget::Bond(bond.a, bond.b),
                        ctrl_or_meta,
                        shift,
                    });
                return true;
            }
            if shift && !ctrl_or_meta && !alt {
                let was_selected = self.selected_atom_ids.contains(&bond.a)
                    && self.selected_atom_ids.contains(&bond.b);
                self.hover = HoverPlan::empty();
                self.interaction = InteractionState::PendingShiftDrag(PendingShiftDragSession {
                    start_x: wx,
                    start_y: wy,
                    target: PendingShiftTarget::Bond(bond.a, bond.b),
                    was_selected,
                });
                return true;
            }
            if has_select_or_mod {
                self.handle_select_bond_down(bond.a, bond.b, wx, wy, shift, ctrl_or_meta);
                return true;
            }
            if allow_unmod_drag
                && self.selected_atom_ids.contains(&bond.a)
                && self.selected_atom_ids.contains(&bond.b)
            {
                self.begin_selection_drag_with_fallback(wx, wy, None, Some(Point::new(wx, wy)));
                return true;
            }
            return false;
        }
        if is_select_tool || shift || ctrl_or_meta {
            let additive = shift || ctrl_or_meta;
            self.hover = HoverPlan::empty();
            self.interaction = if self.uses_lasso_selection() {
                InteractionState::Lasso {
                    points: vec![wx, wy],
                    additive,
                }
            } else {
                InteractionState::Marquee {
                    rect: [wx, wy, wx, wy],
                    additive,
                }
            };
            return true;
        }
        false
    }

    fn handle_select_atom_down(
        &mut self,
        atom_id: AtomId,
        wx: f64,
        wy: f64,
        shift: bool,
        ctrl_or_meta: bool,
    ) {
        if shift || ctrl_or_meta {
            self.handle_modifier_atom_click(atom_id, shift, ctrl_or_meta);
            if self.selected_atom_ids.contains(&atom_id) {
                self.begin_selection_drag(wx, wy);
            }
            return;
        }
        if !self.selected_atom_ids.contains(&atom_id) {
            self.selected_atom_ids.clear();
            self.selected_text_ids.clear();
            self.selected_arrow_ids.clear();
            self.selected_rect_ids.clear();
            self.custom_pivot = None;
            self.selected_atom_ids.insert(atom_id);
            self.selection_version = self.selection_version.wrapping_add(1);
        }
        self.begin_selection_drag(wx, wy);
    }

    fn handle_select_bond_down(
        &mut self,
        a: AtomId,
        b: AtomId,
        wx: f64,
        wy: f64,
        shift: bool,
        ctrl_or_meta: bool,
    ) {
        if ctrl_or_meta {
            let added =
                if self.selected_atom_ids.contains(&a) && self.selected_atom_ids.contains(&b) {
                    self.selected_atom_ids.remove(&a);
                    self.selected_atom_ids.remove(&b);
                    false
                } else {
                    self.selected_atom_ids.insert(a);
                    self.selected_atom_ids.insert(b);
                    true
                };
            if self.selected_atom_ids.is_empty() && self.selected_text_ids.is_empty() {
                self.custom_pivot = None;
            }
            self.selection_version = self.selection_version.wrapping_add(1);
            if added {
                self.begin_selection_drag(wx, wy);
            }
            return;
        }
        if shift {
            self.handle_modifier_atom_click(a, true, false);
            if self.selected_atom_ids.contains(&a) {
                self.begin_selection_drag(wx, wy);
            }
            return;
        }
        if !(self.selected_atom_ids.contains(&a) && self.selected_atom_ids.contains(&b)) {
            self.selected_atom_ids.clear();
            self.selected_text_ids.clear();
            self.selected_arrow_ids.clear();
            self.selected_rect_ids.clear();
            self.custom_pivot = None;
            self.selected_atom_ids.insert(a);
            self.selected_atom_ids.insert(b);
            self.selection_version = self.selection_version.wrapping_add(1);
        }
        self.begin_selection_drag(wx, wy);
    }

    fn handle_select_text_down(
        &mut self,
        text_id: String,
        wx: f64,
        wy: f64,
        shift: bool,
        ctrl_or_meta: bool,
    ) {
        if shift || ctrl_or_meta {
            self.handle_modifier_text_click(&text_id, shift, ctrl_or_meta);
            if self.selected_text_ids.contains(&text_id) {
                self.begin_selection_drag(wx, wy);
            }
            return;
        }
        if !self.selected_text_ids.contains(&text_id) {
            self.selected_atom_ids.clear();
            self.selected_text_ids.clear();
            self.selected_arrow_ids.clear();
            self.selected_rect_ids.clear();
            self.custom_pivot = None;
            self.selected_text_ids.insert(text_id);
            self.selection_version = self.selection_version.wrapping_add(1);
        }
        self.begin_selection_drag(wx, wy);
    }

    fn handle_select_shape_down(
        &mut self,
        shape_id: String,
        is_arrow: bool,
        wx: f64,
        wy: f64,
        shift: bool,
        ctrl_or_meta: bool,
    ) {
        if shift || ctrl_or_meta {
            self.handle_modifier_shape_click(&shape_id, is_arrow, shift, ctrl_or_meta);
            let now_selected = if is_arrow {
                self.selected_arrow_ids.contains(&shape_id)
            } else {
                self.selected_rect_ids.contains(&shape_id)
            };
            if now_selected {
                self.begin_selection_drag(wx, wy);
            }
            return;
        }
        let already_selected = if is_arrow {
            self.selected_arrow_ids.contains(&shape_id)
        } else {
            self.selected_rect_ids.contains(&shape_id)
        };
        if !already_selected {
            self.selected_atom_ids.clear();
            self.selected_text_ids.clear();
            self.selected_arrow_ids.clear();
            self.selected_rect_ids.clear();
            self.custom_pivot = None;
            if is_arrow {
                self.selected_arrow_ids.insert(shape_id);
            } else {
                self.selected_rect_ids.insert(shape_id);
            }
            self.selection_version = self.selection_version.wrapping_add(1);
        }
        self.begin_selection_drag(wx, wy);
    }

    fn try_pointer_down_text(&mut self, wx: f64, wy: f64) -> bool {
        if self.active_tool != "text" {
            return false;
        }
        if let Some(tid) = self.hit_text(wx, wy) {
            if let Some(origin) = self
                .scene
                .texts
                .iter()
                .find(|t| t.id == tid)
                .map(|t| Point::new(t.x, t.y))
            {
                self.clear_selection();
                self.hover = HoverPlan::empty();
                self.interaction = InteractionState::TextDrag(TextDragSession {
                    text_id: tid,
                    start_x: wx,
                    start_y: wy,
                    origin,
                    moved: false,
                    alignment_guides: Vec::new(),
                });
                return true;
            }
        }
        false
    }

    fn try_pointer_down_drag_grow(&mut self, wx: f64, wy: f64) -> bool {
        let is_drawable = self.ring_spec().is_some()
            || self.template_geometry().is_some()
            || self.is_bond_tool()
            || self.active_tool.starts_with("atom-");
        if !is_drawable {
            return false;
        }
        let atom_id = self.hit_visible_atom_at(wx, wy, &[]).map(|a| a.id);
        let bond_id = if atom_id.is_some() {
            None
        } else {
            self.hit_visible_bond_at(wx, wy, None, None).map(|b| b.id)
        };
        // Vertex drag -> rotate spiro ring/template under ring/template tools, or grow chain under bond tools.
        // Edge drag -> fuse/grow ring or template off edge. Empty canvas falls through to PendingEmptyCanvasDrag.
        let kind = if atom_id.is_some() {
            if let Some((sides, aromatic)) = self.ring_spec() {
                DragGrowKind::Ring {
                    sides,
                    aromatic,
                    dynamic_sides: false,
                }
            } else if self.template_geometry().is_some() {
                DragGrowKind::Template
            } else {
                DragGrowKind::Chain
            }
        } else if bond_id.is_some() {
            if self.template_geometry().is_some() {
                DragGrowKind::Template
            } else if let Some((sides, aromatic)) = self.ring_spec() {
                DragGrowKind::Ring {
                    sides,
                    aromatic,
                    dynamic_sides: false,
                }
            } else {
                DragGrowKind::Ring {
                    sides: 6,
                    aromatic: false,
                    dynamic_sides: true,
                }
            }
        } else {
            return false;
        };
        self.clear_selection();
        self.interaction = InteractionState::DragGrow(DragGrowState {
            kind,
            start_x: wx,
            start_y: wy,
            anchor_atom_id: atom_id,
            anchor_bond_id: bond_id,
            moved: false,
            preview: None,
            chain_sticky: ChainDragSticky::default(),
            last_ring_bucket: None,
        });
        true
    }
}

fn point_in_polygon(cx: f64, cy: f64, poly: &[Point]) -> bool {
    let mut prev = poly[poly.len() - 1];
    let mut inside = false;
    for &next in poly {
        if (next.y > cy) != (prev.y > cy)
            && (cx < (prev.x - next.x) * (cy - next.y) / (prev.y - next.y) + next.x)
        {
            inside = !inside;
        }
        prev = next;
    }
    inside
}

fn constrain_axis_delta(dx: f64, dy: f64, shift: bool) -> (f64, f64) {
    if !shift {
        return (dx, dy);
    }
    if dx.abs() >= dy.abs() {
        (dx, 0.0)
    } else {
        (0.0, dy)
    }
}

#[derive(Clone, Debug)]
struct DragObjectBounds {
    id: String,
    min_x: f64,
    max_x: f64,
    min_y: f64,
    max_y: f64,
}

impl DragObjectBounds {
    fn center_x(&self) -> f64 {
        0.5 * (self.min_x + self.max_x)
    }

    fn center_y(&self) -> f64 {
        0.5 * (self.min_y + self.max_y)
    }
}

fn text_dims(
    render_cache: Option<&RenderCache>,
    default_font_size: f64,
    txt: &TextNode,
) -> (f64, f64) {
    render_cache
        .and_then(|c| c.text_boxes.get(&txt.id))
        .map(|tb| (tb.width, tb.height))
        .unwrap_or_else(|| {
            estimate_text_box_size_styled(
                &txt.content,
                txt.font_size.unwrap_or(default_font_size),
                txt.bold,
            )
        })
}

fn compute_selection_drag_bounds(
    sel_drag: &SelectionDragSession,
    scene: &SceneSnapshot,
    render_cache: Option<&RenderCache>,
    default_font_size: f64,
    dx: f64,
    dy: f64,
) -> Option<DragObjectBounds> {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for orig in sel_drag.origin_atoms.values() {
        let x = orig.x + dx;
        let y = orig.y + dy;
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    for (tid, orig) in &sel_drag.origin_texts {
        if let Some(txt) = scene.texts.iter().find(|t| &t.id == tid) {
            let (w, h) = text_dims(render_cache, default_font_size, txt);
            let x = orig.x + dx;
            let y = orig.y + dy;
            min_x = min_x.min(x);
            max_x = max_x.max(x + w);
            min_y = min_y.min(y);
            max_y = max_y.max(y + h);
        }
    }
    for (o1, o2) in sel_drag.origin_arrows.values() {
        min_x = min_x.min(o1.x + dx).min(o2.x + dx);
        max_x = max_x.max(o1.x + dx).max(o2.x + dx);
        min_y = min_y.min(o1.y + dy).min(o2.y + dy);
        max_y = max_y.max(o1.y + dy).max(o2.y + dy);
    }
    for (rid, orig) in &sel_drag.origin_rects {
        if let Some(rect) = scene.rects.iter().find(|r| &r.id == rid) {
            let x0 = orig.x + dx;
            let y0 = orig.y + dy;
            let x1 = x0 + rect.width;
            let y1 = y0 + rect.height;
            min_x = min_x.min(x0.min(x1));
            max_x = max_x.max(x0.max(x1));
            min_y = min_y.min(y0.min(y1));
            max_y = max_y.max(y0.max(y1));
        }
    }
    (min_x.is_finite() && max_x.is_finite() && min_y.is_finite() && max_y.is_finite()).then(|| {
        DragObjectBounds {
            id: String::new(),
            min_x,
            max_x,
            min_y,
            max_y,
        }
    })
}

fn collect_sibling_bounds(
    scene: &SceneSnapshot,
    hidden_molecules: &HashSet<String>,
    dragged_atoms: &HashMap<AtomId, Point>,
) -> Vec<DragObjectBounds> {
    let excluded_mols: HashSet<&str> = scene
        .atoms
        .iter()
        .filter(|a| dragged_atoms.contains_key(&a.id))
        .map(|a| a.molecule_id.as_str())
        .collect();

    let mut mol_boxes: BTreeMap<&str, (f64, f64, f64, f64)> = BTreeMap::new();
    for atom in &scene.atoms {
        let mid = atom.molecule_id.as_str();
        if hidden_molecules.contains(mid) || excluded_mols.contains(mid) {
            continue;
        }
        mol_boxes
            .entry(mid)
            .and_modify(|b| {
                b.0 = b.0.min(atom.x);
                b.1 = b.1.max(atom.x);
                b.2 = b.2.min(atom.y);
                b.3 = b.3.max(atom.y);
            })
            .or_insert((atom.x, atom.x, atom.y, atom.y));
    }

    mol_boxes
        .into_iter()
        .map(|(mid, (min_x, max_x, min_y, max_y))| DragObjectBounds {
            id: mid.to_owned(),
            min_x,
            max_x,
            min_y,
            max_y,
        })
        .collect()
}

fn snap_drag_delta(
    dragged: &DragObjectBounds,
    targets: &[DragObjectBounds],
    threshold: f64,
    allow_x: bool,
    allow_y: bool,
) -> (f64, f64, Vec<AlignmentGuide>) {
    if !threshold.is_finite() || threshold <= 0.0 || targets.is_empty() {
        return (0.0, 0.0, Vec::new());
    }
    let mut best_x: Option<(f64, f64, AlignmentGuide)> = None;
    let mut best_y: Option<(f64, f64, AlignmentGuide)> = None;

    for target in targets {
        if allow_x {
            let pairs = [
                (
                    dragged.center_x(),
                    target.center_x(),
                    AlignmentEdge::Center,
                    AlignmentEdge::Center,
                ),
                (
                    dragged.min_x,
                    target.min_x,
                    AlignmentEdge::Min,
                    AlignmentEdge::Min,
                ),
                (
                    dragged.max_x,
                    target.max_x,
                    AlignmentEdge::Max,
                    AlignmentEdge::Max,
                ),
                (
                    dragged.min_x,
                    target.max_x,
                    AlignmentEdge::Min,
                    AlignmentEdge::Max,
                ),
                (
                    dragged.max_x,
                    target.min_x,
                    AlignmentEdge::Max,
                    AlignmentEdge::Min,
                ),
                (
                    dragged.min_x,
                    target.center_x(),
                    AlignmentEdge::Min,
                    AlignmentEdge::Center,
                ),
                (
                    dragged.max_x,
                    target.center_x(),
                    AlignmentEdge::Max,
                    AlignmentEdge::Center,
                ),
            ];
            for (src_val, tgt_val, src_edge, tgt_edge) in pairs {
                let dist = (src_val - tgt_val).abs();
                if dist <= threshold && best_x.as_ref().is_none_or(|(bd, _, _)| dist < *bd - 1e-6) {
                    best_x = Some((
                        dist,
                        tgt_val - src_val,
                        AlignmentGuide {
                            axis: AlignmentAxis::X,
                            value: tgt_val,
                            source_edge: src_edge,
                            target_edge: tgt_edge,
                            target_id: target.id.clone(),
                        },
                    ));
                }
            }
        }
        if allow_y {
            let pairs = [
                (
                    dragged.center_y(),
                    target.center_y(),
                    AlignmentEdge::Center,
                    AlignmentEdge::Center,
                ),
                (
                    dragged.min_y,
                    target.min_y,
                    AlignmentEdge::Min,
                    AlignmentEdge::Min,
                ),
                (
                    dragged.max_y,
                    target.max_y,
                    AlignmentEdge::Max,
                    AlignmentEdge::Max,
                ),
                (
                    dragged.min_y,
                    target.max_y,
                    AlignmentEdge::Min,
                    AlignmentEdge::Max,
                ),
                (
                    dragged.max_y,
                    target.min_y,
                    AlignmentEdge::Max,
                    AlignmentEdge::Min,
                ),
                (
                    dragged.min_y,
                    target.center_y(),
                    AlignmentEdge::Min,
                    AlignmentEdge::Center,
                ),
                (
                    dragged.max_y,
                    target.center_y(),
                    AlignmentEdge::Max,
                    AlignmentEdge::Center,
                ),
            ];
            for (src_val, tgt_val, src_edge, tgt_edge) in pairs {
                let dist = (src_val - tgt_val).abs();
                if dist <= threshold && best_y.as_ref().is_none_or(|(bd, _, _)| dist < *bd - 1e-6) {
                    best_y = Some((
                        dist,
                        tgt_val - src_val,
                        AlignmentGuide {
                            axis: AlignmentAxis::Y,
                            value: tgt_val,
                            source_edge: src_edge,
                            target_edge: tgt_edge,
                            target_id: target.id.clone(),
                        },
                    ));
                }
            }
        }
    }

    let mut guides = Vec::with_capacity(2);
    let snap_dx = if let Some((_, off, g)) = best_x {
        guides.push(g);
        off
    } else {
        0.0
    };
    let snap_dy = if let Some((_, off, g)) = best_y {
        guides.push(g);
        off
    } else {
        0.0
    };
    (snap_dx, snap_dy, guides)
}

fn apply_drag_edge_auto_zoom(
    camera: &mut CameraState,
    gesture_policy: &GesturePolicy,
    sx: f64,
    sy: f64,
) {
    if let Some(next_scale) = gesture_policy.drag_edge_auto_zoom_next_scale(
        sx,
        sy,
        camera.width,
        camera.height,
        camera.scale,
    ) {
        let factor = next_scale / camera.scale.max(1e-6);
        camera.zoom_at(sx, sy, factor);
    }
}

#[allow(clippy::too_many_arguments)]
fn step_text_drag(
    td: &mut TextDragSession,
    scene: &mut SceneSnapshot,
    scene_revision: &mut u64,
    render_cache: &mut Option<RenderCache>,
    hidden_molecules: &HashSet<String>,
    default_font_size: f64,
    wx: f64,
    wy: f64,
    shift: bool,
    gesture_policy: &GesturePolicy,
) -> bool {
    let raw_dx = wx - td.start_x;
    let raw_dy = wy - td.start_y;
    if !td.moved && raw_dx.hypot(raw_dy) < gesture_policy.selection_drag_threshold_px {
        return false;
    }
    td.moved = true;
    let (constrained_dx, constrained_dy) = constrain_axis_delta(raw_dx, raw_dy, shift);
    let allow_x = !shift || constrained_dx.abs() >= constrained_dy.abs();
    let allow_y = !shift || constrained_dy.abs() > constrained_dx.abs();

    let (snap_dx, snap_dy, guides) = scene
        .texts
        .iter()
        .find(|t| t.id == td.text_id)
        .map(|txt| {
            let (w, h) = text_dims(render_cache.as_ref(), default_font_size, txt);
            let dragged = DragObjectBounds {
                id: txt.id.clone(),
                min_x: td.origin.x + constrained_dx,
                max_x: td.origin.x + constrained_dx + w,
                min_y: td.origin.y + constrained_dy,
                max_y: td.origin.y + constrained_dy + h,
            };
            let empty_atoms = HashMap::new();
            let targets = collect_sibling_bounds(scene, hidden_molecules, &empty_atoms);
            snap_drag_delta(
                &dragged,
                &targets,
                gesture_policy.alignment_snap_px,
                allow_x,
                allow_y,
            )
        })
        .unwrap_or((0.0, 0.0, Vec::new()));

    let dx = constrained_dx + snap_dx;
    let dy = constrained_dy + snap_dy;
    td.alignment_guides = guides;
    if let Some(txt) = scene.texts.iter_mut().find(|t| t.id == td.text_id) {
        txt.x = td.origin.x + dx;
        txt.y = td.origin.y + dy;
    }
    *scene_revision = scene_revision.wrapping_add(1);
    *render_cache = None;
    true
}

#[allow(clippy::too_many_arguments)]
fn step_selection_drag(
    sel_drag: &mut SelectionDragSession,
    scene: &mut SceneSnapshot,
    scene_revision: &mut u64,
    render_cache: &mut Option<RenderCache>,
    hidden_molecules: &HashSet<String>,
    default_font_size: f64,
    wx: f64,
    wy: f64,
    shift: bool,
    gesture_policy: &GesturePolicy,
) -> bool {
    let raw_dx = wx - sel_drag.start_x;
    let raw_dy = wy - sel_drag.start_y;
    if !sel_drag.moved && raw_dx.hypot(raw_dy) < gesture_policy.selection_drag_threshold_px {
        return false;
    }
    sel_drag.moved = true;
    let (constrained_dx, constrained_dy) = constrain_axis_delta(raw_dx, raw_dy, shift);
    let allow_x = !shift || constrained_dx.abs() >= constrained_dy.abs();
    let allow_y = !shift || constrained_dy.abs() > constrained_dx.abs();

    let (snap_dx, snap_dy, guides) = compute_selection_drag_bounds(
        sel_drag,
        scene,
        render_cache.as_ref(),
        default_font_size,
        constrained_dx,
        constrained_dy,
    )
    .map(|dragged| {
        let targets = collect_sibling_bounds(scene, hidden_molecules, &sel_drag.origin_atoms);
        snap_drag_delta(
            &dragged,
            &targets,
            gesture_policy.alignment_snap_px,
            allow_x,
            allow_y,
        )
    })
    .unwrap_or((0.0, 0.0, Vec::new()));

    let dx = constrained_dx + snap_dx;
    let dy = constrained_dy + snap_dy;
    sel_drag.alignment_guides = guides;
    for atom in &mut scene.atoms {
        if let Some(orig) = sel_drag.origin_atoms.get(&atom.id) {
            atom.x = orig.x + dx;
            atom.y = orig.y + dy;
        }
    }
    for txt in &mut scene.texts {
        if let Some(orig) = sel_drag.origin_texts.get(&txt.id) {
            txt.x = orig.x + dx;
            txt.y = orig.y + dy;
        }
    }
    for arr in &mut scene.arrows {
        if let Some((o1, o2)) = sel_drag.origin_arrows.get(&arr.id) {
            arr.x1 = o1.x + dx;
            arr.y1 = o1.y + dy;
            arr.x2 = o2.x + dx;
            arr.y2 = o2.y + dy;
        }
    }
    for rect in &mut scene.rects {
        if let Some(orig) = sel_drag.origin_rects.get(&rect.id) {
            rect.x = orig.x + dx;
            rect.y = orig.y + dy;
        }
    }
    *scene_revision = scene_revision.wrapping_add(1);
    *render_cache = None;
    true
}

fn active_bond_tool_or_single(active_tool: &str) -> DrawingTool {
    match active_tool {
        "double" => DrawingTool::DoubleBond,
        "triple" => DrawingTool::TripleBond,
        "wedge" => DrawingTool::WedgeBond,
        "dash" => DrawingTool::DashBond,
        "mixed-double" => DrawingTool::DoubleEitherBond,
        _ => DrawingTool::SingleBond,
    }
}

#[allow(clippy::too_many_arguments)]
fn step_drag_grow(
    drag: &mut DragGrowState,
    scene: &SceneSnapshot,
    hidden_molecules: &HashSet<String>,
    active_tool: &str,
    tpl_geom: Option<RingTemplateGeometry<'_>>,
    bond_length_px: f64,
    shift: bool,
    hover: &mut HoverPlan,
    wx: f64,
    wy: f64,
    hit_policy: &HitTestPolicy,
    chain_policy: &ChainDragPolicy,
    ring_policy: &DynamicRingPolicy,
    gesture_policy: &GesturePolicy,
) {
    let dist = (wx - drag.start_x).hypot(wy - drag.start_y);
    if dist < gesture_policy.drag_activation_px {
        return;
    }
    drag.moved = true;
    let preview = match drag.kind {
        DragGrowKind::Ring {
            sides,
            aromatic,
            dynamic_sides,
        } => {
            let bridge_plan = drag.anchor_bond_id.and_then(|src_bond_id| {
                let src_bond = scene.bonds.iter().find(|b| b.id == src_bond_id)?;
                if let Some(dst) = hit_visible_atom_within(
                    scene,
                    hidden_molecules,
                    wx,
                    wy,
                    hit_policy.atom_radius_px,
                    &[src_bond.a, src_bond.b],
                ) {
                    if let Some(mut plan) = plan_bridge_vertex_to_edge(scene, dst.id, src_bond_id) {
                        plan.target_atom_id = Some(dst.id);
                        plan.target_bond_id = None;
                        return Some(plan);
                    }
                    return None;
                }
                if let Some(dst_bond) = hit_visible_bond_within(
                    scene,
                    hidden_molecules,
                    wx,
                    wy,
                    hit_policy.bond_distance_px,
                    Some(src_bond_id),
                    None,
                ) {
                    return plan_bridge_edge_to_edge(scene, src_bond_id, dst_bond.id);
                }
                None
            });
            if let Some(plan) = bridge_plan {
                plan
            } else {
                let (eff_sides, eff_aromatic) = if dynamic_sides {
                    let (s, arom) =
                        ring_policy.resolve(dist, bond_length_px, &mut drag.last_ring_bucket);
                    drag.kind = DragGrowKind::Ring {
                        sides: s,
                        aromatic: arom,
                        dynamic_sides: true,
                    };
                    (s, arom)
                } else {
                    (sides, aromatic)
                };
                plan_drag_grow_ring_with_policy(
                    scene,
                    eff_sides,
                    eff_aromatic,
                    drag.start_x,
                    drag.start_y,
                    drag.anchor_atom_id,
                    drag.anchor_bond_id,
                    wx,
                    wy,
                    bond_length_px,
                    shift,
                    hit_policy,
                )
            }
        }
        DragGrowKind::Template => {
            if let Some(tpl) = tpl_geom {
                plan_template_drag_grow_with_policy(
                    scene,
                    &tpl,
                    drag.start_x,
                    drag.start_y,
                    drag.anchor_atom_id,
                    drag.anchor_bond_id,
                    wx,
                    wy,
                    bond_length_px,
                    shift,
                    hit_policy,
                )
            } else {
                HoverPlan::empty()
            }
        }
        DragGrowKind::Chain => {
            let tool = active_bond_tool_or_single(active_tool);
            let bridge_plan = drag.anchor_atom_id.and_then(|src| {
                if let Some(dst) = hit_visible_atom_within(
                    scene,
                    hidden_molecules,
                    wx,
                    wy,
                    hit_policy.atom_radius_px,
                    &[src],
                ) {
                    return plan_bridge_vertex_to_vertex(scene, src, dst.id, &tool);
                }
                if let Some(dst_bond) = hit_visible_bond_within(
                    scene,
                    hidden_molecules,
                    wx,
                    wy,
                    hit_policy.bond_distance_px,
                    None,
                    Some(src),
                ) {
                    return plan_bridge_vertex_to_edge(scene, src, dst_bond.id);
                }
                None
            });
            bridge_plan.unwrap_or_else(|| {
                plan_drag_grow_bond_with_policy(
                    scene,
                    &tool,
                    drag.start_x,
                    drag.start_y,
                    drag.anchor_atom_id,
                    wx,
                    wy,
                    bond_length_px,
                    true,
                    shift,
                    Some(&mut drag.chain_sticky),
                    chain_policy,
                    hit_policy,
                )
            })
        }
    };
    drag.preview = Some(preview.clone());
    *hover = preview;
}

#[allow(clippy::too_many_arguments)]
fn step_shape_handle_drag(
    shd: &mut ShapeHandleDragSession,
    scene: &mut SceneSnapshot,
    scene_revision: &mut u64,
    render_cache: &mut Option<RenderCache>,
    wx: f64,
    wy: f64,
    shift: bool,
    gesture_policy: &GesturePolicy,
) {
    let min_size = gesture_policy.min_shape_size_px;
    let max_size = gesture_policy.max_shape_size_px;
    if !shd.moved
        && (wx - shd.start_world.x).hypot(wy - shd.start_world.y)
            < gesture_policy.handle_drag_threshold_px
    {
        return;
    }
    shd.moved = true;
    match &shd.target {
        ShapeHandleTarget::RectCorner {
            rect_id,
            corner,
            initial,
        } => {
            let Some(rect) = scene.rects.iter_mut().find(|r| r.id == *rect_id) else {
                return;
            };
            let dx = wx - shd.start_world.x;
            let dy = wy - shd.start_world.y;
            let (ax, ay) = match corner {
                RectCorner::Nw => (initial.x + initial.width, initial.y + initial.height),
                RectCorner::Ne => (initial.x, initial.y + initial.height),
                RectCorner::Sw => (initial.x + initial.width, initial.y),
                RectCorner::Se => (initial.x, initial.y),
            };
            let (sx_sign, sy_sign, init_mx, init_my) = match corner {
                RectCorner::Nw => (-1.0, -1.0, initial.x, initial.y),
                RectCorner::Ne => (1.0, -1.0, initial.x + initial.width, initial.y),
                RectCorner::Sw => (-1.0, 1.0, initial.x, initial.y + initial.height),
                RectCorner::Se => (
                    1.0,
                    1.0,
                    initial.x + initial.width,
                    initial.y + initial.height,
                ),
            };
            let mut mx = init_mx + dx;
            let mut my = init_my + dy;
            let mut w = (sx_sign * (mx - ax)).clamp(min_size, max_size);
            let mut h = (sy_sign * (my - ay)).clamp(min_size, max_size);
            if shift {
                let side = w.max(h).clamp(min_size, max_size);
                w = side;
                h = side;
            }
            mx = ax + sx_sign * w;
            my = ay + sy_sign * h;
            rect.x = ax.min(mx);
            rect.y = ay.min(my);
            rect.width = w;
            rect.height = h;
        }
        ShapeHandleTarget::ArrowEndpoint {
            arrow_id,
            endpoint,
            initial,
        } => {
            let Some(arr) = scene.arrows.iter_mut().find(|a| a.id == *arrow_id) else {
                return;
            };
            let dx = wx - shd.start_world.x;
            let dy = wy - shd.start_world.y;
            let (ax, ay, mx0, my0) = match endpoint {
                ArrowEndpoint::Tail => (initial.x2, initial.y2, initial.x1, initial.y1),
                ArrowEndpoint::Head => (initial.x1, initial.y1, initial.x2, initial.y2),
            };
            let vx = (mx0 + dx) - ax;
            let vy = (my0 + dy) - ay;
            let len = vx.hypot(vy).clamp(min_size, max_size);
            let mut angle = vy.atan2(vx);
            if shift {
                let step = PI / 12.0;
                angle = (angle / step).round() * step;
            }
            let mx = ax + len * angle.cos();
            let my = ay + len * angle.sin();
            match endpoint {
                ArrowEndpoint::Tail => {
                    arr.x1 = mx;
                    arr.y1 = my;
                    arr.x2 = ax;
                    arr.y2 = ay;
                }
                ArrowEndpoint::Head => {
                    arr.x1 = ax;
                    arr.y1 = ay;
                    arr.x2 = mx;
                    arr.y2 = my;
                }
            }
        }
    }
    *scene_revision = scene_revision.wrapping_add(1);
    *render_cache = None;
}
