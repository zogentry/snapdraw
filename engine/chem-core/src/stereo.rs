//! Pure-Rust Cahn–Ingold–Prelog (CIP) stereochemistry perception for tetrahedral
//! `(R)/(S)` stereocenters and alkene `(E)/(Z)` double bonds.
//!
//! Zero external dependencies; operates purely on [`SceneSnapshot`] geometry and
//! [`crate::elements`] atomic/isotopic data.

use crate::elements::{element_by_symbol, implicit_hydrogens};
use crate::model::{AtomId, AtomNode, BondEdge, BondId, BondOrder, BondStereo, SceneSnapshot};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{HashMap, VecDeque};

const MAX_CIP_DEPTH: usize = 6;

/// Tetrahedral Cahn–Ingold–Prelog absolute configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TetrahedralStereo {
    R,
    S,
}

impl TetrahedralStereo {
    /// Canonical parenthesized CIP descriptor string.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::R => "(R)",
            Self::S => "(S)",
        }
    }
}

/// Double-bond Cahn–Ingold–Prelog stereodescriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DoubleBondStereo {
    E,
    Z,
}

impl DoubleBondStereo {
    /// Canonical parenthesized CIP descriptor string.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::E => "(E)",
            Self::Z => "(Z)",
        }
    }
}

/// Perceived stereochemical annotation anchored to a stereocenter atom or double bond.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StereoAnnotation {
    pub atom_id: Option<AtomId>,
    pub bond_id: Option<BondId>,
    pub label: String,
}

#[derive(Clone, Copy)]
struct AdjLink {
    neighbor: usize,
    bond_idx: usize,
    order: BondOrder,
}

#[derive(Clone)]
struct CipNode {
    atomic_number: u8,
    mass_milli: u32,
    children: Vec<CipNode>,
}

fn atom_cip_key(atom: &AtomNode) -> (u8, u32) {
    let lbl = atom.label.as_deref().map(str::trim);
    if lbl == Some("D") {
        return (1, 2000);
    }
    if lbl == Some("T") {
        return (1, 3000);
    }
    let raw_sym = atom.element.trim();
    if raw_sym == "D" {
        return (1, 2000);
    }
    if raw_sym == "T" {
        return (1, 3000);
    }
    let Some(el) = element_by_symbol(raw_sym) else {
        return (0, 0);
    };
    let mass_milli = match (el.atomic_number, atom.isotope) {
        (1, Some(1)) | (_, None) => (el.atomic_mass * 1000.0).round() as u32,
        (_, Some(m)) => m.saturating_mul(1000),
    };
    (el.atomic_number, mass_milli)
}

fn implicit_hydrogen_key() -> (u8, u32) {
    let mass = element_by_symbol("H").map_or(1008, |el| (el.atomic_mass * 1000.0).round() as u32);
    (1, mass)
}

fn cip_terminal(z: u8, mass_milli: u32) -> CipNode {
    CipNode {
        atomic_number: z,
        mass_milli,
        children: Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn build_cip_tree(
    atoms: &[AtomNode],
    adj: &[Vec<AdjLink>],
    implicit_hs: &[u32],
    curr: usize,
    parent: usize,
    bond_order: BondOrder,
    depth: usize,
    ancestors: &mut Vec<usize>,
) -> CipNode {
    let (z, mass) = atom_cip_key(&atoms[curr]);
    if depth >= MAX_CIP_DEPTH || ancestors.contains(&curr) {
        return cip_terminal(z, mass);
    }

    ancestors.push(curr);
    let mut children = Vec::new();

    // Multiple bonds introduce terminal phantom duplicates of the parent atom on the child.
    let parent_copies = bond_order.as_i32().saturating_sub(1).max(0) as usize;
    if parent_copies > 0 {
        let (pz, pm) = atom_cip_key(&atoms[parent]);
        for _ in 0..parent_copies {
            children.push(cip_terminal(pz, pm));
        }
    }

    for link in &adj[curr] {
        if link.neighbor == parent {
            continue;
        }
        let child = build_cip_tree(
            atoms,
            adj,
            implicit_hs,
            link.neighbor,
            curr,
            link.order,
            depth + 1,
            ancestors,
        );
        let (cz, cm) = (child.atomic_number, child.mass_milli);
        children.push(child);
        let extra = link.order.as_i32().saturating_sub(1).max(0) as usize;
        for _ in 0..extra {
            children.push(cip_terminal(cz, cm));
        }
    }

    let (hz, hm) = implicit_hydrogen_key();
    for _ in 0..implicit_hs[curr] {
        children.push(cip_terminal(hz, hm));
    }

    ancestors.pop();

    CipNode {
        atomic_number: z,
        mass_milli: mass,
        children,
    }
}

fn build_substituent_root(
    atoms: &[AtomNode],
    adj: &[Vec<AdjLink>],
    implicit_hs: &[u32],
    center: usize,
    neighbor: usize,
    bond_order: BondOrder,
) -> CipNode {
    let mut ancestors = vec![center];
    let (z, mass) = atom_cip_key(&atoms[neighbor]);
    ancestors.push(neighbor);
    let mut children = Vec::new();

    let parent_copies = bond_order.as_i32().saturating_sub(1).max(0) as usize;
    if parent_copies > 0 {
        let (pz, pm) = atom_cip_key(&atoms[center]);
        for _ in 0..parent_copies {
            children.push(cip_terminal(pz, pm));
        }
    }

    for link in &adj[neighbor] {
        if link.neighbor == center {
            continue;
        }
        let child = build_cip_tree(
            atoms,
            adj,
            implicit_hs,
            link.neighbor,
            neighbor,
            link.order,
            2,
            &mut ancestors,
        );
        let (cz, cm) = (child.atomic_number, child.mass_milli);
        children.push(child);
        let extra = link.order.as_i32().saturating_sub(1).max(0) as usize;
        for _ in 0..extra {
            children.push(cip_terminal(cz, cm));
        }
    }

    let (hz, hm) = implicit_hydrogen_key();
    for _ in 0..implicit_hs[neighbor] {
        children.push(cip_terminal(hz, hm));
    }

    CipNode {
        atomic_number: z,
        mass_milli: mass,
        children,
    }
}

/// Compare two CIP digraphs strictly truncated to `depth` (`0` compares root atomic number + mass).
fn cmp_cip_at_depth(a: &CipNode, b: &CipNode, depth: usize) -> Ordering {
    let primary = a
        .atomic_number
        .cmp(&b.atomic_number)
        .then_with(|| a.mass_milli.cmp(&b.mass_milli));
    if primary != Ordering::Equal || depth == 0 {
        return primary;
    }

    let sub_depth = depth - 1;
    let mut ca: Vec<&CipNode> = a.children.iter().collect();
    let mut cb: Vec<&CipNode> = b.children.iter().collect();
    ca.sort_by(|x, y| cmp_cip_at_depth(y, x, sub_depth));
    cb.sort_by(|x, y| cmp_cip_at_depth(y, x, sub_depth));

    let common = ca.len().min(cb.len());
    for i in 0..common {
        let ord = cmp_cip_at_depth(ca[i], cb[i], sub_depth);
        if ord != Ordering::Equal {
            return ord;
        }
    }
    ca.len().cmp(&cb.len())
}

/// Hierarchical breadth-first (sphere-by-sphere) CIP priority comparison.
fn cmp_cip(a: &CipNode, b: &CipNode) -> Ordering {
    for depth in 0..=MAX_CIP_DEPTH {
        let ord = cmp_cip_at_depth(a, b, depth);
        if ord != Ordering::Equal {
            return ord;
        }
    }
    Ordering::Equal
}

fn bond_stereo_z_from(atom_id: AtomId, bond: &BondEdge) -> f64 {
    match bond.stereo {
        BondStereo::Wedge => {
            if bond.a == atom_id {
                1.0
            } else {
                -1.0
            }
        }
        BondStereo::Dash => {
            if bond.a == atom_id {
                -1.0
            } else {
                1.0
            }
        }
        BondStereo::None | BondStereo::Racemic | BondStereo::DoubleEither => 0.0,
    }
}

fn is_candidate_tetrahedral_atom(atom: &AtomNode) -> bool {
    let Some(el) = element_by_symbol(&atom.element) else {
        return false;
    };
    matches!(el.symbol, "C" | "Si" | "Ge" | "N" | "P" | "S" | "B")
}

fn det3(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    let cross = [
        b[1] * c[2] - b[2] * c[1],
        b[2] * c[0] - b[0] * c[2],
        b[0] * c[1] - b[1] * c[0],
    ];
    a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2]
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn perceive_tetrahedral_at_atom(
    atoms: &[AtomNode],
    bonds: &[BondEdge],
    adj: &[Vec<AdjLink>],
    implicit_hs: &[u32],
    center_idx: usize,
) -> Option<TetrahedralStereo> {
    let center = &atoms[center_idx];
    if !is_candidate_tetrahedral_atom(center) {
        return None;
    }

    let links = &adj[center_idx];
    // Multiple-bonded atoms cannot be tetrahedral sp3 stereocenters (except sulfoxides S=O/R1R2? Wait:
    // standard organic tetrahedral check requires single bonds only, or at most 4 steric groups).
    if links.iter().any(|l| l.order != BondOrder::Single) {
        return None;
    }

    let imp_h = implicit_hs[center_idx];
    let total_groups = links.len() + imp_h as usize;
    if total_groups != 4 || imp_h > 1 || links.len() < 3 || links.len() > 4 {
        return None;
    }

    // Require at least one explicit Wedge or Dash bond; ignore Racemic centers.
    let mut has_wedge_or_dash = false;
    for link in links {
        let b = &bonds[link.bond_idx];
        if b.stereo == BondStereo::Racemic {
            return None;
        }
        if matches!(b.stereo, BondStereo::Wedge | BondStereo::Dash) {
            has_wedge_or_dash = true;
        }
    }
    if !has_wedge_or_dash {
        return None;
    }

    struct Ligand {
        cip: CipNode,
        vec: [f64; 3],
    }

    let mut ligands: Vec<Ligand> = Vec::with_capacity(4);

    for link in links {
        let nb = &atoms[link.neighbor];
        let dx = nb.x - center.x;
        // Convert SVG +y-down to right-handed +y-up frame.
        let dy = -(nb.y - center.y);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-6 {
            return None;
        }
        let ux = dx / len;
        let uy = dy / len;
        let uz = bond_stereo_z_from(center.id, &bonds[link.bond_idx]);
        let cip = build_substituent_root(
            atoms,
            adj,
            implicit_hs,
            center_idx,
            link.neighbor,
            link.order,
        );
        ligands.push(Ligand {
            cip,
            vec: [ux, uy, uz],
        });
    }

    if imp_h == 1 {
        let (hz_atom, hm_atom) = implicit_hydrogen_key();
        ligands.push(Ligand {
            cip: cip_terminal(hz_atom, hm_atom),
            vec: [0.0, 0.0, 0.0],
        });
    }

    if ligands.len() != 4 {
        return None;
    }

    // Sort highest CIP priority first (`ligands[0] > ligands[1] > ligands[2] > ligands[3]`).
    ligands.sort_by(|a, b| cmp_cip(&b.cip, &a.cip));
    for i in 0..3 {
        if cmp_cip(&ligands[i].cip, &ligands[i + 1].cip) == Ordering::Equal {
            return None;
        }
    }

    let v1 = sub3(ligands[0].vec, ligands[3].vec);
    let v2 = sub3(ligands[1].vec, ligands[3].vec);
    let v3 = sub3(ligands[2].vec, ligands[3].vec);
    let signed_vol = det3(v1, v2, v3);
    if signed_vol.abs() < 1e-5 {
        return None;
    }
    if signed_vol < 0.0 {
        Some(TetrahedralStereo::R)
    } else {
        Some(TetrahedralStereo::S)
    }
}

fn is_bond_in_small_ring(adj: &[Vec<AdjLink>], u: usize, v: usize, max_ring_size: usize) -> bool {
    let n = adj.len();
    let mut dist = vec![usize::MAX; n];
    let mut q = VecDeque::new();
    dist[u] = 0;
    q.push_back(u);
    while let Some(curr) = q.pop_front() {
        if curr == v {
            return dist[v] < max_ring_size;
        }
        if dist[curr] + 1 >= max_ring_size {
            continue;
        }
        for link in &adj[curr] {
            if (curr == u && link.neighbor == v) || (curr == v && link.neighbor == u) {
                continue;
            }
            if dist[link.neighbor] == usize::MAX {
                dist[link.neighbor] = dist[curr] + 1;
                q.push_back(link.neighbor);
            }
        }
    }
    false
}

fn highest_double_bond_ligand(
    atoms: &[AtomNode],
    adj: &[Vec<AdjLink>],
    implicit_hs: &[u32],
    endpoint: usize,
    other_endpoint: usize,
) -> Option<usize> {
    let mut subs: Vec<&AdjLink> = adj[endpoint]
        .iter()
        .filter(|l| l.neighbor != other_endpoint)
        .collect();
    if subs.is_empty() || subs.len() > 2 {
        return None;
    }
    if subs.iter().any(|l| l.order != BondOrder::Single) {
        return None;
    }

    if subs.len() == 1 {
        let (hz, hm) = implicit_hydrogen_key();
        let sub_cip = build_substituent_root(
            atoms,
            adj,
            implicit_hs,
            endpoint,
            subs[0].neighbor,
            subs[0].order,
        );
        let h_cip = cip_terminal(hz, hm);
        if cmp_cip(&sub_cip, &h_cip) == Ordering::Equal {
            return None;
        }
        // Only treat endpoint with 1 explicit substituent as stereo-capable when it either has 1
        // implicit H (e.g. -CH=CH-) or is imine-like N (1 substituent, 0 implicit H, lone pair).
        let is_imine_n = atoms[endpoint].element == "N" && implicit_hs[endpoint] == 0;
        if implicit_hs[endpoint] != 1 && !is_imine_n {
            return None;
        }
        return Some(subs[0].neighbor);
    }

    let c0 = build_substituent_root(
        atoms,
        adj,
        implicit_hs,
        endpoint,
        subs[0].neighbor,
        subs[0].order,
    );
    let c1 = build_substituent_root(
        atoms,
        adj,
        implicit_hs,
        endpoint,
        subs[1].neighbor,
        subs[1].order,
    );
    match cmp_cip(&c0, &c1) {
        Ordering::Greater => Some(subs[0].neighbor),
        Ordering::Less => Some(subs[1].neighbor),
        Ordering::Equal => {
            subs.clear();
            None
        }
    }
}

fn perceive_double_bond_stereo(
    atoms: &[AtomNode],
    bonds: &[BondEdge],
    adj: &[Vec<AdjLink>],
    implicit_hs: &[u32],
    by_id: &HashMap<AtomId, usize>,
    bond_idx: usize,
) -> Option<DoubleBondStereo> {
    let bond = &bonds[bond_idx];
    if bond.order != BondOrder::Double || bond.stereo == BondStereo::DoubleEither {
        return None;
    }
    let (&u, &v) = (by_id.get(&bond.a)?, by_id.get(&bond.b)?);
    if u == v {
        return None;
    }
    if is_bond_in_small_ring(adj, u, v, 7) {
        return None;
    }

    let high_u = highest_double_bond_ligand(atoms, adj, implicit_hs, u, v)?;
    let high_v = highest_double_bond_ligand(atoms, adj, implicit_hs, v, u)?;

    let au = &atoms[u];
    let av = &atoms[v];
    let ux = av.x - au.x;
    let uy = av.y - au.y;
    let bond_len = (ux * ux + uy * uy).sqrt();
    if bond_len < 1e-6 {
        return None;
    }

    let lu = &atoms[high_u];
    let lv = &atoms[high_v];
    let cross_u = (ux * (lu.y - au.y) - uy * (lu.x - au.x)) / bond_len;
    let cross_v = (ux * (lv.y - av.y) - uy * (lv.x - av.x)) / bond_len;

    if cross_u.abs() < 1e-3 || cross_v.abs() < 1e-3 {
        return None;
    }
    if (cross_u > 0.0) == (cross_v > 0.0) {
        Some(DoubleBondStereo::Z)
    } else {
        Some(DoubleBondStereo::E)
    }
}

/// Perceive all tetrahedral `(R)/(S)` stereocenters and alkene `(E)/(Z)` double
/// bonds present in `scene`.
#[must_use]
pub fn perceive_stereochemistry(scene: &SceneSnapshot) -> Vec<StereoAnnotation> {
    if scene.atoms.is_empty() {
        return Vec::new();
    }
    let needs_expand = scene.atoms.iter().any(|a| {
        a.label.as_deref().is_some_and(|s| !s.trim().is_empty())
            || a.element == "D"
            || a.element == "T"
    });
    let expanded_owned;
    let scene = if needs_expand {
        expanded_owned = crate::abbreviations::expand_abbreviated_labels_for_export(scene);
        &expanded_owned
    } else {
        scene
    };

    let by_id: HashMap<AtomId, usize> = scene
        .atoms
        .iter()
        .enumerate()
        .map(|(i, a)| (a.id, i))
        .collect();

    let mut adj: Vec<Vec<AdjLink>> = vec![Vec::new(); scene.atoms.len()];
    let mut bo_sum = vec![0i32; scene.atoms.len()];
    for (bi, b) in scene.bonds.iter().enumerate() {
        if let (Some(&u), Some(&v)) = (by_id.get(&b.a), by_id.get(&b.b)) {
            if u != v {
                let ord = b.order.as_i32();
                bo_sum[u] += ord;
                bo_sum[v] += ord;
                adj[u].push(AdjLink {
                    neighbor: v,
                    bond_idx: bi,
                    order: b.order,
                });
                adj[v].push(AdjLink {
                    neighbor: u,
                    bond_idx: bi,
                    order: b.order,
                });
            }
        }
    }

    let implicit_hs: Vec<u32> = scene
        .atoms
        .iter()
        .enumerate()
        .map(|(i, a)| implicit_hydrogens(&a.element, bo_sum[i], a.charge))
        .collect();

    let mut atom_indices: Vec<usize> = (0..scene.atoms.len()).collect();
    atom_indices.sort_by_key(|&i| scene.atoms[i].id.0);

    let mut annotations = Vec::new();
    for idx in atom_indices {
        if let Some(cfg) =
            perceive_tetrahedral_at_atom(&scene.atoms, &scene.bonds, &adj, &implicit_hs, idx)
        {
            annotations.push(StereoAnnotation {
                atom_id: Some(scene.atoms[idx].id),
                bond_id: None,
                label: cfg.label().to_owned(),
            });
        }
    }

    let mut bond_indices: Vec<usize> = (0..scene.bonds.len()).collect();
    bond_indices.sort_by_key(|&i| scene.bonds[i].id.0);

    for bi in bond_indices {
        if let Some(cfg) =
            perceive_double_bond_stereo(&scene.atoms, &scene.bonds, &adj, &implicit_hs, &by_id, bi)
        {
            annotations.push(StereoAnnotation {
                atom_id: None,
                bond_id: Some(scene.bonds[bi].id),
                label: cfg.label().to_owned(),
            });
        }
    }

    annotations
}
