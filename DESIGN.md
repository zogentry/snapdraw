# SnapDraw Design & Architecture

SnapDraw is a browser-first, offline chemical structure editor compiled from **pure Rust to WebAssembly** (`< 1 MB` self-contained `dist/index.html`) with **zero JavaScript canvas libraries, zero virtual DOM frameworks, and zero external runtime dependencies**.

Built to make chemical drawing feel intuitive without UI clutter—and to embed natively via [`SnapChemDrawer`](engine/drawer/src/drawer.rs) into upcoming open-source electronic lab notebooks (ELNs)—this document explains *why* SnapDraw is structured as a unidirectional Rust state machine paired with an immediate-mode Canvas2D renderer.

---

## 1. Core Philosophy: Avoiding the Imperative / Declarative Impedance Mismatch

Interactive web canvas editors commonly fail when they mix two competing state owners inside one browser tab:

1. A **declarative reactive framework** (e.g., SolidJS / React signals, memos, and effect graphs) managing toolbars, sidebars, selection tables, and popovers.
2. A **retained-mode imperative canvas scene graph** (e.g., Konva `Layer`, `Group`, `Line`, `Text` objects) managing draggable canvas shapes and async `batchDraw()` cycles.

That split creates a bidirectional synchronization loop:
- Dragging a node mutates the imperative canvas graph directly, forcing reactive wrappers (`signal ↔ node.x()`) to reflect changes back to UI state.
- Reactive effects then mutate *other* canvas nodes (selection glows, bond highlights, text labels), while downstream consumers wait on async layer draw events to avoid reading torn state.
- Every new mode (rotation dial, lasso, hover preview, draw-clears-selection) requires manually keeping both graphs in agreement.

**SnapDraw eliminates the retained-mode canvas graph outright.** Although HTML5 Canvas2D (`ctx.lineTo()`, `ctx.stroke()`) is a low-level imperative drawing API, SnapDraw drives it using **immediate-mode projection**:

> **Every frame, the single `<canvas>` is cleared and repainted top-to-bottom as a pure function of one Rust state struct.**

Because no `Line`, `Group`, or highlight objects survive between frames, stale selection glows, orphaned hover previews, and out-of-sync hitboxes cannot accumulate. If `selected_atom_ids` is empty on a given frame, the selection pass simply does not run.

---

## 2. Unidirectional Data Flow & Workspace Layout

![SnapDraw Unidirectional Architecture](docs/figures/snapdraw-architecture.png)

### Seven-Crate Acyclic Dependency Graph

```text
  snapdraw-bond-geometry       snapdraw-rotation-gesture
            \                            /
             ▼                          ▼
  snapdraw-chem-core ──► snapdraw-web-ui ──► snapdraw-ui-primitives
             \                |                   /
              ▼               ▼                  ▼
                      snapdraw-drawer (pure FSM + Canvas2D/DOM shell)
                                 │
                                 ▼
                      snapdraw-wasm (standalone SPA, localStorage, .snapdraw I/O)
```

| Crate (`engine/`) | Ownership & Responsibility |
| --- | --- |
| `bond-geometry` | Nine bond style stroke paths (Single, Double `Center`/`Left`/`Right`/`Either`, Triple, Wedge, Hash, Wavy) shared identically by live canvas, SVG export, and PNG export. |
| `rotation-gesture` | Pivot resolution and continuous rotation dial math with 5°/15° angular snapping. |
| `chem-core` | Canonical `SceneSnapshot` graph (`AtomId`, `BondId`, `MoleculeId`), hover/click placement planners, valence validation, larger-fragment split/merge ownership, stereochemistry, SMILES/MOL/SDF/CDXML/v3 codecs, and 2D coordinate cleanup. |
| `web-ui` | Immediate-mode [`CanvasViewport`](engine/web-ui/src/canvas_viewport.rs), clash-aware spatial atom label solver (`atom_label.rs`), SMARTS naming/descriptors, 61 ring templates, and lightweight DOM widgets built over RAII event listeners. |
| `ui-primitives` | Phosphor SVG icons (`icons.rs`), control styles, and WCAG-verified semantic CSS tokens (Light, Dark, Mocha, Nord, System). |
| `drawer` | Standalone-capable coordinator: pure-Rust [`DrawerSession`](engine/drawer/src/session/mod.rs), revision-keyed [`RenderCache`](engine/drawer/src/render_cache.rs), [`SnapChemDrawer`](engine/drawer/src/drawer.rs) facade, and `wasm32` [`DomShell`](engine/drawer/src/dom_shell/mod.rs). |
| `wasm-app` | Standalone web shell: example selector, named `.snapdraw` save dialog + open, `localStorage` persistence, and `window.snapdraw` test/automation bridge. |

Every crate enforces `#![forbid(unsafe_code)]` and `#![deny(clippy::all)]`.

---

## 3. The Exclusive Gesture State Machine (`DrawerSession`)

[`DrawerSession`](engine/drawer/src/session/mod.rs) is **100% pure Rust with zero `web-sys` or DOM dependencies**, allowing the entire interaction suite to run headlessly under `cargo test`.

### Mutually Exclusive [`InteractionState`](engine/drawer/src/session/types.rs)

Instead of scattered boolean flags (`isDragging`, `isRotating`, `isLassoing`), all active modal canvas interactions live inside one Rust `enum`:

- `Idle` — default hover tracking (`compute_hover_at`)
- `Panning { start_screen }` — middle-mouse, space-drag, or pan tool camera translation
- `PendingEmptyCanvasDrag { start, had_selection_on_down, additive }` — upgrades into `Marquee` or `Lasso` once movement reaches `policy.gesture.drag_activation_px` (6 px); on static Up (`!had_selection_on_down && !additive`), runs the active tool's click action (or deletes selection under `eraser` when `had_selection_on_down`)
- `Marquee { rect, additive }` / `Lasso { points, additive }` — active rectangular or polygonal selection sweep (non-additive for unmodified/select sweep, additive for `Shift` or `Cmd/Ctrl`)
- `DragGrow(DragGrowState)` — pulling out a 1–24 bond zig-zag chain from a vertex or dynamically fusing a 3–8 membered ring off a bond
- `PendingDuplicateDrag(PendingDuplicateDragSession)` — deferred duplicate-and-drag on `Alt` / `Cmd/Ctrl + press` over a selected item (6 px threshold)
- `PendingShiftDrag(PendingShiftDragSession)` — deferred `Shift + press` on an item (6 px threshold): static `Shift+Click` toggles on Up while `Shift+Drag` translates axis-locked without deselecting
- `SelectionDrag(SelectionDragSession)` — translating selected atoms and annotations, carrying `origin_*`, optional `cancel_selection`, and `click_fallback`
- `TextDrag(TextDragSession)` — positioning existing canvas text annotations under `tool == "text"` (or opening inline editor on static Up)
- `ShapeHandleDrag(ShapeHandleDragSession)` — resizing selected rectangle corners or reaction arrow endpoints
- `Rotating(RotateSession)` — interactive rotation dial drag carrying `before: SceneSnapshot`

Making states enum variants makes overlapping modal gestures unrepresentable at compile time and keeps cancellation atomic.

### Single Source of Truth for Selection & Actions

- All pointer events enter through `handle_pointer_with_modifiers()` ([`pointer.rs`](engine/drawer/src/session/pointer.rs)), which steps any active `InteractionState` variant or runs a deterministic precedence chain (`pan → shape handle → select/modifier → text → drag-grow → pending empty drag → single click`).
- Non-selection drawing edits (`commit_single_click`, `try_pointer_down_drag_grow`, element/charge/eraser/arrow/text commands) funnel through `clear_selection()`, wiping `selected_atom_ids`, `selected_text_ids`, `selected_arrow_ids`, `selected_rect_ids`, `custom_pivot`, and `hovered_mol_id` together on pointer-down rather than waiting for the next selection gesture.
- Modal popups never mutate core state mid-transaction; instead `DrawerSession` writes a typed [`OverlayRequest`](engine/drawer/src/session/types.rs) (`ElementPicker`, `RingTemplates`, `ContextMenu`, `TextEditor`, `CloseAll`), which `DomShell` opens or closes during the post-mutation flush.

### Canonical Target Area × Gesture Matrix

| Target Area | Hover (`Idle`) | Static Click | Drag (`>= threshold`) | Double-Click | `Shift + Click` / `Shift + Drag` | `Cmd/Ctrl + Click` / `Cmd/Ctrl + Drag` | `Alt + Drag` / Right-Click |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **Empty Canvas** | Blank draw preview if `!has_any_selection()`; suppressed (`None`) when selection active | If selection active: clear selection ONLY (Eraser deletes selection). Else run active tool (`Blank` / arrow / DOM text editor) | Marquee or Lasso sweep in **all** non-pan tools (including `text`); deletes enclosed items under `eraser` | — | Additive `Marquee` / `Lasso` sweep | Additive `Marquee` / `Lasso` sweep (empty click keeps prior selection) | Context menu at cursor |
| **Unselected Atom** | Draw/ring extend/spiro preview (or element / `None` in Select/Text/Arrow) | Clear prior selection on Down + execute tool (`Extend`, `Spiro`, element, charge, erase) | Drag-grow chain / rotated spiro / template; Box/Lasso if in Select tool | Select whole connected component | **Click (`< 6px`):** toggle component.<br>**Drag (`>= 6px`):** select component + axis-locked drag | **Click/Drag:** add atom to selection + immediate stretch-drag (`SelectionDrag`) | Context menu on atom |
| **Selected Atom** | `grab` cursor (`copy` with `Alt`); draw ghost suppressed | Static Up (`< 4px`) clears selection + executes draw tool; in Select keeps selection | Translates current selection (`SelectionDrag`, `grabbing`) | Select whole connected component | **Click (`< 6px`):** toggle component off.<br>**Drag (`>= 6px`):** axis-locked move **without** deselecting | **Click (`< 6px`):** toggle atom off.<br>**Drag (`>= 6px`):** duplicate selection + drag | `Alt+Drag`: duplicate + drag. Right-click: atom menu |
| **Unselected Bond** | Ring fuse / bond-order cycle preview (`CyclePreviewSummary`) | Clear prior selection on Down + cycle bond / fuse ring / template / erase | Dynamic 3–8 ring or fixed ring/template fusion off bond; Select tool sweeps | Select whole connected component | **Click (`< 6px`):** toggle component.<br>**Drag (`>= 6px`):** select component + axis-locked drag | **Click/Drag:** add endpoints `(a, b)` + immediate stretch-drag | Context menu on bond |
| **Selected Bond** | `grab` cursor (`copy` with `Alt`); cycle ghost suppressed | Static Up (`< 4px`) clears selection + cycles/fuses; in Select keeps selection | Translates current selection (`SelectionDrag`) | Select whole connected component | **Click (`< 6px`):** toggle component off.<br>**Drag (`>= 6px`):** axis-locked move preserving selection | **Click (`< 6px`):** remove `(a, b)`.<br>**Drag (`>= 6px`):** duplicate selection + drag | `Alt+Drag`: duplicate + drag. Right-click: bond menu |
| **Free Text** | Text hover highlight (`grab` outside `text`) | Select text (or open inline editor in `text` tool) | Translate selection (`SelectionDrag` / `TextDrag`) | Open inline text editor | **Click:** toggle text.<br>**Drag:** axis-locked move (`PendingShiftDrag`) | **Click:** toggle text.<br>**Drag:** duplicate (if selected) or add + drag | `Alt+Drag` (selected): duplicate + drag |
| **Arrow / Visual Rect** | Border/stroke highlight (`grab`) | Select shape | Translate selection (`SelectionDrag`) | — | **Click:** toggle shape (preserving sibling selections).<br>**Drag:** axis-locked move | **Click:** toggle shape.<br>**Drag:** duplicate (if selected) or add + drag | `Alt+Drag` (selected): duplicate + drag |
| **Selected Shape Handle** | `nwse-resize` / `nesw-resize` / `grab` | Commit no-op | Resize rect corner (`Shift` = square) or arrow endpoint (`Shift` = 15° snap) | — | Same as Drag with `Shift` aspect/angle constraints | Bypassed (`ctrl_or_meta` falls through to modifier select) | — |

---

## 4. Unified Hover Preview, Policy Injection & Deterministic Fingerprints

Hover ghost previews never diverge from committed edits because both call the exact same pure planners in `snapdraw-chem-core`:

1. `plan_hover_with_policy(&scene, &tool, wx, wy, bond_length, cycle_start, &policy.hit_test)` computes a [`HoverPlan`](engine/chem-core/src/scene.rs) describing new atoms, new bonds, target bond/atom IDs, and `cycle_preview`.
2. On pointer move, the renderer paints that exact `HoverPlan`.
3. On pointer click, `apply_hover_plan_with_cycle()` commits that same `HoverPlan` as one atomic entry in `UndoHistory<SceneSnapshot>`:
   - **Vertex click with a ring tool:** shares one atom (spiro placement).
   - **Bond-midpoint click with a ring tool:** fuses cleanly along the bond using shortest-cycle centroid outward orientation.
   - **Bond-midpoint click with a bond tool:** advances through the exact 5-step bond cycle tracked per hovered bond (`Single → Double(auto) → remaining 2 Double orientations → Triple → Single`) while previewing the next step live in accent color (`--accent-primary`).

### Injectable Policies & Cache Integrity

- **Single-Source [`EditorPolicy`](engine/chem-core/src/policy.rs):** All high-leverage thresholds and decision rules—[`HitTestPolicy`], [`ChainDragPolicy`], [`DynamicRingPolicy`], [`GesturePolicy`], and [`LabelRankingPolicy`]—live in pure serializable Rust structs injected downward via [`DrawerOptions::policy`](engine/drawer/src/session/types.rs) and [`LabelEditor::with_policy`](engine/web-ui/src/label_editor.rs).
- **Deterministic Digests (`Fnv64`):** Every policy struct and [`EditorStyleSettings`](engine/drawer/src/render_cache.rs) computes a platform-independent 64-bit FNV-1a `content_fingerprint()`. [`RenderCache`](engine/drawer/src/render_cache.rs) stores `style_fingerprint` alongside `revision`, ensuring direct style mutations invalidate cached label/bond geometry even if `style_revision` was not manually bumped.
- **Deduplicated Domain Facts & Bounded Caches:** Standalone H-first element rules (`is_h_first_standalone_element`) and the 95-entry `CANONICAL_LABEL_CASING` table live once in `snapdraw-chem-core`, visible hit-testing funnels through `DrawerSession::{hit_visible_atom_at, hit_visible_bond_at}`, and `name_cache_by_molblock` is capped at `512` entries.

---

## 5. Immediate-Mode Canvas2D, `RenderCache`, and Analytic Hit Testing

To keep pointer-move responsiveness fast at 60+ FPS without a retained scene tree, SnapDraw separates **expensive topology/typography layout** from **cheap per-frame painting**:

- **Revision-Keyed [`RenderCache`](engine/drawer/src/render_cache.rs):** Recomputed lazily **only** when `(scene_revision, style_revision)` or `style.content_fingerprint()` changes—never on hover, selection changes, panning, or zooming. It builds vertex adjacency, clash-sorted heteroatom label placements, formal-charge boxes, bond endpoint clip rects, flat bond geometry slices, and `invalid_valence_atoms` (`validate_scene_valences`).
- **Ten-Pass Deterministic Painter ([`DomShell::render_now`](engine/drawer/src/dom_shell/render.rs)):** Every frame paints directly onto [`CanvasViewport`](engine/web-ui/src/canvas_viewport.rs) in fixed back-to-front order:
  1. Visual guide rectangles
  2. Selection underglow (`--accent-underglow`, e.g. `#4c518d` in Mocha for contrast against `#cdd6f4` bonds)
  3. Hover / drag underglow
  4. Persistent hypervalence error underglow (`--accent-error`)
  5. Batched styled bonds clipped to label boxes
  6. Atom labels & formal charges
  7. Reaction arrows & free text annotations
  8. Custom rotation pivot reticle
  9. Hover / bond-cycle ghost preview
  10. Marquee / lasso overlays & stereo (`R`/`S`, `E`/`Z`) badges
- **Analytic Hit Testing:** `CanvasViewport` converts pointer `(clientX, clientY)` into world coordinates via `CameraState::screen_to_world`, and `chem-core` evaluates direct geometric point-to-atom (`hit_atom`), point-to-segment (`hit_bond`), and bounding-box (`hit_text`) queries—no hidden offscreen color-picking canvas needed.
- **Shared Vector & PNG Export ([`export.rs`](engine/drawer/src/export.rs)):** SVG export and transparent light-mode PNG clipboard export read from the exact same `RenderCache` and `bond-geometry` stroke math, guaranteeing visual parity between the live canvas and exported figures.

---

## 6. Reentrancy-Safe Flush Cycle

[`SnapChemDrawer`](engine/drawer/src/drawer.rs) wraps `DrawerSession`, optional `DomShell`, and host subscriber closures in `Rc<RefCell<...>>` and enforces one exit gate, `flush_sync_and_notify(redraw)`:

1. Project DOM toolbar states, zoom readout, sidebar rows, transform pill bar, and info overlays via [`DomShell::sync`](engine/drawer/src/dom_shell/sync.rs).
2. Fulfill any pending [`OverlayRequest`](engine/drawer/src/session/types.rs).
3. Paint the Canvas2D viewport if dirty.
4. Collect queued notifications (`scene`, `theme`, `AgentEvent`), **drop all `RefCell` borrows**, and only then invoke host callbacks—preventing `BorrowMutError` panics when embedded hosts react to scene changes.

---

## 7. Two-Tier Verification

- **Tier 1 — Native Rust Headless Suite (`npm run test:rust`):** `156` unit & integration tests across the workspace exercise the full state machine, pointer gesture matrix, policy injection/fingerprints, undo/redo rollbacks, bond cycling, valence rules, fragment ownership, all 61 ring templates, and SVG/MOL/CDXML/v3 roundtrips in under 1 second with no browser required.
- **Tier 2 — Real Browser E2E (`npm run test:e2e`):** Builds the self-contained single-file `dist/index.html` with `wasm32` optimization and runs headless Chromium Playwright suites across 23 end-to-end sections verifying DOM chrome, Canvas2D pixel assertions (underglow contrast, red valence errors, dashed bond ghosts, transparent light PNG clipboard blobs), `.snapdraw` download/upload persistence, modifier click/drag parity, and spatial atom-label clearances.
