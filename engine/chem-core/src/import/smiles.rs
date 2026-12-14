use super::common::{
    assign_molecule_ids, count_distinct_molecules, kekulize_aromatic_bonds, IMPORT_CENTER_X,
    IMPORT_CENTER_Y,
};
use crate::elements::element_by_symbol;
use crate::layout::{layout_2d_graph, normalize_scene_scale};
use crate::model::{
    AtomId, AtomNode, BondEdge, BondId, BondOrder, BondStereo, CoreError, MoleculeId, SceneSnapshot,
};
use std::collections::{HashMap, VecDeque};

#[derive(Clone, Copy)]
enum SmilesBondSpec {
    Implicit,
    Explicit(BondOrder),
    Aromatic,
    Up,
    Down,
}

#[derive(Clone, Copy)]
enum SmilesChiral {
    None,
    At,   // '@' counter-clockwise
    AtAt, // '@@' clockwise
}

struct ParsedBracketAtom {
    element: String,
    label: Option<String>,
    charge: i32,
    isotope: Option<u32>,
    aromatic: bool,
    explicit_h: Option<u32>,
    chiral: SmilesChiral,
}

#[derive(Clone, Copy)]
enum SmilesLigandSlot {
    Bond(usize),
    ImplicitH,
}

struct RingOpen {
    atom_idx: usize,
    bond_spec: SmilesBondSpec,
    open_slot_pos: usize,
}

fn parse_bracket_isotope(content: &str, bytes: &[u8], i: &mut usize) -> Option<u32> {
    let iso_start = *i;
    while *i < bytes.len() && bytes[*i].is_ascii_digit() {
        *i += 1;
    }
    if *i > iso_start {
        content[iso_start..*i]
            .parse::<u32>()
            .ok()
            .filter(|&v| v > 0)
    } else {
        None
    }
}

fn parse_bracket_element(
    content: &str,
    bytes: &[u8],
    i: &mut usize,
) -> Result<(String, bool, Option<String>), CoreError> {
    let len = bytes.len();
    if *i >= len || (!bytes[*i].is_ascii_alphabetic() && bytes[*i] != b'*') {
        return Err(CoreError::InvalidInput(format!(
            "Invalid SMILES bracket atom [{content}]"
        )));
    }
    if bytes[*i] == b'*' {
        *i += 1;
        return Ok(("C".to_owned(), false, Some("*".to_owned())));
    }
    let first = bytes[*i] as char;
    let is_arom = first.is_ascii_lowercase();
    *i += 1;
    let mut sym = first.to_ascii_uppercase().to_string();
    if *i < len && bytes[*i].is_ascii_lowercase() && bytes[*i] != b'h' {
        let two = format!("{sym}{}", bytes[*i] as char);
        if element_by_symbol(&two).is_some() {
            sym = two;
            *i += 1;
        }
    }
    // Check lowercase `h` only if not followed by something else and forms valid symbol like Rh/Th
    if *i < len && bytes[*i] == b'h' && sym.len() == 1 {
        let two = format!("{sym}h");
        if element_by_symbol(&two).is_some() && !matches!(sym.as_str(), "C" | "N" | "P" | "S") {
            sym = two;
            *i += 1;
        }
    }
    if element_by_symbol(&sym).is_none() {
        return Err(CoreError::InvalidInput(format!(
            "Unknown element '{sym}' in SMILES bracket atom [{content}]"
        )));
    }
    Ok((sym, is_arom, None))
}

fn parse_bracket_chiral(bytes: &[u8], i: &mut usize) -> SmilesChiral {
    if *i < bytes.len() && bytes[*i] == b'@' {
        *i += 1;
        if *i < bytes.len() && bytes[*i] == b'@' {
            *i += 1;
            SmilesChiral::AtAt
        } else {
            SmilesChiral::At
        }
    } else {
        SmilesChiral::None
    }
}

fn parse_bracket_explicit_h(content: &str, bytes: &[u8], i: &mut usize) -> Option<u32> {
    if *i >= bytes.len() || bytes[*i] != b'H' {
        return None;
    }
    *i += 1;
    let d_start = *i;
    while *i < bytes.len() && bytes[*i].is_ascii_digit() {
        *i += 1;
    }
    if *i > d_start {
        Some(content[d_start..*i].parse::<u32>().unwrap_or(1))
    } else {
        Some(1)
    }
}

fn parse_bracket_charge(content: &str, bytes: &[u8], i: &mut usize) -> i32 {
    let len = bytes.len();
    if *i >= len || (bytes[*i] != b'+' && bytes[*i] != b'-') {
        return 0;
    }
    let sign = if bytes[*i] == b'+' { 1 } else { -1 };
    *i += 1;
    if *i < len && bytes[*i].is_ascii_digit() {
        let d_start = *i;
        while *i < len && bytes[*i].is_ascii_digit() {
            *i += 1;
        }
        sign * content[d_start..*i].parse::<i32>().unwrap_or(1)
    } else {
        let target = if sign > 0 { b'+' } else { b'-' };
        let mut count = 1i32;
        while *i < len && bytes[*i] == target {
            count += 1;
            *i += 1;
        }
        sign * count
    }
}

fn parse_bracket_atom(content: &str) -> Result<ParsedBracketAtom, CoreError> {
    if content.is_empty() {
        return Err(CoreError::InvalidInput(
            "Empty SMILES bracket atom []".to_owned(),
        ));
    }
    let bytes = content.as_bytes();
    let mut i = 0usize;
    let isotope = parse_bracket_isotope(content, bytes, &mut i);
    let (element, aromatic, label) = parse_bracket_element(content, bytes, &mut i)?;
    let chiral = parse_bracket_chiral(bytes, &mut i);
    let explicit_h = parse_bracket_explicit_h(content, bytes, &mut i);
    let charge = parse_bracket_charge(content, bytes, &mut i);
    if i < bytes.len() && bytes[i] == b':' {
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
    }
    if i < bytes.len() {
        return Err(CoreError::InvalidInput(format!(
            "Invalid SMILES bracket atom [{content}]"
        )));
    }

    Ok(ParsedBracketAtom {
        element,
        label,
        charge,
        isotope,
        aromatic,
        explicit_h,
        chiral,
    })
}

fn parse_cxsmiles_coords(cx_block: &str) -> Option<Vec<(f64, f64)>> {
    // Look for `|(x,y,z;x2,y2,z2;...)|` inside CXSMILES metadata block
    let open = cx_block.find('(')?;
    let close = cx_block[open + 1..].find(')')?;
    let inner = &cx_block[open + 1..open + 1 + close];
    let mut coords = Vec::new();
    for entry in inner.split(';') {
        let mut nums = entry
            .split(',')
            .filter_map(|p| p.trim().parse::<f64>().ok());
        let x = nums.next()?;
        let y = nums.next()?;
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        coords.push((x, y));
    }
    (!coords.is_empty()).then_some(coords)
}

fn split_smiles_and_cx(trimmed: &str) -> (&str, Option<Vec<(f64, f64)>>) {
    let Some(first_ws) = trimmed.find(char::is_whitespace) else {
        return (trimmed, None);
    };
    let head = &trimmed[..first_ws];
    let tail = trimmed[first_ws..].trim();
    let coords = tail.find('|').and_then(|bar_start| {
        tail[bar_start + 1..].find('|').and_then(|bar_end| {
            parse_cxsmiles_coords(&tail[bar_start + 1..bar_start + 1 + bar_end])
        })
    });
    (head, coords)
}

struct NewSmilesAtom {
    element: String,
    label: Option<String>,
    charge: i32,
    isotope: Option<u32>,
    aromatic: bool,
    exp_h: Option<u32>,
    chiral: SmilesChiral,
}

struct SmilesBuilder {
    atoms: Vec<AtomNode>,
    atom_elements: Vec<&'static str>,
    atom_charges: Vec<i32>,
    atom_aromatic: Vec<bool>,
    atom_exp_h: Vec<Option<u32>>,
    atom_chiral: Vec<SmilesChiral>,
    atom_chiral_ligands: Vec<Vec<SmilesLigandSlot>>,
    bond_pairs: Vec<(usize, usize)>,
    bond_orders: Vec<BondOrder>,
    bond_arom: Vec<bool>,
    bond_dirs: Vec<Option<bool>>,
    current: Option<usize>,
    pending_bond: SmilesBondSpec,
    branch_stack: Vec<(Option<usize>, SmilesBondSpec)>,
    ring_closures: HashMap<u32, RingOpen>,
}

impl SmilesBuilder {
    fn new() -> Self {
        Self {
            atoms: Vec::new(),
            atom_elements: Vec::new(),
            atom_charges: Vec::new(),
            atom_aromatic: Vec::new(),
            atom_exp_h: Vec::new(),
            atom_chiral: Vec::new(),
            atom_chiral_ligands: Vec::new(),
            bond_pairs: Vec::new(),
            bond_orders: Vec::new(),
            bond_arom: Vec::new(),
            bond_dirs: Vec::new(),
            current: None,
            pending_bond: SmilesBondSpec::Implicit,
            branch_stack: Vec::new(),
            ring_closures: HashMap::new(),
        }
    }

    fn record_bond_slot(&mut self, atom_idx: usize, bond_idx: usize) {
        let slots = &mut self.atom_chiral_ligands[atom_idx];
        slots.push(SmilesLigandSlot::Bond(bond_idx));
        if slots.len() == 1
            && !matches!(self.atom_chiral[atom_idx], SmilesChiral::None)
            && self.atom_exp_h[atom_idx] == Some(1)
        {
            slots.push(SmilesLigandSlot::ImplicitH);
        }
    }

    fn push_bond(&mut self, u: usize, v: usize, spec: SmilesBondSpec) -> Option<usize> {
        if u == v {
            return None;
        }
        let (order, is_arom, dir) = match spec {
            SmilesBondSpec::Explicit(ord) => (ord, false, None),
            SmilesBondSpec::Aromatic => (BondOrder::Single, true, None),
            SmilesBondSpec::Up => (BondOrder::Single, false, Some(true)),
            SmilesBondSpec::Down => (BondOrder::Single, false, Some(false)),
            SmilesBondSpec::Implicit => {
                if self.atom_aromatic[u] && self.atom_aromatic[v] {
                    (BondOrder::Single, true, None)
                } else {
                    (BondOrder::Single, false, None)
                }
            }
        };
        let bi = self.bond_pairs.len();
        self.bond_pairs.push((u, v));
        self.bond_orders.push(order);
        self.bond_arom.push(is_arom);
        self.bond_dirs.push(dir);
        Some(bi)
    }

    fn push_atom_and_connect(&mut self, spec: NewSmilesAtom) {
        let idx = self.atoms.len();
        let static_el = element_by_symbol(&spec.element).map_or("C", |e| e.symbol);
        self.atom_elements.push(static_el);
        self.atom_charges.push(spec.charge);
        self.atom_aromatic.push(spec.aromatic);
        self.atom_exp_h.push(spec.exp_h);
        self.atom_chiral.push(spec.chiral);
        self.atom_chiral_ligands.push(Vec::new());
        self.atoms.push(AtomNode {
            id: AtomId((idx + 1) as u64),
            x: 0.0,
            y: 0.0,
            element: spec.element,
            label: spec.label,
            charge: spec.charge,
            isotope: spec.isotope,
            molecule_id: MoleculeId::new("mol-1"),
        });
        if let Some(prev_idx) = self.current {
            if let Some(bi) = self.push_bond(prev_idx, idx, self.pending_bond) {
                self.record_bond_slot(prev_idx, bi);
                self.record_bond_slot(idx, bi);
            }
        }
        self.current = Some(idx);
        self.pending_bond = SmilesBondSpec::Implicit;
    }

    fn handle_ring_token(
        &mut self,
        smiles_core: &str,
        bytes: &[u8],
        i: &mut usize,
    ) -> Result<(), CoreError> {
        let ch = bytes[*i];
        let ring_num: u32 = if ch == b'%' {
            if *i + 2 >= bytes.len()
                || !bytes[*i + 1].is_ascii_digit()
                || !bytes[*i + 2].is_ascii_digit()
            {
                return Err(CoreError::InvalidInput(
                    "Invalid %nn ring closure in SMILES.".to_owned(),
                ));
            }
            let val = smiles_core[*i + 1..*i + 3].parse::<u32>().unwrap_or(0);
            *i += 3;
            val
        } else {
            let val = u32::from(ch - b'0');
            *i += 1;
            val
        };
        let Some(curr_idx) = self.current else {
            return Err(CoreError::InvalidInput(
                "SMILES ring closure without preceding atom.".to_owned(),
            ));
        };
        if let Some(open) = self.ring_closures.remove(&ring_num) {
            let spec = match self.pending_bond {
                SmilesBondSpec::Implicit => open.bond_spec,
                other => other,
            };
            if let Some(bi) = self.push_bond(open.atom_idx, curr_idx, spec) {
                if let Some(slot) =
                    self.atom_chiral_ligands[open.atom_idx].get_mut(open.open_slot_pos)
                {
                    *slot = SmilesLigandSlot::Bond(bi);
                }
                self.record_bond_slot(curr_idx, bi);
            }
        } else {
            let open_slot_pos = self.atom_chiral_ligands[curr_idx].len();
            self.atom_chiral_ligands[curr_idx].push(SmilesLigandSlot::Bond(usize::MAX));
            if open_slot_pos == 0
                && !matches!(self.atom_chiral[curr_idx], SmilesChiral::None)
                && self.atom_exp_h[curr_idx] == Some(1)
            {
                self.atom_chiral_ligands[curr_idx].push(SmilesLigandSlot::ImplicitH);
            }
            self.ring_closures.insert(
                ring_num,
                RingOpen {
                    atom_idx: curr_idx,
                    bond_spec: self.pending_bond,
                    open_slot_pos,
                },
            );
        }
        self.pending_bond = SmilesBondSpec::Implicit;
        Ok(())
    }

    fn handle_bracket_token(&mut self, smiles_core: &str, i: &mut usize) -> Result<(), CoreError> {
        let close_rel = smiles_core[*i + 1..]
            .find(']')
            .ok_or_else(|| CoreError::InvalidInput("Unclosed '[' in SMILES atom.".to_owned()))?;
        let content = &smiles_core[*i + 1..*i + 1 + close_rel];
        *i += 2 + close_rel;
        let parsed = parse_bracket_atom(content)?;
        self.push_atom_and_connect(NewSmilesAtom {
            element: parsed.element,
            label: parsed.label,
            charge: parsed.charge,
            isotope: parsed.isotope,
            aromatic: parsed.aromatic,
            exp_h: parsed.explicit_h,
            chiral: parsed.chiral,
        });
        Ok(())
    }

    fn handle_organic_token(&mut self, bytes: &[u8], i: &mut usize) -> Result<(), CoreError> {
        let len = bytes.len();
        let ch = bytes[*i];
        let (sym, is_arom, custom_lbl, consumed) = if ch == b'*' {
            ("C".to_owned(), false, Some("*".to_owned()), 1usize)
        } else if ch == b'C' && *i + 1 < len && bytes[*i + 1] == b'l' {
            ("Cl".to_owned(), false, None, 2)
        } else if ch == b'B' && *i + 1 < len && bytes[*i + 1] == b'r' {
            ("Br".to_owned(), false, None, 2)
        } else if matches!(ch, b'B' | b'C' | b'N' | b'O' | b'P' | b'S' | b'F' | b'I') {
            ((ch as char).to_string(), false, None, 1)
        } else if matches!(ch, b'b' | b'c' | b'n' | b'o' | b'p' | b's') {
            ((ch as char).to_ascii_uppercase().to_string(), true, None, 1)
        } else {
            return Err(CoreError::InvalidInput(format!(
                "Unexpected SMILES token '{}' at index {}",
                ch as char, *i
            )));
        };
        *i += consumed;
        self.push_atom_and_connect(NewSmilesAtom {
            element: sym,
            label: custom_lbl,
            charge: 0,
            isotope: None,
            aromatic: is_arom,
            exp_h: None,
            chiral: SmilesChiral::None,
        });
        Ok(())
    }

    fn step_token(
        &mut self,
        smiles_core: &str,
        bytes: &[u8],
        i: &mut usize,
    ) -> Result<(), CoreError> {
        let ch = bytes[*i];
        match ch {
            b'.' => {
                self.current = None;
                self.pending_bond = SmilesBondSpec::Implicit;
                *i += 1;
            }
            b'(' => {
                self.branch_stack.push((self.current, self.pending_bond));
                self.pending_bond = SmilesBondSpec::Implicit;
                *i += 1;
            }
            b')' => {
                let Some((saved_atom, saved_bond)) = self.branch_stack.pop() else {
                    return Err(CoreError::InvalidInput(
                        "Unmatched ')' in SMILES string.".to_owned(),
                    ));
                };
                self.current = saved_atom;
                self.pending_bond = saved_bond;
                *i += 1;
            }
            b'-' | b'=' | b'#' | b':' | b'/' | b'\\' => {
                self.pending_bond = match ch {
                    b'-' => SmilesBondSpec::Explicit(BondOrder::Single),
                    b'=' => SmilesBondSpec::Explicit(BondOrder::Double),
                    b'#' => SmilesBondSpec::Explicit(BondOrder::Triple),
                    b':' => SmilesBondSpec::Aromatic,
                    b'/' => SmilesBondSpec::Up,
                    _ => SmilesBondSpec::Down,
                };
                *i += 1;
            }
            b'0'..=b'9' | b'%' => self.handle_ring_token(smiles_core, bytes, i)?,
            b'[' => self.handle_bracket_token(smiles_core, i)?,
            _ => self.handle_organic_token(bytes, i)?,
        }
        Ok(())
    }
}

fn det3(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
        + a[2] * (b[0] * c[1] - b[1] * c[0])
}

fn ligand_unit_vec(
    slot: SmilesLigandSlot,
    center_idx: usize,
    bond_pairs: &[(usize, usize)],
    atoms: &[AtomNode],
    wedge_bi: Option<usize>,
    z_val: f64,
) -> Option<[f64; 3]> {
    match slot {
        SmilesLigandSlot::ImplicitH => Some([0.0, 0.0, 0.0]),
        SmilesLigandSlot::Bond(bi) => {
            let &(u, v) = bond_pairs.get(bi)?;
            let other = if u == center_idx { v } else { u };
            let dx = atoms[other].x - atoms[center_idx].x;
            let dy = -(atoms[other].y - atoms[center_idx].y);
            let len = dx.hypot(dy);
            if len < 1e-6 {
                return None;
            }
            let z = if wedge_bi == Some(bi) { z_val } else { 0.0 };
            Some([dx / len, dy / len, z])
        }
    }
}

fn apply_chiral_wedges(
    atom_chiral: &[SmilesChiral],
    atom_chiral_ligands: &[Vec<SmilesLigandSlot>],
    bond_pairs: &[(usize, usize)],
    atoms: &[AtomNode],
    bonds: &mut [BondEdge],
) {
    for (center_idx, &chiral) in atom_chiral.iter().enumerate() {
        if matches!(chiral, SmilesChiral::None) {
            continue;
        }
        let slots = &atom_chiral_ligands[center_idx];
        let mut candidates: Vec<usize> = bond_pairs
            .iter()
            .enumerate()
            .filter(|&(bi, &(a, b))| {
                (a == center_idx || b == center_idx) && bonds[bi].order == BondOrder::Single
            })
            .map(|(bi, _)| bi)
            .collect();
        if candidates.is_empty() {
            continue;
        }

        let valid_four = slots.len() == 4
            && slots
                .iter()
                .all(|s| !matches!(s, SmilesLigandSlot::Bond(usize::MAX)));

        let mut best_bi = candidates[0];
        let mut best_vol = 0.0f64;
        let mut best_score = (false, false, false, false, -1i64);

        for &bi in &candidates {
            let (u, v) = bond_pairs[bi];
            let other = if u == center_idx { v } else { u };
            let not_already_stereo = bonds[bi].stereo == BondStereo::None;
            let is_exocyclic =
                !bfs_reachable_without_bond(center_idx, bi, atoms.len(), bond_pairs)[other];
            let other_not_chiral = matches!(atom_chiral[other], SmilesChiral::None);

            let vol = if valid_four {
                let v0 = ligand_unit_vec(slots[0], center_idx, bond_pairs, atoms, Some(bi), 1.0);
                let v1 = ligand_unit_vec(slots[1], center_idx, bond_pairs, atoms, Some(bi), 1.0);
                let v2 = ligand_unit_vec(slots[2], center_idx, bond_pairs, atoms, Some(bi), 1.0);
                let v3 = ligand_unit_vec(slots[3], center_idx, bond_pairs, atoms, Some(bi), 1.0);
                if let (Some(a), Some(b), Some(c), Some(d)) = (v0, v1, v2, v3) {
                    det3(
                        [a[0] - d[0], a[1] - d[1], a[2] - d[2]],
                        [b[0] - d[0], b[1] - d[1], b[2] - d[2]],
                        [c[0] - d[0], c[1] - d[1], c[2] - d[2]],
                    )
                } else {
                    0.0
                }
            } else {
                0.0
            };

            let score = (
                not_already_stereo,
                is_exocyclic,
                other_not_chiral,
                vol.abs() > 1e-3,
                (vol.abs() * 1e6).round() as i64,
            );
            if score > best_score {
                best_score = score;
                best_bi = bi;
                best_vol = vol;
            }
        }
        candidates.clear();

        let (u, v) = bond_pairs[best_bi];
        let other = if u == center_idx { v } else { u };
        bonds[best_bi].a = atoms[center_idx].id;
        bonds[best_bi].b = atoms[other].id;
        bonds[best_bi].stereo = if best_vol.abs() >= 1e-5 {
            match chiral {
                SmilesChiral::AtAt => {
                    if best_vol < 0.0 {
                        BondStereo::Wedge
                    } else {
                        BondStereo::Dash
                    }
                }
                SmilesChiral::At => {
                    if best_vol > 0.0 {
                        BondStereo::Wedge
                    } else {
                        BondStereo::Dash
                    }
                }
                SmilesChiral::None => BondStereo::None,
            }
        } else {
            match chiral {
                SmilesChiral::AtAt => BondStereo::Wedge,
                SmilesChiral::At => BondStereo::Dash,
                SmilesChiral::None => BondStereo::None,
            }
        };
    }
}

fn bfs_reachable_without_bond(
    start: usize,
    skip_bond: usize,
    atom_count: usize,
    bond_pairs: &[(usize, usize)],
) -> Vec<bool> {
    let mut seen = vec![false; atom_count];
    let mut q = VecDeque::new();
    seen[start] = true;
    q.push_back(start);
    while let Some(curr) = q.pop_front() {
        for (obi, &(a, b)) in bond_pairs.iter().enumerate() {
            if obi == skip_bond {
                continue;
            }
            let nxt = if a == curr {
                b
            } else if b == curr {
                a
            } else {
                continue;
            };
            if !seen[nxt] {
                seen[nxt] = true;
                q.push_back(nxt);
            }
        }
    }
    seen
}

fn reflect_v_subtree(
    bond_idx: usize,
    u: usize,
    v: usize,
    bond_pairs: &[(usize, usize)],
    atoms: &mut [AtomNode],
    axis: (f64, f64, f64),
) {
    let (ax, ay, alen2) = axis;
    let sub_seen = bfs_reachable_without_bond(v, bond_idx, atoms.len(), bond_pairs);
    let ux = atoms[u].x;
    let uy = atoms[u].y;
    let len = alen2.sqrt();
    let tx = ax / len;
    let ty = ay / len;
    for (idx, in_sub) in sub_seen.into_iter().enumerate() {
        if in_sub && idx != u {
            let rx = atoms[idx].x - ux;
            let ry = atoms[idx].y - uy;
            let proj = rx * tx + ry * ty;
            atoms[idx].x = ux + 2.0 * proj * tx - rx;
            atoms[idx].y = uy + 2.0 * proj * ty - ry;
        }
    }
}

fn apply_alkene_ez_geometry(
    atoms: &mut [AtomNode],
    bond_pairs: &[(usize, usize)],
    bond_orders: &[BondOrder],
    bond_dirs: &[Option<bool>],
) {
    let mut adj_dirs: Vec<Vec<(usize, bool)>> = vec![Vec::new(); atoms.len()];
    for (bi, &(u, v)) in bond_pairs.iter().enumerate() {
        if let Some(is_up) = bond_dirs[bi] {
            // Forward bond u->v: direction out from u is `is_up`; reverse v->u is flipped `!is_up`
            adj_dirs[u].push((v, is_up));
            adj_dirs[v].push((u, !is_up));
        }
    }
    for (bi, &(u, v)) in bond_pairs.iter().enumerate() {
        if bond_orders[bi] != BondOrder::Double {
            continue;
        }
        let Some(&(nbr_u, dir_from_u)) = adj_dirs[u].iter().find(|&&(w, _)| w != v) else {
            continue;
        };
        let Some(&(nbr_v, dir_from_v)) = adj_dirs[v].iter().find(|&&(w, _)| w != u) else {
            continue;
        };
        if bfs_reachable_without_bond(u, bi, atoms.len(), bond_pairs)[v] {
            continue; // Skip ring double bonds
        }
        // In SMILES along left-to-right `nbr_u -(d1)-> u = v -(d2)-> nbr_v`:
        // direction toward u is `!dir_from_u`; if `(!dir_from_u) == dir_from_v`, groups are opposite (trans).
        let want_same_side = (!dir_from_u) != dir_from_v;
        let ax = atoms[v].x - atoms[u].x;
        let ay = atoms[v].y - atoms[u].y;
        let alen2 = ax * ax + ay * ay;
        if alen2 < 1e-6 {
            continue;
        }
        let cross_u = ax * (atoms[nbr_u].y - atoms[u].y) - ay * (atoms[nbr_u].x - atoms[u].x);
        let cross_v = ax * (atoms[nbr_v].y - atoms[u].y) - ay * (atoms[nbr_v].x - atoms[u].x);
        if cross_u.abs() < 1e-4 || cross_v.abs() < 1e-4 {
            continue;
        }
        let currently_same_side = (cross_u > 0.0) == (cross_v > 0.0);
        if want_same_side != currently_same_side {
            reflect_v_subtree(bi, u, v, bond_pairs, atoms, (ax, ay, alen2));
        }
    }
}

/// Decode a SMILES or CXSMILES string into a [`SceneSnapshot`] with clean 2D coordinates.
pub fn parse_smiles(input: &str) -> Result<SceneSnapshot, CoreError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidInput("SMILES input is empty.".to_owned()));
    }
    let (smiles_core, cx_coords) = split_smiles_and_cx(trimmed);
    if smiles_core.is_empty() {
        return Err(CoreError::InvalidInput("Missing SMILES string.".to_owned()));
    }

    let bytes = smiles_core.as_bytes();
    let mut builder = SmilesBuilder::new();
    let mut i = 0usize;
    while i < bytes.len() {
        builder.step_token(smiles_core, bytes, &mut i)?;
    }

    if !builder.branch_stack.is_empty() {
        return Err(CoreError::InvalidInput(
            "Unclosed branch '(' in SMILES string.".to_owned(),
        ));
    }
    if !builder.ring_closures.is_empty() {
        return Err(CoreError::InvalidInput(
            "Unclosed ring digit in SMILES string.".to_owned(),
        ));
    }
    if builder.atoms.is_empty() {
        return Err(CoreError::InvalidInput("SMILES parsed 0 atoms.".to_owned()));
    }

    kekulize_aromatic_bonds(
        &builder.atom_elements,
        &builder.atom_charges,
        &builder.atom_aromatic,
        &builder.atom_exp_h,
        &builder.bond_pairs,
        &mut builder.bond_orders,
        &builder.bond_arom,
    );

    let mut atoms = builder.atoms;
    let mut bonds: Vec<BondEdge> = builder
        .bond_pairs
        .iter()
        .enumerate()
        .map(|(bi, &(u, v))| {
            BondEdge::new(
                BondId((bi + 1) as u64),
                atoms[u].id,
                atoms[v].id,
                builder.bond_orders[bi],
                BondStereo::None,
                None,
            )
        })
        .collect();

    if let Some(coords) = cx_coords.filter(|c| c.len() == atoms.len()) {
        for (idx, &(x, y)) in coords.iter().enumerate() {
            atoms[idx].x = x;
            atoms[idx].y = y;
        }
        normalize_scene_scale(&mut atoms, &bonds, true, IMPORT_CENTER_X, IMPORT_CENTER_Y);
    } else {
        layout_2d_graph(&mut atoms, &bonds, IMPORT_CENTER_X, IMPORT_CENTER_Y);
    }

    apply_alkene_ez_geometry(
        &mut atoms,
        &builder.bond_pairs,
        &builder.bond_orders,
        &builder.bond_dirs,
    );
    apply_chiral_wedges(
        &builder.atom_chiral,
        &builder.atom_chiral_ligands,
        &builder.bond_pairs,
        &atoms,
        &mut bonds,
    );
    assign_molecule_ids(&mut atoms, &bonds);
    let next_molecule_seq = count_distinct_molecules(&atoms);

    Ok(SceneSnapshot {
        next_atom_id: (atoms.len() + 1) as u64,
        next_bond_id: (bonds.len() + 1) as u64,
        next_molecule_seq,
        atoms,
        bonds,
        arrows: Vec::new(),
        texts: Vec::new(),
        molecule_safety: Default::default(),
        rects: Vec::new(),
    })
}
