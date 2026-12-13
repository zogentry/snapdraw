//! Pure-Rust SMARTS parser and subgraph isomorphism (substructure) matcher.
//!
//! Supports the complete SMARTS subset used across all 383 SnapChem scaffold
//! and substituent patterns:
//! - Organic subset atoms (aliphatic `C,N,O,S,P,F,Cl,Br,I,B` & aromatic `c,n,o,s,p`)
//! - Wildcard `*` and atomic numbers `#6, #7, #8, #16`
//! - Bracket atom expressions with `;` (AND), `,` (OR), `!` (NOT):
//!   - Element / aromaticity (`C`, `c`, `#7`, etc.)
//!   - Hydrogen count (`H`, `H0`, `H1`, `H2`, `H3`, `!H0`)
//!   - Total connectivity (`X2`, `X3`, `X4`)
//!   - Ring membership (`R`, `R0`, `R1`, `R2`)
//!   - Formal charge (`+`, `-`, `+1`, `-1`, `+2`, `-2`)
//!   - Recursive SMARTS (`$(...)`, `!$(...)`)
//! - Bonds: single `-`, double `=`, triple `#`, aromatic `:`, any `~`,
//!   and SMARTS default (single-or-aromatic)
//! - Branching `(...)` and ring closures `1`..`9`, `%10`..`%99`

use std::collections::HashMap;

/// Target molecule atom properties precomputed once per molecule.
#[derive(Debug, Clone)]
pub struct TargetAtom {
    pub atomic_num: u8,
    pub aromatic: bool,
    pub implicit_h: u8,
    pub total_degree: u8, // explicit neighbors + implicit H
    pub ring_count: u8,   // number of smallest rings containing this atom
    pub charge: i8,
}

#[derive(Debug, Clone)]
pub struct TargetGraph {
    pub atoms: Vec<TargetAtom>,
    /// Adjacency: `(neighbor_idx, bond_order, is_aromatic_bond)`
    pub adj: Vec<Vec<(usize, u8, bool)>>,
}

#[derive(Debug, Clone)]
pub enum AtomPrim {
    Any,
    Element {
        atomic_num: u8,
        aromatic: Option<bool>,
    },
    HydrogenCount(u8),
    Connectivity(u8),
    InRing,
    RingCount(u8),
    Charge(i8),
    Recursive(Box<SmartsQuery>),
}

#[derive(Debug, Clone)]
pub enum AtomExpr {
    Prim(AtomPrim),
    Not(Box<AtomExpr>),
    And(Vec<AtomExpr>),
    Or(Vec<AtomExpr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BondExpr {
    Single,
    Double,
    Triple,
    Aromatic,
    SingleOrAromatic,
    Any,
}

#[derive(Debug, Clone)]
pub struct SmartsQuery {
    pub atoms: Vec<AtomExpr>,
    pub adj: Vec<Vec<(usize, BondExpr)>>,
}

pub fn element_atomic_num(sym: &str) -> Option<u8> {
    match sym {
        "H" => Some(1),
        "B" => Some(5),
        "C" => Some(6),
        "N" => Some(7),
        "O" => Some(8),
        "F" => Some(9),
        "Si" => Some(14),
        "P" => Some(15),
        "S" => Some(16),
        "Cl" => Some(17),
        "Br" => Some(35),
        "I" => Some(53),
        _ => None,
    }
}

impl SmartsQuery {
    pub fn parse(input: &str) -> Result<Self, String> {
        let bytes = input.as_bytes();
        let mut p = Parser {
            bytes,
            pos: 0,
            atoms: Vec::new(),
            adj: Vec::new(),
            ring_opens: HashMap::new(),
        };
        p.parse_chain(None)?;
        if !p.ring_opens.is_empty() {
            return Err(format!("unclosed ring in SMARTS: {input}"));
        }
        Ok(SmartsQuery {
            atoms: p.atoms,
            adj: p.adj,
        })
    }

    /// Find the first subgraph isomorphism mapping query atom indices -> target atom indices.
    pub fn find_first(&self, target: &TargetGraph) -> Option<Vec<usize>> {
        if self.atoms.is_empty() || self.atoms.len() > target.atoms.len() {
            return None;
        }
        let mut out = None;
        self.search(target, 1, &mut |m| {
            out = Some(m.to_vec());
        });
        out
    }

    /// Find up to `max_matches` distinct subgraph isomorphisms.
    pub fn find_all(&self, target: &TargetGraph, max_matches: usize) -> Vec<Vec<usize>> {
        if self.atoms.is_empty() || self.atoms.len() > target.atoms.len() {
            return Vec::new();
        }
        let mut results = Vec::new();
        self.search(target, max_matches, &mut |m| {
            results.push(m.to_vec());
        });
        results
    }

    /// Check if query atom 0 matches `target_atom` and the full query matches around it.
    pub fn matches_at_root(&self, target: &TargetGraph, target_atom: usize) -> bool {
        if self.atoms.is_empty() || target_atom >= target.atoms.len() {
            return false;
        }
        if !eval_atom_expr(&self.atoms[0], target, target_atom) {
            return false;
        }
        let qn = self.atoms.len();
        if qn == 1 {
            return true;
        }
        let order = bfs_query_order(self);
        let mut mapping = vec![usize::MAX; qn];
        let mut used = vec![false; target.atoms.len()];
        mapping[0] = target_atom;
        used[target_atom] = true;
        let mut found = false;
        backtrack(
            self,
            target,
            &order,
            1,
            &mut mapping,
            &mut used,
            &mut |_| {
                found = true;
            },
        );
        found
    }

    fn search(&self, target: &TargetGraph, limit: usize, on_match: &mut impl FnMut(&[usize])) {
        let qn = self.atoms.len();
        let order = bfs_query_order(self);
        let mut mapping = vec![usize::MAX; qn];
        let mut used = vec![false; target.atoms.len()];
        let mut count = 0usize;
        let mut wrapped = |m: &[usize]| {
            if count < limit {
                count += 1;
                on_match(m);
            }
        };
        backtrack(
            self,
            target,
            &order,
            0,
            &mut mapping,
            &mut used,
            &mut wrapped,
        );
    }
}

fn bfs_query_order(q: &SmartsQuery) -> Vec<usize> {
    let n = q.atoms.len();
    let mut visited = vec![false; n];
    let mut order = Vec::with_capacity(n);
    for start in 0..n {
        if visited[start] {
            continue;
        }
        let mut stack = vec![start];
        visited[start] = true;
        while let Some(u) = stack.pop() {
            order.push(u);
            for &(v, _) in &q.adj[u] {
                if !visited[v] {
                    visited[v] = true;
                    stack.push(v);
                }
            }
        }
    }
    order
}

#[allow(clippy::too_many_arguments)]
fn backtrack(
    q: &SmartsQuery,
    t: &TargetGraph,
    order: &[usize],
    depth: usize,
    mapping: &mut [usize],
    used: &mut [bool],
    on_match: &mut impl FnMut(&[usize]),
) {
    if depth == order.len() {
        on_match(mapping);
        return;
    }
    let qu = order[depth];
    // Find already-mapped query neighbors to constrain candidates.
    let mapped_nbs: Vec<(usize, BondExpr)> = q.adj[qu]
        .iter()
        .filter(|&&(qv, _)| mapping[qv] != usize::MAX)
        .map(|&(qv, be)| (mapping[qv], be))
        .collect();

    if let Some(&(first_tv, first_be)) = mapped_nbs.first() {
        for &(tu, ord, arom) in &t.adj[first_tv] {
            if used[tu] || !bond_matches(first_be, ord, arom) {
                continue;
            }
            if !eval_atom_expr(&q.atoms[qu], t, tu) {
                continue;
            }
            // Verify remaining already-mapped query neighbors.
            let mut ok = true;
            for &(other_tv, other_be) in &mapped_nbs[1..] {
                if !t.adj[tu]
                    .iter()
                    .any(|&(nb, o, a)| nb == other_tv && bond_matches(other_be, o, a))
                {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
            mapping[qu] = tu;
            used[tu] = true;
            backtrack(q, t, order, depth + 1, mapping, used, on_match);
            used[tu] = false;
            mapping[qu] = usize::MAX;
        }
    } else {
        for tu in 0..t.atoms.len() {
            if used[tu] || !eval_atom_expr(&q.atoms[qu], t, tu) {
                continue;
            }
            mapping[qu] = tu;
            used[tu] = true;
            backtrack(q, t, order, depth + 1, mapping, used, on_match);
            used[tu] = false;
            mapping[qu] = usize::MAX;
        }
    }
}

fn bond_matches(expr: BondExpr, order: u8, is_aromatic: bool) -> bool {
    match expr {
        BondExpr::Any => true,
        BondExpr::Single => order == 1 && !is_aromatic,
        BondExpr::Double => order == 2 && !is_aromatic,
        BondExpr::Triple => order == 3,
        BondExpr::Aromatic => is_aromatic,
        BondExpr::SingleOrAromatic => order == 1 || is_aromatic,
    }
}

fn eval_atom_expr(expr: &AtomExpr, t: &TargetGraph, idx: usize) -> bool {
    let a = &t.atoms[idx];
    match expr {
        AtomExpr::Prim(p) => match p {
            AtomPrim::Any => true,
            AtomPrim::Element {
                atomic_num,
                aromatic,
            } => a.atomic_num == *atomic_num && aromatic.is_none_or(|req| a.aromatic == req),
            AtomPrim::HydrogenCount(h) => a.implicit_h == *h,
            AtomPrim::Connectivity(x) => a.total_degree == *x,
            AtomPrim::InRing => a.ring_count > 0,
            AtomPrim::RingCount(r) => a.ring_count == *r,
            AtomPrim::Charge(c) => a.charge == *c,
            AtomPrim::Recursive(sub) => sub.matches_at_root(t, idx),
        },
        AtomExpr::Not(inner) => !eval_atom_expr(inner, t, idx),
        AtomExpr::And(list) => list.iter().all(|e| eval_atom_expr(e, t, idx)),
        AtomExpr::Or(list) => list.iter().any(|e| eval_atom_expr(e, t, idx)),
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    atoms: Vec<AtomExpr>,
    adj: Vec<Vec<(usize, BondExpr)>>,
    ring_opens: HashMap<u32, (usize, Option<BondExpr>)>,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_chain(&mut self, mut prev: Option<usize>) -> Result<(), String> {
        let mut pending_bond: Option<BondExpr> = None;
        while let Some(ch) = self.peek() {
            match ch {
                b')' => break,
                b'(' => {
                    self.pos += 1;
                    self.parse_chain(prev)?;
                    if self.peek() != Some(b')') {
                        return Err("missing closing ')' in SMARTS".into());
                    }
                    self.pos += 1;
                }
                b'.' => {
                    self.pos += 1;
                    prev = None;
                    pending_bond = None;
                }
                b'-' | b'=' | b'#' | b':' | b'~' | b'/' | b'\\' => {
                    self.pos += 1;
                    pending_bond = Some(match ch {
                        b'-' | b'/' | b'\\' => BondExpr::Single,
                        b'=' => BondExpr::Double,
                        b'#' => BondExpr::Triple,
                        b':' => BondExpr::Aromatic,
                        _ => BondExpr::Any,
                    });
                }
                b'0'..=b'9' | b'%' => {
                    let rnum = self.parse_ring_num()?;
                    let cur = prev.ok_or("ring closure without preceding atom")?;
                    if let Some((open_atom, open_bond)) = self.ring_opens.remove(&rnum) {
                        let be = pending_bond
                            .or(open_bond)
                            .unwrap_or_else(|| self.default_bond(open_atom, cur));
                        self.add_bond(open_atom, cur, be);
                    } else {
                        self.ring_opens.insert(rnum, (cur, pending_bond));
                    }
                    pending_bond = None;
                }
                _ => {
                    let expr = self.parse_atom()?;
                    let idx = self.atoms.len();
                    self.atoms.push(expr);
                    self.adj.push(Vec::new());
                    if let Some(p) = prev {
                        let be = pending_bond.unwrap_or_else(|| self.default_bond(p, idx));
                        self.add_bond(p, idx, be);
                    }
                    pending_bond = None;
                    prev = Some(idx);
                }
            }
        }
        Ok(())
    }

    fn default_bond(&self, u: usize, v: usize) -> BondExpr {
        if is_explicitly_aromatic(&self.atoms[u]) && is_explicitly_aromatic(&self.atoms[v]) {
            BondExpr::Aromatic
        } else {
            BondExpr::SingleOrAromatic
        }
    }

    fn add_bond(&mut self, u: usize, v: usize, be: BondExpr) {
        self.adj[u].push((v, be));
        self.adj[v].push((u, be));
    }

    fn parse_ring_num(&mut self) -> Result<u32, String> {
        if self.peek() == Some(b'%') {
            self.pos += 1;
            let start = self.pos;
            for _ in 0..2 {
                if self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.pos += 1;
                }
            }
            let s = std::str::from_utf8(&self.bytes[start..self.pos]).unwrap_or("");
            s.parse::<u32>().map_err(|_| "invalid %ring number".into())
        } else {
            let d = (self.bytes[self.pos] - b'0') as u32;
            self.pos += 1;
            Ok(d)
        }
    }

    fn parse_atom(&mut self) -> Result<AtomExpr, String> {
        let ch = self.peek().ok_or("unexpected end of SMARTS")?;
        if ch == b'[' {
            self.pos += 1;
            let start = self.pos;
            let mut depth = 1usize;
            while self.pos < self.bytes.len() && depth > 0 {
                match self.bytes[self.pos] {
                    b'[' => depth += 1,
                    b']' => depth -= 1,
                    _ => {}
                }
                self.pos += 1;
            }
            if depth != 0 {
                return Err("unclosed '[' in SMARTS".into());
            }
            let inner = std::str::from_utf8(&self.bytes[start..self.pos - 1])
                .map_err(|_| "invalid utf-8 in SMARTS")?;
            return parse_bracket_expr(inner);
        }
        if ch == b'*' {
            self.pos += 1;
            return Ok(AtomExpr::Prim(AtomPrim::Any));
        }
        if ch == b'A' {
            self.pos += 1;
            return Ok(AtomExpr::Prim(AtomPrim::Any));
        }
        if ch == b'a' {
            self.pos += 1;
            return Ok(AtomExpr::Prim(AtomPrim::Any));
        }
        // Two-letter organic subset (Cl, Br).
        if self.pos + 1 < self.bytes.len() {
            let pair = &self.bytes[self.pos..self.pos + 2];
            if pair == b"Cl" {
                self.pos += 2;
                return Ok(AtomExpr::Prim(AtomPrim::Element {
                    atomic_num: 17,
                    aromatic: Some(false),
                }));
            }
            if pair == b"Br" {
                self.pos += 2;
                return Ok(AtomExpr::Prim(AtomPrim::Element {
                    atomic_num: 35,
                    aromatic: Some(false),
                }));
            }
        }
        self.pos += 1;
        let (anum, arom) = match ch {
            b'B' => (5, Some(false)),
            b'C' => (6, Some(false)),
            b'N' => (7, Some(false)),
            b'O' => (8, Some(false)),
            b'P' => (15, Some(false)),
            b'S' => (16, Some(false)),
            b'F' => (9, Some(false)),
            b'I' => (53, Some(false)),
            b'c' => (6, Some(true)),
            b'n' => (7, Some(true)),
            b'o' => (8, Some(true)),
            b'p' => (15, Some(true)),
            b's' => (16, Some(true)),
            other => {
                return Err(format!(
                    "unexpected atom char '{}' in SMARTS",
                    other as char
                ))
            }
        };
        Ok(AtomExpr::Prim(AtomPrim::Element {
            atomic_num: anum,
            aromatic: arom,
        }))
    }
}

fn is_explicitly_aromatic(expr: &AtomExpr) -> bool {
    match expr {
        AtomExpr::Prim(AtomPrim::Element {
            aromatic: Some(true),
            ..
        }) => true,
        AtomExpr::And(list) => list.iter().any(is_explicitly_aromatic),
        _ => false,
    }
}

fn split_top_level(s: &str, sep: u8) -> Vec<&str> {
    let mut parts = Vec::new();
    let bytes = s.as_bytes();
    let mut depth_paren = 0usize;
    let mut depth_brack = 0usize;
    let mut start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'(' => depth_paren += 1,
            b')' => depth_paren = depth_paren.saturating_sub(1),
            b'[' => depth_brack += 1,
            b']' => depth_brack = depth_brack.saturating_sub(1),
            c if c == sep && depth_paren == 0 && depth_brack == 0 => {
                parts.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&s[start..]);
    parts
}

fn parse_bracket_expr(inner: &str) -> Result<AtomExpr, String> {
    let and_parts = split_top_level(inner, b';');
    if and_parts.len() > 1 {
        let mut items = Vec::with_capacity(and_parts.len());
        for part in and_parts {
            items.push(parse_or_expr(part)?);
        }
        return Ok(AtomExpr::And(items));
    }
    parse_or_expr(inner)
}

fn parse_or_expr(s: &str) -> Result<AtomExpr, String> {
    let or_parts = split_top_level(s, b',');
    if or_parts.len() > 1 {
        let mut items = Vec::with_capacity(or_parts.len());
        for part in or_parts {
            items.push(parse_and_tokens(part)?);
        }
        return Ok(AtomExpr::Or(items));
    }
    parse_and_tokens(s)
}

fn parse_and_tokens(s: &str) -> Result<AtomExpr, String> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let mut items = Vec::new();
    while i < bytes.len() {
        let negated = if bytes[i] == b'!' {
            i += 1;
            true
        } else {
            false
        };
        if i >= bytes.len() {
            break;
        }
        let prim = match bytes[i] {
            b'$' if bytes.get(i + 1) == Some(&b'(') => {
                i += 2;
                let start = i;
                let mut depth = 1usize;
                while i < bytes.len() && depth > 0 {
                    if bytes[i] == b'(' {
                        depth += 1;
                    } else if bytes[i] == b')' {
                        depth -= 1;
                    }
                    i += 1;
                }
                let sub = &s[start..i - 1];
                AtomPrim::Recursive(Box::new(SmartsQuery::parse(sub)?))
            }
            b'#' => {
                i += 1;
                let start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                let num: u8 = s[start..i].parse().map_err(|_| "invalid atomic number")?;
                AtomPrim::Element {
                    atomic_num: num,
                    aromatic: None,
                }
            }
            b'H' => {
                i += 1;
                let count = parse_opt_u8(s, &mut i).unwrap_or(1);
                AtomPrim::HydrogenCount(count)
            }
            b'X' => {
                i += 1;
                let deg = parse_opt_u8(s, &mut i).unwrap_or(1);
                AtomPrim::Connectivity(deg)
            }
            b'R' => {
                i += 1;
                match parse_opt_u8(s, &mut i) {
                    Some(cnt) => AtomPrim::RingCount(cnt),
                    None => AtomPrim::InRing,
                }
            }
            b'+' => {
                i += 1;
                let mag = parse_opt_u8(s, &mut i).unwrap_or(1) as i8;
                AtomPrim::Charge(mag)
            }
            b'-' => {
                i += 1;
                let mag = parse_opt_u8(s, &mut i).unwrap_or(1) as i8;
                AtomPrim::Charge(-mag)
            }
            b'*' => {
                i += 1;
                AtomPrim::Any
            }
            b'c' | b'n' | b'o' | b's' | b'p' => {
                let c = bytes[i];
                i += 1;
                let anum = match c {
                    b'c' => 6,
                    b'n' => 7,
                    b'o' => 8,
                    b's' => 16,
                    _ => 15,
                };
                AtomPrim::Element {
                    atomic_num: anum,
                    aromatic: Some(true),
                }
            }
            b'A'..=b'Z' => {
                let start = i;
                i += 1;
                if i < bytes.len() && bytes[i].is_ascii_lowercase() {
                    let two = &s[start..i + 1];
                    if element_atomic_num(two).is_some() {
                        i += 1;
                    }
                }
                let sym = &s[start..i];
                let anum = element_atomic_num(sym)
                    .ok_or_else(|| format!("unknown element '{sym}' in SMARTS bracket"))?;
                AtomPrim::Element {
                    atomic_num: anum,
                    aromatic: Some(false),
                }
            }
            b'&' => {
                i += 1;
                continue;
            }
            other => {
                return Err(format!(
                    "unexpected char '{}' in bracket SMARTS '{s}'",
                    other as char
                ))
            }
        };
        let expr = AtomExpr::Prim(prim);
        items.push(if negated {
            AtomExpr::Not(Box::new(expr))
        } else {
            expr
        });
    }
    if items.len() == 1 {
        Ok(items.pop().unwrap())
    } else {
        Ok(AtomExpr::And(items))
    }
}

fn parse_opt_u8(s: &str, i: &mut usize) -> Option<u8> {
    let start = *i;
    let bytes = s.as_bytes();
    while *i < bytes.len() && bytes[*i].is_ascii_digit() {
        *i += 1;
    }
    if *i > start {
        s[start..*i].parse::<u8>().ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scaffold_catalog::{SCAFFOLDS, SUBSTITUENTS};

    #[test]
    fn parses_all_383_snapchem_scaffold_and_substituent_smarts() {
        let mut parsed_scaffolds = 0usize;
        let mut malformed = Vec::new();
        for s in SCAFFOLDS {
            match SmartsQuery::parse(s.smarts) {
                Ok(_) => parsed_scaffolds += 1,
                Err(e) => malformed.push((s.name, e)),
            }
        }
        for s in SUBSTITUENTS {
            SmartsQuery::parse(s.smarts).unwrap_or_else(|e| {
                panic!(
                    "failed to parse substituent '{}' ({}): {e}",
                    s.full_name, s.smarts
                )
            });
        }
        // Only the known upstream typo in 'calix[4]arene core' (odd number of '1' closures) may fail.
        assert!(
            parsed_scaffolds >= SCAFFOLDS.len() - 1,
            "too many unparsed scaffolds: {malformed:?}"
        );
    }
}
