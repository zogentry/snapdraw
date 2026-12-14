use super::{DrawerSession, StoichiometricFragmentSummary};
use serde_json::{json, Value};
use snapdraw_core::elements::{element_by_symbol, implicit_hydrogens};
use snapdraw_core::model::{AtomId, AtomNode, BondEdge};
use snapdraw_web_ui::smarts::{SmartsQuery, TargetAtom, TargetGraph};
use std::collections::{HashMap, HashSet, VecDeque};

struct PreparedSubstructureQuery {
    normalized: String,
    lower: String,
    compact: String,
    is_single_char: bool,
    has_upper: bool,
    smarts: Option<SmartsQuery>,
}

impl PreparedSubstructureQuery {
    fn from_raw(query: &str) -> Option<Self> {
        let normalized: String = query.split_whitespace().collect::<Vec<_>>().join(" ");
        if normalized.is_empty() {
            return None;
        }
        let lower = normalized.to_ascii_lowercase();
        let compact: String = lower.chars().filter(|c| !c.is_whitespace()).collect();
        let is_single_char = normalized.chars().count() == 1;
        let has_upper = normalized.chars().any(|c| c.is_ascii_uppercase());
        let has_smarts_punct = normalized.chars().any(|c| {
            matches!(
                c,
                '[' | ']' | '(' | ')' | '=' | '#' | ':' | '~' | '*' | '%' | '.'
            ) || c.is_ascii_digit()
        });
        let has_bare_any = normalized.bytes().any(|b| b == b'a' || b == b'A');
        let smarts = if !is_single_char
            && (has_smarts_punct
                || (!normalized.chars().all(|c| c.is_ascii_lowercase()) && !has_bare_any))
        {
            SmartsQuery::parse(&normalized).ok()
        } else {
            None
        };
        Some(Self {
            normalized,
            lower,
            compact,
            is_single_char,
            has_upper,
            smarts,
        })
    }

    fn matches_fragment(
        &self,
        frag: &StoichiometricFragmentSummary,
        by_id: &HashMap<AtomId, &AtomNode>,
        bonds: &[BondEdge],
    ) -> bool {
        let comp_atoms: Vec<&AtomNode> = frag
            .atom_ids
            .iter()
            .filter_map(|id| by_id.get(id).copied())
            .collect();
        if comp_atoms.iter().any(|a| {
            a.element.eq_ignore_ascii_case(&self.normalized)
                || a.label
                    .as_deref()
                    .is_some_and(|lbl| lbl.eq_ignore_ascii_case(&self.normalized))
        }) {
            return true;
        }
        if self.matches_formula_or_smiles(frag) || self.matches_name(frag) {
            return true;
        }
        self.smarts.as_ref().is_some_and(|sq| {
            let comp_set: HashSet<AtomId> = frag.atom_ids.iter().copied().collect();
            let comp_bonds: Vec<&BondEdge> = bonds
                .iter()
                .filter(|b| comp_set.contains(&b.a) && comp_set.contains(&b.b))
                .collect();
            let (exp_atoms, exp_bonds) =
                snapdraw_core::abbreviations::expand_component_for_export(&comp_atoms, &comp_bonds);
            let exp_atom_refs: Vec<&AtomNode> = exp_atoms.iter().collect();
            let exp_bond_refs: Vec<&BondEdge> = exp_bonds.iter().collect();
            let target = build_smarts_target_graph(&exp_atom_refs, &exp_bond_refs);
            sq.find_first(&target).is_some()
        })
    }

    fn matches_formula_or_smiles(&self, frag: &StoichiometricFragmentSummary) -> bool {
        let formula_match = if self.is_single_char {
            frag.formula.eq_ignore_ascii_case(&self.normalized)
        } else {
            frag.formula.to_ascii_lowercase().contains(&self.compact)
        };
        if formula_match {
            return true;
        }
        if self.is_single_char {
            frag.smiles.eq_ignore_ascii_case(&self.normalized)
        } else if self.has_upper {
            frag.smiles.contains(&self.normalized)
        } else {
            frag.smiles.to_ascii_lowercase().contains(&self.compact)
        }
    }

    fn matches_name(&self, frag: &StoichiometricFragmentSummary) -> bool {
        if self.is_single_char {
            return false;
        }
        let name_norm: String = frag
            .name
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase();
        name_norm.contains(&self.lower)
    }
}

impl DrawerSession {
    /// Search canvas molecules by name, formula, SMILES, atom element/label, or SMARTS substructure,
    /// selecting matched atoms on the canvas and returning match details.
    pub fn search_substructure(&mut self, query: &str) -> Value {
        let Some(prepared) = PreparedSubstructureQuery::from_raw(query) else {
            self.clear_selection();
            return json!({
                "query": "",
                "matchCount": 0,
                "moleculeIds": Vec::<String>::new(),
                "atomIds": Vec::<u64>::new(),
                "matches": Vec::<Value>::new(),
            });
        };

        let summaries = self.fragment_summaries();
        let by_id: HashMap<AtomId, &AtomNode> =
            self.scene.atoms.iter().map(|a| (a.id, a)).collect();

        let mut matched_mols: Vec<String> = Vec::new();
        let mut matched_atom_ids: Vec<AtomId> = Vec::new();
        let mut matched_atoms_u64: Vec<u64> = Vec::new();
        let mut match_entries: Vec<Value> = Vec::new();

        for frag in summaries {
            if self.hidden_molecules.contains(frag.id.as_str()) {
                continue;
            }
            if prepared.matches_fragment(&frag, &by_id, &self.scene.bonds) {
                let ids_u64: Vec<u64> = frag.atom_ids.iter().map(|id| id.0).collect();
                matched_mols.push(frag.id.0.clone());
                matched_atom_ids.extend(frag.atom_ids.iter().copied());
                matched_atoms_u64.extend(&ids_u64);
                match_entries.push(json!({
                    "id": frag.id.0,
                    "name": frag.name,
                    "formula": frag.formula,
                    "smiles": frag.smiles,
                    "atomIds": ids_u64,
                }));
            }
        }

        self.select_atoms(&matched_atom_ids);
        json!({
            "query": prepared.normalized,
            "matchCount": matched_mols.len(),
            "moleculeIds": matched_mols,
            "atomIds": matched_atoms_u64,
            "matches": match_entries,
        })
    }
}

fn build_adjacency(atoms: &[&AtomNode], bonds: &[&BondEdge]) -> (Vec<Vec<(usize, u8)>>, Vec<u32>) {
    let n = atoms.len();
    let mut idx_by_id = HashMap::with_capacity(n);
    for (i, a) in atoms.iter().enumerate() {
        idx_by_id.insert(a.id, i);
    }
    let mut adj_ord: Vec<Vec<(usize, u8)>> = vec![Vec::new(); n];
    let mut bond_sum = vec![0i32; n];
    for b in bonds {
        let (Some(&u), Some(&v)) = (idx_by_id.get(&b.a), idx_by_id.get(&b.b)) else {
            continue;
        };
        if u == v || adj_ord[u].iter().any(|&(nb, _)| nb == v) {
            continue;
        }
        let ord = b.order.as_u8().clamp(1, 3);
        adj_ord[u].push((v, ord));
        adj_ord[v].push((u, ord));
        bond_sum[u] += i32::from(ord);
        bond_sum[v] += i32::from(ord);
    }
    let imp_h: Vec<u32> = atoms
        .iter()
        .zip(&bond_sum)
        .map(|(a, &bs)| implicit_hydrogens(&a.element, bs, a.charge))
        .collect();
    (adj_ord, imp_h)
}

fn bfs_edge_cycle(adj_ord: &[Vec<(usize, u8)>], u: usize, v: usize) -> Option<Vec<usize>> {
    let n = adj_ord.len();
    let mut dist = vec![usize::MAX; n];
    let mut prev = vec![usize::MAX; n];
    let mut q = VecDeque::new();
    dist[u] = 0;
    q.push_back(u);
    while let Some(x) = q.pop_front() {
        if dist[x] >= 7 {
            continue;
        }
        for &(nb, _) in &adj_ord[x] {
            if (x == u && nb == v) || (x == v && nb == u) {
                continue;
            }
            if dist[nb] == usize::MAX {
                dist[nb] = dist[x] + 1;
                prev[nb] = x;
                q.push_back(nb);
            }
        }
    }
    if dist[v] == usize::MAX {
        return None;
    }
    let mut cycle = vec![v];
    let mut cur = v;
    while cur != u {
        cur = prev[cur];
        cycle.push(cur);
    }
    Some(cycle)
}

fn find_small_rings(adj_ord: &[Vec<(usize, u8)>]) -> Vec<Vec<usize>> {
    let mut rings: Vec<Vec<usize>> = Vec::new();
    let mut unique_rings: HashSet<Vec<usize>> = HashSet::new();
    for (u, u_nbs) in adj_ord.iter().enumerate() {
        for &(v, _) in u_nbs {
            if u >= v {
                continue;
            }
            if let Some(cycle) = bfs_edge_cycle(adj_ord, u, v) {
                let mut key = cycle.clone();
                key.sort_unstable();
                if unique_rings.insert(key) {
                    rings.push(cycle);
                }
            }
        }
    }
    rings
}

fn is_ring_aromatic(
    ring: &[usize],
    atoms: &[&AtomNode],
    adj_ord: &[Vec<(usize, u8)>],
    imp_h: &[u32],
    aromatic: &[bool],
) -> bool {
    let ring_set: HashSet<usize> = ring.iter().copied().collect();
    let mut pi_electrons = 0u32;
    for &u in ring {
        let el = atoms[u].element.as_str();
        let has_ring_double = adj_ord[u]
            .iter()
            .any(|&(nb, ord)| ord == 2 && ring_set.contains(&nb));
        match el {
            "C" if has_ring_double || aromatic[u] => pi_electrons += 1,
            "N" if has_ring_double => pi_electrons += 1,
            "N" if imp_h[u] >= 1 || adj_ord[u].len() == 3 => pi_electrons += 2,
            "N" if aromatic[u] => pi_electrons += 1,
            "O" | "S" if !has_ring_double => pi_electrons += 2,
            _ => return false,
        }
    }
    pi_electrons == 6
}

fn perceive_aromatic_rings(
    atoms: &[&AtomNode],
    adj_ord: &[Vec<(usize, u8)>],
    imp_h: &[u32],
    rings: &[Vec<usize>],
) -> (Vec<bool>, Vec<Vec<usize>>) {
    let mut aromatic = vec![false; atoms.len()];
    let mut is_ring_arom = vec![false; rings.len()];
    let mut aromatic_rings: Vec<Vec<usize>> = Vec::new();
    loop {
        let mut progressed = false;
        for (idx, r) in rings.iter().enumerate() {
            if is_ring_arom[idx] || (r.len() != 5 && r.len() != 6) {
                continue;
            }
            if is_ring_aromatic(r, atoms, adj_ord, imp_h, &aromatic) {
                is_ring_arom[idx] = true;
                for &u in r {
                    aromatic[u] = true;
                }
                aromatic_rings.push(r.clone());
                progressed = true;
            }
        }
        if !progressed {
            break;
        }
    }
    (aromatic, aromatic_rings)
}

fn compute_ring_counts_and_arom_bonds(
    n: usize,
    rings: &[Vec<usize>],
    aromatic_rings: &[Vec<usize>],
) -> (Vec<u8>, HashSet<(usize, usize)>) {
    let mut ring_counts = vec![0u8; n];
    for r in rings {
        for &u in r {
            ring_counts[u] = ring_counts[u].saturating_add(1);
        }
    }
    let mut arom_bonds: HashSet<(usize, usize)> = HashSet::new();
    for r in aromatic_rings {
        for (i, &u) in r.iter().enumerate() {
            let v = r[(i + 1) % r.len()];
            arom_bonds.insert((u.min(v), u.max(v)));
        }
    }
    (ring_counts, arom_bonds)
}

fn build_smarts_target_graph(atoms: &[&AtomNode], bonds: &[&BondEdge]) -> TargetGraph {
    let (adj_ord, imp_h) = build_adjacency(atoms, bonds);
    let rings = find_small_rings(&adj_ord);
    let (aromatic, aromatic_rings) = perceive_aromatic_rings(atoms, &adj_ord, &imp_h, &rings);
    let (ring_counts, arom_bonds) =
        compute_ring_counts_and_arom_bonds(atoms.len(), &rings, &aromatic_rings);

    let target_atoms = atoms
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let explicit = u8::try_from(adj_ord[i].len()).unwrap_or(u8::MAX);
            let ih = u8::try_from(imp_h[i]).unwrap_or(u8::MAX);
            TargetAtom {
                atomic_num: element_by_symbol(&a.element).map_or(6, |e| e.atomic_number),
                aromatic: aromatic[i],
                implicit_h: ih,
                total_degree: explicit.saturating_add(ih),
                ring_count: ring_counts[i],
                charge: a.charge.clamp(-128, 127) as i8,
            }
        })
        .collect();
    let target_adj = adj_ord
        .iter()
        .enumerate()
        .map(|(u, nbs)| {
            nbs.iter()
                .map(|&(v, ord)| (v, ord, arom_bonds.contains(&(u.min(v), u.max(v)))))
                .collect()
        })
        .collect();
    TargetGraph {
        atoms: target_atoms,
        adj: target_adj,
    }
}
