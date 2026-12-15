//! Pure-Rust molecular geometry, hit-testing, ring placement, drag-grow & hover
//! planners, transforms, larger-fragment split/merge ownership, formula/MW/exact-mass
//! calculation, and atomic undo/redo history.

use crate::abbreviations::{
    condensed_attachment_max_valence, expand_label_composition, expand_label_to_graph,
};
use crate::elements::{
    effective_max_valence, element_by_symbol, implicit_hydrogens, nuclide_mass, ELECTRON_MASS,
};
use crate::model::{
    ArrowNode, AtomId, AtomNode, BondEdge, BondId, BondOrder, BondStereo, CoreError, DoubleOrient,
    MoleculeId, Point, SceneSnapshot, VisualRectNode,
};
use crate::policy::{ChainDragPolicy, HitTestPolicy};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::f64::consts::{PI, TAU};

/// Default single bond length in world pixels (SnapChem 0.33.1 Theme.ts).
pub const DEFAULT_BOND_LENGTH: f64 = 27.0;
/// Atom hit radius in world pixels.
pub const HIT_ATOM_RADIUS: f64 = 10.0;
/// Bond hit distance threshold in world pixels.
pub const HIT_BOND_DISTANCE: f64 = 8.0;
/// Arrow hit distance threshold in world pixels.
pub const HIT_ARROW_DISTANCE: f64 = 8.0;
/// Visual rectangle border-only hit threshold in world pixels.
pub const HIT_RECT_BORDER_DISTANCE: f64 = 7.0;
/// Selection resize handle hit radius in world pixels.
pub const HIT_HANDLE_DISTANCE: f64 = 8.0;

/// Corner handle identifier on a normalized visual rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RectCorner {
    Nw,
    Ne,
    Sw,
    Se,
}

/// Endpoint handle identifier on a directional arrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrowEndpoint {
    Tail,
    Head,
}

// ---------- Hit Testing & Geometry ----------

/// Shortest Euclidean distance from point `(px, py)` to segment `(x1, y1)-(x2, y2)`.
#[must_use]
pub fn dist_to_segment(px: f64, py: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len_sq = dx * dx + dy * dy;
    if len_sq < 1e-8 {
        return (px - x1).hypot(py - y1);
    }
    let t = (((px - x1) * dx + (py - y1) * dy) / len_sq).clamp(0.0, 1.0);
    (px - (x1 + t * dx)).hypot(py - (y1 + t * dy))
}

/// Return whichever normalized corner handle of `rect` is closest to `(wx, wy)` within `tolerance`.
#[must_use]
pub fn hit_rect_corner_within(
    rect: &VisualRectNode,
    wx: f64,
    wy: f64,
    tolerance: f64,
) -> Option<RectCorner> {
    let rx0 = rect.x.min(rect.x + rect.width);
    let rx1 = rect.x.max(rect.x + rect.width);
    let ry0 = rect.y.min(rect.y + rect.height);
    let ry1 = rect.y.max(rect.y + rect.height);
    let corners = [
        (RectCorner::Se, rx1, ry1),
        (RectCorner::Nw, rx0, ry0),
        (RectCorner::Ne, rx1, ry0),
        (RectCorner::Sw, rx0, ry1),
    ];
    let mut best = None;
    let mut best_dist = tolerance;
    for (corner, cx, cy) in corners {
        let d = (wx - cx).hypot(wy - cy);
        if d <= best_dist {
            best_dist = d;
            best = Some(corner);
        }
    }
    best
}

/// Return whichever endpoint (`Head` or `Tail`) of `arrow` is closest to `(wx, wy)` within `tolerance`.
#[must_use]
pub fn hit_arrow_endpoint_within(
    arrow: &ArrowNode,
    wx: f64,
    wy: f64,
    tolerance: f64,
) -> Option<ArrowEndpoint> {
    let d_head = (wx - arrow.x2).hypot(wy - arrow.y2);
    let d_tail = (wx - arrow.x1).hypot(wy - arrow.y1);
    if d_head <= tolerance && d_head <= d_tail {
        Some(ArrowEndpoint::Head)
    } else if d_tail <= tolerance {
        Some(ArrowEndpoint::Tail)
    } else {
        None
    }
}

/// Find the closest arrow within [`HIT_ARROW_DISTANCE`] of world coordinates `(wx, wy)`.
#[must_use]
pub fn hit_arrow(scene: &SceneSnapshot, wx: f64, wy: f64) -> Option<&ArrowNode> {
    hit_arrow_within(scene, wx, wy, HIT_ARROW_DISTANCE)
}

/// Find the closest arrow within `max_dist` world pixels of `(wx, wy)`.
#[must_use]
pub fn hit_arrow_within(
    scene: &SceneSnapshot,
    wx: f64,
    wy: f64,
    max_dist: f64,
) -> Option<&ArrowNode> {
    let mut best: Option<&ArrowNode> = None;
    let mut best_dist = max_dist;
    for arrow in scene.arrows.iter().rev() {
        let d = dist_to_segment(wx, wy, arrow.x1, arrow.y1, arrow.x2, arrow.y2);
        if d <= best_dist {
            best_dist = d;
            best = Some(arrow);
        }
    }
    best
}

/// Find the closest visual rectangle whose perimeter border is within [`HIT_RECT_BORDER_DISTANCE`] of `(wx, wy)`.
#[must_use]
pub fn hit_rect_border(scene: &SceneSnapshot, wx: f64, wy: f64) -> Option<&VisualRectNode> {
    hit_rect_border_within(scene, wx, wy, HIT_RECT_BORDER_DISTANCE)
}

/// Find the closest visual rectangle whose perimeter edges (excluding interior) are within `max_dist` of `(wx, wy)`.
#[must_use]
pub fn hit_rect_border_within(
    scene: &SceneSnapshot,
    wx: f64,
    wy: f64,
    max_dist: f64,
) -> Option<&VisualRectNode> {
    let mut best: Option<&VisualRectNode> = None;
    let mut best_dist = max_dist;
    for rect in scene.rects.iter().rev() {
        let rx0 = rect.x.min(rect.x + rect.width);
        let rx1 = rect.x.max(rect.x + rect.width);
        let ry0 = rect.y.min(rect.y + rect.height);
        let ry1 = rect.y.max(rect.y + rect.height);
        let d_top = dist_to_segment(wx, wy, rx0, ry0, rx1, ry0);
        let d_bottom = dist_to_segment(wx, wy, rx0, ry1, rx1, ry1);
        let d_left = dist_to_segment(wx, wy, rx0, ry0, rx0, ry1);
        let d_right = dist_to_segment(wx, wy, rx1, ry0, rx1, ry1);
        let d = d_top.min(d_bottom).min(d_left).min(d_right);
        if d <= best_dist {
            best_dist = d;
            best = Some(rect);
        }
    }
    best
}

/// Find the closest atom within [`HIT_ATOM_RADIUS`] of world coordinates `(wx, wy)`.
#[must_use]
pub fn hit_atom(scene: &SceneSnapshot, wx: f64, wy: f64) -> Option<&AtomNode> {
    hit_atom_within(scene, wx, wy, HIT_ATOM_RADIUS)
}

/// Find the closest atom within `radius` world pixels of `(wx, wy)`.
#[must_use]
pub fn hit_atom_within(scene: &SceneSnapshot, wx: f64, wy: f64, radius: f64) -> Option<&AtomNode> {
    let mut best: Option<&AtomNode> = None;
    let mut best_dist = radius;
    for atom in &scene.atoms {
        let d = (atom.x - wx).hypot(atom.y - wy);
        if d <= best_dist {
            best_dist = d;
            best = Some(atom);
        }
    }
    best
}

/// Find the closest bond within [`HIT_BOND_DISTANCE`] of world coordinates `(wx, wy)`.
#[must_use]
pub fn hit_bond(scene: &SceneSnapshot, wx: f64, wy: f64) -> Option<&BondEdge> {
    hit_bond_within(scene, wx, wy, HIT_BOND_DISTANCE)
}

/// Find the closest bond within `max_distance` world pixels of `(wx, wy)`.
#[must_use]
pub fn hit_bond_within(
    scene: &SceneSnapshot,
    wx: f64,
    wy: f64,
    max_distance: f64,
) -> Option<&BondEdge> {
    let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();
    let mut best: Option<&BondEdge> = None;
    let mut best_dist = max_distance;
    for bond in &scene.bonds {
        let (Some(a1), Some(a2)) = (by_id.get(&bond.a), by_id.get(&bond.b)) else {
            continue;
        };
        let d = dist_to_segment(wx, wy, a1.x, a1.y, a2.x, a2.y);
        if d <= best_dist {
            best_dist = d;
            best = Some(bond);
        }
    }
    best
}

/// Compute the optimal extension angle (radians) from `atom_id` bisecting the largest
/// open angular gap among incident bonds (matching `src/rust-app.ts`).
#[must_use]
pub fn optimal_extension_angle(scene: &SceneSnapshot, atom_id: AtomId) -> f64 {
    let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();
    let Some(atom) = by_id.get(&atom_id) else {
        return -PI / 6.0;
    };
    let mut angles = Vec::new();
    for bond in &scene.bonds {
        let other = if bond.a == atom_id {
            by_id.get(&bond.b)
        } else if bond.b == atom_id {
            by_id.get(&bond.a)
        } else {
            None
        };
        if let Some(o) = other {
            angles.push((o.y - atom.y).atan2(o.x - atom.x));
        }
    }
    match angles.len() {
        0 => -PI / 6.0,
        1 => angles[0] + 2.0 * PI / 3.0,
        _ => {
            angles.sort_by(f64::total_cmp);
            let mut best_gap = -1.0;
            let mut best_mid = 0.0;
            for i in 0..angles.len() {
                let cur = angles[i];
                let next = if i + 1 < angles.len() {
                    angles[i + 1]
                } else {
                    angles[0] + 2.0 * PI
                };
                let gap = next - cur;
                if gap > best_gap {
                    best_gap = gap;
                    best_mid = cur + gap / 2.0;
                }
            }
            best_mid
        }
    }
}

/// Compute the extension angle (radians) for a triple bond from `atom_id`:
/// - 0 neighbors: `0.0` (horizontal right)
/// - 1 neighbor: exact 180° linear opposite the existing neighbor
/// - >=2 neighbors: bisect the largest open angular gap via [`optimal_extension_angle`]
#[must_use]
pub fn triple_extension_angle(scene: &SceneSnapshot, atom_id: AtomId) -> f64 {
    let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();
    let Some(atom) = by_id.get(&atom_id) else {
        return 0.0;
    };
    let mut neighbor_pos = Vec::new();
    for bond in &scene.bonds {
        let other = if bond.a == atom_id {
            by_id.get(&bond.b)
        } else if bond.b == atom_id {
            by_id.get(&bond.a)
        } else {
            None
        };
        if let Some(o) = other {
            neighbor_pos.push(*o);
        }
    }
    match neighbor_pos.len() {
        0 => 0.0,
        1 => {
            let nb = neighbor_pos[0];
            (atom.y - nb.y).atan2(atom.x - nb.x)
        }
        _ => optimal_extension_angle(scene, atom_id),
    }
}

// ---------- Regular Polygon & Ring Placement ----------

/// Vertices of a regular `sides`-gon centered at `(cx, cy)` with edge length `bond_length`.
#[must_use]
pub fn regular_polygon_blank(cx: f64, cy: f64, sides: usize, bond_length: f64) -> Vec<Point> {
    if sides < 3 {
        return Vec::new();
    }
    let r = bond_length / (2.0 * (PI / sides as f64).sin());
    (0..sides)
        .map(|i| {
            let a = -PI / 2.0 + (i as f64 * 2.0 * PI) / sides as f64;
            Point::new(cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// Return the `(sides - 1)` new vertices for a spiro ring sharing `anchor`, extending
/// outward along `dir_angle` in cyclic order.
#[must_use]
pub fn spiro_polygon_points(
    anchor: Point,
    sides: usize,
    dir_angle: f64,
    bond_length: f64,
) -> Vec<Point> {
    if sides < 3 {
        return Vec::new();
    }
    let r = bond_length / (2.0 * (PI / sides as f64).sin());
    let cx = anchor.x + r * dir_angle.cos();
    let cy = anchor.y + r * dir_angle.sin();
    let start_angle = (anchor.y - cy).atan2(anchor.x - cx);
    (1..sides)
        .map(|i| {
            let a = start_angle + (i as f64 * 2.0 * PI) / sides as f64;
            Point::new(cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// Return the `(sides - 2)` new vertices for a ring fused along edge `(a1, a2)`,
/// placed on the side toward `(cursor_x, cursor_y)`.
#[must_use]
pub fn fused_polygon_points(
    a1: Point,
    a2: Point,
    sides: usize,
    cursor_x: f64,
    cursor_y: f64,
    fallback_bond_length: f64,
) -> Vec<Point> {
    if sides < 3 {
        return Vec::new();
    }
    let dx = a2.x - a1.x;
    let dy = a2.y - a1.y;
    let raw_len = dx.hypot(dy);
    let edge_len = if raw_len > 1e-6 {
        raw_len
    } else {
        fallback_bond_length
    };
    let mid_x = (a1.x + a2.x) / 2.0;
    let mid_y = (a1.y + a2.y) / 2.0;
    let apothem = edge_len / (2.0 * (PI / sides as f64).tan());
    let mut nx = -dy / edge_len;
    let mut ny = dx / edge_len;
    if (cursor_x - mid_x) * nx + (cursor_y - mid_y) * ny < 0.0 {
        nx = -nx;
        ny = -ny;
    }
    let cx = mid_x + nx * apothem;
    let cy = mid_y + ny * apothem;
    let r = (a1.x - cx).hypot(a1.y - cy);
    let ang1 = (a1.y - cy).atan2(a1.x - cx);
    let ang2 = (a2.y - cy).atan2(a2.x - cx);
    let mut diff = ang2 - ang1;
    while diff > PI {
        diff -= 2.0 * PI;
    }
    while diff < -PI {
        diff += 2.0 * PI;
    }
    let step = if diff > 0.0 {
        2.0 * PI / sides as f64
    } else {
        -2.0 * PI / sides as f64
    };
    (1..=sides - 2)
        .map(|i| {
            let a = ang2 + (i as f64) * step;
            Point::new(cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

fn validate_ring_sides(sides: usize) -> Result<(), CoreError> {
    if !(3..=8).contains(&sides) {
        return Err(CoreError::InvalidRange(format!(
            "Ring size must be 3..=8, got {sides}."
        )));
    }
    Ok(())
}

/// Place a standalone ring on blank canvas, returning the newly created atom IDs.
pub fn place_ring_blank(
    scene: &mut SceneSnapshot,
    cx: f64,
    cy: f64,
    sides: usize,
    aromatic: bool,
    bond_length: f64,
) -> Result<Vec<AtomId>, CoreError> {
    validate_ring_sides(sides)?;
    let pts = regular_polygon_blank(cx, cy, sides, bond_length);
    let mol_id = scene.allocate_molecule_id();
    let mut ring_ids = Vec::with_capacity(sides);
    for p in pts {
        let id = scene.allocate_atom_id();
        scene
            .atoms
            .push(AtomNode::carbon(id, p.x, p.y, mol_id.clone()));
        ring_ids.push(id);
    }
    for i in 0..sides {
        let order = if aromatic && i % 2 == 0 {
            BondOrder::Double
        } else {
            BondOrder::Single
        };
        let bid = scene.allocate_bond_id();
        scene.bonds.push(BondEdge::new(
            bid,
            ring_ids[i],
            ring_ids[(i + 1) % sides],
            order,
            BondStereo::None,
            None,
        ));
    }
    Ok(ring_ids)
}

/// Place a spiro ring sharing `anchor_id` (adds `sides - 1` atoms and `sides` bonds).
pub fn place_ring_spiro(
    scene: &mut SceneSnapshot,
    anchor_id: AtomId,
    sides: usize,
    aromatic: bool,
    dir_angle: Option<f64>,
    bond_length: f64,
) -> Result<Vec<AtomId>, CoreError> {
    validate_ring_sides(sides)?;
    let anchor = scene
        .atoms
        .iter()
        .find(|a| a.id == anchor_id)
        .cloned()
        .ok_or_else(|| CoreError::NotFound(format!("Anchor atom {anchor_id} not found.")))?;
    let dir = dir_angle.unwrap_or_else(|| optimal_extension_angle(scene, anchor_id));
    let pts = spiro_polygon_points(anchor.pos(), sides, dir, bond_length);
    let mut ring_ids = Vec::with_capacity(sides);
    let mut created_ids = Vec::with_capacity(sides - 1);
    ring_ids.push(anchor_id);
    for p in pts {
        let id = scene.allocate_atom_id();
        scene
            .atoms
            .push(AtomNode::carbon(id, p.x, p.y, anchor.molecule_id.clone()));
        ring_ids.push(id);
        created_ids.push(id);
    }
    for i in 0..ring_ids.len() {
        let order = if aromatic && i % 2 == 1 {
            BondOrder::Double
        } else {
            BondOrder::Single
        };
        let bid = scene.allocate_bond_id();
        scene.bonds.push(BondEdge::new(
            bid,
            ring_ids[i],
            ring_ids[(i + 1) % ring_ids.len()],
            order,
            BondStereo::None,
            None,
        ));
    }
    Ok(created_ids)
}

fn has_multiple_bond(scene: &SceneSnapshot, atom_id: AtomId) -> bool {
    scene
        .bonds
        .iter()
        .any(|b| (b.a == atom_id || b.b == atom_id) && b.order != BondOrder::Single)
}

const STRETCH_NORMALIZE_TOLERANCE_PX: f64 = 2.0;

fn reachable_excluding(
    adj: &HashMap<AtomId, Vec<AtomId>>,
    start: AtomId,
    exclude: AtomId,
) -> Vec<AtomId> {
    let mut visited = HashSet::from([start]);
    let mut queue = VecDeque::from([start]);
    let mut order = Vec::new();
    while let Some(cur) = queue.pop_front() {
        order.push(cur);
        if let Some(nbs) = adj.get(&cur) {
            for &nb in nbs {
                if nb != exclude && visited.insert(nb) {
                    queue.push_back(nb);
                }
            }
        }
    }
    order
}

fn plan_normalize_edge_by_weight(
    scene: &SceneSnapshot,
    bond_id: BondId,
    target_length: f64,
) -> Vec<(AtomId, Point)> {
    if !target_length.is_finite() || target_length <= 0.0 {
        return Vec::new();
    }
    let Some(bond) = scene.bonds.iter().find(|b| b.id == bond_id) else {
        return Vec::new();
    };
    let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();
    let (Some(&a1), Some(&a2)) = (by_id.get(&bond.a), by_id.get(&bond.b)) else {
        return Vec::new();
    };
    let dx = a2.x - a1.x;
    let dy = a2.y - a1.y;
    let current_len = dx.hypot(dy);
    if !current_len.is_finite()
        || current_len < 1e-6
        || (current_len - target_length).abs() <= STRETCH_NORMALIZE_TOLERANCE_PX
    {
        return Vec::new();
    }

    let mut adj: HashMap<AtomId, Vec<AtomId>> = HashMap::with_capacity(scene.atoms.len());
    for a in &scene.atoms {
        adj.insert(a.id, Vec::new());
    }
    for b in &scene.bonds {
        if b.a != b.b && by_id.contains_key(&b.a) && by_id.contains_key(&b.b) {
            adj.entry(b.a).or_default().push(b.b);
            adj.entry(b.b).or_default().push(b.a);
        }
    }

    let sub_a = reachable_excluding(&adj, bond.a, bond.b);
    let sub_b = reachable_excluding(&adj, bond.b, bond.a);
    let (anchor, move_atom, moving_ids) = if sub_a.len() >= sub_b.len() {
        (a1, a2, sub_b)
    } else {
        (a2, a1, sub_a)
    };

    let to_move_x = move_atom.x - anchor.x;
    let to_move_y = move_atom.y - anchor.y;
    let unit_x = to_move_x / current_len;
    let unit_y = to_move_y / current_len;
    let target_x = anchor.x + unit_x * target_length;
    let target_y = anchor.y + unit_y * target_length;
    let delta_x = target_x - move_atom.x;
    let delta_y = target_y - move_atom.y;

    let mut moved = Vec::with_capacity(moving_ids.len());
    for id in moving_ids {
        if let Some(atom) = by_id.get(&id) {
            moved.push((id, Point::new(atom.x + delta_x, atom.y + delta_y)));
        }
    }
    moved
}

fn apply_moved_atom_positions(scene: &mut SceneSnapshot, moved_atoms: &[(AtomId, Point)]) {
    if moved_atoms.is_empty() {
        return;
    }
    let pos_map: HashMap<AtomId, Point> = moved_atoms.iter().copied().collect();
    for atom in &mut scene.atoms {
        if let Some(pt) = pos_map.get(&atom.id) {
            atom.x = pt.x;
            atom.y = pt.y;
        }
    }
}

/// Normalize a stretched bond (`|len - target_length| > 2px`) by shifting the lighter
/// connected subgraph rigidly along the bond vector toward the heavier anchor atom.
/// Returns the number of atoms translated (`0` if within tolerance or not found).
pub fn normalize_edge_by_weight(
    scene: &mut SceneSnapshot,
    bond_id: BondId,
    target_length: f64,
) -> usize {
    let moved = plan_normalize_edge_by_weight(scene, bond_id, target_length);
    let count = moved.len();
    apply_moved_atom_positions(scene, &moved);
    count
}

fn prepare_normalized_fusion_scene(
    scene: &SceneSnapshot,
    bond_id: BondId,
    target_length: f64,
) -> Option<(SceneSnapshot, Vec<(AtomId, Point)>)> {
    let moved = plan_normalize_edge_by_weight(scene, bond_id, target_length);
    if moved.is_empty() {
        return None;
    }
    let mut norm_scene = scene.clone();
    apply_moved_atom_positions(&mut norm_scene, &moved);
    Some((norm_scene, moved))
}

/// Place a fused ring sharing `bond_id` (adds `sides - 2` atoms and `sides - 1` bonds).
pub fn place_ring_fused(
    scene: &mut SceneSnapshot,
    bond_id: BondId,
    sides: usize,
    aromatic: bool,
    cursor_x: f64,
    cursor_y: f64,
    fallback_bond_length: f64,
) -> Result<Vec<AtomId>, CoreError> {
    validate_ring_sides(sides)?;
    let bond = scene
        .bonds
        .iter()
        .find(|b| b.id == bond_id)
        .cloned()
        .ok_or_else(|| CoreError::NotFound(format!("Anchor bond {bond_id} not found.")))?;
    let (a1_orig, a2_orig) = {
        let a1 = scene
            .atoms
            .iter()
            .find(|a| a.id == bond.a)
            .cloned()
            .ok_or_else(|| CoreError::NotFound(format!("Bond endpoint {} not found.", bond.a)))?;
        let a2 = scene
            .atoms
            .iter()
            .find(|a| a.id == bond.b)
            .cloned()
            .ok_or_else(|| CoreError::NotFound(format!("Bond endpoint {} not found.", bond.b)))?;
        (a1.pos(), a2.pos())
    };

    normalize_edge_by_weight(scene, bond_id, fallback_bond_length);
    let a1 = scene
        .atoms
        .iter()
        .find(|a| a.id == bond.a)
        .cloned()
        .ok_or_else(|| CoreError::NotFound(format!("Bond endpoint {} not found.", bond.a)))?;
    let a2 = scene
        .atoms
        .iter()
        .find(|a| a.id == bond.b)
        .cloned()
        .ok_or_else(|| CoreError::NotFound(format!("Bond endpoint {} not found.", bond.b)))?;

    let (tx, ty) = fused_target_cursor_with_orig(
        scene,
        &bond,
        a1.pos(),
        a2.pos(),
        a1_orig,
        a2_orig,
        cursor_x,
        cursor_y,
        &HitTestPolicy::default(),
    );
    let pts = fused_polygon_points(a1.pos(), a2.pos(), sides, tx, ty, fallback_bond_length);
    let shared_or_adjacent_multiple = bond.order != BondOrder::Single
        || has_multiple_bond(scene, bond.a)
        || has_multiple_bond(scene, bond.b);

    let mut ring_ids = Vec::with_capacity(sides);
    let mut created_ids = Vec::with_capacity(sides - 2);
    ring_ids.push(bond.a);
    ring_ids.push(bond.b);
    for p in pts {
        let id = scene.allocate_atom_id();
        scene
            .atoms
            .push(AtomNode::carbon(id, p.x, p.y, a1.molecule_id.clone()));
        ring_ids.push(id);
        created_ids.push(id);
    }

    for i in 1..ring_ids.len() {
        let is_double = if !aromatic {
            false
        } else if shared_or_adjacent_multiple {
            i % 2 == 0
        } else {
            i % 2 == 1
        };
        let order = if is_double {
            BondOrder::Double
        } else {
            BondOrder::Single
        };
        let bid = scene.allocate_bond_id();
        scene.bonds.push(BondEdge::new(
            bid,
            ring_ids[i],
            ring_ids[(i + 1) % ring_ids.len()],
            order,
            BondStereo::None,
            None,
        ));
    }
    Ok(created_ids)
}

// ---------- Hover & Drag-Grow Planners ----------

/// Proximity vertex-snapping / 1,3-fusion merge threshold factor (`0.3 * bond_length`).
pub const PROXIMITY_MERGE_FACTOR: f64 = 0.3;

/// Pure geometry payload for one of the built-in multi-ring templates.
#[derive(Debug, Clone, Copy)]
pub struct RingTemplateGeometry<'a> {
    pub name: &'a str,
    pub atoms: &'a [(&'a str, f64, f64)],
    pub bonds: &'a [(u16, u16, u8)],
}

/// Active canvas drawing tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DrawingTool {
    Select,
    Lasso,
    Pan,
    Eraser,
    Arrow,
    Text,
    SingleBond,
    DoubleBond,
    TripleBond,
    WedgeBond,
    DashBond,
    RacemicBond,
    DoubleEitherBond,
    Ring { sides: u8, aromatic: bool },
    Element(String),
    Template(String),
}

impl DrawingTool {
    fn bond_spec(&self) -> Option<(BondOrder, BondStereo)> {
        match self {
            Self::SingleBond => Some((BondOrder::Single, BondStereo::None)),
            Self::DoubleBond => Some((BondOrder::Double, BondStereo::None)),
            Self::TripleBond => Some((BondOrder::Triple, BondStereo::None)),
            Self::WedgeBond => Some((BondOrder::Single, BondStereo::Wedge)),
            Self::DashBond => Some((BondOrder::Single, BondStereo::Dash)),
            Self::RacemicBond => Some((BondOrder::Single, BondStereo::Racemic)),
            Self::DoubleEitherBond => Some((BondOrder::Double, BondStereo::DoubleEither)),
            _ => None,
        }
    }
}

/// High-level category of a hover/drag preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HoverKind {
    None,
    Bond,
    Ring,
    Atom,
    Eraser,
    Arrow,
    Text,
}

/// Exact operation that will execute on click/release.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HoverMode {
    None,
    Blank,
    Spiro,
    Fused,
    Extend,
    Bridge,
    Cycle,
    EraseAtom,
    EraseBond,
    SetElement,
    PlaceArrow,
    PlaceText,
}

/// Endpoint reference inside a [`PlannedBond`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlannedEndpoint {
    Existing(AtomId),
    New(usize),
}

/// Bond specification inside a [`HoverPlan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedBond {
    pub a: PlannedEndpoint,
    pub b: PlannedEndpoint,
    pub order: BondOrder,
    pub stereo: BondStereo,
}

/// Deterministic preview plan whose execution produces the exact previewed geometry & topology.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HoverPlan {
    pub kind: HoverKind,
    pub mode: HoverMode,
    pub target_atom_id: Option<AtomId>,
    pub target_bond_id: Option<BondId>,
    pub segments: Vec<[f64; 4]>,
    pub new_atoms: Vec<Point>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub new_atom_elements: Vec<String>,
    pub new_bonds: Vec<PlannedBond>,
    pub set_element: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cycle_preview: Option<(BondOrder, BondStereo, Option<DoubleOrient>)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moved_atoms: Vec<(AtomId, Point)>,
}

impl Default for HoverPlan {
    fn default() -> Self {
        Self::empty()
    }
}

impl HoverPlan {
    #[must_use]
    pub fn empty() -> Self {
        Self {
            kind: HoverKind::None,
            mode: HoverMode::None,
            target_atom_id: None,
            target_bond_id: None,
            segments: Vec::new(),
            new_atoms: Vec::new(),
            new_atom_elements: Vec::new(),
            new_bonds: Vec::new(),
            set_element: None,
            cycle_preview: None,
            moved_atoms: Vec::new(),
        }
    }
}

/// Compute the automatic double-bond secondary-stroke orientation (`0=Left, 1=Right, 2=Center`)
/// for `bond` within `scene`. Picks the inward ring side (`Left` or `Right`) when `bond` lies
/// in a 3..=8-membered cycle, otherwise `Center`.
#[must_use]
pub fn auto_double_bond_orient(scene: &SceneSnapshot, bond: &BondEdge) -> DoubleOrient {
    let Some(a1) = scene.atoms.iter().find(|a| a.id == bond.a) else {
        return DoubleOrient::Center;
    };
    let Some(a2) = scene.atoms.iter().find(|a| a.id == bond.b) else {
        return DoubleOrient::Center;
    };
    if let Some(ring_center) = shortest_cycle_centroid(scene, bond.a, bond.b) {
        let cross = (a2.x - a1.x) * (ring_center.y - a1.y) - (a2.y - a1.y) * (ring_center.x - a1.x);
        if cross >= 0.0 {
            DoubleOrient::Right
        } else {
            DoubleOrient::Left
        }
    } else {
        DoubleOrient::Center
    }
}

/// Compute the next `(order, stereo, double_orient, next_start_orient)` state for a bond-click
/// cycle on `bond` using `tool` and optional cycle-tracking `start_orient`.
#[must_use]
pub fn compute_next_bond_cycle(
    scene: &SceneSnapshot,
    bond: &BondEdge,
    tool: &DrawingTool,
    start_orient: Option<DoubleOrient>,
) -> (
    BondOrder,
    BondStereo,
    Option<DoubleOrient>,
    Option<DoubleOrient>,
) {
    match tool {
        DrawingTool::WedgeBond | DrawingTool::DashBond | DrawingTool::RacemicBond => {
            let (_, target_stereo) = tool
                .bond_spec()
                .unwrap_or((BondOrder::Single, BondStereo::None));
            let next_stereo =
                if matches!(target_stereo, BondStereo::Racemic) && bond.stereo == target_stereo {
                    BondStereo::None
                } else {
                    target_stereo
                };
            (BondOrder::Single, next_stereo, None, None)
        }
        DrawingTool::DoubleEitherBond => (BondOrder::Double, BondStereo::DoubleEither, None, None),
        DrawingTool::TripleBond => (BondOrder::Triple, BondStereo::None, None, None),
        DrawingTool::DoubleBond => {
            if bond.order != BondOrder::Double || bond.stereo == BondStereo::DoubleEither {
                let auto = auto_double_bond_orient(scene, bond);
                (BondOrder::Double, BondStereo::None, Some(auto), None)
            } else {
                let cur = bond
                    .double_orient
                    .unwrap_or_else(|| auto_double_bond_orient(scene, bond));
                let next = match cur {
                    DoubleOrient::Left => DoubleOrient::Right,
                    DoubleOrient::Right => DoubleOrient::Center,
                    DoubleOrient::Center => DoubleOrient::Left,
                };
                (BondOrder::Double, BondStereo::None, Some(next), None)
            }
        }
        _ => match bond.order {
            BondOrder::Single => {
                if matches!(
                    bond.stereo,
                    BondStereo::Wedge | BondStereo::Dash | BondStereo::Racemic
                ) {
                    (BondOrder::Single, BondStereo::None, None, None)
                } else {
                    let auto = auto_double_bond_orient(scene, bond);
                    (BondOrder::Double, BondStereo::None, Some(auto), Some(auto))
                }
            }
            BondOrder::Double => {
                if bond.stereo == BondStereo::DoubleEither {
                    (BondOrder::Triple, BondStereo::None, None, None)
                } else {
                    let cur = bond
                        .double_orient
                        .unwrap_or_else(|| auto_double_bond_orient(scene, bond));
                    let start = start_orient.unwrap_or(cur);
                    let next = match cur {
                        DoubleOrient::Left => DoubleOrient::Right,
                        DoubleOrient::Right => DoubleOrient::Center,
                        DoubleOrient::Center => DoubleOrient::Left,
                    };
                    if next == start {
                        (BondOrder::Triple, BondStereo::None, None, None)
                    } else {
                        (BondOrder::Double, BondStereo::None, Some(next), Some(start))
                    }
                }
            }
            BondOrder::Triple => (BondOrder::Single, BondStereo::None, None, None),
        },
    }
}

struct RingPlanSpec<'a> {
    mode: HoverMode,
    target_atom_id: Option<AtomId>,
    target_bond_id: Option<BondId>,
    new_atoms: Vec<Point>,
    all_ring_points: &'a [Point],
    endpoints: &'a [PlannedEndpoint],
    aromatic: bool,
    fused: bool,
    shared_or_adjacent_multiple: bool,
}

fn existing_bond_order_sum(scene: &SceneSnapshot, aid: AtomId) -> i32 {
    scene
        .bonds
        .iter()
        .filter(|b| b.a == aid || b.b == aid)
        .map(|b| b.order.as_i32())
        .sum()
}

fn planned_order_sum_for(bonds: &[PlannedBond], ep: PlannedEndpoint) -> i32 {
    bonds
        .iter()
        .filter(|b| b.a == ep || b.b == ep)
        .map(|b| b.order.as_i32())
        .sum()
}

fn snap_and_remap_hover_plan_with_policy(
    scene: &SceneSnapshot,
    plan: &mut HoverPlan,
    bond_length: f64,
    hit_policy: &HitTestPolicy,
) {
    if plan.new_atoms.is_empty() || plan.new_bonds.is_empty() {
        return;
    }
    let merger_dist = hit_policy.proximity_merge_factor * bond_length.max(12.0);
    let mut used_existing: HashSet<AtomId> = HashSet::new();
    if let Some(tid) = plan.target_atom_id {
        used_existing.insert(tid);
    }
    for pb in &plan.new_bonds {
        if let PlannedEndpoint::Existing(id) = pb.a {
            used_existing.insert(id);
        }
        if let PlannedEndpoint::Existing(id) = pb.b {
            used_existing.insert(id);
        }
    }

    let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();
    let has_elements = plan.new_atom_elements.len() == plan.new_atoms.len();
    let mut kept_atoms: Vec<Point> = Vec::with_capacity(plan.new_atoms.len());
    let mut kept_elements: Vec<String> = if has_elements {
        Vec::with_capacity(plan.new_atoms.len())
    } else {
        Vec::new()
    };
    let mut remap: Vec<PlannedEndpoint> = Vec::with_capacity(plan.new_atoms.len());
    let mut snapped_any = false;

    for (idx, &pt) in plan.new_atoms.iter().enumerate() {
        let mut best: Option<(AtomId, f64)> = None;
        for atom in &scene.atoms {
            if used_existing.contains(&atom.id) {
                continue;
            }
            let d = (atom.x - pt.x).hypot(atom.y - pt.y);
            if d < merger_dist && best.is_none_or(|(_, bd)| d < bd) {
                best = Some((atom.id, d));
            }
        }
        if let Some((aid, _)) = best {
            used_existing.insert(aid);
            remap.push(PlannedEndpoint::Existing(aid));
            snapped_any = true;
        } else {
            let next_idx = kept_atoms.len();
            kept_atoms.push(pt);
            if has_elements {
                kept_elements.push(plan.new_atom_elements[idx].clone());
            }
            remap.push(PlannedEndpoint::New(next_idx));
        }
    }

    if !snapped_any {
        return;
    }

    let resolve_ep = |ep: PlannedEndpoint| -> PlannedEndpoint {
        match ep {
            PlannedEndpoint::Existing(id) => PlannedEndpoint::Existing(id),
            PlannedEndpoint::New(i) => remap.get(i).copied().unwrap_or(PlannedEndpoint::New(i)),
        }
    };
    let ep_pos = |ep: PlannedEndpoint| -> Option<Point> {
        match ep {
            PlannedEndpoint::Existing(id) => by_id.get(&id).map(|a| a.pos()),
            PlannedEndpoint::New(i) => kept_atoms.get(i).copied(),
        }
    };
    let is_existing_carbon = |ep: PlannedEndpoint| -> Option<AtomId> {
        if let PlannedEndpoint::Existing(id) = ep {
            if by_id.get(&id).is_some_and(|a| a.element == "C") {
                return Some(id);
            }
        }
        None
    };

    let original_had_double = plan
        .new_bonds
        .iter()
        .any(|pb| pb.order == BondOrder::Double);
    let mut kept_bonds: Vec<PlannedBond> = Vec::with_capacity(plan.new_bonds.len());
    let mut kept_segments: Vec<[f64; 4]> = Vec::with_capacity(plan.new_bonds.len());
    let mut any_downgraded = false;

    for pb in &plan.new_bonds {
        let a = resolve_ep(pb.a);
        let b = resolve_ep(pb.b);
        if a == b {
            continue;
        }
        if let (PlannedEndpoint::Existing(id_a), PlannedEndpoint::Existing(id_b)) = (a, b) {
            if has_bond_between(scene, id_a, id_b) {
                continue;
            }
        }
        if kept_bonds
            .iter()
            .any(|kb| (kb.a == a && kb.b == b) || (kb.a == b && kb.b == a))
        {
            continue;
        }
        let mut order = pb.order;
        if order == BondOrder::Double {
            let a_over = is_existing_carbon(a).is_some_and(|eid| {
                existing_bond_order_sum(scene, eid) + planned_order_sum_for(&kept_bonds, a) + 2 > 4
            });
            let b_over = is_existing_carbon(b).is_some_and(|eid| {
                existing_bond_order_sum(scene, eid) + planned_order_sum_for(&kept_bonds, b) + 2 > 4
            });
            if a_over || b_over {
                order = BondOrder::Single;
                any_downgraded = true;
            }
        }
        let (Some(pa), Some(pb_pos)) = (ep_pos(a), ep_pos(b)) else {
            continue;
        };
        kept_segments.push([pa.x, pa.y, pb_pos.x, pb_pos.y]);
        kept_bonds.push(PlannedBond {
            a,
            b,
            order,
            stereo: pb.stereo,
        });
    }

    // Do not erase a 1-bond extension if snapping onto an already-bonded neighbor dropped its sole bond.
    if kept_bonds.is_empty() && plan.mode == HoverMode::Extend && plan.new_bonds.len() == 1 {
        return;
    }

    if any_downgraded && original_had_double && plan.kind == HoverKind::Ring {
        for idx in 0..kept_bonds.len() {
            if kept_bonds[idx].order != BondOrder::Single {
                continue;
            }
            let (PlannedEndpoint::New(u), PlannedEndpoint::New(v)) =
                (kept_bonds[idx].a, kept_bonds[idx].b)
            else {
                continue;
            };
            let u_c = kept_elements.get(u).is_none_or(|e| e == "C");
            let v_c = kept_elements.get(v).is_none_or(|e| e == "C");
            if !u_c || !v_c {
                continue;
            }
            let u_has_mult = kept_bonds.iter().any(|kb| {
                (kb.a == PlannedEndpoint::New(u) || kb.b == PlannedEndpoint::New(u))
                    && kb.order != BondOrder::Single
            });
            let v_has_mult = kept_bonds.iter().any(|kb| {
                (kb.a == PlannedEndpoint::New(v) || kb.b == PlannedEndpoint::New(v))
                    && kb.order != BondOrder::Single
            });
            if !u_has_mult && !v_has_mult {
                kept_bonds[idx].order = BondOrder::Double;
            }
        }
    }

    plan.new_atoms = kept_atoms;
    plan.new_atom_elements = kept_elements;
    plan.new_bonds = kept_bonds;
    plan.segments = kept_segments;
}

fn ring_plan_from_points(spec: RingPlanSpec<'_>) -> HoverPlan {
    let mut segments = Vec::new();
    let mut new_bonds = Vec::new();
    let start_idx = if spec.fused { 1 } else { 0 };
    for i in start_idx..spec.endpoints.len() {
        let j = (i + 1) % spec.endpoints.len();
        let p1 = spec.all_ring_points[i];
        let p2 = spec.all_ring_points[j];
        segments.push([p1.x, p1.y, p2.x, p2.y]);
        let is_double = if !spec.aromatic {
            false
        } else if spec.fused {
            if spec.shared_or_adjacent_multiple {
                i % 2 == 0
            } else {
                i % 2 == 1
            }
        } else if spec.target_atom_id.is_some() {
            i % 2 == 1
        } else {
            i % 2 == 0
        };
        new_bonds.push(PlannedBond {
            a: spec.endpoints[i],
            b: spec.endpoints[j],
            order: if is_double {
                BondOrder::Double
            } else {
                BondOrder::Single
            },
            stereo: BondStereo::None,
        });
    }
    HoverPlan {
        kind: HoverKind::Ring,
        mode: spec.mode,
        target_atom_id: spec.target_atom_id,
        target_bond_id: spec.target_bond_id,
        segments,
        new_atoms: spec.new_atoms,
        new_atom_elements: Vec::new(),
        new_bonds,
        set_element: None,
        cycle_preview: None,
        moved_atoms: Vec::new(),
    }
}

/// Plan the hover preview (and exact click result) at world coordinates `(wx, wy)`.
#[must_use]
pub fn plan_hover(
    scene: &SceneSnapshot,
    tool: &DrawingTool,
    wx: f64,
    wy: f64,
    bond_length: f64,
) -> HoverPlan {
    plan_hover_with_cycle_state(scene, tool, wx, wy, bond_length, None)
}

#[allow(clippy::too_many_arguments)]
fn fused_target_cursor_with_orig(
    scene: &SceneSnapshot,
    bond: &BondEdge,
    a1: Point,
    a2: Point,
    a1_orig: Point,
    a2_orig: Point,
    wx: f64,
    wy: f64,
    hit_policy: &HitTestPolicy,
) -> (f64, f64) {
    let mid_x = 0.5 * (a1.x + a2.x);
    let mid_y = 0.5 * (a1.y + a2.y);
    let (has_pos, has_neg) = edge_ring_side_occupancy(scene, bond.a, bond.b);
    if has_pos ^ has_neg {
        let dx = a2.x - a1.x;
        let dy = a2.y - a1.y;
        let len = dx.hypot(dy).max(1e-6);
        let (nx, ny) = if has_pos {
            (dy / len, -dx / len)
        } else {
            (-dy / len, dx / len)
        };
        return (mid_x + nx * 10.0, mid_y + ny * 10.0);
    }
    if dist_to_segment(wx, wy, a1_orig.x, a1_orig.y, a2_orig.x, a2_orig.y)
        > hit_policy.bond_center_deadzone_px
    {
        return (wx, wy);
    }
    if let Some(ring_cen) = shortest_cycle_centroid(scene, bond.a, bond.b) {
        return (2.0 * mid_x - ring_cen.x, 2.0 * mid_y - ring_cen.y);
    }
    let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();
    let mut sx = 0.0;
    let mut sy = 0.0;
    let mut cnt = 0usize;
    for eb in &scene.bonds {
        if eb.id == bond.id {
            continue;
        }
        if eb.a == bond.a || eb.a == bond.b {
            if let Some(other) = by_id.get(&eb.b) {
                sx += other.x;
                sy += other.y;
                cnt += 1;
            }
        } else if eb.b == bond.a || eb.b == bond.b {
            if let Some(other) = by_id.get(&eb.a) {
                sx += other.x;
                sy += other.y;
                cnt += 1;
            }
        }
    }
    if cnt > 0 {
        (2.0 * mid_x - sx / cnt as f64, 2.0 * mid_y - sy / cnt as f64)
    } else {
        (wx, wy)
    }
}

#[allow(clippy::too_many_arguments)]
fn plan_ring_fused_with_policy(
    scene: &SceneSnapshot,
    bond: &BondEdge,
    a1_orig: Point,
    a2_orig: Point,
    sides_usize: usize,
    aromatic: bool,
    wx: f64,
    wy: f64,
    bond_length: f64,
    hit_policy: &HitTestPolicy,
) -> HoverPlan {
    let norm = prepare_normalized_fusion_scene(scene, bond.id, bond_length);
    let (eff_scene, moved_atoms) = match &norm {
        Some((ns, moved)) => (ns, moved.clone()),
        None => (scene, Vec::new()),
    };
    let by_id: HashMap<AtomId, &AtomNode> = eff_scene.atoms.iter().map(|a| (a.id, a)).collect();
    let (Some(&a1), Some(&a2)) = (by_id.get(&bond.a), by_id.get(&bond.b)) else {
        return HoverPlan::empty();
    };
    let (cx, cy) = fused_target_cursor_with_orig(
        eff_scene,
        bond,
        a1.pos(),
        a2.pos(),
        a1_orig,
        a2_orig,
        wx,
        wy,
        hit_policy,
    );
    let pts = fused_polygon_points(a1.pos(), a2.pos(), sides_usize, cx, cy, bond_length);
    let mut all_pts = Vec::with_capacity(sides_usize);
    all_pts.push(a1.pos());
    all_pts.push(a2.pos());
    all_pts.extend_from_slice(&pts);
    let mut endpoints = Vec::with_capacity(sides_usize);
    endpoints.push(PlannedEndpoint::Existing(a1.id));
    endpoints.push(PlannedEndpoint::Existing(a2.id));
    endpoints.extend((0..pts.len()).map(PlannedEndpoint::New));
    let mult = bond.order != BondOrder::Single
        || has_multiple_bond(eff_scene, bond.a)
        || has_multiple_bond(eff_scene, bond.b);
    let mut plan = ring_plan_from_points(RingPlanSpec {
        mode: HoverMode::Fused,
        target_atom_id: None,
        target_bond_id: Some(bond.id),
        new_atoms: pts,
        all_ring_points: &all_pts,
        endpoints: &endpoints,
        aromatic,
        fused: true,
        shared_or_adjacent_multiple: mult,
    });
    plan.moved_atoms = moved_atoms;
    snap_and_remap_hover_plan_with_policy(eff_scene, &mut plan, bond_length, hit_policy);
    plan
}

/// Plan the hover preview (and exact click result) at world coordinates `(wx, wy)`
/// using optional double-bond cycle start orientation `cycle_start`.
#[must_use]
pub fn plan_hover_with_cycle_state(
    scene: &SceneSnapshot,
    tool: &DrawingTool,
    wx: f64,
    wy: f64,
    bond_length: f64,
    cycle_start: Option<DoubleOrient>,
) -> HoverPlan {
    plan_hover_with_policy(
        scene,
        tool,
        wx,
        wy,
        bond_length,
        cycle_start,
        &HitTestPolicy::default(),
    )
}

/// Plan the hover preview (and exact click result) honoring an injected [`HitTestPolicy`].
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn plan_hover_with_policy(
    scene: &SceneSnapshot,
    tool: &DrawingTool,
    wx: f64,
    wy: f64,
    bond_length: f64,
    cycle_start: Option<DoubleOrient>,
    hit_policy: &HitTestPolicy,
) -> HoverPlan {
    let atom = hit_atom_within(scene, wx, wy, hit_policy.atom_radius_px);
    let bond = if atom.is_some() {
        None
    } else {
        hit_bond_within(scene, wx, wy, hit_policy.bond_distance_px)
    };

    if let DrawingTool::Ring { sides, aromatic } = *tool {
        let sides_usize = usize::from(sides.clamp(3, 8));
        if let Some(a) = atom {
            let dir = optimal_extension_angle(scene, a.id);
            let pts = spiro_polygon_points(a.pos(), sides_usize, dir, bond_length);
            let mut all_pts = Vec::with_capacity(sides_usize);
            all_pts.push(a.pos());
            all_pts.extend_from_slice(&pts);
            let mut endpoints = Vec::with_capacity(sides_usize);
            endpoints.push(PlannedEndpoint::Existing(a.id));
            endpoints.extend((0..pts.len()).map(PlannedEndpoint::New));
            let mut plan = ring_plan_from_points(RingPlanSpec {
                mode: HoverMode::Spiro,
                target_atom_id: Some(a.id),
                target_bond_id: None,
                new_atoms: pts,
                all_ring_points: &all_pts,
                endpoints: &endpoints,
                aromatic,
                fused: false,
                shared_or_adjacent_multiple: false,
            });
            snap_and_remap_hover_plan_with_policy(scene, &mut plan, bond_length, hit_policy);
            return plan;
        }
        if let Some(b) = bond {
            let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();
            if let (Some(&a1), Some(&a2)) = (by_id.get(&b.a), by_id.get(&b.b)) {
                return plan_ring_fused_with_policy(
                    scene,
                    b,
                    a1.pos(),
                    a2.pos(),
                    sides_usize,
                    aromatic,
                    wx,
                    wy,
                    bond_length,
                    hit_policy,
                );
            }
        }
        let pts = regular_polygon_blank(wx, wy, sides_usize, bond_length);
        let endpoints: Vec<PlannedEndpoint> = (0..pts.len()).map(PlannedEndpoint::New).collect();
        return ring_plan_from_points(RingPlanSpec {
            mode: HoverMode::Blank,
            target_atom_id: None,
            target_bond_id: None,
            new_atoms: pts.clone(),
            all_ring_points: &pts,
            endpoints: &endpoints,
            aromatic,
            fused: false,
            shared_or_adjacent_multiple: false,
        });
    }

    if let Some((order, stereo)) = tool.bond_spec() {
        if let Some(a) = atom {
            let ang = if matches!(tool, DrawingTool::TripleBond) {
                triple_extension_angle(scene, a.id)
            } else {
                optimal_extension_angle(scene, a.id)
            };
            let next = Point::new(a.x + bond_length * ang.cos(), a.y + bond_length * ang.sin());
            let mut plan = HoverPlan {
                kind: HoverKind::Bond,
                mode: HoverMode::Extend,
                target_atom_id: Some(a.id),
                segments: vec![[a.x, a.y, next.x, next.y]],
                new_atoms: vec![next],
                new_bonds: vec![PlannedBond {
                    a: PlannedEndpoint::Existing(a.id),
                    b: PlannedEndpoint::New(0),
                    order,
                    stereo,
                }],
                ..HoverPlan::empty()
            };
            snap_and_remap_hover_plan_with_policy(scene, &mut plan, bond_length, hit_policy);
            return plan;
        }
        if let Some(b) = bond {
            let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();
            if let (Some(&a1), Some(&a2)) = (by_id.get(&b.a), by_id.get(&b.b)) {
                let (next_order, next_stereo, next_double_orient, _) =
                    compute_next_bond_cycle(scene, b, tool, cycle_start);
                let is_flip_stereo = matches!(next_stereo, BondStereo::Wedge | BondStereo::Dash);
                if !is_flip_stereo
                    && b.order == next_order
                    && b.stereo == next_stereo
                    && b.double_orient == next_double_orient
                {
                    return HoverPlan {
                        target_bond_id: Some(b.id),
                        ..HoverPlan::empty()
                    };
                }
                return HoverPlan {
                    kind: HoverKind::Bond,
                    mode: HoverMode::Cycle,
                    target_bond_id: Some(b.id),
                    segments: vec![[a1.x, a1.y, a2.x, a2.y]],
                    cycle_preview: Some((next_order, next_stereo, next_double_orient)),
                    ..HoverPlan::empty()
                };
            }
        }
        let ang = -PI / 6.0;
        let p1 = Point::new(wx, wy);
        let p2 = Point::new(wx + bond_length * ang.cos(), wy + bond_length * ang.sin());
        return HoverPlan {
            kind: HoverKind::Bond,
            mode: HoverMode::Blank,
            segments: vec![[p1.x, p1.y, p2.x, p2.y]],
            new_atoms: vec![p1, p2],
            new_bonds: vec![PlannedBond {
                a: PlannedEndpoint::New(0),
                b: PlannedEndpoint::New(1),
                order,
                stereo,
            }],
            ..HoverPlan::empty()
        };
    }

    match tool {
        DrawingTool::Eraser => HoverPlan {
            kind: HoverKind::Eraser,
            mode: if atom.is_some() {
                HoverMode::EraseAtom
            } else if bond.is_some() {
                HoverMode::EraseBond
            } else {
                HoverMode::None
            },
            target_atom_id: atom.map(|a| a.id),
            target_bond_id: bond.map(|b| b.id),
            ..HoverPlan::empty()
        },
        DrawingTool::Element(el) => {
            if let Some(a) = atom {
                HoverPlan {
                    kind: HoverKind::Atom,
                    mode: HoverMode::SetElement,
                    target_atom_id: Some(a.id),
                    set_element: Some(el.clone()),
                    ..HoverPlan::empty()
                }
            } else if bond.is_none() {
                HoverPlan {
                    kind: HoverKind::Atom,
                    mode: HoverMode::Blank,
                    new_atoms: vec![Point::new(wx, wy)],
                    set_element: Some(el.clone()),
                    ..HoverPlan::empty()
                }
            } else {
                HoverPlan {
                    set_element: Some(el.clone()),
                    ..HoverPlan::empty()
                }
            }
        }
        _ => HoverPlan {
            target_atom_id: atom.map(|a| a.id),
            target_bond_id: bond.map(|b| b.id),
            ..HoverPlan::empty()
        },
    }
}

fn normalize_angle(mut angle: f64) -> f64 {
    while angle > PI {
        angle -= TAU;
    }
    while angle < -PI {
        angle += TAU;
    }
    angle
}

#[allow(clippy::too_many_arguments)]
fn chain_start_angle(
    neighbors: &[Point],
    origin: Point,
    axis: f64,
    snapped_axis: f64,
    eff_axis: f64,
    count: usize,
    sticky_branch: Option<&mut Option<f64>>,
    policy: &ChainDragPolicy,
) -> f64 {
    match neighbors.len() {
        0 => {
            if count == 1 {
                snapped_axis
            } else {
                eff_axis - policy.sector_rad
            }
        }
        1 => {
            let branch_hyst = policy.branch_hysteresis_rad;
            let nb = neighbors[0];
            let nb_ang = (nb.y - origin.y).atan2(nb.x - origin.x);
            let opt_plus = nb_ang + 2.0 * PI / 3.0;
            let opt_minus = nb_ang - 2.0 * PI / 3.0;
            let d_plus = normalize_angle(axis - opt_plus).abs();
            let d_minus = normalize_angle(axis - opt_minus).abs();
            let pick_plus = match sticky_branch.as_ref().and_then(|s| **s) {
                Some(prev) if prev > 0.0 => d_minus + branch_hyst >= d_plus,
                Some(_) => d_plus + branch_hyst < d_minus,
                None => d_plus < d_minus,
            };
            if let Some(slot) = sticky_branch {
                *slot = Some(if pick_plus { 1.0 } else { -1.0 });
            }
            if pick_plus {
                opt_plus
            } else {
                opt_minus
            }
        }
        _ => {
            let mut angles: Vec<f64> = neighbors
                .iter()
                .map(|nb| (nb.y - origin.y).atan2(nb.x - origin.x))
                .collect();
            angles.sort_by(f64::total_cmp);
            let mut start = angles[angles.len() - 1];
            let mut size = (angles[0] - start + TAU).rem_euclid(TAU);
            if size == 0.0 {
                size = TAU;
            }
            for pair in angles.windows(2) {
                let gap = pair[1] - pair[0];
                if gap > size {
                    start = pair[0];
                    size = gap;
                }
            }
            let center = start + size * 0.5;
            if size >= PI && normalize_angle(axis - center).abs() < size * 0.5 {
                if count == 1 {
                    if normalize_angle(snapped_axis - center).abs() <= size * 0.5 + 1e-6 {
                        snapped_axis
                    } else {
                        axis
                    }
                } else if normalize_angle(eff_axis - center).abs() <= size * 0.5 + 1e-6 {
                    eff_axis
                } else {
                    center
                }
            } else {
                center
            }
        }
    }
}

/// Sticky bucket state carried across pointer moves during a drag-grow chain gesture
/// to prevent length and orientation jitter near bucket boundaries.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ChainDragSticky {
    pub last_count: Option<usize>,
    /// Last stabilized 30°-bucketed axis (radians) used for multi-bond chains (`count >= 2`).
    pub last_axis: Option<f64>,
    /// Last chosen 1-neighbor initial branch sign (`+1.0` for `+120°`, `-1.0` for `-120°`).
    pub last_branch_sign: Option<f64>,
}

fn chain_crowding_score(
    scene: &SceneSnapshot,
    prior_points: &[Point],
    cand: Point,
    axis: f64,
    origin: Point,
    bond_length: f64,
    policy: &ChainDragPolicy,
) -> f64 {
    let eff_len = bond_length.max(12.0);
    let cutoff = policy.crowding_cutoff_factor * eff_len;
    let search_radius = policy.crowding_search_factor * eff_len;
    let mut crowding = 0.0;
    for p in scene
        .atoms
        .iter()
        .map(AtomNode::pos)
        .chain(prior_points.iter().copied())
    {
        let d = (p.x - cand.x).hypot(p.y - cand.y);
        if d <= search_radius {
            let norm_inv = eff_len / d.max(cutoff);
            crowding += norm_inv * norm_inv;
        }
    }
    let point_angle = (cand.y - origin.y).atan2(cand.x - origin.x);
    let angle_diff = normalize_angle(axis - point_angle).abs();
    crowding + angle_diff * policy.crowding_angle_weight
}

/// Plan a drag-grow zig-zag alkyl chain (1..=24 bonds) from `anchor_atom_id` or blank `(start_x, start_y)`.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn plan_drag_grow_bond(
    scene: &SceneSnapshot,
    tool: &DrawingTool,
    start_x: f64,
    start_y: f64,
    anchor_atom_id: Option<AtomId>,
    wx: f64,
    wy: f64,
    bond_length: f64,
) -> HoverPlan {
    plan_drag_grow_bond_with_options(
        scene,
        tool,
        start_x,
        start_y,
        anchor_atom_id,
        wx,
        wy,
        bond_length,
        false,
        true,
    )
}

/// Plan a drag-grow chain with optional free-form first-shell rotation (`dist <= 1.35 * bond_length`).
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn plan_drag_grow_bond_with_options(
    scene: &SceneSnapshot,
    tool: &DrawingTool,
    start_x: f64,
    start_y: f64,
    anchor_atom_id: Option<AtomId>,
    wx: f64,
    wy: f64,
    bond_length: f64,
    free_first_shell: bool,
    snap_first_shell: bool,
) -> HoverPlan {
    plan_drag_grow_bond_stateful(
        scene,
        tool,
        start_x,
        start_y,
        anchor_atom_id,
        wx,
        wy,
        bond_length,
        free_first_shell,
        snap_first_shell,
        None,
    )
}

/// Plan a drag-grow chain with optional sticky bucket state across pointer moves.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn plan_drag_grow_bond_stateful(
    scene: &SceneSnapshot,
    tool: &DrawingTool,
    start_x: f64,
    start_y: f64,
    anchor_atom_id: Option<AtomId>,
    wx: f64,
    wy: f64,
    bond_length: f64,
    free_first_shell: bool,
    snap_first_shell: bool,
    sticky: Option<&mut ChainDragSticky>,
) -> HoverPlan {
    plan_drag_grow_bond_with_policy(
        scene,
        tool,
        start_x,
        start_y,
        anchor_atom_id,
        wx,
        wy,
        bond_length,
        free_first_shell,
        snap_first_shell,
        sticky,
        &ChainDragPolicy::default(),
        &HitTestPolicy::default(),
    )
}

/// Plan a drag-grow chain with injected [`ChainDragPolicy`] and [`HitTestPolicy`].
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn plan_drag_grow_bond_with_policy(
    scene: &SceneSnapshot,
    tool: &DrawingTool,
    start_x: f64,
    start_y: f64,
    anchor_atom_id: Option<AtomId>,
    wx: f64,
    wy: f64,
    bond_length: f64,
    free_first_shell: bool,
    snap_first_shell: bool,
    mut sticky: Option<&mut ChainDragSticky>,
    policy: &ChainDragPolicy,
    hit_policy: &HitTestPolicy,
) -> HoverPlan {
    let sector = policy.sector_rad.max(1e-4);
    let max_bonds = policy.max_bonds.max(2);

    let (order, stereo) = tool
        .bond_spec()
        .unwrap_or((BondOrder::Single, BondStereo::None));
    let anchor = anchor_atom_id.and_then(|id| scene.atoms.iter().find(|a| a.id == id));
    let origin = anchor.map_or(Point::new(start_x, start_y), AtomNode::pos);
    let dx = wx - origin.x;
    let dy = wy - origin.y;
    let dist = dx.hypot(dy);
    let axis = dy.atan2(dx);
    let snapped_axis = (axis / sector).round() * sector;
    let step_len = bond_length * sector.cos();
    let shell_cutoff = if free_first_shell {
        bond_length * policy.free_first_shell_factor
    } else {
        bond_length * policy.snapped_first_shell_factor
    };
    let hyst = policy.distance_hysteresis_fraction * step_len;
    let raw_count = if dist <= shell_cutoff {
        1usize
    } else {
        ((dist / step_len).round() as usize).clamp(2, max_bonds)
    };
    let count = match sticky.as_ref().and_then(|s| s.last_count) {
        Some(prev) => {
            let lower = match prev {
                1 => 0.0,
                2 => shell_cutoff - hyst,
                k => (k as f64 - 0.5) * step_len - hyst,
            };
            let upper = match prev {
                1 => shell_cutoff + hyst,
                k if k >= max_bonds => f64::INFINITY,
                k => (k as f64 + 0.5) * step_len + hyst,
            };
            if dist >= lower && dist <= upper {
                prev
            } else {
                raw_count
            }
        }
        None => raw_count,
    };

    let eff_axis = if count >= 2 {
        match sticky.as_ref().and_then(|s| s.last_axis) {
            Some(prev_ax)
                if normalize_angle(axis - prev_ax).abs()
                    < (sector * 0.5 + policy.angle_hysteresis_rad) =>
            {
                prev_ax
            }
            _ => snapped_axis,
        }
    } else {
        snapped_axis
    };
    if let Some(st) = sticky.as_deref_mut() {
        st.last_count = Some(count);
        if count >= 2 {
            st.last_axis = Some(eff_axis);
        } else {
            st.last_axis = None;
        }
    }

    let mut new_atoms = Vec::new();
    let mut new_bonds = Vec::new();
    let mut segments = Vec::new();
    let mut px = origin.x;
    let mut py = origin.y;

    let mut prev_ep = if let Some(a) = anchor {
        PlannedEndpoint::Existing(a.id)
    } else {
        new_atoms.push(Point::new(px, py));
        PlannedEndpoint::New(0)
    };

    if let Some(anchor_atom) = anchor {
        let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();
        let neighbors: Vec<Point> = scene
            .bonds
            .iter()
            .filter_map(|b| {
                if b.a == anchor_atom.id {
                    by_id.get(&b.b).map(|a| a.pos())
                } else if b.b == anchor_atom.id {
                    by_id.get(&b.a).map(|a| a.pos())
                } else {
                    None
                }
            })
            .collect();

        let mut cur_angle = if free_first_shell && count == 1 {
            if let Some(st) = sticky.as_deref_mut() {
                st.last_branch_sign = None;
            }
            if snap_first_shell {
                snapped_axis
            } else {
                axis
            }
        } else {
            let sticky_branch = sticky.map(|s| &mut s.last_branch_sign);
            chain_start_angle(
                &neighbors,
                origin,
                axis,
                snapped_axis,
                eff_axis,
                count,
                sticky_branch,
                policy,
            )
        };
        for i in 0..count {
            if i > 0 {
                let base = cur_angle + PI;
                let opt_a = base + 2.0 * PI / 3.0;
                let opt_b = base - 2.0 * PI / 3.0;
                if i == count - 1 {
                    let da = normalize_angle(eff_axis - opt_a).abs();
                    let db = normalize_angle(eff_axis - opt_b).abs();
                    cur_angle = if (da - db).abs() < 1e-4 {
                        let cand_a = Point::new(
                            px + bond_length * opt_a.cos(),
                            py + bond_length * opt_a.sin(),
                        );
                        let cand_b = Point::new(
                            px + bond_length * opt_b.cos(),
                            py + bond_length * opt_b.sin(),
                        );
                        let score_a = chain_crowding_score(
                            scene,
                            &new_atoms,
                            cand_a,
                            eff_axis,
                            origin,
                            bond_length,
                            policy,
                        );
                        let score_b = chain_crowding_score(
                            scene,
                            &new_atoms,
                            cand_b,
                            eff_axis,
                            origin,
                            bond_length,
                            policy,
                        );
                        if score_a <= score_b {
                            opt_a
                        } else {
                            opt_b
                        }
                    } else if da < db {
                        opt_a
                    } else {
                        opt_b
                    };
                } else {
                    let cand_a = Point::new(
                        px + bond_length * opt_a.cos(),
                        py + bond_length * opt_a.sin(),
                    );
                    let cand_b = Point::new(
                        px + bond_length * opt_b.cos(),
                        py + bond_length * opt_b.sin(),
                    );
                    let score_a = chain_crowding_score(
                        scene,
                        &new_atoms,
                        cand_a,
                        eff_axis,
                        origin,
                        bond_length,
                        policy,
                    );
                    let score_b = chain_crowding_score(
                        scene,
                        &new_atoms,
                        cand_b,
                        eff_axis,
                        origin,
                        bond_length,
                        policy,
                    );
                    cur_angle = if score_a <= score_b { opt_a } else { opt_b };
                }
            }
            let nx = px + bond_length * cur_angle.cos();
            let ny = py + bond_length * cur_angle.sin();
            segments.push([px, py, nx, ny]);
            let next_idx = new_atoms.len();
            new_atoms.push(Point::new(nx, ny));
            let next_ep = PlannedEndpoint::New(next_idx);
            new_bonds.push(PlannedBond {
                a: prev_ep,
                b: next_ep,
                order: if i == 0 { order } else { BondOrder::Single },
                stereo: if i == 0 { stereo } else { BondStereo::None },
            });
            prev_ep = next_ep;
            px = nx;
            py = ny;
        }
    } else {
        for i in 0..count {
            let ang = if count == 1 {
                if free_first_shell && !snap_first_shell {
                    axis
                } else {
                    snapped_axis
                }
            } else {
                eff_axis + if i % 2 == 0 { -sector } else { sector }
            };
            let nx = px + bond_length * ang.cos();
            let ny = py + bond_length * ang.sin();
            segments.push([px, py, nx, ny]);
            let next_idx = new_atoms.len();
            new_atoms.push(Point::new(nx, ny));
            let next_ep = PlannedEndpoint::New(next_idx);
            new_bonds.push(PlannedBond {
                a: prev_ep,
                b: next_ep,
                order: if i == 0 { order } else { BondOrder::Single },
                stereo: if i == 0 { stereo } else { BondStereo::None },
            });
            prev_ep = next_ep;
            px = nx;
            py = ny;
        }
    }

    let mut plan = HoverPlan {
        kind: HoverKind::Bond,
        mode: if anchor.is_some() {
            HoverMode::Extend
        } else {
            HoverMode::Blank
        },
        target_atom_id: anchor.map(|a| a.id),
        segments,
        new_atoms,
        new_bonds,
        ..HoverPlan::empty()
    };
    if anchor.is_some() || count > 1 {
        snap_and_remap_hover_plan_with_policy(scene, &mut plan, bond_length, hit_policy);
    }
    plan
}

/// Return `true` if open line segments `(p1, p2)` and `(q1, q2)` properly cross in their interiors.
#[must_use]
pub fn segments_properly_intersect(p1: Point, p2: Point, q1: Point, q2: Point) -> bool {
    const EPS: f64 = 1e-6;
    let orient = |a: Point, b: Point, c: Point| -> f64 {
        (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
    };
    let d1 = orient(q1, q2, p1);
    let d2 = orient(q1, q2, p2);
    let d3 = orient(p1, p2, q1);
    let d4 = orient(p1, p2, q2);
    ((d1 > EPS && d2 < -EPS) || (d1 < -EPS && d2 > EPS))
        && ((d3 > EPS && d4 < -EPS) || (d3 < -EPS && d4 > EPS))
}

fn has_bond_between(scene: &SceneSnapshot, a: AtomId, b: AtomId) -> bool {
    scene
        .bonds
        .iter()
        .any(|bond| (bond.a == a && bond.b == b) || (bond.a == b && bond.b == a))
}

/// Plan a vertex-to-vertex bond bridge between two distinct unbonded existing atoms.
#[must_use]
pub fn plan_bridge_vertex_to_vertex(
    scene: &SceneSnapshot,
    src_atom_id: AtomId,
    dst_atom_id: AtomId,
    tool: &DrawingTool,
) -> Option<HoverPlan> {
    if src_atom_id == dst_atom_id || has_bond_between(scene, src_atom_id, dst_atom_id) {
        return None;
    }
    let src = scene.atoms.iter().find(|a| a.id == src_atom_id)?;
    let dst = scene.atoms.iter().find(|a| a.id == dst_atom_id)?;
    let (order, stereo) = tool
        .bond_spec()
        .unwrap_or((BondOrder::Single, BondStereo::None));
    Some(HoverPlan {
        kind: HoverKind::Bond,
        mode: HoverMode::Bridge,
        target_atom_id: Some(dst_atom_id),
        segments: vec![[src.x, src.y, dst.x, dst.y]],
        new_bonds: vec![PlannedBond {
            a: PlannedEndpoint::Existing(src_atom_id),
            b: PlannedEndpoint::Existing(dst_atom_id),
            order,
            stereo,
        }],
        ..HoverPlan::empty()
    })
}

/// Plan a vertex-to-edge bridge connecting `vertex_id` to both endpoints of `bond_id`
/// (skipping any endpoint pair already bonded; returns `None` if 0 new bonds).
#[must_use]
pub fn plan_bridge_vertex_to_edge(
    scene: &SceneSnapshot,
    vertex_id: AtomId,
    bond_id: BondId,
) -> Option<HoverPlan> {
    let bond = scene.bonds.iter().find(|b| b.id == bond_id)?;
    if vertex_id == bond.a || vertex_id == bond.b || bond.a == bond.b {
        return None;
    }
    let v = scene.atoms.iter().find(|a| a.id == vertex_id)?;
    let ba = scene.atoms.iter().find(|a| a.id == bond.a)?;
    let bb = scene.atoms.iter().find(|a| a.id == bond.b)?;

    let mut segments = Vec::with_capacity(2);
    let mut new_bonds = Vec::with_capacity(2);
    for (ep_id, ep_atom) in [(bond.a, ba), (bond.b, bb)] {
        if !has_bond_between(scene, vertex_id, ep_id) {
            segments.push([v.x, v.y, ep_atom.x, ep_atom.y]);
            new_bonds.push(PlannedBond {
                a: PlannedEndpoint::Existing(vertex_id),
                b: PlannedEndpoint::Existing(ep_id),
                order: BondOrder::Single,
                stereo: BondStereo::None,
            });
        }
    }
    if new_bonds.is_empty() {
        return None;
    }
    Some(HoverPlan {
        kind: HoverKind::Ring,
        mode: HoverMode::Bridge,
        target_bond_id: Some(bond_id),
        segments,
        new_bonds,
        ..HoverPlan::empty()
    })
}

/// Plan an edge-to-edge bridge between `src_bond_id` and `dst_bond_id`:
/// - If they share 1 vertex, closes a 3-ring across the 2 open endpoints.
/// - If all 4 vertices are distinct, chooses the non-crossing endpoint pairing
///   (tie-breaking by shorter total bridge distance) to close a 4-ring.
#[must_use]
pub fn plan_bridge_edge_to_edge(
    scene: &SceneSnapshot,
    src_bond_id: BondId,
    dst_bond_id: BondId,
) -> Option<HoverPlan> {
    if src_bond_id == dst_bond_id {
        return None;
    }
    let src_bond = scene.bonds.iter().find(|b| b.id == src_bond_id)?;
    let dst_bond = scene.bonds.iter().find(|b| b.id == dst_bond_id)?;
    if src_bond.a == src_bond.b || dst_bond.a == dst_bond.b {
        return None;
    }
    let a1 = scene.atoms.iter().find(|a| a.id == src_bond.a)?;
    let b1 = scene.atoms.iter().find(|a| a.id == src_bond.b)?;
    let a2 = scene.atoms.iter().find(|a| a.id == dst_bond.a)?;
    let b2 = scene.atoms.iter().find(|a| a.id == dst_bond.b)?;

    let src_a_shared = src_bond.a == dst_bond.a || src_bond.a == dst_bond.b;
    let src_b_shared = src_bond.b == dst_bond.a || src_bond.b == dst_bond.b;
    if src_a_shared && src_b_shared {
        return None;
    }

    let pairs: Vec<(AtomId, Point, AtomId, Point)> = if src_a_shared || src_b_shared {
        let (u1, p1) = if src_a_shared {
            (src_bond.b, b1.pos())
        } else {
            (src_bond.a, a1.pos())
        };
        let (u2, p2) = if dst_bond.a == src_bond.a || dst_bond.a == src_bond.b {
            (dst_bond.b, b2.pos())
        } else {
            (dst_bond.a, a2.pos())
        };
        vec![(u1, p1, u2, p2)]
    } else {
        let (pa1, pb1, pa2, pb2) = (a1.pos(), b1.pos(), a2.pos(), b2.pos());
        let p1_cross = segments_properly_intersect(pa1, pa2, pb1, pb2);
        let p2_cross = segments_properly_intersect(pa1, pb2, pb1, pa2);
        let p1_dist = (pa2.x - pa1.x).hypot(pa2.y - pa1.y) + (pb2.x - pb1.x).hypot(pb2.y - pb1.y);
        let p2_dist = (pb2.x - pa1.x).hypot(pb2.y - pa1.y) + (pa2.x - pb1.x).hypot(pa2.y - pb1.y);
        if (!p1_cross && p2_cross) || (p1_cross == p2_cross && p1_dist <= p2_dist) {
            vec![
                (src_bond.a, pa1, dst_bond.a, pa2),
                (src_bond.b, pb1, dst_bond.b, pb2),
            ]
        } else {
            vec![
                (src_bond.a, pa1, dst_bond.b, pb2),
                (src_bond.b, pb1, dst_bond.a, pa2),
            ]
        }
    };

    let mut segments = Vec::with_capacity(pairs.len());
    let mut new_bonds = Vec::with_capacity(pairs.len());
    for (u, pu, v, pv) in pairs {
        if u != v && !has_bond_between(scene, u, v) {
            segments.push([pu.x, pu.y, pv.x, pv.y]);
            new_bonds.push(PlannedBond {
                a: PlannedEndpoint::Existing(u),
                b: PlannedEndpoint::Existing(v),
                order: BondOrder::Single,
                stereo: BondStereo::None,
            });
        }
    }
    if new_bonds.is_empty() {
        return None;
    }
    Some(HoverPlan {
        kind: HoverKind::Ring,
        mode: HoverMode::Bridge,
        target_bond_id: Some(dst_bond_id),
        segments,
        new_bonds,
        ..HoverPlan::empty()
    })
}

/// Plan a drag-grow ring rotation / side flip from an anchor atom, anchor bond, or blank center.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn plan_drag_grow_ring(
    scene: &SceneSnapshot,
    sides: u8,
    aromatic: bool,
    start_x: f64,
    start_y: f64,
    anchor_atom_id: Option<AtomId>,
    anchor_bond_id: Option<BondId>,
    wx: f64,
    wy: f64,
    bond_length: f64,
) -> HoverPlan {
    plan_drag_grow_ring_with_snap(
        scene,
        sides,
        aromatic,
        start_x,
        start_y,
        anchor_atom_id,
        anchor_bond_id,
        wx,
        wy,
        bond_length,
        true,
    )
}

/// Plan a drag-grow ring rotation / side flip with explicit angle-snap toggle (`snap = true` snaps to 15°).
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn plan_drag_grow_ring_with_snap(
    scene: &SceneSnapshot,
    sides: u8,
    aromatic: bool,
    start_x: f64,
    start_y: f64,
    anchor_atom_id: Option<AtomId>,
    anchor_bond_id: Option<BondId>,
    wx: f64,
    wy: f64,
    bond_length: f64,
    snap: bool,
) -> HoverPlan {
    plan_drag_grow_ring_with_policy(
        scene,
        sides,
        aromatic,
        start_x,
        start_y,
        anchor_atom_id,
        anchor_bond_id,
        wx,
        wy,
        bond_length,
        snap,
        &HitTestPolicy::default(),
    )
}

/// Plan a drag-grow ring rotation / side flip honoring an injected [`HitTestPolicy`].
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn plan_drag_grow_ring_with_policy(
    scene: &SceneSnapshot,
    sides: u8,
    aromatic: bool,
    start_x: f64,
    start_y: f64,
    anchor_atom_id: Option<AtomId>,
    anchor_bond_id: Option<BondId>,
    wx: f64,
    wy: f64,
    bond_length: f64,
    snap: bool,
    hit_policy: &HitTestPolicy,
) -> HoverPlan {
    let sides_usize = usize::from(sides.clamp(3, 8));
    let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();

    if let Some(aid) = anchor_atom_id {
        if let Some(&anchor) = by_id.get(&aid) {
            let raw_ang = (wy - anchor.y).atan2(wx - anchor.x);
            let dir = if snap {
                (raw_ang / (PI / 12.0)).round() * (PI / 12.0)
            } else {
                raw_ang
            };
            let pts = spiro_polygon_points(anchor.pos(), sides_usize, dir, bond_length);
            let mut all_pts = Vec::with_capacity(sides_usize);
            all_pts.push(anchor.pos());
            all_pts.extend_from_slice(&pts);
            let mut endpoints = Vec::with_capacity(sides_usize);
            endpoints.push(PlannedEndpoint::Existing(anchor.id));
            endpoints.extend((0..pts.len()).map(PlannedEndpoint::New));
            let mut plan = ring_plan_from_points(RingPlanSpec {
                mode: HoverMode::Spiro,
                target_atom_id: Some(anchor.id),
                target_bond_id: None,
                new_atoms: pts,
                all_ring_points: &all_pts,
                endpoints: &endpoints,
                aromatic,
                fused: false,
                shared_or_adjacent_multiple: false,
            });
            snap_and_remap_hover_plan_with_policy(scene, &mut plan, bond_length, hit_policy);
            return plan;
        }
    }

    if let Some(bid) = anchor_bond_id {
        if let Some(bond) = scene.bonds.iter().find(|b| b.id == bid) {
            if let (Some(&a1), Some(&a2)) = (by_id.get(&bond.a), by_id.get(&bond.b)) {
                return plan_ring_fused_with_policy(
                    scene,
                    bond,
                    a1.pos(),
                    a2.pos(),
                    sides_usize,
                    aromatic,
                    wx,
                    wy,
                    bond_length,
                    hit_policy,
                );
            }
        }
    }

    let raw_base = (wy - start_y).atan2(wx - start_x);
    let base_ang = if snap {
        (raw_base / (PI / 6.0)).round() * (PI / 6.0)
    } else {
        raw_base
    };
    let r = bond_length / (2.0 * (PI / sides_usize as f64).sin());
    let pts: Vec<Point> = (0..sides_usize)
        .map(|i| {
            let a = base_ang + (i as f64 * 2.0 * PI) / sides_usize as f64;
            Point::new(start_x + r * a.cos(), start_y + r * a.sin())
        })
        .collect();
    let endpoints: Vec<PlannedEndpoint> = (0..pts.len()).map(PlannedEndpoint::New).collect();
    ring_plan_from_points(RingPlanSpec {
        mode: HoverMode::Blank,
        target_atom_id: None,
        target_bond_id: None,
        new_atoms: pts.clone(),
        all_ring_points: &pts,
        endpoints: &endpoints,
        aromatic,
        fused: false,
        shared_or_adjacent_multiple: false,
    })
}

fn template_degrees_and_centroid(tpl: &RingTemplateGeometry<'_>) -> (Vec<usize>, Point) {
    let n = tpl.atoms.len().max(1);
    let mut deg = vec![0usize; tpl.atoms.len()];
    for &(ia, ib, _) in tpl.bonds {
        if let Some(d) = deg.get_mut(usize::from(ia)) {
            *d += 1;
        }
        if let Some(d) = deg.get_mut(usize::from(ib)) {
            *d += 1;
        }
    }
    let mut sx = 0.0;
    let mut sy = 0.0;
    for &(_, rx, ry) in tpl.atoms {
        sx += rx;
        sy += ry;
    }
    (deg, Point::new(sx / n as f64, sy / n as f64))
}

fn template_spiro_anchor(tpl: &RingTemplateGeometry<'_>) -> (usize, f64) {
    let (deg, center) = template_degrees_and_centroid(tpl);
    let anchor_idx = (0..tpl.atoms.len())
        .max_by(|&i, &j| {
            let ci = i32::from(tpl.atoms[i].0 == "C");
            let cj = i32::from(tpl.atoms[j].0 == "C");
            let di = deg[i];
            let dj = deg[j];
            let ri = (tpl.atoms[i].1 - center.x).hypot(tpl.atoms[i].2 - center.y);
            let rj = (tpl.atoms[j].1 - center.x).hypot(tpl.atoms[j].2 - center.y);
            ci.cmp(&cj)
                .then_with(|| dj.cmp(&di))
                .then_with(|| ri.total_cmp(&rj))
        })
        .unwrap_or(0);
    let ap = Point::new(tpl.atoms[anchor_idx].1, tpl.atoms[anchor_idx].2);
    let mut nb_x = 0.0;
    let mut nb_y = 0.0;
    let mut nb_cnt = 0usize;
    for &(ia, ib, _) in tpl.bonds {
        let (iu, iv) = (usize::from(ia), usize::from(ib));
        if iu == anchor_idx && iv < tpl.atoms.len() {
            nb_x += tpl.atoms[iv].1;
            nb_y += tpl.atoms[iv].2;
            nb_cnt += 1;
        } else if iv == anchor_idx && iu < tpl.atoms.len() {
            nb_x += tpl.atoms[iu].1;
            nb_y += tpl.atoms[iu].2;
            nb_cnt += 1;
        }
    }
    let inward_dir = if nb_cnt > 0 {
        let mx = nb_x / nb_cnt as f64 - ap.x;
        let my = nb_y / nb_cnt as f64 - ap.y;
        if mx.hypot(my) > 1e-6 {
            my.atan2(mx)
        } else {
            (center.y - ap.y).atan2(center.x - ap.x)
        }
    } else {
        (center.y - ap.y).atan2(center.x - ap.x)
    };
    (anchor_idx, inward_dir)
}

fn template_fuse_edge(tpl: &RingTemplateGeometry<'_>) -> Option<(usize, usize, usize)> {
    let (deg, center) = template_degrees_and_centroid(tpl);
    tpl.bonds
        .iter()
        .enumerate()
        .filter(|(_, &(ia, ib, _))| {
            usize::from(ia) < tpl.atoms.len() && usize::from(ib) < tpl.atoms.len()
        })
        .max_by(|(_, &(a1, b1, o1)), (_, &(a2, b2, o2))| {
            let (u1, v1) = (usize::from(a1), usize::from(b1));
            let (u2, v2) = (usize::from(a2), usize::from(b2));
            let cc1 = i32::from(tpl.atoms[u1].0 == "C" && tpl.atoms[v1].0 == "C");
            let cc2 = i32::from(tpl.atoms[u2].0 == "C" && tpl.atoms[v2].0 == "C");
            let periph1 = i32::from(deg[u1] <= 2 && deg[v1] <= 2);
            let periph2 = i32::from(deg[u2] <= 2 && deg[v2] <= 2);
            let s1 = i32::from(o1 == 1);
            let s2 = i32::from(o2 == 1);
            let dsum1 = deg[u1] + deg[v1];
            let dsum2 = deg[u2] + deg[v2];
            let r1 = (0.5 * (tpl.atoms[u1].1 + tpl.atoms[v1].1) - center.x)
                .hypot(0.5 * (tpl.atoms[u1].2 + tpl.atoms[v1].2) - center.y);
            let r2 = (0.5 * (tpl.atoms[u2].1 + tpl.atoms[v2].1) - center.x)
                .hypot(0.5 * (tpl.atoms[u2].2 + tpl.atoms[v2].2) - center.y);
            periph1
                .cmp(&periph2)
                .then_with(|| cc1.cmp(&cc2))
                .then_with(|| s1.cmp(&s2))
                .then_with(|| dsum2.cmp(&dsum1))
                .then_with(|| r1.total_cmp(&r2))
        })
        .map(|(idx, &(ia, ib, _))| (idx, usize::from(ia), usize::from(ib)))
}

fn template_order(raw: u8) -> BondOrder {
    match raw {
        2 => BondOrder::Double,
        3 => BondOrder::Triple,
        _ => BondOrder::Single,
    }
}

fn plan_template_blank_with_angle(
    scene: &SceneSnapshot,
    tpl: &RingTemplateGeometry<'_>,
    cx: f64,
    cy: f64,
    angle: f64,
    bond_length: f64,
    hit_policy: &HitTestPolicy,
) -> HoverPlan {
    if tpl.atoms.is_empty() {
        return HoverPlan::empty();
    }
    let (cos_a, sin_a) = (angle.cos(), angle.sin());
    let mut new_atoms = Vec::with_capacity(tpl.atoms.len());
    let mut new_atom_elements = Vec::with_capacity(tpl.atoms.len());
    for &(el, rx, ry) in tpl.atoms {
        let tx = (rx * cos_a - ry * sin_a) * bond_length;
        let ty = (rx * sin_a + ry * cos_a) * bond_length;
        new_atoms.push(Point::new(cx + tx, cy + ty));
        new_atom_elements.push(el.to_owned());
    }
    let mut segments = Vec::with_capacity(tpl.bonds.len());
    let mut new_bonds = Vec::with_capacity(tpl.bonds.len());
    for &(ia, ib, ord_raw) in tpl.bonds {
        let (u, v) = (usize::from(ia), usize::from(ib));
        if u >= new_atoms.len() || v >= new_atoms.len() || u == v {
            continue;
        }
        segments.push([
            new_atoms[u].x,
            new_atoms[u].y,
            new_atoms[v].x,
            new_atoms[v].y,
        ]);
        new_bonds.push(PlannedBond {
            a: PlannedEndpoint::New(u),
            b: PlannedEndpoint::New(v),
            order: template_order(ord_raw),
            stereo: BondStereo::None,
        });
    }
    let mut plan = HoverPlan {
        kind: HoverKind::Ring,
        mode: HoverMode::Blank,
        segments,
        new_atoms,
        new_atom_elements,
        new_bonds,
        ..HoverPlan::empty()
    };
    snap_and_remap_hover_plan_with_policy(scene, &mut plan, bond_length, hit_policy);
    plan
}

fn plan_template_spiro(
    scene: &SceneSnapshot,
    tpl: &RingTemplateGeometry<'_>,
    anchor: &AtomNode,
    target_dir: f64,
    bond_length: f64,
    hit_policy: &HitTestPolicy,
) -> HoverPlan {
    if tpl.atoms.is_empty() {
        return HoverPlan::empty();
    }
    let (anchor_idx, inward_dir) = template_spiro_anchor(tpl);
    let rot = target_dir - inward_dir;
    let (cos_r, sin_r) = (rot.cos(), rot.sin());
    let ap = Point::new(tpl.atoms[anchor_idx].1, tpl.atoms[anchor_idx].2);

    let mut all_pts = Vec::with_capacity(tpl.atoms.len());
    let mut endpoints = Vec::with_capacity(tpl.atoms.len());
    let mut new_atoms = Vec::with_capacity(tpl.atoms.len().saturating_sub(1));
    let mut new_atom_elements = Vec::with_capacity(tpl.atoms.len().saturating_sub(1));
    for (idx, &(el, rx, ry)) in tpl.atoms.iter().enumerate() {
        if idx == anchor_idx {
            all_pts.push(anchor.pos());
            endpoints.push(PlannedEndpoint::Existing(anchor.id));
        } else {
            let dx = (rx - ap.x) * bond_length;
            let dy = (ry - ap.y) * bond_length;
            let pt = Point::new(
                anchor.x + dx * cos_r - dy * sin_r,
                anchor.y + dx * sin_r + dy * cos_r,
            );
            all_pts.push(pt);
            endpoints.push(PlannedEndpoint::New(new_atoms.len()));
            new_atoms.push(pt);
            new_atom_elements.push(el.to_owned());
        }
    }

    let mut segments = Vec::with_capacity(tpl.bonds.len());
    let mut new_bonds = Vec::with_capacity(tpl.bonds.len());
    for &(ia, ib, ord_raw) in tpl.bonds {
        let (u, v) = (usize::from(ia), usize::from(ib));
        if u >= all_pts.len() || v >= all_pts.len() || u == v {
            continue;
        }
        segments.push([all_pts[u].x, all_pts[u].y, all_pts[v].x, all_pts[v].y]);
        new_bonds.push(PlannedBond {
            a: endpoints[u],
            b: endpoints[v],
            order: template_order(ord_raw),
            stereo: BondStereo::None,
        });
    }
    let mut plan = HoverPlan {
        kind: HoverKind::Ring,
        mode: HoverMode::Spiro,
        target_atom_id: Some(anchor.id),
        segments,
        new_atoms,
        new_atom_elements,
        new_bonds,
        ..HoverPlan::empty()
    };
    snap_and_remap_hover_plan_with_policy(scene, &mut plan, bond_length, hit_policy);
    plan
}

#[allow(clippy::too_many_arguments)]
fn plan_template_fused(
    scene: &SceneSnapshot,
    tpl: &RingTemplateGeometry<'_>,
    bond: &BondEdge,
    a1: &AtomNode,
    a2: &AtomNode,
    cursor: Point,
    bond_length: f64,
    hit_policy: &HitTestPolicy,
) -> HoverPlan {
    let Some((shared_bond_idx, u_idx, v_idx)) = template_fuse_edge(tpl) else {
        return plan_template_blank_with_angle(
            scene,
            tpl,
            cursor.x,
            cursor.y,
            0.0,
            bond_length,
            hit_policy,
        );
    };
    let a1_orig = a1.pos();
    let a2_orig = a2.pos();
    let norm = prepare_normalized_fusion_scene(scene, bond.id, bond_length);
    let (eff_scene, moved_atoms) = match &norm {
        Some((ns, moved)) => (ns, moved.clone()),
        None => (scene, Vec::new()),
    };
    let eff_by_id: HashMap<AtomId, &AtomNode> = eff_scene.atoms.iter().map(|a| (a.id, a)).collect();
    let (Some(&a1), Some(&a2)) = (eff_by_id.get(&bond.a), eff_by_id.get(&bond.b)) else {
        return HoverPlan::empty();
    };

    let pu = Point::new(tpl.atoms[u_idx].1, tpl.atoms[u_idx].2);
    let pv = Point::new(tpl.atoms[v_idx].1, tpl.atoms[v_idx].2);
    let tpl_vec = Point::new(pv.x - pu.x, pv.y - pu.y);
    let tpl_len = tpl_vec.x.hypot(tpl_vec.y).max(1e-6);
    let edge_vec = Point::new(a2.x - a1.x, a2.y - a1.y);
    let edge_len = edge_vec.x.hypot(edge_vec.y).max(1e-6);
    let scale = edge_len / tpl_len;
    let (_, tpl_centroid) = template_degrees_and_centroid(tpl);

    let transform = |swap: bool| -> (Vec<Point>, Point) {
        let (src_a, src_b, dst_a, dst_b) = if swap {
            (pv, pu, a1.pos(), a2.pos())
        } else {
            (pu, pv, a1.pos(), a2.pos())
        };
        let sa = (src_b.y - src_a.y).atan2(src_b.x - src_a.x);
        let da = (dst_b.y - dst_a.y).atan2(dst_b.x - dst_a.x);
        let rot = da - sa;
        let (cr, sr) = (rot.cos(), rot.sin());
        let map_pt = |rx: f64, ry: f64| -> Point {
            let dx = (rx - src_a.x) * scale;
            let dy = (ry - src_a.y) * scale;
            Point::new(dst_a.x + dx * cr - dy * sr, dst_a.y + dx * sr + dy * cr)
        };
        let pts = tpl
            .atoms
            .iter()
            .map(|&(_, rx, ry)| map_pt(rx, ry))
            .collect();
        let cen = map_pt(tpl_centroid.x, tpl_centroid.y);
        (pts, cen)
    };

    let (pts_a, cen_a) = transform(false);
    let (pts_b, cen_b) = transform(true);
    let mid = Point::new(0.5 * (a1.x + a2.x), 0.5 * (a1.y + a2.y));
    let (tx, ty) = fused_target_cursor_with_orig(
        eff_scene,
        bond,
        a1.pos(),
        a2.pos(),
        a1_orig,
        a2_orig,
        cursor.x,
        cursor.y,
        hit_policy,
    );
    let dot_a = (cen_a.x - mid.x) * (tx - mid.x) + (cen_a.y - mid.y) * (ty - mid.y);
    let dot_b = (cen_b.x - mid.x) * (tx - mid.x) + (cen_b.y - mid.y) * (ty - mid.y);
    let choose_swap = dot_b > dot_a;

    let (all_pts, map_a1_idx, map_a2_idx) = if choose_swap {
        (pts_b, v_idx, u_idx)
    } else {
        (pts_a, u_idx, v_idx)
    };

    let mut endpoints = Vec::with_capacity(tpl.atoms.len());
    let mut new_atoms = Vec::with_capacity(tpl.atoms.len().saturating_sub(2));
    let mut new_atom_elements = Vec::with_capacity(tpl.atoms.len().saturating_sub(2));
    for (idx, &(el, _, _)) in tpl.atoms.iter().enumerate() {
        if idx == map_a1_idx {
            endpoints.push(PlannedEndpoint::Existing(a1.id));
        } else if idx == map_a2_idx {
            endpoints.push(PlannedEndpoint::Existing(a2.id));
        } else {
            endpoints.push(PlannedEndpoint::New(new_atoms.len()));
            new_atoms.push(all_pts[idx]);
            new_atom_elements.push(el.to_owned());
        }
    }

    let a1_mult = has_multiple_bond(eff_scene, a1.id);
    let a2_mult = has_multiple_bond(eff_scene, a2.id);
    let mut segments = Vec::with_capacity(tpl.bonds.len().saturating_sub(1));
    let mut new_bonds = Vec::with_capacity(tpl.bonds.len().saturating_sub(1));
    for (b_idx, &(ia, ib, ord_raw)) in tpl.bonds.iter().enumerate() {
        if b_idx == shared_bond_idx {
            continue;
        }
        let (u, v) = (usize::from(ia), usize::from(ib));
        if u >= all_pts.len() || v >= all_pts.len() || u == v {
            continue;
        }
        let ep_u = endpoints[u];
        let ep_v = endpoints[v];
        let mut order = template_order(ord_raw);
        if order == BondOrder::Double
            && ((a1_mult
                && (ep_u == PlannedEndpoint::Existing(a1.id)
                    || ep_v == PlannedEndpoint::Existing(a1.id)))
                || (a2_mult
                    && (ep_u == PlannedEndpoint::Existing(a2.id)
                        || ep_v == PlannedEndpoint::Existing(a2.id))))
        {
            order = BondOrder::Single;
        }
        segments.push([all_pts[u].x, all_pts[u].y, all_pts[v].x, all_pts[v].y]);
        new_bonds.push(PlannedBond {
            a: ep_u,
            b: ep_v,
            order,
            stereo: BondStereo::None,
        });
    }

    let mut plan = HoverPlan {
        kind: HoverKind::Ring,
        mode: HoverMode::Fused,
        target_bond_id: Some(bond.id),
        segments,
        new_atoms,
        new_atom_elements,
        new_bonds,
        moved_atoms,
        ..HoverPlan::empty()
    };
    snap_and_remap_hover_plan_with_policy(eff_scene, &mut plan, bond_length, hit_policy);
    plan
}

/// Plan the hover preview (Blank / Spiro / Fused) for a ring template at `(wx, wy)`.
#[must_use]
pub fn plan_template_hover(
    scene: &SceneSnapshot,
    tpl: &RingTemplateGeometry<'_>,
    wx: f64,
    wy: f64,
    bond_length: f64,
) -> HoverPlan {
    plan_template_hover_with_policy(scene, tpl, wx, wy, bond_length, &HitTestPolicy::default())
}

/// Plan the hover preview (Blank / Spiro / Fused) for a ring template honoring [`HitTestPolicy`].
#[must_use]
pub fn plan_template_hover_with_policy(
    scene: &SceneSnapshot,
    tpl: &RingTemplateGeometry<'_>,
    wx: f64,
    wy: f64,
    bond_length: f64,
    hit_policy: &HitTestPolicy,
) -> HoverPlan {
    if let Some(a) = hit_atom_within(scene, wx, wy, hit_policy.atom_radius_px) {
        let dir = optimal_extension_angle(scene, a.id);
        return plan_template_spiro(scene, tpl, a, dir, bond_length, hit_policy);
    }
    if let Some(b) = hit_bond_within(scene, wx, wy, hit_policy.bond_distance_px) {
        let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();
        if let (Some(&a1), Some(&a2)) = (by_id.get(&b.a), by_id.get(&b.b)) {
            return plan_template_fused(
                scene,
                tpl,
                b,
                a1,
                a2,
                Point::new(wx, wy),
                bond_length,
                hit_policy,
            );
        }
    }
    plan_template_blank_with_angle(scene, tpl, wx, wy, 0.0, bond_length, hit_policy)
}

/// Plan drag-grow rotation / side flip for a ring template from an anchor atom, bond, or blank center.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn plan_template_drag_grow(
    scene: &SceneSnapshot,
    tpl: &RingTemplateGeometry<'_>,
    start_x: f64,
    start_y: f64,
    anchor_atom_id: Option<AtomId>,
    anchor_bond_id: Option<BondId>,
    wx: f64,
    wy: f64,
    bond_length: f64,
    snap: bool,
) -> HoverPlan {
    plan_template_drag_grow_with_policy(
        scene,
        tpl,
        start_x,
        start_y,
        anchor_atom_id,
        anchor_bond_id,
        wx,
        wy,
        bond_length,
        snap,
        &HitTestPolicy::default(),
    )
}

/// Plan drag-grow rotation / side flip for a ring template honoring [`HitTestPolicy`].
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn plan_template_drag_grow_with_policy(
    scene: &SceneSnapshot,
    tpl: &RingTemplateGeometry<'_>,
    start_x: f64,
    start_y: f64,
    anchor_atom_id: Option<AtomId>,
    anchor_bond_id: Option<BondId>,
    wx: f64,
    wy: f64,
    bond_length: f64,
    snap: bool,
    hit_policy: &HitTestPolicy,
) -> HoverPlan {
    let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();
    if let Some(aid) = anchor_atom_id {
        if let Some(&anchor) = by_id.get(&aid) {
            let raw_ang = (wy - anchor.y).atan2(wx - anchor.x);
            let dir = if snap {
                (raw_ang / (PI / 12.0)).round() * (PI / 12.0)
            } else {
                raw_ang
            };
            return plan_template_spiro(scene, tpl, anchor, dir, bond_length, hit_policy);
        }
    }
    if let Some(bid) = anchor_bond_id {
        if let Some(bond) = scene.bonds.iter().find(|b| b.id == bid) {
            if let (Some(&a1), Some(&a2)) = (by_id.get(&bond.a), by_id.get(&bond.b)) {
                return plan_template_fused(
                    scene,
                    tpl,
                    bond,
                    a1,
                    a2,
                    Point::new(wx, wy),
                    bond_length,
                    hit_policy,
                );
            }
        }
    }
    let raw_ang = (wy - start_y).atan2(wx - start_x);
    let ang = if snap {
        (raw_ang / (PI / 12.0)).round() * (PI / 12.0)
    } else {
        raw_ang
    };
    plan_template_blank_with_angle(scene, tpl, start_x, start_y, ang, bond_length, hit_policy)
}

/// Apply a [`HoverPlan`] to `scene` as one atomic transformation and reconcile
/// larger-fragment ownership. Returns newly created atom IDs (if any).
pub fn apply_hover_plan(
    scene: &mut SceneSnapshot,
    plan: &HoverPlan,
    tool: &DrawingTool,
) -> Result<Vec<AtomId>, CoreError> {
    let (created, _) = apply_hover_plan_with_cycle(scene, plan, tool, None)?;
    Ok(created)
}

/// Apply a [`HoverPlan`] to `scene` using optional cycle-tracking `cycle_start`,
/// returning `(created_atom_ids, next_cycle_start_orient)`.
pub fn apply_hover_plan_with_cycle(
    scene: &mut SceneSnapshot,
    plan: &HoverPlan,
    tool: &DrawingTool,
    cycle_start: Option<DoubleOrient>,
) -> Result<(Vec<AtomId>, Option<DoubleOrient>), CoreError> {
    match plan.mode {
        HoverMode::None | HoverMode::PlaceArrow | HoverMode::PlaceText => Ok((Vec::new(), None)),
        HoverMode::EraseAtom => {
            if let Some(aid) = plan.target_atom_id {
                delete_atoms(scene, &[aid]);
            }
            Ok((Vec::new(), None))
        }
        HoverMode::EraseBond => {
            if let Some(bid) = plan.target_bond_id {
                let _ = delete_bond(scene, bid);
            }
            Ok((Vec::new(), None))
        }
        HoverMode::SetElement => {
            if let (Some(aid), Some(el)) = (plan.target_atom_id, &plan.set_element) {
                if let Some(atom) = scene.atoms.iter_mut().find(|a| a.id == aid) {
                    atom.element = el.clone();
                    atom.label = None;
                }
            }
            Ok((Vec::new(), None))
        }
        HoverMode::Cycle => {
            let Some(bid) = plan.target_bond_id else {
                return Ok((Vec::new(), None));
            };
            let Some(bond_snapshot) = scene.bonds.iter().find(|b| b.id == bid).cloned() else {
                return Ok((Vec::new(), None));
            };
            let (next_order, next_stereo, next_double_orient, next_start_orient) =
                compute_next_bond_cycle(scene, &bond_snapshot, tool, cycle_start);
            let mut flip_endpoints = false;
            if matches!(next_stereo, BondStereo::Wedge | BondStereo::Dash) {
                if bond_snapshot.order == next_order && bond_snapshot.stereo == next_stereo {
                    flip_endpoints = true;
                } else {
                    let deg_a = scene
                        .bonds
                        .iter()
                        .filter(|b| b.a == bond_snapshot.a || b.b == bond_snapshot.a)
                        .count();
                    let deg_b = scene
                        .bonds
                        .iter()
                        .filter(|b| b.a == bond_snapshot.b || b.b == bond_snapshot.b)
                        .count();
                    if deg_b > deg_a {
                        flip_endpoints = true;
                    }
                }
            }
            if let Some(b) = scene.bonds.iter_mut().find(|b| b.id == bid) {
                b.order = next_order;
                b.stereo = next_stereo;
                b.double_orient = next_double_orient;
                if flip_endpoints {
                    std::mem::swap(&mut b.a, &mut b.b);
                }
            }
            Ok((Vec::new(), next_start_orient))
        }
        HoverMode::Blank
        | HoverMode::Spiro
        | HoverMode::Fused
        | HoverMode::Extend
        | HoverMode::Bridge => {
            if !plan.moved_atoms.is_empty() {
                for &(_, pt) in &plan.moved_atoms {
                    if !pt.is_finite() {
                        return Err(CoreError::InvalidInput(
                            "Planned moved atom coordinate is not finite.".to_owned(),
                        ));
                    }
                }
                apply_moved_atom_positions(scene, &plan.moved_atoms);
            }
            let anchor_mol = plan
                .target_atom_id
                .and_then(|aid| scene.atoms.iter().find(|a| a.id == aid))
                .or_else(|| {
                    plan.target_bond_id
                        .and_then(|bid| scene.bonds.iter().find(|b| b.id == bid))
                        .and_then(|b| scene.atoms.iter().find(|a| a.id == b.a))
                })
                .map(|a| a.molecule_id.clone());

            let mol_id = anchor_mol.unwrap_or_else(|| scene.allocate_molecule_id());
            let placed_element = if plan.mode == HoverMode::Blank && plan.kind == HoverKind::Atom {
                plan.set_element.as_deref()
            } else {
                None
            };
            let mut new_ids = Vec::with_capacity(plan.new_atoms.len());
            for (idx, pt) in plan.new_atoms.iter().enumerate() {
                if !pt.is_finite() {
                    return Err(CoreError::InvalidInput(
                        "Planned atom coordinate is not finite.".to_owned(),
                    ));
                }
                let id = scene.allocate_atom_id();
                let mut atom = AtomNode::carbon(id, pt.x, pt.y, mol_id.clone());
                let el_override = plan
                    .new_atom_elements
                    .get(idx)
                    .map(String::as_str)
                    .filter(|s| !s.is_empty())
                    .or(placed_element);
                if let Some(el) = el_override {
                    if el != "C" {
                        atom.element = el.to_owned();
                    }
                }
                scene.atoms.push(atom);
                new_ids.push(id);
            }

            for pb in &plan.new_bonds {
                let resolve = |ep: PlannedEndpoint| -> Result<AtomId, CoreError> {
                    match ep {
                        PlannedEndpoint::Existing(id) => Ok(id),
                        PlannedEndpoint::New(idx) => new_ids.get(idx).copied().ok_or_else(|| {
                            CoreError::InvalidRange(format!(
                                "Planned atom index {idx} out of bounds."
                            ))
                        }),
                    }
                };
                let a = resolve(pb.a)?;
                let b = resolve(pb.b)?;
                if a == b || has_bond_between(scene, a, b) {
                    continue;
                }
                let bid = scene.allocate_bond_id();
                scene
                    .bonds
                    .push(BondEdge::new(bid, a, b, pb.order, pb.stereo, None));
            }

            reconcile_fragment_ownership(scene);
            Ok((new_ids, None))
        }
    }
}

// ---------- Selection, Transforms & Deletions ----------

/// Axis for geometric reflection of selected atoms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FlipAxis {
    Horizontal,
    Vertical,
}

/// Return IDs of all atoms inside the axis-aligned box `[x1, y1]..[x2, y2]` (inclusive).
#[must_use]
pub fn box_select(scene: &SceneSnapshot, x1: f64, y1: f64, x2: f64, y2: f64) -> Vec<AtomId> {
    let min_x = x1.min(x2);
    let max_x = x1.max(x2);
    let min_y = y1.min(y2);
    let max_y = y1.max(y2);
    scene
        .atoms
        .iter()
        .filter(|a| a.x >= min_x && a.x <= max_x && a.y >= min_y && a.y <= max_y)
        .map(|a| a.id)
        .collect()
}

/// Return IDs of all atoms inside `polygon` using the half-open ray-casting rule
/// matching `engine/src/interactions.rs`.
#[must_use]
pub fn lasso_select(scene: &SceneSnapshot, polygon: &[Point]) -> Vec<AtomId> {
    if polygon.len() < 3 {
        return Vec::new();
    }
    scene
        .atoms
        .iter()
        .filter(|a| {
            let mut prev = polygon[polygon.len() - 1];
            let mut inside = false;
            for &next in polygon {
                if (next.y > a.y) != (prev.y > a.y)
                    && (a.x < (prev.x - next.x) * (a.y - next.y) / (prev.y - next.y) + next.x)
                {
                    inside = !inside;
                }
                prev = next;
            }
            inside
        })
        .map(|a| a.id)
        .collect()
}

fn selection_centroid(scene: &SceneSnapshot, id_set: &HashSet<AtomId>) -> Option<Point> {
    let mut sx = 0.0;
    let mut sy = 0.0;
    let mut count = 0usize;
    for a in &scene.atoms {
        if id_set.contains(&a.id) {
            sx += a.x;
            sy += a.y;
            count += 1;
        }
    }
    (count > 0).then(|| Point::new(sx / count as f64, sy / count as f64))
}

/// Context-aware transform target and pivot resolved from the molecular graph.
#[derive(Debug, Clone, PartialEq)]
pub struct TransformPlan {
    pub moving_atoms: Vec<AtomId>,
    pub pivot: Point,
    pub anchor_atoms: Vec<AtomId>,
    pub pinned_ring_atoms: Vec<AtomId>,
    pub is_pendant: bool,
    pub bond_angle: Option<f64>,
}

fn is_ring_edge(adj: &HashMap<AtomId, Vec<AtomId>>, u: AtomId, v: AtomId) -> bool {
    let mut visited = HashSet::from([u]);
    let mut queue = VecDeque::from([u]);
    while let Some(cur) = queue.pop_front() {
        for &next in adj.get(&cur).map(Vec::as_slice).unwrap_or(&[]) {
            if (cur == u && next == v) || (cur == v && next == u) {
                continue;
            }
            if next == v {
                return true;
            }
            if visited.insert(next) {
                queue.push_back(next);
            }
        }
    }
    false
}

fn attachment_bond_angle(
    by_id: &HashMap<AtomId, &AtomNode>,
    adj: &HashMap<AtomId, Vec<AtomId>>,
    anchor_id: AtomId,
    anchor_pos: Point,
    moving_set: &HashSet<AtomId>,
) -> Option<f64> {
    let mut sx = 0.0;
    let mut sy = 0.0;
    let mut cnt = 0usize;
    if let Some(nbs) = adj.get(&anchor_id) {
        for &nb in nbs {
            if moving_set.contains(&nb) {
                if let Some(a) = by_id.get(&nb) {
                    sx += a.x;
                    sy += a.y;
                    cnt += 1;
                }
            }
        }
    }
    if cnt == 0 {
        return None;
    }
    let dx = sx / cnt as f64 - anchor_pos.x;
    let dy = sy / cnt as f64 - anchor_pos.y;
    (dx.hypot(dy) > 1e-6).then(|| dy.atan2(dx))
}

/// Resolve per-component / per-chain transform plans for `atom_ids`.
///
/// - When `custom_pivot` is finite, all valid selected atoms move together around `custom_pivot`.
/// - When `custom_pivot` is `None`:
///   - Selected ring atoms bonded to unselected ring neighbors are pinned so ring geometry never distorts.
///   - Each remaining connected component over `unpinned` gets its own [`TransformPlan`]:
///     - `0` external anchors: whole molecule rotates/flips around its own centroid (requires `>= 2` atoms).
///     - `1` external anchor: pendant substituent pivots around that anchor and records `bond_angle`
///       for bond-aligned / perpendicular flips.
///     - `2` external anchors: fused ring lobe pivots around the anchor midpoint and flips across the
///       bridgehead line.
#[must_use]
pub fn resolve_transform_plans(
    scene: &SceneSnapshot,
    atom_ids: &[AtomId],
    custom_pivot: Option<Point>,
) -> Vec<TransformPlan> {
    let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();
    let mut selected_set = HashSet::with_capacity(atom_ids.len());
    let mut selected = Vec::with_capacity(atom_ids.len());
    for &id in atom_ids {
        if by_id.contains_key(&id) && selected_set.insert(id) {
            selected.push(id);
        }
    }
    if selected.is_empty() {
        return Vec::new();
    }

    if let Some(p) = custom_pivot.filter(|pt| pt.is_finite()) {
        return vec![TransformPlan {
            moving_atoms: selected,
            pivot: p,
            anchor_atoms: Vec::new(),
            pinned_ring_atoms: Vec::new(),
            is_pendant: false,
            bond_angle: None,
        }];
    }

    let mut adj: HashMap<AtomId, Vec<AtomId>> = HashMap::with_capacity(scene.atoms.len());
    for a in &scene.atoms {
        adj.insert(a.id, Vec::new());
    }
    for b in &scene.bonds {
        if b.a != b.b && by_id.contains_key(&b.a) && by_id.contains_key(&b.b) {
            adj.entry(b.a).or_default().push(b.b);
            adj.entry(b.b).or_default().push(b.a);
        }
    }

    let mut pinned_set = HashSet::new();
    for &aid in &selected {
        let has_unselected_ring_neighbor = adj.get(&aid).is_some_and(|nbs| {
            nbs.iter()
                .copied()
                .any(|nb| !selected_set.contains(&nb) && is_ring_edge(&adj, aid, nb))
        });
        if has_unselected_ring_neighbor {
            pinned_set.insert(aid);
        }
    }

    let unpinned: Vec<AtomId> = selected
        .iter()
        .copied()
        .filter(|id| !pinned_set.contains(id))
        .collect();
    if unpinned.is_empty() {
        return Vec::new();
    }
    let unpinned_set: HashSet<AtomId> = unpinned.iter().copied().collect();

    let mut visited = HashSet::with_capacity(unpinned.len());
    let mut plans = Vec::new();

    for &seed in &unpinned {
        if !visited.insert(seed) {
            continue;
        }
        let mut comp = Vec::new();
        let mut queue = VecDeque::from([seed]);
        while let Some(cur) = queue.pop_front() {
            comp.push(cur);
            if let Some(nbs) = adj.get(&cur) {
                for &nb in nbs {
                    if unpinned_set.contains(&nb) && visited.insert(nb) {
                        queue.push_back(nb);
                    }
                }
            }
        }
        let comp_set: HashSet<AtomId> = comp.iter().copied().collect();

        let mut anchor_seen = HashSet::new();
        let mut anchors = Vec::new();
        for &aid in &comp {
            if let Some(nbs) = adj.get(&aid) {
                for &nb in nbs {
                    if !comp_set.contains(&nb) && anchor_seen.insert(nb) {
                        anchors.push(nb);
                    }
                }
            }
        }
        let comp_pinned: Vec<AtomId> = anchors
            .iter()
            .copied()
            .filter(|id| pinned_set.contains(id))
            .collect();

        match anchors.len() {
            1 => {
                let Some(anchor) = by_id.get(&anchors[0]) else {
                    continue;
                };
                let pivot = anchor.pos();
                if !pivot.is_finite() {
                    continue;
                }
                let bond_angle = attachment_bond_angle(&by_id, &adj, anchors[0], pivot, &comp_set);
                plans.push(TransformPlan {
                    moving_atoms: comp,
                    pivot,
                    anchor_atoms: anchors,
                    pinned_ring_atoms: comp_pinned,
                    is_pendant: true,
                    bond_angle,
                });
            }
            2 => {
                let (Some(a1), Some(a2)) = (by_id.get(&anchors[0]), by_id.get(&anchors[1])) else {
                    continue;
                };
                let pivot = Point::new(0.5 * (a1.x + a2.x), 0.5 * (a1.y + a2.y));
                if !pivot.is_finite() {
                    continue;
                }
                plans.push(TransformPlan {
                    moving_atoms: comp,
                    pivot,
                    anchor_atoms: anchors,
                    pinned_ring_atoms: comp_pinned,
                    is_pendant: false,
                    bond_angle: None,
                });
            }
            _ => {
                if comp.len() < 2 {
                    continue;
                }
                let Some(pivot) = selection_centroid(scene, &comp_set) else {
                    continue;
                };
                if !pivot.is_finite() {
                    continue;
                }
                plans.push(TransformPlan {
                    moving_atoms: comp,
                    pivot,
                    anchor_atoms: Vec::new(),
                    pinned_ring_atoms: comp_pinned,
                    is_pendant: false,
                    bond_angle: None,
                });
            }
        }
    }

    plans
}

/// Resolve which atoms should move and what pivot should anchor a rotate/flip transform.
///
/// - When `custom_pivot` is finite, all valid selected atoms move around `custom_pivot`.
/// - When a single molecule or substituent group is selected, returns its exact [`TransformPlan`].
/// - When multiple molecules or chains are selected, returns a combined plan spanning all
///   moving atoms around their shared centroid (while [`rotate_atoms`] and [`flip_atoms`]
///   transform each group independently around its own centroid or attachment pivot).
#[must_use]
pub fn resolve_transform_plan(
    scene: &SceneSnapshot,
    atom_ids: &[AtomId],
    custom_pivot: Option<Point>,
) -> Option<TransformPlan> {
    let mut plans = resolve_transform_plans(scene, atom_ids, custom_pivot);
    match plans.len() {
        0 => None,
        1 => plans.pop(),
        _ => {
            let mut moving_atoms = Vec::new();
            let mut pinned_seen = HashSet::new();
            let mut pinned_ring_atoms = Vec::new();
            for p in &plans {
                moving_atoms.extend(p.moving_atoms.iter().copied());
                for &pa in &p.pinned_ring_atoms {
                    if pinned_seen.insert(pa) {
                        pinned_ring_atoms.push(pa);
                    }
                }
            }
            let moving_set: HashSet<AtomId> = moving_atoms.iter().copied().collect();
            let pivot = selection_centroid(scene, &moving_set)?;
            if !pivot.is_finite() {
                return None;
            }
            Some(TransformPlan {
                moving_atoms,
                pivot,
                anchor_atoms: Vec::new(),
                pinned_ring_atoms,
                is_pendant: false,
                bond_angle: None,
            })
        }
    }
}

/// Rotate the specified atoms (with per-molecule centroid and per-chain anchoring) by `degrees`.
pub fn rotate_atoms(
    scene: &mut SceneSnapshot,
    atom_ids: &[AtomId],
    degrees: f64,
    pivot: Option<Point>,
) -> bool {
    if !degrees.is_finite() {
        return false;
    }
    let plans = resolve_transform_plans(scene, atom_ids, pivot);
    if plans.is_empty() {
        return false;
    }
    let (sin, cos) = degrees.to_radians().sin_cos();
    let mut atom_pivots: HashMap<AtomId, Point> = HashMap::new();
    for plan in plans {
        for id in plan.moving_atoms {
            atom_pivots.insert(id, plan.pivot);
        }
    }
    let mut changed = false;
    for a in &mut scene.atoms {
        if let Some(center) = atom_pivots.get(&a.id) {
            let dx = a.x - center.x;
            let dy = a.y - center.y;
            a.x = center.x + dx * cos - dy * sin;
            a.y = center.y + dx * sin + dy * cos;
            changed = true;
        }
    }
    changed
}

/// Flip the specified atoms across `axis` (with per-molecule centroid, 1-anchor bond-angle
/// reflection, 2-anchor bridgehead reflection, and `Wedge <-> Dash` / `DoubleOrient` parity).
pub fn flip_atoms(
    scene: &mut SceneSnapshot,
    atom_ids: &[AtomId],
    axis: FlipAxis,
    pivot: Option<Point>,
) -> bool {
    let plans = resolve_transform_plans(scene, atom_ids, pivot);
    if plans.is_empty() {
        return false;
    }
    let custom_active = pivot.is_some_and(|p| p.is_finite());
    let mut changed = false;

    for plan in plans {
        let move_set: HashSet<AtomId> = plan.moving_atoms.iter().copied().collect();
        if move_set.is_empty() {
            continue;
        }

        let reflection_line = if !custom_active && plan.anchor_atoms.len() == 2 {
            let p1 = scene
                .atoms
                .iter()
                .find(|a| a.id == plan.anchor_atoms[0])
                .map(AtomNode::pos);
            let p2 = scene
                .atoms
                .iter()
                .find(|a| a.id == plan.anchor_atoms[1])
                .map(AtomNode::pos);
            if let (Some(a1), Some(a2)) = (p1, p2) {
                let dx = a2.x - a1.x;
                let dy = a2.y - a1.y;
                let len = dx.hypot(dy);
                (len > 1e-6).then_some((a1, -dy / len, dx / len))
            } else {
                None
            }
        } else if !custom_active && plan.anchor_atoms.len() == 1 {
            plan.bond_angle.map(|theta| {
                let axis_ang = match axis {
                    FlipAxis::Horizontal => theta,
                    FlipAxis::Vertical => theta + PI * 0.5,
                };
                let (sin_a, cos_a) = axis_ang.sin_cos();
                (plan.pivot, -sin_a, cos_a)
            })
        } else {
            None
        };

        let center = plan.pivot;
        let mut plan_changed = false;
        for a in &mut scene.atoms {
            if move_set.contains(&a.id) {
                if let Some((v1, nx, ny)) = reflection_line {
                    let d = (a.x - v1.x) * nx + (a.y - v1.y) * ny;
                    a.x -= 2.0 * d * nx;
                    a.y -= 2.0 * d * ny;
                } else {
                    match axis {
                        FlipAxis::Horizontal => a.x = 2.0 * center.x - a.x,
                        FlipAxis::Vertical => a.y = 2.0 * center.y - a.y,
                    }
                }
                plan_changed = true;
            }
        }

        if plan_changed {
            changed = true;
            for b in &mut scene.bonds {
                if move_set.contains(&b.a) && move_set.contains(&b.b) {
                    b.stereo = match b.stereo {
                        BondStereo::Wedge => BondStereo::Dash,
                        BondStereo::Dash => BondStereo::Wedge,
                        other => other,
                    };
                    b.double_orient = match b.double_orient {
                        Some(DoubleOrient::Left) => Some(DoubleOrient::Right),
                        Some(DoubleOrient::Right) => Some(DoubleOrient::Left),
                        other => other,
                    };
                }
            }
        }
    }

    changed
}

/// Translate the specified atoms by `(dx, dy)` world pixels.
pub fn nudge_atoms(scene: &mut SceneSnapshot, atom_ids: &[AtomId], dx: f64, dy: f64) -> bool {
    if !dx.is_finite() || !dy.is_finite() {
        return false;
    }
    let id_set: HashSet<AtomId> = atom_ids.iter().copied().collect();
    let mut changed = false;
    for a in &mut scene.atoms {
        if id_set.contains(&a.id) {
            a.x += dx;
            a.y += dy;
            changed = true;
        }
    }
    changed
}

/// Duplicate the selected atoms and all internal bonds offset by `(dx, dy)`,
/// assigning fresh IDs and reconciling component molecule IDs. Returns new atom IDs.
pub fn duplicate_atoms(
    scene: &mut SceneSnapshot,
    atom_ids: &[AtomId],
    dx: f64,
    dy: f64,
) -> Vec<AtomId> {
    if !dx.is_finite() || !dy.is_finite() {
        return Vec::new();
    }
    let id_set: HashSet<AtomId> = atom_ids.iter().copied().collect();
    let source_atoms: Vec<AtomNode> = scene
        .atoms
        .iter()
        .filter(|a| id_set.contains(&a.id))
        .cloned()
        .collect();
    if source_atoms.is_empty() {
        return Vec::new();
    }
    let source_bonds: Vec<BondEdge> = scene
        .bonds
        .iter()
        .filter(|b| id_set.contains(&b.a) && id_set.contains(&b.b))
        .cloned()
        .collect();

    let mol_id = scene.allocate_molecule_id();
    let mut id_map = HashMap::with_capacity(source_atoms.len());
    let mut new_ids = Vec::with_capacity(source_atoms.len());

    for a in source_atoms {
        let new_id = scene.allocate_atom_id();
        id_map.insert(a.id, new_id);
        new_ids.push(new_id);
        scene.atoms.push(AtomNode {
            id: new_id,
            x: a.x + dx,
            y: a.y + dy,
            element: a.element,
            label: a.label,
            charge: a.charge,
            isotope: a.isotope,
            molecule_id: mol_id.clone(),
        });
    }

    for b in source_bonds {
        if let (Some(&na), Some(&nb)) = (id_map.get(&b.a), id_map.get(&b.b)) {
            let new_bid = scene.allocate_bond_id();
            scene.bonds.push(BondEdge {
                id: new_bid,
                a: na,
                b: nb,
                order: b.order,
                stereo: b.stereo,
                double_orient: b.double_orient,
            });
        }
    }

    reconcile_fragment_ownership(scene);
    new_ids
}

/// Delete the given atoms and any incident bonds, then reconcile fragment ownership.
pub fn delete_atoms(scene: &mut SceneSnapshot, atom_ids: &[AtomId]) {
    let remove: HashSet<AtomId> = atom_ids.iter().copied().collect();
    if remove.is_empty() {
        return;
    }
    scene.atoms.retain(|a| !remove.contains(&a.id));
    scene
        .bonds
        .retain(|b| !remove.contains(&b.a) && !remove.contains(&b.b));
    reconcile_fragment_ownership(scene);
}

/// Delete a single bond by ID and reconcile fragment ownership (handling splits).
pub fn delete_bond(scene: &mut SceneSnapshot, bond_id: BondId) -> bool {
    let before = scene.bonds.len();
    scene.bonds.retain(|b| b.id != bond_id);
    if scene.bonds.len() == before {
        return false;
    }
    reconcile_fragment_ownership(scene);
    true
}

/// Delete all atoms belonging to `mol_id` and their incident bonds.
pub fn delete_molecule(scene: &mut SceneSnapshot, mol_id: &MoleculeId) {
    let remove: Vec<AtomId> = scene
        .atoms
        .iter()
        .filter(|a| &a.molecule_id == mol_id)
        .map(|a| a.id)
        .collect();
    delete_atoms(scene, &remove);
}

/// Find the centroid of the smallest 3..=8-membered cycle containing `(a, b)`, if any.
#[must_use]
pub fn shortest_cycle_centroid(scene: &SceneSnapshot, a: AtomId, b: AtomId) -> Option<Point> {
    let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|at| (at.id, at)).collect();
    let mut adj: HashMap<AtomId, Vec<AtomId>> = HashMap::new();
    for atom in &scene.atoms {
        adj.insert(atom.id, Vec::new());
    }
    for bond in &scene.bonds {
        if let (Some(va), Some(vb)) = (by_id.get(&bond.a), by_id.get(&bond.b)) {
            let _ = (va, vb);
            adj.entry(bond.a).or_default().push(bond.b);
            adj.entry(bond.b).or_default().push(bond.a);
        }
    }

    let mut queue = VecDeque::from([vec![a]]);
    let mut visited = HashSet::from([a]);
    while let Some(path) = queue.pop_front() {
        if path.len() >= 8 {
            continue;
        }
        let cur = *path.last()?;
        for &next in adj.get(&cur).map(Vec::as_slice).unwrap_or(&[]) {
            if cur == a && next == b {
                continue;
            }
            if next == b && path.len() >= 2 {
                let mut sx = 0.0;
                let mut sy = 0.0;
                let mut n = 0usize;
                for id in path.iter().copied().chain(std::iter::once(b)) {
                    if let Some(node) = by_id.get(&id) {
                        sx += node.x;
                        sy += node.y;
                        n += 1;
                    }
                }
                return (n > 0).then(|| Point::new(sx / n as f64, sy / n as f64));
            }
            if visited.insert(next) {
                let mut next_path = path.clone();
                next_path.push(next);
                queue.push_back(next_path);
            }
        }
    }
    None
}

/// Enumerate all chordless simple cycles of length `3..=8` containing edge `(a, b)`
/// and report whether cycles occupy the positive and/or negative side of `a -> b`.
#[must_use]
pub fn edge_ring_side_occupancy(scene: &SceneSnapshot, a: AtomId, b: AtomId) -> (bool, bool) {
    let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|at| (at.id, at)).collect();
    let (Some(a1), Some(a2)) = (by_id.get(&a), by_id.get(&b)) else {
        return (false, false);
    };
    let mut adj: HashMap<AtomId, Vec<AtomId>> = HashMap::with_capacity(scene.atoms.len());
    let mut edge_set: HashSet<(AtomId, AtomId)> = HashSet::with_capacity(scene.bonds.len() * 2);
    for bond in &scene.bonds {
        if bond.a == bond.b {
            continue;
        }
        if by_id.contains_key(&bond.a)
            && by_id.contains_key(&bond.b)
            && edge_set.insert((bond.a, bond.b))
        {
            edge_set.insert((bond.b, bond.a));
            adj.entry(bond.a).or_default().push(bond.b);
            adj.entry(bond.b).or_default().push(bond.a);
        }
    }
    if !edge_set.contains(&(a, b)) {
        return (false, false);
    }

    #[allow(clippy::too_many_arguments)]
    fn dfs(
        b: AtomId,
        a1: &AtomNode,
        a2: &AtomNode,
        by_id: &HashMap<AtomId, &AtomNode>,
        adj: &HashMap<AtomId, Vec<AtomId>>,
        edge_set: &HashSet<(AtomId, AtomId)>,
        path: &mut Vec<AtomId>,
        has_pos: &mut bool,
        has_neg: &mut bool,
    ) {
        if *has_pos && *has_neg {
            return;
        }
        let cur = *path.last().expect("non-empty path");
        let Some(neighbors) = adj.get(&cur) else {
            return;
        };
        for &next in neighbors {
            if path.len() == 1 && next == b {
                continue;
            }
            if next == b {
                // Path [v0=a, v1, ..., v_{k-2}] + b has length path.len() + 1 in 3..=8.
                if path.len() >= 2
                    && !path[1..path.len() - 1]
                        .iter()
                        .any(|&v| edge_set.contains(&(b, v)))
                {
                    let mut sx = 0.0;
                    let mut sy = 0.0;
                    let mut n = 0usize;
                    for id in path.iter().copied().chain(std::iter::once(b)) {
                        if let Some(node) = by_id.get(&id) {
                            sx += node.x;
                            sy += node.y;
                            n += 1;
                        }
                    }
                    if n >= 3 {
                        let cx = sx / n as f64;
                        let cy = sy / n as f64;
                        let cross = (a2.x - a1.x) * (cy - a1.y) - (a2.y - a1.y) * (cx - a1.x);
                        if cross.abs() >= 1e-4 {
                            if cross > 0.0 {
                                *has_pos = true;
                            } else {
                                *has_neg = true;
                            }
                            if *has_pos && *has_neg {
                                return;
                            }
                        }
                    }
                }
                continue;
            }
            if path.len() >= 7 || path.contains(&next) {
                continue;
            }
            // Enforce chordless induced path: `next` cannot share an edge with any vertex before `cur`.
            if path[..path.len() - 1]
                .iter()
                .any(|&v| edge_set.contains(&(next, v)))
            {
                continue;
            }
            path.push(next);
            dfs(b, a1, a2, by_id, adj, edge_set, path, has_pos, has_neg);
            path.pop();
            if *has_pos && *has_neg {
                return;
            }
        }
    }

    let mut path = Vec::with_capacity(8);
    path.push(a);
    let mut has_pos = false;
    let mut has_neg = false;
    dfs(
        b,
        a1,
        a2,
        &by_id,
        &adj,
        &edge_set,
        &mut path,
        &mut has_pos,
        &mut has_neg,
    );
    (has_pos, has_neg)
}

// ---------- Connected Components & Larger-Fragment Split/Merge Ownership ----------

/// Partition all atoms in `scene` into connected components (preserving first-seen order).
#[must_use]
pub fn connected_components(scene: &SceneSnapshot) -> Vec<Vec<AtomId>> {
    let mut adj: HashMap<AtomId, Vec<AtomId>> = HashMap::with_capacity(scene.atoms.len());
    for atom in &scene.atoms {
        adj.insert(atom.id, Vec::new());
    }
    for bond in &scene.bonds {
        if adj.contains_key(&bond.a) && adj.contains_key(&bond.b) {
            adj.get_mut(&bond.a).expect("checked").push(bond.b);
            adj.get_mut(&bond.b).expect("checked").push(bond.a);
        }
    }

    let mut seen = HashSet::with_capacity(scene.atoms.len());
    let mut components = Vec::new();
    for atom in &scene.atoms {
        if !seen.insert(atom.id) {
            continue;
        }
        let mut comp = Vec::new();
        let mut queue = VecDeque::from([atom.id]);
        while let Some(cur) = queue.pop_front() {
            comp.push(cur);
            for &next in &adj[&cur] {
                if seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        components.push(comp);
    }
    components
}

/// Rank candidate fragments using SnapChem's exact ownership tiebreaker
/// (`engine/src/fragments.rs`):
/// 1. Most heavy atoms (`element != "H"`)
/// 2. Most retained explicitly drawn atoms
/// 3. Lowest minimum stable [`AtomId`]
#[must_use]
pub fn pick_surviving_fragment(groups: &[&[&AtomNode]]) -> Option<usize> {
    groups
        .iter()
        .enumerate()
        .filter(|(_, g)| !g.is_empty())
        .max_by_key(|(_, g)| {
            let heavy = g.iter().filter(|a| a.element != "H").count();
            let total = g.len();
            let min_id = g.iter().map(|a| a.id.0).min().unwrap_or(u64::MAX);
            (heavy, total, Reverse(min_id))
        })
        .map(|(idx, _)| idx)
}

/// Reconcile [`MoleculeId`] ownership across all connected components after a split, merge,
/// or bond edit:
/// - On merge: the higher-ranked pre-existing fragment transfers its `MoleculeId` to the merged component.
/// - On split: the higher-ranked fragment retains the original `MoleculeId`; smaller fragments get fresh IDs.
pub fn reconcile_fragment_ownership(scene: &mut SceneSnapshot) {
    let components = connected_components(scene);
    if components.is_empty() {
        scene.molecule_safety.clear();
        return;
    }

    let idx_by_id: HashMap<AtomId, usize> = scene
        .atoms
        .iter()
        .enumerate()
        .map(|(i, a)| (a.id, i))
        .collect();

    // Step 1: resolve merges / unassigned components, grouping components by surviving MoleculeId.
    let mut by_old_id: BTreeMap<String, Vec<Vec<AtomId>>> = BTreeMap::new();
    let mut fresh_components: Vec<Vec<AtomId>> = Vec::new();

    for comp in components {
        let mut distinct_ids: Vec<String> = Vec::new();
        for &aid in &comp {
            let mol_id = scene.atoms[idx_by_id[&aid]].molecule_id.as_str();
            if !mol_id.is_empty() && !distinct_ids.iter().any(|s| s == mol_id) {
                distinct_ids.push(mol_id.to_owned());
            }
        }
        match distinct_ids.len() {
            0 => {
                fresh_components.push(comp);
            }
            1 => {
                by_old_id
                    .entry(distinct_ids.remove(0))
                    .or_default()
                    .push(comp);
            }
            _ => {
                let grouped_nodes: Vec<Vec<&AtomNode>> = distinct_ids
                    .iter()
                    .map(|mid| {
                        comp.iter()
                            .map(|aid| &scene.atoms[idx_by_id[aid]])
                            .filter(|a| a.molecule_id.as_str() == mid)
                            .collect()
                    })
                    .collect();
                let group_slices: Vec<&[&AtomNode]> =
                    grouped_nodes.iter().map(Vec::as_slice).collect();
                let winner_idx = pick_surviving_fragment(&group_slices).unwrap_or(0);
                let winner_id = distinct_ids.swap_remove(winner_idx);
                for &aid in &comp {
                    scene.atoms[idx_by_id[&aid]].molecule_id = MoleculeId(winner_id.clone());
                }
                by_old_id.entry(winner_id).or_default().push(comp);
            }
        }
    }

    for comp in fresh_components {
        let new_id = scene.allocate_molecule_id();
        for aid in comp {
            scene.atoms[idx_by_id[&aid]].molecule_id = new_id.clone();
        }
    }

    // Step 2: resolve splits where one original MoleculeId now spans multiple components.
    for (mol_id, comps) in by_old_id {
        if comps.len() <= 1 {
            continue;
        }
        let comp_nodes: Vec<Vec<&AtomNode>> = comps
            .iter()
            .map(|c| c.iter().map(|aid| &scene.atoms[idx_by_id[aid]]).collect())
            .collect();
        let slices: Vec<&[&AtomNode]> = comp_nodes.iter().map(Vec::as_slice).collect();
        let winner_idx = pick_surviving_fragment(&slices).unwrap_or(0);
        for (idx, comp) in comps.into_iter().enumerate() {
            let assigned = if idx == winner_idx {
                MoleculeId(mol_id.clone())
            } else {
                scene.allocate_molecule_id()
            };
            for aid in comp {
                scene.atoms[idx_by_id[&aid]].molecule_id = assigned.clone();
            }
        }
    }

    if !scene.molecule_safety.is_empty() {
        let active_mols: HashSet<&str> =
            scene.atoms.iter().map(|a| a.molecule_id.as_str()).collect();
        let stale: Vec<String> = scene
            .molecule_safety
            .keys()
            .filter(|k| !active_mols.contains(k.as_str()))
            .cloned()
            .collect();
        for k in stale {
            scene.molecule_safety.remove(&k);
        }
    }
}

// ---------- Formula, Molecular Weight & Monoisotopic Exact Mass ----------

/// Calculated molecular composition and mass descriptors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MolecularProperties {
    pub formula: String,
    pub molecular_weight: f64,
    pub exact_mass: f64,
    pub element_counts: BTreeMap<String, u32>,
    pub total_charge: i32,
}

fn hill_formula(counts: &BTreeMap<String, u32>) -> String {
    let mut out = String::new();
    let push_entry = |buf: &mut String, sym: &str, count: u32| {
        if count > 0 {
            buf.push_str(sym);
            if count > 1 {
                buf.push_str(&count.to_string());
            }
        }
    };

    if let Some(&c) = counts.get("C") {
        push_entry(&mut out, "C", c);
        if let Some(&h) = counts.get("H") {
            push_entry(&mut out, "H", h);
        }
        for (sym, &count) in counts {
            if sym != "C" && sym != "H" {
                push_entry(&mut out, sym, count);
            }
        }
    } else {
        for (sym, &count) in counts {
            push_entry(&mut out, sym, count);
        }
    }
    out
}

/// Compute Hill formula, average molecular weight (g/mol), and nuclide monoisotopic
/// exact mass (u) for a connected molecular subgraph.
#[must_use]
pub fn compute_molecular_properties(
    atoms: &[&AtomNode],
    bonds: &[&BondEdge],
) -> MolecularProperties {
    let ids: HashSet<AtomId> = atoms.iter().map(|a| a.id).collect();
    let mut bond_order_sum: HashMap<AtomId, i32> = atoms.iter().map(|a| (a.id, 0)).collect();
    for bond in bonds {
        if ids.contains(&bond.a) && ids.contains(&bond.b) {
            *bond_order_sum.entry(bond.a).or_insert(0) += bond.order.as_i32();
            *bond_order_sum.entry(bond.b).or_insert(0) += bond.order.as_i32();
        }
    }

    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    let mut mw = 0.0;
    let mut exact = 0.0;
    let mut total_charge = 0i32;

    let add_atom_mass = |sym: &str, iso: Option<u32>, mw: &mut f64, exact: &mut f64| {
        if let Some(m) = iso.filter(|&v| v > 0) {
            let nm = nuclide_mass(sym, m);
            *mw += nm;
            *exact += nm;
        } else {
            let (avg, mono) = element_by_symbol(sym)
                .map(|el| (el.atomic_mass, el.monoisotopic_mass))
                .unwrap_or((12.011, 12.0));
            *mw += avg;
            *exact += mono;
        }
    };

    let add_element_mass = |sym: &str, count: u32, mw: &mut f64, exact: &mut f64| {
        let (avg, mono) = element_by_symbol(sym)
            .map(|el| (el.atomic_mass, el.monoisotopic_mass))
            .unwrap_or((12.011, 12.0));
        *mw += f64::from(count) * avg;
        *exact += f64::from(count) * mono;
    };

    for &atom in atoms {
        let used = bond_order_sum.get(&atom.id).copied().unwrap_or(0);
        if let Some(raw_label) = atom
            .label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Some(expanded) =
                expand_label_to_graph(raw_label, used, atom.charge, atom.isotope)
            {
                let mut int_bo = vec![0i32; expanded.atoms.len()];
                int_bo[expanded.root_idx] += used;
                for b in &expanded.bonds {
                    let ord = b.order.as_i32();
                    int_bo[b.a] += ord;
                    int_bo[b.b] += ord;
                }
                for (idx, ea) in expanded.atoms.iter().enumerate() {
                    total_charge += ea.charge;
                    *counts.entry(ea.element.to_owned()).or_insert(0) += 1;
                    add_atom_mass(ea.element, ea.isotope, &mut mw, &mut exact);
                    let h = if ea.has_explicit_h {
                        ea.explicit_h
                    } else {
                        implicit_hydrogens(ea.element, int_bo[idx], ea.charge)
                    };
                    if h > 0 {
                        *counts.entry("H".to_owned()).or_insert(0) += h;
                        add_element_mass("H", h, &mut mw, &mut exact);
                    }
                }
                continue;
            }
            if let Some(expanded) = expand_label_composition(raw_label, used, atom.charge) {
                total_charge += expanded.total_charge;
                for (sym, count) in expanded.element_counts {
                    *counts.entry(sym.clone()).or_insert(0) += count;
                    add_element_mass(&sym, count, &mut mw, &mut exact);
                }
                continue;
            }
        }

        let (eff_el, eff_iso) = if atom.element == "D" {
            ("H", atom.isotope.or(Some(2)))
        } else if atom.element == "T" {
            ("H", atom.isotope.or(Some(3)))
        } else {
            (atom.element.as_str(), atom.isotope)
        };
        total_charge += atom.charge;
        *counts.entry(eff_el.to_owned()).or_insert(0) += 1;
        add_atom_mass(eff_el, eff_iso, &mut mw, &mut exact);
        let h = implicit_hydrogens(eff_el, used, atom.charge);
        if h > 0 {
            *counts.entry("H".to_owned()).or_insert(0) += h;
            add_element_mass("H", h, &mut mw, &mut exact);
        }
    }

    if total_charge != 0 {
        exact -= f64::from(total_charge) * ELECTRON_MASS;
    }

    MolecularProperties {
        formula: hill_formula(&counts),
        molecular_weight: (mw * 10_000.0).round() / 10_000.0,
        exact_mass: (exact * 1_000_000.0).round() / 1_000_000.0,
        element_counts: counts,
        total_charge,
    }
}

/// Compute molecular properties for a specific subset of atom IDs in `scene`.
#[must_use]
pub fn compute_component_properties(
    scene: &SceneSnapshot,
    atom_ids: &[AtomId],
) -> MolecularProperties {
    let set: HashSet<AtomId> = atom_ids.iter().copied().collect();
    let atoms: Vec<&AtomNode> = scene.atoms.iter().filter(|a| set.contains(&a.id)).collect();
    let bonds: Vec<&BondEdge> = scene
        .bonds
        .iter()
        .filter(|b| set.contains(&b.a) && set.contains(&b.b))
        .collect();
    compute_molecular_properties(&atoms, &bonds)
}

/// Compute molecular properties for all atoms carrying `mol_id`.
#[must_use]
pub fn compute_molecule_properties(
    scene: &SceneSnapshot,
    mol_id: &MoleculeId,
) -> Option<MolecularProperties> {
    let atoms: Vec<&AtomNode> = scene
        .atoms
        .iter()
        .filter(|a| &a.molecule_id == mol_id)
        .collect();
    if atoms.is_empty() {
        return None;
    }
    let set: HashSet<AtomId> = atoms.iter().map(|a| a.id).collect();
    let bonds: Vec<&BondEdge> = scene
        .bonds
        .iter()
        .filter(|b| set.contains(&b.a) && set.contains(&b.b))
        .collect();
    Some(compute_molecular_properties(&atoms, &bonds))
}

/// Compute [`MolecularProperties`] for each connected component in `scene`.
#[must_use]
pub fn compute_scene_component_properties(
    scene: &SceneSnapshot,
) -> Vec<(MoleculeId, Vec<AtomId>, MolecularProperties)> {
    let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();
    connected_components(scene)
        .into_iter()
        .filter_map(|comp| {
            let first = by_id.get(comp.first()?)?;
            let props = compute_component_properties(scene, &comp);
            Some((first.molecule_id.clone(), comp, props))
        })
        .collect()
}

/// Validate all atoms in `scene` against effective valence limits, returning hypervalent
/// [`AtomId`] values sorted in ascending order.
#[must_use]
pub fn validate_scene_valences(scene: &SceneSnapshot) -> Vec<AtomId> {
    let mut bond_order_sum: HashMap<AtomId, i32> = HashMap::with_capacity(scene.atoms.len());
    for bond in &scene.bonds {
        let order = i32::from(bond.order.as_u8());
        if order <= 0 {
            continue;
        }
        *bond_order_sum.entry(bond.a).or_insert(0) += order;
        *bond_order_sum.entry(bond.b).or_insert(0) += order;
    }

    let mut invalid = Vec::new();
    for atom in &scene.atoms {
        let max_allowed = match atom
            .label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(lbl) => condensed_attachment_max_valence(lbl, atom.charge),
            None => effective_max_valence(&atom.element, atom.charge),
        };
        let Some(max_allowed) = max_allowed else {
            continue;
        };
        let sum = bond_order_sum.get(&atom.id).copied().unwrap_or(0);
        if sum > max_allowed {
            invalid.push(atom.id);
        }
    }
    invalid.sort();
    invalid
}

// ---------- Atomic Undo / Redo History ----------

/// Generic atomic snapshot history supporting multi-step undo/redo and branch pruning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoHistory<T> {
    current: T,
    undo_stack: Vec<T>,
    redo_stack: Vec<T>,
    max_entries: usize,
}

impl<T: Default> Default for UndoHistory<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T> UndoHistory<T> {
    pub const DEFAULT_MAX_ENTRIES: usize = 256;

    #[must_use]
    pub fn new(initial: T) -> Self {
        Self::with_max_entries(initial, Self::DEFAULT_MAX_ENTRIES)
    }

    #[must_use]
    pub fn with_max_entries(initial: T, max_entries: usize) -> Self {
        Self {
            current: initial,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_entries: max_entries.max(1),
        }
    }

    #[must_use]
    pub fn current(&self) -> &T {
        &self.current
    }

    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    #[must_use]
    pub fn undo_depth(&self) -> usize {
        self.undo_stack.len()
    }

    #[must_use]
    pub fn redo_depth(&self) -> usize {
        self.redo_stack.len()
    }

    /// Commit a new state as one undoable edit, clearing any redo branch.
    pub fn commit(&mut self, next: T) {
        let prev = std::mem::replace(&mut self.current, next);
        self.undo_stack.push(prev);
        if self.undo_stack.len() > self.max_entries {
            let overflow = self.undo_stack.len() - self.max_entries;
            self.undo_stack.drain(0..overflow);
        }
        self.redo_stack.clear();
    }

    /// Clone current state into a draft, run `mutator`, and commit as one undoable step.
    pub fn apply<R>(&mut self, mutator: impl FnOnce(&mut T) -> R) -> R
    where
        T: Clone,
    {
        let mut draft = self.current.clone();
        let output = mutator(&mut draft);
        self.commit(draft);
        output
    }

    /// Step backward one edit if available.
    pub fn undo(&mut self) -> Option<&T> {
        let prev = self.undo_stack.pop()?;
        let cur = std::mem::replace(&mut self.current, prev);
        self.redo_stack.push(cur);
        Some(&self.current)
    }

    /// Step forward one undone edit if available.
    pub fn redo(&mut self) -> Option<&T> {
        let next = self.redo_stack.pop()?;
        let cur = std::mem::replace(&mut self.current, next);
        self.undo_stack.push(cur);
        Some(&self.current)
    }

    /// Clear undo and redo stacks while keeping the current state.
    pub fn clear_history(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    /// Replace current state and clear all undo/redo stacks (e.g., on page switch/load).
    pub fn reset(&mut self, initial: T) {
        self.current = initial;
        self.clear_history();
    }
}
