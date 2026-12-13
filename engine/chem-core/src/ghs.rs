//! GHS hazard pictogram derivation, H-code statements, and tooltip formatting
//! ported from SnapChem 0.33.1 (`CASLookup.service.ts` & `ghs_pictogram.rs`).

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Structured GHS safety metadata attached to a molecule or derived from H-codes/metadata.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhsSafetyData {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ghs_labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub h_codes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signal_word: Option<String>,
}

/// Return all numeric H-codes embedded inside a raw string such as `"H225"` or `"H302+H312"`.
fn extract_h_numbers(raw: &str) -> Vec<u32> {
    let bytes = raw.as_bytes();
    let mut nums = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'H' || bytes[i] == b'h' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if end > start {
                if let Ok(num) = raw[start..end].parse::<u32>() {
                    nums.push(num);
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    nums
}

fn h_ranges(ghs: &str) -> &'static [(u32, u32)] {
    match ghs {
        "GHS01" => &[(200, 205), (240, 241)],
        "GHS02" => &[(220, 228), (241, 242), (250, 252), (260, 261)],
        "GHS03" => &[(270, 272)],
        "GHS04" => &[(280, 284)],
        "GHS05" => &[(290, 290), (314, 314), (318, 318)],
        "GHS06" => &[(300, 301), (310, 311), (330, 331)],
        "GHS07" => &[
            (302, 302),
            (312, 312),
            (315, 315),
            (317, 317),
            (319, 319),
            (332, 332),
            (335, 336),
        ],
        "GHS08" => &[
            (304, 304),
            (334, 334),
            (340, 341),
            (350, 351),
            (360, 361),
            (370, 373),
        ],
        "GHS09" => &[(400, 401), (410, 413), (420, 420)],
        _ => &[],
    }
}

/// Derive sorted, deduplicated GHS pictogram codes (`GHS01`–`GHS09`) from H-codes.
/// Matches `deriveGHSPictograms` in `CASLookup.service.ts`.
#[must_use]
pub fn derive_ghs_pictograms(h_codes: &[String]) -> Vec<String> {
    if h_codes.is_empty() {
        return Vec::new();
    }
    let mut pictograms = BTreeSet::new();
    for code in h_codes {
        for num in extract_h_numbers(code) {
            if (200..=205).contains(&num) || num == 240 || num == 241 {
                pictograms.insert("GHS01");
            }
            if (220..=228).contains(&num)
                || num == 241
                || num == 242
                || (250..=252).contains(&num)
                || num == 260
                || num == 261
            {
                pictograms.insert("GHS02");
            }
            if (270..=272).contains(&num) {
                pictograms.insert("GHS03");
            }
            if (280..=284).contains(&num) {
                pictograms.insert("GHS04");
            }
            if matches!(num, 290 | 314 | 318) {
                pictograms.insert("GHS05");
            }
            if matches!(num, 300 | 301 | 310 | 311 | 330 | 331) {
                pictograms.insert("GHS06");
            }
            if matches!(num, 302 | 312 | 315 | 317 | 319 | 332 | 335 | 336) {
                pictograms.insert("GHS07");
            }
            if matches!(num, 304 | 334 | 340 | 341 | 350 | 351 | 360 | 361)
                || (370..=373).contains(&num)
            {
                pictograms.insert("GHS08");
            }
            if matches!(num, 400 | 401 | 420) || (410..=413).contains(&num) {
                pictograms.insert("GHS09");
            }
        }
    }
    pictograms.into_iter().map(str::to_owned).collect()
}

/// Derive GHS signal word (`"Danger"` or `"Warning"`) from H-codes.
#[must_use]
pub fn derive_signal_word(h_codes: &[String]) -> Option<String> {
    if h_codes.is_empty() {
        return None;
    }
    for code in h_codes {
        for num in extract_h_numbers(code) {
            if (200..=205).contains(&num)
                || (220..=225).contains(&num)
                || (240..=242).contains(&num)
                || (250..=252).contains(&num)
                || matches!(
                    num,
                    260 | 261
                        | 270
                        | 271
                        | 290
                        | 300
                        | 301
                        | 304
                        | 310
                        | 311
                        | 314
                        | 318
                        | 330
                        | 331
                        | 334
                        | 340
                        | 350
                        | 360
                        | 370
                        | 372
                )
            {
                return Some("Danger".to_owned());
            }
        }
    }
    Some("Warning".to_owned())
}

/// Return human-readable category label for a GHS pictogram code (`GHS01`–`GHS09`).
#[must_use]
pub fn ghs_label(code: &str) -> &str {
    match code {
        "GHS01" => "Explosive",
        "GHS02" => "Flammable",
        "GHS03" => "Oxidizer",
        "GHS04" => "Compressed Gas",
        "GHS05" => "Corrosive",
        "GHS06" => "Toxic",
        "GHS07" => "Irritant",
        "GHS08" => "Health Hazard",
        "GHS09" => "Environmental",
        _ => code,
    }
}

/// Return official GHS hazard statement text for an H-code (`H200`–`H420`).
#[must_use]
pub fn h_statement(code: &str) -> Option<&'static str> {
    let normalized = code.trim();
    Some(match normalized {
        "H200" => "Unstable explosive",
        "H201" => "Explosive; mass explosion hazard",
        "H202" => "Explosive; severe projection hazard",
        "H203" => "Explosive; fire, blast or projection hazard",
        "H204" => "Fire or projection hazard",
        "H205" => "May mass explode in fire",
        "H220" => "Extremely flammable gas",
        "H221" => "Flammable gas",
        "H222" => "Extremely flammable aerosol",
        "H223" => "Flammable aerosol",
        "H224" => "Extremely flammable liquid and vapor",
        "H225" => "Highly flammable liquid and vapor",
        "H226" => "Flammable liquid and vapor",
        "H227" => "Combustible liquid",
        "H228" => "Flammable solid",
        "H240" => "Heating may cause an explosion",
        "H241" => "Heating may cause a fire or explosion",
        "H242" => "Heating may cause a fire",
        "H250" => "Catches fire spontaneously if exposed to air",
        "H251" => "Self-heating; may catch fire",
        "H252" => "Self-heating in large quantities; may catch fire",
        "H260" => "In contact with water releases flammable gases which may ignite spontaneously",
        "H261" => "In contact with water releases flammable gas",
        "H270" => "May cause or intensify fire; oxidizer",
        "H271" => "May cause fire or explosion; strong oxidizer",
        "H272" => "May intensify fire; oxidizer",
        "H280" => "Contains gas under pressure; may explode if heated",
        "H281" => "Contains refrigerated gas; may cause cryogenic burns or injury",
        "H282" => "Extremely flammable chemical under pressure",
        "H283" => "Flammable chemical under pressure",
        "H284" => "Chemical under pressure",
        "H290" => "May be corrosive to metals",
        "H300" => "Fatal if swallowed",
        "H301" => "Toxic if swallowed",
        "H302" => "Harmful if swallowed",
        "H303" => "May be harmful if swallowed",
        "H304" => "May be fatal if swallowed and enters airways",
        "H305" => "May be harmful if swallowed and enters airways",
        "H310" => "Fatal in contact with skin",
        "H311" => "Toxic in contact with skin",
        "H312" => "Harmful in contact with skin",
        "H313" => "May be harmful in contact with skin",
        "H314" => "Causes severe skin burns and eye damage",
        "H315" => "Causes skin irritation",
        "H316" => "Causes mild skin irritation",
        "H317" => "May cause an allergic skin reaction",
        "H318" => "Causes serious eye damage",
        "H319" => "Causes serious eye irritation",
        "H320" => "Causes eye irritation",
        "H330" => "Fatal if inhaled",
        "H331" => "Toxic if inhaled",
        "H332" => "Harmful if inhaled",
        "H333" => "May be harmful if inhaled",
        "H334" => "May cause allergy or asthma symptoms or breathing difficulties if inhaled",
        "H335" => "May cause respiratory irritation",
        "H336" => "May cause drowsiness or dizziness",
        "H340" => "May cause genetic defects",
        "H341" => "Suspected of causing genetic defects",
        "H350" => "May cause cancer",
        "H351" => "Suspected of causing cancer",
        "H360" => "May damage fertility or the unborn child",
        "H361" => "Suspected of damaging fertility or the unborn child",
        "H362" => "May cause harm to breast-fed children",
        "H370" => "Causes damage to organs",
        "H371" => "May cause damage to organs",
        "H372" => "Causes damage to organs through prolonged or repeated exposure",
        "H373" => "May cause damage to organs through prolonged or repeated exposure",
        "H400" => "Very toxic to aquatic life",
        "H401" => "Toxic to aquatic life",
        "H402" => "Harmful to aquatic life",
        "H410" => "Very toxic to aquatic life with long lasting effects",
        "H411" => "Toxic to aquatic life with long lasting effects",
        "H412" => "Harmful to aquatic life with long lasting effects",
        "H413" => "May cause long lasting harmful effects to aquatic life",
        "H420" => "Harms public health and the environment by destroying ozone",
        _ => return None,
    })
}

/// Format tooltip text for one GHS pictogram given associated H-codes, falling back to [`ghs_label`].
#[must_use]
pub fn ghs_tooltip(ghs_code: &str, h_codes: &[String]) -> String {
    let ranges = h_ranges(ghs_code);
    if h_codes.is_empty() || ranges.is_empty() {
        return ghs_label(ghs_code).to_owned();
    }
    let mut matched: Vec<&'static str> = Vec::new();
    for raw in h_codes {
        for num in extract_h_numbers(raw) {
            if ranges.iter().any(|&(lo, hi)| num >= lo && num <= hi) {
                let single_code = format!("H{num}");
                if let Some(stmt) = h_statement(&single_code) {
                    if !matched.contains(&stmt) {
                        matched.push(stmt);
                    }
                }
            }
        }
    }
    if matched.is_empty() {
        ghs_label(ghs_code).to_owned()
    } else {
        matched.join("; ")
    }
}

struct CommonGhsEntry {
    names: &'static [&'static str],
    smiles: &'static [&'static str],
    h_codes: &'static [&'static str],
}

static COMMON_GHS_COMPOUNDS: &[CommonGhsEntry] = &[
    CommonGhsEntry {
        names: &["benzene"],
        smiles: &["c1ccccc1", "C1=CC=CC=C1"],
        h_codes: &["H225", "H304", "H315", "H319", "H340", "H350", "H372"],
    },
    CommonGhsEntry {
        names: &["toluene"],
        smiles: &["Cc1ccccc1", "c1ccccc1C"],
        h_codes: &["H225", "H304", "H315", "H336", "H361", "H373"],
    },
    CommonGhsEntry {
        names: &["indole"],
        smiles: &["c1ccc2[nH]ccc2c1", "c1ccc2c(c1)cc[nH]2"],
        h_codes: &["H302", "H311", "H318", "H400"],
    },
    CommonGhsEntry {
        names: &["pyridine"],
        smiles: &["c1ccncc1"],
        h_codes: &["H225", "H302", "H312", "H332"],
    },
    CommonGhsEntry {
        names: &["phenol"],
        smiles: &["Oc1ccccc1", "c1ccc(O)cc1"],
        h_codes: &["H301", "H311", "H314", "H331", "H341", "H373"],
    },
    CommonGhsEntry {
        names: &["aniline"],
        smiles: &["Nc1ccccc1", "c1ccc(N)cc1"],
        h_codes: &[
            "H301", "H311", "H317", "H318", "H331", "H341", "H351", "H372", "H400",
        ],
    },
    CommonGhsEntry {
        names: &["4-aminophenol"],
        smiles: &["Nc1ccc(O)cc1", "Oc1ccc(N)cc1"],
        h_codes: &["H302", "H332", "H341", "H373", "H410"],
    },
    CommonGhsEntry {
        names: &["chlorobenzene"],
        smiles: &["Clc1ccccc1", "c1ccc(Cl)cc1"],
        h_codes: &["H226", "H315", "H332", "H411"],
    },
    CommonGhsEntry {
        names: &["naphthalene"],
        smiles: &["c1ccc2ccccc2c1"],
        h_codes: &["H228", "H302", "H351", "H410"],
    },
    CommonGhsEntry {
        names: &["cyclohexane"],
        smiles: &["C1CCCCC1"],
        h_codes: &["H225", "H304", "H315", "H336", "H410"],
    },
    CommonGhsEntry {
        names: &["methanol"],
        smiles: &["CO"],
        h_codes: &["H225", "H301", "H311", "H331", "H370"],
    },
    CommonGhsEntry {
        names: &["ethanol"],
        smiles: &["CCO", "OCC"],
        h_codes: &["H225", "H319"],
    },
    CommonGhsEntry {
        names: &["ethane"],
        smiles: &["CC"],
        h_codes: &["H220", "H280"],
    },
    CommonGhsEntry {
        names: &["propane"],
        smiles: &["CCC"],
        h_codes: &["H220", "H280"],
    },
    CommonGhsEntry {
        names: &["tetrahydrofuran", "thf"],
        smiles: &["C1CCOC1", "O1CCCC1"],
        h_codes: &["H225", "H302", "H319", "H335", "H351"],
    },
    CommonGhsEntry {
        names: &["dichloromethane", "dcm"],
        smiles: &["ClCCl", "C(Cl)Cl"],
        h_codes: &["H315", "H319", "H336", "H351"],
    },
    CommonGhsEntry {
        names: &["chloroform"],
        smiles: &["ClC(Cl)Cl", "C(Cl)(Cl)Cl"],
        h_codes: &[
            "H302", "H315", "H319", "H331", "H336", "H351", "H361", "H372",
        ],
    },
    CommonGhsEntry {
        names: &["acetone"],
        smiles: &["CC(=O)C", "CC(C)=O"],
        h_codes: &["H225", "H319", "H336"],
    },
    CommonGhsEntry {
        names: &["acetonitrile"],
        smiles: &["CC#N", "N#CC"],
        h_codes: &["H225", "H302", "H312", "H319", "H332"],
    },
    CommonGhsEntry {
        names: &["acetic acid"],
        smiles: &["CC(=O)O", "CC(O)=O"],
        h_codes: &["H226", "H314"],
    },
    CommonGhsEntry {
        names: &["diethyl ether"],
        smiles: &["CCOCC"],
        h_codes: &["H224", "H302", "H336"],
    },
    CommonGhsEntry {
        names: &["hexane"],
        smiles: &["CCCCCC"],
        h_codes: &["H225", "H304", "H315", "H336", "H361", "H373", "H411"],
    },
    CommonGhsEntry {
        names: &["dimethylformamide", "dmf"],
        smiles: &["CN(C)C=O"],
        h_codes: &["H226", "H312", "H319", "H332", "H360"],
    },
];

/// Derive [`GhsSafetyData`] from explicit H-codes or chemical identity metadata (`smiles`, `name`).
#[must_use]
pub fn derive_ghs_from_metadata(
    smiles: Option<&str>,
    _formula: Option<&str>,
    name: Option<&str>,
    explicit_h_codes: &[String],
) -> GhsSafetyData {
    let h_codes: Vec<String> = if !explicit_h_codes.is_empty() {
        explicit_h_codes
            .iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect()
    } else {
        let smi_trim = smiles.map(str::trim).filter(|s| !s.is_empty());
        let name_low = name
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        let matched = COMMON_GHS_COMPOUNDS.iter().find(|entry| {
            smi_trim.is_some_and(|s| entry.smiles.contains(&s))
                || name_low
                    .as_deref()
                    .is_some_and(|n| entry.names.contains(&n))
        });
        match matched {
            Some(entry) => entry.h_codes.iter().map(|s| (*s).to_owned()).collect(),
            None => Vec::new(),
        }
    };

    let ghs_labels = derive_ghs_pictograms(&h_codes);
    let signal_word = derive_signal_word(&h_codes);
    GhsSafetyData {
        ghs_labels,
        h_codes,
        signal_word,
    }
}
