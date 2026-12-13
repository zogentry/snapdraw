//! Functional group abbreviations (`abbreviations.json`), label autocomplete
//! suggestions, element derivation, and condensed-label graph expansion.

use crate::elements::{
    effective_max_valence, element_by_symbol, implicit_hydrogens, is_element_symbol, ELEMENTS,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// A chemical functional group abbreviation entry matching `abbreviations.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Abbreviation {
    pub symbol: &'static str,
    pub names: &'static [&'static str],
    pub smiles: &'static str,
    pub attachment_element: &'static str,
}

/// All 81 chemical abbreviations matching `src/lib/snapdraw-core/lib/abbreviations.json`.
pub static ABBREVIATIONS: [Abbreviation; 81] = [
    Abbreviation {
        symbol: "Me",
        names: &["Methyl"],
        smiles: "C",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Et",
        names: &["Ethyl"],
        smiles: "CC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Pr",
        names: &["Propyl"],
        smiles: "CCC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "nPr",
        names: &["n-Propyl"],
        smiles: "CCC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "i-Pr",
        names: &["iso-Propyl"],
        smiles: "C(C)C",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "iPr",
        names: &["iso-Propyl"],
        smiles: "C(C)C",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Bu",
        names: &["Butyl"],
        smiles: "CCCC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "nBu",
        names: &["n-Butyl"],
        smiles: "CCCC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "i-Bu",
        names: &["iso-Butyl"],
        smiles: "CC(C)C",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "iBu",
        names: &["iso-Butyl"],
        smiles: "CC(C)C",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "s-Bu",
        names: &["sec-Butyl"],
        smiles: "C(C)CC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "sBu",
        names: &["sec-Butyl"],
        smiles: "C(C)CC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "t-Bu",
        names: &["tert-Butyl"],
        smiles: "C(C)(C)C",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "tBu",
        names: &["tert-Butyl"],
        smiles: "C(C)(C)C",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Am",
        names: &["Amyl"],
        smiles: "CCCCC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "nPent",
        names: &["n-Pentyl"],
        smiles: "CCCCC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "i-Am",
        names: &["iso-Amyl"],
        smiles: "CCC(C)C",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "iPent",
        names: &["iso-Pentyl"],
        smiles: "CCC(C)C",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Hex",
        names: &["Hexyl"],
        smiles: "CCCCCC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "nHex",
        names: &["n-Hexyl"],
        smiles: "CCCCCC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "nHept",
        names: &["n-Heptyl"],
        smiles: "CCCCCCC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "nOct",
        names: &["n-Octyl"],
        smiles: "CCCCCCCC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "nNon",
        names: &["n-Nonyl"],
        smiles: "CCCCCCCCC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "nDec",
        names: &["n-Decyl"],
        smiles: "CCCCCCCCCC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "All",
        names: &["Allyl"],
        smiles: "CC=C",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Vinyl",
        names: &["Vinyl"],
        smiles: "C=C",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "cPr",
        names: &["Cyclopropyl"],
        smiles: "C1CC1",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "cBu",
        names: &["Cyclobutyl"],
        smiles: "C1CCC1",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "cPent",
        names: &["Cyclopentyl"],
        smiles: "C1CCCC1",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "cHex",
        names: &["Cyclohexyl"],
        smiles: "C1CCCCC1",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Cy",
        names: &["Cyclohexyl"],
        smiles: "C1CCCCC1",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Ph",
        names: &["Phenyl"],
        smiles: "c1ccccc1",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Tol",
        names: &["Tolyl"],
        smiles: "c1ccc(C)cc1",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Bn",
        names: &["Benzyl"],
        smiles: "Cc1ccccc1",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Ac",
        names: &["Acetyl"],
        smiles: "C(=O)C",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Bz",
        names: &["Benzoyl"],
        smiles: "C(=O)c1ccccc1",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "CHO",
        names: &["Formyl"],
        smiles: "C=O",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "CO2H",
        names: &["Carboxylic acid"],
        smiles: "C(=O)O",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "COOH",
        names: &["Carboxylic acid"],
        smiles: "C(=O)O",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "CO2Me",
        names: &["Methyl ester"],
        smiles: "C(=O)OC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "CO2Et",
        names: &["Ethyl ester"],
        smiles: "C(=O)OCC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "CONH2",
        names: &["Amide"],
        smiles: "C(=O)N",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "CONHMe",
        names: &["N-Methylamide"],
        smiles: "C(=O)NC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "CONMe2",
        names: &["N,N-Dimethylamide"],
        smiles: "C(=O)N(C)C",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "CF3",
        names: &["Trifluoromethyl"],
        smiles: "C(F)(F)F",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "CCl3",
        names: &["Trichloromethyl"],
        smiles: "C(Cl)(Cl)Cl",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "CHF2",
        names: &["Difluoromethyl"],
        smiles: "C(F)F",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "OCF3",
        names: &["Trifluoromethoxy"],
        smiles: "OC(F)(F)F",
        attachment_element: "O",
    },
    Abbreviation {
        symbol: "SCF3",
        names: &["Trifluoromethylthio"],
        smiles: "SC(F)(F)F",
        attachment_element: "S",
    },
    Abbreviation {
        symbol: "NO2",
        names: &["Nitro"],
        smiles: "[N+](=O)[O-]",
        attachment_element: "N",
    },
    Abbreviation {
        symbol: "CN",
        names: &["Cyano"],
        smiles: "C#N",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "NCO",
        names: &["Isocyanato"],
        smiles: "N=C=O",
        attachment_element: "N",
    },
    Abbreviation {
        symbol: "NCS",
        names: &["Isothiocyanato"],
        smiles: "N=C=S",
        attachment_element: "N",
    },
    Abbreviation {
        symbol: "N3",
        names: &["Azido"],
        smiles: "N=[N+]=[N-]",
        attachment_element: "N",
    },
    Abbreviation {
        symbol: "Ms",
        names: &["Mesyl", "Methanesulfonyl"],
        smiles: "S(=O)(=O)C",
        attachment_element: "S",
    },
    Abbreviation {
        symbol: "Ts",
        names: &["Tosyl", "p-Toluenesulfonyl"],
        smiles: "S(=O)(=O)c1ccc(C)cc1",
        attachment_element: "S",
    },
    Abbreviation {
        symbol: "Tf",
        names: &["Triflyl", "Trifluoromethanesulfonyl"],
        smiles: "S(=O)(=O)C(F)(F)F",
        attachment_element: "S",
    },
    Abbreviation {
        symbol: "Ns",
        names: &["Nosyl", "4-Nitrobenzenesulfonyl"],
        smiles: "S(=O)(=O)c1ccc([N+](=O)[O-])cc1",
        attachment_element: "S",
    },
    Abbreviation {
        symbol: "SO2Me",
        names: &["Methylsulfonyl"],
        smiles: "S(=O)(=O)C",
        attachment_element: "S",
    },
    Abbreviation {
        symbol: "SO2NH2",
        names: &["Sulfonamide"],
        smiles: "S(=O)(=O)N",
        attachment_element: "S",
    },
    Abbreviation {
        symbol: "SO3H",
        names: &["Sulfonic acid"],
        smiles: "S(=O)(=O)O",
        attachment_element: "S",
    },
    Abbreviation {
        symbol: "TMS",
        names: &["Trimethylsilyl"],
        smiles: "[Si](C)(C)C",
        attachment_element: "Si",
    },
    Abbreviation {
        symbol: "TES",
        names: &["Triethylsilyl"],
        smiles: "[Si](CC)(CC)CC",
        attachment_element: "Si",
    },
    Abbreviation {
        symbol: "TIPS",
        names: &["Triisopropylsilyl"],
        smiles: "[Si](C(C)C)(C(C)C)C(C)C",
        attachment_element: "Si",
    },
    Abbreviation {
        symbol: "TBDMS",
        names: &["tert-Butyldimethylsilyl"],
        smiles: "[Si](C)(C)C(C)(C)C",
        attachment_element: "Si",
    },
    Abbreviation {
        symbol: "TBS",
        names: &["tert-Butyldimethylsilyl"],
        smiles: "[Si](C)(C)C(C)(C)C",
        attachment_element: "Si",
    },
    Abbreviation {
        symbol: "Boc",
        names: &["tert-Butoxycarbonyl"],
        smiles: "C(=O)OC(C)(C)C",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Cbz",
        names: &["Benzyloxycarbonyl", "Carbobenzoxy"],
        smiles: "C(=O)OCc1ccccc1",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Fmoc",
        names: &["Fluorenylmethyloxycarbonyl"],
        smiles: "C(=O)OCC1c2ccccc2-c2ccccc12",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Alloc",
        names: &["Allyloxycarbonyl"],
        smiles: "C(=O)OCC=C",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Troc",
        names: &["2,2,2-Trichloroethoxycarbonyl"],
        smiles: "C(=O)OCC(Cl)(Cl)Cl",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Teoc",
        names: &["Trimethylsilylethoxycarbonyl"],
        smiles: "C(=O)OCC[Si](C)(C)C",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "THP",
        names: &["Tetrahydropyranyl"],
        smiles: "C1OCCCC1",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "MOM",
        names: &["Methoxymethyl"],
        smiles: "COC",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "BOM",
        names: &["Benzyloxymethyl"],
        smiles: "COCc1ccccc1",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "SEM",
        names: &["2-(Trimethylsilyl)ethoxymethyl"],
        smiles: "COC[Si](C)(C)C",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "PMB",
        names: &["para-Methoxybenzyl"],
        smiles: "Cc1ccc(OC)cc1",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "Tr",
        names: &["Trityl", "Triphenylmethyl"],
        smiles: "C(c1ccccc1)(c1ccccc1)(c1ccccc1)",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "MMT",
        names: &["Monomethoxytrityl"],
        smiles: "C(c1ccccc1)(c1ccccc1)(c1ccc(OC)cc1)",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "DMT",
        names: &["Dimethoxytrityl"],
        smiles: "C(c1ccccc1)(c1ccc(OC)cc1)(c1ccc(OC)cc1)",
        attachment_element: "C",
    },
    Abbreviation {
        symbol: "CEP",
        names: &["Cyanoethyldiisopropylaminophosphamidite"],
        smiles: "P(OCCC#N)N(C(C)C)C(C)C",
        attachment_element: "P",
    },
];

/// Category of an autocomplete label suggestion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SuggestionKind {
    Element,
    Abbreviation,
    Composite,
}

/// An autocomplete entry for the atom label editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LabelSuggestion {
    pub label: String,
    pub kind: SuggestionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

const COMMON_ELEMENTS: &[&str] = &[
    "C", "N", "O", "S", "F", "Cl", "Br", "I", "P", "B", "Si", "H",
];

const COMPOSITE_ABBREVIATIONS: &[(&str, &str)] = &[
    // O-attached
    ("OMe", "Methoxy"),
    ("OEt", "Ethoxy"),
    ("OiPr", "Isopropoxy"),
    ("OtBu", "tert-Butoxy"),
    ("OBn", "Benzyloxy"),
    ("OPh", "Phenoxy"),
    ("OAc", "Acetoxy"),
    ("OMs", "Mesylate"),
    ("OTs", "Tosylate"),
    ("OTf", "Triflate"),
    ("OTBS", "tert-Butyldimethylsilyloxy"),
    ("OTIPS", "Triisopropylsilyloxy"),
    ("OTES", "Triethylsilyloxy"),
    ("OTMS", "Trimethylsilyloxy"),
    ("OTHP", "Tetrahydropyranyloxy"),
    ("OPMB", "para-Methoxybenzyloxy"),
    ("OMOM", "Methoxymethyloxy"),
    // N-attached
    ("NMe2", "Dimethylamino"),
    ("NEt2", "Diethylamino"),
    ("NHMe", "Methylamino"),
    ("NHEt", "Ethylamino"),
    ("NHiPr", "Isopropylamino"),
    ("NHPh", "Phenylamino"),
    ("NHBn", "Benzylamino"),
    ("NHAc", "Acetamido"),
    ("NHBoc", "Boc-amino"),
    ("NHCbz", "Cbz-amino"),
    ("NHFmoc", "Fmoc-amino"),
    ("NHTs", "Tosylamino"),
    ("NHMs", "Mesylamino"),
    ("NBoc", "N-Boc (tertiary)"),
    ("NCbz", "N-Cbz (tertiary)"),
    // S-attached
    ("SMe", "Thiomethyl"),
    ("SEt", "Thioethyl"),
    ("SPh", "Thiophenyl"),
    ("SBn", "Thiobenzyl"),
    ("SAc", "Thioacetyl"),
];

/// Return all 81 abbreviations in catalog order.
#[must_use]
pub fn all_abbreviations() -> &'static [Abbreviation] {
    &ABBREVIATIONS
}

/// Look up an abbreviation by exact symbol (`"Boc"`, `"Ph"`, `"CO2Me"`, etc.).
#[must_use]
pub fn abbreviation_by_symbol(symbol: &str) -> Option<&'static Abbreviation> {
    ABBREVIATIONS.iter().find(|abbr| abbr.symbol == symbol)
}

/// Return all label suggestions in SnapChem 0.33.1 catalog order:
/// common elements -> remaining elements -> abbreviations -> composites.
#[must_use]
pub fn get_all_label_suggestions() -> Vec<LabelSuggestion> {
    let mut suggestions =
        Vec::with_capacity(ELEMENTS.len() + ABBREVIATIONS.len() + COMPOSITE_ABBREVIATIONS.len());

    for &symbol in COMMON_ELEMENTS {
        if let Some(el) = element_by_symbol(symbol) {
            suggestions.push(LabelSuggestion {
                label: symbol.to_owned(),
                kind: SuggestionKind::Element,
                description: Some(el.name.to_owned()),
            });
        }
    }

    for el in &ELEMENTS {
        if !COMMON_ELEMENTS.contains(&el.symbol) {
            suggestions.push(LabelSuggestion {
                label: el.symbol.to_owned(),
                kind: SuggestionKind::Element,
                description: Some(el.name.to_owned()),
            });
        }
    }

    for abbr in &ABBREVIATIONS {
        suggestions.push(LabelSuggestion {
            label: abbr.symbol.to_owned(),
            kind: SuggestionKind::Abbreviation,
            description: abbr.names.first().map(|&s| s.to_owned()),
        });
    }

    for &(label, desc) in COMPOSITE_ABBREVIATIONS {
        suggestions.push(LabelSuggestion {
            label: label.to_owned(),
            kind: SuggestionKind::Composite,
            description: Some(desc.to_owned()),
        });
    }

    suggestions
}

/// Filter and rank label suggestions matching `query`, preserving catalog order on ties
/// (matching `web-ui/src/label_editor.rs`).
#[must_use]
pub fn filter_label_suggestions(query: &str, limit: usize) -> Vec<LabelSuggestion> {
    let trimmed = query.trim();
    if trimmed.is_empty() || limit == 0 {
        return Vec::new();
    }
    let query_lower = trimmed.to_lowercase();
    let short = trimmed.encode_utf16().count() == 1;
    let all = get_all_label_suggestions();
    let mut ranked: Vec<(usize, i32)> = Vec::new();

    for (idx, item) in all.iter().enumerate() {
        let lower = item.label.to_lowercase();
        let mut score = if item.label.starts_with(trimmed) {
            100
        } else if lower.starts_with(&query_lower) {
            50
        } else if lower.contains(&query_lower) {
            10
        } else {
            0
        };
        if score == 0 {
            continue;
        }
        if short && item.kind == SuggestionKind::Element {
            score += 20;
        }
        if item.kind == SuggestionKind::Composite {
            score += 5;
        }
        if lower == query_lower
            && item.label.encode_utf16().count() == trimmed.encode_utf16().count()
        {
            score += 50;
        }
        ranked.push((idx, score));
    }

    ranked.sort_by_key(|&(_, score)| std::cmp::Reverse(score));
    ranked
        .into_iter()
        .take(limit)
        .map(|(idx, _)| all[idx].clone())
        .collect()
}

/// Derive the primary chemical element symbol for a raw atom label string.
#[must_use]
pub fn derive_element_from_label(text: &str) -> &'static str {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return "C";
    }
    if let Some(el) = element_by_symbol(trimmed) {
        return el.symbol;
    }
    if let Some(abbr) = abbreviation_by_symbol(trimmed) {
        return abbr.attachment_element;
    }
    for prefix in ["Cl", "Br", "Si"] {
        if trimmed.starts_with(prefix) {
            return prefix;
        }
    }
    if let Some(ch) = trimmed.chars().next() {
        let mut buf = [0u8; 4];
        let first = ch.encode_utf8(&mut buf);
        if let Some(el) = element_by_symbol(first) {
            return el.symbol;
        }
    }
    "C"
}

// ---------- Condensed / Abbreviation Graph Expansion ----------

/// Expanded chemical formula composition of an abbreviated or condensed vertex.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CondensedExpansion {
    pub element_counts: BTreeMap<String, u32>,
    pub total_charge: i32,
}

#[derive(Debug, Clone)]
struct GraphAtom {
    element: &'static str,
    charge: i32,
    aromatic: bool,
    bond_sum_times_2: i32,
    explicit_h: u32,
    has_explicit_h: bool,
}

#[derive(Debug, Default)]
struct FragmentGraph {
    atoms: Vec<GraphAtom>,
}

impl FragmentGraph {
    fn add_atom(
        &mut self,
        element: &'static str,
        charge: i32,
        aromatic: bool,
        explicit_h: u32,
        has_explicit_h: bool,
    ) -> usize {
        let idx = self.atoms.len();
        self.atoms.push(GraphAtom {
            element,
            charge,
            aromatic,
            bond_sum_times_2: 0,
            explicit_h,
            has_explicit_h,
        });
        idx
    }

    fn add_bond(&mut self, a: usize, b: usize, order_times_2: i32) {
        if let Some(atom_a) = self.atoms.get_mut(a) {
            atom_a.bond_sum_times_2 += order_times_2;
        }
        if let Some(atom_b) = self.atoms.get_mut(b) {
            atom_b.bond_sum_times_2 += order_times_2;
        }
    }

    fn merge_smiles(&mut self, smiles: &str, attach_to: Option<(usize, i32)>) -> Option<usize> {
        let bytes = smiles.as_bytes();
        let mut i = 0usize;
        let mut stack: Vec<usize> = Vec::new();
        let mut current: Option<usize> = None;
        let mut root: Option<usize> = None;
        let mut pending_bond: Option<i32> = None; // times 2
        let mut rings: HashMap<u8, (usize, Option<i32>)> = HashMap::new();

        while i < bytes.len() {
            match bytes[i] {
                b'(' => {
                    stack.push(current?);
                    i += 1;
                }
                b')' => {
                    current = Some(stack.pop()?);
                    i += 1;
                }
                b'-' => {
                    pending_bond = Some(2);
                    i += 1;
                }
                b'=' => {
                    pending_bond = Some(4);
                    i += 1;
                }
                b'#' => {
                    pending_bond = Some(6);
                    i += 1;
                }
                b':' => {
                    pending_bond = Some(3);
                    i += 1;
                }
                b'0'..=b'9' => {
                    let ring_id = bytes[i] - b'0';
                    let cur = current?;
                    if let Some((other, open_bond)) = rings.remove(&ring_id) {
                        let both_arom = self.atoms[cur].aromatic && self.atoms[other].aromatic;
                        let order_t2 =
                            pending_bond
                                .or(open_bond)
                                .unwrap_or(if both_arom { 3 } else { 2 });
                        self.add_bond(cur, other, order_t2);
                    } else {
                        rings.insert(ring_id, (cur, pending_bond));
                    }
                    pending_bond = None;
                    i += 1;
                }
                b'[' => {
                    let close = bytes[i + 1..].iter().position(|&b| b == b']')? + i + 1;
                    let inner = std::str::from_utf8(&bytes[i + 1..close]).ok()?;
                    let (el, aromatic, charge, explicit_h) = parse_bracket_atom(inner)?;
                    let idx = self.add_atom(el, charge, aromatic, explicit_h, true);
                    root.get_or_insert(idx);
                    if let Some(prev) = current {
                        let both_arom = self.atoms[prev].aromatic && aromatic;
                        let order_t2 = pending_bond.unwrap_or(if both_arom { 3 } else { 2 });
                        self.add_bond(prev, idx, order_t2);
                    } else if let Some((parent, ext_t2)) = attach_to {
                        self.add_bond(parent, idx, ext_t2);
                    }
                    pending_bond = None;
                    current = Some(idx);
                    i = close + 1;
                }
                ch => {
                    let (el, aromatic, advance) = parse_organic_atom(&bytes[i..])?;
                    let _ = ch;
                    let idx = self.add_atom(el, 0, aromatic, 0, false);
                    root.get_or_insert(idx);
                    if let Some(prev) = current {
                        let both_arom = self.atoms[prev].aromatic && aromatic;
                        let order_t2 = pending_bond.unwrap_or(if both_arom { 3 } else { 2 });
                        self.add_bond(prev, idx, order_t2);
                    } else if let Some((parent, ext_t2)) = attach_to {
                        self.add_bond(parent, idx, ext_t2);
                    }
                    pending_bond = None;
                    current = Some(idx);
                    i += advance;
                }
            }
        }
        if !rings.is_empty() || !stack.is_empty() {
            return None;
        }
        root
    }

    fn into_composition(self) -> CondensedExpansion {
        let mut counts: BTreeMap<String, u32> = BTreeMap::new();
        let mut total_charge = 0i32;
        for atom in &self.atoms {
            *counts.entry(atom.element.to_owned()).or_insert(0) += 1;
            total_charge += atom.charge;
            let bond_sum = (atom.bond_sum_times_2 + 1) / 2;
            let h = if atom.has_explicit_h {
                atom.explicit_h
            } else {
                implicit_hydrogens(atom.element, bond_sum, atom.charge)
            };
            if h > 0 {
                *counts.entry("H".to_owned()).or_insert(0) += h;
            }
        }
        CondensedExpansion {
            element_counts: counts,
            total_charge,
        }
    }
}

fn parse_organic_atom(slice: &[u8]) -> Option<(&'static str, bool, usize)> {
    if slice.starts_with(b"Cl") {
        return Some(("Cl", false, 2));
    }
    if slice.starts_with(b"Br") {
        return Some(("Br", false, 2));
    }
    let (sym, arom) = match slice.first()? {
        b'B' => ("B", false),
        b'C' => ("C", false),
        b'N' => ("N", false),
        b'O' => ("O", false),
        b'P' => ("P", false),
        b'S' => ("S", false),
        b'F' => ("F", false),
        b'I' => ("I", false),
        b'b' => ("B", true),
        b'c' => ("C", true),
        b'n' => ("N", true),
        b'o' => ("O", true),
        b'p' => ("P", true),
        b's' => ("S", true),
        _ => return None,
    };
    Some((sym, arom, 1))
}

fn parse_bracket_atom(inner: &str) -> Option<(&'static str, bool, i32, u32)> {
    let bytes = inner.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    let rest = &inner[i..];
    let mut sym_len = 0usize;
    for ch in rest.chars() {
        if ch.is_ascii_alphabetic() && sym_len < 2 {
            // Stop before 'H' if preceded by another element unless it is Bh/Nh/Rh/Th
            if sym_len == 1 && ch == 'H' && !matches!(&rest[..1], "B" | "N" | "R" | "T") {
                break;
            }
            sym_len += ch.len_utf8();
        } else {
            break;
        }
    }
    if sym_len == 0 {
        return None;
    }
    let sym_raw = &rest[..sym_len];
    let aromatic = sym_raw
        .bytes()
        .next()
        .is_some_and(|b| b.is_ascii_lowercase());
    let normalized = if aromatic {
        match sym_raw {
            "c" => "C",
            "n" => "N",
            "o" => "O",
            "s" => "S",
            "p" => "P",
            "b" => "B",
            _ => return None,
        }
    } else if let Some(el) = element_by_symbol(sym_raw) {
        el.symbol
    } else if sym_len == 2 {
        // Fallback 1-letter element if 2-letter wasn't an element (e.g., [NH3+])
        let one = &sym_raw[..1];
        let el = element_by_symbol(one)?;
        sym_len = 1;
        el.symbol
    } else {
        return None;
    };

    let mut tail = &rest[sym_len..];
    let mut explicit_h = 0u32;
    if let Some(after_h) = tail.strip_prefix('H') {
        let digits: String = after_h.chars().take_while(char::is_ascii_digit).collect();
        explicit_h = if digits.is_empty() {
            1
        } else {
            digits.parse().ok()?
        };
        tail = &after_h[digits.len()..];
    }
    let mut charge = 0i32;
    if let Some(sign_ch) = tail.chars().next() {
        if sign_ch == '+' || sign_ch == '-' {
            let sign = if sign_ch == '+' { 1 } else { -1 };
            let after_sign = &tail[1..];
            let digits: String = after_sign
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            let mag: i32 = if digits.is_empty() {
                // Handle repeated ++ or --
                1 + after_sign.chars().take_while(|&c| c == sign_ch).count() as i32
            } else {
                digits.parse().ok()?
            };
            charge = sign * mag;
        }
    }
    Some((normalized, aromatic, charge, explicit_h))
}

#[derive(Debug)]
enum CondensedKind {
    Atom {
        symbol: &'static str,
        hydrogens: u32,
    },
    Abbreviation {
        smiles: &'static str,
    },
    Branch {
        parts: Vec<CondensedPart>,
    },
}

#[derive(Debug)]
struct CondensedPart {
    kind: CondensedKind,
    count: u32,
    charge: i32,
    bond_order: u8,
}

impl CondensedPart {
    fn new(kind: CondensedKind) -> Self {
        Self {
            kind,
            count: 1,
            charge: 0,
            bond_order: 1,
        }
    }
}

fn take_digits(text: &str) -> (&str, &str) {
    text.split_at(text.bytes().take_while(u8::is_ascii_digit).count())
}

fn parse_count(raw: &str) -> Option<u32> {
    if raw.is_empty() {
        Some(1)
    } else {
        raw.parse().ok()
    }
}

enum LexToken {
    Atom(&'static str, i32),
    Abbreviation(&'static str),
}

fn longest_token(text: &str) -> Option<(usize, LexToken)> {
    let mut best: Option<(usize, LexToken)> = None;
    for len in (1..=text.len().min(10)).rev() {
        let Some(sub) = text.get(..len) else {
            continue;
        };
        if let Some(abbr) = abbreviation_by_symbol(sub) {
            best = Some((len, LexToken::Abbreviation(abbr.smiles)));
            break;
        }
        if let Some(el) = element_by_symbol(sub) {
            let max_val = el.valences.iter().copied().max().unwrap_or(0);
            best = Some((len, LexToken::Atom(el.symbol, i32::from(max_val))));
            break;
        }
    }
    best
}

fn parse_atomic_part<'a>(
    symbol: &'static str,
    mut rest: &'a str,
    valence: i32,
    joined: bool,
) -> Option<(CondensedPart, &'a str)> {
    let hydrogens = if let Some(tail) = rest.strip_prefix('H') {
        let (n, next) = take_digits(tail);
        rest = next;
        parse_count(n)?
    } else {
        0
    };
    let mut available = i64::from(valence) - i64::from(hydrogens) - i64::from(joined);
    let mut parts = vec![CondensedPart::new(CondensedKind::Atom {
        symbol,
        hydrogens,
    })];
    while let Some(el) = ["Cl", "Br", "F", "I", "O"]
        .into_iter()
        .find(|s| rest.starts_with(s))
    {
        let (n, next) = take_digits(&rest[el.len()..]);
        let count = parse_count(n)?;
        if count == 0 {
            return None;
        }
        let order = if el == "O" { 2 } else { 1 };
        if order == 2 && available < 2 * i64::from(count) {
            break;
        }
        let mut side = CondensedPart::new(CondensedKind::Atom {
            symbol: element_by_symbol(el)?.symbol,
            hydrogens: 0,
        });
        side.count = count;
        side.bond_order = order;
        parts.push(side);
        available -= i64::from(order) * i64::from(count);
        rest = next;
    }
    let mut part = if parts.len() == 1 {
        parts.pop()?
    } else {
        CondensedPart::new(CondensedKind::Branch { parts })
    };
    let (magnitude, possible_sign) = take_digits(rest);
    if let Some(sign) = possible_sign
        .as_bytes()
        .first()
        .filter(|c| matches!(c, b'+' | b'-'))
    {
        let n = i64::from(parse_count(magnitude)?);
        part.charge = i32::try_from(if *sign == b'-' { -n } else { n }).ok()?;
        rest = &possible_sign[1..];
    }
    Some((part, rest))
}

fn parse_condensed_parts(mut text: &str, initial_joined: bool) -> Option<Vec<CondensedPart>> {
    let mut result = Vec::new();
    while !text.is_empty() {
        let (len, tok) = longest_token(text)?;
        text = &text[len..];
        let mut part = match tok {
            LexToken::Abbreviation(smiles) => {
                CondensedPart::new(CondensedKind::Abbreviation { smiles })
            }
            LexToken::Atom(sym, val) => {
                let (p, next) =
                    parse_atomic_part(sym, text, val, initial_joined || !result.is_empty())?;
                text = next;
                p
            }
        };
        let (n, next) = take_digits(text);
        part.count = parse_count(n)?;
        if part.count == 0 {
            return None;
        }
        result.push(part);
        text = next;
    }
    Some(result)
}

fn materialize_part(
    part: &CondensedPart,
    parent: Option<(usize, i32)>,
    graph: &mut FragmentGraph,
    remaining_atoms: &mut usize,
) -> Option<usize> {
    if *remaining_atoms == 0 {
        return None;
    }
    match &part.kind {
        CondensedKind::Atom { symbol, hydrogens } => {
            *remaining_atoms -= 1;
            let idx = graph.add_atom(symbol, part.charge, false, *hydrogens, *hydrogens > 0);
            if let Some((p, ext_t2)) = parent {
                graph.add_bond(p, idx, ext_t2);
            }
            Some(idx)
        }
        CondensedKind::Abbreviation { smiles } => {
            *remaining_atoms -= 1;
            let root = graph.merge_smiles(smiles, parent)?;
            if part.charge != 0 {
                graph.atoms[root].charge += part.charge;
            }
            Some(root)
        }
        CondensedKind::Branch { parts } => {
            let root = materialize_part(&parts[0], parent, graph, remaining_atoms)?;
            for side in &parts[1..] {
                for _ in 0..side.count {
                    materialize_part(
                        side,
                        Some((root, i32::from(side.bond_order) * 2)),
                        graph,
                        remaining_atoms,
                    )?;
                }
            }
            if part.charge != 0 {
                graph.atoms[root].charge += part.charge;
            }
            Some(root)
        }
    }
}

fn build_condensed_graph(trimmed: &str, joined: bool) -> Option<(FragmentGraph, usize)> {
    let parts = parse_condensed_parts(trimmed, joined)?;
    let mut graph = FragmentGraph::default();
    let mut remaining_atoms = 999usize;
    let mut previous: Option<usize> = None;
    let mut first_root: Option<usize> = None;
    for part in &parts {
        let mut root = previous;
        for _ in 0..part.count {
            let attach = root.map(|r| (r, i32::from(part.bond_order) * 2));
            let next = materialize_part(part, attach, &mut graph, &mut remaining_atoms)?;
            first_root.get_or_insert(next);
            if previous.is_none() || part.count == 1 {
                root = Some(next);
            }
        }
        previous = root;
    }
    Some((graph, first_root?))
}

/// Resolve the maximum external covalent bond order sum allowed at the attachment point of an atom label
/// (element symbol, functional-group abbreviation, or composite/condensed formula such as `OMe`/`NMe2`/`NH2`).
/// Returns `None` for custom non-chemical labels (e.g. `"R"`, `"R*"`, `"PG"`) or elements without valences.
#[must_use]
pub fn condensed_attachment_max_valence(label: &str, atom_charge: i32) -> Option<i32> {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_element_symbol(trimmed) {
        return effective_max_valence(trimmed, atom_charge);
    }
    if abbreviation_by_symbol(trimmed).is_some() {
        return Some(1_i32.saturating_add(atom_charge));
    }
    let (graph, root_idx) = build_condensed_graph(trimmed, true)?;
    let root = graph.atoms.get(root_idx)?;
    let total_charge = root.charge.saturating_add(atom_charge);
    let max_v = effective_max_valence(root.element, total_charge)?;
    let internal_bonds = (root.bond_sum_times_2 + 1) / 2;
    let exp_h = i32::try_from(root.explicit_h).unwrap_or(i32::MAX);
    Some(max_v.saturating_sub(internal_bonds).saturating_sub(exp_h))
}

/// Expand a vertex label (element, abbreviation, composite, or condensed formula)
/// into its constituent element counts (including implicit/explicit hydrogens) and net charge.
///
/// `external_bond_order_sum` is the sum of bond orders connecting this vertex to external
/// neighbors in the parent molecule graph. Returns `None` if `label` is an unparseable
/// custom text alias.
#[must_use]
pub fn expand_label_composition(
    label: &str,
    external_bond_order_sum: i32,
    atom_charge: i32,
) -> Option<CondensedExpansion> {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return None;
    }
    // 1. Exact element symbol takes priority (matching condensed.rs).
    if is_element_symbol(trimmed) {
        let mut counts = BTreeMap::new();
        counts.insert(trimmed.to_owned(), 1);
        let h = implicit_hydrogens(trimmed, external_bond_order_sum, atom_charge);
        if h > 0 {
            counts.insert("H".to_owned(), h);
        }
        return Some(CondensedExpansion {
            element_counts: counts,
            total_charge: atom_charge,
        });
    }

    let (mut graph, root_idx) = if let Some(abbr) = abbreviation_by_symbol(trimmed) {
        let mut g = FragmentGraph::default();
        let root_idx = g.merge_smiles(abbr.smiles, None)?;
        (g, root_idx)
    } else {
        build_condensed_graph(trimmed, external_bond_order_sum > 0)?
    };

    if let Some(root) = graph.atoms.get_mut(root_idx) {
        root.bond_sum_times_2 += external_bond_order_sum * 2;
        if atom_charge != 0 {
            root.charge += atom_charge;
        }
    }
    Some(graph.into_composition())
}
