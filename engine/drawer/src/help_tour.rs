//! Searchable 6-category help reference & 11-step Guided Tour state machine
//! for the standalone SnapDraw chemical structure editor.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelpItem {
    pub id: String,
    pub title: String,
    pub description: String,
    pub keywords: Vec<String>,
    pub body_lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelpCategory {
    pub id: String,
    pub title: String,
    pub description: String,
    pub icon: String,
    pub items: Vec<HelpItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TourStepDef {
    pub id: &'static str,
    pub title: &'static str,
    pub body: &'static str,
    pub content_html: &'static str,
    pub target_selector: &'static str,
    pub placement: &'static str,
    pub is_canvas_step: bool,
    pub spotlight_padding: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TourStep {
    pub id: String,
    pub title: String,
    pub body: String,
    pub content_html: String,
    pub target_selector: String,
    pub placement: String,
    pub is_canvas_step: bool,
    pub spotlight_padding: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TourState {
    pub active: bool,
    pub step_index: usize,
    pub completed: bool,
}

fn hi(
    id: &str,
    title: &str,
    description: &str,
    keywords: &[&str],
    body_lines: &[&str],
) -> HelpItem {
    HelpItem {
        id: id.to_owned(),
        title: title.to_owned(),
        description: description.to_owned(),
        keywords: keywords.iter().map(|k| (*k).to_owned()).collect(),
        body_lines: body_lines.iter().map(|l| (*l).to_owned()).collect(),
    }
}

/// Standalone 6-category help catalog for SnapDraw.
#[must_use]
pub fn all_help_categories() -> Vec<HelpCategory> {
    vec![
        HelpCategory {
            id: "getting-started".to_owned(),
            title: "Getting Started".to_owned(),
            description: "New to SnapDraw? Start here".to_owned(),
            icon: "lightbulb".to_owned(),
            items: vec![
                hi(
                    "welcome",
                    "Welcome to SnapDraw",
                    "Offline, browser-first Rust/WASM chemical structure drawing editor",
                    &["welcome", "intro", "introduction", "overview", "features", "about"],
                    &[
                        "SnapDraw runs 100% locally in your browser via Rust and WebAssembly with zero server calls.",
                        "• Hover previews show exact ring sharing or bond fusion before you click",
                        "• Automatic 2D cleanup, stereochemistry labels, and clash-free atom typography",
                        "• Export SMILES, MOL, SDF, CDXML, SVG, PNG, or .snapdraw JSON scenes",
                    ],
                ),
                hi(
                    "interface-tour",
                    "Workspace Overview",
                    "Understand the drawing tools, canvas, and export controls",
                    &["interface", "layout", "workspace", "ui", "screen", "toolbar", "canvas"],
                    &[
                        "• Top strip: Load curated examples, open local files, save .snapdraw, or switch theme",
                        "• Floating toolbar: Select, bonds, rings, elements, arrows, text, clean 2D, and zoom",
                        "• Bottom-right panel: Live SVG/SMILES/MOL/SDF/CDXML/PNG export & style settings",
                    ],
                ),
            ],
        },
        HelpCategory {
            id: "structure-drawing".to_owned(),
            title: "Structure Drawing".to_owned(),
            description: "Draw atoms, bonds, rings, charges, and annotations".to_owned(),
            icon: "pencil-simple".to_owned(),
            items: vec![
                hi(
                    "basic-drawing",
                    "Basic Drawing",
                    "Draw atoms, chains, and bond orders",
                    &["draw", "atom", "bond", "click", "drag", "create", "carbon", "molecule"],
                    &[
                        "• Click on empty canvas to place a bond or atom",
                        "• Click & drag from any atom to grow a chain at standard angles",
                        "• Click an existing bond to cycle single → double → triple (or apply active bond tool)",
                    ],
                ),
                hi(
                    "ring-templates",
                    "Rings & Fusion",
                    "Place spiro and fused rings cleanly",
                    &["ring", "template", "benzene", "cyclohexane", "spiro", "fused", "aromatic"],
                    &[
                        "• Press keys 3 through 8 (or 0 for phenyl) or select a ring tool",
                        "• Plain click on an atom shares that vertex (spiro or pendant attachment)",
                        "• Click the midpoint of an existing bond to fuse outward along that bond",
                    ],
                ),
                hi(
                    "editing-elements",
                    "Editing Atoms, Charges & Counterions",
                    "Change elements, functional groups, isotopes, and counterions",
                    &["edit", "element", "atom", "nitrogen", "oxygen", "chlorine", "bromine", "counterion", "charge"],
                    &[
                        "• Hover any atom and type N, O, S, P, F, L (Cl), B (Br), C, or I directly",
                        "• Press +, =, or - over an atom to increment (+1) or decrement (-1) formal charge",
                        "• Right-click, press Space, or press Enter on an atom for autocomplete or counterions",
                    ],
                ),
                hi(
                    "special-tools",
                    "Arrows, Annotations & Stereochemistry",
                    "Reaction arrows, text labels, and 2D wedges",
                    &["text", "label", "arrow", "reaction", "plus", "wedge", "hash", "stereo"],
                    &[
                        "• Draw reaction arrows (drag) or plus signs (click)",
                        "• Annotate schemes with rich text labels",
                        "• Toggle Cahn-Ingold-Prelog R/S and E/Z badges automatically",
                    ],
                ),
            ],
        },
        HelpCategory {
            id: "selection-transforms".to_owned(),
            title: "Selection & Transforms".to_owned(),
            description: "Box/lasso selection, rotation dial, 15° steps, and flips".to_owned(),
            icon: "crosshair".to_owned(),
            items: vec![
                hi(
                    "selection-modes",
                    "Selection & Modifier Gestures",
                    "Box select, lasso select, and molecule picking",
                    &["select", "selection", "box", "lasso", "shift", "multi", "double-click", "right-click", "duplicate", "eraser"],
                    &[
                        "• Drag marquee for Box selection or toggle Lasso mode (works in Eraser mode to bulk-delete)",
                        "• Double-click an atom or bond to select the whole connected component",
                        "• Hold Shift or ⌘/Ctrl to extend selection; Alt or ⌘/Ctrl+drag selected items to duplicate & move",
                    ],
                ),
                hi(
                    "rotation-and-flips",
                    "Rotation Dial & Mirror Flips",
                    "Rotate fragments smoothly or in exact 15° increments",
                    &["rotate", "rotation", "dial", "pivot", "15", "flip", "mirror", "transform"],
                    &[
                        "• Drag the rotation dial handle for continuous rotation around the pivot",
                        "• Press , / . or Shift+R / R for 15° CCW/CW rotation",
                        "• Flip selected components horizontally (H or /) or vertically (V or ;) without losing connectivity",
                    ],
                ),
            ],
        },
        HelpCategory {
            id: "file-export".to_owned(),
            title: "Files, Import & Export".to_owned(),
            description: "Local persistence, paste import, and chemistry file formats".to_owned(),
            icon: "folder-open".to_owned(),
            items: vec![
                hi(
                    "local-persistence",
                    "Browser Auto-Save",
                    "Your canvas persists locally across refreshes",
                    &["save", "local", "storage", "backup", "persist", "offline"],
                    &[
                        "• Every edit automatically saves to browser localStorage",
                        "• Open with ?blank=1 in the URL to start from an empty canvas",
                        "• Click Save .snapdraw in the header to download a portable V3 JSON file",
                    ],
                ),
                hi(
                    "import-export-formats",
                    "SMILES, MOL, SDF, CDXML, SVG & PNG",
                    "Copy or download publication-ready vectors and chemistry formats",
                    &["import", "export", "smiles", "mol", "sdf", "cdxml", "svg", "png", "clipboard"],
                    &[
                        "• Paste SMILES or MOL blocks directly with ⌘V / Ctrl+V",
                        "• Click Open to load .snapdraw, .json, .mol, .sdf, .cdxml, or .smi files",
                        "• Copy crisp vector SVG, high-DPI PNG, SMILES, MOL V2000, SDF, or CDXML from the Copy menu",
                    ],
                ),
            ],
        },
        HelpCategory {
            id: "keyboard-shortcuts".to_owned(),
            title: "Keyboard Shortcuts".to_owned(),
            description: "Speed up drawing and selection".to_owned(),
            icon: "keyboard".to_owned(),
            items: vec![
                hi(
                    "drawing-shortcuts",
                    "Drawing & Editing Shortcuts",
                    "Single-key tools and atom labeling",
                    &["shortcut", "keyboard", "draw", "delete", "undo", "redo", "copy", "paste"],
                    &[
                        "• 1 / 2: Extend -CH3/=CH2 on atom, set/cycle bond, or switch to single/double tool",
                        "• 3 – 8, 0: Place/fuse ring on hovered atom/bond, or switch ring/phenyl tool",
                        "• C, N, O, S, P, F, L, B, I: Hover an atom to assign element",
                        "• Space / Enter: Open atom context menu & label editor on hovered atom",
                        "• +, = / -: Adjust formal charge (+1 / -1) on hovered atom",
                        "• ⌘Z / Ctrl+Z and ⌘⇧Z / Ctrl+Shift+Z: Undo / Redo",
                        "• ⌘A / ⌘C / ⌘X / ⌘V / ⌘D / Del: Select All / Copy / Cut / Paste / Duplicate / Delete",
                    ],
                ),
                hi(
                    "navigation-shortcuts",
                    "Canvas Navigation Shortcuts",
                    "Zoom, fit, nudge, and escape",
                    &["shortcut", "keyboard", "navigate", "zoom", "pan", "reset", "fit"],
                    &[
                        "• C: Center view on structures (or assign Carbon when hovering an atom)",
                        "• Arrow keys: Nudge selected items (Shift for fine 2 px steps)",
                        "• Scroll wheel / trackpad: Pan canvas; ⌘/Ctrl+Scroll: Zoom around cursor",
                        "• Space+drag (off-atom) or Middle-click drag: Pan canvas",
                        "• ⌘+ / ⌘- / ⌘0: Zoom in / out / reset 100%",
                        "• ? / Esc: Toggle this Help window or dismiss active overlays",
                    ],
                ),
            ],
        },
        HelpCategory {
            id: "troubleshooting".to_owned(),
            title: "Troubleshooting".to_owned(),
            description: "Reset view, clean geometry, and browser notes".to_owned(),
            icon: "wrench".to_owned(),
            items: vec![
                hi(
                    "canvas-issues",
                    "Canvas Reset & Clean 2D",
                    "Fix off-screen panning or distorted coordinates",
                    &["canvas", "drawing", "blank", "frozen", "zoom", "clean", "reset"],
                    &[
                        "• Press Esc to return to default selection mode",
                        "• Click Recenter View or press ⌘0 to zoom-to-fit structures",
                        "• Click Clean 2D to normalize bond lengths to canonical 27 px geometry",
                    ],
                ),
                hi(
                    "browser-compatibility",
                    "Offline Privacy & Browser Support",
                    "Zero external network calls",
                    &["browser", "chrome", "firefox", "safari", "edge", "offline", "wasm"],
                    &[
                        "• Runs entirely client-side inside WebAssembly + Canvas2D",
                        "• Recommended: Chrome/Chromium 114+, Edge 114+, Firefox 115+, Safari 16.4+",
                    ],
                ),
            ],
        },
    ]
}

/// Filter the 6 help categories by a case-insensitive search query.
#[must_use]
pub fn search_help_categories(query: &str) -> Vec<HelpCategory> {
    let trimmed = query.trim().to_ascii_lowercase();
    let cats = all_help_categories();
    if trimmed.is_empty() {
        return cats;
    }
    let terms: Vec<&str> = trimmed.split_whitespace().collect();
    cats.into_iter()
        .filter_map(|mut cat| {
            let cat_match = terms
                .iter()
                .all(|t| cat.title.to_ascii_lowercase().contains(t));
            if cat_match {
                return Some(cat);
            }
            cat.items.retain(|item| {
                let hay = format!(
                    "{} {} {} {}",
                    item.title,
                    item.description,
                    item.keywords.join(" "),
                    item.body_lines.join(" ")
                )
                .to_ascii_lowercase();
                terms.iter().all(|t| hay.contains(t))
            });
            if cat.items.is_empty() {
                None
            } else {
                Some(cat)
            }
        })
        .collect()
}

/// Returns the 11-step Guided Tour targeting live standalone SnapDraw controls.
#[must_use]
pub fn tour_steps() -> Vec<TourStepDef> {
    vec![
        TourStepDef {
            id: "welcome",
            title: "Welcome to SnapDraw",
            body: "Click anywhere on the canvas to start drawing. Hover over any atom or bond to preview the next placement.",
            content_html: r#"<div class="space-y-2"><p>Click anywhere on the canvas to start drawing.</p><p><strong>Hover preview</strong> highlights shared atoms or fused bonds before you click.</p></div>"#,
            target_selector: r#"[data-tour="canvas"]"#,
            placement: "bottom",
            is_canvas_step: true,
            spotlight_padding: 0,
        },
        TourStepDef {
            id: "drawing-chains",
            title: "Drawing Chains",
            body: "Drag from any atom to extend a carbon chain. Click on a bond to cycle through single → double → triple.",
            content_html: r#"<div class="space-y-2"><p><strong>Drag from any atom</strong> to extend a carbon chain.</p><p>Click on a bond to cycle through single → double → triple.</p></div>"#,
            target_selector: r#"[data-tour="canvas"]"#,
            placement: "bottom",
            is_canvas_step: true,
            spotlight_padding: 0,
        },
        TourStepDef {
            id: "ring-shortcuts",
            title: "Ring Shortcuts",
            body: "Press 3 through 8 (or 0 for phenyl) to place rings over a hovered atom/bond or select the tool. Click an atom to attach or a bond center to fuse outward.",
            content_html: r#"<div class="space-y-2"><p>Press <kbd class="px-1.5 py-0.5 bg-header border border-frame-border rounded text-xs font-mono">3</kbd> through <kbd class="px-1.5 py-0.5 bg-header border border-frame-border rounded text-xs font-mono">8</kbd> (or <kbd class="px-1.5 py-0.5 bg-header border border-frame-border rounded text-xs font-mono">0</kbd> for phenyl) to draw or immediately place rings.</p><p>Click a vertex to attach or a bond center to fuse outward.</p></div>"#,
            target_selector: r#"[data-tour="canvas"]"#,
            placement: "bottom",
            is_canvas_step: true,
            spotlight_padding: 0,
        },
        TourStepDef {
            id: "change-elements",
            title: "Change Elements",
            body: "Hover over an atom and press C, N, O, S, P, F, L (Cl), B (Br), or I — or press Space / Enter to open element & group autocomplete.",
            content_html: r#"<div class="space-y-2"><p><strong>Hover over an atom</strong> and press <kbd class="px-1.5 py-0.5 bg-header border border-frame-border rounded text-xs font-mono">N</kbd>, <kbd class="px-1.5 py-0.5 bg-header border border-frame-border rounded text-xs font-mono">O</kbd>, <kbd class="px-1.5 py-0.5 bg-header border border-frame-border rounded text-xs font-mono">S</kbd>, <kbd class="px-1.5 py-0.5 bg-header border border-frame-border rounded text-xs font-mono">L</kbd> (Cl), or <kbd class="px-1.5 py-0.5 bg-header border border-frame-border rounded text-xs font-mono">B</kbd> (Br) — or press <kbd class="px-1.5 py-0.5 bg-header border border-frame-border rounded text-xs font-mono">Space</kbd> / <kbd class="px-1.5 py-0.5 bg-header border border-frame-border rounded text-xs font-mono">Enter</kbd> for autocomplete.</p></div>"#,
            target_selector: r#"[data-tour="canvas"]"#,
            placement: "bottom",
            is_canvas_step: true,
            spotlight_padding: 0,
        },
        TourStepDef {
            id: "selection-modes",
            title: "Selection Modes",
            body: "Toggle between box and lasso selection. Drag to select fragments, rotate, or mirror flip.",
            content_html: r#"<div class="space-y-2"><p>Toggle between <strong>box</strong> and <strong>lasso</strong> selection to drag, rotate, or flip fragments.</p></div>"#,
            target_selector: r#"[data-tour="selection-toggle"]"#,
            placement: "bottom",
            is_canvas_step: false,
            spotlight_padding: 8,
        },
        TourStepDef {
            id: "undo-redo",
            title: "Undo & Redo",
            body: "Every bond draw, ring fusion, or transform is one undoable step. Press ⌘Z to undo or ⌘⇧Z to redo.",
            content_html: r#"<div class="space-y-2"><p><kbd class="px-1.5 py-0.5 bg-header border border-frame-border rounded text-xs font-mono">⌘Z</kbd> to undo, <kbd class="px-1.5 py-0.5 bg-header border border-frame-border rounded text-xs font-mono">⌘⇧Z</kbd> to redo.</p></div>"#,
            target_selector: r#"[data-tour="undo-redo"]"#,
            placement: "bottom",
            is_canvas_step: false,
            spotlight_padding: 8,
        },
        TourStepDef {
            id: "text-tool",
            title: "Text Labels",
            body: "Add text annotations and reaction conditions anywhere on the canvas.",
            content_html: r#"<p>Add text annotations and reaction conditions anywhere on the canvas.</p>"#,
            target_selector: r#"[data-tour="text-tool"]"#,
            placement: "bottom",
            is_canvas_step: false,
            spotlight_padding: 8,
        },
        TourStepDef {
            id: "arrow-tool",
            title: "Reaction Arrows",
            body: "Draw reaction arrows, equilibrium arrows, or plus signs. Click for a plus sign, drag for an arrow.",
            content_html: r#"<div class="space-y-2"><p>Draw reaction arrows or plus signs. <strong>Click</strong> for +, <strong>drag</strong> for an arrow.</p></div>"#,
            target_selector: r#"[data-tour="arrow-tool"]"#,
            placement: "bottom",
            is_canvas_step: false,
            spotlight_padding: 8,
        },
        TourStepDef {
            id: "cleanup",
            title: "Cleanup Structures",
            body: "Normalize bond lengths and angles with pure-Rust 2D coordinate cleanup.",
            content_html: r#"<p>Normalize bond lengths and angles with pure-Rust <strong>2D coordinate cleanup</strong>.</p>"#,
            target_selector: r#"[data-tour="cleanup"]"#,
            placement: "bottom",
            is_canvas_step: false,
            spotlight_padding: 8,
        },
        TourStepDef {
            id: "recenter",
            title: "Recenter View",
            body: "Zoom-to-fit and center all drawn molecules inside the viewport.",
            content_html: r#"<p><strong>Zoom-to-fit</strong> and center all drawn molecules inside the viewport.</p>"#,
            target_selector: r#"[data-tour="recenter"]"#,
            placement: "bottom",
            is_canvas_step: false,
            spotlight_padding: 8,
        },
        TourStepDef {
            id: "help-button",
            title: "Need Help?",
            body: "Search shortcuts and reference items anytime, or restart this guided tour.",
            content_html: r#"<div class="space-y-2"><p>Search the <strong>help guide</strong> anytime or restart this guided tour.</p></div>"#,
            target_selector: r#"[data-tour="help"]"#,
            placement: "bottom",
            is_canvas_step: false,
            spotlight_padding: 8,
        },
    ]
}

impl TourState {
    #[must_use]
    pub fn total_steps() -> usize {
        tour_steps().len()
    }

    pub fn start(&mut self) {
        self.active = true;
        self.step_index = 0;
    }

    pub fn next(&mut self) {
        if !self.active {
            return;
        }
        let last = Self::total_steps().saturating_sub(1);
        if self.step_index >= last {
            self.active = false;
            self.completed = true;
        } else {
            self.step_index += 1;
        }
    }

    pub fn prev(&mut self) {
        if !self.active {
            return;
        }
        self.step_index = self.step_index.saturating_sub(1);
    }

    pub fn close(&mut self, mark_completed: bool) {
        self.active = false;
        if mark_completed {
            self.completed = true;
        }
    }

    pub fn reset(&mut self) {
        self.active = false;
        self.step_index = 0;
        self.completed = false;
    }

    #[must_use]
    pub fn current_step(&self) -> TourStep {
        let idx = self.step_index.min(Self::total_steps().saturating_sub(1));
        let def = tour_steps()[idx];
        TourStep {
            id: def.id.to_owned(),
            title: def.title.to_owned(),
            body: def.body.to_owned(),
            content_html: def.content_html.to_owned(),
            target_selector: def.target_selector.to_owned(),
            placement: def.placement.to_owned(),
            is_canvas_step: def.is_canvas_step,
            spotlight_padding: def.spotlight_padding,
        }
    }

    #[must_use]
    pub fn to_json(&self) -> Value {
        let step = self.current_step();
        let total = Self::total_steps();
        let idx = self.step_index.min(total.saturating_sub(1));
        json!({
            "active": self.active,
            "stepIndex": idx,
            "stepNumber": idx + 1,
            "totalSteps": total,
            "completed": self.completed,
            "step": step,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tour_steps_match_standalone_catalog() {
        let steps = tour_steps();
        assert_eq!(steps.len(), 11);
        assert_eq!(steps[0].id, "welcome");
        assert_eq!(steps[0].title, "Welcome to SnapDraw");
        assert_eq!(steps[0].target_selector, r#"[data-tour="canvas"]"#);
        assert!(steps[0].is_canvas_step);
        assert_eq!(steps[0].spotlight_padding, 0);
        assert_eq!(steps[10].id, "help-button");
        assert_eq!(steps[10].title, "Need Help?");
        assert_eq!(steps[10].spotlight_padding, 8);
    }
}
