//! Pure-Rust chemical export helpers (SVG, MDL V2000 MOL, SDF, CDXML, and SMILES) for `snapchem-drawer`.

use crate::render_cache::{
    bond_to_v3_shape, estimate_text_box_size_styled, EditorStyleSettings, PlacedAtomLabel,
    RenderCache, ATOM_FONT_FAMILY, BOND_LENGTH,
};
use snapdraw_core::abbreviations::{derive_element_from_label, expand_component_for_export};
use snapdraw_core::elements::{cpk_color, element_by_symbol, is_element_symbol};
use snapdraw_core::model::{
    AtomId, AtomNode, BondEdge, BondOrder, BondStereo, DoubleOrient, SceneSnapshot, TextNode,
};
use snapdraw_core::scene::{compute_component_properties, connected_components};
use snapdraw_web_ui::atom_label::{
    compute_styled_bond_strokes, compute_wedge_or_hash_endpoints, estimate_anchored_label_layout,
    split_atom_label_lines, BondGeometrySpec, LabelRunKind, ParsedLabelRun, CHARGE_KERN_X_RATIO,
    SUBSCRIPT_DY_RATIO, SUBSCRIPT_FONT_RATIO, SUPERSCRIPT_DY_RATIO, SUPERSCRIPT_FONT_RATIO,
};
use snapdraw_web_ui::chem_naming::{analyze_molecule, AtomInput, BondInput};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

pub(crate) fn expanded_component_to_mol_block(atoms: &[AtomNode], bonds: &[BondEdge]) -> String {
    let mut id_to_idx: HashMap<AtomId, usize> = HashMap::with_capacity(atoms.len());
    for (idx, a) in atoms.iter().enumerate() {
        id_to_idx.insert(a.id, idx + 1);
    }
    let comp_bonds: Vec<&BondEdge> = bonds
        .iter()
        .filter(|b| id_to_idx.contains_key(&b.a) && id_to_idx.contains_key(&b.b))
        .collect();
    let scale = 1.5 / BOND_LENGTH;

    let mut lines = vec![
        String::new(),
        "  SnapChem-Rust".to_owned(),
        String::new(),
        format!(
            "{:>3}{:>3}  0  0  0  0  0  0  0  0999 V2000",
            atoms.len(),
            comp_bonds.len()
        ),
    ];

    let mut charged: Vec<(usize, i32)> = Vec::new();
    let mut isotopes: Vec<(usize, u32)> = Vec::new();
    let mut aliases: Vec<(usize, &str)> = Vec::new();

    for (i, a) in atoms.iter().enumerate() {
        let x = a.x * scale;
        let y = -a.y * scale;
        lines.push(format!(
            "{x:>10.4}{y:>10.4}    0.0000 {:<3} 0  0  0  0  0  0  0  0  0  0  0  0",
            a.element
        ));
        if a.charge != 0 {
            charged.push((i + 1, a.charge));
        }
        if let Some(iso) = a.isotope {
            isotopes.push((i + 1, iso));
        }
        if let Some(lbl) = a.label.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            aliases.push((i + 1, lbl));
        }
    }

    for b in comp_bonds {
        let i1 = id_to_idx[&b.a];
        let i2 = id_to_idx[&b.b];
        let ord = b.order.as_u8();
        let stereo = match b.stereo {
            BondStereo::Wedge => 1,
            BondStereo::Dash => 6,
            BondStereo::Racemic | BondStereo::DoubleEither => 4,
            BondStereo::None => 0,
        };
        lines.push(format!("{i1:>3}{i2:>3}{ord:>3}{stereo:>3}  0  0  0"));
    }

    if !charged.is_empty() {
        for chunk in charged.chunks(8) {
            let mut row = format!("M  CHG{:>3}", chunk.len());
            for (idx, ch) in chunk {
                let _ = write!(row, "{idx:>4}{ch:>4}");
            }
            lines.push(row);
        }
    }
    if !isotopes.is_empty() {
        for chunk in isotopes.chunks(8) {
            let mut row = format!("M  ISO{:>3}", chunk.len());
            for (idx, iso) in chunk {
                let _ = write!(row, "{idx:>4}{iso:>4}");
            }
            lines.push(row);
        }
    }
    for (idx, lbl) in aliases {
        lines.push(format!("A  {idx:>3}"));
        lines.push(lbl.to_owned());
    }

    lines.push("M  END".to_owned());
    lines.join("\n")
}

pub(crate) fn component_to_atom_bond_inputs(
    atoms: &[AtomNode],
    bonds: &[BondEdge],
) -> (Vec<AtomInput>, Vec<BondInput>) {
    let atom_inputs: Vec<AtomInput> = atoms
        .iter()
        .map(|a| AtomInput {
            id: u32::try_from(a.id.0).unwrap_or(u32::MAX),
            element: a.element.clone(),
            charge: a.charge,
            isotope: a.isotope,
            x: a.x,
            y: a.y,
        })
        .collect();
    let bond_inputs: Vec<BondInput> = bonds
        .iter()
        .map(|b| BondInput {
            a: u32::try_from(b.a.0).unwrap_or(u32::MAX),
            b: u32::try_from(b.b.0).unwrap_or(u32::MAX),
            order: b.order.as_u8(),
            stereo: match b.stereo {
                BondStereo::None => 0,
                BondStereo::Wedge => 1,
                BondStereo::Dash => 2,
                BondStereo::Racemic => 3,
                BondStereo::DoubleEither => 4,
            },
        })
        .collect();
    (atom_inputs, bond_inputs)
}

/// Serialize a molecular component into an MDL V2000 MolBlock (expanding any abbreviated
/// or condensed `atom.label` groups for MOL/name-cache fidelity).
#[must_use]
pub fn component_to_mol_block(atoms: &[&AtomNode], bonds: &[&BondEdge]) -> String {
    let (exp_atoms, exp_bonds) = expand_component_for_export(atoms, bonds);
    expanded_component_to_mol_block(&exp_atoms, &exp_bonds)
}

fn scope_to_subscene(scene: &SceneSnapshot, scope: ExportScope<'_>) -> SceneSnapshot {
    let atoms: Vec<AtomNode> = scene
        .atoms
        .iter()
        .filter(|a| scope_includes_atom(scope, a))
        .cloned()
        .collect();
    let atom_set: HashSet<AtomId> = atoms.iter().map(|a| a.id).collect();
    let bonds: Vec<BondEdge> = scene
        .bonds
        .iter()
        .filter(|b| atom_set.contains(&b.a) && atom_set.contains(&b.b))
        .cloned()
        .collect();
    SceneSnapshot {
        atoms,
        bonds,
        next_atom_id: scene.next_atom_id,
        next_bond_id: scene.next_bond_id,
        next_molecule_seq: scene.next_molecule_seq,
        ..SceneSnapshot::empty()
    }
}

/// Export the entire scene or an arbitrary [`ExportScope`] as an MDL V2000 `.mol` string.
#[must_use]
pub fn export_scene_mol_v2000_scoped(scene: &SceneSnapshot, scope: ExportScope<'_>) -> String {
    let atoms: Vec<&AtomNode> = scene
        .atoms
        .iter()
        .filter(|a| scope_includes_atom(scope, a))
        .collect();
    let atom_set: HashSet<AtomId> = atoms.iter().map(|a| a.id).collect();
    let bonds: Vec<&BondEdge> = scene
        .bonds
        .iter()
        .filter(|b| atom_set.contains(&b.a) && atom_set.contains(&b.b))
        .collect();
    component_to_mol_block(&atoms, &bonds)
}

/// Export the entire scene (or a molecule subset) as an MDL V2000 `.mol` string.
#[must_use]
pub fn export_scene_mol_v2000(scene: &SceneSnapshot, only_mol_id: Option<&str>) -> String {
    let scope = match only_mol_id {
        Some(id) => ExportScope::Molecule(id),
        None => ExportScope::All,
    };
    export_scene_mol_v2000_scoped(scene, scope)
}

/// Compute pure-Rust isomeric SMILES via `snapchem-web-ui::chem_naming` for an [`ExportScope`],
/// expanding abbreviated labels and preserving stereochemistry & isotopes.
#[must_use]
pub fn export_scene_smiles_scoped(scene: &SceneSnapshot, scope: ExportScope<'_>) -> String {
    let sub = scope_to_subscene(scene, scope);
    let by_id: HashMap<AtomId, &AtomNode> = sub.atoms.iter().map(|a| (a.id, a)).collect();
    let mut parts = Vec::new();
    for comp in connected_components(&sub) {
        let comp_atoms: Vec<&AtomNode> = comp
            .iter()
            .filter_map(|id| by_id.get(id).copied())
            .collect();
        if comp_atoms.is_empty() {
            continue;
        }
        let comp_set: HashSet<AtomId> = comp.iter().copied().collect();
        let comp_bonds: Vec<&BondEdge> = sub
            .bonds
            .iter()
            .filter(|b| comp_set.contains(&b.a) && comp_set.contains(&b.b))
            .collect();
        let (exp_atoms, exp_bonds) = expand_component_for_export(&comp_atoms, &comp_bonds);
        let (atom_inputs, bond_inputs) = component_to_atom_bond_inputs(&exp_atoms, &exp_bonds);
        let analysis = analyze_molecule(atom_inputs, bond_inputs);
        if !analysis.smiles.is_empty() {
            parts.push(analysis.smiles);
        }
    }
    parts.join(".")
}

/// Compute pure-Rust SMILES via `snapchem-web-ui::chem_naming` for a whole scene or one molecule.
#[must_use]
pub fn export_scene_smiles(scene: &SceneSnapshot, only_mol_id: Option<&str>) -> String {
    let scope = match only_mol_id {
        Some(id) => ExportScope::Molecule(id),
        None => ExportScope::All,
    };
    export_scene_smiles_scoped(scene, scope)
}

/// Standard publication dark-zinc stroke hex used for light-mode PNG exports.
pub const PNG_EXPORT_STROKE_HEX: &str = "#18181b";

/// Scope restricting which scene objects are rendered into an exported SVG.
#[derive(Debug, Clone, Copy)]
pub enum ExportScope<'a> {
    All,
    Molecule(&'a str),
    Selection {
        atom_ids: &'a HashSet<AtomId>,
        text_ids: &'a HashSet<String>,
    },
}

/// Resolve the export scope for UI/clipboard export: explicit molecule first, then non-empty selection, else full scene.
#[must_use]
pub fn resolve_svg_export_scope<'a>(
    only_mol_id: Option<&'a str>,
    selected_atoms: &'a HashSet<AtomId>,
    selected_texts: &'a HashSet<String>,
) -> ExportScope<'a> {
    if let Some(mid) = only_mol_id {
        ExportScope::Molecule(mid)
    } else if !selected_atoms.is_empty() || !selected_texts.is_empty() {
        ExportScope::Selection {
            atom_ids: selected_atoms,
            text_ids: selected_texts,
        }
    } else {
        ExportScope::All
    }
}

fn scope_includes_atom(scope: ExportScope<'_>, atom: &AtomNode) -> bool {
    match scope {
        ExportScope::All => true,
        ExportScope::Molecule(id) => atom.molecule_id.as_str() == id,
        ExportScope::Selection { atom_ids, .. } => atom_ids.contains(&atom.id),
    }
}

fn scope_includes_text(scope: ExportScope<'_>, text: &TextNode) -> bool {
    match scope {
        ExportScope::All => true,
        ExportScope::Molecule(_) => false,
        ExportScope::Selection { text_ids, .. } => text_ids.contains(&text.id),
    }
}

fn compute_svg_bounds_with_shapes<'a>(
    scene: &'a SceneSnapshot,
    cache: &RenderCache,
    scope: ExportScope<'a>,
    arrow_filter: Option<&HashSet<String>>,
    rect_filter: Option<&HashSet<String>>,
) -> ([f64; 4], HashSet<AtomId>) {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    let mut atom_ids = HashSet::new();
    for a in &scene.atoms {
        if !scope_includes_atom(scope, a) {
            continue;
        }
        atom_ids.insert(a.id);
        let clip = cache
            .atom_clip_rects
            .get(&a.id)
            .copied()
            .unwrap_or([-6.0, -6.0, 6.0, 6.0]);
        min_x = min_x.min(a.x + clip[0]);
        min_y = min_y.min(a.y + clip[1]);
        max_x = max_x.max(a.x + clip[2]);
        max_y = max_y.max(a.y + clip[3]);
        if let Some(chg) = cache.placed_charges.get(&a.id) {
            min_x = min_x.min(chg.bbox[0] - 1.0);
            min_y = min_y.min(chg.bbox[1] - 1.0);
            max_x = max_x.max(chg.bbox[2] + 1.0);
            max_y = max_y.max(chg.bbox[3] + 1.0);
        }
    }
    let include_arrows = match scope {
        ExportScope::All => true,
        ExportScope::Molecule(_) => false,
        ExportScope::Selection { .. } => arrow_filter.is_some_and(|s| !s.is_empty()),
    };
    if include_arrows {
        for r in &scene.arrows {
            if matches!(scope, ExportScope::Selection { .. })
                && !arrow_filter.is_some_and(|s| s.contains(&r.id))
            {
                continue;
            }
            min_x = min_x.min(r.x1.min(r.x2) - 8.0);
            min_y = min_y.min(r.y1.min(r.y2) - 8.0);
            max_x = max_x.max(r.x1.max(r.x2) + 8.0);
            max_y = max_y.max(r.y1.max(r.y2) + 8.0);
        }
    }
    let include_rects = match scope {
        ExportScope::All => true,
        ExportScope::Molecule(_) => false,
        ExportScope::Selection { .. } => rect_filter.is_some_and(|s| !s.is_empty()),
    };
    if include_rects {
        for r in &scene.rects {
            if matches!(scope, ExportScope::Selection { .. })
                && !rect_filter.is_some_and(|s| s.contains(&r.id))
            {
                continue;
            }
            let rx0 = r.x.min(r.x + r.width);
            let rx1 = r.x.max(r.x + r.width);
            let ry0 = r.y.min(r.y + r.height);
            let ry1 = r.y.max(r.y + r.height);
            let top_pad = if r.label.as_deref().is_some_and(|s| !s.trim().is_empty()) {
                18.0
            } else {
                4.0
            };
            min_x = min_x.min(rx0 - 4.0);
            min_y = min_y.min(ry0 - top_pad);
            max_x = max_x.max(rx1 + 4.0);
            max_y = max_y.max(ry1 + 4.0);
        }
    }
    for t in &scene.texts {
        if !scope_includes_text(scope, t) {
            continue;
        }
        let (tw, th) = cache.text_boxes.get(&t.id).map_or_else(
            || estimate_text_box_size_styled(&t.content, t.font_size.unwrap_or(16.0), t.bold),
            |tb| (tb.width, tb.height),
        );
        min_x = min_x.min(t.x);
        min_y = min_y.min(t.y);
        max_x = max_x.max(t.x + tw);
        max_y = max_y.max(t.y + th);
    }
    if !min_x.is_finite() {
        return ([0.0, 0.0, 120.0, 80.0], atom_ids);
    }
    ([min_x, min_y, max_x, max_y], atom_ids)
}

#[allow(clippy::too_many_arguments)]
fn write_svg_bond(
    svg: &mut String,
    bond: &BondEdge,
    idx: usize,
    a1: &AtomNode,
    a2: &AtomNode,
    cache: &RenderCache,
    esc_bond: &str,
    style: &EditorStyleSettings,
) {
    let (r1, r2) = if let Some(slice) = cache.bond_clips.get(idx * 8..(idx + 1) * 8) {
        (
            [slice[0], slice[1], slice[2], slice[3]],
            [slice[4], slice[5], slice[6], slice[7]],
        )
    } else {
        (
            cache
                .atom_clip_rects
                .get(&bond.a)
                .copied()
                .unwrap_or([0.0; 4]),
            cache
                .atom_clip_rects
                .get(&bond.b)
                .copied()
                .unwrap_or([0.0; 4]),
        )
    };
    let shape = bond_to_v3_shape(bond);
    let orient = cache.bond_orients.get(idx).copied().unwrap_or(2);
    let ends = cache.bond_ends.get(idx).copied().unwrap_or_else(|| {
        let d1 = cache.adj.get(&bond.a).map_or(0, Vec::len);
        let d2 = cache.adj.get(&bond.b).map_or(0, Vec::len);
        u32::from(d1 <= 1) | if d2 <= 1 { 2 } else { 0 }
    });

    if matches!(shape, 0 | 1 | 2 | 6) {
        let strokes = compute_styled_bond_strokes(&BondGeometrySpec {
            x1: a1.x,
            y1: a1.y,
            x2: a2.x,
            y2: a2.y,
            shape,
            orient,
            ends,
            spacing: style.bond_spacing_px,
            shortening: style.double_bond_shortening,
            r1,
            r2,
        });
        for s in strokes {
            let _ = write!(
                svg,
                r#"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}"/>"#,
                s.x1, s.y1, s.x2, s.y2
            );
        }
        return;
    }

    let Some((x1, y1, x2, y2)) =
        compute_wedge_or_hash_endpoints(a1.x, a1.y, a2.x, a2.y, style.bond_wedge_px, r1, r2)
    else {
        return;
    };
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = dx.hypot(dy);
    if !len.is_finite() || len < 1e-4 {
        return;
    }
    let nx = -dy / len;
    let ny = dx / len;
    let wedge_half = style.bond_wedge_px * 0.5;
    match shape {
        3 => {
            let _ = write!(
                svg,
                r#"<polygon points="{x1:.2},{y1:.2} {:.2},{:.2} {:.2},{:.2}" fill="{esc_bond}" stroke="none"/>"#,
                x2 + nx * wedge_half,
                y2 + ny * wedge_half,
                x2 - nx * wedge_half,
                y2 - ny * wedge_half,
            );
        }
        4 => {
            let steps = (len / 3.5).round().max(3.0) as usize;
            for s in 0..=steps {
                let t = s as f64 / steps as f64;
                let w = wedge_half * (0.15 + 0.85 * t);
                let mx = x1 + dx * t;
                let my = y1 + dy * t;
                let _ = write!(
                    svg,
                    r#"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}"/>"#,
                    mx - nx * w,
                    my - ny * w,
                    mx + nx * w,
                    my + ny * w
                );
            }
        }
        5 => {
            let steps = ((len / 2.0).floor().max(30.0)) as usize;
            let _ = write!(svg, r#"<polyline points=""#);
            for s in 0..=steps {
                let t = s as f64 / steps as f64;
                let d = t * len;
                let amp = (d / (2.5 * 3.5) * std::f64::consts::TAU).sin()
                    * (style.bond_wedge_px * 0.7)
                    * (0.3 + 0.7 * t);
                if s > 0 {
                    svg.push(' ');
                }
                let _ = write!(
                    svg,
                    "{:.2},{:.2}",
                    x1 + (dx / len) * d + nx * amp,
                    y1 + (dy / len) * d + ny * amp
                );
            }
            svg.push_str(r#""/>"#);
        }
        _ => {
            let _ = write!(
                svg,
                r#"<line x1="{x1:.2}" y1="{y1:.2}" x2="{x2:.2}" y2="{y2:.2}"/>"#
            );
        }
    }
}

fn write_svg_visual_rects(
    svg: &mut String,
    scene: &SceneSnapshot,
    default_stroke: &str,
    rect_filter: Option<&HashSet<String>>,
) {
    let esc_font = xml_escape(ATOM_FONT_FAMILY);
    for rect in &scene.rects {
        if let Some(ids) = rect_filter {
            if !ids.contains(&rect.id) {
                continue;
            }
        }
        let rx = rect.x.min(rect.x + rect.width);
        let ry = rect.y.min(rect.y + rect.height);
        let rw = rect.width.abs();
        let rh = rect.height.abs();
        let stroke = rect
            .stroke
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(default_stroke);
        let fill = rect
            .fill
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("none");
        let sw = rect.stroke_width.unwrap_or(1.5).max(0.5);
        let dash = if rect.dashed {
            r#" stroke-dasharray="6 4""#
        } else {
            ""
        };
        let fill_opacity_attr = if fill != "none"
            && !fill.trim_start().starts_with("rgba(")
            && !fill.trim_start().starts_with("hsla(")
        {
            r#" fill-opacity="0.14""#
        } else {
            ""
        };
        let esc_stroke = xml_escape(stroke);
        let esc_fill = xml_escape(fill);
        let _ = write!(
            svg,
            r#"<rect x="{rx:.2}" y="{ry:.2}" width="{rw:.2}" height="{rh:.2}" rx="4" fill="{esc_fill}"{fill_opacity_attr} stroke="{esc_stroke}" stroke-width="{sw:.2}"{dash}/>"#
        );
        if let Some(lbl) = rect
            .label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let esc_lbl = xml_escape(lbl);
            let _ = write!(
                svg,
                r#"<text x="{rx:.2}" y="{:.2}" fill="{esc_stroke}" font-family="{esc_font}" font-size="12" font-weight="600">{esc_lbl}</text>"#,
                ry - 4.0
            );
        }
    }
}

fn write_svg_arrows(
    svg: &mut String,
    scene: &SceneSnapshot,
    bond_color: &str,
    arrow_filter: Option<&HashSet<String>>,
    style: &EditorStyleSettings,
) {
    let (def_head_len, def_head_w) = style.arrow_head_size.dimensions();
    for r in &scene.arrows {
        if let Some(ids) = arrow_filter {
            if !ids.contains(&r.id) {
                continue;
            }
        }
        let dx = r.x2 - r.x1;
        let dy = r.y2 - r.y1;
        let len = dx.hypot(dy);
        if len > 1e-4 {
            let stroke = r
                .stroke
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(bond_color);
            let fill = r
                .fill
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(stroke);
            let sw = r
                .stroke_width
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(2.0);
            let head_len = r
                .pointer_length
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(def_head_len)
                .max(sw * 2.8)
                .min(len);
            let head_half_w = r
                .pointer_width
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(def_head_w)
                .max(sw * 2.4)
                * 0.5;
            let esc_stroke = xml_escape(stroke);
            let esc_fill = xml_escape(fill);
            let ux = dx / len;
            let uy = dy / len;
            let nx = -uy;
            let ny = ux;
            let shaft_trim = (head_len * 0.85).min(len);
            let sx2 = r.x2 - ux * shaft_trim;
            let sy2 = r.y2 - uy * shaft_trim;
            let hx = r.x2 - ux * head_len;
            let hy = r.y2 - uy * head_len;
            if len > shaft_trim + 0.5 {
                let _ = write!(
                    svg,
                    r#"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="{esc_stroke}" stroke-width="{sw:.2}" stroke-linecap="butt"/>"#,
                    r.x1, r.y1, sx2, sy2,
                );
            }
            let _ = write!(
                svg,
                r#"<polygon points="{:.2},{:.2} {:.2},{:.2} {:.2},{:.2}" fill="{esc_fill}" stroke="none"/>"#,
                r.x2,
                r.y2,
                hx + nx * head_half_w,
                hy + ny * head_half_w,
                hx - nx * head_half_w,
                hy - ny * head_half_w,
            );
        }
    }
}

fn write_svg_text_runs(
    svg: &mut String,
    runs: &[ParsedLabelRun],
    has_charge_sup: bool,
    atom_font_size: f64,
) {
    let sub_size = atom_font_size * SUBSCRIPT_FONT_RATIO;
    let sup_size = atom_font_size * SUPERSCRIPT_FONT_RATIO;
    let charge_dx = atom_font_size * CHARGE_KERN_X_RATIO;
    let charge_idx = has_charge_sup.then(|| runs.len().saturating_sub(1));
    let mut cur_dy = 0.0_f64;
    for (r_idx, run) in runs.iter().enumerate() {
        let target_dy = match run.kind {
            LabelRunKind::Normal => 0.0,
            LabelRunKind::Subscript => atom_font_size * SUBSCRIPT_DY_RATIO,
            LabelRunKind::Superscript => atom_font_size * SUPERSCRIPT_DY_RATIO,
        };
        let delta = target_dy - cur_dy;
        cur_dy = target_dy;
        let escaped = xml_escape(&run.text);
        let is_charge = Some(r_idx) == charge_idx;
        if run.kind == LabelRunKind::Normal && delta.abs() < 1e-4 {
            svg.push_str(&escaped);
        } else {
            let mut attrs = String::new();
            match run.kind {
                LabelRunKind::Subscript => {
                    let _ = write!(attrs, r#" font-size="{sub_size:.1}""#);
                }
                LabelRunKind::Superscript => {
                    let _ = write!(attrs, r#" font-size="{sup_size:.1}""#);
                }
                LabelRunKind::Normal => {}
            }
            if is_charge && charge_dx.abs() >= 1e-4 {
                let _ = write!(attrs, r#" dx="{charge_dx:.2}""#);
            }
            if delta.abs() >= 1e-4 {
                let _ = write!(attrs, r#" dy="{delta:.2}""#);
            }
            let _ = write!(svg, "<tspan{attrs}>{escaped}</tspan>");
        }
    }
}

fn write_svg_atom_label(
    svg: &mut String,
    atom: &AtomNode,
    lbl: &PlacedAtomLabel,
    is_dark: bool,
    bond_color: &str,
    style: &EditorStyleSettings,
) {
    let parsed_lines = split_atom_label_lines(&atom.element, &lbl.display_text, 0);
    if parsed_lines.is_empty() {
        return;
    }
    let font_size = style.atom_font_size_px;
    let weight = style.label_weight;
    let est = estimate_anchored_label_layout(
        &atom.element,
        &lbl.display_text,
        0,
        lbl.anchor_right,
        font_size,
    );
    let color = if style.use_cpk_colors {
        cpk_color(&atom.element, is_dark)
    } else {
        bond_color
    };
    let esc_color = xml_escape(color);
    let esc_font = xml_escape(ATOM_FONT_FAMILY);
    let anchor_x = atom.x + lbl.dx;
    let anchor_y = atom.y + lbl.dy;

    if parsed_lines.len() == 1 {
        let pline = &parsed_lines[0];
        let (rel_start_x, total_w) = if lbl.total_w > 0.0 {
            (lbl.rel_start_x, lbl.total_w)
        } else {
            (est.rel_start_x, est.total_w)
        };
        let is_plain_sym =
            pline.body_text == lbl.element && !pline.has_leading_iso && !pline.has_charge_sup;
        let (x_pos, text_anchor) = if is_plain_sym {
            (anchor_x, "middle")
        } else if lbl.anchor_right && !pline.has_charge_sup {
            (anchor_x + rel_start_x + total_w, "end")
        } else {
            (anchor_x + rel_start_x, "start")
        };
        let _ = write!(
            svg,
            r#"<text x="{x_pos:.2}" y="{anchor_y:.2}" fill="{esc_color}" font-family="{esc_font}" font-size="{font_size:.1}" font-weight="{weight}" text-anchor="{text_anchor}" dominant-baseline="central">"#
        );
        write_svg_text_runs(svg, &pline.runs, pline.has_charge_sup, font_size);
        svg.push_str("</text>");
        return;
    }

    for (pline, pos_line) in parsed_lines.iter().zip(&est.lines) {
        let line_y = anchor_y + pos_line.y_offset;
        let (x_pos, text_anchor) = if !pline.has_leading_iso && !pline.has_charge_sup {
            (anchor_x, "middle")
        } else {
            (anchor_x + pos_line.start_x, "start")
        };
        let _ = write!(
            svg,
            r#"<text x="{x_pos:.2}" y="{line_y:.2}" fill="{esc_color}" font-family="{esc_font}" font-size="{font_size:.1}" font-weight="{weight}" text-anchor="{text_anchor}" dominant-baseline="central">"#
        );
        write_svg_text_runs(svg, &pline.runs, pline.has_charge_sup, font_size);
        svg.push_str("</text>");
    }
}

fn write_svg_placed_charge(
    svg: &mut String,
    atom: &AtomNode,
    chg: &crate::render_cache::PlacedCharge,
    is_dark: bool,
    bond_color: &str,
    style: &EditorStyleSettings,
) {
    let color = if style.use_cpk_colors {
        cpk_color(&atom.element, is_dark)
    } else {
        bond_color
    };
    let esc_color = xml_escape(color);
    let esc_font = xml_escape(ATOM_FONT_FAMILY);
    let esc_text = xml_escape(&chg.text);
    let font_size = style.atom_font_size_px;
    let weight = style.label_weight;
    if chg.circled && chg.charge.unsigned_abs() == 1 {
        let badge_size = font_size * 0.78;
        let radius = badge_size * 0.45;
        let _ = write!(
            svg,
            r#"<circle cx="{:.2}" cy="{:.2}" r="{radius:.2}" fill="none" stroke="{esc_color}" stroke-width="1.2"/>"#,
            chg.x, chg.y
        );
        let glyph_size = badge_size * 0.85;
        let _ = write!(
            svg,
            r#"<text x="{:.2}" y="{:.2}" fill="{esc_color}" font-family="{esc_font}" font-size="{glyph_size:.1}" font-weight="{weight}" text-anchor="middle" dominant-baseline="central">{esc_text}</text>"#,
            chg.x, chg.y
        );
    } else {
        let sup_size = (font_size * SUPERSCRIPT_FONT_RATIO).max(7.5);
        let _ = write!(
            svg,
            r#"<text x="{:.2}" y="{:.2}" fill="{esc_color}" font-family="{esc_font}" font-size="{sup_size:.1}" font-weight="{weight}" text-anchor="middle" dominant-baseline="central">{esc_text}</text>"#,
            chg.x, chg.y
        );
    }
}

fn write_svg_texts(
    svg: &mut String,
    scene: &SceneSnapshot,
    bond_color: &str,
    scope: ExportScope<'_>,
    style: &EditorStyleSettings,
) {
    for t in &scene.texts {
        if !scope_includes_text(scope, t) {
            continue;
        }
        let size = t
            .font_size
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(style.text_font_size_px);
        let family = t
            .font_family
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&style.text_font_family);
        let fill = t
            .fill
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or(style.text_color.as_deref())
            .unwrap_or(bond_color);
        let weight_attr = if t.bold { r#" font-weight="bold""# } else { "" };
        let style_attr = if t.italic {
            r#" font-style="italic""#
        } else {
            ""
        };
        let deco_attr = if t.underline {
            r#" text-decoration="underline""#
        } else {
            ""
        };
        let _ = write!(
            svg,
            r#"<text x="{:.2}" y="{:.2}" fill="{}" font-family="{}" font-size="{size:.1}"{weight_attr}{style_attr}{deco_attr}>"#,
            t.x,
            t.y + size * 0.85,
            xml_escape(fill),
            xml_escape(family),
        );
        for (idx, line) in t.content.split('\n').enumerate() {
            if idx == 0 {
                svg.push_str(&xml_escape(line));
            } else {
                let _ = write!(
                    svg,
                    r#"<tspan x="{:.2}" dy="{:.2}">{}</tspan>"#,
                    t.x,
                    size * 1.2,
                    xml_escape(line)
                );
            }
        }
        svg.push_str("</text>");
    }
}

#[must_use]
fn scope_includes_stereo(
    scope: ExportScope<'_>,
    st: &crate::render_cache::PlacedStereoLabel,
    atom_ids: &HashSet<AtomId>,
    scene: &SceneSnapshot,
) -> bool {
    if matches!(scope, ExportScope::All) {
        return true;
    }
    if let Some(aid) = st.atom_id {
        return atom_ids.contains(&aid);
    }
    if let Some(bid) = st.bond_id {
        return scene
            .bonds
            .iter()
            .find(|b| b.id == bid)
            .is_some_and(|b| atom_ids.contains(&b.a) && atom_ids.contains(&b.b));
    }
    false
}

fn write_svg_stereo_labels(
    svg: &mut String,
    scene: &SceneSnapshot,
    cache: &RenderCache,
    atom_ids: &HashSet<AtomId>,
    scope: ExportScope<'_>,
    is_dark: bool,
) {
    let color = if is_dark { "#93c5fd" } else { "#1d4ed8" };
    for st in &cache.placed_stereo_labels {
        if !scope_includes_stereo(scope, st, atom_ids, scene) {
            continue;
        }
        let _ = write!(
            svg,
            r#"<text x="{:.2}" y="{:.2}" fill="{color}" stroke="{color}" stroke-width="0.45" stroke-linejoin="round" paint-order="stroke fill" font-family="{}" font-style="italic" font-weight="700" font-size="11.5" text-anchor="middle" dominant-baseline="central">{}</text>"#,
            st.x,
            st.y,
            xml_escape(ATOM_FONT_FAMILY),
            xml_escape(&st.label),
        );
    }
}

#[derive(Clone, Copy, Default)]
struct ShapeExportFilter<'a> {
    arrows: Option<&'a HashSet<String>>,
    rects: Option<&'a HashSet<String>>,
    show_stereo_labels: bool,
    style: Option<&'a EditorStyleSettings>,
}

fn export_scene_svg_internal(
    scene: &SceneSnapshot,
    cache: &RenderCache,
    is_dark: bool,
    bond_color: &str,
    bg_color: &str,
    scope: ExportScope<'_>,
    filters: ShapeExportFilter<'_>,
) -> String {
    let default_style = EditorStyleSettings::default();
    let style = filters.style.unwrap_or(&default_style);
    let ([mut min_x, mut min_y, mut max_x, mut max_y], atom_ids) =
        compute_svg_bounds_with_shapes(scene, cache, scope, filters.arrows, filters.rects);
    if filters.show_stereo_labels {
        for st in &cache.placed_stereo_labels {
            if scope_includes_stereo(scope, st, &atom_ids, scene) {
                min_x = min_x.min(st.x - st.width * 0.5 - 2.0);
                min_y = min_y.min(st.y - st.height * 0.5 - 2.0);
                max_x = max_x.max(st.x + st.width * 0.5 + 2.0);
                max_y = max_y.max(st.y + st.height * 0.5 + 2.0);
            }
        }
    }
    let pad = 20.0;
    let vx = min_x - pad;
    let vy = min_y - pad;
    let vw = (max_x - min_x + pad * 2.0).max(40.0);
    let vh = (max_y - min_y + pad * 2.0).max(40.0);

    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vx:.2} {vy:.2} {vw:.2} {vh:.2}" width="{vw:.0}" height="{vh:.0}">"#,
    );
    if !bg_color.is_empty() && !bg_color.eq_ignore_ascii_case("transparent") {
        let _ = write!(
            svg,
            r#"<rect x="{vx:.2}" y="{vy:.2}" width="{vw:.2}" height="{vh:.2}" fill="{}"/>"#,
            xml_escape(bg_color)
        );
    }

    let include_rects = match scope {
        ExportScope::All => true,
        ExportScope::Molecule(_) => false,
        ExportScope::Selection { .. } => filters.rects.is_some_and(|s| !s.is_empty()),
    };
    if include_rects {
        write_svg_visual_rects(
            &mut svg,
            scene,
            bond_color,
            matches!(scope, ExportScope::Selection { .. })
                .then_some(filters.rects)
                .flatten(),
        );
    }

    let by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();
    let esc_bond = xml_escape(bond_color);
    let _ = write!(
        svg,
        r#"<g stroke="{esc_bond}" stroke-width="{:.2}" stroke-linecap="round" stroke-linejoin="round" fill="none">"#,
        style.bond_thickness_px
    );
    for (idx, bond) in scene.bonds.iter().enumerate() {
        if atom_ids.contains(&bond.a) && atom_ids.contains(&bond.b) {
            if let (Some(&a1), Some(&a2)) = (by_id.get(&bond.a), by_id.get(&bond.b)) {
                write_svg_bond(&mut svg, bond, idx, a1, a2, cache, &esc_bond, style);
            }
        }
    }
    let include_arrows = match scope {
        ExportScope::All => true,
        ExportScope::Molecule(_) => false,
        ExportScope::Selection { .. } => filters.arrows.is_some_and(|s| !s.is_empty()),
    };
    if include_arrows {
        write_svg_arrows(
            &mut svg,
            scene,
            bond_color,
            matches!(scope, ExportScope::Selection { .. })
                .then_some(filters.arrows)
                .flatten(),
            style,
        );
    }
    svg.push_str("</g>");

    for a in &scene.atoms {
        if atom_ids.contains(&a.id) {
            if let Some(lbl) = cache.formatted_labels.get(&a.id) {
                write_svg_atom_label(&mut svg, a, lbl, is_dark, bond_color, style);
            }
            if let Some(chg) = cache.placed_charges.get(&a.id) {
                write_svg_placed_charge(&mut svg, a, chg, is_dark, bond_color, style);
            }
        }
    }
    if filters.show_stereo_labels {
        write_svg_stereo_labels(&mut svg, scene, cache, &atom_ids, scope, is_dark);
    }
    write_svg_texts(&mut svg, scene, bond_color, scope, style);
    svg.push_str("</svg>");
    svg
}

/// Export the scene restricted to `scope` as a crisp, self-contained vector SVG string.
/// Omits the background `<rect>` when `bg_color` is empty or `"transparent"`.
#[must_use]
pub fn export_scene_svg_scoped(
    scene: &SceneSnapshot,
    cache: &RenderCache,
    is_dark: bool,
    bond_color: &str,
    bg_color: &str,
    scope: ExportScope<'_>,
) -> String {
    export_scene_svg_internal(
        scene,
        cache,
        is_dark,
        bond_color,
        bg_color,
        scope,
        ShapeExportFilter::default(),
    )
}

/// Export the scene restricted to `scope` as a vector SVG, optionally embedding bold `(R)`/`(S)`/`(E)`/`(Z)` stereo labels.
#[must_use]
pub fn export_scene_svg_with_stereo(
    scene: &SceneSnapshot,
    cache: &RenderCache,
    is_dark: bool,
    bond_color: &str,
    bg_color: &str,
    scope: ExportScope<'_>,
    show_stereo_labels: bool,
) -> String {
    export_scene_svg_internal(
        scene,
        cache,
        is_dark,
        bond_color,
        bg_color,
        scope,
        ShapeExportFilter {
            show_stereo_labels,
            ..Default::default()
        },
    )
}

/// Export the scene restricted to `scope` plus selected arrows and visual rectangles.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn export_scene_svg_with_shapes(
    scene: &SceneSnapshot,
    cache: &RenderCache,
    is_dark: bool,
    bond_color: &str,
    bg_color: &str,
    scope: ExportScope<'_>,
    selected_arrow_ids: &HashSet<String>,
    selected_rect_ids: &HashSet<String>,
) -> String {
    export_scene_svg_with_shapes_and_stereo(
        scene,
        cache,
        is_dark,
        bond_color,
        bg_color,
        scope,
        selected_arrow_ids,
        selected_rect_ids,
        false,
    )
}

/// Export the scene restricted to `scope` plus selected arrows, visual rectangles, and stereo labels.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn export_scene_svg_with_shapes_and_stereo(
    scene: &SceneSnapshot,
    cache: &RenderCache,
    is_dark: bool,
    bond_color: &str,
    bg_color: &str,
    scope: ExportScope<'_>,
    selected_arrow_ids: &HashSet<String>,
    selected_rect_ids: &HashSet<String>,
    show_stereo_labels: bool,
) -> String {
    export_scene_svg_with_shapes_stereo_and_style(
        scene,
        cache,
        is_dark,
        bond_color,
        bg_color,
        scope,
        selected_arrow_ids,
        selected_rect_ids,
        show_stereo_labels,
        &EditorStyleSettings::default(),
    )
}

/// Export the scene restricted to `scope` plus selected arrows, visual rectangles, stereo labels,
/// and live [`EditorStyleSettings`].
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn export_scene_svg_with_shapes_stereo_and_style(
    scene: &SceneSnapshot,
    cache: &RenderCache,
    is_dark: bool,
    bond_color: &str,
    bg_color: &str,
    scope: ExportScope<'_>,
    selected_arrow_ids: &HashSet<String>,
    selected_rect_ids: &HashSet<String>,
    show_stereo_labels: bool,
    style: &EditorStyleSettings,
) -> String {
    export_scene_svg_internal(
        scene,
        cache,
        is_dark,
        bond_color,
        bg_color,
        scope,
        ShapeExportFilter {
            arrows: Some(selected_arrow_ids),
            rects: Some(selected_rect_ids),
            show_stereo_labels,
            style: Some(style),
        },
    )
}

/// Export the scoped SVG using standard light-mode strokes (`#18181b`) and light-mode
/// CPK element colors on a transparent background for PNG rasterization.
#[must_use]
pub fn export_scene_png_svg(
    scene: &SceneSnapshot,
    cache: &RenderCache,
    scope: ExportScope<'_>,
) -> String {
    export_scene_svg_internal(
        scene,
        cache,
        false,
        PNG_EXPORT_STROKE_HEX,
        "",
        scope,
        ShapeExportFilter::default(),
    )
}

/// Export the scoped SVG + selected shapes using standard light-mode strokes on transparent background for PNG rasterization.
#[must_use]
pub fn export_scene_png_svg_with_shapes(
    scene: &SceneSnapshot,
    cache: &RenderCache,
    scope: ExportScope<'_>,
    selected_arrow_ids: &HashSet<String>,
    selected_rect_ids: &HashSet<String>,
) -> String {
    export_scene_png_svg_with_shapes_and_stereo(
        scene,
        cache,
        scope,
        selected_arrow_ids,
        selected_rect_ids,
        false,
    )
}

/// Export the scoped SVG + selected shapes and optional stereo labels using light-mode strokes on transparent background for PNG rasterization.
#[must_use]
pub fn export_scene_png_svg_with_shapes_and_stereo(
    scene: &SceneSnapshot,
    cache: &RenderCache,
    scope: ExportScope<'_>,
    selected_arrow_ids: &HashSet<String>,
    selected_rect_ids: &HashSet<String>,
    show_stereo_labels: bool,
) -> String {
    export_scene_png_svg_with_shapes_stereo_and_style(
        scene,
        cache,
        scope,
        selected_arrow_ids,
        selected_rect_ids,
        show_stereo_labels,
        &EditorStyleSettings::default(),
    )
}

/// Export the scoped SVG + selected shapes, stereo labels, and live [`EditorStyleSettings`]
/// using light-mode strokes on transparent background for PNG rasterization.
#[must_use]
pub fn export_scene_png_svg_with_shapes_stereo_and_style(
    scene: &SceneSnapshot,
    cache: &RenderCache,
    scope: ExportScope<'_>,
    selected_arrow_ids: &HashSet<String>,
    selected_rect_ids: &HashSet<String>,
    show_stereo_labels: bool,
    style: &EditorStyleSettings,
) -> String {
    export_scene_svg_internal(
        scene,
        cache,
        false,
        PNG_EXPORT_STROKE_HEX,
        "",
        scope,
        ShapeExportFilter {
            arrows: Some(selected_arrow_ids),
            rects: Some(selected_rect_ids),
            show_stereo_labels,
            style: Some(style),
        },
    )
}

/// Export the scene (or one molecule) as a crisp, self-contained vector SVG string.
#[must_use]
pub fn export_scene_svg(
    scene: &SceneSnapshot,
    cache: &RenderCache,
    is_dark: bool,
    bond_color: &str,
    bg_color: &str,
    only_mol_id: Option<&str>,
) -> String {
    let scope = match only_mol_id {
        Some(id) => ExportScope::Molecule(id),
        None => ExportScope::All,
    };
    export_scene_svg_scoped(scene, cache, is_dark, bond_color, bg_color, scope)
}

/// Export all connected components (or an [`ExportScope`]) as a `$$$$`-delimited
/// MDL SDF document with expanded labels, isomeric SMILES, and `SNAPCHEM_OFFSET_X` / `SNAPCHEM_OFFSET_Y`
/// relative positioning data fields matching SnapDraw.
#[must_use]
pub fn export_scene_sdf_scoped(scene: &SceneSnapshot, scope: ExportScope<'_>) -> String {
    let sub = scope_to_subscene(scene, scope);
    let by_id: HashMap<AtomId, &AtomNode> = sub.atoms.iter().map(|a| (a.id, a)).collect();
    struct SdfRecord {
        mol_block: String,
        formula: String,
        mw: f64,
        smiles: String,
        cx: f64,
        cy: f64,
    }
    let mut records: Vec<SdfRecord> = Vec::new();

    for comp in connected_components(&sub) {
        let comp_atoms: Vec<&AtomNode> = comp
            .iter()
            .filter_map(|id| by_id.get(id))
            .copied()
            .collect();
        if comp_atoms.is_empty() {
            continue;
        }
        let comp_set: HashSet<AtomId> = comp.iter().copied().collect();
        let comp_bonds: Vec<&BondEdge> = sub
            .bonds
            .iter()
            .filter(|b| comp_set.contains(&b.a) && comp_set.contains(&b.b))
            .collect();

        let props = compute_component_properties(&sub, &comp);
        let (exp_atoms, exp_bonds) = expand_component_for_export(&comp_atoms, &comp_bonds);
        let (atom_inputs, bond_inputs) = component_to_atom_bond_inputs(&exp_atoms, &exp_bonds);
        let analysis = analyze_molecule(atom_inputs, bond_inputs);

        let cx = comp_atoms.iter().map(|a| a.x).sum::<f64>() / comp_atoms.len() as f64;
        let cy = comp_atoms.iter().map(|a| a.y).sum::<f64>() / comp_atoms.len() as f64;
        let mol_block = expanded_component_to_mol_block(&exp_atoms, &exp_bonds);
        records.push(SdfRecord {
            mol_block,
            formula: props.formula,
            mw: props.molecular_weight,
            smiles: analysis.smiles,
            cx,
            cy,
        });
    }

    if records.is_empty() {
        return String::new();
    }

    let group_cx = records.iter().map(|r| r.cx).sum::<f64>() / records.len() as f64;
    let group_cy = records.iter().map(|r| r.cy).sum::<f64>() / records.len() as f64;

    let mut out = String::new();
    for (idx, rec) in records.into_iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let ox = rec.cx - group_cx;
        let oy = rec.cy - group_cy;
        let _ = writeln!(
            out,
            "{}\n> <Formula>\n{}\n\n> <MolecularWeight>\n{:.4}\n\n> <SMILES>\n{}\n\n> <SNAPCHEM_OFFSET_X>\n{ox:.4}\n\n> <SNAPCHEM_OFFSET_Y>\n{oy:.4}\n\n$$$$",
            rec.mol_block, rec.formula, rec.mw, rec.smiles
        );
    }
    out
}

/// Export all connected components (or a single `only_mol_id`) as a `$$$$`-delimited
/// MDL SDF document with `SNAPCHEM_OFFSET_X` / `SNAPCHEM_OFFSET_Y` relative positioning
/// data fields matching SnapDraw.
#[must_use]
pub fn export_scene_sdf(scene: &SceneSnapshot, only_mol_id: Option<&str>) -> String {
    let scope = match only_mol_id {
        Some(id) => ExportScope::Molecule(id),
        None => ExportScope::All,
    };
    export_scene_sdf_scoped(scene, scope)
}

fn cdxml_fmt(v: f64) -> String {
    if v.is_finite() {
        format!("{v:.2}")
    } else {
        "0.00".to_owned()
    }
}

fn resolve_cdxml_atom(atom: &AtomNode) -> (u8, Option<&str>, Option<u32>) {
    let raw = atom
        .label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(atom.element.as_str());
    let upper = raw.to_ascii_uppercase();
    if upper == "D" {
        return (1, Some("D"), Some(atom.isotope.unwrap_or(2)));
    }
    if upper == "T" {
        return (1, Some("T"), Some(atom.isotope.unwrap_or(3)));
    }
    if atom.label.is_none() || (is_element_symbol(raw) && atom.element == raw) {
        let num = element_by_symbol(raw)
            .or_else(|| element_by_symbol(&atom.element))
            .map_or(6, |e| e.atomic_number);
        return (num, None, atom.isotope);
    }
    let derived = derive_element_from_label(raw);
    let num = element_by_symbol(derived)
        .or_else(|| element_by_symbol(&atom.element))
        .map_or(6, |e| e.atomic_number);
    (num, Some(raw), atom.isotope)
}

fn cdxml_bond_attrs(bond: &BondEdge) -> (&'static str, Option<&'static str>) {
    match (bond.order, bond.stereo) {
        (BondOrder::Single, BondStereo::Wedge) => ("1", Some("WedgeBegin")),
        (BondOrder::Single, BondStereo::Dash) => ("1", Some("WedgedHashBegin")),
        (BondOrder::Single, BondStereo::Racemic) => ("1", Some("Wavy")),
        (BondOrder::Double, BondStereo::DoubleEither) => ("2", Some("Wavy")),
        (BondOrder::Double, _) => ("2", None),
        (BondOrder::Triple, _) => ("3", None),
        (BondOrder::Single, BondStereo::DoubleEither) => ("2", Some("Wavy")),
        (BondOrder::Single, BondStereo::None) => ("1", None),
    }
}

/// Export an [`ExportScope`] (with optional selected arrow/rect filters) as a ChemDraw-compatible CDXML XML document.
pub fn export_scene_cdxml_scoped(
    scene: &SceneSnapshot,
    scope: ExportScope<'_>,
    arrow_filter: Option<&HashSet<String>>,
    rect_filter: Option<&HashSet<String>>,
) -> Result<String, String> {
    let sub = scope_to_subscene(scene, scope);
    let by_id: HashMap<AtomId, &AtomNode> = sub.atoms.iter().map(|a| (a.id, a)).collect();
    let mut fragments: Vec<(Vec<&AtomNode>, Vec<&BondEdge>)> = Vec::new();

    for comp in connected_components(&sub) {
        let comp_atoms: Vec<&AtomNode> = comp
            .iter()
            .filter_map(|id| by_id.get(id))
            .copied()
            .collect();
        if comp_atoms.is_empty() {
            continue;
        }
        let comp_set: HashSet<AtomId> = comp.iter().copied().collect();
        let comp_bonds: Vec<&BondEdge> = sub
            .bonds
            .iter()
            .filter(|b| comp_set.contains(&b.a) && comp_set.contains(&b.b))
            .collect();
        fragments.push((comp_atoms, comp_bonds));
    }

    let texts: Vec<&TextNode> = scene
        .texts
        .iter()
        .filter(|t| scope_includes_text(scope, t))
        .collect();
    let arrows: Vec<&snapdraw_core::model::ArrowNode> = match scope {
        ExportScope::All => scene.arrows.iter().collect(),
        ExportScope::Molecule(_) => Vec::new(),
        ExportScope::Selection { .. } => scene
            .arrows
            .iter()
            .filter(|r| arrow_filter.is_some_and(|set| set.contains(&r.id)))
            .collect(),
    };
    let rects: Vec<&snapdraw_core::model::VisualRectNode> = match scope {
        ExportScope::All => scene.rects.iter().collect(),
        ExportScope::Molecule(_) => Vec::new(),
        ExportScope::Selection { .. } => scene
            .rects
            .iter()
            .filter(|rect| rect_filter.is_some_and(|set| set.contains(&rect.id)))
            .collect(),
    };

    if fragments.is_empty() && texts.is_empty() && arrows.is_empty() && rects.is_empty() {
        return Err("No canvas content to export to CDXML.".to_owned());
    }

    let mut bond_len_sum = 0.0;
    let mut bond_len_count = 0usize;
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut push_pt = |x: f64, y: f64| {
        if x.is_finite() && y.is_finite() {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    };

    for (atoms, bonds) in &fragments {
        for a in atoms {
            push_pt(a.x, a.y);
        }
        for b in bonds {
            if let (Some(a1), Some(a2)) = (by_id.get(&b.a), by_id.get(&b.b)) {
                let len = (a2.x - a1.x).hypot(a2.y - a1.y);
                if len.is_finite() && len > 0.0 {
                    bond_len_sum += len;
                    bond_len_count += 1;
                }
            }
        }
    }
    for r in &arrows {
        push_pt(r.x1, r.y1);
        push_pt(r.x2, r.y2);
    }
    for rect in &rects {
        push_pt(rect.x, rect.y);
        push_pt(rect.x + rect.width, rect.y + rect.height);
    }
    for t in &texts {
        push_pt(t.x, t.y);
    }

    if !min_x.is_finite() {
        return Err("Failed to calculate CDXML bounds.".to_owned());
    }

    let avg_bond_len = if bond_len_count > 0 {
        bond_len_sum / bond_len_count as f64
    } else {
        14.4
    };
    let pad = avg_bond_len.max(10.0);
    let bbox = format!(
        "{} {} {} {}",
        cdxml_fmt(min_x - pad),
        cdxml_fmt(min_y - pad),
        cdxml_fmt(max_x + pad),
        cdxml_fmt(max_y + pad)
    );
    let bond_len_text = cdxml_fmt(avg_bond_len);

    // Reserve id="1" for <page>; allocate all children starting at 2 so every id in the XML is unique.
    let mut next_id = 2u64;
    let mut alloc_id = || -> u64 {
        let id = next_id;
        next_id += 1;
        id
    };
    let font_id = alloc_id();

    let mut lines: Vec<String> = Vec::new();
    lines.push("<?xml version=\"1.0\" encoding=\"UTF-8\"?>".to_owned());
    lines.push(
        "<!DOCTYPE CDXML SYSTEM \"https://static.chemistry.revvitycloud.com/cdxml/CDXML.dtd\">"
            .to_owned(),
    );
    lines.push(format!(
        "<CDXML CreationProgram=\"SnapDraw\" BoundingBox=\"{bbox}\" BondLength=\"{bond_len_text}\" LabelFont=\"{font_id}\" LabelSize=\"10\" LineWidth=\"0.60\" BoldWidth=\"2\" HashSpacing=\"2.50\">"
    ));
    lines.push(" <colortable>".to_owned());
    lines.push("  <color r=\"1\" g=\"1\" b=\"1\" />".to_owned());
    lines.push("  <color r=\"0\" g=\"0\" b=\"0\" />".to_owned());
    lines.push("  <color r=\"1\" g=\"0\" b=\"0\" />".to_owned());
    lines.push(" </colortable>".to_owned());
    lines.push(" <fonttable>".to_owned());
    lines.push(format!(
        "  <font id=\"{font_id}\" charset=\"iso-8859-1\" name=\"Arial\" />"
    ));
    lines.push(" </fonttable>".to_owned());
    lines.push(format!(" <page id=\"1\" BoundingBox=\"{bbox}\">"));

    for (atoms, bonds) in fragments {
        let frag_id = alloc_id();
        lines.push(format!("  <fragment id=\"{frag_id}\">"));
        let mut atom_xml_ids: HashMap<AtomId, u64> = HashMap::with_capacity(atoms.len());
        for atom in atoms {
            let xml_id = alloc_id();
            atom_xml_ids.insert(atom.id, xml_id);
            let (elem_num, label_opt, iso_opt) = resolve_cdxml_atom(atom);
            let mut node = format!(
                "   <n id=\"{xml_id}\" p=\"{} {}\" Element=\"{elem_num}\"",
                cdxml_fmt(atom.x),
                cdxml_fmt(atom.y)
            );
            if atom.charge != 0 {
                let _ = write!(node, " Charge=\"{}\"", atom.charge);
            }
            if let Some(iso) = iso_opt.filter(|&v| v != 0) {
                let _ = write!(node, " Isotope=\"{iso}\"");
            }
            if let Some(lbl) = label_opt {
                if !matches!(lbl, "D" | "T") {
                    node.push_str(" NodeType=\"Nickname\"");
                }
                node.push('>');
                lines.push(node);
                let tid = alloc_id();
                lines.push(format!(
                    "    <t id=\"{tid}\" p=\"{} {}\" Justification=\"Left\"><s font=\"{font_id}\" size=\"10\" color=\"1\">{}</s></t>",
                    cdxml_fmt(atom.x),
                    cdxml_fmt(atom.y),
                    xml_escape(lbl)
                ));
                lines.push("   </n>".to_owned());
            } else {
                node.push_str(" />");
                lines.push(node);
            }
        }
        for bond in bonds {
            let (Some(&b_id), Some(&e_id)) = (atom_xml_ids.get(&bond.a), atom_xml_ids.get(&bond.b))
            else {
                continue;
            };
            let xml_id = alloc_id();
            let (order_str, display_opt) = cdxml_bond_attrs(bond);
            let mut b_line =
                format!("   <b id=\"{xml_id}\" B=\"{b_id}\" E=\"{e_id}\" Order=\"{order_str}\"");
            if let Some(disp) = display_opt {
                let _ = write!(b_line, " Display=\"{disp}\"");
            }
            if bond.order == BondOrder::Double {
                match bond.double_orient {
                    Some(DoubleOrient::Left) => b_line.push_str(" DoublePosition=\"Left\""),
                    Some(DoubleOrient::Right) => b_line.push_str(" DoublePosition=\"Right\""),
                    _ => {}
                }
            }
            b_line.push_str(" />");
            lines.push(b_line);
        }
        lines.push("  </fragment>".to_owned());
    }

    for t in texts {
        let tid = alloc_id();
        lines.push(format!(
            "  <t id=\"{tid}\" p=\"{} {}\" InterpretChemically=\"no\">",
            cdxml_fmt(t.x),
            cdxml_fmt(t.y)
        ));
        lines.push(format!(
            "   <s font=\"{font_id}\" size=\"10\" color=\"1\">{}</s>",
            xml_escape(&t.content)
        ));
        lines.push("  </t>".to_owned());
    }

    for rect in rects {
        let rid = alloc_id();
        let rbox = format!(
            "{} {} {} {}",
            cdxml_fmt(rect.x),
            cdxml_fmt(rect.y),
            cdxml_fmt(rect.x + rect.width),
            cdxml_fmt(rect.y + rect.height),
        );
        let line_type = if rect.dashed {
            " LineType=\"Dashed\""
        } else {
            ""
        };
        lines.push(format!(
            "  <graphic id=\"{rid}\" GraphicType=\"Rectangle\" BoundingBox=\"{rbox}\"{line_type} />"
        ));
    }

    for r in arrows {
        let aid = alloc_id();
        let abox = format!(
            "{} {} {} {}",
            cdxml_fmt(r.x1.min(r.x2)),
            cdxml_fmt(r.y1.min(r.y2)),
            cdxml_fmt(r.x1.max(r.x2)),
            cdxml_fmt(r.y1.max(r.y2)),
        );
        let tail3d = format!("{} {} 0", cdxml_fmt(r.x1), cdxml_fmt(r.y1));
        let head3d = format!("{} {} 0", cdxml_fmt(r.x2), cdxml_fmt(r.y2));
        lines.push(format!(
            "  <arrow id=\"{aid}\" BoundingBox=\"{abox}\" FillType=\"None\" HeadSize=\"1000\" ArrowheadType=\"Solid\" ArrowheadHead=\"Full\" Tail3D=\"{tail3d}\" Head3D=\"{head3d}\" />"
        ));
    }

    lines.push(" </page>".to_owned());
    lines.push("</CDXML>".to_owned());
    Ok(lines.join("\n"))
}

/// Export the scene (or a single `only_mol_id` molecule) as a ChemDraw-compatible CDXML XML document
/// matching SnapDraw (`CdxmlExport.service.ts`).
pub fn export_scene_cdxml(
    scene: &SceneSnapshot,
    only_mol_id: Option<&str>,
) -> Result<String, String> {
    let scope = match only_mol_id {
        Some(id) => ExportScope::Molecule(id),
        None => ExportScope::All,
    };
    export_scene_cdxml_scoped(scene, scope, None, None)
}

/// Count `(atoms, molecules, extra_annotations)` covered by `scope` for copy/export toast feedback.
#[must_use]
pub fn count_scene_scope(scene: &SceneSnapshot, scope: ExportScope<'_>) -> (usize, usize, usize) {
    let mut atom_count = 0usize;
    let mut mols = HashSet::new();
    for a in &scene.atoms {
        if scope_includes_atom(scope, a) {
            atom_count += 1;
            mols.insert(a.molecule_id.as_str());
        }
    }
    let mol_count = if atom_count == 0 {
        0
    } else {
        mols.len().max(1)
    };
    let text_count = scene
        .texts
        .iter()
        .filter(|t| scope_includes_text(scope, t))
        .count();
    let shape_count = if matches!(scope, ExportScope::All) {
        scene.arrows.len() + scene.rects.len()
    } else {
        0
    };
    (atom_count, mol_count, text_count + shape_count)
}

/// Format a unified clipboard feedback toast, e.g. `"Copied 6 atoms (1 molecule) as SMILES"`.
#[must_use]
pub fn format_copy_toast(
    verb: &str,
    atoms: usize,
    molecules: usize,
    annotations: usize,
    format: &str,
) -> String {
    if atoms > 0 {
        let a_noun = if atoms == 1 { "atom" } else { "atoms" };
        let m_count = molecules.max(1);
        let m_noun = if m_count == 1 {
            "molecule"
        } else {
            "molecules"
        };
        format!("{verb} {atoms} {a_noun} ({m_count} {m_noun}) as {format}")
    } else if annotations > 0 {
        let x_noun = if annotations == 1 {
            "annotation"
        } else {
            "annotations"
        };
        format!("{verb} {annotations} {x_noun} as {format}")
    } else {
        format!("{verb} selection as {format}")
    }
}

/// Composable [`ChemicalCodec`] for MDL V2000 `.mol` export.
#[derive(Debug, Clone, Copy, Default)]
pub struct MolV2000Codec;

impl snapdraw_core::ChemicalCodec for MolV2000Codec {
    fn descriptor(&self) -> snapdraw_core::CodecDescriptor {
        snapdraw_core::CodecDescriptor {
            format: snapdraw_core::ChemicalFormat::MolV2000,
            label: "MDL V2000 Molfile".to_owned(),
            extension: snapdraw_core::ChemicalFormat::MolV2000
                .extension()
                .to_owned(),
            mime_type: snapdraw_core::ChemicalFormat::MolV2000
                .mime_type()
                .to_owned(),
            capabilities: snapdraw_core::CodecCapabilities {
                can_decode: true,
                can_encode: true,
            },
        }
    }

    fn decode(&self, input: &str) -> Result<SceneSnapshot, snapdraw_core::CoreError> {
        snapdraw_core::parse_mol(input)
    }

    fn encode(
        &self,
        scene: &SceneSnapshot,
        options: &snapdraw_core::EncodeOptions,
    ) -> Result<String, snapdraw_core::CoreError> {
        Ok(export_scene_mol_v2000(
            scene,
            options.only_molecule_id.as_deref(),
        ))
    }
}

/// Composable [`ChemicalCodec`] for multi-record `.sdf` import/export.
#[derive(Debug, Clone, Copy, Default)]
pub struct SdfCodec;

impl snapdraw_core::ChemicalCodec for SdfCodec {
    fn descriptor(&self) -> snapdraw_core::CodecDescriptor {
        snapdraw_core::CodecDescriptor {
            format: snapdraw_core::ChemicalFormat::Sdf,
            label: "MDL SDfile".to_owned(),
            extension: snapdraw_core::ChemicalFormat::Sdf.extension().to_owned(),
            mime_type: snapdraw_core::ChemicalFormat::Sdf.mime_type().to_owned(),
            capabilities: snapdraw_core::CodecCapabilities {
                can_decode: true,
                can_encode: true,
            },
        }
    }

    fn decode(&self, input: &str) -> Result<SceneSnapshot, snapdraw_core::CoreError> {
        snapdraw_core::parse_sdf(input)
    }

    fn encode(
        &self,
        scene: &SceneSnapshot,
        options: &snapdraw_core::EncodeOptions,
    ) -> Result<String, snapdraw_core::CoreError> {
        Ok(export_scene_sdf(scene, options.only_molecule_id.as_deref()))
    }
}

/// Composable [`ChemicalCodec`] for ChemDraw `.cdxml` XML import/export.
#[derive(Debug, Clone, Copy, Default)]
pub struct CdxmlCodec;

impl snapdraw_core::ChemicalCodec for CdxmlCodec {
    fn descriptor(&self) -> snapdraw_core::CodecDescriptor {
        snapdraw_core::CodecDescriptor {
            format: snapdraw_core::ChemicalFormat::Cdxml,
            label: "ChemDraw CDXML".to_owned(),
            extension: snapdraw_core::ChemicalFormat::Cdxml.extension().to_owned(),
            mime_type: snapdraw_core::ChemicalFormat::Cdxml.mime_type().to_owned(),
            capabilities: snapdraw_core::CodecCapabilities {
                can_decode: true,
                can_encode: true,
            },
        }
    }

    fn decode(&self, input: &str) -> Result<SceneSnapshot, snapdraw_core::CoreError> {
        snapdraw_core::parse_cdxml(input)
    }

    fn encode(
        &self,
        scene: &SceneSnapshot,
        options: &snapdraw_core::EncodeOptions,
    ) -> Result<String, snapdraw_core::CoreError> {
        export_scene_cdxml(scene, options.only_molecule_id.as_deref())
            .map_err(snapdraw_core::CoreError::InvalidInput)
    }
}

/// Composable [`ChemicalCodec`] for canonical SMILES / CXSMILES import/export.
#[derive(Debug, Clone, Copy, Default)]
pub struct SmilesCodec;

impl snapdraw_core::ChemicalCodec for SmilesCodec {
    fn descriptor(&self) -> snapdraw_core::CodecDescriptor {
        snapdraw_core::CodecDescriptor {
            format: snapdraw_core::ChemicalFormat::Smiles,
            label: "SMILES".to_owned(),
            extension: snapdraw_core::ChemicalFormat::Smiles.extension().to_owned(),
            mime_type: snapdraw_core::ChemicalFormat::Smiles.mime_type().to_owned(),
            capabilities: snapdraw_core::CodecCapabilities {
                can_decode: true,
                can_encode: true,
            },
        }
    }

    fn decode(&self, input: &str) -> Result<SceneSnapshot, snapdraw_core::CoreError> {
        snapdraw_core::parse_smiles(input)
    }

    fn encode(
        &self,
        scene: &SceneSnapshot,
        options: &snapdraw_core::EncodeOptions,
    ) -> Result<String, snapdraw_core::CoreError> {
        Ok(export_scene_smiles(
            scene,
            options.only_molecule_id.as_deref(),
        ))
    }
}

/// Composable [`ChemicalCodec`] for crisp vector SVG export.
#[derive(Debug, Clone, Copy, Default)]
pub struct SvgCodec;

impl snapdraw_core::ChemicalCodec for SvgCodec {
    fn descriptor(&self) -> snapdraw_core::CodecDescriptor {
        snapdraw_core::CodecDescriptor {
            format: snapdraw_core::ChemicalFormat::Svg,
            label: "Vector SVG".to_owned(),
            extension: snapdraw_core::ChemicalFormat::Svg.extension().to_owned(),
            mime_type: snapdraw_core::ChemicalFormat::Svg.mime_type().to_owned(),
            capabilities: snapdraw_core::CodecCapabilities {
                can_decode: false,
                can_encode: true,
            },
        }
    }

    fn encode(
        &self,
        scene: &SceneSnapshot,
        options: &snapdraw_core::EncodeOptions,
    ) -> Result<String, snapdraw_core::CoreError> {
        let cache =
            crate::render_cache::build_render_cache(scene, 0, |el, text, charge, anchor_right| {
                crate::render_cache::estimate_anchored_label_box(
                    el,
                    text,
                    charge,
                    anchor_right,
                    crate::render_cache::ATOM_FONT_SIZE,
                )
            });
        let bg = options.background_hex.as_deref().unwrap_or("#ffffff");
        let bond = options.stroke_hex.as_deref().unwrap_or("#111827");
        Ok(export_scene_svg(
            scene,
            &cache,
            options.include_theme_background,
            bond,
            bg,
            options.only_molecule_id.as_deref(),
        ))
    }
}

/// Register all built-in drawer export codecs in a [`snapdraw_core::CodecRegistry`].
pub fn register_drawer_codecs(registry: &mut snapdraw_core::CodecRegistry) {
    registry.register(std::sync::Arc::new(MolV2000Codec));
    registry.register(std::sync::Arc::new(SdfCodec));
    registry.register(std::sync::Arc::new(CdxmlCodec));
    registry.register(std::sync::Arc::new(SmilesCodec));
    registry.register(std::sync::Arc::new(SvgCodec));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render_cache::{build_render_cache, estimate_anchored_label_box, ATOM_FONT_SIZE};
    use snapdraw_core::model::{ArrowNode, BondId, MoleculeId};

    fn atom(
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

    #[test]
    fn svg_emits_tspans_for_subscripts_isotopes_charges_and_left_anchors() {
        let mut scene = SceneSnapshot::empty();
        // Left-extending CO2Et -> EtO2C (end-anchored), right-extending 13CH3 (start-anchored) + NH3+
        scene.atoms = vec![
            atom(1, 160.0, 140.0, "C", None, 0, None),
            atom(2, 133.0, 140.0, "C", Some("CO2Et"), 0, None),
            atom(3, 187.0, 140.0, "C", None, 0, Some(13)),
            atom(4, 160.0, 113.0, "N", None, 1, None),
        ];
        scene.bonds = vec![
            BondEdge::single(BondId(1), AtomId(1), AtomId(2)),
            BondEdge::single(BondId(2), AtomId(1), AtomId(3)),
            BondEdge::single(BondId(3), AtomId(1), AtomId(4)),
        ];

        let cache = build_render_cache(&scene, 1, |el, txt, chg, ar| {
            estimate_anchored_label_box(el, txt, chg, ar, ATOM_FONT_SIZE)
        });
        let svg = export_scene_svg(&scene, &cache, false, "#111827", "#ffffff", None);

        assert!(
            svg.contains(r#"text-anchor="end""#),
            "Expected end-anchored EtO2C in {svg}"
        );
        assert!(
            svg.contains(r#"text-anchor="start""#),
            "Expected start-anchored 13CH3/NH3+ in {svg}"
        );
        assert!(
            svg.contains("EtO<tspan"),
            "Expected subscript tspan inside EtO2C: {svg}"
        );
        assert!(
            svg.contains(r#"dy="3.74">2</tspan><tspan dy="-3.74">C</tspan>"#),
            "Expected balanced dy reset in {svg}"
        );
        assert!(
            svg.contains(r#"dy="-5.30">13</tspan><tspan dy="5.30">CH</tspan>"#),
            "Expected isotope superscript tspan in {svg}"
        );
        assert!(
            svg.contains(">+</text>"),
            "Expected independent superscript charge '+' element in {svg}"
        );
    }

    #[test]
    fn svg_nitro_group_preserves_diagonal_bonds_and_places_independent_charges() {
        // Nitro motif [N+](=O)[O-] matching c1ccccc1[N+](=O)[O-] 60-deg geometry (L = 27).
        let mut scene = SceneSnapshot::empty();
        scene.atoms = vec![
            atom(1, 313.0, 220.0, "C", None, 0, None),
            atom(2, 286.0, 220.0, "N", None, 1, None),
            atom(3, 272.5, 196.6, "O", None, 0, None),
            atom(4, 272.5, 243.4, "O", None, -1, None),
        ];
        scene.bonds = vec![
            BondEdge::single(BondId(1), AtomId(1), AtomId(2)),
            BondEdge::new(
                BondId(2),
                AtomId(2),
                AtomId(3),
                BondOrder::Double,
                BondStereo::None,
                None,
            ),
            BondEdge::single(BondId(3), AtomId(2), AtomId(4)),
        ];

        let cache = build_render_cache(&scene, 1, |el, txt, chg, ar| {
            estimate_anchored_label_box(el, txt, chg, ar, ATOM_FONT_SIZE)
        });
        let r_n = cache.atom_clip_rects[&AtomId(2)];
        let r_o_neutral = cache.atom_clip_rects[&AtomId(3)];
        let r_o_minus = cache.atom_clip_rects[&AtomId(4)];
        // Charges are separate objects, so N+ and O- keep pure, symmetric body clip rects
        // identical in height to neutral O (no asymmetric superscript padding inflation).
        assert!(
            (r_n[1] + r_n[3]).abs() < 1e-6 && (r_o_minus[1] - r_o_neutral[1]).abs() < 1e-6,
            "Formal charges must not distort atom clip_rect: N+={r_n:?}, O={r_o_neutral:?}, O-={r_o_minus:?}"
        );
        let chg_n = cache
            .placed_charges
            .get(&AtomId(2))
            .expect("N+ should produce an independent PlacedCharge");
        let chg_o = cache
            .placed_charges
            .get(&AtomId(4))
            .expect("O- should produce an independent PlacedCharge");
        assert_eq!(chg_n.text, "+");
        assert_eq!(chg_o.text, "−");
        assert!(
            chg_o.x < 272.5,
            "O- charge on bottom-left oxygen must sit outside (left of O), got {chg_o:?}"
        );

        let svg = export_scene_svg(&scene, &cache, false, "#111827", "#ffffff", None);
        assert!(svg.contains(">+</text>") && svg.contains(">−</text>"));
        let mut line_count = 0usize;
        for chunk in svg.split("<line ").skip(1) {
            line_count += 1;
            let extract = |attr: &str| -> f64 {
                let pat = format!(r#"{attr}=""#);
                let s = chunk.split(&pat).nth(1).unwrap();
                s.split('"').next().unwrap().parse().unwrap()
            };
            let len = (extract("x2") - extract("x1")).hypot(extract("y2") - extract("y1"));
            assert!(
                len >= 8.0,
                "Nitro bond stroke collapsed too short ({len:.2}px): {svg}"
            );
        }
        assert_eq!(
            line_count, 4,
            "All 4 nitro bond strokes (1 C-N + 2 N=O + 1 N-O-) must remain visible in {svg}"
        );
    }

    #[test]
    fn svg_diagonal_triple_bond_clips_flush_outside_label_clearance_box() {
        let mut scene = SceneSnapshot::empty();
        scene.atoms = vec![
            atom(1, 100.0, 100.0, "C", None, 0, None),
            atom(2, 123.4, 86.5, "N", None, 0, None),
        ];
        scene.bonds = vec![BondEdge::new(
            BondId(1),
            AtomId(1),
            AtomId(2),
            BondOrder::Triple,
            BondStereo::None,
            None,
        )];
        let cache = build_render_cache(&scene, 1, |el, txt, chg, ar| {
            estimate_anchored_label_box(el, txt, chg, ar, ATOM_FONT_SIZE)
        });
        let svg = export_scene_svg(&scene, &cache, false, "#111827", "#ffffff", None);
        let r2 = cache.atom_clip_rects[&AtomId(2)];
        let world_r2 = [123.4 + r2[0], 86.5 + r2[1], 123.4 + r2[2], 86.5 + r2[3]];

        let mut line_count = 0usize;
        for chunk in svg.split("<line ").skip(1) {
            line_count += 1;
            let extract = |attr: &str| -> f64 {
                let pat = format!(r#"{attr}=""#);
                let s = chunk.split(&pat).nth(1).unwrap();
                s.split('"').next().unwrap().parse().unwrap()
            };
            let x2 = extract("x2");
            let y2 = extract("y2");
            assert!(
                x2 <= world_r2[0] + 0.02 || y2 >= world_r2[3] - 0.02,
                "SVG triple-bond stroke endpoint ({x2:.2}, {y2:.2}) entered clearance box {world_r2:?}"
            );
        }
        assert_eq!(line_count, 3);
    }

    fn parse_svg_wh(svg: &str) -> (f64, f64) {
        let tag = svg.split('>').next().unwrap();
        let attr = |name: &str| -> f64 {
            let pat = format!(r#" {name}=""#);
            let rest = tag.split(&pat).nth(1).unwrap();
            rest.split('"').next().unwrap().parse().unwrap()
        };
        (attr("width"), attr("height"))
    }

    #[test]
    fn svg_selection_scope_exports_only_selected_atoms_bonds_and_texts() {
        let mut scene = SceneSnapshot::empty();
        // Molecule: C1(100,100) - O2(127,100) - N3(260,100) - O4(287,100), plus arrow + 2 texts.
        scene.atoms = vec![
            atom(1, 100.0, 100.0, "C", None, 0, None),
            atom(2, 127.0, 100.0, "O", None, 0, None),
            atom(3, 260.0, 100.0, "N", None, 0, None),
            atom(4, 287.0, 100.0, "O", None, 0, None),
        ];
        scene.bonds = vec![
            BondEdge::single(BondId(1), AtomId(1), AtomId(2)),
            BondEdge::single(BondId(2), AtomId(2), AtomId(3)),
            BondEdge::single(BondId(3), AtomId(3), AtomId(4)),
        ];
        scene
            .arrows
            .push(ArrowNode::reaction("arr-1", 400.0, 100.0, 480.0, 100.0));
        scene.texts.push(TextNode {
            id: "txt-sel".to_owned(),
            x: 100.0,
            y: 130.0,
            content: "SELECTED_NOTE".to_owned(),
            font_size: None,
            font_family: None,
            fill: None,
            bold: false,
            italic: false,
            underline: false,
        });
        scene.texts.push(TextNode {
            id: "txt-other".to_owned(),
            x: 520.0,
            y: 360.0,
            content: "EXCLUDED_NOTE".to_owned(),
            font_size: None,
            font_family: None,
            fill: None,
            bold: false,
            italic: false,
            underline: false,
        });

        let cache = build_render_cache(&scene, 1, |el, txt, chg, ar| {
            estimate_anchored_label_box(el, txt, chg, ar, ATOM_FONT_SIZE)
        });

        let full_svg = export_scene_svg_scoped(
            &scene,
            &cache,
            false,
            PNG_EXPORT_STROKE_HEX,
            "",
            ExportScope::All,
        );
        let (full_w, full_h) = parse_svg_wh(&full_svg);

        // Select ONLY atoms 1 & 2 (C-O) and exclude atoms 3 & 4, the arrow, and both texts.
        let sel_atoms: HashSet<AtomId> = [AtomId(1), AtomId(2)].into_iter().collect();
        let no_texts: HashSet<String> = HashSet::new();
        let sel_svg = export_scene_svg_scoped(
            &scene,
            &cache,
            false,
            PNG_EXPORT_STROKE_HEX,
            "",
            ExportScope::Selection {
                atom_ids: &sel_atoms,
                text_ids: &no_texts,
            },
        );
        let (sel_w, sel_h) = parse_svg_wh(&sel_svg);

        assert_eq!(
            sel_svg.matches("<line ").count(),
            1,
            "Only bond between selected atoms 1 and 2 must be drawn: {sel_svg}"
        );
        assert!(
            !sel_svg.contains("<polygon"),
            "Unselected reaction arrow must be omitted: {sel_svg}"
        );
        assert!(
            !sel_svg.contains("SELECTED_NOTE") && !sel_svg.contains("EXCLUDED_NOTE"),
            "Unselected texts must be omitted: {sel_svg}"
        );
        assert!(
            !sel_svg.contains(cpk_color("N", false)),
            "Unselected N atom label must be omitted: {sel_svg}"
        );
        assert!(
            sel_svg.contains(cpk_color("O", false)),
            "Selected O atom label must remain rendered: {sel_svg}"
        );
        assert!(
            sel_w < full_w * 0.4 && sel_h < full_h * 0.4,
            "Cropped selection ({sel_w}x{sel_h}) must be much tighter than full scene ({full_w}x{full_h})"
        );

        // Include selected text alongside the 2 atoms: selected text appears, excluded text stays absent.
        let sel_texts: HashSet<String> = ["txt-sel".to_owned()].into_iter().collect();
        let with_text_svg = export_scene_svg_scoped(
            &scene,
            &cache,
            false,
            PNG_EXPORT_STROKE_HEX,
            "",
            ExportScope::Selection {
                atom_ids: &sel_atoms,
                text_ids: &sel_texts,
            },
        );
        assert!(with_text_svg.contains("SELECTED_NOTE"));
        assert!(!with_text_svg.contains("EXCLUDED_NOTE"));
        assert!(!with_text_svg.contains("<polygon"));

        // Text-only selection omits all atoms, bonds, and arrows.
        let empty_atoms: HashSet<AtomId> = HashSet::new();
        let text_only_svg = export_scene_svg_scoped(
            &scene,
            &cache,
            false,
            PNG_EXPORT_STROKE_HEX,
            "",
            ExportScope::Selection {
                atom_ids: &empty_atoms,
                text_ids: &sel_texts,
            },
        );
        assert_eq!(text_only_svg.matches("<line ").count(), 0);
        assert!(text_only_svg.contains("SELECTED_NOTE"));
        assert!(!text_only_svg.contains("EXCLUDED_NOTE"));
    }

    #[test]
    fn png_svg_export_forces_light_strokes_and_transparent_background() {
        let mut scene = SceneSnapshot::empty();
        scene.atoms = vec![
            atom(1, 160.0, 140.0, "C", None, 0, None),
            atom(2, 187.0, 140.0, "O", None, 0, None),
            atom(3, 133.0, 140.0, "N", None, 1, None),
        ];
        scene.bonds = vec![
            BondEdge::new(
                BondId(1),
                AtomId(1),
                AtomId(2),
                BondOrder::Double,
                BondStereo::None,
                None,
            ),
            BondEdge::single(BondId(2), AtomId(1), AtomId(3)),
        ];
        scene.texts.push(TextNode {
            id: "txt-1".to_owned(),
            x: 150.0,
            y: 180.0,
            content: "light note".to_owned(),
            font_size: None,
            font_family: None,
            fill: None,
            bold: true,
            italic: true,
            underline: true,
        });

        let cache = build_render_cache(&scene, 1, |el, txt, chg, ar| {
            estimate_anchored_label_box(el, txt, chg, ar, ATOM_FONT_SIZE)
        });

        // Verify dark/Mocha full SVG uses opaque Mocha bg + light lavender stroke + dark-mode CPK.
        let mocha_svg = export_scene_svg(&scene, &cache, true, "#cdd6f4", "#1e1e2e", None);
        assert!(mocha_svg.contains(r##"<rect "##));
        assert!(mocha_svg.contains("#1e1e2e"));
        assert!(mocha_svg.contains("#cdd6f4"));
        assert!(mocha_svg.contains(cpk_color("O", true)));
        assert!(mocha_svg.contains(r#"font-weight="bold""#));
        assert!(mocha_svg.contains(r#"font-style="italic""#));
        assert!(mocha_svg.contains(r#"text-decoration="underline""#));

        // PNG SVG must have NO background <rect>, dark #18181b strokes/text, and light CPK colors.
        let png_svg = export_scene_png_svg(&scene, &cache, ExportScope::All);
        assert!(
            !png_svg.contains("<rect"),
            "Transparent PNG SVG must omit background <rect>: {png_svg}"
        );
        assert!(
            png_svg.contains(r##"stroke="#18181b""##),
            "PNG SVG must use #18181b strokes: {png_svg}"
        );
        assert!(
            png_svg.contains(r##"fill="#18181b""##),
            "PNG SVG text must use #18181b fill: {png_svg}"
        );
        assert!(
            png_svg.contains(r#"font-weight="bold""#)
                && png_svg.contains(r#"font-style="italic""#)
                && png_svg.contains(r#"text-decoration="underline""#),
            "PNG SVG must preserve text bold/italic/underline attributes: {png_svg}"
        );
        assert!(
            png_svg.contains(cpk_color("O", false)) && png_svg.contains(cpk_color("N", false)),
            "PNG SVG must use light-mode CPK colors: {png_svg}"
        );
        assert!(
            !png_svg.contains(cpk_color("O", true))
                && !png_svg.contains(cpk_color("N", true))
                && !png_svg.contains("#cdd6f4")
                && !png_svg.contains("#1e1e2e"),
            "PNG SVG must not leak dark/Mocha colors: {png_svg}"
        );
    }
}
