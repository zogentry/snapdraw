//! Complete ELN stoichiometry & reaction protocol model with validated physical
//! unit newtypes, decimal input preservation, multi-page isolation, 1:1 molar
//! yield, and larger-fragment row inheritance across splits/merges/undo.

use crate::elements::element_by_symbol;
use crate::ghs::{
    derive_ghs_from_metadata, derive_ghs_pictograms, derive_signal_word, GhsSafetyData,
};
use crate::model::{ArrowKind, CoreError, MoleculeId, SceneSnapshot};
use crate::scene::{compute_scene_component_properties, reconcile_fragment_ownership};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

// ---------- Validated Physical Unit Newtypes ----------

macro_rules! define_unit_newtype {
    ($name:ident, $doc:expr, $unit:expr, $allow_zero:expr, $err_msg:expr) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(f64);

        impl $name {
            pub fn new(value: f64) -> Result<Self, CoreError> {
                let valid = if $allow_zero {
                    value.is_finite() && value >= 0.0
                } else {
                    value.is_finite() && value > 0.0
                };
                if valid {
                    Ok(Self(value))
                } else {
                    Err(CoreError::InvalidRange($err_msg.to_owned()))
                }
            }

            #[must_use]
            pub const fn get(self) -> f64 {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{} {}", self.0, $unit)
            }
        }
    };
}

define_unit_newtype!(
    Milligrams,
    "Nonnegative finite mass in milligrams (mg).",
    "mg",
    true,
    "Mass must be a finite nonnegative number of milligrams."
);

define_unit_newtype!(
    Milliliters,
    "Nonnegative finite volume in milliliters (mL).",
    "mL",
    true,
    "Volume must be a finite nonnegative number of milliliters."
);

define_unit_newtype!(
    Molar,
    "Strictly positive finite molarity in mol/L (M).",
    "M",
    false,
    "Concentration must be a finite positive molarity."
);

define_unit_newtype!(
    GramsPerMl,
    "Strictly positive finite liquid density in g/mL.",
    "g/mL",
    false,
    "Density must be a finite positive number in g/mL."
);

define_unit_newtype!(
    GramsPerMol,
    "Strictly positive finite molar mass in g/mol.",
    "g/mol",
    false,
    "Molecular weight must be a finite positive number in g/mol."
);

define_unit_newtype!(
    Millimoles,
    "Nonnegative finite molar amount in millimoles (mmol).",
    "mmol",
    true,
    "Amount must be a finite nonnegative number of millimoles."
);

// ---------- Roles, Bases & Inputs ----------

/// Reagent role in the experiment stoichiometry table.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExperimentRole {
    #[default]
    #[serde(rename = "none", alias = "unassigned")]
    Unassigned,
    Starting,
    Reagent,
    Catalyst,
    Solvent,
    Product,
}

impl ExperimentRole {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unassigned => "none",
            Self::Starting => "starting",
            Self::Reagent => "reagent",
            Self::Catalyst => "catalyst",
            Self::Solvent => "solvent",
            Self::Product => "product",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, CoreError> {
        match raw.trim() {
            "none" | "unassigned" => Ok(Self::Unassigned),
            "starting" => Ok(Self::Starting),
            "reagent" => Ok(Self::Reagent),
            "catalyst" => Ok(Self::Catalyst),
            "solvent" => Ok(Self::Solvent),
            "product" => Ok(Self::Product),
            other => Err(CoreError::InvalidInput(format!(
                "Unknown experiment role \"{other}\"."
            ))),
        }
    }
}

/// Active measurement or planning basis for a reagent row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QuantityBasis {
    #[default]
    #[serde(rename = "weighed", alias = "weighedMass")]
    WeighedMass,
    #[serde(rename = "stock", alias = "stockSolution")]
    StockSolution,
    #[serde(rename = "liquid", alias = "neatLiquid")]
    NeatLiquid,
    #[serde(rename = "equiv", alias = "targetEquiv")]
    TargetEquiv,
}

impl QuantityBasis {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WeighedMass => "weighed",
            Self::StockSolution => "stock",
            Self::NeatLiquid => "liquid",
            Self::TargetEquiv => "equiv",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, CoreError> {
        match raw.trim() {
            "weighed" | "weighedMass" => Ok(Self::WeighedMass),
            "stock" | "stockSolution" => Ok(Self::StockSolution),
            "liquid" | "neatLiquid" => Ok(Self::NeatLiquid),
            "equiv" | "targetEquiv" => Ok(Self::TargetEquiv),
            other => Err(CoreError::InvalidInput(format!(
                "Unknown quantity basis \"{other}\"."
            ))),
        }
    }
}

/// Stored inputs across all measurement bases plus exact user-entered decimal strings.
/// Switching `basis` never discards measurements stored under other bases.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuantityInputs {
    pub basis: QuantityBasis,
    pub weighed_mass: Option<Milligrams>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weighed_mass_raw: Option<String>,
    pub stock_volume: Option<Milliliters>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_volume_raw: Option<String>,
    pub concentration: Option<Molar>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concentration_raw: Option<String>,
    pub liquid_volume: Option<Milliliters>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub liquid_volume_raw: Option<String>,
    pub density: Option<GramsPerMl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub density_raw: Option<String>,
    pub target_equiv: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_equiv_raw: Option<String>,
}

impl QuantityInputs {
    fn direct_mmol(&self, weight: Option<GramsPerMol>) -> Option<Millimoles> {
        match self.basis {
            QuantityBasis::WeighedMass => {
                let mass = self.weighed_mass?.get();
                let mw = weight?.get();
                let mmol = mass / mw;
                mmol.is_finite().then_some(Millimoles(mmol))
            }
            QuantityBasis::StockSolution => {
                let vol = self.stock_volume?.get();
                let conc = self.concentration?.get();
                let mmol = vol * conc;
                mmol.is_finite().then_some(Millimoles(mmol))
            }
            QuantityBasis::NeatLiquid => {
                let vol = self.liquid_volume?.get();
                let dens = self.density?.get();
                let mw = weight?.get();
                let mass = vol * dens * 1000.0;
                let mmol = mass / mw;
                mmol.is_finite().then_some(Millimoles(mmol))
            }
            QuantityBasis::TargetEquiv => None,
        }
    }

    fn resolved_mmol(
        &self,
        role: ExperimentRole,
        weight: Option<GramsPerMol>,
        limiting_mmol: Option<Millimoles>,
        row_coeff: f64,
        limiting_coeff: f64,
    ) -> Option<Millimoles> {
        match self.basis {
            QuantityBasis::TargetEquiv => {
                if role == ExperimentRole::Starting {
                    return None;
                }
                let eq = self.target_equiv?;
                let lim = limiting_mmol?.get();
                if lim <= 0.0
                    || !row_coeff.is_finite()
                    || row_coeff <= 0.0
                    || !limiting_coeff.is_finite()
                    || limiting_coeff <= 0.0
                {
                    return None;
                }
                let reaction_extent_mmol = lim / limiting_coeff;
                let mmol = reaction_extent_mmol * row_coeff * eq;
                (mmol.is_finite() && mmol >= 0.0).then_some(Millimoles(mmol))
            }
            _ => self.direct_mmol(weight),
        }
    }

    fn resolved_mass_mg(
        &self,
        role: ExperimentRole,
        weight: Option<GramsPerMol>,
        limiting_mmol: Option<Millimoles>,
        row_coeff: f64,
        limiting_coeff: f64,
    ) -> Option<Milligrams> {
        match self.basis {
            QuantityBasis::WeighedMass => self.weighed_mass,
            QuantityBasis::NeatLiquid => {
                let mass = self.liquid_volume?.get() * self.density?.get() * 1000.0;
                (mass.is_finite() && mass >= 0.0).then_some(Milligrams(mass))
            }
            QuantityBasis::StockSolution | QuantityBasis::TargetEquiv => {
                let mmol = self
                    .resolved_mmol(role, weight, limiting_mmol, row_coeff, limiting_coeff)?
                    .get();
                let mw = weight?.get();
                let mass = mmol * mw;
                (mass.is_finite() && mass >= 0.0).then_some(Milligrams(mass))
            }
        }
    }

    fn resolved_volume_ml(
        &self,
        role: ExperimentRole,
        weight: Option<GramsPerMol>,
        limiting_mmol: Option<Millimoles>,
        row_coeff: f64,
        limiting_coeff: f64,
    ) -> Option<Milliliters> {
        match self.basis {
            QuantityBasis::WeighedMass => {
                let mass = self.weighed_mass?.get();
                let dens = self.density?.get();
                let vol = mass / (dens * 1000.0);
                (vol.is_finite() && vol >= 0.0).then_some(Milliliters(vol))
            }
            QuantityBasis::StockSolution => self.stock_volume,
            QuantityBasis::NeatLiquid => self.liquid_volume,
            QuantityBasis::TargetEquiv => {
                let mmol = self
                    .resolved_mmol(role, weight, limiting_mmol, row_coeff, limiting_coeff)?
                    .get();
                if let Some(conc) = self.concentration {
                    let vol = mmol / conc.get();
                    return (vol.is_finite() && vol >= 0.0).then_some(Milliliters(vol));
                }
                if let (Some(dens), Some(mw)) = (self.density, weight) {
                    let vol = (mmol * mw.get()) / (dens.get() * 1000.0);
                    return (vol.is_finite() && vol >= 0.0).then_some(Milliliters(vol));
                }
                None
            }
        }
    }
}

// ---------- Protocol Document ----------

/// Reaction condition metadata attached to an experiment page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReactionConditions {
    pub solvent: String,
    pub concentration: String,
    pub volume: String,
    pub time: String,
    pub temperature: String,
    pub atmosphere: String,
}

/// Structured ELN protocol text and conditions owned by an experiment page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProtocolDocument {
    pub title: String,
    pub procedure: String,
    pub conditions: ReactionConditions,
    pub observations: String,
    #[serde(default)]
    pub date: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reagent_refs: Vec<String>,
}

/// Canonical order of structured ELN protocol sections matching TS `0.33.1`.
pub const PROTOCOL_SECTION_ORDER: [&str; 4] = ["Setup", "Reaction", "Workup", "Purification"];

/// Line diff classification for git-style protocol change comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffLineKind {
    Unchanged,
    Added,
    Removed,
}

/// One line in a computed protocol diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtocolDiffLine {
    pub kind: DiffLineKind,
    pub old_line: Option<usize>,
    pub new_line: Option<usize>,
    pub text: String,
}

/// Complete LCS line diff summary between previous signed text and current text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtocolDiffSummary {
    pub lines: Vec<ProtocolDiffLine>,
    pub added: usize,
    pub removed: usize,
}

/// Normalizes a section name into one of [`PROTOCOL_SECTION_ORDER`], preserving custom fallback titles.
fn canonical_section_label(section: &str) -> String {
    let trimmed = section.trim();
    for &known in &PROTOCOL_SECTION_ORDER {
        if trimmed.eq_ignore_ascii_case(known) {
            return known.to_owned();
        }
    }
    trimmed.to_owned()
}

/// Finds `(header_byte_start, after_header_newline, section_content_end, max_step_num)` for `**Section**`.
fn locate_protocol_section(content: &str, section: &str) -> Option<(usize, usize, usize, usize)> {
    let needle = format!("**{}**", section.to_ascii_lowercase());
    let lower = content.to_ascii_lowercase();
    let mut scan_start = 0usize;
    let mut header_start = None;
    while let Some(rel) = lower[scan_start..].find(&needle) {
        let abs = scan_start + rel;
        let line_ok = abs == 0 || content.as_bytes()[abs - 1] == b'\n';
        let after = abs + needle.len();
        let tail_ok = after == content.len()
            || matches!(content.as_bytes()[after], b'\n' | b'\r' | b' ' | b'\t');
        if line_ok && tail_ok {
            header_start = Some(abs);
            break;
        }
        scan_start = after;
    }
    let h_start = header_start?;
    let h_end = match content[h_start..].find('\n') {
        Some(rel) => h_start + rel + 1,
        None => content.len(),
    };

    let mut content_end = content.len();
    for &other in &PROTOCOL_SECTION_ORDER {
        if other.eq_ignore_ascii_case(section) {
            continue;
        }
        let other_needle = format!("\n**{}**", other.to_ascii_lowercase());
        if let Some(rel) = lower[h_end..].find(&other_needle) {
            let abs = h_end + rel + 1;
            if abs < content_end {
                content_end = abs;
            }
        }
    }

    let mut max_num = 0usize;
    for line in content[h_end..content_end].lines() {
        let t = line.trim_start();
        if let Some((num_part, _rest)) = t.split_once(". ") {
            if !num_part.is_empty() && num_part.bytes().all(|b| b.is_ascii_digit()) {
                if let Ok(n) = num_part.parse::<usize>() {
                    max_num = max_num.max(n);
                }
            }
        }
    }

    Some((h_start, h_end, content_end, max_num))
}

/// Inserts or appends a numbered step inside canonical `**Setup**` / `**Reaction**` /
/// `**Workup**` / `**Purification**` sections matching TS `ProtocolEditorV2.tsx`.
#[must_use]
pub fn insert_into_protocol_section(content: &str, section: &str, text: &str) -> String {
    let label = canonical_section_label(section);
    if label.is_empty() {
        return content.to_owned();
    }
    let clean_text = text.trim_matches('\r');

    if let Some((_h_start, _h_end, content_end, max_num)) = locate_protocol_section(content, &label)
    {
        let next_num = max_num + 1;
        let item_line = if clean_text.is_empty() {
            format!("{next_num}. ")
        } else {
            format!("{next_num}. {clean_text}")
        };
        let before_trimmed = content[..content_end].trim_end_matches('\n');
        let after_trimmed = content[content_end..].trim_start_matches('\n');
        let mut out = String::new();
        out.push_str(before_trimmed);
        out.push('\n');
        out.push_str(&item_line);
        if after_trimmed.is_empty() {
            if !clean_text.is_empty() {
                out.push('\n');
            }
        } else {
            out.push_str("\n\n");
            out.push_str(after_trimmed);
        }
        return out;
    }

    // Section does not exist yet: insert in canonical order before any later section.
    let target_idx = PROTOCOL_SECTION_ORDER
        .iter()
        .position(|s| s.eq_ignore_ascii_case(&label));
    let mut insert_at = content.len();
    if let Some(idx) = target_idx {
        for &later in &PROTOCOL_SECTION_ORDER[idx + 1..] {
            if let Some((later_start, _, _, _)) = locate_protocol_section(content, later) {
                if later_start < insert_at {
                    insert_at = later_start;
                }
            }
        }
    }

    let block = if clean_text.is_empty() {
        format!("**{label}**\n1. ")
    } else {
        format!("**{label}**\n1. {clean_text}")
    };
    let before = content[..insert_at].trim_end_matches('\n');
    let after = content[insert_at..].trim_start_matches('\n');
    let mut out = String::new();
    if !before.is_empty() {
        out.push_str(before);
        out.push_str("\n\n");
    }
    out.push_str(&block);
    if !after.is_empty() {
        out.push_str("\n\n");
        out.push_str(after);
    } else if !clean_text.is_empty() {
        out.push('\n');
    }
    out
}

/// Formats an inline reagent chip token string for insertion into protocol notes.
#[must_use]
pub fn format_reagent_chip_text(
    name: &str,
    equiv: Option<&str>,
    amount: Option<&str>,
    mmol: Option<&str>,
) -> String {
    let base = {
        let t = name.trim();
        if t.is_empty() {
            "Reagent"
        } else {
            t
        }
    };
    let mut details = Vec::new();
    if let Some(a) = amount.map(str::trim).filter(|s| !s.is_empty() && *s != "-") {
        details.push(a.to_owned());
    }
    if let Some(m) = mmol.map(str::trim).filter(|s| !s.is_empty() && *s != "-") {
        let formatted = if m.contains("mmol") || m.contains("mol") {
            m.to_owned()
        } else {
            format!("{m} mmol")
        };
        details.push(formatted);
    }
    if let Some(e) = equiv.map(str::trim).filter(|s| !s.is_empty() && *s != "-") {
        let formatted = if e.contains("equiv") || e.ends_with('%') {
            e.to_owned()
        } else {
            format!("{e} equiv")
        };
        details.push(formatted);
    }
    if details.is_empty() {
        base.to_owned()
    } else {
        format!("{base} ({})", details.join(", "))
    }
}

/// Computes a deterministic git-style LCS line diff between `old_text` and `new_text`.
#[must_use]
pub fn compute_line_diff(old_text: &str, new_text: &str) -> ProtocolDiffSummary {
    let old_lines: Vec<&str> = if old_text.is_empty() {
        Vec::new()
    } else {
        old_text.lines().collect()
    };
    let new_lines: Vec<&str> = if new_text.is_empty() {
        Vec::new()
    } else {
        new_text.lines().collect()
    };

    let n = old_lines.len();
    let m = new_lines.len();
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if old_lines[i] == new_lines[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }

    let mut lines = Vec::new();
    let mut added = 0usize;
    let mut removed = 0usize;
    let mut i = 0usize;
    let mut j = 0usize;
    while i < n && j < m {
        if old_lines[i] == new_lines[j] {
            lines.push(ProtocolDiffLine {
                kind: DiffLineKind::Unchanged,
                old_line: Some(i + 1),
                new_line: Some(j + 1),
                text: old_lines[i].to_owned(),
            });
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            removed += 1;
            lines.push(ProtocolDiffLine {
                kind: DiffLineKind::Removed,
                old_line: Some(i + 1),
                new_line: None,
                text: old_lines[i].to_owned(),
            });
            i += 1;
        } else {
            added += 1;
            lines.push(ProtocolDiffLine {
                kind: DiffLineKind::Added,
                old_line: None,
                new_line: Some(j + 1),
                text: new_lines[j].to_owned(),
            });
            j += 1;
        }
    }
    while i < n {
        removed += 1;
        lines.push(ProtocolDiffLine {
            kind: DiffLineKind::Removed,
            old_line: Some(i + 1),
            new_line: None,
            text: old_lines[i].to_owned(),
        });
        i += 1;
    }
    while j < m {
        added += 1;
        lines.push(ProtocolDiffLine {
            kind: DiffLineKind::Added,
            old_line: None,
            new_line: Some(j + 1),
            text: new_lines[j].to_owned(),
        });
        j += 1;
    }

    ProtocolDiffSummary {
        lines,
        added,
        removed,
    }
}

impl ProtocolDocument {
    /// Compute reaction solvent volume (mL, formatted to 1 decimal place) from limiting mmol
    /// and `conditions.concentration` (M).
    #[must_use]
    pub fn calculate_solvent_volume(&self, limiting_mmol: Option<Millimoles>) -> Option<String> {
        let lim = limiting_mmol?.get();
        let conc: f64 = self.conditions.concentration.trim().parse().ok()?;
        if lim > 0.0 && conc.is_finite() && conc > 0.0 {
            Some(format!("{:.1}", lim / conc))
        } else {
            None
        }
    }

    /// Compute reaction concentration (M, formatted to 2 decimal places) from limiting mmol
    /// and `conditions.volume` (mL).
    #[must_use]
    pub fn calculate_solvent_concentration(
        &self,
        limiting_mmol: Option<Millimoles>,
    ) -> Option<String> {
        let lim = limiting_mmol?.get();
        let vol: f64 = self.conditions.volume.trim().parse().ok()?;
        if lim > 0.0 && vol.is_finite() && vol > 0.0 {
            Some(format!("{:.2}", lim / vol))
        } else {
            None
        }
    }
}

/// Autocomplete suggestion entry for reaction protocol drafting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtocolCompletion {
    pub label: String,
    pub insert_text: String,
    pub category: String,
}

const PROTOCOL_COMPLETION_UNITS: [&str; 8] = ["mg", "g", "mmol", "mL", "equiv", "°C", "h", "min"];

const PROTOCOL_COMPLETION_PHRASES: [&str; 9] = [
    "stirred at rt under N2",
    "heated at reflux",
    "cooled to 0 °C",
    "quenched with sat. aq. NH4Cl",
    "extracted with EtOAc",
    "washed with brine",
    "dried over Na2SO4",
    "concentrated in vacuo",
    "purified by flash column chromatography",
];

fn extract_protocol_trailing_token(input_prefix: &str) -> Option<&str> {
    let segment = input_prefix
        .rsplit(|c: char| {
            c.is_whitespace()
                || matches!(
                    c,
                    ',' | ';'
                        | ':'
                        | '.'
                        | '!'
                        | '?'
                        | ')'
                        | ']'
                        | '}'
                        | '"'
                        | '\''
                        | '\\'
                        | '<'
                        | '>'
                        | '='
                        | '*'
                        | '|'
                )
        })
        .next()
        .unwrap_or("");
    if segment.is_empty() {
        return None;
    }
    if segment.starts_with('/') || segment.starts_with('@') {
        return Some(segment);
    }
    if let Some(pos) = segment.rfind(['(', '[', '{']) {
        let after = &segment[pos + 1..];
        return (!after.is_empty()).then_some(after);
    }
    Some(segment)
}

fn push_protocol_completion(
    out: &mut Vec<ProtocolCompletion>,
    seen_labels: &mut BTreeSet<String>,
    text: &str,
    category: &str,
    query_lower: &str,
    max_results: usize,
) {
    if out.len() >= max_results {
        return;
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    if !query_lower.is_empty() && !trimmed.to_lowercase().contains(query_lower) {
        return;
    }
    if seen_labels.insert(trimmed.to_owned()) {
        out.push(ProtocolCompletion {
            label: trimmed.to_owned(),
            insert_text: trimmed.to_owned(),
            category: category.to_owned(),
        });
    }
}

/// Suggest case-insensitive ELN protocol completions for the trailing token of `input_prefix`.
///
/// Supports `/` and `@` trigger prefixes (0+ query chars) as well as plain tokens of at least
/// 2 characters, matching in priority order across `reagent_names`, `solvents`, common ELN
/// units, and standard organic chemistry procedure phrases (deduplicated by label, capped at 12).
#[must_use]
pub fn suggest_protocol_completions(
    input_prefix: &str,
    reagent_names: &[String],
    solvents: &[&str],
) -> Vec<ProtocolCompletion> {
    const MAX_RESULTS: usize = 12;
    let Some(token) = extract_protocol_trailing_token(input_prefix) else {
        return Vec::new();
    };
    let (has_trigger, raw_query) = if let Some(rest) = token.strip_prefix('/') {
        (true, rest)
    } else if let Some(rest) = token.strip_prefix('@') {
        (true, rest)
    } else {
        (false, token)
    };
    if !has_trigger && raw_query.chars().count() < 2 {
        return Vec::new();
    }

    let query_lower = raw_query.to_lowercase();
    let mut seen_labels = BTreeSet::new();
    let mut out = Vec::new();

    for name in reagent_names {
        push_protocol_completion(
            &mut out,
            &mut seen_labels,
            name,
            "reagent",
            &query_lower,
            MAX_RESULTS,
        );
        if out.len() >= MAX_RESULTS {
            return out;
        }
    }
    for &solvent in solvents {
        push_protocol_completion(
            &mut out,
            &mut seen_labels,
            solvent,
            "solvent",
            &query_lower,
            MAX_RESULTS,
        );
        if out.len() >= MAX_RESULTS {
            return out;
        }
    }
    for unit in PROTOCOL_COMPLETION_UNITS {
        push_protocol_completion(
            &mut out,
            &mut seen_labels,
            unit,
            "unit",
            &query_lower,
            MAX_RESULTS,
        );
        if out.len() >= MAX_RESULTS {
            return out;
        }
    }
    for phrase in PROTOCOL_COMPLETION_PHRASES {
        push_protocol_completion(
            &mut out,
            &mut seen_labels,
            phrase,
            "phrase",
            &query_lower,
            MAX_RESULTS,
        );
        if out.len() >= MAX_RESULTS {
            return out;
        }
    }

    out
}

const INORGANIC_CARBON_FORMULAS: [&str; 15] = [
    "CO", "CO2", "CS2", "H2CO3", "NaHCO3", "KHCO3", "K2CO3", "Na2CO3", "Cs2CO3", "CaCO3", "Li2CO3",
    "NaCN", "KCN", "NaOCN", "KSCN",
];

/// Returns `true` when `formula` parses as a valid inorganic chemical formula
/// (either containing no `C` element tokens, or matching simple inorganic carbon
/// oxides/carbonates/cyanides/thiocyanates such as `CO2`, `K2CO3`, `NaHCO3`, `KSCN`).
#[must_use]
pub fn is_inorganic_formula(formula: &str) -> bool {
    if !formula.chars().all(|c| {
        c.is_ascii_alphanumeric()
            || matches!(c, '(' | ')' | '.' | '\u{00b7}' | '\u{2022}' | '+' | '-')
            || c.is_whitespace()
    }) {
        return false;
    }
    let compact: String = formula.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return false;
    }
    if INORGANIC_CARBON_FORMULAS.contains(&compact.as_str()) {
        return true;
    }

    let mut any_valid_segment = false;
    for segment in compact.split(['.', '\u{00b7}', '\u{2022}']) {
        if segment.is_empty() {
            return false;
        }
        let trimmed_coeff = segment.trim_start_matches(|c: char| c.is_ascii_digit());
        if INORGANIC_CARBON_FORMULAS.contains(&trimmed_coeff) {
            any_valid_segment = true;
            continue;
        }
        let bytes = segment.as_bytes();
        let mut i = 0usize;
        let mut paren_depth = 0i32;
        let mut has_element = false;
        while i < bytes.len() {
            match bytes[i] {
                b'(' => {
                    paren_depth += 1;
                    i += 1;
                }
                b')' => {
                    paren_depth -= 1;
                    if paren_depth < 0 {
                        return false;
                    }
                    i += 1;
                }
                b'+' | b'-' | b'0'..=b'9' => {
                    i += 1;
                }
                b'A'..=b'Z' => {
                    let end = if i + 1 < bytes.len() && bytes[i + 1].is_ascii_lowercase() {
                        i + 2
                    } else {
                        i + 1
                    };
                    let Ok(sym) = std::str::from_utf8(&bytes[i..end]) else {
                        return false;
                    };
                    if sym == "C" || element_by_symbol(sym).is_none() {
                        return false;
                    }
                    has_element = true;
                    i = end;
                }
                _ => return false,
            }
        }
        if paren_depth != 0 || !has_element {
            return false;
        }
        any_valid_segment = true;
    }

    any_valid_segment
}

// ---------- Reagent Row & Experiment State ----------

/// Input molecule descriptor passed to [`ExperimentState::sync_page`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentMoleculeSync {
    pub id: MoleculeId,
    pub name: String,
    pub formula: String,
    pub molecular_weight: Option<GramsPerMol>,
    pub exact_mass: Option<f64>,
}

fn default_stoich_coeff() -> f64 {
    1.0
}

fn is_default_stoich_coeff(v: &f64) -> bool {
    (*v - 1.0).abs() <= 1e-12
}

const fn is_false(v: &bool) -> bool {
    !*v
}

/// Classify each molecule bounding box `[min_x, min_y, max_x, max_y]` against
/// a reaction arrow `(tail_x, tail_y) -> (head_x, head_y)` at camera `zoom`.
///
/// Returns `1` for the closest eligible molecule near the arrow tail (`SM`),
/// `2` for the closest eligible molecule near the arrow head (`PDT`), and `0`
/// otherwise. Matches the 50-unit midpoint radius and `80.0 / zoom` facing-edge
/// corridor of the original drawer.
#[must_use]
pub fn classify_arrow_proximity(
    tail_x: f64,
    tail_y: f64,
    head_x: f64,
    head_y: f64,
    zoom: f64,
    boxes: &[[f64; 4]],
) -> Vec<u8> {
    let mut roles = vec![0; boxes.len()];
    let dx = head_x - tail_x;
    let dy = head_y - tail_y;
    let length = dx.hypot(dy);
    if !length.is_finite() || length == 0.0 {
        return roles;
    }
    let (ux, uy) = (dx / length, dy / length);
    let safe_zoom = if zoom.is_finite() && zoom > 0.0 {
        zoom
    } else {
        1.0
    };
    let threshold = 80.0 / safe_zoom;
    let mut winners = [None, None];
    let mut best = [f64::INFINITY; 2];

    for (i, b) in boxes.iter().enumerate() {
        if !b.iter().all(|v| v.is_finite()) {
            continue;
        }
        let (cx, cy) = ((b[0] + b[2]) * 0.5 - tail_x, (b[1] + b[3]) * 0.5 - tail_y);
        let (hx, hy) = ((b[2] - b[0]) * 0.5, (b[3] - b[1]) * 0.5);
        let along = cx * ux + cy * uy;
        let across = -cx * uy + cy * ux;
        let extent = hx * ux.abs() + hy * uy.abs();
        let edge = if along < length * 0.5 {
            along + extent
        } else {
            along - extent
        };
        let side = usize::from((edge - length).abs() <= edge.abs());
        let distance = (if side == 0 { edge } else { edge - length }).hypot(across);
        let gap = if side == 0 { -edge } else { edge - length };
        let in_line = across.abs() <= hx * uy.abs() + hy * ux.abs();
        if (distance <= 50.0 || (in_line && gap >= 0.0 && gap <= threshold))
            && distance < best[side]
        {
            winners[side] = Some(i);
            best[side] = distance;
        }
    }

    for (side, winner) in winners.into_iter().enumerate() {
        if let Some(i) = winner {
            roles[i] = side as u8 + 1;
        }
    }
    roles
}

/// Infer `Starting` (`SM`) and `Product` (`PDT`) roles from proximity to the
/// scene's primary reaction arrow (first `ArrowKind::Reaction`, falling back to
/// the first arrow for legacy scenes).
#[must_use]
pub fn infer_reaction_arrow_roles(
    scene: &SceneSnapshot,
    zoom: f64,
) -> BTreeMap<String, ExperimentRole> {
    let mut result = BTreeMap::new();
    let Some(arrow) = scene
        .arrows
        .iter()
        .find(|a| a.kind == ArrowKind::Reaction)
        .or_else(|| scene.arrows.first())
    else {
        return result;
    };

    let mut mol_boxes: BTreeMap<String, [f64; 4]> = BTreeMap::new();
    for atom in &scene.atoms {
        mol_boxes
            .entry(atom.molecule_id.0.clone())
            .and_modify(|b| {
                b[0] = b[0].min(atom.x);
                b[1] = b[1].min(atom.y);
                b[2] = b[2].max(atom.x);
                b[3] = b[3].max(atom.y);
            })
            .or_insert([atom.x, atom.y, atom.x, atom.y]);
    }
    if mol_boxes.is_empty() {
        return result;
    }

    let (ids, boxes): (Vec<String>, Vec<[f64; 4]>) = mol_boxes.into_iter().unzip();
    let classified = classify_arrow_proximity(arrow.x1, arrow.y1, arrow.x2, arrow.y2, zoom, &boxes);
    for (id, code) in ids.into_iter().zip(classified) {
        match code {
            1 => {
                result.insert(id, ExperimentRole::Starting);
            }
            2 => {
                result.insert(id, ExperimentRole::Product);
            }
            _ => {}
        }
    }
    result
}

/// Persisted per-molecule row record (stored per page, including temporarily inactive rows for undo).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredReagentRow {
    id: MoleculeId,
    name: String,
    formula: String,
    molecular_weight: Option<GramsPerMol>,
    exact_mass: Option<f64>,
    role: ExperimentRole,
    #[serde(default, skip_serializing_if = "is_false")]
    role_inferred_by_arrow: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    role_manual: bool,
    #[serde(
        default = "default_stoich_coeff",
        skip_serializing_if = "is_default_stoich_coeff"
    )]
    coeff: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    coeff_raw: Option<String>,
    quantity: QuantityInputs,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    ghs_labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    h_codes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ghs_signal_word: Option<String>,
    #[serde(default)]
    manual: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cas_number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vendor: Option<String>,
    #[serde(default)]
    name_edited_by_user: bool,
    active: bool,
}

impl StoredReagentRow {
    fn effective_coeff(&self) -> f64 {
        if self.coeff.is_finite() && self.coeff > 0.0 {
            self.coeff
        } else {
            1.0
        }
    }
}

/// Projected reagent table row with derived stoichiometry calculations and formatted strings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReagentRow {
    pub id: MoleculeId,
    pub name: String,
    pub formula: String,
    pub molecular_weight: Option<GramsPerMol>,
    pub exact_mass: Option<f64>,
    pub role: ExperimentRole,
    #[serde(default = "default_stoich_coeff")]
    pub coeff: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formatted_coeff: Option<String>,
    pub quantity: QuantityInputs,
    pub mass_mg: Option<Milligrams>,
    pub volume_ml: Option<Milliliters>,
    pub mmol: Option<Millimoles>,
    pub equivalents: Option<f64>,
    pub percent_yield: Option<f64>,
    pub formatted_mass_mg: Option<String>,
    pub formatted_volume_ml: Option<String>,
    pub formatted_mmol: Option<String>,
    pub formatted_equiv: Option<String>,
    pub formatted_yield: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ghs_labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub h_codes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ghs_signal_word: Option<String>,
    #[serde(default)]
    pub manual: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cas_number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vendor: Option<String>,
    #[serde(default)]
    pub name_edited_by_user: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExperimentPage {
    rows: Vec<StoredReagentRow>,
    protocol: ProtocolDocument,
}

/// Multi-page ELN stoichiometry and protocol state manager.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentState {
    pages: BTreeMap<String, ExperimentPage>,
}

fn validate_id(id: &str, kind: &str) -> Result<(), CoreError> {
    if id.trim().is_empty() || id.chars().any(char::is_control) {
        Err(CoreError::InvalidInput(format!(
            "Expected a nonempty {kind} ID without control characters."
        )))
    } else {
        Ok(())
    }
}

fn parse_optional_decimal<T>(
    raw: &str,
    parse: impl FnOnce(f64) -> Result<T, CoreError>,
) -> Result<(Option<T>, Option<String>), CoreError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok((None, None));
    }
    let num: f64 = trimmed
        .parse()
        .map_err(|_| CoreError::InvalidInput(format!("Invalid decimal number \"{trimmed}\".")))?;
    let val = parse(num)?;
    Ok((Some(val), Some(trimmed.to_owned())))
}

fn format_float_trim(val: f64) -> String {
    if val == 0.0 {
        "0".to_owned()
    } else {
        val.to_string()
    }
}

fn find_limiting_row(rows: &[StoredReagentRow]) -> Option<&StoredReagentRow> {
    let mut candidates = rows
        .iter()
        .filter(|r| r.active && r.role == ExperimentRole::Starting);
    let first = candidates.next()?;
    candidates.next().is_none().then_some(first)
}

fn format_projected_mass(r: &StoredReagentRow, mass_mg: Option<Milligrams>) -> Option<String> {
    match r.quantity.basis {
        QuantityBasis::WeighedMass => r
            .quantity
            .weighed_mass_raw
            .clone()
            .or_else(|| mass_mg.map(|m| format!("{:.3}", m.get()))),
        _ => mass_mg.map(|m| format!("{:.3}", m.get())),
    }
}

fn format_projected_volume(r: &StoredReagentRow, volume_ml: Option<Milliliters>) -> Option<String> {
    match r.quantity.basis {
        QuantityBasis::StockSolution => r
            .quantity
            .stock_volume_raw
            .clone()
            .or_else(|| volume_ml.map(|v| format!("{:.3}", v.get()))),
        QuantityBasis::NeatLiquid => r
            .quantity
            .liquid_volume_raw
            .clone()
            .or_else(|| volume_ml.map(|v| format!("{:.3}", v.get()))),
        _ => volume_ml.map(|v| format!("{:.3}", v.get())),
    }
}

fn project_single_row(
    r: &StoredReagentRow,
    limiting_mmol: Option<Millimoles>,
    limiting_coeff: f64,
    reaction_extent_mmol: Option<f64>,
) -> ReagentRow {
    let row_coeff = r.effective_coeff();
    let mass_mg = r.quantity.resolved_mass_mg(
        r.role,
        r.molecular_weight,
        limiting_mmol,
        row_coeff,
        limiting_coeff,
    );
    let volume_ml = r.quantity.resolved_volume_ml(
        r.role,
        r.molecular_weight,
        limiting_mmol,
        row_coeff,
        limiting_coeff,
    );
    let mmol = r.quantity.resolved_mmol(
        r.role,
        r.molecular_weight,
        limiting_mmol,
        row_coeff,
        limiting_coeff,
    );

    let stoich_ratio = mmol
        .zip(reaction_extent_mmol)
        .map(|(m, ext)| (m.get() / row_coeff) / ext)
        .filter(|v| v.is_finite());

    let equivalents = match r.role {
        ExperimentRole::Starting | ExperimentRole::Product => limiting_mmol.map(|_| 1.0),
        _ if r.quantity.basis == QuantityBasis::TargetEquiv => {
            limiting_mmol.and(r.quantity.target_equiv)
        }
        _ => stoich_ratio,
    };

    let percent_yield = stoich_ratio
        .filter(|_| r.role == ExperimentRole::Product)
        .map(|v| v * 100.0)
        .filter(|v| v.is_finite());

    let formatted_mass_mg = format_projected_mass(r, mass_mg);
    let formatted_volume_ml = format_projected_volume(r, volume_ml);
    let formatted_mmol = mmol.map(|m| format!("{:.3}", m.get()));
    let formatted_equiv = if r.quantity.basis == QuantityBasis::TargetEquiv
        && !matches!(r.role, ExperimentRole::Starting | ExperimentRole::Product)
    {
        limiting_mmol.and_then(|_| {
            r.quantity
                .target_equiv_raw
                .clone()
                .or_else(|| equivalents.map(|e| format!("{e:.2}")))
        })
    } else {
        equivalents.map(|e| format!("{e:.2}"))
    };
    let formatted_yield = percent_yield.map(|y| format!("{y:.1}"));
    let formatted_coeff = Some(
        r.coeff_raw
            .clone()
            .unwrap_or_else(|| format_float_trim(row_coeff)),
    );

    ReagentRow {
        id: r.id.clone(),
        name: r.name.clone(),
        formula: r.formula.clone(),
        molecular_weight: r.molecular_weight,
        exact_mass: r.exact_mass,
        role: r.role,
        coeff: row_coeff,
        formatted_coeff,
        quantity: r.quantity.clone(),
        mass_mg,
        volume_ml,
        mmol,
        equivalents,
        percent_yield,
        formatted_mass_mg,
        formatted_volume_ml,
        formatted_mmol,
        formatted_equiv,
        formatted_yield,
        ghs_labels: r.ghs_labels.clone(),
        h_codes: r.h_codes.clone(),
        ghs_signal_word: r.ghs_signal_word.clone(),
        manual: r.manual,
        cas_number: r.cas_number.clone(),
        vendor: r.vendor.clone(),
        name_edited_by_user: r.name_edited_by_user,
    }
}

fn project_page_rows(rows: &[StoredReagentRow]) -> Vec<ReagentRow> {
    let limiting_row = find_limiting_row(rows).filter(|r| {
        r.quantity
            .direct_mmol(r.molecular_weight)
            .is_some_and(|m| m.get() > 0.0)
    });
    let limiting_mmol = limiting_row.and_then(|r| r.quantity.direct_mmol(r.molecular_weight));
    let limiting_coeff = limiting_row.map_or(1.0, StoredReagentRow::effective_coeff);
    let reaction_extent_mmol = limiting_mmol.map(|m| m.get() / limiting_coeff);

    rows.iter()
        .filter(|r| r.active)
        .map(|r| project_single_row(r, limiting_mmol, limiting_coeff, reaction_extent_mmol))
        .collect()
}

impl ExperimentState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Synchronize active molecules on `page_id` while preserving roles and measurements
    /// for existing IDs and keeping absent rows inactive so Undo restores them cleanly.
    pub fn sync_page(
        &mut self,
        page_id: &str,
        molecules: &[ExperimentMoleculeSync],
    ) -> Result<(), CoreError> {
        validate_id(page_id, "page")?;
        let mut seen = BTreeSet::new();
        for mol in molecules {
            validate_id(mol.id.as_str(), "molecule")?;
            if !seen.insert(mol.id.as_str()) {
                return Err(CoreError::DuplicateId(format!(
                    "Duplicate molecule ID \"{}\" on page \"{page_id}\".",
                    mol.id
                )));
            }
        }

        let page = self.pages.entry(page_id.to_owned()).or_default();
        let mut previous_by_id: BTreeMap<String, StoredReagentRow> =
            page.rows.drain(..).map(|r| (r.id.0.clone(), r)).collect();

        let mut next_rows = Vec::with_capacity(molecules.len() + previous_by_id.len());
        for mol in molecules {
            if let Some(mut old) = previous_by_id.remove(mol.id.as_str()) {
                if !old.name_edited_by_user {
                    old.name = mol.name.clone();
                }
                old.formula = mol.formula.clone();
                old.molecular_weight = mol.molecular_weight;
                old.exact_mass = mol.exact_mass;
                if old.h_codes.is_empty() && old.ghs_labels.is_empty() {
                    let derived =
                        derive_ghs_from_metadata(None, Some(&mol.formula), Some(&mol.name), &[]);
                    old.ghs_labels = derived.ghs_labels;
                    old.h_codes = derived.h_codes;
                    old.ghs_signal_word = derived.signal_word;
                }
                old.active = true;
                next_rows.push(old);
            } else {
                let derived =
                    derive_ghs_from_metadata(None, Some(&mol.formula), Some(&mol.name), &[]);
                next_rows.push(StoredReagentRow {
                    id: mol.id.clone(),
                    name: mol.name.clone(),
                    formula: mol.formula.clone(),
                    molecular_weight: mol.molecular_weight,
                    exact_mass: mol.exact_mass,
                    role: ExperimentRole::Unassigned,
                    role_inferred_by_arrow: false,
                    role_manual: false,
                    coeff: 1.0,
                    coeff_raw: None,
                    quantity: QuantityInputs::default(),
                    ghs_labels: derived.ghs_labels,
                    h_codes: derived.h_codes,
                    ghs_signal_word: derived.signal_word,
                    manual: false,
                    cas_number: None,
                    vendor: None,
                    name_edited_by_user: false,
                    active: true,
                });
            }
        }

        for (_, mut leftover) in previous_by_id {
            if leftover.manual && leftover.active {
                next_rows.push(leftover);
            } else {
                leftover.active = false;
                next_rows.push(leftover);
            }
        }

        page.rows = next_rows;
        Ok(())
    }

    /// Derive component formulas & molecular weights from `scene` and synchronize `page_id`.
    pub fn sync_from_scene(
        &mut self,
        page_id: &str,
        scene: &SceneSnapshot,
    ) -> Result<(), CoreError> {
        let components = compute_scene_component_properties(scene);
        let sync_list: Vec<ExperimentMoleculeSync> = components
            .into_iter()
            .map(|(mol_id, _, props)| ExperimentMoleculeSync {
                id: mol_id,
                name: props.formula.clone(),
                formula: props.formula,
                molecular_weight: (props.molecular_weight > 0.0)
                    .then(|| GramsPerMol::new(props.molecular_weight).ok())
                    .flatten(),
                exact_mass: Some(props.exact_mass),
            })
            .collect();
        self.sync_page(page_id, &sync_list)?;
        let scene_hazards: Vec<(MoleculeId, GhsSafetyData)> = scene
            .molecule_safety
            .iter()
            .map(|(k, v)| (MoleculeId::new(k), v.clone()))
            .collect();
        if !scene_hazards.is_empty() {
            let _ = self.sync_row_hazards(page_id, &scene_hazards);
        }
        Ok(())
    }

    /// Reconcile larger-fragment split/merge ownership on `scene` and update `page_id` rows
    /// so the larger side retains its role & measurements while fresh fragments start unmeasured.
    pub fn reconcile_scene_edit(
        &mut self,
        page_id: &str,
        scene: &mut SceneSnapshot,
    ) -> Result<(), CoreError> {
        reconcile_fragment_ownership(scene);
        self.sync_from_scene(page_id, scene)
    }

    fn row_mut(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
    ) -> Result<&mut StoredReagentRow, CoreError> {
        validate_id(page_id, "page")?;
        validate_id(mol_id.as_str(), "molecule")?;
        self.pages
            .get_mut(page_id)
            .and_then(|page| page.rows.iter_mut().find(|r| r.active && &r.id == mol_id))
            .ok_or_else(|| {
                CoreError::NotFound(format!(
                    "Molecule \"{mol_id}\" is absent from active page \"{page_id}\"."
                ))
            })
    }

    /// Add an off-canvas manual reagent row (e.g. inorganic base, catalyst, ligand, or solvent)
    /// to `page_id`. Participates in stoichiometry calculations, role rules, and snapshots.
    #[allow(clippy::too_many_arguments)]
    pub fn add_manual_reagent(
        &mut self,
        page_id: &str,
        id: MoleculeId,
        name: impl Into<String>,
        formula: impl Into<String>,
        molecular_weight: Option<GramsPerMol>,
        role: ExperimentRole,
        cas_number: Option<String>,
        vendor: Option<String>,
    ) -> Result<(), CoreError> {
        validate_id(page_id, "page")?;
        validate_id(id.as_str(), "molecule")?;
        let name_str = name.into();
        let formula_str = formula.into();
        let trimmed_name = name_str.trim();
        let trimmed_formula = formula_str.trim();
        if trimmed_name.is_empty() && trimmed_formula.is_empty() {
            return Err(CoreError::InvalidInput(
                "Manual reagent requires a name or formula.".to_owned(),
            ));
        }
        let clean_cas = cas_number
            .map(|c| c.trim().to_owned())
            .filter(|c| !c.is_empty());
        let clean_vendor = vendor
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty());

        let page = self.pages.entry(page_id.to_owned()).or_default();
        if page.rows.iter().any(|r| r.active && r.id == id) {
            return Err(CoreError::DuplicateId(format!(
                "Reagent \"{id}\" already exists on page \"{page_id}\"."
            )));
        }

        let derived = derive_ghs_from_metadata(
            clean_cas.as_deref(),
            (!trimmed_formula.is_empty()).then_some(trimmed_formula),
            (!trimmed_name.is_empty()).then_some(trimmed_name),
            &[],
        );

        let row = StoredReagentRow {
            id: id.clone(),
            name: if trimmed_name.is_empty() {
                trimmed_formula.to_owned()
            } else {
                trimmed_name.to_owned()
            },
            formula: trimmed_formula.to_owned(),
            molecular_weight,
            exact_mass: None,
            role: ExperimentRole::Unassigned,
            role_inferred_by_arrow: false,
            role_manual: false,
            coeff: 1.0,
            coeff_raw: None,
            quantity: QuantityInputs::default(),
            ghs_labels: derived.ghs_labels,
            h_codes: derived.h_codes,
            ghs_signal_word: derived.signal_word,
            manual: true,
            cas_number: clean_cas,
            vendor: clean_vendor,
            name_edited_by_user: true,
            active: true,
        };

        if let Some(existing) = page.rows.iter_mut().find(|r| r.id == id) {
            *existing = row;
        } else {
            page.rows.push(row);
        }

        if role != ExperimentRole::Unassigned {
            if let Err(err) = self.set_role(page_id, &id, role) {
                if let Some(page) = self.pages.get_mut(page_id) {
                    page.rows.retain(|r| r.id != id);
                }
                return Err(err);
            }
        }
        Ok(())
    }

    /// Update descriptive metadata for an active manual reagent row on `page_id`.
    #[allow(clippy::too_many_arguments)]
    pub fn update_manual_reagent(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        name: impl Into<String>,
        formula: impl Into<String>,
        molecular_weight: Option<GramsPerMol>,
        cas_number: Option<String>,
        vendor: Option<String>,
    ) -> Result<(), CoreError> {
        let row = self.row_mut(page_id, mol_id)?;
        if !row.manual {
            return Err(CoreError::InvalidInput(format!(
                "Reagent \"{mol_id}\" is canvas-derived and cannot be edited as a manual row."
            )));
        }
        let next_name = name.into().trim().to_owned();
        let next_formula = formula.into().trim().to_owned();
        if next_name.is_empty() && next_formula.is_empty() {
            return Err(CoreError::InvalidInput(
                "Manual reagent requires a name or formula.".to_owned(),
            ));
        }
        let clean_cas = cas_number
            .map(|c| c.trim().to_owned())
            .filter(|c| !c.is_empty());
        let clean_vendor = vendor
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty());
        row.name = if next_name.is_empty() {
            next_formula.clone()
        } else {
            next_name
        };
        row.formula = next_formula;
        row.molecular_weight = molecular_weight;
        row.cas_number = clean_cas;
        row.vendor = clean_vendor;
        let derived = derive_ghs_from_metadata(
            row.cas_number.as_deref(),
            (!row.formula.is_empty()).then_some(row.formula.as_str()),
            (!row.name.is_empty()).then_some(row.name.as_str()),
            &[],
        );
        if !derived.ghs_labels.is_empty() || !derived.h_codes.is_empty() {
            row.ghs_labels = derived.ghs_labels;
            row.h_codes = derived.h_codes;
            row.ghs_signal_word = derived.signal_word;
        }
        Ok(())
    }

    /// Remove an active manual reagent row from `page_id`; canvas-derived rows are rejected.
    pub fn remove_manual_reagent(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
    ) -> Result<(), CoreError> {
        validate_id(page_id, "page")?;
        validate_id(mol_id.as_str(), "molecule")?;
        let page = self
            .pages
            .get_mut(page_id)
            .ok_or_else(|| CoreError::NotFound(format!("Page \"{page_id}\" was not found.")))?;
        let Some(pos) = page.rows.iter().position(|r| r.active && &r.id == mol_id) else {
            return Err(CoreError::NotFound(format!(
                "Reagent \"{mol_id}\" is absent from active page \"{page_id}\"."
            )));
        };
        if !page.rows[pos].manual {
            return Err(CoreError::InvalidInput(format!(
                "Reagent \"{mol_id}\" is canvas-derived; delete it from the canvas instead."
            )));
        }
        page.rows.remove(pos);
        Ok(())
    }

    /// Set the role for `mol_id` on `page_id`. Assigning [`ExperimentRole::Starting`]
    /// demotes any previous starting material on the same page to [`ExperimentRole::Reagent`]
    /// while preserving all measurements. Explicit role changes mark `role_manual = true` so
    /// subsequent arrow-proximity inference never overwrites manual overrides.
    pub fn set_role(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        role: ExperimentRole,
    ) -> Result<(), CoreError> {
        let target = self.row_mut(page_id, mol_id)?;
        target.role = role;
        target.role_inferred_by_arrow = false;
        target.role_manual = true;
        if role == ExperimentRole::Starting {
            if let Some(page) = self.pages.get_mut(page_id) {
                for row in &mut page.rows {
                    if row.active && &row.id != mol_id && row.role == ExperimentRole::Starting {
                        row.role = ExperimentRole::Reagent;
                        row.role_inferred_by_arrow = false;
                    }
                }
            }
        }
        Ok(())
    }

    /// Infer and apply `Starting` (`SM`) and `Product` (`PDT`) roles on `page_id`
    /// from reaction-arrow proximity without ever overwriting manual or legacy roles.
    pub fn apply_reaction_arrow_roles(
        &mut self,
        page_id: &str,
        scene: &SceneSnapshot,
        zoom: f64,
    ) -> Result<bool, CoreError> {
        validate_id(page_id, "page")?;
        let Some(page) = self.pages.get_mut(page_id) else {
            return Ok(false);
        };
        let inferred = infer_reaction_arrow_roles(scene, zoom);
        let has_protected_starting = page
            .rows
            .iter()
            .any(|r| r.active && r.role == ExperimentRole::Starting && !r.role_inferred_by_arrow);
        let mut changed = false;
        for row in &mut page.rows {
            if !row.active || row.manual {
                continue;
            }
            let protected = row.role_manual
                || (row.role != ExperimentRole::Unassigned && !row.role_inferred_by_arrow);
            if protected {
                continue;
            }
            let (next_role, next_inferred) = match inferred.get(row.id.as_str()).copied() {
                Some(ExperimentRole::Starting) if !has_protected_starting => {
                    (ExperimentRole::Starting, true)
                }
                Some(ExperimentRole::Product) => (ExperimentRole::Product, true),
                _ => (ExperimentRole::Unassigned, false),
            };
            if row.role != next_role || row.role_inferred_by_arrow != next_inferred {
                row.role = next_role;
                row.role_inferred_by_arrow = next_inferred;
                changed = true;
            }
        }
        Ok(changed)
    }

    pub fn set_basis(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        basis: QuantityBasis,
    ) -> Result<(), CoreError> {
        self.row_mut(page_id, mol_id)?.quantity.basis = basis;
        Ok(())
    }

    pub fn set_weighed_mass(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        mass: Option<Milligrams>,
    ) -> Result<(), CoreError> {
        let q = &mut self.row_mut(page_id, mol_id)?.quantity;
        q.weighed_mass = mass;
        q.weighed_mass_raw = mass.map(|m| format_float_trim(m.get()));
        Ok(())
    }

    pub fn set_weighed_mass_str(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        raw: &str,
    ) -> Result<(), CoreError> {
        let (val, raw_opt) = parse_optional_decimal(raw, Milligrams::new)?;
        let q = &mut self.row_mut(page_id, mol_id)?.quantity;
        q.weighed_mass = val;
        q.weighed_mass_raw = raw_opt;
        Ok(())
    }

    pub fn set_stock_volume(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        vol: Option<Milliliters>,
    ) -> Result<(), CoreError> {
        let q = &mut self.row_mut(page_id, mol_id)?.quantity;
        q.stock_volume = vol;
        q.stock_volume_raw = vol.map(|v| format_float_trim(v.get()));
        Ok(())
    }

    pub fn set_stock_volume_str(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        raw: &str,
    ) -> Result<(), CoreError> {
        let (val, raw_opt) = parse_optional_decimal(raw, Milliliters::new)?;
        let q = &mut self.row_mut(page_id, mol_id)?.quantity;
        q.stock_volume = val;
        q.stock_volume_raw = raw_opt;
        Ok(())
    }

    pub fn set_concentration(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        conc: Option<Molar>,
    ) -> Result<(), CoreError> {
        let q = &mut self.row_mut(page_id, mol_id)?.quantity;
        q.concentration = conc;
        q.concentration_raw = conc.map(|c| format_float_trim(c.get()));
        Ok(())
    }

    pub fn set_concentration_str(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        raw: &str,
    ) -> Result<(), CoreError> {
        let (val, raw_opt) = parse_optional_decimal(raw, Molar::new)?;
        let q = &mut self.row_mut(page_id, mol_id)?.quantity;
        q.concentration = val;
        q.concentration_raw = raw_opt;
        Ok(())
    }

    pub fn set_liquid_volume(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        vol: Option<Milliliters>,
    ) -> Result<(), CoreError> {
        let q = &mut self.row_mut(page_id, mol_id)?.quantity;
        q.liquid_volume = vol;
        q.liquid_volume_raw = vol.map(|v| format_float_trim(v.get()));
        Ok(())
    }

    pub fn set_liquid_volume_str(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        raw: &str,
    ) -> Result<(), CoreError> {
        let (val, raw_opt) = parse_optional_decimal(raw, Milliliters::new)?;
        let q = &mut self.row_mut(page_id, mol_id)?.quantity;
        q.liquid_volume = val;
        q.liquid_volume_raw = raw_opt;
        Ok(())
    }

    pub fn set_density(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        density: Option<GramsPerMl>,
    ) -> Result<(), CoreError> {
        let q = &mut self.row_mut(page_id, mol_id)?.quantity;
        q.density = density;
        q.density_raw = density.map(|d| format_float_trim(d.get()));
        Ok(())
    }

    pub fn set_density_str(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        raw: &str,
    ) -> Result<(), CoreError> {
        let (val, raw_opt) = parse_optional_decimal(raw, GramsPerMl::new)?;
        let q = &mut self.row_mut(page_id, mol_id)?.quantity;
        q.density = val;
        q.density_raw = raw_opt;
        Ok(())
    }

    pub fn set_target_equiv(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        equiv: Option<f64>,
    ) -> Result<(), CoreError> {
        if let Some(v) = equiv {
            if !v.is_finite() || v < 0.0 {
                return Err(CoreError::InvalidRange(
                    "Equivalents must be finite and nonnegative.".to_owned(),
                ));
            }
        }
        let q = &mut self.row_mut(page_id, mol_id)?.quantity;
        q.target_equiv = equiv;
        q.target_equiv_raw = equiv.map(format_float_trim);
        Ok(())
    }

    pub fn set_target_equiv_str(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        raw: &str,
    ) -> Result<(), CoreError> {
        let (val, raw_opt) = parse_optional_decimal(raw, |v| {
            if v.is_finite() && v >= 0.0 {
                Ok(v)
            } else {
                Err(CoreError::InvalidRange(
                    "Equivalents must be finite and nonnegative.".to_owned(),
                ))
            }
        })?;
        let q = &mut self.row_mut(page_id, mol_id)?.quantity;
        q.target_equiv = val;
        q.target_equiv_raw = raw_opt;
        Ok(())
    }

    /// Return the projected active reagent rows for `page_id`.
    pub fn rows(&self, page_id: &str) -> Result<Vec<ReagentRow>, CoreError> {
        validate_id(page_id, "page")?;
        Ok(self
            .pages
            .get(page_id)
            .map(|p| project_page_rows(&p.rows))
            .unwrap_or_default())
    }

    /// Return the unique active starting-material row on `page_id`, if any.
    #[must_use]
    pub fn limiting_reagent(&self, page_id: &str) -> Option<ReagentRow> {
        let page = self.pages.get(page_id)?;
        let lr = find_limiting_row(&page.rows)?;
        project_page_rows(&page.rows)
            .into_iter()
            .find(|r| r.id == lr.id)
    }

    /// Return the positive limiting reagent molar amount (mmol) on `page_id`.
    #[must_use]
    pub fn limiting_mmol(&self, page_id: &str) -> Option<Millimoles> {
        let page = self.pages.get(page_id)?;
        find_limiting_row(&page.rows)
            .and_then(|r| r.quantity.direct_mmol(r.molecular_weight))
            .filter(|m| m.get() > 0.0)
    }

    #[must_use]
    pub fn protocol(&self, page_id: &str) -> Option<&ProtocolDocument> {
        self.pages.get(page_id).map(|p| &p.protocol)
    }

    pub fn set_protocol(
        &mut self,
        page_id: &str,
        protocol: ProtocolDocument,
    ) -> Result<(), CoreError> {
        validate_id(page_id, "page")?;
        self.pages.entry(page_id.to_owned()).or_default().protocol = protocol;
        Ok(())
    }

    /// Copy/move role & measurements from `from_id` onto `to_id` on `page_id`.
    pub fn inherit_row(
        &mut self,
        page_id: &str,
        from_id: &MoleculeId,
        to_id: &MoleculeId,
    ) -> Result<(), CoreError> {
        validate_id(page_id, "page")?;
        let page = self
            .pages
            .get_mut(page_id)
            .ok_or_else(|| CoreError::NotFound(format!("Page \"{page_id}\" not found.")))?;
        let source = page
            .rows
            .iter()
            .find(|r| &r.id == from_id)
            .cloned()
            .ok_or_else(|| {
                CoreError::NotFound(format!("Source molecule \"{from_id}\" not found."))
            })?;
        let target = page
            .rows
            .iter_mut()
            .find(|r| r.active && &r.id == to_id)
            .ok_or_else(|| {
                CoreError::NotFound(format!("Target molecule \"{to_id}\" not found."))
            })?;
        target.role = source.role;
        target.role_inferred_by_arrow = source.role_inferred_by_arrow;
        target.role_manual = source.role_manual;
        target.coeff = source.coeff;
        target.coeff_raw = source.coeff_raw;
        target.quantity = source.quantity;
        if target.h_codes.is_empty() && target.ghs_labels.is_empty() {
            target.ghs_labels = source.ghs_labels;
            target.h_codes = source.h_codes;
            target.ghs_signal_word = source.ghs_signal_word;
        }
        Ok(())
    }

    /// Set explicit GHS hazard pictograms, H-codes, and signal word on an active reagent row.
    pub fn set_row_hazards(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        ghs_labels: Vec<String>,
        h_codes: Vec<String>,
        signal_word: Option<String>,
    ) -> Result<GhsSafetyData, CoreError> {
        let cleaned_h: Vec<String> = h_codes
            .into_iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        let resolved_labels = if !ghs_labels.is_empty() {
            ghs_labels
                .into_iter()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect()
        } else {
            derive_ghs_pictograms(&cleaned_h)
        };
        let resolved_signal = signal_word
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .or_else(|| derive_signal_word(&cleaned_h));

        let row = self.row_mut(page_id, mol_id)?;
        row.ghs_labels = resolved_labels.clone();
        row.h_codes = cleaned_h.clone();
        row.ghs_signal_word = resolved_signal.clone();
        Ok(GhsSafetyData {
            ghs_labels: resolved_labels,
            h_codes: cleaned_h,
            signal_word: resolved_signal,
        })
    }

    /// Synchronize GHS hazard metadata onto active reagent rows on `page_id`.
    pub fn sync_row_hazards(
        &mut self,
        page_id: &str,
        hazards: &[(MoleculeId, GhsSafetyData)],
    ) -> Result<(), CoreError> {
        validate_id(page_id, "page")?;
        let Some(page) = self.pages.get_mut(page_id) else {
            return Ok(());
        };
        for (mol_id, safety) in hazards {
            if let Some(row) = page.rows.iter_mut().find(|r| r.active && &r.id == mol_id) {
                row.ghs_labels = safety.ghs_labels.clone();
                row.h_codes = safety.h_codes.clone();
                row.ghs_signal_word = safety.signal_word.clone();
            }
        }
        Ok(())
    }

    /// Update the display name on an active reagent row (manual or canvas-derived).
    pub fn set_row_name(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        name: &str,
    ) -> Result<(), CoreError> {
        let cleaned = name.trim().to_owned();
        let row = self.row_mut(page_id, mol_id)?;
        if cleaned.is_empty() {
            row.name = row.formula.clone();
            row.name_edited_by_user = false;
        } else {
            row.name = cleaned;
            row.name_edited_by_user = true;
        }
        if row.ghs_labels.is_empty() && row.h_codes.is_empty() {
            let derived = derive_ghs_from_metadata(
                row.cas_number.as_deref(),
                (!row.formula.is_empty()).then_some(row.formula.as_str()),
                (!row.name.is_empty()).then_some(row.name.as_str()),
                &[],
            );
            if !derived.ghs_labels.is_empty() || !derived.h_codes.is_empty() {
                row.ghs_labels = derived.ghs_labels;
                row.h_codes = derived.h_codes;
                row.ghs_signal_word = derived.signal_word;
            }
        }
        Ok(())
    }

    /// Update the CAS number on an active reagent row (manual or canvas-derived).
    pub fn set_row_cas(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        cas_number: Option<&str>,
    ) -> Result<(), CoreError> {
        let clean_cas = cas_number
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let row = self.row_mut(page_id, mol_id)?;
        row.cas_number = clean_cas;
        if row.ghs_labels.is_empty() && row.h_codes.is_empty() {
            let derived = derive_ghs_from_metadata(
                row.cas_number.as_deref(),
                (!row.formula.is_empty()).then_some(row.formula.as_str()),
                (!row.name.is_empty()).then_some(row.name.as_str()),
                &[],
            );
            if !derived.ghs_labels.is_empty() || !derived.h_codes.is_empty() {
                row.ghs_labels = derived.ghs_labels;
                row.h_codes = derived.h_codes;
                row.ghs_signal_word = derived.signal_word;
            }
        }
        Ok(())
    }

    /// Update the vendor/source string on an active reagent row.
    pub fn set_row_vendor(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        vendor: Option<&str>,
    ) -> Result<(), CoreError> {
        let clean_vendor = vendor
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let row = self.row_mut(page_id, mol_id)?;
        row.vendor = clean_vendor;
        Ok(())
    }

    /// Update the molecular weight on an active reagent row.
    pub fn set_row_molecular_weight(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        molecular_weight: Option<GramsPerMol>,
    ) -> Result<(), CoreError> {
        let row = self.row_mut(page_id, mol_id)?;
        row.molecular_weight = molecular_weight;
        Ok(())
    }

    /// Update the stoichiometric coefficient (`coeff`, strictly positive, default `1.0`)
    /// on an active reagent row without mutating any entered masses or volumes.
    pub fn set_coeff(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        coeff: f64,
    ) -> Result<(), CoreError> {
        if !coeff.is_finite() || coeff <= 0.0 {
            return Err(CoreError::InvalidRange(
                "Stoichiometric coefficient must be a finite positive number.".to_owned(),
            ));
        }
        let row = self.row_mut(page_id, mol_id)?;
        row.coeff = coeff;
        row.coeff_raw = if is_default_stoich_coeff(&coeff) {
            None
        } else {
            Some(format_float_trim(coeff))
        };
        Ok(())
    }

    /// Parse and apply a stoichiometric coefficient string (`""` resets back to `1.0`).
    pub fn set_coeff_str(
        &mut self,
        page_id: &str,
        mol_id: &MoleculeId,
        raw: &str,
    ) -> Result<(), CoreError> {
        let (val, raw_opt) = parse_optional_decimal(raw, |v| {
            if v.is_finite() && v > 0.0 {
                Ok(v)
            } else {
                Err(CoreError::InvalidRange(
                    "Stoichiometric coefficient must be a finite positive number.".to_owned(),
                ))
            }
        })?;
        let row = self.row_mut(page_id, mol_id)?;
        row.coeff = val.unwrap_or(1.0);
        row.coeff_raw = raw_opt;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_two_component_page() -> (ExperimentState, MoleculeId, MoleculeId, MoleculeId) {
        let mut exp = ExperimentState::new();
        let sm = MoleculeId::new("mol-sm");
        let reg = MoleculeId::new("mol-reg");
        let pdt = MoleculeId::new("mol-pdt");
        exp.sync_page(
            "page-1",
            &[
                ExperimentMoleculeSync {
                    id: sm.clone(),
                    name: "SM".to_owned(),
                    formula: "C2H6".to_owned(),
                    molecular_weight: Some(GramsPerMol::new(100.0).unwrap()),
                    exact_mass: None,
                },
                ExperimentMoleculeSync {
                    id: reg.clone(),
                    name: "Reagent".to_owned(),
                    formula: "C3H8".to_owned(),
                    molecular_weight: Some(GramsPerMol::new(50.0).unwrap()),
                    exact_mass: None,
                },
                ExperimentMoleculeSync {
                    id: pdt.clone(),
                    name: "Product".to_owned(),
                    formula: "C5H12".to_owned(),
                    molecular_weight: Some(GramsPerMol::new(200.0).unwrap()),
                    exact_mass: None,
                },
            ],
        )
        .unwrap();
        exp.set_role("page-1", &sm, ExperimentRole::Starting)
            .unwrap();
        exp.set_role("page-1", &reg, ExperimentRole::Reagent)
            .unwrap();
        exp.set_role("page-1", &pdt, ExperimentRole::Product)
            .unwrap();
        (exp, sm, reg, pdt)
    }

    #[test]
    fn balanced_stoichiometry_scales_yield_and_equivalents_without_mutating_masses() {
        let (mut exp, sm, reg, pdt) = setup_two_component_page();

        // Charge 10.0 mmol SM (1000 mg @ MW 100), 20.0 mmol Reagent (1000 mg @ MW 50), 800 mg Product (4.0 mmol @ MW 200)
        exp.set_weighed_mass_str("page-1", &sm, "1000").unwrap();
        exp.set_weighed_mass_str("page-1", &reg, "1000").unwrap();
        exp.set_weighed_mass_str("page-1", &pdt, "800").unwrap();

        // Default 1:1:1 stoichiometry: Reagent = 2.00 equiv, Product yield = 40.0%
        let rows_111 = exp.rows("page-1").unwrap();
        assert!((rows_111[0].coeff - 1.0).abs() < 1e-12);
        assert_eq!(rows_111[0].formatted_coeff.as_deref(), Some("1"));
        assert!((rows_111[1].equivalents.unwrap() - 2.0).abs() < 1e-9);
        assert!((rows_111[2].percent_yield.unwrap() - 40.0).abs() < 1e-9);

        // Balanced dimerization: 2 SM + 2 Reagent -> 1 Product (coeff_SM=2, coeff_R=2, coeff_P=1)
        // Reaction extent = 10 mmol / 2 = 5.0 mmol; theoretical Product = 5.0 mmol; weighed = 4.0 mmol -> 80.0% yield!
        // Stoichiometric Reagent = 5.0 * 2 = 10.0 mmol; charged = 20.0 mmol -> 2.00 equiv.
        exp.set_coeff_str("page-1", &sm, "2").unwrap();
        exp.set_coeff_str("page-1", &reg, "2").unwrap();
        let rows_dimer = exp.rows("page-1").unwrap();
        assert_eq!(rows_dimer[0].formatted_coeff.as_deref(), Some("2"));
        assert!((rows_dimer[0].mass_mg.unwrap().get() - 1000.0).abs() < 1e-9);
        assert!((rows_dimer[1].mass_mg.unwrap().get() - 1000.0).abs() < 1e-9);
        assert!((rows_dimer[2].mass_mg.unwrap().get() - 800.0).abs() < 1e-9);
        assert!((rows_dimer[2].mmol.unwrap().get() - 4.0).abs() < 1e-9);
        assert!((rows_dimer[1].equivalents.unwrap() - 2.0).abs() < 1e-9);
        assert!((rows_dimer[2].percent_yield.unwrap() - 80.0).abs() < 1e-9);

        // Now set SM coeff=1, Reagent coeff=4, Product coeff=0.5 (1 SM + 4 R -> 0.5 P)
        // Reaction extent = 10 mmol; 20 mmol Reagent is 0.50 equiv of the 4x requirement;
        // Theoretical P = 10 * 0.5 = 5.0 mmol; 4.0 mmol weighed = 80.0% yield.
        exp.set_coeff_str("page-1", &sm, "").unwrap();
        exp.set_coeff("page-1", &reg, 4.0).unwrap();
        exp.set_coeff_str("page-1", &pdt, "0.5").unwrap();
        let rows_frac = exp.rows("page-1").unwrap();
        assert!((rows_frac[0].coeff - 1.0).abs() < 1e-12);
        assert!((rows_frac[1].equivalents.unwrap() - 0.5).abs() < 1e-9);
        assert!((rows_frac[2].percent_yield.unwrap() - 80.0).abs() < 1e-9);
        assert!((rows_frac[1].mass_mg.unwrap().get() - 1000.0).abs() < 1e-9);

        // TargetEquiv planning scales mmol/mass by (row_coeff / limiting_coeff) without mutating target_equiv
        exp.set_coeff("page-1", &sm, 2.0).unwrap();
        exp.set_coeff("page-1", &reg, 3.0).unwrap();
        exp.set_basis("page-1", &reg, QuantityBasis::TargetEquiv)
            .unwrap();
        exp.set_target_equiv_str("page-1", &reg, "1.50").unwrap();
        let rows_target = exp.rows("page-1").unwrap();
        // extent = 10 / 2 = 5 mmol; 1.50 equiv of 3 R = 5 * 3 * 1.5 = 22.5 mmol; mass = 22.5 * 50 = 1125 mg
        assert!((rows_target[1].equivalents.unwrap() - 1.50).abs() < 1e-9);
        assert!((rows_target[1].mmol.unwrap().get() - 22.5).abs() < 1e-9);
        assert!((rows_target[1].mass_mg.unwrap().get() - 1125.0).abs() < 1e-9);

        // Invalid coefficients are rejected cleanly
        assert!(exp.set_coeff("page-1", &sm, 0.0).is_err());
        assert!(exp.set_coeff("page-1", &sm, -2.0).is_err());
        assert!(exp.set_coeff("page-1", &sm, f64::NAN).is_err());
        assert!(exp.set_coeff_str("page-1", &sm, "0").is_err());
        assert!(exp.set_coeff_str("page-1", &sm, "abc").is_err());
    }

    #[test]
    fn legacy_experiment_json_without_coeff_defaults_to_one_and_inherit_preserves_coeff() {
        let legacy_json = r#"{
          "pages": {
            "page-1": {
              "rows": [{
                "id": "mol-1",
                "name": "Ethane",
                "formula": "C2H6",
                "molecularWeight": 30.07,
                "exactMass": 30.047,
                "role": "starting",
                "quantity": { "basis": "weighed", "weighedMass": 120.0, "weighedMassRaw": "120" },
                "active": true
              }],
              "protocol": { "title": "", "procedure": "", "conditions": { "solvent": "", "concentration": "", "volume": "", "time": "", "temperature": "", "atmosphere": "" }, "observations": "" }
            }
          }
        }"#;
        let mut exp: ExperimentState = serde_json::from_str(legacy_json).unwrap();
        let rows = exp.rows("page-1").unwrap();
        assert_eq!(rows.len(), 1);
        assert!((rows[0].coeff - 1.0).abs() < 1e-12);
        assert!((rows[0].mass_mg.unwrap().get() - 120.0).abs() < 1e-9);

        let mol1 = MoleculeId::new("mol-1");
        let mol2 = MoleculeId::new("mol-2");
        exp.set_coeff_str("page-1", &mol1, "2").unwrap();
        exp.sync_page(
            "page-1",
            &[
                ExperimentMoleculeSync {
                    id: mol1.clone(),
                    name: "Ethane".to_owned(),
                    formula: "C2H6".to_owned(),
                    molecular_weight: Some(GramsPerMol::new(30.07).unwrap()),
                    exact_mass: None,
                },
                ExperimentMoleculeSync {
                    id: mol2.clone(),
                    name: "Propane".to_owned(),
                    formula: "C3H8".to_owned(),
                    molecular_weight: Some(GramsPerMol::new(44.097).unwrap()),
                    exact_mass: None,
                },
            ],
        )
        .unwrap();
        assert!((exp.rows("page-1").unwrap()[0].coeff - 2.0).abs() < 1e-12);

        exp.inherit_row("page-1", &mol1, &mol2).unwrap();
        let after_inherit = exp.rows("page-1").unwrap();
        assert!((after_inherit[1].coeff - 2.0).abs() < 1e-12);
        assert_eq!(after_inherit[1].formatted_coeff.as_deref(), Some("2"));
    }
}
