//! Render cache and clash-aware atom label placement layout for `snapchem-drawer`.
//!
//! Bridges `snapchem-core` molecular scenes with `snapchem-web-ui::atom_label`
//! and `snapchem-bond-geometry` typed-array buffers.

use serde::{Deserialize, Serialize};
use snapdraw_core::elements::implicit_hydrogens;
pub use snapdraw_core::elements::is_h_first_standalone_element;
use snapdraw_core::model::{
    AtomId, AtomNode, BondEdge, BondId, BondOrder, BondStereo, SceneSnapshot,
};
use snapdraw_core::policy::Fnv64;
use snapdraw_core::scene::{
    auto_double_bond_orient, shortest_cycle_centroid, validate_scene_valences,
};
use snapdraw_core::stereo::perceive_stereochemistry;
pub use snapdraw_web_ui::atom_label::estimate_label_width;
use snapdraw_web_ui::atom_label::{
    bond_endpoint_clip_rect, estimate_anchored_label_box as shared_estimate_anchored_label_box,
    estimate_anchored_label_layout, solve_atom_label_placement_measured, solve_charge_placement,
    solve_stereo_label_placement, AtomLabelPlacement, BondObstacle, ChargePlacementQuery,
    PlacementQuery, StereoPlacementQuery, StereoTargetKind, LABEL_PAD_X, LABEL_PAD_Y,
    TRIPLE_BOND_SPACING_RATIO,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

/// Exact SnapDraw `Theme.ts` constants for canvas rendering.
pub const BOND_LENGTH: f64 = 27.0;
pub const BOND_THICKNESS: f64 = 2.2;
pub const BOND_SPACING: f64 = 6.0;
pub const DOUBLE_BOND_SHORTENING: f64 = 0.35;
pub const BOND_WEDGE: f64 = 5.0;
pub const BOND_PERIOD: f64 = 2.5;
pub const ATOM_FONT_SIZE: f64 = 15.6;
pub const ATOM_FONT_FAMILY: &str = "Inter, system-ui, -apple-system, sans-serif";
/// Default value shown in Settings -> Atoms -> Heteroatom Padding (0.33.1 parity).
pub const ATOM_LABEL_PAD_X: f64 = 2.6;
pub const ATOM_LABEL_PAD_Y: f64 = LABEL_PAD_Y;

/// Resolved placement and clearance box for one displayed atom label.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacedAtomLabel {
    pub atom_id: u64,
    pub element: String,
    pub base_text: String,
    pub display_text: String,
    pub charge: i32,
    pub anchor_right: bool,
    pub dx: f64,
    pub dy: f64,
    /// Relative clearance box `[min_x, min_y, max_x, max_y]` around `(atom.x, atom.y)`.
    pub clip_rect: [f64; 4],
    /// Exact unpadded primary-line start X relative to `(atom.x + dx)` from the same measurement source.
    #[serde(default)]
    pub rel_start_x: f64,
    /// Exact unpadded primary-line total width from the same measurement source.
    #[serde(default)]
    pub total_w: f64,
}

/// Independent, spatially-aware placement for an atom's formal charge (`+`, `−`, `2+`, `2−`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacedCharge {
    pub atom_id: u64,
    pub charge: i32,
    pub text: String,
    /// Center position `(x, y)` in world coordinates.
    pub x: f64,
    pub y: f64,
    /// World-space bounding box `[min_x, min_y, max_x, max_y]`.
    pub bbox: [f64; 4],
    /// True for unlabeled carbon vertices (circled `+`/`−` badge), false for labeled heteroatoms.
    pub circled: bool,
}

/// Resolved bounding metrics for one free-text annotation on canvas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacedTextBox {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub font_size: f64,
    pub line_height: f64,
}

/// Resolved collision-aware placement for one `(R)`/`(S)` or `(E)`/`(Z)` stereo descriptor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacedStereoLabel {
    pub atom_id: Option<AtomId>,
    pub bond_id: Option<BondId>,
    pub label: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Precomputed typed rendering buffers for one scene revision and style fingerprint.
#[derive(Debug, Clone, Default)]
pub struct RenderCache {
    pub revision: u64,
    pub style_fingerprint: u64,
    pub adj: HashMap<AtomId, Vec<AtomId>>,
    pub formatted_labels: BTreeMap<AtomId, PlacedAtomLabel>,
    pub placed_charges: BTreeMap<AtomId, PlacedCharge>,
    pub placed_stereo_labels: Vec<PlacedStereoLabel>,
    pub atom_clip_rects: BTreeMap<AtomId, [f64; 4]>,
    pub text_boxes: BTreeMap<String, PlacedTextBox>,
    pub bond_coords: Vec<f64>,
    pub bond_shapes: Vec<u32>,
    pub bond_orients: Vec<u32>,
    pub bond_labels: Vec<u32>,
    pub bond_ends: Vec<u32>,
    pub bond_clips: Vec<f64>,
    pub invalid_valence_atoms: HashSet<AtomId>,
}

/// Convert `(order, stereo)` to its SnapDraw v3 / `snapchem-bond-geometry` shape code:
/// `0 = Single`, `1 = Double`, `2 = Triple`, `3 = Wedge`, `4 = Hash`, `5 = Wavy/Racemic`, `6 = DoubleEither`.
#[must_use]
pub const fn bond_parts_to_v3_shape(order: BondOrder, stereo: BondStereo) -> u32 {
    match (order, stereo) {
        (BondOrder::Single, BondStereo::Wedge) => 3,
        (BondOrder::Single, BondStereo::Dash) => 4,
        (BondOrder::Single, BondStereo::Racemic) => 5,
        (BondOrder::Double, BondStereo::DoubleEither) => 6,
        (BondOrder::Double, _) => 1,
        (BondOrder::Triple, _) => 2,
        (BondOrder::Single, BondStereo::DoubleEither) => 6,
        (BondOrder::Single, BondStereo::None) => 0,
    }
}

/// Convert a [`BondEdge`] to its SnapDraw v3 / `snapchem-bond-geometry` shape code:
/// `0 = Single`, `1 = Double`, `2 = Triple`, `3 = Wedge`, `4 = Hash`, `5 = Wavy/Racemic`, `6 = DoubleEither`.
#[must_use]
pub const fn bond_to_v3_shape(bond: &BondEdge) -> u32 {
    bond_parts_to_v3_shape(bond.order, bond.stereo)
}

fn format_element_hydride(
    element: &str,
    h_count: u32,
    iso: Option<u32>,
    neighbor_count: usize,
) -> String {
    if neighbor_count == 0 && h_count > 0 && iso.is_none() {
        if element == "H" {
            return format!("H{}", h_count + 1);
        }
        if is_h_first_standalone_element(element) {
            return if h_count == 1 {
                format!("H{element}")
            } else {
                format!("H{h_count}{element}")
            };
        }
    }
    let mut out = String::new();
    if let Some(m) = iso {
        let _ = write!(out, "{m}");
    }
    out.push_str(element);
    if h_count == 1 {
        out.push('H');
    } else if h_count > 1 {
        let _ = write!(out, "H{h_count}");
    }
    out
}

/// Format the valence H-capped label and right-anchor preference for a standalone
/// neutral element placed on empty canvas (e.g. `"O"` -> `("H2O", true)`,
/// `"N"` -> `("NH3", false)`, `"Cl"` -> `("HCl", true)`, `"H"` -> `("H2", false)`).
#[must_use]
pub fn standalone_element_preview(element: &str) -> (String, bool) {
    let h_count = implicit_hydrogens(element, 0, 0);
    let text = format_element_hydride(element, h_count, None, 0);
    let anchor_right = h_count > 0 && is_h_first_standalone_element(element);
    (text, anchor_right)
}

/// Compute base chemical label text before orientation/clash placement.
#[must_use]
pub fn base_atom_label_text(
    atom: &AtomNode,
    bond_order_sum: i32,
    neighbor_count: usize,
) -> Option<String> {
    let iso = atom.isotope.filter(|&v| v > 0);
    if let Some(custom) = atom
        .label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(m) = iso {
            if custom != "D"
                && custom != "T"
                && !custom.bytes().next().is_some_and(|b| b.is_ascii_digit())
            {
                return Some(format!("{m}{custom}"));
            }
        }
        return Some(custom.to_owned());
    }
    if atom.element == "C" && neighbor_count > 0 && atom.charge == 0 && iso.is_none() {
        return None;
    }
    let h_count = implicit_hydrogens(&atom.element, bond_order_sum, atom.charge);
    Some(format_element_hydride(
        &atom.element,
        h_count,
        iso,
        neighbor_count,
    ))
}

/// Pure-Rust fallback anchored clearance box `[min_x, min_y, max_x, max_y]` relative to `(0, 0)`.
#[must_use]
pub fn estimate_anchored_label_box(
    element: &str,
    text: &str,
    charge: i32,
    anchor_right: bool,
    font_size: f64,
) -> [f64; 4] {
    shared_estimate_anchored_label_box(element, text, charge, anchor_right, font_size)
}

/// Pure-Rust fallback bounding box `(width, height)` for a free-text annotation.
#[must_use]
pub fn estimate_text_box_size(content: &str, font_size: f64) -> (f64, f64) {
    estimate_text_box_size_styled(content, font_size, false)
}

/// Pure-Rust fallback bounding box `(width, height)` accounting for bold glyph width.
#[must_use]
pub fn estimate_text_box_size_styled(content: &str, font_size: f64, bold: bool) -> (f64, f64) {
    let size = if font_size.is_finite() && font_size > 0.0 {
        font_size
    } else {
        16.0
    };
    let char_unit = size * if bold { 0.66 } else { 0.62 };
    let mut lines = 0usize;
    let mut max_w = 0.0_f64;
    for line in content.split('\n') {
        lines += 1;
        max_w = max_w.max(estimate_label_width(line, char_unit));
    }
    let width = max_w.max(16.0);
    let height = (lines.max(1) as f64) * size * 1.2;
    (width, height)
}

fn collect_text_boxes(
    scene: &SceneSnapshot,
    default_font_size: f64,
    default_font_family: &str,
    measure_text: &mut impl FnMut(&str, f64, &str, bool, bool) -> (f64, f64),
) -> BTreeMap<String, PlacedTextBox> {
    let mut text_boxes = BTreeMap::new();
    for txt in &scene.texts {
        let size = txt
            .font_size
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(default_font_size);
        let family = txt
            .font_family
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_font_family);
        let (raw_w, raw_h) = measure_text(&txt.content, size, family, txt.bold, txt.italic);
        let width = if raw_w.is_finite() && raw_w > 0.0 {
            raw_w
        } else {
            16.0
        };
        let line_height = size * 1.2;
        let height = if raw_h.is_finite() && raw_h > 0.0 {
            raw_h
        } else {
            line_height
        };
        text_boxes.insert(
            txt.id.clone(),
            PlacedTextBox {
                id: txt.id.clone(),
                x: txt.x,
                y: txt.y,
                width,
                height,
                font_size: size,
                line_height,
            },
        );
    }
    text_boxes
}

fn double_bond_orient(scene: &SceneSnapshot, bond: &BondEdge) -> u32 {
    u32::from(
        bond.double_orient
            .unwrap_or_else(|| auto_double_bond_orient(scene, bond))
            .as_u8(),
    )
}

fn push_offset_bond_obstacle(
    obstacles: &mut Vec<BondObstacle>,
    bond: &BondEdge,
    endpoints: [f64; 4],
    off: f64,
    trim_start: f64,
    trim_end: f64,
    bond_thickness: f64,
) {
    let [x1, y1, x2, y2] = endpoints;
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = dx.hypot(dy);
    if !len.is_finite() || len < 1e-4 {
        return;
    }
    let nx = -dy / len;
    let ny = dx / len;
    obstacles.push(BondObstacle {
        a_id: bond.a.0,
        b_id: bond.b.0,
        x1: x1 + dx * trim_start + nx * off,
        y1: y1 + dy * trim_start + ny * off,
        x2: x1 + dx * (1.0 - trim_end) + nx * off,
        y2: y1 + dy * (1.0 - trim_end) + ny * off,
        half_width: bond_thickness * 0.5 + 0.5,
    });
}

fn build_bond_obstacles(
    scene: &SceneSnapshot,
    by_id: &HashMap<AtomId, &AtomNode>,
    adj: &HashMap<AtomId, Vec<AtomId>>,
    style: &EditorStyleSettings,
) -> (Vec<u32>, Vec<u32>, Vec<BondObstacle>) {
    let mut shapes = Vec::with_capacity(scene.bonds.len());
    let mut orients = Vec::with_capacity(scene.bonds.len());
    let mut obstacles = Vec::with_capacity(scene.bonds.len() * 2 + scene.arrows.len());
    let bond_thickness = style.bond_thickness_px;
    let bond_spacing = style.bond_spacing_px;
    let bond_wedge = style.bond_wedge_px;
    let shortening = style.double_bond_shortening;

    for bond in &scene.bonds {
        let (Some(&a1), Some(&a2)) = (by_id.get(&bond.a), by_id.get(&bond.b)) else {
            continue;
        };
        let shape = bond_to_v3_shape(bond);
        let orient = if shape == 1 {
            double_bond_orient(scene, bond)
        } else {
            2
        };
        shapes.push(shape);
        orients.push(orient);

        let hw = match shape {
            3..=5 => bond_wedge * 0.5 + 1.0,
            _ => bond_thickness * 0.5 + 0.5,
        };
        let pts = [a1.x, a1.y, a2.x, a2.y];
        obstacles.push(BondObstacle {
            a_id: bond.a.0,
            b_id: bond.b.0,
            x1: a1.x,
            y1: a1.y,
            x2: a2.x,
            y2: a2.y,
            half_width: hw,
        });

        let deg1 = adj.get(&bond.a).map_or(0, Vec::len);
        let deg2 = adj.get(&bond.b).map_or(0, Vec::len);
        let t_start = if deg1 <= 1 { 0.0 } else { shortening * 0.5 };
        let t_end = if deg2 <= 1 { 0.0 } else { shortening * 0.5 };

        if shape == 1 {
            match orient {
                0 | 1 => {
                    let side = if orient == 0 { -1.0 } else { 1.0 };
                    push_offset_bond_obstacle(
                        &mut obstacles,
                        bond,
                        pts,
                        side * bond_spacing,
                        t_start,
                        t_end,
                        bond_thickness,
                    );
                }
                _ => {
                    let sym_t = if deg1 <= 1 || deg2 <= 1 {
                        0.0
                    } else {
                        shortening * 0.5
                    };
                    push_offset_bond_obstacle(
                        &mut obstacles,
                        bond,
                        pts,
                        bond_spacing * 0.5,
                        sym_t,
                        sym_t,
                        bond_thickness,
                    );
                    push_offset_bond_obstacle(
                        &mut obstacles,
                        bond,
                        pts,
                        -bond_spacing * 0.5,
                        sym_t,
                        sym_t,
                        bond_thickness,
                    );
                }
            }
        } else if shape == 2 {
            let triple_off = bond_spacing * snapdraw_web_ui::atom_label::TRIPLE_BOND_SPACING_RATIO;
            let tt_start = t_start * snapdraw_web_ui::atom_label::TRIPLE_BOND_TRIM_SCALE;
            let tt_end = t_end * snapdraw_web_ui::atom_label::TRIPLE_BOND_TRIM_SCALE;
            push_offset_bond_obstacle(
                &mut obstacles,
                bond,
                pts,
                triple_off,
                tt_start,
                tt_end,
                bond_thickness,
            );
            push_offset_bond_obstacle(
                &mut obstacles,
                bond,
                pts,
                -triple_off,
                tt_start,
                tt_end,
                bond_thickness,
            );
        }
    }

    for arrow in &scene.arrows {
        obstacles.push(BondObstacle {
            a_id: u64::MAX,
            b_id: u64::MAX,
            x1: arrow.x1,
            y1: arrow.y1,
            x2: arrow.x2,
            y2: arrow.y2,
            half_width: 4.5,
        });
    }

    (shapes, orients, obstacles)
}

struct LabeledAtomEntry<'a> {
    atom: &'a AtomNode,
    base_text: String,
    neighbor_coords: Vec<f64>,
    degree: usize,
    local_density: usize,
}

fn local_atom_density(atom: &AtomNode, all_atoms: &[AtomNode]) -> usize {
    let r2 = (BOND_LENGTH * 1.85).powi(2);
    all_atoms
        .iter()
        .filter(|other| other.id != atom.id)
        .filter(|other| {
            let dx = other.x - atom.x;
            let dy = other.y - atom.y;
            dx * dx + dy * dy <= r2
        })
        .count()
}

fn build_static_obstacles(
    scene: &SceneSnapshot,
    labeled_ids: &HashMap<AtomId, usize>,
    text_boxes: &BTreeMap<String, PlacedTextBox>,
) -> Vec<f64> {
    let mut out = Vec::with_capacity((text_boxes.len() + scene.atoms.len()) * 4);
    for tb in text_boxes.values() {
        out.extend_from_slice(&[
            tb.x - 2.0,
            tb.y - 2.0,
            tb.x + tb.width + 2.0,
            tb.y + tb.height + 2.0,
        ]);
    }
    for atom in &scene.atoms {
        if !labeled_ids.contains_key(&atom.id) {
            out.extend_from_slice(&[atom.x - 4.5, atom.y - 4.5, atom.x + 4.5, atom.y + 4.5]);
        }
    }
    out
}

fn boxes_near(a: [f64; 4], b: [f64; 4], margin: f64) -> bool {
    a[0] - margin <= b[2] && a[2] + margin >= b[0] && a[1] - margin <= b[3] && a[3] + margin >= b[1]
}

fn assemble_entry_obstacles(
    static_obs: &[f64],
    current_boxes: &[[f64; 4]],
    skip_idx: usize,
) -> Vec<f64> {
    let mut out = Vec::with_capacity(static_obs.len() + current_boxes.len() * 4);
    out.extend_from_slice(static_obs);
    for (idx, &b) in current_boxes.iter().enumerate() {
        if idx != skip_idx {
            out.extend_from_slice(&b);
        }
    }
    out
}

struct PlacementOutputs {
    formatted_labels: BTreeMap<AtomId, PlacedAtomLabel>,
    atom_clip_rects: BTreeMap<AtomId, [f64; 4]>,
    atom_body_rects: BTreeMap<AtomId, [f64; 4]>,
    atom_script_rects: BTreeMap<AtomId, Vec<[f64; 4]>>,
}

#[allow(clippy::too_many_arguments)]
fn place_atom_labels_two_pass(
    scene: &SceneSnapshot,
    by_id: &HashMap<AtomId, &AtomNode>,
    adj: &HashMap<AtomId, Vec<AtomId>>,
    bond_order_sum: &HashMap<AtomId, i32>,
    bond_obstacles: &[BondObstacle],
    text_boxes: &BTreeMap<String, PlacedTextBox>,
    atom_font_size: f64,
    mut measure_box: impl FnMut(&str, &str, i32, bool) -> [f64; 4],
) -> PlacementOutputs {
    let mut entries: Vec<LabeledAtomEntry<'_>> = Vec::new();
    for atom in &scene.atoms {
        let nb_ids = adj.get(&atom.id).map(Vec::as_slice).unwrap_or(&[]);
        let Some(base_text) = base_atom_label_text(
            atom,
            bond_order_sum.get(&atom.id).copied().unwrap_or(0),
            nb_ids.len(),
        ) else {
            continue;
        };
        let mut neighbor_coords = Vec::with_capacity(nb_ids.len() * 2);
        for nb_id in nb_ids {
            if let Some(nb) = by_id.get(nb_id) {
                neighbor_coords.push(nb.x);
                neighbor_coords.push(nb.y);
            }
        }
        entries.push(LabeledAtomEntry {
            atom,
            base_text,
            neighbor_coords,
            degree: nb_ids.len(),
            local_density: local_atom_density(atom, &scene.atoms),
        });
    }

    entries.sort_by(|a, b| {
        b.degree
            .cmp(&a.degree)
            .then_with(|| b.local_density.cmp(&a.local_density))
            .then_with(|| b.base_text.len().cmp(&a.base_text.len()))
            .then_with(|| a.atom.id.0.cmp(&b.atom.id.0))
    });

    let labeled_idx_map: HashMap<AtomId, usize> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| (e.atom.id, i))
        .collect();
    let static_obs = build_static_obstacles(scene, &labeled_idx_map, text_boxes);

    let mut current_boxes: Vec<[f64; 4]> = entries
        .iter()
        .map(|e| {
            [
                e.atom.x - 6.0,
                e.atom.y - 8.0,
                e.atom.x + 6.0,
                e.atom.y + 8.0,
            ]
        })
        .collect();
    let mut placements: Vec<Option<(AtomLabelPlacement, [f64; 4], f64)>> =
        vec![None; entries.len()];
    let mut box_cache: HashMap<(String, String, i32, bool), [f64; 4]> = HashMap::new();

    let mut cached_measure = |el: &str, text: &str, charge: i32, anchor_right: bool| -> [f64; 4] {
        let key = (el.to_owned(), text.to_owned(), charge, anchor_right);
        *box_cache
            .entry(key)
            .or_insert_with(|| measure_box(el, text, charge, anchor_right))
    };

    // Pass 1: congestion-priority greedy placement with unplaced-label core keep-outs.
    // Formal charges are solved separately in Pass 3 so they never distort atom padding or clipping.
    for i in 0..entries.len() {
        let obs = assemble_entry_obstacles(&static_obs, &current_boxes, i);
        let e = &entries[i];
        let query = PlacementQuery {
            atom_id: e.atom.id.0,
            atom_x: e.atom.x,
            atom_y: e.atom.y,
            base_text: &e.base_text,
            element: &e.atom.element,
            charge: 0,
            neighbors: &e.neighbor_coords,
            bond_obstacles,
            box_obstacles: &obs,
            font_width: atom_font_size * 0.68,
            font_height: atom_font_size,
        };
        let (pl, world_box, score) =
            solve_atom_label_placement_measured(&query, &mut cached_measure);
        current_boxes[i] = world_box;
        placements[i] = Some((pl, world_box, score));
    }

    // Pass 2: targeted coordinate-descent relaxation against final neighbor label boxes.
    for _sweep in 0..2 {
        let mut changed = false;
        for i in 0..entries.len() {
            let cur_score = placements[i].as_ref().map_or(f64::INFINITY, |p| p.2);
            let cur_box = current_boxes[i];
            let has_close_peer =
                (0..entries.len()).any(|j| j != i && boxes_near(cur_box, current_boxes[j], 12.0));
            if cur_score < 10.0 && !has_close_peer {
                continue;
            }
            let obs = assemble_entry_obstacles(&static_obs, &current_boxes, i);
            let e = &entries[i];
            let query = PlacementQuery {
                atom_id: e.atom.id.0,
                atom_x: e.atom.x,
                atom_y: e.atom.y,
                base_text: &e.base_text,
                element: &e.atom.element,
                charge: 0,
                neighbors: &e.neighbor_coords,
                bond_obstacles,
                box_obstacles: &obs,
                font_width: atom_font_size * 0.68,
                font_height: atom_font_size,
            };
            let (pl, world_box, score) =
                solve_atom_label_placement_measured(&query, &mut cached_measure);
            if score + 1e-6 < cur_score {
                current_boxes[i] = world_box;
                placements[i] = Some((pl, world_box, score));
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    let mut formatted_labels = BTreeMap::new();
    let mut atom_clip_rects = BTreeMap::new();
    let mut atom_body_rects = BTreeMap::new();
    let mut atom_script_rects = BTreeMap::new();
    for (i, e) in entries.into_iter().enumerate() {
        let Some((pl, _, _)) = placements[i].take() else {
            continue;
        };
        if pl.text.is_empty() {
            continue;
        }
        let raw_rect = cached_measure(&e.atom.element, &pl.text, 0, pl.anchor_right);
        let offset_rect = [
            raw_rect[0] + pl.dx,
            raw_rect[1] + pl.dy,
            raw_rect[2] + pl.dx,
            raw_rect[3] + pl.dy,
        ];
        let est = estimate_anchored_label_layout(
            &e.atom.element,
            &pl.text,
            0,
            pl.anchor_right,
            atom_font_size,
        );
        let body_offset = if !est.script_rects.is_empty() {
            [
                est.body_clip_rect[0] + pl.dx,
                est.body_clip_rect[1] + pl.dy,
                est.body_clip_rect[2] + pl.dx,
                est.body_clip_rect[3] + pl.dy,
            ]
        } else {
            offset_rect
        };
        let scripts: Vec<[f64; 4]> = est
            .script_rects
            .iter()
            .map(|sr| [sr[0] + pl.dx, sr[1] + pl.dy, sr[2] + pl.dx, sr[3] + pl.dy])
            .collect();
        let rel_start_x = raw_rect[0] + LABEL_PAD_X;
        let total_w = (raw_rect[2] - raw_rect[0] - 2.0 * LABEL_PAD_X).max(0.0);
        atom_clip_rects.insert(e.atom.id, offset_rect);
        atom_body_rects.insert(e.atom.id, body_offset);
        if !scripts.is_empty() {
            atom_script_rects.insert(e.atom.id, scripts);
        }
        formatted_labels.insert(
            e.atom.id,
            PlacedAtomLabel {
                atom_id: e.atom.id.0,
                element: e.atom.element.clone(),
                base_text: e.base_text,
                display_text: pl.text,
                charge: e.atom.charge,
                anchor_right: pl.anchor_right,
                dx: pl.dx,
                dy: pl.dy,
                clip_rect: offset_rect,
                rel_start_x,
                total_w,
            },
        );
    }

    PlacementOutputs {
        formatted_labels,
        atom_clip_rects,
        atom_body_rects,
        atom_script_rects,
    }
}

/// Pass 3: place every non-zero formal charge as an independent, spatially-aware object
/// around its host atom (avoiding all bonds, neighboring atom labels, text boxes, and peer charges).
fn place_formal_charges(
    scene: &SceneSnapshot,
    by_id: &HashMap<AtomId, &AtomNode>,
    adj: &HashMap<AtomId, Vec<AtomId>>,
    atom_clip_rects: &BTreeMap<AtomId, [f64; 4]>,
    bond_obstacles: &[BondObstacle],
    text_boxes: &BTreeMap<String, PlacedTextBox>,
    atom_font_size: f64,
) -> BTreeMap<AtomId, PlacedCharge> {
    let mut charged: Vec<(&AtomNode, usize)> = scene
        .atoms
        .iter()
        .filter(|a| a.charge != 0)
        .map(|a| (a, adj.get(&a.id).map_or(0, Vec::len)))
        .collect();
    if charged.is_empty() {
        return BTreeMap::new();
    }
    // Solve more constrained (higher-degree) charged atoms first so e.g. N+ claims its open
    // bisector pocket before adjacent terminal O- picks its outside corner.
    charged.sort_by(|(a, da), (b, db)| db.cmp(da).then_with(|| a.id.0.cmp(&b.id.0)));

    let mut placed_charges: BTreeMap<AtomId, PlacedCharge> = BTreeMap::new();
    let mut peer_charge_boxes: Vec<[f64; 4]> = Vec::with_capacity(charged.len());

    for (atom, _) in charged {
        let mut neighbor_coords = Vec::new();
        if let Some(nb_ids) = adj.get(&atom.id) {
            for nid in nb_ids {
                if let Some(nb) = by_id.get(nid) {
                    neighbor_coords.push(nb.x);
                    neighbor_coords.push(nb.y);
                }
            }
        }
        let body_world_rect = atom_clip_rects
            .get(&atom.id)
            .map(|r| [atom.x + r[0], atom.y + r[1], atom.x + r[2], atom.y + r[3]]);

        let mut box_obstacles = Vec::new();
        for (&other_id, other_rect) in atom_clip_rects {
            if other_id == atom.id {
                continue;
            }
            if let Some(oa) = by_id.get(&other_id) {
                box_obstacles.extend_from_slice(&[
                    oa.x + other_rect[0],
                    oa.y + other_rect[1],
                    oa.x + other_rect[2],
                    oa.y + other_rect[3],
                ]);
            }
        }
        for tb in text_boxes.values() {
            box_obstacles.extend_from_slice(&[tb.x, tb.y, tb.x + tb.width, tb.y + tb.height]);
        }
        for pb in &peer_charge_boxes {
            box_obstacles.extend_from_slice(pb);
        }

        let query = ChargePlacementQuery {
            atom_id: atom.id.0,
            atom_x: atom.x,
            atom_y: atom.y,
            charge: atom.charge,
            body_world_rect,
            neighbors: &neighbor_coords,
            bond_obstacles,
            box_obstacles: &box_obstacles,
            font_height: atom_font_size,
        };
        if let Some(cp) = solve_charge_placement(&query) {
            peer_charge_boxes.push(cp.bbox);
            placed_charges.insert(
                atom.id,
                PlacedCharge {
                    atom_id: atom.id.0,
                    charge: atom.charge,
                    text: cp.text,
                    x: cp.x,
                    y: cp.y,
                    bbox: cp.bbox,
                    circled: cp.circled,
                },
            );
        }
    }

    placed_charges
}

fn bond_stroke_offsets(shape: u32, orient: u32, bond_spacing: f64, bond_wedge: f64) -> [f64; 3] {
    match shape {
        1 => match orient {
            0 => [0.0, -bond_spacing, 0.0],
            1 => [0.0, bond_spacing, 0.0],
            _ => [-bond_spacing * 0.5, bond_spacing * 0.5, 0.0],
        },
        2 => {
            let t = bond_spacing * TRIPLE_BOND_SPACING_RATIO;
            [0.0, -t, t]
        }
        3..=5 => [-bond_wedge * 0.5, 0.0, bond_wedge * 0.5],
        6 => [-bond_spacing * 0.5, bond_spacing * 0.5, 0.0],
        _ => [0.0, 0.0, 0.0],
    }
}

fn bond_stroke_offset_count(shape: u32) -> usize {
    match shape {
        1 | 6 => 2,
        2..=5 => 3,
        _ => 1,
    }
}

/// Build a full [`RenderCache`] using `solve_atom_label_placement_measured` and a caller-supplied
/// label clearance measurer (Canvas2D on `wasm32`, `estimate_anchored_label_box` natively).
pub fn build_render_cache(
    scene: &SceneSnapshot,
    revision: u64,
    measure_box: impl FnMut(&str, &str, i32, bool) -> [f64; 4],
) -> RenderCache {
    build_render_cache_with_styled_text(
        scene,
        revision,
        measure_box,
        |content, font_size, _, bold, _| estimate_text_box_size_styled(content, font_size, bold),
    )
}

/// Build a full [`RenderCache`] with both atom label clearance measurement and
/// free-text annotation measurement callbacks.
pub fn build_render_cache_with_text(
    scene: &SceneSnapshot,
    revision: u64,
    measure_box: impl FnMut(&str, &str, i32, bool) -> [f64; 4],
    mut measure_text: impl FnMut(&str, f64, &str) -> (f64, f64),
) -> RenderCache {
    build_render_cache_with_styled_text(scene, revision, measure_box, move |c, s, fam, _, _| {
        measure_text(c, s, fam)
    })
}

/// Build a full [`RenderCache`] with both atom label clearance measurement and
/// style-aware free-text measurement `(content, font_size, font_family, bold, italic)`.
pub fn build_render_cache_with_styled_text(
    scene: &SceneSnapshot,
    revision: u64,
    measure_box: impl FnMut(&str, &str, i32, bool) -> [f64; 4],
    measure_text: impl FnMut(&str, f64, &str, bool, bool) -> (f64, f64),
) -> RenderCache {
    let default_style = EditorStyleSettings::default();
    build_render_cache_inner(scene, revision, &default_style, measure_box, measure_text)
}

fn build_render_cache_inner(
    scene: &SceneSnapshot,
    revision: u64,
    style: &EditorStyleSettings,
    measure_box: impl FnMut(&str, &str, i32, bool) -> [f64; 4],
    mut measure_text: impl FnMut(&str, f64, &str, bool, bool) -> (f64, f64),
) -> RenderCache {
    let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();
    let mut adj: HashMap<AtomId, Vec<AtomId>> = HashMap::with_capacity(scene.atoms.len());
    let mut bond_order_sum: HashMap<AtomId, i32> = HashMap::with_capacity(scene.atoms.len());
    for atom in &scene.atoms {
        adj.insert(atom.id, Vec::new());
        bond_order_sum.insert(atom.id, 0);
    }
    for bond in &scene.bonds {
        if by_id.contains_key(&bond.a) && by_id.contains_key(&bond.b) {
            if let Some(list) = adj.get_mut(&bond.a) {
                list.push(bond.b);
            }
            if let Some(list) = adj.get_mut(&bond.b) {
                list.push(bond.a);
            }
            *bond_order_sum.entry(bond.a).or_insert(0) += bond.order.as_i32();
            *bond_order_sum.entry(bond.b).or_insert(0) += bond.order.as_i32();
        }
    }

    let text_boxes = collect_text_boxes(
        scene,
        style.text_font_size_px,
        &style.text_font_family,
        &mut measure_text,
    );
    let (bond_shapes, bond_orients, bond_obstacles) =
        build_bond_obstacles(scene, &by_id, &adj, style);
    let PlacementOutputs {
        formatted_labels,
        atom_clip_rects,
        atom_body_rects,
        atom_script_rects,
    } = place_atom_labels_two_pass(
        scene,
        &by_id,
        &adj,
        &bond_order_sum,
        &bond_obstacles,
        &text_boxes,
        style.atom_font_size_px,
        measure_box,
    );

    let placed_charges = place_formal_charges(
        scene,
        &by_id,
        &adj,
        &atom_clip_rects,
        &bond_obstacles,
        &text_boxes,
        style.atom_font_size_px,
    );

    let mut bond_coords = Vec::with_capacity(scene.bonds.len() * 4);
    let mut bond_labels = Vec::with_capacity(scene.bonds.len());
    let mut bond_ends = Vec::with_capacity(scene.bonds.len());
    let mut bond_clips = Vec::with_capacity(scene.bonds.len() * 8);

    for (idx, bond) in scene.bonds.iter().enumerate() {
        let (Some(&a1), Some(&a2)) = (by_id.get(&bond.a), by_id.get(&bond.b)) else {
            continue;
        };
        let dx = a2.x - a1.x;
        let dy = a2.y - a1.y;
        let len = dx.hypot(dy);
        let (ux, uy) = if len > 1e-4 {
            (dx / len, dy / len)
        } else {
            (1.0, 0.0)
        };
        let shape = bond_shapes.get(idx).copied().unwrap_or(0);
        let orient = bond_orients.get(idx).copied().unwrap_or(2);
        let all_offs =
            bond_stroke_offsets(shape, orient, style.bond_spacing_px, style.bond_wedge_px);
        let offs = &all_offs[..bond_stroke_offset_count(shape)];

        let b1 = atom_body_rects.get(&bond.a).copied().unwrap_or([0.0; 4]);
        let b2 = atom_body_rects.get(&bond.b).copied().unwrap_or([0.0; 4]);
        let s1 = atom_script_rects
            .get(&bond.a)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let s2 = atom_script_rects
            .get(&bond.b)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let r1 = bond_endpoint_clip_rect(b1, s1, ux, uy, len, offs);
        let r2 = bond_endpoint_clip_rect(b2, s2, -ux, -uy, len, offs);
        let r1_covers = r1[0] <= 0.0 && r1[2] >= 0.0 && r1[1] <= 0.0 && r1[3] >= 0.0;
        let r2_covers = r2[0] <= 0.0 && r2[2] >= 0.0 && r2[1] <= 0.0 && r2[3] >= 0.0;
        let lbl1 = u32::from(formatted_labels.contains_key(&bond.a) && r1_covers);
        let lbl2 = if formatted_labels.contains_key(&bond.b) && r2_covers {
            2
        } else {
            0
        };
        let deg1 = adj.get(&bond.a).map_or(0, Vec::len);
        let deg2 = adj.get(&bond.b).map_or(0, Vec::len);
        let end1 = u32::from(deg1 <= 1);
        let end2 = if deg2 <= 1 { 2 } else { 0 };

        bond_coords.extend_from_slice(&[a1.x, a1.y, a2.x, a2.y]);
        bond_labels.push(lbl1 | lbl2);
        bond_ends.push(end1 | end2);
        bond_clips.extend_from_slice(&r1);
        bond_clips.extend_from_slice(&r2);
    }

    let invalid_valence_atoms = validate_scene_valences(scene).into_iter().collect();
    let placed_stereo_labels = place_stereo_labels(
        scene,
        &by_id,
        &adj,
        &atom_clip_rects,
        &placed_charges,
        &bond_obstacles,
        &text_boxes,
    );

    RenderCache {
        revision,
        style_fingerprint: style.content_fingerprint(),
        adj,
        formatted_labels,
        placed_charges,
        placed_stereo_labels,
        atom_clip_rects,
        text_boxes,
        bond_coords,
        bond_shapes,
        bond_orients,
        bond_labels,
        bond_ends,
        bond_clips,
        invalid_valence_atoms,
    }
}

fn place_stereo_labels(
    scene: &SceneSnapshot,
    by_id: &HashMap<AtomId, &AtomNode>,
    adj: &HashMap<AtomId, Vec<AtomId>>,
    atom_clip_rects: &BTreeMap<AtomId, [f64; 4]>,
    placed_charges: &BTreeMap<AtomId, PlacedCharge>,
    bond_obstacles: &[BondObstacle],
    text_boxes: &BTreeMap<String, PlacedTextBox>,
) -> Vec<PlacedStereoLabel> {
    let anns = perceive_stereochemistry(scene);
    if anns.is_empty() {
        return Vec::new();
    }

    let mut ring_centroids_pts: Vec<[f64; 2]> = Vec::new();
    for bond in &scene.bonds {
        if let Some(c) = shortest_cycle_centroid(scene, bond.a, bond.b) {
            if !ring_centroids_pts
                .iter()
                .any(|prev| (prev[0] - c.x).hypot(prev[1] - c.y) < 2.0)
            {
                ring_centroids_pts.push([c.x, c.y]);
            }
        }
    }
    let mut ring_centroids = Vec::with_capacity(ring_centroids_pts.len() * 2);
    for pt in ring_centroids_pts {
        ring_centroids.extend_from_slice(&pt);
    }

    let mut box_obstacles = Vec::with_capacity(
        atom_clip_rects.len() * 4
            + placed_charges.len() * 4
            + text_boxes.len() * 4
            + anns.len() * 4,
    );
    for (aid, rel) in atom_clip_rects {
        if let Some(a) = by_id.get(aid) {
            box_obstacles.extend_from_slice(&[
                a.x + rel[0],
                a.y + rel[1],
                a.x + rel[2],
                a.y + rel[3],
            ]);
        }
    }
    for chg in placed_charges.values() {
        box_obstacles.extend_from_slice(&chg.bbox);
    }
    for tb in text_boxes.values() {
        box_obstacles.extend_from_slice(&[tb.x, tb.y, tb.x + tb.width, tb.y + tb.height]);
    }

    let mut out = Vec::with_capacity(anns.len());
    for ann in anns {
        if let Some(aid) = ann.atom_id {
            let Some(atom) = by_id.get(&aid) else {
                continue;
            };
            let mut neighbors = Vec::new();
            if let Some(nids) = adj.get(&aid) {
                for nid in nids {
                    if let Some(na) = by_id.get(nid) {
                        neighbors.push(na.x);
                        neighbors.push(na.y);
                    }
                }
            }
            let placed = solve_stereo_label_placement(&StereoPlacementQuery {
                label: &ann.label,
                kind: StereoTargetKind::AtomCenter,
                anchor_x: atom.x,
                anchor_y: atom.y,
                bond_dx: 0.0,
                bond_dy: 0.0,
                neighbors: &neighbors,
                ring_centroids: &ring_centroids,
                bond_obstacles,
                box_obstacles: &box_obstacles,
            });
            box_obstacles.extend_from_slice(&placed.bbox);
            out.push(PlacedStereoLabel {
                atom_id: Some(aid),
                bond_id: None,
                label: ann.label,
                x: placed.x,
                y: placed.y,
                width: placed.width,
                height: placed.height,
            });
        } else if let Some(bid) = ann.bond_id {
            let Some(bond) = scene.bonds.iter().find(|b| b.id == bid) else {
                continue;
            };
            let (Some(a1), Some(a2)) = (by_id.get(&bond.a), by_id.get(&bond.b)) else {
                continue;
            };
            let placed = solve_stereo_label_placement(&StereoPlacementQuery {
                label: &ann.label,
                kind: StereoTargetKind::DoubleBond,
                anchor_x: 0.5 * (a1.x + a2.x),
                anchor_y: 0.5 * (a1.y + a2.y),
                bond_dx: a2.x - a1.x,
                bond_dy: a2.y - a1.y,
                neighbors: &[],
                ring_centroids: &ring_centroids,
                bond_obstacles,
                box_obstacles: &box_obstacles,
            });
            box_obstacles.extend_from_slice(&placed.bbox);
            out.push(PlacedStereoLabel {
                atom_id: None,
                bond_id: Some(bid),
                label: ann.label,
                x: placed.x,
                y: placed.y,
                width: placed.width,
                height: placed.height,
            });
        }
    }
    out
}

/// Reaction arrow head preset size matching SnapDraw Arrows settings tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArrowHeadSize {
    #[default]
    Small,
    Medium,
    Large,
}

impl ArrowHeadSize {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "small" => Some(Self::Small),
            "medium" => Some(Self::Medium),
            "large" => Some(Self::Large),
            _ => None,
        }
    }

    /// `(pointer_length, pointer_width)` in world pixels.
    #[must_use]
    pub const fn dimensions(self) -> (f64, f64) {
        match self {
            Self::Small => (10.0, 9.0),
            Self::Medium => (14.0, 12.0),
            Self::Large => (18.0, 15.0),
        }
    }
}

/// Persistent editor drawing style settings matching SnapDraw SettingsPanel.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EditorStyleSettings {
    pub atom_font_size_px: f64,
    pub label_clearance_px: f64,
    pub label_weight: u16,
    pub use_cpk_colors: bool,
    pub bond_thickness_px: f64,
    pub bond_spacing_px: f64,
    pub bond_wedge_px: f64,
    pub double_bond_shortening: f64,
    pub bond_length_px: f64,
    pub arrow_length_px: f64,
    pub arrow_head_size: ArrowHeadSize,
    pub text_font_size_px: f64,
    pub text_font_family: String,
    pub text_color: Option<String>,
    pub text_bold: bool,
    pub text_italic: bool,
}

impl Default for EditorStyleSettings {
    fn default() -> Self {
        Self {
            atom_font_size_px: ATOM_FONT_SIZE,
            label_clearance_px: ATOM_LABEL_PAD_X,
            label_weight: 600,
            use_cpk_colors: true,
            bond_thickness_px: BOND_THICKNESS,
            bond_spacing_px: BOND_SPACING,
            bond_wedge_px: BOND_WEDGE,
            double_bond_shortening: DOUBLE_BOND_SHORTENING,
            bond_length_px: BOND_LENGTH,
            arrow_length_px: 65.0,
            arrow_head_size: ArrowHeadSize::Small,
            text_font_size_px: 16.0,
            text_font_family: ATOM_FONT_FAMILY.to_owned(),
            text_color: None,
            text_bold: false,
            text_italic: false,
        }
    }
}

fn clamp_finite(val: f64, min: f64, max: f64, fallback: f64) -> f64 {
    if val.is_finite() {
        val.clamp(min, max)
    } else {
        fallback
    }
}

fn snap_label_weight(w: u16) -> u16 {
    match w {
        ..=449 => 400,
        450..=549 => 500,
        550..=649 => 600,
        _ => 700,
    }
}

impl EditorStyleSettings {
    #[must_use]
    pub fn clamped(mut self) -> Self {
        let def = Self::default();
        self.atom_font_size_px =
            clamp_finite(self.atom_font_size_px, 10.0, 24.0, def.atom_font_size_px);
        self.label_clearance_px =
            clamp_finite(self.label_clearance_px, 2.0, 4.0, def.label_clearance_px);
        self.label_weight = snap_label_weight(self.label_weight);
        self.bond_thickness_px =
            clamp_finite(self.bond_thickness_px, 1.0, 3.0, def.bond_thickness_px);
        self.bond_spacing_px = clamp_finite(self.bond_spacing_px, 3.0, 10.0, def.bond_spacing_px);
        self.bond_wedge_px = clamp_finite(self.bond_wedge_px, 4.0, 12.0, def.bond_wedge_px);
        self.double_bond_shortening = clamp_finite(
            self.double_bond_shortening,
            0.1,
            0.5,
            def.double_bond_shortening,
        );
        self.bond_length_px = clamp_finite(self.bond_length_px, 15.0, 40.0, def.bond_length_px);
        self.arrow_length_px = clamp_finite(self.arrow_length_px, 50.0, 200.0, def.arrow_length_px);
        self.text_font_size_px =
            clamp_finite(self.text_font_size_px, 10.0, 48.0, def.text_font_size_px);
        let fam = self.text_font_family.trim();
        self.text_font_family = if fam.is_empty() {
            def.text_font_family
        } else {
            fam.to_owned()
        };
        self.text_color = self
            .text_color
            .take()
            .map(|c| c.trim().to_owned())
            .filter(|c| !c.is_empty());
        self
    }

    pub fn patch_from_json(&mut self, patch: &serde_json::Value) {
        if let Some(v) = patch
            .get("atomFontSizePx")
            .and_then(serde_json::Value::as_f64)
        {
            self.atom_font_size_px = v;
        }
        if let Some(v) = patch
            .get("labelClearancePx")
            .and_then(serde_json::Value::as_f64)
        {
            self.label_clearance_px = v;
        }
        if let Some(v) = patch.get("labelWeight").and_then(serde_json::Value::as_u64) {
            self.label_weight = u16::try_from(v).unwrap_or(600);
        }
        if let Some(v) = patch
            .get("useCpkColors")
            .and_then(serde_json::Value::as_bool)
        {
            self.use_cpk_colors = v;
        }
        if let Some(v) = patch
            .get("bondThicknessPx")
            .and_then(serde_json::Value::as_f64)
        {
            self.bond_thickness_px = v;
        }
        if let Some(v) = patch
            .get("bondSpacingPx")
            .and_then(serde_json::Value::as_f64)
        {
            self.bond_spacing_px = v;
        }
        if let Some(v) = patch.get("bondWedgePx").and_then(serde_json::Value::as_f64) {
            self.bond_wedge_px = v;
        }
        if let Some(v) = patch
            .get("doubleBondShortening")
            .and_then(serde_json::Value::as_f64)
        {
            self.double_bond_shortening = v;
        }
        if let Some(v) = patch
            .get("bondLengthPx")
            .and_then(serde_json::Value::as_f64)
        {
            self.bond_length_px = v;
        }
        if let Some(v) = patch
            .get("arrowLengthPx")
            .and_then(serde_json::Value::as_f64)
        {
            self.arrow_length_px = v;
        }
        if let Some(v) = patch
            .get("arrowHeadSize")
            .and_then(serde_json::Value::as_str)
        {
            if let Some(parsed) = ArrowHeadSize::parse(v) {
                self.arrow_head_size = parsed;
            }
        }
        if let Some(v) = patch
            .get("textFontSizePx")
            .and_then(serde_json::Value::as_f64)
        {
            self.text_font_size_px = v;
        }
        if let Some(v) = patch
            .get("textFontFamily")
            .and_then(serde_json::Value::as_str)
        {
            self.text_font_family = v.to_owned();
        }
        if let Some(color_val) = patch.get("textColor") {
            if color_val.is_null() {
                self.text_color = None;
            } else if let Some(s) = color_val.as_str() {
                self.text_color = Some(s.to_owned());
            }
        }
        if let Some(v) = patch.get("textBold").and_then(serde_json::Value::as_bool) {
            self.text_bold = v;
        }
        if let Some(v) = patch.get("textItalic").and_then(serde_json::Value::as_bool) {
            self.text_italic = v;
        }
        *self = std::mem::take(self).clamped();
    }

    /// Deterministic 64-bit content fingerprint over all clamped style fields.
    #[must_use]
    pub fn content_fingerprint(&self) -> u64 {
        let s = self.clone().clamped();
        let mut h = Fnv64::new();
        h.feed_str("EditorStyleSettings:v1");
        h.feed_f64(s.atom_font_size_px);
        h.feed_f64(s.label_clearance_px);
        h.feed_u16(s.label_weight);
        h.feed_bool(s.use_cpk_colors);
        h.feed_f64(s.bond_thickness_px);
        h.feed_f64(s.bond_spacing_px);
        h.feed_f64(s.bond_wedge_px);
        h.feed_f64(s.double_bond_shortening);
        h.feed_f64(s.bond_length_px);
        h.feed_f64(s.arrow_length_px);
        h.feed_str(s.arrow_head_size.as_str());
        h.feed_f64(s.text_font_size_px);
        h.feed_str(&s.text_font_family);
        match &s.text_color {
            Some(c) => {
                h.feed_bool(true);
                h.feed_str(c);
            }
            None => h.feed_bool(false),
        }
        h.feed_bool(s.text_bold);
        h.feed_bool(s.text_italic);
        h.finish()
    }
}

/// Build a [`RenderCache`] honoring [`EditorStyleSettings`]. When `style` matches defaults,
/// produces bit-for-bit identical output to [`build_render_cache_with_text`].
#[must_use]
pub fn build_render_cache_with_style(
    scene: &snapdraw_core::model::SceneSnapshot,
    revision: u64,
    style: &EditorStyleSettings,
    measure_box: impl FnMut(&str, &str, i32, bool) -> [f64; 4],
    mut measure_text: impl FnMut(&str, f64, &str) -> (f64, f64),
) -> RenderCache {
    build_render_cache_with_style_and_styled_text(
        scene,
        revision,
        style,
        measure_box,
        move |c, s, fam, _, _| measure_text(c, s, fam),
    )
}

/// Build a [`RenderCache`] honoring [`EditorStyleSettings`] with style-aware text measurement.
#[must_use]
pub fn build_render_cache_with_style_and_styled_text(
    scene: &snapdraw_core::model::SceneSnapshot,
    revision: u64,
    style: &EditorStyleSettings,
    measure_box: impl FnMut(&str, &str, i32, bool) -> [f64; 4],
    measure_text: impl FnMut(&str, f64, &str, bool, bool) -> (f64, f64),
) -> RenderCache {
    let clamped = style.clone().clamped();
    let mut cache = build_render_cache_inner(scene, revision, &clamped, measure_box, measure_text);
    let pad_delta = clamped.label_clearance_px - ATOM_LABEL_PAD_X;
    if pad_delta.abs() > 1e-6 {
        for rect in cache.atom_clip_rects.values_mut() {
            rect[0] -= pad_delta;
            rect[1] -= pad_delta;
            rect[2] += pad_delta;
            rect[3] += pad_delta;
        }
        for (aid, lbl) in &mut cache.formatted_labels {
            if let Some(r) = cache.atom_clip_rects.get(aid) {
                lbl.clip_rect = *r;
            }
        }
        for chunk in cache.bond_clips.as_chunks_mut::<4>().0 {
            if chunk[2] > chunk[0] && chunk[3] > chunk[1] {
                chunk[0] -= pad_delta;
                chunk[1] -= pad_delta;
                chunk[2] += pad_delta;
                chunk[3] += pad_delta;
            }
        }
    }
    cache
}

#[cfg(test)]
mod tests {
    use super::*;
    use snapdraw_core::model::{ArrowKind, ArrowNode, BondId, MoleculeId, TextNode};

    fn make_atom(
        id: u64,
        x: f64,
        y: f64,
        el: &str,
        label: Option<&str>,
        charge: i32,
        isotope: Option<u32>,
    ) -> AtomNode {
        AtomNode {
            id: AtomId(id),
            x,
            y,
            element: el.to_owned(),
            label: label.map(str::to_owned),
            charge,
            isotope,
            molecule_id: MoleculeId::new("mol-1"),
        }
    }

    fn boxes_overlap(a: [f64; 4], b: [f64; 4]) -> bool {
        a[2].min(b[2]) > a[0].max(b[0]) && a[3].min(b[3]) > a[1].max(b[1])
    }

    #[test]
    fn base_atom_label_text_formats_isotopes_and_keeps_plain_carbons_hidden() {
        let plain_c = make_atom(1, 0.0, 0.0, "C", None, 0, None);
        assert_eq!(base_atom_label_text(&plain_c, 1, 1), None);
        assert_eq!(base_atom_label_text(&plain_c, 0, 0).as_deref(), Some("CH4"));

        let iso_c13_me = make_atom(2, 0.0, 0.0, "C", None, 0, Some(13));
        assert_eq!(
            base_atom_label_text(&iso_c13_me, 1, 1).as_deref(),
            Some("13CH3")
        );
        assert_eq!(
            base_atom_label_text(&iso_c13_me, 3, 2).as_deref(),
            Some("13CH")
        );
        assert_eq!(
            base_atom_label_text(&iso_c13_me, 4, 4).as_deref(),
            Some("13C")
        );

        let iso_n15 = make_atom(3, 0.0, 0.0, "N", None, 0, Some(15));
        assert_eq!(
            base_atom_label_text(&iso_n15, 1, 1).as_deref(),
            Some("15NH2")
        );

        let iso_d = make_atom(4, 0.0, 0.0, "H", Some("D"), 0, Some(2));
        assert_eq!(base_atom_label_text(&iso_d, 1, 1).as_deref(), Some("D"));

        let iso_h2 = make_atom(5, 0.0, 0.0, "H", None, 0, Some(2));
        assert_eq!(base_atom_label_text(&iso_h2, 1, 1).as_deref(), Some("2H"));

        // Standalone 0-neighbor valence H-capped formulas match IUPAC/ChemDraw notation.
        for (el, expected, expected_anchor_right) in [
            ("O", "H2O", true),
            ("S", "H2S", true),
            ("F", "HF", true),
            ("Cl", "HCl", true),
            ("Br", "HBr", true),
            ("I", "HI", true),
            ("H", "H2", false),
            ("N", "NH3", false),
            ("P", "PH3", false),
            ("B", "BH3", false),
            ("Si", "SiH4", false),
            ("He", "He", false),
        ] {
            let atom = make_atom(10, 0.0, 0.0, el, None, 0, None);
            assert_eq!(
                base_atom_label_text(&atom, 0, 0).as_deref(),
                Some(expected),
                "standalone {el}"
            );
            assert_eq!(
                standalone_element_preview(el),
                (expected.to_owned(), expected_anchor_right),
                "preview for {el}"
            );
        }

        // Bonded heteroatoms keep attachment-first form ("OH", "SH", "Cl") for side placement.
        let bonded_o = make_atom(11, 0.0, 0.0, "O", None, 0, None);
        assert_eq!(base_atom_label_text(&bonded_o, 1, 1).as_deref(), Some("OH"));
        let bonded_cl = make_atom(12, 0.0, 0.0, "Cl", None, 0, None);
        assert_eq!(
            base_atom_label_text(&bonded_cl, 1, 1).as_deref(),
            Some("Cl")
        );
    }

    #[test]
    fn ortho_crowded_substituents_never_overlap_after_two_pass_relaxation() {
        // Horizontal ortho pair only 27px apart at y=100, bonded downward to y=127.
        // Left substituent is CO2Et; right substituent is SO3H.
        let mut scene = SceneSnapshot::empty();
        scene.atoms = vec![
            make_atom(1, 100.0, 127.0, "C", None, 0, None),
            make_atom(2, 127.0, 127.0, "C", None, 0, None),
            make_atom(3, 100.0, 100.0, "C", Some("CO2Et"), 0, None),
            make_atom(4, 127.0, 100.0, "S", Some("SO3H"), 0, None),
        ];
        scene.bonds = vec![
            BondEdge::single(BondId(1), AtomId(1), AtomId(2)),
            BondEdge::single(BondId(2), AtomId(1), AtomId(3)),
            BondEdge::single(BondId(3), AtomId(2), AtomId(4)),
        ];

        let cache = build_render_cache(&scene, 1, |el, txt, chg, ar| {
            estimate_anchored_label_box(el, txt, chg, ar, ATOM_FONT_SIZE)
        });
        let l3 = &cache.formatted_labels[&AtomId(3)];
        let l4 = &cache.formatted_labels[&AtomId(4)];
        let b3 = [
            100.0 + l3.clip_rect[0],
            100.0 + l3.clip_rect[1],
            100.0 + l3.clip_rect[2],
            100.0 + l3.clip_rect[3],
        ];
        let b4 = [
            127.0 + l4.clip_rect[0],
            100.0 + l4.clip_rect[1],
            127.0 + l4.clip_rect[2],
            100.0 + l4.clip_rect[3],
        ];
        assert!(
            !boxes_overlap(b3, b4),
            "Ortho labels must not overlap: {b3:?} ({}) vs {b4:?} ({})",
            l3.display_text,
            l4.display_text
        );
        assert_eq!(l3.display_text, "EtO2C");
        assert!(l3.anchor_right);
        assert_eq!(l4.display_text, "SO3H");
        assert!(!l4.anchor_right);
    }

    #[test]
    fn avoids_free_text_and_arrow_obstacles_when_choosing_label_side() {
        let mut scene = SceneSnapshot::empty();
        scene.atoms = vec![
            make_atom(1, 200.0, 150.0, "C", None, 0, None),
            make_atom(2, 200.0, 123.0, "S", Some("SO3H"), 0, None),
        ];
        scene.bonds = vec![BondEdge::single(BondId(1), AtomId(1), AtomId(2))];
        // Place a text annotation immediately to the right of atom 2 so Right collides, forcing Left ("HO3S").
        scene.texts.push(TextNode {
            id: "t-1".to_owned(),
            x: 215.0,
            y: 112.0,
            content: "rt, 12 h".to_owned(),
            font_size: Some(16.0),
            font_family: None,
            fill: None,
            bold: false,
            italic: false,
            underline: false,
        });

        let cache = build_render_cache(&scene, 1, |el, txt, chg, ar| {
            estimate_anchored_label_box(el, txt, chg, ar, ATOM_FONT_SIZE)
        });
        let lbl = &cache.formatted_labels[&AtomId(2)];
        assert_eq!(lbl.display_text, "HO3S");
        assert!(lbl.anchor_right);

        // Now block the right side with a reaction arrow instead of text.
        scene.texts.clear();
        scene.arrows.push(ArrowNode {
            id: "arr-1".to_owned(),
            kind: ArrowKind::Reaction,
            x1: 214.0,
            y1: 123.0,
            x2: 270.0,
            y2: 123.0,
            stroke: None,
            stroke_width: None,
            pointer_length: None,
            pointer_width: None,
            fill: None,
        });
        let cache2 = build_render_cache(&scene, 2, |el, txt, chg, ar| {
            estimate_anchored_label_box(el, txt, chg, ar, ATOM_FONT_SIZE)
        });
        let lbl2 = &cache2.formatted_labels[&AtomId(2)];
        assert_eq!(lbl2.display_text, "HO3S");
        assert!(lbl2.anchor_right);
    }

    #[test]
    fn ring_nh_stacks_hydrogens_while_preserving_vertex_bond_clipping() {
        let mut scene = SceneSnapshot::empty();
        scene.atoms = vec![
            make_atom(1, 200.0, 100.0, "N", None, 0, None),
            make_atom(2, 176.6, 113.5, "C", None, 0, None),
            make_atom(3, 223.4, 113.5, "C", None, 0, None),
        ];
        scene.bonds = vec![
            BondEdge::single(BondId(1), AtomId(1), AtomId(2)),
            BondEdge::single(BondId(2), AtomId(1), AtomId(3)),
        ];

        let cache = build_render_cache(&scene, 1, |el, txt, chg, ar| {
            estimate_anchored_label_box(el, txt, chg, ar, ATOM_FONT_SIZE)
        });
        let lbl = &cache.formatted_labels[&AtomId(1)];
        assert_eq!(lbl.display_text, "H\nN");
        assert_eq!(lbl.dx, 0.0);
        assert_eq!(lbl.dy, 0.0);
        assert!(
            lbl.clip_rect[0] <= 0.0
                && lbl.clip_rect[2] >= 0.0
                && lbl.clip_rect[1] <= 0.0
                && lbl.clip_rect[3] >= 0.0,
            "Stacked ring NH clip_rect must cover vertex origin (0, 0): {:?}",
            lbl.clip_rect
        );
    }
}
