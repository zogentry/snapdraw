#![deny(clippy::all)]
#![forbid(unsafe_code)]

//! Pure-Rust chemical structure drawer (`SnapChemDrawer`) combining
//! `snapchem-core` domain state with `snapchem-web-ui` Canvas2D & DOM overlays.
//!
//! Compiles on both `wasm32-unknown-unknown` (full Canvas2D + all 7 DOM overlays)
//! and native host targets (complete headless state machine, clash-aware render
//! cache, SVG/MOL/SMILES/V3 export, and `AgentBridge` command execution).

#[cfg(target_arch = "wasm32")]
pub mod dom_shell;
pub mod drawer;
pub mod export;
pub mod help_tour;
pub mod render_cache;
pub mod session;

pub use drawer::SnapChemDrawer;
pub use export::{
    component_to_mol_block, count_scene_scope, export_scene_cdxml, export_scene_cdxml_scoped,
    export_scene_mol_v2000, export_scene_mol_v2000_scoped, export_scene_png_svg,
    export_scene_png_svg_with_shapes, export_scene_png_svg_with_shapes_and_stereo,
    export_scene_sdf, export_scene_sdf_scoped, export_scene_smiles, export_scene_smiles_scoped,
    export_scene_svg, export_scene_svg_scoped, export_scene_svg_with_shapes,
    export_scene_svg_with_shapes_and_stereo, export_scene_svg_with_stereo, format_copy_toast,
    register_drawer_codecs, resolve_svg_export_scope, CdxmlCodec, ExportScope, MolV2000Codec,
    SdfCodec, SmilesCodec, SvgCodec, PNG_EXPORT_STROKE_HEX,
};
pub use help_tour::{
    all_help_categories, search_help_categories, tour_steps, HelpCategory, HelpItem, TourState,
    TourStep, TourStepDef,
};
pub use render_cache::{
    base_atom_label_text, bond_parts_to_v3_shape, bond_to_v3_shape, build_render_cache,
    build_render_cache_with_style, build_render_cache_with_style_and_styled_text,
    build_render_cache_with_styled_text, build_render_cache_with_text, estimate_anchored_label_box,
    estimate_text_box_size, estimate_text_box_size_styled, standalone_element_preview,
    ArrowHeadSize, EditorStyleSettings, PlacedAtomLabel, PlacedStereoLabel, PlacedTextBox,
    RenderCache, ATOM_FONT_FAMILY, ATOM_FONT_SIZE, BOND_LENGTH,
};
pub use session::{
    BondStyleName, CameraState, CyclePreviewSummary, DrawerError, DrawerOptions, DrawerSession,
    HoverSummary, InteractionState, OverlayRequest, PointerKind, SelectionMode, ShapeFieldValue,
    ShapeStylePatch, ShapeTuningState, StoichiometricFragmentSummary, TextStylePatch,
    TextTuningState,
};
