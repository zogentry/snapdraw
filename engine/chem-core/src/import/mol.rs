use super::common::{
    assign_molecule_ids, build_bond_edges, count_distinct_molecules, kekulize_aromatic_bonds,
    normalize_atom_symbol_with_iso, IMPORT_CENTER_X, IMPORT_CENTER_Y,
};
use crate::elements::element_by_symbol;
use crate::layout::normalize_scene_scale;
use crate::model::{
    AtomId, AtomNode, BondEdge, BondId, BondOrder, BondStereo, CoreError, MoleculeId, SceneSnapshot,
};
use std::collections::HashMap;

struct MolBondBuffers {
    pairs: Vec<(usize, usize)>,
    orders: Vec<BondOrder>,
    arom: Vec<bool>,
    stereos: Vec<BondStereo>,
}

impl MolBondBuffers {
    fn with_capacity(cap: usize) -> Self {
        Self {
            pairs: Vec::with_capacity(cap),
            orders: Vec::with_capacity(cap),
            arom: Vec::with_capacity(cap),
            stereos: Vec::with_capacity(cap),
        }
    }
}

fn map_mol_v2000_charge(code: i32) -> i32 {
    match code {
        1 => 3,
        2 => 2,
        3 => 1,
        5 => -1,
        6 => -2,
        7 => -3,
        _ => 0,
    }
}

fn slice_cols(line: &str, start: usize, end: usize) -> &str {
    let bytes = line.as_bytes();
    if start >= bytes.len() {
        return "";
    }
    let clamped_end = end.min(bytes.len());
    // All CTFile ASCII columns are ASCII, fall back cleanly on UTF-8 boundary
    std::str::from_utf8(&bytes[start..clamped_end])
        .unwrap_or("")
        .trim()
}

fn rejoin_v3000_lines(lines: &[&str]) -> Vec<String> {
    let mut joined = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if let Some(rest) = lines[i].strip_prefix("M  V30 ") {
            let mut acc = rest.to_owned();
            while acc.ends_with('-') && i + 1 < lines.len() {
                acc.pop();
                i += 1;
                if let Some(cont) = lines[i].strip_prefix("M  V30 ") {
                    acc.push_str(cont);
                } else {
                    break;
                }
            }
            joined.push(acc);
        }
        i += 1;
    }
    joined
}

struct V3000Builder {
    atoms: Vec<AtomNode>,
    atom_id_map: HashMap<u64, AtomId>,
    atom_elements: Vec<&'static str>,
    atom_charges: Vec<i32>,
    bonds: MolBondBuffers,
    next_atom: u64,
}

impl V3000Builder {
    fn new() -> Self {
        Self {
            atoms: Vec::new(),
            atom_id_map: HashMap::new(),
            atom_elements: Vec::new(),
            atom_charges: Vec::new(),
            bonds: MolBondBuffers::with_capacity(0),
            next_atom: 1,
        }
    }

    fn parse_atom_row(&mut self, tokens: &[&str]) -> Result<(), CoreError> {
        let src_id: u64 = tokens[0].parse().map_err(|_| {
            CoreError::InvalidInput(format!("Invalid V3000 atom ID: {}", tokens[0]))
        })?;
        let sym_raw = tokens[1];
        let x: f64 = tokens[2].parse().unwrap_or(0.0);
        let y: f64 = tokens[3].parse().unwrap_or(0.0);
        let (elem, custom_label, derived_iso) = normalize_atom_symbol_with_iso(sym_raw, false);
        let mut charge = 0i32;
        let mut isotope: Option<u32> = None;
        for kv in tokens.iter().skip(6) {
            if let Some(c) = kv.strip_prefix("CHG=") {
                charge = c.parse().unwrap_or(0);
            } else if let Some(m) = kv.strip_prefix("MASS=") {
                isotope = m.parse().ok();
            }
        }
        let isotope = isotope.or(derived_iso);
        let aid = AtomId(self.next_atom);
        self.next_atom += 1;
        self.atom_id_map.insert(src_id, aid);
        let static_el = element_by_symbol(&elem).map_or("C", |e| e.symbol);
        self.atom_elements.push(static_el);
        self.atom_charges.push(charge);
        self.atoms.push(AtomNode {
            id: aid,
            x,
            y,
            element: elem,
            label: custom_label,
            charge,
            isotope,
            molecule_id: MoleculeId::new("mol-1"),
        });
        Ok(())
    }

    fn parse_bond_row(&mut self, tokens: &[&str]) -> Result<(), CoreError> {
        let typ: u8 = tokens[1].parse().unwrap_or(1);
        let a_src: u64 = tokens[2].parse().map_err(|_| {
            CoreError::InvalidInput(format!("Invalid V3000 bond endpoint: {}", tokens[2]))
        })?;
        let b_src: u64 = tokens[3].parse().map_err(|_| {
            CoreError::InvalidInput(format!("Invalid V3000 bond endpoint: {}", tokens[3]))
        })?;
        let (Some(&aid), Some(&bid)) = (self.atom_id_map.get(&a_src), self.atom_id_map.get(&b_src))
        else {
            return Ok(());
        };
        let (Some(u_idx), Some(v_idx)) = (
            self.atoms.iter().position(|a| a.id == aid),
            self.atoms.iter().position(|a| a.id == bid),
        ) else {
            return Ok(());
        };
        let mut cfg = 0u8;
        for kv in tokens.iter().skip(4) {
            if let Some(c) = kv.strip_prefix("CFG=") {
                cfg = c.parse().unwrap_or(0);
            }
        }
        let (order, is_arom) = match typ {
            2 => (BondOrder::Double, false),
            3 => (BondOrder::Triple, false),
            4 => (BondOrder::Single, true),
            _ => (BondOrder::Single, false),
        };
        let stereo = match (order, cfg) {
            (BondOrder::Single, 1) => BondStereo::Wedge,
            (BondOrder::Single, 3) => BondStereo::Dash,
            (BondOrder::Single, 2) => BondStereo::Racemic,
            (BondOrder::Double, 2) => BondStereo::DoubleEither,
            _ => BondStereo::None,
        };
        self.bonds.pairs.push((u_idx, v_idx));
        self.bonds.orders.push(order);
        self.bonds.arom.push(is_arom);
        self.bonds.stereos.push(stereo);
        Ok(())
    }

    fn into_snapshot(mut self) -> Result<SceneSnapshot, CoreError> {
        if self.atoms.is_empty() {
            return Err(CoreError::InvalidInput(
                "V3000 MOL block contains no atoms.".to_owned(),
            ));
        }

        let atom_aromatic = vec![false; self.atoms.len()];
        let atom_exp_h = vec![None; self.atoms.len()];
        kekulize_aromatic_bonds(
            &self.atom_elements,
            &self.atom_charges,
            &atom_aromatic,
            &atom_exp_h,
            &self.bonds.pairs,
            &mut self.bonds.orders,
            &self.bonds.arom,
        );

        let bonds = build_bond_edges(
            &self.atoms,
            &self.bonds.pairs,
            &self.bonds.orders,
            &self.bonds.stereos,
        );
        assign_molecule_ids(&mut self.atoms, &bonds);
        normalize_scene_scale(
            &mut self.atoms,
            &bonds,
            true,
            IMPORT_CENTER_X,
            IMPORT_CENTER_Y,
        );
        let next_molecule_seq = count_distinct_molecules(&self.atoms);

        Ok(SceneSnapshot {
            next_atom_id: self.next_atom,
            next_bond_id: (bonds.len() + 1) as u64,
            next_molecule_seq,
            atoms: self.atoms,
            bonds,
            arrows: Vec::new(),
            texts: Vec::new(),
            molecule_safety: Default::default(),
            rects: Vec::new(),
        })
    }
}

fn parse_mol_v3000(lines: &[&str]) -> Result<SceneSnapshot, CoreError> {
    let joined = rejoin_v3000_lines(lines);
    let mut builder = V3000Builder::new();
    let mut in_atoms = false;
    let mut in_bonds = false;

    for row in &joined {
        let t = row.trim();
        match t {
            "BEGIN ATOM" => in_atoms = true,
            "END ATOM" => in_atoms = false,
            "BEGIN BOND" => in_bonds = true,
            "END BOND" => in_bonds = false,
            _ => {
                let tokens: Vec<&str> = t.split_whitespace().collect();
                if in_atoms && tokens.len() >= 5 {
                    builder.parse_atom_row(&tokens)?;
                } else if in_bonds && tokens.len() >= 4 {
                    builder.parse_bond_row(&tokens)?;
                }
            }
        }
    }

    builder.into_snapshot()
}

fn detect_v2000_counts_idx(lines: &[&str]) -> usize {
    if lines[3].contains("V2000") || lines[3].contains("V3000") {
        3
    } else {
        lines
            .iter()
            .take(5)
            .position(|l| l.contains("V2000") || l.contains("V3000"))
            .unwrap_or(3)
    }
}

fn parse_v2000_atoms(
    lines: &[&str],
    counts_idx: usize,
    n_atoms: usize,
) -> (Vec<AtomNode>, Vec<&'static str>) {
    let mut atoms = Vec::with_capacity(n_atoms);
    let mut atom_elements = Vec::with_capacity(n_atoms);

    for idx in 0..n_atoms {
        let line = lines[counts_idx + 1 + idx];
        let x: f64 = slice_cols(line, 0, 10).parse().unwrap_or(0.0);
        let y: f64 = slice_cols(line, 10, 20).parse().unwrap_or(0.0);
        let sym_raw = slice_cols(line, 31, 34);
        let (elem, label, iso) = normalize_atom_symbol_with_iso(sym_raw, false);
        let chg_code: i32 = slice_cols(line, 36, 39).parse().unwrap_or(0);
        let charge = map_mol_v2000_charge(chg_code);
        atom_elements.push(element_by_symbol(&elem).map_or("C", |e| e.symbol));
        atoms.push(AtomNode {
            id: AtomId((idx + 1) as u64),
            x,
            y,
            element: elem,
            label,
            charge,
            isotope: iso,
            molecule_id: MoleculeId::new("mol-1"),
        });
    }

    (atoms, atom_elements)
}

fn parse_v2000_bonds(
    lines: &[&str],
    start_idx: usize,
    n_atoms: usize,
    n_bonds: usize,
) -> MolBondBuffers {
    let mut out = MolBondBuffers::with_capacity(n_bonds);

    for b_idx in 0..n_bonds {
        let line = lines[start_idx + b_idx];
        let a1: usize = slice_cols(line, 0, 3).parse().unwrap_or(0);
        let a2: usize = slice_cols(line, 3, 6).parse().unwrap_or(0);
        let b_type: u8 = slice_cols(line, 6, 9).parse().unwrap_or(1);
        let b_stereo: u8 = slice_cols(line, 9, 12).parse().unwrap_or(0);
        if a1 == 0 || a2 == 0 || a1 > n_atoms || a2 > n_atoms || a1 == a2 {
            continue;
        }
        let (order, is_arom) = match b_type {
            2 => (BondOrder::Double, false),
            3 => (BondOrder::Triple, false),
            4 => (BondOrder::Single, true),
            _ => (BondOrder::Single, false),
        };
        let stereo = match (order, b_stereo) {
            (BondOrder::Single, 1) => BondStereo::Wedge,
            (BondOrder::Single, 6) => BondStereo::Dash,
            (BondOrder::Single, 4) => BondStereo::Racemic,
            (BondOrder::Double, 3) => BondStereo::DoubleEither,
            _ => BondStereo::None,
        };
        out.pairs.push((a1 - 1, a2 - 1));
        out.orders.push(order);
        out.arom.push(is_arom);
        out.stereos.push(stereo);
    }

    out
}

fn apply_v2000_m_chg(rest: &str, n_atoms: usize, has_m_chg: &mut bool, m_charges: &mut [i32]) {
    let toks: Vec<&str> = rest.split_whitespace().collect();
    let Some(Ok(cnt)) = toks.first().map(|s| s.parse::<usize>()) else {
        return;
    };
    *has_m_chg = true;
    for k in 0..cnt {
        let (Some(idx_s), Some(val_s)) = (toks.get(1 + k * 2), toks.get(2 + k * 2)) else {
            continue;
        };
        if let (Ok(atom_1based), Ok(chg)) = (idx_s.parse::<usize>(), val_s.parse::<i32>()) {
            if atom_1based >= 1 && atom_1based <= n_atoms {
                m_charges[atom_1based - 1] = chg;
            }
        }
    }
}

fn apply_v2000_m_iso(rest: &str, n_atoms: usize, atoms: &mut [AtomNode]) {
    let toks: Vec<&str> = rest.split_whitespace().collect();
    let Some(Ok(cnt)) = toks.first().map(|s| s.parse::<usize>()) else {
        return;
    };
    for k in 0..cnt {
        let (Some(idx_s), Some(val_s)) = (toks.get(1 + k * 2), toks.get(2 + k * 2)) else {
            continue;
        };
        if let (Ok(atom_1based), Ok(iso)) = (idx_s.parse::<usize>(), val_s.parse::<u32>()) {
            if atom_1based >= 1 && atom_1based <= n_atoms && iso > 0 {
                atoms[atom_1based - 1].isotope = Some(iso);
            }
        }
    }
}

fn apply_v2000_alias(
    rest: &str,
    lines: &[&str],
    prop_idx: &mut usize,
    atoms: &mut [AtomNode],
    atom_elements: &mut [&'static str],
) {
    let Ok(atom_1based) = rest.trim().parse::<usize>() else {
        return;
    };
    if atom_1based < 1 || atom_1based > atoms.len() || *prop_idx + 1 >= lines.len() {
        return;
    }
    *prop_idx += 1;
    let alias = lines[*prop_idx].trim();
    if alias.is_empty() {
        return;
    }
    let (elem, lbl, iso) = normalize_atom_symbol_with_iso(alias, true);
    atoms[atom_1based - 1].element = elem.clone();
    atoms[atom_1based - 1].label = lbl.or_else(|| Some(alias.to_owned()));
    if let Some(m) = iso {
        atoms[atom_1based - 1].isotope.get_or_insert(m);
    }
    atom_elements[atom_1based - 1] = element_by_symbol(&elem).map_or("C", |e| e.symbol);
}

fn apply_v2000_properties(
    lines: &[&str],
    start_idx: usize,
    atoms: &mut [AtomNode],
    atom_elements: &mut [&'static str],
) {
    let n_atoms = atoms.len();
    let mut has_m_chg = false;
    let mut m_charges = vec![0i32; n_atoms];
    let mut prop_idx = start_idx;

    while prop_idx < lines.len() {
        let line = lines[prop_idx];
        if line.starts_with("M  END") || line.starts_with("$$$$") {
            break;
        }
        if let Some(rest) = line.strip_prefix("M  CHG") {
            apply_v2000_m_chg(rest, n_atoms, &mut has_m_chg, &mut m_charges);
        } else if let Some(rest) = line.strip_prefix("M  ISO") {
            apply_v2000_m_iso(rest, n_atoms, atoms);
        } else if let Some(rest) = line.strip_prefix("A  ") {
            apply_v2000_alias(rest, lines, &mut prop_idx, atoms, atom_elements);
        }
        prop_idx += 1;
    }

    if has_m_chg {
        for (idx, &chg) in m_charges.iter().enumerate() {
            atoms[idx].charge = chg;
        }
    }
}

fn finalize_v2000_snapshot(
    mut atoms: Vec<AtomNode>,
    atom_elements: &[&str],
    mut bond_buf: MolBondBuffers,
) -> Result<SceneSnapshot, CoreError> {
    let n_atoms = atoms.len();
    if n_atoms == 0 {
        return Err(CoreError::InvalidInput(
            "MOL block contains 0 atoms.".to_owned(),
        ));
    }

    let atom_charges: Vec<i32> = atoms.iter().map(|a| a.charge).collect();
    let atom_aromatic = vec![false; n_atoms];
    let atom_exp_h = vec![None; n_atoms];
    kekulize_aromatic_bonds(
        atom_elements,
        &atom_charges,
        &atom_aromatic,
        &atom_exp_h,
        &bond_buf.pairs,
        &mut bond_buf.orders,
        &bond_buf.arom,
    );

    let bonds = build_bond_edges(&atoms, &bond_buf.pairs, &bond_buf.orders, &bond_buf.stereos);
    assign_molecule_ids(&mut atoms, &bonds);
    normalize_scene_scale(&mut atoms, &bonds, true, IMPORT_CENTER_X, IMPORT_CENTER_Y);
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

/// Decode an MDL `.mol` (V2000 or V3000) block into a scaled [`SceneSnapshot`].
pub fn parse_mol(input: &str) -> Result<SceneSnapshot, CoreError> {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.lines().collect();
    if lines.len() < 4 {
        return Err(CoreError::InvalidInput(
            "MOL input too short: expected at least 4 header/counts lines.".to_owned(),
        ));
    }
    let counts_idx = detect_v2000_counts_idx(&lines);
    let counts_line = lines[counts_idx];
    if counts_line.contains("V3000") || normalized.contains("M  V30 BEGIN ATOM") {
        return parse_mol_v3000(&lines);
    }

    let n_atoms: usize = slice_cols(counts_line, 0, 3).parse().map_err(|_| {
        CoreError::InvalidInput(format!("Invalid V2000 atom count line: \"{counts_line}\""))
    })?;
    let n_bonds: usize = slice_cols(counts_line, 3, 6).parse().map_err(|_| {
        CoreError::InvalidInput(format!("Invalid V2000 bond count line: \"{counts_line}\""))
    })?;

    if lines.len() < counts_idx + 1 + n_atoms + n_bonds {
        return Err(CoreError::InvalidInput(
            "MOL block truncated before atom/bond blocks completed.".to_owned(),
        ));
    }

    let (mut atoms, mut atom_elements) = parse_v2000_atoms(&lines, counts_idx, n_atoms);
    let bond_buf = parse_v2000_bonds(&lines, counts_idx + 1 + n_atoms, n_atoms, n_bonds);
    apply_v2000_properties(
        &lines,
        counts_idx + 1 + n_atoms + n_bonds,
        &mut atoms,
        &mut atom_elements,
    );

    finalize_v2000_snapshot(atoms, &atom_elements, bond_buf)
}

fn split_sdf_records(input: &str) -> Vec<&str> {
    let mut records = Vec::new();
    for (idx, part) in input.split("$$$$").enumerate() {
        let stripped = if idx == 0 {
            part
        } else {
            part.strip_prefix("\r\n")
                .or_else(|| part.strip_prefix('\n'))
                .or_else(|| part.strip_prefix('\r'))
                .unwrap_or(part)
        };
        let end_trimmed = stripped.trim_end_matches(['\r', '\n']);
        if !end_trimmed.trim().is_empty() {
            records.push(end_trimmed);
        }
    }
    records
}

fn append_sdf_record(
    sub: SceneSnapshot,
    cursor_x: &mut f64,
    next_atom: &mut u64,
    next_bond: &mut u64,
    all_atoms: &mut Vec<AtomNode>,
    all_bonds: &mut Vec<BondEdge>,
) {
    if sub.atoms.is_empty() {
        return;
    }
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    for a in &sub.atoms {
        min_x = min_x.min(a.x);
        max_x = max_x.max(a.x);
    }
    let shift_x = *cursor_x - min_x;
    *cursor_x += (max_x - min_x).max(0.0) + 54.0;

    let mut id_remap = HashMap::with_capacity(sub.atoms.len());
    for mut a in sub.atoms {
        let new_id = AtomId(*next_atom);
        *next_atom += 1;
        id_remap.insert(a.id, new_id);
        a.id = new_id;
        a.x += shift_x;
        all_atoms.push(a);
    }
    for mut b in sub.bonds {
        if let (Some(&na), Some(&nb)) = (id_remap.get(&b.a), id_remap.get(&b.b)) {
            b.id = BondId(*next_bond);
            *next_bond += 1;
            b.a = na;
            b.b = nb;
            all_bonds.push(b);
        }
    }
}

fn recenter_atoms(atoms: &mut [AtomNode]) {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for a in atoms.iter() {
        min_x = min_x.min(a.x);
        max_x = max_x.max(a.x);
        min_y = min_y.min(a.y);
        max_y = max_y.max(a.y);
    }
    let dx = IMPORT_CENTER_X - 0.5 * (min_x + max_x);
    let dy = IMPORT_CENTER_Y - 0.5 * (min_y + max_y);
    for a in atoms {
        a.x += dx;
        a.y += dy;
    }
}

fn parse_sdf_tag_f64(rec: &str, tag_name: &str) -> Option<f64> {
    let mut expecting_value = false;
    for line in rec.lines() {
        let trimmed = line.trim();
        if expecting_value {
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with('>') {
                return None;
            }
            return trimmed.parse::<f64>().ok().filter(|v| v.is_finite());
        }
        if trimmed.starts_with('>') {
            if let (Some(open), Some(close)) = (trimmed.find('<'), trimmed.rfind('>')) {
                if close > open && trimmed[open + 1..close].trim() == tag_name {
                    expecting_value = true;
                }
            }
        }
    }
    None
}

fn append_sdf_record_at_offset(
    sub: SceneSnapshot,
    offset_x: f64,
    offset_y: f64,
    next_atom: &mut u64,
    next_bond: &mut u64,
    all_atoms: &mut Vec<AtomNode>,
    all_bonds: &mut Vec<BondEdge>,
) {
    if sub.atoms.is_empty() {
        return;
    }
    let n = sub.atoms.len() as f64;
    let cx = sub.atoms.iter().map(|a| a.x).sum::<f64>() / n;
    let cy = sub.atoms.iter().map(|a| a.y).sum::<f64>() / n;
    let dx = offset_x - cx;
    let dy = offset_y - cy;

    let mut id_remap = HashMap::with_capacity(sub.atoms.len());
    for mut a in sub.atoms {
        let new_id = AtomId(*next_atom);
        *next_atom += 1;
        id_remap.insert(a.id, new_id);
        a.id = new_id;
        a.x += dx;
        a.y += dy;
        all_atoms.push(a);
    }
    for mut b in sub.bonds {
        if let (Some(&na), Some(&nb)) = (id_remap.get(&b.a), id_remap.get(&b.b)) {
            b.id = BondId(*next_bond);
            *next_bond += 1;
            b.a = na;
            b.b = nb;
            all_bonds.push(b);
        }
    }
}

/// Decode an MDL multi-record `.sdf` file into a unified [`SceneSnapshot`].
pub fn parse_sdf(input: &str) -> Result<SceneSnapshot, CoreError> {
    let records = split_sdf_records(input);
    if records.is_empty() {
        return Err(CoreError::InvalidInput(
            "SDF input contains no molecule records.".to_owned(),
        ));
    }

    let mut parsed_records = Vec::with_capacity(records.len());
    for rec in &records {
        let mol_block = rec.split_once("\n>").map_or(*rec, |(head, _)| head);
        let sub = parse_mol(mol_block)?;
        let ox = parse_sdf_tag_f64(rec, "SNAPCHEM_OFFSET_X");
        let oy = parse_sdf_tag_f64(rec, "SNAPCHEM_OFFSET_Y");
        parsed_records.push((sub, ox, oy));
    }

    let all_have_offsets = parsed_records
        .iter()
        .all(|(_, ox, oy)| ox.is_some() && oy.is_some());

    let mut all_atoms = Vec::new();
    let mut all_bonds = Vec::new();
    let mut next_atom = 1u64;
    let mut next_bond = 1u64;
    let mut cursor_x = 0.0f64;

    for (sub, ox, oy) in parsed_records {
        if all_have_offsets {
            append_sdf_record_at_offset(
                sub,
                ox.unwrap_or(0.0),
                oy.unwrap_or(0.0),
                &mut next_atom,
                &mut next_bond,
                &mut all_atoms,
                &mut all_bonds,
            );
        } else {
            append_sdf_record(
                sub,
                &mut cursor_x,
                &mut next_atom,
                &mut next_bond,
                &mut all_atoms,
                &mut all_bonds,
            );
        }
    }

    if all_atoms.is_empty() {
        return Err(CoreError::InvalidInput(
            "SDF input produced 0 valid atoms.".to_owned(),
        ));
    }

    recenter_atoms(&mut all_atoms);
    assign_molecule_ids(&mut all_atoms, &all_bonds);
    let next_molecule_seq = count_distinct_molecules(&all_atoms);

    Ok(SceneSnapshot {
        atoms: all_atoms,
        bonds: all_bonds,
        arrows: Vec::new(),
        texts: Vec::new(),
        molecule_safety: Default::default(),
        rects: Vec::new(),
        next_atom_id: next_atom,
        next_bond_id: next_bond,
        next_molecule_seq,
    })
}
