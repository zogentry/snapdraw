//! Pure-Rust interactive editor session, pointer/keyboard state machine,
//! undo/redo transactions, command execution, and AgentBridge DTOs.
//!
//! Zero `web-sys` or `wasm-bindgen` dependencies — fully testable natively via `cargo test`.

mod annotations;
mod commands;
mod editing;
mod keyboard;
mod manifest;
mod pointer;
mod smarts;
mod types;

pub use types::{
    BondStyleName, CameraState, CyclePreviewSummary, DragGrowKind, DragGrowState, DrawerError,
    DrawerOptions, HoverSummary, HoveredShapeHandle, InteractionState, OverlayRequest,
    PendingDuplicateDragSession, PendingDuplicateTarget, PointerKind, RotateSession,
    SavedSelection, SelectionDragSession, SelectionMode, ShapeFieldValue, ShapeHandleDragSession,
    ShapeHandleTarget, ShapeStylePatch, ShapeTuningState, StoichiometricFragmentSummary,
    TextDragSession, TextStylePatch, TextTuningState,
};

use crate::export::{
    component_to_atom_bond_inputs, expanded_component_to_mol_block, register_drawer_codecs,
};
use crate::help_tour::TourState;
use crate::render_cache::{
    bond_parts_to_v3_shape, build_render_cache_with_style_and_styled_text,
    estimate_anchored_label_box, estimate_text_box_size_styled, standalone_element_preview,
    EditorStyleSettings, PlacedAtomLabel, RenderCache,
};
use serde_json::{json, Value};
use snapdraw_core::codec::CodecRegistry;
use snapdraw_core::elements::is_element_symbol;
use snapdraw_core::model::{
    ArrowNode, AtomId, AtomNode, BondEdge, BondId, BondOrder, BondStereo, DoubleOrient, MoleculeId,
    Point, SceneSnapshot, VisualRectNode,
};
use snapdraw_core::policy::EditorPolicy;
use snapdraw_core::registries::{
    AgentBounds, AgentEvent, AppMode, KeymapRegistry, OverlayId, OverlayRegistry, PanelRegistry,
    ThemeRegistry,
};
use snapdraw_core::scene::{
    compute_component_properties, connected_components, dist_to_segment,
    reconcile_fragment_ownership, validate_scene_valences, DrawingTool, HoverKind, HoverMode,
    HoverPlan, RectCorner, RingTemplateGeometry, UndoHistory,
};
use snapdraw_web_ui::chem_naming::{analyze_molecule, MoleculeAnalysis};
use snapdraw_web_ui::ring_templates::RING_TEMPLATES;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Complete pure-Rust chemical drawer state machine and coordinator.
pub struct DrawerSession {
    pub mode: AppMode,
    pub scene: SceneSnapshot,
    pub scene_revision: u64,
    pub history: UndoHistory<SceneSnapshot>,
    pub render_cache: Option<RenderCache>,
    pub active_tool: String,
    pub selection_mode: SelectionMode,
    pub selected_atom_ids: BTreeSet<AtomId>,
    pub selected_text_ids: BTreeSet<String>,
    pub selected_arrow_ids: BTreeSet<String>,
    pub selected_rect_ids: BTreeSet<String>,
    pub sidebar_select_anchor: Option<String>,
    pub selection_version: u32,
    pub bond_cycle_start: HashMap<BondId, DoubleOrient>,
    pub hover: HoverPlan,
    pub hovered_mol_id: Option<MoleculeId>,
    pub hovered_text_id: Option<String>,
    pub hovered_arrow_id: Option<String>,
    pub hovered_rect_id: Option<String>,
    pub hovered_shape_handle: Option<HoveredShapeHandle>,
    pub hidden_molecules: HashSet<String>,
    pub last_pointer_world: Option<Point>,
    pub shift_held: bool,
    pub alt_held: bool,
    pub space_held: bool,
    pub space_pan_used: bool,
    pub interaction: InteractionState,
    pub has_dom_text_editor: bool,
    pub text_editor_open: bool,
    pub active_editing_text_id: Option<String>,
    pub custom_pivot: Option<Point>,
    pub camera: CameraState,
    pub theme_registry: ThemeRegistry,
    pub panel_registry: PanelRegistry,
    pub overlay_registry: OverlayRegistry,
    pub keymap_registry: KeymapRegistry,
    pub codec_registry: CodecRegistry,
    pub bind_document_theme: bool,
    pub fill_viewport: bool,
    pub minimal: bool,
    pub molecule_roles: BTreeMap<String, String>,
    pub molecule_names: BTreeMap<String, MoleculeAnalysis>,
    name_cache_by_molblock: HashMap<String, MoleculeAnalysis>,
    pub clipboard: Option<SceneSnapshot>,
    pub last_copied_text: Option<String>,
    pub paste_count: u32,
    pub show_stereo_labels: bool,
    pub show_role_badges: bool,
    pub help_open: bool,
    pub style: EditorStyleSettings,
    pub style_revision: u64,
    pub policy: EditorPolicy,
    pub settings_open: bool,
    pub text_panel_open: bool,
    pub help_query: String,
    pub tour: TourState,
    next_aux_seq: u64,
    event_seq: u64,
    event_log: Vec<AgentEvent>,
    pub pending_scene_notify: bool,
    pub pending_theme_notify: bool,
    pending_events: Vec<AgentEvent>,
    pub pending_overlay: OverlayRequest,
}

impl Default for DrawerSession {
    fn default() -> Self {
        Self::new(DrawerOptions::default())
    }
}

impl DrawerSession {
    /// Create a fresh standalone or embedded drawer session.
    #[must_use]
    pub fn new(options: DrawerOptions) -> Self {
        let mut theme_registry = ThemeRegistry::new_default();
        let _ = theme_registry.set_active(&options.initial_theme_id);

        let panel_refs: Option<Vec<&str>> = options
            .enabled_panels
            .as_ref()
            .map(|list| list.iter().map(String::as_str).collect());
        let panel_registry = PanelRegistry::create_default(options.mode, panel_refs.as_deref());
        let overlay_registry = OverlayRegistry::create_default(options.enabled_overlays.as_deref());
        let keymap_registry = KeymapRegistry::create_default();
        let mut codec_registry = CodecRegistry::new_default();
        register_drawer_codecs(&mut codec_registry);

        let camera = CameraState {
            width: options.initial_width.max(300.0),
            height: options.initial_height.max(200.0),
            ..CameraState::default()
        };

        let empty = SceneSnapshot::empty();
        Self {
            mode: options.mode,
            scene: empty.clone(),
            scene_revision: 1,
            history: UndoHistory::new(empty),
            render_cache: None,
            active_tool: "single".to_owned(),
            selection_mode: SelectionMode::Box,
            selected_atom_ids: BTreeSet::new(),
            selected_text_ids: BTreeSet::new(),
            selected_arrow_ids: BTreeSet::new(),
            selected_rect_ids: BTreeSet::new(),
            sidebar_select_anchor: None,
            selection_version: 0,
            bond_cycle_start: HashMap::new(),
            hover: HoverPlan::empty(),
            hovered_mol_id: None,
            hovered_text_id: None,
            hovered_arrow_id: None,
            hovered_rect_id: None,
            hovered_shape_handle: None,
            hidden_molecules: HashSet::new(),
            last_pointer_world: None,
            shift_held: false,
            alt_held: false,
            space_held: false,
            space_pan_used: false,
            interaction: InteractionState::Idle,
            has_dom_text_editor: false,
            text_editor_open: false,
            active_editing_text_id: None,
            custom_pivot: None,
            camera,
            theme_registry,
            panel_registry,
            overlay_registry,
            keymap_registry,
            codec_registry,
            bind_document_theme: options.bind_document_theme,
            fill_viewport: options.fill_viewport,
            minimal: options.minimal,
            molecule_roles: BTreeMap::new(),
            molecule_names: BTreeMap::new(),
            name_cache_by_molblock: HashMap::new(),
            clipboard: None,
            last_copied_text: None,
            paste_count: 0,
            show_stereo_labels: true,
            show_role_badges: options.mode == AppMode::Notebook,
            help_open: false,
            style: EditorStyleSettings::default(),
            style_revision: 1,
            policy: options.policy,
            settings_open: false,
            text_panel_open: false,
            help_query: String::new(),
            tour: TourState::default(),
            next_aux_seq: 1,
            event_seq: 0,
            event_log: Vec::new(),
            pending_scene_notify: false,
            pending_theme_notify: false,
            pending_events: Vec::new(),
            pending_overlay: OverlayRequest::None,
        }
    }

    pub fn take_pending_events(&mut self) -> Vec<AgentEvent> {
        std::mem::take(&mut self.pending_events)
    }

    pub fn emit_event(&mut self, event_type: &str, detail: BTreeMap<String, Value>) {
        self.event_seq = self.event_seq.saturating_add(1);
        let ev = AgentEvent {
            seq: self.event_seq,
            event_type: event_type.to_owned(),
            timestamp: self.event_seq,
            detail,
        };
        self.event_log.push(ev.clone());
        if self.event_log.len() > 200 {
            let drain = self.event_log.len() - 200;
            self.event_log.drain(0..drain);
        }
        self.pending_events.push(ev);
    }

    #[must_use]
    pub fn event_log(&self, limit: usize) -> Vec<AgentEvent> {
        let len = self.event_log.len();
        let start = len.saturating_sub(limit);
        self.event_log[start..].to_vec()
    }

    fn cache_revision_key(&self) -> u64 {
        self.scene_revision
            .wrapping_add(self.style_revision.rotate_left(32))
    }

    /// Ensure the cached [`RenderCache`] matches `self.scene_revision` and `self.style_revision`
    /// using `measure_box` and styled `measure_text(content, font_size, font_family, bold, italic)` callbacks.
    pub fn ensure_render_cache_with_styled_text(
        &mut self,
        measure_box: impl FnMut(&str, &str, i32, bool) -> [f64; 4],
        measure_text: impl FnMut(&str, f64, &str, bool, bool) -> (f64, f64),
    ) -> &RenderCache {
        let target_rev = self.cache_revision_key();
        let style_fp = self.style.content_fingerprint();
        let stale = self
            .render_cache
            .as_ref()
            .is_none_or(|c| c.revision != target_rev || c.style_fingerprint != style_fp);
        if stale {
            self.render_cache = Some(build_render_cache_with_style_and_styled_text(
                &self.scene,
                target_rev,
                &self.style,
                measure_box,
                measure_text,
            ));
        }
        self.render_cache.as_ref().expect("populated above")
    }

    /// Ensure the cached [`RenderCache`] matches `self.scene_revision` and `self.style_revision`
    /// using `measure_box` and `measure_text` callbacks.
    pub fn ensure_render_cache_with_text(
        &mut self,
        measure_box: impl FnMut(&str, &str, i32, bool) -> [f64; 4],
        mut measure_text: impl FnMut(&str, f64, &str) -> (f64, f64),
    ) -> &RenderCache {
        self.ensure_render_cache_with_styled_text(measure_box, move |c, s, fam, _, _| {
            measure_text(c, s, fam)
        })
    }

    /// Ensure the cached [`RenderCache`] matches `self.scene_revision` using `measure_box`.
    pub fn ensure_render_cache_with(
        &mut self,
        measure_box: impl FnMut(&str, &str, i32, bool) -> [f64; 4],
    ) -> &RenderCache {
        self.ensure_render_cache_with_styled_text(measure_box, |content, font_size, _, bold, _| {
            estimate_text_box_size_styled(content, font_size, bold)
        })
    }

    /// Ensure the cached [`RenderCache`] using pure-Rust fallback font metrics.
    pub fn ensure_render_cache_headless(&mut self) -> &RenderCache {
        let font_size = self.style.atom_font_size_px;
        self.ensure_render_cache_with(move |el, text, charge, anchor_right| {
            estimate_anchored_label_box(el, text, charge, anchor_right, font_size)
        })
    }

    /// Return current clash-aware label telemetry for every rendered atom label.
    #[must_use]
    pub fn label_telemetry(&mut self) -> Vec<PlacedAtomLabel> {
        let cache = self.ensure_render_cache_headless();
        cache.formatted_labels.values().cloned().collect()
    }

    /// Return sorted atom IDs (`u64`) whose covalent bond order exceeds their effective valence.
    #[must_use]
    pub fn invalid_valence_atom_ids(&self) -> Vec<u64> {
        if let Some(cache) = &self.render_cache {
            let mut ids: Vec<u64> = cache.invalid_valence_atoms.iter().map(|id| id.0).collect();
            ids.sort_unstable();
            return ids;
        }
        validate_scene_valences(&self.scene)
            .into_iter()
            .map(|id| id.0)
            .collect()
    }

    /// Recompute pure-Rust IUPAC names & SMILES via `snapchem-web-ui::chem_naming`.
    pub fn refresh_compound_names(&mut self) {
        let by_id: HashMap<AtomId, &AtomNode> =
            self.scene.atoms.iter().map(|a| (a.id, a)).collect();
        let mut next_names = BTreeMap::new();

        for comp in connected_components(&self.scene) {
            let Some(first) = comp.first().and_then(|id| by_id.get(id)) else {
                continue;
            };
            let mol_id = first.molecule_id.0.clone();
            let comp_atoms: Vec<&AtomNode> = comp
                .iter()
                .filter_map(|id| by_id.get(id))
                .copied()
                .collect();
            let comp_set: HashSet<AtomId> = comp.iter().copied().collect();
            let comp_bonds: Vec<&BondEdge> = self
                .scene
                .bonds
                .iter()
                .filter(|b| comp_set.contains(&b.a) && comp_set.contains(&b.b))
                .collect();
            let (exp_atoms, exp_bonds) =
                snapdraw_core::expand_component_for_export(&comp_atoms, &comp_bonds);
            let mol_block = expanded_component_to_mol_block(&exp_atoms, &exp_bonds);

            let analysis = if let Some(cached) = self.name_cache_by_molblock.get(&mol_block) {
                cached.clone()
            } else {
                const MAX_NAME_CACHE_ENTRIES: usize = 512;
                let (atom_inputs, bond_inputs) =
                    component_to_atom_bond_inputs(&exp_atoms, &exp_bonds);
                let res = analyze_molecule(atom_inputs, bond_inputs);
                if !res.name.is_empty() {
                    if self.name_cache_by_molblock.len() >= MAX_NAME_CACHE_ENTRIES {
                        self.name_cache_by_molblock.clear();
                    }
                    self.name_cache_by_molblock.insert(mol_block, res.clone());
                }
                res
            };
            next_names.insert(mol_id, analysis);
        }

        self.molecule_names = next_names;
    }

    /// Number of cached component-analysis entries currently retained in `name_cache_by_molblock`.
    #[must_use]
    pub fn name_cache_len(&self) -> usize {
        self.name_cache_by_molblock.len()
    }

    /// True when at least one atom, text annotation, arrow, or rectangle is selected.
    #[must_use]
    pub fn has_any_selection(&self) -> bool {
        !self.selected_atom_ids.is_empty()
            || !self.selected_text_ids.is_empty()
            || !self.selected_arrow_ids.is_empty()
            || !self.selected_rect_ids.is_empty()
    }

    /// Hit-test visible (non-hidden) atoms using [`HitTestPolicy::atom_radius_px`].
    #[must_use]
    pub(crate) fn hit_visible_atom_at(
        &self,
        wx: f64,
        wy: f64,
        exclude_atom_ids: &[AtomId],
    ) -> Option<&AtomNode> {
        pointer::hit_visible_atom_within(
            &self.scene,
            &self.hidden_molecules,
            wx,
            wy,
            self.policy.hit_test.atom_radius_px,
            exclude_atom_ids,
        )
    }

    /// Hit-test visible (non-hidden) bonds using [`HitTestPolicy::bond_distance_px`].
    #[must_use]
    pub(crate) fn hit_visible_bond_at(
        &self,
        wx: f64,
        wy: f64,
        exclude_bond_id: Option<BondId>,
        exclude_incident_atom_id: Option<AtomId>,
    ) -> Option<&BondEdge> {
        pointer::hit_visible_bond_within(
            &self.scene,
            &self.hidden_molecules,
            wx,
            wy,
            self.policy.hit_test.bond_distance_px,
            exclude_bond_id,
            exclude_incident_atom_id,
        )
    }

    /// Hit-test visible (non-hidden) arrows within `policy.hit_test.arrow_distance_px`.
    #[must_use]
    pub fn hit_arrow_visible(&self, wx: f64, wy: f64) -> Option<String> {
        let mut best: Option<&ArrowNode> = None;
        let mut best_dist = self.policy.hit_test.arrow_distance_px;
        for arrow in self.scene.arrows.iter().rev() {
            if self.hidden_molecules.contains(&arrow.id) {
                continue;
            }
            let d = dist_to_segment(wx, wy, arrow.x1, arrow.y1, arrow.x2, arrow.y2);
            if d <= best_dist {
                best_dist = d;
                best = Some(arrow);
            }
        }
        best.map(|a| a.id.clone())
    }

    /// Hit-test visible (non-hidden) visual rectangle borders (excluding interiors) within `policy.hit_test.rect_border_distance_px`.
    #[must_use]
    pub fn hit_rect_border_visible(&self, wx: f64, wy: f64) -> Option<String> {
        let mut best: Option<&VisualRectNode> = None;
        let mut best_dist = self.policy.hit_test.rect_border_distance_px;
        for rect in self.scene.rects.iter().rev() {
            if self.hidden_molecules.contains(&rect.id) {
                continue;
            }
            let rx0 = rect.x.min(rect.x + rect.width);
            let rx1 = rect.x.max(rect.x + rect.width);
            let ry0 = rect.y.min(rect.y + rect.height);
            let ry1 = rect.y.max(rect.y + rect.height);
            let d = dist_to_segment(wx, wy, rx0, ry0, rx1, ry0)
                .min(dist_to_segment(wx, wy, rx0, ry1, rx1, ry1))
                .min(dist_to_segment(wx, wy, rx0, ry0, rx0, ry1))
                .min(dist_to_segment(wx, wy, rx1, ry0, rx1, ry1));
            if d <= best_dist {
                best_dist = d;
                best = Some(rect);
            }
        }
        best.map(|r| r.id.clone())
    }

    fn prune_selection(&mut self) {
        let valid: HashSet<AtomId> = self
            .scene
            .atoms
            .iter()
            .filter(|a| !self.hidden_molecules.contains(a.molecule_id.as_str()))
            .map(|a| a.id)
            .collect();
        let before = self.selected_atom_ids.len();
        self.selected_atom_ids.retain(|id| valid.contains(id));

        let valid_texts: HashSet<&str> = self
            .scene
            .texts
            .iter()
            .filter(|t| !self.hidden_molecules.contains(&t.id))
            .map(|t| t.id.as_str())
            .collect();
        let before_texts = self.selected_text_ids.len();
        self.selected_text_ids
            .retain(|id| valid_texts.contains(id.as_str()));

        let valid_arrows: HashSet<&str> = self
            .scene
            .arrows
            .iter()
            .filter(|a| !self.hidden_molecules.contains(&a.id))
            .map(|a| a.id.as_str())
            .collect();
        let before_arrows = self.selected_arrow_ids.len();
        self.selected_arrow_ids
            .retain(|id| valid_arrows.contains(id.as_str()));

        let valid_rects: HashSet<&str> = self
            .scene
            .rects
            .iter()
            .filter(|r| !self.hidden_molecules.contains(&r.id))
            .map(|r| r.id.as_str())
            .collect();
        let before_rects = self.selected_rect_ids.len();
        self.selected_rect_ids
            .retain(|id| valid_rects.contains(id.as_str()));

        if self
            .hovered_text_id
            .as_deref()
            .is_some_and(|id| !valid_texts.contains(id))
        {
            self.hovered_text_id = None;
        }
        if self
            .hovered_arrow_id
            .as_deref()
            .is_some_and(|id| !valid_arrows.contains(id))
        {
            self.hovered_arrow_id = None;
        }
        if self
            .hovered_rect_id
            .as_deref()
            .is_some_and(|id| !valid_rects.contains(id))
        {
            self.hovered_rect_id = None;
        }
        if self.hovered_mol_id.as_ref().is_some_and(|mid| {
            self.hidden_molecules.contains(mid.as_str())
                || !self.scene.atoms.iter().any(|a| &a.molecule_id == mid)
        }) {
            self.hovered_mol_id = None;
        }
        if self
            .active_editing_text_id
            .as_deref()
            .is_some_and(|id| !valid_texts.contains(id))
        {
            self.active_editing_text_id = None;
            self.text_editor_open = false;
        }

        if self.selected_atom_ids.len() != before
            || self.selected_text_ids.len() != before_texts
            || self.selected_arrow_ids.len() != before_arrows
            || self.selected_rect_ids.len() != before_rects
        {
            if !self.has_any_selection() {
                self.custom_pivot = None;
            }
            self.selection_version = self.selection_version.wrapping_add(1);
        }
    }

    fn prune_bond_cycle_start(&mut self) {
        let double_bonds: HashSet<BondId> = self
            .scene
            .bonds
            .iter()
            .filter(|b| b.order == BondOrder::Double && b.stereo == BondStereo::None)
            .map(|b| b.id)
            .collect();
        self.bond_cycle_start
            .retain(|bid, _| double_bonds.contains(bid));
    }

    fn after_scene_change(&mut self, notify: bool) {
        self.scene_revision = self.scene_revision.wrapping_add(1);
        self.render_cache = None;
        self.prune_selection();
        self.prune_bond_cycle_start();
        self.refresh_compound_names();
        if notify {
            self.pending_scene_notify = true;
        }
    }

    /// Execute an atomic scene mutation recorded as 1 entry on [`UndoHistory`].
    pub fn commit_mutation<R>(&mut self, mutator: impl FnOnce(&mut SceneSnapshot) -> R) -> R {
        let mut draft = self.scene.clone();
        let out = mutator(&mut draft);
        reconcile_fragment_ownership(&mut draft);
        self.history.commit(draft.clone());
        self.scene = draft;
        self.after_scene_change(true);
        out
    }

    /// Abort any active modal pointer/dial interaction and roll back uncommitted preview geometry.
    pub fn cancel_interaction(&mut self) -> bool {
        let prev = std::mem::take(&mut self.interaction);
        match prev {
            InteractionState::Idle => false,
            InteractionState::Panning { .. }
            | InteractionState::PendingEmptyCanvasDrag { .. }
            | InteractionState::PendingDuplicateDrag(_)
            | InteractionState::Marquee { .. }
            | InteractionState::Lasso { .. }
            | InteractionState::PendingTextCreate { .. } => true,
            InteractionState::DragGrow(_) => {
                self.hover = if let Some(p) = self.last_pointer_world {
                    self.compute_hover_at(p.x, p.y)
                } else {
                    HoverPlan::empty()
                };
                true
            }
            InteractionState::SelectionDrag(sd) => {
                if sd.moved || sd.cancel_selection.is_some() {
                    self.scene = self.history.current().clone();
                    self.scene_revision = self.scene_revision.wrapping_add(1);
                    self.render_cache = None;
                }
                if let Some(saved) = sd.cancel_selection {
                    self.selected_atom_ids = saved.atom_ids.into_iter().collect();
                    self.selected_text_ids = saved.text_ids.into_iter().collect();
                    self.selected_arrow_ids = saved.arrow_ids.into_iter().collect();
                    self.selected_rect_ids = saved.rect_ids.into_iter().collect();
                    self.custom_pivot = None;
                    self.selection_version = self.selection_version.wrapping_add(1);
                }
                true
            }
            InteractionState::TextDrag(td) => {
                if td.moved {
                    self.scene = self.history.current().clone();
                    self.scene_revision = self.scene_revision.wrapping_add(1);
                    self.render_cache = None;
                }
                true
            }
            InteractionState::Rotating(rot) => {
                self.scene = rot.before;
                self.scene_revision = self.scene_revision.wrapping_add(1);
                self.render_cache = None;
                true
            }
            InteractionState::ShapeHandleDrag(shd) => {
                if shd.moved {
                    match shd.target {
                        ShapeHandleTarget::RectCorner {
                            rect_id, initial, ..
                        } => {
                            if let Some(r) = self.scene.rects.iter_mut().find(|r| r.id == rect_id) {
                                *r = initial;
                            }
                        }
                        ShapeHandleTarget::ArrowEndpoint {
                            arrow_id, initial, ..
                        } => {
                            if let Some(a) = self.scene.arrows.iter_mut().find(|a| a.id == arrow_id)
                            {
                                *a = initial;
                            }
                        }
                    }
                    self.scene_revision = self.scene_revision.wrapping_add(1);
                    self.render_cache = None;
                }
                true
            }
        }
    }

    /// Replace the scene without adding an undo step (e.g. notebook page switch or remote sync).
    pub fn load_scene(&mut self, mut scene: SceneSnapshot, clear_history: bool, notify: bool) {
        reconcile_fragment_ownership(&mut scene);
        self.scene = scene.clone();
        if clear_history {
            self.history.reset(scene);
            self.hidden_molecules.clear();
        }
        self.selected_atom_ids.clear();
        self.selected_text_ids.clear();
        self.selected_arrow_ids.clear();
        self.selected_rect_ids.clear();
        self.sidebar_select_anchor = None;
        self.custom_pivot = None;
        self.bond_cycle_start.clear();
        self.selection_version = self.selection_version.wrapping_add(1);
        self.interaction = InteractionState::Idle;
        self.text_editor_open = false;
        self.active_editing_text_id = None;
        self.hovered_text_id = None;
        self.hovered_arrow_id = None;
        self.hovered_rect_id = None;
        self.hovered_shape_handle = None;
        self.hovered_mol_id = None;
        self.hover = HoverPlan::empty();
        self.after_scene_change(notify);
    }

    /// Undo the last atomic edit. Returns `true` if a step was undone.
    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.history.undo().cloned() {
            self.scene = prev;
            self.interaction = InteractionState::Idle;
            self.text_editor_open = false;
            self.active_editing_text_id = None;
            self.bond_cycle_start.clear();
            self.after_scene_change(true);
            self.hover = if let Some(p) = self.last_pointer_world {
                self.compute_hover_at(p.x, p.y)
            } else {
                HoverPlan::empty()
            };
            true
        } else {
            false
        }
    }

    /// Redo the last undone edit. Returns `true` if a step was redone.
    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.history.redo().cloned() {
            self.scene = next;
            self.interaction = InteractionState::Idle;
            self.text_editor_open = false;
            self.active_editing_text_id = None;
            self.bond_cycle_start.clear();
            self.after_scene_change(true);
            self.hover = if let Some(p) = self.last_pointer_world {
                self.compute_hover_at(p.x, p.y)
            } else {
                HoverPlan::empty()
            };
            true
        } else {
            false
        }
    }

    /// Parse a tool string (matching `DrawingToolName` + `"select"`, `"lasso"`, `"pan"`, `"arrow"`, `"text"`, `"template:<name>"`).
    pub fn set_tool(&mut self, tool: &str) -> Result<(), DrawerError> {
        let trimmed = tool.trim();
        let canonical_template = trimmed.strip_prefix("template:").and_then(|raw| {
            let name = raw.trim();
            RING_TEMPLATES
                .iter()
                .find(|t| t.name == name)
                .or_else(|| {
                    RING_TEMPLATES
                        .iter()
                        .find(|t| t.name.eq_ignore_ascii_case(name))
                })
                .map(|t| format!("template:{}", t.name))
        });
        let valid = matches!(
            trimmed,
            "single"
                | "double"
                | "mixed-double"
                | "triple"
                | "wedge"
                | "dash"
                | "ionic"
                | "ring-3"
                | "ring-4"
                | "ring-5"
                | "ring-6"
                | "ring-7"
                | "ring-8"
                | "phenyl"
                | "eraser"
                | "charge-plus"
                | "charge-minus"
                | "select"
                | "lasso"
                | "pan"
                | "arrow"
                | "text"
        ) || trimmed.strip_prefix("atom-").is_some_and(is_element_symbol)
            || canonical_template.is_some();

        if !valid {
            return Err(DrawerError::UnknownTool(format!(
                "Unsupported drawing tool \"{trimmed}\"."
            )));
        }

        if trimmed == "select" {
            self.selection_mode = SelectionMode::Box;
        } else if trimmed == "lasso" {
            self.selection_mode = SelectionMode::Lasso;
        }
        self.active_tool = canonical_template.unwrap_or_else(|| trimmed.to_owned());
        self.text_editor_open = false;
        self.hover = HoverPlan::empty();
        self.hovered_text_id = None;
        self.hovered_arrow_id = None;
        self.hovered_rect_id = None;
        self.hovered_shape_handle = None;
        self.hovered_mol_id = None;
        self.cancel_interaction();
        Ok(())
    }

    /// Convert active tool string to [`snapdraw_core::DrawingTool`] when applicable.
    #[must_use]
    pub fn core_drawing_tool(&self) -> Option<DrawingTool> {
        match self.active_tool.as_str() {
            "single" => Some(DrawingTool::SingleBond),
            "double" => Some(DrawingTool::DoubleBond),
            "triple" => Some(DrawingTool::TripleBond),
            "wedge" => Some(DrawingTool::WedgeBond),
            "dash" => Some(DrawingTool::DashBond),
            "mixed-double" => Some(DrawingTool::DoubleEitherBond),
            "ring-3" => Some(DrawingTool::Ring {
                sides: 3,
                aromatic: false,
            }),
            "ring-4" => Some(DrawingTool::Ring {
                sides: 4,
                aromatic: false,
            }),
            "ring-5" => Some(DrawingTool::Ring {
                sides: 5,
                aromatic: false,
            }),
            "ring-6" => Some(DrawingTool::Ring {
                sides: 6,
                aromatic: false,
            }),
            "ring-7" => Some(DrawingTool::Ring {
                sides: 7,
                aromatic: false,
            }),
            "ring-8" => Some(DrawingTool::Ring {
                sides: 8,
                aromatic: false,
            }),
            "phenyl" => Some(DrawingTool::Ring {
                sides: 6,
                aromatic: true,
            }),
            "eraser" => Some(DrawingTool::Eraser),
            "select" => Some(DrawingTool::Select),
            "lasso" => Some(DrawingTool::Lasso),
            "pan" => Some(DrawingTool::Pan),
            "arrow" => Some(DrawingTool::Arrow),
            "text" => Some(DrawingTool::Text),
            other => {
                if let Some(tpl) = other.strip_prefix("template:") {
                    Some(DrawingTool::Template(tpl.to_owned()))
                } else {
                    other
                        .strip_prefix("atom-")
                        .filter(|sym| is_element_symbol(sym))
                        .map(|sym| DrawingTool::Element(sym.to_owned()))
                }
            }
        }
    }

    fn is_bond_tool(&self) -> bool {
        matches!(
            self.active_tool.as_str(),
            "single" | "double" | "triple" | "wedge" | "dash" | "mixed-double"
        )
    }

    fn ring_spec(&self) -> Option<(u8, bool)> {
        match self.active_tool.as_str() {
            "ring-3" => Some((3, false)),
            "ring-4" => Some((4, false)),
            "ring-5" => Some((5, false)),
            "ring-6" => Some((6, false)),
            "ring-7" => Some((7, false)),
            "ring-8" => Some((8, false)),
            "phenyl" => Some((6, true)),
            _ => None,
        }
    }

    pub(crate) fn template_geometry(&self) -> Option<RingTemplateGeometry<'static>> {
        let name = self.active_tool.strip_prefix("template:")?;
        RING_TEMPLATES
            .iter()
            .find(|t| t.name == name)
            .map(|t| RingTemplateGeometry {
                name: t.name,
                atoms: t.atoms,
                bonds: t.bonds,
            })
    }

    pub fn zoom_in(&mut self) {
        let g = &self.policy.gesture;
        let next = (self.camera.scale * g.zoom_step_in).clamp(g.zoom_min, g.zoom_max);
        let adj = next / self.camera.scale.max(1e-6);
        self.camera
            .zoom_at(self.camera.width * 0.5, self.camera.height * 0.5, adj);
    }

    pub fn zoom_out(&mut self) {
        let g = &self.policy.gesture;
        let next = (self.camera.scale * g.zoom_step_out).clamp(g.zoom_min, g.zoom_max);
        let adj = next / self.camera.scale.max(1e-6);
        self.camera
            .zoom_at(self.camera.width * 0.5, self.camera.height * 0.5, adj);
    }

    /// Handle canvas wheel input:
    /// - `ctrl_or_meta == true`: zoom around screen point `(sx, sy)` clamped `[zoom_min, zoom_max]`
    /// - `ctrl_or_meta == false`: pan via `camera.pan_by(-dx, -dy)`
    pub fn handle_wheel(&mut self, sx: f64, sy: f64, dx: f64, dy: f64, ctrl_or_meta: bool) {
        if ctrl_or_meta {
            if dy.is_finite() && dy.abs() > 1e-9 {
                let g = &self.policy.gesture;
                let factor = if dy < 0.0 {
                    g.wheel_zoom_factor
                } else {
                    1.0 / g.wheel_zoom_factor
                };
                let next = (self.camera.scale * factor).clamp(g.zoom_min, g.zoom_max);
                let adj = next / self.camera.scale.max(1e-6);
                self.camera.zoom_at(sx, sy, adj);
            }
        } else {
            self.camera.pan_by(-dx, -dy);
        }
        let world = self.camera.screen_to_world(sx, sy);
        self.last_pointer_world = Some(world);
        if self.interaction.is_idle() {
            self.refresh_idle_hover_targets(world.x, world.y);
        }
    }

    pub fn zoom_reset(&mut self) {
        self.camera.reset();
    }

    #[must_use]
    pub fn zoom_percent(&self) -> i32 {
        (self.camera.scale * 100.0).round() as i32
    }

    /// Resolve CSS cursor name for the current interaction, tool, modifier, and hover state.
    #[must_use]
    pub fn canvas_cursor(&self) -> &'static str {
        match &self.interaction {
            InteractionState::Panning { .. }
            | InteractionState::SelectionDrag(_)
            | InteractionState::TextDrag(_) => return "grabbing",
            InteractionState::ShapeHandleDrag(shd) => {
                return match &shd.target {
                    ShapeHandleTarget::RectCorner { corner, .. } => match corner {
                        RectCorner::Nw | RectCorner::Se => "nwse-resize",
                        RectCorner::Ne | RectCorner::Sw => "nesw-resize",
                    },
                    ShapeHandleTarget::ArrowEndpoint { .. } => "grabbing",
                };
            }
            InteractionState::PendingDuplicateDrag(_) => return "copy",
            _ if !self.interaction.is_idle() => return "crosshair",
            _ => {}
        }
        if self.space_held || self.active_tool == "pan" {
            return "grab";
        }
        if self.active_tool == "eraser" {
            return "not-allowed";
        }
        match self.hovered_shape_handle {
            Some(HoveredShapeHandle::RectCorner(RectCorner::Nw | RectCorner::Se)) => {
                return "nwse-resize";
            }
            Some(HoveredShapeHandle::RectCorner(RectCorner::Ne | RectCorner::Sw)) => {
                return "nesw-resize";
            }
            Some(HoveredShapeHandle::ArrowEndpoint(_)) => return "grab",
            None => {}
        }
        let hovering_selected_atom = self
            .hover
            .target_atom_id
            .is_some_and(|aid| self.selected_atom_ids.contains(&aid));
        let hovering_selected_bond = self.hover.target_bond_id.is_some_and(|bid| {
            self.scene.bonds.iter().any(|b| {
                b.id == bid
                    && self.selected_atom_ids.contains(&b.a)
                    && self.selected_atom_ids.contains(&b.b)
            })
        });
        let hovering_selected_text = self
            .hovered_text_id
            .as_ref()
            .is_some_and(|id| self.selected_text_ids.contains(id));
        let hovering_selected_arrow = self
            .hovered_arrow_id
            .as_ref()
            .is_some_and(|id| self.selected_arrow_ids.contains(id));
        let hovering_selected_rect = self
            .hovered_rect_id
            .as_ref()
            .is_some_and(|id| self.selected_rect_ids.contains(id));
        if hovering_selected_atom
            || hovering_selected_bond
            || hovering_selected_text
            || hovering_selected_arrow
            || hovering_selected_rect
        {
            return if self.alt_held { "copy" } else { "grab" };
        }
        if self.hovered_text_id.is_some()
            || self.hovered_arrow_id.is_some()
            || self.hovered_rect_id.is_some()
        {
            return "grab";
        }
        if matches!(self.active_tool.as_str(), "select" | "lasso") {
            if self.hover.target_atom_id.is_some() || self.hover.target_bond_id.is_some() {
                return "pointer";
            }
            return "default";
        }
        if self.active_tool == "text" {
            return "text";
        }
        "crosshair"
    }

    /// Resolve the visible hovered atom under the pointer, including when `Shift` suppresses ghost hover.
    #[must_use]
    pub(super) fn hovered_atom_for_key(&self) -> Option<AtomId> {
        self.hover
            .target_atom_id
            .filter(|aid| {
                self.scene.atoms.iter().any(|a| {
                    a.id == *aid && !self.hidden_molecules.contains(a.molecule_id.as_str())
                })
            })
            .or_else(|| {
                self.last_pointer_world
                    .and_then(|p| self.hit_visible_atom_at(p.x, p.y, &[]).map(|a| a.id))
            })
    }

    /// Resolve the visible hovered bond under the pointer (when no atom is closer).
    #[must_use]
    pub(super) fn hovered_bond_for_key(&self) -> Option<BondId> {
        if self.hovered_atom_for_key().is_some() {
            return None;
        }
        self.hover
            .target_bond_id
            .filter(|bid| self.scene.bonds.iter().any(|b| b.id == *bid))
            .or_else(|| {
                self.last_pointer_world
                    .and_then(|p| self.hit_visible_bond_at(p.x, p.y, None, None).map(|b| b.id))
            })
    }

    /// Resolve molecule ID for an atom or bond currently hovered on canvas (for sidebar row highlight).
    #[must_use]
    pub fn hovered_canvas_mol_id(&self) -> Option<MoleculeId> {
        if !self.interaction.is_idle() {
            return None;
        }
        if let Some(aid) = self.hover.target_atom_id {
            return self
                .scene
                .atoms
                .iter()
                .find(|a| a.id == aid)
                .map(|a| a.molecule_id.clone());
        }
        if let Some(bid) = self.hover.target_bond_id {
            return self
                .scene
                .bonds
                .iter()
                .find(|b| b.id == bid)
                .and_then(|b| self.scene.atoms.iter().find(|a| a.id == b.a))
                .map(|a| a.molecule_id.clone());
        }
        None
    }

    pub(super) fn request_context_menu_for(
        &mut self,
        atom_id: Option<AtomId>,
        bond_id: Option<BondId>,
    ) -> bool {
        if !self.overlay_registry.is_enabled(OverlayId::ContextMenu) {
            return false;
        }
        let (wx, wy) = if let Some(aid) = atom_id {
            let Some(a) = self.scene.atoms.iter().find(|a| a.id == aid) else {
                return false;
            };
            (a.x, a.y)
        } else if let Some(bid) = bond_id {
            let Some(b) = self.scene.bonds.iter().find(|b| b.id == bid) else {
                return false;
            };
            let (Some(a1), Some(a2)) = (
                self.scene.atoms.iter().find(|a| a.id == b.a),
                self.scene.atoms.iter().find(|a| a.id == b.b),
            ) else {
                return false;
            };
            (0.5 * (a1.x + a2.x), 0.5 * (a1.y + a2.y))
        } else if let Some(p) = self.last_pointer_world {
            (p.x, p.y)
        } else {
            (220.0, 180.0)
        };
        let scr = self.camera.world_to_screen(wx, wy);
        self.overlay_registry.set_open(OverlayId::ContextMenu, true);
        self.pending_overlay = OverlayRequest::ContextMenu {
            atom_id,
            bond_id,
            wx,
            wy,
            client_x: scr.x,
            client_y: scr.y,
        };
        true
    }

    fn sidebar_ordered_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .fragment_summaries()
            .into_iter()
            .map(|f| f.id.0)
            .collect();
        for arr in &self.scene.arrows {
            ids.push(arr.id.clone());
        }
        for txt in &self.scene.texts {
            ids.push(txt.id.clone());
        }
        for rect in &self.scene.rects {
            ids.push(rect.id.clone());
        }
        ids
    }

    fn is_sidebar_item_selected(&self, id: &str) -> bool {
        if self
            .scene
            .atoms
            .iter()
            .any(|a| a.molecule_id.as_str() == id)
        {
            return self
                .scene
                .atoms
                .iter()
                .any(|a| a.molecule_id.as_str() == id && self.selected_atom_ids.contains(&a.id));
        }
        self.selected_arrow_ids.contains(id)
            || self.selected_text_ids.contains(id)
            || self.selected_rect_ids.contains(id)
    }

    /// Explicitly show or hide a molecule/arrow/text/rect by its sidebar row ID.
    /// Hiding immediately deselects the item, clears any stale canvas hover on it, and refreshes hover.
    pub fn set_item_visible(&mut self, id: &str, visible: bool) {
        let changed = if visible {
            self.hidden_molecules.remove(id)
        } else {
            self.hidden_molecules.insert(id.to_owned())
        };
        if !changed {
            return;
        }
        if !visible {
            if self.sidebar_select_anchor.as_deref() == Some(id) {
                self.sidebar_select_anchor = None;
            }
            self.prune_selection();
        }
        if let Some(p) = self.last_pointer_world {
            self.hover = self.compute_hover_at(p.x, p.y);
        } else if !visible {
            self.hover = HoverPlan::empty();
        }
    }

    /// Toggle visibility for a sidebar row ID, returning `true` when the item is now visible.
    pub fn toggle_item_visibility(&mut self, id: &str) -> bool {
        let next_visible = self.hidden_molecules.contains(id);
        self.set_item_visible(id, next_visible);
        next_visible
    }

    fn set_sidebar_item_selected(&mut self, id: &str, selected: bool) {
        let atom_ids: Vec<AtomId> = self
            .scene
            .atoms
            .iter()
            .filter(|a| a.molecule_id.as_str() == id)
            .map(|a| a.id)
            .collect();
        if !atom_ids.is_empty() {
            if selected {
                self.hidden_molecules.remove(id);
            }
            for aid in atom_ids {
                if selected {
                    self.selected_atom_ids.insert(aid);
                } else {
                    self.selected_atom_ids.remove(&aid);
                }
            }
            return;
        }
        if self.scene.arrows.iter().any(|a| a.id == id) {
            if selected {
                self.hidden_molecules.remove(id);
                self.selected_arrow_ids.insert(id.to_owned());
            } else {
                self.selected_arrow_ids.remove(id);
            }
            return;
        }
        if self.scene.texts.iter().any(|t| t.id == id) {
            if selected {
                self.hidden_molecules.remove(id);
                self.selected_text_ids.insert(id.to_owned());
            } else {
                self.selected_text_ids.remove(id);
            }
            return;
        }
        if self.scene.rects.iter().any(|r| r.id == id) {
            if selected {
                self.hidden_molecules.remove(id);
                self.selected_rect_ids.insert(id.to_owned());
            } else {
                self.selected_rect_ids.remove(id);
            }
        }
    }

    /// Select, toggle (`ctrl_or_meta`), or range-select (`shift`) a sidebar row matching `ProjectTableList`.
    pub fn select_sidebar_item(&mut self, id: &str, shift: bool, ctrl_or_meta: bool) {
        if ctrl_or_meta {
            if self.is_sidebar_item_selected(id) {
                self.set_sidebar_item_selected(id, false);
            } else {
                self.set_sidebar_item_selected(id, true);
                self.sidebar_select_anchor = Some(id.to_owned());
            }
            if !self.has_any_selection() {
                self.clear_selection();
            } else {
                self.custom_pivot = None;
                self.selection_version = self.selection_version.wrapping_add(1);
            }
            return;
        }
        if shift {
            let ordered = self.sidebar_ordered_ids();
            let anchor_pos = self
                .sidebar_select_anchor
                .as_deref()
                .and_then(|aid| ordered.iter().position(|x| x == aid))
                .or_else(|| {
                    ordered
                        .iter()
                        .position(|x| self.is_sidebar_item_selected(x))
                });
            let target_pos = ordered.iter().position(|x| x == id);
            if let (Some(a_idx), Some(t_idx)) = (anchor_pos, target_pos) {
                let (lo, hi) = (a_idx.min(t_idx), a_idx.max(t_idx));
                self.selected_atom_ids.clear();
                self.selected_text_ids.clear();
                self.selected_arrow_ids.clear();
                self.selected_rect_ids.clear();
                self.custom_pivot = None;
                for row_id in &ordered[lo..=hi] {
                    self.set_sidebar_item_selected(row_id, true);
                }
                self.selection_version = self.selection_version.wrapping_add(1);
                return;
            }
        }
        self.clear_selection();
        self.set_sidebar_item_selected(id, true);
        if self.has_any_selection() {
            self.sidebar_select_anchor = Some(id.to_owned());
            self.selection_version = self.selection_version.wrapping_add(1);
        }
    }

    pub fn set_show_stereo_labels(&mut self, show: bool) {
        self.show_stereo_labels = show;
    }

    pub fn set_show_role_badges(&mut self, show: bool) {
        self.show_role_badges = show;
    }

    pub fn set_help_open(&mut self, open: bool) {
        self.help_open = open;
        if open {
            self.settings_open = false;
            self.text_panel_open = false;
        }
    }

    pub fn set_settings_open(&mut self, open: bool) {
        self.settings_open = open;
        if open {
            self.help_open = false;
            self.text_panel_open = false;
        }
    }

    pub fn set_text_panel_open(&mut self, open: bool) {
        self.text_panel_open = open;
        if open {
            self.help_open = false;
            self.settings_open = false;
        }
    }

    pub fn set_help_query(&mut self, query: &str) {
        self.help_query = query.to_owned();
    }

    #[must_use]
    pub fn effective_bond_length(&self) -> f64 {
        self.style.bond_length_px
    }

    pub fn update_style(&mut self, patch: &Value) {
        self.style.patch_from_json(patch);
        if let Some(show_stereo) = patch.get("showStereoLabels").and_then(Value::as_bool) {
            self.show_stereo_labels = show_stereo;
        }
        if let Some(show_roles) = patch.get("showRoleBadges").and_then(Value::as_bool) {
            self.show_role_badges = show_roles;
        }
        self.style_revision = self.style_revision.wrapping_add(1);
        self.render_cache = None;
        self.emit_event(
            "settings.updated",
            BTreeMap::from([("style".to_owned(), json!(self.style))]),
        );
    }

    pub fn reset_style(&mut self) {
        self.style = EditorStyleSettings::default();
        self.show_stereo_labels = true;
        self.style_revision = self.style_revision.wrapping_add(1);
        self.render_cache = None;
        self.emit_event(
            "settings.reset",
            BTreeMap::from([("style".to_owned(), json!(self.style))]),
        );
    }

    #[must_use]
    pub fn hover_summary(&self) -> HoverSummary {
        let kind = match self.hover.kind {
            HoverKind::None => "none",
            HoverKind::Bond => "bond",
            HoverKind::Ring => "ring",
            HoverKind::Atom => "atom",
            HoverKind::Eraser => "eraser",
            HoverKind::Arrow => "arrow",
            HoverKind::Text => "text",
        };
        let mode = match self.hover.mode {
            HoverMode::None => "none",
            HoverMode::Blank => "blank",
            HoverMode::Spiro => "spiro",
            HoverMode::Fused => "fused",
            HoverMode::Extend => "extend",
            HoverMode::Bridge => "bridge",
            HoverMode::Cycle => "cycle",
            HoverMode::EraseAtom => "eraseAtom",
            HoverMode::EraseBond => "eraseBond",
            HoverMode::SetElement => "setElement",
            HoverMode::PlaceArrow => "placeArrow",
            HoverMode::PlaceText => "placeText",
        };
        let cycle_preview =
            self.hover
                .cycle_preview
                .map(|(order, stereo, orient)| CyclePreviewSummary {
                    order: order.as_u8(),
                    stereo: match stereo {
                        BondStereo::None => 0,
                        BondStereo::Wedge => 1,
                        BondStereo::Dash => 2,
                        BondStereo::Racemic | BondStereo::DoubleEither => 3,
                    },
                    double_orient: orient.map(DoubleOrient::as_u8),
                    shape: bond_parts_to_v3_shape(order, stereo),
                });
        let preview_label =
            if self.hover.mode == HoverMode::Blank && self.hover.kind == HoverKind::Atom {
                self.hover
                    .set_element
                    .as_deref()
                    .map(|el| standalone_element_preview(el).0)
            } else {
                None
            };
        let ring_aromatic = (self.hover.kind == HoverKind::Ring
            && self
                .hover
                .new_bonds
                .iter()
                .any(|b| b.order == BondOrder::Double))
        .then_some(true);
        HoverSummary {
            kind,
            mode,
            target_atom_id: self.hover.target_atom_id.map(|id| id.0),
            target_bond_id: self.hover.target_bond_id.map(|id| id.0),
            segment_count: self.hover.segments.len(),
            cycle_preview,
            preview_label,
            ring_aromatic,
        }
    }

    /// Return structured fragment summaries (for ReagentTable / Stoichiometry / AgentSnapshot).
    #[must_use]
    pub fn fragment_summaries(&self) -> Vec<StoichiometricFragmentSummary> {
        let by_id: HashMap<AtomId, &AtomNode> =
            self.scene.atoms.iter().map(|a| (a.id, a)).collect();
        let mut out = Vec::new();
        for comp in connected_components(&self.scene) {
            let Some(first) = comp.first().and_then(|id| by_id.get(id)) else {
                continue;
            };
            let mol_id = first.molecule_id.clone();
            let props = compute_component_properties(&self.scene, &comp);
            let comp_set: HashSet<AtomId> = comp.iter().copied().collect();
            let bond_ids: Vec<BondId> = self
                .scene
                .bonds
                .iter()
                .filter(|b| comp_set.contains(&b.a) && comp_set.contains(&b.b))
                .map(|b| b.id)
                .collect();

            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for aid in &comp {
                if let Some(a) = by_id.get(aid) {
                    min_x = min_x.min(a.x);
                    min_y = min_y.min(a.y);
                    max_x = max_x.max(a.x);
                    max_y = max_y.max(a.y);
                }
            }
            let cached = self.molecule_names.get(&mol_id.0);
            let name = cached
                .map(|c| c.name.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(&props.formula)
                .to_owned();
            let smiles = cached.map(|c| c.smiles.clone()).unwrap_or_default();
            let safety = self.molecule_safety_for(
                &mol_id.0,
                Some(&smiles),
                Some(&props.formula),
                Some(&name),
            );

            out.push(StoichiometricFragmentSummary {
                id: mol_id,
                name,
                formula: props.formula,
                molecular_weight: (props.molecular_weight > 0.0)
                    .then_some((props.molecular_weight * 1000.0).round() / 1000.0),
                exact_mass: (props.exact_mass > 0.0)
                    .then_some((props.exact_mass * 1000.0).round() / 1000.0),
                smiles,
                atom_ids: comp,
                bond_ids,
                bounds: AgentBounds {
                    x: min_x,
                    y: min_y,
                    width: max_x - min_x,
                    height: max_y - min_y,
                },
                ghs_labels: safety.ghs_labels,
                h_codes: safety.h_codes,
                ghs_signal_word: safety.signal_word,
            });
        }
        out
    }

    pub fn close_all_overlays(&mut self) {
        self.overlay_registry
            .set_open(OverlayId::ContextMenu, false);
        self.overlay_registry
            .set_open(OverlayId::ElementPicker, false);
        self.overlay_registry
            .set_open(OverlayId::RingTemplatePicker, false);
        self.help_open = false;
        self.settings_open = false;
        self.text_panel_open = false;
        self.text_editor_open = false;
        self.active_editing_text_id = None;
        if matches!(self.interaction, InteractionState::PendingTextCreate { .. }) {
            self.interaction = InteractionState::Idle;
        }
        self.pending_overlay = OverlayRequest::CloseAll;
    }
}
