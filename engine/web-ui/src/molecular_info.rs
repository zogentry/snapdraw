//! Native Rust overlays showing molecular formula/MW/exact mass (top-right)
//! and LCMS exact mass + protecting-group deprotection chips (bottom-left).

use crate::chem_naming::MoleculeAnalysis;
use crate::smarts::{element_atomic_num, SmartsQuery, TargetAtom, TargetGraph};
use snapdraw_core::abbreviations::expand_component_for_export;
use snapdraw_core::elements::implicit_hydrogens;
use snapdraw_core::model::{AtomId, AtomNode, BondEdge, SceneSnapshot};
use snapdraw_core::scene::compute_component_properties;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::OnceLock;
use wasm_bindgen::prelude::*;
use web_sys::{Document, Element, HtmlElement};

#[wasm_bindgen]
pub struct MolecularInfoPanel {
    panel: Element,
    formula: Element,
    mw: Element,
    exact: Element,
}

#[wasm_bindgen]
impl MolecularInfoPanel {
    #[wasm_bindgen(constructor)]
    pub fn new(mount: &Element, extra_class: &str) -> Result<MolecularInfoPanel, JsValue> {
        let doc = mount
            .owner_document()
            .ok_or_else(|| JsValue::from_str("Molecular info host has no document"))?;
        let panel = doc.create_element("div")?;
        panel.set_class_name(&format!(
            "absolute p-3 bg-surface/75 dark:bg-surface/75 backdrop-blur-sm rounded-[5px] shadow-lg text-sm text-muted border border-default/30 {extra_class}"
        ));
        panel.set_attribute(
            "style",
            "top: 10px; right: 48px; z-index: 30; font-family: 'SF Mono', Monaco, Consolas, monospace; display: none;",
        )?;
        panel.set_attribute("data-testid", "molecular-info-overlay")?;

        let stack = doc.create_element("div")?;
        stack.set_class_name("space-y-1");

        let formula = doc.create_element("div")?;
        formula.set_class_name("text-foreground font-medium");
        stack.append_child(&formula)?;

        let mw_row = doc.create_element("div")?;
        mw_row.set_text_content(Some("MW: "));
        let mw = doc.create_element("span")?;
        mw.set_class_name("text-foreground");
        mw_row.append_child(&mw)?;
        stack.append_child(&mw_row)?;

        let exact_row = doc.create_element("div")?;
        exact_row.set_text_content(Some("Exact: "));
        let exact = doc.create_element("span")?;
        exact.set_class_name("text-foreground");
        exact_row.append_child(&exact)?;
        stack.append_child(&exact_row)?;

        panel.append_child(&stack)?;
        mount.append_child(&panel)?;
        Ok(Self {
            panel,
            formula,
            mw,
            exact,
        })
    }

    pub fn update(&self, visible: bool, formula: &str, mw: f64, exact_mass: f64) {
        let display = if visible { "" } else { "display: none;" };
        let _ = self.panel.set_attribute(
            "style",
            &format!(
                "top: 10px; right: 48px; z-index: 30; font-family: 'SF Mono', Monaco, Consolas, monospace; {display}"
            ),
        );
        if visible {
            self.formula.set_text_content(Some(formula));
            let mw_text = if mw.is_finite() {
                format!("{mw:.2}")
            } else {
                String::new()
            };
            let exact_text = if exact_mass.is_finite() {
                format!("{exact_mass:.2}")
            } else {
                String::new()
            };
            self.mw.set_text_content(Some(&mw_text));
            self.exact.set_text_content(Some(&exact_text));
        }
    }
}

impl Drop for MolecularInfoPanel {
    fn drop(&mut self) {
        self.panel.remove();
    }
}

/// Monoisotopic protecting-group deprotection mass loss (Da).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProtectingGroupLoss {
    pub label: &'static str,
    pub loss: f64,
}

/// One row in the bottom-left LCMS exact mass / protecting-group deprotection readout.
#[derive(Debug, Clone, PartialEq)]
pub struct LcmsMassEntry {
    pub molecule_id: String,
    pub exact_mass: f64,
    pub label: Option<&'static str>,
}

const TBU_LOSS: f64 = 56.0626;
const BOC_FULL_LOSS: f64 = 100.0524;
const FMOC_LOSS: f64 = 222.0681;
const CBZ_LOSS: f64 = 134.0368;
const ALLOC_LOSS: f64 = 84.0211;
const TMS_LOSS: f64 = 72.0395;
const TES_LOSS: f64 = 114.0866;
const TBS_LOSS: f64 = 114.0866;
const TIPS_LOSS: f64 = 156.1335;
const THP_LOSS: f64 = 84.0575;
const MOM_LOSS: f64 = 44.0262;
const SEM_LOSS: f64 = 116.0658;
const PMB_LOSS: f64 = 120.0575;
const BN_LOSS: f64 = 90.0470;
const AC_LOSS: f64 = 42.0106;
const PIV_LOSS: f64 = 84.0575;

struct CompiledPgSmarts {
    boc: SmartsQuery,
    fmoc: SmartsQuery,
    cbz: SmartsQuery,
    alloc: SmartsQuery,
    tbu_ester: SmartsQuery,
    tms: SmartsQuery,
    tes: SmartsQuery,
    tbs: SmartsQuery,
    tips: SmartsQuery,
    thp: SmartsQuery,
    mom: SmartsQuery,
    sem_c1: SmartsQuery,
    sem_c2: SmartsQuery,
    pmb: SmartsQuery,
    bn: SmartsQuery,
    ac: SmartsQuery,
    piv: SmartsQuery,
}

fn pg_smarts() -> &'static CompiledPgSmarts {
    static CACHE: OnceLock<CompiledPgSmarts> = OnceLock::new();
    CACHE.get_or_init(|| {
        let parse = |pat: &str| SmartsQuery::parse(pat).expect("valid protecting-group SMARTS");
        CompiledPgSmarts {
            boc: parse("[#7]C(=O)O[C]([CH3])([CH3])[CH3]"),
            fmoc: parse("C(=O)O[CH2][CH]1c2ccccc2-c3ccccc13"),
            cbz: parse("[#7]C(=O)O[CH2]c1[cH1][cH1][cH1][cH1][cH1]1"),
            alloc: parse("[#7,#8]C(=O)O[CH2][CH]=[CH2]"),
            tbu_ester: parse("C(=O)O[C]([CH3])([CH3])[CH3]"),
            tms: parse("[#7,#8][Si]([CH3])([CH3])[CH3]"),
            tes: parse("[#7,#8][Si]([CH2][CH3])([CH2][CH3])[CH2][CH3]"),
            tbs: parse("[#7,#8][Si]([CH3])([CH3])[C]([CH3])([CH3])[CH3]"),
            tips: parse("[#7,#8][Si]([CH]([CH3])[CH3])([CH]([CH3])[CH3])[CH]([CH3])[CH3]"),
            thp: parse("[#8][CH]1[CH2][CH2][CH2][CH2]O1"),
            mom: parse("[#8][CH2]O[CH3]"),
            sem_c1: parse("[#8][CH2]O[CH2][Si]([CH3])([CH3])[CH3]"),
            sem_c2: parse("[#8][CH2]O[CH2][CH2][Si]([CH3])([CH3])[CH3]"),
            pmb: parse("[#7,#8][CH2]c1[cH1][cH1]c(O[CH3])[cH1][cH1]1"),
            bn: parse("[#7,#8,#16][CH2]c1[cH1][cH1][cH1][cH1][cH1]1"),
            ac: parse("[#7,#8,#16]C(=O)[CH3]"),
            piv: parse("[#7,#8]C(=O)[C]([CH3])([CH3])[CH3]"),
        }
    })
}

fn has_ascii_word(haystack_lower: &str, word: &str) -> bool {
    let bytes = haystack_lower.as_bytes();
    let wlen = word.len();
    for (idx, _) in haystack_lower.match_indices(word) {
        let left_ok = idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric();
        let right_idx = idx + wlen;
        let right_ok = right_idx >= bytes.len() || !bytes[right_idx].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
    }
    false
}

fn has_boc_name(name_lower: &str) -> bool {
    for (idx, _) in name_lower.match_indices("boc") {
        let after = &name_lower[idx + 3..];
        let alnum_tail: String = after
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if !alnum_tail.contains("ket") {
            return true;
        }
    }
    name_lower.contains("tert-butyloxycarbonyl")
        || name_lower.contains("tert-butoxycarbonyl")
        || name_lower.contains("t-butoxycarbonyl")
}

fn has_z_prefix(name_lower: &str) -> bool {
    let bytes = name_lower.as_bytes();
    for (idx, _) in name_lower.match_indices("z-") {
        if idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric() {
            return true;
        }
    }
    false
}

fn build_component_target_graph(atoms: &[&AtomNode], bonds: &[&BondEdge]) -> TargetGraph {
    let (exp_atoms, exp_bonds) = expand_component_for_export(atoms, bonds);
    let n = exp_atoms.len();
    let mut idx_by_id = HashMap::with_capacity(n);
    for (i, a) in exp_atoms.iter().enumerate() {
        idx_by_id.insert(a.id, i);
    }
    let mut adj_ord: Vec<Vec<(usize, u8)>> = vec![Vec::new(); n];
    let mut bond_sum = vec![0i32; n];
    for b in &exp_bonds {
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
    let imp_h: Vec<u32> = exp_atoms
        .iter()
        .zip(&bond_sum)
        .map(|(a, &bs)| implicit_hydrogens(&a.element, bs, a.charge))
        .collect();

    let mut rings: Vec<Vec<usize>> = Vec::new();
    let mut unique_rings: HashSet<Vec<usize>> = HashSet::new();
    for (u, u_nbs) in adj_ord.iter().enumerate() {
        for &(v, _) in u_nbs {
            if u >= v {
                continue;
            }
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
            if dist[v] != usize::MAX {
                let mut cycle = vec![v];
                let mut cur = v;
                while cur != u {
                    cur = prev[cur];
                    cycle.push(cur);
                }
                let mut key = cycle.clone();
                key.sort_unstable();
                if unique_rings.insert(key) {
                    rings.push(cycle);
                }
            }
        }
    }

    let mut aromatic = vec![false; n];
    let mut is_ring_arom = vec![false; rings.len()];
    let mut aromatic_rings: Vec<Vec<usize>> = Vec::new();
    loop {
        let mut progressed = false;
        for (r_idx, r) in rings.iter().enumerate() {
            if is_ring_arom[r_idx] || (r.len() != 5 && r.len() != 6) {
                continue;
            }
            let rset: HashSet<usize> = r.iter().copied().collect();
            let mut pi = 0u32;
            let mut valid = true;
            for &u in r {
                let el = exp_atoms[u].element.as_str();
                let has_ring_double = adj_ord[u]
                    .iter()
                    .any(|&(nb, ord)| ord == 2 && rset.contains(&nb));
                match el {
                    "C" if has_ring_double || aromatic[u] => pi += 1,
                    "N" if has_ring_double => pi += 1,
                    "N" if imp_h[u] >= 1 || adj_ord[u].len() == 3 => pi += 2,
                    "N" if aromatic[u] => pi += 1,
                    "O" | "S" if !has_ring_double => pi += 2,
                    _ => {
                        valid = false;
                        break;
                    }
                }
            }
            if valid && pi == 6 {
                is_ring_arom[r_idx] = true;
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

    let mut ring_counts = vec![0u8; n];
    for r in &rings {
        for &u in r {
            ring_counts[u] = ring_counts[u].saturating_add(1);
        }
    }
    let mut arom_bonds: HashSet<(usize, usize)> = HashSet::new();
    for r in &aromatic_rings {
        for (i, &u) in r.iter().enumerate() {
            let v = r[(i + 1) % r.len()];
            arom_bonds.insert((u.min(v), u.max(v)));
        }
    }

    let target_atoms = exp_atoms
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let explicit = u8::try_from(adj_ord[i].len()).unwrap_or(u8::MAX);
            let ih = u8::try_from(imp_h[i]).unwrap_or(u8::MAX);
            TargetAtom {
                atomic_num: element_atomic_num(&a.element).unwrap_or(6),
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

fn push_pg_unique(out: &mut Vec<ProtectingGroupLoss>, label: &'static str, loss: f64) {
    if !out.iter().any(|g| g.label == label) {
        out.push(ProtectingGroupLoss { label, loss });
    }
}

fn has_label_any(labels: &[&str], candidates: &[&str]) -> bool {
    labels.iter().any(|raw| candidates.contains(&raw.trim()))
}

/// Detect common organic protecting groups from molecule name, canonical SMILES,
/// explicit abbreviated atom labels, and expanded molecular graph SMARTS patterns.
#[must_use]
pub fn detect_protecting_groups_for_molecule(
    name: Option<&str>,
    smiles: Option<&str>,
    atom_labels: &[&str],
    atoms: &[&AtomNode],
    bonds: &[&BondEdge],
) -> Vec<ProtectingGroupLoss> {
    let mut groups = Vec::new();
    let name_lc = name.unwrap_or("").to_ascii_lowercase();
    let smiles_str = smiles.unwrap_or("");
    let target = if !atoms.is_empty() {
        Some(build_component_target_graph(atoms, bonds))
    } else {
        None
    };
    let q = pg_smarts();
    let has_smarts = |sq: &SmartsQuery| target.as_ref().is_some_and(|t| sq.find_first(t).is_some());

    // ===== CARBAMATES (N-protection) =====
    let is_boc = has_boc_name(&name_lc)
        || has_label_any(
            atom_labels,
            &["Boc", "NHBoc", "BocHN", "NBoc", "BocN", "NHCO2tBu"],
        )
        || smiles_str.contains("C(C)(C)OC(=O)N")
        || smiles_str.contains("C(C)(C)OC(=O)n")
        || smiles_str.contains("NC(=O)OC(C)(C)C")
        || smiles_str.contains("nC(=O)OC(C)(C)C")
        || has_smarts(&q.boc);
    if is_boc {
        push_pg_unique(&mut groups, "-tBu", TBU_LOSS);
        push_pg_unique(&mut groups, "-Boc", BOC_FULL_LOSS);
    }

    let is_fmoc = has_ascii_word(&name_lc, "fmoc")
        || name_lc.contains("fluorenylmethyloxycarbonyl")
        || has_label_any(atom_labels, &["Fmoc", "NHFmoc", "FmocHN", "NFmoc", "FmocN"])
        || has_smarts(&q.fmoc);
    if is_fmoc {
        push_pg_unique(&mut groups, "-Fmoc", FMOC_LOSS);
    }

    let is_cbz = has_ascii_word(&name_lc, "cbz")
        || has_z_prefix(&name_lc)
        || name_lc.contains("benzyloxycarbonyl")
        || name_lc.contains("carbobenzoxy")
        || has_label_any(atom_labels, &["Cbz", "NHCbz", "CbzHN", "NCbz", "CbzN"])
        || smiles_str.contains("NC(=O)OCc1ccccc1")
        || has_smarts(&q.cbz);
    if is_cbz {
        push_pg_unique(&mut groups, "-Bn", BN_LOSS);
        push_pg_unique(&mut groups, "-Cbz", CBZ_LOSS);
    }

    let is_alloc = has_ascii_word(&name_lc, "alloc")
        || name_lc.contains("allyloxycarbonyl")
        || has_label_any(atom_labels, &["Alloc", "NHAlloc", "AllocHN", "NAlloc"])
        || has_smarts(&q.alloc);
    if is_alloc {
        push_pg_unique(&mut groups, "-Alloc", ALLOC_LOSS);
    }

    // ===== tert-BUTYL ESTERS =====
    let is_tbu_ester = name_lc.contains("tert-butyl ester")
        || has_ascii_word(&name_lc, "co2tbu")
        || (has_ascii_word(&name_lc, "otbu") && name_lc.contains("ester"))
        || has_label_any(
            atom_labels,
            &["CO2tBu", "COOtBu", "CO2t-Bu", "COOt-Bu", "tBuO2C"],
        )
        || smiles_str.contains("C(=O)OC(C)(C)C")
        || has_smarts(&q.tbu_ester);
    if is_tbu_ester {
        push_pg_unique(&mut groups, "-tBu", TBU_LOSS);
    }

    // ===== SILYL GROUPS =====
    let is_tms = has_ascii_word(&name_lc, "tms")
        || has_ascii_word(&name_lc, "otms")
        || name_lc.contains("trimethylsilyl") && !name_lc.contains("trimethylsilylethoxymethyl")
        || has_label_any(
            atom_labels,
            &["TMS", "OTMS", "TMSO", "NHTMS", "NTMS", "Me3Si"],
        )
        || has_smarts(&q.tms);
    if is_tms {
        push_pg_unique(&mut groups, "-TMS", TMS_LOSS);
    }

    let is_tes = has_ascii_word(&name_lc, "tes")
        || has_ascii_word(&name_lc, "otes")
        || name_lc.contains("triethylsilyl")
        || has_label_any(atom_labels, &["TES", "OTES", "TESO", "NHTES"])
        || has_smarts(&q.tes);
    if is_tes {
        push_pg_unique(&mut groups, "-TES", TES_LOSS);
    }

    let is_tbs = has_ascii_word(&name_lc, "tbs")
        || has_ascii_word(&name_lc, "tbdms")
        || has_ascii_word(&name_lc, "otbs")
        || name_lc.contains("tert-butyldimethylsilyl")
        || has_label_any(
            atom_labels,
            &["TBS", "OTBS", "TBSO", "TBDMS", "OTBDMS", "TBDMSO"],
        )
        || has_smarts(&q.tbs);
    if is_tbs {
        push_pg_unique(&mut groups, "-TBS", TBS_LOSS);
    }

    let is_tips = has_ascii_word(&name_lc, "tips")
        || has_ascii_word(&name_lc, "otips")
        || name_lc.contains("triisopropylsilyl")
        || has_label_any(atom_labels, &["TIPS", "OTIPS", "TIPSO"])
        || has_smarts(&q.tips);
    if is_tips {
        push_pg_unique(&mut groups, "-TIPS", TIPS_LOSS);
    }

    // ===== ACETAL / ETHER GROUPS =====
    let is_thp = has_ascii_word(&name_lc, "thp")
        || has_ascii_word(&name_lc, "othp")
        || name_lc.contains("tetrahydropyranyl")
        || has_label_any(atom_labels, &["THP", "OTHP", "THPO"])
        || has_smarts(&q.thp);
    if is_thp {
        push_pg_unique(&mut groups, "-THP", THP_LOSS);
    }

    let is_mom = has_ascii_word(&name_lc, "mom")
        || has_ascii_word(&name_lc, "omom")
        || name_lc.contains("methoxymethyl")
        || has_label_any(atom_labels, &["MOM", "OMOM", "MOMO"])
        || has_smarts(&q.mom);
    if is_mom {
        push_pg_unique(&mut groups, "-MOM", MOM_LOSS);
    }

    let is_sem = has_ascii_word(&name_lc, "sem")
        || name_lc.contains("trimethylsilylethoxymethyl")
        || has_label_any(atom_labels, &["SEM", "OSEM", "SEMO"])
        || has_smarts(&q.sem_c1)
        || has_smarts(&q.sem_c2);
    if is_sem {
        push_pg_unique(&mut groups, "-SEM", SEM_LOSS);
    }

    let is_pmb = has_ascii_word(&name_lc, "pmb")
        || has_ascii_word(&name_lc, "opmb")
        || name_lc.contains("p-methoxybenzyl")
        || name_lc.contains("para-methoxybenzyl")
        || has_label_any(atom_labels, &["PMB", "OPMB", "PMBO", "NHPMB"])
        || has_smarts(&q.pmb);
    if is_pmb {
        push_pg_unique(&mut groups, "-PMB", PMB_LOSS);
    }

    let name_has_plain_benzyl = has_ascii_word(&name_lc, "bn")
        || has_ascii_word(&name_lc, "obn")
        || (has_ascii_word(&name_lc, "benzyl") && !name_lc.contains("methoxybenzyl"));
    let is_bn = name_has_plain_benzyl
        || has_label_any(
            atom_labels,
            &[
                "Bn", "OBn", "BnO", "NHBn", "BnHN", "SBn", "BnS", "CO2Bn", "COOBn", "BnO2C",
            ],
        )
        || has_smarts(&q.bn);
    if is_bn {
        push_pg_unique(&mut groups, "-Bn", BN_LOSS);
    }

    // ===== ACYL GROUPS =====
    let is_ac = has_ascii_word(&name_lc, "ac")
        || has_ascii_word(&name_lc, "oac")
        || has_ascii_word(&name_lc, "acetate")
        || name_lc.contains("acetyl")
        || has_label_any(
            atom_labels,
            &["Ac", "OAc", "AcO", "NHAc", "AcHN", "SAc", "AcS", "NHCOMe"],
        )
        || has_smarts(&q.ac);
    if is_ac {
        push_pg_unique(&mut groups, "-Ac", AC_LOSS);
    }

    let is_piv = has_ascii_word(&name_lc, "piv")
        || has_ascii_word(&name_lc, "opiv")
        || name_lc.contains("pivaloyl")
        || has_label_any(atom_labels, &["Piv", "OPiv", "PivO"])
        || has_smarts(&q.piv);
    if is_piv {
        push_pg_unique(&mut groups, "-Piv", PIV_LOSS);
    }

    groups
}

/// Compute ascending-sorted LCMS exact mass + protecting-group deprotection entries
/// for the active selection or hovered molecule.
#[must_use]
pub fn compute_lcms_mass_entries(
    scene: &SceneSnapshot,
    selected_atom_ids: &[AtomId],
    hovered_mol_id: Option<&str>,
    molecule_names: &BTreeMap<String, MoleculeAnalysis>,
    hidden_molecules: &HashSet<String>,
) -> Vec<LcmsMassEntry> {
    let mut total_per_mol: HashMap<&str, usize> = HashMap::new();
    for atom in &scene.atoms {
        if !hidden_molecules.contains(atom.molecule_id.as_str()) {
            *total_per_mol.entry(atom.molecule_id.as_str()).or_insert(0) += 1;
        }
    }

    let mut groups: BTreeMap<String, Vec<AtomId>> = BTreeMap::new();
    if let Some(mid) = hovered_mol_id {
        if !hidden_molecules.contains(mid) {
            let ids: Vec<AtomId> = scene
                .atoms
                .iter()
                .filter(|a| a.molecule_id.as_str() == mid)
                .map(|a| a.id)
                .collect();
            if !ids.is_empty() {
                groups.insert(mid.to_owned(), ids);
            }
        }
    } else if !selected_atom_ids.is_empty() {
        let sel_set: HashSet<AtomId> = selected_atom_ids.iter().copied().collect();
        for atom in &scene.atoms {
            if sel_set.contains(&atom.id) && !hidden_molecules.contains(atom.molecule_id.as_str()) {
                groups
                    .entry(atom.molecule_id.0.clone())
                    .or_default()
                    .push(atom.id);
            }
        }
    }

    if groups.is_empty() {
        return Vec::new();
    }

    let atom_by_id: HashMap<AtomId, &AtomNode> = scene.atoms.iter().map(|a| (a.id, a)).collect();
    let mut entries = Vec::new();

    for (mol_id, atom_ids) in groups {
        let props = compute_component_properties(scene, &atom_ids);
        if !props.exact_mass.is_finite() || props.exact_mass <= 0.0 {
            continue;
        }
        entries.push(LcmsMassEntry {
            molecule_id: mol_id.clone(),
            exact_mass: props.exact_mass,
            label: None,
        });

        let is_full_mol = total_per_mol
            .get(mol_id.as_str())
            .is_some_and(|&tot| tot == atom_ids.len());
        let cached = if is_full_mol {
            molecule_names.get(&mol_id)
        } else {
            None
        };
        let comp_atoms: Vec<&AtomNode> = atom_ids
            .iter()
            .filter_map(|id| atom_by_id.get(id).copied())
            .collect();
        let comp_set: HashSet<AtomId> = atom_ids.iter().copied().collect();
        let comp_bonds: Vec<&BondEdge> = scene
            .bonds
            .iter()
            .filter(|b| comp_set.contains(&b.a) && comp_set.contains(&b.b))
            .collect();
        let atom_labels: Vec<&str> = comp_atoms
            .iter()
            .filter_map(|a| a.label.as_deref())
            .collect();

        let pgs = detect_protecting_groups_for_molecule(
            cached.map(|c| c.name.as_str()),
            cached.map(|c| c.smiles.as_str()),
            &atom_labels,
            &comp_atoms,
            &comp_bonds,
        );
        for pg in pgs {
            let frag_mass = props.exact_mass - pg.loss;
            if frag_mass.is_finite() && frag_mass > 0.0 {
                entries.push(LcmsMassEntry {
                    molecule_id: mol_id.clone(),
                    exact_mass: frag_mass,
                    label: Some(pg.label),
                });
            }
        }
    }

    entries.sort_by(|a, b| a.exact_mass.total_cmp(&b.exact_mass));
    entries
}

/// Bottom-left LCMS exact mass & protecting-group deprotection readout overlay.
pub struct LcmsMassOverlay {
    doc: Document,
    panel: HtmlElement,
    rows_container: Element,
    last_entries: Vec<LcmsMassEntry>,
}

impl LcmsMassOverlay {
    pub fn new(mount: &Element) -> Result<Self, JsValue> {
        let doc = mount
            .owner_document()
            .ok_or_else(|| JsValue::from_str("LCMS mass host has no document"))?;
        let panel: HtmlElement = doc.create_element("div")?.dyn_into()?;
        panel.set_class_name(
            "absolute p-2.5 bg-surface/75 dark:bg-surface/75 backdrop-blur-sm rounded-[5px] shadow-lg text-sm text-muted border border-default/30 pointer-events-none flex-col items-start gap-0.5",
        );
        panel.set_attribute(
            "style",
            "bottom: 16px; left: 12px; z-index: 30; display: none; font-family: var(--font-family-mono, 'SF Mono', Monaco, Consolas, monospace);",
        )?;
        panel.set_attribute("data-testid", "lcms-mass-overlay")?;

        let header = doc.create_element("div")?;
        header.set_attribute("data-testid", "lcms-mass-header")?;
        header.set_class_name("text-foreground-muted");
        header.set_attribute(
            "style",
            "font-size: 13px; font-style: italic; text-decoration: underline; white-space: nowrap; margin-bottom: 2px;",
        )?;
        header.set_text_content(Some("Mass"));
        panel.append_child(&header)?;

        let rows_container = doc.create_element("div")?;
        rows_container.set_attribute(
            "style",
            "display: flex; flex-direction: column; align-items: flex-start; gap: 3px;",
        )?;
        panel.append_child(&rows_container)?;
        mount.append_child(&panel)?;

        Ok(Self {
            doc,
            panel,
            rows_container,
            last_entries: Vec::new(),
        })
    }

    pub fn update(&mut self, entries: &[LcmsMassEntry]) -> Result<(), JsValue> {
        if self.last_entries == entries {
            return Ok(());
        }
        self.last_entries = entries.to_vec();
        self.rows_container.set_inner_html("");
        if entries.is_empty() {
            let _ = self.panel.style().set_property("display", "none");
            return Ok(());
        }
        let _ = self.panel.style().set_property("display", "flex");
        for entry in entries {
            let row = self.doc.create_element("div")?;
            row.set_attribute("data-testid", "lcms-mass-row")?;
            row.set_class_name("text-foreground-muted");
            row.set_attribute(
                "style",
                "display: flex; align-items: center; gap: 6px; font-size: 13px; white-space: nowrap;",
            )?;

            let mass_span = self.doc.create_element("span")?;
            mass_span.set_attribute("data-testid", "lcms-mass-value")?;
            mass_span.set_class_name(if entry.label.is_none() {
                "text-foreground font-medium"
            } else {
                "text-foreground-muted"
            });
            mass_span.set_attribute(
                "style",
                "font-style: italic; font-family: var(--font-family-mono, 'SF Mono', Monaco, Consolas, monospace);",
            )?;
            mass_span.set_text_content(Some(&format!("{:.2}", entry.exact_mass)));
            row.append_child(&mass_span)?;

            if let Some(lbl) = entry.label {
                let chip = self.doc.create_element("span")?;
                chip.set_attribute("data-testid", "lcms-pg-chip")?;
                chip.set_attribute("data-pg-label", lbl)?;
                chip.set_attribute(
                    "style",
                    "display: inline-flex; align-items: center; padding: 0 5px; border-radius: 3px; font-size: 11px; font-style: normal; font-weight: 600; background-color: var(--accent-primary-soft); color: var(--accent-on-soft, var(--accent-primary)); border: 1px solid var(--border);",
                )?;
                chip.set_text_content(Some(lbl));
                row.append_child(&chip)?;
            }
            self.rows_container.append_child(&row)?;
        }
        Ok(())
    }
}

impl Drop for LcmsMassOverlay {
    fn drop(&mut self) {
        self.panel.remove();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use snapdraw_core::import::parse_smiles;

    #[test]
    fn detects_boc_tbu_fmoc_cbz_alloc_silyl_acetal_benzyl_and_acyl_protecting_groups() {
        // 1. N-Boc-glycine via SMILES import -> both -tBu (56.0626) and -Boc (100.0524)
        let boc_gly = parse_smiles("CC(C)(C)OC(=O)NCC(=O)O").unwrap();
        let all_ids: Vec<AtomId> = boc_gly.atoms.iter().map(|a| a.id).collect();
        let entries =
            compute_lcms_mass_entries(&boc_gly, &all_ids, None, &BTreeMap::new(), &HashSet::new());
        assert_eq!(entries.len(), 3, "entries: {entries:?}");
        // Sorted ascending: -Boc, -tBu, parent
        assert_eq!(entries[0].label, Some("-Boc"));
        assert_eq!(entries[1].label, Some("-tBu"));
        assert_eq!(entries[2].label, None);
        assert!((entries[2].exact_mass - 175.08446).abs() < 1e-3);
        assert!((entries[0].exact_mass - (entries[2].exact_mass - 100.0524)).abs() < 1e-3);
        assert!((entries[1].exact_mass - (entries[2].exact_mass - 56.0626)).abs() < 1e-3);

        // 2. N-Fmoc-methylamine via SMILES import -> -Fmoc (222.0681)
        let fmoc_me = parse_smiles("CNC(=O)OCC1c2ccccc2-c2ccccc12").unwrap();
        let fmoc_ids: Vec<AtomId> = fmoc_me.atoms.iter().map(|a| a.id).collect();
        let fmoc_entries =
            compute_lcms_mass_entries(&fmoc_me, &fmoc_ids, None, &BTreeMap::new(), &HashSet::new());
        assert!(
            fmoc_entries.iter().any(|e| e.label == Some("-Fmoc")),
            "expected -Fmoc in {fmoc_entries:?}"
        );

        // 3. N-Cbz-methylamine -> -Cbz + -Bn (deduped)
        let cbz_me = parse_smiles("CNC(=O)OCc1ccccc1").unwrap();
        let cbz_ids: Vec<AtomId> = cbz_me.atoms.iter().map(|a| a.id).collect();
        let cbz_entries =
            compute_lcms_mass_entries(&cbz_me, &cbz_ids, None, &BTreeMap::new(), &HashSet::new());
        let cbz_labels: Vec<Option<&str>> = cbz_entries.iter().map(|e| e.label).collect();
        assert_eq!(cbz_labels, vec![Some("-Cbz"), Some("-Bn"), None]);

        // 4. PMB ether does NOT false-trigger -Bn
        let pmb_me = parse_smiles("COCc1ccc(OC)cc1").unwrap();
        let pmb_ids: Vec<AtomId> = pmb_me.atoms.iter().map(|a| a.id).collect();
        let pmb_entries =
            compute_lcms_mass_entries(&pmb_me, &pmb_ids, None, &BTreeMap::new(), &HashSet::new());
        assert!(pmb_entries.iter().any(|e| e.label == Some("-PMB")));
        assert!(!pmb_entries.iter().any(|e| e.label == Some("-Bn")));

        // 5. Benzyl ether (OBn) -> -Bn
        let bn_me = parse_smiles("COCc1ccccc1").unwrap();
        let bn_ids: Vec<AtomId> = bn_me.atoms.iter().map(|a| a.id).collect();
        let bn_entries =
            compute_lcms_mass_entries(&bn_me, &bn_ids, None, &BTreeMap::new(), &HashSet::new());
        assert!(bn_entries.iter().any(|e| e.label == Some("-Bn")));

        // 6. Aspirin (OAc) -> -Ac
        let aspirin = parse_smiles("CC(=O)Oc1ccccc1C(=O)O").unwrap();
        let asp_ids: Vec<AtomId> = aspirin.atoms.iter().map(|a| a.id).collect();
        let asp_entries =
            compute_lcms_mass_entries(&aspirin, &asp_ids, None, &BTreeMap::new(), &HashSet::new());
        assert!(asp_entries.iter().any(|e| e.label == Some("-Ac")));
        assert!(!asp_entries.iter().any(|e| e.label == Some("-Piv")));

        // 7. Abbreviated atom label on drawn benzene (Ph-NHBoc, Ph-Fmoc, Ph-NHCbz, Ph-OTBS, etc.)
        for (lbl, expected_pg) in [
            ("NHBoc", "-Boc"),
            ("Fmoc", "-Fmoc"),
            ("NHCbz", "-Cbz"),
            ("OTBS", "-TBS"),
            ("OTMS", "-TMS"),
            ("OTES", "-TES"),
            ("OTIPS", "-TIPS"),
            ("OTHP", "-THP"),
            ("OMOM", "-MOM"),
            ("OSEM", "-SEM"),
            ("OPiv", "-Piv"),
            ("NHAlloc", "-Alloc"),
        ] {
            let mut scene = parse_smiles("c1ccccc1").unwrap();
            let anchor_id = scene.atoms[0].id;
            let mol_id = scene.atoms[0].molecule_id.clone();
            let mut a = AtomNode::carbon(AtomId(99), 100.0, 0.0, mol_id);
            a.element = snapdraw_core::derive_element_from_label(lbl).to_owned();
            a.label = Some(lbl.to_owned());
            scene.atoms.push(a);
            scene.bonds.push(BondEdge::new(
                snapdraw_core::model::BondId(99),
                anchor_id,
                AtomId(99),
                snapdraw_core::model::BondOrder::Single,
                snapdraw_core::model::BondStereo::None,
                None,
            ));
            let ids: Vec<AtomId> = scene.atoms.iter().map(|at| at.id).collect();
            let res =
                compute_lcms_mass_entries(&scene, &ids, None, &BTreeMap::new(), &HashSet::new());
            assert!(
                res.iter().any(|e| e.label == Some(expected_pg)),
                "expected {expected_pg} for label {lbl}, got {res:?}"
            );
            // Also verify SMARTS detects the expanded structure even without atom.label
            let comp_atoms: Vec<&AtomNode> = scene.atoms.iter().collect();
            let comp_bonds: Vec<&BondEdge> = scene.bonds.iter().collect();
            let (exp_atoms, exp_bonds) = expand_component_for_export(&comp_atoms, &comp_bonds);
            let exp_atom_refs: Vec<&AtomNode> = exp_atoms.iter().collect();
            let exp_bond_refs: Vec<&BondEdge> = exp_bonds.iter().collect();
            let smarts_only = detect_protecting_groups_for_molecule(
                None,
                None,
                &[],
                &exp_atom_refs,
                &exp_bond_refs,
            );
            assert!(
                smarts_only.iter().any(|g| g.label == expected_pg),
                "expected SMARTS {expected_pg} for expanded {lbl}, got {smarts_only:?}"
            );
        }

        // 8. Non-protecting word "bocket" does NOT trigger -Boc or -tBu
        let pgs_none =
            detect_protecting_groups_for_molecule(Some("bocketane"), None, &[], &[], &[]);
        assert!(
            pgs_none.is_empty(),
            "bocket must not match Boc: {pgs_none:?}"
        );

        // 9. Hidden molecules are excluded from LCMS readout
        let mut hidden = HashSet::new();
        hidden.insert(boc_gly.atoms[0].molecule_id.0.clone());
        let hidden_entries =
            compute_lcms_mass_entries(&boc_gly, &all_ids, None, &BTreeMap::new(), &hidden);
        assert!(hidden_entries.is_empty());
    }
}
