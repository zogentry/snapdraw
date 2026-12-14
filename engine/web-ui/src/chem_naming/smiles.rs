use std::collections::{HashMap, HashSet};

use snapdraw_core::model::{
    AtomId, AtomNode, BondEdge, BondId, BondOrder, BondStereo, MoleculeId, SceneSnapshot,
};
use snapdraw_core::stereo::perceive_stereochemistry;

use super::MolGraph;

#[allow(clippy::too_many_arguments)]
fn dfs(
    u: usize,
    g: &MolGraph,
    visited: &mut [bool],
    order_in_dfs: &mut [usize],
    parent: &mut [usize],
    tree_children: &mut [Vec<(usize, u8)>],
    closures: &mut [Vec<(usize, usize, u8)>],
    closure_id: &mut usize,
    step: &mut usize,
) {
    visited[u] = true;
    *step += 1;
    order_in_dfs[u] = *step;
    let mut nbs = g.adj[u].clone();
    nbs.sort_by_key(|&(v, _)| (g.adj[v].len(), v));
    for (v, ord) in nbs {
        if !visited[v] {
            parent[v] = u;
            tree_children[u].push((v, ord));
            dfs(
                v,
                g,
                visited,
                order_in_dfs,
                parent,
                tree_children,
                closures,
                closure_id,
                step,
            );
        } else if v != parent[u] && order_in_dfs[v] < order_in_dfs[u] {
            *closure_id += 1;
            let cid = *closure_id;
            closures[u].push((cid, v, ord));
            closures[v].push((cid, u, 0));
        }
    }
}

fn det3(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
        + a[2] * (b[0] * c[1] - b[1] * c[0])
}

struct SmilesStereoContext {
    chiral_centers: HashSet<usize>,
    bond_dirs: HashMap<(usize, usize), bool>,
    bond_lookup: HashMap<(usize, usize), (usize, usize, u8)>,
}

fn build_stereo_context(
    g: &MolGraph,
    parent: &[usize],
    tree_children: &[Vec<(usize, u8)>],
) -> SmilesStereoContext {
    let mut bond_lookup: HashMap<(usize, usize), (usize, usize, u8)> = HashMap::new();
    for b in &g.bonds {
        if let (Some(&ua), Some(&ub)) = (g.idx_by_id.get(&b.a), g.idx_by_id.get(&b.b)) {
            if ua != ub {
                bond_lookup.insert((ua, ub), (ua, ub, b.stereo));
                bond_lookup.insert((ub, ua), (ua, ub, b.stereo));
            }
        }
    }

    let has_coords = g.atoms.len() >= 2
        && g.atoms.iter().all(|a| a.x.is_finite() && a.y.is_finite())
        && g.atoms
            .iter()
            .skip(1)
            .any(|a| (a.x - g.atoms[0].x).hypot(a.y - g.atoms[0].y) > 1e-4);

    if !has_coords {
        return SmilesStereoContext {
            chiral_centers: HashSet::new(),
            bond_dirs: HashMap::new(),
            bond_lookup,
        };
    }

    let mol_id = MoleculeId::new("m");
    let scene_atoms: Vec<AtomNode> = g
        .atoms
        .iter()
        .enumerate()
        .map(|(i, a)| AtomNode {
            id: AtomId((i + 1) as u64),
            x: a.x,
            y: a.y,
            element: a.element.clone(),
            label: None,
            charge: a.charge,
            isotope: a.isotope,
            molecule_id: mol_id.clone(),
        })
        .collect();

    let mut scene_bonds: Vec<BondEdge> = Vec::with_capacity(g.bonds.len());
    let mut bond_idx_to_pair: Vec<(usize, usize)> = Vec::with_capacity(g.bonds.len());
    for b in &g.bonds {
        let (Some(&ua), Some(&ub)) = (g.idx_by_id.get(&b.a), g.idx_by_id.get(&b.b)) else {
            continue;
        };
        if ua == ub {
            continue;
        }
        let ord = match b.order {
            2 => BondOrder::Double,
            3 => BondOrder::Triple,
            _ => BondOrder::Single,
        };
        let stereo = match b.stereo {
            1 => BondStereo::Wedge,
            2 => BondStereo::Dash,
            3 => BondStereo::Racemic,
            4 => BondStereo::DoubleEither,
            _ => BondStereo::None,
        };
        let bi = scene_bonds.len();
        scene_bonds.push(BondEdge::new(
            BondId((bi + 1) as u64),
            AtomId((ua + 1) as u64),
            AtomId((ub + 1) as u64),
            ord,
            stereo,
            None,
        ));
        bond_idx_to_pair.push((ua, ub));
    }

    let scene = SceneSnapshot {
        atoms: scene_atoms,
        bonds: scene_bonds,
        ..SceneSnapshot::empty()
    };
    let anns = perceive_stereochemistry(&scene);

    let mut chiral_centers = HashSet::new();
    let mut ez_bonds = HashSet::new();
    for ann in anns {
        if let Some(aid) = ann.atom_id {
            if let Some(idx) = aid.0.checked_sub(1) {
                chiral_centers.insert(idx as usize);
            }
        }
        if let Some(bid) = ann.bond_id {
            if let Some(&(ua, ub)) = bid
                .0
                .checked_sub(1)
                .and_then(|bi| bond_idx_to_pair.get(bi as usize))
            {
                ez_bonds.insert((ua.min(ub), ua.max(ub)));
            }
        }
    }

    let pick_single_neighbor = |node: usize, other_end: usize| -> Option<usize> {
        let p = parent[node];
        if p != usize::MAX && p != other_end && g.bond_order(node, p) == 1 {
            return Some(p);
        }
        if let Some(&(c, _)) = tree_children[node]
            .iter()
            .find(|&&(nb, ord)| nb != other_end && ord == 1)
        {
            return Some(c);
        }
        g.adj[node]
            .iter()
            .find(|&&(nb, ord)| nb != other_end && ord == 1)
            .map(|&(nb, _)| nb)
    };

    let mut bond_dirs: HashMap<(usize, usize), bool> = HashMap::new();
    for &(ua, ub) in &bond_idx_to_pair {
        if !ez_bonds.contains(&(ua.min(ub), ua.max(ub))) {
            continue;
        }
        let (u, v) = if parent[ub] == ua { (ua, ub) } else { (ub, ua) };
        let Some(nbr_u) = pick_single_neighbor(u, v) else {
            continue;
        };
        let Some(nbr_v) = pick_single_neighbor(v, u) else {
            continue;
        };
        let ax = g.atoms[v].x - g.atoms[u].x;
        let ay = g.atoms[v].y - g.atoms[u].y;
        let cross_u =
            ax * (g.atoms[nbr_u].y - g.atoms[u].y) - ay * (g.atoms[nbr_u].x - g.atoms[u].x);
        let cross_v =
            ax * (g.atoms[nbr_v].y - g.atoms[v].y) - ay * (g.atoms[nbr_v].x - g.atoms[v].x);
        if cross_u.abs() < 1e-4 || cross_v.abs() < 1e-4 {
            continue;
        }
        let same_side = (cross_u > 0.0) == (cross_v > 0.0);
        let (dir_u, dir_v) = if let Some(&d) = bond_dirs.get(&(u, nbr_u)) {
            (d, if same_side { d } else { !d })
        } else if let Some(&d2) = bond_dirs.get(&(v, nbr_v)) {
            (if same_side { d2 } else { !d2 }, d2)
        } else {
            let d = false;
            (d, if same_side { d } else { !d })
        };
        bond_dirs.entry((u, nbr_u)).or_insert(dir_u);
        bond_dirs.entry((nbr_u, u)).or_insert(!dir_u);
        bond_dirs.entry((v, nbr_v)).or_insert(dir_v);
        bond_dirs.entry((nbr_v, v)).or_insert(!dir_v);
    }

    SmilesStereoContext {
        chiral_centers,
        bond_dirs,
        bond_lookup,
    }
}

fn tetrahedral_tag_for_atom(
    u: usize,
    parent_u: usize,
    g: &MolGraph,
    tree_children: &[Vec<(usize, u8)>],
    closures: &[Vec<(usize, usize, u8)>],
    stereo: &SmilesStereoContext,
) -> &'static str {
    if !stereo.chiral_centers.contains(&u) {
        return "";
    }
    let mut slots: Vec<Option<usize>> = Vec::with_capacity(4);
    if parent_u != usize::MAX {
        slots.push(Some(parent_u));
        if g.implicit_h[u] == 1 {
            slots.push(None);
        }
        for &(_, other, _) in &closures[u] {
            slots.push(Some(other));
        }
        for &(v, _) in &tree_children[u] {
            slots.push(Some(v));
        }
    } else {
        let mut outgoing: Vec<usize> = closures[u]
            .iter()
            .map(|&(_, other, _)| other)
            .chain(tree_children[u].iter().map(|&(v, _)| v))
            .collect();
        if !outgoing.is_empty() {
            slots.push(Some(outgoing.remove(0)));
            if g.implicit_h[u] == 1 {
                slots.push(None);
            }
            for nb in outgoing {
                slots.push(Some(nb));
            }
        }
    }
    if slots.len() != 4 {
        return "";
    }

    let mut vecs = [[0.0f64; 3]; 4];
    for (idx, slot) in slots.into_iter().enumerate() {
        let Some(nb) = slot else {
            vecs[idx] = [0.0, 0.0, 0.0];
            continue;
        };
        let dx = g.atoms[nb].x - g.atoms[u].x;
        let dy = -(g.atoms[nb].y - g.atoms[u].y);
        let len = dx.hypot(dy);
        if len < 1e-6 {
            return "";
        }
        let z = match stereo.bond_lookup.get(&(u, nb)) {
            Some(&(ba, _, 1)) => {
                if ba == u {
                    1.0
                } else {
                    -1.0
                }
            }
            Some(&(ba, _, 2)) => {
                if ba == u {
                    -1.0
                } else {
                    1.0
                }
            }
            _ => 0.0,
        };
        vecs[idx] = [dx / len, dy / len, z];
    }

    let signed_vol = det3(
        [
            vecs[0][0] - vecs[3][0],
            vecs[0][1] - vecs[3][1],
            vecs[0][2] - vecs[3][2],
        ],
        [
            vecs[1][0] - vecs[3][0],
            vecs[1][1] - vecs[3][1],
            vecs[1][2] - vecs[3][2],
        ],
        [
            vecs[2][0] - vecs[3][0],
            vecs[2][1] - vecs[3][1],
            vecs[2][2] - vecs[3][2],
        ],
    );
    if signed_vol.abs() <= 1e-5 {
        ""
    } else if signed_vol < 0.0 {
        "@@"
    } else {
        "@"
    }
}

fn emit(
    u: usize,
    parent_u: usize,
    g: &MolGraph,
    tree_children: &[Vec<(usize, u8)>],
    closures: &[Vec<(usize, usize, u8)>],
    stereo: &SmilesStereoContext,
    out: &mut String,
) {
    let a = &g.atoms[u];
    let arom = g.aromatic[u];
    let sym = if arom && matches!(a.element.as_str(), "C" | "N" | "O" | "S" | "P") {
        a.element.to_lowercase()
    } else {
        a.element.clone()
    };
    let organic = matches!(
        a.element.as_str(),
        "B" | "C" | "N" | "O" | "P" | "S" | "F" | "Cl" | "Br" | "I"
    );
    let iso = a.isotope.filter(|&v| v > 0);
    let chiral_str = tetrahedral_tag_for_atom(u, parent_u, g, tree_children, closures, stereo);
    let needs_brackets = !organic
        || a.charge != 0
        || iso.is_some()
        || !chiral_str.is_empty()
        || (arom && a.element == "N" && g.implicit_h[u] > 0);

    if needs_brackets {
        out.push('[');
        if let Some(m) = iso {
            out.push_str(&m.to_string());
        }
        out.push_str(&sym);
        out.push_str(chiral_str);
        if g.implicit_h[u] == 1 {
            out.push('H');
        } else if g.implicit_h[u] > 1 {
            out.push('H');
            out.push_str(&g.implicit_h[u].to_string());
        }
        if a.charge > 0 {
            out.push('+');
            if a.charge > 1 {
                out.push_str(&a.charge.to_string());
            }
        } else if a.charge < 0 {
            out.push('-');
            if a.charge < -1 {
                out.push_str(&(-a.charge).to_string());
            }
        }
        out.push(']');
    } else {
        out.push_str(&sym);
    }

    for &(cid, other, ord) in &closures[u] {
        if ord == 2 && !g.is_aromatic_bond(u, other) {
            out.push('=');
        } else if ord == 3 {
            out.push('#');
        } else if ord == 1 {
            if let Some(&up) = stereo.bond_dirs.get(&(u, other)) {
                out.push(if up { '/' } else { '\\' });
            }
        }
        if cid >= 10 {
            out.push('%');
        }
        out.push_str(&cid.to_string());
    }

    let children = &tree_children[u];
    for (idx, &(v, ord)) in children.iter().enumerate() {
        let is_last = idx + 1 == children.len();
        if !is_last {
            out.push('(');
        }
        if !g.is_aromatic_bond(u, v) {
            if ord == 2 {
                out.push('=');
            } else if ord == 3 {
                out.push('#');
            } else if ord == 1 {
                if let Some(&up) = stereo.bond_dirs.get(&(u, v)) {
                    out.push(if up { '/' } else { '\\' });
                }
            }
        }
        emit(v, u, g, tree_children, closures, stereo, out);
        if !is_last {
            out.push(')');
        }
    }
}

impl MolGraph {
    pub(super) fn to_smiles(&self) -> String {
        if self.atoms.is_empty() {
            return String::new();
        }
        // Start from a terminal heteroatom or terminal carbon if available for cleaner SMILES.
        let start = (0..self.atoms.len())
            .min_by_key(|&i| {
                let deg = self.adj[i].len();
                let is_c = if self.atoms[i].element == "C" { 1 } else { 0 };
                (deg, is_c, i)
            })
            .unwrap_or(0);

        // Precompute DFS tree and back-edges (ring closures).
        let n = self.atoms.len();
        let mut visited = vec![false; n];
        let mut order_in_dfs = vec![0usize; n];
        let mut parent = vec![usize::MAX; n];
        let mut tree_children: Vec<Vec<(usize, u8)>> = vec![Vec::new(); n];
        let mut closures: Vec<Vec<(usize, usize, u8)>> = vec![Vec::new(); n];
        let mut closure_id = 0usize;
        let mut step = 0usize;

        dfs(
            start,
            self,
            &mut visited,
            &mut order_in_dfs,
            &mut parent,
            &mut tree_children,
            &mut closures,
            &mut closure_id,
            &mut step,
        );

        let stereo = build_stereo_context(self, &parent, &tree_children);
        let mut out = String::new();
        emit(
            start,
            usize::MAX,
            self,
            &tree_children,
            &closures,
            &stereo,
            &mut out,
        );
        out
    }
}
