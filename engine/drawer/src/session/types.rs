use serde::{Deserialize, Serialize};
use snapdraw_core::experiment::{ExperimentMoleculeSync, GramsPerMol};
use snapdraw_core::model::{
    ArrowNode, AtomId, BondId, CoreError, MoleculeId, Point, SceneSnapshot, VisualRectNode,
};
use snapdraw_core::policy::EditorPolicy;
use snapdraw_core::registries::{AgentBounds, AppMode, OverlayId};
use snapdraw_core::scene::{ArrowEndpoint, ChainDragSticky, HoverPlan, RectCorner};
use std::collections::HashMap;
use std::fmt;

/// Typed errors returned by [`crate::SnapChemDrawer`] and [`crate::session::DrawerSession`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DrawerError {
    InvalidInput(String),
    NotFound(String),
    UnknownTool(String),
    UnknownCommand(String),
    Core(CoreError),
    Dom(String),
}

impl fmt::Display for DrawerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(m)
            | Self::NotFound(m)
            | Self::UnknownTool(m)
            | Self::UnknownCommand(m)
            | Self::Dom(m) => f.write_str(m),
            Self::Core(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for DrawerError {}

impl From<CoreError> for DrawerError {
    fn from(value: CoreError) -> Self {
        Self::Core(value)
    }
}

/// Supported bond style presets for context menu and `bond.setStyle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BondStyleName {
    Single,
    Wedge,
    Dash,
    Racemic,
    Double,
    DoubleLeft,
    DoubleRight,
    DoubleEither,
    Triple,
}

impl BondStyleName {
    pub fn parse(raw: &str) -> Result<Self, DrawerError> {
        match raw.trim() {
            "single" => Ok(Self::Single),
            "wedge" => Ok(Self::Wedge),
            "dash" => Ok(Self::Dash),
            "racemic" => Ok(Self::Racemic),
            "double" => Ok(Self::Double),
            "double-left" => Ok(Self::DoubleLeft),
            "double-right" => Ok(Self::DoubleRight),
            "double-either" => Ok(Self::DoubleEither),
            "triple" => Ok(Self::Triple),
            other => Err(DrawerError::InvalidInput(format!(
                "Unknown bond style \"{other}\"."
            ))),
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Wedge => "wedge",
            Self::Dash => "dash",
            Self::Racemic => "racemic",
            Self::Double => "double",
            Self::DoubleLeft => "double-left",
            Self::DoubleRight => "double-right",
            Self::DoubleEither => "double-either",
            Self::Triple => "triple",
        }
    }
}

/// Pointer event phase forwarded from Canvas2D or headless tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerKind {
    Down,
    Move,
    Up,
    Cancel,
    Leave,
}

impl PointerKind {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "pointerdown" | "down" => Some(Self::Down),
            "pointermove" | "move" => Some(Self::Move),
            "pointerup" | "up" => Some(Self::Up),
            "pointercancel" | "cancel" => Some(Self::Cancel),
            "mouseleave" | "leave" => Some(Self::Leave),
            _ => None,
        }
    }
}

/// Selection tool mode persisted between box and lasso toggles.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SelectionMode {
    #[default]
    Box,
    Lasso,
}

/// Configuration for initializing a [`crate::SnapChemDrawer`].
#[derive(Debug, Clone)]
pub struct DrawerOptions {
    pub mode: AppMode,
    pub initial_theme_id: String,
    pub bind_document_theme: bool,
    pub fill_viewport: bool,
    pub minimal: bool,
    pub enabled_panels: Option<Vec<String>>,
    pub enabled_overlays: Option<Vec<OverlayId>>,
    pub initial_width: f64,
    pub initial_height: f64,
    pub policy: EditorPolicy,
}

impl Default for DrawerOptions {
    fn default() -> Self {
        Self {
            mode: AppMode::Standalone,
            initial_theme_id: "light".to_owned(),
            bind_document_theme: true,
            fill_viewport: true,
            minimal: false,
            enabled_panels: None,
            enabled_overlays: None,
            initial_width: 800.0,
            initial_height: 520.0,
            policy: EditorPolicy::default(),
        }
    }
}

/// Preview of the next bond state when hovering an existing bond in [`snapdraw_core::scene::HoverMode::Cycle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CyclePreviewSummary {
    pub order: u8,
    pub stereo: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub double_orient: Option<u8>,
    pub shape: u32,
}

/// Summary of the current hover preview for inspection and test telemetry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HoverSummary {
    pub kind: &'static str,
    pub mode: &'static str,
    pub target_atom_id: Option<u64>,
    pub target_bond_id: Option<u64>,
    pub segment_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cycle_preview: Option<CyclePreviewSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ring_aromatic: Option<bool>,
}

/// Connected-component chemical telemetry exposed to the host ELN notebook so it
/// can compute stoichiometry rows without duplicating chemistry logic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoichiometricFragmentSummary {
    pub id: MoleculeId,
    pub name: String,
    pub formula: String,
    pub molecular_weight: Option<f64>,
    pub exact_mass: Option<f64>,
    pub smiles: String,
    pub atom_ids: Vec<AtomId>,
    pub bond_ids: Vec<BondId>,
    pub bounds: AgentBounds,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ghs_labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub h_codes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ghs_signal_word: Option<String>,
}

impl StoichiometricFragmentSummary {
    /// Convert to [`ExperimentMoleculeSync`] for [`snapdraw_core::ExperimentState::sync_page`].
    #[must_use]
    pub fn to_experiment_sync(&self) -> ExperimentMoleculeSync {
        ExperimentMoleculeSync {
            id: self.id.clone(),
            name: self.name.clone(),
            formula: self.formula.clone(),
            molecular_weight: self.molecular_weight.and_then(|w| GramsPerMol::new(w).ok()),
            exact_mass: self.exact_mass,
        }
    }
}

/// Camera transform mirrored cleanly on both native and browser hosts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraState {
    pub tx: f64,
    pub ty: f64,
    pub scale: f64,
    pub width: f64,
    pub height: f64,
}

impl Default for CameraState {
    fn default() -> Self {
        Self {
            tx: 0.0,
            ty: 0.0,
            scale: 1.0,
            width: 800.0,
            height: 520.0,
        }
    }
}

impl CameraState {
    #[must_use]
    pub fn screen_to_world(self, sx: f64, sy: f64) -> Point {
        Point::new((sx - self.tx) / self.scale, (sy - self.ty) / self.scale)
    }

    #[must_use]
    pub fn world_to_screen(self, wx: f64, wy: f64) -> Point {
        Point::new(wx * self.scale + self.tx, wy * self.scale + self.ty)
    }

    pub fn pan_by(&mut self, dx: f64, dy: f64) {
        if dx.is_finite() && dy.is_finite() {
            self.tx += dx;
            self.ty += dy;
        }
    }

    pub fn zoom_at(&mut self, sx: f64, sy: f64, factor: f64) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let next = (self.scale * factor).clamp(0.1, 10.0);
        let world = self.screen_to_world(sx, sy);
        self.scale = next;
        self.tx = sx - world.x * next;
        self.ty = sy - world.y * next;
    }

    pub fn reset(&mut self) {
        self.tx = 0.0;
        self.ty = 0.0;
        self.scale = 1.0;
    }
}

/// What geometry a drag-grow gesture produces once pointer movement crosses threshold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragGrowKind {
    /// Dragging out of a vertex grows a 1..=24 bond zig-zag chain (with free first shell).
    Chain,
    /// Dragging off an edge fuses a ring (`dynamic_sides` scales 3..=8 by drag distance),
    /// or dragging out of a vertex under a ring tool rotates a spiro ring.
    Ring {
        sides: u8,
        aromatic: bool,
        dynamic_sides: bool,
    },
    /// Dragging out of a vertex or edge under `template:<name>` rotates/flips the ring template.
    Template,
}

/// Drag-grow state for extending alkyl chains out of a vertex or fusing rings off an edge.
#[derive(Debug, Clone)]
pub struct DragGrowState {
    pub kind: DragGrowKind,
    pub start_x: f64,
    pub start_y: f64,
    pub anchor_atom_id: Option<AtomId>,
    pub anchor_bond_id: Option<BondId>,
    pub moved: bool,
    pub preview: Option<HoverPlan>,
    pub chain_sticky: ChainDragSticky,
    pub last_ring_bucket: Option<usize>,
}

/// Snapshot of selected IDs saved before an in-place duplicate-drag for clean cancel rollback.
#[derive(Debug, Clone, Default)]
pub struct SavedSelection {
    pub atom_ids: Vec<AtomId>,
    pub text_ids: Vec<String>,
    pub arrow_ids: Vec<String>,
    pub rect_ids: Vec<String>,
}

/// Target under the pointer when pressing down with `Alt` or `Ctrl/Cmd` on a selected item.
#[derive(Debug, Clone)]
pub enum PendingDuplicateTarget {
    Atom(AtomId),
    Bond(AtomId, AtomId),
    Text(String),
    Arrow(String),
    Rect(String),
}

/// Deferred duplicate-and-drag state waiting for the 6px movement threshold so static
/// `Ctrl/Cmd+Click` toggles still fire cleanly on release.
#[derive(Debug, Clone)]
pub struct PendingDuplicateDragSession {
    pub start_x: f64,
    pub start_y: f64,
    pub target: PendingDuplicateTarget,
    pub ctrl_or_meta: bool,
    pub shift: bool,
}

/// Target under the pointer when pressing down with `Shift` on an atom/bond/text/arrow/rect.
#[derive(Debug, Clone)]
pub enum PendingShiftTarget {
    Atom(AtomId),
    Bond(AtomId, AtomId),
    Text(String),
    Arrow(String),
    Rect(String),
}

/// Deferred Shift-click vs. Shift-drag session waiting for the movement threshold so
/// static `Shift+Click` toggles on release while `Shift+Drag` translates axis-locked.
#[derive(Debug, Clone)]
pub struct PendingShiftDragSession {
    pub start_x: f64,
    pub start_y: f64,
    pub target: PendingShiftTarget,
    pub was_selected: bool,
}

/// Axis along which a drag alignment guide aligns objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AlignmentAxis {
    X,
    Y,
}

/// Bounding-box edge or center involved in a drag alignment guide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AlignmentEdge {
    Min,
    Center,
    Max,
}

/// Active bounding-box alignment guide emitted during drag-move.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlignmentGuide {
    pub axis: AlignmentAxis,
    pub value: f64,
    pub source_edge: AlignmentEdge,
    pub target_edge: AlignmentEdge,
    pub target_id: String,
}

/// Active selected-items translation drag committed atomically on release.
#[derive(Debug, Clone)]
pub struct SelectionDragSession {
    pub start_x: f64,
    pub start_y: f64,
    pub origin_atoms: HashMap<AtomId, Point>,
    pub origin_texts: HashMap<String, Point>,
    pub origin_arrows: HashMap<String, (Point, Point)>,
    pub origin_rects: HashMap<String, Point>,
    pub moved: bool,
    pub alignment_guides: Vec<AlignmentGuide>,
    pub cancel_selection: Option<SavedSelection>,
    /// World press position when starting drag on an already-selected target from a drawing tool,
    /// allowing static clicks (< 4 px) to clear selection and perform the tool's single-click edit.
    pub click_fallback: Option<Point>,
}

/// Active free-text annotation drag session under `tool == "text"`.
#[derive(Debug, Clone)]
pub struct TextDragSession {
    pub text_id: String,
    pub start_x: f64,
    pub start_y: f64,
    pub origin: Point,
    pub moved: bool,
    pub alignment_guides: Vec<AlignmentGuide>,
}

/// Active rotation-dial session committed atomically on completion.
#[derive(Debug, Clone)]
pub struct RotateSession {
    pub before: SceneSnapshot,
    pub origin_atoms: HashMap<AtomId, Point>,
    pub origin_texts: HashMap<String, Point>,
    pub origin_arrows: HashMap<String, (Point, Point)>,
    pub origin_rects: HashMap<String, Point>,
    pub center: Point,
    pub total_deg: f64,
}

/// Hovered resize/endpoint handle of a currently selected visual shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoveredShapeHandle {
    RectCorner(RectCorner),
    ArrowEndpoint(ArrowEndpoint),
}

/// Target handle captured at pointer-down for live corner/endpoint resizing.
#[derive(Debug, Clone)]
pub enum ShapeHandleTarget {
    RectCorner {
        rect_id: String,
        corner: RectCorner,
        initial: VisualRectNode,
    },
    ArrowEndpoint {
        arrow_id: String,
        endpoint: ArrowEndpoint,
        initial: ArrowNode,
    },
}

/// Active corner or endpoint handle drag session committed atomically on release.
#[derive(Debug, Clone)]
pub struct ShapeHandleDragSession {
    pub target: ShapeHandleTarget,
    pub start_world: Point,
    pub moved: bool,
}

/// Partial style/size update applied atomically to selected visual shapes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShapeStylePatch {
    pub stroke: Option<Option<String>>,
    pub fill: Option<Option<String>>,
    pub stroke_width: Option<f64>,
    pub dashed: Option<bool>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub arrow_length: Option<f64>,
}

/// Aggregated field value across 1..N selected shapes (standard multi-select inspector semantics).
#[derive(Debug, Clone, PartialEq)]
pub enum ShapeFieldValue<T> {
    /// Every selected shape contributing to this field shares the same value.
    Same(T),
    /// Selected shapes disagree on this field; controls display empty/mixed until edited.
    Mixed,
}

/// Read-only snapshot driving the centered lower-toolbar Shape Tuning Bar.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeTuningState {
    pub has_rect: bool,
    pub has_arrow: bool,
    pub selected_count: usize,
    pub fill: ShapeFieldValue<Option<String>>,
    pub stroke: ShapeFieldValue<String>,
    pub stroke_width: ShapeFieldValue<f64>,
    pub dashed: Option<ShapeFieldValue<bool>>,
    pub rect_width: Option<ShapeFieldValue<f64>>,
    pub rect_height: Option<ShapeFieldValue<f64>>,
    pub arrow_length: Option<ShapeFieldValue<f64>>,
}

/// Partial typography/color update applied atomically to selected free-text annotations.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextStylePatch {
    pub fill: Option<Option<String>>,
    pub font_size: Option<f64>,
    pub font_family: Option<String>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
}

/// Read-only snapshot driving the centered lower-toolbar Text Formatting Bar.
#[derive(Debug, Clone, PartialEq)]
pub struct TextTuningState {
    pub selected_count: usize,
    pub fill: ShapeFieldValue<Option<String>>,
    pub font_size: ShapeFieldValue<f64>,
    pub font_family: ShapeFieldValue<String>,
    pub bold: ShapeFieldValue<bool>,
    pub italic: ShapeFieldValue<bool>,
    pub underline: ShapeFieldValue<bool>,
}

/// Transient overlay requests triggered programmatically or by UI actions.
#[derive(Debug, Clone, PartialEq)]
pub enum OverlayRequest {
    None,
    ElementPicker {
        atom_id: Option<AtomId>,
    },
    RingTemplates {
        x: Option<f64>,
        y: Option<f64>,
    },
    ContextMenu {
        atom_id: Option<AtomId>,
        bond_id: Option<BondId>,
        wx: f64,
        wy: f64,
        client_x: f64,
        client_y: f64,
    },
    TextEditor {
        text_id: Option<String>,
        wx: f64,
        wy: f64,
    },
    CloseAll,
}

/// Exclusive active pointer/dial gesture state for [`crate::session::DrawerSession`],
/// making overlapping modal canvas interactions unrepresentable at compile time.
#[derive(Debug, Clone, Default)]
pub enum InteractionState {
    #[default]
    Idle,
    Panning {
        start_screen: Point,
    },
    PendingEmptyCanvasDrag {
        start: Point,
        had_selection_on_down: bool,
        additive: bool,
    },
    Marquee {
        rect: [f64; 4],
        additive: bool,
    },
    Lasso {
        points: Vec<f64>,
        additive: bool,
    },
    DragGrow(DragGrowState),
    PendingDuplicateDrag(PendingDuplicateDragSession),
    PendingShiftDrag(PendingShiftDragSession),
    SelectionDrag(SelectionDragSession),
    TextDrag(TextDragSession),
    Rotating(RotateSession),
    ShapeHandleDrag(ShapeHandleDragSession),
}

impl InteractionState {
    #[must_use]
    pub const fn is_idle(&self) -> bool {
        matches!(self, Self::Idle)
    }

    #[must_use]
    pub const fn is_panning(&self) -> bool {
        matches!(self, Self::Panning { .. })
    }

    #[must_use]
    pub const fn marquee_rect(&self) -> Option<[f64; 4]> {
        match self {
            Self::Marquee { rect, .. } => Some(*rect),
            _ => None,
        }
    }

    #[must_use]
    pub fn lasso_points(&self) -> Option<&[f64]> {
        match self {
            Self::Lasso { points, .. } => Some(points.as_slice()),
            _ => None,
        }
    }

    #[must_use]
    pub const fn drag_grow(&self) -> Option<&DragGrowState> {
        match self {
            Self::DragGrow(drag) => Some(drag),
            _ => None,
        }
    }

    #[must_use]
    pub const fn rotate_session(&self) -> Option<&RotateSession> {
        match self {
            Self::Rotating(rot) => Some(rot),
            _ => None,
        }
    }

    #[must_use]
    pub const fn shape_handle_drag(&self) -> Option<&ShapeHandleDragSession> {
        match self {
            Self::ShapeHandleDrag(shd) => Some(shd),
            _ => None,
        }
    }

    #[must_use]
    pub fn alignment_guides(&self) -> &[AlignmentGuide] {
        match self {
            Self::SelectionDrag(sd) if sd.moved => sd.alignment_guides.as_slice(),
            Self::TextDrag(td) if td.moved => td.alignment_guides.as_slice(),
            _ => &[],
        }
    }

    #[must_use]
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Panning { .. } => "panning",
            Self::PendingEmptyCanvasDrag { .. } => "pending-empty-drag",
            Self::Marquee { .. } => "marquee",
            Self::Lasso { .. } => "lasso",
            Self::DragGrow(_) => "drag-grow",
            Self::PendingDuplicateDrag(_) => "pending-duplicate-drag",
            Self::PendingShiftDrag(_) => "pending-shift-drag",
            Self::SelectionDrag(_) => "selection-drag",
            Self::TextDrag(_) => "text-drag",
            Self::Rotating(_) => "rotating",
            Self::ShapeHandleDrag(_) => "shape-handle-drag",
        }
    }
}
