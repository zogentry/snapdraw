//! Strongly typed scene model and exact SnapDraw v3 (`"3.0.0"`) JSON codec.

use crate::abbreviations::{
    abbreviation_by_symbol, derive_element_from_label, expand_label_composition,
};
use crate::elements::is_element_symbol;
use crate::ghs::{derive_ghs_pictograms, derive_signal_word, GhsSafetyData};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fmt;

/// Maximum exact integer ID representable in IEEE-754 `f64` (JavaScript `Number.MAX_SAFE_INTEGER`).
pub const MAX_CANVAS_ID: u64 = (1 << 53) - 1;

/// SnapDraw v3 portable canvas format version string.
pub const V3_FORMAT_VERSION: &str = "3.0.0";

/// Domain & serialization errors for `snapchem-core`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    InvalidInput(String),
    InvalidCanvasJson(String),
    UnsupportedVersion(String),
    NotFound(String),
    DuplicateId(String),
    InvalidRange(String),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(msg)
            | Self::InvalidCanvasJson(msg)
            | Self::UnsupportedVersion(msg)
            | Self::NotFound(msg)
            | Self::DuplicateId(msg)
            | Self::InvalidRange(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for CoreError {}

/// Stable 64-bit atom identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AtomId(pub u64);

impl fmt::Display for AtomId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Stable 64-bit bond identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BondId(pub u64);

impl fmt::Display for BondId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Durable string identifier for a molecular component / reagent row.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MoleculeId(pub String);

impl MoleculeId {
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for MoleculeId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<String> for MoleculeId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl fmt::Display for MoleculeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// 2D world-space coordinate on the SnapDraw canvas.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    #[must_use]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// Bond multiplicity order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum BondOrder {
    Single = 1,
    Double = 2,
    Triple = 3,
}

impl BondOrder {
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    #[must_use]
    pub const fn as_i32(self) -> i32 {
        self as i32
    }

    pub fn from_u8(value: u8) -> Result<Self, CoreError> {
        match value {
            1 => Ok(Self::Single),
            2 => Ok(Self::Double),
            3 => Ok(Self::Triple),
            _ => Err(CoreError::InvalidRange(format!(
                "Invalid bond order {value}; expected 1, 2, or 3."
            ))),
        }
    }
}

/// Bond stereochemistry style.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BondStereo {
    #[default]
    None,
    Wedge,
    Dash,
    Racemic,
    DoubleEither,
}

/// Double-bond secondary stroke placement relative to directed `a -> b`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DoubleOrient {
    Left = 0,
    Right = 1,
    Center = 2,
}

impl DoubleOrient {
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn from_u8(value: u8) -> Result<Self, CoreError> {
        match value {
            0 => Ok(Self::Left),
            1 => Ok(Self::Right),
            2 => Ok(Self::Center),
            _ => Err(CoreError::InvalidRange(format!(
                "Invalid double-bond orientation {value}; expected 0, 1, or 2."
            ))),
        }
    }
}

/// Reaction or decorative arrow classification.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ArrowKind {
    #[default]
    Reaction,
    Visual,
}

/// A single atom vertex in a drawing scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AtomNode {
    pub id: AtomId,
    pub x: f64,
    pub y: f64,
    pub element: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default)]
    pub charge: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isotope: Option<u32>,
    pub molecule_id: MoleculeId,
}

impl AtomNode {
    #[must_use]
    pub fn carbon(id: AtomId, x: f64, y: f64, molecule_id: MoleculeId) -> Self {
        Self {
            id,
            x,
            y,
            element: "C".to_owned(),
            label: None,
            charge: 0,
            isotope: None,
            molecule_id,
        }
    }

    #[must_use]
    pub fn pos(&self) -> Point {
        Point::new(self.x, self.y)
    }

    #[must_use]
    pub fn display_label(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.element)
    }
}

/// An undirected/directed bond edge between two atoms in a drawing scene.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BondEdge {
    pub id: BondId,
    pub a: AtomId,
    pub b: AtomId,
    pub order: BondOrder,
    #[serde(default)]
    pub stereo: BondStereo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub double_orient: Option<DoubleOrient>,
}

impl BondEdge {
    #[must_use]
    pub const fn single(id: BondId, a: AtomId, b: AtomId) -> Self {
        Self {
            id,
            a,
            b,
            order: BondOrder::Single,
            stereo: BondStereo::None,
            double_orient: None,
        }
    }

    #[must_use]
    pub const fn new(
        id: BondId,
        a: AtomId,
        b: AtomId,
        order: BondOrder,
        stereo: BondStereo,
        double_orient: Option<DoubleOrient>,
    ) -> Self {
        Self {
            id,
            a,
            b,
            order,
            stereo,
            double_orient,
        }
    }
}

/// A reaction or visual arrow annotation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrowNode {
    pub id: String,
    #[serde(default)]
    pub kind: ArrowKind,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pointer_length: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pointer_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
}

impl ArrowNode {
    #[must_use]
    pub fn reaction(id: impl Into<String>, x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Self {
            id: id.into(),
            kind: ArrowKind::Reaction,
            x1,
            y1,
            x2,
            y2,
            stroke: None,
            stroke_width: None,
            pointer_length: None,
            pointer_width: None,
            fill: None,
        }
    }
}

const fn is_false(v: &bool) -> bool {
    !*v
}

/// A free-text annotation on the canvas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextNode {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub underline: bool,
}

impl TextNode {
    #[must_use]
    pub fn new(id: impl Into<String>, x: f64, y: f64, content: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            x,
            y,
            content: content.into(),
            font_size: None,
            font_family: None,
            fill: None,
            bold: false,
            italic: false,
            underline: false,
        }
    }
}

/// A decorative rectangle annotation on the canvas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisualRectNode {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_width: Option<f64>,
    #[serde(default)]
    pub dashed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// Complete, serializable snapshot of a SnapDraw canvas scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneSnapshot {
    pub atoms: Vec<AtomNode>,
    pub bonds: Vec<BondEdge>,
    pub arrows: Vec<ArrowNode>,
    pub texts: Vec<TextNode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rects: Vec<VisualRectNode>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub molecule_safety: BTreeMap<String, GhsSafetyData>,
    pub next_atom_id: u64,
    pub next_bond_id: u64,
    #[serde(default = "default_seq")]
    pub next_molecule_seq: u64,
}

const fn default_seq() -> u64 {
    1
}

impl Default for SceneSnapshot {
    fn default() -> Self {
        Self::empty()
    }
}

impl SceneSnapshot {
    #[must_use]
    pub fn empty() -> Self {
        Self {
            atoms: Vec::new(),
            bonds: Vec::new(),
            arrows: Vec::new(),
            texts: Vec::new(),
            rects: Vec::new(),
            molecule_safety: BTreeMap::new(),
            next_atom_id: 1,
            next_bond_id: 1,
            next_molecule_seq: 1,
        }
    }

    #[must_use]
    pub fn allocate_atom_id(&mut self) -> AtomId {
        let used: HashSet<u64> = self.atoms.iter().map(|a| a.id.0).collect();
        let mut candidate = self.next_atom_id.max(1);
        while candidate > MAX_CANVAS_ID || used.contains(&candidate) {
            candidate = if candidate >= MAX_CANVAS_ID {
                1
            } else {
                candidate + 1
            };
        }
        self.next_atom_id = (candidate + 1).min(MAX_CANVAS_ID);
        AtomId(candidate)
    }

    #[must_use]
    pub fn allocate_bond_id(&mut self) -> BondId {
        let used: HashSet<u64> = self.bonds.iter().map(|b| b.id.0).collect();
        let mut candidate = self.next_bond_id.max(1);
        while candidate > MAX_CANVAS_ID || used.contains(&candidate) {
            candidate = if candidate >= MAX_CANVAS_ID {
                1
            } else {
                candidate + 1
            };
        }
        self.next_bond_id = (candidate + 1).min(MAX_CANVAS_ID);
        BondId(candidate)
    }

    #[must_use]
    pub fn allocate_molecule_id(&mut self) -> MoleculeId {
        let used: HashSet<&str> = self.atoms.iter().map(|a| a.molecule_id.as_str()).collect();
        loop {
            let candidate = format!("mol-{}", self.next_molecule_seq);
            self.next_molecule_seq = self.next_molecule_seq.saturating_add(1);
            if !used.contains(candidate.as_str()) {
                return MoleculeId(candidate);
            }
        }
    }
}

// ---------- SnapDraw v3 "3.0.0" JSON Codec ----------

#[derive(Debug, Serialize, Deserialize)]
struct V3Point {
    x: f64,
    y: f64,
}

#[derive(Debug, Serialize, Deserialize)]
struct V3Vertex {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<Value>,
    x: f64,
    y: f64,
    label: String,
    #[serde(default, skip_serializing_if = "Option::is_none", alias = "labelType")]
    label_type: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    element: Option<String>,
    #[serde(default)]
    charge: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    isotope: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct V3Edge {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<Value>,
    vertices: [usize; 2],
    #[serde(default)]
    shape: u8,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        alias = "doubleOrient"
    )]
    orientation: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unspecified_stereo: Option<bool>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct V3Stoichiometry {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    ghs_labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    h_codes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ghs_signal_word: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct V3Molecule {
    id: String,
    #[serde(default = "default_role")]
    role: String,
    #[serde(default)]
    vertices: Vec<V3Vertex>,
    #[serde(default)]
    edges: Vec<V3Edge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stoichiometry: Option<V3Stoichiometry>,
}

fn default_role() -> String {
    "none".to_owned()
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct V3Arrow {
    id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kind: Option<ArrowKind>,
    position: V3Point,
    points: Vec<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stroke: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stroke_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pointer_length: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pointer_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fill: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct V3Text {
    id: String,
    position: V3Point,
    content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    font_size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    font_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fill: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    italic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    underline: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct V3CanvasFile {
    version: String,
    #[serde(default)]
    molecules: Vec<Option<V3Molecule>>,
    #[serde(default)]
    arrows: Vec<V3Arrow>,
    #[serde(default)]
    texts: Vec<V3Text>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rects: Vec<VisualRectNode>,
}

fn bond_to_v3_shape(order: BondOrder, stereo: BondStereo) -> u8 {
    match (order, stereo) {
        (BondOrder::Single, BondStereo::Wedge) => 3,
        (BondOrder::Single, BondStereo::Dash) => 4,
        (BondOrder::Single, BondStereo::Racemic) => 5,
        (BondOrder::Double, BondStereo::DoubleEither) => 6,
        (BondOrder::Double, _) => 1,
        (BondOrder::Triple, _) => 2,
        (BondOrder::Single, BondStereo::DoubleEither) => 6,
        (BondOrder::Single, BondStereo::None) => 0,
    }
}

fn v3_shape_to_bond(
    shape: u8,
    unspecified_stereo: Option<bool>,
) -> Result<(BondOrder, BondStereo), CoreError> {
    if unspecified_stereo == Some(true) && shape != 1 {
        return Err(CoreError::InvalidCanvasJson(
            "unspecifiedStereo is only valid on double bonds (shape 1).".to_owned(),
        ));
    }
    match shape {
        0 => Ok((BondOrder::Single, BondStereo::None)),
        1 if unspecified_stereo == Some(true) => Ok((BondOrder::Double, BondStereo::DoubleEither)),
        1 => Ok((BondOrder::Double, BondStereo::None)),
        2 => Ok((BondOrder::Triple, BondStereo::None)),
        3 => Ok((BondOrder::Single, BondStereo::Wedge)),
        4 => Ok((BondOrder::Single, BondStereo::Dash)),
        5 => Ok((BondOrder::Single, BondStereo::Racemic)),
        6 => Ok((BondOrder::Double, BondStereo::DoubleEither)),
        7 | 8 => Ok((BondOrder::Single, BondStereo::None)),
        _ => Err(CoreError::InvalidCanvasJson(format!(
            "Invalid v3 bond shape {shape}."
        ))),
    }
}

fn parse_canvas_id(value: &Value, kind: &str) -> Result<u64, CoreError> {
    let Some(n) = value.as_f64() else {
        return Err(CoreError::InvalidCanvasJson(format!(
            "Invalid {kind} ID: expected non-negative integer."
        )));
    };
    if !n.is_finite() || n < 0.0 || n > MAX_CANVAS_ID as f64 || n.fract() != 0.0 {
        return Err(CoreError::InvalidCanvasJson(format!(
            "Invalid {kind} ID {n}: out of safe integer range."
        )));
    }
    Ok(n as u64)
}

fn connected_atom_groups(scene: &SceneSnapshot) -> Result<Vec<Vec<usize>>, CoreError> {
    let mut idx_by_id = HashMap::with_capacity(scene.atoms.len());
    for (idx, atom) in scene.atoms.iter().enumerate() {
        if !atom.x.is_finite() || !atom.y.is_finite() {
            return Err(CoreError::InvalidInput(format!(
                "Atom {} has non-finite coordinates.",
                atom.id
            )));
        }
        if idx_by_id.insert(atom.id, idx).is_some() {
            return Err(CoreError::DuplicateId(format!(
                "Duplicate atom ID {}.",
                atom.id
            )));
        }
    }

    let mut adj = vec![Vec::new(); scene.atoms.len()];
    let mut seen_bonds = HashSet::with_capacity(scene.bonds.len());
    for bond in &scene.bonds {
        if !seen_bonds.insert(bond.id) {
            return Err(CoreError::DuplicateId(format!(
                "Duplicate bond ID {}.",
                bond.id
            )));
        }
        let &ia = idx_by_id.get(&bond.a).ok_or_else(|| {
            CoreError::InvalidInput(format!(
                "Bond {} references missing atom {}.",
                bond.id, bond.a
            ))
        })?;
        let &ib = idx_by_id.get(&bond.b).ok_or_else(|| {
            CoreError::InvalidInput(format!(
                "Bond {} references missing atom {}.",
                bond.id, bond.b
            ))
        })?;
        if ia == ib {
            return Err(CoreError::InvalidInput(format!(
                "Bond {} is a self-loop on atom {}.",
                bond.id, bond.a
            )));
        }
        adj[ia].push(ib);
        adj[ib].push(ia);
    }

    let mut seen = vec![false; scene.atoms.len()];
    let mut groups = Vec::new();
    for start in 0..scene.atoms.len() {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut queue = VecDeque::from([start]);
        let mut comp = Vec::new();
        while let Some(u) = queue.pop_front() {
            comp.push(u);
            for &v in &adj[u] {
                if !seen[v] {
                    seen[v] = true;
                    queue.push_back(v);
                }
            }
        }
        groups.push(comp);
    }
    Ok(groups)
}

/// Serialize a [`SceneSnapshot`] into a SnapDraw v3 (`"3.0.0"`) JSON document.
pub fn scene_to_v3_json(scene: &SceneSnapshot) -> Result<String, CoreError> {
    let groups = connected_atom_groups(scene)?;
    let mut used_mol_ids = HashSet::new();
    let mut fallback_seq = 1u64;
    let mut molecules = Vec::with_capacity(groups.len());

    for comp in groups {
        let id_to_local: HashMap<AtomId, usize> = comp
            .iter()
            .enumerate()
            .map(|(local, &atom_idx)| (scene.atoms[atom_idx].id, local))
            .collect();

        let base_mol_id = comp
            .first()
            .map(|&idx| scene.atoms[idx].molecule_id.as_str().trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("mol-1");

        let mol_id = if used_mol_ids.insert(base_mol_id.to_owned()) {
            base_mol_id.to_owned()
        } else {
            loop {
                let candidate = format!("{base_mol_id}-{fallback_seq}");
                fallback_seq += 1;
                if used_mol_ids.insert(candidate.clone()) {
                    break candidate;
                }
            }
        };

        let vertices = comp
            .iter()
            .map(|&idx| {
                let atom = &scene.atoms[idx];
                let (label, label_type, element) = match &atom.label {
                    Some(lbl) => {
                        let lt = if abbreviation_by_symbol(lbl).is_none() && is_element_symbol(lbl)
                        {
                            0
                        } else if expand_label_composition(lbl, 1, atom.charge).is_some() {
                            1
                        } else {
                            2
                        };
                        let explicit_el = (derive_element_from_label(lbl) != atom.element)
                            .then(|| atom.element.clone());
                        (lbl.clone(), Some(lt), explicit_el)
                    }
                    None => (atom.element.clone(), None, None),
                };
                V3Vertex {
                    id: Some(Value::from(atom.id.0)),
                    x: atom.x,
                    y: atom.y,
                    label,
                    label_type,
                    element,
                    charge: atom.charge,
                    isotope: atom.isotope,
                }
            })
            .collect();

        let mut edges = Vec::new();
        for bond in &scene.bonds {
            if let (Some(&ia), Some(&ib)) = (id_to_local.get(&bond.a), id_to_local.get(&bond.b)) {
                edges.push(V3Edge {
                    id: Some(Value::from(bond.id.0)),
                    vertices: [ia, ib],
                    shape: bond_to_v3_shape(bond.order, bond.stereo),
                    orientation: bond.double_orient.map(DoubleOrient::as_u8),
                    unspecified_stereo: None,
                });
            }
        }

        let stoichiometry = scene
            .molecule_safety
            .get(&mol_id)
            .or_else(|| scene.molecule_safety.get(base_mol_id))
            .and_then(|s| {
                if s.ghs_labels.is_empty() && s.h_codes.is_empty() && s.signal_word.is_none() {
                    None
                } else {
                    Some(V3Stoichiometry {
                        ghs_labels: s.ghs_labels.clone(),
                        h_codes: s.h_codes.clone(),
                        ghs_signal_word: s.signal_word.clone(),
                    })
                }
            });

        molecules.push(Some(V3Molecule {
            id: mol_id,
            role: "none".to_owned(),
            vertices,
            edges,
            stoichiometry,
        }));
    }

    let mut seen_arrows = HashSet::new();
    let mut arrows = Vec::with_capacity(scene.arrows.len());
    for arrow in &scene.arrows {
        if arrow.id.trim().is_empty() || !seen_arrows.insert(arrow.id.as_str()) {
            return Err(CoreError::InvalidInput(
                "Arrows require distinct nonempty IDs.".to_owned(),
            ));
        }
        if !arrow.x1.is_finite()
            || !arrow.y1.is_finite()
            || !arrow.x2.is_finite()
            || !arrow.y2.is_finite()
        {
            return Err(CoreError::InvalidInput(
                "Arrow coordinates must be finite.".to_owned(),
            ));
        }
        arrows.push(V3Arrow {
            id: arrow.id.clone(),
            kind: Some(arrow.kind),
            position: V3Point {
                x: arrow.x1,
                y: arrow.y1,
            },
            points: vec![0.0, 0.0, arrow.x2 - arrow.x1, arrow.y2 - arrow.y1],
            stroke: arrow.stroke.clone(),
            stroke_width: arrow.stroke_width,
            pointer_length: arrow.pointer_length,
            pointer_width: arrow.pointer_width,
            fill: arrow.fill.clone(),
        });
    }

    let mut seen_texts = HashSet::new();
    let mut texts = Vec::with_capacity(scene.texts.len());
    for text in &scene.texts {
        if text.id.trim().is_empty() || !seen_texts.insert(text.id.as_str()) {
            return Err(CoreError::InvalidInput(
                "Texts require distinct nonempty IDs.".to_owned(),
            ));
        }
        if !text.x.is_finite() || !text.y.is_finite() {
            return Err(CoreError::InvalidInput(
                "Text coordinates must be finite.".to_owned(),
            ));
        }
        texts.push(V3Text {
            id: text.id.clone(),
            position: V3Point {
                x: text.x,
                y: text.y,
            },
            content: text.content.clone(),
            font_size: text.font_size,
            font_family: text.font_family.clone(),
            fill: text.fill.clone(),
            bold: text.bold,
            italic: text.italic,
            underline: text.underline,
        });
    }

    let mut seen_rects = HashSet::new();
    let mut rects = Vec::with_capacity(scene.rects.len());
    for rect in &scene.rects {
        if rect.id.trim().is_empty() || !seen_rects.insert(rect.id.as_str()) {
            return Err(CoreError::InvalidInput(
                "Rectangles require distinct nonempty IDs.".to_owned(),
            ));
        }
        if !rect.x.is_finite()
            || !rect.y.is_finite()
            || !rect.width.is_finite()
            || !rect.height.is_finite()
            || matches!(rect.stroke_width, Some(w) if !w.is_finite())
        {
            return Err(CoreError::InvalidInput(
                "Rectangle coordinates and dimensions must be finite.".to_owned(),
            ));
        }
        rects.push(rect.clone());
    }

    let file = V3CanvasFile {
        version: V3_FORMAT_VERSION.to_owned(),
        molecules,
        arrows,
        texts,
        rects,
    };
    serde_json::to_string_pretty(&file)
        .map_err(|e| CoreError::InvalidCanvasJson(format!("Failed to encode v3 JSON: {e}")))
}

fn assign_missing_ids(
    explicit_ids: &[Option<u64>],
    kind: &str,
) -> Result<(Vec<u64>, u64), CoreError> {
    let mut used = HashSet::new();
    let mut next = 1u64;
    for maybe_id in explicit_ids.iter().flatten() {
        if !used.insert(*maybe_id) {
            return Err(CoreError::DuplicateId(format!(
                "Duplicate {kind} ID {maybe_id} in SnapDraw v3 file."
            )));
        }
        next = next.max(maybe_id.saturating_add(1));
    }

    let mut assigned = Vec::with_capacity(explicit_ids.len());
    for maybe_id in explicit_ids {
        if let Some(id) = maybe_id {
            assigned.push(*id);
        } else {
            if next > MAX_CANVAS_ID {
                next = 1;
            }
            while !used.insert(next) {
                next = if next >= MAX_CANVAS_ID { 1 } else { next + 1 };
            }
            assigned.push(next);
            next = next.saturating_add(1);
        }
    }
    Ok((assigned, next.max(1)))
}

/// Deserialize and validate a SnapDraw v3 (`"3.0.0"`) JSON document into a [`SceneSnapshot`].
pub fn v3_json_to_scene(raw: &str) -> Result<SceneSnapshot, CoreError> {
    let trimmed = raw.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidCanvasJson(
            "Empty canvas JSON.".to_owned(),
        ));
    }
    let file: V3CanvasFile = serde_json::from_str(trimmed)
        .map_err(|e| CoreError::InvalidCanvasJson(format!("Invalid canvas JSON: {e}")))?;
    if file.version != V3_FORMAT_VERSION {
        return Err(CoreError::UnsupportedVersion(format!(
            "Expected SnapDraw version \"{V3_FORMAT_VERSION}\", got \"{}\".",
            file.version
        )));
    }

    let molecules: Vec<V3Molecule> = file.molecules.into_iter().flatten().collect();
    let mut seen_mols = HashSet::new();
    let mut raw_atom_ids = Vec::new();
    let mut raw_bond_ids = Vec::new();

    for mol in &molecules {
        if mol.id.trim().is_empty() {
            return Err(CoreError::InvalidCanvasJson(
                "Molecule ID must be nonempty.".to_owned(),
            ));
        }
        if !seen_mols.insert(mol.id.as_str()) {
            return Err(CoreError::DuplicateId(format!(
                "Duplicate molecule ID \"{}\".",
                mol.id
            )));
        }
        for v in &mol.vertices {
            if !v.x.is_finite() || !v.y.is_finite() {
                return Err(CoreError::InvalidCanvasJson(
                    "Vertex coordinates must be finite.".to_owned(),
                ));
            }
            if let Some(lt) = v.label_type {
                if lt > 2 {
                    return Err(CoreError::InvalidCanvasJson(format!(
                        "Invalid vertex label_type {lt}."
                    )));
                }
            }
            raw_atom_ids.push(
                v.id.as_ref()
                    .map(|val| parse_canvas_id(val, "atom"))
                    .transpose()?,
            );
        }

        let mut seen_pairs = HashSet::new();
        for e in &mol.edges {
            let [a, b] = e.vertices;
            if a >= mol.vertices.len() || b >= mol.vertices.len() || a == b {
                return Err(CoreError::InvalidCanvasJson(
                    "Bond references invalid vertex indices.".to_owned(),
                ));
            }
            if !seen_pairs.insert((a.min(b), a.max(b))) {
                return Err(CoreError::InvalidCanvasJson(
                    "Duplicate bond between identical endpoints.".to_owned(),
                ));
            }
            let _ = v3_shape_to_bond(e.shape, e.unspecified_stereo)?;
            if let Some(orient) = e.orientation {
                let _ = DoubleOrient::from_u8(orient)?;
            }
            raw_bond_ids.push(
                e.id.as_ref()
                    .map(|val| parse_canvas_id(val, "bond"))
                    .transpose()?,
            );
        }
    }

    let (atom_ids, next_atom_id) = assign_missing_ids(&raw_atom_ids, "atom")?;
    let (bond_ids, next_bond_id) = assign_missing_ids(&raw_bond_ids, "bond")?;

    let mut atoms = Vec::with_capacity(atom_ids.len());
    let mut bonds = Vec::with_capacity(bond_ids.len());
    let mut molecule_safety = BTreeMap::new();
    let mut atom_cursor = 0usize;
    let mut bond_cursor = 0usize;

    for mol in molecules {
        let mol_id = MoleculeId(mol.id);
        if let Some(stoich) = mol.stoichiometry {
            let mut ghs_labels = stoich.ghs_labels;
            if ghs_labels.is_empty() && !stoich.h_codes.is_empty() {
                ghs_labels = derive_ghs_pictograms(&stoich.h_codes);
            }
            let signal_word = stoich
                .ghs_signal_word
                .or_else(|| derive_signal_word(&stoich.h_codes));
            if !ghs_labels.is_empty() || !stoich.h_codes.is_empty() || signal_word.is_some() {
                molecule_safety.insert(
                    mol_id.0.clone(),
                    GhsSafetyData {
                        ghs_labels,
                        h_codes: stoich.h_codes,
                        signal_word,
                    },
                );
            }
        }
        let mut local_ids = Vec::with_capacity(mol.vertices.len());
        for v in mol.vertices {
            let aid = AtomId(atom_ids[atom_cursor]);
            atom_cursor += 1;
            local_ids.push(aid);

            let raw_label = v.label.trim();
            let raw_label = if raw_label.is_empty() { "C" } else { raw_label };
            let is_el = is_element_symbol(raw_label) && v.label_type.unwrap_or(0) == 0;
            let (element, label) = if is_el {
                (raw_label.to_owned(), None)
            } else {
                let explicit_el = v
                    .element
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| derive_element_from_label(raw_label).to_owned());
                (explicit_el, Some(raw_label.to_owned()))
            };

            atoms.push(AtomNode {
                id: aid,
                x: v.x,
                y: v.y,
                element,
                label,
                charge: v.charge,
                isotope: v.isotope,
                molecule_id: mol_id.clone(),
            });
        }

        for e in mol.edges {
            let bid = BondId(bond_ids[bond_cursor]);
            bond_cursor += 1;
            let (order, stereo) = v3_shape_to_bond(e.shape, e.unspecified_stereo)?;
            let double_orient = e.orientation.map(DoubleOrient::from_u8).transpose()?;
            bonds.push(BondEdge {
                id: bid,
                a: local_ids[e.vertices[0]],
                b: local_ids[e.vertices[1]],
                order,
                stereo,
                double_orient,
            });
        }
    }

    let mut seen_arrows = HashSet::new();
    let mut arrows = Vec::with_capacity(file.arrows.len());
    for a in file.arrows {
        if a.id.trim().is_empty() || !seen_arrows.insert(a.id.clone()) {
            return Err(CoreError::InvalidCanvasJson(
                "Arrows require distinct nonempty IDs.".to_owned(),
            ));
        }
        if !a.position.x.is_finite()
            || !a.position.y.is_finite()
            || a.points.len() < 4
            || a.points.len() % 2 != 0
            || !a.points.iter().all(|v| v.is_finite())
        {
            return Err(CoreError::InvalidCanvasJson(
                "Arrow geometry must have finite position and even >=4 coordinates.".to_owned(),
            ));
        }
        let n = a.points.len();
        arrows.push(ArrowNode {
            id: a.id,
            kind: a.kind.unwrap_or_default(),
            x1: a.position.x + a.points[0],
            y1: a.position.y + a.points[1],
            x2: a.position.x + a.points[n - 2],
            y2: a.position.y + a.points[n - 1],
            stroke: a.stroke,
            stroke_width: a.stroke_width,
            pointer_length: a.pointer_length,
            pointer_width: a.pointer_width,
            fill: a.fill,
        });
    }

    let mut seen_texts = HashSet::new();
    let mut texts = Vec::with_capacity(file.texts.len());
    for t in file.texts {
        if t.id.trim().is_empty() || !seen_texts.insert(t.id.clone()) {
            return Err(CoreError::InvalidCanvasJson(
                "Texts require distinct nonempty IDs.".to_owned(),
            ));
        }
        if !t.position.x.is_finite() || !t.position.y.is_finite() {
            return Err(CoreError::InvalidCanvasJson(
                "Text coordinates must be finite.".to_owned(),
            ));
        }
        texts.push(TextNode {
            id: t.id,
            x: t.position.x,
            y: t.position.y,
            content: t.content,
            font_size: t.font_size,
            font_family: t.font_family,
            fill: t.fill,
            bold: t.bold,
            italic: t.italic,
            underline: t.underline,
        });
    }

    let mut seen_rects = HashSet::new();
    let mut rects = Vec::with_capacity(file.rects.len());
    for r in file.rects {
        if r.id.trim().is_empty() || !seen_rects.insert(r.id.clone()) {
            return Err(CoreError::InvalidCanvasJson(
                "Rectangles require distinct nonempty IDs.".to_owned(),
            ));
        }
        if !r.x.is_finite()
            || !r.y.is_finite()
            || !r.width.is_finite()
            || !r.height.is_finite()
            || matches!(r.stroke_width, Some(w) if !w.is_finite())
        {
            return Err(CoreError::InvalidCanvasJson(
                "Rectangle coordinates and dimensions must be finite.".to_owned(),
            ));
        }
        rects.push(r);
    }

    let mut max_mol_seq = 1u64;
    for atom in &atoms {
        if let Some(rest) = atom.molecule_id.as_str().strip_prefix("mol-") {
            if let Ok(n) = rest.parse::<u64>() {
                max_mol_seq = max_mol_seq.max(n.saturating_add(1));
            }
        }
    }

    Ok(SceneSnapshot {
        atoms,
        bonds,
        arrows,
        texts,
        rects,
        molecule_safety,
        next_atom_id,
        next_bond_id,
        next_molecule_seq: max_mol_seq,
    })
}
