use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::OnceLock;

use crate::scaffold_catalog::{SCAFFOLDS, SUBSTITUENTS};
use crate::smarts::{element_atomic_num, SmartsQuery, TargetAtom, TargetGraph};

use super::MolGraph;

struct CompiledCatalog {
    scaffolds: Vec<(&'static str, &'static str, SmartsQuery)>,
    substituents: Vec<(&'static str, &'static str, SmartsQuery)>,
}

fn compiled_catalog() -> &'static CompiledCatalog {
    static CATALOG: OnceLock<CompiledCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut scaffolds = Vec::with_capacity(SCAFFOLDS.len());
        for s in SCAFFOLDS {
            if let Ok(q) = SmartsQuery::parse(s.smarts) {
                scaffolds.push((s.name, s.category, q));
            }
        }
        let mut substituents = Vec::with_capacity(SUBSTITUENTS.len());
        for s in SUBSTITUENTS {
            if let Ok(q) = SmartsQuery::parse(s.smarts) {
                substituents.push((s.abbrev, s.full_name, q));
            }
        }
        CompiledCatalog {
            scaffolds,
            substituents,
        }
    })
}

struct AcyclicChainFeatures {
    suffix_group: Option<(&'static str, usize)>,
    prefixes: Vec<(usize, String)>,
    unsat_double: Vec<usize>,
    unsat_triple: Vec<usize>,
}

fn detect_chain_suffix_group(
    g: &MolGraph,
    u: usize,
    pos: usize,
    chain_len: usize,
    current: Option<(&'static str, usize)>,
) -> Option<(&'static str, usize)> {
    let dbl_o = g.adj[u]
        .iter()
        .any(|&(nb, ord)| ord == 2 && g.atoms[nb].element == "O");
    let sgl_oh = g.adj[u]
        .iter()
        .any(|&(nb, ord)| ord == 1 && g.atoms[nb].element == "O" && g.adj[nb].len() == 1);
    let trp_n = g.adj[u]
        .iter()
        .any(|&(nb, ord)| ord == 3 && g.atoms[nb].element == "N");

    if dbl_o && sgl_oh {
        Some(("oic acid", pos))
    } else if trp_n {
        Some(("nitrile", pos))
    } else if dbl_o && (pos == 0 || pos + 1 == chain_len) {
        current.or(Some(("al", pos)))
    } else if dbl_o {
        current.or(Some(("one", pos)))
    } else if sgl_oh {
        current.or(Some(("ol", pos)))
    } else if g.adj[u]
        .iter()
        .any(|&(nb, ord)| ord == 1 && g.atoms[nb].element == "N" && g.adj[nb].len() == 1)
    {
        current.or(Some(("amine", pos)))
    } else {
        current
    }
}

fn collect_acyclic_features(
    g: &MolGraph,
    chain: &[usize],
    chain_set: &HashSet<usize>,
) -> AcyclicChainFeatures {
    let chain_len = chain.len();
    let mut suffix_group: Option<(&'static str, usize)> = None;
    let mut prefixes: Vec<(usize, String)> = Vec::new();
    let mut unsat_double: Vec<usize> = Vec::new();
    let mut unsat_triple: Vec<usize> = Vec::new();

    for (pos, &u) in chain.iter().enumerate() {
        if pos + 1 < chain_len {
            let ord = g.bond_order(u, chain[pos + 1]);
            if ord == 2 {
                unsat_double.push(pos);
            } else if ord == 3 {
                unsat_triple.push(pos);
            }
        }
        suffix_group = detect_chain_suffix_group(g, u, pos, chain_len, suffix_group);

        // Record side-chain / halide prefixes.
        for &(nb, ord) in &g.adj[u] {
            if chain_set.contains(&nb) {
                continue;
            }
            let el = g.atoms[nb].element.as_str();
            if matches!(el, "F" | "Cl" | "Br" | "I" | "C") {
                if let Some(sub) = g.describe_substituent(nb, u, ord, chain_set) {
                    prefixes.push((pos, sub));
                }
            }
        }
    }

    AcyclicChainFeatures {
        suffix_group,
        prefixes,
        unsat_double,
        unsat_triple,
    }
}

fn should_reverse_acyclic_chain(chain_len: usize, features: &AcyclicChainFeatures) -> bool {
    if let Some((_, p)) = features.suffix_group {
        (chain_len - 1 - p) < p
    } else if let Some(&p) = features
        .unsat_double
        .first()
        .or_else(|| features.unsat_triple.first())
    {
        (chain_len - 1 - (p + 1)) < p
    } else if !features.prefixes.is_empty() {
        let fwd: Vec<usize> = features.prefixes.iter().map(|&(p, _)| p + 1).collect();
        let rev: Vec<usize> = features
            .prefixes
            .iter()
            .map(|&(p, _)| chain_len - p)
            .collect();
        rev < fwd
    } else {
        false
    }
}

fn trivial_acyclic_name(chain_len: usize, grp: &str, loc: usize) -> Option<&'static str> {
    match (chain_len, grp, loc) {
        (1, "oic acid", _) => Some("formic acid"),
        (2, "oic acid", _) => Some("acetic acid"),
        (1, "al", _) => Some("formaldehyde"),
        (2, "al", _) => Some("acetaldehyde"),
        (3, "one", 2) => Some("acetone"),
        (2, "nitrile", _) => Some("acetonitrile"),
        (1, "ol", _) => Some("methanol"),
        (2, "ol", _) => Some("ethanol"),
        (1, "amine", _) => Some("methylamine"),
        (2, "amine", _) => Some("ethylamine"),
        _ => None,
    }
}

fn build_acyclic_base_name(
    chain_len: usize,
    features: &AcyclicChainFeatures,
    map_pos: impl Fn(usize) -> usize,
) -> String {
    let stem = alkane_stem(chain_len);
    let mut base = if !features.unsat_triple.is_empty() {
        let loc = map_pos(features.unsat_triple[0]).min(map_pos(features.unsat_triple[0] + 1));
        if chain_len <= 3 {
            format!("{stem}yne")
        } else {
            format!("{stem}-{loc}-yne")
        }
    } else if !features.unsat_double.is_empty() {
        let loc = map_pos(features.unsat_double[0]).min(map_pos(features.unsat_double[0] + 1));
        if chain_len <= 3 {
            format!("{stem}ene")
        } else {
            format!("{stem}-{loc}-ene")
        }
    } else {
        format!("{stem}ane")
    };

    if let Some((grp, p)) = features.suffix_group {
        let loc = map_pos(p);
        base = if grp == "oic acid" || grp == "al" {
            format!("{}{}", &base[..base.len() - 1], grp)
        } else if grp == "nitrile" {
            format!("{base}nitrile")
        } else if chain_len <= 2 {
            format!("{}{}", &base[..base.len() - 1], grp)
        } else {
            format!("{}-{}-{}", &base[..base.len() - 1], loc, grp)
        };
    }
    base
}

impl MolGraph {
    pub(super) fn name(&self) -> String {
        if self.atoms.is_empty() {
            return String::new();
        }
        if self.atoms.len() == 1 {
            return single_atom_name(&self.atoms[0].element, self.atoms[0].charge);
        }
        if !self.rings.is_empty() {
            if let Some(ring_name) = self.name_cyclic() {
                return ring_name;
            }
        }
        if let Some(acyclic) = self.name_acyclic() {
            return acyclic;
        }
        self.formula_and_mw().0
    }

    fn to_target_graph(&self) -> TargetGraph {
        let n = self.atoms.len();
        let mut ring_counts = vec![0u8; n];
        for r in &self.rings {
            for &u in r {
                ring_counts[u] = ring_counts[u].saturating_add(1);
            }
        }
        let mut arom_bonds: HashSet<(usize, usize)> = HashSet::new();
        for r in &self.aromatic_rings {
            for i in 0..r.len() {
                let u = r[i];
                let v = r[(i + 1) % r.len()];
                arom_bonds.insert((u.min(v), u.max(v)));
            }
        }
        let atoms = (0..n)
            .map(|i| {
                let a = &self.atoms[i];
                let explicit = self.adj[i].len() as u8;
                let imp_h = self.implicit_h[i].min(255) as u8;
                TargetAtom {
                    atomic_num: element_atomic_num(&a.element).unwrap_or(6),
                    aromatic: self.aromatic[i],
                    implicit_h: imp_h,
                    total_degree: explicit.saturating_add(imp_h),
                    ring_count: ring_counts[i],
                    charge: a.charge.clamp(-128, 127) as i8,
                }
            })
            .collect();
        let adj = (0..n)
            .map(|u| {
                self.adj[u]
                    .iter()
                    .map(|&(v, ord)| {
                        let is_arom = arom_bonds.contains(&(u.min(v), u.max(v)));
                        (v, ord, is_arom)
                    })
                    .collect()
            })
            .collect();
        TargetGraph { atoms, adj }
    }

    fn name_via_smarts_catalog(&self) -> Option<String> {
        const MONOCYCLE_PARENTS: &[&str] = &[
            "benzene",
            "pyridine",
            "pyridazine",
            "pyrimidine",
            "pyrazine",
            "pyrrole",
            "furan",
            "thiophene",
            "pyrazole",
            "imidazole",
            "oxazole",
            "thiazole",
            "tetrahydrofuran",
            "pyrrolidine",
            "piperidine",
            "tetrahydropyran",
            "piperazine",
            "morpholine",
            "cyclohexane",
            "cyclopentane",
            "cyclobutane",
            "cyclopropane",
        ];
        let target = self.to_target_graph();
        let cat = compiled_catalog();
        for (scaffold_name, category, query) in &cat.scaffolds {
            // Delegate simple monocycles to our exact IUPAC locant namer instead of falling
            // through to generic catchall scaffolds (e.g., `N-heterocycle`).
            if self.rings.len() == 1
                && (*scaffold_name == "benzene"
                    || *scaffold_name == "cyclohexane"
                    || MONOCYCLE_PARENTS.contains(scaffold_name))
            {
                if query.find_first(&target).is_some() {
                    return None;
                }
                continue;
            }
            if *scaffold_name == "benzene" || *scaffold_name == "cyclohexane" {
                continue;
            }
            if let Some(matched_atoms) = query.find_first(&target) {
                let core_set: HashSet<usize> = matched_atoms.iter().copied().collect();
                let mut sub_names: Vec<String> = Vec::new();
                let mut claimed: HashSet<usize> = core_set.clone();

                // Match attached substituents against all 127 SMARTS substituent patterns (priority order).
                for (_abbrev, full_name, sub_q) in &cat.substituents {
                    for m in sub_q.find_all(&target, 8) {
                        if m.iter().any(|a| claimed.contains(a)) {
                            continue;
                        }
                        let touches_core = m
                            .iter()
                            .any(|&a| self.adj[a].iter().any(|&(nb, _)| core_set.contains(&nb)));
                        if touches_core {
                            for &a in &m {
                                claimed.insert(a);
                            }
                            sub_names.push((*full_name).to_string());
                        }
                    }
                }

                // Fallback for any remaining single-atom substituents not claimed by SMARTS.
                for &u in &matched_atoms {
                    for &(nb, ord) in &self.adj[u] {
                        if claimed.contains(&nb) {
                            continue;
                        }
                        if let Some(desc) = self.describe_substituent(nb, u, ord, &claimed) {
                            claimed.insert(nb);
                            sub_names.push(desc);
                        }
                    }
                }

                if sub_names.is_empty() {
                    return Some((*scaffold_name).to_string());
                }
                sub_names.sort();
                // Group duplicate substituents with di/tri/tetra.
                let mut grouped: BTreeMap<&str, usize> = BTreeMap::new();
                for s in &sub_names {
                    *grouped.entry(s.as_str()).or_insert(0) += 1;
                }
                let prefix = grouped
                    .into_iter()
                    .map(|(n, c)| format!("{}{n}", mult_prefix(c)))
                    .collect::<Vec<_>>()
                    .join("-");
                let _ = category;
                return Some(format!("{prefix}-{scaffold_name}"));
            }
        }
        None
    }

    fn name_cyclic(&self) -> Option<String> {
        // 1. Match against the complete 256-scaffold + 127-substituent SnapChem SMARTS catalog
        //    (fused tricyclics, fused bicyclics, bridged/spiro systems, heterocycles).
        if let Some(catalog_name) = self.name_via_smarts_catalog() {
            return Some(catalog_name);
        }
        // 2. Check fused aromatic / bicyclic fallback.
        if self.rings.len() >= 2 {
            if let Some(fused) = self.name_fused_system() {
                return Some(fused);
            }
        }
        // 3. Single-ring parent (benzene with exact IUPAC locants, or cycloalkane/alkene).
        let primary = self
            .aromatic_rings
            .iter()
            .max_by_key(|r| r.len())
            .or_else(|| self.rings.iter().max_by_key(|r| r.len()))?;
        let ring_set: HashSet<usize> = primary.iter().copied().collect();
        let is_arom = self.aromatic_rings.iter().any(|r| r == primary);
        let ring_len = primary.len();

        // Collect substituents attached to each ring position.
        let mut subs_by_pos: Vec<(usize, String)> = Vec::new();
        for (pos, &u) in primary.iter().enumerate() {
            for &(nb, ord) in &self.adj[u] {
                if ring_set.contains(&nb) {
                    continue;
                }
                if let Some(sub_name) = self.describe_substituent(nb, u, ord, &ring_set) {
                    subs_by_pos.push((pos, sub_name));
                }
            }
        }

        // Identify base ring scaffold name.
        let hetero: Vec<(usize, &str)> = primary
            .iter()
            .enumerate()
            .filter(|(_, &u)| self.atoms[u].element != "C")
            .map(|(i, &u)| (i, self.atoms[u].element.as_str()))
            .collect();

        let base_scaffold = identify_monocycle(ring_len, is_arom, &hetero, primary, self);

        if subs_by_pos.is_empty() {
            return Some(base_scaffold);
        }

        // Special-case benzene parent promotion (phenol, aniline, toluene, benzoic acid, etc.).
        if base_scaffold == "benzene" {
            return Some(name_substituted_benzene(ring_len, &subs_by_pos));
        }

        // General substituted monocycle: renumber so heteroatom (if any) is pos 1, else lowest locants.
        let anchor_offset = hetero.first().map(|&(i, _)| i).unwrap_or(0);
        let numbered =
            best_ring_numbering(ring_len, &subs_by_pos, !hetero.is_empty(), anchor_offset);

        // Single alcohol/ketone on cycloalkane (cyclohexanol, cyclohexanone).
        if hetero.is_empty() && !is_arom && numbered.len() == 1 {
            let (_, ref s) = numbered[0];
            if s == "hydroxy" && base_scaffold.ends_with("ane") {
                return Some(format!("{}ol", &base_scaffold[..base_scaffold.len() - 1]));
            }
            if s == "oxo" && base_scaffold.ends_with("ane") {
                return Some(format!("{}one", &base_scaffold[..base_scaffold.len() - 1]));
            }
        }

        Some(format_prefixed_name(
            &base_scaffold,
            &numbered,
            numbered.len() == 1 && hetero.is_empty(),
        ))
    }

    fn name_fused_system(&self) -> Option<String> {
        // Count shared atoms between rings to detect fused bicycles/tricycles.
        let total_ring_atoms: HashSet<usize> = self.rings.iter().flatten().copied().collect();
        let all_aromatic = self.rings.iter().all(|r| self.aromatic_rings.contains(r));
        let hetero_els: Vec<&str> = total_ring_atoms
            .iter()
            .filter(|&&u| self.atoms[u].element != "C")
            .map(|&u| self.atoms[u].element.as_str())
            .collect();
        let has_subs = total_ring_atoms.iter().any(|&u| {
            self.adj[u]
                .iter()
                .any(|&(nb, _)| !total_ring_atoms.contains(&nb))
        });

        if self.rings.len() == 2 && all_aromatic {
            let mut sizes = [self.rings[0].len(), self.rings[1].len()];
            sizes.sort();
            let base = match (sizes, hetero_els.as_slice(), total_ring_atoms.len()) {
                ([6, 6], [], 10) => Some("naphthalene"),
                ([5, 6], ["N"], 9) => Some("indole"),
                ([5, 6], ["O"], 9) => Some("benzofuran"),
                ([5, 6], ["S"], 9) => Some("benzothiophene"),
                ([6, 6], ["N"], 10) => Some("quinoline"),
                ([5, 6], ["N", "N"], 9) => Some("benzimidazole"),
                _ => None,
            };
            if let Some(b) = base {
                return Some(if has_subs {
                    format!("substituted {b}")
                } else {
                    b.to_string()
                });
            }
        }
        if self.rings.len() == 3
            && all_aromatic
            && total_ring_atoms.len() == 14
            && hetero_els.is_empty()
        {
            return Some(if has_subs {
                "substituted anthracene".to_string()
            } else {
                "anthracene".to_string()
            });
        }
        None
    }

    fn describe_substituent(
        &self,
        root: usize,
        parent: usize,
        bond_order: u8,
        forbidden: &HashSet<usize>,
    ) -> Option<String> {
        let el = self.atoms[root].element.as_str();
        // Collect subtree atoms reachable from `root` without going through `parent` or `forbidden`.
        let mut sub_atoms = Vec::new();
        let mut stack = vec![root];
        let mut seen = HashSet::new();
        seen.insert(parent);
        seen.insert(root);
        while let Some(u) = stack.pop() {
            sub_atoms.push(u);
            for &(nb, _) in &self.adj[u] {
                if !seen.contains(&nb) && !forbidden.contains(&nb) {
                    seen.insert(nb);
                    stack.push(nb);
                }
            }
        }

        if bond_order == 2 && el == "O" && sub_atoms.len() == 1 {
            return Some("oxo".to_string());
        }
        if sub_atoms.len() == 1 {
            return Some(match el {
                "O" => "hydroxy".to_string(),
                "N" => "amino".to_string(),
                "S" => "sulfanyl".to_string(),
                "F" => "fluoro".to_string(),
                "Cl" => "chloro".to_string(),
                "Br" => "bromo".to_string(),
                "I" => "iodo".to_string(),
                "C" => "methyl".to_string(),
                _ => el.to_lowercase(),
            });
        }

        // Common multi-atom functional groups attached at `root`.
        let children: Vec<(usize, u8)> = self.adj[root]
            .iter()
            .copied()
            .filter(|&(nb, _)| nb != parent && !forbidden.contains(&nb))
            .collect();

        if el == "N" && sub_atoms.len() == 3 {
            let o_count = children
                .iter()
                .filter(|&&(nb, _)| self.atoms[nb].element == "O")
                .count();
            if o_count == 2 {
                return Some("nitro".to_string());
            }
            let c_single = children
                .iter()
                .filter(|&&(nb, ord)| {
                    ord == 1 && self.atoms[nb].element == "C" && self.adj[nb].len() == 1
                })
                .count();
            if c_single == 2 {
                return Some("dimethylamino".to_string());
            }
        }
        if el == "C" && sub_atoms.len() == 4 {
            let f_count = children
                .iter()
                .filter(|&&(nb, ord)| ord == 1 && self.atoms[nb].element == "F")
                .count();
            if f_count == 3 {
                return Some("trifluoromethyl".to_string());
            }
        }
        if el == "C" && sub_atoms.len() == 2 {
            if let Some(&(nb, ord)) = children.first() {
                match (self.atoms[nb].element.as_str(), ord) {
                    ("N", 3) => return Some("cyano".to_string()),
                    ("O", 2) => return Some("formyl".to_string()),
                    ("C", 2) => return Some("vinyl".to_string()),
                    ("C", 3) => return Some("ethynyl".to_string()),
                    ("C", 1) => return Some("ethyl".to_string()),
                    _ => {}
                }
            }
        }
        if el == "C" && sub_atoms.len() == 3 {
            let dbl_o = children
                .iter()
                .any(|&(nb, ord)| ord == 2 && self.atoms[nb].element == "O");
            let sgl_oh = children.iter().any(|&(nb, ord)| {
                ord == 1 && self.atoms[nb].element == "O" && self.adj[nb].len() == 1
            });
            let sgl_c = children.iter().any(|&(nb, ord)| {
                ord == 1 && self.atoms[nb].element == "C" && self.adj[nb].len() == 1
            });
            if dbl_o && sgl_oh {
                return Some("carboxy".to_string());
            }
            if dbl_o && sgl_c {
                return Some("acetyl".to_string());
            }
        }
        if el == "C" && children.len() == 2 {
            let dbl_o = children.iter().find(|&&(nb, ord)| {
                ord == 2 && self.atoms[nb].element == "O" && self.adj[nb].len() == 1
            });
            let bridge_o = children.iter().find(|&&(nb, ord)| {
                ord == 1 && self.atoms[nb].element == "O" && self.adj[nb].len() == 2
            });
            if let (Some(_), Some(&(o_idx, _))) = (dbl_o, bridge_o) {
                if let Some(&(r_root, 1)) = self.adj[o_idx].iter().find(|&&(nb, _)| nb != root) {
                    if let Some((alkyl, count)) = collect_alkyl_subtree(self, r_root, o_idx) {
                        if count + 3 == sub_atoms.len() {
                            let ester_sub = match alkyl.as_str() {
                                "methyl" => "methoxycarbonyl".to_string(),
                                "ethyl" => "ethoxycarbonyl".to_string(),
                                "propyl" => "propoxycarbonyl".to_string(),
                                "isopropyl" => "isopropoxycarbonyl".to_string(),
                                "butyl" => "butoxycarbonyl".to_string(),
                                "tert-butyl" => "tert-butoxycarbonyl".to_string(),
                                _ => format!("{alkyl}oxycarbonyl"),
                            };
                            return Some(ester_sub);
                        }
                    }
                }
            }
        }
        if el == "O"
            && sub_atoms.len() == 2
            && children.len() == 1
            && self.atoms[children[0].0].element == "C"
        {
            return Some("methoxy".to_string());
        }
        if el == "O" && children.len() == 1 && self.atoms[children[0].0].element == "C" {
            if let Some((alkyl, count)) = collect_alkyl_subtree(self, children[0].0, root) {
                if count + 1 == sub_atoms.len() {
                    if alkyl == "ethyl" {
                        return Some("ethoxy".to_string());
                    }
                    return Some(format!("{alkyl}oxy"));
                }
            }
        }
        if el == "C" && sub_atoms.iter().all(|&u| self.atoms[u].element == "C") {
            if sub_atoms.len() == 3 && children.len() == 2 {
                return Some("isopropyl".to_string());
            }
            if sub_atoms.len() == 4 && children.len() == 3 {
                return Some("tert-butyl".to_string());
            }
            return Some(format!("{}yl", alkane_stem(sub_atoms.len())));
        }
        Some(format!("{}-group", el.to_lowercase()))
    }

    fn name_acyclic_hetero_linked(&self) -> Option<String> {
        let total = self.atoms.len();
        // 1. Carboxylic esters: R1-C(=O)-O-R2
        for (c_idx, a) in self.atoms.iter().enumerate() {
            if a.element != "C" {
                continue;
            }
            let dbl_o = self.adj[c_idx].iter().find(|&&(nb, ord)| {
                ord == 2 && self.atoms[nb].element == "O" && self.adj[nb].len() == 1
            });
            let bridge_o = self.adj[c_idx].iter().find(|&&(nb, ord)| {
                ord == 1 && self.atoms[nb].element == "O" && self.adj[nb].len() == 2
            });
            if let (Some(&(o2_idx, _)), Some(&(o1_idx, _))) = (dbl_o, bridge_o) {
                let Some(&(r2_root, 1)) = self.adj[o1_idx].iter().find(|&&(nb, _)| nb != c_idx)
                else {
                    continue;
                };
                let Some((r2_name, r2_cnt)) = collect_alkyl_subtree(self, r2_root, o1_idx) else {
                    continue;
                };
                let mut acyl_cnt = 1usize; // c_idx
                let rest_nbs: Vec<(usize, u8)> = self.adj[c_idx]
                    .iter()
                    .copied()
                    .filter(|&(nb, _)| nb != o2_idx && nb != o1_idx)
                    .collect();
                let valid_acyl = if rest_nbs.is_empty() {
                    true
                } else if rest_nbs.len() == 1 && rest_nbs[0].1 == 1 {
                    if let Some((_, c1)) = collect_alkyl_subtree(self, rest_nbs[0].0, c_idx) {
                        acyl_cnt += c1;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if valid_acyl && acyl_cnt + 2 + r2_cnt == total {
                    let oate = match acyl_cnt {
                        1 => "formate".to_string(),
                        2 => "acetate".to_string(),
                        n => format!("{}anoate", alkane_stem(n)),
                    };
                    return Some(format!("{r2_name} {oate}"));
                }
            }
        }

        // 2. Simple amides: R1-C(=O)-NR2R3
        for (c_idx, a) in self.atoms.iter().enumerate() {
            if a.element != "C" {
                continue;
            }
            let dbl_o = self.adj[c_idx].iter().find(|&&(nb, ord)| {
                ord == 2 && self.atoms[nb].element == "O" && self.adj[nb].len() == 1
            });
            let n_link = self.adj[c_idx]
                .iter()
                .find(|&&(nb, ord)| ord == 1 && self.atoms[nb].element == "N");
            if let (Some(&(o2_idx, _)), Some(&(n_idx, _))) = (dbl_o, n_link) {
                let mut acyl_cnt = 1usize;
                let rest_nbs: Vec<(usize, u8)> = self.adj[c_idx]
                    .iter()
                    .copied()
                    .filter(|&(nb, _)| nb != o2_idx && nb != n_idx)
                    .collect();
                let valid_acyl = if rest_nbs.is_empty() {
                    true
                } else if rest_nbs.len() == 1 && rest_nbs[0].1 == 1 {
                    if let Some((_, c1)) = collect_alkyl_subtree(self, rest_nbs[0].0, c_idx) {
                        acyl_cnt += c1;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if !valid_acyl {
                    continue;
                }
                let mut n_subs = Vec::new();
                let mut n_sub_atoms = 0usize;
                let mut ok = true;
                for &(nb, ord) in &self.adj[n_idx] {
                    if nb == c_idx {
                        continue;
                    }
                    if ord != 1 {
                        ok = false;
                        break;
                    }
                    if let Some((alk, cnt)) = collect_alkyl_subtree(self, nb, n_idx) {
                        n_subs.push(alk);
                        n_sub_atoms += cnt;
                    } else {
                        ok = false;
                        break;
                    }
                }
                if ok && acyl_cnt + 2 + n_sub_atoms == total {
                    let stem_amide = match acyl_cnt {
                        1 => "formamide".to_string(),
                        2 => "acetamide".to_string(),
                        n => format!("{}anamide", alkane_stem(n)),
                    };
                    n_subs.sort();
                    return Some(match n_subs.len() {
                        0 => stem_amide,
                        1 => format!("N-{}{stem_amide}", n_subs[0]),
                        2 if n_subs[0] == n_subs[1] => {
                            format!("N,N-di{}{stem_amide}", n_subs[0])
                        }
                        2 => format!("N-{}-N-{}{stem_amide}", n_subs[0], n_subs[1]),
                        _ => stem_amide,
                    });
                }
            }
        }

        // 3. Ethers (R1-O-R2) & Thioethers (R1-S-R2)
        for (mid, a) in self.atoms.iter().enumerate() {
            if !matches!(a.element.as_str(), "O" | "S") || self.adj[mid].len() != 2 {
                continue;
            }
            if !self.adj[mid].iter().all(|&(_, ord)| ord == 1) {
                continue;
            }
            let (nb0, nb1) = (self.adj[mid][0].0, self.adj[mid][1].0);
            let Some((r1, c1)) = collect_alkyl_subtree(self, nb0, mid) else {
                continue;
            };
            let Some((r2, c2)) = collect_alkyl_subtree(self, nb1, mid) else {
                continue;
            };
            if 1 + c1 + c2 == total {
                let kind = if a.element == "O" { "ether" } else { "sulfide" };
                if r1 == r2 {
                    return Some(format!("di{r1} {kind}"));
                }
                let mut pair = [r1, r2];
                pair.sort();
                return Some(format!("{} {} {kind}", pair[0], pair[1]));
            }
        }

        // 4. Secondary / tertiary amines: R1-NH-R2 or N(R1)(R2)R3
        for (mid, a) in self.atoms.iter().enumerate() {
            if a.element != "N" || !(2..=3).contains(&self.adj[mid].len()) {
                continue;
            }
            if !self.adj[mid].iter().all(|&(_, ord)| ord == 1) {
                continue;
            }
            let mut names = Vec::with_capacity(self.adj[mid].len());
            let mut covered = 1usize;
            let mut ok = true;
            for &(nb, _) in &self.adj[mid] {
                if let Some((alk, cnt)) = collect_alkyl_subtree(self, nb, mid) {
                    names.push(alk);
                    covered += cnt;
                } else {
                    ok = false;
                    break;
                }
            }
            if ok && covered == total {
                names.sort();
                return match names.as_slice() {
                    [a, b] if a == b => Some(format!("di{a}amine")),
                    [a, b] => Some(format!("{a}{b}amine")),
                    [a, b, c] if a == b && b == c => Some(format!("tri{a}amine")),
                    [a, b, c] if a == b => Some(format!("di{a}{c}amine")),
                    [a, b, c] if b == c => Some(format!("{a}di{b}amine")),
                    [a, b, c] => Some(format!("{a}{b}{c}amine")),
                    _ => None,
                };
            }
        }

        None
    }

    fn name_acyclic(&self) -> Option<String> {
        if let Some(hetero_name) = self.name_acyclic_hetero_linked() {
            return Some(hetero_name);
        }
        let carbons: Vec<usize> = (0..self.atoms.len())
            .filter(|&i| self.atoms[i].element == "C")
            .collect();
        if carbons.is_empty() {
            return Some(self.formula_and_mw().0);
        }

        // Find longest carbon chain (diameter of the carbon tree).
        let chain = longest_carbon_chain(&carbons, self);
        let chain_len = chain.len();
        let chain_set: HashSet<usize> = chain.iter().copied().collect();
        let features = collect_acyclic_features(self, &chain, &chain_set);

        // Orient chain numbering so principal group (or first unsaturation / prefix) gets lowest locant.
        let reverse = should_reverse_acyclic_chain(chain_len, &features);
        let map_pos = |p: usize| if reverse { chain_len - p } else { p + 1 };

        // Common trivial names for simple organic molecules.
        if features.prefixes.is_empty()
            && features.unsat_double.is_empty()
            && features.unsat_triple.is_empty()
        {
            if let Some((grp, p)) = features.suffix_group {
                if let Some(trivial) = trivial_acyclic_name(chain_len, grp, map_pos(p)) {
                    return Some(trivial.to_string());
                }
            }
        }

        let base = build_acyclic_base_name(chain_len, &features, map_pos);
        if features.prefixes.is_empty() {
            return Some(base);
        }
        let numbered_prefixes: Vec<(usize, String)> = features
            .prefixes
            .into_iter()
            .map(|(p, s)| (map_pos(p), s))
            .collect();
        Some(format_prefixed_name(
            &base,
            &numbered_prefixes,
            chain_len <= 2,
        ))
    }
}

fn single_atom_name(el: &str, charge: i32) -> String {
    if charge == 0 {
        match el {
            "C" => "methane",
            "O" => "water",
            "N" => "ammonia",
            "S" => "hydrogen sulfide",
            "Cl" => "hydrogen chloride",
            "Br" => "hydrogen bromide",
            "F" => "hydrogen fluoride",
            "I" => "hydrogen iodide",
            _ => el,
        }
        .to_string()
    } else {
        match (el, charge) {
            ("B", -1) => "borohydride".to_string(),
            ("O", 1) => "hydronium".to_string(),
            ("O", -1) => "hydroxide".to_string(),
            ("N", 1) => "ammonium".to_string(),
            _ => format!("{el}{:+}", charge),
        }
    }
}

fn alkane_stem(n: usize) -> &'static str {
    match n {
        1 => "meth",
        2 => "eth",
        3 => "prop",
        4 => "but",
        5 => "pent",
        6 => "hex",
        7 => "hept",
        8 => "oct",
        9 => "non",
        10 => "dec",
        11 => "undec",
        12 => "dodec",
        13 => "tridec",
        14 => "tetradec",
        15 => "pentadec",
        16 => "hexadec",
        17 => "heptadec",
        18 => "octadec",
        19 => "nonadec",
        20 => "icos",
        _ => "poly",
    }
}

fn mult_prefix(n: usize) -> &'static str {
    match n {
        1 => "",
        2 => "di",
        3 => "tri",
        4 => "tetra",
        5 => "penta",
        6 => "hexa",
        _ => "poly",
    }
}

fn identify_monocycle(
    ring_len: usize,
    is_arom: bool,
    hetero: &[(usize, &str)],
    ring: &[usize],
    g: &MolGraph,
) -> String {
    let h_els: Vec<&str> = hetero.iter().map(|&(_, e)| e).collect();
    if is_arom {
        match (ring_len, h_els.as_slice()) {
            (6, []) => return "benzene".to_string(),
            (6, ["N"]) => return "pyridine".to_string(),
            (6, ["N", "N"]) => {
                let d = (hetero[1].0 + 6 - hetero[0].0) % 6;
                return match d {
                    1 | 5 => "pyridazine",
                    2 | 4 => "pyrimidine",
                    _ => "pyrazine",
                }
                .to_string();
            }
            (5, ["N"]) => return "pyrrole".to_string(),
            (5, ["O"]) => return "furan".to_string(),
            (5, ["S"]) => return "thiophene".to_string(),
            (5, ["N", "N"]) => {
                let d = (hetero[1].0 + 5 - hetero[0].0) % 5;
                return if d == 1 || d == 4 {
                    "pyrazole"
                } else {
                    "imidazole"
                }
                .to_string();
            }
            (5, ["N", "O"]) | (5, ["O", "N"]) => return "oxazole".to_string(),
            (5, ["N", "S"]) | (5, ["S", "N"]) => return "thiazole".to_string(),
            _ => {}
        }
    }
    match (ring_len, h_els.as_slice()) {
        (5, ["O"]) => return "tetrahydrofuran".to_string(),
        (5, ["N"]) => return "pyrrolidine".to_string(),
        (6, ["N"]) => return "piperidine".to_string(),
        (6, ["O"]) => return "tetrahydropyran".to_string(),
        (6, ["N", "N"]) => return "piperazine".to_string(),
        (6, ["N", "O"]) | (6, ["O", "N"]) => return "morpholine".to_string(),
        _ => {}
    }
    let dbl_count = (0..ring_len)
        .filter(|&i| g.bond_order(ring[i], ring[(i + 1) % ring_len]) == 2)
        .count();
    let stem = alkane_stem(ring_len);
    if dbl_count == 1 {
        format!("cyclo{stem}ene")
    } else if dbl_count == 2 {
        format!("cyclo{stem}adiene")
    } else {
        format!("cyclo{stem}ane")
    }
}

fn collect_alkyl_subtree(g: &MolGraph, root: usize, parent: usize) -> Option<(String, usize)> {
    if g.atoms[root].element != "C" {
        return None;
    }
    let mut nodes = Vec::new();
    let mut stack = vec![(root, parent)];
    let mut seen = HashSet::new();
    seen.insert(parent);
    seen.insert(root);
    while let Some((u, p)) = stack.pop() {
        nodes.push(u);
        for &(nb, ord) in &g.adj[u] {
            if nb == p {
                continue;
            }
            if ord != 1 || g.atoms[nb].element != "C" || !seen.insert(nb) {
                return None;
            }
            stack.push((nb, u));
        }
    }
    let root_deg = g.adj[root].iter().filter(|&&(nb, _)| nb != parent).count();
    let name = match nodes.len() {
        1 => "methyl".to_string(),
        2 => "ethyl".to_string(),
        3 if root_deg == 2 => "isopropyl".to_string(),
        3 => "propyl".to_string(),
        4 if root_deg == 3 => "tert-butyl".to_string(),
        4 if root_deg == 2 => "sec-butyl".to_string(),
        4 => {
            let max_deg = nodes
                .iter()
                .map(|&u| g.adj[u].iter().filter(|&&(nb, _)| nb != parent).count())
                .max()
                .unwrap_or(1);
            if max_deg >= 3 {
                "isobutyl".to_string()
            } else {
                "butyl".to_string()
            }
        }
        n => format!("{}yl", alkane_stem(n)),
    };
    Some((name, nodes.len()))
}

fn name_substituted_benzene(ring_len: usize, subs: &[(usize, String)]) -> String {
    // Priority order for benzoate esters (`Ph-CO2Et` -> `ethyl benzoate`).
    const ESTERS: &[(&str, &str)] = &[
        ("ethoxycarbonyl", "ethyl"),
        ("methoxycarbonyl", "methyl"),
        ("tert-butoxycarbonyl", "tert-butyl"),
        ("isopropyloxycarbonyl", "isopropyl"),
        ("propyloxycarbonyl", "propyl"),
    ];
    for &(sub_key, alkyl) in ESTERS {
        if let Some(&(anchor_pos, _)) = subs.iter().find(|(_, s)| s == sub_key) {
            let mut remaining = Vec::new();
            let mut removed_one = false;
            for (pos, s) in subs {
                if !removed_one && *pos == anchor_pos && s == sub_key {
                    removed_one = true;
                    continue;
                }
                remaining.push((*pos, s.clone()));
            }
            if remaining.is_empty() {
                return format!("{alkyl} benzoate");
            }
            let numbered = best_ring_numbering(ring_len, &remaining, true, anchor_pos);
            let prefixed = format_prefixed_name("benzoate", &numbered, false);
            return format!("{alkyl} {prefixed}");
        }
    }

    // Priority order for parent benzene trivial name.
    const PARENTS: &[(&str, &str)] = &[
        ("carboxy", "benzoic acid"),
        ("cyano", "benzonitrile"),
        ("formyl", "benzaldehyde"),
        ("acetyl", "acetophenone"),
        ("hydroxy", "phenol"),
        ("amino", "aniline"),
        ("methoxy", "anisole"),
        ("vinyl", "styrene"),
        ("methyl", "toluene"),
    ];

    for &(sub_key, parent_name) in PARENTS {
        if let Some(&(anchor_pos, _)) = subs.iter().find(|(_, s)| s == sub_key) {
            let mut remaining = Vec::new();
            let mut removed_one = false;
            for (pos, s) in subs {
                if !removed_one && *pos == anchor_pos && s == sub_key {
                    removed_one = true;
                    continue;
                }
                remaining.push((*pos, s.clone()));
            }
            if remaining.is_empty() {
                return parent_name.to_string();
            }
            let numbered = best_ring_numbering(ring_len, &remaining, true, anchor_pos);
            return format_prefixed_name(parent_name, &numbered, false);
        }
    }

    let numbered = best_ring_numbering(ring_len, subs, false, 0);
    format_prefixed_name("benzene", &numbered, numbered.len() == 1)
}

fn best_ring_numbering(
    ring_len: usize,
    subs: &[(usize, String)],
    fixed_anchor: bool,
    anchor_pos: usize,
) -> Vec<(usize, String)> {
    let starts: Vec<usize> = if fixed_anchor {
        vec![anchor_pos]
    } else {
        subs.iter().map(|&(p, _)| p).collect()
    };
    let mut best_locs: Option<Vec<usize>> = None;
    let mut best_result: Vec<(usize, String)> = Vec::new();
    for start in starts {
        for &dir in &[1isize, -1isize] {
            let mut candidate: Vec<(usize, String)> = subs
                .iter()
                .map(|(p, s)| {
                    let delta = if dir == 1 {
                        (*p + ring_len - start) % ring_len
                    } else {
                        (start + ring_len - *p) % ring_len
                    };
                    (delta + 1, s.clone())
                })
                .collect();
            candidate.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
            let mut locs: Vec<usize> = candidate.iter().map(|&(l, _)| l).collect();
            locs.sort_unstable();
            if best_locs.as_ref().is_none_or(|b| locs < *b) {
                best_locs = Some(locs);
                best_result = candidate;
            }
        }
    }
    best_result
}

fn format_prefixed_name(base: &str, subs: &[(usize, String)], omit_single_locant: bool) -> String {
    let mut grouped: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (loc, name) in subs {
        grouped.entry(name.as_str()).or_default().push(*loc);
    }
    let mut parts = Vec::new();
    for (name, mut locs) in grouped {
        locs.sort_unstable();
        if omit_single_locant && locs.len() == 1 && subs.len() == 1 {
            parts.push(name.to_string());
        } else {
            let loc_str = locs
                .iter()
                .map(|l| l.to_string())
                .collect::<Vec<_>>()
                .join(",");
            parts.push(format!("{loc_str}-{}{name}", mult_prefix(locs.len())));
        }
    }
    format!("{}{base}", parts.join("-"))
}

fn longest_carbon_chain(carbons: &[usize], g: &MolGraph) -> Vec<usize> {
    let c_set: HashSet<usize> = carbons.iter().copied().collect();
    let bfs_farthest = |start: usize| -> (usize, Vec<usize>) {
        let mut q = VecDeque::new();
        let mut prev: HashMap<usize, usize> = HashMap::new();
        let mut visited = HashSet::new();
        visited.insert(start);
        q.push_back(start);
        let mut last = start;
        while let Some(u) = q.pop_front() {
            last = u;
            for &(nb, _) in &g.adj[u] {
                if c_set.contains(&nb) && !visited.contains(&nb) {
                    visited.insert(nb);
                    prev.insert(nb, u);
                    q.push_back(nb);
                }
            }
        }
        let mut path = vec![last];
        let mut cur = last;
        while let Some(&p) = prev.get(&cur) {
            path.push(p);
            cur = p;
        }
        path.reverse();
        (last, path)
    };
    let (end1, _) = bfs_farthest(carbons[0]);
    let (_, path) = bfs_farthest(end1);
    path
}
