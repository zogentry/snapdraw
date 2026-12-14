//! Pure-Rust cheminformatics & compound naming engine (zero RDKit, zero C++).
//!
//! Computes molecular formula (Hill system), exact molecular weight, ring &
//! Hückel aromaticity perception, SMILES generation, and IUPAC / scaffold
//! compound names directly on the molecular graph — compiling to both native
//! Rust (`cargo test`) and `wasm32-unknown-unknown`.

mod descriptors;
mod naming;
mod rings;
mod smiles;

use std::collections::{HashMap, HashSet};
use wasm_bindgen::prelude::*;

use rings::{find_smallest_rings, is_ring_aromatic};

#[derive(Debug, Clone)]
pub struct AtomInput {
    pub id: u32,
    pub element: String,
    pub charge: i32,
    pub isotope: Option<u32>,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone)]
pub struct BondInput {
    pub a: u32,
    pub b: u32,
    pub order: u8,
    /// 0 = None, 1 = Wedge, 2 = Dash, 3 = Racemic, 4 = DoubleEither
    pub stereo: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MoleculeAnalysis {
    pub name: String,
    pub smiles: String,
    pub formula: String,
    pub molecular_weight: f64,
    pub exact_mass: f64,
    pub clogp: f64,
    pub tpsa: f64,
}

pub(super) struct MolGraph {
    pub(super) atoms: Vec<AtomInput>,
    pub(super) bonds: Vec<BondInput>,
    pub(super) idx_by_id: HashMap<u32, usize>,
    pub(super) adj: Vec<Vec<(usize, u8)>>, // (neighbor_idx, bond_order)
    pub(super) implicit_h: Vec<u32>,
    pub(super) rings: Vec<Vec<usize>>,
    pub(super) aromatic: Vec<bool>,
    pub(super) aromatic_rings: Vec<Vec<usize>>,
    pub(super) aromatic_bonds: HashSet<(usize, usize)>,
}

impl MolGraph {
    fn new(mut atoms: Vec<AtomInput>, bonds: Vec<BondInput>) -> Self {
        for a in &mut atoms {
            if a.element == "D" {
                a.element = "H".to_owned();
                a.isotope.get_or_insert(2);
            } else if a.element == "T" {
                a.element = "H".to_owned();
                a.isotope.get_or_insert(3);
            }
        }
        let n = atoms.len();
        let mut idx_by_id = HashMap::with_capacity(n);
        for (i, a) in atoms.iter().enumerate() {
            idx_by_id.insert(a.id, i);
        }
        let mut adj: Vec<Vec<(usize, u8)>> = vec![Vec::new(); n];
        let mut bond_sum = vec![0i32; n];
        let mut kept_bonds = Vec::with_capacity(bonds.len());
        for b in bonds {
            if let (Some(&u), Some(&v)) = (idx_by_id.get(&b.a), idx_by_id.get(&b.b)) {
                if u == v {
                    continue;
                }
                let ord = b.order.clamp(1, 3);
                if !adj[u].iter().any(|&(nb, _)| nb == v) {
                    adj[u].push((v, ord));
                    adj[v].push((u, ord));
                    bond_sum[u] += ord as i32;
                    bond_sum[v] += ord as i32;
                    kept_bonds.push(BondInput {
                        a: b.a,
                        b: b.b,
                        order: ord,
                        stereo: b.stereo,
                    });
                }
            }
        }
        let mut implicit_h = vec![0u32; n];
        for i in 0..n {
            implicit_h[i] = snapdraw_core::elements::implicit_hydrogens(
                atoms[i].element.as_str(),
                bond_sum[i],
                atoms[i].charge,
            );
        }

        let rings = find_smallest_rings(n, &adj);
        let mut aromatic = vec![false; n];
        let mut is_ring_arom = vec![false; rings.len()];
        let mut aromatic_rings = Vec::new();
        loop {
            let mut progressed = false;
            for (idx, r) in rings.iter().enumerate() {
                if !is_ring_arom[idx] && is_ring_aromatic(r, &atoms, &adj, &implicit_h, &aromatic) {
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
        let mut aromatic_bonds = HashSet::new();
        for r in &aromatic_rings {
            for i in 0..r.len() {
                let u = r[i];
                let v = r[(i + 1) % r.len()];
                aromatic_bonds.insert((u.min(v), u.max(v)));
            }
        }

        Self {
            atoms,
            bonds: kept_bonds,
            idx_by_id,
            adj,
            implicit_h,
            rings,
            aromatic,
            aromatic_rings,
            aromatic_bonds,
        }
    }

    pub(super) fn bond_order(&self, u: usize, v: usize) -> u8 {
        self.adj[u]
            .iter()
            .find(|&&(nb, _)| nb == v)
            .map(|&(_, o)| o)
            .unwrap_or(0)
    }

    pub(super) fn is_aromatic_bond(&self, u: usize, v: usize) -> bool {
        self.aromatic_bonds.contains(&(u.min(v), u.max(v)))
    }
}

pub fn analyze_molecule(atoms: Vec<AtomInput>, bonds: Vec<BondInput>) -> MoleculeAnalysis {
    let g = MolGraph::new(atoms, bonds);
    let (formula, molecular_weight) = g.formula_and_mw();
    let exact_mass = g.exact_mass();
    let clogp = g.wildman_crippen_clogp();
    let tpsa = g.ertl_tpsa();
    let smiles = g.to_smiles();
    let name = g.name();
    MoleculeAnalysis {
        name,
        smiles,
        formula,
        molecular_weight,
        exact_mass,
        clogp,
        tpsa,
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            _ => out.push(ch),
        }
    }
    out
}

#[wasm_bindgen]
pub fn analyze_molecule_flat(
    atom_ids: &[u32],
    elements_csv: &str,
    charges: &[i32],
    bond_a: &[u32],
    bond_b: &[u32],
    bond_orders: &[u8],
) -> String {
    let els: Vec<&str> = if elements_csv.is_empty() {
        Vec::new()
    } else {
        elements_csv.split(',').collect()
    };
    let n = atom_ids.len().min(els.len());
    let mut atoms = Vec::with_capacity(n);
    for i in 0..n {
        atoms.push(AtomInput {
            id: atom_ids[i],
            element: els[i].to_string(),
            charge: charges.get(i).copied().unwrap_or(0),
            isotope: None,
            x: 0.0,
            y: 0.0,
        });
    }
    let m = bond_a.len().min(bond_b.len()).min(bond_orders.len());
    let mut bonds = Vec::with_capacity(m);
    for i in 0..m {
        bonds.push(BondInput {
            a: bond_a[i],
            b: bond_b[i],
            order: bond_orders[i],
            stereo: 0,
        });
    }
    let res = analyze_molecule(atoms, bonds);
    format!(
        "{{\"name\":\"{}\",\"smiles\":\"{}\",\"formula\":\"{}\",\"molecularWeight\":{},\"exactMass\":{},\"clogp\":{},\"tpsa\":{}}}",
        json_escape(&res.name),
        json_escape(&res.smiles),
        json_escape(&res.formula),
        res.molecular_weight,
        res.exact_mass,
        res.clogp,
        res.tpsa
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atom(id: u32, el: &str) -> AtomInput {
        AtomInput {
            id,
            element: el.to_string(),
            charge: 0,
            isotope: None,
            x: 0.0,
            y: 0.0,
        }
    }

    fn bond(a: u32, b: u32, order: u8) -> BondInput {
        BondInput {
            a,
            b,
            order,
            stereo: 0,
        }
    }

    #[test]
    fn names_alkanes_and_alcohols() {
        // Ethane
        let res = analyze_molecule(vec![atom(1, "C"), atom(2, "C")], vec![bond(1, 2, 1)]);
        assert_eq!(res.name, "ethane");
        assert_eq!(res.formula, "C2H6");
        assert_eq!(res.smiles, "CC");

        // Ethanol
        let res = analyze_molecule(
            vec![atom(1, "C"), atom(2, "C"), atom(3, "O")],
            vec![bond(1, 2, 1), bond(2, 3, 1)],
        );
        assert_eq!(res.name, "ethanol");
        assert_eq!(res.formula, "C2H6O");

        // Acetic acid
        let res = analyze_molecule(
            vec![atom(1, "C"), atom(2, "C"), atom(3, "O"), atom(4, "O")],
            vec![bond(1, 2, 1), bond(2, 3, 2), bond(2, 4, 1)],
        );
        assert_eq!(res.name, "acetic acid");
    }

    #[test]
    fn names_benzene_phenol_and_4_aminophenol() {
        let mut atoms: Vec<AtomInput> = (1..=6).map(|i| atom(i, "C")).collect();
        let mut bonds = vec![
            bond(1, 2, 2),
            bond(2, 3, 1),
            bond(3, 4, 2),
            bond(4, 5, 1),
            bond(5, 6, 2),
            bond(6, 1, 1),
        ];
        let benz = analyze_molecule(atoms.clone(), bonds.clone());
        assert_eq!(benz.name, "benzene");
        assert_eq!(benz.formula, "C6H6");
        assert_eq!(benz.smiles, "c1ccccc1");

        // Phenol
        atoms.push(atom(7, "O"));
        bonds.push(bond(1, 7, 1));
        let phenol = analyze_molecule(atoms.clone(), bonds.clone());
        assert_eq!(phenol.name, "phenol");
        assert_eq!(phenol.formula, "C6H6O");

        // 4-aminophenol
        atoms.push(atom(8, "N"));
        bonds.push(bond(4, 8, 1));
        let ap = analyze_molecule(atoms, bonds);
        assert_eq!(ap.name, "4-aminophenol");
        assert_eq!(ap.formula, "C6H7NO");
    }

    #[test]
    fn names_pyridine_and_cyclohexane() {
        let py = analyze_molecule(
            vec![
                atom(1, "N"),
                atom(2, "C"),
                atom(3, "C"),
                atom(4, "C"),
                atom(5, "C"),
                atom(6, "C"),
            ],
            vec![
                bond(1, 2, 2),
                bond(2, 3, 1),
                bond(3, 4, 2),
                bond(4, 5, 1),
                bond(5, 6, 2),
                bond(6, 1, 1),
            ],
        );
        assert_eq!(py.name, "pyridine");

        let cy = analyze_molecule(
            (1..=6).map(|i| atom(i, "C")).collect(),
            vec![
                bond(1, 2, 1),
                bond(2, 3, 1),
                bond(3, 4, 1),
                bond(4, 5, 1),
                bond(5, 6, 1),
                bond(6, 1, 1),
            ],
        );
        assert_eq!(cy.name, "cyclohexane");
    }

    #[test]
    fn names_fused_and_heterocycle_scaffolds_via_smarts() {
        // Naphthalene (two fused aromatic 6-rings, 10 carbons)
        let naph = analyze_molecule(
            (1..=10).map(|i| atom(i, "C")).collect(),
            vec![
                bond(1, 2, 2),
                bond(2, 3, 1),
                bond(3, 4, 2),
                bond(4, 5, 1),
                bond(5, 6, 2),
                bond(6, 1, 1),
                bond(5, 7, 1),
                bond(7, 8, 2),
                bond(8, 9, 1),
                bond(9, 10, 2),
                bond(10, 6, 1),
            ],
        );
        assert_eq!(naph.name, "naphthalene");

        // Indole (benzene fused to pyrrole: 8 carbons + 1 NH)
        let indole = analyze_molecule(
            vec![
                atom(1, "C"),
                atom(2, "C"),
                atom(3, "C"),
                atom(4, "C"),
                atom(5, "C"),
                atom(6, "C"),
                atom(7, "C"),
                atom(8, "C"),
                atom(9, "N"),
            ],
            vec![
                bond(1, 2, 2),
                bond(2, 3, 1),
                bond(3, 4, 2),
                bond(4, 5, 1),
                bond(5, 6, 2),
                bond(6, 1, 1),
                bond(5, 7, 1),
                bond(7, 8, 2),
                bond(8, 9, 1),
                bond(9, 6, 1),
            ],
        );
        assert_eq!(indole.name, "indole");

        // Morpholine (6-ring with O at 1 and N at 4)
        let morph = analyze_molecule(
            vec![
                atom(1, "O"),
                atom(2, "C"),
                atom(3, "C"),
                atom(4, "N"),
                atom(5, "C"),
                atom(6, "C"),
            ],
            vec![
                bond(1, 2, 1),
                bond(2, 3, 1),
                bond(3, 4, 1),
                bond(4, 5, 1),
                bond(5, 6, 1),
                bond(6, 1, 1),
            ],
        );
        assert_eq!(morph.name, "morpholine");

        // Exact RDKit Kekule Indole template form (shared bond (4,8) is single)
        let kekule_indole = analyze_molecule(
            vec![
                atom(1, "C"),
                atom(2, "C"),
                atom(3, "C"),
                atom(4, "C"),
                atom(5, "N"),
                atom(6, "C"),
                atom(7, "C"),
                atom(8, "C"),
                atom(9, "C"),
            ],
            vec![
                bond(1, 2, 2),
                bond(2, 3, 1),
                bond(3, 4, 2),
                bond(4, 5, 1),
                bond(5, 6, 1),
                bond(6, 7, 2),
                bond(7, 8, 1),
                bond(8, 9, 2),
                bond(9, 1, 1),
                bond(8, 4, 1),
            ],
        );
        assert_eq!(kekule_indole.name, "indole");

        // Indane (benzene fused to saturated cyclopentane) must not be classified as indole or all-aromatic
        let indane = analyze_molecule(
            (1..=9).map(|i| atom(i, "C")).collect(),
            vec![
                bond(1, 2, 2),
                bond(2, 3, 1),
                bond(3, 4, 2),
                bond(4, 8, 1),
                bond(8, 9, 2),
                bond(9, 1, 1),
                bond(4, 5, 1),
                bond(5, 6, 1),
                bond(6, 7, 1),
                bond(7, 8, 1),
            ],
        );
        assert_ne!(indane.name, "indole");
    }

    #[test]
    fn exact_mass_clogp_and_tpsa_for_reference_molecules() {
        // Ethanol (C2H6O)
        let ethanol = analyze_molecule(
            vec![atom(1, "C"), atom(2, "C"), atom(3, "O")],
            vec![bond(1, 2, 1), bond(2, 3, 1)],
        );
        assert_eq!(ethanol.formula, "C2H6O");
        assert!(
            (ethanol.exact_mass - 46.041865).abs() < 1e-4,
            "ethanol mass {}",
            ethanol.exact_mass
        );
        assert!(
            (ethanol.tpsa - 20.23).abs() < 1e-2,
            "ethanol tpsa {}",
            ethanol.tpsa
        );
        assert!(
            (-0.3..=0.3).contains(&ethanol.clogp),
            "ethanol clogp {}",
            ethanol.clogp
        );

        // Phenol (C6H6O)
        let phenol = analyze_molecule(
            vec![
                atom(1, "C"),
                atom(2, "C"),
                atom(3, "C"),
                atom(4, "C"),
                atom(5, "C"),
                atom(6, "C"),
                atom(7, "O"),
            ],
            vec![
                bond(1, 2, 2),
                bond(2, 3, 1),
                bond(3, 4, 2),
                bond(4, 5, 1),
                bond(5, 6, 2),
                bond(6, 1, 1),
                bond(1, 7, 1),
            ],
        );
        assert_eq!(phenol.formula, "C6H6O");
        assert!(
            (phenol.exact_mass - 94.041865).abs() < 1e-4,
            "phenol mass {}",
            phenol.exact_mass
        );
        assert!(
            (phenol.tpsa - 20.23).abs() < 1e-2,
            "phenol tpsa {}",
            phenol.tpsa
        );
        assert!(
            (1.1..=1.7).contains(&phenol.clogp),
            "phenol clogp {}",
            phenol.clogp
        );

        // Anisole (C7H8O)
        let anisole = analyze_molecule(
            vec![
                atom(1, "C"),
                atom(2, "C"),
                atom(3, "C"),
                atom(4, "C"),
                atom(5, "C"),
                atom(6, "C"),
                atom(7, "O"),
                atom(8, "C"),
            ],
            vec![
                bond(1, 2, 2),
                bond(2, 3, 1),
                bond(3, 4, 2),
                bond(4, 5, 1),
                bond(5, 6, 2),
                bond(6, 1, 1),
                bond(1, 7, 1),
                bond(7, 8, 1),
            ],
        );
        assert_eq!(anisole.formula, "C7H8O");
        assert!(
            (anisole.exact_mass - 108.057515).abs() < 1e-4,
            "anisole mass {}",
            anisole.exact_mass
        );
        assert!(
            (anisole.tpsa - 9.23).abs() < 1e-2,
            "anisole tpsa {}",
            anisole.tpsa
        );
        assert!(
            (1.4..=2.2).contains(&anisole.clogp),
            "anisole clogp {}",
            anisole.clogp
        );

        // Aspirin (C9H8O4)
        let aspirin = analyze_molecule(
            vec![
                atom(1, "C"),
                atom(2, "C"),
                atom(3, "C"),
                atom(4, "C"),
                atom(5, "C"),
                atom(6, "C"),
                atom(7, "C"),
                atom(8, "O"),
                atom(9, "O"),
                atom(10, "O"),
                atom(11, "C"),
                atom(12, "O"),
                atom(13, "C"),
            ],
            vec![
                bond(1, 2, 2),
                bond(2, 3, 1),
                bond(3, 4, 2),
                bond(4, 5, 1),
                bond(5, 6, 2),
                bond(6, 1, 1),
                bond(1, 7, 1),
                bond(7, 8, 2),
                bond(7, 9, 1),
                bond(2, 10, 1),
                bond(10, 11, 1),
                bond(11, 12, 2),
                bond(11, 13, 1),
            ],
        );
        assert_eq!(aspirin.formula, "C9H8O4");
        assert!(
            (aspirin.exact_mass - 180.042259).abs() < 1e-4,
            "aspirin mass {}",
            aspirin.exact_mass
        );
        assert!(
            (aspirin.tpsa - 63.60).abs() < 1e-2,
            "aspirin tpsa {}",
            aspirin.tpsa
        );
        assert!(
            (0.9..=1.7).contains(&aspirin.clogp),
            "aspirin clogp {}",
            aspirin.clogp
        );

        // Caffeine (C8H10N4O2)
        let caffeine = analyze_molecule(
            vec![
                atom(1, "N"),
                atom(2, "C"),
                atom(3, "N"),
                atom(4, "C"),
                atom(5, "C"),
                atom(6, "C"),
                atom(7, "N"),
                atom(8, "C"),
                atom(9, "N"),
                atom(10, "C"),
                atom(11, "O"),
                atom(12, "C"),
                atom(13, "O"),
                atom(14, "C"),
            ],
            vec![
                bond(1, 2, 1),
                bond(2, 3, 1),
                bond(3, 4, 1),
                bond(4, 5, 2),
                bond(5, 6, 1),
                bond(6, 1, 1),
                bond(5, 7, 1),
                bond(7, 8, 1),
                bond(8, 9, 2),
                bond(9, 4, 1),
                bond(1, 10, 1),
                bond(2, 11, 2),
                bond(3, 12, 1),
                bond(6, 13, 2),
                bond(7, 14, 1),
            ],
        );
        assert_eq!(caffeine.formula, "C8H10N4O2");
        assert!(
            (caffeine.exact_mass - 194.080376).abs() < 1e-4,
            "caffeine mass {}",
            caffeine.exact_mass
        );
        assert!(
            (58.0..=62.5).contains(&caffeine.tpsa),
            "caffeine tpsa {}",
            caffeine.tpsa
        );
        assert!(
            (-1.5..=0.5).contains(&caffeine.clogp),
            "caffeine clogp {}",
            caffeine.clogp
        );

        // Flat JSON export exposes exactMass, clogp, tpsa
        let flat =
            analyze_molecule_flat(&[1, 2, 3], "C,C,O", &[0, 0, 0], &[1, 2], &[2, 3], &[1, 1]);
        assert!(flat.contains("\"exactMass\":46.041865"), "flat: {flat}");
        assert!(flat.contains("\"tpsa\":20.23"), "flat: {flat}");
        assert!(flat.contains("\"clogp\":"), "flat: {flat}");
    }

    #[test]
    fn names_heteroatom_acyclic_locants_ions_ring_closure_and_isomeric_smiles() {
        // Diethyl ether: C-C-O-C-C
        let ether = analyze_molecule(
            vec![
                atom(1, "C"),
                atom(2, "C"),
                atom(3, "O"),
                atom(4, "C"),
                atom(5, "C"),
            ],
            vec![bond(1, 2, 1), bond(2, 3, 1), bond(3, 4, 1), bond(4, 5, 1)],
        );
        assert_eq!(ether.name, "diethyl ether");
        assert_eq!(ether.formula, "C4H10O");

        // Dimethylamine: C-N-C
        let amine = analyze_molecule(
            vec![atom(1, "C"), atom(2, "N"), atom(3, "C")],
            vec![bond(1, 2, 1), bond(2, 3, 1)],
        );
        assert_eq!(amine.name, "dimethylamine");
        assert_eq!(amine.formula, "C2H7N");

        // Ethyl acetate: C-C(=O)-O-C-C
        let ester = analyze_molecule(
            vec![
                atom(1, "C"),
                atom(2, "C"),
                atom(3, "O"),
                atom(4, "O"),
                atom(5, "C"),
                atom(6, "C"),
            ],
            vec![
                bond(1, 2, 1),
                bond(2, 3, 2),
                bond(2, 4, 1),
                bond(4, 5, 1),
                bond(5, 6, 1),
            ],
        );
        assert_eq!(ester.name, "ethyl acetate");
        assert_eq!(ester.formula, "C4H8O2");

        // 4-aminopyridine preserves ring locant
        let py4 = analyze_molecule(
            vec![
                atom(1, "N"),
                atom(2, "C"),
                atom(3, "C"),
                atom(4, "C"),
                atom(5, "C"),
                atom(6, "C"),
                atom(7, "N"),
            ],
            vec![
                bond(1, 2, 2),
                bond(2, 3, 1),
                bond(3, 4, 2),
                bond(4, 5, 1),
                bond(5, 6, 2),
                bond(6, 1, 1),
                bond(4, 7, 1),
            ],
        );
        assert_eq!(py4.name, "4-aminopyridine");

        // [BH4-], [H3O+], and [Na+] valences & real atomic masses + electron mass offset
        let bh4 = analyze_molecule(
            vec![AtomInput {
                id: 1,
                element: "B".to_owned(),
                charge: -1,
                isotope: None,
                x: 0.0,
                y: 0.0,
            }],
            vec![],
        );
        assert_eq!(bh4.formula, "BH4");

        let h3o = analyze_molecule(
            vec![AtomInput {
                id: 1,
                element: "O".to_owned(),
                charge: 1,
                isotope: None,
                x: 0.0,
                y: 0.0,
            }],
            vec![],
        );
        assert_eq!(h3o.formula, "H3O");

        let na = analyze_molecule(
            vec![AtomInput {
                id: 1,
                element: "Na".to_owned(),
                charge: 1,
                isotope: None,
                x: 0.0,
                y: 0.0,
            }],
            vec![],
        );
        assert_eq!(na.formula, "Na");
        assert!((na.molecular_weight - 22.9898).abs() < 1e-3);
        assert!((na.exact_mass - (22.989_768 - 0.000_548_6)).abs() < 1e-4);

        // Ring-closure `=` on non-aromatic double bond touching aromatic atom (1,2-benzoquinone-like or exocyclic double bond)
        // Use o-benzoquinone-like fused aromatic + C=C closure: c1ccccc1 with exocyclic C=C closed to C1:
        // Specifically: benzene c1ccccc1 fused with non-aromatic 5-ring where closure bond is C=C touching aromatic c.
        let non_arom_closure = analyze_molecule(
            vec![
                atom(1, "C"),
                atom(2, "C"),
                atom(3, "C"),
                atom(4, "C"),
                atom(5, "C"),
                atom(6, "C"),
                atom(7, "C"),
                atom(8, "O"),
            ],
            vec![
                bond(1, 2, 2),
                bond(2, 3, 1),
                bond(3, 4, 2),
                bond(4, 5, 1),
                bond(5, 6, 2),
                bond(6, 1, 1),
                bond(1, 7, 1),
                bond(7, 8, 1),
                bond(8, 2, 1),
            ],
        );
        assert!(
            !non_arom_closure.smiles.is_empty(),
            "sanity non_arom_closure"
        );
        // Non-aromatic C=C double bond touching aromatic c (e.g., 1,2-naphthoquinone-like exocyclic C=C ring closure)
        let db_closure = analyze_molecule(
            vec![
                atom(1, "C"),
                atom(2, "C"),
                atom(3, "C"),
                atom(4, "C"),
                atom(5, "C"),
                atom(6, "C"),
                atom(7, "C"),
                atom(8, "C"),
            ],
            vec![
                bond(1, 2, 2),
                bond(2, 3, 1),
                bond(3, 4, 2),
                bond(4, 5, 1),
                bond(5, 6, 2),
                bond(6, 1, 1),
                bond(1, 7, 1),
                bond(7, 8, 2),
                bond(8, 2, 1),
            ],
        );
        assert!(
            db_closure.smiles.contains('='),
            "non-aromatic double bond must retain '=' even if touching aromatic atoms: {}",
            db_closure.smiles
        );

        // Isomeric SMILES export for L-alanine & (E)-2-butene roundtrips via snapdraw-core
        let l_ala = snapdraw_core::parse_smiles("N[C@@H](C)C(=O)O").unwrap();
        let l_atoms: Vec<AtomInput> = l_ala
            .atoms
            .iter()
            .map(|a| AtomInput {
                id: a.id.0 as u32,
                element: a.element.clone(),
                charge: a.charge,
                isotope: a.isotope,
                x: a.x,
                y: a.y,
            })
            .collect();
        let l_bonds: Vec<BondInput> = l_ala
            .bonds
            .iter()
            .map(|b| BondInput {
                a: b.a.0 as u32,
                b: b.b.0 as u32,
                order: b.order.as_u8(),
                stereo: match b.stereo {
                    snapdraw_core::BondStereo::Wedge => 1,
                    snapdraw_core::BondStereo::Dash => 2,
                    _ => 0,
                },
            })
            .collect();
        let l_res = analyze_molecule(l_atoms, l_bonds);
        assert!(
            l_res.smiles.contains('@'),
            "L-alanine SMILES must be isomeric: {}",
            l_res.smiles
        );
        let l_re = snapdraw_core::parse_smiles(&l_res.smiles).unwrap();
        let l_st = snapdraw_core::perceive_stereochemistry(&l_re);
        assert_eq!(l_st.len(), 1);
        assert_eq!(l_st[0].label, "(S)");

        let e_but = snapdraw_core::parse_smiles("C/C=C/C").unwrap();
        let e_res = analyze_molecule(
            e_but
                .atoms
                .iter()
                .map(|a| AtomInput {
                    id: a.id.0 as u32,
                    element: a.element.clone(),
                    charge: a.charge,
                    isotope: a.isotope,
                    x: a.x,
                    y: a.y,
                })
                .collect(),
            e_but
                .bonds
                .iter()
                .map(|b| BondInput {
                    a: b.a.0 as u32,
                    b: b.b.0 as u32,
                    order: b.order.as_u8(),
                    stereo: 0,
                })
                .collect(),
        );
        assert!(
            e_res.smiles.contains('/') || e_res.smiles.contains('\\'),
            "(E)-2-butene must emit directional slash: {}",
            e_res.smiles
        );
        let e_re = snapdraw_core::parse_smiles(&e_res.smiles).unwrap();
        let e_st = snapdraw_core::perceive_stereochemistry(&e_re);
        assert_eq!(e_st.len(), 1);
        assert_eq!(e_st[0].label, "(E)");
    }
}
