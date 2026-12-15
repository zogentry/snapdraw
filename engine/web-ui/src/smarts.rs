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

use std::collections::{HashMap, VecDeque};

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
    Aromatic(bool),
    Element {
        atomic_num: u8,
        aromatic: Option<bool>,
    },
    HydrogenCount(u8),
    Connectivity(u8),
    ExplicitDegree(u8),
    Valence(u8),
    InRing,
    RingCount(u8),
    RingSize(u8),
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
    snapdraw_core::elements::element_by_symbol(sym).map(|e| e.atomic_number)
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

fn bfs_distances_without_edge(
    t: &TargetGraph,
    start: usize,
    edge_u: usize,
    edge_v: usize,
    max_dist: usize,
) -> Vec<usize> {
    let n = t.atoms.len();
    let mut dist = vec![usize::MAX; n];
    let mut q = VecDeque::new();
    dist[start] = 0;
    q.push_back(start);
    while let Some(cur) = q.pop_front() {
        if dist[cur] >= max_dist {
            continue;
        }
        for &(nb, _, _) in &t.adj[cur] {
            if (cur == edge_u && nb == edge_v) || (cur == edge_v && nb == edge_u) {
                continue;
            }
            if dist[nb] == usize::MAX {
                dist[nb] = dist[cur] + 1;
                q.push_back(nb);
            }
        }
    }
    dist
}

fn atom_in_ring_of_size(t: &TargetGraph, idx: usize, target_size: u8) -> bool {
    if target_size == 0 {
        return t.atoms[idx].ring_count == 0;
    }
    let size = usize::from(target_size);
    if size < 3 || size > t.atoms.len() {
        return false;
    }
    let target_path_len = size - 1;
    let max_from_idx = size / 2;
    let d_idx = bfs_distances_without_edge(t, idx, usize::MAX, usize::MAX, max_from_idx);
    for u in 0..t.atoms.len() {
        if d_idx[u] > max_from_idx {
            continue;
        }
        for &(v, _, _) in &t.adj[u] {
            if u >= v || d_idx[v] > max_from_idx {
                continue;
            }
            let du = bfs_distances_without_edge(t, u, u, v, target_path_len);
            if du[v] != target_path_len || du[idx] == usize::MAX {
                continue;
            }
            let dv = bfs_distances_without_edge(t, v, u, v, target_path_len);
            if dv[idx] != usize::MAX && du[idx] + dv[idx] == target_path_len {
                return true;
            }
        }
    }
    false
}

fn eval_atom_expr(expr: &AtomExpr, t: &TargetGraph, idx: usize) -> bool {
    let a = &t.atoms[idx];
    match expr {
        AtomExpr::Prim(p) => match p {
            AtomPrim::Any => true,
            AtomPrim::Aromatic(req) => a.aromatic == *req,
            AtomPrim::Element {
                atomic_num,
                aromatic,
            } => a.atomic_num == *atomic_num && aromatic.is_none_or(|req| a.aromatic == req),
            AtomPrim::HydrogenCount(h) => a.implicit_h == *h,
            AtomPrim::Connectivity(x) => a.total_degree == *x,
            AtomPrim::ExplicitDegree(d) => t.adj[idx].len() == usize::from(*d),
            AtomPrim::Valence(v) => {
                let bond_sum: u16 = t.adj[idx].iter().map(|&(_, ord, _)| u16::from(ord)).sum();
                bond_sum + u16::from(a.implicit_h) == u16::from(*v)
            }
            AtomPrim::InRing => a.ring_count > 0,
            AtomPrim::RingCount(r) => a.ring_count == *r,
            AtomPrim::RingSize(n) => atom_in_ring_of_size(t, idx, *n),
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
            return Ok(AtomExpr::Prim(AtomPrim::Aromatic(false)));
        }
        if ch == b'a' {
            self.pos += 1;
            return Ok(AtomExpr::Prim(AtomPrim::Aromatic(true)));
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
            b'b' => (5, Some(true)),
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
        AtomExpr::Prim(AtomPrim::Aromatic(true)) => true,
        AtomExpr::Prim(AtomPrim::Element {
            aromatic: Some(true),
            ..
        }) => true,
        AtomExpr::And(list) => list.iter().any(is_explicitly_aromatic),
        AtomExpr::Or(list) => !list.is_empty() && list.iter().all(is_explicitly_aromatic),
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

fn is_charge_only_segment(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'+' | b'-' => {
                let sign = bytes[i];
                let mut count = 0usize;
                while i < bytes.len() && bytes[i] == sign {
                    count += 1;
                    i += 1;
                }
                if count == 1 {
                    while i < bytes.len() && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            b'&' => i += 1,
            _ => return false,
        }
    }
    true
}

fn parse_bracket_expr(inner: &str) -> Result<AtomExpr, String> {
    let and_parts = split_top_level(inner, b';');
    if and_parts.len() > 1 {
        let mut items = Vec::with_capacity(and_parts.len());
        for (idx, part) in and_parts.iter().enumerate() {
            let sibling_has_non_charge = and_parts
                .iter()
                .enumerate()
                .any(|(j, other)| j != idx && !is_charge_only_segment(other));
            items.push(parse_or_expr(part, !sibling_has_non_charge)?);
        }
        return Ok(AtomExpr::And(items));
    }
    parse_or_expr(inner, true)
}

fn parse_or_expr(s: &str, allow_standalone_h: bool) -> Result<AtomExpr, String> {
    let or_parts = split_top_level(s, b',');
    if or_parts.len() > 1 {
        let mut items = Vec::with_capacity(or_parts.len());
        for part in or_parts {
            items.push(parse_and_tokens(part, allow_standalone_h)?);
        }
        return Ok(AtomExpr::Or(items));
    }
    parse_and_tokens(s, allow_standalone_h)
}

#[derive(Clone)]
enum ParsedToken {
    Prim(AtomPrim, bool),
    BareH,
}

fn try_two_letter_element(s: &str, i: usize) -> Option<u8> {
    let bytes = s.as_bytes();
    if i + 1 < bytes.len() && bytes[i + 1].is_ascii_lowercase() {
        element_atomic_num(&s[i..i + 2])
    } else {
        None
    }
}

fn parse_and_tokens(s: &str, allow_standalone_h: bool) -> Result<AtomExpr, String> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let mut tokens: Vec<ParsedToken> = Vec::new();
    while i < bytes.len() {
        let negated = if bytes[i] == b'!' {
            i += 1;
            true
        } else {
            false
        };
        if i >= bytes.len() {
            return Err(format!("dangling '!' in SMARTS bracket '{s}'"));
        }
        match bytes[i] {
            b'&' => {
                if negated {
                    return Err(format!("unexpected '!&' in SMARTS bracket '{s}'"));
                }
                i += 1;
                continue;
            }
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
                if depth != 0 {
                    return Err(format!("unclosed '$(' in SMARTS bracket '{s}'"));
                }
                let sub = &s[start..i - 1];
                tokens.push(ParsedToken::Prim(
                    AtomPrim::Recursive(Box::new(SmartsQuery::parse(sub)?)),
                    negated,
                ));
            }
            b'#' => {
                i += 1;
                let start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                let num: u8 = s[start..i].parse().map_err(|_| "invalid atomic number")?;
                tokens.push(ParsedToken::Prim(
                    AtomPrim::Element {
                        atomic_num: num,
                        aromatic: None,
                    },
                    negated,
                ));
            }
            b'H' => {
                if let Some(anum) = try_two_letter_element(s, i) {
                    i += 2;
                    tokens.push(ParsedToken::Prim(
                        AtomPrim::Element {
                            atomic_num: anum,
                            aromatic: Some(false),
                        },
                        negated,
                    ));
                } else {
                    i += 1;
                    if let Some(count) = parse_opt_u8(s, &mut i) {
                        tokens.push(ParsedToken::Prim(AtomPrim::HydrogenCount(count), negated));
                    } else if !negated {
                        tokens.push(ParsedToken::BareH);
                    } else {
                        tokens.push(ParsedToken::Prim(AtomPrim::HydrogenCount(1), true));
                    }
                }
            }
            b'X' => {
                if let Some(anum) = try_two_letter_element(s, i) {
                    i += 2;
                    tokens.push(ParsedToken::Prim(
                        AtomPrim::Element {
                            atomic_num: anum,
                            aromatic: Some(false),
                        },
                        negated,
                    ));
                } else {
                    i += 1;
                    let deg = parse_opt_u8(s, &mut i).unwrap_or(1);
                    tokens.push(ParsedToken::Prim(AtomPrim::Connectivity(deg), negated));
                }
            }
            b'D' => {
                if let Some(anum) = try_two_letter_element(s, i) {
                    i += 2;
                    tokens.push(ParsedToken::Prim(
                        AtomPrim::Element {
                            atomic_num: anum,
                            aromatic: Some(false),
                        },
                        negated,
                    ));
                } else {
                    i += 1;
                    let deg = parse_opt_u8(s, &mut i).unwrap_or(1);
                    tokens.push(ParsedToken::Prim(AtomPrim::ExplicitDegree(deg), negated));
                }
            }
            b'R' => {
                if let Some(anum) = try_two_letter_element(s, i) {
                    i += 2;
                    tokens.push(ParsedToken::Prim(
                        AtomPrim::Element {
                            atomic_num: anum,
                            aromatic: Some(false),
                        },
                        negated,
                    ));
                } else {
                    i += 1;
                    let prim = match parse_opt_u8(s, &mut i) {
                        Some(cnt) => AtomPrim::RingCount(cnt),
                        None => AtomPrim::InRing,
                    };
                    tokens.push(ParsedToken::Prim(prim, negated));
                }
            }
            b'r' => {
                i += 1;
                let prim = match parse_opt_u8(s, &mut i) {
                    Some(cnt) => AtomPrim::RingSize(cnt),
                    None => AtomPrim::InRing,
                };
                tokens.push(ParsedToken::Prim(prim, negated));
            }
            b'v' => {
                i += 1;
                let val = parse_opt_u8(s, &mut i).unwrap_or(1);
                tokens.push(ParsedToken::Prim(AtomPrim::Valence(val), negated));
            }
            b'+' => {
                let mut count = 0i8;
                while i < bytes.len() && bytes[i] == b'+' {
                    count = count.saturating_add(1);
                    i += 1;
                }
                let mag = if count == 1 {
                    parse_opt_u8(s, &mut i).map_or(1, |v| v.min(127) as i8)
                } else {
                    count
                };
                tokens.push(ParsedToken::Prim(AtomPrim::Charge(mag), negated));
            }
            b'-' => {
                let mut count = 0i8;
                while i < bytes.len() && bytes[i] == b'-' {
                    count = count.saturating_add(1);
                    i += 1;
                }
                let mag = if count == 1 {
                    parse_opt_u8(s, &mut i).map_or(1, |v| v.min(127) as i8)
                } else {
                    count
                };
                tokens.push(ParsedToken::Prim(AtomPrim::Charge(-mag), negated));
            }
            b'*' => {
                i += 1;
                tokens.push(ParsedToken::Prim(AtomPrim::Any, negated));
            }
            b'a' => {
                i += 1;
                tokens.push(ParsedToken::Prim(AtomPrim::Aromatic(true), negated));
            }
            b'b' | b'c' | b'n' | b'o' | b's' | b'p' => {
                let c = bytes[i];
                i += 1;
                let anum = match c {
                    b'b' => 5,
                    b'c' => 6,
                    b'n' => 7,
                    b'o' => 8,
                    b's' => 16,
                    _ => 15,
                };
                tokens.push(ParsedToken::Prim(
                    AtomPrim::Element {
                        atomic_num: anum,
                        aromatic: Some(true),
                    },
                    negated,
                ));
            }
            b'A' => {
                let is_r_digit = bytes.get(i + 1) == Some(&b'r')
                    && bytes.get(i + 2).is_some_and(u8::is_ascii_digit);
                if !is_r_digit {
                    if let Some(anum) = try_two_letter_element(s, i) {
                        i += 2;
                        tokens.push(ParsedToken::Prim(
                            AtomPrim::Element {
                                atomic_num: anum,
                                aromatic: Some(false),
                            },
                            negated,
                        ));
                        continue;
                    }
                }
                i += 1;
                tokens.push(ParsedToken::Prim(AtomPrim::Aromatic(false), negated));
            }
            b'B'..=b'Z' => {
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
                tokens.push(ParsedToken::Prim(
                    AtomPrim::Element {
                        atomic_num: anum,
                        aromatic: Some(false),
                    },
                    negated,
                ));
            }
            other => {
                return Err(format!(
                    "unexpected char '{}' in bracket SMARTS '{s}'",
                    other as char
                ))
            }
        }
    }
    if tokens.is_empty() {
        return Err("empty SMARTS bracket expression".into());
    }
    let has_non_charge_other = tokens
        .iter()
        .any(|t| matches!(t, ParsedToken::Prim(p, _) if !matches!(p, AtomPrim::Charge(_))));
    let standalone_h = allow_standalone_h
        && !has_non_charge_other
        && tokens
            .iter()
            .filter(|t| matches!(t, ParsedToken::BareH))
            .count()
            == 1;
    let mut items = Vec::with_capacity(tokens.len());
    for tok in tokens {
        let (prim, negated) = match tok {
            ParsedToken::Prim(p, neg) => (p, neg),
            ParsedToken::BareH => {
                if standalone_h {
                    (
                        AtomPrim::Element {
                            atomic_num: 1,
                            aromatic: None,
                        },
                        false,
                    )
                } else {
                    (AtomPrim::HydrogenCount(1), false)
                }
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
        assert_eq!(
            parsed_scaffolds,
            SCAFFOLDS.len(),
            "unparsed scaffolds: {malformed:?}"
        );
    }

    fn mk_target(
        atoms: &[(u8, bool, u8, u8, i8)],
        bonds: &[(usize, usize, u8, bool)],
    ) -> TargetGraph {
        let mut adj = vec![Vec::new(); atoms.len()];
        for &(u, v, ord, arom) in bonds {
            adj[u].push((v, ord, arom));
            adj[v].push((u, ord, arom));
        }
        let target_atoms = atoms
            .iter()
            .enumerate()
            .map(
                |(i, &(atomic_num, aromatic, implicit_h, ring_count, charge))| TargetAtom {
                    atomic_num,
                    aromatic,
                    implicit_h,
                    total_degree: (adj[i].len() as u8).saturating_add(implicit_h),
                    ring_count,
                    charge,
                },
            )
            .collect();
        TargetGraph {
            atoms: target_atoms,
            adj,
        }
    }

    fn benzene_target() -> TargetGraph {
        mk_target(
            &[(6, true, 1, 1, 0); 6],
            &[
                (0, 1, 2, true),
                (1, 2, 1, true),
                (2, 3, 2, true),
                (3, 4, 1, true),
                (4, 5, 2, true),
                (5, 0, 1, true),
            ],
        )
    }

    fn cyclohexane_target() -> TargetGraph {
        mk_target(
            &[(6, false, 2, 1, 0); 6],
            &[
                (0, 1, 1, false),
                (1, 2, 1, false),
                (2, 3, 1, false),
                (3, 4, 1, false),
                (4, 5, 1, false),
                (5, 0, 1, false),
            ],
        )
    }

    #[test]
    fn aromatic_and_aliphatic_primitives_a_and_big_a_work_inside_and_outside_brackets() {
        let benz = benzene_target();
        let cyc = cyclohexane_target();
        let pyr = mk_target(
            &[
                (7, true, 0, 1, 0),
                (6, true, 1, 1, 0),
                (6, true, 1, 1, 0),
                (6, true, 1, 1, 0),
                (6, true, 1, 1, 0),
                (6, true, 1, 1, 0),
            ],
            &[
                (0, 1, 2, true),
                (1, 2, 1, true),
                (2, 3, 2, true),
                (3, 4, 1, true),
                (4, 5, 2, true),
                (5, 0, 1, true),
            ],
        );

        let q_arom_brack = SmartsQuery::parse("[a]").unwrap();
        let q_aliph_brack = SmartsQuery::parse("[A]").unwrap();
        assert_eq!(q_arom_brack.find_all(&benz, 10).len(), 6);
        assert!(q_arom_brack.find_first(&cyc).is_none());
        assert_eq!(q_aliph_brack.find_all(&cyc, 10).len(), 6);
        assert!(q_aliph_brack.find_first(&benz).is_none());

        // Outside brackets `a` / `A` are aromatic / aliphatic (never `*`)
        let q_arom_ring = SmartsQuery::parse("a1aaaaa1").unwrap();
        let q_aliph_ring = SmartsQuery::parse("A1AAAAA1").unwrap();
        assert!(q_arom_ring.find_first(&benz).is_some());
        assert!(q_arom_ring.find_first(&pyr).is_some());
        assert!(q_arom_ring.find_first(&cyc).is_none());
        assert!(q_aliph_ring.find_first(&cyc).is_some());
        assert!(q_aliph_ring.find_first(&benz).is_none());

        // [#6;a] vs [#6;A]
        assert_eq!(
            SmartsQuery::parse("[#6;a]")
                .unwrap()
                .find_all(&pyr, 10)
                .len(),
            5
        );
        assert!(SmartsQuery::parse("[#6;A]")
            .unwrap()
            .find_first(&pyr)
            .is_none());
    }

    #[test]
    fn standalone_hydrogen_vs_attached_h_count_and_multichar_charges() {
        // Explicit H-C-H methane fragment vs implicit-H ethane
        let ch_explicit = mk_target(
            &[(6, false, 3, 0, 0), (1, false, 0, 0, 0)],
            &[(0, 1, 1, false)],
        );
        let implicit_ch = mk_target(
            &[(6, false, 1, 0, 0), (6, false, 3, 0, 0)],
            &[(0, 1, 1, false)],
        );

        let q_h_atom = SmartsQuery::parse("[H]").unwrap();
        assert_eq!(q_h_atom.find_all(&ch_explicit, 10), vec![vec![1]]);
        assert!(q_h_atom.find_first(&implicit_ch).is_none());

        let q_hf = SmartsQuery::parse("[H,F]").unwrap();
        assert_eq!(q_hf.find_all(&ch_explicit, 10), vec![vec![1]]);
        assert!(q_hf.find_first(&implicit_ch).is_none());

        let q_ch = SmartsQuery::parse("[C;H]").unwrap();
        assert_eq!(q_ch.find_all(&implicit_ch, 10), vec![vec![0]]);
        assert!(q_ch.find_first(&ch_explicit).is_none());

        let q_h1 = SmartsQuery::parse("[H1]").unwrap();
        assert_eq!(q_h1.find_all(&implicit_ch, 10), vec![vec![0]]);
        assert!(SmartsQuery::parse("[!H0]")
            .unwrap()
            .find_first(&implicit_ch)
            .is_some());

        // Multi-char charges: [++], [--], [Fe+++], [H+], [H-]
        let ions = mk_target(
            &[
                (26, false, 0, 0, 2), // Fe2+
                (26, false, 0, 0, 3), // Fe3+
                (26, false, 0, 0, 1), // Fe+
                (8, false, 0, 0, -2), // O2-
                (8, false, 1, 0, -1), // OH-
                (1, false, 0, 0, 1),  // H+
            ],
            &[],
        );
        assert_eq!(
            SmartsQuery::parse("[++]").unwrap().find_all(&ions, 10),
            vec![vec![0]]
        );
        assert_eq!(
            SmartsQuery::parse("[Fe++]").unwrap().find_all(&ions, 10),
            vec![vec![0]]
        );
        assert_eq!(
            SmartsQuery::parse("[Fe+++]").unwrap().find_all(&ions, 10),
            vec![vec![1]]
        );
        assert_eq!(
            SmartsQuery::parse("[--]").unwrap().find_all(&ions, 10),
            vec![vec![3]]
        );
        assert_eq!(
            SmartsQuery::parse("[H+]").unwrap().find_all(&ions, 10),
            vec![vec![5]]
        );
        assert_eq!(
            SmartsQuery::parse("[+2]").unwrap().find_all(&ions, 10),
            vec![vec![0]]
        );
        assert_eq!(
            SmartsQuery::parse("[-2]").unwrap().find_all(&ions, 10),
            vec![vec![3]]
        );
    }

    #[test]
    fn ring_size_explicit_degree_and_valence_primitives() {
        // Indole: 6-membered benzene (0..=5) fused on (4,5) to 5-membered pyrrole (4,5,6,7,8)
        let indole = mk_target(
            &[
                (6, true, 1, 1, 0), // 0 benzene-only
                (6, true, 1, 1, 0), // 1 benzene-only
                (6, true, 1, 1, 0), // 2 benzene-only
                (6, true, 1, 1, 0), // 3 benzene-only
                (6, true, 0, 2, 0), // 4 bridgehead
                (6, true, 0, 2, 0), // 5 bridgehead
                (7, true, 1, 1, 0), // 6 pyrrole-only
                (6, true, 1, 1, 0), // 7 pyrrole-only
                (6, true, 1, 1, 0), // 8 pyrrole-only
            ],
            &[
                (0, 1, 2, true),
                (1, 2, 1, true),
                (2, 3, 2, true),
                (3, 4, 1, true),
                (4, 5, 2, true),
                (5, 0, 1, true),
                (5, 6, 1, true),
                (6, 7, 1, true),
                (7, 8, 2, true),
                (8, 4, 1, true),
            ],
        );

        let mut r5: Vec<usize> = SmartsQuery::parse("[r5]")
            .unwrap()
            .find_all(&indole, 20)
            .into_iter()
            .map(|m| m[0])
            .collect();
        r5.sort_unstable();
        assert_eq!(r5, vec![4, 5, 6, 7, 8]);

        let mut r6: Vec<usize> = SmartsQuery::parse("[r6]")
            .unwrap()
            .find_all(&indole, 20)
            .into_iter()
            .map(|m| m[0])
            .collect();
        r6.sort_unstable();
        assert_eq!(r6, vec![0, 1, 2, 3, 4, 5]);

        // Composite 9-perimeter must NOT match r9
        assert!(SmartsQuery::parse("[r9]")
            .unwrap()
            .find_first(&indole)
            .is_none());

        // Bicyclo[3.2.1]octane: bridgeheads 0 & 4, bridges 0-1-2-3-4 (6-ring with 0-7-4), 0-5-6-4 (5-ring with 0-7-4)
        let bicyclo = mk_target(
            &[
                (6, false, 1, 2, 0), // 0 bridgehead (D3)
                (6, false, 2, 1, 0), // 1
                (6, false, 2, 1, 0), // 2
                (6, false, 2, 1, 0), // 3
                (6, false, 1, 2, 0), // 4 bridgehead (D3)
                (6, false, 2, 1, 0), // 5
                (6, false, 2, 1, 0), // 6
                (6, false, 2, 2, 0), // 7 shared 1-atom bridge -> lies in both r5 and r6!
            ],
            &[
                (0, 1, 1, false),
                (1, 2, 1, false),
                (2, 3, 1, false),
                (3, 4, 1, false),
                (0, 5, 1, false),
                (5, 6, 1, false),
                (6, 4, 1, false),
                (0, 7, 1, false),
                (7, 4, 1, false),
            ],
        );
        assert!(SmartsQuery::parse("[r5]")
            .unwrap()
            .matches_at_root(&bicyclo, 7));
        assert!(SmartsQuery::parse("[r6]")
            .unwrap()
            .matches_at_root(&bicyclo, 7));
        assert!(SmartsQuery::parse("[r7]")
            .unwrap()
            .find_first(&bicyclo)
            .is_none());

        // Sulfone: C-S(=O)(=O)-C -> S has explicit degree D4, total valence v6; C has D1, X4, v4
        let dmso2 = mk_target(
            &[
                (6, false, 3, 0, 0),  // 0 CH3 (D1, X4, v4)
                (16, false, 0, 0, 0), // 1 S (D4, X4, v6)
                (8, false, 0, 0, 0),  // 2 =O (D1, X1, v2)
                (8, false, 0, 0, 0),  // 3 =O (D1, X1, v2)
                (6, false, 3, 0, 0),  // 4 CH3 (D1, X4, v4)
            ],
            &[
                (0, 1, 1, false),
                (1, 2, 2, false),
                (1, 3, 2, false),
                (1, 4, 1, false),
            ],
        );
        assert_eq!(
            SmartsQuery::parse("[SD4v6]").unwrap().find_all(&dmso2, 10),
            vec![vec![1]]
        );
        assert!(SmartsQuery::parse("[SD3v6]")
            .unwrap()
            .find_first(&dmso2)
            .is_none());
        assert_eq!(
            SmartsQuery::parse("[CD1v4]").unwrap().find_all(&dmso2, 10),
            vec![vec![0], vec![4]]
        );
        assert_eq!(
            SmartsQuery::parse("[Ar6]")
                .unwrap()
                .find_all(&bicyclo, 10)
                .len(),
            6
        );

        // Two-letter elements He, Hg, Dy, Rh, Ar still parse cleanly and reject malformed brackets
        assert!(SmartsQuery::parse("[He]").is_ok());
        assert!(SmartsQuery::parse("[Hg]").is_ok());
        assert!(SmartsQuery::parse("[Dy]").is_ok());
        assert!(SmartsQuery::parse("[Rh]").is_ok());
        assert!(SmartsQuery::parse("[Ar]").is_ok());
        assert!(SmartsQuery::parse("[]").is_err());
        assert!(SmartsQuery::parse("[!]").is_err());
        assert!(SmartsQuery::parse("[$(CC]").is_err());
    }
}
