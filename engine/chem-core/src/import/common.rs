use crate::abbreviations::{derive_element_from_label, normalize_atom_label_meta};
use crate::elements::element_by_symbol;
use crate::model::{AtomId, AtomNode, BondEdge, BondId, BondOrder, BondStereo, MoleculeId};
use std::collections::{HashMap, HashSet, VecDeque};

pub(super) const IMPORT_CENTER_X: f64 = 320.0;
pub(super) const IMPORT_CENTER_Y: f64 = 220.0;

pub(super) fn assign_molecule_ids(atoms: &mut [AtomNode], bonds: &[BondEdge]) {
    if atoms.is_empty() {
        return;
    }
    let by_id: HashMap<AtomId, usize> = atoms.iter().enumerate().map(|(i, a)| (a.id, i)).collect();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); atoms.len()];
    for b in bonds {
        if let (Some(&u), Some(&v)) = (by_id.get(&b.a), by_id.get(&b.b)) {
            if u != v {
                adj[u].push(v);
                adj[v].push(u);
            }
        }
    }
    let mut visited = vec![false; atoms.len()];
    let mut seq = 1u64;
    for start in 0..atoms.len() {
        if visited[start] {
            continue;
        }
        let mol_id = MoleculeId::new(format!("mol-{seq}"));
        seq += 1;
        let mut q = VecDeque::new();
        visited[start] = true;
        q.push_back(start);
        while let Some(u) = q.pop_front() {
            atoms[u].molecule_id = mol_id.clone();
            for &v in &adj[u] {
                if !visited[v] {
                    visited[v] = true;
                    q.push_back(v);
                }
            }
        }
    }
}

pub(super) fn count_distinct_molecules(atoms: &[AtomNode]) -> u64 {
    let seq = atoms
        .iter()
        .map(|a| a.molecule_id.0.as_str())
        .collect::<HashSet<_>>()
        .len() as u64
        + 1;
    seq.max(1)
}

pub(super) fn normalize_atom_symbol_with_iso(
    raw: &str,
    prefer_abbr: bool,
) -> (String, Option<String>, Option<u32>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "*" {
        return (
            "C".to_owned(),
            (!trimmed.is_empty()).then(|| trimmed.to_owned()),
            None,
        );
    }
    if trimmed == "D" {
        return ("H".to_owned(), Some("D".to_owned()), Some(2));
    }
    if trimmed == "T" {
        return ("H".to_owned(), Some("T".to_owned()), Some(3));
    }
    if prefer_abbr {
        let (el, lbl, iso) = normalize_atom_label_meta(trimmed);
        return (el.to_owned(), lbl, iso);
    }
    if let Some(el) = element_by_symbol(trimmed) {
        return (el.symbol.to_owned(), None, None);
    }
    let derived = derive_element_from_label(trimmed);
    (derived.to_owned(), Some(trimmed.to_owned()), None)
}

#[allow(dead_code)]
pub(super) fn normalize_atom_symbol(raw: &str) -> (String, Option<String>) {
    let (el, lbl, _) = normalize_atom_symbol_with_iso(raw, false);
    (el, lbl)
}

pub(super) fn build_bond_edges(
    atoms: &[AtomNode],
    bond_pairs: &[(usize, usize)],
    bond_orders: &[BondOrder],
    bond_stereos: &[BondStereo],
) -> Vec<BondEdge> {
    let mut bonds = Vec::with_capacity(bond_pairs.len());
    for (bi, &(u, v)) in bond_pairs.iter().enumerate() {
        bonds.push(BondEdge::new(
            BondId((bi + 1) as u64),
            atoms[u].id,
            atoms[v].id,
            bond_orders[bi],
            bond_stereos[bi],
            None,
        ));
    }
    bonds
}

struct AromaticGraph {
    non_arom_bo: Vec<i32>,
    non_arom_deg: Vec<usize>,
    arom_edges: Vec<usize>,
    arom_adj: Vec<Vec<(usize, usize)>>,
}

fn build_aromatic_graph(
    n: usize,
    bond_pairs: &[(usize, usize)],
    bond_orders: &[BondOrder],
    bond_aromatic: &[bool],
) -> Option<AromaticGraph> {
    let mut non_arom_bo = vec![0i32; n];
    let mut non_arom_deg = vec![0usize; n];
    let mut arom_edges = Vec::new();
    let mut arom_adj = vec![Vec::new(); n];

    for (bi, &(u, v)) in bond_pairs.iter().enumerate() {
        if u >= n || v >= n || u == v {
            continue;
        }
        if bond_aromatic[bi] {
            arom_edges.push(bi);
            arom_adj[u].push((v, arom_edges.len() - 1));
            arom_adj[v].push((u, arom_edges.len() - 1));
        } else {
            let ord = bond_orders[bi].as_i32();
            non_arom_bo[u] += ord;
            non_arom_bo[v] += ord;
            non_arom_deg[u] += 1;
            non_arom_deg[v] += 1;
        }
    }

    (!arom_edges.is_empty()).then_some(AromaticGraph {
        non_arom_bo,
        non_arom_deg,
        arom_edges,
        arom_adj,
    })
}

fn compute_needs_double(
    atom_elements: &[&str],
    atom_charges: &[i32],
    atom_aromatic: &[bool],
    atom_explicit_h: &[Option<u32>],
    graph: &AromaticGraph,
) -> Vec<bool> {
    let n = atom_elements.len();
    let mut needs_double = vec![false; n];
    for i in 0..n {
        if (!atom_aromatic[i] && graph.arom_adj[i].is_empty()) || graph.arom_adj[i].is_empty() {
            continue;
        }
        let arom_deg = graph.arom_adj[i].len() as i32;
        let exp_h = atom_explicit_h[i].unwrap_or(0) as usize;
        let charge = atom_charges[i];
        let has_exo_multiple = graph.non_arom_bo[i] > (graph.non_arom_deg[i] as i32);
        needs_double[i] = match atom_elements[i] {
            "C" => charge == 0 && !has_exo_multiple && arom_deg <= 3,
            "N" | "P" | "As" => {
                if charge > 0 {
                    !has_exo_multiple && arom_deg <= 3
                } else if charge == 0 {
                    exp_h == 0 && graph.non_arom_deg[i] == 0 && arom_deg == 2
                } else {
                    false
                }
            }
            "O" | "S" | "Se" | "B" => false,
            _ => !has_exo_multiple && arom_deg <= 3,
        };
    }
    needs_double
}

struct BacktrackCtx<'a> {
    active_nodes: &'a [usize],
    needs_double: &'a [bool],
    arom_adj: &'a [Vec<(usize, usize)>],
    arom_edges: &'a [usize],
    matched: Vec<bool>,
    chosen: Vec<usize>,
    best: Vec<usize>,
    steps: usize,
}

fn kekulize_dfs(ctx: &mut BacktrackCtx<'_>, pos: usize) {
    if ctx.chosen.len() * 2 == ctx.active_nodes.len() || ctx.steps > 50_000 {
        if ctx.chosen.len() > ctx.best.len() {
            ctx.best = ctx.chosen.clone();
        }
        return;
    }
    let remaining_possible = ctx.active_nodes[pos..]
        .iter()
        .filter(|&&u| !ctx.matched[u])
        .count()
        / 2;
    if ctx.chosen.len() + remaining_possible <= ctx.best.len() {
        return;
    }
    let mut next_pos = pos;
    while next_pos < ctx.active_nodes.len() && ctx.matched[ctx.active_nodes[next_pos]] {
        next_pos += 1;
    }
    if next_pos >= ctx.active_nodes.len() {
        if ctx.chosen.len() > ctx.best.len() {
            ctx.best = ctx.chosen.clone();
        }
        return;
    }

    ctx.steps += 1;
    let u = ctx.active_nodes[next_pos];
    ctx.matched[u] = true;
    for &(v, arom_idx) in &ctx.arom_adj[u] {
        if ctx.needs_double[v] && !ctx.matched[v] {
            ctx.matched[v] = true;
            ctx.chosen.push(ctx.arom_edges[arom_idx]);
            kekulize_dfs(ctx, next_pos + 1);
            ctx.chosen.pop();
            ctx.matched[v] = false;
            if ctx.best.len() * 2 == ctx.active_nodes.len() {
                ctx.matched[u] = false;
                return;
            }
        }
    }
    ctx.matched[u] = false;

    // Allow skipping u only if perfect matching was blocked (odd/radical ring)
    kekulize_dfs(ctx, next_pos + 1);
}

pub(crate) fn kekulize_aromatic_bonds(
    atom_elements: &[&str],
    atom_charges: &[i32],
    atom_aromatic: &[bool],
    atom_explicit_h: &[Option<u32>],
    bond_pairs: &[(usize, usize)],
    bond_orders: &mut [BondOrder],
    bond_aromatic: &[bool],
) {
    let n = atom_elements.len();
    if n == 0 || !bond_aromatic.iter().any(|&a| a) {
        return;
    }
    let Some(graph) = build_aromatic_graph(n, bond_pairs, bond_orders, bond_aromatic) else {
        return;
    };

    let needs_double = compute_needs_double(
        atom_elements,
        atom_charges,
        atom_aromatic,
        atom_explicit_h,
        &graph,
    );
    let mut active_nodes: Vec<usize> = (0..n).filter(|&i| needs_double[i]).collect();
    // Process lower-degree constrained nodes first for speed
    active_nodes.sort_by_key(|&i| {
        graph.arom_adj[i]
            .iter()
            .filter(|&&(v, _)| needs_double[v])
            .count()
    });

    let mut ctx = BacktrackCtx {
        active_nodes: &active_nodes,
        needs_double: &needs_double,
        arom_adj: &graph.arom_adj,
        arom_edges: &graph.arom_edges,
        matched: vec![false; n],
        chosen: Vec::new(),
        best: Vec::new(),
        steps: 0,
    };
    kekulize_dfs(&mut ctx, 0);

    // Reset all aromatic bonds to Single first, then apply matched Double bonds
    for &bi in &graph.arom_edges {
        bond_orders[bi] = BondOrder::Single;
    }
    for bi in ctx.best {
        bond_orders[bi] = BondOrder::Double;
    }
}
