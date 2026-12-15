//! Functional group abbreviations (`abbreviations.json`), label autocomplete
//! suggestions, element derivation, and condensed-label graph expansion.

use crate::elements::{
    effective_max_valence, element_by_symbol, implicit_hydrogens, is_element_symbol, ELEMENTS,
};
use crate::import::common::kekulize_aromatic_bonds;
use crate::layout::{layout_2d_graph, CANONICAL_BOND_LENGTH};
use crate::model::{
    AtomId, AtomNode, BondEdge, BondId, BondOrder, BondStereo, MoleculeId, SceneSnapshot,
};
use crate::policy::LabelRankingPolicy;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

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

/// Canonical case forms for case-insensitive label submission normalization.
pub const CANONICAL_LABEL_CASING: &[&str] = &[
    "Me", "Et", "nPr", "iPr", "nBu", "iBu", "sBu", "tBu", "nPent", "nHex", "nHept", "nOct",
    "iPent", "cPr", "cBu", "cPent", "cHex", "Cy", "Ph", "Bn", "Tol", "OMe", "OEt", "OiPr", "OtBu",
    "OAc", "OPh", "OBn", "OMs", "OTs", "OTf", "OTBS", "OTIPS", "OTES", "OTMS", "OTHP", "OPMB",
    "OMOM", "NMe2", "NEt2", "NHMe", "NHEt", "NHiPr", "NHPh", "NHBn", "NHAc", "NHBoc", "NHCbz",
    "NHFmoc", "NHTs", "NHMs", "NBoc", "NCbz", "SMe", "SEt", "SPh", "SBn", "SAc", "TMS", "TES",
    "TBS", "TBDPS", "TIPS", "Boc", "Cbz", "Fmoc", "Alloc", "Troc", "Ac", "Bz", "CHO", "COOMe",
    "COOEt", "COOtBu", "COOH", "CONH2", "CONMe2", "Ms", "Ts", "Tf", "Ns", "SO2Me", "SO2NH2", "CF3",
    "OCF3", "SCF3", "CHF2", "OCHF2", "NO2", "CN", "N3", "OH", "NH2", "SH",
];

/// Return the canonical label capitalization for `raw` if it matches [`CANONICAL_LABEL_CASING`].
#[must_use]
pub fn canonicalize_label_case(raw: &str) -> Option<&'static str> {
    CANONICAL_LABEL_CASING
        .iter()
        .copied()
        .find(|s| s.eq_ignore_ascii_case(raw))
}

/// Filter and rank label suggestions matching `query`, preserving catalog order on ties
/// using the injected [`LabelRankingPolicy`].
#[must_use]
pub fn filter_label_suggestions_with_policy(
    query: &str,
    limit: usize,
    policy: &LabelRankingPolicy,
) -> Vec<LabelSuggestion> {
    let trimmed = query.trim();
    if trimmed.is_empty() || limit == 0 {
        return Vec::new();
    }
    let query_lower = trimmed.to_lowercase();
    let all = get_all_label_suggestions();
    let mut ranked: Vec<(usize, i32)> = Vec::new();

    for (idx, item) in all.iter().enumerate() {
        let lower = item.label.to_lowercase();
        if let Some(score) = policy.score_candidate(
            trimmed,
            &query_lower,
            &item.label,
            &lower,
            item.kind == SuggestionKind::Element,
            item.kind == SuggestionKind::Composite,
        ) {
            ranked.push((idx, score));
        }
    }

    ranked.sort_by_key(|&(_, score)| std::cmp::Reverse(score));
    ranked
        .into_iter()
        .take(limit)
        .map(|(idx, _)| all[idx].clone())
        .collect()
}

/// Filter and rank label suggestions matching `query`, preserving catalog order on ties
/// using the default [`LabelRankingPolicy`].
#[must_use]
pub fn filter_label_suggestions(query: &str, limit: usize) -> Vec<LabelSuggestion> {
    filter_label_suggestions_with_policy(query, limit, &LabelRankingPolicy::default())
}

fn strip_leading_isotope(text: &str) -> (Option<u32>, &str) {
    let bytes = text.as_bytes();
    let mut digits = 0usize;
    while digits < bytes.len() && digits < 3 && bytes[digits].is_ascii_digit() {
        digits += 1;
    }
    if digits == 0 || digits >= bytes.len() || !bytes[digits].is_ascii_uppercase() {
        return (None, text);
    }
    let iso = text[..digits].parse::<u32>().ok().filter(|&v| v > 0);
    if let Some(m) = iso {
        (Some(m), &text[digits..])
    } else {
        (None, text)
    }
}

fn extra_expansion_smiles(symbol: &str) -> Option<&'static str> {
    Some(match symbol {
        "CO2tBu" | "CO2t-Bu" | "COOtBu" | "COOt-Bu" => "C(=O)OC(C)(C)C",
        "COOEt" => "C(=O)OCC",
        "COOMe" => "C(=O)OC",
        "CO2iPr" | "COOiPr" => "C(=O)OC(C)C",
        "CO2Bn" | "COOBn" => "C(=O)OCc1ccccc1",
        "CO2Ph" | "COOPh" => "C(=O)Oc1ccccc1",
        "CO2-" | "COO-" => "C(=O)[O-]",
        "SO3-" => "S(=O)(=O)[O-]",
        "PO3H2" => "P(=O)(O)O",
        "B(OH)2" => "B(O)O",
        "B(OH)3-" => "[B-](O)(O)O",
        "BPin" | "Bpin" => "B1OC(C)(C)C(C)(C)O1",
        "TBDPS" => "[Si](c1ccccc1)(c1ccccc1)C(C)(C)C",
        "OCHF2" => "OC(F)F",
        "OAll" => "OCC=C",
        "OCy" => "OC1CCCCC1",
        "OBz" => "OC(=O)c1ccccc1",
        "OTBDMS" => "O[Si](C)(C)C(C)(C)C",
        "OSO2Me" => "OS(=O)(=O)C",
        "NHTf" => "NS(=O)(=O)C(F)(F)F",
        "NHCOMe" => "NC(=O)C",
        "NHCOPh" => "NC(=O)c1ccccc1",
        "NHCO2Me" => "NC(=O)OC",
        "NHCO2tBu" => "NC(=O)OC(C)(C)C",
        "NiPr2" => "N(C(C)C)C(C)C",
        "CONHEt" => "C(=O)NCC",
        "CONHiPr" => "C(=O)NC(C)C",
        "CONHBn" => "C(=O)NCc1ccccc1",
        "CONHPh" => "C(=O)Nc1ccccc1",
        "CONEt2" => "C(=O)N(CC)CC",
        "SO2CF3" => "S(=O)(=O)C(F)(F)F",
        "SO2Ph" => "S(=O)(=O)c1ccccc1",
        "C2H5" => "CC",
        "C2H3" => "C=C",
        "C2H" => "C#C",
        "C3H7" => "CCC",
        "C4H9" => "CCCC",
        "C5H11" => "CCCCC",
        "C6H5" => "c1ccccc1",
        "C6H11" => "C1CCCCC1",
        "D" | "2H" => "[2H]",
        "T" | "3H" => "[3H]",
        "CD3" => "C([2H])([2H])[2H]",
        "CD2" => "C([2H])[2H]",
        "CD" => "C[2H]",
        "OD" => "O[2H]",
        "ND2" => "N([2H])[2H]",
        "ND" => "N[2H]",
        "Piv" => "C(=O)C(C)(C)C",
        "MEM" => "OCOCCOC",
        _ => return None,
    })
}

fn canonical_left_reversed(text: &str) -> Option<&'static str> {
    Some(match text {
        "HO" => "OH",
        "H2N" => "NH2",
        "HS" => "SH",
        "MeO" => "OMe",
        "EtO" => "OEt",
        "iPrO" => "OiPr",
        "i-PrO" => "Oi-Pr",
        "tBuO" => "OtBu",
        "t-BuO" => "Ot-Bu",
        "BnO" => "OBn",
        "PhO" => "OPh",
        "AcO" => "OAc",
        "BzO" => "OBz",
        "AllO" => "OAll",
        "CyO" => "OCy",
        "MsO" => "OMs",
        "TsO" => "OTs",
        "TfO" => "OTf",
        "TBSO" => "OTBS",
        "TBDMSO" => "OTBDMS",
        "TIPSO" => "OTIPS",
        "TESO" => "OTES",
        "TMSO" => "OTMS",
        "THPO" => "OTHP",
        "PMBO" => "OPMB",
        "MOMO" => "OMOM",
        "F3CO" => "OCF3",
        "Me2N" => "NMe2",
        "Et2N" => "NEt2",
        "iPr2N" => "NiPr2",
        "MeHN" => "NHMe",
        "EtHN" => "NHEt",
        "iPrHN" => "NHiPr",
        "PhHN" => "NHPh",
        "BnHN" => "NHBn",
        "AcHN" => "NHAc",
        "BocHN" => "NHBoc",
        "CbzHN" => "NHCbz",
        "FmocHN" => "NHFmoc",
        "TsHN" => "NHTs",
        "MsHN" => "NHMs",
        "TfHN" => "NHTf",
        "BocN" => "NBoc",
        "CbzN" => "NCbz",
        "MeS" => "SMe",
        "EtS" => "SEt",
        "PhS" => "SPh",
        "BnS" => "SBn",
        "AcS" => "SAc",
        "F3CS" => "SCF3",
        "HO2C" => "CO2H",
        "HOOC" => "COOH",
        "MeO2C" => "CO2Me",
        "EtO2C" => "CO2Et",
        "iPrO2C" => "CO2iPr",
        "tBuO2C" => "CO2tBu",
        "t-BuO2C" => "CO2t-Bu",
        "BnO2C" => "CO2Bn",
        "PhO2C" => "CO2Ph",
        "H2NOC" => "CONH2",
        "Me2NOC" => "CONMe2",
        "Et2NOC" => "CONEt2",
        "OHC" => "CHO",
        "NC" => "CN",
        "O2N" => "NO2",
        "F3C" => "CF3",
        "Cl3C" => "CCl3",
        "F2HC" => "CHF2",
        "H3C" => "CH3",
        "D3C" => "CD3",
        "HO3S" => "SO3H",
        "MeO2S" => "SO2Me",
        "F3CO2S" => "SO2CF3",
        "(HO)2B" => "B(OH)2",
        "Me3Si" => "TMS",
        _ => return None,
    })
}

/// Derive the primary chemical element symbol for a raw atom label string.
#[must_use]
pub fn derive_element_from_label(text: &str) -> &'static str {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return "C";
    }
    let (_, core) = strip_leading_isotope(trimmed);
    if core == "D" || core == "T" {
        return "H";
    }
    if let Some(abbr) = abbreviation_by_symbol(core) {
        return abbr.attachment_element;
    }
    if let Some(el) = element_by_symbol(core) {
        return el.symbol;
    }
    if core == "TBDPS" {
        return "Si";
    }
    if let Some(canon) = canonical_left_reversed(core) {
        if canon != core {
            return derive_element_from_label(canon);
        }
    }
    for prefix in ["Cl", "Br", "Si"] {
        if core.starts_with(prefix) {
            return prefix;
        }
    }
    if let Some(ch) = core.chars().next() {
        let mut buf = [0u8; 4];
        let first = ch.encode_utf8(&mut buf);
        if let Some(el) = element_by_symbol(first) {
            return el.symbol;
        }
    }
    "C"
}

/// Normalize a typed or imported atom label into `(element, display_label, isotope)` metadata,
/// preserving `D`/`T` as Hydrogen isotopes (`2H`/`3H`), prioritizing chemical abbreviations over
/// actinide/lanthanide homographs (`Ac`, `Pr`, `Am`), and extracting leading isotope prefixes.
#[must_use]
pub fn normalize_atom_label_meta(raw: &str) -> (&'static str, Option<String>, Option<u32>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return ("C", None, None);
    }
    if trimmed == "D" {
        return ("H", Some("D".to_owned()), Some(2));
    }
    if trimmed == "T" {
        return ("H", Some("T".to_owned()), Some(3));
    }
    if let Some(abbr) = abbreviation_by_symbol(trimmed) {
        return (abbr.attachment_element, Some(trimmed.to_owned()), None);
    }
    if let Some(el) = element_by_symbol(trimmed) {
        return (el.symbol, None, None);
    }
    let (iso_opt, core) = strip_leading_isotope(trimmed);
    if let Some(iso) = iso_opt {
        if core == "D" {
            return ("H", Some("D".to_owned()), Some(2));
        }
        if core == "T" {
            return ("H", Some("T".to_owned()), Some(3));
        }
        if abbreviation_by_symbol(core).is_none() {
            if let Some(el) = element_by_symbol(core) {
                return (el.symbol, None, Some(iso));
            }
        }
        return (
            derive_element_from_label(trimmed),
            Some(trimmed.to_owned()),
            Some(iso),
        );
    }
    (
        derive_element_from_label(trimmed),
        Some(trimmed.to_owned()),
        None,
    )
}

// ---------- Condensed / Abbreviation Graph Expansion ----------

/// Expanded chemical formula composition of an abbreviated or condensed vertex.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CondensedExpansion {
    pub element_counts: BTreeMap<String, u32>,
    pub total_charge: i32,
}

#[derive(Debug, Clone)]
pub(crate) struct ExpandedAtom {
    pub(crate) element: &'static str,
    pub(crate) charge: i32,
    pub(crate) isotope: Option<u32>,
    pub(crate) aromatic: bool,
    pub(crate) explicit_h: u32,
    pub(crate) has_explicit_h: bool,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ExpandedBond {
    pub(crate) a: usize,
    pub(crate) b: usize,
    pub(crate) order: BondOrder,
    pub(crate) aromatic: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct ExpandedLabelGraph {
    pub(crate) atoms: Vec<ExpandedAtom>,
    pub(crate) bonds: Vec<ExpandedBond>,
    pub(crate) root_idx: usize,
}

#[derive(Debug, Default)]
struct FragmentGraph {
    atoms: Vec<ExpandedAtom>,
    bonds: Vec<ExpandedBond>,
    bond_sum_times_2: Vec<i32>,
}

impl FragmentGraph {
    fn add_atom(
        &mut self,
        element: &'static str,
        charge: i32,
        isotope: Option<u32>,
        aromatic: bool,
        explicit_h: u32,
        has_explicit_h: bool,
    ) -> usize {
        let idx = self.atoms.len();
        self.atoms.push(ExpandedAtom {
            element,
            charge,
            isotope,
            aromatic,
            explicit_h,
            has_explicit_h,
        });
        self.bond_sum_times_2.push(0);
        idx
    }

    fn add_bond(&mut self, a: usize, b: usize, order_times_2: i32, aromatic: bool) {
        if a == b || a >= self.atoms.len() || b >= self.atoms.len() {
            return;
        }
        self.bond_sum_times_2[a] += order_times_2;
        self.bond_sum_times_2[b] += order_times_2;
        let order = match order_times_2 {
            4 => BondOrder::Double,
            6 => BondOrder::Triple,
            _ => BondOrder::Single,
        };
        self.bonds.push(ExpandedBond {
            a,
            b,
            order,
            aromatic,
        });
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
                        let explicit = pending_bond.or(open_bond);
                        let is_arom = match explicit {
                            Some(3) => true,
                            Some(_) => false,
                            None => both_arom,
                        };
                        let order_t2 = explicit.unwrap_or(if both_arom { 3 } else { 2 });
                        self.add_bond(cur, other, order_t2, is_arom);
                    } else {
                        rings.insert(ring_id, (cur, pending_bond));
                    }
                    pending_bond = None;
                    i += 1;
                }
                b'[' => {
                    let close = bytes[i + 1..].iter().position(|&b| b == b']')? + i + 1;
                    let inner = std::str::from_utf8(&bytes[i + 1..close]).ok()?;
                    let (el, aromatic, charge, explicit_h, isotope) = parse_bracket_atom(inner)?;
                    let idx = self.add_atom(el, charge, isotope, aromatic, explicit_h, true);
                    root.get_or_insert(idx);
                    if let Some(prev) = current {
                        let both_arom = self.atoms[prev].aromatic && aromatic;
                        let is_arom = match pending_bond {
                            Some(3) => true,
                            Some(_) => false,
                            None => both_arom,
                        };
                        let order_t2 = pending_bond.unwrap_or(if both_arom { 3 } else { 2 });
                        self.add_bond(prev, idx, order_t2, is_arom);
                    } else if let Some((parent, ext_t2)) = attach_to {
                        self.add_bond(parent, idx, ext_t2, false);
                    }
                    pending_bond = None;
                    current = Some(idx);
                    i = close + 1;
                }
                _ => {
                    let (el, aromatic, advance) = parse_organic_atom(&bytes[i..])?;
                    let idx = self.add_atom(el, 0, None, aromatic, 0, false);
                    root.get_or_insert(idx);
                    if let Some(prev) = current {
                        let both_arom = self.atoms[prev].aromatic && aromatic;
                        let is_arom = match pending_bond {
                            Some(3) => true,
                            Some(_) => false,
                            None => both_arom,
                        };
                        let order_t2 = pending_bond.unwrap_or(if both_arom { 3 } else { 2 });
                        self.add_bond(prev, idx, order_t2, is_arom);
                    } else if let Some((parent, ext_t2)) = attach_to {
                        self.add_bond(parent, idx, ext_t2, false);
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

    fn kekulize(&mut self) {
        if !self.bonds.iter().any(|b| b.aromatic) {
            return;
        }
        let atom_elements: Vec<&str> = self.atoms.iter().map(|a| a.element).collect();
        let atom_charges: Vec<i32> = self.atoms.iter().map(|a| a.charge).collect();
        let atom_aromatic: Vec<bool> = self.atoms.iter().map(|a| a.aromatic).collect();
        let atom_exp_h: Vec<Option<u32>> = self
            .atoms
            .iter()
            .map(|a| a.has_explicit_h.then_some(a.explicit_h))
            .collect();
        let bond_pairs: Vec<(usize, usize)> = self.bonds.iter().map(|b| (b.a, b.b)).collect();
        let mut bond_orders: Vec<BondOrder> = self.bonds.iter().map(|b| b.order).collect();
        let bond_aromatic: Vec<bool> = self.bonds.iter().map(|b| b.aromatic).collect();

        kekulize_aromatic_bonds(
            &atom_elements,
            &atom_charges,
            &atom_aromatic,
            &atom_exp_h,
            &bond_pairs,
            &mut bond_orders,
            &bond_aromatic,
        );

        for (b, ord) in self.bonds.iter_mut().zip(bond_orders) {
            b.order = ord;
            b.aromatic = false;
        }
    }

    fn into_composition(self) -> CondensedExpansion {
        let mut counts: BTreeMap<String, u32> = BTreeMap::new();
        let mut total_charge = 0i32;
        for (idx, atom) in self.atoms.iter().enumerate() {
            *counts.entry(atom.element.to_owned()).or_insert(0) += 1;
            total_charge += atom.charge;
            let bond_sum = (self.bond_sum_times_2[idx] + 1) / 2;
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

fn parse_bracket_atom(inner: &str) -> Option<(&'static str, bool, i32, u32, Option<u32>)> {
    let bytes = inner.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    let isotope = (i > 0)
        .then(|| inner[..i].parse::<u32>().ok())
        .flatten()
        .filter(|&v| v > 0);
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
                1 + after_sign.chars().take_while(|&c| c == sign_ch).count() as i32
            } else {
                digits.parse().ok()?
            };
            charge = sign * mag;
        }
    }
    Some((normalized, aromatic, charge, explicit_h, isotope))
}

#[derive(Debug, Clone)]
enum CondensedKind {
    Atom {
        symbol: &'static str,
        hydrogens: u32,
        isotope: Option<u32>,
    },
    Smiles {
        smiles: &'static str,
        isotope: Option<u32>,
    },
    Branch {
        parts: Vec<CondensedPart>,
        /// Index within `parts` that acts as the continuation attachment point (`0` by default).
        tail_part_idx: usize,
    },
    Group {
        items: Vec<CondensedPart>,
        is_double: bool,
    },
}

#[derive(Debug, Clone)]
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
    Smiles(&'static str),
}

fn longest_token(text: &str) -> Option<(usize, LexToken)> {
    let max_len = text.len().min(12);
    for len in (1..=max_len).rev() {
        let Some(sub) = text.get(..len) else {
            continue;
        };
        if let Some(abbr) = abbreviation_by_symbol(sub) {
            return Some((len, LexToken::Smiles(abbr.smiles)));
        }
        if let Some(sm) = extra_expansion_smiles(sub) {
            return Some((len, LexToken::Smiles(sm)));
        }
        if let Some(el) = element_by_symbol(sub) {
            let max_val = el.valences.iter().copied().max().unwrap_or(0);
            return Some((len, LexToken::Atom(el.symbol, i32::from(max_val))));
        }
    }
    None
}

fn try_parse_alkyl_cnhm(rest: &str, isotope: Option<u32>) -> Option<(CondensedPart, &str)> {
    let (c_digits, after_c) = take_digits(rest);
    if c_digits.is_empty() {
        return None;
    }
    let n_c = c_digits
        .parse::<u32>()
        .ok()
        .filter(|&v| (2..=20).contains(&v))?;
    let after_h = after_c.strip_prefix('H')?;
    let (h_digits, tail) = take_digits(after_h);
    let n_h = parse_count(h_digits)?;

    let smiles = match (n_c, n_h) {
        (2, 5) => Some("CC"),
        (2, 3) => Some("C=C"),
        (2, 1) => Some("C#C"),
        (3, 7) => Some("CCC"),
        (4, 9) => Some("CCCC"),
        (5, 11) => Some("CCCCC"),
        (6, 5) => Some("c1ccccc1"),
        (6, 11) => Some("C1CCCCC1"),
        (6, 13) => Some("CCCCCC"),
        _ => None,
    };
    if let Some(sm) = smiles {
        return Some((
            CondensedPart::new(CondensedKind::Smiles {
                smiles: sm,
                isotope,
            }),
            tail,
        ));
    }
    if n_h == 2 * n_c + 1 {
        let mut chain = Vec::with_capacity(n_c as usize);
        for idx in 0..n_c {
            chain.push(CondensedPart::new(CondensedKind::Atom {
                symbol: "C",
                hydrogens: 0,
                isotope: if idx == 0 { isotope } else { None },
            }));
        }
        return Some((
            CondensedPart::new(CondensedKind::Group {
                items: chain,
                is_double: false,
            }),
            tail,
        ));
    }
    None
}

fn parse_charge_suffix(rest: &str) -> Option<(i32, &str)> {
    let (magnitude, possible_sign) = take_digits(rest);
    let sign = possible_sign
        .as_bytes()
        .first()
        .copied()
        .filter(|c| matches!(c, b'+' | b'-'))?;
    // Treat '-' as formal charge only when it ends the segment or precedes another +/-/delimiter.
    let after = &possible_sign[1..];
    if sign == b'-'
        && magnitude.is_empty()
        && after
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'(')
    {
        return None;
    }
    let n = i64::from(parse_count(magnitude)?);
    let chg = i32::try_from(if sign == b'-' { -n } else { n }).ok()?;
    Some((chg, after))
}

fn parse_atomic_part<'a>(
    symbol: &'static str,
    mut rest: &'a str,
    valence: i32,
    joined: bool,
    isotope: Option<u32>,
) -> Option<(CondensedPart, &'a str)> {
    if symbol == "C" {
        if let Some((alkyl, tail)) = try_parse_alkyl_cnhm(rest, isotope) {
            return Some((alkyl, tail));
        }
    }

    let hydrogens = if let Some(tail) = rest.strip_prefix('H') {
        let (n, next) = take_digits(tail);
        rest = next;
        parse_count(n)?
    } else {
        0
    };
    let mut available = i64::from(valence) - i64::from(hydrogens) - i64::from(joined);

    // Handle ester / carboxylate `CO2<R>` / `COO<R>` -> C(=O)-O-<R>
    if symbol == "C" && hydrogens == 0 && available >= 3 {
        let after_o2 = rest.strip_prefix("O2").or_else(|| rest.strip_prefix("OO"));
        if let Some(after) = after_o2 {
            if !after.bytes().next().is_some_and(|b| b.is_ascii_digit()) {
                let mut o_dbl = CondensedPart::new(CondensedKind::Atom {
                    symbol: "O",
                    hydrogens: 0,
                    isotope: None,
                });
                o_dbl.bond_order = 2;
                let mut o_single = CondensedPart::new(CondensedKind::Atom {
                    symbol: "O",
                    hydrogens: 0,
                    isotope: None,
                });
                o_single.bond_order = 1;
                let mut next_rest = after;
                if let Some((chg, rem)) = parse_charge_suffix(next_rest) {
                    o_single.charge = chg;
                    next_rest = rem;
                } else if let Some(after_h) = next_rest.strip_prefix('H') {
                    if !after_h.bytes().next().is_some_and(|b| b.is_ascii_digit()) {
                        o_single.kind = CondensedKind::Atom {
                            symbol: "O",
                            hydrogens: 1,
                            isotope: None,
                        };
                        next_rest = after_h;
                    }
                }
                let root = CondensedPart::new(CondensedKind::Atom {
                    symbol: "C",
                    hydrogens: 0,
                    isotope,
                });
                let part = CondensedPart::new(CondensedKind::Branch {
                    parts: vec![root, o_dbl, o_single],
                    tail_part_idx: 2,
                });
                return Some((part, next_rest));
            }
        }
    }

    // Handle sulfonate `SO3<R>` -> S(=O)(=O)-O-<R>
    if symbol == "S" && hydrogens == 0 && available >= 5 {
        if let Some(after) = rest.strip_prefix("O3") {
            if !after.bytes().next().is_some_and(|b| b.is_ascii_digit()) {
                let mut o_dbl = CondensedPart::new(CondensedKind::Atom {
                    symbol: "O",
                    hydrogens: 0,
                    isotope: None,
                });
                o_dbl.count = 2;
                o_dbl.bond_order = 2;
                let mut o_single = CondensedPart::new(CondensedKind::Atom {
                    symbol: "O",
                    hydrogens: 0,
                    isotope: None,
                });
                o_single.bond_order = 1;
                let mut next_rest = after;
                if let Some((chg, rem)) = parse_charge_suffix(next_rest) {
                    o_single.charge = chg;
                    next_rest = rem;
                } else if let Some(after_h) = next_rest.strip_prefix('H') {
                    if !after_h.bytes().next().is_some_and(|b| b.is_ascii_digit()) {
                        o_single.kind = CondensedKind::Atom {
                            symbol: "O",
                            hydrogens: 1,
                            isotope: None,
                        };
                        next_rest = after_h;
                    }
                }
                let root = CondensedPart::new(CondensedKind::Atom {
                    symbol: "S",
                    hydrogens: 0,
                    isotope,
                });
                let part = CondensedPart::new(CondensedKind::Branch {
                    parts: vec![root, o_dbl, o_single],
                    tail_part_idx: 2,
                });
                return Some((part, next_rest));
            }
        }
    }

    let mut parts = vec![CondensedPart::new(CondensedKind::Atom {
        symbol,
        hydrogens,
        isotope,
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
            isotope: None,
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
        CondensedPart::new(CondensedKind::Branch {
            parts,
            tail_part_idx: 0,
        })
    };
    if let Some((chg, next_rest)) = parse_charge_suffix(rest) {
        part.charge = chg;
        rest = next_rest;
    }
    Some((part, rest))
}

fn find_matching_paren(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, b) in text.bytes().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_condensed_parts(mut text: &str, initial_joined: bool) -> Option<Vec<CondensedPart>> {
    let mut result: Vec<CondensedPart> = Vec::new();
    let mut pending_order: u8 = 1;
    let mut pending_pre_branches: Vec<CondensedPart> = Vec::new();

    while !text.is_empty() {
        if let Some(after_eq) = text.strip_prefix('=') {
            pending_order = 2;
            text = after_eq;
            continue;
        }
        if let Some(after_trp) = text.strip_prefix('#') {
            pending_order = 3;
            text = after_trp;
            continue;
        }
        if text.starts_with('-') {
            if let Some((chg, rem)) = parse_charge_suffix(text) {
                if let Some(last) = result.last_mut() {
                    last.charge += chg;
                    text = rem;
                    continue;
                }
            }
            if !result.is_empty() && text.len() > 1 {
                pending_order = 1;
                text = &text[1..];
                continue;
            }
            return None;
        }
        if text.starts_with('+') {
            if let Some((chg, rem)) = parse_charge_suffix(text) {
                if let Some(last) = result.last_mut() {
                    last.charge += chg;
                    text = rem;
                    continue;
                }
            }
            return None;
        }

        if text.starts_with('(') {
            let close_idx = find_matching_paren(text)?;
            let inner = &text[1..close_idx];
            if inner.is_empty() {
                return None;
            }
            let after_paren = &text[close_idx + 1..];
            let (n_str, next) = take_digits(after_paren);
            let count = parse_count(n_str)?;
            if count == 0 {
                return None;
            }
            let (explicit_double, sub_text) = match inner.strip_prefix('=') {
                Some(s) => (true, s),
                None => (false, inner),
            };
            let is_double_oxo =
                explicit_double || (!result.is_empty() && matches!(sub_text, "O" | "S"));
            let items = parse_condensed_parts(sub_text, true)?;
            let mut group_part = CondensedPart::new(CondensedKind::Group {
                items,
                is_double: is_double_oxo,
            });
            group_part.count = count;
            if is_double_oxo {
                group_part.bond_order = 2;
            }
            if let Some((chg, rem)) = parse_charge_suffix(next) {
                group_part.charge = chg;
                text = rem;
            } else {
                text = next;
            }
            // Pre-hub groups like `(HO)2B` or `(CH3)2CH` attach to the following hub atom.
            let is_divalent_chain =
                matches!(sub_text, "CH2" | "CF2" | "OCH2" | "CH2CH2") && !text.is_empty();
            if result.is_empty() && !is_divalent_chain && !text.is_empty() {
                pending_pre_branches.push(group_part);
            } else {
                result.push(group_part);
            }
            pending_order = 1;
            continue;
        }

        let (iso, token_text) = strip_leading_isotope(text);
        let (len, tok) = longest_token(token_text)?;
        text = &token_text[len..];
        let mut part = match tok {
            LexToken::Smiles(smiles) => CondensedPart::new(CondensedKind::Smiles {
                smiles,
                isotope: iso,
            }),
            LexToken::Atom(sym, val) => {
                let (p, next) = parse_atomic_part(
                    sym,
                    text,
                    val,
                    initial_joined || !result.is_empty() || !pending_pre_branches.is_empty(),
                    iso,
                )?;
                text = next;
                p
            }
        };
        part.bond_order = pending_order;
        pending_order = 1;

        if matches!(
            part.kind,
            CondensedKind::Atom { .. } | CondensedKind::Smiles { .. }
        ) {
            let (n, next) = take_digits(text);
            if !n.is_empty() {
                part.count = parse_count(n)?;
                if part.count == 0 {
                    return None;
                }
                text = next;
                if let Some((chg, rem)) = parse_charge_suffix(text) {
                    part.charge = chg;
                    text = rem;
                }
            }
        }

        if !pending_pre_branches.is_empty() {
            let mut combined = vec![part];
            combined.append(&mut pending_pre_branches);
            result.push(CondensedPart::new(CondensedKind::Branch {
                parts: combined,
                tail_part_idx: 0,
            }));
        } else {
            result.push(part);
        }
    }
    if result.is_empty() || !pending_pre_branches.is_empty() {
        return None;
    }
    Some(result)
}

fn materialize_part(
    part: &CondensedPart,
    parent: Option<(usize, i32)>,
    graph: &mut FragmentGraph,
    remaining_atoms: &mut usize,
) -> Option<(usize, usize)> {
    if *remaining_atoms == 0 {
        return None;
    }
    match &part.kind {
        CondensedKind::Atom {
            symbol,
            hydrogens,
            isotope,
        } => {
            *remaining_atoms -= 1;
            let idx = graph.add_atom(
                symbol,
                part.charge,
                *isotope,
                false,
                *hydrogens,
                *hydrogens > 0,
            );
            if let Some((p, ext_t2)) = parent {
                graph.add_bond(p, idx, ext_t2, false);
            }
            Some((idx, idx))
        }
        CondensedKind::Smiles { smiles, isotope } => {
            *remaining_atoms -= 1;
            let before = graph.atoms.len();
            let root = graph.merge_smiles(smiles, parent)?;
            if part.charge != 0 {
                graph.atoms[root].charge += part.charge;
            }
            if let Some(iso) = isotope {
                if graph.atoms[root].isotope.is_none() {
                    graph.atoms[root].isotope = Some(*iso);
                }
            }
            let added = graph.atoms.len().saturating_sub(before);
            *remaining_atoms = remaining_atoms.saturating_sub(added.saturating_sub(1));
            Some((root, root))
        }
        CondensedKind::Branch {
            parts,
            tail_part_idx,
        } => {
            let (root, _) = materialize_part(&parts[0], parent, graph, remaining_atoms)?;
            let mut tail = root;
            for (i, side) in parts.iter().enumerate().skip(1) {
                for _ in 0..side.count {
                    let (side_root, side_tail) = materialize_part(
                        side,
                        Some((root, i32::from(side.bond_order) * 2)),
                        graph,
                        remaining_atoms,
                    )?;
                    if i == *tail_part_idx {
                        tail = side_tail;
                    }
                    let _ = side_root;
                }
            }
            if part.charge != 0 {
                graph.atoms[tail].charge += part.charge;
            }
            Some((root, tail))
        }
        CondensedKind::Group { items, is_double } => {
            let first_order_t2 = if *is_double {
                4
            } else {
                i32::from(part.bond_order) * 2
            };
            let mut first_root = None;
            let mut prev = parent;
            for (idx, item) in items.iter().enumerate() {
                let mut cur_tail = prev;
                for _ in 0..item.count {
                    let attach = if idx == 0 {
                        prev.map(|(p, _)| (p, first_order_t2))
                    } else {
                        cur_tail.map(|(p, _)| (p, i32::from(item.bond_order) * 2))
                    };
                    let (r, t) = materialize_part(item, attach, graph, remaining_atoms)?;
                    first_root.get_or_insert(r);
                    if idx == 0 || item.count == 1 {
                        cur_tail = Some((t, 2));
                    }
                }
                prev = cur_tail;
            }
            let tail = prev?.0;
            if part.charge != 0 {
                graph.atoms[tail].charge += part.charge;
            }
            Some((first_root?, tail))
        }
    }
}

fn is_divalent_group(part: &CondensedPart) -> bool {
    matches!(
        &part.kind,
        CondensedKind::Group { items, is_double: false }
            if items.len() == 1
                && matches!(
                    items[0].kind,
                    CondensedKind::Atom {
                        symbol: "C",
                        hydrogens: 2,
                        ..
                    }
                )
    )
}

fn is_branch_group(part: &CondensedPart) -> bool {
    matches!(part.kind, CondensedKind::Group { .. }) && !is_divalent_group(part)
}

fn build_condensed_graph(trimmed: &str, joined: bool) -> Option<(FragmentGraph, usize)> {
    let (top_iso, top_core) = strip_leading_isotope(trimmed);
    if let Some(abbr) = abbreviation_by_symbol(top_core) {
        let mut g = FragmentGraph::default();
        let root_idx = g.merge_smiles(abbr.smiles, None)?;
        if let Some(iso) = top_iso {
            g.atoms[root_idx].isotope.get_or_insert(iso);
        }
        return Some((g, root_idx));
    }
    if let Some(sm) = extra_expansion_smiles(top_core) {
        let mut g = FragmentGraph::default();
        let root_idx = g.merge_smiles(sm, None)?;
        if let Some(iso) = top_iso {
            g.atoms[root_idx].isotope.get_or_insert(iso);
        }
        return Some((g, root_idx));
    }
    if joined {
        if let Some(canon) = canonical_left_reversed(top_core) {
            if canon != top_core {
                let (mut g, root_idx) = build_condensed_graph(canon, true)?;
                if let Some(iso) = top_iso {
                    g.atoms[root_idx].isotope.get_or_insert(iso);
                }
                return Some((g, root_idx));
            }
        }
    }
    if let Some(el) = element_by_symbol(top_core) {
        let mut g = FragmentGraph::default();
        let root_idx = g.add_atom(el.symbol, 0, top_iso, false, 0, false);
        return Some((g, root_idx));
    }

    let parts = parse_condensed_parts(trimmed, joined)?;
    let mut graph = FragmentGraph::default();
    let mut remaining_atoms = 999usize;
    let mut previous: Option<usize> = None;
    let mut first_root: Option<usize> = None;
    let n_parts = parts.len();

    for (p_idx, part) in parts.iter().enumerate() {
        let has_more = p_idx + 1 < n_parts;
        if let CondensedKind::Group { .. } = &part.kind {
            if let Some(prev_idx) = previous {
                if is_divalent_group(part) && has_more {
                    let mut chain_cur = prev_idx;
                    for _ in 0..part.count {
                        let (_, t) = materialize_part(
                            part,
                            Some((chain_cur, 2)),
                            &mut graph,
                            &mut remaining_atoms,
                        )?;
                        chain_cur = t;
                    }
                    previous = Some(chain_cur);
                } else {
                    for _ in 0..part.count {
                        materialize_part(
                            part,
                            Some((prev_idx, i32::from(part.bond_order) * 2)),
                            &mut graph,
                            &mut remaining_atoms,
                        )?;
                    }
                }
                continue;
            } else if is_divalent_group(part) {
                let mut chain_cur: Option<usize> = None;
                for _ in 0..part.count {
                    let (r, t) = materialize_part(
                        part,
                        chain_cur.map(|p| (p, 2)),
                        &mut graph,
                        &mut remaining_atoms,
                    )?;
                    first_root.get_or_insert(r);
                    chain_cur = Some(t);
                }
                previous = chain_cur;
                continue;
            }
        }

        let mut root = previous;
        for _ in 0..part.count {
            let attach = root.map(|r| (r, i32::from(part.bond_order) * 2));
            let (next_root, next_tail) =
                materialize_part(part, attach, &mut graph, &mut remaining_atoms)?;
            first_root.get_or_insert(next_root);
            if previous.is_none() || (part.count == 1 && !is_branch_group(part)) {
                root = Some(next_tail);
            }
        }
        previous = root;
    }
    Some((graph, first_root?))
}

pub(crate) fn expand_label_to_graph(
    label: &str,
    external_bond_order_sum: i32,
    atom_charge: i32,
    atom_isotope: Option<u32>,
) -> Option<ExpandedLabelGraph> {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return None;
    }
    if abbreviation_by_symbol(trimmed).is_none() && extra_expansion_smiles(trimmed).is_none() {
        if let Some(el) = element_by_symbol(trimmed) {
            return Some(ExpandedLabelGraph {
                atoms: vec![ExpandedAtom {
                    element: el.symbol,
                    charge: atom_charge,
                    isotope: atom_isotope,
                    aromatic: false,
                    explicit_h: 0,
                    has_explicit_h: false,
                }],
                bonds: Vec::new(),
                root_idx: 0,
            });
        }
    }

    let (mut graph, root_idx) = build_condensed_graph(trimmed, external_bond_order_sum > 0)?;
    graph.kekulize();
    if let Some(root) = graph.atoms.get_mut(root_idx) {
        if atom_charge != 0 {
            root.charge += atom_charge;
        }
        if root.isotope.is_none() {
            root.isotope = atom_isotope;
        }
    }
    Some(ExpandedLabelGraph {
        atoms: graph.atoms,
        bonds: graph.bonds,
        root_idx,
    })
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
    if abbreviation_by_symbol(trimmed).is_some() {
        return Some(1_i32.saturating_add(atom_charge));
    }
    if extra_expansion_smiles(trimmed).is_some() {
        let (mut graph, root_idx) = build_condensed_graph(trimmed, true)?;
        graph.kekulize();
        let root = graph.atoms.get(root_idx)?;
        let total_charge = root.charge.saturating_add(atom_charge);
        let max_v = effective_max_valence(root.element, total_charge)?;
        let internal_bonds: i32 = graph
            .bonds
            .iter()
            .filter(|b| b.a == root_idx || b.b == root_idx)
            .map(|b| b.order.as_i32())
            .sum();
        let exp_h = i32::try_from(root.explicit_h).unwrap_or(i32::MAX);
        return Some(max_v.saturating_sub(internal_bonds).saturating_sub(exp_h));
    }
    if is_element_symbol(trimmed) {
        return effective_max_valence(trimmed, atom_charge);
    }
    let (mut graph, root_idx) = build_condensed_graph(trimmed, true)?;
    graph.kekulize();
    let root = graph.atoms.get(root_idx)?;
    let total_charge = root.charge.saturating_add(atom_charge);
    let max_v = effective_max_valence(root.element, total_charge)?;
    let internal_bonds: i32 = graph
        .bonds
        .iter()
        .filter(|b| b.a == root_idx || b.b == root_idx)
        .map(|b| b.order.as_i32())
        .sum();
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
    if abbreviation_by_symbol(trimmed).is_none()
        && extra_expansion_smiles(trimmed).is_none()
        && is_element_symbol(trimmed)
    {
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

    let (mut graph, root_idx) = build_condensed_graph(trimmed, external_bond_order_sum > 0)?;
    if let Some(root) = graph.atoms.get_mut(root_idx) {
        graph.bond_sum_times_2[root_idx] += external_bond_order_sum * 2;
        if atom_charge != 0 {
            root.charge += atom_charge;
        }
    }
    Some(graph.into_composition())
}

fn component_median_bond_length(atoms: &[&AtomNode], bonds: &[&BondEdge]) -> f64 {
    let by_id: HashMap<AtomId, (f64, f64)> = atoms.iter().map(|a| (a.id, (a.x, a.y))).collect();
    let mut lengths = Vec::with_capacity(bonds.len());
    for b in bonds {
        if let (Some(&(x1, y1)), Some(&(x2, y2))) = (by_id.get(&b.a), by_id.get(&b.b)) {
            let d = (x2 - x1).hypot(y2 - y1);
            if d.is_finite() && d > 1e-4 {
                lengths.push(d);
            }
        }
    }
    if lengths.is_empty() {
        CANONICAL_BOND_LENGTH
    } else {
        lengths.sort_by(f64::total_cmp);
        lengths[lengths.len() / 2]
    }
}

struct ExpandedLayout {
    kept_orig: Vec<usize>,
    positions: Vec<(f64, f64)>,
    kept_bonds: Vec<(usize, usize, BondOrder)>,
}

fn layout_expanded_fragment_offsets(
    expanded: &ExpandedLabelGraph,
    parent_x: f64,
    parent_y: f64,
    out_dir: (f64, f64),
    scale: f64,
) -> ExpandedLayout {
    // Keep all heavy atoms, the root atom itself, and any isotopic hydrogens (2H/3H).
    let mut keep_map: Vec<Option<usize>> = vec![None; expanded.atoms.len()];
    let mut kept_orig_indices = Vec::new();
    for (i, a) in expanded.atoms.iter().enumerate() {
        let keep = i == expanded.root_idx || a.element != "H" || a.isotope.is_some();
        if keep {
            keep_map[i] = Some(kept_orig_indices.len());
            kept_orig_indices.push(i);
        }
    }

    let m = kept_orig_indices.len();
    let mut kept_bonds = Vec::new();
    for b in &expanded.bonds {
        if let (Some(ka), Some(kb)) = (keep_map[b.a], keep_map[b.b]) {
            if ka != kb {
                kept_bonds.push((ka, kb, b.order));
            }
        }
    }

    if m <= 1 {
        return ExpandedLayout {
            kept_orig: kept_orig_indices,
            positions: vec![(parent_x, parent_y); m],
            kept_bonds,
        };
    }

    let root_kept_idx = keep_map[expanded.root_idx].unwrap_or(0);
    let mol = MoleculeId::new("tmp");
    let mut tmp_atoms: Vec<AtomNode> = kept_orig_indices
        .iter()
        .enumerate()
        .map(|(ki, &oi)| {
            let ea = &expanded.atoms[oi];
            AtomNode {
                id: AtomId((ki + 1) as u64),
                x: 0.0,
                y: 0.0,
                element: ea.element.to_owned(),
                label: None,
                charge: ea.charge,
                isotope: ea.isotope,
                molecule_id: mol.clone(),
            }
        })
        .collect();
    let tmp_bonds: Vec<BondEdge> = kept_bonds
        .iter()
        .enumerate()
        .map(|(bi, &(ka, kb, ord))| {
            BondEdge::new(
                BondId((bi + 1) as u64),
                tmp_atoms[ka].id,
                tmp_atoms[kb].id,
                ord,
                BondStereo::None,
                None,
            )
        })
        .collect();
    layout_2d_graph(&mut tmp_atoms, &tmp_bonds, 0.0, 0.0);

    let rx0 = tmp_atoms[root_kept_idx].x;
    let ry0 = tmp_atoms[root_kept_idx].y;
    let mut fx = 0.0;
    let mut fy = 0.0;
    for &(ka, kb, _) in &kept_bonds {
        let nb = if ka == root_kept_idx {
            Some(kb)
        } else if kb == root_kept_idx {
            Some(ka)
        } else {
            None
        };
        if let Some(nb_idx) = nb {
            let dx = tmp_atoms[nb_idx].x - rx0;
            let dy = tmp_atoms[nb_idx].y - ry0;
            let len = dx.hypot(dy);
            if len > 1e-6 {
                fx += dx / len;
                fy += dy / len;
            }
        }
    }
    let frag_ang = if fx.hypot(fy) > 1e-6 {
        fy.atan2(fx)
    } else {
        0.0
    };
    let out_ang = out_dir.1.atan2(out_dir.0);
    let (sin_r, cos_r) = (out_ang - frag_ang).sin_cos();

    let positions = tmp_atoms
        .iter()
        .enumerate()
        .map(|(ki, a)| {
            if ki == root_kept_idx {
                (parent_x, parent_y)
            } else {
                let lx = (a.x - rx0) * scale;
                let ly = (a.y - ry0) * scale;
                (
                    parent_x + lx * cos_r - ly * sin_r,
                    parent_y + lx * sin_r + ly * cos_r,
                )
            }
        })
        .collect();

    ExpandedLayout {
        kept_orig: kept_orig_indices,
        positions,
        kept_bonds,
    }
}

/// Expand all abbreviated/condensed `atom.label` groups (`CO2Et`, `Boc`, `Ph`, `D`, `B(OH)2`,
/// `C2H5`, `13CH3`, etc.) in a connected component into explicit heavy atoms and bonds with
/// clean 2D coordinates, preserving original [`AtomId`] values on attachment vertices and
/// original [`BondId`] values on parent bonds.
#[must_use]
pub fn expand_component_for_export(
    atoms: &[&AtomNode],
    bonds: &[&BondEdge],
) -> (Vec<AtomNode>, Vec<BondEdge>) {
    let mut max_atom_id = atoms.iter().map(|a| a.id.0).max().unwrap_or(0);
    let mut max_bond_id = bonds.iter().map(|b| b.id.0).max().unwrap_or(0);

    let atom_ids: HashSet<AtomId> = atoms.iter().map(|a| a.id).collect();
    let by_id: HashMap<AtomId, &AtomNode> = atoms.iter().map(|a| (a.id, *a)).collect();
    let mut ext_bond_sum: HashMap<AtomId, i32> = HashMap::with_capacity(atoms.len());
    let mut ext_nbrs: HashMap<AtomId, Vec<AtomId>> = HashMap::with_capacity(atoms.len());

    let mut out_bonds: Vec<BondEdge> = Vec::with_capacity(bonds.len());
    for &b in bonds {
        if atom_ids.contains(&b.a) && atom_ids.contains(&b.b) {
            *ext_bond_sum.entry(b.a).or_insert(0) += b.order.as_i32();
            *ext_bond_sum.entry(b.b).or_insert(0) += b.order.as_i32();
            ext_nbrs.entry(b.a).or_default().push(b.b);
            ext_nbrs.entry(b.b).or_default().push(b.a);
            out_bonds.push(b.clone());
        }
    }

    let parent_bl = component_median_bond_length(atoms, bonds);
    let scale = (parent_bl / CANONICAL_BOND_LENGTH).clamp(0.25, 4.0);
    let mut out_atoms: Vec<AtomNode> = Vec::with_capacity(atoms.len());

    for &atom in atoms {
        let raw_label = atom
            .label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let Some(lbl) = raw_label else {
            let mut cloned = atom.clone();
            if cloned.element == "D" {
                cloned.element = "H".to_owned();
                cloned.isotope.get_or_insert(2);
            } else if cloned.element == "T" {
                cloned.element = "H".to_owned();
                cloned.isotope.get_or_insert(3);
            }
            out_atoms.push(cloned);
            continue;
        };

        let used = ext_bond_sum.get(&atom.id).copied().unwrap_or(0);
        let Some(expanded) = expand_label_to_graph(lbl, used, atom.charge, atom.isotope) else {
            out_atoms.push(atom.clone());
            continue;
        };

        let mut ox = 0.0;
        let mut oy = 0.0;
        if let Some(nbrs) = ext_nbrs.get(&atom.id) {
            for nid in nbrs {
                if let Some(nb) = by_id.get(nid) {
                    let dx = atom.x - nb.x;
                    let dy = atom.y - nb.y;
                    let d = dx.hypot(dy);
                    if d > 1e-6 {
                        ox += dx / d;
                        oy += dy / d;
                    }
                }
            }
        }
        let olen = ox.hypot(oy);
        let out_dir = if olen > 1e-6 {
            (ox / olen, oy / olen)
        } else {
            (1.0, 0.0)
        };

        let ExpandedLayout {
            kept_orig,
            positions,
            kept_bonds,
        } = layout_expanded_fragment_offsets(&expanded, atom.x, atom.y, out_dir, scale);

        let mut local_ids: Vec<AtomId> = Vec::with_capacity(kept_orig.len());
        for (ki, &oi) in kept_orig.iter().enumerate() {
            let ea = &expanded.atoms[oi];
            let id = if oi == expanded.root_idx {
                atom.id
            } else {
                max_atom_id += 1;
                AtomId(max_atom_id)
            };
            local_ids.push(id);
            let (px, py) = positions[ki];
            out_atoms.push(AtomNode {
                id,
                x: px,
                y: py,
                element: ea.element.to_owned(),
                label: None,
                charge: ea.charge,
                isotope: ea.isotope,
                molecule_id: atom.molecule_id.clone(),
            });
        }
        for &(ka, kb, ord) in &kept_bonds {
            max_bond_id += 1;
            out_bonds.push(BondEdge::new(
                BondId(max_bond_id),
                local_ids[ka],
                local_ids[kb],
                ord,
                BondStereo::None,
                None,
            ));
        }
    }

    (out_atoms, out_bonds)
}

/// Expand all abbreviated/condensed `atom.label` groups across an entire [`SceneSnapshot`]
/// into explicit atoms and bonds with clean 2D coordinates, preserving original [`AtomId`]s
/// on attachment vertices and original [`BondId`]s on existing bonds.
#[must_use]
pub fn expand_abbreviated_labels_for_export(scene: &SceneSnapshot) -> SceneSnapshot {
    let needs_expansion = scene.atoms.iter().any(|a| {
        a.label.as_deref().is_some_and(|s| !s.trim().is_empty())
            || a.element == "D"
            || a.element == "T"
    });
    if !needs_expansion {
        return scene.clone();
    }

    let atom_refs: Vec<&AtomNode> = scene.atoms.iter().collect();
    let bond_refs: Vec<&BondEdge> = scene.bonds.iter().collect();
    let (atoms, bonds) = expand_component_for_export(&atom_refs, &bond_refs);
    let next_atom_id = atoms
        .iter()
        .map(|a| a.id.0)
        .max()
        .unwrap_or(0)
        .saturating_add(1)
        .max(scene.next_atom_id);
    let next_bond_id = bonds
        .iter()
        .map(|b| b.id.0)
        .max()
        .unwrap_or(0)
        .saturating_add(1)
        .max(scene.next_bond_id);

    SceneSnapshot {
        atoms,
        bonds,
        arrows: scene.arrows.clone(),
        texts: scene.texts.clone(),
        molecule_safety: scene.molecule_safety.clone(),
        rects: scene.rects.clone(),
        next_atom_id,
        next_bond_id,
        next_molecule_seq: scene.next_molecule_seq,
    }
}
