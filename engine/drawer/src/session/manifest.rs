use super::DrawerSession;
use serde_json::{json, Value};
use snapdraw_core::model::{BondStereo, DoubleOrient};
use snapdraw_core::registries::{
    AgentAtomInfo, AgentBondInfo, AgentManifest, AgentMoleculeInfo, AgentPageInfo, AgentSnapshot,
    AgentTemplateSummary, AgentTextInfo, AgentThemeInfo, AgentThemeSummary, AgentViewportInfo,
    CommandCategory, CommandDescriptor, CommandParamSchema,
};
use snapdraw_core::ParamType;
use snapdraw_web_ui::ring_templates::RING_TEMPLATES;
use std::collections::BTreeMap;

fn param(
    param_type: ParamType,
    description: &str,
    required: bool,
    allowed_values: Option<Vec<Value>>,
) -> CommandParamSchema {
    CommandParamSchema {
        param_type,
        description: description.to_owned(),
        required: required.then_some(true),
        allowed_values,
    }
}

fn cmd(
    id: &str,
    title: &str,
    description: &str,
    category: CommandCategory,
    shortcut: Option<&str>,
    params: Option<BTreeMap<String, CommandParamSchema>>,
) -> CommandDescriptor {
    CommandDescriptor {
        id: id.to_owned(),
        title: title.to_owned(),
        description: description.to_owned(),
        category,
        shortcut: shortcut.map(str::to_owned),
        params,
        enabled: true,
    }
}

fn core_draw_commands() -> Vec<CommandDescriptor> {
    vec![
        cmd(
            "history.undo",
            "Undo",
            "Undo the last atomic drawing or stoichiometry edit.",
            CommandCategory::History,
            Some("Mod+z"),
            None,
        ),
        cmd(
            "history.redo",
            "Redo",
            "Redo the last undone edit.",
            CommandCategory::History,
            Some("Mod+Shift+z"),
            None,
        ),
        cmd(
            "canvas.clear",
            "Clear Canvas",
            "Clear all atoms, bonds, arrows, and text on the current page (undoable).",
            CommandCategory::Edit,
            None,
            None,
        ),
        cmd(
            "tool.select",
            "Select Tool",
            "Activate a drawing, ring, bond, element, selection, text, or eraser tool.",
            CommandCategory::Tool,
            None,
            Some(BTreeMap::from([(
                "tool".to_owned(),
                param(
                    ParamType::String,
                    "Tool name (single, double, triple, wedge, hash, phenyl, ring-3..ring-8, atom-O, select, lasso, text, eraser, etc.)",
                    true,
                    None,
                ),
            )])),
        ),
        cmd(
            "draw.ring",
            "Place Ring",
            "Place a regular or aromatic ring on blank canvas, spiro on an atom, or fused along a bond (1 undo step).",
            CommandCategory::Draw,
            None,
            Some(BTreeMap::from([
                ("sides".to_owned(), param(ParamType::Number, "Number of ring vertices (3..8)", true, None)),
                ("aromatic".to_owned(), param(ParamType::Boolean, "Alternating double bonds (benzene/phenyl)", false, None)),
                ("x".to_owned(), param(ParamType::Number, "World X coordinate", false, None)),
                ("y".to_owned(), param(ParamType::Number, "World Y coordinate", false, None)),
                ("anchorAtomId".to_owned(), param(ParamType::Number, "Existing atom ID for spiro attachment", false, None)),
                ("anchorBondId".to_owned(), param(ParamType::Number, "Existing bond ID for fused attachment", false, None)),
            ])),
        ),
        cmd(
            "draw.chain",
            "Draw Bond or Alkyl Chain",
            "Draw a single bond or 120° zig-zag carbon chain from an existing atom or blank coordinates (1 undo step).",
            CommandCategory::Draw,
            None,
            Some(BTreeMap::from([
                ("fromAtomId".to_owned(), param(ParamType::Number, "Optional existing atom ID to extend from", false, None)),
                ("x".to_owned(), param(ParamType::Number, "Starting world X", false, None)),
                ("y".to_owned(), param(ParamType::Number, "Starting world Y", false, None)),
                ("length".to_owned(), param(ParamType::Number, "Number of bonds (1..24)", false, None)),
                ("angleDeg".to_owned(), param(ParamType::Number, "Axis angle in degrees", false, None)),
                ("order".to_owned(), param(ParamType::Number, "Bond order (1, 2, or 3)", false, Some(vec![json!(1), json!(2), json!(3)]))),
            ])),
        ),
        cmd(
            "draw.template",
            "Place Ring Template",
            "Place one of the 61 pure-Rust ring/cage/macrocycle/heterocycle templates on the canvas.",
            CommandCategory::Draw,
            None,
            Some(BTreeMap::from([
                ("name".to_owned(), param(ParamType::String, "Template name (e.g. Adamantane, Indole, 18-Crown-6)", true, None)),
                ("x".to_owned(), param(ParamType::Number, "Optional center world X", false, None)),
                ("y".to_owned(), param(ParamType::Number, "Optional center world Y", false, None)),
            ])),
        ),
        cmd(
            "draw.text",
            "Add or Update Text Annotation",
            "Create, update, or delete a free-text annotation on the canvas (1 undo step).",
            CommandCategory::Draw,
            Some("t"),
            Some(BTreeMap::from([
                ("id".to_owned(), param(ParamType::String, "Optional existing text annotation ID to edit or delete", false, None)),
                ("content".to_owned(), param(ParamType::String, "Annotation text content", false, None)),
                ("x".to_owned(), param(ParamType::Number, "World X coordinate", false, None)),
                ("y".to_owned(), param(ParamType::Number, "World Y coordinate", false, None)),
                ("fontSize".to_owned(), param(ParamType::Number, "Optional font size in px", false, None)),
                ("fontFamily".to_owned(), param(ParamType::String, "Optional font family", false, None)),
                ("fill".to_owned(), param(ParamType::String, "Optional CSS fill color", false, None)),
                ("bold".to_owned(), param(ParamType::Boolean, "Bold text style", false, None)),
                ("italic".to_owned(), param(ParamType::Boolean, "Italic text style", false, None)),
                ("underline".to_owned(), param(ParamType::Boolean, "Underline text style", false, None)),
                ("delete".to_owned(), param(ParamType::Boolean, "Delete the annotation matching id", false, None)),
            ])),
        ),
    ]
}

fn edit_and_transform_commands() -> Vec<CommandDescriptor> {
    vec![
        cmd(
            "text.update",
            "Update Text Annotation",
            "Edit content, position, or styling of an existing text annotation (1 undo step).",
            CommandCategory::Edit,
            None,
            Some(BTreeMap::from([
                ("id".to_owned(), param(ParamType::String, "Text annotation ID", true, None)),
                ("content".to_owned(), param(ParamType::String, "Updated text content", false, None)),
                ("x".to_owned(), param(ParamType::Number, "Updated world X", false, None)),
                ("y".to_owned(), param(ParamType::Number, "Updated world Y", false, None)),
                ("fontSize".to_owned(), param(ParamType::Number, "Updated font size in px", false, None)),
                ("fill".to_owned(), param(ParamType::String, "Updated CSS fill color", false, None)),
                ("bold".to_owned(), param(ParamType::Boolean, "Bold text style", false, None)),
                ("italic".to_owned(), param(ParamType::Boolean, "Italic text style", false, None)),
                ("underline".to_owned(), param(ParamType::Boolean, "Underline text style", false, None)),
            ])),
        ),
        cmd(
            "text.delete",
            "Delete Text Annotation",
            "Delete a free-text annotation by ID (1 undo step).",
            CommandCategory::Edit,
            None,
            Some(BTreeMap::from([(
                "id".to_owned(),
                param(ParamType::String, "Text annotation ID", true, None),
            )])),
        ),
        cmd(
            "molecule.setSafety",
            "Set Molecule GHS Safety Metadata",
            "Attach H-codes / GHS pictograms / signal word metadata to a molecule ID (1 undo step).",
            CommandCategory::Edit,
            None,
            Some(BTreeMap::from([
                ("moleculeId".to_owned(), param(ParamType::String, "Target molecule ID", true, None)),
                ("hCodes".to_owned(), param(ParamType::Array, "Hazard statement codes (e.g. [\"H225\", \"H319\"])", false, None)),
                ("ghsLabels".to_owned(), param(ParamType::Array, "Optional explicit GHS01..GHS09 codes", false, None)),
                ("signalWord".to_owned(), param(ParamType::String, "Optional signal word (Danger or Warning)", false, None)),
            ])),
        ),
        cmd(
            "atom.setElement",
            "Set Atom Element / Charge",
            "Change an atom element symbol and optional formal charge.",
            CommandCategory::Edit,
            None,
            Some(BTreeMap::from([
                ("atomId".to_owned(), param(ParamType::Number, "Target atom ID", true, None)),
                ("element".to_owned(), param(ParamType::String, "Element symbol", true, None)),
                ("charge".to_owned(), param(ParamType::Number, "Optional formal charge (-4..+4)", false, None)),
            ])),
        ),
        cmd(
            "atom.setLabel",
            "Set Atom Label / Abbreviation",
            "Set an atom element or functional group abbreviation label (e.g. OMe, Boc, Ph, N).",
            CommandCategory::Edit,
            None,
            Some(BTreeMap::from([
                ("atomId".to_owned(), param(ParamType::Number, "Target atom ID", true, None)),
                ("label".to_owned(), param(ParamType::String, "Element symbol or abbreviation label", true, None)),
            ])),
        ),
        cmd(
            "atom.incrementCharge",
            "Increment Atom Charge",
            "Adjust an atom formal charge by delta (+1 or -1).",
            CommandCategory::Edit,
            None,
            Some(BTreeMap::from([
                ("atomId".to_owned(), param(ParamType::Number, "Target atom ID", true, None)),
                ("delta".to_owned(), param(ParamType::Number, "Charge delta", true, None)),
            ])),
        ),
        cmd(
            "bond.setStyle",
            "Set Bond Order / Stereo Style",
            "Set bond order and stereochemistry.",
            CommandCategory::Edit,
            None,
            Some(BTreeMap::from([
                ("bondId".to_owned(), param(ParamType::Number, "Target bond ID", true, None)),
                ("style".to_owned(), param(ParamType::String, "Bond style", true, Some(vec![
                    json!("single"), json!("wedge"), json!("dash"), json!("racemic"),
                    json!("double"), json!("double-left"), json!("double-right"),
                    json!("double-either"), json!("triple"),
                ]))),
            ])),
        ),
        cmd(
            "selection.set",
            "Set Selection",
            "Select specific atomIds, all atoms, or clear selection.",
            CommandCategory::Selection,
            None,
            Some(BTreeMap::from([
                ("atomIds".to_owned(), param(ParamType::Array, "Atom IDs to select", false, None)),
                ("all".to_owned(), param(ParamType::Boolean, "Select all atoms", false, None)),
                ("clear".to_owned(), param(ParamType::Boolean, "Clear current selection", false, None)),
            ])),
        ),
        cmd(
            "transform.rotate",
            "Rotate Selection",
            "Rotate currently selected atoms around their centroid by degrees.",
            CommandCategory::Transform,
            Some(". / ,"),
            Some(BTreeMap::from([(
                "degrees".to_owned(),
                param(ParamType::Number, "Rotation angle in degrees (positive = CW)", true, None),
            )])),
        ),
        cmd(
            "transform.flip",
            "Flip Selection",
            "Flip currently selected atoms horizontally or vertically.",
            CommandCategory::Transform,
            Some("h / v"),
            Some(BTreeMap::from([(
                "axis".to_owned(),
                param(ParamType::String, "horizontal or vertical", true, Some(vec![json!("horizontal"), json!("vertical")])),
            )])),
        ),
        cmd(
            "transform.nudge",
            "Nudge Selection",
            "Translate currently selected atoms by (dx, dy) world units.",
            CommandCategory::Transform,
            None,
            Some(BTreeMap::from([
                ("dx".to_owned(), param(ParamType::Number, "Delta X", true, None)),
                ("dy".to_owned(), param(ParamType::Number, "Delta Y", true, None)),
            ])),
        ),
        cmd(
            "transform.duplicate",
            "Duplicate Selection",
            "Duplicate selected atoms and bonds as a new molecule.",
            CommandCategory::Transform,
            Some("Mod+d"),
            None,
        ),
    ]
}

fn theme_panel_io_commands() -> Vec<CommandDescriptor> {
    vec![
        cmd(
            "theme.set",
            "Set Color Theme",
            "Switch the active dashboard & canvas theme (light, dark, mocha, nord, auto, or custom registered theme).",
            CommandCategory::Theme,
            None,
            Some(BTreeMap::from([(
                "id".to_owned(),
                param(ParamType::String, "Registered theme ID or \"auto\"", true, None),
            )])),
        ),
        cmd(
            "panel.set",
            "Set Panel Open/Enabled",
            "Show, hide, or enable/disable a composable dashboard panel.",
            CommandCategory::Panel,
            None,
            Some(BTreeMap::from([
                ("id".to_owned(), param(ParamType::String, "Panel ID", true, None)),
                ("open".to_owned(), param(ParamType::Boolean, "Open state", false, None)),
                ("enabled".to_owned(), param(ParamType::Boolean, "Enabled state", false, None)),
            ])),
        ),
        cmd(
            "io.exportV3",
            "Export SnapDraw v3 JSON",
            "Serialize the active canvas scene to SnapDraw v3.0.0 JSON.",
            CommandCategory::Io,
            None,
            None,
        ),
        cmd(
            "io.importV3",
            "Import SnapDraw v3 JSON",
            "Replace the active canvas scene from SnapDraw v3.0.0 JSON (undoable).",
            CommandCategory::Io,
            None,
            Some(BTreeMap::from([(
                "json".to_owned(),
                param(ParamType::String, "SnapDraw v3 JSON string", true, None),
            )])),
        ),
        cmd(
            "io.exportCdxml",
            "Export CDXML",
            "Serialize the active canvas scene (or single moleculeId) to ChemDraw CDXML.",
            CommandCategory::Io,
            None,
            Some(BTreeMap::from([(
                "moleculeId".to_owned(),
                param(ParamType::String, "Optional single molecule ID to export", false, None),
            )])),
        ),
        cmd(
            "io.exportSdf",
            "Export Multi-Molecule SDF",
            "Serialize all molecules (or single moleculeId) as a $$$$-delimited MDL V2000 SDF with SNAPCHEM_OFFSET_X/Y fields.",
            CommandCategory::Io,
            None,
            Some(BTreeMap::from([(
                "moleculeId".to_owned(),
                param(ParamType::String, "Optional single molecule ID to export", false, None),
            )])),
        ),
        cmd(
            "overlay.openElementPicker",
            "Open Periodic Table Overlay",
            "Open the Rust ElementPicker periodic table dialog.",
            CommandCategory::Overlay,
            None,
            None,
        ),
        cmd(
            "overlay.openRingTemplates",
            "Open Ring Templates Overlay",
            "Open the Rust RingTemplatePickerDialog with optional placement coordinates.",
            CommandCategory::Overlay,
            None,
            Some(BTreeMap::from([
                ("x".to_owned(), param(ParamType::Number, "Optional target world X", false, None)),
                ("y".to_owned(), param(ParamType::Number, "Optional target world Y", false, None)),
            ])),
        ),
        cmd(
            "overlay.openContextMenu",
            "Open Context Menu Overlay",
            "Open the Rust DrawingContextMenu for an atom, bond, or canvas coordinates.",
            CommandCategory::Overlay,
            None,
            Some(BTreeMap::from([
                ("atomId".to_owned(), param(ParamType::Number, "Target atom ID", false, None)),
                ("bondId".to_owned(), param(ParamType::Number, "Target bond ID", false, None)),
                ("x".to_owned(), param(ParamType::Number, "Optional canvas world X", false, None)),
                ("y".to_owned(), param(ParamType::Number, "Optional canvas world Y", false, None)),
            ])),
        ),
        cmd(
            "overlay.closeAll",
            "Close Floating Overlays",
            "Close any open context menu, element picker, or ring template dialog.",
            CommandCategory::Overlay,
            None,
            None,
        ),
        cmd(
            "edit.copy",
            "Copy Selection",
            "Copy selected atoms, bonds, and text annotations to the drawer clipboard.",
            CommandCategory::Edit,
            Some("Mod+c"),
            None,
        ),
        cmd(
            "edit.cut",
            "Cut Selection",
            "Copy selected items to clipboard and remove them as one undoable edit.",
            CommandCategory::Edit,
            Some("Mod+x"),
            None,
        ),
        cmd(
            "edit.paste",
            "Paste Clipboard",
            "Paste previously copied structures/annotations offset from original position.",
            CommandCategory::Edit,
            Some("Mod+v"),
            None,
        ),
        cmd(
            "transform.cleanup",
            "Clean 2D Coordinates",
            "Normalize bond lengths to canonical 27 px and relayout selected (or all) molecules.",
            CommandCategory::Transform,
            None,
            None,
        ),
        cmd(
            "io.importAuto",
            "Auto-Detect & Import Chemical Structure",
            "Detect SMILES, CXSMILES, MOL V2000/V3000, SDF, CDXML, or SnapDraw v3 and import onto canvas.",
            CommandCategory::Io,
            None,
            Some(BTreeMap::from([
                ("content".to_owned(), param(ParamType::String, "Raw chemical text/file content", true, None)),
                ("filename".to_owned(), param(ParamType::String, "Optional filename hint", false, None)),
                ("replace".to_owned(), param(ParamType::Boolean, "Replace existing canvas instead of merging", false, None)),
            ])),
        ),
        cmd(
            "io.importSmiles",
            "Import SMILES / CXSMILES",
            "Parse a SMILES or CXSMILES string into canonical 2D coordinates on the canvas.",
            CommandCategory::Io,
            None,
            Some(BTreeMap::from([
                ("smiles".to_owned(), param(ParamType::String, "SMILES or CXSMILES string", true, None)),
                ("replace".to_owned(), param(ParamType::Boolean, "Replace existing scene", false, None)),
            ])),
        ),
        cmd(
            "io.importMol",
            "Import MDL MOL (V2000 / V3000)",
            "Parse an MDL V2000 or V3000 molfile block onto the canvas.",
            CommandCategory::Io,
            None,
            Some(BTreeMap::from([
                ("mol".to_owned(), param(ParamType::String, "MOL file content", true, None)),
                ("replace".to_owned(), param(ParamType::Boolean, "Replace existing scene", false, None)),
            ])),
        ),
        cmd(
            "io.importSdf",
            "Import MDL SDF",
            "Parse one or more $$$$-separated SDF records onto the canvas.",
            CommandCategory::Io,
            None,
            Some(BTreeMap::from([
                ("sdf".to_owned(), param(ParamType::String, "SDF file content", true, None)),
                ("replace".to_owned(), param(ParamType::Boolean, "Replace existing scene", false, None)),
            ])),
        ),
        cmd(
            "io.importCdxml",
            "Import ChemDraw CDXML",
            "Parse ChemDraw CDXML XML fragments onto the canvas.",
            CommandCategory::Io,
            None,
            Some(BTreeMap::from([
                ("cdxml".to_owned(), param(ParamType::String, "CDXML XML string", true, None)),
                ("replace".to_owned(), param(ParamType::Boolean, "Replace existing scene", false, None)),
            ])),
        ),
    ]
}

fn view_settings_tour_commands() -> Vec<CommandDescriptor> {
    vec![
        cmd(
            "view.setStereoLabels",
            "Toggle CIP Stereo Labels",
            "Show or hide (R)/(S) and (E)/(Z) stereochemical labels on canvas.",
            CommandCategory::View,
            None,
            Some(BTreeMap::from([(
                "enabled".to_owned(),
                param(ParamType::Boolean, "Enable stereo labels (toggles if omitted)", false, None),
            )])),
        ),
        cmd(
            "view.setRoleBadges",
            "Toggle Notebook Role Badges",
            "Show or hide SM/PDT/RGT/CAT/SOLV pills below fragments.",
            CommandCategory::View,
            None,
            Some(BTreeMap::from([(
                "enabled".to_owned(),
                param(ParamType::Boolean, "Enable role badges (toggles if omitted)", false, None),
            )])),
        ),
        cmd(
            "view.zoomIn",
            "Zoom In",
            "Zoom canvas camera in by 25% around viewport center.",
            CommandCategory::View,
            None,
            None,
        ),
        cmd(
            "view.zoomOut",
            "Zoom Out",
            "Zoom canvas camera out by 20% around viewport center.",
            CommandCategory::View,
            None,
            None,
        ),
        cmd(
            "view.zoomReset",
            "Reset Zoom (100%)",
            "Reset camera pan and zoom to 100%.",
            CommandCategory::View,
            None,
            None,
        ),
        cmd(
            "view.zoomFit",
            "Zoom to Fit",
            "Center and fit all structures cleanly inside the canvas viewport.",
            CommandCategory::View,
            None,
            None,
        ),
        cmd(
            "view.recenter",
            "Center View",
            "Center and fit all visible atoms, arrows, texts, and shapes cleanly inside the viewport (capped at 100%).",
            CommandCategory::View,
            None,
            None,
        ),
        cmd(
            "overlay.toggleHelp",
            "Toggle Keyboard Shortcuts & Help",
            "Open or close the drawer keyboard shortcuts and gestures reference modal.",
            CommandCategory::Overlay,
            Some("?"),
            Some(BTreeMap::from([(
                "open".to_owned(),
                param(ParamType::Boolean, "Explicit open state (toggles if omitted)", false, None),
            )])),
        ),
        cmd(
            "settings.get",
            "Get Editor Style Settings",
            "Inspect current editor style settings (atom font, clearance, CPK, bond geometry, arrow & text defaults).",
            CommandCategory::View,
            None,
            None,
        ),
        cmd(
            "settings.update",
            "Update Editor Style Settings",
            "Patch editor style settings and recompute cached render geometry.",
            CommandCategory::View,
            None,
            None,
        ),
        cmd(
            "settings.reset",
            "Reset Editor Style Settings",
            "Restore all editor style settings to SnapDraw defaults.",
            CommandCategory::View,
            None,
            None,
        ),
        cmd(
            "overlay.toggleSettings",
            "Toggle Editor Settings Panel",
            "Open or close the tabbed Editor Settings panel.",
            CommandCategory::Overlay,
            None,
            Some(BTreeMap::from([(
                "open".to_owned(),
                param(ParamType::Boolean, "Explicit open state", false, None),
            )])),
        ),
        cmd(
            "overlay.toggleTextPanel",
            "Toggle Styled Text Panel",
            "Open or close the floating styled text annotation panel.",
            CommandCategory::Overlay,
            None,
            Some(BTreeMap::from([(
                "open".to_owned(),
                param(ParamType::Boolean, "Explicit open state", false, None),
            )])),
        ),
        cmd(
            "atom.cycleCounterion",
            "Cycle Atom Counterion",
            "Cycle paired counterion (Cl-, Br-, I-, Li+, Na+, K+) and balance parent charge in one undoable edit.",
            CommandCategory::Draw,
            None,
            Some(BTreeMap::from([(
                "atomId".to_owned(),
                param(ParamType::Number, "Target parent atom ID", true, None),
            )])),
        ),
        cmd(
            "arrow.insertDefault",
            "Insert Reaction Arrow",
            "Insert the canonical reaction arrow honoring style length/head size and the 1-arrow limit.",
            CommandCategory::Draw,
            None,
            Some(BTreeMap::from([
                ("x".to_owned(), param(ParamType::Number, "Optional start X", false, None)),
                ("y".to_owned(), param(ParamType::Number, "Optional start Y", false, None)),
            ])),
        ),
        cmd(
            "arrow.addVisual",
            "Insert Visual Arrow",
            "Insert an unlimited decorative visual arrow (`ArrowKind::Visual`) with Undo/Redo support.",
            CommandCategory::Draw,
            None,
            Some(BTreeMap::from([
                ("x".to_owned(), param(ParamType::Number, "Optional start X", false, None)),
                ("y".to_owned(), param(ParamType::Number, "Optional start Y", false, None)),
            ])),
        ),
        cmd(
            "shape.style",
            "Style Selected Shapes",
            "Update fill, stroke, stroke width, size, or dashed border style on selected visual shapes.",
            CommandCategory::Draw,
            None,
            Some(BTreeMap::from([
                ("fill".to_owned(), param(ParamType::String, "Fill hex color", false, None)),
                ("clearFill".to_owned(), param(ParamType::Boolean, "Clear fill to transparent", false, None)),
                ("stroke".to_owned(), param(ParamType::String, "Stroke hex color", false, None)),
                ("strokeWidth".to_owned(), param(ParamType::Number, "Stroke width in px", false, None)),
                ("dashed".to_owned(), param(ParamType::Boolean, "Dashed rectangle border", false, None)),
                ("width".to_owned(), param(ParamType::Number, "Rectangle width in px", false, None)),
                ("height".to_owned(), param(ParamType::Number, "Rectangle height in px", false, None)),
                ("arrowLength".to_owned(), param(ParamType::Number, "Arrow length in px", false, None)),
            ])),
        ),
        cmd(
            "text.style",
            "Style Selected Text Annotations",
            "Update color, font size, font family, bold, italic, or underline across selected text annotations.",
            CommandCategory::Draw,
            None,
            Some(BTreeMap::from([
                ("fill".to_owned(), param(ParamType::String, "Text hex color", false, None)),
                ("clearFill".to_owned(), param(ParamType::Boolean, "Reset text color to theme auto", false, None)),
                ("fontSize".to_owned(), param(ParamType::Number, "Font size in px (8..72)", false, None)),
                ("fontFamily".to_owned(), param(ParamType::String, "Font family CSS stack", false, None)),
                ("bold".to_owned(), param(ParamType::Boolean, "Bold text style", false, None)),
                ("italic".to_owned(), param(ParamType::Boolean, "Italic text style", false, None)),
                ("underline".to_owned(), param(ParamType::Boolean, "Underline text style", false, None)),
            ])),
        ),
        cmd(
            "text.insertStyled",
            "Insert Styled Text Annotation",
            "Insert a styled free-text annotation honoring current font settings.",
            CommandCategory::Draw,
            None,
            Some(BTreeMap::from([
                ("content".to_owned(), param(ParamType::String, "Text content", true, None)),
                ("x".to_owned(), param(ParamType::Number, "Optional world X", false, None)),
                ("y".to_owned(), param(ParamType::Number, "Optional world Y", false, None)),
                ("bold".to_owned(), param(ParamType::Boolean, "Bold text style override", false, None)),
                ("italic".to_owned(), param(ParamType::Boolean, "Italic text style override", false, None)),
                ("underline".to_owned(), param(ParamType::Boolean, "Underline text style override", false, None)),
            ])),
        ),
        cmd(
            "help.search",
            "Search Help Shortcuts",
            "Filter the 8-category help reference by keyword.",
            CommandCategory::Overlay,
            None,
            Some(BTreeMap::from([(
                "query".to_owned(),
                param(ParamType::String, "Search query", false, None),
            )])),
        ),
        cmd(
            "tour.start",
            "Start Guided Tour",
            "Start the 11-step SnapDraw onboarding tour at step 1.",
            CommandCategory::Overlay,
            None,
            None,
        ),
        cmd(
            "tour.next",
            "Next Guided Tour Step",
            "Advance the 16-step Guided Tour (completing on the final step).",
            CommandCategory::Overlay,
            None,
            None,
        ),
        cmd(
            "tour.prev",
            "Previous Guided Tour Step",
            "Go back one step in the 16-step Guided Tour.",
            CommandCategory::Overlay,
            None,
            None,
        ),
        cmd(
            "tour.close",
            "Close Guided Tour",
            "Close the Guided Tour overlay, optionally marking completed.",
            CommandCategory::Overlay,
            None,
            Some(BTreeMap::from([(
                "completed".to_owned(),
                param(ParamType::Boolean, "Mark tour completed", false, None),
            )])),
        ),
        cmd(
            "tour.reset",
            "Reset Guided Tour",
            "Reset Guided Tour progress and completion state.",
            CommandCategory::Overlay,
            None,
            None,
        ),
        cmd(
            "draw.addRect",
            "Add Visual Highlight Rectangle",
            "Insert a decorative highlight rectangle around selected atoms or at viewport center (1 undo step).",
            CommandCategory::Draw,
            None,
            Some(BTreeMap::from([
                ("x".to_owned(), param(ParamType::Number, "Optional world X", false, None)),
                ("y".to_owned(), param(ParamType::Number, "Optional world Y", false, None)),
                ("width".to_owned(), param(ParamType::Number, "Optional rectangle width", false, None)),
                ("height".to_owned(), param(ParamType::Number, "Optional rectangle height", false, None)),
                ("dashed".to_owned(), param(ParamType::Boolean, "Use dashed stroke (default true)", false, None)),
                ("label".to_owned(), param(ParamType::String, "Optional top-left label", false, None)),
            ])),
        ),
        cmd(
            "draw.clearRects",
            "Clear Visual Rectangles",
            "Remove all decorative highlight rectangles from the canvas (1 undo step).",
            CommandCategory::Draw,
            None,
            None,
        ),
        cmd(
            "search.substructure",
            "Search Canvas Structures",
            "Search canvas molecules by formula, name, SMILES, element symbol, or SMARTS and select matches.",
            CommandCategory::Selection,
            None,
            Some(BTreeMap::from([(
                "query".to_owned(),
                param(ParamType::String, "Formula, name, SMILES, or SMARTS query", true, None),
            )])),
        ),
    ]
}

impl DrawerSession {
    #[must_use]
    pub fn drawer_manifest(&self) -> AgentManifest {
        let mut commands = core_draw_commands();
        commands.extend(edit_and_transform_commands());
        commands.extend(theme_panel_io_commands());
        commands.extend(view_settings_tour_commands());

        AgentManifest {
            api_version: "1.0".to_owned(),
            app: "snapdraw".to_owned(),
            commands,
            keybindings: self.keymap_registry.list().to_vec(),
            themes: self
                .theme_registry
                .list()
                .iter()
                .map(|t| AgentThemeSummary {
                    id: t.id.clone(),
                    label: t.label.clone(),
                    is_dark: t.is_dark,
                })
                .collect(),
            panels: self.panel_registry.list().to_vec(),
            overlays: self.overlay_registry.list().to_vec(),
            templates: RING_TEMPLATES
                .iter()
                .map(|t| AgentTemplateSummary {
                    name: t.name.to_owned(),
                    category: t.category.to_owned(),
                })
                .collect(),
        }
    }

    #[must_use]
    pub fn drawer_snapshot(&self, stage_offset: (f64, f64)) -> AgentSnapshot {
        let active_theme = self.theme_registry.active();
        let molecules = self
            .fragment_summaries()
            .into_iter()
            .map(|f| AgentMoleculeInfo {
                id: f.id.0,
                name: f.name,
                formula: f.formula,
                molecular_weight: f
                    .molecular_weight
                    .map(|w| (w * 10_000.0).round() / 10_000.0)
                    .unwrap_or(0.0),
                smiles: f.smiles,
                atom_ids: f.atom_ids.into_iter().map(|id| id.0).collect(),
                bond_ids: f.bond_ids.into_iter().map(|id| id.0).collect(),
                bounds: f.bounds,
                ghs_labels: f.ghs_labels,
                h_codes: f.h_codes,
                ghs_signal_word: f.ghs_signal_word,
            })
            .collect();

        let atoms = self
            .scene
            .atoms
            .iter()
            .map(|a| AgentAtomInfo {
                id: a.id.0,
                element: a.element.clone(),
                label: a.label.clone(),
                charge: a.charge,
                molecule_id: a.molecule_id.0.clone(),
                x: a.x,
                y: a.y,
                screen_x: stage_offset.0 + a.x * self.camera.scale + self.camera.tx,
                screen_y: stage_offset.1 + a.y * self.camera.scale + self.camera.ty,
            })
            .collect();

        let bonds = self
            .scene
            .bonds
            .iter()
            .map(|b| AgentBondInfo {
                id: b.id.0,
                a: b.a.0,
                b: b.b.0,
                order: b.order.as_u8(),
                stereo: match b.stereo {
                    BondStereo::None => 0,
                    BondStereo::Wedge => 1,
                    BondStereo::Dash => 2,
                    BondStereo::Racemic | BondStereo::DoubleEither => 3,
                },
                double_orient: b.double_orient.map(DoubleOrient::as_u8),
            })
            .collect();

        let texts = self
            .scene
            .texts
            .iter()
            .map(|t| AgentTextInfo {
                id: t.id.clone(),
                x: t.x,
                y: t.y,
                screen_x: stage_offset.0 + t.x * self.camera.scale + self.camera.tx,
                screen_y: stage_offset.1 + t.y * self.camera.scale + self.camera.ty,
                content: t.content.clone(),
                font_size: t.font_size,
                font_family: t.font_family.clone(),
                fill: t.fill.clone(),
                bold: t.bold,
                italic: t.italic,
                underline: t.underline,
            })
            .collect();

        AgentSnapshot {
            version: "3.0.0".to_owned(),
            mode: self.mode,
            theme: AgentThemeInfo {
                id: active_theme.id.clone(),
                mode: self.theme_registry.mode().to_owned(),
                is_dark: active_theme.is_dark,
                registered: self
                    .theme_registry
                    .list()
                    .iter()
                    .map(|t| t.id.clone())
                    .collect(),
            },
            active_tool: self.active_tool.clone(),
            viewport: AgentViewportInfo {
                scale: self.camera.scale,
                pan_x: self.camera.tx,
                pan_y: self.camera.ty,
                width: self.camera.width,
                height: self.camera.height,
            },
            pages: vec![AgentPageInfo {
                id: "page-1".to_owned(),
                title: "Page 1".to_owned(),
            }],
            active_page_id: "page-1".to_owned(),
            selected_atom_ids: self.selected_atom_ids.iter().map(|id| id.0).collect(),
            invalid_valence_atom_ids: self.invalid_valence_atom_ids(),
            molecules,
            atoms,
            bonds,
            texts,
            reagent_rows: Vec::new(),
            panels: self.panel_registry.list().to_vec(),
            overlays: self.overlay_registry.list().to_vec(),
        }
    }

    #[must_use]
    pub fn snapshot_json(&self, stage_offset: (f64, f64)) -> Value {
        let mut root =
            serde_json::to_value(self.drawer_snapshot(stage_offset)).unwrap_or_else(|_| json!({}));
        if let Some(obj) = root.as_object_mut() {
            if let Some(arr) = obj.get_mut("atoms").and_then(Value::as_array_mut) {
                for (item, atom) in arr.iter_mut().zip(&self.scene.atoms) {
                    if let (Some(map), Some(iso)) = (item.as_object_mut(), atom.isotope) {
                        map.insert("isotope".to_owned(), json!(iso));
                    }
                }
            }
            obj.insert("arrowCount".to_owned(), json!(self.scene.arrows.len()));
            obj.insert("arrows".to_owned(), json!(&self.scene.arrows));
            obj.insert("textCount".to_owned(), json!(self.scene.texts.len()));
            obj.insert("rectCount".to_owned(), json!(self.scene.rects.len()));
            obj.insert("rects".to_owned(), json!(&self.scene.rects));
            if self.show_stereo_labels {
                if let Some(cache) = &self.render_cache {
                    obj.insert(
                        "stereoLabels".to_owned(),
                        json!(&cache.placed_stereo_labels),
                    );
                }
            }
            let sel_texts: Vec<&str> = self.selected_text_ids.iter().map(String::as_str).collect();
            let sel_arrows: Vec<&str> =
                self.selected_arrow_ids.iter().map(String::as_str).collect();
            let sel_rects: Vec<&str> = self.selected_rect_ids.iter().map(String::as_str).collect();
            obj.insert("selectedTextIds".to_owned(), json!(sel_texts));
            obj.insert("selectedArrowIds".to_owned(), json!(sel_arrows));
            obj.insert("selectedRectIds".to_owned(), json!(sel_rects));
            obj.insert("hover".to_owned(), json!(self.hover_summary()));
        }
        root
    }
}
