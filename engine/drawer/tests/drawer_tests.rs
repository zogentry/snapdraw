#![deny(clippy::all)]
#![forbid(unsafe_code)]

use serde_json::json;
use snapdraw_core::codec::ChemicalFormat;
use snapdraw_core::elements::cpk_color;
use snapdraw_core::experiment::{ExperimentRole, ExperimentState};
use snapdraw_core::ghs::GhsSafetyData;
use snapdraw_core::model::{
    ArrowKind, ArrowNode, AtomId, AtomNode, BondEdge, BondId, BondOrder, BondStereo, DoubleOrient,
    MoleculeId, Point, SceneSnapshot, TextNode, VisualRectNode,
};
use snapdraw_core::registries::OverlayId;
use snapdraw_core::scene::FlipAxis;
use snapdraw_drawer::session::{DrawerSession, ShapeFieldValue, ShapeStylePatch};
use snapdraw_drawer::{
    export_scene_png_svg, export_scene_svg_scoped, resolve_svg_export_scope, BondStyleName,
    DrawerOptions, ExportScope, OverlayRequest, PointerKind, SnapChemDrawer, BOND_LENGTH,
    PNG_EXPORT_STROKE_HEX,
};
use snapdraw_web_ui::ring_templates::RING_TEMPLATES;
use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

#[test]
fn blank_extend_cycle_spiro_fusion_and_drift_tolerance() {
    let drawer = SnapChemDrawer::new(DrawerOptions::default());

    // 1. Blank single click -> ethane (2 atoms, 1 bond).
    drawer.handle_pointer(
        PointerKind::Down,
        200.0,
        200.0,
        200.0,
        200.0,
        0,
        false,
        false,
    );
    drawer.handle_pointer(PointerKind::Up, 200.0, 200.0, 200.0, 200.0, 0, false, false);
    assert_eq!(drawer.scene().atoms.len(), 2);
    assert_eq!(drawer.scene().bonds.len(), 1);

    // 2. 4-pixel pointer drift on existing endpoint extends cleanly without duplicate bonds.
    let tip = drawer.scene().atoms[1].pos();
    drawer.handle_pointer(
        PointerKind::Down,
        tip.x,
        tip.y,
        tip.x,
        tip.y,
        0,
        false,
        false,
    );
    drawer.handle_pointer(
        PointerKind::Move,
        tip.x + 3.0,
        tip.y + 2.0,
        tip.x + 3.0,
        tip.y + 2.0,
        0,
        false,
        false,
    );
    drawer.handle_pointer(
        PointerKind::Up,
        tip.x + 3.0,
        tip.y + 2.0,
        tip.x + 3.0,
        tip.y + 2.0,
        0,
        false,
        false,
    );
    assert_eq!(drawer.scene().atoms.len(), 3);
    assert_eq!(drawer.scene().bonds.len(), 2);

    // 3. Bond click cycles single -> double -> triple -> single.
    let b0 = drawer.scene().bonds[0].clone();
    let a1 = drawer
        .scene()
        .atoms
        .iter()
        .find(|a| a.id == b0.a)
        .unwrap()
        .pos();
    let a2 = drawer
        .scene()
        .atoms
        .iter()
        .find(|a| a.id == b0.b)
        .unwrap()
        .pos();
    let mid = Point::new((a1.x + a2.x) * 0.5, (a1.y + a2.y) * 0.5);
    drawer.handle_pointer(
        PointerKind::Down,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
    drawer.handle_pointer(PointerKind::Up, mid.x, mid.y, mid.x, mid.y, 0, false, false);
    assert_eq!(drawer.scene().bonds[0].order.as_u8(), 2);

    // 4. Ring-6 on atom shares 1 atom (adds 5 atoms, 6 bonds in 1 undoable edit).
    drawer.set_tool("ring-6").unwrap();
    let anchor = drawer.scene().atoms[2].pos();
    drawer.handle_pointer(
        PointerKind::Move,
        anchor.x,
        anchor.y,
        anchor.x,
        anchor.y,
        0,
        false,
        false,
    );
    assert_eq!(drawer.hover_summary().mode, "spiro");
    assert_eq!(drawer.hover_summary().segment_count, 6);

    // Shift suppresses hover preview; releasing Shift restores it.
    drawer.handle_key_down("Shift", false, true, false);
    assert_eq!(drawer.hover_summary().segment_count, 0);
    drawer.handle_key_up("Shift", false);
    assert_eq!(drawer.hover_summary().segment_count, 6);

    drawer.handle_pointer(
        PointerKind::Down,
        anchor.x,
        anchor.y,
        anchor.x,
        anchor.y,
        0,
        false,
        false,
    );
    drawer.handle_pointer(
        PointerKind::Up,
        anchor.x,
        anchor.y,
        anchor.x,
        anchor.y,
        0,
        false,
        false,
    );
    assert_eq!(drawer.scene().atoms.len(), 8);
    assert_eq!(drawer.scene().bonds.len(), 8);

    // 5. Ring-5 on bond fuses sharing 2 atoms (adds 3 atoms, 4 bonds) even with 4px pointer drift.
    drawer.set_tool("ring-5").unwrap();
    let fuse_bond = drawer.scene().bonds[4].clone();
    let fa1 = drawer
        .scene()
        .atoms
        .iter()
        .find(|a| a.id == fuse_bond.a)
        .unwrap()
        .pos();
    let fa2 = drawer
        .scene()
        .atoms
        .iter()
        .find(|a| a.id == fuse_bond.b)
        .unwrap()
        .pos();
    let fmid = Point::new((fa1.x + fa2.x) * 0.5, (fa1.y + fa2.y) * 0.5);
    drawer.handle_pointer(
        PointerKind::Move,
        fmid.x,
        fmid.y,
        fmid.x,
        fmid.y,
        0,
        false,
        false,
    );
    assert_eq!(drawer.hover_summary().mode, "fused");
    drawer.handle_pointer(
        PointerKind::Down,
        fmid.x,
        fmid.y,
        fmid.x,
        fmid.y,
        0,
        false,
        false,
    );
    drawer.handle_pointer(
        PointerKind::Move,
        fmid.x + 2.5,
        fmid.y - 2.5,
        fmid.x + 2.5,
        fmid.y - 2.5,
        0,
        false,
        false,
    );
    drawer.handle_pointer(
        PointerKind::Up,
        fmid.x + 2.5,
        fmid.y - 2.5,
        fmid.x + 2.5,
        fmid.y - 2.5,
        0,
        false,
        false,
    );
    assert_eq!(drawer.scene().atoms.len(), 11);
    assert_eq!(drawer.scene().bonds.len(), 12);

    assert!(drawer.undo());
    assert_eq!(drawer.scene().atoms.len(), 8);
    assert!(drawer.redo());
    assert_eq!(drawer.scene().atoms.len(), 11);
}

#[test]
fn selection_modifiers_box_lasso_transforms_and_pivot_undo() {
    let drawer = SnapChemDrawer::new(DrawerOptions::default());
    drawer
        .execute_drawer_command("draw.ring", json!({ "sides": 6, "x": 150.0, "y": 150.0 }))
        .result
        .unwrap();
    drawer
        .execute_drawer_command("draw.ring", json!({ "sides": 4, "x": 380.0, "y": 150.0 }))
        .result
        .unwrap();
    let atoms = drawer.scene().atoms;
    let first_id = atoms[0].id;
    let second_id = atoms[6].id;

    // Shift-click selects whole fragment; Shift-click second switches; Shift-click toggles off.
    let p1 = atoms[0].pos();
    let p2 = atoms[6].pos();
    drawer.handle_pointer(PointerKind::Down, p1.x, p1.y, p1.x, p1.y, 0, true, false);
    drawer.handle_pointer(PointerKind::Up, p1.x, p1.y, p1.x, p1.y, 0, true, false);
    assert_eq!(drawer.selected_atom_ids().len(), 6);

    drawer.handle_pointer(PointerKind::Down, p2.x, p2.y, p2.x, p2.y, 0, true, false);
    drawer.handle_pointer(PointerKind::Up, p2.x, p2.y, p2.x, p2.y, 0, true, false);
    assert_eq!(drawer.selected_atom_ids().len(), 4);

    drawer.handle_pointer(PointerKind::Down, p2.x, p2.y, p2.x, p2.y, 0, true, false);
    drawer.handle_pointer(PointerKind::Up, p2.x, p2.y, p2.x, p2.y, 0, true, false);
    assert!(drawer.selected_atom_ids().is_empty());

    // Ctrl/Meta-click toggles individual atoms across fragments.
    drawer.handle_pointer(PointerKind::Down, p1.x, p1.y, p1.x, p1.y, 0, false, true);
    drawer.handle_pointer(PointerKind::Up, p1.x, p1.y, p1.x, p1.y, 0, false, true);
    drawer.handle_pointer(PointerKind::Down, p2.x, p2.y, p2.x, p2.y, 0, false, true);
    drawer.handle_pointer(PointerKind::Up, p2.x, p2.y, p2.x, p2.y, 0, false, true);
    assert_eq!(drawer.selected_atom_ids(), vec![first_id, second_id]);

    // Box selection via select tool.
    drawer.handle_key_down("Escape", false, false, false);
    assert!(drawer.selected_atom_ids().is_empty());
    drawer.set_tool("select").unwrap();
    drawer.handle_pointer(
        PointerKind::Down,
        100.0,
        100.0,
        100.0,
        100.0,
        0,
        false,
        false,
    );
    drawer.handle_pointer(
        PointerKind::Move,
        200.0,
        200.0,
        200.0,
        200.0,
        0,
        false,
        false,
    );
    drawer.handle_pointer(PointerKind::Up, 200.0, 200.0, 200.0, 200.0, 0, false, false);
    assert_eq!(drawer.selected_atom_ids().len(), 6);

    // Custom pivot rotation via keyboard '.' and undo/redo.
    let before_rot = drawer.scene().atoms[0].pos();
    assert!(drawer.handle_key_down(".", false, false, false));
    let after_rot = drawer.scene().atoms[0].pos();
    assert!((after_rot.x - before_rot.x).abs() > 0.1 || (after_rot.y - before_rot.y).abs() > 0.1);
    assert!(drawer.undo());
    assert!((drawer.scene().atoms[0].x - before_rot.x).abs() < 1e-6);

    // Lasso selection on the 4-ring.
    drawer.set_tool("lasso").unwrap();
    drawer.handle_pointer(PointerKind::Down, 320.0, 90.0, 320.0, 90.0, 0, false, false);
    drawer.handle_pointer(PointerKind::Move, 440.0, 90.0, 440.0, 90.0, 0, false, false);
    drawer.handle_pointer(
        PointerKind::Move,
        440.0,
        210.0,
        440.0,
        210.0,
        0,
        false,
        false,
    );
    drawer.handle_pointer(
        PointerKind::Move,
        320.0,
        210.0,
        320.0,
        210.0,
        0,
        false,
        false,
    );
    drawer.handle_pointer(PointerKind::Up, 320.0, 100.0, 320.0, 100.0, 0, false, false);
    assert_eq!(drawer.selected_atom_ids().len(), 4);

    // Flip, duplicate, delete, undo.
    drawer.execute_drawer_command("transform.flip", json!({ "axis": "horizontal" }));
    drawer.execute_drawer_command("transform.duplicate", json!({}));
    assert_eq!(drawer.scene().atoms.len(), 14);
    assert!(drawer.handle_key_down("Delete", false, false, false));
    assert_eq!(drawer.scene().atoms.len(), 10);
    assert!(drawer.undo());
    assert_eq!(drawer.scene().atoms.len(), 14);
    let _ = FlipAxis::Vertical;
}

#[test]
fn adamantane_ome_reverses_to_meo_on_left_vertex_and_stays_ome_on_right() {
    let drawer = SnapChemDrawer::new(DrawerOptions::default());
    let ids = drawer
        .place_ring_template("Adamantane", Some(300.0), Some(200.0))
        .unwrap();
    assert_eq!(ids.len(), 10);

    let atoms = drawer.scene().atoms;
    let left_atom = atoms.iter().min_by(|a, b| a.x.total_cmp(&b.x)).unwrap().id;
    let right_atom = atoms.iter().max_by(|a, b| a.x.total_cmp(&b.x)).unwrap().id;
    assert_ne!(left_atom, right_atom);

    drawer.apply_atom_label(left_atom, "OMe").unwrap();
    drawer.apply_atom_label(right_atom, "OMe").unwrap();

    let telemetry = drawer.label_telemetry();
    let left_lbl = telemetry
        .iter()
        .find(|l| l.atom_id == left_atom.0)
        .expect("left label telemetry");
    let right_lbl = telemetry
        .iter()
        .find(|l| l.atom_id == right_atom.0)
        .expect("right label telemetry");

    assert_eq!(left_lbl.display_text, "MeO");
    assert!(left_lbl.anchor_right);
    assert_eq!(right_lbl.display_text, "OMe");
    assert!(!right_lbl.anchor_right);

    let svg = drawer.export_svg();
    assert!(svg.contains("<svg ") && svg.contains("MeO") && svg.contains("OMe"));
}

#[test]
fn all_61_ring_templates_and_v3_export_roundtrip() {
    assert_eq!(RING_TEMPLATES.len(), 61);
    let drawer = SnapChemDrawer::new(DrawerOptions::default());
    for tpl in RING_TEMPLATES {
        drawer.clear_canvas();
        let created = drawer
            .place_ring_template(tpl.name, Some(220.0), Some(220.0))
            .unwrap();
        assert_eq!(created.len(), tpl.atoms.len(), "template {}", tpl.name);
        let v3 = drawer.export_v3().unwrap();
        let mol = drawer.export_mol();
        let smiles = drawer.export_smiles();
        assert!(mol.contains("V2000"), "V2000 missing for {}", tpl.name);
        assert!(!smiles.is_empty(), "SMILES empty for {}", tpl.name);

        let reimported = SnapChemDrawer::new(DrawerOptions::default());
        reimported.import_v3(&v3).unwrap();
        assert_eq!(reimported.scene().atoms.len(), tpl.atoms.len());
    }
}

#[test]
fn ethane_120mg_to_propane_stoichiometry_and_reentrant_callback_safety() {
    let drawer = SnapChemDrawer::new(DrawerOptions::default());
    let exp = Rc::new(std::cell::RefCell::new(ExperimentState::new()));
    let cb_calls = Rc::new(Cell::new(0usize));

    // Verify host callback can safely query drawer APIs during on_scene_change without RefCell panic.
    let drawer_clone = drawer.clone();
    let exp_clone = Rc::clone(&exp);
    let cb_clone = Rc::clone(&cb_calls);
    drawer.on_scene_change(move |_| {
        cb_clone.set(cb_clone.get() + 1);
        let syncs = drawer_clone.experiment_molecule_syncs();
        exp_clone.borrow_mut().sync_page("page-1", &syncs).unwrap();
        let mut roles = BTreeMap::new();
        for row in exp_clone.borrow().rows("page-1").unwrap() {
            roles.insert(row.id.0.clone(), row.role.as_str().to_owned());
        }
        drawer_clone.set_molecule_roles(roles);
    });

    // Draw ethane.
    drawer.handle_pointer(
        PointerKind::Down,
        200.0,
        200.0,
        200.0,
        200.0,
        0,
        false,
        false,
    );
    drawer.handle_pointer(PointerKind::Up, 200.0, 200.0, 200.0, 200.0, 0, false, false);
    assert!(cb_calls.get() >= 1);

    let mol_id = drawer.fragment_summaries()[0].id.clone();
    {
        let mut st = exp.borrow_mut();
        st.set_role("page-1", &mol_id, ExperimentRole::Starting)
            .unwrap();
        st.set_weighed_mass_str("page-1", &mol_id, "120").unwrap();
    }
    let ethane_row = exp.borrow().rows("page-1").unwrap()[0].clone();
    assert_eq!(ethane_row.formula, "C2H6");
    assert_eq!(ethane_row.formatted_mass_mg.as_deref(), Some("120"));
    assert_eq!(ethane_row.formatted_mmol.as_deref(), Some("3.991"));

    // Extend ethane -> propane: same molecule ID, role, mass 120 mg, MW ~ 44.097, mmol ~ 2.721.
    let tip = drawer.scene().atoms[1].pos();
    drawer.handle_pointer(
        PointerKind::Down,
        tip.x,
        tip.y,
        tip.x,
        tip.y,
        0,
        false,
        false,
    );
    drawer.handle_pointer(PointerKind::Up, tip.x, tip.y, tip.x, tip.y, 0, false, false);

    let propane_row = exp.borrow().rows("page-1").unwrap()[0].clone();
    assert_eq!(propane_row.id, mol_id);
    assert_eq!(propane_row.role, ExperimentRole::Starting);
    assert_eq!(propane_row.formula, "C3H8");
    assert_eq!(propane_row.formatted_mass_mg.as_deref(), Some("120"));
    assert_eq!(propane_row.formatted_mmol.as_deref(), Some("2.721"));

    // Undo restores ethane row values cleanly.
    assert!(drawer.undo());
    let undone_row = exp.borrow().rows("page-1").unwrap()[0].clone();
    assert_eq!(undone_row.formula, "C2H6");
    assert_eq!(undone_row.formatted_mmol.as_deref(), Some("3.991"));
}

#[test]
fn commands_themes_overlays_benchmarks_and_bond_styles() {
    let drawer = SnapChemDrawer::new(DrawerOptions::default());
    let manifest = drawer.drawer_manifest();
    assert_eq!(manifest.templates.len(), 61);
    assert!(manifest.commands.iter().any(|c| c.id == "draw.template"));

    drawer.set_theme("mocha").unwrap();
    assert_eq!(drawer.active_theme().id, "mocha");
    assert!(drawer.active_theme().is_dark);

    drawer.load_benchmark_grid(12);
    assert_eq!(drawer.scene().atoms.len(), 72);
    assert_eq!(drawer.scene().bonds.len(), 72);
    drawer.pan_and_render(25.0, -15.0);
    assert_eq!(drawer.drawer_snapshot().viewport.pan_x, 25.0);

    drawer.open_element_picker();
    assert!(
        drawer
            .drawer_snapshot()
            .overlays
            .iter()
            .find(|o| o.id == OverlayId::ElementPicker)
            .unwrap()
            .open
    );
    drawer.close_all_overlays();
    assert!(
        !drawer
            .drawer_snapshot()
            .overlays
            .iter()
            .find(|o| o.id == OverlayId::ElementPicker)
            .unwrap()
            .open
    );

    let first_bond = drawer.scene().bonds[0].id;
    drawer
        .set_bond_style(first_bond, BondStyleName::Wedge)
        .unwrap();
    let snap = drawer.drawer_snapshot();
    assert_eq!(snap.bonds[0].stereo, 1);

    let first_atom = AtomId(snap.atoms[0].id);
    assert_eq!(drawer.increment_atom_charge(first_atom, 1).unwrap(), 1);
    assert_eq!(drawer.increment_atom_charge(first_atom, -2).unwrap(), -1);
    let _ = BOND_LENGTH;
}

#[test]
fn split_and_merge_retain_larger_fragment_ownership_and_undo() {
    let drawer = SnapChemDrawer::new(DrawerOptions::default());
    let exp = Rc::new(std::cell::RefCell::new(ExperimentState::new()));

    let drawer_clone = drawer.clone();
    let exp_clone = Rc::clone(&exp);
    drawer.on_scene_change(move |_| {
        let syncs = drawer_clone.experiment_molecule_syncs();
        exp_clone.borrow_mut().sync_page("page-1", &syncs).unwrap();
    });

    // Draw propane (3 carbons, 2 bonds).
    drawer
        .execute_drawer_command("draw.chain", json!({ "length": 2, "x": 150.0, "y": 150.0 }))
        .result
        .unwrap();
    let orig_id = drawer.fragment_summaries()[0].id.clone();
    {
        let mut st = exp.borrow_mut();
        st.set_role("page-1", &orig_id, ExperimentRole::Starting)
            .unwrap();
        st.set_weighed_mass_str("page-1", &orig_id, "120").unwrap();
    }

    // Add a 4th carbon attached to atom 0 so one side has 2 atoms and one side has 2 atoms,
    // then add a 5th carbon on atom 0 so side A has 3 heavy atoms vs side B 1 heavy atom.
    let a0 = drawer.scene().atoms[0].id;
    let a2 = drawer.scene().atoms[2].id;
    drawer
        .execute_drawer_command(
            "draw.chain",
            json!({ "fromAtomId": a0.0, "length": 1, "angleDeg": 180.0 }),
        )
        .result
        .unwrap();
    let a3 = drawer.scene().atoms[3].id;
    drawer
        .execute_drawer_command(
            "draw.chain",
            json!({ "fromAtomId": a3.0, "length": 1, "angleDeg": -120.0 }),
        )
        .result
        .unwrap();
    assert_eq!(drawer.scene().atoms.len(), 5);

    // Erase the bond touching a2 -> splits into larger 4-atom fragment + fresh 1-atom CH4 fragment.
    let bond_to_a2 = drawer
        .scene()
        .bonds
        .iter()
        .find(|b| b.a == a2 || b.b == a2)
        .unwrap()
        .clone();
    let p_mid = {
        let atoms = drawer.scene().atoms;
        let u = atoms.iter().find(|a| a.id == bond_to_a2.a).unwrap().pos();
        let v = atoms.iter().find(|a| a.id == bond_to_a2.b).unwrap().pos();
        Point::new((u.x + v.x) * 0.5, (u.y + v.y) * 0.5)
    };
    drawer.set_tool("eraser").unwrap();
    drawer.handle_pointer(
        PointerKind::Down,
        p_mid.x,
        p_mid.y,
        p_mid.x,
        p_mid.y,
        0,
        false,
        false,
    );
    drawer.handle_pointer(
        PointerKind::Up,
        p_mid.x,
        p_mid.y,
        p_mid.x,
        p_mid.y,
        0,
        false,
        false,
    );

    let rows_after_split = exp.borrow().rows("page-1").unwrap();
    assert_eq!(rows_after_split.len(), 2);
    let kept = rows_after_split.iter().find(|r| r.id == orig_id).unwrap();
    assert_eq!(kept.role, ExperimentRole::Starting);
    assert_eq!(kept.formatted_mass_mg.as_deref(), Some("120"));
    let fresh = rows_after_split.iter().find(|r| r.id != orig_id).unwrap();
    assert_eq!(fresh.role, ExperimentRole::Unassigned);
    assert_eq!(fresh.formatted_mass_mg, None);

    // Undo restores single 5-carbon Starting row.
    assert!(drawer.undo());
    let restored = exp.borrow().rows("page-1").unwrap();
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].id, orig_id);
    assert_eq!(restored[0].role, ExperimentRole::Starting);
    assert_eq!(restored[0].formatted_mass_mg.as_deref(), Some("120"));
}

#[test]
fn free_text_annotation_create_edit_drag_select_delete_and_commands() {
    let drawer = SnapChemDrawer::new(DrawerOptions::default());

    // 1. draw.text command creates a TextNode in 1 undoable edit and populates AgentSnapshot.texts
    let created = drawer.execute_drawer_command(
        "draw.text",
        json!({ "content": "THF, 60 °C", "x": 220.0, "y": 140.0, "fontSize": 16.0 }),
    );
    assert!(created.ok, "{:?}", created.error);
    let tid = created.result.as_ref().unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(drawer.scene().texts.len(), 1);
    assert_eq!(drawer.drawer_snapshot().texts.len(), 1);
    assert_eq!(drawer.drawer_snapshot().texts[0].content, "THF, 60 °C");

    // RenderCache builds PlacedTextBox metrics for hit-testing and SVG export
    drawer.render_now();
    let svg = drawer.export_svg();
    assert!(svg.contains("THF, 60 °C"));

    // 2. Edit via text.update in 1 undoable edit
    let edited = drawer.execute_drawer_command(
        "text.update",
        json!({ "id": tid, "content": "Pd(OAc)2, 12 h" }),
    );
    assert!(edited.ok);
    assert_eq!(drawer.scene().texts[0].content, "Pd(OAc)2, 12 h");

    // 3. Drag text with tool = "text" -> single undoable move
    drawer.set_tool("text").unwrap();
    drawer.handle_pointer(
        PointerKind::Down,
        224.0,
        146.0,
        224.0,
        146.0,
        0,
        false,
        false,
    );
    drawer.handle_pointer(
        PointerKind::Move,
        264.0,
        176.0,
        264.0,
        176.0,
        0,
        false,
        false,
    );
    drawer.handle_pointer(PointerKind::Up, 264.0, 176.0, 264.0, 176.0, 0, false, false);
    assert!((drawer.scene().texts[0].x - 260.0).abs() < 1e-6);
    assert!((drawer.scene().texts[0].y - 170.0).abs() < 1e-6);

    // 4. Undo drag -> restores (220, 140); Undo edit -> restores "THF, 60 °C"; Undo create -> empty
    assert!(drawer.undo());
    assert!((drawer.scene().texts[0].x - 220.0).abs() < 1e-6);
    assert!(drawer.undo());
    assert_eq!(drawer.scene().texts[0].content, "THF, 60 °C");
    assert!(drawer.undo());
    assert!(drawer.scene().texts.is_empty());
    assert!(drawer.redo());
    assert_eq!(drawer.scene().texts.len(), 1);

    // 5. Box select encloses text and Delete key removes it in 1 undoable edit
    drawer.set_tool("select").unwrap();
    drawer.handle_pointer(
        PointerKind::Down,
        180.0,
        110.0,
        180.0,
        110.0,
        0,
        false,
        false,
    );
    drawer.handle_pointer(
        PointerKind::Move,
        360.0,
        210.0,
        360.0,
        210.0,
        0,
        false,
        false,
    );
    drawer.handle_pointer(PointerKind::Up, 360.0, 210.0, 360.0, 210.0, 0, false, false);
    assert!(drawer.handle_key_down("Delete", false, false, false));
    assert!(drawer.scene().texts.is_empty());
    assert!(drawer.undo());
    assert_eq!(drawer.scene().texts.len(), 1);

    // 6. Eraser click deletes text in 1 undoable edit
    drawer.set_tool("eraser").unwrap();
    drawer.handle_pointer(
        PointerKind::Down,
        224.0,
        146.0,
        224.0,
        146.0,
        0,
        false,
        false,
    );
    drawer.handle_pointer(PointerKind::Up, 224.0, 146.0, 224.0, 146.0, 0, false, false);
    assert!(drawer.scene().texts.is_empty());
    assert!(drawer.undo());
    assert_eq!(drawer.scene().texts.len(), 1);

    // 7. text.delete command
    let del = drawer.execute_drawer_command("text.delete", json!({ "id": tid }));
    assert!(del.ok);
    assert!(drawer.scene().texts.is_empty());

    // 8. Manifest advertises draw.text, text.update, text.delete, and 't' keybinding
    let manifest = drawer.drawer_manifest();
    assert!(manifest.commands.iter().any(|c| c.id == "draw.text"));
    assert!(manifest.commands.iter().any(|c| c.id == "text.update"));
    assert!(manifest.commands.iter().any(|c| c.id == "text.delete"));
    assert!(manifest.keybindings.iter().any(|k| k.chord == "t"));
}

#[test]
fn ghs_safety_derivation_fragment_summaries_and_agent_snapshot() {
    let drawer = SnapChemDrawer::new(DrawerOptions::default());

    // Benzene placed via draw.ring -> automatically derives GHS02, GHS07, GHS08
    let res = drawer.execute_drawer_command(
        "draw.ring",
        json!({ "sides": 6, "aromatic": true, "x": 180.0, "y": 160.0 }),
    );
    assert!(res.ok);
    let sums = drawer.fragment_summaries();
    assert_eq!(sums.len(), 1);
    assert_eq!(sums[0].ghs_labels, vec!["GHS02", "GHS07", "GHS08"]);
    assert_eq!(sums[0].ghs_signal_word.as_deref(), Some("Danger"));

    // AgentSnapshot surfaces GHS metadata on molecules
    let snap = drawer.drawer_snapshot();
    assert_eq!(
        snap.molecules[0].ghs_labels,
        vec!["GHS02", "GHS07", "GHS08"]
    );

    // Explicit molecule.setSafety overrides H-codes / GHS labels (undoable + v3 round-trip)
    let mol_id = sums[0].id.0.clone();
    let safety_cmd = drawer.execute_drawer_command(
        "molecule.setSafety",
        json!({
            "moleculeId": mol_id,
            "hCodes": ["H301", "H410"],
        }),
    );
    assert!(safety_cmd.ok, "{:?}", safety_cmd.error);
    let updated_snap = drawer.drawer_snapshot();
    assert_eq!(updated_snap.molecules[0].ghs_labels, vec!["GHS06", "GHS09"]);
    assert_eq!(updated_snap.molecules[0].h_codes, vec!["H301", "H410"]);

    let v3 = drawer.export_v3().unwrap();
    let drawer2 = SnapChemDrawer::new(DrawerOptions::default());
    drawer2.import_v3(&v3).unwrap();
    assert_eq!(
        drawer2.drawer_snapshot().molecules[0].ghs_labels,
        vec!["GHS06", "GHS09"]
    );

    assert!(drawer.undo());
    assert_eq!(
        drawer.drawer_snapshot().molecules[0].ghs_labels,
        vec!["GHS02", "GHS07", "GHS08"]
    );
}

#[test]
fn cdxml_and_multi_molecule_sdf_export_and_commands() {
    let drawer = SnapChemDrawer::new(DrawerOptions::default());

    // Two molecules + wedge stereo + charge + isotope + arrow + text
    drawer
        .execute_drawer_command(
            "draw.ring",
            json!({ "sides": 6, "aromatic": true, "x": 140.0, "y": 140.0 }),
        )
        .result
        .unwrap();
    let bond1 = drawer.scene().bonds[0].id;
    drawer.set_bond_style(bond1, BondStyleName::Wedge).unwrap();
    let atom1 = drawer.scene().atoms[0].id;
    drawer.increment_atom_charge(atom1, 1).unwrap();
    drawer.apply_atom_label(atom1, "D").unwrap();

    // Second molecule offset to the right
    drawer
        .execute_drawer_command("draw.chain", json!({ "length": 2, "x": 360.0, "y": 140.0 }))
        .result
        .unwrap();

    // Reaction arrow + text annotation
    drawer.set_tool("arrow").unwrap();
    drawer.handle_pointer(
        PointerKind::Down,
        220.0,
        140.0,
        220.0,
        140.0,
        0,
        false,
        false,
    );
    drawer.handle_pointer(PointerKind::Up, 220.0, 140.0, 220.0, 140.0, 0, false, false);
    drawer
        .commit_new_text(240.0, 115.0, "rt, 12 h & <cat>")
        .unwrap();

    // CDXML export checks
    let cdxml = drawer.export_cdxml().unwrap();
    assert!(cdxml.contains(
        "<!DOCTYPE CDXML SYSTEM \"https://static.chemistry.revvitycloud.com/cdxml/CDXML.dtd\">"
    ));
    assert!(cdxml.contains("<CDXML CreationProgram=\"SnapDraw\""));
    assert!(cdxml.contains("<fragment "));
    assert!(cdxml.contains("Display=\"WedgeBegin\""));
    assert!(cdxml.contains("Isotope=\"2\""));
    assert!(cdxml.contains("<t "));
    assert!(cdxml.contains("rt, 12 h &amp; &lt;cat&gt;"));
    assert!(cdxml.contains("<arrow "));
    assert!(cdxml.contains("ArrowheadHead=\"Full\""));

    // io.exportCdxml command
    let cdxml_cmd = drawer.execute_drawer_command("io.exportCdxml", json!({}));
    assert!(cdxml_cmd.ok);
    assert_eq!(cdxml_cmd.result.unwrap().as_str().unwrap(), cdxml);

    // Multi-molecule SDF export checks
    let sdf = drawer.export_sdf();
    assert_eq!(sdf.matches("$$$$").count(), 2);
    assert_eq!(sdf.matches("> <Formula>").count(), 2);
    assert_eq!(sdf.matches("> <MolecularWeight>").count(), 2);
    assert_eq!(sdf.matches("> <SMILES>").count(), 2);
    assert_eq!(sdf.matches("> <SNAPCHEM_OFFSET_X>").count(), 2);
    assert_eq!(sdf.matches("> <SNAPCHEM_OFFSET_Y>").count(), 2);
    assert_eq!(sdf.matches("M  END").count(), 2);
    assert!(sdf.contains("CCC"));

    // Single-molecule filter for io.exportSdf
    let first_mol = drawer.fragment_summaries()[0].id.0.clone();
    let single_sdf_cmd =
        drawer.execute_drawer_command("io.exportSdf", json!({ "moleculeId": first_mol }));
    assert!(single_sdf_cmd.ok);
    let single_sdf = single_sdf_cmd.result.unwrap().as_str().unwrap().to_owned();
    assert_eq!(single_sdf.matches("$$$$").count(), 1);
}

#[test]
fn interaction_fsm_escape_and_cancel_revert_selection_drag_text_drag_and_rotate() {
    use snapdraw_drawer::DrawerSession;

    let drawer = SnapChemDrawer::new(DrawerOptions::default());
    drawer
        .execute_drawer_command("draw.chain", json!({ "length": 2, "x": 120.0, "y": 140.0 }))
        .result
        .unwrap();
    let tid = drawer.commit_new_text(220.0, 140.0, "note").unwrap();
    assert_eq!(drawer.scene().atoms.len(), 3);

    let atom0 = drawer.scene().atoms[0].clone();
    drawer.set_tool("select").unwrap();
    drawer.select_atoms(&[atom0.id]);
    assert_eq!(drawer.selected_atom_ids(), vec![atom0.id]);

    // Begin selection drag, move past threshold (> 4 px), then press Escape -> must revert coords
    // without pushing a bogus undo step.
    let undo_before = drawer.undo_depth();
    drawer.handle_pointer(
        PointerKind::Down,
        atom0.x,
        atom0.y,
        atom0.x,
        atom0.y,
        0,
        false,
        false,
    );
    drawer.handle_pointer(
        PointerKind::Move,
        atom0.x + 25.0,
        atom0.y + 15.0,
        atom0.x + 25.0,
        atom0.y + 15.0,
        0,
        false,
        false,
    );
    assert!((drawer.scene().atoms[0].x - (atom0.x + 25.0)).abs() < 1e-6);
    assert!(drawer.handle_key_down("Escape", false, false, false));
    assert_eq!(drawer.undo_depth(), undo_before);
    assert!((drawer.scene().atoms[0].x - atom0.x).abs() < 1e-6);
    assert!((drawer.scene().atoms[0].y - atom0.y).abs() < 1e-6);

    // TextDrag cancelled by PointerKind::Cancel reverts moved text without pushing history.
    drawer.set_tool("text").unwrap();
    let undo_text_before = drawer.undo_depth();
    drawer.handle_pointer(
        PointerKind::Down,
        224.0,
        140.0,
        224.0,
        140.0,
        0,
        false,
        false,
    );
    drawer.handle_pointer(
        PointerKind::Move,
        274.0,
        190.0,
        274.0,
        190.0,
        0,
        false,
        false,
    );
    assert!((drawer.scene().texts[0].x - 270.0).abs() < 1e-6);
    drawer.handle_pointer(
        PointerKind::Cancel,
        274.0,
        190.0,
        274.0,
        190.0,
        0,
        false,
        false,
    );
    assert_eq!(drawer.undo_depth(), undo_text_before);
    assert!((drawer.scene().texts[0].x - 220.0).abs() < 1e-6);
    assert!((drawer.scene().texts[0].y - 140.0).abs() < 1e-6);
    let _ = tid;

    // Direct DrawerSession InteractionState FSM transitions: Rotating + Escape, Marquee -> Panning.
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 2, "x": 120.0, "y": 140.0 }),
    )
    .result
    .unwrap();
    let sess_atom0 = sess.scene.atoms[0].clone();
    sess.select_all();
    assert!(sess.start_rotate_session());
    sess.step_rotate_session(45.0);
    assert_eq!(sess.interaction.kind_name(), "rotating");
    assert!(sess.handle_key_down("Escape", false, false, false));
    assert!(sess.interaction.is_idle());
    assert!((sess.scene.atoms[0].x - sess_atom0.x).abs() < 1e-6);

    sess.set_tool("select").unwrap();
    sess.handle_pointer(PointerKind::Down, 10.0, 10.0, 10.0, 10.0, 0, false, false);
    assert!(sess.interaction.marquee_rect().is_some());
    sess.handle_pointer(PointerKind::Down, 12.0, 12.0, 12.0, 12.0, 1, false, false);
    assert!(sess.interaction.is_panning());
    assert!(sess.interaction.marquee_rect().is_none());
}

#[test]
fn drawer_codec_registry_lists_builtin_and_custom_codecs() {
    use snapdraw_core::model::{AtomId, AtomNode, MoleculeId, SceneSnapshot};
    use snapdraw_core::{
        ChemicalCodec, ChemicalFormat, CodecCapabilities, CodecDescriptor, CoreError, EncodeOptions,
    };
    use std::sync::Arc;

    struct MiniSmiCodec;
    impl ChemicalCodec for MiniSmiCodec {
        fn descriptor(&self) -> CodecDescriptor {
            CodecDescriptor {
                format: ChemicalFormat::CxSmiles,
                label: "Custom CXSMILES".to_owned(),
                extension: "cxsmiles".to_owned(),
                mime_type: "chemical/x-daylight-smiles".to_owned(),
                capabilities: CodecCapabilities {
                    can_decode: true,
                    can_encode: false,
                },
            }
        }

        fn decode(&self, input: &str) -> Result<SceneSnapshot, CoreError> {
            if input.trim() == "O" {
                let mut s = SceneSnapshot::empty();
                s.atoms = vec![AtomNode {
                    id: AtomId(1),
                    x: 150.0,
                    y: 150.0,
                    element: "O".to_owned(),
                    label: Some("O".to_owned()),
                    charge: 0,
                    isotope: None,
                    molecule_id: MoleculeId::new("mol-1"),
                }];
                Ok(s)
            } else {
                Err(CoreError::InvalidInput("unsupported".to_owned()))
            }
        }
    }

    let drawer = SnapChemDrawer::new(DrawerOptions::default());
    let formats: Vec<ChemicalFormat> = drawer.codecs().iter().map(|c| c.format).collect();
    assert_eq!(formats.len(), 6);
    for expected in [
        ChemicalFormat::SnapDrawV3,
        ChemicalFormat::MolV2000,
        ChemicalFormat::Sdf,
        ChemicalFormat::Cdxml,
        ChemicalFormat::Smiles,
        ChemicalFormat::Svg,
    ] {
        assert!(formats.contains(&expected));
    }

    drawer
        .execute_drawer_command("draw.chain", json!({ "length": 3, "x": 100.0, "y": 100.0 }))
        .result
        .unwrap();
    let smiles = drawer
        .export_format(ChemicalFormat::Smiles, EncodeOptions::default())
        .unwrap();
    assert_eq!(smiles, "CCCC");
    let v3 = drawer
        .export_format(ChemicalFormat::SnapDrawV3, EncodeOptions::default())
        .unwrap();
    assert!(v3.contains("\"version\""));
    let svg = drawer
        .export_format(ChemicalFormat::Svg, EncodeOptions::default())
        .unwrap();
    assert!(svg.contains("<svg"));
    assert!(drawer
        .export_format(ChemicalFormat::Cdxml, EncodeOptions::default())
        .unwrap()
        .contains("<CDXML"));
    assert!(drawer
        .export_format(ChemicalFormat::MolV2000, EncodeOptions::default())
        .unwrap()
        .contains("V2000"));
    assert!(drawer
        .export_format(ChemicalFormat::Sdf, EncodeOptions::default())
        .unwrap()
        .contains("$$$$"));

    drawer.register_codec(Arc::new(MiniSmiCodec));
    assert_eq!(drawer.codecs().len(), 7);
    drawer.import_format(ChemicalFormat::CxSmiles, "O").unwrap();
    assert_eq!(drawer.scene().atoms.len(), 1);
    assert_eq!(drawer.scene().atoms[0].element, "O");
}

#[test]
fn wave7_decoders_clipboard_clean2d_stereo_zoom_and_help_commands() {
    use snapdraw_core::codec::ChemicalFormat;
    let drawer = SnapChemDrawer::new(DrawerOptions::default());

    // 1. Registered decoders advertise can_decode = true (except SVG vector output)
    for desc in drawer.codecs() {
        let expect_decode = !matches!(desc.format, ChemicalFormat::Svg);
        assert_eq!(
            desc.capabilities.can_decode, expect_decode,
            "unexpected can_decode on {:?}",
            desc.format
        );
    }
    assert!(drawer.show_stereo_labels());
    assert!(!drawer.show_role_badges()); // Standalone defaults role badges off
    assert!(!drawer.help_open());

    let nb_drawer = SnapChemDrawer::new(DrawerOptions {
        mode: snapdraw_core::registries::AppMode::Notebook,
        ..DrawerOptions::default()
    });
    assert!(nb_drawer.show_role_badges());
    assert!(nb_drawer.show_stereo_labels());

    // 2. SMILES -> MOL V2000 -> CDXML -> SDF round-trip & auto-import
    let r_smi = drawer.execute_drawer_command(
        "io.importSmiles",
        json!({ "smiles": "Cn1cnc2c1c(=O)n(C)c(=O)n2C" }),
    );
    assert!(r_smi.ok);
    assert_eq!(drawer.scene().atoms.len(), 14);
    let mol_out = drawer.export_mol();
    let cdxml_out = drawer.export_cdxml().unwrap();
    let sdf_out = drawer.export_sdf();

    // Auto-import CDXML (replaces when replace = true)
    let (fmt_cdxml, cdxml_ids) = drawer.import_text_auto(&cdxml_out, None, true).unwrap();
    assert_eq!(fmt_cdxml, ChemicalFormat::Cdxml);
    assert_eq!(cdxml_ids.len(), 14);

    // Auto-import MOL (merges side-by-side when replace = false)
    let (fmt_mol, mol_ids) = drawer
        .import_text_auto(&mol_out, Some("caffeine.mol"), false)
        .unwrap();
    assert_eq!(fmt_mol, ChemicalFormat::MolV2000);
    assert_eq!(mol_ids.len(), 14);
    assert_eq!(drawer.scene().atoms.len(), 28);

    // Auto-import multi-record SDF (2 molecules = 28 atoms) replaces cleanly
    let sdf_two = drawer.export_sdf();
    let (fmt_sdf, sdf_ids) = drawer.import_text_auto(&sdf_two, None, true).unwrap();
    assert_eq!(fmt_sdf, ChemicalFormat::Sdf);
    assert_eq!(sdf_ids.len(), 28);
    assert!(!sdf_out.is_empty());

    // 3. Copy / Cut / Paste + Undo restoration
    drawer.clear_canvas();
    let (fmt_bz, bz_ids) = drawer.import_text_auto("c1ccccc1", None, true).unwrap();
    assert_eq!(fmt_bz, ChemicalFormat::Smiles);
    assert_eq!(bz_ids.len(), 6);

    drawer.select_atoms(&bz_ids);
    assert!(drawer.execute_drawer_command("edit.copy", json!({})).ok);
    let paste_res = drawer.execute_drawer_command("edit.paste", json!({}));
    assert!(paste_res.ok);
    assert_eq!(drawer.scene().atoms.len(), 12);

    // Select first benzene ring and Cut (1 undoable step), then Undo to restore it
    drawer.select_atoms(&bz_ids);
    assert!(drawer.execute_drawer_command("edit.cut", json!({})).ok);
    assert_eq!(drawer.scene().atoms.len(), 6);
    assert!(drawer.undo());
    assert_eq!(drawer.scene().atoms.len(), 12);

    // Keyboard Ctrl+C / Ctrl+X / Ctrl+V
    drawer.select_atoms(&bz_ids);
    assert!(drawer.handle_key_down("c", true, false, false));
    assert!(drawer.handle_key_down("v", true, false, false));
    assert_eq!(drawer.scene().atoms.len(), 18);

    // 4. Clean 2D normalizes distorted fragment and Undo restores original coordinates
    drawer.clear_canvas();
    let _ = drawer.import_text_auto("c1ccccc1", None, true).unwrap();
    let mut distorted = drawer.scene();
    let orig_x0 = distorted.atoms[0].x;
    distorted.atoms[0].x += 40.0;
    distorted.atoms[1].y -= 25.0;
    let distorted_json = snapdraw_core::model::scene_to_v3_json(&distorted).unwrap();
    drawer.import_v3(&distorted_json).unwrap();
    let clean_res = drawer.execute_drawer_command("transform.cleanup", json!({}));
    assert!(clean_res.ok);
    let cleaned_scene = drawer.scene();
    for b in &cleaned_scene.bonds {
        let a1 = cleaned_scene.atoms.iter().find(|a| a.id == b.a).unwrap();
        let a2 = cleaned_scene.atoms.iter().find(|a| a.id == b.b).unwrap();
        let len = (a1.x - a2.x).hypot(a1.y - a2.y);
        assert!((len - 27.0).abs() < 1.5, "got cleaned len {len}");
    }
    assert!(drawer.undo());
    assert!((drawer.scene().atoms[0].x - (orig_x0 + 40.0)).abs() < 1e-4);

    // 5. Stereo perception & view.setStereoLabels + view.setRoleBadges + Zoom HUD + Help modal
    drawer.clear_canvas();
    let chiral_res =
        drawer.execute_drawer_command("io.importSmiles", json!({ "smiles": "C/C=C/C" }));
    assert!(chiral_res.ok);
    assert!(drawer.show_stereo_labels());
    let st_off = drawer.execute_drawer_command("view.setStereoLabels", json!({ "enabled": false }));
    assert!(st_off.ok);
    assert!(!drawer.show_stereo_labels());
    let st_res = drawer.execute_drawer_command("view.setStereoLabels", json!({ "enabled": true }));
    assert!(st_res.ok);
    assert!(drawer.show_stereo_labels());
    let anns = drawer.stereo_annotations();
    assert_eq!(anns.len(), 1);
    assert_eq!(anns[0].label, "(E)");

    let rb_res = drawer.execute_drawer_command("view.setRoleBadges", json!({ "enabled": true }));
    assert!(rb_res.ok);
    assert!(drawer.show_role_badges());

    assert_eq!(drawer.zoom_percent(), 100);
    assert!(drawer.execute_drawer_command("view.zoomIn", json!({})).ok);
    assert_eq!(drawer.zoom_percent(), 125);
    assert!(drawer.execute_drawer_command("view.zoomOut", json!({})).ok);
    assert_eq!(drawer.zoom_percent(), 100);
    assert!(drawer.execute_drawer_command("view.zoomFit", json!({})).ok);
    assert!(
        drawer
            .execute_drawer_command("view.zoomReset", json!({}))
            .ok
    );
    assert_eq!(drawer.zoom_percent(), 100);

    // Help modal `?` and `Escape`
    assert!(drawer.handle_key_down("?", false, false, false));
    assert!(drawer.help_open());
    assert!(drawer.handle_key_down("Escape", false, false, false));
    assert!(!drawer.help_open());
    assert!(
        drawer
            .execute_drawer_command("overlay.toggleHelp", json!({ "open": true }))
            .ok
    );
    assert!(drawer.help_open());
}

#[test]
fn wave8_settings_counterions_arrow_limit_help_search_and_tour() {
    let drawer = SnapChemDrawer::new(DrawerOptions::default());

    // 1. SnapChem 0.33.1 style defaults, clamping, and reset
    let initial = drawer.execute_drawer_command("settings.get", json!({}));
    assert!(initial.ok);
    let style0 = &initial.result.as_ref().unwrap()["style"];
    assert!((style0["atomFontSizePx"].as_f64().unwrap() - 15.6).abs() < 1e-6);
    assert!((style0["labelClearancePx"].as_f64().unwrap() - 2.6).abs() < 1e-6);
    assert_eq!(style0["labelWeight"].as_u64().unwrap(), 600);
    assert!(style0["useCpkColors"].as_bool().unwrap());
    assert!((style0["bondThicknessPx"].as_f64().unwrap() - 2.2).abs() < 1e-6);
    assert!((style0["bondSpacingPx"].as_f64().unwrap() - 6.0).abs() < 1e-6);
    assert!((style0["bondWedgePx"].as_f64().unwrap() - 5.0).abs() < 1e-6);
    assert!((style0["doubleBondShortening"].as_f64().unwrap() - 0.35).abs() < 1e-6);
    assert!((style0["bondLengthPx"].as_f64().unwrap() - 27.0).abs() < 1e-6);
    assert!((style0["arrowLengthPx"].as_f64().unwrap() - 65.0).abs() < 1e-6);
    assert_eq!(style0["arrowHeadSize"].as_str().unwrap(), "small");

    let updated = drawer.execute_drawer_command(
        "settings.update",
        json!({
            "atomFontSizePx": 999.0,
            "labelClearancePx": 3.4,
            "bondLengthPx": 5.0,
            "arrowLengthPx": 140.0,
            "arrowHeadSize": "large",
            "useCpkColors": false,
        }),
    );
    assert!(updated.ok);
    let st1 = &updated.result.as_ref().unwrap()["style"];
    assert!((st1["atomFontSizePx"].as_f64().unwrap() - 24.0).abs() < 1e-6);
    assert!((st1["labelClearancePx"].as_f64().unwrap() - 3.4).abs() < 1e-6);
    assert!((st1["bondLengthPx"].as_f64().unwrap() - 15.0).abs() < 1e-6);
    assert!((st1["arrowLengthPx"].as_f64().unwrap() - 140.0).abs() < 1e-6);
    assert_eq!(st1["arrowHeadSize"].as_str().unwrap(), "large");
    assert!(!st1["useCpkColors"].as_bool().unwrap());
    drawer.render_now();

    let reset = drawer.execute_drawer_command("settings.reset", json!({}));
    assert!(reset.ok);
    let st_rst = &reset.result.as_ref().unwrap()["style"];
    assert!((st_rst["atomFontSizePx"].as_f64().unwrap() - 15.6).abs() < 1e-6);
    assert!((st_rst["bondLengthPx"].as_f64().unwrap() - 27.0).abs() < 1e-6);
    assert!(st_rst["useCpkColors"].as_bool().unwrap());

    // 2. Ionic counterion cycling on N atom + single Undo rollback
    let chain = drawer
        .execute_drawer_command("draw.chain", json!({ "length": 1, "x": 150.0, "y": 150.0 }))
        .result
        .unwrap();
    let atom_id = chain["createdAtomIds"][0].as_u64().unwrap();
    assert!(drawer.apply_atom_label(AtomId(atom_id), "N").is_ok());
    let before_count = drawer.scene().atoms.len();

    let expected_cycle = [
        ("Cl-", "Cl", -1_i64, 1_i32),
        ("Br-", "Br", -1_i64, 1_i32),
        ("I-", "I", -1_i64, 1_i32),
        ("Li+", "Li", 1_i64, -1_i32),
        ("Na+", "Na", 1_i64, -1_i32),
        ("K+", "K", 1_i64, -1_i32),
        ("Cl-", "Cl", -1_i64, 1_i32),
    ];
    for (exp_key, exp_sym, exp_charge, exp_parent_charge) in expected_cycle {
        let cyc =
            drawer.execute_drawer_command("atom.cycleCounterion", json!({ "atomId": atom_id }));
        assert!(cyc.ok);
        let res = cyc.result.unwrap();
        assert_eq!(res["counterionKey"].as_str().unwrap(), exp_key);
        assert_eq!(res["counterionSymbol"].as_str().unwrap(), exp_sym);
        assert_eq!(res["counterionCharge"].as_i64().unwrap(), exp_charge);
        assert_eq!(
            res["parentCharge"].as_i64().unwrap(),
            i64::from(exp_parent_charge)
        );
        assert_eq!(drawer.scene().atoms.len(), before_count + 1);
    }
    assert!(drawer.undo());
    assert_eq!(drawer.scene().atoms.len(), before_count + 1);

    // Clear and test single-step Undo removal of newly placed counterion
    drawer.clear_canvas();
    let chain2 = drawer
        .execute_drawer_command("draw.chain", json!({ "length": 1, "x": 180.0, "y": 160.0 }))
        .result
        .unwrap();
    let n_id = chain2["createdAtomIds"][0].as_u64().unwrap();
    drawer.apply_atom_label(AtomId(n_id), "N").unwrap();
    assert_eq!(drawer.scene().atoms.len(), 2);
    assert!(drawer.cycle_atom_counterion(AtomId(n_id)).is_ok());
    assert_eq!(drawer.scene().atoms.len(), 3);
    assert!(drawer.undo());
    assert_eq!(drawer.scene().atoms.len(), 2);
    let parent_after_undo = drawer
        .scene()
        .atoms
        .iter()
        .find(|a| a.id == AtomId(n_id))
        .unwrap()
        .charge;
    assert_eq!(parent_after_undo, 0);

    // 3. Reaction arrow honors length setting and 1-arrow limit
    drawer.execute_drawer_command("settings.update", json!({ "arrowLengthPx": 125.0 }));
    let arr1 =
        drawer.execute_drawer_command("arrow.insertDefault", json!({ "x": 250.0, "y": 160.0 }));
    assert!(arr1.ok);
    assert!(arr1.result.as_ref().unwrap()["createdArrowId"]
        .as_str()
        .is_some());
    assert_eq!(drawer.scene().arrows.len(), 1);
    assert!(((drawer.scene().arrows[0].x2 - drawer.scene().arrows[0].x1) - 125.0).abs() < 1e-6);

    let arr2 =
        drawer.execute_drawer_command("arrow.insertDefault", json!({ "x": 280.0, "y": 200.0 }));
    assert!(arr2.ok);
    assert!(arr2.result.as_ref().unwrap()["createdArrowId"].is_null());
    assert_eq!(drawer.scene().arrows.len(), 1);

    // Visual arrows are unlimited and co-exist with 1 reaction arrow cleanly
    let vis1 = drawer.execute_drawer_command("arrow.addVisual", json!({ "x": 260.0, "y": 220.0 }));
    let vis2 = drawer.execute_drawer_command("arrow.addVisual", json!({ "x": 260.0, "y": 260.0 }));
    assert!(vis1.ok && vis2.ok);
    assert_eq!(drawer.scene().arrows.len(), 3);
    assert!(drawer.undo());
    assert!(drawer.undo());
    assert_eq!(drawer.scene().arrows.len(), 1);
    assert!(drawer.undo());
    assert!(drawer.scene().arrows.is_empty());

    // 4. Styled text insertion honors EditorStyleSettings
    drawer.execute_drawer_command(
        "settings.update",
        json!({
            "textFontSizePx": 22.0,
            "textFontFamily": "Georgia, serif",
            "textColor": "#2563eb",
        }),
    );
    let txt_res = drawer.execute_drawer_command(
        "text.insertStyled",
        json!({ "content": "Pd(PPh3)4, 80 C", "x": 240.0, "y": 120.0 }),
    );
    assert!(txt_res.ok);
    let added_txt = &drawer.scene().texts[0];
    assert_eq!(added_txt.font_size, Some(22.0));
    assert_eq!(added_txt.font_family.as_deref(), Some("Georgia, serif"));
    assert_eq!(added_txt.fill.as_deref(), Some("#2563eb"));

    // 5. Searchable 6-category help
    let all_cats = drawer.execute_drawer_command("help.search", json!({ "query": "" }));
    assert_eq!(all_cats.result.unwrap()["count"].as_u64().unwrap(), 6);
    let ion_cats = drawer.execute_drawer_command("help.search", json!({ "query": "counterion" }));
    assert_eq!(ion_cats.result.unwrap()["count"].as_u64().unwrap(), 1);
    let none_cats =
        drawer.execute_drawer_command("help.search", json!({ "query": "zzzz-no-match" }));
    assert_eq!(none_cats.result.unwrap()["count"].as_u64().unwrap(), 0);

    // 6. 11-step Guided Tour FSM (starts closed, steps 1..11, prev, complete, reset)
    assert!(!drawer.tour_json()["active"].as_bool().unwrap());
    let t0 = drawer
        .execute_drawer_command("tour.start", json!({}))
        .result
        .unwrap();
    assert!(t0["active"].as_bool().unwrap());
    assert_eq!(t0["stepNumber"].as_u64().unwrap(), 1);
    assert_eq!(t0["totalSteps"].as_u64().unwrap(), 11);
    let t1 = drawer
        .execute_drawer_command("tour.next", json!({}))
        .result
        .unwrap();
    assert_eq!(t1["stepNumber"].as_u64().unwrap(), 2);
    let t_back = drawer
        .execute_drawer_command("tour.prev", json!({}))
        .result
        .unwrap();
    assert_eq!(t_back["stepNumber"].as_u64().unwrap(), 1);
    for _ in 0..10 {
        drawer.execute_drawer_command("tour.next", json!({}));
    }
    assert_eq!(drawer.tour_json()["stepNumber"].as_u64().unwrap(), 11);
    let t_done = drawer
        .execute_drawer_command("tour.next", json!({}))
        .result
        .unwrap();
    assert!(!t_done["active"].as_bool().unwrap());
    assert!(t_done["completed"].as_bool().unwrap());
    let t_rst = drawer
        .execute_drawer_command("tour.reset", json!({}))
        .result
        .unwrap();
    assert_eq!(t_rst["stepNumber"].as_u64().unwrap(), 1);
    assert!(!t_rst["completed"].as_bool().unwrap());
}

#[test]
fn visual_rects_add_undo_redo_clear_and_snapshot_roundtrip() {
    let drawer = SnapChemDrawer::new(DrawerOptions::default());

    // 1. Unselected draw.addRect places a 140x90 dashed rect at viewport center.
    let res1 = drawer
        .execute_drawer_command("draw.addRect", json!({}))
        .result
        .expect("draw.addRect should return result");
    let rect1_id = res1["id"].as_str().expect("id string").to_owned();
    assert_eq!(rect1_id, "rect-1");
    assert_eq!(res1["rectCount"].as_u64(), Some(1));
    assert_eq!(drawer.scene().rects.len(), 1);
    assert!((drawer.scene().rects[0].width - 140.0).abs() < 1e-6);
    assert!((drawer.scene().rects[0].height - 90.0).abs() < 1e-6);
    assert!(drawer.scene().rects[0].dashed);

    let snap1 = drawer.snapshot_json();
    assert_eq!(snap1["rectCount"].as_u64(), Some(1));
    assert_eq!(snap1["rects"].as_array().map(Vec::len), Some(1));
    assert_eq!(snap1["rects"][0]["id"].as_str(), Some("rect-1"));

    // 2. Selected atoms draw.addRect uses selected bounding box + 18px padding.
    drawer.execute_drawer_command("draw.chain", json!({ "length": 2, "x": 120.0, "y": 140.0 }));
    let propane_ids: Vec<AtomId> = drawer.scene().atoms.iter().map(|a| a.id).collect();
    assert_eq!(propane_ids.len(), 3);
    let min_x = drawer
        .scene()
        .atoms
        .iter()
        .map(|a| a.x)
        .fold(f64::INFINITY, f64::min);
    let max_x = drawer
        .scene()
        .atoms
        .iter()
        .map(|a| a.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_y = drawer
        .scene()
        .atoms
        .iter()
        .map(|a| a.y)
        .fold(f64::INFINITY, f64::min);
    let max_y = drawer
        .scene()
        .atoms
        .iter()
        .map(|a| a.y)
        .fold(f64::NEG_INFINITY, f64::max);

    drawer.select_atoms(&propane_ids);
    let res2 = drawer
        .execute_drawer_command("draw.addRect", json!({ "label": "Region A" }))
        .result
        .expect("second draw.addRect should return result");
    assert_eq!(res2["id"].as_str(), Some("rect-2"));
    assert_eq!(res2["rectCount"].as_u64(), Some(2));
    let r2 = &drawer.scene().rects[1];
    assert!((r2.x - (min_x - 18.0)).abs() < 1e-6);
    assert!((r2.y - (min_y - 18.0)).abs() < 1e-6);
    assert!((r2.width - (max_x - min_x + 36.0).max(36.0)).abs() < 1e-6);
    assert!((r2.height - (max_y - min_y + 36.0).max(36.0)).abs() < 1e-6);
    assert_eq!(r2.label.as_deref(), Some("Region A"));

    // 3. Undo / Redo for draw.addRect
    assert!(drawer.undo());
    assert_eq!(drawer.scene().rects.len(), 1);
    assert_eq!(drawer.snapshot_json()["rectCount"].as_u64(), Some(1));
    assert!(drawer.redo());
    assert_eq!(drawer.scene().rects.len(), 2);

    // 4. V3 round-trip and backward-compatible snapshot/V3 JSON missing "rects"
    let v3 = drawer.export_v3().expect("export_v3 with rects");
    let reimported = SnapChemDrawer::new(DrawerOptions::default());
    reimported.import_v3(&v3).expect("import_v3 with rects");
    assert_eq!(reimported.scene().rects.len(), 2);
    assert_eq!(
        reimported.scene().rects[1].label.as_deref(),
        Some("Region A")
    );

    let mut legacy_v3: serde_json::Value = serde_json::from_str(&v3).unwrap();
    if let Some(obj) = legacy_v3.as_object_mut() {
        obj.remove("rects");
    }
    let legacy_drawer = SnapChemDrawer::new(DrawerOptions::default());
    legacy_drawer
        .import_v3(&legacy_v3.to_string())
        .expect("legacy V3 without rects must load");
    assert!(legacy_drawer.scene().rects.is_empty());

    let mut legacy_snap = serde_json::to_value(drawer.scene()).unwrap();
    if let Some(obj) = legacy_snap.as_object_mut() {
        obj.remove("rects");
    }
    let parsed_snap: snapdraw_core::model::SceneSnapshot =
        serde_json::from_value(legacy_snap).expect("SceneSnapshot without rects must deserialize");
    assert!(parsed_snap.rects.is_empty());

    // 5. draw.clearRects clears in 1 undoable edit and Undo/Redo restores cleanly
    let cleared = drawer
        .execute_drawer_command("draw.clearRects", json!({}))
        .result
        .expect("draw.clearRects should return result");
    assert_eq!(cleared["cleared"].as_u64(), Some(2));
    assert_eq!(cleared["rectCount"].as_u64(), Some(0));
    assert!(drawer.scene().rects.is_empty());
    assert_eq!(drawer.snapshot_json()["rectCount"].as_u64(), Some(0));

    assert!(drawer.undo());
    assert_eq!(drawer.scene().rects.len(), 2);
    assert!(drawer.redo());
    assert!(drawer.scene().rects.is_empty());

    // 6. clear_canvas clears rects as well and Undo restores them
    drawer.undo();
    assert_eq!(drawer.scene().rects.len(), 2);
    drawer.clear_canvas();
    assert!(drawer.scene().rects.is_empty());
    assert!(drawer.undo());
    assert_eq!(drawer.scene().rects.len(), 2);
}

#[test]
fn search_substructure_matches_formula_name_smiles_and_updates_selection() {
    let drawer = SnapChemDrawer::new(DrawerOptions::default());

    let eth_res = drawer
        .execute_drawer_command("io.importSmiles", json!({ "smiles": "CCO" }))
        .result
        .expect("import ethanol");
    assert_eq!(eth_res["atomCount"].as_u64(), Some(3));
    let benz_res = drawer
        .execute_drawer_command("io.importSmiles", json!({ "smiles": "c1ccccc1" }))
        .result
        .expect("import benzene");
    assert_eq!(benz_res["atomCount"].as_u64(), Some(6));

    let snap = drawer.drawer_snapshot();
    assert_eq!(snap.molecules.len(), 2);
    let eth_mol = snap
        .molecules
        .iter()
        .find(|m| m.formula == "C2H6O")
        .expect("ethanol summary");
    let benz_mol = snap
        .molecules
        .iter()
        .find(|m| m.formula == "C6H6")
        .expect("benzene summary");

    // 1. Match by formula
    let by_formula = drawer
        .execute_drawer_command("search.substructure", json!({ "query": "C2H6O" }))
        .result
        .unwrap();
    assert_eq!(by_formula["matchCount"].as_u64(), Some(1));
    assert_eq!(by_formula["moleculeIds"], json!([eth_mol.id]));
    assert_eq!(drawer.selected_atom_ids().len(), 3);

    // 2. Match by case-insensitive & whitespace-normalized name
    let by_name = drawer
        .execute_drawer_command("search.substructure", json!({ "query": "  BeNzEnE  " }))
        .result
        .unwrap();
    assert_eq!(by_name["matchCount"].as_u64(), Some(1));
    assert_eq!(by_name["moleculeIds"], json!([benz_mol.id]));
    assert_eq!(drawer.selected_atom_ids().len(), 6);

    // 3. Match by SMILES / SMARTS
    let by_smiles = drawer
        .execute_drawer_command("search.substructure", json!({ "query": "CCO" }))
        .result
        .unwrap();
    assert_eq!(by_smiles["matchCount"].as_u64(), Some(1));
    assert_eq!(by_smiles["moleculeIds"], json!([eth_mol.id]));
    assert_eq!(drawer.selected_atom_ids().len(), 3);

    let by_smarts = drawer
        .execute_drawer_command("search.substructure", json!({ "query": "c1ccccc1" }))
        .result
        .unwrap();
    assert_eq!(by_smarts["matchCount"].as_u64(), Some(1));
    assert_eq!(by_smarts["moleculeIds"], json!([benz_mol.id]));
    assert_eq!(drawer.selected_atom_ids().len(), 6);

    // 4. Single-element symbol match across molecules
    let by_element = drawer
        .execute_drawer_command("search.substructure", json!({ "query": "O" }))
        .result
        .unwrap();
    assert_eq!(by_element["matchCount"].as_u64(), Some(1));
    assert_eq!(by_element["moleculeIds"], json!([eth_mol.id]));
    assert_eq!(drawer.selected_atom_ids().len(), 3);

    let by_carbon = drawer
        .execute_drawer_command("search.substructure", json!({ "query": "C" }))
        .result
        .unwrap();
    assert_eq!(by_carbon["matchCount"].as_u64(), Some(2));
    assert_eq!(drawer.selected_atom_ids().len(), 9);

    // 5. Empty/whitespace query clears selection and returns 0 matches cleanly
    let empty_res = drawer
        .execute_drawer_command("search.substructure", json!({ "query": "   " }))
        .result
        .unwrap();
    assert_eq!(empty_res["query"].as_str(), Some(""));
    assert_eq!(empty_res["matchCount"].as_u64(), Some(0));
    assert!(empty_res["moleculeIds"].as_array().unwrap().is_empty());
    assert!(empty_res["atomIds"].as_array().unwrap().is_empty());
    assert!(drawer.selected_atom_ids().is_empty());
}

#[test]
fn empty_canvas_drag_triggers_active_selection_mode_in_drawing_tools() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    // Place a single bond near (200, 200)
    sess.set_tool("single").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        200.0,
        200.0,
        200.0,
        200.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 200.0, 200.0, 200.0, 200.0, 0, false, false);
    assert_eq!(sess.scene.atoms.len(), 2);

    // Stay in single-bond tool (Box selection mode by default): drag on empty canvas around the bond
    sess.handle_pointer(
        PointerKind::Down,
        120.0,
        120.0,
        120.0,
        120.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        290.0,
        290.0,
        290.0,
        290.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "marquee");
    sess.handle_pointer(PointerKind::Up, 290.0, 290.0, 290.0, 290.0, 0, false, false);
    assert_eq!(
        sess.scene.atoms.len(),
        2,
        "empty-canvas drag must select, not draw"
    );
    assert_eq!(
        sess.selected_atom_ids.len(),
        2,
        "marquee drag should select both atoms"
    );

    // Switch selection preference to Lasso, then switch back to ring-6 drawing tool
    sess.set_tool("lasso").unwrap();
    sess.set_tool("ring-6").unwrap();
    sess.clear_selection();

    // Drag a closed lasso loop around the two atoms while ring-6 tool is active
    sess.handle_pointer(
        PointerKind::Down,
        120.0,
        120.0,
        120.0,
        120.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        290.0,
        120.0,
        290.0,
        120.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "lasso");
    sess.handle_pointer(
        PointerKind::Move,
        290.0,
        290.0,
        290.0,
        290.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        120.0,
        290.0,
        120.0,
        290.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 120.0, 120.0, 120.0, 120.0, 0, false, false);
    assert_eq!(
        sess.scene.atoms.len(),
        2,
        "empty-canvas lasso drag in ring tool must not draw"
    );
    assert_eq!(
        sess.selected_atom_ids.len(),
        2,
        "lasso drag should select both atoms"
    );
}

#[test]
fn vertex_drag_grows_chain_and_edge_drag_fuses_ring() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.set_tool("single").unwrap();
    // Plain click places 1 bond (2 atoms)
    sess.handle_pointer(
        PointerKind::Down,
        200.0,
        200.0,
        200.0,
        200.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 200.0, 200.0, 200.0, 200.0, 0, false, false);
    assert_eq!(sess.scene.atoms.len(), 2);
    assert_eq!(sess.scene.bonds.len(), 1);

    // 1. Drag out from the bond midpoint in single-bond mode -> fuses a ring onto that edge
    let a1 = sess.scene.atoms[0].clone();
    let a2 = sess.scene.atoms[1].clone();
    let mid_x = 0.5 * (a1.x + a2.x);
    let mid_y = 0.5 * (a1.y + a2.y);
    sess.handle_pointer(
        PointerKind::Down,
        mid_x,
        mid_y,
        mid_x,
        mid_y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        mid_x,
        mid_y - 75.0,
        mid_x,
        mid_y - 75.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "drag-grow");
    sess.handle_pointer(
        PointerKind::Up,
        mid_x,
        mid_y - 75.0,
        mid_x,
        mid_y - 75.0,
        0,
        false,
        false,
    );
    let atoms_after_ring = sess.scene.atoms.len();
    let bonds_after_ring = sess.scene.bonds.len();
    assert!(
        atoms_after_ring >= 5 && bonds_after_ring >= 5,
        "edge drag should fuse a ring, got {atoms_after_ring} atoms / {bonds_after_ring} bonds"
    );
    assert_eq!(
        atoms_after_ring, bonds_after_ring,
        "single fused ring should have equal atoms and bonds"
    );

    // 2. Drag out from a vertex in single-bond mode -> grows a zig-zag chain
    sess.set_tool("single").unwrap();
    let anchor = sess.scene.atoms[0].clone();
    sess.handle_pointer(
        PointerKind::Down,
        anchor.x,
        anchor.y,
        anchor.x,
        anchor.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        anchor.x + 120.0,
        anchor.y,
        anchor.x + 120.0,
        anchor.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "drag-grow");
    sess.handle_pointer(
        PointerKind::Up,
        anchor.x + 120.0,
        anchor.y,
        anchor.x + 120.0,
        anchor.y,
        0,
        false,
        false,
    );
    let atoms_after_chain = sess.scene.atoms.len();
    let bonds_after_chain = sess.scene.bonds.len();
    assert!(
        atoms_after_chain >= atoms_after_ring + 2,
        "vertex drag should grow a multi-bond chain, got {atoms_after_ring} -> {atoms_after_chain} atoms"
    );
    assert_eq!(
        atoms_after_chain - atoms_after_ring,
        bonds_after_chain - bonds_after_ring,
        "vertex drag should add open chain bonds without closing a ring"
    );

    // 3. Drag out from a vertex in ring-6 mode -> attaches a rotated spiro 6-ring
    sess.set_tool("ring-6").unwrap();
    let tip = sess.scene.atoms.last().unwrap().clone();
    sess.handle_pointer(
        PointerKind::Down,
        tip.x,
        tip.y,
        tip.x,
        tip.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        tip.x + 40.0,
        tip.y - 25.0,
        tip.x + 40.0,
        tip.y - 25.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "spiro");
    sess.handle_pointer(
        PointerKind::Up,
        tip.x + 40.0,
        tip.y - 25.0,
        tip.x + 40.0,
        tip.y - 25.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.scene.atoms.len(), atoms_after_chain + 5);
    assert_eq!(sess.scene.bonds.len(), bonds_after_chain + 6);
}

#[test]
fn zoom_to_fit_max_caps_initial_zoom_at_100_percent() {
    let drawer = SnapChemDrawer::new(DrawerOptions::default());
    drawer.set_tool("ring-6").unwrap();
    drawer.handle_pointer(
        PointerKind::Down,
        200.0,
        200.0,
        200.0,
        200.0,
        0,
        false,
        false,
    );
    drawer.handle_pointer(PointerKind::Up, 200.0, 200.0, 200.0, 200.0, 0, false, false);

    drawer.zoom_to_fit_max(1.0);
    assert_eq!(
        drawer.zoom_percent(),
        100,
        "small molecule with zoom_to_fit_max(1.0) should start at 100% zoom, not 200%"
    );
}

#[test]
fn v3_save_load_roundtrip_preserves_every_scene_field_and_snapshot() {
    let mut scene = SceneSnapshot::empty();
    let mol_a = MoleculeId::new("mol-2");
    let mol_b = MoleculeId::new("mol-7");

    // Molecule A: 10 atoms exercising coordinates, elements, labels (incl. element+label mismatch),
    // formal charges, isotopes, and non-sequential IDs.
    scene.atoms = vec![
        AtomNode::carbon(AtomId(10), 100.25, 140.5, mol_a.clone()),
        AtomNode {
            id: AtomId(11),
            x: 127.25,
            y: 140.5,
            element: "O".to_owned(),
            label: Some("OMe".to_owned()),
            charge: 0,
            isotope: None,
            molecule_id: mol_a.clone(),
        },
        AtomNode {
            id: AtomId(12),
            x: 100.25,
            y: 167.5,
            element: "N".to_owned(),
            label: None,
            charge: 1,
            isotope: Some(15),
            molecule_id: mol_a.clone(),
        },
        AtomNode {
            id: AtomId(13),
            x: 73.25,
            y: 140.5,
            element: "H".to_owned(),
            label: Some("D".to_owned()),
            charge: 0,
            isotope: Some(2),
            molecule_id: mol_a.clone(),
        },
        AtomNode {
            id: AtomId(14),
            x: 100.25,
            y: 113.5,
            element: "C".to_owned(),
            label: Some("R*".to_owned()),
            charge: -1,
            isotope: Some(13),
            molecule_id: mol_a.clone(),
        },
        AtomNode::carbon(AtomId(15), 150.0, 113.5, mol_a.clone()),
        AtomNode::carbon(AtomId(16), 177.0, 113.5, mol_a.clone()),
        AtomNode::carbon(AtomId(17), 177.0, 140.5, mol_a.clone()),
        AtomNode::carbon(AtomId(18), 150.0, 167.5, mol_a.clone()),
        AtomNode::carbon(AtomId(19), 177.0, 167.5, mol_a),
        // Molecule B
        AtomNode::carbon(AtomId(30), 320.0, 140.5, mol_b.clone()),
        AtomNode::carbon(AtomId(31), 347.0, 140.5, mol_b),
    ];

    // Bonds exercising all orders, stereo modes, and DoubleOrient variants.
    scene.bonds = vec![
        BondEdge::single(BondId(1), AtomId(10), AtomId(11)),
        BondEdge::new(
            BondId(2),
            AtomId(10),
            AtomId(12),
            BondOrder::Single,
            BondStereo::Wedge,
            None,
        ),
        BondEdge::new(
            BondId(3),
            AtomId(10),
            AtomId(13),
            BondOrder::Single,
            BondStereo::Dash,
            None,
        ),
        BondEdge::new(
            BondId(4),
            AtomId(10),
            AtomId(14),
            BondOrder::Single,
            BondStereo::Racemic,
            None,
        ),
        BondEdge::new(
            BondId(5),
            AtomId(14),
            AtomId(15),
            BondOrder::Double,
            BondStereo::None,
            Some(DoubleOrient::Left),
        ),
        BondEdge::new(
            BondId(6),
            AtomId(15),
            AtomId(16),
            BondOrder::Double,
            BondStereo::None,
            Some(DoubleOrient::Right),
        ),
        BondEdge::new(
            BondId(7),
            AtomId(16),
            AtomId(17),
            BondOrder::Double,
            BondStereo::None,
            Some(DoubleOrient::Center),
        ),
        BondEdge::new(
            BondId(8),
            AtomId(17),
            AtomId(18),
            BondOrder::Triple,
            BondStereo::None,
            None,
        ),
        BondEdge::new(
            BondId(9),
            AtomId(18),
            AtomId(19),
            BondOrder::Double,
            BondStereo::DoubleEither,
            None,
        ),
        BondEdge::single(BondId(10), AtomId(30), AtomId(31)),
    ];

    scene.arrows = vec![
        ArrowNode {
            id: "arrow-1".to_owned(),
            kind: ArrowKind::Reaction,
            x1: 210.0,
            y1: 140.0,
            x2: 290.0,
            y2: 140.0,
            stroke: Some("#0f172a".to_owned()),
            stroke_width: Some(2.0),
            pointer_length: Some(8.0),
            pointer_width: Some(6.0),
            fill: Some("#0f172a".to_owned()),
        },
        ArrowNode {
            id: "arrow-2".to_owned(),
            kind: ArrowKind::Visual,
            x1: 210.0,
            y1: 185.0,
            x2: 290.0,
            y2: 205.0,
            stroke: None,
            stroke_width: None,
            pointer_length: Some(10.0),
            pointer_width: Some(8.0),
            fill: None,
        },
    ];

    scene.texts = vec![
        TextNode {
            id: "text-1".to_owned(),
            x: 215.0,
            y: 112.0,
            content: "Pd(PPh3)4, 80 °C".to_owned(),
            font_size: Some(18.0),
            font_family: Some("Georgia, serif".to_owned()),
            fill: Some("#2563eb".to_owned()),
            bold: false,
            italic: false,
            underline: false,
        },
        TextNode {
            id: "text-2".to_owned(),
            x: 225.0,
            y: 155.0,
            content: "THF, 12 h".to_owned(),
            font_size: None,
            font_family: None,
            fill: None,
            bold: false,
            italic: false,
            underline: false,
        },
    ];

    scene.rects = vec![VisualRectNode {
        id: "rect-1".to_owned(),
        x: 60.0,
        y: 95.0,
        width: 140.0,
        height: 92.0,
        stroke: Some("#059669".to_owned()),
        fill: Some("rgba(5, 150, 105, 0.08)".to_owned()),
        stroke_width: Some(1.5),
        dashed: true,
        label: Some("Reactant".to_owned()),
    }];

    scene.molecule_safety.insert(
        "mol-7".to_owned(),
        GhsSafetyData {
            ghs_labels: vec!["GHS02".to_owned(), "GHS07".to_owned()],
            h_codes: vec!["H225".to_owned(), "H319".to_owned()],
            signal_word: Some("Danger".to_owned()),
        },
    );
    scene.next_atom_id = 32;
    scene.next_bond_id = 11;
    scene.next_molecule_seq = 8;

    let src = SnapChemDrawer::new(DrawerOptions::default());
    src.load_scene(scene.clone(), true, false);
    let v3_json = src.export_v3().expect("export_v3");

    // 1. Roundtrip via import_text_auto with .snapdraw filename hint (Open path)
    let loaded_auto = SnapChemDrawer::new(DrawerOptions::default());
    let (fmt, imported_ids) = loaded_auto
        .import_text_auto(&v3_json, Some("my-reaction.snapdraw"), true)
        .expect("import_text_auto .snapdraw");
    assert_eq!(fmt, ChemicalFormat::SnapDrawV3);
    assert_eq!(imported_ids.len(), scene.atoms.len());

    let got = loaded_auto.scene();
    assert_eq!(got.atoms, scene.atoms);
    assert_eq!(got.bonds, scene.bonds);
    assert_eq!(got.arrows, scene.arrows);
    assert_eq!(got.texts, scene.texts);
    assert_eq!(got.rects, scene.rects);
    assert_eq!(got.molecule_safety, scene.molecule_safety);
    assert_eq!(got.next_atom_id, scene.next_atom_id);
    assert_eq!(got.next_bond_id, scene.next_bond_id);
    assert_eq!(got.next_molecule_seq, scene.next_molecule_seq);

    // 2. snapshot_json exposes all roundtripped fields including isotope, doubleOrient, arrows, texts, rects
    let snap = loaded_auto.snapshot_json();
    assert_eq!(snap["atoms"].as_array().unwrap().len(), 12);
    assert_eq!(snap["atoms"][2]["isotope"].as_u64(), Some(15));
    assert_eq!(snap["atoms"][3]["isotope"].as_u64(), Some(2));
    assert_eq!(snap["bonds"][4]["doubleOrient"].as_u64(), Some(0));
    assert_eq!(snap["bonds"][5]["doubleOrient"].as_u64(), Some(1));
    assert_eq!(snap["bonds"][6]["doubleOrient"].as_u64(), Some(2));
    assert_eq!(snap["bonds"][8]["order"].as_u64(), Some(2));
    assert_eq!(snap["bonds"][8]["stereo"].as_u64(), Some(3));
    assert_eq!(snap["arrows"].as_array().unwrap().len(), 2);
    assert_eq!(snap["texts"].as_array().unwrap().len(), 2);
    assert_eq!(snap["texts"][0]["fill"].as_str(), Some("#2563eb"));
    assert_eq!(snap["texts"][0]["fontSize"].as_f64(), Some(18.0));
    assert_eq!(snap["rects"].as_array().unwrap().len(), 1);

    // 3. Roundtrip via import_v3
    let loaded_v3 = SnapChemDrawer::new(DrawerOptions::default());
    loaded_v3.import_v3(&v3_json).expect("import_v3");
    assert_eq!(loaded_v3.scene(), scene);

    // 4. Empty .snapdraw file also opens cleanly via import_text_auto(..., replace=true)
    let empty_v3 = SnapChemDrawer::new(DrawerOptions::default())
        .export_v3()
        .expect("empty export_v3");
    let (empty_fmt, empty_ids) = loaded_auto
        .import_text_auto(&empty_v3, Some("blank-page.snapdraw"), true)
        .expect("import empty .snapdraw");
    assert_eq!(empty_fmt, ChemicalFormat::SnapDrawV3);
    assert!(empty_ids.is_empty());
    assert!(loaded_auto.scene().atoms.is_empty());
}

#[test]
fn mocha_session_selection_png_svg_uses_light_transparent_crop() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.theme_registry
        .set_active("mocha")
        .expect("mocha theme");
    assert!(sess.theme_registry.active().is_dark);

    // Import caffeine + add an arrow and an unselected text note far away.
    sess.execute_drawer_command(
        "io.importSmiles",
        &json!({ "smiles": "Cn1cnc2c1c(=O)n(C)c(=O)n2C", "replace": true }),
    );
    sess.execute_drawer_command("arrow.insertDefault", &json!({ "x": 520.0, "y": 220.0 }));
    sess.execute_drawer_command(
        "draw.text",
        &json!({ "content": "UNSELECTED NOTE", "x": 540.0, "y": 380.0 }),
    );
    assert!(sess.scene.atoms.len() >= 14);

    // Pick one C=O bond (2 atoms) so both bond stroke and light-mode Oxygen CPK color appear.
    let o_atom = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.element == "O")
        .expect("caffeine carbonyl oxygen")
        .clone();
    let bond = sess
        .scene
        .bonds
        .iter()
        .find(|b| b.a == o_atom.id || b.b == o_atom.id)
        .expect("bond attached to oxygen")
        .clone();
    let neighbor_id = if bond.a == o_atom.id { bond.b } else { bond.a };
    sess.select_atoms(&[o_atom.id, neighbor_id]);

    let cache = sess.ensure_render_cache_headless().clone();
    let sel_atoms: HashSet<AtomId> = sess.selected_atom_ids.iter().copied().collect();
    let sel_texts: HashSet<String> = sess.selected_text_ids.iter().cloned().collect();

    // Caller fallback test: empty selection -> ExportScope::All; non-empty -> Selection.
    let empty_atoms: HashSet<AtomId> = HashSet::new();
    let empty_texts: HashSet<String> = HashSet::new();
    assert!(matches!(
        resolve_svg_export_scope(None, &empty_atoms, &empty_texts),
        ExportScope::All
    ));
    let scope = resolve_svg_export_scope(None, &sel_atoms, &sel_texts);
    assert!(matches!(scope, ExportScope::Selection { .. }));

    let full_svg = export_scene_png_svg(&sess.scene, &cache, ExportScope::All);
    let sel_svg = export_scene_png_svg(&sess.scene, &cache, scope);

    assert!(
        !sel_svg.contains("<rect"),
        "PNG SVG must have transparent background (no <rect>): {sel_svg}"
    );
    assert!(sel_svg.contains(PNG_EXPORT_STROKE_HEX));
    assert!(sel_svg.contains(cpk_color("O", false)));
    assert!(!sel_svg.contains(cpk_color("O", true)));
    assert!(!sel_svg.contains("#cdd6f4"));
    assert!(!sel_svg.contains("#1e1e2e"));
    assert!(!sel_svg.contains("UNSELECTED NOTE"));
    assert!(!sel_svg.contains("<polygon"));
    assert!(
        sel_svg.matches("<line ").count() <= 2,
        "Expected only selected C=O strokes, got {sel_svg}"
    );

    let svg_width = |s: &str| -> f64 {
        let tag = s.split('>').next().unwrap();
        tag.split(r#" width=""#)
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
            .parse()
            .unwrap()
    };
    assert!(
        svg_width(&sel_svg) < svg_width(&full_svg) * 0.4,
        "Selected PNG SVG width {} should be far narrower than full scene {}",
        svg_width(&sel_svg),
        svg_width(&full_svg)
    );

    // Explicit molecule scope overrides selection when exporting a molecule row.
    let mol_id = o_atom.molecule_id.as_str();
    let mol_scope = resolve_svg_export_scope(Some(mol_id), &sel_atoms, &sel_texts);
    assert!(matches!(mol_scope, ExportScope::Molecule(id) if id == mol_id));
    let mol_svg = export_scene_svg_scoped(&sess.scene, &cache, false, "#18181b", "", mol_scope);
    assert!(mol_svg.contains(cpk_color("N", false)));
    assert!(!mol_svg.contains("UNSELECTED NOTE"));
}

#[test]
fn selection_clears_immediately_on_drag_grow_pointer_down() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    let imported = sess.execute_drawer_command(
        "io.importSmiles",
        &json!({ "smiles": "Cn1cnc2c1c(=O)n(C)c(=O)n2C", "replace": true }),
    );
    assert!(imported.ok, "{:?}", imported.error);
    assert_eq!(sess.scene.atoms.len(), 14);
    assert_eq!(sess.selected_atom_ids.len(), 14);

    // Custom pivot + tool switch + hover must NOT prematurely clear selection.
    sess.custom_pivot = Some(Point::new(100.0, 100.0));
    sess.set_tool("single").unwrap();
    assert_eq!(sess.selected_atom_ids.len(), 14);
    assert!(sess.custom_pivot.is_some());

    // Hovering & dragging an already-selected caffeine atom in "single" mode shows grab -> grabbing and translates caffeine.
    let atom0 = sess.scene.atoms[0].clone();
    sess.handle_pointer(
        PointerKind::Move,
        atom0.x,
        atom0.y,
        atom0.x,
        atom0.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.selected_atom_ids.len(), 14);
    assert_eq!(sess.canvas_cursor(), "grab");
    assert_eq!(sess.hover.mode, snapdraw_core::scene::HoverMode::None);

    sess.handle_pointer(
        PointerKind::Down,
        atom0.x,
        atom0.y,
        atom0.x,
        atom0.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "selection-drag");
    assert_eq!(sess.canvas_cursor(), "grabbing");
    sess.handle_pointer(
        PointerKind::Move,
        atom0.x - 20.0,
        atom0.y + 15.0,
        atom0.x - 20.0,
        atom0.y + 15.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Up,
        atom0.x - 20.0,
        atom0.y + 15.0,
        atom0.x - 20.0,
        atom0.y + 15.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.selected_atom_ids.len(), 14);
    assert!((sess.scene.atoms[0].x - (atom0.x - 20.0)).abs() < 1e-6);
    assert!(sess.undo());

    // Add a second UNSELECTED molecule; pressing Down on it starts drag-grow and clears caffeine selection immediately!
    let prev_sel = sess.selected_atom_ids.clone();
    sess.execute_drawer_command("draw.ring", &json!({ "sides": 6, "x": 450.0, "y": 260.0 }));
    sess.selected_atom_ids = prev_sel;
    sess.custom_pivot = Some(Point::new(100.0, 100.0));
    sess.set_tool("single").unwrap();
    let unsel_atom = sess.scene.atoms[14].clone();
    let unsel_bond = sess
        .scene
        .bonds
        .iter()
        .find(|b| b.a == unsel_atom.id || b.b == unsel_atom.id)
        .unwrap()
        .clone();

    let ver_before = sess.selection_version;
    sess.handle_pointer(
        PointerKind::Down,
        unsel_atom.x,
        unsel_atom.y,
        unsel_atom.x,
        unsel_atom.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "drag-grow");
    assert!(
        sess.selected_atom_ids.is_empty(),
        "selection must clear on unselected drag-grow pointer-down before pointer-up"
    );
    assert!(sess.selected_text_ids.is_empty());
    assert!(sess.custom_pivot.is_none());
    assert_ne!(sess.selection_version, ver_before);

    sess.handle_pointer(
        PointerKind::Move,
        unsel_atom.x - 55.0,
        unsel_atom.y,
        unsel_atom.x - 55.0,
        unsel_atom.y,
        0,
        false,
        false,
    );
    assert!(sess.selected_atom_ids.is_empty());
    sess.handle_pointer(
        PointerKind::Up,
        unsel_atom.x - 55.0,
        unsel_atom.y,
        unsel_atom.x - 55.0,
        unsel_atom.y,
        0,
        false,
        false,
    );
    assert!(sess.scene.atoms.len() > 20);
    assert!(sess.selected_atom_ids.is_empty());

    // Re-select ONLY caffeine, then bond-midpoint drag-grow on the UNSELECTED benzene clears selection immediately on Down.
    let caf_ids: Vec<AtomId> = sess.scene.atoms[0..14].iter().map(|a| a.id).collect();
    sess.select_atoms(&caf_ids);
    sess.set_tool("ring-6").unwrap();
    assert_eq!(sess.selected_atom_ids.len(), 14);
    let a1 = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == unsel_bond.a)
        .unwrap()
        .pos();
    let a2 = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == unsel_bond.b)
        .unwrap()
        .pos();
    let mid = Point::new((a1.x + a2.x) * 0.5, (a1.y + a2.y) * 0.5);
    sess.handle_pointer(
        PointerKind::Move,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.selected_atom_ids.len(), 14);

    sess.handle_pointer(
        PointerKind::Down,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "drag-grow");
    assert!(
        sess.selected_atom_ids.is_empty(),
        "unselected bond drag-grow must clear selection at pointer-down"
    );
    sess.handle_pointer(
        PointerKind::Move,
        mid.x,
        mid.y - 45.0,
        mid.x,
        mid.y - 45.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Up,
        mid.x,
        mid.y - 45.0,
        mid.x,
        mid.y - 45.0,
        0,
        false,
        false,
    );
    assert!(sess.selected_atom_ids.is_empty());
}

#[test]
fn selection_clears_on_ring_and_bond_single_clicks() {
    let drawer = SnapChemDrawer::new(DrawerOptions::default());
    let imp = drawer.execute_drawer_command(
        "io.importSmiles",
        json!({ "smiles": "c1ccccc1", "replace": true }),
    );
    assert!(imp.ok);
    assert_eq!(drawer.selected_atom_ids().len(), 6);

    // 1. Ring tool click on empty canvas while selected suppresses hover and clears selection ONLY on 1st click;
    //    2nd click places new ring.
    drawer.set_tool("ring-6").unwrap();
    assert_eq!(drawer.selected_atom_ids().len(), 6);
    drawer.handle_pointer(PointerKind::Move, 60.0, 60.0, 60.0, 60.0, 0, false, false);
    assert_eq!(drawer.hover_summary().mode, "none");
    drawer.handle_pointer(PointerKind::Down, 60.0, 60.0, 60.0, 60.0, 0, false, false);
    drawer.handle_pointer(PointerKind::Up, 60.0, 60.0, 60.0, 60.0, 0, false, false);
    assert!(drawer.selected_atom_ids().is_empty());
    assert_eq!(drawer.scene().atoms.len(), 6);
    drawer.handle_pointer(PointerKind::Down, 60.0, 60.0, 60.0, 60.0, 0, false, false);
    drawer.handle_pointer(PointerKind::Up, 60.0, 60.0, 60.0, 60.0, 0, false, false);
    assert_eq!(drawer.scene().atoms.len(), 12);
    assert!(drawer.selected_atom_ids().is_empty());

    // 2. Ring tool static click on an already-selected atom holds drag readiness on Down and clears + attaches spiro ring on Up.
    assert!(drawer.handle_key_down("a", true, false, false));
    assert_eq!(drawer.selected_atom_ids().len(), 12);
    let atom0 = drawer.scene().atoms[0].pos();
    drawer.handle_pointer(
        PointerKind::Down,
        atom0.x,
        atom0.y,
        atom0.x,
        atom0.y,
        0,
        false,
        false,
    );
    assert_eq!(drawer.selected_atom_ids().len(), 12);
    drawer.handle_pointer(
        PointerKind::Up,
        atom0.x,
        atom0.y,
        atom0.x,
        atom0.y,
        0,
        false,
        false,
    );
    assert_eq!(drawer.scene().atoms.len(), 17);
    assert!(drawer.selected_atom_ids().is_empty());

    // 3. Bond tool static click on an already-selected bond holds drag readiness on Down and clears + cycles bond order on Up.
    assert!(drawer.handle_key_down("a", true, false, false));
    assert_eq!(drawer.selected_atom_ids().len(), 17);
    drawer.set_tool("single").unwrap();
    let bond = drawer
        .scene()
        .bonds
        .iter()
        .find(|b| b.order.as_u8() == 1)
        .unwrap()
        .clone();
    let a1 = drawer
        .scene()
        .atoms
        .iter()
        .find(|a| a.id == bond.a)
        .unwrap()
        .pos();
    let a2 = drawer
        .scene()
        .atoms
        .iter()
        .find(|a| a.id == bond.b)
        .unwrap()
        .pos();
    let mid = Point::new((a1.x + a2.x) * 0.5, (a1.y + a2.y) * 0.5);
    drawer.handle_pointer(
        PointerKind::Down,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
    assert_eq!(drawer.selected_atom_ids().len(), 17);
    drawer.handle_pointer(PointerKind::Up, mid.x, mid.y, mid.x, mid.y, 0, false, false);
    assert!(drawer.selected_atom_ids().is_empty());
    let scene_after = drawer.scene();
    let updated_bond = scene_after.bonds.iter().find(|b| b.id == bond.id).unwrap();
    assert_eq!(updated_bond.order.as_u8(), 2);

    // 4. Bond tool click on empty canvas while selected suppresses hover and clears selection ONLY on 1st click;
    //    2nd click places new bond.
    assert!(drawer.handle_key_down("a", true, false, false));
    assert_eq!(drawer.selected_atom_ids().len(), 17);
    drawer.handle_pointer(PointerKind::Move, 60.0, 360.0, 60.0, 360.0, 0, false, false);
    assert_eq!(drawer.hover_summary().mode, "none");
    drawer.handle_pointer(PointerKind::Down, 60.0, 360.0, 60.0, 360.0, 0, false, false);
    drawer.handle_pointer(PointerKind::Up, 60.0, 360.0, 60.0, 360.0, 0, false, false);
    assert!(drawer.selected_atom_ids().is_empty());
    assert_eq!(drawer.scene().atoms.len(), 17);
    drawer.handle_pointer(PointerKind::Down, 60.0, 360.0, 60.0, 360.0, 0, false, false);
    drawer.handle_pointer(PointerKind::Up, 60.0, 360.0, 60.0, 360.0, 0, false, false);
    assert_eq!(drawer.scene().atoms.len(), 19);
    assert!(drawer.selected_atom_ids().is_empty());
}

#[test]
fn selection_clears_on_element_charge_eraser_arrow_text_and_hotkey_actions() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 2, "x": 150.0, "y": 150.0 }),
    );
    let tid = sess
        .commit_new_text(300.0, 140.0, "note", None, None, None)
        .unwrap();
    assert_eq!(sess.scene.atoms.len(), 3);

    // 1. Element tool static click on selected atom drags if moved and clears + replaces element on static Up;
    // pressing an unselected atom clears immediately on Down.
    sess.select_all();
    sess.set_tool("atom-N").unwrap();
    assert_eq!(sess.selected_atom_ids.len(), 3);
    assert_eq!(sess.selected_text_ids.len(), 1);
    let p0 = sess.scene.atoms[0].pos();
    sess.handle_pointer(PointerKind::Down, p0.x, p0.y, p0.x, p0.y, 0, false, false);
    assert_eq!(sess.interaction.kind_name(), "selection-drag");
    sess.handle_pointer(PointerKind::Up, p0.x, p0.y, p0.x, p0.y, 0, false, false);
    assert!(sess.selected_atom_ids.is_empty());
    assert!(sess.selected_text_ids.is_empty());
    assert_eq!(sess.scene.atoms[0].element, "N");

    let a0_id = sess.scene.atoms[0].id;
    let p2_unsel = sess.scene.atoms[2].pos();
    sess.select_atoms(&[a0_id]);
    sess.handle_pointer(
        PointerKind::Down,
        p2_unsel.x,
        p2_unsel.y,
        p2_unsel.x,
        p2_unsel.y,
        0,
        false,
        false,
    );
    assert!(sess.selected_atom_ids.is_empty());
    sess.handle_pointer(
        PointerKind::Up,
        p2_unsel.x,
        p2_unsel.y,
        p2_unsel.x,
        p2_unsel.y,
        0,
        false,
        false,
    );
    assert!(sess.undo());

    // Empty-canvas click with non-carbon element tool while selected suppresses hover and clears selection ONLY on 1st click;
    // 2nd click places standalone N (NH3).
    sess.select_all();
    sess.handle_pointer(PointerKind::Move, 20.0, 20.0, 20.0, 20.0, 0, false, false);
    assert_eq!(sess.hover_summary().mode, "none");
    sess.handle_pointer(PointerKind::Down, 20.0, 20.0, 20.0, 20.0, 0, false, false);
    sess.handle_pointer(PointerKind::Up, 20.0, 20.0, 20.0, 20.0, 0, false, false);
    assert!(sess.selected_atom_ids.is_empty());
    assert_eq!(sess.scene.atoms.len(), 3);
    sess.handle_pointer(PointerKind::Down, 20.0, 20.0, 20.0, 20.0, 0, false, false);
    sess.handle_pointer(PointerKind::Up, 20.0, 20.0, 20.0, 20.0, 0, false, false);
    assert!(sess.selected_atom_ids.is_empty());
    assert_eq!(sess.scene.atoms.len(), 4);
    assert_eq!(sess.scene.atoms[3].element, "N");
    assert!(sess.undo());
    assert_eq!(sess.scene.atoms.len(), 3);

    // 2. Element hotkey on hovered atom clears selection; off-atom hotkey preserves selection & suppresses empty hover until cleared.
    sess.select_all();
    sess.handle_pointer(PointerKind::Move, 20.0, 20.0, 20.0, 20.0, 0, false, false);
    sess.handle_key_down("o", false, false, false);
    assert_eq!(sess.active_tool, "atom-O");
    assert_eq!(
        sess.hover_summary().mode,
        "none",
        "empty canvas with active selection must suppress H2O placement preview until selection clears"
    );
    assert_eq!(
        sess.selected_atom_ids.len(),
        3,
        "switching tool via element hotkey on empty canvas must preserve selection"
    );
    sess.clear_selection();
    sess.handle_pointer(PointerKind::Move, 20.0, 20.0, 20.0, 20.0, 0, false, false);
    assert_eq!(
        sess.hover_summary().preview_label.as_deref(),
        Some("H2O"),
        "clearing selection while hovering empty canvas must restore H2O preview"
    );
    sess.select_all();
    let p1 = sess.scene.atoms[1].pos();
    sess.handle_pointer(PointerKind::Move, p1.x, p1.y, p1.x, p1.y, 0, false, false);
    sess.handle_key_down("s", false, false, false);
    assert_eq!(sess.scene.atoms[1].element, "S");
    assert!(
        sess.selected_atom_ids.is_empty(),
        "element hotkey applied to hovered atom must clear selection"
    );

    // 3. Charge+ tool click on atom & empty canvas clears selection.
    sess.select_all();
    sess.set_tool("charge-plus").unwrap();
    sess.handle_pointer(PointerKind::Down, p1.x, p1.y, p1.x, p1.y, 0, false, false);
    assert_eq!(sess.interaction.kind_name(), "selection-drag");
    sess.handle_pointer(PointerKind::Up, p1.x, p1.y, p1.x, p1.y, 0, false, false);
    assert!(sess.selected_atom_ids.is_empty());
    assert_eq!(sess.scene.atoms[1].charge, 1);

    sess.select_all();
    sess.handle_pointer(PointerKind::Down, 20.0, 20.0, 20.0, 20.0, 0, false, false);
    sess.handle_pointer(PointerKind::Up, 20.0, 20.0, 20.0, 20.0, 0, false, false);
    assert!(sess.selected_atom_ids.is_empty());

    // 4. Eraser click on unselected atom clears active selection of other items immediately on Down;
    //    empty-canvas eraser click with selection deletes selection.
    let p2 = sess.scene.atoms[2].pos();
    sess.select_atoms(&[a0_id]);
    sess.set_tool("eraser").unwrap();
    assert_eq!(sess.selected_atom_ids.len(), 1);
    sess.handle_pointer(PointerKind::Down, p2.x, p2.y, p2.x, p2.y, 0, false, false);
    assert!(sess.selected_atom_ids.is_empty());
    assert_eq!(sess.scene.atoms.len(), 2);
    sess.handle_pointer(PointerKind::Up, p2.x, p2.y, p2.x, p2.y, 0, false, false);

    sess.select_all();
    sess.handle_pointer(PointerKind::Down, 20.0, 20.0, 20.0, 20.0, 0, false, false);
    sess.handle_pointer(PointerKind::Up, 20.0, 20.0, 20.0, 20.0, 0, false, false);
    assert!(sess.selected_atom_ids.is_empty() && sess.selected_text_ids.is_empty());
    assert!(sess.scene.atoms.is_empty() && sess.scene.texts.is_empty());
    assert!(sess.undo());

    // 5. Arrow tool empty click while selected clears selection on 1st click, places arrow on 2nd click,
    //    and clears selection even if the 1-reaction-arrow limit is already reached.
    sess.select_all();
    sess.set_tool("arrow").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        220.0,
        240.0,
        220.0,
        240.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 220.0, 240.0, 220.0, 240.0, 0, false, false);
    assert!(sess.selected_atom_ids.is_empty());
    assert_eq!(sess.scene.arrows.len(), 0);
    sess.handle_pointer(
        PointerKind::Down,
        220.0,
        240.0,
        220.0,
        240.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 220.0, 240.0, 220.0, 240.0, 0, false, false);
    assert_eq!(sess.scene.arrows.len(), 1);
    assert!(sess.selected_atom_ids.is_empty());

    sess.select_all();
    sess.handle_pointer(
        PointerKind::Down,
        220.0,
        280.0,
        220.0,
        280.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 220.0, 280.0, 220.0, 280.0, 0, false, false);
    assert_eq!(sess.scene.arrows.len(), 1);
    assert!(sess.selected_atom_ids.is_empty());

    // 6. Text tool empty click while selected clears selection ONLY on 1st click and opens DOM editor on 2nd click;
    //    unselected text hit clears selection immediately; selected text allows drag before editing on static Up.
    sess.select_all();
    sess.has_dom_text_editor = true;
    sess.set_tool("text").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        380.0,
        200.0,
        380.0,
        200.0,
        0,
        false,
        false,
    );
    assert!(
        sess.selected_atom_ids.is_empty() && sess.selected_text_ids.is_empty(),
        "empty-canvas click in text tool must clear selection immediately on pointer-down"
    );
    sess.handle_pointer(PointerKind::Up, 380.0, 200.0, 380.0, 200.0, 0, false, false);
    assert!(
        !sess.text_editor_open,
        "1st empty-canvas click with active selection must clear selection without opening text editor"
    );
    sess.handle_pointer(
        PointerKind::Down,
        380.0,
        200.0,
        380.0,
        200.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 380.0, 200.0, 380.0, 200.0, 0, false, false);
    assert!(sess.text_editor_open);
    sess.close_all_overlays();

    sess.select_atoms(&[a0_id]);
    assert_eq!(sess.selected_atom_ids.len(), 1);
    sess.handle_pointer(
        PointerKind::Down,
        304.0,
        144.0,
        304.0,
        144.0,
        0,
        false,
        false,
    );
    assert!(
        sess.selected_atom_ids.is_empty(),
        "TextDrag pointer-down on unselected text must clear other selection immediately"
    );
    sess.handle_pointer(PointerKind::Up, 304.0, 144.0, 304.0, 144.0, 0, false, false);
    sess.close_all_overlays();

    sess.select_texts(std::slice::from_ref(&tid));
    assert_eq!(sess.selected_text_ids.len(), 1);
    sess.handle_pointer(
        PointerKind::Down,
        304.0,
        144.0,
        304.0,
        144.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "selection-drag");
    sess.handle_pointer(PointerKind::Up, 304.0, 144.0, 304.0, 144.0, 0, false, false);
    assert!(sess.selected_text_ids.is_empty());
    sess.close_all_overlays();

    sess.has_dom_text_editor = false;
    sess.select_all();
    sess.handle_pointer(
        PointerKind::Down,
        380.0,
        260.0,
        380.0,
        260.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 380.0, 260.0, 380.0, 260.0, 0, false, false);
    assert!(sess.selected_atom_ids.is_empty() && sess.selected_text_ids.is_empty());

    // 7. Ionic tool & programmatic draw/edit commands clear selection.
    sess.select_all();
    sess.set_tool("ionic").unwrap();
    let p0_now = sess.scene.atoms[0].pos();
    sess.handle_pointer(
        PointerKind::Down,
        p0_now.x,
        p0_now.y,
        p0_now.x,
        p0_now.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "selection-drag");
    sess.handle_pointer(
        PointerKind::Up,
        p0_now.x,
        p0_now.y,
        p0_now.x,
        p0_now.y,
        0,
        false,
        false,
    );
    assert!(sess.selected_atom_ids.is_empty());

    sess.select_all();
    assert!(!sess.selected_atom_ids.is_empty());
    assert!(
        sess.execute_drawer_command("draw.ring", &json!({ "sides": 5, "x": 420.0, "y": 140.0 }))
            .ok
    );
    assert!(sess.selected_atom_ids.is_empty());

    sess.select_all();
    assert!(
        sess.execute_drawer_command(
            "atom.setElement",
            &json!({ "atomId": a0_id.0, "element": "O" })
        )
        .ok
    );
    assert!(sess.selected_atom_ids.is_empty());
}

#[test]
fn selection_preserved_for_selection_drag_modifiers_transforms_and_zoom_pan() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.execute_drawer_command("draw.ring", &json!({ "sides": 6, "x": 150.0, "y": 150.0 }));
    sess.execute_drawer_command("draw.ring", &json!({ "sides": 4, "x": 360.0, "y": 150.0 }));
    let _tid = sess
        .commit_new_text(250.0, 260.0, "label", None, None, None)
        .unwrap();

    let ring6_ids: Vec<AtomId> = sess.scene.atoms[0..6].iter().map(|a| a.id).collect();
    sess.select_atoms(&ring6_ids);
    assert_eq!(sess.selected_atom_ids.len(), 6);

    // 1. Tool switches and keyboard tool hotkeys preserve selection.
    sess.set_tool("single").unwrap();
    sess.set_tool("ring-6").unwrap();
    sess.handle_key_down("2", false, false, false);
    sess.set_tool("select").unwrap();
    assert_eq!(sess.selected_atom_ids.len(), 6);

    // 2. Shift-click & Ctrl-click preserve/update selection per modifier semantics.
    let p_ring4 = sess.scene.atoms[6].pos();
    sess.handle_pointer(
        PointerKind::Down,
        p_ring4.x,
        p_ring4.y,
        p_ring4.x,
        p_ring4.y,
        0,
        true,
        false,
    );
    sess.handle_pointer(
        PointerKind::Up,
        p_ring4.x,
        p_ring4.y,
        p_ring4.x,
        p_ring4.y,
        0,
        true,
        false,
    );
    assert_eq!(sess.selected_atom_ids.len(), 4);

    let p_ring6 = sess.scene.atoms[0].pos();
    sess.handle_pointer(
        PointerKind::Down,
        p_ring6.x,
        p_ring6.y,
        p_ring6.x,
        p_ring6.y,
        0,
        false,
        true,
    );
    sess.handle_pointer(
        PointerKind::Up,
        p_ring6.x,
        p_ring6.y,
        p_ring6.x,
        p_ring6.y,
        0,
        false,
        true,
    );
    assert_eq!(sess.selected_atom_ids.len(), 5);

    // 3. SelectionDrag preserves selection.
    sess.handle_pointer(
        PointerKind::Down,
        p_ring4.x,
        p_ring4.y,
        p_ring4.x,
        p_ring4.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        p_ring4.x + 20.0,
        p_ring4.y + 10.0,
        p_ring4.x + 20.0,
        p_ring4.y + 10.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "selection-drag");
    assert_eq!(sess.selected_atom_ids.len(), 5);
    sess.handle_pointer(
        PointerKind::Up,
        p_ring4.x + 20.0,
        p_ring4.y + 10.0,
        p_ring4.x + 20.0,
        p_ring4.y + 10.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.selected_atom_ids.len(), 5);

    // 4. Rotate, flip, nudge, cleanup, copy preserve selection.
    assert!(sess.rotate_selected(15.0));
    assert!(sess.start_rotate_session());
    sess.step_rotate_session(10.0);
    assert!(sess.complete_rotate_session());
    assert!(sess.flip_selected(FlipAxis::Horizontal));
    assert!(sess.handle_key_down("v", false, false, false));
    assert!(sess.handle_key_down(".", false, false, false));
    assert!(sess.handle_key_down("ArrowRight", false, false, false));
    assert!(sess.clean_selection_or_all().is_ok());
    assert!(sess.copy_selection());
    assert_eq!(sess.selected_atom_ids.len(), 5);

    // 5. Zoom and pan (middle click, Space+drag, and pan tool) preserve selection.
    sess.zoom_in();
    sess.zoom_out();
    sess.zoom_reset();
    sess.zoom_to_fit();
    assert_eq!(sess.selected_atom_ids.len(), 5);

    // Middle-click pan
    sess.handle_pointer(PointerKind::Down, 50.0, 50.0, 50.0, 50.0, 1, false, false);
    assert_eq!(sess.interaction.kind_name(), "panning");
    sess.handle_pointer(PointerKind::Move, 80.0, 60.0, 80.0, 60.0, 1, false, false);
    sess.handle_pointer(PointerKind::Up, 80.0, 60.0, 80.0, 60.0, 1, false, false);
    assert_eq!(sess.selected_atom_ids.len(), 5);

    // Pan tool
    sess.set_tool("pan").unwrap();
    sess.handle_pointer(PointerKind::Down, 50.0, 50.0, 50.0, 50.0, 0, false, false);
    sess.handle_pointer(PointerKind::Move, 70.0, 70.0, 70.0, 70.0, 0, false, false);
    sess.handle_pointer(PointerKind::Up, 70.0, 70.0, 70.0, 70.0, 0, false, false);
    assert_eq!(sess.selected_atom_ids.len(), 5);
}

#[test]
fn stale_hovered_mol_id_clears_on_pointer_clear_selection_prune_and_load_scene() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.execute_drawer_command("draw.ring", &json!({ "sides": 6, "x": 150.0, "y": 150.0 }));
    let mol_id = sess.scene.atoms[0].molecule_id.clone();

    // (a) Canvas pointer move / down clears sidebar molecule hover even if mouseleave never fired.
    sess.hovered_mol_id = Some(mol_id.clone());
    sess.handle_pointer(PointerKind::Move, 20.0, 20.0, 20.0, 20.0, 0, false, false);
    assert!(
        sess.hovered_mol_id.is_none(),
        "expected canvas pointer move to clear hovered_mol_id"
    );

    sess.hovered_mol_id = Some(mol_id.clone());
    sess.set_tool("ring-6").unwrap();
    sess.handle_pointer(PointerKind::Down, 40.0, 40.0, 40.0, 40.0, 0, false, false);
    assert!(
        sess.hovered_mol_id.is_none(),
        "expected canvas pointer down to clear hovered_mol_id"
    );
    sess.handle_pointer(PointerKind::Up, 40.0, 40.0, 40.0, 40.0, 0, false, false);

    // (b) Explicit clear_selection clears hovered_mol_id even when no atoms are selected.
    sess.hovered_mol_id = Some(mol_id.clone());
    sess.clear_selection();
    assert!(
        sess.hovered_mol_id.is_none(),
        "expected clear_selection() to clear hovered_mol_id"
    );

    // (c) Deleting the hovered molecule prunes hovered_mol_id inside after_scene_change/prune_selection.
    sess.hovered_mol_id = Some(mol_id.clone());
    sess.delete_molecule(&mol_id);
    assert!(!sess.scene.atoms.iter().any(|a| a.molecule_id == mol_id));
    assert!(
        sess.hovered_mol_id.is_none(),
        "expected deleting hovered molecule to clear hovered_mol_id"
    );

    // (d) load_scene replaces scene and clears hovered_mol_id.
    sess.execute_drawer_command("draw.ring", &json!({ "sides": 5, "x": 200.0, "y": 200.0 }));
    let mol2 = sess.scene.atoms[0].molecule_id.clone();
    sess.hovered_mol_id = Some(mol2);
    sess.load_scene(snapdraw_core::model::SceneSnapshot::default(), true, false);
    assert!(
        sess.hovered_mol_id.is_none(),
        "expected load_scene() to clear hovered_mol_id"
    );
}

#[test]
fn valence_validation_live_cache_snapshot_charge_fix_and_undo_redo() {
    let drawer = SnapChemDrawer::new(DrawerOptions::default());

    // Build a 4-bond carbon center via draw.chain
    drawer
        .execute_drawer_command("draw.chain", json!({ "length": 1, "x": 200.0, "y": 200.0 }))
        .result
        .unwrap();
    let center = drawer.scene().atoms[0].id;
    for angle in [90.0, 180.0, 270.0] {
        drawer
            .execute_drawer_command(
                "draw.chain",
                json!({ "fromAtomId": center.0, "length": 1, "angleDeg": angle }),
            )
            .result
            .unwrap();
    }
    assert!(drawer.invalid_valence_atom_ids().is_empty());
    assert_eq!(drawer.snapshot_json()["invalidValenceAtomIds"], json!([]));

    // 5th bond makes center carbon hypervalent
    drawer
        .execute_drawer_command(
            "draw.chain",
            json!({ "fromAtomId": center.0, "length": 1, "angleDeg": 45.0 }),
        )
        .result
        .unwrap();
    assert_eq!(drawer.invalid_valence_atom_ids(), vec![center.0]);
    assert_eq!(
        drawer.snapshot_json()["invalidValenceAtomIds"],
        json!([center.0])
    );

    // Undo clears invalid atom and Redo restores it
    assert!(drawer.undo());
    assert!(drawer.invalid_valence_atom_ids().is_empty());
    assert_eq!(drawer.snapshot_json()["invalidValenceAtomIds"], json!([]));
    assert!(drawer.redo());
    assert_eq!(drawer.invalid_valence_atom_ids(), vec![center.0]);

    // Custom label "R" skips validation even with 5 bonds
    drawer.apply_atom_label(center, "R").unwrap();
    assert!(drawer.invalid_valence_atom_ids().is_empty());
    assert!(drawer.undo());
    assert_eq!(drawer.invalid_valence_atom_ids(), vec![center.0]);

    // Undo back to 4 bonds, change to neutral N (invalid), then increment charge +1 -> N+ (ok)
    assert!(drawer.undo());
    drawer.apply_atom_label(center, "N").unwrap();
    assert_eq!(drawer.invalid_valence_atom_ids(), vec![center.0]);
    drawer.increment_atom_charge(center, 1).unwrap();
    assert!(drawer.invalid_valence_atom_ids().is_empty());
    assert!(drawer.undo());
    assert_eq!(drawer.invalid_valence_atom_ids(), vec![center.0]);

    // Verify 3-bond C+ (ok) vs 4-bond C+ (invalid)
    drawer.clear_canvas();
    drawer
        .execute_drawer_command("draw.chain", json!({ "length": 1, "x": 150.0, "y": 150.0 }))
        .result
        .unwrap();
    let c_id = drawer.scene().atoms[0].id;
    for angle in [120.0, 240.0] {
        drawer
            .execute_drawer_command(
                "draw.chain",
                json!({ "fromAtomId": c_id.0, "length": 1, "angleDeg": angle }),
            )
            .result
            .unwrap();
    }
    drawer.increment_atom_charge(c_id, 1).unwrap();
    assert!(drawer.invalid_valence_atom_ids().is_empty());
    drawer
        .execute_drawer_command(
            "draw.chain",
            json!({ "fromAtomId": c_id.0, "length": 1, "angleDeg": 60.0 }),
        )
        .result
        .unwrap();
    assert_eq!(drawer.invalid_valence_atom_ids(), vec![c_id.0]);

    // Verify B- 4-bond (ok) vs B 4-bond (invalid)
    drawer.apply_atom_label(c_id, "B").unwrap();
    drawer.increment_atom_charge(c_id, -2).unwrap(); // +1 -> -1
    assert!(drawer.invalid_valence_atom_ids().is_empty());
    drawer.increment_atom_charge(c_id, 1).unwrap(); // -1 -> 0
    assert_eq!(drawer.invalid_valence_atom_ids(), vec![c_id.0]);

    // Verify O- 1-bond (ok) vs O- 2-bond (invalid) and -OMe single (ok) vs -OMe double (invalid)
    drawer.clear_canvas();
    drawer
        .execute_drawer_command("draw.chain", json!({ "length": 1, "x": 150.0, "y": 150.0 }))
        .result
        .unwrap();
    let o_id = drawer.scene().atoms[1].id;
    let b_id = drawer.scene().bonds[0].id;
    drawer.apply_atom_label(o_id, "O").unwrap();
    drawer.increment_atom_charge(o_id, -1).unwrap();
    assert!(drawer.invalid_valence_atom_ids().is_empty());
    drawer.set_bond_style(b_id, BondStyleName::Double).unwrap();
    assert_eq!(drawer.invalid_valence_atom_ids(), vec![o_id.0]);
    assert!(drawer.undo());
    assert!(drawer.invalid_valence_atom_ids().is_empty());

    // -OMe single (ok) vs -OMe double (invalid)
    drawer.increment_atom_charge(o_id, 1).unwrap();
    drawer.apply_atom_label(o_id, "OMe").unwrap();
    assert!(drawer.invalid_valence_atom_ids().is_empty());
    drawer.set_bond_style(b_id, BondStyleName::Double).unwrap();
    assert_eq!(drawer.invalid_valence_atom_ids(), vec![o_id.0]);

    // Verify RenderCache populates invalid_valence_atoms via DrawerSession
    let mut sess = DrawerSession::default();
    sess.load_scene(drawer.scene(), true, false);
    let cache = sess.ensure_render_cache_headless();
    assert!(cache.invalid_valence_atoms.contains(&o_id));
    assert_eq!(sess.invalid_valence_atom_ids(), vec![o_id.0]);
}

#[test]
fn bond_cycle_tracks_all_orientations_hover_preview_wedge_reset_and_undo() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    // 1. Place an acyclic ethane bond (0 -> 1)
    sess.set_tool("single").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        100.0,
        100.0,
        100.0,
        100.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 100.0, 100.0, 100.0, 100.0, 0, false, false);
    assert_eq!(sess.scene.bonds.len(), 1);
    let b0 = sess.scene.bonds[0].clone();
    let a1 = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == b0.a)
        .unwrap()
        .pos();
    let a2 = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == b0.b)
        .unwrap()
        .pos();
    let mid = Point::new(0.5 * (a1.x + a2.x), 0.5 * (a1.y + a2.y));

    let acyclic_expected = [
        (
            BondOrder::Double,
            BondStereo::None,
            Some(DoubleOrient::Center),
            1u32,
        ),
        (
            BondOrder::Double,
            BondStereo::None,
            Some(DoubleOrient::Left),
            1u32,
        ),
        (
            BondOrder::Double,
            BondStereo::None,
            Some(DoubleOrient::Right),
            1u32,
        ),
        (BondOrder::Triple, BondStereo::None, None, 2u32),
        (BondOrder::Single, BondStereo::None, None, 0u32),
    ];

    for (exp_order, exp_stereo, exp_orient, exp_shape) in acyclic_expected {
        sess.handle_pointer(
            PointerKind::Move,
            mid.x,
            mid.y,
            mid.x,
            mid.y,
            0,
            false,
            false,
        );
        let hs = sess.hover_summary();
        assert_eq!(hs.mode, "cycle");
        assert_eq!(hs.target_bond_id, Some(b0.id.0));
        assert_eq!(hs.segment_count, 1);
        let cp = hs
            .cycle_preview
            .expect("cycle_preview must be populated on bond hover");
        assert_eq!(cp.order, exp_order.as_u8());
        assert_eq!(cp.double_orient, exp_orient.map(DoubleOrient::as_u8));
        assert_eq!(cp.shape, exp_shape);

        sess.handle_pointer(
            PointerKind::Down,
            mid.x,
            mid.y,
            mid.x,
            mid.y,
            0,
            false,
            false,
        );
        sess.handle_pointer(PointerKind::Up, mid.x, mid.y, mid.x, mid.y, 0, false, false);
        let bond = &sess.scene.bonds[0];
        assert_eq!(
            (bond.order, bond.stereo, bond.double_orient),
            (exp_order, exp_stereo, exp_orient)
        );
    }
    assert!(sess.bond_cycle_start.is_empty());

    // 2. Wedge -> Single reset and Wedge toggle
    sess.set_tool("wedge").unwrap();
    sess.handle_pointer(
        PointerKind::Move,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().cycle_preview.unwrap().shape, 3);
    sess.handle_pointer(
        PointerKind::Down,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, mid.x, mid.y, mid.x, mid.y, 0, false, false);
    assert_eq!(sess.scene.bonds[0].stereo, BondStereo::Wedge);

    sess.set_tool("single").unwrap();
    sess.handle_pointer(
        PointerKind::Move,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().cycle_preview.unwrap().shape, 0);
    sess.handle_pointer(
        PointerKind::Down,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, mid.x, mid.y, mid.x, mid.y, 0, false, false);
    assert_eq!(sess.scene.bonds[0].order, BondOrder::Single);
    assert_eq!(sess.scene.bonds[0].stereo, BondStereo::None);

    // 3. Undo mid-cycle clears bond_cycle_start and updates hover preview
    sess.handle_pointer(
        PointerKind::Down,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, mid.x, mid.y, mid.x, mid.y, 0, false, false);
    assert_eq!(
        sess.scene.bonds[0].double_orient,
        Some(DoubleOrient::Center)
    );
    assert_eq!(
        sess.bond_cycle_start.get(&b0.id),
        Some(&DoubleOrient::Center)
    );
    assert!(sess.undo());
    assert!(sess.bond_cycle_start.is_empty());
    assert_eq!(sess.hover_summary().cycle_preview.unwrap().order, 2);

    // 4. Ring bond cycles all 3 orientations starting from inward Right/Left before Triple -> Single
    sess.clear_canvas();
    sess.set_tool("ring-6").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        260.0,
        220.0,
        260.0,
        220.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 260.0, 220.0, 260.0, 220.0, 0, false, false);
    sess.set_tool("single").unwrap();
    let rb = sess.scene.bonds[0].clone();
    let ra1 = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == rb.a)
        .unwrap()
        .pos();
    let ra2 = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == rb.b)
        .unwrap()
        .pos();
    let rmid = Point::new(0.5 * (ra1.x + ra2.x), 0.5 * (ra1.y + ra2.y));

    let mut seen_orients = Vec::new();
    for step in 0..5 {
        sess.handle_pointer(
            PointerKind::Move,
            rmid.x,
            rmid.y,
            rmid.x,
            rmid.y,
            0,
            false,
            false,
        );
        let preview = sess.hover_summary().cycle_preview.unwrap();
        sess.handle_pointer(
            PointerKind::Down,
            rmid.x,
            rmid.y,
            rmid.x,
            rmid.y,
            0,
            false,
            false,
        );
        sess.handle_pointer(
            PointerKind::Up,
            rmid.x,
            rmid.y,
            rmid.x,
            rmid.y,
            0,
            false,
            false,
        );
        let updated = sess.scene.bonds.iter().find(|b| b.id == rb.id).unwrap();
        assert_eq!(preview.order, updated.order.as_u8());
        assert_eq!(
            preview.double_orient,
            updated.double_orient.map(DoubleOrient::as_u8)
        );
        if step < 3 {
            assert_eq!(updated.order, BondOrder::Double);
            seen_orients.push(updated.double_orient.unwrap());
        } else if step == 3 {
            assert_eq!(updated.order, BondOrder::Triple);
        } else {
            assert_eq!(updated.order, BondOrder::Single);
        }
    }
    assert_eq!(seen_orients.len(), 3);
    assert_ne!(seen_orients[0], DoubleOrient::Center);
    assert_ne!(seen_orients[0], seen_orients[1]);
    assert_ne!(seen_orients[1], seen_orients[2]);
    assert_ne!(seen_orients[0], seen_orients[2]);
}

#[test]
fn non_carbon_element_places_h_capped_atom_with_preview_and_undo_while_carbon_stays_noop() {
    let mut sess = DrawerSession::new(DrawerOptions::default());

    // 1. Non-carbon element tools preview exact valence H-capped label and place on blank click.
    let cases = [
        ("atom-O", "O", "H2O", true, 120.0, 120.0),
        ("atom-N", "N", "NH3", false, 200.0, 120.0),
        ("atom-Cl", "Cl", "HCl", true, 280.0, 120.0),
        ("atom-S", "S", "H2S", true, 360.0, 120.0),
        ("atom-H", "H", "H2", false, 440.0, 120.0),
    ];

    for (idx, (tool, el, expected_label, expected_anchor_right, wx, wy)) in
        cases.into_iter().enumerate()
    {
        sess.set_tool(tool).unwrap();
        sess.handle_pointer(PointerKind::Move, wx, wy, wx, wy, 0, false, false);
        let hs = sess.hover_summary();
        assert_eq!(hs.kind, "atom", "{tool} blank hover kind");
        assert_eq!(hs.mode, "blank", "{tool} blank hover mode");
        assert_eq!(
            hs.preview_label.as_deref(),
            Some(expected_label),
            "{tool} blank hover preview_label"
        );

        sess.handle_pointer(PointerKind::Down, wx, wy, wx, wy, 0, false, false);
        sess.handle_pointer(PointerKind::Up, wx, wy, wx, wy, 0, false, false);
        assert_eq!(sess.scene.atoms.len(), idx + 1);
        let placed = &sess.scene.atoms[idx];
        assert_eq!(placed.element, el);
        assert_eq!(placed.charge, 0);
        assert!((placed.x - wx).abs() < 1e-6 && (placed.y - wy).abs() < 1e-6);

        let placed_id = placed.id;
        let cache = sess.ensure_render_cache_headless();
        let lbl = cache
            .formatted_labels
            .get(&placed_id)
            .expect("placed standalone heteroatom must have formatted label");
        assert_eq!(lbl.display_text, expected_label);
        assert_eq!(lbl.anchor_right, expected_anchor_right);
        assert_eq!((lbl.dx, lbl.dy), (0.0, 0.0));

        // Staying on top of the newly placed atom switches hover to setElement (no duplicate stack).
        let after_hs = sess.hover_summary();
        assert_eq!(after_hs.mode, "setElement");
        assert_eq!(after_hs.target_atom_id, Some(placed_id.0));
        assert_eq!(after_hs.preview_label, None);
    }

    // 2. Single Undo removes last placed atom; Redo restores it identically.
    assert!(sess.undo());
    assert_eq!(sess.scene.atoms.len(), 4);
    assert!(sess.redo());
    assert_eq!(sess.scene.atoms.len(), 5);
    assert_eq!(sess.scene.atoms[4].element, "H");

    // 3. Carbon tool on empty canvas previews CH4 and places single C on click.
    sess.set_tool("atom-C").unwrap();
    sess.handle_pointer(
        PointerKind::Move,
        120.0,
        240.0,
        120.0,
        240.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "blank");
    assert_eq!(sess.hover_summary().preview_label.as_deref(), Some("CH4"));
    sess.handle_pointer(
        PointerKind::Down,
        120.0,
        240.0,
        120.0,
        240.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 120.0, 240.0, 120.0, 240.0, 0, false, false);
    assert_eq!(
        sess.scene.atoms.len(),
        6,
        "atom-C must place single C on empty canvas"
    );
    assert_eq!(sess.scene.atoms[5].element, "C");
    assert!(sess.undo());
    assert_eq!(sess.scene.atoms.len(), 5);

    // 4. Empty-canvas drag (>= 6px) with atom-O still runs box selection without placing an atom.
    sess.set_tool("atom-O").unwrap();
    sess.handle_pointer(PointerKind::Down, 90.0, 90.0, 90.0, 90.0, 0, false, false);
    sess.handle_pointer(
        PointerKind::Move,
        230.0,
        150.0,
        230.0,
        150.0,
        0,
        false,
        false,
    );
    assert_eq!(
        sess.hover_summary().mode,
        "none",
        "empty-canvas drag must clear element preview"
    );
    sess.handle_pointer(PointerKind::Up, 230.0, 150.0, 230.0, 150.0, 0, false, false);
    assert_eq!(
        sess.scene.atoms.len(),
        5,
        "empty-canvas drag must not place an atom"
    );
    assert_eq!(
        sess.selected_atom_ids.len(),
        2,
        "box drag in atom-O mode must select enclosed O and N atoms"
    );

    // 5. Hovering a bond midpoint with atom-O must not preview floating H2O on top of the bond.
    //    (1st empty-canvas click clears marquee selection; 2nd places single bond.)
    sess.set_tool("single").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        120.0,
        320.0,
        120.0,
        320.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 120.0, 320.0, 120.0, 320.0, 0, false, false);
    assert!(sess.selected_atom_ids.is_empty());
    sess.handle_pointer(
        PointerKind::Down,
        120.0,
        320.0,
        120.0,
        320.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 120.0, 320.0, 120.0, 320.0, 0, false, false);
    let bond = sess.scene.bonds[0].clone();
    let a1 = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == bond.a)
        .unwrap()
        .pos();
    let a2 = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == bond.b)
        .unwrap()
        .pos();
    let mid_x = 0.5 * (a1.x + a2.x);
    let mid_y = 0.5 * (a1.y + a2.y);
    sess.set_tool("atom-O").unwrap();
    sess.handle_pointer(
        PointerKind::Move,
        mid_x,
        mid_y,
        mid_x,
        mid_y,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "none");
    assert_eq!(sess.hover_summary().preview_label, None);
}

#[test]
fn pendant_substituent_transforms_and_selected_bond_drag_preserve_context() {
    // 1. Chlorobenzene: selecting ONLY the 1-atom -Cl substituent still allows rotate/flip
    //    around its ring carbon pivot, keeping C-Cl bond length exact.
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.import_text_auto("Clc1ccccc1", None, true).unwrap();
    let cl_id = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.element == "Cl")
        .unwrap()
        .id;
    let ring_c_id = sess
        .scene
        .bonds
        .iter()
        .find_map(|b| {
            if b.a == cl_id {
                Some(b.b)
            } else if b.b == cl_id {
                Some(b.a)
            } else {
                None
            }
        })
        .unwrap();

    sess.select_atoms(&[cl_id]);
    let c_pos = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == ring_c_id)
        .unwrap()
        .pos();
    let cl_before = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == cl_id)
        .unwrap()
        .pos();
    let dist_before = (cl_before.x - c_pos.x).hypot(cl_before.y - c_pos.y);

    assert!(
        sess.rotate_selected(45.0),
        "1-atom pendant substituent must rotate around its ring attachment atom"
    );
    let cl_after_rot = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == cl_id)
        .unwrap()
        .pos();
    let dist_after_rot = (cl_after_rot.x - c_pos.x).hypot(cl_after_rot.y - c_pos.y);
    assert!((dist_after_rot - dist_before).abs() < 1e-6);

    assert!(
        sess.flip_selected(FlipAxis::Horizontal),
        "1-atom pendant substituent must flip across its ring attachment atom"
    );
    let cl_after_flip = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == cl_id)
        .unwrap()
        .pos();
    let dist_after_flip = (cl_after_flip.x - c_pos.x).hypot(cl_after_flip.y - c_pos.y);
    assert!((dist_after_flip - dist_before).abs() < 1e-6);

    // 2. Interactive dial session on selected pendant + ring junction atom pins the ring atom.
    sess.select_atoms(&[cl_id, ring_c_id]);
    assert!(sess.start_rotate_session());
    sess.step_rotate_session(30.0);
    let c_mid = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == ring_c_id)
        .unwrap()
        .pos();
    assert!(
        (c_mid.x - c_pos.x).abs() < 1e-9 && (c_mid.y - c_pos.y).abs() < 1e-9,
        "ring junction atom must remain pinned during dial rotation"
    );
    assert!(sess.complete_rotate_session());

    // 3. In select tool, dragging by clicking on a bond of an already-selected molecule translates
    //    the entire selection (does NOT clear selection or draw a marquee).
    sess.select_all();
    let sel_count = sess.selected_atom_ids.len();
    let b0 = sess.scene.bonds[0].clone();
    let a1 = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == b0.a)
        .unwrap()
        .pos();
    let a2 = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == b0.b)
        .unwrap()
        .pos();
    let mid = Point::new(0.5 * (a1.x + a2.x), 0.5 * (a1.y + a2.y));

    sess.set_tool("select").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        mid.x + 25.0,
        mid.y + 15.0,
        mid.x + 25.0,
        mid.y + 15.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "selection-drag");
    assert_eq!(sess.selected_atom_ids.len(), sel_count);
    sess.handle_pointer(
        PointerKind::Up,
        mid.x + 25.0,
        mid.y + 15.0,
        mid.x + 25.0,
        mid.y + 15.0,
        0,
        false,
        false,
    );
    let a1_after = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == b0.a)
        .unwrap()
        .pos();
    assert!((a1_after.x - (a1.x + 25.0)).abs() < 1e-6);
    assert!((a1_after.y - (a1.y + 15.0)).abs() < 1e-6);
}

#[test]
fn hover_delete_removes_hovered_atom_bond_or_text_and_respects_selection() {
    let mut sess = DrawerSession::default();
    sess.import_text_auto("CCCC", None, true).unwrap();
    sess.clear_selection();

    // 1. Hover terminal atom with empty selection + Delete -> removes atom; Undo restores
    let initial_atoms = sess.scene.atoms.len();
    let initial_bonds = sess.scene.bonds.len();
    assert_eq!(initial_atoms, 4);
    assert_eq!(initial_bonds, 3);
    let term_pos = sess.scene.atoms[0].pos();
    sess.handle_pointer(
        PointerKind::Move,
        term_pos.x,
        term_pos.y,
        term_pos.x,
        term_pos.y,
        0,
        false,
        false,
    );
    assert!(sess.handle_key_down("Delete", false, false, false));
    assert_eq!(sess.scene.atoms.len(), 3);
    assert!(sess.undo());
    assert_eq!(sess.scene.atoms.len(), 4);
    assert_eq!(sess.scene.bonds.len(), 3);

    // 2. Hover middle bond with empty selection + Backspace -> splits into 2 fragments; Undo restores
    let mid_bond = &sess.scene.bonds[1];
    let a1 = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == mid_bond.a)
        .unwrap()
        .pos();
    let a2 = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == mid_bond.b)
        .unwrap()
        .pos();
    let bx = 0.5 * (a1.x + a2.x);
    let by = 0.5 * (a1.y + a2.y);
    sess.handle_pointer(PointerKind::Move, bx, by, bx, by, 0, false, false);
    assert!(sess.handle_key_down("Backspace", false, false, false));
    assert_eq!(sess.scene.atoms.len(), 4);
    assert_eq!(sess.scene.bonds.len(), 2);
    let unique_mols: std::collections::HashSet<_> = sess
        .scene
        .atoms
        .iter()
        .map(|a| a.molecule_id.clone())
        .collect();
    assert_eq!(
        unique_mols.len(),
        2,
        "deleting middle bond splits into 2 molecules"
    );
    assert!(sess.undo());
    assert_eq!(sess.scene.bonds.len(), 3);

    // 3. Hover a text label with empty selection + Delete -> removes text; Undo restores
    let text_id = sess
        .commit_new_text(400.0, 220.0, "Et3N", None, None, None)
        .unwrap();
    sess.clear_selection();
    sess.handle_pointer(
        PointerKind::Move,
        400.0,
        220.0,
        400.0,
        220.0,
        0,
        false,
        false,
    );
    assert!(sess.handle_key_down("Delete", false, false, false));
    assert!(
        !sess.scene.texts.iter().any(|t| t.id == text_id),
        "hovered text label should be deleted"
    );
    assert!(sess.undo());
    assert!(sess.scene.texts.iter().any(|t| t.id == text_id));

    // 4. Non-empty selection prioritizes selected atoms over hovered atom
    let sel_id = sess.scene.atoms[0].id;
    let hovered_id = sess.scene.atoms[3].id;
    let hov_pos = sess.scene.atoms[3].pos();
    sess.select_atoms(&[sel_id]);
    sess.handle_pointer(
        PointerKind::Move,
        hov_pos.x,
        hov_pos.y,
        hov_pos.x,
        hov_pos.y,
        0,
        false,
        false,
    );
    assert!(sess.handle_key_down("Delete", false, false, false));
    assert!(
        !sess.scene.atoms.iter().any(|a| a.id == sel_id),
        "selected atom should be deleted"
    );
    assert!(
        sess.scene.atoms.iter().any(|a| a.id == hovered_id),
        "hovered atom must remain untouched when selection is active"
    );
}

#[test]
fn cdxml_export_schema_ids_rects_double_orient_and_roundtrip() {
    let mut sess = DrawerSession::default();
    sess.import_text_auto("CC=CC", None, true).unwrap();
    let double_id = sess
        .scene
        .bonds
        .iter()
        .find(|b| b.order == BondOrder::Double)
        .unwrap()
        .id;
    sess.set_bond_style(double_id, BondStyleName::DoubleLeft)
        .unwrap();
    let _ = sess.create_default_reaction_arrow(Some(220.0), Some(140.0));
    let _ = sess.add_visual_rect(60.0, 60.0, 120.0, 80.0, true, None);

    let cdxml = snapdraw_drawer::export_scene_cdxml(&sess.scene, None).unwrap();
    assert!(cdxml.contains("CreationProgram=\"SnapDraw\""));
    assert!(cdxml.contains("<colortable>"));
    assert!(cdxml.contains("<fonttable>"));
    assert!(cdxml.contains("DoublePosition=\"Left\""));
    assert!(cdxml.contains("<arrow "));
    assert!(cdxml.contains("Tail3D=\""));
    assert!(cdxml.contains("Head3D=\""));
    assert!(cdxml.contains("GraphicType=\"Rectangle\""));

    // Verify zero duplicate id="N" attributes across the entire CDXML document
    let mut seen_ids = HashSet::new();
    for part in cdxml.split(" id=\"").skip(1) {
        let id_val = part.split('"').next().unwrap();
        assert!(
            seen_ids.insert(id_val.to_owned()),
            "duplicate id=\"{id_val}\" in exported CDXML:\n{cdxml}"
        );
    }

    let parsed = snapdraw_core::parse_cdxml(&cdxml).unwrap();
    assert_eq!(parsed.atoms.len(), sess.scene.atoms.len());
    assert_eq!(parsed.arrows.len(), 1);
    assert_eq!(parsed.rects.len(), 1);
    assert!(parsed
        .bonds
        .iter()
        .any(|b| b.double_orient == Some(DoubleOrient::Left)));
}

#[test]
fn copy_toast_formatting_includes_counts_grammar_and_format() {
    assert_eq!(
        snapdraw_drawer::format_copy_toast("Copied", 6, 1, 0, "SMILES"),
        "Copied 6 atoms (1 molecule) as SMILES"
    );
    assert_eq!(
        snapdraw_drawer::format_copy_toast("Copied", 8, 2, 0, "PNG"),
        "Copied 8 atoms (2 molecules) as PNG"
    );
    assert_eq!(
        snapdraw_drawer::format_copy_toast("Copied", 1, 1, 0, "CDXML"),
        "Copied 1 atom (1 molecule) as CDXML"
    );
    assert_eq!(
        snapdraw_drawer::format_copy_toast("Cut", 4, 1, 0, "SnapDraw"),
        "Cut 4 atoms (1 molecule) as SnapDraw"
    );
    assert_eq!(
        snapdraw_drawer::format_copy_toast("Copied", 0, 0, 2, "SnapDraw"),
        "Copied 2 annotations as SnapDraw"
    );
}

#[test]
fn stereo_labels_build_collision_free_cache_placements_and_svg() {
    fn boxes_overlap(a: [f64; 4], b: [f64; 4]) -> bool {
        a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
    }
    fn seg_hits_box(x1: f64, y1: f64, x2: f64, y2: f64, b: [f64; 4]) -> bool {
        (0..=32).any(|i| {
            let t = f64::from(i) / 32.0;
            let px = x1 + (x2 - x1) * t;
            let py = y1 + (y2 - y1) * t;
            px >= b[0] && px <= b[2] && py >= b[1] && py <= b[3]
        })
    }

    let mut sess = DrawerSession::default();
    // Adjacent chiral centers (2R,3S)-butane-2,3-diol + stereogenic alkene
    sess.import_text_auto("C[C@H](O)[C@@H](O)/C=C/F", None, true)
        .unwrap();
    sess.set_show_stereo_labels(true);
    let cache = sess.ensure_render_cache_headless().clone();
    assert!(
        cache.placed_stereo_labels.len() >= 2,
        "expected >= 2 chiral stereo labels in cache, got {}",
        cache.placed_stereo_labels.len()
    );

    // Every stereo label box must clear all bond segments, atom clip rects, charges, and peer stereo labels
    for (i, st) in cache.placed_stereo_labels.iter().enumerate() {
        let box_a = [
            st.x - st.width * 0.5,
            st.y - st.height * 0.5,
            st.x + st.width * 0.5,
            st.y + st.height * 0.5,
        ];
        for bond in &sess.scene.bonds {
            let a1 = sess.scene.atoms.iter().find(|a| a.id == bond.a).unwrap();
            let a2 = sess.scene.atoms.iter().find(|a| a.id == bond.b).unwrap();
            assert!(
                !seg_hits_box(a1.x, a1.y, a2.x, a2.y, box_a),
                "stereo label {} {:?} overlapped bond {:?}->{:?}",
                st.label,
                box_a,
                (a1.x, a1.y),
                (a2.x, a2.y)
            );
        }
        for atom in &sess.scene.atoms {
            if let Some(rel) = cache.atom_clip_rects.get(&atom.id) {
                let abs_rect = [
                    atom.x + rel[0],
                    atom.y + rel[1],
                    atom.x + rel[2],
                    atom.y + rel[3],
                ];
                assert!(
                    !boxes_overlap(box_a, abs_rect),
                    "stereo label {} {:?} overlapped atom label {:?}",
                    st.label,
                    box_a,
                    abs_rect
                );
            }
        }
        for (j, peer) in cache.placed_stereo_labels.iter().enumerate() {
            if i != j {
                let box_b = [
                    peer.x - peer.width * 0.5,
                    peer.y - peer.height * 0.5,
                    peer.x + peer.width * 0.5,
                    peer.y + peer.height * 0.5,
                ];
                assert!(
                    !boxes_overlap(box_a, box_b),
                    "stereo labels {} and {} overlapped: {:?} vs {:?}",
                    st.label,
                    peer.label,
                    box_a,
                    box_b
                );
            }
        }
    }

    let svg = snapdraw_drawer::export_scene_svg_with_stereo(
        &sess.scene,
        &cache,
        false,
        "#18181b",
        "#ffffff",
        ExportScope::All,
        true,
    );
    assert!(svg.contains("font-weight=\"700\""));
    assert!(svg.contains("paint-order=\"stroke fill\""));
    assert!(
        svg.contains("(2R)") || svg.contains("(R)") || svg.contains("(S)") || svg.contains("(2S)")
    );
}

#[test]
fn paste_clipboard_positions_at_top_left_viewport_and_auto_selects() {
    let mut sess = DrawerSession::default();
    sess.camera.width = 900.0;
    sess.camera.height = 600.0;
    sess.import_text_auto("CCO", None, true).unwrap();
    // Move original far toward bottom-right so top-left paste differs cleanly from centroid offset
    sess.select_all();
    assert!(sess.nudge_selected(420.0, 260.0));
    assert!(sess.copy_selection());
    sess.clear_selection();

    let pasted1 = sess.paste_clipboard().unwrap();
    assert_eq!(pasted1.len(), 3);
    assert_eq!(
        sess.selected_atom_ids.len(),
        3,
        "pasted atoms must be auto-selected immediately"
    );
    for aid in &pasted1 {
        assert!(sess.selected_atom_ids.contains(aid));
    }

    let min_x1 = sess
        .scene
        .atoms
        .iter()
        .filter(|a| pasted1.contains(&a.id))
        .map(|a| a.x)
        .fold(f64::INFINITY, f64::min);
    let min_y1 = sess
        .scene
        .atoms
        .iter()
        .filter(|a| pasted1.contains(&a.id))
        .map(|a| a.y)
        .fold(f64::INFINITY, f64::min);
    let expected_tl = sess.camera.screen_to_world(48.0, 64.0);
    assert!(
        (min_x1 - expected_tl.x).abs() < 2.0 && (min_y1 - expected_tl.y).abs() < 2.0,
        "first paste should place top-left at visible viewport {:?}, got ({min_x1:.1}, {min_y1:.1})",
        (expected_tl.x, expected_tl.y)
    );

    // Second paste cascades cleanly without stacking on the exact same pixel
    let pasted2 = sess.paste_clipboard().unwrap();
    let min_x2 = sess
        .scene
        .atoms
        .iter()
        .filter(|a| pasted2.contains(&a.id))
        .map(|a| a.x)
        .fold(f64::INFINITY, f64::min);
    assert!((min_x2 - (expected_tl.x + 18.0)).abs() < 2.0);
    for aid in &pasted2 {
        assert!(sess.selected_atom_ids.contains(aid));
    }
    for aid in &pasted1 {
        assert!(!sess.selected_atom_ids.contains(aid));
    }
}

#[test]
fn first_class_shapes_selection_transforms_sidebar_and_export() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    // Place benzene at (300, 220) inside a Highlight Box enclosing it, plus a Reaction Arrow.
    sess.set_tool("ring-6").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        300.0,
        220.0,
        300.0,
        220.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 300.0, 220.0, 300.0, 220.0, 0, false, false);
    assert_eq!(sess.scene.atoms.len(), 6);
    let inner_atom = sess.scene.atoms[0].clone();

    let rect_res = sess.execute_drawer_command(
        "draw.addRect",
        &json!({ "x": 240.0, "y": 160.0, "width": 120.0, "height": 120.0, "label": "Highlight" }),
    );
    assert!(rect_res.ok);
    let arrow_res =
        sess.execute_drawer_command("arrow.insertDefault", &json!({ "x": 400.0, "y": 220.0 }));
    assert!(arrow_res.ok);
    assert_eq!(sess.scene.rects.len(), 1);
    assert_eq!(sess.scene.arrows.len(), 1);
    let rect_id = sess.scene.rects[0].id.clone();
    let arrow_id = sess.scene.arrows[0].id.clone();

    // 1. Pure-Rust border/arrow hit-testing: interior hits inner atom, rect border hits rect, arrow hits arrow.
    assert!(snapdraw_core::scene::hit_rect_border_within(
        &sess.scene,
        inner_atom.x,
        inner_atom.y,
        7.0
    )
    .is_none());
    assert_eq!(
        snapdraw_core::scene::hit_rect_border_within(&sess.scene, 242.0, 200.0, 7.0)
            .map(|r| r.id.as_str()),
        Some(rect_id.as_str())
    );
    let arr_mid_x = 0.5 * (sess.scene.arrows[0].x1 + sess.scene.arrows[0].x2);
    let arr_mid_y = sess.scene.arrows[0].y1;
    assert_eq!(
        snapdraw_core::scene::hit_arrow_within(&sess.scene, arr_mid_x, arr_mid_y + 4.0, 8.0)
            .map(|a| a.id.as_str()),
        Some(arrow_id.as_str())
    );

    // 2. Select mode: clicking inner atom selects atom (NOT rect); clicking rect border selects rect.
    sess.set_tool("select").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        inner_atom.x,
        inner_atom.y,
        inner_atom.x,
        inner_atom.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Up,
        inner_atom.x,
        inner_atom.y,
        inner_atom.x,
        inner_atom.y,
        0,
        false,
        false,
    );
    assert!(sess.selected_atom_ids.contains(&inner_atom.id));
    assert!(
        sess.selected_rect_ids.is_empty(),
        "interior click on atom must not select enclosing rect"
    );

    sess.handle_pointer(
        PointerKind::Down,
        241.0,
        190.0,
        241.0,
        190.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 241.0, 190.0, 241.0, 190.0, 0, false, false);
    assert!(sess.selected_atom_ids.is_empty());
    assert!(
        sess.selected_rect_ids.contains(&rect_id),
        "rect border click must select rect"
    );

    // Shift-click arrow adds arrow to selection alongside rect.
    sess.handle_pointer(
        PointerKind::Down,
        arr_mid_x,
        arr_mid_y,
        arr_mid_x,
        arr_mid_y,
        0,
        true,
        false,
    );
    sess.handle_pointer(
        PointerKind::Up,
        arr_mid_x,
        arr_mid_y,
        arr_mid_x,
        arr_mid_y,
        0,
        true,
        false,
    );
    assert!(sess.selected_rect_ids.contains(&rect_id));
    assert!(sess.selected_arrow_ids.contains(&arrow_id));

    // Marquee & Lasso also select shapes.
    assert!(sess.handle_key_down("Escape", false, false, false));
    assert!(!sess.has_any_selection());
    sess.handle_pointer(
        PointerKind::Down,
        220.0,
        140.0,
        220.0,
        140.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        480.0,
        300.0,
        480.0,
        300.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 480.0, 300.0, 480.0, 300.0, 0, false, false);
    assert!(sess.selected_rect_ids.contains(&rect_id));
    assert!(sess.selected_arrow_ids.contains(&arrow_id));

    sess.set_tool("lasso").unwrap();
    sess.clear_selection();
    sess.handle_pointer(
        PointerKind::Down,
        380.0,
        190.0,
        380.0,
        190.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        490.0,
        190.0,
        490.0,
        190.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        490.0,
        250.0,
        490.0,
        250.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        380.0,
        250.0,
        380.0,
        250.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 380.0, 250.0, 380.0, 250.0, 0, false, false);
    assert!(
        sess.selected_arrow_ids.contains(&arrow_id),
        "lasso must enclose arrow"
    );

    // 3. Drag, nudge, rotate (step + RotateSession dial), flip H & V, duplicate, copy/paste, delete & Undo/Redo.
    sess.set_tool("select").unwrap();
    sess.clear_selection();
    sess.selected_rect_ids.insert(rect_id.clone());
    sess.selected_arrow_ids.insert(arrow_id.clone());
    let rect_before = sess.scene.rects[0].clone();
    let arr_before = sess.scene.arrows[0].clone();

    // Pointer drag via selected arrow segment
    sess.handle_pointer(
        PointerKind::Down,
        arr_mid_x,
        arr_mid_y,
        arr_mid_x,
        arr_mid_y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        arr_mid_x + 20.0,
        arr_mid_y + 10.0,
        arr_mid_x + 20.0,
        arr_mid_y + 10.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Up,
        arr_mid_x + 20.0,
        arr_mid_y + 10.0,
        arr_mid_x + 20.0,
        arr_mid_y + 10.0,
        0,
        false,
        false,
    );
    assert!((sess.scene.rects[0].x - (rect_before.x + 20.0)).abs() < 1e-4);
    assert!((sess.scene.arrows[0].x1 - (arr_before.x1 + 20.0)).abs() < 1e-4);
    assert!(sess.undo());
    assert!((sess.scene.rects[0].x - rect_before.x).abs() < 1e-4);

    // Keyboard nudge & Escape
    assert!(sess.handle_key_down("ArrowRight", false, false, false));
    assert!(sess.scene.rects[0].x > rect_before.x);
    assert!(sess.undo());

    // Rotate 90° via direct call + RotateSession dial on selected arrow
    sess.clear_selection();
    sess.selected_arrow_ids.insert(arrow_id.clone());
    sess.rotate_selected(90.0);
    assert!((sess.scene.arrows[0].y2 - sess.scene.arrows[0].y1).abs() > 20.0);
    assert!(sess.undo());

    assert!(sess.start_rotate_session());
    sess.step_rotate_session(45.0);
    assert!(sess.complete_rotate_session());
    assert!((sess.scene.arrows[0].y2 - sess.scene.arrows[0].y1).abs() > 10.0);
    assert!(sess.undo());

    // Flip H & V on rect + arrow together
    sess.clear_selection();
    sess.selected_rect_ids.insert(rect_id.clone());
    sess.selected_arrow_ids.insert(arrow_id.clone());
    let rx_before_flip = sess.scene.rects[0].x;
    sess.flip_selected(FlipAxis::Horizontal);
    assert_ne!(
        (sess.scene.rects[0].x * 100.0).round(),
        (rx_before_flip * 100.0).round()
    );
    sess.flip_selected(FlipAxis::Vertical);
    assert!(sess.undo() && sess.undo());

    // Duplicate & Copy/Paste on shapes
    sess.duplicate_selected();
    assert_eq!(sess.scene.rects.len(), 2);
    assert!(sess.undo());

    sess.selected_rect_ids.insert(rect_id.clone());
    sess.selected_arrow_ids.insert(arrow_id.clone());
    assert!(sess.copy_selection());
    let pasted_atoms = sess.paste_clipboard().unwrap();
    assert!(pasted_atoms.is_empty());
    assert_eq!(sess.scene.rects.len(), 2);
    assert!(!sess.selected_rect_ids.is_empty());
    assert!(sess.undo());

    // Delete key deletes selected rect & arrow; Undo restores both
    sess.clear_selection();
    sess.selected_rect_ids.insert(rect_id.clone());
    sess.selected_arrow_ids.insert(arrow_id.clone());
    assert!(sess.handle_key_down("Delete", false, false, false));
    assert!(sess.scene.rects.is_empty() && sess.scene.arrows.is_empty());
    assert!(sess.undo());
    assert_eq!(sess.scene.rects.len(), 1);
    assert_eq!(sess.scene.arrows.len(), 1);

    // Eraser click deletes rect border & arrow
    sess.set_tool("eraser").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        241.0,
        200.0,
        241.0,
        200.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 241.0, 200.0, 241.0, 200.0, 0, false, false);
    assert!(sess.scene.rects.is_empty());
    assert!(sess.undo());

    // Sidebar visibility toggle hides arrow & rect from hit testing, delete_molecule deletes rect by ID
    sess.hidden_molecules.insert(rect_id.clone());
    assert!(sess.hit_rect_border_visible(241.0, 200.0).is_none());
    sess.hidden_molecules.remove(&rect_id);
    assert!(sess.hit_rect_border_visible(241.0, 200.0).is_some());

    sess.delete_molecule(&MoleculeId::new(&rect_id));
    assert!(sess.scene.rects.is_empty());
    assert!(sess.undo());
    assert_eq!(sess.scene.rects.len(), 1);

    // 4. SVG export (All & shape-scoped Selection) emits <rect and arrow <line>/<polygon>
    let cache = sess.ensure_render_cache_headless().clone();
    let full_svg = snapdraw_drawer::export_scene_svg_scoped(
        &sess.scene,
        &cache,
        false,
        "#1f2937",
        "",
        ExportScope::All,
    );
    assert!(
        full_svg.contains("<rect "),
        "full SVG should contain VisualRectNode"
    );
    assert!(
        full_svg.contains("<polygon "),
        "full SVG should contain arrow head polygon"
    );

    let mut sel_atoms = HashSet::new();
    sel_atoms.clear();
    let sel_texts = HashSet::new();
    let mut sel_arrows = HashSet::new();
    sel_arrows.insert(arrow_id.clone());
    let mut sel_rects = HashSet::new();
    sel_rects.insert(rect_id.clone());
    let shape_svg = snapdraw_drawer::export_scene_svg_with_shapes(
        &sess.scene,
        &cache,
        false,
        "#1f2937",
        "",
        ExportScope::Selection {
            atom_ids: &sel_atoms,
            text_ids: &sel_texts,
        },
        &sel_arrows,
        &sel_rects,
    );
    assert!(
        shape_svg.contains("<rect "),
        "selection SVG should include selected rect"
    );
    assert!(
        shape_svg.contains("<polygon "),
        "selection SVG should include selected arrow"
    );
}

#[test]
fn shape_tuning_updates_styles_clamps_skips_noops_and_isolates_text() {
    let mut sess = DrawerSession::default();
    let rect_res = sess.execute_drawer_command(
        "draw.addRect",
        &json!({ "x": 100.0, "y": 80.0, "width": 140.0, "height": 90.0, "dashed": true }),
    );
    assert!(rect_res.ok);
    let rect_id = rect_res.result.unwrap()["id"].as_str().unwrap().to_owned();
    assert_eq!(sess.scene.rects[0].label, None);

    let arrow_id = sess.create_visual_arrow(Some(120.0), Some(240.0)).unwrap();
    let text_id = sess
        .commit_new_text(300.0, 120.0, "Solvent", None, None, None)
        .unwrap();
    let imp = sess.execute_drawer_command(
        "io.importSmiles",
        &json!({ "smiles": "CC", "replace": false }),
    );
    assert!(imp.ok);
    let first_atom = sess.scene.atoms[0].id;

    // Text and atom selections keep the shape tuning bar hidden (`None`).
    sess.select_texts(&[text_id]);
    assert!(sess
        .selected_shape_tuning_state("#10b981", "#1f2937")
        .is_none());
    sess.select_atoms(&[first_atom]);
    assert!(sess
        .selected_shape_tuning_state("#10b981", "#1f2937")
        .is_none());

    // Rect tuning updates all properties cleanly and skips duplicate no-ops.
    sess.select_rects(std::slice::from_ref(&rect_id));
    let st0 = sess
        .selected_shape_tuning_state("#10b981", "#1f2937")
        .expect("rect should expose shape tuning state");
    assert!(st0.has_rect && !st0.has_arrow && st0.dashed == Some(ShapeFieldValue::Same(true)));
    assert_eq!(st0.rect_width, Some(ShapeFieldValue::Same(140.0)));
    assert_eq!(st0.rect_height, Some(ShapeFieldValue::Same(90.0)));

    assert!(sess.update_selected_shapes(ShapeStylePatch {
        fill: Some(Some("#3b82f6".to_owned())),
        stroke: Some(Some("#ef4444".to_owned())),
        stroke_width: Some(4.5),
        dashed: Some(false),
        width: Some(220.0),
        height: Some(115.0),
        arrow_length: None,
    }));
    // No-op re-apply must not commit a redundant undo step.
    assert!(!sess.update_selected_shapes(ShapeStylePatch {
        fill: Some(Some("#3b82f6".to_owned())),
        stroke: Some(Some("#ef4444".to_owned())),
        stroke_width: Some(4.5),
        dashed: Some(false),
        width: Some(220.0),
        height: Some(115.0),
        arrow_length: None,
    }));

    // Select arrow & tune via `shape.style` command with width/length clamping checks.
    sess.select_arrows(&[arrow_id]);
    let cmd_res = sess.execute_drawer_command(
        "shape.style",
        &json!({
            "stroke": "#2563eb",
            "fill": "#f59e0b",
            "strokeWidth": 40.0,
            "arrowLength": 240.0,
        }),
    );
    assert!(cmd_res.ok);
    let arr = &sess.scene.arrows[0];
    assert_eq!(arr.stroke.as_deref(), Some("#2563eb"));
    assert_eq!(arr.fill.as_deref(), Some("#f59e0b"));
    assert!((arr.stroke_width.unwrap() - 12.0).abs() < 1e-6);
    assert!(((arr.x2 - arr.x1).hypot(arr.y2 - arr.y1) - 240.0).abs() < 1e-4);

    // Export SVG matches Canvas2D translucent rect fill + trimmed arrow shaft & separate head fill.
    let cache = sess.ensure_render_cache_headless().clone();
    let svg = export_scene_svg_scoped(&sess.scene, &cache, false, "#1f2937", "", ExportScope::All);
    assert!(
        svg.contains(r##"fill="#3b82f6" fill-opacity="0.14""##),
        "rect SVG must emit fill-opacity=0.14: {svg}"
    );
    assert!(
        svg.contains(r##"stroke="#ef4444" stroke-width="4.50""##),
        "rect SVG must emit custom stroke & width: {svg}"
    );
    assert!(
        svg.contains(r##"stroke="#2563eb" stroke-width="12.00" stroke-linecap="butt""##),
        "arrow SVG must emit shaft stroke, clamped width, and butt cap: {svg}"
    );
    let arrow_tip_x = format!(r#"x2="{:.2}""#, sess.scene.arrows[0].x2);
    assert!(
        !svg.contains(&arrow_tip_x),
        "arrow shaft line must terminate inside arrowhead base rather than protruding to tip {arrow_tip_x}: {svg}"
    );
    assert!(
        svg.contains(r##"fill="#f59e0b" stroke="none""##),
        "arrow SVG must emit separate arrowhead fill: {svg}"
    );

    // Multi-selection: shared fields report Same(..), differing fields report Mixed, edits align all.
    let rect2_res = sess.execute_drawer_command(
        "draw.addRect",
        &json!({
            "x": 400.0,
            "y": 80.0,
            "width": 160.0,
            "height": 115.0,
            "fill": "#10b981",
            "stroke": "#ef4444",
            "strokeWidth": 2.0,
            "dashed": true,
        }),
    );
    let rect2_id = rect2_res.result.unwrap()["id"].as_str().unwrap().to_owned();
    sess.select_rects(&[rect_id.clone(), rect2_id.clone()]);
    let st_multi = sess
        .selected_shape_tuning_state("#10b981", "#1f2937")
        .expect("multi-selected rects expose shape tuning state");
    assert_eq!(st_multi.selected_count, 2);
    assert_eq!(
        st_multi.stroke,
        ShapeFieldValue::Same("#ef4444".to_owned()),
        "shared stroke must show its common value"
    );
    assert_eq!(
        st_multi.rect_height,
        ShapeFieldValue::Same(115.0).into(),
        "shared height must show its common value"
    );
    assert_eq!(st_multi.fill, ShapeFieldValue::Mixed);
    assert_eq!(st_multi.stroke_width, ShapeFieldValue::Mixed);
    assert_eq!(st_multi.rect_width, Some(ShapeFieldValue::Mixed));
    assert_eq!(st_multi.dashed, Some(ShapeFieldValue::Mixed));

    // Editing a mixed field aligns all selected shapes and immediately switches it to Same(..).
    assert!(sess.update_selected_shapes(ShapeStylePatch {
        stroke_width: Some(3.0),
        width: Some(190.0),
        dashed: Some(false),
        ..Default::default()
    }));
    let st_aligned = sess
        .selected_shape_tuning_state("#10b981", "#1f2937")
        .unwrap();
    assert_eq!(st_aligned.stroke_width, ShapeFieldValue::Same(3.0));
    assert_eq!(st_aligned.rect_width, Some(ShapeFieldValue::Same(190.0)));
    assert_eq!(st_aligned.dashed, Some(ShapeFieldValue::Same(false)));

    // Clear rect fill on first rect & test Undo/Redo restoration.
    sess.select_rects(&[rect_id]);
    assert!(sess.update_selected_shapes(ShapeStylePatch {
        fill: Some(None),
        ..Default::default()
    }));
    let cache2 = sess.ensure_render_cache_headless().clone();
    let svg_cleared =
        export_scene_svg_scoped(&sess.scene, &cache2, false, "#1f2937", "", ExportScope::All);
    assert!(svg_cleared.contains(r#"fill="none""#));
    assert!(!svg_cleared.contains(r#"fill="none" fill-opacity="0.14""#));

    assert!(sess.undo());
    assert_eq!(sess.scene.rects[0].fill.as_deref(), Some("#3b82f6"));
    assert!(sess.redo());
    assert_eq!(sess.scene.rects[0].fill, None);
}

#[test]
fn shape_handle_drag_resizes_rect_and_arrow_with_shift_snap_escape_and_undo() {
    let mut sess = DrawerSession::default();
    let rect_res = sess.execute_drawer_command(
        "draw.addRect",
        &json!({ "x": 100.0, "y": 80.0, "width": 140.0, "height": 90.0 }),
    );
    let rect_id = rect_res.result.unwrap()["id"].as_str().unwrap().to_owned();
    let arrow_id = sess.create_visual_arrow(Some(120.0), Some(220.0)).unwrap();

    // 1. Drag SE corner handle (240, 170) -> (280, 190) even while single tool is active.
    sess.select_rects(&[rect_id]);
    sess.handle_pointer(
        PointerKind::Down,
        240.0,
        170.0,
        240.0,
        170.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        280.0,
        190.0,
        280.0,
        190.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 280.0, 190.0, 280.0, 190.0, 0, false, false);
    assert!((sess.scene.rects[0].width - 180.0).abs() < 1e-6);
    assert!((sess.scene.rects[0].height - 110.0).abs() < 1e-6);

    assert!(sess.undo());
    assert!((sess.scene.rects[0].width - 140.0).abs() < 1e-6);
    assert!((sess.scene.rects[0].height - 90.0).abs() < 1e-6);
    assert!(sess.redo());
    assert!((sess.scene.rects[0].width - 180.0).abs() < 1e-6);

    // 2. Shift-drag NW corner keeps SE anchor fixed at (280, 190) and snaps square + enforces min 16.
    sess.handle_pointer(PointerKind::Down, 100.0, 80.0, 100.0, 80.0, 0, false, false);
    sess.handle_pointer(PointerKind::Move, 40.0, 60.0, 40.0, 60.0, 0, true, false);
    sess.handle_pointer(PointerKind::Up, 40.0, 60.0, 40.0, 60.0, 0, true, false);
    let r = &sess.scene.rects[0];
    assert!((r.width - r.height).abs() < 1e-6, "Shift must lock square");
    assert!(((r.x + r.width) - 280.0).abs() < 1e-6);
    assert!(((r.y + r.height) - 190.0).abs() < 1e-6);

    // 3. Dragging past opposite corner clamps cleanly to >= 16px, and cancel rolls back cleanly.
    let saved_w = sess.scene.rects[0].width;
    sess.handle_pointer(
        PointerKind::Down,
        280.0,
        190.0,
        280.0,
        190.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        -100.0,
        -100.0,
        -100.0,
        -100.0,
        0,
        false,
        false,
    );
    assert!(sess.scene.rects[0].width >= 16.0 && sess.scene.rects[0].height >= 16.0);
    assert!(sess.cancel_interaction());
    assert!((sess.scene.rects[0].width - saved_w).abs() < 1e-6);

    // 4. Arrow Head endpoint drag with Shift snaps to 15° steps and supports 1-step Undo.
    sess.select_arrows(&[arrow_id]);
    let (hx, hy) = (sess.scene.arrows[0].x2, sess.scene.arrows[0].y2);
    sess.handle_pointer(PointerKind::Down, hx, hy, hx, hy, 0, false, false);
    sess.handle_pointer(
        PointerKind::Move,
        hx + 70.0,
        hy + 48.0,
        hx + 70.0,
        hy + 48.0,
        0,
        true,
        false,
    );
    sess.handle_pointer(
        PointerKind::Up,
        hx + 70.0,
        hy + 48.0,
        hx + 70.0,
        hy + 48.0,
        0,
        true,
        false,
    );
    let arr = &sess.scene.arrows[0];
    let deg = (arr.y2 - arr.y1).atan2(arr.x2 - arr.x1).to_degrees();
    let snap_rem = (deg / 15.0 - (deg / 15.0).round()).abs();
    assert!(
        snap_rem < 1e-6,
        "Shift arrow drag must snap to 15 deg, got {deg}"
    );
    assert!(sess.undo());
    assert!((sess.scene.arrows[0].x2 - hx).abs() < 1e-6);
    assert!((sess.scene.arrows[0].y2 - hy).abs() < 1e-6);
}

#[test]
fn text_tuning_updates_styles_clamps_skips_noops_and_handles_mixed_selection() {
    use snapdraw_drawer::{TextStylePatch, TextTuningState};

    let mut sess = DrawerSession::default();
    let t1_res = sess.execute_drawer_command(
        "draw.text",
        &json!({ "content": "Pd(OAc)2, 80 °C", "x": 140.0, "y": 110.0 }),
    );
    assert!(t1_res.ok);
    let t1_id = t1_res.result.unwrap()["id"].as_str().unwrap().to_owned();

    let rect_res = sess.execute_drawer_command(
        "draw.addRect",
        &json!({ "x": 80.0, "y": 80.0, "width": 120.0, "height": 80.0 }),
    );
    let rect_id = rect_res.result.unwrap()["id"].as_str().unwrap().to_owned();

    // Selecting only a shape keeps text tuning hidden (`None`).
    sess.select_rects(std::slice::from_ref(&rect_id));
    assert!(sess.selected_text_tuning_state("#111827").is_none());

    // Selecting text exposes default TextTuningState.
    sess.select_texts(std::slice::from_ref(&t1_id));
    let st0: TextTuningState = sess
        .selected_text_tuning_state("#111827")
        .expect("selected text should expose TextTuningState");
    assert_eq!(st0.selected_count, 1);
    assert_eq!(st0.fill, ShapeFieldValue::Same(None));
    assert_eq!(st0.font_size, ShapeFieldValue::Same(16.0));
    assert_eq!(
        st0.font_family,
        ShapeFieldValue::Same("Inter, system-ui, sans-serif".to_owned())
    );
    assert_eq!(st0.bold, ShapeFieldValue::Same(false));
    assert_eq!(st0.italic, ShapeFieldValue::Same(false));
    assert_eq!(st0.underline, ShapeFieldValue::Same(false));

    // Apply formatting + clamping (240 -> 72, 2 -> 8) and skip duplicate no-op.
    assert!(sess.update_selected_texts(TextStylePatch {
        fill: Some(Some("#2563eb".to_owned())),
        font_size: Some(240.0),
        font_family: Some(r#"Georgia, "Times New Roman", serif"#.to_owned()),
        bold: Some(true),
        italic: Some(true),
        underline: Some(true),
    }));
    assert!((sess.scene.texts[0].font_size.unwrap() - 72.0).abs() < 1e-6);
    assert!(sess.update_selected_texts(TextStylePatch {
        font_size: Some(2.0),
        ..Default::default()
    }));
    assert!((sess.scene.texts[0].font_size.unwrap() - 8.0).abs() < 1e-6);
    assert!(sess.update_selected_texts(TextStylePatch {
        font_size: Some(22.0),
        ..Default::default()
    }));
    assert!(!sess.update_selected_texts(TextStylePatch {
        fill: Some(Some("#2563eb".to_owned())),
        font_size: Some(22.0),
        font_family: Some(r#"Georgia, "Times New Roman", serif"#.to_owned()),
        bold: Some(true),
        italic: Some(true),
        underline: Some(true),
    }));

    // Editing content via text.update preserves bold/italic/underline.
    let upd = sess.execute_drawer_command(
        "text.update",
        &json!({ "id": t1_id, "content": "Pd2(dba)3, 90 °C" }),
    );
    assert!(upd.ok);
    assert!(
        sess.scene.texts[0].bold && sess.scene.texts[0].italic && sess.scene.texts[0].underline
    );

    // Clear color -> None + Undo/Redo works atomically.
    sess.select_texts(std::slice::from_ref(&t1_id));
    let clear_res = sess.execute_drawer_command("text.style", &json!({ "clearFill": true }));
    assert!(clear_res.ok);
    assert_eq!(sess.scene.texts[0].fill, None);
    assert!(sess.undo());
    assert_eq!(sess.scene.texts[0].fill.as_deref(), Some("#2563eb"));
    assert!(sess.redo());
    assert_eq!(sess.scene.texts[0].fill, None);

    // Re-apply explicit fill and verify SVG & PNG SVG emit bold/italic/underline attributes.
    assert!(sess.update_selected_texts(TextStylePatch {
        fill: Some(Some("#2563eb".to_owned())),
        ..Default::default()
    }));
    let cache = sess.ensure_render_cache_headless().clone();
    let svg = export_scene_svg_scoped(&sess.scene, &cache, false, "#111827", "", ExportScope::All);
    assert!(svg.contains(r#"font-weight="bold""#), "{svg}");
    assert!(svg.contains(r#"font-style="italic""#), "{svg}");
    assert!(svg.contains(r#"text-decoration="underline""#), "{svg}");
    let png_svg = export_scene_png_svg(&sess.scene, &cache, ExportScope::All);
    assert!(
        png_svg.contains(r#"font-weight="bold""#)
            && png_svg.contains(r#"font-style="italic""#)
            && png_svg.contains(r#"text-decoration="underline""#),
        "{png_svg}"
    );

    // Copy/paste & duplicate preserve bold/italic/underline.
    assert!(sess.copy_selection());
    assert!(sess.paste_clipboard().is_ok());
    assert_eq!(sess.scene.texts.len(), 2);
    assert!(
        sess.scene.texts[1].bold && sess.scene.texts[1].italic && sess.scene.texts[1].underline
    );

    // Multi-select texts with diverging styles -> Mixed -> align both cleanly.
    let t2_res = sess.execute_drawer_command(
        "draw.text",
        &json!({
            "content": "THF, 12 h",
            "x": 260.0,
            "y": 160.0,
            "fontSize": 14.0,
            "fontFamily": "ui-monospace, SFMono-Regular, Menlo, monospace",
            "bold": false,
            "italic": false,
            "underline": false,
        }),
    );
    let t2_id = t2_res.result.unwrap()["id"].as_str().unwrap().to_owned();
    sess.select_texts(&[t1_id.clone(), t2_id.clone()]);
    let mixed = sess
        .selected_text_tuning_state("#111827")
        .expect("multi-selected texts expose state");
    assert_eq!(mixed.selected_count, 2);
    assert_eq!(mixed.fill, ShapeFieldValue::Mixed);
    assert_eq!(mixed.font_size, ShapeFieldValue::Mixed);
    assert_eq!(mixed.font_family, ShapeFieldValue::Mixed);
    assert_eq!(mixed.bold, ShapeFieldValue::Mixed);
    assert_eq!(mixed.italic, ShapeFieldValue::Mixed);
    assert_eq!(mixed.underline, ShapeFieldValue::Mixed);

    // Align bold + size -> Mixed becomes Same while untouched fields remain Mixed.
    assert!(sess.update_selected_texts(TextStylePatch {
        bold: Some(true),
        font_size: Some(18.0),
        ..Default::default()
    }));
    let aligned = sess.selected_text_tuning_state("#111827").unwrap();
    assert_eq!(aligned.bold, ShapeFieldValue::Same(true));
    assert_eq!(aligned.font_size, ShapeFieldValue::Same(18.0));
    assert_eq!(aligned.italic, ShapeFieldValue::Mixed);

    // Simultaneous shape + text selection exposes BOTH tuning states independently.
    let sel_both = sess.execute_drawer_command(
        "selection.set",
        &json!({ "rectIds": [rect_id], "textIds": [t1_id, t2_id] }),
    );
    assert!(sel_both.ok);
    assert!(sess
        .selected_shape_tuning_state("#10b981", "#111827")
        .is_some());
    assert!(sess.selected_text_tuning_state("#111827").is_some());

    // text.insertStyled with bold/italic/underline records exactly 1 undo step.
    let count_before_ins = sess.scene.texts.len();
    let ins = sess.execute_drawer_command(
        "text.insertStyled",
        &json!({
            "content": "1-step atomic styled text",
            "x": 140.0,
            "y": 300.0,
            "bold": true,
            "italic": true,
            "underline": true,
        }),
    );
    assert!(ins.ok);
    assert_eq!(sess.scene.texts.len(), count_before_ins + 1);
    let inserted = sess.scene.texts.last().unwrap();
    assert!(inserted.bold && inserted.italic && inserted.underline);
    assert!(sess.undo(), "1 undo step must remove text.insertStyled");
    assert_eq!(
        sess.scene.texts.len(),
        count_before_ins,
        "text.insertStyled with bold/italic/underline must undo in 1 step"
    );
    assert!(sess.redo());
    assert_eq!(sess.scene.texts.len(), count_before_ins + 1);
    let redone = sess.scene.texts.last().unwrap();
    assert!(redone.bold && redone.italic && redone.underline);
}

#[test]
fn cross_drag_bridging_reconciles_larger_row_hides_invisible_and_reverts() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    let exp = Rc::new(std::cell::RefCell::new(ExperimentState::new()));

    // Setup: mol-1 has 4 atoms (butane, Starting, 120 mg) and mol-2 has 2 atoms (ethane) nearby.
    sess.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 3, "x": 100.0, "y": 150.0 }),
    );
    sess.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 1, "x": 180.0, "y": 210.0 }),
    );
    let summaries = sess.fragment_summaries();
    assert_eq!(summaries.len(), 2);
    let large_mol_id = summaries
        .iter()
        .max_by_key(|f| f.atom_ids.len())
        .unwrap()
        .id
        .clone();
    let small_mol_id = summaries
        .iter()
        .min_by_key(|f| f.atom_ids.len())
        .unwrap()
        .id
        .clone();
    {
        let syncs: Vec<_> = sess
            .fragment_summaries()
            .into_iter()
            .map(|f| f.to_experiment_sync())
            .collect();
        let mut st = exp.borrow_mut();
        st.sync_page("page-1", &syncs).unwrap();
        st.set_role("page-1", &large_mol_id, ExperimentRole::Starting)
            .unwrap();
        st.set_weighed_mass_str("page-1", &large_mol_id, "120")
            .unwrap();
    }

    let src = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.molecule_id == small_mol_id)
        .unwrap()
        .clone();
    let dst = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.molecule_id == large_mol_id)
        .unwrap()
        .clone();

    // 1. Hidden target molecule prevents V->V bridge and falls back cleanly to chain extend.
    sess.hidden_molecules.insert(large_mol_id.0.clone());
    sess.handle_pointer(
        PointerKind::Down,
        src.x,
        src.y,
        src.x,
        src.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        dst.x,
        dst.y,
        dst.x,
        dst.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "extend");
    sess.handle_pointer(
        PointerKind::Cancel,
        dst.x,
        dst.y,
        dst.x,
        dst.y,
        0,
        false,
        false,
    );
    sess.hidden_molecules.clear();

    // 2. Visible V->V drag across molecules shows bridge ghost, reverts off-target, and commits merge.
    sess.handle_pointer(
        PointerKind::Down,
        src.x,
        src.y,
        src.x,
        src.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        dst.x,
        dst.y,
        dst.x,
        dst.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().kind, "bond");
    assert_eq!(sess.hover_summary().mode, "bridge");
    assert_eq!(sess.hover_summary().target_atom_id, Some(dst.id.0));

    // Moving off target smoothly reverts to extend chain preview, then moving back re-arms bridge.
    sess.handle_pointer(
        PointerKind::Move,
        src.x + 120.0,
        src.y + 80.0,
        src.x + 120.0,
        src.y + 80.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "extend");
    sess.handle_pointer(
        PointerKind::Move,
        dst.x,
        dst.y,
        dst.x,
        dst.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "bridge");
    sess.handle_pointer(PointerKind::Up, dst.x, dst.y, dst.x, dst.y, 0, false, false);

    assert_eq!(sess.scene.atoms.len(), 6);
    assert_eq!(sess.scene.bonds.len(), 5);
    assert!(sess
        .scene
        .atoms
        .iter()
        .all(|a| a.molecule_id == large_mol_id));
    {
        let syncs: Vec<_> = sess
            .fragment_summaries()
            .into_iter()
            .map(|f| f.to_experiment_sync())
            .collect();
        exp.borrow_mut().sync_page("page-1", &syncs).unwrap();
        let rows = exp.borrow().rows("page-1").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, large_mol_id);
        assert_eq!(rows[0].role, ExperimentRole::Starting);
        assert_eq!(rows[0].formatted_mass_mg.as_deref(), Some("120"));
    }

    // Undo restores both separate molecules & rows; Redo re-merges.
    assert!(sess.undo());
    {
        let syncs: Vec<_> = sess
            .fragment_summaries()
            .into_iter()
            .map(|f| f.to_experiment_sync())
            .collect();
        exp.borrow_mut().sync_page("page-1", &syncs).unwrap();
        assert_eq!(exp.borrow().rows("page-1").unwrap().len(), 2);
    }
    assert!(sess.redo());
    assert_eq!(sess.scene.bonds.len(), 5);

    // 3. E->V bridge: drag from bond midpoint of ethane onto non-incident vertex -> closes 3-ring.
    let mut sess_ev = DrawerSession::new(DrawerOptions::default());
    sess_ev.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 1, "x": 150.0, "y": 150.0 }),
    );
    sess_ev.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 1, "x": 163.5, "y": 195.0 }),
    );
    let b0 = sess_ev.scene.bonds[0].clone();
    let ba = sess_ev.scene.atoms.iter().find(|a| a.id == b0.a).unwrap();
    let bb = sess_ev.scene.atoms.iter().find(|a| a.id == b0.b).unwrap();
    let mid_x = 0.5 * (ba.x + bb.x);
    let mid_y = 0.5 * (ba.y + bb.y);
    let target_v = sess_ev.scene.atoms[2].clone();
    sess_ev.handle_pointer(
        PointerKind::Down,
        mid_x,
        mid_y,
        mid_x,
        mid_y,
        0,
        false,
        false,
    );
    sess_ev.handle_pointer(
        PointerKind::Move,
        target_v.x,
        target_v.y,
        target_v.x,
        target_v.y,
        0,
        false,
        false,
    );
    assert_eq!(sess_ev.hover_summary().kind, "ring");
    assert_eq!(sess_ev.hover_summary().mode, "bridge");
    assert_eq!(sess_ev.hover_summary().target_atom_id, Some(target_v.id.0));
    sess_ev.handle_pointer(
        PointerKind::Up,
        target_v.x,
        target_v.y,
        target_v.x,
        target_v.y,
        0,
        false,
        false,
    );
    assert_eq!(sess_ev.scene.atoms.len(), 4);
    assert_eq!(sess_ev.scene.bonds.len(), 4);

    // 4. E->E bridge: drag from bond midpoint onto parallel bond midpoint -> closes 4-ring.
    let b1 = sess_ev.scene.bonds[1].clone();
    let b1a = sess_ev.scene.atoms.iter().find(|a| a.id == b1.a).unwrap();
    let b1b = sess_ev.scene.atoms.iter().find(|a| a.id == b1.b).unwrap();
    let m1x = 0.5 * (b1a.x + b1b.x);
    let m1y = 0.5 * (b1a.y + b1b.y);
    // Start fresh with 2 parallel vertical bonds to cleanly verify 4-ring E->E bridge.
    let mut sess_ee = DrawerSession::new(DrawerOptions::default());
    sess_ee.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 1, "x": 150.0, "y": 150.0, "angleDeg": 90.0 }),
    );
    sess_ee.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 1, "x": 182.0, "y": 150.0, "angleDeg": 90.0 }),
    );
    let _ = (m1x, m1y);
    sess_ee.handle_pointer(
        PointerKind::Down,
        150.0,
        163.5,
        150.0,
        163.5,
        0,
        false,
        false,
    );
    sess_ee.handle_pointer(
        PointerKind::Move,
        182.0,
        163.5,
        182.0,
        163.5,
        0,
        false,
        false,
    );
    assert_eq!(sess_ee.hover_summary().kind, "ring");
    assert_eq!(sess_ee.hover_summary().mode, "bridge");
    assert_eq!(sess_ee.hover_summary().segment_count, 2);
    sess_ee.handle_pointer(PointerKind::Up, 182.0, 163.5, 182.0, 163.5, 0, false, false);
    assert_eq!(sess_ee.scene.atoms.len(), 4);
    assert_eq!(sess_ee.scene.bonds.len(), 4);
    assert_eq!(sess_ee.fragment_summaries().len(), 1);
}

#[test]
fn dynamic_edge_drag_phenyl_band_and_all_ring_sizes() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.set_tool("single").unwrap();
    sess.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 1, "x": 200.0, "y": 200.0, "angleDeg": 0.0 }),
    );
    let mid_x = 213.5;
    let mid_y = 200.0;

    sess.handle_pointer(
        PointerKind::Down,
        mid_x,
        mid_y,
        mid_x,
        mid_y,
        0,
        false,
        false,
    );
    let expected = [
        (14.0, 2usize, None),       // 3-ring -> 2 new segments
        (26.0, 3usize, None),       // 4-ring -> 3 new segments
        (36.0, 4usize, None),       // 5-ring -> 4 new segments
        (50.0, 5usize, None),       // 6-ring aliphatic -> 5 new segments, no double bonds
        (68.0, 5usize, Some(true)), // 6-ring phenyl -> 5 new segments, aromatic!
        (88.0, 6usize, None),       // 7-ring -> 6 new segments
        (110.0, 7usize, None),      // 8-ring -> 7 new segments
    ];
    for (dy, segs, arom) in expected {
        sess.handle_pointer(
            PointerKind::Move,
            mid_x,
            mid_y - dy,
            mid_x,
            mid_y - dy,
            0,
            false,
            false,
        );
        let hs = sess.hover_summary();
        assert_eq!(hs.kind, "ring", "drag dy={dy}");
        assert_eq!(hs.mode, "fused", "drag dy={dy}");
        assert_eq!(hs.segment_count, segs, "drag dy={dy}");
        assert_eq!(hs.ring_aromatic, arom, "drag dy={dy}");
    }

    // Move back into phenyl band and commit fused benzene ring
    sess.handle_pointer(
        PointerKind::Move,
        mid_x,
        mid_y - 68.0,
        mid_x,
        mid_y - 68.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Up,
        mid_x,
        mid_y - 68.0,
        mid_x,
        mid_y - 68.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.scene.atoms.len(), 6);
    assert_eq!(sess.scene.bonds.len(), 6);
    let dbl_count = sess
        .scene
        .bonds
        .iter()
        .filter(|b| b.order == BondOrder::Double)
        .count();
    assert_eq!(
        dbl_count, 3,
        "fused phenyl drag must create benzene with 3 double bonds"
    );
    assert!(sess.invalid_valence_atom_ids().is_empty());
    assert!(sess.undo());
    assert_eq!(sess.scene.atoms.len(), 2);
}

#[test]
fn arrow_and_text_hover_ghosts_lifecycle() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.has_dom_text_editor = true;
    sess.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 1, "x": 100.0, "y": 100.0 }),
    );
    let atom0 = sess.scene.atoms[0].pos();

    // 1. Arrow tool emits centered PlaceArrow ghost on empty canvas, clears on atom or drag
    sess.set_tool("arrow").unwrap();
    sess.handle_pointer(
        PointerKind::Move,
        260.0,
        220.0,
        260.0,
        220.0,
        0,
        false,
        false,
    );
    let arr_hs = sess.hover_summary();
    assert_eq!(arr_hs.kind, "arrow");
    assert_eq!(arr_hs.mode, "placeArrow");
    assert_eq!(arr_hs.segment_count, 1);
    let half_len = sess.style.arrow_length_px * 0.5;
    assert_eq!(
        sess.hover.segments[0],
        [260.0 - half_len, 220.0, 260.0 + half_len, 220.0]
    );
    assert_eq!(
        sess.snapshot_json((0.0, 0.0))["hover"]["mode"],
        "placeArrow"
    );

    // Hovering an existing atom suppresses PlaceArrow
    sess.handle_pointer(
        PointerKind::Move,
        atom0.x,
        atom0.y,
        atom0.x,
        atom0.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "none");

    // Clicking empty space commits centered arrow and disables PlaceArrow (1-reaction-arrow limit)
    sess.handle_pointer(
        PointerKind::Move,
        260.0,
        220.0,
        260.0,
        220.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "placeArrow");
    sess.handle_pointer(
        PointerKind::Down,
        260.0,
        220.0,
        260.0,
        220.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "none");
    sess.handle_pointer(PointerKind::Up, 260.0, 220.0, 260.0, 220.0, 0, false, false);
    assert_eq!(sess.scene.arrows.len(), 1);
    assert!((sess.scene.arrows[0].x1 - (260.0 - half_len)).abs() < 1e-6);
    assert!((sess.scene.arrows[0].x2 - (260.0 + half_len)).abs() < 1e-6);
    sess.handle_pointer(
        PointerKind::Move,
        360.0,
        220.0,
        360.0,
        220.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "none");

    // Undo restores PlaceArrow capability
    assert!(sess.undo());
    assert!(sess.scene.arrows.is_empty());
    sess.handle_pointer(
        PointerKind::Move,
        360.0,
        220.0,
        360.0,
        220.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "placeArrow");

    // 2. Text tool emits PlaceText on idle empty canvas, clears on atom, drag, or active text edit
    sess.set_tool("text").unwrap();
    sess.handle_pointer(
        PointerKind::Move,
        320.0,
        180.0,
        320.0,
        180.0,
        0,
        false,
        false,
    );
    let txt_hs = sess.hover_summary();
    assert_eq!(txt_hs.kind, "text");
    assert_eq!(txt_hs.mode, "placeText");
    assert_eq!(sess.hover.new_atoms, vec![Point::new(320.0, 180.0)]);

    // Hovering atom clears PlaceText
    sess.handle_pointer(
        PointerKind::Move,
        atom0.x,
        atom0.y,
        atom0.x,
        atom0.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "none");

    // Clicking empty canvas starts PendingTextCreate -> opens DOM editor -> text_editor_open suppresses PlaceText
    sess.handle_pointer(
        PointerKind::Down,
        320.0,
        180.0,
        320.0,
        180.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "none");
    sess.handle_pointer(PointerKind::Up, 320.0, 180.0, 320.0, 180.0, 0, false, false);
    assert!(sess.text_editor_open);
    sess.handle_pointer(
        PointerKind::Move,
        340.0,
        190.0,
        340.0,
        190.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "none");

    // Committing text clears text_editor_open and hovering existing text clears PlaceText, while empty canvas restores it
    sess.commit_new_text(320.0, 180.0, "THF, 60 C", None, None, None)
        .unwrap();
    sess.handle_pointer(
        PointerKind::Move,
        326.0,
        186.0,
        326.0,
        186.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "none");
    sess.handle_pointer(
        PointerKind::Move,
        460.0,
        300.0,
        460.0,
        300.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "placeText");
}

#[test]
fn ring_template_tool_hover_spiro_fused_drag_and_escape() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    assert!(sess.set_tool("template:NoSuchTemplate").is_err());

    // Arm Pyridine template tool (case-insensitive canonicalization)
    sess.set_tool("template:pyridine").unwrap();
    assert_eq!(sess.active_tool, "template:Pyridine");

    // 1. Blank hover previews Pyridine and single click commits 6 atoms (including N) in 1 undo step
    sess.handle_pointer(
        PointerKind::Move,
        240.0,
        220.0,
        240.0,
        220.0,
        0,
        false,
        false,
    );
    let blank_hs = sess.hover_summary();
    assert_eq!(blank_hs.kind, "ring");
    assert_eq!(blank_hs.mode, "blank");
    assert_eq!(blank_hs.segment_count, 6);
    assert!(sess.hover.new_atom_elements.iter().any(|e| e == "N"));

    sess.handle_pointer(
        PointerKind::Down,
        240.0,
        220.0,
        240.0,
        220.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 240.0, 220.0, 240.0, 220.0, 0, false, false);
    assert_eq!(sess.scene.atoms.len(), 6);
    assert_eq!(sess.scene.bonds.len(), 6);
    assert_eq!(
        sess.scene.atoms.iter().filter(|a| a.element == "N").count(),
        1
    );
    assert_eq!(sess.active_tool, "template:Pyridine");

    // 2. Hover rightmost carbon vertex -> Spiro preview; vertex drag rotates & attaches Pyridine
    let c_atom = sess
        .scene
        .atoms
        .iter()
        .filter(|a| a.element == "C")
        .max_by(|a, b| a.x.total_cmp(&b.x))
        .unwrap()
        .clone();
    sess.handle_pointer(
        PointerKind::Move,
        c_atom.x,
        c_atom.y,
        c_atom.x,
        c_atom.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "spiro");

    sess.handle_pointer(
        PointerKind::Down,
        c_atom.x,
        c_atom.y,
        c_atom.x,
        c_atom.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "drag-grow");
    sess.handle_pointer(
        PointerKind::Move,
        c_atom.x + 42.0,
        c_atom.y - 24.0,
        c_atom.x + 42.0,
        c_atom.y - 24.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "spiro");
    sess.handle_pointer(
        PointerKind::Up,
        c_atom.x + 42.0,
        c_atom.y - 24.0,
        c_atom.x + 42.0,
        c_atom.y - 24.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.scene.atoms.len(), 11);
    assert_eq!(sess.scene.bonds.len(), 12);

    // 3. Hover bond -> Fused preview (+4 atoms); Escape disarms back to single tool
    let b0 = sess.scene.bonds[2].clone();
    let ba = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == b0.a)
        .unwrap()
        .pos();
    let bb = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == b0.b)
        .unwrap()
        .pos();
    let mid = Point::new(0.5 * (ba.x + bb.x), 0.5 * (ba.y + bb.y));
    sess.handle_pointer(
        PointerKind::Move,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "fused");
    sess.handle_pointer(
        PointerKind::Down,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, mid.x, mid.y, mid.x, mid.y, 0, false, false);
    assert_eq!(sess.scene.atoms.len(), 15);
    assert!(sess.undo());
    assert_eq!(sess.scene.atoms.len(), 11);

    assert!(sess.handle_key_down("Escape", false, false, false));
    assert_eq!(sess.active_tool, "single");
}

#[test]
fn first_shell_free_form_vertex_drag_bond_and_spiro_rotation() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 1, "x": 200.0, "y": 240.0, "angleDeg": 0.0 }),
    );
    let tip = sess.scene.atoms[1].pos();
    let ang22 = 22.0_f64.to_radians();
    let drag_in = Point::new(tip.x + 25.0 * ang22.cos(), tip.y + 25.0 * ang22.sin());

    // 1. Single-bond vertex drag inside 1.35 * bond_length rotates smoothly at 22°, Shift snaps to 30°
    sess.set_tool("single").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        tip.x,
        tip.y,
        tip.x,
        tip.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        drag_in.x,
        drag_in.y,
        drag_in.x,
        drag_in.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().segment_count, 1);
    let p_free = sess.hover.new_atoms[0];
    let deg_free = (p_free.y - tip.y).atan2(p_free.x - tip.x).to_degrees();
    assert!((deg_free - 22.0).abs() < 1e-6, "got {deg_free}");

    // Holding Shift snaps first shell to 30°
    sess.handle_pointer(
        PointerKind::Move,
        drag_in.x,
        drag_in.y,
        drag_in.x,
        drag_in.y,
        0,
        true,
        false,
    );
    let p_snap = sess.hover.new_atoms[0];
    let deg_snap = (p_snap.y - tip.y).atan2(p_snap.x - tip.x).to_degrees();
    assert!((deg_snap - 30.0).abs() < 1e-6, "got {deg_snap}");

    // Dragging beyond first shell transitions smoothly into 2-bond 120° IK
    let drag_out = Point::new(tip.x + 52.0 * ang22.cos(), tip.y + 52.0 * ang22.sin());
    sess.handle_pointer(
        PointerKind::Move,
        drag_out.x,
        drag_out.y,
        drag_out.x,
        drag_out.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().segment_count, 2);
    sess.handle_pointer(
        PointerKind::Up,
        drag_out.x,
        drag_out.y,
        drag_out.x,
        drag_out.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.scene.atoms.len(), 4);
    assert!(sess.undo());

    // 2. Ring-6 vertex drag smoothly rotates spiro ring (Shift snaps to 15°)
    sess.set_tool("ring-6").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        tip.x,
        tip.y,
        tip.x,
        tip.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        drag_in.x,
        drag_in.y,
        drag_in.x,
        drag_in.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "spiro");
    let free_cx = sess.hover.new_atoms.iter().map(|p| p.x).sum::<f64>() / 5.0;
    let free_cy = sess.hover.new_atoms.iter().map(|p| p.y).sum::<f64>() / 5.0;
    let free_ring_deg = (free_cy - tip.y).atan2(free_cx - tip.x).to_degrees();
    assert!((free_ring_deg - 22.0).abs() < 5.0, "got {free_ring_deg}");

    sess.handle_pointer(
        PointerKind::Up,
        drag_in.x,
        drag_in.y,
        drag_in.x,
        drag_in.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.scene.atoms.len(), 7);
    assert_eq!(sess.scene.bonds.len(), 7);
}

#[test]
fn proximity_1_3_fusion_hidden_exclusion_and_recenter_view_all_objects() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.camera.width = 1000.0;
    sess.camera.height = 700.0;

    // 1. Bay-region closure via pointer hover + click (0=1-2=3 + phenyl -> 6 atoms, 6 bonds)
    sess.execute_drawer_command(
        "draw.ring",
        &json!({ "sides": 6, "aromatic": true, "x": 220.0, "y": 220.0 }),
    );
    let drop_ids = vec![sess.scene.atoms[4].id, sess.scene.atoms[5].id];
    sess.select_atoms(&drop_ids);
    sess.delete_selected_atoms();
    assert_eq!(sess.scene.atoms.len(), 4);
    assert_eq!(sess.scene.bonds.len(), 3);

    let a1 = sess.scene.atoms[1].pos();
    let a2 = sess.scene.atoms[2].pos();
    let mx = 0.5 * (a1.x + a2.x) + (220.0 - 0.5 * (a1.x + a2.x)) * 0.25;
    let my = 0.5 * (a1.y + a2.y) + (220.0 - 0.5 * (a1.y + a2.y)) * 0.25;
    sess.set_tool("phenyl").unwrap();
    sess.handle_pointer(PointerKind::Move, mx, my, mx, my, 0, false, false);
    assert_eq!(sess.hover_summary().mode, "fused");
    assert_eq!(sess.hover_summary().segment_count, 3);
    sess.handle_pointer(PointerKind::Down, mx, my, mx, my, 0, false, false);
    sess.handle_pointer(PointerKind::Up, mx, my, mx, my, 0, false, false);
    assert_eq!(sess.scene.atoms.len(), 6);
    assert_eq!(sess.scene.bonds.len(), 6);
    assert!(sess.invalid_valence_atom_ids().is_empty());
    assert!(sess.undo());
    assert_eq!(sess.scene.atoms.len(), 4);

    // 2. Hidden molecule excluded from proximity snapping
    let mol_bay = sess.scene.atoms[0].molecule_id.0.clone();
    sess.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 1, "x": a1.x, "y": a1.y, "angleDeg": 0.0 }),
    );
    let separate_bond_mid = Point::new(a1.x + 13.5, a1.y);
    sess.hidden_molecules.insert(mol_bay);
    sess.set_tool("ring-6").unwrap();
    sess.handle_pointer(
        PointerKind::Move,
        separate_bond_mid.x,
        separate_bond_mid.y + 8.0,
        separate_bond_mid.x,
        separate_bond_mid.y + 8.0,
        0,
        false,
        false,
    );
    assert_eq!(
        sess.hover_summary().segment_count,
        5,
        "hidden bay must not snap candidate ring vertices"
    );
    sess.hidden_molecules.clear();

    // 3. recenter_view brings off-origin atoms + arrow + text + rect into padded viewport and skips hidden
    sess.clear_canvas();
    sess.execute_drawer_command(
        "draw.ring",
        &json!({ "sides": 6, "x": 2400.0, "y": -1400.0 }),
    );
    sess.execute_drawer_command("arrow.insertDefault", &json!({ "x": 2500.0, "y": -1410.0 }));
    sess.execute_drawer_command(
        "draw.text",
        &json!({ "content": "Pd/C, H2", "x": 2510.0, "y": -1450.0 }),
    );
    sess.execute_drawer_command(
        "draw.addRect",
        &json!({ "x": 2360.0, "y": -1470.0, "width": 260.0, "height": 120.0 }),
    );

    let rec_res = sess.execute_drawer_command("view.recenter", &json!({}));
    assert!(rec_res.ok, "view.recenter must succeed via command bridge");
    assert!(sess.camera.scale <= 1.0 && sess.camera.scale >= 0.1);
    for a in &sess.scene.atoms {
        let s = sess.camera.world_to_screen(a.x, a.y);
        assert!(
            s.x >= 47.9 && s.x <= 952.1 && s.y >= 55.9 && s.y <= 652.1,
            "atom out of padded recenter viewport: {s:?}"
        );
    }
    let arr = &sess.scene.arrows[0];
    let s1 = sess.camera.world_to_screen(arr.x1, arr.y1);
    let s2 = sess.camera.world_to_screen(arr.x2, arr.y2);
    assert!(s1.x >= 47.9 && s2.x <= 952.1 && s1.y >= 55.9 && s2.y <= 652.1);

    // Hiding all items resets camera cleanly
    for a in &sess.scene.atoms {
        sess.hidden_molecules.insert(a.molecule_id.0.clone());
    }
    for a in &sess.scene.arrows {
        sess.hidden_molecules.insert(a.id.clone());
    }
    for t in &sess.scene.texts {
        sess.hidden_molecules.insert(t.id.clone());
    }
    for r in &sess.scene.rects {
        sess.hidden_molecules.insert(r.id.clone());
    }
    sess.recenter_view();
    assert!(
        (sess.camera.tx).abs() < 1e-6
            && (sess.camera.ty).abs() < 1e-6
            && (sess.camera.scale - 1.0).abs() < 1e-6
    );
}

#[test]
fn pr22_chem_export_abbreviations_stereo_selection_and_cdxml_fidelity() {
    use snapdraw_drawer::{
        export_scene_cdxml, export_scene_cdxml_scoped, export_scene_mol_v2000_scoped,
        export_scene_sdf_scoped, export_scene_smiles_scoped, ExportScope,
    };
    use std::collections::HashSet;

    // 1. Ph-CO2Et exports 11-atom ethyl benzoate MOL/SMILES/SDF, matches SMARTS "C(=O)O", and does NOT collide with toluene
    let drawer = SnapChemDrawer::new(DrawerOptions::default());
    drawer.import_text_auto("Cc1ccccc1", None, true).unwrap();
    let toluene_name = drawer.fragment_summaries()[0].name.clone();
    assert_eq!(toluene_name, "toluene");

    // Change methyl vertex (degree 1 carbon) to CO2Et
    let snap_tol = drawer.scene();
    let deg1_c = snap_tol
        .atoms
        .iter()
        .find(|a| {
            snap_tol
                .bonds
                .iter()
                .filter(|b| b.a == a.id || b.b == a.id)
                .count()
                == 1
        })
        .unwrap()
        .id;
    drawer.apply_atom_label(deg1_c, "CO2Et").unwrap();

    let frags = drawer.fragment_summaries();
    assert_eq!(frags.len(), 1);
    assert_eq!(frags[0].formula, "C9H10O2");
    assert_eq!(frags[0].name, "ethyl benzoate");
    assert_ne!(frags[0].smiles, "Cc1ccccc1");

    let mol_block = drawer.export_mol();
    assert!(
        mol_block.contains(" 11 11  0  0  0  0  0  0  0  0999 V2000"),
        "expected 11 heavy atoms in ethyl benzoate MOL, got:\n{mol_block}"
    );
    let smi = drawer.export_smiles();
    assert!(
        smi.contains("O=C(OCC)") || smi.contains("C(=O)OCC") || smi.contains("CCOC(=O)"),
        "expected ethyl benzoate SMILES, got: {smi}"
    );
    let re_ph_co2et = snapdraw_core::parse_smiles(&smi).unwrap();
    assert_eq!(re_ph_co2et.atoms.len(), 11);

    let sdf = drawer.export_sdf();
    assert!(sdf.contains(" 11 11  0  0  0  0  0  0  0  0999 V2000"));
    assert!(sdf.contains("C9H10O2"));
    assert!(sdf.contains(&smi));

    // Substructure SMARTS "C(=O)O" matches expanded Ph-CO2Et
    let search = drawer.execute_drawer_command("search.substructure", json!({ "query": "C(=O)O" }));
    assert_eq!(
        search.result.as_ref().unwrap()["matchCount"].as_u64(),
        Some(1)
    );

    // CDXML keeps abbreviated vertex and emits <t><s>CO2Et</s></t> (never bare Label="CO2Et")
    let cdxml = export_scene_cdxml(&drawer.scene(), None).unwrap();
    assert!(
        cdxml.contains(">CO2Et</s>") && cdxml.contains("NodeType=\"Nickname\""),
        "CDXML missing <t><s>CO2Et</s></t>:\n{cdxml}"
    );
    assert!(!cdxml.contains("Label=\"CO2Et\""));
    let re_cdxml = snapdraw_core::parse_cdxml(&cdxml).unwrap();
    assert_eq!(re_cdxml.atoms.len(), 7);
    assert!(re_cdxml
        .atoms
        .iter()
        .any(|a| a.label.as_deref() == Some("CO2Et")));

    // 2. Selection-scoped MOL / SMILES / CDXML / SDF exports only selected molecule
    drawer.clear_canvas();
    drawer.import_text_auto("c1ccccc1", None, false).unwrap();
    drawer
        .import_text_auto("c1ccc2ccccc2c1", None, false)
        .unwrap();
    let two_scene = drawer.scene();
    assert_eq!(two_scene.atoms.len(), 16);
    let benzene_id = drawer
        .fragment_summaries()
        .into_iter()
        .find(|f| f.atom_ids.len() == 6)
        .expect("6-atom benzene")
        .id;
    let mol1_atoms: HashSet<AtomId> = two_scene
        .atoms
        .iter()
        .filter(|a| a.molecule_id == benzene_id)
        .map(|a| a.id)
        .collect();
    assert_eq!(mol1_atoms.len(), 6);
    let empty_texts: HashSet<String> = HashSet::new();
    let sel_scope = ExportScope::Selection {
        atom_ids: &mol1_atoms,
        text_ids: &empty_texts,
    };
    let sel_mol = export_scene_mol_v2000_scoped(&two_scene, sel_scope);
    assert!(sel_mol.contains("  6  6  0  0  0  0  0  0  0  0999 V2000"));
    let sel_smi = export_scene_smiles_scoped(&two_scene, sel_scope);
    assert_eq!(sel_smi, "c1ccccc1");
    let sel_sdf = export_scene_sdf_scoped(&two_scene, sel_scope);
    assert_eq!(sel_sdf.matches("$$$$").count(), 1);
    let sel_cdxml = export_scene_cdxml_scoped(&two_scene, sel_scope, None, None).unwrap();
    assert_eq!(sel_cdxml.matches("<fragment ").count(), 1);

    let empty_atoms: HashSet<AtomId> = HashSet::new();
    let empty_scope = ExportScope::Selection {
        atom_ids: &empty_atoms,
        text_ids: &empty_texts,
    };
    assert!(export_scene_sdf_scoped(&two_scene, empty_scope).is_empty());
    assert!(export_scene_cdxml_scoped(&two_scene, empty_scope, None, None).is_err());

    // 3. L-alanine stereo roundtrip + D/T + Ac vs Actinium element
    drawer.clear_canvas();
    drawer
        .import_text_auto("N[C@@H](C)C(=O)O", None, true)
        .unwrap();
    assert_eq!(drawer.stereo_annotations().len(), 1);
    assert_eq!(drawer.stereo_annotations()[0].label, "(S)");
    let ala_smi = drawer.export_smiles();
    drawer.import_text_auto(&ala_smi, None, true).unwrap();
    assert_eq!(drawer.stereo_annotations().len(), 1);
    assert_eq!(drawer.stereo_annotations()[0].label, "(S)");

    // Ac label -> Acetyl (C2H3O attachment) vs apply_atom_element("Ac") -> Actinium
    drawer.clear_canvas();
    drawer.import_text_auto("c1ccccc1C", None, true).unwrap();
    let me_id = drawer
        .scene()
        .atoms
        .iter()
        .find(|a| {
            drawer
                .scene()
                .bonds
                .iter()
                .filter(|b| b.a == a.id || b.b == a.id)
                .count()
                == 1
        })
        .unwrap()
        .id;
    drawer.apply_atom_label(me_id, "Ac").unwrap();
    assert_eq!(drawer.fragment_summaries()[0].formula, "C8H8O");
    drawer.apply_atom_element(me_id, "Ac").unwrap();
    let ac_atom = drawer
        .scene()
        .atoms
        .iter()
        .find(|a| a.id == me_id)
        .unwrap()
        .clone();
    assert_eq!(ac_atom.element, "Ac");
    assert_eq!(ac_atom.label, None);

    // D label -> [2H]c1ccccc1 SMILES & ~79.0532 exact mass
    drawer.apply_atom_label(me_id, "D").unwrap();
    assert_eq!(drawer.fragment_summaries()[0].formula, "C6H6");
    let ph_d_mass = drawer.fragment_summaries()[0].exact_mass.unwrap();
    assert!(
        (ph_d_mass - 79.053_227).abs() < 5e-4,
        "Ph-D mass={ph_d_mass}",
    );
    assert!(drawer.export_smiles().contains("[2H]"));
}

#[test]
fn wheel_scroll_pan_vs_ctrl_wheel_zoom_clamps_to_slider_bounds() {
    let mut sess = DrawerSession::new(DrawerOptions::default());

    // Plain wheel pans by (-dx, -dy) without changing zoom
    sess.handle_wheel(300.0, 220.0, 24.0, -36.0, false);
    assert!((sess.camera.tx - (-24.0)).abs() < 1e-9);
    assert!((sess.camera.ty - 36.0).abs() < 1e-9);
    assert!((sess.camera.scale - 1.0).abs() < 1e-9);

    // Ctrl/Meta+wheel zooms around cursor while keeping cursor world point stationary
    let before = sess.camera.screen_to_world(300.0, 220.0);
    sess.handle_wheel(300.0, 220.0, 0.0, -100.0, true);
    let after = sess.camera.screen_to_world(300.0, 220.0);
    assert!(sess.camera.scale > 1.0);
    assert!((before.x - after.x).abs() < 1e-9 && (before.y - after.y).abs() < 1e-9);

    // Clamp upper bound at 4.0 and lower bound at 0.25
    for _ in 0..40 {
        sess.handle_wheel(300.0, 220.0, 0.0, -100.0, true);
    }
    assert!((sess.camera.scale - 4.0).abs() < 1e-9);
    for _ in 0..60 {
        sess.handle_wheel(300.0, 220.0, 0.0, 100.0, true);
    }
    assert!((sess.camera.scale - 0.25).abs() < 1e-9);
}

#[test]
fn alt_and_ctrl_drag_duplicate_move_atomic_undo_and_static_toggle() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 1, "x": 200.0, "y": 200.0, "angleDeg": 0.0 }),
    );
    sess.execute_drawer_command(
        "draw.text",
        &json!({ "content": "Et3N", "x": 205.0, "y": 225.0 }),
    );
    sess.select_all();
    assert_eq!(sess.selected_atom_ids.len(), 2);
    assert_eq!(sess.selected_text_ids.len(), 1);
    let a0 = sess.scene.atoms[0].pos();
    let undo_base = sess.history.undo_depth();

    // 1. Alt+click (< 6px) leaves selection intact and commits 0 undo frames
    sess.handle_pointer_with_modifiers(
        PointerKind::Down,
        a0.x,
        a0.y,
        a0.x,
        a0.y,
        0,
        false,
        false,
        true,
    );
    assert_eq!(sess.interaction.kind_name(), "pending-duplicate-drag");
    sess.handle_pointer_with_modifiers(
        PointerKind::Move,
        a0.x + 3.0,
        a0.y,
        a0.x + 3.0,
        a0.y,
        0,
        false,
        false,
        true,
    );
    sess.handle_pointer_with_modifiers(
        PointerKind::Up,
        a0.x + 3.0,
        a0.y,
        a0.x + 3.0,
        a0.y,
        0,
        false,
        false,
        true,
    );
    assert_eq!(sess.scene.atoms.len(), 2);
    assert_eq!(sess.selected_atom_ids.len(), 2);
    assert_eq!(sess.history.undo_depth(), undo_base);

    // 2. Alt+drag (>= 6px) duplicates in-place and transitions into SelectionDrag on clones in 1 atomic undo step
    sess.handle_pointer_with_modifiers(
        PointerKind::Down,
        a0.x,
        a0.y,
        a0.x,
        a0.y,
        0,
        false,
        false,
        true,
    );
    sess.handle_pointer_with_modifiers(
        PointerKind::Move,
        a0.x + 40.0,
        a0.y + 30.0,
        a0.x + 40.0,
        a0.y + 30.0,
        0,
        false,
        false,
        true,
    );
    assert_eq!(sess.interaction.kind_name(), "selection-drag");
    assert_eq!(sess.scene.atoms.len(), 4);
    assert_eq!(sess.scene.texts.len(), 2);
    assert_eq!(sess.selected_atom_ids.len(), 2);
    assert!(!sess.selected_atom_ids.contains(&AtomId(1)));
    sess.handle_pointer_with_modifiers(
        PointerKind::Up,
        a0.x + 40.0,
        a0.y + 30.0,
        a0.x + 40.0,
        a0.y + 30.0,
        0,
        false,
        false,
        true,
    );
    assert_eq!(sess.history.undo_depth(), undo_base + 1);
    assert!((sess.scene.atoms[0].x - a0.x).abs() < 1e-6);
    assert!((sess.scene.atoms[2].x - (a0.x + 40.0)).abs() < 1e-6);
    assert!((sess.scene.atoms[2].y - (a0.y + 30.0)).abs() < 1e-6);
    assert!(sess.undo());
    assert_eq!(sess.scene.atoms.len(), 2);
    assert_eq!(sess.scene.texts.len(), 1);
    assert!(sess.redo());
    assert_eq!(sess.scene.atoms.len(), 4);

    // 3. Escape during Ctrl/Cmd+drag duplicate cleanly rolls back clones and restores pre-drag selection
    sess.select_atoms(&[AtomId(1), AtomId(2)]);
    let undo_before_cancel = sess.history.undo_depth();
    sess.handle_pointer_with_modifiers(
        PointerKind::Down,
        a0.x,
        a0.y,
        a0.x,
        a0.y,
        0,
        false,
        true,
        false,
    );
    sess.handle_pointer_with_modifiers(
        PointerKind::Move,
        a0.x + 25.0,
        a0.y,
        a0.x + 25.0,
        a0.y,
        0,
        false,
        true,
        false,
    );
    assert_eq!(sess.scene.atoms.len(), 6);
    assert!(sess.handle_key_down("Escape", false, false, false));
    assert_eq!(sess.scene.atoms.len(), 4);
    assert_eq!(sess.history.undo_depth(), undo_before_cancel);
    assert!(sess.selected_atom_ids.contains(&AtomId(1)));

    // 4. Static Ctrl/Cmd+click (< 6px) on selected atom still toggles it OFF selection
    sess.handle_pointer(PointerKind::Down, a0.x, a0.y, a0.x, a0.y, 0, false, true);
    sess.handle_pointer(PointerKind::Up, a0.x, a0.y, a0.x, a0.y, 0, false, true);
    assert!(!sess.selected_atom_ids.contains(&AtomId(1)));
    assert!(sess.selected_atom_ids.contains(&AtomId(2)));

    // 5. Ctrl/Cmd+drag (>= 6px) duplicates & moves in 1 atomic undo step
    let a1 = sess.scene.atoms[1].pos();
    let undo_before_ctrl_drag = sess.history.undo_depth();
    sess.handle_pointer(PointerKind::Down, a1.x, a1.y, a1.x, a1.y, 0, false, true);
    sess.handle_pointer(
        PointerKind::Move,
        a1.x,
        a1.y + 35.0,
        a1.x,
        a1.y + 35.0,
        0,
        false,
        true,
    );
    sess.handle_pointer(
        PointerKind::Up,
        a1.x,
        a1.y + 35.0,
        a1.x,
        a1.y + 35.0,
        0,
        false,
        true,
    );
    assert_eq!(sess.scene.atoms.len(), 5);
    assert_eq!(sess.history.undo_depth(), undo_before_ctrl_drag + 1);
}

#[test]
fn eraser_drag_marquee_and_lasso_delete_enclosed_items_atomically() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.execute_drawer_command("draw.ring", &json!({ "sides": 6, "x": 160.0, "y": 160.0 }));
    sess.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 1, "x": 380.0, "y": 160.0, "angleDeg": 0.0 }),
    );
    sess.execute_drawer_command(
        "draw.text",
        &json!({ "content": "DCM", "x": 150.0, "y": 210.0 }),
    );
    sess.execute_drawer_command("arrow.insertDefault", &json!({ "x": 130.0, "y": 110.0 }));
    sess.execute_drawer_command(
        "draw.addRect",
        &json!({ "x": 120.0, "y": 100.0, "width": 95.0, "height": 135.0 }),
    );
    // Also place a hidden atom inside the marquee area — must NOT be erased while hidden
    let _ = sess.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 1, "x": 160.0, "y": 160.0, "angleDeg": 90.0 }),
    );
    let hidden_mol = sess.scene.atoms.last().unwrap().molecule_id.0.clone();
    sess.hidden_molecules.insert(hidden_mol.clone());

    sess.set_tool("eraser").unwrap();
    let undo_before = sess.history.undo_depth();

    // Drag Box marquee over left region (enclosing 6-ring + text + arrow + rect, NOT right chain)
    sess.handle_pointer(PointerKind::Down, 100.0, 90.0, 100.0, 90.0, 0, false, false);
    sess.handle_pointer(
        PointerKind::Move,
        250.0,
        260.0,
        250.0,
        260.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "marquee");
    assert_eq!(sess.atoms_inside_drag_selection().len(), 6);
    sess.handle_pointer(PointerKind::Up, 250.0, 260.0, 250.0, 260.0, 0, false, false);

    assert_eq!(sess.history.undo_depth(), undo_before + 1);
    assert_eq!(sess.scene.atoms.len(), 4); // 2 from right chain + 2 from hidden chain
    assert!(sess.scene.texts.is_empty());
    assert!(sess.scene.arrows.is_empty());
    assert!(sess.scene.rects.is_empty());
    assert!(sess.undo());
    assert_eq!(sess.scene.atoms.len(), 10);
    assert_eq!(sess.scene.texts.len(), 1);
    assert_eq!(sess.scene.arrows.len(), 1);
    assert_eq!(sess.scene.rects.len(), 1);

    // Switch to Lasso preference while keeping Eraser tool -> lasso erase remaining right chain
    sess.set_tool("lasso").unwrap();
    sess.set_tool("eraser").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        350.0,
        120.0,
        350.0,
        120.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        440.0,
        120.0,
        440.0,
        120.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        440.0,
        220.0,
        440.0,
        220.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        350.0,
        220.0,
        350.0,
        220.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "lasso");
    sess.handle_pointer(PointerKind::Up, 350.0, 120.0, 350.0, 120.0, 0, false, false);
    assert_eq!(sess.scene.atoms.len(), 8);

    // Empty-area eraser marquee enclosing 0 items adds 0 undo frames
    let undo_empty = sess.history.undo_depth();
    sess.handle_pointer(
        PointerKind::Down,
        600.0,
        400.0,
        600.0,
        400.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        650.0,
        440.0,
        650.0,
        440.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 650.0, 440.0, 650.0, 440.0, 0, false, false);
    assert_eq!(sess.history.undo_depth(), undo_empty);
}

#[test]
fn bond_tools_keyboard_1_2_charge_enter_space_shift_r_and_carbon_guard() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 1, "x": 200.0, "y": 200.0, "angleDeg": 0.0 }),
    );
    let a0 = sess.scene.atoms[0].pos();
    let a1 = sess.scene.atoms[1].pos();
    let mid = Point::new(0.5 * (a0.x + a1.x), 0.5 * (a0.y + a1.y));

    // 1. Tool clicks: double sets/cycles Double; triple sets Triple & extends 180° linearly; mixed-double sets DoubleEither
    sess.set_tool("double").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, mid.x, mid.y, mid.x, mid.y, 0, false, false);
    assert_eq!(sess.scene.bonds[0].order, BondOrder::Double);

    sess.set_tool("mixed-double").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, mid.x, mid.y, mid.x, mid.y, 0, false, false);
    assert_eq!(sess.scene.bonds[0].order, BondOrder::Double);
    assert_eq!(sess.scene.bonds[0].stereo, BondStereo::DoubleEither);

    sess.set_tool("triple").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, mid.x, mid.y, mid.x, mid.y, 0, false, false);
    assert_eq!(sess.scene.bonds[0].order, BondOrder::Triple);
    // Clicking single-neighbor atom a1 with triple tool extends 180° linearly
    sess.handle_pointer(PointerKind::Down, a1.x, a1.y, a1.x, a1.y, 0, false, false);
    sess.handle_pointer(PointerKind::Up, a1.x, a1.y, a1.x, a1.y, 0, false, false);
    assert_eq!(sess.scene.atoms.len(), 3);
    assert_eq!(sess.scene.bonds[1].order, BondOrder::Triple);
    assert!((sess.scene.atoms[2].y - a1.y).abs() < 1e-6);

    // 2. Keyboard `1` / `2` on bond & atom keeps active tool intact; on empty canvas switches tool
    sess.set_tool("ring-6").unwrap();
    sess.handle_pointer(
        PointerKind::Move,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
    assert!(sess.handle_key_down("1", false, false, false));
    assert_eq!(sess.scene.bonds[0].order, BondOrder::Single);
    assert_eq!(sess.active_tool, "ring-6");
    assert!(sess.handle_key_down("2", false, false, false));
    assert_eq!(sess.scene.bonds[0].order, BondOrder::Double);
    assert_eq!(sess.active_tool, "ring-6");

    sess.handle_pointer(PointerKind::Move, a0.x, a0.y, a0.x, a0.y, 0, false, false);
    assert!(sess.handle_key_down("1", false, false, false));
    assert_eq!(sess.scene.atoms.len(), 4);
    assert_eq!(sess.scene.bonds.last().unwrap().order, BondOrder::Single);
    assert_eq!(sess.active_tool, "ring-6");

    // Empty canvas `2` switches tool to "double"
    sess.handle_pointer(
        PointerKind::Move,
        450.0,
        350.0,
        450.0,
        350.0,
        0,
        false,
        false,
    );
    sess.handle_key_down("2", false, false, false);
    assert_eq!(sess.active_tool, "double");

    // 3. +, = (+1) and - (-1) on hovered atom, Space & Enter atom context menu vs off-atom Space pan
    sess.handle_pointer(PointerKind::Move, a0.x, a0.y, a0.x, a0.y, 0, false, false);
    assert!(sess.handle_key_down("+", false, true, false));
    assert_eq!(sess.scene.atoms[0].charge, 1);
    assert!(sess.handle_key_down("=", false, false, false));
    assert_eq!(sess.scene.atoms[0].charge, 2);
    assert!(sess.handle_key_down("-", false, false, false));
    assert_eq!(sess.scene.atoms[0].charge, 1);
    assert!(sess.handle_key_down("-", false, false, false));
    assert_eq!(sess.scene.atoms[0].charge, 0);

    // 3b. Immediate ring placement/fusion on `0` and `3`-`8` over hovered atom/bond
    let atoms_before_ring_key = sess.scene.atoms.len();
    assert!(sess.handle_key_down("5", false, false, false));
    assert_eq!(sess.scene.atoms.len(), atoms_before_ring_key + 4);
    assert!(sess.undo());
    assert_eq!(sess.scene.atoms.len(), atoms_before_ring_key);

    assert!(sess.handle_key_down(" ", false, false, false));
    assert!(!sess.space_held);
    assert!(matches!(
        sess.pending_overlay,
        OverlayRequest::ContextMenu {
            atom_id: Some(_),
            ..
        }
    ));
    sess.pending_overlay = OverlayRequest::None;
    assert!(sess.handle_key_down("Enter", false, false, false));
    assert!(matches!(
        sess.pending_overlay,
        OverlayRequest::ContextMenu {
            atom_id: Some(_),
            ..
        }
    ));
    sess.close_all_overlays();
    sess.pending_overlay = OverlayRequest::None;

    // Off-atom Space arms panning cursor
    sess.handle_pointer(
        PointerKind::Move,
        450.0,
        350.0,
        450.0,
        350.0,
        0,
        false,
        false,
    );
    assert!(sess.handle_key_down(" ", false, false, false));
    assert!(sess.space_held);
    assert_eq!(sess.canvas_cursor(), "grab");
    sess.handle_key_up(" ", false);
    assert!(!sess.space_held);

    // 4. Shift+R rotates -15° when selected, R rotates +15°
    sess.select_all();
    let before_rot = sess.scene.atoms[0].pos();
    assert!(sess.handle_key_down("R", false, true, false));
    let after_ccw = sess.scene.atoms[0].pos();
    assert!((after_ccw.x - before_rot.x).hypot(after_ccw.y - before_rot.y) > 0.5);
    assert!(sess.handle_key_down("r", false, false, false));
    let after_cw = sess.scene.atoms[0].pos();
    assert!((after_cw.x - before_rot.x).hypot(after_cw.y - before_rot.y) < 1e-6);

    // 5. Ctrl+ +/-/0 zoom shortcuts
    assert!(sess.handle_key_down("+", true, true, false));
    assert_eq!(sess.zoom_percent(), 125);
    assert!(sess.handle_key_down("-", true, false, false));
    assert_eq!(sess.zoom_percent(), 100);
    assert!(sess.handle_key_down("+", true, false, false));
    assert!(sess.handle_key_down("0", true, false, false));
    assert_eq!(sess.zoom_percent(), 100);

    // 6. atom-C converts heteroatom back to C AND places standalone C on empty canvas
    sess.set_tool("atom-O").unwrap();
    sess.handle_pointer(PointerKind::Down, a0.x, a0.y, a0.x, a0.y, 0, false, false);
    sess.handle_pointer(PointerKind::Up, a0.x, a0.y, a0.x, a0.y, 0, false, false);
    assert_eq!(sess.scene.atoms[0].element, "O");
    sess.set_tool("atom-C").unwrap();
    sess.handle_pointer(PointerKind::Down, a0.x, a0.y, a0.x, a0.y, 0, false, false);
    sess.handle_pointer(PointerKind::Up, a0.x, a0.y, a0.x, a0.y, 0, false, false);
    assert_eq!(sess.scene.atoms[0].element, "C");
    let count_before_blank_c = sess.scene.atoms.len();
    sess.handle_pointer(
        PointerKind::Down,
        500.0,
        350.0,
        500.0,
        350.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 500.0, 350.0, 500.0, 350.0, 0, false, false);
    assert_eq!(sess.scene.atoms.len(), count_before_blank_c + 1);
    assert_eq!(sess.scene.atoms.last().unwrap().element, "C");

    // 7. Ionic tool does NOT preview/grow covalent C-C chains and does NOT overwrite Double bond with Single
    sess.set_tool("ionic").unwrap();
    sess.handle_pointer(PointerKind::Move, a0.x, a0.y, a0.x, a0.y, 0, false, false);
    assert_eq!(sess.hover_summary().mode, "none");
    let double_idx = sess
        .scene
        .bonds
        .iter()
        .position(|b| b.order == BondOrder::Double)
        .unwrap();
    let da = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == sess.scene.bonds[double_idx].a)
        .unwrap()
        .pos();
    let db = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == sess.scene.bonds[double_idx].b)
        .unwrap()
        .pos();
    let dmid = Point::new(0.5 * (da.x + db.x), 0.5 * (da.y + db.y));
    sess.handle_pointer(
        PointerKind::Down,
        dmid.x,
        dmid.y,
        dmid.x,
        dmid.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Up,
        dmid.x,
        dmid.y,
        dmid.x,
        dmid.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.scene.bonds[double_idx].order, BondOrder::Double);

    // 8. Clicking empty canvas in eraser mode while items are selected deletes active selection
    sess.select_all();
    assert!(sess.has_any_selection());
    sess.set_tool("eraser").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        550.0,
        400.0,
        550.0,
        400.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 550.0, 400.0, 550.0, 400.0, 0, false, false);
    assert!(sess.scene.atoms.is_empty());
}

#[test]
fn double_click_component_select_sidebar_multi_select_and_dynamic_cursors() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.execute_drawer_command("draw.ring", &json!({ "sides": 6, "x": 160.0, "y": 160.0 }));
    sess.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 2, "x": 360.0, "y": 160.0, "angleDeg": 0.0 }),
    );
    sess.execute_drawer_command(
        "draw.text",
        &json!({ "content": "THF", "x": 240.0, "y": 260.0 }),
    );
    let txt_id = sess.scene.texts[0].id.clone();
    sess.execute_drawer_command("arrow.insertDefault", &json!({ "x": 240.0, "y": 160.0 }));
    let arr_id = sess.scene.arrows[0].id.clone();

    // 1. Double-clicking an atom or bond selects the entire connected component; text opens inline editor
    let r_atom = sess.scene.atoms[0].pos();
    assert!(sess.handle_double_click(r_atom.x, r_atom.y));
    assert_eq!(sess.selected_atom_ids.len(), 6);

    let c_b0 = &sess.scene.bonds[6];
    let ca1 = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == c_b0.a)
        .unwrap()
        .pos();
    let ca2 = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == c_b0.b)
        .unwrap()
        .pos();
    assert!(sess.handle_double_click(0.5 * (ca1.x + ca2.x), 0.5 * (ca1.y + ca2.y)));
    assert_eq!(sess.selected_atom_ids.len(), 3);

    assert!(sess.handle_double_click(250.0, 268.0));
    assert!(matches!(
        sess.pending_overlay,
        OverlayRequest::TextEditor { text_id: Some(ref id), .. } if id == &txt_id
    ));
    sess.pending_overlay = OverlayRequest::None;
    sess.text_editor_open = false;
    sess.active_editing_text_id = None;

    // 2. Sidebar multi-select: single, Ctrl/Cmd toggle, Shift range select across molecules + shapes
    let frags = sess.fragment_summaries();
    let mol1 = frags[0].id.0.clone();
    let mol2 = frags[1].id.0.clone();
    assert_ne!(mol1, mol2);
    sess.select_sidebar_item(&mol1, false, false);
    assert_eq!(sess.selected_atom_ids.len(), 6);
    sess.select_sidebar_item(&txt_id, false, true);
    assert_eq!(sess.selected_atom_ids.len(), 6);
    assert!(sess.selected_text_ids.contains(&txt_id));
    sess.select_sidebar_item(&mol1, false, true);
    assert!(sess.selected_atom_ids.is_empty());
    assert!(sess.selected_text_ids.contains(&txt_id));

    // Range select from mol1 to txt_id includes mol1, mol2, arr_id, txt_id
    sess.select_sidebar_item(&mol1, false, false);
    sess.select_sidebar_item(&txt_id, true, false);
    assert_eq!(sess.selected_atom_ids.len(), 9);
    assert!(sess.selected_arrow_ids.contains(&arr_id));
    assert!(sess.selected_text_ids.contains(&txt_id));

    // 3. Dynamic cursor checks, canvas-to-sidebar hover sync, and PointerKind::Leave cleanup
    assert_eq!(sess.canvas_cursor(), "crosshair");
    sess.set_tool("text").unwrap();
    sess.handle_pointer(
        PointerKind::Move,
        450.0,
        350.0,
        450.0,
        350.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.canvas_cursor(), "text");
    sess.handle_pointer(
        PointerKind::Move,
        250.0,
        268.0,
        250.0,
        268.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.canvas_cursor(), "grab");

    sess.set_tool("select").unwrap();
    sess.handle_pointer(
        PointerKind::Move,
        450.0,
        350.0,
        450.0,
        350.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.canvas_cursor(), "default");
    sess.select_sidebar_item(&mol1, false, false);
    sess.handle_pointer(
        PointerKind::Move,
        r_atom.x,
        r_atom.y,
        r_atom.x,
        r_atom.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.canvas_cursor(), "grab");
    assert!(sess.hovered_mol_id.is_none());
    assert_eq!(
        sess.hovered_canvas_mol_id().as_ref().map(|m| m.0.as_str()),
        Some(mol1.as_str())
    );
    sess.handle_pointer(PointerKind::Leave, 0.0, 0.0, 0.0, 0.0, 0, false, false);
    assert!(sess.hovered_canvas_mol_id().is_none());
    assert_eq!(sess.hover.mode, snapdraw_core::scene::HoverMode::None);
    sess.handle_pointer(
        PointerKind::Down,
        r_atom.x,
        r_atom.y,
        r_atom.x,
        r_atom.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.canvas_cursor(), "grabbing");
    sess.handle_pointer(
        PointerKind::Up,
        r_atom.x,
        r_atom.y,
        r_atom.x,
        r_atom.y,
        0,
        false,
        false,
    );

    // 4. Empty-canvas click in select mode clears selection AND clears stale hover IDs
    sess.hovered_mol_id = Some(MoleculeId::new(&mol1));
    sess.hovered_text_id = Some(txt_id);
    sess.handle_pointer(
        PointerKind::Down,
        500.0,
        380.0,
        500.0,
        380.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 500.0, 380.0, 500.0, 380.0, 0, false, false);
    assert!(!sess.has_any_selection());
    assert!(sess.hovered_mol_id.is_none());
    assert!(sess.hovered_text_id.is_none());
}

#[test]
fn outward_only_ring_fusion_drawer_session_never_overlaps_single_benzene() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.execute_drawer_command(
        "draw.ring",
        &json!({ "sides": 6, "aromatic": true, "x": 220.0, "y": 220.0 }),
    );
    let b0 = sess.scene.bonds[0].clone();
    let a1 = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == b0.a)
        .unwrap()
        .pos();
    let a2 = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == b0.b)
        .unwrap()
        .pos();
    let mid = Point::new(0.5 * (a1.x + a2.x), 0.5 * (a1.y + a2.y));
    let bz_cen = Point::new(
        sess.scene.atoms.iter().map(|a| a.x).sum::<f64>() / 6.0,
        sess.scene.atoms.iter().map(|a| a.y).sum::<f64>() / 6.0,
    );
    let inward_x = mid.x + (bz_cen.x - mid.x) * 0.25;
    let inward_y = mid.y + (bz_cen.y - mid.y) * 0.25;

    sess.set_tool("phenyl").unwrap();
    sess.handle_pointer(
        PointerKind::Move,
        inward_x,
        inward_y,
        inward_x,
        inward_y,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "fused");
    sess.handle_pointer(
        PointerKind::Down,
        inward_x,
        inward_y,
        inward_x,
        inward_y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Up,
        inward_x,
        inward_y,
        inward_x,
        inward_y,
        0,
        false,
        false,
    );
    assert_eq!(sess.scene.atoms.len(), 10);
    for i in 0..sess.scene.atoms.len() {
        for j in (i + 1)..sess.scene.atoms.len() {
            let d = (sess.scene.atoms[i].x - sess.scene.atoms[j].x)
                .hypot(sess.scene.atoms[i].y - sess.scene.atoms[j].y);
            assert!(d > 10.0, "fused benzene atoms must not overlap: dist={d}");
        }
    }
}

#[test]
fn settings_style_drives_render_cache_and_svg_export_and_resets_cleanly() {
    use snapdraw_drawer::export::{export_scene_svg_with_shapes_stereo_and_style, ExportScope};
    use snapdraw_drawer::render_cache::{
        build_render_cache_with_style, estimate_anchored_label_box, estimate_text_box_size,
    };

    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.execute_drawer_command("draw.ring", &json!({ "sides": 6, "x": 200.0, "y": 200.0 }));
    let a0 = sess.scene.atoms[0].id;
    let b0 = sess.scene.bonds[0].id;
    let _ = sess.apply_atom_label(a0, "O");
    let _ = sess.set_bond_style(b0, snapdraw_drawer::session::BondStyleName::Wedge);

    sess.update_style(&json!({
        "atomFontSizePx": 22.0,
        "labelWeight": 400,
        "useCpkColors": false,
        "bondThicknessPx": 3.0,
        "bondSpacingPx": 9.0,
        "bondWedgePx": 10.0,
        "doubleBondShortening": 0.45,
        "showStereoLabels": false
    }));
    assert!(!sess.show_stereo_labels);

    let cache = build_render_cache_with_style(
        &sess.scene,
        sess.scene_revision,
        &sess.style,
        |el, txt, chg, ar| {
            estimate_anchored_label_box(el, txt, chg, ar, sess.style.atom_font_size_px)
        },
        |content, sz, _| estimate_text_box_size(content, sz),
    );
    let clip_22 = cache.atom_clip_rects.get(&a0).copied().unwrap();

    let empty = std::collections::HashSet::new();
    let svg = export_scene_svg_with_shapes_stereo_and_style(
        &sess.scene,
        &cache,
        false,
        "#123456",
        "#ffffff",
        ExportScope::All,
        &empty,
        &empty,
        sess.show_stereo_labels,
        &sess.style,
    );
    assert!(
        svg.contains(r#"font-size="22.0""#),
        "expected 22.0 font size: {svg}"
    );
    assert!(
        svg.contains(r#"font-weight="400""#),
        "expected 400 weight: {svg}"
    );
    assert!(
        svg.contains(r##"fill="#123456""##),
        "monochrome CPK=off must use bond color: {svg}"
    );
    assert!(
        svg.contains(r#"stroke-width="3.00""#),
        "expected 3.00 bond stroke: {svg}"
    );

    // Default style yields smaller clip box & restores showStereoLabels=true on reset_style
    sess.reset_style();
    assert!(sess.show_stereo_labels);
    assert_eq!(sess.style.label_weight, 600);
    let default_cache = build_render_cache_with_style(
        &sess.scene,
        sess.scene_revision,
        &sess.style,
        |el, txt, chg, ar| {
            estimate_anchored_label_box(el, txt, chg, ar, sess.style.atom_font_size_px)
        },
        |content, sz, _| estimate_text_box_size(content, sz),
    );
    let clip_def = default_cache.atom_clip_rects.get(&a0).copied().unwrap();
    assert!(
        (clip_22[2] - clip_22[0]) > (clip_def[2] - clip_def[0]),
        "larger atomFontSizePx must expand computed label clip box"
    );
}

#[test]
fn c_key_centers_view_when_not_hovering_atom_and_space_tap_opens_context_menu() {
    use snapdraw_drawer::session::OverlayRequest;

    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.camera.width = 900.0;
    sess.camera.height = 600.0;
    sess.execute_drawer_command(
        "draw.ring",
        &json!({ "sides": 6, "x": 1600.0, "y": -900.0 }),
    );
    let a0_id = sess.scene.atoms[0].id;
    let a0_pos = sess.scene.atoms[0].pos();
    let _ = sess.apply_atom_label(a0_id, "N");

    // 1. Plain C with no hovered atom centers view onto off-screen ring
    assert!(sess.handle_key_down("c", false, false, false));
    let s0 = sess.camera.world_to_screen(a0_pos.x, a0_pos.y);
    assert!(
        s0.x >= 40.0 && s0.x <= 860.0 && s0.y >= 40.0 && s0.y <= 560.0,
        "C shortcut must center off-screen structure into viewport: {s0:?}"
    );

    // 2. Hovering atom N + pressing C restores element to C without re-centering away
    sess.handle_pointer(
        PointerKind::Move,
        s0.x,
        s0.y,
        a0_pos.x,
        a0_pos.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().target_atom_id, Some(a0_id.0));
    assert!(sess.handle_key_down("c", false, false, false));
    assert_eq!(sess.scene.atoms[0].element, "C");

    // 3. Spacebar tap over hovered atom opens Atom context menu; tapping again closes it
    assert!(sess.handle_key_down(" ", false, false, false));
    sess.handle_key_up(" ", false);
    assert!(matches!(
        sess.pending_overlay,
        OverlayRequest::ContextMenu {
            atom_id: Some(id),
            ..
        } if id == a0_id
    ));
    sess.pending_overlay = OverlayRequest::None;
    assert!(sess.handle_key_down(" ", false, false, false));
    sess.handle_key_up(" ", false);
    assert!(matches!(sess.pending_overlay, OverlayRequest::CloseAll));
    sess.pending_overlay = OverlayRequest::None;

    // 4. Off-atom Space + drag pan must NOT open context menu on keyup
    sess.handle_pointer(
        PointerKind::Move,
        200.0,
        200.0,
        200.0,
        200.0,
        0,
        false,
        false,
    );
    assert!(sess.handle_key_down(" ", false, false, false));
    sess.handle_pointer(
        PointerKind::Down,
        200.0,
        200.0,
        200.0,
        200.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        240.0,
        220.0,
        200.0,
        200.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 240.0, 220.0, 200.0, 200.0, 0, false, false);
    sess.handle_key_up(" ", false);
    assert!(
        matches!(sess.pending_overlay, OverlayRequest::None),
        "Spacebar drag pan must not open context menu"
    );
}

#[test]
fn clean_2d_honors_style_bond_length_setting() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.execute_drawer_command("draw.ring", &json!({ "sides": 6, "x": 200.0, "y": 200.0 }));
    sess.update_style(&json!({ "bondLengthPx": 36.0 }));
    assert!(sess.clean_selection_or_all().unwrap());
    let b = &sess.scene.bonds[0];
    let a1 = sess.scene.atoms.iter().find(|a| a.id == b.a).unwrap();
    let a2 = sess.scene.atoms.iter().find(|a| a.id == b.b).unwrap();
    let len = (a2.x - a1.x).hypot(a2.y - a1.y);
    assert!(
        (len - 36.0).abs() < 0.2,
        "Clean 2D must normalize bond length to style.bond_length_px=36, got {len}"
    );
}

#[test]
fn hidden_items_cannot_be_canvas_selected_and_sidebar_click_unhides_and_selects() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.execute_drawer_command("draw.ring", &json!({ "sides": 6, "x": 180.0, "y": 220.0 }));
    sess.execute_drawer_command(
        "draw.chain",
        &json!({ "length": 2, "x": 380.0, "y": 220.0, "angleDeg": 0.0 }),
    );
    sess.execute_drawer_command("arrow.insertDefault", &json!({ "x": 280.0, "y": 220.0 }));
    sess.execute_drawer_command(
        "draw.text",
        &json!({ "content": "THF", "x": 265.0, "y": 175.0 }),
    );
    sess.execute_drawer_command(
        "draw.addRect",
        &json!({ "x": 140.0, "y": 150.0, "width": 95.0, "height": 140.0 }),
    );

    let ring_mol_id = sess.scene.atoms[0].molecule_id.0.clone();
    let chain_mol_id = sess.scene.atoms[6].molecule_id.0.clone();
    let ring_a0 = sess.scene.atoms[0].pos();
    let arrow_id = sess.scene.arrows[0].id.clone();
    let text_id = sess.scene.texts[0].id.clone();
    let rect_id = sess.scene.rects[0].id.clone();

    // 1. Hiding already-selected items immediately deselects them
    sess.select_all();
    assert_eq!(sess.selected_atom_ids.len(), 9);
    assert_eq!(sess.selected_arrow_ids.len(), 1);
    assert_eq!(sess.selected_text_ids.len(), 1);
    assert_eq!(sess.selected_rect_ids.len(), 1);

    assert!(!sess.toggle_item_visibility(&ring_mol_id));
    assert!(!sess.toggle_item_visibility(&arrow_id));
    assert!(!sess.toggle_item_visibility(&text_id));
    assert!(!sess.toggle_item_visibility(&rect_id));

    assert_eq!(
        sess.selected_atom_ids.len(),
        3,
        "hiding benzene must deselect its 6 atoms while keeping visible propane selected"
    );
    assert!(sess.selected_arrow_ids.is_empty());
    assert!(sess.selected_text_ids.is_empty());
    assert!(sess.selected_rect_ids.is_empty());

    // 2. Box marquee drag across the ENTIRE canvas must skip hidden molecule, arrow, text, and rect
    sess.set_tool("select").unwrap();
    sess.handle_pointer(PointerKind::Down, 80.0, 100.0, 80.0, 100.0, 0, false, false);
    sess.handle_pointer(
        PointerKind::Move,
        500.0,
        350.0,
        500.0,
        350.0,
        0,
        false,
        false,
    );
    assert_eq!(
        sess.atoms_inside_drag_selection().len(),
        3,
        "marquee preview must exclude hidden atoms"
    );
    assert!(sess.arrows_inside_drag_selection().is_empty());
    assert!(sess.texts_inside_drag_selection().is_empty());
    assert!(sess.rects_inside_drag_selection().is_empty());
    sess.handle_pointer(PointerKind::Up, 500.0, 350.0, 500.0, 350.0, 0, false, false);
    assert_eq!(sess.selected_atom_ids.len(), 3);
    assert!(sess.selected_atom_ids.iter().all(|id| {
        sess.scene
            .atoms
            .iter()
            .find(|a| a.id == *id)
            .is_some_and(|a| a.molecule_id.0 == chain_mol_id)
    }));
    assert!(sess.selected_arrow_ids.is_empty());
    assert!(sess.selected_text_ids.is_empty());
    assert!(sess.selected_rect_ids.is_empty());

    // 3. Lasso drag over hidden benzene coordinates must NOT select hidden atoms
    sess.set_tool("lasso").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        110.0,
        140.0,
        110.0,
        140.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        260.0,
        140.0,
        260.0,
        140.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        260.0,
        310.0,
        260.0,
        310.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        110.0,
        310.0,
        110.0,
        310.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 110.0, 140.0, 110.0, 140.0, 0, false, false);
    assert!(
        sess.selected_atom_ids.is_empty(),
        "lasso over hidden benzene must select nothing"
    );

    // 4. Plain click & double-click over hidden benzene atom must NOT select it
    sess.set_tool("select").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        ring_a0.x,
        ring_a0.y,
        ring_a0.x,
        ring_a0.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Up,
        ring_a0.x,
        ring_a0.y,
        ring_a0.x,
        ring_a0.y,
        0,
        false,
        false,
    );
    assert!(sess.selected_atom_ids.is_empty());
    assert!(!sess.handle_double_click(ring_a0.x, ring_a0.y));
    assert!(sess.selected_atom_ids.is_empty());

    // 5. Ctrl+A (select_all) must select ONLY visible items
    sess.select_all();
    assert_eq!(sess.selected_atom_ids.len(), 3);
    assert!(sess.selected_arrow_ids.is_empty());
    assert!(sess.selected_text_ids.is_empty());
    assert!(sess.selected_rect_ids.is_empty());

    // 6. Hover-delete and Eraser marquee over hidden benzene must NOT delete hidden items
    sess.clear_selection();
    sess.handle_pointer(
        PointerKind::Move,
        ring_a0.x,
        ring_a0.y,
        ring_a0.x,
        ring_a0.y,
        0,
        false,
        false,
    );
    assert!(!sess.delete_hovered_target());
    assert_eq!(sess.scene.atoms.len(), 9);

    sess.set_tool("eraser").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        110.0,
        140.0,
        110.0,
        140.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        260.0,
        310.0,
        260.0,
        310.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 260.0, 310.0, 260.0, 310.0, 0, false, false);
    assert_eq!(
        sess.scene.atoms.len(),
        9,
        "eraser marquee over hidden benzene must not delete hidden atoms"
    );
    assert_eq!(sess.scene.rects.len(), 1);

    // 7. Substructure search skips hidden benzene
    let search = sess.search_substructure("c1ccccc1");
    assert_eq!(search["matchCount"].as_u64(), Some(0));
    assert!(sess.selected_atom_ids.is_empty());

    // 8. Clicking the hidden row in the project table unhides AND selects it simultaneously
    sess.select_sidebar_item(&ring_mol_id, false, false);
    assert!(
        !sess.hidden_molecules.contains(&ring_mol_id),
        "clicking hidden molecule row must unhide it"
    );
    assert_eq!(
        sess.selected_atom_ids.len(),
        6,
        "clicking hidden molecule row must select its 6 atoms immediately"
    );

    // Ctrl+click on hidden arrow row unhides AND adds it to selection
    sess.select_sidebar_item(&arrow_id, false, true);
    assert!(!sess.hidden_molecules.contains(&arrow_id));
    assert!(sess.selected_arrow_ids.contains(&arrow_id));
    assert_eq!(sess.selected_atom_ids.len(), 6);

    // Plain click on hidden text & rect rows unhides + selects each
    sess.select_sidebar_item(&text_id, false, false);
    assert!(!sess.hidden_molecules.contains(&text_id));
    assert!(sess.selected_text_ids.contains(&text_id));

    sess.select_sidebar_item(&rect_id, false, false);
    assert!(!sess.hidden_molecules.contains(&rect_id));
    assert!(sess.selected_rect_ids.contains(&rect_id));
}

#[test]
fn drag_selected_from_drawing_tools_and_full_cursor_matrix() {
    let mut sess = DrawerSession::new(DrawerOptions::default());
    sess.execute_drawer_command("draw.ring", &json!({ "sides": 6, "x": 160.0, "y": 160.0 }));
    let arr_id = sess.create_visual_arrow(Some(320.0), Some(150.0)).unwrap();
    let txt_id = sess
        .commit_new_text(340.0, 220.0, "reagent", None, None, None)
        .unwrap();
    let rect_id = sess.add_visual_rect(320.0, 260.0, 90.0, 50.0, false, None);

    // 1. In ring-6 and atom-O tools, hovering & dragging selected molecule shows grab -> grabbing and translates atom coords
    let ring_atom = sess.scene.atoms[0].pos();
    sess.select_all();
    for tool in ["ring-6", "atom-O"] {
        sess.set_tool(tool).unwrap();
        sess.handle_pointer(
            PointerKind::Move,
            ring_atom.x,
            ring_atom.y,
            ring_atom.x,
            ring_atom.y,
            0,
            false,
            false,
        );
        assert_eq!(sess.canvas_cursor(), "grab", "tool={tool}");
        assert_eq!(
            sess.hover.mode,
            snapdraw_core::scene::HoverMode::None,
            "ghost must be suppressed when hovering selected atom under {tool}"
        );
        assert_eq!(sess.hover.target_atom_id, Some(sess.scene.atoms[0].id));

        // Alt held over selected item switches cursor to "copy"
        sess.handle_pointer_with_modifiers(
            PointerKind::Move,
            ring_atom.x,
            ring_atom.y,
            ring_atom.x,
            ring_atom.y,
            0,
            false,
            false,
            true,
        );
        assert_eq!(sess.canvas_cursor(), "copy", "tool={tool}");
        sess.handle_pointer_with_modifiers(
            PointerKind::Move,
            ring_atom.x,
            ring_atom.y,
            ring_atom.x,
            ring_atom.y,
            0,
            false,
            false,
            false,
        );

        let before = sess.scene.atoms[0].pos();
        sess.handle_pointer(
            PointerKind::Down,
            before.x,
            before.y,
            before.x,
            before.y,
            0,
            false,
            false,
        );
        assert_eq!(sess.interaction.kind_name(), "selection-drag");
        assert_eq!(sess.canvas_cursor(), "grabbing");
        sess.handle_pointer(
            PointerKind::Move,
            before.x + 24.0,
            before.y + 12.0,
            before.x + 24.0,
            before.y + 12.0,
            0,
            false,
            false,
        );
        sess.handle_pointer(
            PointerKind::Up,
            before.x + 24.0,
            before.y + 12.0,
            before.x + 24.0,
            before.y + 12.0,
            0,
            false,
            false,
        );
        let after = sess.scene.atoms[0].pos();
        assert!((after.x - (before.x + 24.0)).abs() < 1e-6);
        assert!((after.y - (before.y + 12.0)).abs() < 1e-6);
        assert!(!sess.selected_atom_ids.is_empty());
        assert!(sess.undo());
        assert!((sess.scene.atoms[0].x - before.x).abs() < 1e-6);
    }

    // 2. Priority 2.95: In drawing tool "single", clicking/dragging an UNSELECTED arrow/text/rect selects & drags it
    sess.clear_selection();
    sess.set_tool("single").unwrap();
    let arr0 = sess
        .scene
        .arrows
        .iter()
        .find(|a| a.id == arr_id)
        .unwrap()
        .clone();
    let arr_mid = Point::new(0.5 * (arr0.x1 + arr0.x2), 0.5 * (arr0.y1 + arr0.y2));
    sess.handle_pointer(
        PointerKind::Move,
        arr_mid.x,
        arr_mid.y,
        arr_mid.x,
        arr_mid.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.canvas_cursor(), "grab");
    sess.handle_pointer(
        PointerKind::Down,
        arr_mid.x,
        arr_mid.y,
        arr_mid.x,
        arr_mid.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "selection-drag");
    sess.handle_pointer(
        PointerKind::Move,
        arr_mid.x + 15.0,
        arr_mid.y + 10.0,
        arr_mid.x + 15.0,
        arr_mid.y + 10.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Up,
        arr_mid.x + 15.0,
        arr_mid.y + 10.0,
        arr_mid.x + 15.0,
        arr_mid.y + 10.0,
        0,
        false,
        false,
    );
    let arr1 = sess
        .scene
        .arrows
        .iter()
        .find(|a| a.id == arr_id)
        .unwrap()
        .clone();
    assert!((arr1.x1 - (arr0.x1 + 15.0)).abs() < 1e-6);
    assert!(sess.selected_arrow_ids.contains(&arr_id));
    assert!(sess.undo());

    sess.clear_selection();
    sess.handle_pointer(
        PointerKind::Move,
        348.0,
        226.0,
        348.0,
        226.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.canvas_cursor(), "grab");
    sess.handle_pointer(
        PointerKind::Down,
        348.0,
        226.0,
        348.0,
        226.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "selection-drag");
    sess.handle_pointer(
        PointerKind::Move,
        368.0,
        226.0,
        368.0,
        226.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 368.0, 226.0, 368.0, 226.0, 0, false, false);
    let t1 = sess.scene.texts.iter().find(|t| t.id == txt_id).unwrap();
    assert!((t1.x - 360.0).abs() < 1e-6);
    assert!(sess.selected_text_ids.contains(&txt_id));
    assert!(sess.undo());

    // 3. Full cursor matrix: resize handles, eraser, pan, select unselected atom vs empty canvas, crosshair
    sess.select_rects(std::slice::from_ref(&rect_id));
    sess.set_tool("single").unwrap();
    // NW corner (320, 260) -> nwse-resize; NE corner (410, 260) -> nesw-resize
    sess.handle_pointer(
        PointerKind::Move,
        320.0,
        260.0,
        320.0,
        260.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.canvas_cursor(), "nwse-resize");
    sess.handle_pointer(
        PointerKind::Move,
        410.0,
        260.0,
        410.0,
        260.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.canvas_cursor(), "nesw-resize");
    sess.handle_pointer(
        PointerKind::Down,
        410.0,
        260.0,
        410.0,
        260.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.canvas_cursor(), "nesw-resize");
    sess.handle_pointer(PointerKind::Up, 410.0, 260.0, 410.0, 260.0, 0, false, false);

    sess.clear_selection();
    sess.set_tool("eraser").unwrap();
    assert_eq!(sess.canvas_cursor(), "not-allowed");

    sess.set_tool("pan").unwrap();
    assert_eq!(sess.canvas_cursor(), "grab");

    let atom0 = sess.scene.atoms[0].pos();
    sess.set_tool("select").unwrap();
    sess.handle_pointer(PointerKind::Move, 50.0, 50.0, 50.0, 50.0, 0, false, false);
    assert_eq!(sess.canvas_cursor(), "default");
    sess.handle_pointer(
        PointerKind::Move,
        atom0.x,
        atom0.y,
        atom0.x,
        atom0.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.canvas_cursor(), "pointer");

    sess.set_tool("single").unwrap();
    assert_eq!(sess.canvas_cursor(), "crosshair");

    // 4. Dynamic edge-drag ring hysteresis holds steady across +/- 2px wiggle at ratio 2.20
    let a1 = sess.scene.atoms[0].pos();
    let a2 = sess.scene.atoms[1].pos();
    let mid = Point::new(0.5 * (a1.x + a2.x), 0.5 * (a1.y + a2.y));
    let seg_len = (a2.x - a1.x).hypot(a2.y - a1.y);
    let mut nx = -(a2.y - a1.y) / seg_len;
    let mut ny = (a2.x - a1.x) / seg_len;
    if nx * (mid.x - 160.0) + ny * (mid.y - 160.0) < 0.0 {
        nx = -nx;
        ny = -ny;
    }
    sess.handle_pointer(
        PointerKind::Down,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
    let move_ring = |s: &mut DrawerSession, d: f64| {
        let px = mid.x + nx * d;
        let py = mid.y + ny * d;
        s.handle_pointer(PointerKind::Move, px, py, px, py, 0, false, false);
        s.hover_summary()
    };
    assert_eq!(move_ring(&mut sess, 52.0).ring_aromatic, None);
    // Boundary ratio = 2.20 => 59.4px; jitter to 60.5px (< 62.1px) holds aliphatic 6-ring
    assert_eq!(move_ring(&mut sess, 60.5).ring_aromatic, None);
    assert_eq!(move_ring(&mut sess, 66.0).ring_aromatic, Some(true));
    // Jitter back to 58.0px (> 56.7px) holds phenyl
    assert_eq!(move_ring(&mut sess, 58.0).ring_aromatic, Some(true));
    sess.handle_pointer(
        PointerKind::Cancel,
        mid.x,
        mid.y,
        mid.x,
        mid.y,
        0,
        false,
        false,
    );
}

#[test]
fn drawer_policy_di_style_fingerprint_and_bounded_cache() {
    use snapdraw_core::policy::{EditorPolicy, GesturePolicy, HitTestPolicy};

    // 1. Constructor DI flows into HitTestPolicy and GesturePolicy behavior
    let custom_policy = EditorPolicy {
        hit_test: HitTestPolicy {
            atom_radius_px: 3.0,
            ..HitTestPolicy::default()
        },
        gesture: GesturePolicy {
            drag_activation_px: 15.0,
            nudge_step_px: 25.0,
            zoom_step_in: 1.5,
            ..GesturePolicy::default()
        },
        ..EditorPolicy::default()
    };
    let mut sess = DrawerSession::new(DrawerOptions {
        policy: custom_policy,
        ..DrawerOptions::default()
    });
    sess.set_tool("single").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        100.0,
        100.0,
        100.0,
        100.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 100.0, 100.0, 100.0, 100.0, 0, false, false);
    let a0 = sess.scene.atoms[0].pos();
    // 5px offset exceeds tight 3.0px atom_radius_px
    let hover = sess.compute_hover_at(a0.x + 5.0, a0.y);
    assert_eq!(hover.target_atom_id, None);
    // 10px empty-canvas drag stays pending because drag_activation_px = 15.0; 16px enters marquee
    sess.handle_pointer(
        PointerKind::Down,
        300.0,
        300.0,
        300.0,
        300.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        310.0,
        300.0,
        310.0,
        300.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "pending-empty-drag");
    sess.handle_pointer(
        PointerKind::Move,
        316.0,
        300.0,
        316.0,
        300.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "marquee");
    sess.handle_pointer(
        PointerKind::Cancel,
        316.0,
        300.0,
        316.0,
        300.0,
        0,
        false,
        false,
    );
    // Nudge uses injected 25.0px step, zoom_in uses injected 1.5x factor
    let before_x = sess.scene.atoms[0].x;
    sess.select_atoms(&[sess.scene.atoms[0].id]);
    assert!(sess.handle_key_down("ArrowRight", false, false, false));
    assert!((sess.scene.atoms[0].x - (before_x + 25.0)).abs() < 1e-6);
    let scale_before = sess.camera.scale;
    sess.zoom_in();
    assert!((sess.camera.scale - scale_before * 1.5).abs() < 1e-6);

    // 2. Direct mutation of EditorStyleSettings invalidates RenderCache via style_fingerprint
    let mut style_sess = DrawerSession::new(DrawerOptions::default());
    style_sess.set_tool("single").unwrap();
    style_sess.handle_pointer(
        PointerKind::Down,
        120.0,
        120.0,
        120.0,
        120.0,
        0,
        false,
        false,
    );
    style_sess.handle_pointer(PointerKind::Up, 120.0, 120.0, 120.0, 120.0, 0, false, false);
    let aid = style_sess.scene.atoms[0].id;
    let _ = style_sess.apply_atom_element(aid, "O");
    let measure_box = |_text: &str, _font: &str, _sz: i32, _bold: bool| [0.0, 0.0, 14.0, 14.0];
    let measure_text =
        |t: &str, fs: f64, _f: &str, _b: bool, _i: bool| (t.len() as f64 * fs * 0.5, fs);
    let fp1 = style_sess
        .ensure_render_cache_with_styled_text(measure_box, measure_text)
        .style_fingerprint;
    let rev_before = style_sess.style_revision;
    style_sess.style.atom_font_size_px = 21.0;
    assert_eq!(style_sess.style_revision, rev_before);
    let fp2 = style_sess
        .ensure_render_cache_with_styled_text(measure_box, measure_text)
        .style_fingerprint;
    assert_ne!(fp1, fp2);

    // 3. name_cache_by_molblock stays bounded at <= 512 entries across 520 distinct components
    let mut cache_sess = DrawerSession::new(DrawerOptions::default());
    cache_sess.scene = SceneSnapshot::empty();
    for i in 0..520_u64 {
        let mol = MoleculeId::new(format!("mol-c-{i}"));
        let a1 = AtomId(i * 2 + 1);
        let a2 = AtomId(i * 2 + 2);
        let x0 = (i as f64) * 50.0;
        cache_sess
            .scene
            .atoms
            .push(AtomNode::carbon(a1, x0, 100.0, mol.clone()));
        cache_sess
            .scene
            .atoms
            .push(AtomNode::carbon(a2, x0 + 27.0, 100.0, mol));
        cache_sess
            .scene
            .bonds
            .push(BondEdge::single(BondId(i + 1), a1, a2));
    }
    cache_sess.refresh_compound_names();
    assert_eq!(cache_sess.molecule_names.len(), 520);
    assert!(
        cache_sess.name_cache_len() <= 512,
        "expected name_cache_len <= 512, got {}",
        cache_sess.name_cache_len()
    );
    assert_eq!(cache_sess.name_cache_len(), 8);
}

#[test]
fn canonical_target_area_gesture_matrix_regression() {
    let mut sess = DrawerSession::new(DrawerOptions::default());

    // Build two isolated ethanes + one text + one arrow + one rect
    sess.set_tool("single").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        100.0,
        100.0,
        100.0,
        100.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 100.0, 100.0, 100.0, 100.0, 0, false, false);
    sess.handle_pointer(
        PointerKind::Down,
        260.0,
        100.0,
        260.0,
        100.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 260.0, 100.0, 260.0, 100.0, 0, false, false);
    let tid = sess
        .commit_new_text(100.0, 220.0, "cat.", None, None, None)
        .unwrap();
    let aid = sess.create_default_reaction_arrow(Some(220.0), Some(220.0));
    let rid = sess.add_visual_rect(40.0, 260.0, 80.0, 40.0, false, None);
    assert_eq!(sess.scene.atoms.len(), 4);

    // 1. Gap 1: Text tool empty-canvas drag selects atoms via Marquee WITHOUT opening DOM text editor.
    sess.has_dom_text_editor = true;
    sess.set_tool("text").unwrap();
    sess.handle_pointer(PointerKind::Down, 80.0, 80.0, 80.0, 80.0, 0, false, false);
    assert_eq!(sess.interaction.kind_name(), "pending-empty-drag");
    sess.handle_pointer(
        PointerKind::Move,
        140.0,
        130.0,
        140.0,
        130.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "marquee");
    sess.handle_pointer(PointerKind::Up, 140.0, 130.0, 140.0, 130.0, 0, false, false);
    assert!(!sess.text_editor_open);
    assert_eq!(sess.selected_atom_ids.len(), 2);

    // 2. Gap 2: Empty-canvas click while selected suppresses ghost hover & clears ONLY on 1st click;
    //    2nd click draws; unselected atom click clears & extends in 1 click.
    sess.set_tool("single").unwrap();
    sess.handle_pointer(
        PointerKind::Move,
        400.0,
        320.0,
        400.0,
        320.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "none");
    sess.handle_pointer(
        PointerKind::Down,
        400.0,
        320.0,
        400.0,
        320.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 400.0, 320.0, 400.0, 320.0, 0, false, false);
    assert!(sess.selected_atom_ids.is_empty());
    assert_eq!(sess.scene.atoms.len(), 4);
    sess.handle_pointer(
        PointerKind::Move,
        400.0,
        320.0,
        400.0,
        320.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "blank");
    sess.handle_pointer(
        PointerKind::Down,
        400.0,
        320.0,
        400.0,
        320.0,
        0,
        false,
        false,
    );
    sess.handle_pointer(PointerKind::Up, 400.0, 320.0, 400.0, 320.0, 0, false, false);
    assert_eq!(sess.scene.atoms.len(), 6);
    assert!(sess.undo());

    // Clicking an unselected atom while another molecule is selected clears & extends in 1 click.
    sess.select_atoms(&[sess.scene.atoms[0].id]);
    let unsel_tip = sess.scene.atoms[3].pos();
    sess.handle_pointer(
        PointerKind::Move,
        unsel_tip.x,
        unsel_tip.y,
        unsel_tip.x,
        unsel_tip.y,
        0,
        false,
        false,
    );
    assert_eq!(sess.hover_summary().mode, "extend");
    sess.handle_pointer(
        PointerKind::Down,
        unsel_tip.x,
        unsel_tip.y,
        unsel_tip.x,
        unsel_tip.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Up,
        unsel_tip.x,
        unsel_tip.y,
        unsel_tip.x,
        unsel_tip.y,
        0,
        false,
        false,
    );
    assert!(sess.selected_atom_ids.is_empty());
    assert_eq!(sess.scene.atoms.len(), 5);
    assert!(sess.undo());

    // 3. Gap 3: Cmd/Ctrl+drag on empty canvas adds enclosed atoms in both Box and Lasso modes.
    let comp0: Vec<AtomId> = vec![sess.scene.atoms[0].id, sess.scene.atoms[1].id];
    sess.select_atoms(&comp0);
    let comp1_a0 = sess.scene.atoms[2].pos();
    let comp1_a1 = sess.scene.atoms[3].pos();
    let min_x = comp1_a0.x.min(comp1_a1.x) - 12.0;
    let max_x = comp1_a0.x.max(comp1_a1.x) + 12.0;
    let min_y = comp1_a0.y.min(comp1_a1.y) - 12.0;
    let max_y = comp1_a0.y.max(comp1_a1.y) + 12.0;
    sess.handle_pointer(
        PointerKind::Down,
        min_x,
        min_y,
        min_x,
        min_y,
        0,
        false,
        true,
    );
    assert_eq!(sess.interaction.kind_name(), "marquee");
    sess.handle_pointer(
        PointerKind::Move,
        max_x,
        max_y,
        max_x,
        max_y,
        0,
        false,
        true,
    );
    sess.handle_pointer(PointerKind::Up, max_x, max_y, max_x, max_y, 0, false, true);
    assert_eq!(sess.selected_atom_ids.len(), 4);
    assert_eq!(sess.scene.atoms.len(), 4);

    // 4. Gap 4: Cmd/Ctrl+drag on unselected atom adds it & immediately stretch-drags without dragging partner.
    sess.select_atoms(&[sess.scene.atoms[0].id]);
    let target3 = sess.scene.atoms[3].pos();
    let partner2 = sess.scene.atoms[2].pos();
    sess.handle_pointer(
        PointerKind::Down,
        target3.x,
        target3.y,
        target3.x,
        target3.y,
        0,
        false,
        true,
    );
    assert_eq!(sess.interaction.kind_name(), "selection-drag");
    assert_eq!(sess.selected_atom_ids.len(), 2);
    sess.handle_pointer(
        PointerKind::Move,
        target3.x,
        target3.y + 30.0,
        target3.x,
        target3.y + 30.0,
        0,
        false,
        true,
    );
    sess.handle_pointer(
        PointerKind::Up,
        target3.x,
        target3.y + 30.0,
        target3.x,
        target3.y + 30.0,
        0,
        false,
        true,
    );
    assert!((sess.scene.atoms[3].y - (target3.y + 30.0)).abs() < 1e-6);
    assert!((sess.scene.atoms[2].y - partner2.y).abs() < 1e-6);
    assert!(sess.undo());

    // Static Cmd+Click on unselected atom adds without changing scene_revision or moving atoms.
    sess.select_atoms(&[sess.scene.atoms[0].id]);
    let before_rev = sess.scene_revision;
    let p2 = sess.scene.atoms[2].pos();
    sess.handle_pointer(PointerKind::Down, p2.x, p2.y, p2.x, p2.y, 0, false, true);
    sess.handle_pointer(PointerKind::Up, p2.x, p2.y, p2.x, p2.y, 0, false, true);
    assert!(sess.selected_atom_ids.contains(&sess.scene.atoms[2].id));
    assert_eq!(sess.scene_revision, before_rev);
    let _ = (&tid, &aid);

    // 5. Gap 5: Thresholded PendingShiftDrag.
    // 5a: Static Shift+Click toggles component selection; preserves sibling rect selection.
    sess.clear_selection();
    sess.selected_rect_ids.insert(rid.clone());
    sess.selection_version = sess.selection_version.wrapping_add(1);
    let a0_pos = sess.scene.atoms[0].pos();
    sess.handle_pointer(
        PointerKind::Down,
        a0_pos.x,
        a0_pos.y,
        a0_pos.x,
        a0_pos.y,
        0,
        true,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "pending-shift-drag");
    assert_eq!(sess.canvas_cursor(), "grabbing");
    sess.handle_pointer(
        PointerKind::Up,
        a0_pos.x + 2.0,
        a0_pos.y,
        a0_pos.x + 2.0,
        a0_pos.y,
        0,
        true,
        false,
    );
    assert_eq!(sess.selected_atom_ids.len(), 2);
    assert!(sess.selected_rect_ids.contains(&rid));

    // 5b: Shift+Drag on ALREADY-selected atom translates axis-locked WITHOUT deselecting it!
    sess.handle_pointer(
        PointerKind::Down,
        a0_pos.x,
        a0_pos.y,
        a0_pos.x,
        a0_pos.y,
        0,
        true,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "pending-shift-drag");
    sess.handle_pointer(
        PointerKind::Move,
        a0_pos.x + 40.0,
        a0_pos.y + 8.0,
        a0_pos.x + 40.0,
        a0_pos.y + 8.0,
        0,
        true,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "selection-drag");
    sess.handle_pointer(
        PointerKind::Up,
        a0_pos.x + 40.0,
        a0_pos.y + 8.0,
        a0_pos.x + 40.0,
        a0_pos.y + 8.0,
        0,
        true,
        false,
    );
    assert_eq!(sess.selected_atom_ids.len(), 2);
    assert!((sess.scene.atoms[0].x - (a0_pos.x + 40.0)).abs() < 1e-6);
    assert!((sess.scene.atoms[0].y - a0_pos.y).abs() < 1e-6);

    // 5c: Shift+Drag on UNSELECTED atom selects component + translates axis-locked, and Cancel rolls back both.
    sess.clear_selection();
    let u_pos = sess.scene.atoms[2].pos();
    sess.handle_pointer(
        PointerKind::Down,
        u_pos.x,
        u_pos.y,
        u_pos.x,
        u_pos.y,
        0,
        true,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        u_pos.x,
        u_pos.y + 25.0,
        u_pos.x,
        u_pos.y + 25.0,
        0,
        true,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "selection-drag");
    assert_eq!(sess.selected_atom_ids.len(), 2);
    sess.handle_pointer(
        PointerKind::Cancel,
        u_pos.x,
        u_pos.y + 25.0,
        u_pos.x,
        u_pos.y + 25.0,
        0,
        true,
        false,
    );
    assert!(sess.selected_atom_ids.is_empty());
    assert!((sess.scene.atoms[2].y - u_pos.y).abs() < 1e-6);
}

#[test]
fn chem_parity_stretched_fusion_multi_centroid_transforms_and_smarts_brackets() {
    let mut sess = DrawerSession::new(DrawerOptions::default());

    // 1. Multi-molecule per-centroid rotation & flip + Undo + mixed selection shared pivot
    sess.import_text_auto("c1ccccc1.C1CCCC1", None, true)
        .unwrap();
    let comps = snapdraw_core::connected_components(&sess.scene);
    assert_eq!(comps.len(), 2);
    let m1_ids = comps[0].clone();
    let m2_ids = comps[1].clone();
    let centroid = |s: &DrawerSession, ids: &[AtomId]| {
        let sx = s
            .scene
            .atoms
            .iter()
            .filter(|a| ids.contains(&a.id))
            .map(|a| a.x)
            .sum::<f64>();
        let sy = s
            .scene
            .atoms
            .iter()
            .filter(|a| ids.contains(&a.id))
            .map(|a| a.y)
            .sum::<f64>();
        (sx / ids.len() as f64, sy / ids.len() as f64)
    };
    let c1_0 = centroid(&sess, &m1_ids);
    let c2_0 = centroid(&sess, &m2_ids);
    sess.select_all();
    assert!(sess.rotate_selected(60.0));
    let c1_r = centroid(&sess, &m1_ids);
    let c2_r = centroid(&sess, &m2_ids);
    assert!((c1_r.0 - c1_0.0).abs() < 1e-6 && (c1_r.1 - c1_0.1).abs() < 1e-6);
    assert!((c2_r.0 - c2_0.0).abs() < 1e-6 && (c2_r.1 - c2_0.1).abs() < 1e-6);
    assert!(sess.flip_selected(FlipAxis::Horizontal));
    let c1_f = centroid(&sess, &m1_ids);
    let c2_f = centroid(&sess, &m2_ids);
    assert!((c1_f.0 - c1_0.0).abs() < 1e-6 && (c2_f.0 - c2_0.0).abs() < 1e-6);
    assert!(sess.undo() && sess.undo());

    // Mixed selection (molecules + text) keeps shared pivot behavior
    let tid = sess
        .commit_new_text(300.0, 120.0, "cat", None, None, None)
        .unwrap();
    sess.select_all();
    sess.selected_text_ids.insert(tid);
    assert!(sess.rotate_selected(90.0));
    let c1_mix = centroid(&sess, &m1_ids);
    assert!(
        (c1_mix.0 - c1_0.0).hypot(c1_mix.1 - c1_0.1) > 10.0,
        "mixed atom+text selection must rotate around shared pivot"
    );
    assert!(sess.undo());

    // 2. Stretched-edge hover + click ring fusion via DrawerSession + Undo restores stretched bond
    sess.execute_drawer_command("canvas.clear", &json!({}));
    sess.execute_drawer_command(
        "draw.ring",
        &json!({ "sides": 6, "aromatic": true, "x": 200.0, "y": 200.0 }),
    );
    let anchor = sess.scene.atoms[0].pos();
    let anchor_id = sess.scene.atoms[0].id;
    let tip_id = sess.scene.allocate_atom_id();
    let tip_mol = sess.scene.atoms[0].molecule_id.clone();
    sess.scene
        .atoms
        .push(AtomNode::carbon(tip_id, anchor.x + 54.0, anchor.y, tip_mol));
    let stretched_bid = sess.scene.allocate_bond_id();
    sess.scene
        .bonds
        .push(BondEdge::single(stretched_bid, anchor_id, tip_id));
    sess.history = snapdraw_core::UndoHistory::new(sess.scene.clone());

    sess.set_tool("ring-6").unwrap();
    let mx = anchor.x + 27.0;
    let my = anchor.y - 4.0;
    sess.handle_pointer(PointerKind::Move, mx, my, mx, my, 0, false, false);
    assert_eq!(sess.hover_summary().mode, "fused");
    assert_eq!(sess.hover.moved_atoms.len(), 1);
    sess.handle_pointer(PointerKind::Down, mx, my, mx, my, 0, false, false);
    sess.handle_pointer(PointerKind::Up, mx, my, mx, my, 0, false, false);
    let tip_after = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == tip_id)
        .unwrap()
        .pos();
    assert!((tip_after.x - (anchor.x + 27.0)).abs() < 1e-6);
    assert!(sess.undo());
    let tip_undone = sess
        .scene
        .atoms
        .iter()
        .find(|a| a.id == tip_id)
        .unwrap()
        .pos();
    assert!((tip_undone.x - (anchor.x + 54.0)).abs() < 1e-6);

    // 3. SMARTS search_substructure exercises [a], [A], [r5], [r6]
    sess.execute_drawer_command("canvas.clear", &json!({}));
    sess.import_text_auto("c1ccc2[nH]ccc2c1.C1CCCCC1", None, true)
        .unwrap();
    let res_arom = sess.search_substructure("[a;r5]");
    assert_eq!(res_arom["matchCount"].as_u64(), Some(1));
    assert_eq!(res_arom["atomIds"].as_array().unwrap().len(), 9);
    let res_aliph = sess.search_substructure("[A;r6]");
    assert_eq!(res_aliph["matchCount"].as_u64(), Some(1));
    assert_eq!(res_aliph["atomIds"].as_array().unwrap().len(), 6);

    // 4. Narrow-end-only SMILES @/@@ & CDXML stereo export/roundtrip parity
    use snapdraw_drawer::export::{export_scene_cdxml, export_scene_smiles};
    sess.execute_drawer_command("canvas.clear", &json!({}));
    sess.import_text_auto("N[C@@H](C)C(=O)O", None, true)
        .unwrap();
    let ala_smi = export_scene_smiles(&sess.scene, None);
    assert!(ala_smi.contains('@'), "L-alanine must emit @/@@: {ala_smi}");
    let ala_cdxml = export_scene_cdxml(&sess.scene, None).unwrap();
    assert!(
        ala_cdxml.contains("WedgeBegin") || ala_cdxml.contains("WedgedHashBegin"),
        "L-alanine CDXML must preserve narrow-end wedge/dash: {ala_cdxml}"
    );
    let mut roundtrip = DrawerSession::new(DrawerOptions::default());
    roundtrip.import_text_auto(&ala_smi, None, true).unwrap();
    let labels: Vec<String> = snapdraw_core::perceive_stereochemistry(&roundtrip.scene)
        .into_iter()
        .map(|s| s.label)
        .collect();
    assert_eq!(labels, vec!["(S)"]);

    // Adjacent chiral-capable centers with 1 narrow-end wedge must emit exactly ONE @/@@ token (not two)
    let mol = snapdraw_core::MoleculeId::new("mol-1");
    let mk_a = |id: u64, x: f64, y: f64, el: &str| AtomNode {
        id: AtomId(id),
        x,
        y,
        element: el.to_owned(),
        label: None,
        charge: 0,
        isotope: None,
        molecule_id: mol.clone(),
    };
    let adj_scene = snapdraw_core::SceneSnapshot {
        atoms: vec![
            mk_a(1, 100.0, 100.0, "C"),
            mk_a(2, 127.0, 100.0, "C"),
            mk_a(3, 86.5, 76.6, "I"),
            mk_a(4, 86.5, 123.4, "Br"),
            mk_a(5, 140.5, 76.6, "F"),
            mk_a(6, 140.5, 123.4, "Cl"),
        ],
        bonds: vec![
            BondEdge::new(
                snapdraw_core::BondId(1),
                AtomId(1),
                AtomId(2),
                BondOrder::Single,
                BondStereo::Wedge,
                None,
            ),
            BondEdge::single(snapdraw_core::BondId(2), AtomId(1), AtomId(3)),
            BondEdge::single(snapdraw_core::BondId(3), AtomId(1), AtomId(4)),
            BondEdge::single(snapdraw_core::BondId(4), AtomId(2), AtomId(5)),
            BondEdge::single(snapdraw_core::BondId(5), AtomId(2), AtomId(6)),
        ],
        ..snapdraw_core::SceneSnapshot::empty()
    };
    let adj_smi = export_scene_smiles(&adj_scene, None);
    let chiral_tokens = adj_smi.matches("[C@").count();
    assert_eq!(
        chiral_tokens, 1,
        "only narrow-end stereocenter must emit @/@@ in SMILES: {adj_smi}"
    );
}

#[test]
fn ux_alignment_guides_edge_auto_zoom_and_text_panel_pruned() {
    use snapdraw_core::policy::{EditorPolicy, GesturePolicy};
    use snapdraw_drawer::session::{AlignmentAxis, AlignmentEdge};

    // 1. Pruned orphaned overlay.toggleTextPanel command is absent from manifest and rejected cleanly.
    let mut sess = DrawerSession::new(DrawerOptions::default());
    assert!(
        !sess
            .drawer_manifest()
            .commands
            .iter()
            .any(|c| c.id == "overlay.toggleTextPanel"),
        "overlay.toggleTextPanel must be pruned from standalone manifest"
    );
    let pruned_res =
        sess.execute_drawer_command("overlay.toggleTextPanel", &json!({ "open": true }));
    assert!(
        !pruned_res.ok,
        "pruned overlay.toggleTextPanel must return ok=false"
    );

    // 2. 8px bbox alignment snapping + guides + clear on release/cancel + Shift axis-lock + hidden exclusion.
    sess.execute_drawer_command("draw.ring", &json!({ "sides": 4, "x": 125.0, "y": 125.0 }))
        .result
        .unwrap();
    sess.execute_drawer_command("draw.ring", &json!({ "sides": 4, "x": 325.0, "y": 125.0 }))
        .result
        .unwrap();
    let mol1_ids: Vec<AtomId> = sess.scene.atoms[0..4].iter().map(|a| a.id).collect();
    let mol2_id = sess.scene.atoms[4].molecule_id.0.clone();

    let bbox_of = |atoms: &[AtomNode]| -> (f64, f64, f64, f64) {
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for a in atoms {
            min_x = min_x.min(a.x);
            max_x = max_x.max(a.x);
            min_y = min_y.min(a.y);
            max_y = max_y.max(a.y);
        }
        (min_x, max_x, min_y, max_y)
    };

    let (m1_min_x, m1_max_x, m1_min_y, m1_max_y) = bbox_of(&sess.scene.atoms[0..4]);
    let (m2_min_x, m2_max_x, m2_min_y, m2_max_y) = bbox_of(&sess.scene.atoms[4..8]);
    let m2_cy = 0.5 * (m2_min_y + m2_max_y);
    let m1_cy = 0.5 * (m1_min_y + m1_max_y);
    assert!((m1_cy - m2_cy).abs() < 1e-6);

    sess.set_tool("select").unwrap();
    sess.select_atoms(&mol1_ids);
    let start = sess.scene.atoms[0].pos();
    // Drag right edge within 3px of mol2 left edge (m2_min_x) and Y within 4px of mol2 center
    let dx_near_edge = (m2_min_x - m1_max_x) - 3.0;
    let dy_near_center = 4.0;
    sess.handle_pointer(
        PointerKind::Down,
        start.x,
        start.y,
        start.x,
        start.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        start.x + dx_near_edge,
        start.y + dy_near_center,
        start.x + dx_near_edge,
        start.y + dy_near_center,
        0,
        false,
        false,
    );
    let guides = sess.interaction.alignment_guides();
    assert_eq!(guides.len(), 2, "expected X + Y guides, got {guides:?}");
    let gx = guides.iter().find(|g| g.axis == AlignmentAxis::X).unwrap();
    let gy = guides.iter().find(|g| g.axis == AlignmentAxis::Y).unwrap();
    assert!((gx.value - m2_min_x).abs() < 1e-6);
    assert_eq!(gx.source_edge, AlignmentEdge::Max);
    assert_eq!(gx.target_edge, AlignmentEdge::Min);
    assert_eq!(gx.target_id, mol2_id);
    assert!((gy.value - m2_cy).abs() < 1e-6);
    assert_eq!(gy.source_edge, AlignmentEdge::Center);
    assert_eq!(gy.target_edge, AlignmentEdge::Center);

    let snap_during = sess.snapshot_json((0.0, 0.0));
    assert_eq!(snap_during["alignmentGuides"].as_array().unwrap().len(), 2);

    let (_, snapped_max_x, snapped_min_y, snapped_max_y) = bbox_of(&sess.scene.atoms[0..4]);
    assert!(
        (snapped_max_x - m2_min_x).abs() < 1e-6,
        "right edge must snap flush to target left edge"
    );
    assert!(
        (0.5 * (snapped_min_y + snapped_max_y) - m2_cy).abs() < 1e-6,
        "center Y must snap to target center Y"
    );

    // Moving outside 8px threshold unsnaps cleanly and clears guides mid-drag
    sess.handle_pointer(
        PointerKind::Move,
        start.x + dx_near_edge - 25.0,
        start.y + 80.0,
        start.x + dx_near_edge - 25.0,
        start.y + 80.0,
        0,
        false,
        false,
    );
    assert!(sess.interaction.alignment_guides().is_empty());
    let (_, unsnap_max_x, unsnap_min_y, unsnap_max_y) = bbox_of(&sess.scene.atoms[0..4]);
    assert!((unsnap_max_x - (m1_max_x + dx_near_edge - 25.0)).abs() < 1e-6);
    assert!((0.5 * (unsnap_min_y + unsnap_max_y) - (m1_cy + 80.0)).abs() < 1e-6);

    // Cancel rolls back position and leaves zero alignment guides
    sess.handle_pointer(
        PointerKind::Cancel,
        start.x + dx_near_edge - 25.0,
        start.y + 80.0,
        start.x + dx_near_edge - 25.0,
        start.y + 80.0,
        0,
        false,
        false,
    );
    assert!(sess.interaction.alignment_guides().is_empty());
    assert!((sess.scene.atoms[0].x - start.x).abs() < 1e-6);
    assert!((sess.scene.atoms[0].y - start.y).abs() < 1e-6);

    // Drag back within 8px and release -> commits snapped position in 1 undoable edit & clears guides
    sess.handle_pointer(
        PointerKind::Down,
        start.x,
        start.y,
        start.x,
        start.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        start.x + dx_near_edge,
        start.y + dy_near_center,
        start.x + dx_near_edge,
        start.y + dy_near_center,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.alignment_guides().len(), 2);
    sess.handle_pointer(
        PointerKind::Up,
        start.x + dx_near_edge,
        start.y + dy_near_center,
        start.x + dx_near_edge,
        start.y + dy_near_center,
        0,
        false,
        false,
    );
    assert!(sess.interaction.alignment_guides().is_empty());
    assert!((bbox_of(&sess.scene.atoms[0..4]).1 - m2_min_x).abs() < 1e-6);
    assert!(sess.undo());
    assert!((bbox_of(&sess.scene.atoms[0..4]).0 - m1_min_x).abs() < 1e-6);

    // Shift axis-lock: small perpendicular Y offset within 8px must NOT break Shift horizontal lock
    sess.select_atoms(&mol1_ids);
    sess.handle_pointer(
        PointerKind::Down,
        start.x,
        start.y,
        start.x,
        start.y,
        0,
        true,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        start.x + dx_near_edge,
        start.y + 3.0,
        start.x + dx_near_edge,
        start.y + 3.0,
        0,
        true,
        false,
    );
    assert!(
        (sess.scene.atoms[0].y - start.y).abs() < 1e-6,
        "Shift horizontal drag must remain locked in Y even when target is within 8px"
    );
    assert!(
        sess.interaction
            .alignment_guides()
            .iter()
            .all(|g| g.axis == AlignmentAxis::X),
        "Shift horizontal drag must only emit X guide"
    );
    sess.handle_pointer(
        PointerKind::Cancel,
        start.x + dx_near_edge,
        start.y + 3.0,
        start.x + dx_near_edge,
        start.y + 3.0,
        0,
        true,
        false,
    );

    // Hidden sibling is ignored by alignment snapping
    sess.set_item_visible(&mol2_id, false);
    sess.select_atoms(&mol1_ids);
    sess.handle_pointer(
        PointerKind::Down,
        start.x,
        start.y,
        start.x,
        start.y,
        0,
        false,
        false,
    );
    sess.handle_pointer(
        PointerKind::Move,
        start.x + dx_near_edge,
        start.y + dy_near_center,
        start.x + dx_near_edge,
        start.y + dy_near_center,
        0,
        false,
        false,
    );
    assert!(sess.interaction.alignment_guides().is_empty());
    sess.handle_pointer(
        PointerKind::Cancel,
        start.x + dx_near_edge,
        start.y + dy_near_center,
        start.x + dx_near_edge,
        start.y + dy_near_center,
        0,
        false,
        false,
    );
    sess.set_item_visible(&mol2_id, true);

    // 3. TextDrag snaps to sibling molecule center and clears on release
    let tid = sess
        .commit_new_text(100.0, 260.0, "DMSO", None, None, None)
        .unwrap();
    sess.set_tool("text").unwrap();
    sess.handle_pointer(
        PointerKind::Down,
        104.0,
        264.0,
        104.0,
        264.0,
        0,
        false,
        false,
    );
    assert_eq!(sess.interaction.kind_name(), "text-drag");
    let t_dx = (m2_max_x - 100.0) + 3.0;
    sess.handle_pointer(
        PointerKind::Move,
        104.0 + t_dx,
        264.0,
        104.0 + t_dx,
        264.0,
        0,
        false,
        false,
    );
    assert!(
        sess.interaction
            .alignment_guides()
            .iter()
            .any(|g| g.axis == AlignmentAxis::X && (g.value - m2_max_x).abs() < 1e-6),
        "TextDrag must align left edge to sibling molecule right edge"
    );
    let dragged_txt = sess.scene.texts.iter().find(|t| t.id == tid).unwrap();
    assert!((dragged_txt.x - m2_max_x).abs() < 1e-6);
    sess.handle_pointer(
        PointerKind::Up,
        104.0 + t_dx,
        264.0,
        104.0 + t_dx,
        264.0,
        0,
        false,
        false,
    );
    assert!(sess.interaction.alignment_guides().is_empty());

    // 4. Bounded drag-edge auto-zoom-out clamps cleanly at policy.gesture.zoom_min
    sess.set_tool("select").unwrap();
    sess.select_atoms(&mol1_ids);
    let s0 = sess.scene.atoms[0].pos();
    sess.handle_pointer(PointerKind::Down, s0.x, s0.y, s0.x, s0.y, 0, false, false);
    // Inside interior (sx=200) -> no zoom out
    sess.handle_pointer(
        PointerKind::Move,
        200.0,
        200.0,
        s0.x + 20.0,
        s0.y,
        0,
        false,
        false,
    );
    assert!((sess.camera.scale - 1.0).abs() < 1e-9);
    // Near left edge (sx=10 < 50) -> bounded zoom out
    sess.handle_pointer(
        PointerKind::Move,
        10.0,
        200.0,
        s0.x - 10.0,
        s0.y,
        0,
        false,
        false,
    );
    assert!(sess.camera.scale < 1.0 && sess.camera.scale >= 0.97);
    // Repeated negative overshoot under pointer capture clamps at zoom_min (0.25)
    for _ in 0..200 {
        sess.handle_pointer(
            PointerKind::Move,
            -40.0,
            200.0,
            s0.x - 15.0,
            s0.y,
            0,
            false,
            false,
        );
    }
    assert!((sess.camera.scale - sess.policy.gesture.zoom_min).abs() < 1e-6);
    sess.handle_pointer(
        PointerKind::Cancel,
        -40.0,
        200.0,
        s0.x,
        s0.y,
        0,
        false,
        false,
    );

    // 5. EditorPolicy DI overrides alignment_snap_px = 0.0 and custom zoom_min = 0.6
    let custom_sess_opts = DrawerOptions {
        policy: EditorPolicy {
            gesture: GesturePolicy {
                alignment_snap_px: 0.0,
                drag_edge_auto_zoom_margin_px: 20.0,
                zoom_min: 0.6,
                ..GesturePolicy::default()
            },
            ..EditorPolicy::default()
        },
        ..DrawerOptions::default()
    };
    let mut custom_sess = DrawerSession::new(custom_sess_opts);
    custom_sess
        .execute_drawer_command("draw.ring", &json!({ "sides": 4, "x": 125.0, "y": 125.0 }))
        .result
        .unwrap();
    custom_sess
        .execute_drawer_command("draw.ring", &json!({ "sides": 4, "x": 325.0, "y": 125.0 }))
        .result
        .unwrap();
    let cm1: Vec<AtomId> = custom_sess.scene.atoms[0..4].iter().map(|a| a.id).collect();
    custom_sess.set_tool("select").unwrap();
    custom_sess.select_atoms(&cm1);
    let cs0 = custom_sess.scene.atoms[0].pos();
    custom_sess.handle_pointer(
        PointerKind::Down,
        cs0.x,
        cs0.y,
        cs0.x,
        cs0.y,
        0,
        false,
        false,
    );
    // alignment_snap_px = 0.0 disables snapping even at 2px offset
    custom_sess.handle_pointer(
        PointerKind::Move,
        cs0.x + 12.0,
        cs0.y + 2.0,
        cs0.x + 12.0,
        cs0.y + 2.0,
        0,
        false,
        false,
    );
    assert!(custom_sess.interaction.alignment_guides().is_empty());
    // sx = 30 is outside 20px margin -> scale remains 1.0
    custom_sess.handle_pointer(
        PointerKind::Move,
        30.0,
        200.0,
        cs0.x + 12.0,
        cs0.y + 2.0,
        0,
        false,
        false,
    );
    assert!((custom_sess.camera.scale - 1.0).abs() < 1e-9);
    // sx = 0 repeatedly clamps at custom zoom_min = 0.6
    for _ in 0..100 {
        custom_sess.handle_pointer(
            PointerKind::Move,
            0.0,
            200.0,
            cs0.x + 12.0,
            cs0.y + 2.0,
            0,
            false,
            false,
        );
    }
    assert!((custom_sess.camera.scale - 0.6).abs() < 1e-6);
    custom_sess.handle_pointer(
        PointerKind::Cancel,
        0.0,
        200.0,
        cs0.x,
        cs0.y,
        0,
        false,
        false,
    );
}

#[test]
fn smart_reaction_arrow_gap_placement_and_camera_scale() {
    let opts = DrawerOptions {
        initial_width: 800.0,
        initial_height: 500.0,
        ..DrawerOptions::default()
    };
    let drawer = SnapChemDrawer::new(opts);
    assert!((drawer.camera_scale() - 1.0).abs() < 1e-9);

    // 0 molecules -> centered in viewport (arrow_len = 65.0)
    drawer.create_default_reaction_arrow(None, None).unwrap();
    let a0 = drawer.scene().arrows[0].clone();
    assert!(((a0.x1 + a0.x2) * 0.5 - 400.0).abs() < 1e-6);
    assert!((a0.y1 - 250.0).abs() < 1e-6);

    // 1 molecule (x in [100, 150], y in [180, 220]) -> placed to the right (max_x + 32.0)
    drawer.clear_canvas();
    let m1 = MoleculeId::new("mol-1");
    let mut single_scene = SceneSnapshot {
        atoms: vec![
            AtomNode::carbon(AtomId(1), 100.0, 180.0, m1.clone()),
            AtomNode::carbon(AtomId(2), 150.0, 220.0, m1),
        ],
        bonds: vec![BondEdge::single(BondId(1), AtomId(1), AtomId(2))],
        next_atom_id: 3,
        next_bond_id: 2,
        next_molecule_seq: 2,
        ..SceneSnapshot::empty()
    };
    drawer.load_scene(single_scene.clone(), true, false);
    drawer.create_default_reaction_arrow(None, None).unwrap();
    let a1 = &drawer.scene().arrows[0];
    assert!((a1.x1 - (150.0 + 32.0)).abs() < 1e-6);
    assert!((a1.y1 - 200.0).abs() < 1e-6);

    // 2 molecules side-by-side: m1 [100,150] y=180..220, m2 [300,360] y=200..260 -> gap midpoint 225.0
    let m2 = MoleculeId::new("mol-2");
    single_scene.atoms.extend([
        AtomNode::carbon(AtomId(3), 300.0, 200.0, m2.clone()),
        AtomNode::carbon(AtomId(4), 360.0, 260.0, m2),
    ]);
    single_scene
        .bonds
        .push(BondEdge::single(BondId(2), AtomId(3), AtomId(4)));
    single_scene.next_atom_id = 5;
    single_scene.next_bond_id = 3;
    single_scene.next_molecule_seq = 3;
    drawer.load_scene(single_scene.clone(), true, false);
    drawer.create_default_reaction_arrow(None, None).unwrap();
    let a2 = &drawer.scene().arrows[0];
    assert!(((a2.x1 + a2.x2) * 0.5 - 225.0).abs() < 1e-6);
    assert!((a2.y1 - 215.0).abs() < 1e-6); // avg of 200 and 230

    // 3 molecules: m1 [100,140], m2 [180,220] (gap=40), m3 [420,460] (gap=200) -> chooses largest gap [220,420] mid 320
    let mut three_scene = SceneSnapshot::empty();
    let m3 = MoleculeId::new("mol-3");
    three_scene.atoms.extend([
        AtomNode::carbon(AtomId(1), 100.0, 100.0, MoleculeId::new("mol-1")),
        AtomNode::carbon(AtomId(2), 140.0, 100.0, MoleculeId::new("mol-1")),
        AtomNode::carbon(AtomId(3), 180.0, 100.0, MoleculeId::new("mol-2")),
        AtomNode::carbon(AtomId(4), 220.0, 100.0, MoleculeId::new("mol-2")),
        AtomNode::carbon(AtomId(5), 420.0, 140.0, m3.clone()),
        AtomNode::carbon(AtomId(6), 460.0, 140.0, m3),
    ]);
    three_scene.bonds.extend([
        BondEdge::single(BondId(1), AtomId(1), AtomId(2)),
        BondEdge::single(BondId(2), AtomId(3), AtomId(4)),
        BondEdge::single(BondId(3), AtomId(5), AtomId(6)),
    ]);
    drawer.load_scene(three_scene, true, false);
    drawer.create_default_reaction_arrow(None, None).unwrap();
    let a3 = &drawer.scene().arrows[0];
    assert!(((a3.x1 + a3.x2) * 0.5 - 320.0).abs() < 1e-6);
    assert!((a3.y1 - 120.0).abs() < 1e-6);

    // Horizontally overlapping / vertically stacked molecules -> fallback to global_max_x + 32.0
    let stacked_scene = SceneSnapshot {
        atoms: vec![
            AtomNode::carbon(AtomId(1), 100.0, 100.0, MoleculeId::new("mol-1")),
            AtomNode::carbon(AtomId(2), 160.0, 100.0, MoleculeId::new("mol-1")),
            AtomNode::carbon(AtomId(3), 110.0, 200.0, MoleculeId::new("mol-2")),
            AtomNode::carbon(AtomId(4), 170.0, 200.0, MoleculeId::new("mol-2")),
        ],
        bonds: vec![
            BondEdge::single(BondId(1), AtomId(1), AtomId(2)),
            BondEdge::single(BondId(2), AtomId(3), AtomId(4)),
        ],
        ..SceneSnapshot::empty()
    };
    drawer.load_scene(stacked_scene, true, false);
    drawer.create_default_reaction_arrow(None, None).unwrap();
    let a4 = &drawer.scene().arrows[0];
    assert!((a4.x1 - (170.0 + 32.0)).abs() < 1e-6);
    assert!((a4.y1 - 150.0).abs() < 1e-6);
}
