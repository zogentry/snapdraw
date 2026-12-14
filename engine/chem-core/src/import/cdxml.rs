use super::common::{
    assign_molecule_ids, build_bond_edges, count_distinct_molecules, kekulize_aromatic_bonds,
    normalize_atom_symbol_with_iso, IMPORT_CENTER_X, IMPORT_CENTER_Y,
};
use crate::elements::{element_by_atomic_number, element_by_symbol};
use crate::layout::{normalize_scene_scale, CANONICAL_BOND_LENGTH};
use crate::model::{
    ArrowNode, AtomId, AtomNode, BondEdge, BondOrder, BondStereo, CoreError, DoubleOrient,
    MoleculeId, SceneSnapshot, TextNode, VisualRectNode,
};
use std::collections::HashMap;

struct RawAtom {
    xml_id: String,
    x: f64,
    y: f64,
    element: String,
    label: Option<String>,
    charge: i32,
    isotope: Option<u32>,
}

struct RawBond {
    b_xml: String,
    e_xml: String,
    order: BondOrder,
    is_arom: bool,
    stereo: BondStereo,
    swap_dir: bool,
    double_orient: Option<DoubleOrient>,
}

struct OpenText {
    x: f64,
    y: f64,
    text: String,
    attached_to_atom: Option<usize>,
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn parse_xml_attr_value(attr_str: &str, bytes: &[u8], i: &mut usize) -> String {
    let len = bytes.len();
    if bytes[*i] == b'"' || bytes[*i] == b'\'' {
        let quote = bytes[*i];
        *i += 1;
        let val_start = *i;
        while *i < len && bytes[*i] != quote {
            *i += 1;
        }
        let slice = &attr_str[val_start..*i];
        if *i < len {
            *i += 1;
        }
        xml_unescape(slice)
    } else {
        let val_start = *i;
        while *i < len && !bytes[*i].is_ascii_whitespace() {
            *i += 1;
        }
        xml_unescape(&attr_str[val_start..*i])
    }
}

fn parse_xml_attrs(attr_str: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let bytes = attr_str.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    while i < len {
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let key_start = i;
        while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' && bytes[i] != b'/' {
            i += 1;
        }
        if i == key_start {
            i += 1;
            continue;
        }
        let key = &attr_str[key_start..i];
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }
        let val = parse_xml_attr_value(attr_str, bytes, &mut i);
        map.insert(key.to_owned(), val);
    }
    map
}

fn parse_pair_f64(raw: &str) -> Option<(f64, f64)> {
    let mut it = raw.split_whitespace();
    let x: f64 = it.next()?.parse().ok()?;
    let y: f64 = it.next()?.parse().ok()?;
    (x.is_finite() && y.is_finite()).then_some((x, y))
}

struct NodeFrame {
    atom_idx: usize,
    is_nickname: bool,
    nested_atoms: Vec<RawAtom>,
    nested_bonds: Vec<RawBond>,
    nested_has_ext_conn: bool,
}

#[derive(Default)]
struct CdxmlParseState {
    raw_atoms: Vec<RawAtom>,
    raw_bonds: Vec<RawBond>,
    raw_arrows: Vec<(f64, f64, f64, f64)>,
    raw_rects: Vec<(f64, f64, f64, f64, bool)>,
    raw_texts: Vec<(f64, f64, String)>,
    cdxml_bond_length: Option<f64>,
    node_stack: Vec<NodeFrame>,
    text_stack: Vec<OpenText>,
    in_s_tag: bool,
    tag_stack: Vec<String>,
    skip_fragment_depth: usize,
}

impl CdxmlParseState {
    fn parse_raw_atom(attrs: &HashMap<String, String>) -> RawAtom {
        let xml_id = attrs.get("id").cloned().unwrap_or_default();
        let (x, y) = attrs
            .get("p")
            .and_then(|p| parse_pair_f64(p))
            .unwrap_or((0.0, 0.0));
        let elem_num: u8 = attrs
            .get("Element")
            .and_then(|v| v.parse::<u8>().ok())
            .unwrap_or(6);
        let default_sym = element_by_atomic_number(elem_num)
            .map_or("C", |e| e.symbol)
            .to_owned();
        let (elem, label, lbl_iso) = if let Some(lbl) = attrs.get("Label") {
            let (e, custom, iso) = normalize_atom_symbol_with_iso(lbl, true);
            (e, custom.or_else(|| Some(lbl.clone())), iso)
        } else {
            (default_sym, None, None)
        };
        let charge: i32 = attrs
            .get("Charge")
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(0);
        let isotope: Option<u32> = attrs
            .get("Isotope")
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|&v| v > 0)
            .or(lbl_iso);
        RawAtom {
            xml_id,
            x,
            y,
            element: elem,
            label,
            charge,
            isotope,
        }
    }

    fn parse_raw_bond(attrs: &HashMap<String, String>) -> Option<RawBond> {
        let b_xml = attrs.get("B").cloned().unwrap_or_default();
        let e_xml = attrs.get("E").cloned().unwrap_or_default();
        if b_xml.is_empty() || e_xml.is_empty() {
            return None;
        }
        let order_raw = attrs.get("Order").map(String::as_str).unwrap_or("1");
        let (order, is_arom) = match order_raw {
            "2" => (BondOrder::Double, false),
            "3" => (BondOrder::Triple, false),
            "1.5" => (BondOrder::Single, true),
            _ => (BondOrder::Single, false),
        };
        let disp = attrs.get("Display").map(String::as_str).unwrap_or("");
        let (stereo, swap_dir) = match disp {
            "WedgeBegin" | "Bold" => (BondStereo::Wedge, false),
            "WedgeEnd" => (BondStereo::Wedge, true),
            "WedgedHashBegin" | "HashBegin" | "Hash" => (BondStereo::Dash, false),
            "WedgedHashEnd" | "HashEnd" => (BondStereo::Dash, true),
            "Wavy" if order == BondOrder::Double => (BondStereo::DoubleEither, false),
            "Wavy" => (BondStereo::Racemic, false),
            _ => (BondStereo::None, false),
        };
        let double_orient = attrs.get("DoublePosition").and_then(|v| match v.as_str() {
            "Left" => Some(DoubleOrient::Left),
            "Right" => Some(DoubleOrient::Right),
            "Center" => Some(DoubleOrient::Center),
            _ => None,
        });
        Some(RawBond {
            b_xml,
            e_xml,
            order,
            is_arom,
            stereo,
            swap_dir,
            double_orient,
        })
    }

    fn handle_close_tag(&mut self, name: &str) {
        let name_lower = name.to_ascii_lowercase();
        if self.skip_fragment_depth > 0 {
            if name_lower == "fragment" {
                self.skip_fragment_depth -= 1;
            }
            return;
        }
        if name_lower == "s" {
            self.in_s_tag = false;
        } else if name_lower == "t" {
            if let Some(done_t) = self.text_stack.pop() {
                let clean = done_t.text.trim().to_owned();
                if !clean.is_empty() {
                    if let Some(a_idx) = done_t.attached_to_atom {
                        if self.raw_atoms[a_idx].label.is_none() {
                            let (elem, lbl, iso) = normalize_atom_symbol_with_iso(&clean, true);
                            self.raw_atoms[a_idx].element = elem;
                            self.raw_atoms[a_idx].label = lbl.or_else(|| {
                                // Preserve element symbol if multi-atom group wasn't explicit
                                (clean != self.raw_atoms[a_idx].element).then_some(clean)
                            });
                            if let Some(m) = iso {
                                self.raw_atoms[a_idx].isotope.get_or_insert(m);
                            }
                        }
                    } else {
                        self.raw_texts.push((done_t.x, done_t.y, clean));
                    }
                }
            }
        } else if name_lower == "n" && self.tag_stack.last().map(String::as_str) == Some("n") {
            if let Some(frame) = self.node_stack.pop() {
                let is_superatom = self.raw_atoms[frame.atom_idx].label.is_some()
                    || frame.is_nickname
                    || frame.nested_has_ext_conn;
                if !is_superatom {
                    self.raw_atoms.extend(frame.nested_atoms);
                    self.raw_bonds.extend(frame.nested_bonds);
                }
            }
        }
        if let Some(pos) = self.tag_stack.iter().rposition(|t| t == &name_lower) {
            self.tag_stack.truncate(pos);
        }
    }

    fn push_node_tag(&mut self, attrs: &HashMap<String, String>, self_closing: bool) {
        let is_nickname = attrs
            .get("NodeType")
            .is_some_and(|v| v.eq_ignore_ascii_case("Nickname"));
        let raw_atom = Self::parse_raw_atom(attrs);
        let idx = self.raw_atoms.len();
        self.raw_atoms.push(raw_atom);
        if !self_closing {
            self.node_stack.push(NodeFrame {
                atom_idx: idx,
                is_nickname,
                nested_atoms: Vec::new(),
                nested_bonds: Vec::new(),
                nested_has_ext_conn: false,
            });
            self.tag_stack.push("n".to_owned());
        }
    }

    fn push_bond_tag(&mut self, attrs: &HashMap<String, String>, self_closing: bool) {
        if let Some(bond) = Self::parse_raw_bond(attrs) {
            self.raw_bonds.push(bond);
        }
        if !self_closing {
            self.tag_stack.push("b".to_owned());
        }
    }

    fn push_arrow_tag(&mut self, attrs: &HashMap<String, String>, self_closing: bool) {
        if let (Some(tail), Some(head)) = (
            attrs.get("Tail3D").and_then(|v| parse_pair_f64(v)),
            attrs.get("Head3D").and_then(|v| parse_pair_f64(v)),
        ) {
            self.raw_arrows.push((tail.0, tail.1, head.0, head.1));
        } else if let Some(bb) = attrs.get("BoundingBox") {
            let nums: Vec<f64> = bb
                .split_whitespace()
                .filter_map(|t| t.parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .collect();
            if nums.len() >= 4 {
                self.raw_arrows.push((nums[0], nums[1], nums[2], nums[3]));
            }
        }
        if !self_closing {
            self.tag_stack.push("arrow".to_owned());
        }
    }

    fn push_graphic_tag(&mut self, attrs: &HashMap<String, String>, self_closing: bool) {
        let graphic_type = attrs.get("GraphicType").map(String::as_str).unwrap_or("");
        if graphic_type == "Rectangle" {
            if let Some(bb) = attrs.get("BoundingBox") {
                let nums: Vec<f64> = bb
                    .split_whitespace()
                    .filter_map(|t| t.parse::<f64>().ok())
                    .filter(|v| v.is_finite())
                    .collect();
                if nums.len() >= 4 {
                    let x = nums[0].min(nums[2]);
                    let y = nums[1].min(nums[3]);
                    let w = (nums[2] - nums[0]).abs().max(4.0);
                    let h = (nums[3] - nums[1]).abs().max(4.0);
                    let dashed = attrs
                        .get("LineType")
                        .is_some_and(|v| v.to_ascii_lowercase().contains("dash"));
                    self.raw_rects.push((x, y, w, h, dashed));
                }
            }
        } else {
            let has_arrow = attrs.contains_key("ArrowType") || graphic_type == "Line";
            if has_arrow {
                if let (Some(tail), Some(head)) = (
                    attrs.get("Tail3D").and_then(|v| parse_pair_f64(v)),
                    attrs.get("Head3D").and_then(|v| parse_pair_f64(v)),
                ) {
                    self.raw_arrows.push((tail.0, tail.1, head.0, head.1));
                } else if let Some(bb) = attrs.get("BoundingBox") {
                    let nums: Vec<f64> = bb
                        .split_whitespace()
                        .filter_map(|t| t.parse::<f64>().ok())
                        .filter(|v| v.is_finite())
                        .collect();
                    if nums.len() >= 4 {
                        // Matches SnapDraw BoundingBox="x2 y2 x1 y1" legacy arrow encoding
                        self.raw_arrows.push((nums[2], nums[3], nums[0], nums[1]));
                    }
                }
            }
        }
        if !self_closing {
            self.tag_stack.push("graphic".to_owned());
        }
    }

    fn handle_open_tag(&mut self, trimmed: &str) {
        let self_closing = trimmed.ends_with('/');
        let tag_body = trimmed.trim_end_matches('/').trim();
        let (tag_name, attr_str) = match tag_body.find(char::is_whitespace) {
            Some(sp) => (&tag_body[..sp], &tag_body[sp..]),
            None => (tag_body, ""),
        };
        let tag_lower = tag_name.to_ascii_lowercase();
        let attrs = parse_xml_attrs(attr_str);
        if self.skip_fragment_depth > 0 {
            if tag_lower == "fragment" && !self_closing {
                self.skip_fragment_depth += 1;
            } else if let Some(frame) = self.node_stack.last_mut() {
                if tag_lower == "n" {
                    if attrs
                        .get("NodeType")
                        .is_some_and(|v| v.eq_ignore_ascii_case("ExternalConnectionPoint"))
                    {
                        frame.nested_has_ext_conn = true;
                    } else {
                        frame.nested_atoms.push(Self::parse_raw_atom(&attrs));
                    }
                } else if tag_lower == "b" {
                    if let Some(b) = Self::parse_raw_bond(&attrs) {
                        frame.nested_bonds.push(b);
                    }
                }
            }
            return;
        }
        if tag_lower == "fragment" && !self.node_stack.is_empty() {
            if !self_closing {
                self.skip_fragment_depth += 1;
            }
            return;
        }

        match tag_lower.as_str() {
            "cdxml" => {
                if let Some(bl) = attrs
                    .get("BondLength")
                    .and_then(|v| v.parse::<f64>().ok())
                    .filter(|v| v.is_finite() && *v >= 4.0 && *v <= 240.0)
                {
                    self.cdxml_bond_length = Some(bl);
                }
                if !self_closing {
                    self.tag_stack.push(tag_lower);
                }
            }
            "n" => self.push_node_tag(&attrs, self_closing),
            "b" => self.push_bond_tag(&attrs, self_closing),
            "t" if !self_closing => {
                let (x, y) = attrs
                    .get("p")
                    .and_then(|p| parse_pair_f64(p))
                    .unwrap_or((IMPORT_CENTER_X, IMPORT_CENTER_Y));
                self.text_stack.push(OpenText {
                    x,
                    y,
                    text: String::new(),
                    attached_to_atom: self.node_stack.last().map(|f| f.atom_idx),
                });
                self.tag_stack.push("t".to_owned());
            }
            "s" if !self_closing => {
                self.in_s_tag = true;
                self.tag_stack.push("s".to_owned());
            }
            "arrow" => self.push_arrow_tag(&attrs, self_closing),
            "graphic" => self.push_graphic_tag(&attrs, self_closing),
            _ if !self_closing => self.tag_stack.push(tag_lower),
            _ => {}
        }
    }
}

fn parse_cdxml_stream(input: &str) -> CdxmlParseState {
    let mut state = CdxmlParseState::default();
    let mut rest = input;
    while let Some(lt) = rest.find('<') {
        let text_before = &rest[..lt];
        if state.skip_fragment_depth == 0 && state.in_s_tag {
            if let Some(top_t) = state.text_stack.last_mut() {
                top_t.text.push_str(&xml_unescape(text_before));
            }
        }
        let after_lt = &rest[lt + 1..];
        if after_lt.starts_with("!--") {
            let Some(end_comment) = after_lt.find("-->") else {
                break;
            };
            rest = &after_lt[end_comment + 3..];
            continue;
        }
        let Some(gt) = after_lt.find('>') else {
            break;
        };
        let inner = &after_lt[..gt];
        rest = &after_lt[gt + 1..];

        let trimmed = inner.trim();
        if trimmed.is_empty() || trimmed.starts_with('?') || trimmed.starts_with('!') {
            continue;
        }
        if let Some(close_name) = trimmed.strip_prefix('/') {
            state.handle_close_tag(close_name.trim());
        } else {
            state.handle_open_tag(trimmed);
        }
    }
    state
}

fn build_cdxml_atoms(
    raw_atoms: Vec<RawAtom>,
) -> (
    Vec<AtomNode>,
    HashMap<String, usize>,
    Vec<&'static str>,
    Vec<i32>,
) {
    let mut xml_to_idx = HashMap::with_capacity(raw_atoms.len());
    let mut atoms = Vec::with_capacity(raw_atoms.len());
    let mut atom_elements = Vec::with_capacity(raw_atoms.len());
    let mut atom_charges = Vec::with_capacity(raw_atoms.len());

    for (idx, ra) in raw_atoms.into_iter().enumerate() {
        if !ra.xml_id.is_empty() {
            xml_to_idx.insert(ra.xml_id, idx);
        }
        atom_elements.push(element_by_symbol(&ra.element).map_or("C", |e| e.symbol));
        atom_charges.push(ra.charge);
        atoms.push(AtomNode {
            id: AtomId((idx + 1) as u64),
            x: ra.x,
            y: ra.y,
            element: ra.element,
            label: ra.label,
            charge: ra.charge,
            isotope: ra.isotope,
            molecule_id: MoleculeId::new("mol-1"),
        });
    }

    (atoms, xml_to_idx, atom_elements, atom_charges)
}

fn build_cdxml_bonds(
    raw_bonds: Vec<RawBond>,
    xml_to_idx: &HashMap<String, usize>,
    atoms: &[AtomNode],
    atom_elements: &[&str],
    atom_charges: &[i32],
) -> Vec<BondEdge> {
    let mut bond_pairs = Vec::with_capacity(raw_bonds.len());
    let mut bond_orders = Vec::with_capacity(raw_bonds.len());
    let mut bond_arom = Vec::with_capacity(raw_bonds.len());
    let mut bond_stereos = Vec::with_capacity(raw_bonds.len());
    let mut bond_orients = Vec::with_capacity(raw_bonds.len());

    for rb in raw_bonds {
        let (Some(&ib), Some(&ie)) = (xml_to_idx.get(&rb.b_xml), xml_to_idx.get(&rb.e_xml)) else {
            continue;
        };
        if ib == ie {
            continue;
        }
        let (u, v) = if rb.swap_dir { (ie, ib) } else { (ib, ie) };
        bond_pairs.push((u, v));
        bond_orders.push(rb.order);
        bond_arom.push(rb.is_arom);
        bond_stereos.push(rb.stereo);
        bond_orients.push(rb.double_orient);
    }

    let atom_aromatic = vec![false; atoms.len()];
    let atom_exp_h = vec![None; atoms.len()];
    kekulize_aromatic_bonds(
        atom_elements,
        atom_charges,
        &atom_aromatic,
        &atom_exp_h,
        &bond_pairs,
        &mut bond_orders,
        &bond_arom,
    );

    let mut edges = build_bond_edges(atoms, &bond_pairs, &bond_orders, &bond_stereos);
    for (edge, orient) in edges.iter_mut().zip(bond_orients) {
        if edge.order == BondOrder::Double {
            edge.double_orient = orient;
        }
    }
    edges
}

fn scale_cdxml_overlays(
    atoms: &mut [AtomNode],
    bonds: &[BondEdge],
    raw_arrows: Vec<(f64, f64, f64, f64)>,
    raw_rects: Vec<(f64, f64, f64, f64, bool)>,
    raw_texts: Vec<(f64, f64, String)>,
    cdxml_bond_length: Option<f64>,
) -> (Vec<ArrowNode>, Vec<VisualRectNode>, Vec<TextNode>) {
    // Track bounding box before scaling so arrows/rects/texts scale together cleanly with atoms
    let mut scale_factor = 1.0f64;
    let mut shift = (0.0f64, 0.0f64);
    if !atoms.is_empty() {
        let before: Vec<(f64, f64)> = atoms.iter().map(|a| (a.x, a.y)).collect();
        assign_molecule_ids(atoms, bonds);
        normalize_scene_scale(atoms, bonds, false, IMPORT_CENTER_X, IMPORT_CENTER_Y);
        if atoms.len() >= 2 {
            let mut max_dx0 = 0.0_f64;
            let mut best_dx1 = 0.0_f64;
            for i in 0..atoms.len() {
                for j in (i + 1)..atoms.len() {
                    let dx0 = (before[j].0 - before[i].0).hypot(before[j].1 - before[i].1);
                    if dx0 > max_dx0 {
                        max_dx0 = dx0;
                        best_dx1 = (atoms[j].x - atoms[i].x).hypot(atoms[j].y - atoms[i].y);
                    }
                }
            }
            if max_dx0 > 1e-6 && best_dx1 > 1e-6 {
                scale_factor = best_dx1 / max_dx0;
            }
        }
        shift = (
            atoms[0].x - before[0].0 * scale_factor,
            atoms[0].y - before[0].1 * scale_factor,
        );
    } else if let Some(bl) = cdxml_bond_length {
        scale_factor = CANONICAL_BOND_LENGTH / bl;
    }

    let arrows = raw_arrows
        .into_iter()
        .enumerate()
        .map(|(i, (x1, y1, x2, y2))| {
            ArrowNode::reaction(
                format!("arrow-{}", i + 1),
                x1 * scale_factor + shift.0,
                y1 * scale_factor + shift.1,
                x2 * scale_factor + shift.0,
                y2 * scale_factor + shift.1,
            )
        })
        .collect();

    let rects = raw_rects
        .into_iter()
        .enumerate()
        .map(|(i, (x, y, w, h, dashed))| VisualRectNode {
            id: format!("rect-{}", i + 1),
            x: x * scale_factor + shift.0,
            y: y * scale_factor + shift.1,
            width: (w * scale_factor).max(4.0),
            height: (h * scale_factor).max(4.0),
            stroke: None,
            fill: None,
            stroke_width: None,
            dashed,
            label: None,
        })
        .collect();

    let texts = raw_texts
        .into_iter()
        .enumerate()
        .map(|(i, (x, y, content))| {
            TextNode::new(
                format!("text-{}", i + 1),
                x * scale_factor + shift.0,
                y * scale_factor + shift.1,
                content,
            )
        })
        .collect();

    (arrows, rects, texts)
}

/// Decode a CambridgeSoft `.cdxml` document into a scaled [`SceneSnapshot`].
pub fn parse_cdxml(input: &str) -> Result<SceneSnapshot, CoreError> {
    if !input.to_ascii_lowercase().contains("<cdxml") {
        return Err(CoreError::InvalidInput(
            "Input is not a valid CDXML document.".to_owned(),
        ));
    }

    let state = parse_cdxml_stream(input);
    if state.raw_atoms.is_empty()
        && state.raw_arrows.is_empty()
        && state.raw_rects.is_empty()
        && state.raw_texts.is_empty()
    {
        return Err(CoreError::InvalidInput(
            "CDXML document contains no atoms, arrows, or annotations.".to_owned(),
        ));
    }

    let cdxml_bl = state.cdxml_bond_length;
    let (mut atoms, xml_to_idx, atom_elements, atom_charges) = build_cdxml_atoms(state.raw_atoms);
    let bonds = build_cdxml_bonds(
        state.raw_bonds,
        &xml_to_idx,
        &atoms,
        &atom_elements,
        &atom_charges,
    );
    let (arrows, rects, texts) = scale_cdxml_overlays(
        &mut atoms,
        &bonds,
        state.raw_arrows,
        state.raw_rects,
        state.raw_texts,
        cdxml_bl,
    );
    let next_molecule_seq = count_distinct_molecules(&atoms);

    Ok(SceneSnapshot {
        next_atom_id: (atoms.len() + 1) as u64,
        next_bond_id: (bonds.len() + 1) as u64,
        next_molecule_seq,
        atoms,
        bonds,
        arrows,
        texts,
        molecule_safety: Default::default(),
        rects,
    })
}
