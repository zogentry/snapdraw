//! Ionic counterion cycling and inorganic/salt compound detection.
//!
//! Pure-Rust port of `ionic-counterions.ts` and `InorganicDetection.service.ts`
//! with `#![deny(clippy::all)]` and `#![forbid(unsafe_code)]`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Preferred ionic charge polarity of an atom when attaching a counterion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChargeMode {
    Cationic,
    Anionic,
}

/// Counterion definition in the ionic-tool cycling ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CounterionSpec {
    pub key: &'static str,
    pub symbol: &'static str,
    pub charge: i8,
}

/// Index inside [`COUNTERION_CYCLE`] where cations start (`Li+`, `Na+`, `K+`).
pub const CATION_START_INDEX: usize = 3;

/// Unified counterion cycle matching SnapChem 0.33.1 `COUNTERION_CYCLE`:
/// `Cl- -> Br- -> I- -> Li+ -> Na+ -> K+ -> Cl- ...`
pub const COUNTERION_CYCLE: [CounterionSpec; 6] = [
    CounterionSpec {
        key: "Cl-",
        symbol: "Cl",
        charge: -1,
    },
    CounterionSpec {
        key: "Br-",
        symbol: "Br",
        charge: -1,
    },
    CounterionSpec {
        key: "I-",
        symbol: "I",
        charge: -1,
    },
    CounterionSpec {
        key: "Li+",
        symbol: "Li",
        charge: 1,
    },
    CounterionSpec {
        key: "Na+",
        symbol: "Na",
        charge: 1,
    },
    CounterionSpec {
        key: "K+",
        symbol: "K",
        charge: 1,
    },
];

/// Organic-synthesis elements drawn as structural bond graphs rather than
/// inorganic text formulas.
pub const ORGANIC_ELEMENTS: &[&str] = &[
    "C", "H", "O", "N", "S", "P", "F", "Cl", "Br", "I", "B", "Si", "Se",
];

const PAULING_EN: &[(&str, f64)] = &[
    ("Li", 0.98),
    ("Na", 0.93),
    ("K", 0.82),
    ("Mg", 1.31),
    ("Ca", 1.00),
    ("F", 3.98),
    ("Cl", 3.16),
    ("Br", 2.96),
    ("I", 2.66),
    ("O", 3.44),
    ("S", 2.58),
    ("N", 3.04),
    ("P", 2.19),
    ("C", 2.55),
    ("H", 2.20),
    ("B", 2.04),
    ("Si", 1.90),
];

/// Determine whether an atom symbol prefers cationic (`N`) or anionic (`O`, `S`, halides) pairing.
#[must_use]
pub fn preferred_charge_mode(element_symbol: &str) -> ChargeMode {
    let trimmed = element_symbol.trim();
    if trimmed == "N" {
        return ChargeMode::Cationic;
    }
    if trimmed == "O" || trimmed == "S" {
        return ChargeMode::Anionic;
    }
    let en = PAULING_EN
        .iter()
        .find(|(sym, _)| *sym == trimmed)
        .map_or(2.5, |(_, val)| *val);
    if en >= 2.5 {
        ChargeMode::Anionic
    } else {
        ChargeMode::Cationic
    }
}

/// Starting counterion cycle index for a parent charge mode.
#[must_use]
pub const fn counterion_starting_index(mode: ChargeMode) -> usize {
    match mode {
        ChargeMode::Cationic => 0,
        ChargeMode::Anionic => CATION_START_INDEX,
    }
}

/// Look up a [`CounterionSpec`] by key (`"Cl-"`, `"Br-"`, `"I-"`, `"Li+"`, `"Na+"`, `"K+"`).
#[must_use]
pub fn counterion_spec(key: &str) -> Option<&'static CounterionSpec> {
    let trimmed = key.trim();
    COUNTERION_CYCLE.iter().find(|c| c.key == trimmed)
}

/// Return the next counterion in [`COUNTERION_CYCLE`], or the first entry matching `mode`.
#[must_use]
pub fn next_counterion(current_key: Option<&str>, mode: ChargeMode) -> &'static CounterionSpec {
    if let Some(key) = current_key {
        let trimmed = key.trim();
        if let Some(idx) = COUNTERION_CYCLE.iter().position(|c| c.key == trimmed) {
            return &COUNTERION_CYCLE[(idx + 1) % COUNTERION_CYCLE.len()];
        }
    }
    &COUNTERION_CYCLE[counterion_starting_index(mode)]
}

/// Parent atom formal charge opposing a chosen counterion key (`+1` or `-1`, or `0` if unknown).
#[must_use]
pub fn parent_charge_for_counterion(counterion_key: &str) -> i32 {
    match counterion_spec(counterion_key) {
        Some(spec) => {
            if spec.charge > 0 {
                -1
            } else {
                1
            }
        }
        None => 0,
    }
}

/// Format a counterion lookup key from element label and signed charge.
#[must_use]
pub fn counterion_key(symbol: &str, charge: i32) -> String {
    let trimmed = symbol.trim();
    if charge > 0 {
        format!("{trimmed}+")
    } else {
        format!("{trimmed}-")
    }
}

/// Extract distinct heavy-element symbols appearing in a SMILES string.
#[must_use]
pub fn extract_smiles_elements(smiles: &str) -> Vec<String> {
    if smiles.trim().is_empty() {
        return Vec::new();
    }
    let bytes = smiles.as_bytes();
    let mut elements = BTreeSet::new();
    let mut i = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'[' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && bytes[j] != b']' {
                j += 1;
            }
            if let Ok(inner) = std::str::from_utf8(&bytes[start..j]) {
                let sym = parse_bracket_element(inner);
                if !sym.is_empty() {
                    elements.insert(sym);
                }
            }
            i = if j < bytes.len() { j + 1 } else { j };
            continue;
        }
        if b.is_ascii_uppercase() {
            let mut sym = String::with_capacity(2);
            sym.push(b as char);
            if i + 1 < bytes.len() && bytes[i + 1].is_ascii_lowercase() {
                let next_ch = bytes[i + 1] as char;
                if matches!(
                    (b as char, next_ch),
                    ('C', 'l')
                        | ('B', 'r')
                        | ('S', 'i')
                        | ('S', 'e')
                        | ('N', 'a')
                        | ('L', 'i')
                        | ('M', 'g')
                        | ('C', 'a')
                        | ('F', 'e')
                        | ('C', 'u')
                        | ('Z', 'n')
                        | ('A', 'l')
                        | ('P', 'd')
                        | ('P', 't')
                        | ('N', 'i')
                        | ('M', 'n')
                        | ('C', 'o')
                        | ('A', 'g')
                        | ('A', 'u')
                        | ('T', 'i')
                        | ('S', 'n')
                        | ('P', 'b')
                        | ('H', 'g')
                        | ('C', 's')
                        | ('R', 'b')
                        | ('B', 'a')
                        | ('S', 'r')
                        | ('R', 'h')
                        | ('I', 'r')
                        | ('R', 'u')
                        | ('O', 's')
                        | ('C', 'r')
                        | ('M', 'o')
                        | ('S', 'b')
                        | ('A', 's')
                        | ('T', 'e')
                        | ('B', 'i')
                        | ('T', 'l')
                        | ('C', 'd')
                        | ('Z', 'r')
                        | ('N', 'b')
                        | ('T', 'a')
                        | ('R', 'e')
                        | ('L', 'a')
                        | ('C', 'e')
                        | ('Y', 'b')
                        | ('S', 'm')
                        | ('E', 'u')
                        | ('G', 'd')
                        | ('N', 'd')
                        | ('L', 'u')
                        | ('S', 'c')
                        | ('K', 'r')
                        | ('X', 'e')
                        | ('H', 'e')
                        | ('N', 'e')
                        | ('A', 'r')
                ) {
                    sym.push(next_ch);
                    i += 1;
                }
            }
            if sym != "H" {
                elements.insert(sym);
            }
        } else if matches!(b, b'c' | b'n' | b'o' | b's' | b'p' | b'b') {
            elements.insert((b as char).to_ascii_uppercase().to_string());
        }
        i += 1;
    }

    elements.into_iter().collect()
}

fn parse_bracket_element(inner: &str) -> String {
    let mut chars = inner.chars().peekable();
    while let Some(&ch) = chars.peek() {
        if ch.is_ascii_digit() {
            let _ = chars.next();
        } else {
            break;
        }
    }
    let Some(first) = chars.next() else {
        return String::new();
    };
    if !first.is_ascii_alphabetic() {
        return String::new();
    }
    let mut sym = String::with_capacity(2);
    sym.push(first.to_ascii_uppercase());
    if let Some(&second) = chars.peek() {
        if second.is_ascii_lowercase() && !(first.is_ascii_uppercase() && second == 'h') {
            sym.push(second);
        }
    }
    sym
}

/// Returns `true` when any element in the SMILES string is outside [`ORGANIC_ELEMENTS`].
#[must_use]
pub fn has_inorganic_elements(smiles: &str) -> bool {
    extract_smiles_elements(smiles)
        .into_iter()
        .any(|el| !ORGANIC_ELEMENTS.contains(&el.as_str()))
}

/// Returns `true` for multi-component salts with both cationic and anionic bracket atoms.
#[must_use]
pub fn is_ionic_compound(smiles: &str) -> bool {
    if !smiles.contains('.') {
        return false;
    }
    let mut has_cat = false;
    let mut has_an = false;
    for frag in smiles.split('.') {
        let mut idx = 0;
        let bytes = frag.as_bytes();
        while idx < bytes.len() {
            if bytes[idx] == b'[' {
                let start = idx + 1;
                let mut end = start;
                while end < bytes.len() && bytes[end] != b']' {
                    end += 1;
                }
                if let Ok(inner) = std::str::from_utf8(&bytes[start..end]) {
                    if inner.contains('+') {
                        has_cat = true;
                    }
                    if inner.contains('-') {
                        has_an = true;
                    }
                }
                idx = if end < bytes.len() { end + 1 } else { end };
            } else {
                idx += 1;
            }
        }
    }
    has_cat && has_an
}

/// Sum formal charges written inside bracket atoms (`[Na+]`, `[O-]`, `[Fe+3]`, `[CO3-2]`).
#[must_use]
pub fn net_charge_from_smiles(smiles: &str) -> i32 {
    let bytes = smiles.as_bytes();
    let mut total = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end] != b']' {
                end += 1;
            }
            if let Ok(inner) = std::str::from_utf8(&bytes[start..end]) {
                total += parse_bracket_charge(inner);
            }
            i = if end < bytes.len() { end + 1 } else { end };
        } else {
            i += 1;
        }
    }
    total
}

fn parse_bracket_charge(inner: &str) -> i32 {
    if let Some(pos) = inner.rfind('+') {
        let after = inner[pos + 1..].trim();
        if after.is_empty() {
            let repeated = inner[..=pos]
                .chars()
                .rev()
                .take_while(|&c| c == '+')
                .count();
            return repeated as i32;
        }
        return after.parse::<i32>().unwrap_or(1);
    }
    if let Some(pos) = inner.rfind('-') {
        let after = inner[pos + 1..].trim();
        if after.is_empty() {
            let repeated = inner[..=pos]
                .chars()
                .rev()
                .take_while(|&c| c == '-')
                .count();
            return -(repeated as i32);
        }
        return -after.parse::<i32>().unwrap_or(1);
    }
    0
}

/// Returns `true` if the SMILES represents an inorganic or ionic salt better shown as text/formula.
#[must_use]
pub fn should_render_as_inorganic_text(smiles: &str) -> bool {
    has_inorganic_elements(smiles) || is_ionic_compound(smiles)
}
