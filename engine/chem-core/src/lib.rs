#![deny(clippy::all)]
#![forbid(unsafe_code)]

//! Pure-Rust chemical domain kernel, geometry & interaction planners, SnapDraw v3
//! (`"3.0.0"`) JSON codec, ELN stoichiometry/protocol state, and composable UI registries.
//!
//! Zero `web-sys`, zero `wasm-bindgen`, zero unsafe code — compiles identically on native
//! targets (`cargo test`) and `wasm32-unknown-unknown`.

pub mod abbreviations;
pub mod codec;
pub mod elements;
pub mod experiment;
pub mod ghs;
pub mod import;
pub mod ionic;
pub mod layout;
pub mod model;
pub mod policy;
pub mod registries;
pub mod scene;
pub mod stereo;

pub use abbreviations::{
    abbreviation_by_symbol, all_abbreviations, canonicalize_label_case,
    condensed_attachment_max_valence, derive_element_from_label,
    expand_abbreviated_labels_for_export, expand_component_for_export, expand_label_composition,
    filter_label_suggestions, filter_label_suggestions_with_policy, get_all_label_suggestions,
    normalize_atom_label_meta, Abbreviation, CondensedExpansion, LabelSuggestion, SuggestionKind,
    ABBREVIATIONS, CANONICAL_LABEL_CASING,
};
pub use codec::{
    ChemicalCodec, ChemicalFormat, CodecCapabilities, CodecDescriptor, CodecRegistry,
    EncodeOptions, SnapDrawV3Codec,
};
pub use elements::{
    all_elements, cpk_color, effective_max_valence, element_by_atomic_number, element_by_symbol,
    implicit_hydrogens, is_element_symbol, is_h_first_standalone_element, nuclide_mass,
    should_use_cpk, ChemicalElement, ELECTRON_MASS, ELEMENTS,
};
pub use experiment::{
    classify_arrow_proximity, compute_line_diff, format_reagent_chip_text,
    infer_reaction_arrow_roles, insert_into_protocol_section, is_inorganic_formula,
    suggest_protocol_completions, DiffLineKind, ExperimentMoleculeSync, ExperimentRole,
    ExperimentState, GramsPerMl, GramsPerMol, Milligrams, Milliliters, Millimoles, Molar,
    ProtocolCompletion, ProtocolDiffLine, ProtocolDiffSummary, ProtocolDocument, QuantityBasis,
    QuantityInputs, ReactionConditions, ReagentRow, PROTOCOL_SECTION_ORDER,
};
pub use ghs::{
    derive_ghs_from_metadata, derive_ghs_pictograms, derive_signal_word, ghs_label, ghs_tooltip,
    h_statement, GhsSafetyData,
};
pub use model::{
    scene_to_v3_json, v3_json_to_scene, ArrowKind, ArrowNode, AtomId, AtomNode, BondEdge, BondId,
    BondOrder, BondStereo, CoreError, DoubleOrient, MoleculeId, Point, SceneSnapshot, TextNode,
    VisualRectNode, MAX_CANVAS_ID, V3_FORMAT_VERSION,
};
pub use policy::{
    ChainDragPolicy, DynamicRingPolicy, EditorPolicy, GesturePolicy, HitTestPolicy,
    LabelRankingPolicy,
};
pub use registries::{
    dark_theme, light_theme, mocha_theme, nord_theme, normalize_key_chord, AgentAtomInfo,
    AgentBondInfo, AgentBounds, AgentEvent, AgentManifest, AgentMoleculeInfo, AgentPageInfo,
    AgentSnapshot, AgentTemplateSummary, AgentTextInfo, AgentThemeInfo, AgentThemeSummary,
    AgentViewportInfo, AppMode, CanvasPalette, ColorScheme, CommandCategory, CommandDescriptor,
    CommandExecutionResult, CommandParamSchema, KeyBinding, KeyEventInput, KeymapRegistry,
    OverlayId, OverlayRegistry, OverlayState, PanelRegistry, PanelSlot, PanelState, ParamType,
    ThemeDefinition, ThemeRegistry,
};
pub use scene::{
    apply_hover_plan, apply_hover_plan_with_cycle, auto_double_bond_orient, box_select,
    compute_component_properties, compute_molecular_properties, compute_molecule_properties,
    compute_next_bond_cycle, compute_scene_component_properties, connected_components,
    delete_atoms, delete_bond, delete_molecule, dist_to_segment, duplicate_atoms, flip_atoms,
    fused_polygon_points, hit_arrow, hit_arrow_endpoint_within, hit_arrow_within, hit_atom,
    hit_atom_within, hit_bond, hit_bond_within, hit_rect_border, hit_rect_border_within,
    hit_rect_corner_within, lasso_select, nudge_atoms, optimal_extension_angle,
    pick_surviving_fragment, place_ring_blank, place_ring_fused, place_ring_spiro,
    plan_bridge_edge_to_edge, plan_bridge_vertex_to_edge, plan_bridge_vertex_to_vertex,
    plan_drag_grow_bond, plan_drag_grow_bond_stateful, plan_drag_grow_bond_with_options,
    plan_drag_grow_bond_with_policy, plan_drag_grow_ring, plan_drag_grow_ring_with_policy,
    plan_drag_grow_ring_with_snap, plan_hover, plan_hover_with_cycle_state, plan_hover_with_policy,
    plan_template_drag_grow, plan_template_drag_grow_with_policy, plan_template_hover,
    plan_template_hover_with_policy, reconcile_fragment_ownership, regular_polygon_blank,
    resolve_transform_plan, rotate_atoms, segments_properly_intersect, shortest_cycle_centroid,
    spiro_polygon_points, validate_scene_valences, ArrowEndpoint, ChainDragSticky, DrawingTool,
    FlipAxis, HoverKind, HoverMode, HoverPlan, MolecularProperties, PlannedBond, PlannedEndpoint,
    RectCorner, RingTemplateGeometry, TransformPlan, UndoHistory, DEFAULT_BOND_LENGTH,
    HIT_ARROW_DISTANCE, HIT_ATOM_RADIUS, HIT_BOND_DISTANCE, HIT_HANDLE_DISTANCE,
    HIT_RECT_BORDER_DISTANCE, PROXIMITY_MERGE_FACTOR,
};

pub use import::{parse_cdxml, parse_formula_mw, parse_mol, parse_sdf, parse_smiles};
pub use ionic::{
    counterion_key, counterion_spec, extract_smiles_elements, has_inorganic_elements,
    is_ionic_compound, net_charge_from_smiles, next_counterion, parent_charge_for_counterion,
    preferred_charge_mode, should_render_as_inorganic_text, ChargeMode, CounterionSpec,
    CATION_START_INDEX, COUNTERION_CYCLE, ORGANIC_ELEMENTS,
};
pub use layout::{clean_scene_2d, layout_2d_graph, normalize_scene_scale, CANONICAL_BOND_LENGTH};
pub use stereo::{perceive_stereochemistry, DoubleBondStereo, StereoAnnotation, TetrahedralStereo};
