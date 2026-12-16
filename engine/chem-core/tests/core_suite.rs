use snapdraw_core::*;
use std::collections::{BTreeMap, HashMap, HashSet};

fn wcag_relative_luminance(hex: &str) -> f64 {
    let h = hex.trim().trim_start_matches('#');
    assert_eq!(h.len(), 6, "expected 6-digit hex color, got {hex:?}");
    let chan = |i: usize| -> f64 {
        let v = f64::from(u8::from_str_radix(&h[i..i + 2], 16).unwrap()) / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * chan(0) + 0.7152 * chan(2) + 0.0722 * chan(4)
}

fn wcag_contrast_ratio(fg_hex: &str, bg_hex: &str) -> f64 {
    let l1 = wcag_relative_luminance(fg_hex);
    let l2 = wcag_relative_luminance(bg_hex);
    (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
}

#[test]
fn all_103_elements_and_cpk_colors_match_catalog() {
    let els = all_elements();
    assert_eq!(els.len(), 103);
    for (idx, el) in els.iter().enumerate() {
        assert_eq!(el.atomic_number, (idx + 1) as u8);
        assert!(el.atomic_mass > 0.0);
        assert!(el.monoisotopic_mass > 0.0);
        assert!(is_element_symbol(el.symbol));
        assert_eq!(element_by_atomic_number(el.atomic_number), Some(el));
        assert_eq!(element_by_symbol(el.symbol), Some(el));
    }
    assert_eq!(els[0].symbol, "H");
    assert_eq!(els[102].symbol, "Lr");

    // Nuclide & reference monoisotopic masses
    assert!((element_by_symbol("C").unwrap().monoisotopic_mass - 12.0).abs() < 1e-9);
    assert!((element_by_symbol("H").unwrap().monoisotopic_mass - 1.007825035).abs() < 1e-9);
    assert!((element_by_symbol("Cl").unwrap().monoisotopic_mass - 34.96885268).abs() < 1e-8);
    assert!((element_by_symbol("Br").unwrap().monoisotopic_mass - 78.9183371).abs() < 1e-8);

    // Implicit hydrogens parity
    assert_eq!(implicit_hydrogens("C", 1, 0), 3);
    assert_eq!(implicit_hydrogens("N", 0, 1), 4);
    assert_eq!(implicit_hydrogens("B", 4, -1), 0);
    assert_eq!(implicit_hydrogens("B", 0, -1), 4);
    assert_eq!(implicit_hydrogens("Cl", 0, -1), 0);

    // CPK light/dark + case normalization + fallback
    assert_eq!(cpk_color("O", true), "#FF8E8E");
    assert_eq!(cpk_color("O", false), "#DC2626");
    assert_eq!(cpk_color("N", true), "#82AEFF");
    assert_eq!(cpk_color("N", false), "#1D4ED8");
    assert_eq!(cpk_color("S", false), "#9A6700");
    assert_eq!(cpk_color("cl", true), "#4ADE80");
    assert_eq!(cpk_color("CL", false), "#15803D");
    assert_eq!(cpk_color("Pt", true), "#B4B4BC");
    assert_eq!(cpk_color("Pt", false), "#52525B");
    assert!(should_use_cpk(["C", "H", "O"]));
    assert!(!should_use_cpk(["C", "H"]));

    // Every element color must meet WCAG AA (>= 4.5:1) across Light, Dark, Mocha, and Nord canvases.
    let contrast = wcag_contrast_ratio;
    for el in els {
        let light_hex = cpk_color(el.symbol, false);
        let dark_hex = cpk_color(el.symbol, true);
        let lr = contrast(light_hex, "#FFFFFF");
        assert!(
            lr >= 4.5,
            "Light CPK for {} ({light_hex}) failed WCAG AA vs #FFFFFF: {lr:.2}:1",
            el.symbol
        );
        for (name, bg) in [
            ("Dark", "#292929"),
            ("Mocha", "#1e1e2e"),
            ("Nord", "#3b4252"),
        ] {
            let dr = contrast(dark_hex, bg);
            assert!(
                dr >= 4.5,
                "Dark CPK for {} ({dark_hex}) failed WCAG AA vs {name} ({bg}): {dr:.2}:1",
                el.symbol
            );
        }
    }

    // Tetrahedral 4-coordinate sulfonate ([O-]S(=O)(=O)c1ccccc1) must use clean 90-degree cross angles.
    let parsed = parse_smiles("[O-]S(=O)(=O)c1ccccc1").unwrap();
    let s_atom = parsed.atoms.iter().find(|a| a.element == "S").unwrap();
    let mut angles: Vec<f64> = parsed
        .bonds
        .iter()
        .filter_map(|b| {
            let other_id = if b.a == s_atom.id {
                b.b
            } else if b.b == s_atom.id {
                b.a
            } else {
                return None;
            };
            let other = parsed.atoms.iter().find(|a| a.id == other_id)?;
            Some((other.y - s_atom.y).atan2(other.x - s_atom.x))
        })
        .collect();
    angles.sort_by(f64::total_cmp);
    assert_eq!(angles.len(), 4);
    for i in 0..4 {
        let mut diff = angles[(i + 1) % 4] - angles[i];
        if diff < 0.0 {
            diff += std::f64::consts::TAU;
        }
        assert!(
            (diff - std::f64::consts::FRAC_PI_2).abs() < 0.05,
            "Expected orthogonal 90-deg sulfonate angles around S, got gap {diff:.3} rad ({angles:?})"
        );
    }
}

#[test]
fn abbreviations_suggestions_and_element_derivation() {
    assert_eq!(all_abbreviations().len(), 81);
    assert_eq!(abbreviation_by_symbol("Ph").unwrap().smiles, "c1ccccc1");
    assert_eq!(
        abbreviation_by_symbol("Fmoc").unwrap().attachment_element,
        "C"
    );
    assert_eq!(
        abbreviation_by_symbol("TMS").unwrap().attachment_element,
        "Si"
    );
    assert_eq!(
        abbreviation_by_symbol("N3").unwrap().attachment_element,
        "N"
    );

    let suggestions = get_all_label_suggestions();
    assert_eq!(suggestions.len(), 103 + 81 + 37);
    assert_eq!(suggestions[0].label, "C");
    assert_eq!(suggestions[0].kind, SuggestionKind::Element);
    assert_eq!(suggestions.last().unwrap().label, "SAc");
    assert_eq!(suggestions.last().unwrap().kind, SuggestionKind::Composite);

    let o_matches = filter_label_suggestions("O", 8);
    assert_eq!(o_matches[0].label, "O");
    assert!(o_matches.iter().any(|s| s.label == "OMe"));

    assert_eq!(derive_element_from_label("OMe"), "O");
    assert_eq!(derive_element_from_label("NHBoc"), "N");
    assert_eq!(derive_element_from_label("SH"), "S");
    assert_eq!(derive_element_from_label("Ph"), "C");
    assert_eq!(derive_element_from_label("Boc"), "C");
    assert_eq!(derive_element_from_label("TMS"), "Si");
    assert_eq!(derive_element_from_label("Ts"), "S");
    assert_eq!(derive_element_from_label("ClCH2"), "Cl");
    assert_eq!(derive_element_from_label("Custom?"), "C");

    // Verify all 81 abbreviations expand cleanly when singly attached
    for abbr in all_abbreviations() {
        let exp = expand_label_composition(abbr.symbol, 1, 0)
            .unwrap_or_else(|| panic!("Failed to expand abbreviation {}", abbr.symbol));
        assert!(!exp.element_counts.is_empty());
    }
    let fmoc = expand_label_composition("Fmoc", 1, 0).unwrap();
    assert_eq!(fmoc.element_counts.get("C"), Some(&15));
    assert_eq!(fmoc.element_counts.get("H"), Some(&11));
    assert_eq!(fmoc.element_counts.get("O"), Some(&2));

    let n3 = expand_label_composition("N3", 1, 0).unwrap();
    assert_eq!(n3.element_counts.get("N"), Some(&3));
    assert_eq!(n3.element_counts.get("H"), None);

    let nhboc = expand_label_composition("NHBoc", 1, 0).unwrap();
    assert_eq!(nhboc.element_counts.get("N"), Some(&1));
    assert_eq!(nhboc.element_counts.get("C"), Some(&5));
    assert_eq!(nhboc.element_counts.get("O"), Some(&2));
    assert_eq!(nhboc.element_counts.get("H"), Some(&10));
}

#[test]
fn v3_json_round_trip_and_validation() {
    let mut scene = SceneSnapshot::empty();
    let mol_a = MoleculeId::new("mol-1");
    let a1 = AtomNode {
        id: AtomId(4_294_967_359),
        x: 100.5,
        y: 200.25,
        element: "O".to_owned(),
        label: Some("OMe".to_owned()),
        charge: 0,
        isotope: None,
        molecule_id: mol_a.clone(),
    };
    let a2 = AtomNode {
        id: AtomId(4_294_967_360),
        x: 127.5,
        y: 200.25,
        element: "N".to_owned(),
        label: None,
        charge: 1,
        isotope: Some(15),
        molecule_id: mol_a,
    };
    let a3 = AtomNode {
        id: AtomId(4_294_967_361),
        x: 141.0,
        y: 223.63,
        element: "C".to_owned(),
        label: Some("R*".to_owned()),
        charge: -1,
        isotope: None,
        molecule_id: MoleculeId::new("mol-1"),
    };
    scene.atoms = vec![a1, a2, a3];
    scene.bonds = vec![
        BondEdge::new(
            BondId(10),
            AtomId(4_294_967_359),
            AtomId(4_294_967_360),
            BondOrder::Double,
            BondStereo::None,
            Some(DoubleOrient::Left),
        ),
        BondEdge::new(
            BondId(11),
            AtomId(4_294_967_360),
            AtomId(4_294_967_361),
            BondOrder::Single,
            BondStereo::Wedge,
            None,
        ),
    ];
    scene
        .arrows
        .push(ArrowNode::reaction("arrow-1", 10.0, 20.0, 120.0, 20.0));
    scene.texts.push(TextNode {
        id: "text-1".to_owned(),
        x: 50.0,
        y: 40.0,
        content: "rt, 12 h".to_owned(),
        font_size: Some(16.0),
        font_family: Some("Georgia".to_owned()),
        fill: Some("#111827".to_owned()),
        bold: true,
        italic: true,
        underline: false,
    });
    scene
        .texts
        .push(TextNode::new("text-2", 80.0, 90.0, "plain"));

    let v3 = scene_to_v3_json(&scene).unwrap();
    assert!(v3.contains("\"3.0.0\""));
    assert!(v3.contains("\"bold\": true"));
    assert!(v3.contains("\"italic\": true"));
    assert!(!v3.contains("\"underline\""));
    let parsed = v3_json_to_scene(&v3).unwrap();
    assert_eq!(parsed.atoms, scene.atoms);
    assert_eq!(parsed.bonds, scene.bonds);
    assert_eq!(parsed.arrows, scene.arrows);
    assert_eq!(parsed.texts, scene.texts);
    assert!(!parsed.texts[1].bold && !parsed.texts[1].italic && !parsed.texts[1].underline);

    // Old SceneSnapshot/TextNode JSON without bold/italic/underline deserializes with false
    let legacy_node: TextNode =
        serde_json::from_str(r#"{"id":"legacy-1","x":10,"y":20,"content":"MeOH"}"#).unwrap();
    assert!(!legacy_node.bold && !legacy_node.italic && !legacy_node.underline);

    // Reject wrong version & malformed inputs
    assert!(matches!(
        v3_json_to_scene(r#"{"version":"2.0.0","molecules":[],"arrows":[],"texts":[]}"#),
        Err(CoreError::UnsupportedVersion(_))
    ));
    assert!(v3_json_to_scene("").is_err());

    // Legacy doubleOrient alias & null molecule skip & missing ID assignment
    let legacy = r#"{
      "version": "3.0.0",
      "molecules": [null, {
        "id": "legacy",
        "role": "none",
        "vertices": [{"x": 0.0, "y": 0.0, "label": "C"}, {"id": 50, "x": 27.0, "y": 0.0, "label": "O"}],
        "edges": [{"vertices": [0, 1], "shape": 1, "doubleOrient": 2}]
      }],
      "arrows": [],
      "texts": []
    }"#;
    let dec = v3_json_to_scene(legacy).unwrap();
    assert_eq!(dec.atoms.len(), 2);
    assert_eq!(dec.atoms[0].id, AtomId(51));
    assert_eq!(dec.atoms[1].id, AtomId(50));
    assert_eq!(dec.bonds[0].double_orient, Some(DoubleOrient::Center));
}

#[test]
fn hover_spiro_vs_fused_rings_drag_grow_and_transforms() {
    let mut history = UndoHistory::new(SceneSnapshot::empty());

    // Blank single bond -> ethane
    let plan1 = plan_hover(
        history.current(),
        &DrawingTool::SingleBond,
        100.0,
        100.0,
        DEFAULT_BOND_LENGTH,
    );
    assert_eq!(plan1.mode, HoverMode::Blank);
    assert_eq!(plan1.new_atoms.len(), 2);
    history.apply(|s| apply_hover_plan(s, &plan1, &DrawingTool::SingleBond).unwrap());
    assert_eq!(history.current().atoms.len(), 2);
    assert_eq!(history.current().bonds.len(), 1);

    // Spiro ring-6 on atom 0 -> shares 1 vertex (+5 atoms, +6 bonds)
    let target = history.current().atoms[0].pos();
    let ring6 = DrawingTool::Ring {
        sides: 6,
        aromatic: false,
    };
    let spiro_plan = plan_hover(
        history.current(),
        &ring6,
        target.x,
        target.y,
        DEFAULT_BOND_LENGTH,
    );
    assert_eq!(spiro_plan.mode, HoverMode::Spiro);
    assert_eq!(spiro_plan.segments.len(), 6);
    assert_eq!(spiro_plan.new_atoms.len(), 5);
    history.apply(|s| apply_hover_plan(s, &spiro_plan, &ring6).unwrap());
    assert_eq!(history.current().atoms.len(), 7);
    assert_eq!(history.current().bonds.len(), 7);

    // Fused ring-6 on last bond center -> shares 2 vertices (+4 atoms, +5 bonds)
    let last_bond = history.current().bonds.last().unwrap().clone();
    let a1 = history
        .current()
        .atoms
        .iter()
        .find(|a| a.id == last_bond.a)
        .unwrap()
        .pos();
    let a2 = history
        .current()
        .atoms
        .iter()
        .find(|a| a.id == last_bond.b)
        .unwrap()
        .pos();
    let mx = (a1.x + a2.x) / 2.0;
    let my = (a1.y + a2.y) / 2.0;
    let fused_plan = plan_hover(history.current(), &ring6, mx, my, DEFAULT_BOND_LENGTH);
    assert_eq!(fused_plan.mode, HoverMode::Fused);
    assert_eq!(fused_plan.segments.len(), 5);
    assert_eq!(fused_plan.new_atoms.len(), 4);
    history.apply(|s| apply_hover_plan(s, &fused_plan, &ring6).unwrap());
    assert_eq!(history.current().atoms.len(), 11);
    assert_eq!(history.current().bonds.len(), 12);

    // 1-step Undo removes the entire fused ring; 1 more removes the entire spiro ring
    history.undo();
    assert_eq!(history.current().atoms.len(), 7);
    history.undo();
    assert_eq!(history.current().atoms.len(), 2);
    history.redo();
    assert_eq!(history.current().atoms.len(), 7);

    // Aromatic phenyl blank + fused naphthalene never creates pentavalent carbons
    let mut arom = SceneSnapshot::empty();
    let blank_ph = place_ring_blank(&mut arom, 200.0, 200.0, 6, true, DEFAULT_BOND_LENGTH).unwrap();
    assert_eq!(blank_ph.len(), 6);
    let shared_bond_id = arom.bonds[0].id;
    place_ring_fused(
        &mut arom,
        shared_bond_id,
        6,
        true,
        240.0,
        200.0,
        DEFAULT_BOND_LENGTH,
    )
    .unwrap();
    for atom in &arom.atoms {
        let bond_sum: i32 = arom
            .bonds
            .iter()
            .filter(|b| b.a == atom.id || b.b == atom.id)
            .map(|b| b.order.as_i32())
            .sum();
        assert!(
            bond_sum <= 4,
            "Atom {} exceeded valence 4: {}",
            atom.id,
            bond_sum
        );
    }

    // Drag-grow zig-zag chain + selection + rotate/flip/nudge/duplicate
    let drag_plan = plan_drag_grow_bond(
        &arom,
        &DrawingTool::SingleBond,
        10.0,
        10.0,
        None,
        10.0 + 3.0 * DEFAULT_BOND_LENGTH * (std::f64::consts::PI / 6.0).cos(),
        10.0,
        DEFAULT_BOND_LENGTH,
    );
    assert_eq!(drag_plan.segments.len(), 3);
    assert_eq!(drag_plan.new_atoms.len(), 4);

    let all_ids: Vec<AtomId> = arom.atoms.iter().map(|a| a.id).collect();
    let boxed = box_select(&arom, -500.0, -500.0, 500.0, 500.0);
    assert_eq!(boxed.len(), arom.atoms.len());
    let poly = vec![
        Point::new(-500.0, -500.0),
        Point::new(500.0, -500.0),
        Point::new(500.0, 500.0),
        Point::new(-500.0, 500.0),
    ];
    assert_eq!(lasso_select(&arom, &poly).len(), arom.atoms.len());

    let before_x = arom.atoms[0].x;
    assert!(nudge_atoms(&mut arom, &all_ids, 10.0, 0.0));
    assert!((arom.atoms[0].x - (before_x + 10.0)).abs() < 1e-9);
    assert!(rotate_atoms(&mut arom, &all_ids, 15.0, None));
    assert!(flip_atoms(&mut arom, &all_ids, FlipAxis::Horizontal, None));
    let dup = duplicate_atoms(&mut arom, &all_ids, 40.0, 40.0);
    assert_eq!(dup.len(), all_ids.len());
    assert_eq!(connected_components(&arom).len(), 2);
}

#[test]
fn ethane_to_propane_120mg_keeps_coeff_mass_and_row_identity() {
    let mut history = UndoHistory::new(SceneSnapshot::empty());
    let mut exp = ExperimentState::new();
    let p1 = "page-1";

    let ethane_plan = plan_hover(
        history.current(),
        &DrawingTool::SingleBond,
        100.0,
        100.0,
        DEFAULT_BOND_LENGTH,
    );
    history.apply(|s| apply_hover_plan(s, &ethane_plan, &DrawingTool::SingleBond).unwrap());
    exp.sync_from_scene(p1, history.current()).unwrap();
    let ethane_id = exp.rows(p1).unwrap()[0].id.clone();
    exp.set_role(p1, &ethane_id, ExperimentRole::Starting)
        .unwrap();
    exp.set_weighed_mass_str(p1, &ethane_id, "120").unwrap();
    exp.set_coeff_str(p1, &ethane_id, "2").unwrap();

    let r1 = &exp.rows(p1).unwrap()[0];
    assert_eq!(r1.formatted_coeff.as_deref(), Some("2"));
    assert_eq!(r1.formatted_mass_mg.as_deref(), Some("120"));
    assert_eq!(r1.formatted_mmol.as_deref(), Some("3.991"));
    assert_eq!(r1.formatted_equiv.as_deref(), Some("1.00"));

    let atom2 = history.current().atoms[1].pos();
    let prop_plan = plan_hover(
        history.current(),
        &DrawingTool::SingleBond,
        atom2.x,
        atom2.y,
        DEFAULT_BOND_LENGTH,
    );
    history.apply(|s| apply_hover_plan(s, &prop_plan, &DrawingTool::SingleBond).unwrap());
    exp.sync_from_scene(p1, history.current()).unwrap();
    let r2 = &exp.rows(p1).unwrap()[0];
    assert_eq!(r2.id, ethane_id);
    assert_eq!(r2.formula, "C3H8");
    assert_eq!(r2.role, ExperimentRole::Starting);
    assert_eq!(r2.formatted_coeff.as_deref(), Some("2"));
    assert_eq!(r2.formatted_mass_mg.as_deref(), Some("120"));
    assert_eq!(r2.formatted_mmol.as_deref(), Some("2.721"));

    history.undo();
    exp.sync_from_scene(p1, history.current()).unwrap();
    assert_eq!(
        exp.rows(p1).unwrap()[0].formatted_mmol.as_deref(),
        Some("3.991")
    );
    history.redo();
    exp.sync_from_scene(p1, history.current()).unwrap();
    assert_eq!(
        exp.rows(p1).unwrap()[0].formatted_mmol.as_deref(),
        Some("2.721")
    );

    let reopened: ExperimentState =
        serde_json::from_str(&serde_json::to_string(&exp).unwrap()).unwrap();
    let r3 = &reopened.rows(p1).unwrap()[0];
    assert_eq!(r3.id, ethane_id);
    assert_eq!(r3.formatted_coeff.as_deref(), Some("2"));
    assert_eq!(r3.formatted_mass_mg.as_deref(), Some("120"));
    assert_eq!(r3.formatted_mmol.as_deref(), Some("2.721"));

    exp.set_coeff_str(p1, &ethane_id, "").unwrap();
    assert_eq!(
        exp.rows(p1).unwrap()[0].formatted_coeff.as_deref(),
        Some("1")
    );
}

#[test]
fn ethane_to_propane_120mg_stock_liquid_equiv_and_split_ties() {
    let mut history = UndoHistory::new(SceneSnapshot::empty());
    let mut exp = ExperimentState::new();
    let p1 = "page-1";
    let p2 = "page-2";

    // Draw ethane
    let ethane_plan = plan_hover(
        history.current(),
        &DrawingTool::SingleBond,
        100.0,
        100.0,
        DEFAULT_BOND_LENGTH,
    );
    history.apply(|s| apply_hover_plan(s, &ethane_plan, &DrawingTool::SingleBond).unwrap());
    exp.sync_from_scene(p1, history.current()).unwrap();

    let rows = exp.rows(p1).unwrap();
    assert_eq!(rows.len(), 1);
    let ethane_id = rows[0].id.clone();
    assert_eq!(rows[0].formula, "C2H6");

    // Set Starting material + 120 mg -> 3.991 mmol
    exp.set_role(p1, &ethane_id, ExperimentRole::Starting)
        .unwrap();
    exp.set_weighed_mass_str(p1, &ethane_id, "120").unwrap();
    let r1 = &exp.rows(p1).unwrap()[0];
    assert_eq!(r1.role, ExperimentRole::Starting);
    assert_eq!(r1.formatted_mass_mg.as_deref(), Some("120"));
    assert_eq!(r1.formatted_mmol.as_deref(), Some("3.991"));
    assert_eq!(r1.formatted_equiv.as_deref(), Some("1.00"));

    // Extend ethane -> propane: same row ID, role, 120 mg, mmol drops to 2.721
    let atom2 = history.current().atoms[1].pos();
    let prop_plan = plan_hover(
        history.current(),
        &DrawingTool::SingleBond,
        atom2.x,
        atom2.y,
        DEFAULT_BOND_LENGTH,
    );
    history.apply(|s| apply_hover_plan(s, &prop_plan, &DrawingTool::SingleBond).unwrap());
    exp.sync_from_scene(p1, history.current()).unwrap();

    let r2 = &exp.rows(p1).unwrap()[0];
    assert_eq!(r2.id, ethane_id);
    assert_eq!(r2.formula, "C3H8");
    assert_eq!(r2.role, ExperimentRole::Starting);
    assert_eq!(r2.formatted_mass_mg.as_deref(), Some("120"));
    assert_eq!(r2.formatted_mmol.as_deref(), Some("2.721"));

    // Undo -> ethane 3.991 mmol; Redo -> propane 2.721 mmol
    history.undo();
    exp.sync_from_scene(p1, history.current()).unwrap();
    assert_eq!(
        exp.rows(p1).unwrap()[0].formatted_mmol.as_deref(),
        Some("3.991")
    );

    history.redo();
    exp.sync_from_scene(p1, history.current()).unwrap();
    assert_eq!(
        exp.rows(p1).unwrap()[0].formatted_mmol.as_deref(),
        Some("2.721")
    );

    // Decimal precision & explicit zero
    exp.set_weighed_mass_str(p1, &ethane_id, "0.120").unwrap();
    assert_eq!(
        exp.rows(p1).unwrap()[0].formatted_mass_mg.as_deref(),
        Some("0.120")
    );
    exp.set_weighed_mass_str(p1, &ethane_id, "0").unwrap();
    assert_eq!(
        exp.rows(p1).unwrap()[0].formatted_mmol.as_deref(),
        Some("0.000")
    );
    exp.set_weighed_mass_str(p1, &ethane_id, "120").unwrap();

    // Page 2 isolation: stock solution 1.5 mL of 2.00 M = 3.000 mmol + 0.50 equiv + neat liquid + product yield
    let sm_id = MoleculeId::new("p2-sm");
    let reg_id = MoleculeId::new("p2-reg");
    let liq_id = MoleculeId::new("p2-liq");
    let pdt_id = MoleculeId::new("p2-pdt");
    exp.sync_page(
        p2,
        &[
            ExperimentMoleculeSync {
                id: sm_id.clone(),
                name: "SM".to_owned(),
                formula: "C6H6".to_owned(),
                molecular_weight: Some(GramsPerMol::new(78.1136).unwrap()),
                exact_mass: Some(78.04695),
            },
            ExperimentMoleculeSync {
                id: reg_id.clone(),
                name: "Reagent".to_owned(),
                formula: "C2H4O2".to_owned(),
                molecular_weight: Some(GramsPerMol::new(60.052).unwrap()),
                exact_mass: Some(60.02113),
            },
            ExperimentMoleculeSync {
                id: liq_id.clone(),
                name: "Neat".to_owned(),
                formula: "C4H8O".to_owned(),
                molecular_weight: Some(GramsPerMol::new(72.107).unwrap()),
                exact_mass: Some(72.05752),
            },
            ExperimentMoleculeSync {
                id: pdt_id.clone(),
                name: "Product".to_owned(),
                formula: "C8H10O".to_owned(),
                molecular_weight: Some(GramsPerMol::new(122.167).unwrap()),
                exact_mass: Some(122.07316),
            },
        ],
    )
    .unwrap();

    // Stock solution: 1.5 mL of 2.00 M = 3.000 mmol
    exp.set_role(p2, &sm_id, ExperimentRole::Starting).unwrap();
    exp.set_basis(p2, &sm_id, QuantityBasis::StockSolution)
        .unwrap();
    exp.set_stock_volume_str(p2, &sm_id, "1.5").unwrap();
    exp.set_concentration_str(p2, &sm_id, "2.00").unwrap();

    // 0.50 equiv planning -> 1.500 mmol, mass = 1.5 * 60.052 = 90.078 mg
    exp.set_role(p2, &reg_id, ExperimentRole::Reagent).unwrap();
    exp.set_basis(p2, &reg_id, QuantityBasis::TargetEquiv)
        .unwrap();
    exp.set_target_equiv_str(p2, &reg_id, "0.50").unwrap();

    // Neat liquid: 0.270 mL * 0.80 g/mL = 216.0 mg -> 216 / 72.107 = 2.996 mmol
    exp.set_role(p2, &liq_id, ExperimentRole::Reagent).unwrap();
    exp.set_basis(p2, &liq_id, QuantityBasis::NeatLiquid)
        .unwrap();
    exp.set_liquid_volume_str(p2, &liq_id, "0.270").unwrap();
    exp.set_density_str(p2, &liq_id, "0.80").unwrap();

    // Product: 2.400 mmol (293.2008 mg) -> 80.0% yield
    exp.set_role(p2, &pdt_id, ExperimentRole::Product).unwrap();
    exp.set_weighed_mass(p2, &pdt_id, Some(Milligrams::new(2.4 * 122.167).unwrap()))
        .unwrap();

    let p2_rows = exp.rows(p2).unwrap();
    assert_eq!(p2_rows[0].formatted_mmol.as_deref(), Some("3.000"));
    assert_eq!(p2_rows[1].formatted_mmol.as_deref(), Some("1.500"));
    assert_eq!(p2_rows[1].formatted_equiv.as_deref(), Some("0.50"));
    assert!((p2_rows[1].mass_mg.unwrap().get() - 90.078).abs() < 1e-6);
    assert!((p2_rows[2].mass_mg.unwrap().get() - 216.0).abs() < 1e-6);
    assert_eq!(p2_rows[3].formatted_yield.as_deref(), Some("80.0"));

    // Page 1 remains unaffected by Page 2 edits
    assert_eq!(
        exp.rows(p1).unwrap()[0].formatted_mmol.as_deref(),
        Some("2.721")
    );

    // Clearing Starting role removes stale yield immediately
    exp.set_role(p2, &sm_id, ExperimentRole::Reagent).unwrap();
    assert_eq!(exp.rows(p2).unwrap()[3].percent_yield, None);

    // ProtocolDocument persistence & isolation
    let proto = ProtocolDocument {
        title: "Suzuki Coupling".to_owned(),
        procedure: "Stir at 80 C for 12 h.".to_owned(),
        conditions: ReactionConditions {
            solvent: "THF".to_owned(),
            concentration: "0.25".to_owned(),
            volume: String::new(),
            time: "12 h".to_owned(),
            temperature: "80 °C".to_owned(),
            atmosphere: "N2".to_owned(),
        },
        observations: "Clean conversion.".to_owned(),
        ..ProtocolDocument::default()
    };
    assert_eq!(
        proto
            .calculate_solvent_volume(Some(Millimoles::new(3.0).unwrap()))
            .as_deref(),
        Some("12.0")
    );
    exp.set_protocol(p2, proto.clone()).unwrap();
    assert_eq!(exp.protocol(p2), Some(&proto));
    assert_eq!(exp.protocol(p1).unwrap().title, "");

    // 3:1 split ownership: add one more C to propane -> 4 carbons, cut between atom 1 & 2 -> 3:1?
    // Or attach a 4-carbon fragment and cut bond 0 so side B has 3 atoms and side A has 1 atom.
    let atom3 = history.current().atoms[2].pos();
    let but_plan = plan_hover(
        history.current(),
        &DrawingTool::SingleBond,
        atom3.x,
        atom3.y,
        DEFAULT_BOND_LENGTH,
    );
    history.apply(|s| apply_hover_plan(s, &but_plan, &DrawingTool::SingleBond).unwrap());
    // Now atoms[0]-atoms[1]-atoms[2]-atoms[3] (4 carbons). Delete bond 0 (atoms[0]-atoms[1]) -> 1 vs 3 split!
    let cut_bond_id = history.current().bonds[0].id;
    history.apply(|s| {
        assert!(delete_bond(s, cut_bond_id));
    });
    exp.sync_from_scene(p1, history.current()).unwrap();
    let split_rows = exp.rows(p1).unwrap();
    assert_eq!(split_rows.len(), 2);
    let survivor = split_rows.iter().find(|r| r.id == ethane_id).unwrap();
    let fresh = split_rows.iter().find(|r| r.id != ethane_id).unwrap();
    assert_eq!(survivor.formula, "C3H8");
    assert_eq!(survivor.role, ExperimentRole::Starting);
    assert_eq!(survivor.formatted_mass_mg.as_deref(), Some("120"));
    assert_eq!(fresh.formula, "CH4");
    assert_eq!(fresh.role, ExperimentRole::Unassigned);
    assert_eq!(fresh.mass_mg, None);

    // Undo split restores single row with original 120 mg
    history.undo();
    exp.sync_from_scene(p1, history.current()).unwrap();
    let restored_rows = exp.rows(p1).unwrap();
    assert_eq!(restored_rows.len(), 1);
    assert_eq!(restored_rows[0].id, ethane_id);
    assert_eq!(restored_rows[0].formatted_mass_mg.as_deref(), Some("120"));

    // Exact-tie lowest-ID tiebreaker on equal-size split (2 carbons vs 2 carbons)
    let mut tie_scene = SceneSnapshot::empty();
    let shared_mol = MoleculeId::new("tie-mol");
    tie_scene.atoms = vec![
        AtomNode::carbon(AtomId(10), 0.0, 0.0, shared_mol.clone()),
        AtomNode::carbon(AtomId(20), 27.0, 0.0, shared_mol.clone()),
        AtomNode::carbon(AtomId(3), 54.0, 0.0, shared_mol.clone()),
        AtomNode::carbon(AtomId(30), 81.0, 0.0, shared_mol.clone()),
    ];
    tie_scene.bonds = vec![
        BondEdge::single(BondId(1), AtomId(10), AtomId(20)),
        BondEdge::single(BondId(2), AtomId(20), AtomId(3)),
        BondEdge::single(BondId(3), AtomId(3), AtomId(30)),
    ];
    assert!(delete_bond(&mut tie_scene, BondId(2)));
    // Component {3, 30} has lowest stable AtomId(3) < AtomId(10) -> retains "tie-mol"
    let owner_10 = &tie_scene.atoms[0].molecule_id;
    let owner_3 = &tie_scene.atoms[2].molecule_id;
    assert_eq!(owner_3, &shared_mol);
    assert_ne!(owner_10, &shared_mol);
    let unique_mols: HashSet<&MoleculeId> =
        tie_scene.atoms.iter().map(|a| &a.molecule_id).collect();
    assert_eq!(unique_mols.len(), 2);
}

#[test]
fn registries_themes_panels_overlays_keymaps_and_agent_dtos() {
    // ThemeRegistry: all 4 themes, exact hexes, auto resolution, cycling
    let mut themes = ThemeRegistry::new_default();
    assert_eq!(themes.list().len(), 4);
    assert_eq!(themes.active().id, "light");
    assert_eq!(themes.active().canvas.bg, "#ffffff");
    assert_eq!(themes.set_active("dark").unwrap().canvas.bg, "#292929");
    assert_eq!(
        themes.set_active("mocha").unwrap().root_class.as_deref(),
        Some("mocha")
    );
    assert_eq!(
        themes.set_active("nord").unwrap().canvas.bond_selected,
        "#88c0d0"
    );
    assert_eq!(themes.set_active("auto").unwrap().id, "light");
    themes.set_system_prefers_dark(true);
    assert_eq!(themes.active().id, "dark");
    themes.set_active("light").unwrap();
    assert_eq!(themes.cycle(false).id, "dark");
    assert_eq!(themes.cycle(false).id, "light");
    assert_eq!(themes.cycle(true).id, "dark");
    assert_eq!(themes.cycle(true).id, "mocha");
    assert_eq!(themes.cycle(true).id, "nord");
    assert!(themes.set_active("nonexistent").is_err());

    // PanelRegistry
    let mut standalone_panels = PanelRegistry::create_default(AppMode::Standalone, None);
    assert!(!standalone_panels.is_enabled("page-nav"));
    assert!(standalone_panels.is_enabled("project-list"));
    assert!(!standalone_panels.set_open("page-nav", true));
    assert!(!standalone_panels.toggle("project-list"));

    let notebook_panels = PanelRegistry::create_default(AppMode::Notebook, None);
    assert!(notebook_panels.is_open("page-nav"));
    assert!(notebook_panels.is_open("reagent-table"));

    // OverlayRegistry
    let mut overlays = OverlayRegistry::create_default(None);
    assert_eq!(overlays.list().len(), 5);
    assert!(overlays.set_open(OverlayId::ElementPicker, true));
    assert!(overlays.is_open(OverlayId::ElementPicker));
    overlays.set_enabled(OverlayId::ElementPicker, false);
    assert!(!overlays.is_open(OverlayId::ElementPicker));
    assert!(!overlays.set_open(OverlayId::ElementPicker, true));

    // KeymapRegistry & chord normalization
    let keymap = KeymapRegistry::create_default();
    let undo_ev = KeyEventInput {
        key: "Z".to_owned(),
        meta_key: false,
        ctrl_key: true,
        alt_key: false,
        shift_key: false,
    };
    assert_eq!(normalize_key_chord(&undo_ev), "Mod+z");
    assert_eq!(keymap.resolve(&undo_ev).unwrap().command_id, "history.undo");

    let redo_ev = KeyEventInput {
        key: "Z".to_owned(),
        meta_key: true,
        ctrl_key: false,
        alt_key: false,
        shift_key: true,
    };
    assert_eq!(normalize_key_chord(&redo_ev), "Mod+Shift+z");
    assert_eq!(keymap.resolve(&redo_ev).unwrap().command_id, "history.redo");

    // AgentManifest & AgentSnapshot serde round-trip
    let manifest = AgentManifest {
        api_version: "1.0".to_owned(),
        app: "snapchem-rust".to_owned(),
        commands: vec![CommandDescriptor {
            id: "history.undo".to_owned(),
            title: "Undo".to_owned(),
            description: "Undo last edit".to_owned(),
            category: CommandCategory::History,
            shortcut: Some("Mod+z".to_owned()),
            params: Some(BTreeMap::new()),
            enabled: true,
        }],
        keybindings: keymap.list().to_vec(),
        themes: themes
            .list()
            .iter()
            .map(|t| AgentThemeSummary {
                id: t.id.clone(),
                label: t.label.clone(),
                is_dark: t.is_dark,
            })
            .collect(),
        panels: notebook_panels.list().to_vec(),
        overlays: overlays.list().to_vec(),
        templates: vec![AgentTemplateSummary {
            name: "Adamantane".to_owned(),
            category: "Cages".to_owned(),
        }],
    };
    let json = serde_json::to_string(&manifest).unwrap();
    let roundtrip: AgentManifest = serde_json::from_str(&json).unwrap();
    assert_eq!(roundtrip, manifest);

    let snapshot = AgentSnapshot {
        version: "3.0.0".to_owned(),
        mode: AppMode::Notebook,
        theme: AgentThemeInfo {
            id: themes.active().id.clone(),
            mode: themes.mode().to_owned(),
            is_dark: themes.active().is_dark,
            registered: themes.list().iter().map(|t| t.id.clone()).collect(),
        },
        active_tool: "single".to_owned(),
        viewport: AgentViewportInfo {
            scale: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            width: 1200.0,
            height: 800.0,
        },
        pages: vec![AgentPageInfo {
            id: "page-1".to_owned(),
            title: "Page 1".to_owned(),
        }],
        active_page_id: "page-1".to_owned(),
        selected_atom_ids: vec![1, 2],
        invalid_valence_atom_ids: vec![],
        molecules: vec![AgentMoleculeInfo {
            id: "mol-1".to_owned(),
            name: "Ethane".to_owned(),
            formula: "C2H6".to_owned(),
            molecular_weight: 30.0696,
            smiles: "CC".to_owned(),
            atom_ids: vec![1, 2],
            bond_ids: vec![1],
            bounds: AgentBounds {
                x: 0.0,
                y: 0.0,
                width: 27.0,
                height: 0.0,
            },
            ghs_labels: vec!["GHS02".to_owned(), "GHS04".to_owned()],
            h_codes: vec!["H220".to_owned(), "H280".to_owned()],
            ghs_signal_word: Some("Danger".to_owned()),
        }],
        atoms: vec![AgentAtomInfo {
            id: 1,
            element: "C".to_owned(),
            label: None,
            charge: 0,
            molecule_id: "mol-1".to_owned(),
            x: 0.0,
            y: 0.0,
            screen_x: 100.0,
            screen_y: 100.0,
        }],
        bonds: vec![AgentBondInfo {
            id: 1,
            a: 1,
            b: 2,
            order: 1,
            stereo: 0,
            double_orient: None,
        }],
        texts: vec![AgentTextInfo {
            id: "text-1".to_owned(),
            x: 20.0,
            y: 30.0,
            screen_x: 120.0,
            screen_y: 130.0,
            content: "rt, 12 h".to_owned(),
            font_size: Some(16.0),
            font_family: None,
            fill: None,
            bold: false,
            italic: false,
            underline: false,
        }],
        reagent_rows: Vec::new(),
        panels: notebook_panels.list().to_vec(),
        overlays: overlays.list().to_vec(),
    };
    let snap_json = serde_json::to_string(&snapshot).unwrap();
    assert!(snap_json.contains("\"invalidValenceAtomIds\""));
    let snap_rt: AgentSnapshot = serde_json::from_str(&snap_json).unwrap();
    assert_eq!(snap_rt, snapshot);
}

#[test]
fn formula_exact_mass_hit_testing_merge_ownership_and_validation() {
    // Ethanol (C2H6O) + Chlorobenzene (C6H5Cl) + Anisole (OMe) + [NH4+]
    let mut scene = SceneSnapshot::empty();
    let eth_mol = MoleculeId::new("eth");
    scene.atoms = vec![
        AtomNode::carbon(AtomId(1), 0.0, 0.0, eth_mol.clone()),
        AtomNode::carbon(AtomId(2), 27.0, 0.0, eth_mol.clone()),
        AtomNode {
            id: AtomId(3),
            x: 54.0,
            y: 0.0,
            element: "O".to_owned(),
            label: None,
            charge: 0,
            isotope: None,
            molecule_id: eth_mol.clone(),
        },
    ];
    scene.bonds = vec![
        BondEdge::single(BondId(1), AtomId(1), AtomId(2)),
        BondEdge::single(BondId(2), AtomId(2), AtomId(3)),
    ];
    let eth_props = compute_molecule_properties(&scene, &eth_mol).unwrap();
    assert_eq!(eth_props.formula, "C2H6O");
    assert!((eth_props.molecular_weight - 46.069).abs() < 0.001);
    assert!((eth_props.exact_mass - 46.041865).abs() < 1e-5);

    // Chlorobenzene uses Cl-35 monoisotopic mass 34.96885268
    let mut cl_scene = SceneSnapshot::empty();
    let ph_ids =
        place_ring_blank(&mut cl_scene, 100.0, 100.0, 6, true, DEFAULT_BOND_LENGTH).unwrap();
    let cl_mol = cl_scene.atoms[0].molecule_id.clone();
    cl_scene.atoms.push(AtomNode {
        id: AtomId(99),
        x: 150.0,
        y: 100.0,
        element: "Cl".to_owned(),
        label: None,
        charge: 0,
        isotope: None,
        molecule_id: cl_mol.clone(),
    });
    cl_scene
        .bonds
        .push(BondEdge::single(BondId(99), ph_ids[0], AtomId(99)));
    let cl_props = compute_molecule_properties(&cl_scene, &cl_mol).unwrap();
    assert_eq!(cl_props.formula, "C6H5Cl");
    assert!((cl_props.exact_mass - (72.0 + 5.0 * 1.007825035 + 34.96885268)).abs() < 1e-5);
    assert!(shortest_cycle_centroid(&cl_scene, ph_ids[0], ph_ids[1]).is_some());

    // Hit testing & bond cycling & eraser
    assert_eq!(hit_atom(&cl_scene, 150.0, 100.0).unwrap().id, AtomId(99));
    let bond_hit = hit_bond(&scene, 13.5, 0.0).unwrap().id;
    assert_eq!(bond_hit, BondId(1));
    let cycle_plan = plan_hover(
        &scene,
        &DrawingTool::SingleBond,
        13.5,
        0.0,
        DEFAULT_BOND_LENGTH,
    );
    assert_eq!(cycle_plan.mode, HoverMode::Cycle);
    apply_hover_plan(&mut scene, &cycle_plan, &DrawingTool::SingleBond).unwrap();
    assert_eq!(scene.bonds[0].order, BondOrder::Double);

    // Ammonium [NH4+] ionic exact mass subtracts electron mass
    let nh4 = AtomNode {
        id: AtomId(500),
        x: 0.0,
        y: 0.0,
        element: "N".to_owned(),
        label: None,
        charge: 1,
        isotope: None,
        molecule_id: MoleculeId::new("nh4"),
    };
    let nh4_props = compute_molecular_properties(&[&nh4], &[]);
    assert_eq!(nh4_props.formula, "H4N");
    let expected_nh4_exact = 14.003074002 + 4.0 * 1.007825035 - ELECTRON_MASS;
    assert!((nh4_props.exact_mass - expected_nh4_exact).abs() < 1e-5);

    // Merge ownership: 3-atom mol ("big") + 1-atom mol ("small") -> merged keeps "big"
    let mut merge_scene = SceneSnapshot::empty();
    let big = MoleculeId::new("big");
    let small = MoleculeId::new("small");
    merge_scene.atoms = vec![
        AtomNode::carbon(AtomId(50), 0.0, 0.0, big.clone()),
        AtomNode::carbon(AtomId(51), 27.0, 0.0, big.clone()),
        AtomNode::carbon(AtomId(52), 54.0, 0.0, big.clone()),
        AtomNode::carbon(AtomId(1), 81.0, 0.0, small),
    ];
    merge_scene.bonds = vec![
        BondEdge::single(BondId(1), AtomId(50), AtomId(51)),
        BondEdge::single(BondId(2), AtomId(51), AtomId(52)),
        BondEdge::single(BondId(3), AtomId(52), AtomId(1)),
    ];
    reconcile_fragment_ownership(&mut merge_scene);
    assert!(merge_scene.atoms.iter().all(|a| a.molecule_id == big));

    // Heavy atoms outrank explicit hydrogens on equal total atom count
    let h_side = [
        AtomNode::carbon(AtomId(1), 0.0, 0.0, MoleculeId::new("a")),
        AtomNode {
            id: AtomId(2),
            x: 10.0,
            y: 0.0,
            element: "H".to_owned(),
            label: None,
            charge: 0,
            isotope: None,
            molecule_id: MoleculeId::new("a"),
        },
        AtomNode {
            id: AtomId(3),
            x: 20.0,
            y: 0.0,
            element: "H".to_owned(),
            label: None,
            charge: 0,
            isotope: None,
            molecule_id: MoleculeId::new("a"),
        },
    ];
    let c_side = [
        AtomNode::carbon(AtomId(10), 30.0, 0.0, MoleculeId::new("b")),
        AtomNode::carbon(AtomId(11), 40.0, 0.0, MoleculeId::new("b")),
        AtomNode {
            id: AtomId(12),
            x: 50.0,
            y: 0.0,
            element: "H".to_owned(),
            label: None,
            charge: 0,
            isotope: None,
            molecule_id: MoleculeId::new("b"),
        },
    ];
    let h_refs: Vec<&AtomNode> = h_side.iter().collect();
    let c_refs: Vec<&AtomNode> = c_side.iter().collect();
    assert_eq!(pick_surviving_fragment(&[&h_refs, &c_refs]), Some(1));

    // Experiment invalid inputs reject without mutating state
    assert!(Milligrams::new(-1.0).is_err());
    assert!(Molar::new(0.0).is_err());
    assert!(GramsPerMl::new(0.0).is_err());
    assert!(GramsPerMol::new(-5.0).is_err());
    let mut exp = ExperimentState::new();
    assert!(exp.sync_page(" ", &[]).is_err());
}

#[test]
fn ghs_derivation_tooltips_and_v3_stoichiometry_roundtrip() {
    // Combined & multi-range H-codes
    let picts = derive_ghs_pictograms(&[
        "H225".to_owned(),
        "H302+H312".to_owned(),
        "H314".to_owned(),
        "H410".to_owned(),
    ]);
    assert_eq!(picts, vec!["GHS02", "GHS05", "GHS07", "GHS09"]);
    assert_eq!(ghs_label("GHS02"), "Flammable");
    assert_eq!(ghs_label("GHS05"), "Corrosive");
    assert_eq!(
        ghs_tooltip("GHS02", &["H225".to_owned(), "H314".to_owned()]),
        "Highly flammable liquid and vapor"
    );
    assert_eq!(
        ghs_tooltip("GHS07", &["H302+H312".to_owned()]),
        "Harmful if swallowed; Harmful in contact with skin"
    );
    assert_eq!(ghs_tooltip("GHS06", &["H225".to_owned()]), "Toxic");

    // Common chemical metadata derivation (benzene, indole)
    let benz = derive_ghs_from_metadata(Some("c1ccccc1"), Some("C6H6"), Some("benzene"), &[]);
    assert_eq!(benz.ghs_labels, vec!["GHS02", "GHS07", "GHS08"]);
    assert_eq!(benz.signal_word.as_deref(), Some("Danger"));

    let ind = derive_ghs_from_metadata(None, None, Some("Indole"), &[]);
    assert_eq!(ind.ghs_labels, vec!["GHS05", "GHS06", "GHS07", "GHS09"]);

    // v3 stoichiometry GHS round-trip + pruning on clear/delete
    let mut scene = SceneSnapshot::empty();
    let mol_id = MoleculeId::new("mol-1");
    scene.atoms = vec![AtomNode::carbon(AtomId(1), 0.0, 0.0, mol_id.clone())];
    scene.molecule_safety.insert(
        "mol-1".to_owned(),
        GhsSafetyData {
            ghs_labels: vec!["GHS02".to_owned(), "GHS07".to_owned()],
            h_codes: vec!["H225".to_owned(), "H319".to_owned()],
            signal_word: Some("Danger".to_owned()),
        },
    );
    let v3 = scene_to_v3_json(&scene).unwrap();
    assert!(v3.contains("\"ghsLabels\""));
    assert!(v3.contains("\"H225\""));
    let parsed = v3_json_to_scene(&v3).unwrap();
    assert_eq!(parsed.molecule_safety, scene.molecule_safety);

    // Derive ghsLabels automatically when v3 has only hCodes
    let v3_h_only = r#"{
      "version": "3.0.0",
      "molecules": [{
        "id": "mol-h",
        "role": "reagent",
        "vertices": [{"id": 1, "x": 0.0, "y": 0.0, "label": "C"}],
        "edges": [],
        "stoichiometry": { "hCodes": ["H301", "H400"] }
      }],
      "arrows": [],
      "texts": []
    }"#;
    let dec_h = v3_json_to_scene(v3_h_only).unwrap();
    let safety = dec_h.molecule_safety.get("mol-h").unwrap();
    assert_eq!(safety.ghs_labels, vec!["GHS06", "GHS09"]);
    assert_eq!(safety.signal_word.as_deref(), Some("Danger"));

    // ExperimentState row hazard storage + sync_from_scene propagation
    let mut exp = ExperimentState::new();
    exp.sync_from_scene("page-1", &dec_h).unwrap();
    let rows = exp.rows("page-1").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].ghs_labels, vec!["GHS06", "GHS09"]);
    assert_eq!(rows[0].h_codes, vec!["H301", "H400"]);
    assert_eq!(rows[0].ghs_signal_word.as_deref(), Some("Danger"));

    exp.set_row_hazards(
        "page-1",
        &MoleculeId::new("mol-h"),
        Vec::new(),
        vec!["H225".to_owned(), "H314".to_owned()],
        None,
    )
    .unwrap();
    let rows_updated = exp.rows("page-1").unwrap();
    assert_eq!(rows_updated[0].ghs_labels, vec!["GHS02", "GHS05"]);
    assert_eq!(rows_updated[0].ghs_signal_word.as_deref(), Some("Danger"));
}

#[test]
fn codec_registry_roundtrip_detection_and_plugin_extensibility() {
    struct TestSmilesCodec;
    impl snapdraw_core::ChemicalCodec for TestSmilesCodec {
        fn descriptor(&self) -> snapdraw_core::CodecDescriptor {
            snapdraw_core::CodecDescriptor {
                format: snapdraw_core::ChemicalFormat::Smiles,
                label: "Test SMILES".to_owned(),
                extension: "smi".to_owned(),
                mime_type: "chemical/x-daylight-smiles".to_owned(),
                capabilities: snapdraw_core::CodecCapabilities {
                    can_decode: true,
                    can_encode: false,
                },
            }
        }

        fn decode(&self, input: &str) -> Result<SceneSnapshot, CoreError> {
            if input.trim() == "CC" {
                let mut s = SceneSnapshot::empty();
                let mol = MoleculeId::new("mol-1");
                s.atoms = vec![
                    AtomNode::carbon(AtomId(1), 0.0, 0.0, mol.clone()),
                    AtomNode::carbon(AtomId(2), 27.0, 0.0, mol),
                ];
                s.bonds = vec![BondEdge::single(BondId(1), AtomId(1), AtomId(2))];
                Ok(s)
            } else {
                Err(CoreError::InvalidInput("Bad SMILES".to_owned()))
            }
        }
    }

    let mut reg = snapdraw_core::CodecRegistry::new_default();
    assert_eq!(reg.descriptors().len(), 1);
    assert_eq!(
        reg.descriptors()[0].format,
        snapdraw_core::ChemicalFormat::SnapDrawV3
    );

    let mut scene = SceneSnapshot::empty();
    let mol = MoleculeId::new("mol-1");
    scene.atoms = vec![AtomNode::carbon(AtomId(1), 10.0, 20.0, mol)];
    let encoded = reg
        .encode(
            snapdraw_core::ChemicalFormat::SnapDrawV3,
            &scene,
            &snapdraw_core::EncodeOptions::default(),
        )
        .unwrap();
    let decoded = reg
        .decode(snapdraw_core::ChemicalFormat::SnapDrawV3, &encoded)
        .unwrap();
    assert_eq!(decoded.atoms.len(), 1);

    assert_eq!(
        snapdraw_core::CodecRegistry::detect_format(Some("demo.cdxml"), ""),
        Some(snapdraw_core::ChemicalFormat::Cdxml)
    );
    assert_eq!(
        snapdraw_core::CodecRegistry::detect_format(None, &encoded),
        Some(snapdraw_core::ChemicalFormat::SnapDrawV3)
    );
    assert_eq!(
        snapdraw_core::CodecRegistry::detect_format(None, "foo\nM  END\n$$$$\n"),
        Some(snapdraw_core::ChemicalFormat::Sdf)
    );
    assert_eq!(
        snapdraw_core::CodecRegistry::detect_format(None, "foo\nM  END\n"),
        Some(snapdraw_core::ChemicalFormat::MolV2000)
    );
    assert!(reg
        .encode(
            snapdraw_core::ChemicalFormat::MolV2000,
            &scene,
            &snapdraw_core::EncodeOptions::default(),
        )
        .is_err());

    reg.register(std::sync::Arc::new(TestSmilesCodec));
    assert_eq!(reg.descriptors().len(), 2);
    let smi_scene = reg
        .decode(snapdraw_core::ChemicalFormat::Smiles, "CC")
        .unwrap();
    assert_eq!(smi_scene.atoms.len(), 2);
    assert!(reg
        .encode(
            snapdraw_core::ChemicalFormat::Smiles,
            &smi_scene,
            &snapdraw_core::EncodeOptions::default(),
        )
        .is_err());
}

#[test]
fn mol_v2000_v3000_sdf_cdxml_and_formula_mw_decoders() {
    // V2000 with M  CHG, M  ISO, A  idx alias, and wedge bond
    let mol_v2000 = "\
DemoChiral
  SnapChem

  4  3  0  0  0  0            999 V2000
    0.0000    0.0000    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0
    0.0000    1.5000    0.0000 N   0  0  0  0  0  0  0  0  0  0  0  0
    1.2990   -0.7500    0.0000 O   0  0  0  0  0  0  0  0  0  0  0  0
   -1.2990   -0.7500    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0
  1  2  1  0  0  0  0
  1  3  1  1  0  0  0
  1  4  1  0  0  0  0
M  CHG  1   2   1
M  ISO  1   4  13
A    4
OMe
M  END
";
    let scene_v2 = parse_mol(mol_v2000).unwrap();
    assert_eq!(scene_v2.atoms.len(), 4);
    assert_eq!(scene_v2.bonds.len(), 3);
    assert_eq!(scene_v2.atoms[1].element, "N");
    assert_eq!(scene_v2.atoms[1].charge, 1);
    assert_eq!(scene_v2.atoms[3].isotope, Some(13));
    assert_eq!(scene_v2.atoms[3].label.as_deref(), Some("OMe"));
    assert_eq!(scene_v2.bonds[1].stereo, BondStereo::Wedge);

    // V3000 with continuation lines (`-`), CHG=, MASS=
    let mol_v3000 = "\
V3000Test\n\
  SnapChem\n\
\n\
  0  0  0     0  0            999 V3000\n\
M  V30 BEGIN CTAB\n\
M  V30 COUNTS 3 2 0 0 0\n\
M  V30 BEGIN ATOM\n\
M  V30 1 C 0.0 0.0 0.0 0 -\n\
M  V30 MASS=13\n\
M  V30 2 C 1.5 0.0 0.0 0\n\
M  V30 3 O 2.25 1.3 0.0 0 CHG=-1\n\
M  V30 END ATOM\n\
M  V30 BEGIN BOND\n\
M  V30 1 1 1 2\n\
M  V30 2 1 2 3 CFG=3\n\
M  V30 END BOND\n\
M  V30 END CTAB\n\
M  END\n";
    let scene_v3 = parse_mol(mol_v3000).unwrap();
    assert_eq!(scene_v3.atoms.len(), 3);
    assert_eq!(scene_v3.bonds.len(), 2);
    assert_eq!(scene_v3.atoms[0].isotope, Some(13));
    assert_eq!(scene_v3.atoms[2].charge, -1);
    assert_eq!(scene_v3.bonds[1].stereo, BondStereo::Dash);

    // Multi-record SDF lays out separate fragments cleanly side by side
    let sdf = format!("{mol_v2000}$$$$\n{mol_v3000}$$$$\n");
    let sdf_scene = parse_sdf(&sdf).unwrap();
    assert_eq!(sdf_scene.atoms.len(), 7);
    let mol_ids: HashSet<&str> = sdf_scene
        .atoms
        .iter()
        .map(|a| a.molecule_id.as_str())
        .collect();
    assert_eq!(mol_ids.len(), 2);
    let max_x_1 = sdf_scene
        .atoms
        .iter()
        .filter(|a| a.molecule_id.as_str() == "mol-1")
        .map(|a| a.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_x_2 = sdf_scene
        .atoms
        .iter()
        .filter(|a| a.molecule_id.as_str() == "mol-2")
        .map(|a| a.x)
        .fold(f64::INFINITY, f64::min);
    assert!(min_x_2 > max_x_1);

    // CDXML round-trip fragment + label + WedgeBegin + arrow graphic
    let cdxml = r#"<?xml version="1.0" encoding="UTF-8" ?>
<CDXML BondLength="27.00">
<page>
<fragment id="1">
<n id="2" p="100 100"/>
<n id="3" p="127 100" Element="8"><t><s>O</s></t></n>
<b id="4" B="2" E="3" Order="1" Display="WedgeBegin"/>
</fragment>
<graphic id="5" GraphicType="Line" ArrowType="FullHead" BoundingBox="220 100 160 100"/>
</page>
</CDXML>"#;
    let cdxml_scene = parse_cdxml(cdxml).unwrap();
    assert_eq!(cdxml_scene.atoms.len(), 2);
    assert_eq!(cdxml_scene.atoms[1].element, "O");
    assert_eq!(cdxml_scene.bonds.len(), 1);
    assert_eq!(cdxml_scene.bonds[0].stereo, BondStereo::Wedge);
    assert_eq!(cdxml_scene.arrows.len(), 1);

    // Stoichiometric inorganic & salt formula MW parser
    assert!((parse_formula_mw("K2CO3").unwrap() - 138.205).abs() < 0.02);
    assert!((parse_formula_mw("NaBH4").unwrap() - 37.832).abs() < 0.02);
    assert!((parse_formula_mw("CuSO4·5H2O").unwrap() - 249.685).abs() < 0.05);
    assert!((parse_formula_mw("CuSO4.5H2O").unwrap() - 249.685).abs() < 0.05);
    assert!((parse_formula_mw("Ca(OH)2").unwrap() - 74.093).abs() < 0.02);
    assert!(parse_formula_mw("not_a_formula").is_none());
}

#[test]
fn smiles_kekulization_layout_clean_and_stereo_perception() {
    // Benzene Kekulization: 6 C atoms, 3 double + 3 single
    let bz = parse_smiles("c1ccccc1").unwrap();
    assert_eq!(bz.atoms.len(), 6);
    assert_eq!(bz.bonds.len(), 6);
    assert_eq!(
        bz.bonds
            .iter()
            .filter(|b| b.order == BondOrder::Double)
            .count(),
        3
    );

    // Indole: preserves [nH]
    let indole = parse_smiles("c1ccc2[nH]ccc2c1").unwrap();
    assert_eq!(indole.atoms.len(), 9);
    assert!(indole.atoms.iter().any(|a| a.element == "N"));
    let ind_props = compute_molecule_properties(&indole, &indole.atoms[0].molecule_id).unwrap();
    assert_eq!(ind_props.formula, "C8H7N");

    // Caffeine
    let caf = parse_smiles("Cn1cnc2c1c(=O)n(C)c(=O)n2C").unwrap();
    assert_eq!(caf.atoms.len(), 14);
    let caf_props = compute_molecule_properties(&caf, &caf.atoms[0].molecule_id).unwrap();
    assert_eq!(caf_props.formula, "C8H10N4O2");

    // Ibuprofen
    let ibu = parse_smiles("CC(C)Cc1ccc(cc1)C(C)C(=O)O").unwrap();
    let ibu_props = compute_molecule_properties(&ibu, &ibu.atoms[0].molecule_id).unwrap();
    assert_eq!(ibu_props.formula, "C13H18O2");

    // Salts & CXSMILES custom coordinates
    let nh4 = parse_smiles("[NH4+]").unwrap();
    assert_eq!(nh4.atoms.len(), 1);
    assert_eq!(nh4.atoms[0].charge, 1);

    let na_oac = parse_smiles("CC(=O)O.[Na+]").unwrap();
    let na_mols: HashSet<&str> = na_oac
        .atoms
        .iter()
        .map(|a| a.molecule_id.as_str())
        .collect();
    assert_eq!(na_mols.len(), 2);

    let cx = parse_smiles("CC |(0,0,0;0,10,0)|").unwrap();
    assert_eq!(cx.atoms.len(), 2);
    assert!((cx.atoms[0].x - cx.atoms[1].x).abs() < 1e-3);
    assert!((cx.atoms[0].y - cx.atoms[1].y).abs() > 20.0);

    // SMILES chiral @ / @@ wedge assignment & cis/trans / \ geometry
    let smi_at = parse_smiles("C[C@H](O)Cl").unwrap();
    let smi_atat = parse_smiles("C[C@@H](O)Cl").unwrap();
    assert!(smi_at.bonds.iter().any(|b| b.stereo == BondStereo::Dash));
    assert!(smi_atat.bonds.iter().any(|b| b.stereo == BondStereo::Wedge));

    let e_but = parse_smiles("C/C=C/C").unwrap();
    let z_but = parse_smiles(r"C/C=C\C").unwrap();
    assert_eq!(
        perceive_stereochemistry(&e_but)
            .iter()
            .map(|a| a.label.as_str())
            .collect::<Vec<_>>(),
        vec!["(E)"]
    );
    assert_eq!(
        perceive_stereochemistry(&z_but)
            .iter()
            .map(|a| a.label.as_str())
            .collect::<Vec<_>>(),
        vec!["(Z)"]
    );

    // Clean 2D normalizes distorted bond lengths to CANONICAL_BOND_LENGTH while keeping bbox center
    let mut distorted = parse_smiles("c1ccccc1").unwrap();
    for (idx, atom) in distorted.atoms.iter_mut().enumerate() {
        atom.x = atom.x * 2.2 + (idx as f64) * 3.0;
        atom.y *= 0.4;
    }
    let before_cx = 0.5
        * (distorted
            .atoms
            .iter()
            .map(|a| a.x)
            .fold(f64::INFINITY, f64::min)
            + distorted
                .atoms
                .iter()
                .map(|a| a.x)
                .fold(f64::NEG_INFINITY, f64::max));
    let before_cy = 0.5
        * (distorted
            .atoms
            .iter()
            .map(|a| a.y)
            .fold(f64::INFINITY, f64::min)
            + distorted
                .atoms
                .iter()
                .map(|a| a.y)
                .fold(f64::NEG_INFINITY, f64::max));
    distorted = clean_scene_2d(&distorted, None);
    let after_cx = 0.5
        * (distorted
            .atoms
            .iter()
            .map(|a| a.x)
            .fold(f64::INFINITY, f64::min)
            + distorted
                .atoms
                .iter()
                .map(|a| a.x)
                .fold(f64::NEG_INFINITY, f64::max));
    let after_cy = 0.5
        * (distorted
            .atoms
            .iter()
            .map(|a| a.y)
            .fold(f64::INFINITY, f64::min)
            + distorted
                .atoms
                .iter()
                .map(|a| a.y)
                .fold(f64::NEG_INFINITY, f64::max));
    assert!((before_cx - after_cx).abs() < 1.0);
    assert!((before_cy - after_cy).abs() < 1.0);
    for b in &distorted.bonds {
        let a1 = distorted.atoms.iter().find(|a| a.id == b.a).unwrap();
        let a2 = distorted.atoms.iter().find(|a| a.id == b.b).unwrap();
        let len = (a1.x - a2.x).hypot(a1.y - a2.y);
        assert!((len - CANONICAL_BOND_LENGTH).abs() < 1.5, "got len {len}");
    }
    let sel_subset: HashSet<AtomId> = distorted.atoms.iter().map(|a| a.id).collect();
    distorted.atoms[0].x += 18.0;
    let cleaned_subset = clean_scene_2d(&distorted, Some(&sel_subset));
    assert_eq!(cleaned_subset.atoms.len(), 6);

    // CIP tetrahedral (R)/(S) with implicit H and mirror Wedge<->Dash flip
    let mol = MoleculeId::new("mol-1");
    let make_chiral = |stereo: BondStereo| SceneSnapshot {
        atoms: vec![
            AtomNode::carbon(AtomId(1), 100.0, 100.0, mol.clone()),
            AtomNode {
                id: AtomId(2),
                x: 100.0,
                y: 73.0, // up (-y) => right-handed (0, +1)
                element: "Br".to_owned(),
                label: None,
                charge: 0,
                isotope: None,
                molecule_id: mol.clone(),
            },
            AtomNode {
                id: AtomId(3),
                x: 123.38,
                y: 113.5, // bottom-right
                element: "Cl".to_owned(),
                label: None,
                charge: 0,
                isotope: None,
                molecule_id: mol.clone(),
            },
            AtomNode {
                id: AtomId(4),
                x: 76.62,
                y: 113.5, // bottom-left
                element: "F".to_owned(),
                label: None,
                charge: 0,
                isotope: None,
                molecule_id: mol.clone(),
            },
        ],
        bonds: vec![
            BondEdge {
                id: BondId(1),
                a: AtomId(1),
                b: AtomId(2),
                order: BondOrder::Single,
                stereo: BondStereo::None,
                double_orient: None,
            },
            BondEdge {
                id: BondId(2),
                a: AtomId(1),
                b: AtomId(3),
                order: BondOrder::Single,
                stereo: BondStereo::None,
                double_orient: None,
            },
            BondEdge {
                id: BondId(3),
                a: AtomId(1),
                b: AtomId(4),
                order: BondOrder::Single,
                stereo,
                double_orient: None,
            },
        ],
        ..SceneSnapshot::empty()
    };
    let r_anns = perceive_stereochemistry(&make_chiral(BondStereo::Wedge));
    assert_eq!(r_anns.len(), 1);
    assert_eq!(r_anns[0].atom_id, Some(AtomId(1)));
    assert_eq!(r_anns[0].label, "(R)");

    let s_anns = perceive_stereochemistry(&make_chiral(BondStereo::Dash));
    assert_eq!(s_anns.len(), 1);
    assert_eq!(s_anns[0].label, "(S)");

    // Racemic clears annotation
    assert!(perceive_stereochemistry(&make_chiral(BondStereo::Racemic)).is_empty());

    // 4 explicit ligands (I > Br > Cl > F): mirror flip swaps (R) <-> (S)
    let mut four_explicit = SceneSnapshot {
        atoms: vec![
            AtomNode::carbon(AtomId(1), 100.0, 100.0, mol.clone()),
            AtomNode {
                id: AtomId(2),
                x: 100.0,
                y: 73.0,
                element: "I".to_owned(),
                label: None,
                charge: 0,
                isotope: None,
                molecule_id: mol.clone(),
            },
            AtomNode {
                id: AtomId(3),
                x: 127.0,
                y: 100.0,
                element: "Br".to_owned(),
                label: None,
                charge: 0,
                isotope: None,
                molecule_id: mol.clone(),
            },
            AtomNode {
                id: AtomId(4),
                x: 73.0,
                y: 100.0,
                element: "Cl".to_owned(),
                label: None,
                charge: 0,
                isotope: None,
                molecule_id: mol.clone(),
            },
            AtomNode {
                id: AtomId(5),
                x: 100.0,
                y: 127.0,
                element: "F".to_owned(),
                label: None,
                charge: 0,
                isotope: None,
                molecule_id: mol.clone(),
            },
        ],
        bonds: vec![
            BondEdge::single(BondId(1), AtomId(1), AtomId(2)),
            BondEdge::single(BondId(2), AtomId(1), AtomId(3)),
            BondEdge::new(
                BondId(3),
                AtomId(1),
                AtomId(4),
                BondOrder::Single,
                BondStereo::Wedge,
                None,
            ),
            BondEdge::new(
                BondId(4),
                AtomId(1),
                AtomId(5),
                BondOrder::Single,
                BondStereo::Dash,
                None,
            ),
        ],
        ..SceneSnapshot::empty()
    };
    assert_eq!(perceive_stereochemistry(&four_explicit)[0].label, "(R)");
    four_explicit.bonds[2].stereo = BondStereo::Dash;
    four_explicit.bonds[3].stereo = BondStereo::Wedge;
    assert_eq!(perceive_stereochemistry(&four_explicit)[0].label, "(S)");

    // Umbrella 3-explicit + 1 implicit H (all 3 explicit bonds in upper half-plane)
    let mut umbrella = make_chiral(BondStereo::None);
    umbrella.atoms[2].y = 86.5; // Cl upper-right (2 o'clock)
    umbrella.atoms[3].y = 86.5; // F upper-left (10 o'clock)
    umbrella.bonds[0].stereo = BondStereo::Wedge; // Br at 12 o'clock
    let umb_1 = perceive_stereochemistry(&umbrella);
    assert_eq!(umb_1.len(), 1);
    umbrella.bonds[0].stereo = BondStereo::Dash;
    let umb_2 = perceive_stereochemistry(&umbrella);
    assert_eq!(umb_2.len(), 1);
    assert_ne!(umb_1[0].label, umb_2[0].label);

    // Alkene (E) vs (Z) + DoubleEither suppression + cyclohexene ring < 8 suppression
    let make_butene = |cis: bool, stereo: BondStereo| SceneSnapshot {
        atoms: vec![
            AtomNode::carbon(AtomId(1), 100.0, 100.0, mol.clone()),
            AtomNode::carbon(AtomId(2), 127.0, 100.0, mol.clone()),
            AtomNode::carbon(AtomId(3), 86.5, 76.6, mol.clone()),
            AtomNode::carbon(
                AtomId(4),
                140.5,
                if cis { 76.6 } else { 123.4 },
                mol.clone(),
            ),
        ],
        bonds: vec![
            BondEdge {
                id: BondId(1),
                a: AtomId(1),
                b: AtomId(2),
                order: BondOrder::Double,
                stereo,
                double_orient: None,
            },
            BondEdge::single(BondId(2), AtomId(1), AtomId(3)),
            BondEdge::single(BondId(3), AtomId(2), AtomId(4)),
        ],
        ..SceneSnapshot::empty()
    };
    assert_eq!(
        perceive_stereochemistry(&make_butene(true, BondStereo::None))
            .iter()
            .map(|a| a.label.as_str())
            .collect::<Vec<_>>(),
        vec!["(Z)"]
    );
    assert_eq!(
        perceive_stereochemistry(&make_butene(false, BondStereo::None))
            .iter()
            .map(|a| a.label.as_str())
            .collect::<Vec<_>>(),
        vec!["(E)"]
    );
    assert!(perceive_stereochemistry(&make_butene(false, BondStereo::DoubleEither)).is_empty());
    let cyclohexene = parse_smiles("C1=CCCCC1").unwrap();
    assert!(perceive_stereochemistry(&cyclohexene).is_empty());

    // CodecRegistry::detect_format_from_content & decode_auto
    assert_eq!(
        CodecRegistry::detect_format_from_content("Cn1cnc2c1c(=O)n(C)c(=O)n2C"),
        Some(ChemicalFormat::Smiles)
    );
    let default_reg = CodecRegistry::new_default();
    assert!(matches!(
        default_reg.decode_auto("CC", None),
        Err(CoreError::NotFound(_))
    ));
}

#[test]
fn experiment_manual_reagent_lifecycle_and_sync_preservation() {
    let mut exp = ExperimentState::new();
    let canvas_mol = MoleculeId::new("mol-1");
    exp.sync_page(
        "page-1",
        &[ExperimentMoleculeSync {
            id: canvas_mol.clone(),
            name: "Bromobenzene".to_owned(),
            formula: "C6H5Br".to_owned(),
            molecular_weight: Some(GramsPerMol::new(157.01).unwrap()),
            exact_mass: Some(155.957),
        }],
    )
    .unwrap();
    exp.set_role("page-1", &canvas_mol, ExperimentRole::Starting)
        .unwrap();
    exp.set_weighed_mass_str("page-1", &canvas_mol, "157.01")
        .unwrap();

    // Add manual inorganic base K2CO3
    let manual_id = MoleculeId::new("manual-k2co3");
    let mw = parse_formula_mw("K2CO3").unwrap();
    exp.add_manual_reagent(
        "page-1",
        manual_id.clone(),
        "Potassium carbonate",
        "K2CO3",
        Some(GramsPerMol::new(mw).unwrap()),
        ExperimentRole::Reagent,
        Some("584-08-7".to_owned()),
        Some("Sigma-Aldrich".to_owned()),
    )
    .unwrap();
    exp.set_weighed_mass_str("page-1", &manual_id, &format!("{mw:.3}"))
        .unwrap();

    // Canvas re-sync keeps active manual reagent intact with role, mass, CAS, and vendor
    exp.sync_page(
        "page-1",
        &[ExperimentMoleculeSync {
            id: canvas_mol.clone(),
            name: "Bromobenzene".to_owned(),
            formula: "C6H5Br".to_owned(),
            molecular_weight: Some(GramsPerMol::new(157.01).unwrap()),
            exact_mass: Some(155.957),
        }],
    )
    .unwrap();

    let rows = exp.rows("page-1").unwrap();
    assert_eq!(rows.len(), 2);
    let mrow = rows.iter().find(|r| r.id == manual_id).unwrap();
    assert!(mrow.manual);
    assert_eq!(mrow.cas_number.as_deref(), Some("584-08-7"));
    assert_eq!(mrow.vendor.as_deref(), Some("Sigma-Aldrich"));
    assert!((mrow.mmol.unwrap().get() - 1.0).abs() < 1e-3);

    // Update manual reagent metadata & confirm non-manual row is rejected
    exp.update_manual_reagent(
        "page-1",
        &manual_id,
        "K2CO3 anhydrous",
        "K2CO3",
        Some(GramsPerMol::new(mw).unwrap()),
        Some("584-08-7".to_owned()),
        Some("Oakwood".to_owned()),
    )
    .unwrap();
    assert!(exp.remove_manual_reagent("page-1", &canvas_mol).is_err());
    exp.remove_manual_reagent("page-1", &manual_id).unwrap();
    assert_eq!(exp.rows("page-1").unwrap().len(), 1);
}

#[test]
fn theme_registry_pins_exact_ts_semantic_tokens() {
    let themes = ThemeRegistry::new_default();
    let expected: [(&str, [(&str, &str); 7]); 4] = [
        (
            "light",
            [
                ("--frame-border", "#7a8a86"),
                ("--accent-primary", "#059669"),
                ("--accent-primary-text", "#ffffff"),
                ("--accent-on-soft", "#065f46"),
                ("--background", "#e8f0ed"),
                ("--surface", "#ffffff"),
                ("--elevated", "#f4f9f7"),
            ],
        ),
        (
            "dark",
            [
                ("--frame-border", "#b8b8c0"),
                ("--accent-primary", "#10b981"),
                ("--accent-primary-text", "#18181b"),
                ("--accent-on-soft", "#6ee7b7"),
                ("--background", "#161616"),
                ("--surface", "#292929"),
                ("--elevated", "#1e1e1e"),
            ],
        ),
        (
            "mocha",
            [
                ("--frame-border", "#b5b5bd"),
                ("--accent-primary", "#b4befe"),
                ("--accent-primary-text", "#1e1e2e"),
                ("--accent-on-soft", "#cdd6f4"),
                ("--background", "#11111b"),
                ("--surface", "#1e1e2e"),
                ("--elevated", "#181825"),
            ],
        ),
        (
            "nord",
            [
                ("--frame-border", "#b5c2d2"),
                ("--accent-primary", "#88c0d0"),
                ("--accent-primary-text", "#2e3440"),
                ("--accent-on-soft", "#a3d5e3"),
                ("--background", "#2e3440"),
                ("--surface", "#3b4252"),
                ("--elevated", "#3b4252"),
            ],
        ),
    ];

    for (theme_id, pairs) in expected {
        let def = themes
            .get(theme_id)
            .unwrap_or_else(|| panic!("Missing default theme {theme_id}"));
        for (var_name, expected_hex) in pairs {
            let actual = def.css_vars.get(var_name).map(String::as_str);
            assert_eq!(
                actual,
                Some(expected_hex),
                "Theme {theme_id} token {var_name} drifted"
            );
        }
    }
}

#[test]
fn protocol_section_insertion_reagent_chip_and_line_diff() {
    let s1 = insert_into_protocol_section("", "Workup", "Quench with NH4Cl");
    assert_eq!(s1, "**Workup**\n1. Quench with NH4Cl\n");

    let s2 = insert_into_protocol_section(&s1, "setup", "Charge flask under N2");
    assert_eq!(
        s2,
        "**Setup**\n1. Charge flask under N2\n\n**Workup**\n1. Quench with NH4Cl\n"
    );

    let s3 = insert_into_protocol_section(&s2, "Setup", "Add dry THF (10 mL)");
    assert!(s3.contains("**Setup**\n1. Charge flask under N2\n2. Add dry THF (10 mL)\n\n**Workup**\n1. Quench with NH4Cl"));

    let chip = format_reagent_chip_text("Ethane", Some("1.00"), Some("120 mg"), Some("3.991"));
    assert_eq!(chip, "Ethane (120 mg, 3.991 mmol, 1.00 equiv)");

    let diff = compute_line_diff(
        "line A\nline B\nline C",
        "line A\nline B modified\nline C\nline D",
    );
    assert_eq!(diff.removed, 1);
    assert_eq!(diff.added, 2);
    assert_eq!(
        diff.lines
            .iter()
            .filter(|l| l.kind == DiffLineKind::Unchanged)
            .count(),
        2
    );

    // Backward-compatible deserialization without new `date`/`reagentRefs` fields
    let legacy_json = r#"{"title":"Old","procedure":"Stir","conditions":{"solvent":"DCM","concentration":"0.1","volume":"5","time":"1h","temperature":"25","atmosphere":"N2"},"observations":""}"#;
    let decoded: ProtocolDocument = serde_json::from_str(legacy_json).unwrap();
    assert_eq!(decoded.title, "Old");
    assert!(decoded.date.is_empty());
    assert!(decoded.reagent_refs.is_empty());
}

#[test]
fn visual_rect_v3_roundtrip_protocol_completions_and_inorganic_formula_detection() {
    // 1. VisualRectNode v3 round-trip & backward compatibility when "rects" is omitted
    let mut scene = SceneSnapshot::empty();
    let empty_v3 = scene_to_v3_json(&scene).unwrap();
    assert!(!empty_v3.contains("\"rects\""));

    scene.rects = vec![
        VisualRectNode {
            id: "rect-1".to_owned(),
            x: 120.5,
            y: 80.25,
            width: 240.0,
            height: 110.0,
            stroke: Some("#059669".to_owned()),
            fill: Some("#ecfdf5".to_owned()),
            stroke_width: Some(2.5),
            dashed: true,
            label: Some("Conditions".to_owned()),
        },
        VisualRectNode {
            id: "rect-2".to_owned(),
            x: 400.0,
            y: 90.0,
            width: 150.0,
            height: 75.0,
            stroke: None,
            fill: None,
            stroke_width: None,
            dashed: false,
            label: None,
        },
    ];
    let rect_v3 = scene_to_v3_json(&scene).unwrap();
    assert!(rect_v3.contains("\"rects\""));
    assert!(rect_v3.contains("\"strokeWidth\""));
    let parsed_rects = v3_json_to_scene(&rect_v3).unwrap();
    assert_eq!(parsed_rects.rects, scene.rects);

    let legacy_without_rects = r#"{
      "version": "3.0.0",
      "molecules": [],
      "arrows": [],
      "texts": []
    }"#;
    let decoded_legacy = v3_json_to_scene(legacy_without_rects).unwrap();
    assert!(decoded_legacy.rects.is_empty());

    // 2. Protocol completions (`/`, `@`, plain >= 2 chars, dedup, cap <= 12, empty/1-char)
    let reagents = vec![
        "Bromobenzene".to_owned(),
        "DMAP".to_owned(),
        "EtOAc".to_owned(),
    ];
    let solvents = ["DMA", "DMF", "EtOAc", "THF"];

    let stir_matches = suggest_protocol_completions("/stir", &reagents, &solvents);
    assert!(stir_matches
        .iter()
        .any(|c| c.label == "stirred at rt under N2"
            && c.insert_text == "stirred at rt under N2"
            && c.category == "phrase"));

    let dma_matches = suggest_protocol_completions("Add @DMA", &reagents, &solvents);
    assert!(dma_matches
        .iter()
        .any(|c| c.label == "DMAP" && c.category == "reagent"));
    assert!(dma_matches
        .iter()
        .any(|c| c.label == "DMA" && c.category == "solvent"));

    let eto_matches = suggest_protocol_completions("Workup: EtO", &reagents, &solvents);
    let etoac_count = eto_matches.iter().filter(|c| c.label == "EtOAc").count();
    assert_eq!(etoac_count, 1);
    assert_eq!(
        eto_matches
            .iter()
            .find(|c| c.label == "EtOAc")
            .unwrap()
            .category,
        "reagent"
    );
    assert!(eto_matches
        .iter()
        .any(|c| c.label == "extracted with EtOAc" && c.category == "phrase"));

    let mm_matches = suggest_protocol_completions("Add 10 mm", &reagents, &solvents);
    assert!(mm_matches
        .iter()
        .any(|c| c.label == "mmol" && c.category == "unit"));

    let trigger_empty = suggest_protocol_completions("/", &reagents, &solvents);
    assert!(!trigger_empty.is_empty());
    assert!(trigger_empty.len() <= 12);
    let at_empty = suggest_protocol_completions("Use @", &reagents, &solvents);
    assert!(!at_empty.is_empty());
    assert!(at_empty.len() <= 12);

    assert!(suggest_protocol_completions("", &reagents, &solvents).is_empty());
    assert!(suggest_protocol_completions("m", &reagents, &solvents).is_empty());
    assert!(suggest_protocol_completions("°", &reagents, &solvents).is_empty());
    assert!(suggest_protocol_completions("stir ", &reagents, &solvents).is_empty());

    // 3. Inorganic formula detection
    for formula in [
        "K2CO3",
        "Na2SO4",
        "NH4Cl",
        "NaHCO3",
        "CO2",
        "H2O",
        "NaCl",
        "PdCl2",
        "CuSO4·5H2O",
        "Ca(OH)2",
    ] {
        assert!(
            is_inorganic_formula(formula),
            "Expected {formula} to be detected as inorganic"
        );
    }

    for formula in [
        "C2H6",
        "C6H6",
        "C7H8O",
        "CHCl3",
        "CH2Cl2",
        "C4H8O",
        "Pd(PPh3)4",
        "",
        "   ",
        "???",
        "invalid!",
    ] {
        assert!(
            !is_inorganic_formula(formula),
            "Expected {formula} NOT to be detected as inorganic"
        );
    }
}

#[test]
fn mocha_selection_underglow_meets_wcag_contrast_against_bond_and_bg() {
    let mocha = mocha_theme();
    assert_eq!(mocha.canvas.bg, "#1e1e2e");
    assert_eq!(mocha.canvas.bond, "#cdd6f4");

    let css_underglow = mocha
        .css_vars
        .get("--accent-underglow")
        .expect("mocha_theme must define --accent-underglow");
    assert!(
        mocha
            .canvas
            .bond_selected
            .eq_ignore_ascii_case(css_underglow),
        "mocha canvas.bond_selected ({}) must match --accent-underglow ({css_underglow})",
        mocha.canvas.bond_selected
    );

    let bond_contrast = wcag_contrast_ratio(css_underglow, &mocha.canvas.bond);
    let bg_contrast = wcag_contrast_ratio(css_underglow, &mocha.canvas.bg);
    assert!(
        bond_contrast >= 4.5,
        "Mocha selection underglow ({css_underglow}) must achieve >= 4.5:1 vs bond ({}) — got {bond_contrast:.2}:1",
        mocha.canvas.bond
    );
    assert!(
        bg_contrast >= 2.0,
        "Mocha selection underglow ({css_underglow}) must achieve >= 2.0:1 vs canvas bg ({}) — got {bg_contrast:.2}:1",
        mocha.canvas.bg
    );

    // Ensure CPK heteroatom labels remain clearly legible over the Mocha selection halo.
    for sym in ["H", "C", "N", "O", "S", "P", "F", "Cl", "Br", "I"] {
        let label_hex = cpk_color(sym, true);
        let cpk_contrast = wcag_contrast_ratio(label_hex, css_underglow);
        assert!(
            cpk_contrast >= 3.0,
            "Mocha dark CPK {sym} ({label_hex}) must achieve >= 3.0:1 over underglow ({css_underglow}), got {cpk_contrast:.2}:1"
        );
    }

    // Light theme also satisfies >= 4.5:1 vs bond and >= 2.0:1 vs bg while preserving emerald identity.
    let light = light_theme();
    let light_underglow = light.css_vars.get("--accent-underglow").unwrap();
    assert!(light
        .canvas
        .bond_selected
        .eq_ignore_ascii_case(light_underglow));
    assert!(wcag_contrast_ratio(light_underglow, &light.canvas.bond) >= 4.5);
    assert!(wcag_contrast_ratio(light_underglow, &light.canvas.bg) >= 2.0);

    // Keep styles/snapdraw.css `.mocha` defaults in sync with mocha_theme().
    let css = include_str!("../../../styles/snapdraw.css");
    let mocha_start = css
        .find(".mocha{")
        .expect(".mocha rule missing in snapdraw.css");
    let mocha_end = mocha_start + css[mocha_start..].find('}').unwrap();
    let mocha_block = &css[mocha_start..=mocha_end];
    let expected_decl = format!("--accent-underglow:{css_underglow}");
    assert!(
        mocha_block.contains(&expected_decl),
        "styles/snapdraw.css .mocha block must contain {expected_decl}"
    );
}

#[test]
fn valence_validation_effective_max_and_scene_boundaries() {
    // 1. effective_max_valence across Z == 1, Group 13, Group 14, and remaining elements
    assert_eq!(effective_max_valence("H", 0), Some(1));
    assert_eq!(effective_max_valence("H", 1), Some(0));
    assert_eq!(effective_max_valence("H", -1), Some(0));

    for sym in ["B", "Al", "Ga", "In"] {
        assert_eq!(effective_max_valence(sym, 0), Some(3), "{sym}");
        assert_eq!(effective_max_valence(sym, -1), Some(4), "{sym}-");
        assert_eq!(effective_max_valence(sym, 1), Some(2), "{sym}+");
    }
    for sym in ["C", "Si", "Ge"] {
        assert_eq!(effective_max_valence(sym, 0), Some(4), "{sym}");
        assert_eq!(effective_max_valence(sym, 1), Some(3), "{sym}+");
        assert_eq!(effective_max_valence(sym, -1), Some(3), "{sym}-");
    }
    assert_eq!(effective_max_valence("N", 0), Some(3));
    assert_eq!(effective_max_valence("N", 1), Some(4));
    assert_eq!(effective_max_valence("N", -1), Some(2));
    assert_eq!(effective_max_valence("O", 0), Some(2));
    assert_eq!(effective_max_valence("O", 1), Some(3));
    assert_eq!(effective_max_valence("O", -1), Some(1));
    assert_eq!(effective_max_valence("F", 0), Some(1));
    assert_eq!(effective_max_valence("F", -1), Some(0));
    assert_eq!(effective_max_valence("He", 0), None);
    assert_eq!(effective_max_valence("Ne", 0), None);
    assert_eq!(effective_max_valence("R", 0), None);

    let star =
        |center_el: &str, center_label: Option<&str>, center_charge: i32, orders: &[BondOrder]| {
            let mut scene = SceneSnapshot::empty();
            let mol = MoleculeId::new("mol-1");
            let cid = AtomId(10);
            scene.atoms.push(AtomNode {
                id: cid,
                x: 100.0,
                y: 100.0,
                element: center_el.to_owned(),
                label: center_label.map(str::to_owned),
                charge: center_charge,
                isotope: None,
                molecule_id: mol.clone(),
            });
            for (idx, &ord) in orders.iter().enumerate() {
                let nid = AtomId(20 + idx as u64);
                scene.atoms.push(AtomNode::carbon(
                    nid,
                    130.0 + idx as f64 * 20.0,
                    100.0,
                    mol.clone(),
                ));
                scene.bonds.push(BondEdge::new(
                    BondId(idx as u64 + 1),
                    cid,
                    nid,
                    ord,
                    BondStereo::None,
                    None,
                ));
            }
            scene
        };

    // 2. 4-bond C (ok) vs 5-bond C (invalid)
    let c4 = star(
        "C",
        None,
        0,
        &[
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
        ],
    );
    assert_eq!(validate_scene_valences(&c4), Vec::<AtomId>::new());
    let c5 = star(
        "C",
        None,
        0,
        &[
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
        ],
    );
    assert_eq!(validate_scene_valences(&c5), vec![AtomId(10)]);

    // 3. 4-bond neutral N (invalid) vs 4-bond N+ (ok) vs 5-bond N+ (invalid)
    let n4 = star(
        "N",
        None,
        0,
        &[
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
        ],
    );
    assert_eq!(validate_scene_valences(&n4), vec![AtomId(10)]);
    let n4_plus = star(
        "N",
        None,
        1,
        &[
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
        ],
    );
    assert_eq!(validate_scene_valences(&n4_plus), Vec::<AtomId>::new());
    let n5_plus = star(
        "N",
        None,
        1,
        &[
            BondOrder::Double,
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
        ],
    );
    assert_eq!(validate_scene_valences(&n5_plus), vec![AtomId(10)]);

    // 4. 3-bond C+ (ok) vs 4-bond C+ (invalid); 3-bond C- (ok) vs 4-bond C- (invalid)
    let cp3 = star(
        "C",
        None,
        1,
        &[BondOrder::Single, BondOrder::Single, BondOrder::Single],
    );
    assert_eq!(validate_scene_valences(&cp3), Vec::<AtomId>::new());
    let cp4 = star(
        "C",
        None,
        1,
        &[
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
        ],
    );
    assert_eq!(validate_scene_valences(&cp4), vec![AtomId(10)]);
    let cm3 = star(
        "C",
        None,
        -1,
        &[BondOrder::Single, BondOrder::Single, BondOrder::Single],
    );
    assert_eq!(validate_scene_valences(&cm3), Vec::<AtomId>::new());
    let cm4 = star(
        "C",
        None,
        -1,
        &[
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
        ],
    );
    assert_eq!(validate_scene_valences(&cm4), vec![AtomId(10)]);

    // 5. B- 4-bond (ok) vs B 4-bond (invalid)
    let b4_minus = star(
        "B",
        None,
        -1,
        &[
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
        ],
    );
    assert_eq!(validate_scene_valences(&b4_minus), Vec::<AtomId>::new());
    let b4_neutral = star(
        "B",
        None,
        0,
        &[
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
        ],
    );
    assert_eq!(validate_scene_valences(&b4_neutral), vec![AtomId(10)]);

    // 6. O- 1-bond (ok) vs O- 2-bond (invalid)
    let om1 = star("O", None, -1, &[BondOrder::Single]);
    assert_eq!(validate_scene_valences(&om1), Vec::<AtomId>::new());
    let om2 = star("O", None, -1, &[BondOrder::Double]);
    assert_eq!(validate_scene_valences(&om2), vec![AtomId(10)]);

    // 7. -OMe single (ok) vs -OMe double (invalid), plus Ph/NH2/NBoc/custom R
    let ome_single = star("O", Some("OMe"), 0, &[BondOrder::Single]);
    assert_eq!(validate_scene_valences(&ome_single), Vec::<AtomId>::new());
    let ome_double = star("O", Some("OMe"), 0, &[BondOrder::Double]);
    assert_eq!(validate_scene_valences(&ome_double), vec![AtomId(10)]);

    let ph_single = star("C", Some("Ph"), 0, &[BondOrder::Single]);
    assert_eq!(validate_scene_valences(&ph_single), Vec::<AtomId>::new());
    let ph_double = star("C", Some("Ph"), 0, &[BondOrder::Double]);
    assert_eq!(validate_scene_valences(&ph_double), vec![AtomId(10)]);

    let nh2_single = star("N", Some("NH2"), 0, &[BondOrder::Single]);
    assert_eq!(validate_scene_valences(&nh2_single), Vec::<AtomId>::new());
    let nh2_double = star("N", Some("NH2"), 0, &[BondOrder::Double]);
    assert_eq!(validate_scene_valences(&nh2_double), vec![AtomId(10)]);

    let nboc_2 = star(
        "N",
        Some("NBoc"),
        0,
        &[BondOrder::Single, BondOrder::Single],
    );
    assert_eq!(validate_scene_valences(&nboc_2), Vec::<AtomId>::new());
    let nboc_3 = star(
        "N",
        Some("NBoc"),
        0,
        &[BondOrder::Single, BondOrder::Single, BondOrder::Single],
    );
    assert_eq!(validate_scene_valences(&nboc_3), vec![AtomId(10)]);

    let custom_r = star(
        "C",
        Some("R"),
        0,
        &[
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
            BondOrder::Single,
        ],
    );
    assert_eq!(validate_scene_valences(&custom_r), Vec::<AtomId>::new());

    // 8. Label element override, whitespace label fallback, and ascending ID sort order
    let mut multi = SceneSnapshot::empty();
    let mol = MoleculeId::new("mol-1");
    multi.atoms = vec![
        AtomNode {
            id: AtomId(50),
            x: 0.0,
            y: 0.0,
            element: "C".to_owned(),
            label: Some(" N ".to_owned()),
            charge: 0,
            isotope: None,
            molecule_id: mol.clone(),
        },
        AtomNode {
            id: AtomId(12),
            x: 50.0,
            y: 0.0,
            element: "O".to_owned(),
            label: Some("   ".to_owned()),
            charge: 0,
            isotope: None,
            molecule_id: mol.clone(),
        },
        AtomNode::carbon(AtomId(1), 25.0, 0.0, mol.clone()),
        AtomNode::carbon(AtomId(2), 25.0, 25.0, mol.clone()),
        AtomNode::carbon(AtomId(3), 25.0, -25.0, mol),
    ];
    multi.bonds = vec![
        BondEdge::new(
            BondId(1),
            AtomId(50),
            AtomId(1),
            BondOrder::Double,
            BondStereo::None,
            None,
        ),
        BondEdge::new(
            BondId(2),
            AtomId(50),
            AtomId(2),
            BondOrder::Double,
            BondStereo::None,
            None,
        ),
        BondEdge::new(
            BondId(3),
            AtomId(12),
            AtomId(3),
            BondOrder::Triple,
            BondStereo::None,
            None,
        ),
    ];
    assert_eq!(
        validate_scene_valences(&multi),
        vec![AtomId(12), AtomId(50)]
    );
}

#[test]
fn bond_cycle_sequence_ring_orientation_and_hover_preview_match_applied_state() {
    // (a) Acyclic bond: 5-click cycle Single -> Double(Center) -> Double(Left) -> Double(Right) -> Triple -> Single
    let mut acyclic = SceneSnapshot::empty();
    acyclic.atoms = vec![
        AtomNode::carbon(AtomId(1), 100.0, 100.0, MoleculeId::new("mol-1")),
        AtomNode::carbon(AtomId(2), 127.0, 100.0, MoleculeId::new("mol-1")),
    ];
    acyclic.bonds = vec![BondEdge::single(BondId(1), AtomId(1), AtomId(2))];
    assert_eq!(
        auto_double_bond_orient(&acyclic, &acyclic.bonds[0]),
        DoubleOrient::Center
    );

    let expected_acyclic = [
        (
            BondOrder::Double,
            BondStereo::None,
            Some(DoubleOrient::Center),
        ),
        (
            BondOrder::Double,
            BondStereo::None,
            Some(DoubleOrient::Left),
        ),
        (
            BondOrder::Double,
            BondStereo::None,
            Some(DoubleOrient::Right),
        ),
        (BondOrder::Triple, BondStereo::None, None),
        (BondOrder::Single, BondStereo::None, None),
    ];
    let mut start_orient = None;
    for expected in expected_acyclic {
        let plan = plan_hover_with_cycle_state(
            &acyclic,
            &DrawingTool::SingleBond,
            113.5,
            100.0,
            DEFAULT_BOND_LENGTH,
            start_orient,
        );
        assert_eq!(plan.mode, HoverMode::Cycle);
        assert_eq!(plan.target_bond_id, Some(BondId(1)));
        assert_eq!(plan.segments, vec![[100.0, 100.0, 127.0, 100.0]]);
        assert_eq!(plan.cycle_preview, Some(expected));

        let (_, next_start) = apply_hover_plan_with_cycle(
            &mut acyclic,
            &plan,
            &DrawingTool::SingleBond,
            start_orient,
        )
        .unwrap();
        start_orient = next_start;
        let b = &acyclic.bonds[0];
        assert_eq!((b.order, b.stereo, b.double_orient), expected);
    }
    assert_eq!(start_orient, None);

    // (b) Ring bonds starting Right and Left cycle all 3 double orientations before Triple -> Single
    let mut ring = SceneSnapshot::empty();
    let ring_atoms =
        place_ring_blank(&mut ring, 200.0, 200.0, 6, false, DEFAULT_BOND_LENGTH).unwrap();
    // Reverse endpoints on bond 1 so one bond auto-orients Right and one auto-orients Left.
    let natural_bond = ring.bonds[0].clone();
    let natural_auto = auto_double_bond_orient(&ring, &natural_bond);
    assert_ne!(natural_auto, DoubleOrient::Center);
    let rev_bond = &mut ring.bonds[1];
    std::mem::swap(&mut rev_bond.a, &mut rev_bond.b);
    let reversed_auto = auto_double_bond_orient(&ring, &ring.bonds[1]);
    assert_ne!(reversed_auto, DoubleOrient::Center);
    assert_ne!(natural_auto, reversed_auto);

    for (bond_idx, first_auto) in [(0usize, natural_auto), (1usize, reversed_auto)] {
        let bond_id = ring.bonds[bond_idx].id;
        let a1 = ring
            .atoms
            .iter()
            .find(|a| a.id == ring.bonds[bond_idx].a)
            .unwrap()
            .pos();
        let a2 = ring
            .atoms
            .iter()
            .find(|a| a.id == ring.bonds[bond_idx].b)
            .unwrap()
            .pos();
        let mx = 0.5 * (a1.x + a2.x);
        let my = 0.5 * (a1.y + a2.y);

        let second = match first_auto {
            DoubleOrient::Left => DoubleOrient::Right,
            DoubleOrient::Right => DoubleOrient::Center,
            DoubleOrient::Center => DoubleOrient::Left,
        };
        let third = match second {
            DoubleOrient::Left => DoubleOrient::Right,
            DoubleOrient::Right => DoubleOrient::Center,
            DoubleOrient::Center => DoubleOrient::Left,
        };
        let expected_ring = [
            (BondOrder::Double, BondStereo::None, Some(first_auto)),
            (BondOrder::Double, BondStereo::None, Some(second)),
            (BondOrder::Double, BondStereo::None, Some(third)),
            (BondOrder::Triple, BondStereo::None, None),
            (BondOrder::Single, BondStereo::None, None),
        ];

        let mut ring_start = None;
        for expected in expected_ring {
            let plan = plan_hover_with_cycle_state(
                &ring,
                &DrawingTool::SingleBond,
                mx,
                my,
                DEFAULT_BOND_LENGTH,
                ring_start,
            );
            assert_eq!(plan.target_bond_id, Some(bond_id));
            assert_eq!(plan.cycle_preview, Some(expected));
            let (_, next_start) =
                apply_hover_plan_with_cycle(&mut ring, &plan, &DrawingTool::SingleBond, ring_start)
                    .unwrap();
            ring_start = next_start;
            let b = ring.bonds.iter().find(|b| b.id == bond_id).unwrap();
            assert_eq!((b.order, b.stereo, b.double_orient), expected);
        }
        assert_eq!(ring_start, None);
    }
    assert_eq!(ring_atoms.len(), 6);

    // (c) Wedge -> Single reset and stereo toggling + DoubleEither -> Triple
    let wedge_plan = plan_hover_with_cycle_state(
        &acyclic,
        &DrawingTool::WedgeBond,
        113.5,
        100.0,
        DEFAULT_BOND_LENGTH,
        None,
    );
    assert_eq!(
        wedge_plan.cycle_preview,
        Some((BondOrder::Single, BondStereo::Wedge, None))
    );
    apply_hover_plan_with_cycle(&mut acyclic, &wedge_plan, &DrawingTool::WedgeBond, None).unwrap();
    assert_eq!(acyclic.bonds[0].stereo, BondStereo::Wedge);

    // Plain single click on Wedge bond resets to plain Single first (not Double)
    let reset_plan = plan_hover_with_cycle_state(
        &acyclic,
        &DrawingTool::SingleBond,
        113.5,
        100.0,
        DEFAULT_BOND_LENGTH,
        None,
    );
    assert_eq!(
        reset_plan.cycle_preview,
        Some((BondOrder::Single, BondStereo::None, None))
    );
    apply_hover_plan_with_cycle(&mut acyclic, &reset_plan, &DrawingTool::SingleBond, None).unwrap();
    assert_eq!(acyclic.bonds[0].order, BondOrder::Single);
    assert_eq!(acyclic.bonds[0].stereo, BondStereo::None);

    // DoubleEither -> Triple
    acyclic.bonds[0].order = BondOrder::Double;
    acyclic.bonds[0].stereo = BondStereo::DoubleEither;
    let de_plan = plan_hover_with_cycle_state(
        &acyclic,
        &DrawingTool::SingleBond,
        113.5,
        100.0,
        DEFAULT_BOND_LENGTH,
        None,
    );
    assert_eq!(
        de_plan.cycle_preview,
        Some((BondOrder::Triple, BondStereo::None, None))
    );
    apply_hover_plan_with_cycle(&mut acyclic, &de_plan, &DrawingTool::SingleBond, None).unwrap();
    assert_eq!(acyclic.bonds[0].order, BondOrder::Triple);
    assert_eq!(acyclic.bonds[0].stereo, BondStereo::None);
}

#[test]
fn context_aware_pendant_ring_pivot_fused_flip_and_stereo_parity() {
    // 1. Ethylbenzene: selecting only ethyl pivots around the ring ipso carbon, keeping the ring
    //    attachment bond length intact.
    let mut ethylbenzene = parse_smiles("CCc1ccccc1").unwrap();
    let mut adj: HashMap<AtomId, Vec<AtomId>> = HashMap::new();
    for a in &ethylbenzene.atoms {
        adj.insert(a.id, Vec::new());
    }
    for b in &ethylbenzene.bonds {
        adj.get_mut(&b.a).unwrap().push(b.b);
        adj.get_mut(&b.b).unwrap().push(b.a);
    }
    let ch3_id = ethylbenzene
        .atoms
        .iter()
        .find(|a| adj[&a.id].len() == 1)
        .unwrap()
        .id;
    let ch2_id = adj[&ch3_id][0];
    let ipso_id = adj[&ch2_id]
        .iter()
        .copied()
        .find(|&id| id != ch3_id)
        .unwrap();

    let ipso_before = ethylbenzene
        .atoms
        .iter()
        .find(|a| a.id == ipso_id)
        .unwrap()
        .pos();
    let ch2_before = ethylbenzene
        .atoms
        .iter()
        .find(|a| a.id == ch2_id)
        .unwrap()
        .pos();
    let bond_len_before = (ch2_before.x - ipso_before.x).hypot(ch2_before.y - ipso_before.y);

    let ethyl_only = vec![ch3_id, ch2_id];
    assert!(rotate_atoms(&mut ethylbenzene, &ethyl_only, 60.0, None));
    let ch2_after = ethylbenzene
        .atoms
        .iter()
        .find(|a| a.id == ch2_id)
        .unwrap()
        .pos();
    let bond_len_after = (ch2_after.x - ipso_before.x).hypot(ch2_after.y - ipso_before.y);
    assert!(
        (bond_len_after - bond_len_before).abs() < 1e-6,
        "pendant rotation must pivot around ring ipso atom: len {bond_len_before:.2} -> {bond_len_after:.2}"
    );

    assert!(flip_atoms(
        &mut ethylbenzene,
        &ethyl_only,
        FlipAxis::Horizontal,
        None
    ));
    let ch2_flipped = ethylbenzene
        .atoms
        .iter()
        .find(|a| a.id == ch2_id)
        .unwrap()
        .pos();
    let bond_len_flipped = (ch2_flipped.x - ipso_before.x).hypot(ch2_flipped.y - ipso_before.y);
    assert!(
        (bond_len_flipped - bond_len_before).abs() < 1e-6,
        "pendant flip must reflect across ring ipso pivot: len {bond_len_before:.2} -> {bond_len_flipped:.2}"
    );

    // 2. Selecting ethyl + ring ipso atom pins the ipso atom (ring never distorts!) while
    //    still rotating/flipping the pendant group around it.
    let ethyl_plus_ipso = vec![ch3_id, ch2_id, ipso_id];
    assert!(flip_atoms(
        &mut ethylbenzene,
        &ethyl_plus_ipso,
        FlipAxis::Vertical,
        None
    ));
    let ipso_after_flip = ethylbenzene
        .atoms
        .iter()
        .find(|a| a.id == ipso_id)
        .unwrap()
        .pos();
    assert!(
        (ipso_after_flip.x - ipso_before.x).abs() < 1e-9
            && (ipso_after_flip.y - ipso_before.y).abs() < 1e-9,
        "ring junction ipso atom must remain pinned when flipping substituent + junction atom"
    );

    // 3. Fused ring lobe (naphthalene 4 outer atoms): flipping reflects across bridgehead bond,
    //    preserving both bridgehead bond lengths.
    let mut naph = parse_smiles("c1ccc2ccccc2c1").unwrap();
    let mut n_adj: HashMap<AtomId, Vec<AtomId>> = HashMap::new();
    for a in &naph.atoms {
        n_adj.insert(a.id, Vec::new());
    }
    for b in &naph.bonds {
        n_adj.get_mut(&b.a).unwrap().push(b.b);
        n_adj.get_mut(&b.b).unwrap().push(b.a);
    }
    let bridgeheads: Vec<AtomId> = naph
        .atoms
        .iter()
        .filter(|a| n_adj[&a.id].len() == 3)
        .map(|a| a.id)
        .collect();
    assert_eq!(bridgeheads.len(), 2);
    // Walk one 4-atom outer ear (excluding bridgeheads)
    let first_outer = n_adj[&bridgeheads[0]]
        .iter()
        .copied()
        .find(|&id| !bridgeheads.contains(&id))
        .unwrap();
    let mut ear = vec![first_outer];
    while ear.len() < 4 {
        let cur = *ear.last().unwrap();
        let next = n_adj[&cur]
            .iter()
            .copied()
            .find(|&id| !bridgeheads.contains(&id) && !ear.contains(&id))
            .unwrap();
        ear.push(next);
    }
    let b0_pos = naph
        .atoms
        .iter()
        .find(|a| a.id == bridgeheads[0])
        .unwrap()
        .pos();
    let o0_before = naph.atoms.iter().find(|a| a.id == ear[0]).unwrap().pos();
    let bridge_bond_before = (o0_before.x - b0_pos.x).hypot(o0_before.y - b0_pos.y);
    assert!(flip_atoms(&mut naph, &ear, FlipAxis::Horizontal, None));
    let o0_after = naph.atoms.iter().find(|a| a.id == ear[0]).unwrap().pos();
    let bridge_bond_after = (o0_after.x - b0_pos.x).hypot(o0_after.y - b0_pos.y);
    assert!(
        (bridge_bond_after - bridge_bond_before).abs() < 1e-6,
        "2-anchor fused lobe flip must reflect across bridgehead line: {bridge_bond_before:.2} -> {bridge_bond_after:.2}"
    );

    // 4. Whole chiral molecule flip H/V preserves absolute CIP (R)/(S) parity via Wedge <-> Dash swap.
    let mk_atom = |id: u64, x: f64, y: f64, el: &str| AtomNode {
        id: AtomId(id),
        x,
        y,
        element: el.to_owned(),
        label: None,
        charge: 0,
        isotope: None,
        molecule_id: MoleculeId::new("mol-1"),
    };
    let mut chiral = SceneSnapshot {
        atoms: vec![
            mk_atom(1, 200.0, 200.0, "C"),
            mk_atom(2, 173.0, 200.0, "F"),
            mk_atom(3, 213.5, 176.6, "Cl"),
            mk_atom(4, 227.0, 200.0, "Br"),
            mk_atom(5, 213.5, 223.4, "C"),
        ],
        bonds: vec![
            BondEdge::new(
                BondId(1),
                AtomId(1),
                AtomId(2),
                BondOrder::Single,
                BondStereo::Wedge,
                None,
            ),
            BondEdge::new(
                BondId(2),
                AtomId(1),
                AtomId(3),
                BondOrder::Single,
                BondStereo::Dash,
                None,
            ),
            BondEdge::new(
                BondId(3),
                AtomId(1),
                AtomId(4),
                BondOrder::Single,
                BondStereo::None,
                None,
            ),
            BondEdge::new(
                BondId(4),
                AtomId(1),
                AtomId(5),
                BondOrder::Single,
                BondStereo::None,
                None,
            ),
        ],
        arrows: Vec::new(),
        texts: Vec::new(),
        rects: Vec::new(),
        molecule_safety: Default::default(),
        next_atom_id: 6,
        next_bond_id: 5,
        next_molecule_seq: 2,
    };
    reconcile_fragment_ownership(&mut chiral);
    let initial_stereo = perceive_stereochemistry(&chiral);
    assert_eq!(initial_stereo.len(), 1);
    let expected_label = initial_stereo[0].label.clone();

    let all_chiral: Vec<AtomId> = chiral.atoms.iter().map(|a| a.id).collect();
    assert!(flip_atoms(
        &mut chiral,
        &all_chiral,
        FlipAxis::Horizontal,
        None
    ));
    assert_eq!(chiral.bonds[0].stereo, BondStereo::Dash);
    assert_eq!(chiral.bonds[1].stereo, BondStereo::Wedge);
    let flipped_stereo = perceive_stereochemistry(&chiral);
    assert_eq!(flipped_stereo.len(), 1);
    assert_eq!(
        flipped_stereo[0].label, expected_label,
        "flipping whole molecule must swap Wedge<->Dash so CIP stereochemistry stays {expected_label}"
    );
}

#[test]
fn cdxml_chemdraw_compat_arrows_rects_nested_fragments_stereo_and_bond_length() {
    let cdxml = r#"<?xml version="1.0" encoding="UTF-8" ?>
<!DOCTYPE CDXML SYSTEM "https://static.chemistry.revvitycloud.com/cdxml/CDXML.dtd">
<!-- ChemDraw 22.2 fixture with nested fragment, arrow, rect, stereo variants & 14.4pt bonds -->
<CDXML CreationProgram="ChemDraw 22.2" BondLength="14.40">
<colortable><color r="0" g="0" b="0"/><color r="1" g="0" b="0"/></colortable>
<fonttable><font id="3" charset="iso-8859-1" name="Arial"/></fonttable>
<page id="1" BoundingBox="0 0 600 400">
  <fragment id="2">
    <n id="3" p="100.00 100.00"/>
    <n id="4" p="114.40 100.00"/>
    <n id="5" p="128.80 100.00" NodeType="Fragment">
      <fragment id="6">
        <n id="7" p="128.80 100.00" Element="8"/>
        <n id="8" p="143.20 100.00"/>
        <b id="9" B="7" E="8" Order="1"/>
      </fragment>
    </n>
    <n id="10" p="100.00 114.40" Element="7"/>
    <b id="11" B="3" E="4" Order="2" DoublePosition="Left"/>
    <b id="12" B="4" E="5" Order="1" Display="WedgeEnd"/>
    <b id="13" B="3" E="10" Order="1" Display="WedgedHashEnd"/>
    <b id="14" B="4" E="10" Order="1" Display="Wavy"/>
  </fragment>
  <arrow id="15" BoundingBox="180.00 105.00 240.00 105.00" Tail3D="180.00 105.00 0" Head3D="240.00 105.00 0" ArrowheadHead="Full"/>
  <graphic id="16" GraphicType="Line" ArrowType="FullHead" BoundingBox="250.00 130.00 190.00 130.00"/>
  <graphic id="17" GraphicType="Rectangle" BoundingBox="90.00 85.00 155.00 135.00" LineType="Dashed"/>
  <t id="18" p="200.00 120.00"><s>Pd(OAc)</s><s>2, 80 C</s></t>
</page>
</CDXML>"#;

    let scene = parse_cdxml(cdxml).expect("parse ChemDraw CDXML");
    // BondLength="14.40" rescales to CANONICAL_BOND_LENGTH (27.0)
    let len_3_4 = {
        let a = &scene.atoms[0];
        let b = &scene.atoms[1];
        (a.x - b.x).hypot(a.y - b.y)
    };
    assert!(
        (len_3_4 - CANONICAL_BOND_LENGTH).abs() < 0.8,
        "expected BondLength=14.40 rescaled to {CANONICAL_BOND_LENGTH}, got {len_3_4}"
    );
    // All outer fragment bonds must remain connected after closing nested <fragment>
    assert_eq!(
        scene.bonds.len(),
        5,
        "expected 4 outer bonds + 1 nested fragment bond"
    );
    assert_eq!(scene.bonds[1].double_orient, Some(DoubleOrient::Left));
    // WedgeEnd from 4->5 swaps endpoints to a=5 (atoms[2]), b=4 (atoms[1]) with BondStereo::Wedge
    assert_eq!(scene.bonds[2].stereo, BondStereo::Wedge);
    assert_eq!(scene.bonds[2].a, scene.atoms[2].id);
    assert_eq!(scene.bonds[2].b, scene.atoms[1].id);
    assert_eq!(scene.bonds[3].stereo, BondStereo::Dash);
    assert_eq!(scene.bonds[3].a, scene.atoms[5].id);
    assert_eq!(scene.bonds[4].stereo, BondStereo::Racemic);

    assert_eq!(
        scene.arrows.len(),
        2,
        "must parse both <arrow> and <graphic ArrowType>"
    );
    assert_eq!(
        scene.rects.len(),
        1,
        "must parse <graphic GraphicType=\"Rectangle\">"
    );
    assert!(scene.rects[0].dashed);
    assert_eq!(scene.texts.len(), 1);
    assert_eq!(scene.texts[0].content, "Pd(OAc)2, 80 C");
}

#[test]
fn rect_corner_and_arrow_endpoint_hit_testing_matches_handles() {
    let rect = VisualRectNode {
        id: "rect-1".to_owned(),
        x: 100.0,
        y: 80.0,
        width: 140.0,
        height: 90.0,
        dashed: true,
        label: None,
        stroke: None,
        fill: None,
        stroke_width: Some(1.5),
    };
    assert_eq!(
        hit_rect_corner_within(&rect, 102.0, 82.0, HIT_HANDLE_DISTANCE),
        Some(RectCorner::Nw)
    );
    assert_eq!(
        hit_rect_corner_within(&rect, 238.0, 81.0, HIT_HANDLE_DISTANCE),
        Some(RectCorner::Ne)
    );
    assert_eq!(
        hit_rect_corner_within(&rect, 101.0, 169.0, HIT_HANDLE_DISTANCE),
        Some(RectCorner::Sw)
    );
    assert_eq!(
        hit_rect_corner_within(&rect, 242.0, 171.0, HIT_HANDLE_DISTANCE),
        Some(RectCorner::Se)
    );
    assert_eq!(
        hit_rect_corner_within(&rect, 170.0, 125.0, HIT_HANDLE_DISTANCE),
        None
    );

    let arrow = ArrowNode {
        id: "arrow-1".to_owned(),
        x1: 50.0,
        y1: 200.0,
        x2: 190.0,
        y2: 200.0,
        kind: ArrowKind::Visual,
        pointer_length: None,
        pointer_width: None,
        stroke: None,
        fill: None,
        stroke_width: Some(2.0),
    };
    assert_eq!(
        hit_arrow_endpoint_within(&arrow, 52.0, 203.0, HIT_HANDLE_DISTANCE),
        Some(ArrowEndpoint::Tail)
    );
    assert_eq!(
        hit_arrow_endpoint_within(&arrow, 188.0, 197.0, HIT_HANDLE_DISTANCE),
        Some(ArrowEndpoint::Head)
    );
    assert_eq!(
        hit_arrow_endpoint_within(&arrow, 120.0, 200.0, HIT_HANDLE_DISTANCE),
        None
    );
}

#[test]
fn cross_drag_bridge_planners_and_fragment_reconciliation() {
    let mut scene = SceneSnapshot::empty();
    let m1 = MoleculeId::new("mol-1");
    let m2 = MoleculeId::new("mol-2");

    // mol-1: 3 atoms (1-2-3, propane)
    let a1 = AtomId(1);
    let a2 = AtomId(2);
    let a3 = AtomId(3);
    scene.atoms.extend([
        AtomNode::carbon(a1, 100.0, 100.0, m1.clone()),
        AtomNode::carbon(a2, 127.0, 100.0, m1.clone()),
        AtomNode::carbon(a3, 140.5, 123.38, m1),
    ]);
    scene.bonds.extend([
        BondEdge::single(BondId(1), a1, a2),
        BondEdge::single(BondId(2), a2, a3),
    ]);

    // mol-2: 4 atoms (4-5-6-7, larger fragment!) with antiparallel edge 4-5 vs 1-2
    let a4 = AtomId(4);
    let a5 = AtomId(5);
    let a6 = AtomId(6);
    let a7 = AtomId(7);
    scene.atoms.extend([
        AtomNode::carbon(a4, 127.0, 140.0, m2.clone()),
        AtomNode::carbon(a5, 100.0, 140.0, m2.clone()),
        AtomNode::carbon(a6, 73.0, 140.0, m2.clone()),
        AtomNode::carbon(a7, 46.0, 140.0, m2.clone()),
    ]);
    scene.bonds.extend([
        BondEdge::single(BondId(3), a4, a5),
        BondEdge::single(BondId(4), a5, a6),
        BondEdge::single(BondId(5), a6, a7),
    ]);
    scene.next_atom_id = 8;
    scene.next_bond_id = 6;
    scene.next_molecule_seq = 3;

    // 1. V->V rejects self & already-bonded pairs; respects DoubleBond tool for unbonded pairs
    assert!(plan_bridge_vertex_to_vertex(&scene, a1, a1, &DrawingTool::SingleBond).is_none());
    assert!(plan_bridge_vertex_to_vertex(&scene, a1, a2, &DrawingTool::SingleBond).is_none());
    let vv = plan_bridge_vertex_to_vertex(&scene, a1, a3, &DrawingTool::DoubleBond).unwrap();
    assert_eq!(vv.kind, HoverKind::Bond);
    assert_eq!(vv.mode, HoverMode::Bridge);
    assert_eq!(vv.target_atom_id, Some(a3));
    assert_eq!(vv.segments.len(), 1);
    assert_eq!(vv.new_bonds[0].order, BondOrder::Double);

    // Cross-molecule V->V bridge reconciles ownership onto larger 4-atom fragment (mol-2)
    let mut vv_scene = scene.clone();
    let vv_cross =
        plan_bridge_vertex_to_vertex(&vv_scene, a1, a5, &DrawingTool::SingleBond).unwrap();
    apply_hover_plan(&mut vv_scene, &vv_cross, &DrawingTool::SingleBond).unwrap();
    assert_eq!(vv_scene.bonds.len(), 6);
    assert!(vv_scene.atoms.iter().all(|a| a.molecule_id == m2));

    // 2. V->E skips already-bonded endpoint and closes 3-ring; returns None once closed
    assert!(plan_bridge_vertex_to_edge(&scene, a1, BondId(1)).is_none());
    let ve_partial = plan_bridge_vertex_to_edge(&scene, a1, BondId(2)).unwrap();
    assert_eq!(ve_partial.kind, HoverKind::Ring);
    assert_eq!(ve_partial.mode, HoverMode::Bridge);
    assert_eq!(ve_partial.new_bonds.len(), 1);
    assert_eq!(ve_partial.new_bonds[0].b, PlannedEndpoint::Existing(a3));

    let mut ve_scene = scene.clone();
    let ve_full = plan_bridge_vertex_to_edge(&ve_scene, a1, BondId(3)).unwrap();
    assert_eq!(ve_full.new_bonds.len(), 2);
    apply_hover_plan(&mut ve_scene, &ve_full, &DrawingTool::SingleBond).unwrap();
    assert_eq!(ve_scene.bonds.len(), 7);
    assert!(plan_bridge_vertex_to_edge(&ve_scene, a1, BondId(3)).is_none());

    // 3. E->E: adjacent shared-vertex edges close 3-ring; antiparallel distinct edges avoid bow-tie
    let ee_shared = plan_bridge_edge_to_edge(&scene, BondId(1), BondId(2)).unwrap();
    assert_eq!(ee_shared.kind, HoverKind::Ring);
    assert_eq!(ee_shared.mode, HoverMode::Bridge);
    assert_eq!(ee_shared.new_bonds.len(), 1);
    assert!(
        (ee_shared.new_bonds[0].a == PlannedEndpoint::Existing(a1)
            && ee_shared.new_bonds[0].b == PlannedEndpoint::Existing(a3))
            || (ee_shared.new_bonds[0].a == PlannedEndpoint::Existing(a3)
                && ee_shared.new_bonds[0].b == PlannedEndpoint::Existing(a1))
    );

    assert!(plan_bridge_edge_to_edge(&scene, BondId(1), BondId(1)).is_none());
    let ee_4 = plan_bridge_edge_to_edge(&scene, BondId(1), BondId(3)).unwrap();
    assert_eq!(ee_4.kind, HoverKind::Ring);
    assert_eq!(ee_4.mode, HoverMode::Bridge);
    assert_eq!(ee_4.new_bonds.len(), 2);
    let p0 = Point::new(ee_4.segments[0][0], ee_4.segments[0][1]);
    let p1 = Point::new(ee_4.segments[0][2], ee_4.segments[0][3]);
    let q0 = Point::new(ee_4.segments[1][0], ee_4.segments[1][1]);
    let q1 = Point::new(ee_4.segments[1][2], ee_4.segments[1][3]);
    assert!(
        !segments_properly_intersect(p0, p1, q0, q1),
        "edge-to-edge bridge must choose non-crossing pairing"
    );
    let mut ee_scene = scene;
    apply_hover_plan(&mut ee_scene, &ee_4, &DrawingTool::SingleBond).unwrap();
    assert_eq!(ee_scene.bonds.len(), 7);
    assert!(plan_bridge_edge_to_edge(&ee_scene, BondId(1), BondId(3)).is_none());
}

#[test]
fn neighbor_aware_chain_ik_and_steric_crowding_avoidance() {
    let mut scene = SceneSnapshot::empty();
    let m1 = MoleculeId::new("mol-1");
    let a1 = AtomId(1);
    let a2 = AtomId(2);
    scene.atoms.extend([
        AtomNode::carbon(a1, 100.0, 200.0, m1.clone()),
        AtomNode::carbon(a2, 127.0, 200.0, m1.clone()),
    ]);
    scene.bonds.push(BondEdge::single(BondId(1), a1, a2));

    // 1. 1-neighbor anchor extends at exact 120° from neighbor bond toward drag axis
    let plan1 = plan_drag_grow_bond(
        &scene,
        &DrawingTool::SingleBond,
        127.0,
        200.0,
        Some(a2),
        190.0,
        175.0,
        DEFAULT_BOND_LENGTH,
    );
    assert!(plan1.new_atoms.len() >= 2);
    let b0_ang = (plan1.new_atoms[0].y - 200.0).atan2(plan1.new_atoms[0].x - 127.0);
    assert!(
        (b0_ang - (-std::f64::consts::PI / 3.0)).abs() < 1e-6,
        "expected -60 deg (120 deg from horizontal neighbor), got {:.2} deg",
        b0_ang.to_degrees()
    );
    for pair in plan1.segments.windows(2) {
        let u1 = [pair[0][0] - pair[0][2], pair[0][1] - pair[0][3]];
        let u2 = [pair[1][2] - pair[1][0], pair[1][3] - pair[1][1]];
        let dot = (u1[0] * u2[0] + u1[1] * u2[1]) / (u1[0].hypot(u1[1]) * u2[0].hypot(u2[1]));
        let vertex_deg = dot.clamp(-1.0, 1.0).acos().to_degrees();
        assert!(
            (vertex_deg - 120.0).abs() < 1e-4,
            "every zig-zag vertex angle must be 120 deg, got {vertex_deg:.3}"
        );
    }

    // 2. >=2 neighbors: gap >= 180° respects inside-gap drag, outside-gap drag bisects gap
    let mut forked = SceneSnapshot::empty();
    let c = AtomId(10);
    let n1 = AtomId(11);
    let n2 = AtomId(12);
    let r30 = std::f64::consts::PI / 6.0;
    forked.atoms.extend([
        AtomNode::carbon(c, 200.0, 200.0, m1.clone()),
        AtomNode::carbon(
            n1,
            200.0 - DEFAULT_BOND_LENGTH * r30.cos(),
            200.0 - DEFAULT_BOND_LENGTH * r30.sin(),
            m1.clone(),
        ),
        AtomNode::carbon(
            n2,
            200.0 - DEFAULT_BOND_LENGTH * r30.cos(),
            200.0 + DEFAULT_BOND_LENGTH * r30.sin(),
            m1.clone(),
        ),
    ]);
    forked.bonds.extend([
        BondEdge::single(BondId(10), c, n1),
        BondEdge::single(BondId(11), c, n2),
    ]);
    // Inside 240° right-facing gap (1-bond drag at +25 deg -> snaps to +30 deg)
    let inside = plan_drag_grow_bond(
        &forked,
        &DrawingTool::SingleBond,
        200.0,
        200.0,
        Some(c),
        226.0,
        212.0,
        DEFAULT_BOND_LENGTH,
    );
    let inside_ang = (inside.new_atoms[0].y - 200.0)
        .atan2(inside.new_atoms[0].x - 200.0)
        .to_degrees();
    assert!((inside_ang - 30.0).abs() < 1e-6, "got {inside_ang}");

    // Outside gap (dragging backward left at 180 deg) bisects largest gap -> 0 deg (right)
    let outside = plan_drag_grow_bond(
        &forked,
        &DrawingTool::SingleBond,
        200.0,
        200.0,
        Some(c),
        170.0,
        200.0,
        DEFAULT_BOND_LENGTH,
    );
    let outside_ang = (outside.new_atoms[0].y - 200.0)
        .atan2(outside.new_atoms[0].x - 200.0)
        .to_degrees();
    assert!(
        outside_ang.abs() < 1e-6,
        "expected 0 deg bisector, got {outside_ang}"
    );

    // 3. Steric crowding avoidance deflects intermediate step away from dense cluster
    let mut crowded = scene;
    // Unobstructed 3-bond drag from a2=(127,200) toward (195, 195) goes (-60 -> 0 -> ...)
    // placing atom[1] around (167.5, 176.62). Put a dense steric obstacle right there!
    let clear_plan = plan_drag_grow_bond(
        &crowded,
        &DrawingTool::SingleBond,
        127.0,
        200.0,
        Some(a2),
        195.0,
        195.0,
        DEFAULT_BOND_LENGTH,
    );
    assert!(clear_plan.new_atoms.len() >= 3);
    let natural_mid = clear_plan.new_atoms[1];
    let m2 = MoleculeId::new("mol-obstacle");
    for idx in 0..4 {
        crowded.atoms.push(AtomNode::carbon(
            AtomId(50 + idx),
            natural_mid.x + (idx as f64) * 2.0,
            natural_mid.y,
            m2.clone(),
        ));
    }
    let deflected = plan_drag_grow_bond(
        &crowded,
        &DrawingTool::SingleBond,
        127.0,
        200.0,
        Some(a2),
        195.0,
        195.0,
        DEFAULT_BOND_LENGTH,
    );
    let chosen_mid = deflected.new_atoms[1];
    assert!(
        (chosen_mid.x - natural_mid.x).hypot(chosen_mid.y - natural_mid.y) > 10.0,
        "crowded intermediate vertex must deflect away from steric clash: natural={natural_mid:?} chosen={chosen_mid:?}"
    );
}

#[test]
fn proximity_snapping_1_3_fusion_and_bay_region_closure() {
    // 1. Bay-region aromatic closure: 4-atom conjugated bay (0=1-2=3) + fused phenyl on 1-2
    let mut bay = SceneSnapshot::empty();
    let ring_ids = place_ring_blank(&mut bay, 200.0, 200.0, 6, true, DEFAULT_BOND_LENGTH).unwrap();
    let keep = [ring_ids[0], ring_ids[1], ring_ids[2], ring_ids[3]];
    delete_atoms(&mut bay, &[ring_ids[4], ring_ids[5]]);
    assert_eq!(bay.atoms.len(), 4);
    assert_eq!(bay.bonds.len(), 3);

    // Perturb bay.atoms[3] by 4.5px (< 0.3 * 27 = 8.1px) to prove tolerance & segment snap
    bay.atoms.iter_mut().find(|a| a.id == keep[3]).unwrap().x += 4.5;
    let perturbed_pos = bay.atoms.iter().find(|a| a.id == keep[3]).unwrap().pos();

    let b1 = bay.atoms[1].pos();
    let b2 = bay.atoms[2].pos();
    let bay_hx = 0.5 * (b1.x + b2.x) + (200.0 - 0.5 * (b1.x + b2.x)) * 0.25;
    let bay_hy = 0.5 * (b1.y + b2.y) + (200.0 - 0.5 * (b1.y + b2.y)) * 0.25;
    let bay_plan = plan_hover(
        &bay,
        &DrawingTool::Ring {
            sides: 6,
            aromatic: true,
        },
        bay_hx,
        bay_hy,
        DEFAULT_BOND_LENGTH,
    );
    assert_eq!(bay_plan.mode, HoverMode::Fused);
    assert_eq!(bay_plan.new_atoms.len(), 2, "must snap 2 existing bay ends");
    assert_eq!(
        bay_plan.new_bonds.len(),
        3,
        "must skip 2 already-existing bay bonds"
    );
    assert_eq!(bay_plan.segments.len(), 3);
    assert!(
        bay_plan.segments.iter().any(|s| {
            ((s[0] - perturbed_pos.x).hypot(s[1] - perturbed_pos.y) < 1e-6)
                || ((s[2] - perturbed_pos.x).hypot(s[3] - perturbed_pos.y) < 1e-6)
        }),
        "ghost segment must snap visually onto perturbed bay endpoint"
    );

    apply_hover_plan(
        &mut bay,
        &bay_plan,
        &DrawingTool::Ring {
            sides: 6,
            aromatic: true,
        },
    )
    .unwrap();
    assert_eq!(bay.atoms.len(), 6);
    assert_eq!(bay.bonds.len(), 6);
    assert!(validate_scene_valences(&bay).is_empty());

    // 2. 1,3-fusion on 3-atom elbow (keep[1]-keep[2]-keep[3]) -> adds 3 atoms, 4 bonds
    let mut elbow = SceneSnapshot::empty();
    let e_ids = place_ring_blank(&mut elbow, 200.0, 200.0, 6, false, DEFAULT_BOND_LENGTH).unwrap();
    delete_atoms(&mut elbow, &[e_ids[0], e_ids[4], e_ids[5]]);
    assert_eq!(elbow.atoms.len(), 3);
    assert_eq!(elbow.bonds.len(), 2);
    let mid12 = Point::new(
        0.5 * (elbow.atoms[0].x + elbow.atoms[1].x),
        0.5 * (elbow.atoms[0].y + elbow.atoms[1].y),
    );
    let _ = mid12;
    let p_a = elbow.atoms[0].pos();
    let p_b = elbow.atoms[1].pos();
    let mx = 0.5 * (p_a.x + p_b.x) + (200.0 - 0.5 * (p_a.x + p_b.x)) * 0.25;
    let my = 0.5 * (p_a.y + p_b.y) + (200.0 - 0.5 * (p_a.y + p_b.y)) * 0.25;
    let elbow_plan = plan_hover(
        &elbow,
        &DrawingTool::Ring {
            sides: 6,
            aromatic: false,
        },
        mx,
        my,
        DEFAULT_BOND_LENGTH,
    );
    assert_eq!(elbow_plan.mode, HoverMode::Fused);
    assert_eq!(elbow_plan.new_atoms.len(), 3);
    assert_eq!(elbow_plan.new_bonds.len(), 4);
    apply_hover_plan(
        &mut elbow,
        &elbow_plan,
        &DrawingTool::Ring {
            sides: 6,
            aromatic: false,
        },
    )
    .unwrap();
    assert_eq!(elbow.atoms.len(), 6);
    assert_eq!(elbow.bonds.len(), 6);

    // 3. Cross-fragment proximity snap merges onto larger molecule ID
    let mut cross = SceneSnapshot::empty();
    let m_big = MoleculeId::new("mol-big");
    let m_small = MoleculeId::new("mol-small");
    let big_ids =
        place_ring_blank(&mut cross, 200.0, 200.0, 6, false, DEFAULT_BOND_LENGTH).unwrap();
    for a in &mut cross.atoms {
        a.molecule_id = m_big.clone();
    }
    let fused_pts = fused_polygon_points(
        cross.atoms[0].pos(),
        cross.atoms[1].pos(),
        6,
        300.0,
        200.0,
        DEFAULT_BOND_LENGTH,
    );
    let target_pt = fused_pts[1];
    let s1 = cross.allocate_atom_id();
    let s2 = cross.allocate_atom_id();
    cross.atoms.push(AtomNode::carbon(
        s1,
        target_pt.x + 5.0,
        target_pt.y,
        m_small.clone(),
    ));
    cross.atoms.push(AtomNode::carbon(
        s2,
        target_pt.x + 32.0,
        target_pt.y,
        m_small,
    ));
    let sb = cross.allocate_bond_id();
    cross.bonds.push(BondEdge::single(sb, s1, s2));

    let cross_plan = plan_drag_grow_ring_with_snap(
        &cross,
        6,
        false,
        0.0,
        0.0,
        None,
        Some(cross.bonds[0].id),
        target_pt.x,
        target_pt.y,
        DEFAULT_BOND_LENGTH,
        false,
    );
    assert_eq!(
        cross_plan.new_atoms.len(),
        3,
        "must snap onto cross-fragment atom"
    );
    assert!(cross_plan
        .new_bonds
        .iter()
        .any(|pb| pb.a == PlannedEndpoint::Existing(s1) || pb.b == PlannedEndpoint::Existing(s1)));
    apply_hover_plan(
        &mut cross,
        &cross_plan,
        &DrawingTool::Ring {
            sides: 6,
            aromatic: false,
        },
    )
    .unwrap();
    assert_eq!(big_ids.len(), 6);
    assert!(cross.atoms.iter().all(|a| a.molecule_id == m_big));
}

#[test]
fn free_first_shell_chain_and_spiro_rotation_and_template_planners() {
    let mut scene = SceneSnapshot::empty();
    let m1 = MoleculeId::new("mol-1");
    let a1 = AtomId(1);
    let a2 = AtomId(2);
    scene.atoms.extend([
        AtomNode::carbon(a1, 100.0, 200.0, m1.clone()),
        AtomNode::carbon(a2, 127.0, 200.0, m1),
    ]);
    scene.bonds.push(BondEdge::single(BondId(1), a1, a2));
    scene.next_atom_id = 3;
    scene.next_bond_id = 2;

    // 1. Free first-shell bond rotation at 22° inside 1.35 * bond_length, Shift snaps to 30°
    let ang22 = 22.0_f64.to_radians();
    let p_in = Point::new(127.0 + 25.0 * ang22.cos(), 200.0 + 25.0 * ang22.sin());
    let free_1 = plan_drag_grow_bond_with_options(
        &scene,
        &DrawingTool::SingleBond,
        127.0,
        200.0,
        Some(a2),
        p_in.x,
        p_in.y,
        DEFAULT_BOND_LENGTH,
        true,
        false,
    );
    assert_eq!(free_1.new_atoms.len(), 1);
    let deg_free = (free_1.new_atoms[0].y - 200.0)
        .atan2(free_1.new_atoms[0].x - 127.0)
        .to_degrees();
    assert!((deg_free - 22.0).abs() < 1e-6, "got {deg_free}");

    let snap_1 = plan_drag_grow_bond_with_options(
        &scene,
        &DrawingTool::SingleBond,
        127.0,
        200.0,
        Some(a2),
        p_in.x,
        p_in.y,
        DEFAULT_BOND_LENGTH,
        true,
        true,
    );
    let deg_snap = (snap_1.new_atoms[0].y - 200.0)
        .atan2(snap_1.new_atoms[0].x - 127.0)
        .to_degrees();
    assert!((deg_snap - 30.0).abs() < 1e-6, "got {deg_snap}");

    // Beyond 1.35 * bond_length transitions cleanly to 2-bond 120° IK
    let p_out = Point::new(127.0 + 50.0 * ang22.cos(), 200.0 + 50.0 * ang22.sin());
    let chain_2 = plan_drag_grow_bond_with_options(
        &scene,
        &DrawingTool::SingleBond,
        127.0,
        200.0,
        Some(a2),
        p_out.x,
        p_out.y,
        DEFAULT_BOND_LENGTH,
        true,
        false,
    );
    assert_eq!(chain_2.new_atoms.len(), 2);

    // 2. Spiro ring vertex drag rotates continuously when snap=false and snaps to 15° when snap=true
    let spiro_free = plan_drag_grow_ring_with_snap(
        &scene,
        6,
        false,
        127.0,
        200.0,
        Some(a2),
        None,
        p_in.x,
        p_in.y,
        DEFAULT_BOND_LENGTH,
        false,
    );
    assert_eq!(spiro_free.mode, HoverMode::Spiro);
    let cx = spiro_free.new_atoms.iter().map(|p| p.x).sum::<f64>() / 5.0;
    let cy = spiro_free.new_atoms.iter().map(|p| p.y).sum::<f64>() / 5.0;
    let center_ang = ((cy - 200.0).atan2(cx - 127.0)).to_degrees();
    assert!((center_ang - 22.0).abs() < 5.0, "center_ang={center_ang}");

    let spiro_snap = plan_drag_grow_ring_with_snap(
        &scene,
        6,
        false,
        127.0,
        200.0,
        Some(a2),
        None,
        p_in.x,
        p_in.y,
        DEFAULT_BOND_LENGTH,
        true,
    );
    let scx = spiro_snap.new_atoms.iter().map(|p| p.x).sum::<f64>() / 5.0;
    let scy = spiro_snap.new_atoms.iter().map(|p| p.y).sum::<f64>() / 5.0;
    let snap_ang = ((scy - 200.0).atan2(scx - 127.0)).to_degrees();
    assert!((snap_ang - 15.0).abs() < 5.0, "snap_ang={snap_ang}");

    // 3. Template planners preserve heteroatoms across Blank, Spiro, and Fused modes
    let pyr = RingTemplateGeometry {
        name: "Pyridine",
        atoms: &[
            ("N", -0.866, 0.5),
            ("C", -0.866, -0.5),
            ("C", 0.0, -1.0),
            ("C", 0.866, -0.5),
            ("C", 0.866, 0.5),
            ("C", 0.0, 1.0),
        ],
        bonds: &[
            (0, 1, 2),
            (1, 2, 1),
            (2, 3, 2),
            (3, 4, 1),
            (4, 5, 2),
            (5, 0, 1),
        ],
    };
    let blank_tpl = plan_template_hover(&scene, &pyr, 300.0, 200.0, DEFAULT_BOND_LENGTH);
    assert_eq!(blank_tpl.mode, HoverMode::Blank);
    assert_eq!(blank_tpl.new_atoms.len(), 6);
    assert_eq!(blank_tpl.new_atom_elements[0], "N");
    let spiro_tpl = plan_template_hover(&scene, &pyr, 127.0, 200.0, DEFAULT_BOND_LENGTH);
    assert_eq!(spiro_tpl.mode, HoverMode::Spiro);
    assert_eq!(spiro_tpl.new_atoms.len(), 5);
    assert!(spiro_tpl.new_atom_elements.iter().any(|e| e == "N"));
    let fused_tpl = plan_template_hover(&scene, &pyr, 113.5, 200.0, DEFAULT_BOND_LENGTH);
    assert_eq!(fused_tpl.mode, HoverMode::Fused);
    assert_eq!(fused_tpl.new_atoms.len(), 4);
    apply_hover_plan(
        &mut scene,
        &fused_tpl,
        &DrawingTool::Template("Pyridine".into()),
    )
    .unwrap();
    assert_eq!(scene.atoms.len(), 6);
    assert!(scene.atoms.iter().any(|a| a.element == "N"));
}

#[test]
fn condensed_expansion_isotopes_l_alanine_cdxml_superatoms_and_sdf_offsets() {
    // 1. Charged oxygen valence (H3O+, R2OH+, R3O+)
    assert_eq!(implicit_hydrogens("O", 0, 1), 3);
    assert_eq!(implicit_hydrogens("O", 2, 1), 1);
    assert_eq!(implicit_hydrogens("O", 3, 1), 0);

    // 2. Linear formula / parenthesized / alkyl / ester / isotope expansion
    let c2h5 = expand_label_composition("C2H5", 1, 0).expect("C2H5");
    assert_eq!(c2h5.element_counts.get("C"), Some(&2));
    assert_eq!(c2h5.element_counts.get("H"), Some(&5));

    let co2tbu = expand_label_composition("CO2tBu", 1, 0).expect("CO2tBu");
    assert_eq!(co2tbu.element_counts.get("C"), Some(&5));
    assert_eq!(co2tbu.element_counts.get("O"), Some(&2));
    assert_eq!(co2tbu.element_counts.get("H"), Some(&9));

    let boh2 = expand_label_composition("B(OH)2", 1, 0).expect("B(OH)2");
    assert_eq!(boh2.element_counts.get("B"), Some(&1));
    assert_eq!(boh2.element_counts.get("O"), Some(&2));
    assert_eq!(boh2.element_counts.get("H"), Some(&2));

    let nme2 = expand_label_composition("N(Me)2", 1, 0).expect("N(Me)2");
    assert_eq!(nme2.element_counts.get("N"), Some(&1));
    assert_eq!(nme2.element_counts.get("C"), Some(&2));
    assert_eq!(nme2.element_counts.get("H"), Some(&6));

    let c3h7o = expand_label_composition("CH2(CH2)2OH", 1, 0).expect("CH2(CH2)2OH");
    assert_eq!(c3h7o.element_counts.get("C"), Some(&3));
    assert_eq!(c3h7o.element_counts.get("O"), Some(&1));
    assert_eq!(c3h7o.element_counts.get("H"), Some(&7));

    // 3. D / T / 13CH3 label metadata & Ph-D / Ph-CO2Et expansion & exact mass
    let (d_el, d_lbl, d_iso) = normalize_atom_label_meta("D");
    assert_eq!(d_el, "H");
    assert_eq!(d_lbl.as_deref(), Some("D"));
    assert_eq!(d_iso, Some(2));
    let (ac_el, ac_lbl, _) = normalize_atom_label_meta("Ac");
    assert_eq!(ac_el, "C");
    assert_eq!(ac_lbl.as_deref(), Some("Ac"));

    let mut ph_d = parse_smiles("c1ccccc1").unwrap();
    let d_id = AtomId(100);
    ph_d.atoms.push(AtomNode {
        id: d_id,
        x: ph_d.atoms[0].x + 27.0,
        y: ph_d.atoms[0].y,
        element: "H".to_owned(),
        label: Some("D".to_owned()),
        charge: 0,
        isotope: Some(2),
        molecule_id: MoleculeId::new("mol-1"),
    });
    ph_d.bonds.push(BondEdge::new(
        BondId(100),
        ph_d.atoms[0].id,
        d_id,
        BondOrder::Single,
        BondStereo::None,
        None,
    ));
    let ph_d_props =
        compute_molecule_properties(&ph_d, &MoleculeId::new("mol-1")).expect("ph-d props");
    assert_eq!(ph_d_props.formula, "C6H6");
    assert!(
        (ph_d_props.exact_mass - 79.053_227).abs() < 1e-4,
        "Ph-D exact mass = {}",
        ph_d_props.exact_mass
    );
    let ph_d_exp = expand_abbreviated_labels_for_export(&ph_d);
    assert!(ph_d_exp
        .atoms
        .iter()
        .any(|a| a.element == "H" && a.isotope == Some(2) && a.label.is_none()));

    // Ph-CO2Et expands to 11 heavy atoms with original AtomId preserved
    let mut ph_co2et = parse_smiles("c1ccccc1").unwrap();
    let c_att = AtomId(200);
    ph_co2et.atoms.push(AtomNode {
        id: c_att,
        x: ph_co2et.atoms[0].x + 27.0,
        y: ph_co2et.atoms[0].y,
        element: "C".to_owned(),
        label: Some("CO2Et".to_owned()),
        charge: 0,
        isotope: None,
        molecule_id: MoleculeId::new("mol-1"),
    });
    ph_co2et.bonds.push(BondEdge::new(
        BondId(200),
        ph_co2et.atoms[0].id,
        c_att,
        BondOrder::Single,
        BondStereo::None,
        None,
    ));
    let exp = expand_abbreviated_labels_for_export(&ph_co2et);
    assert_eq!(exp.atoms.len(), 11);
    assert!(exp.atoms.iter().any(|a| a.id == c_att && a.label.is_none()));

    // 4. L-alanine SMILES import stereochemistry (must perceive (S) across equivalent SMILES)
    for l_ala in ["N[C@@H](C)C(=O)O", "C[C@H](N)C(=O)O", "O=C(O)[C@@H](N)C"] {
        let sc = parse_smiles(l_ala).unwrap();
        let st = perceive_stereochemistry(&sc);
        assert_eq!(st.len(), 1, "expected 1 stereocenter for {l_ala}");
        assert_eq!(st[0].label, "(S)", "L-alanine {l_ala} must perceive (S)");
    }
    let d_ala = parse_smiles("N[C@H](C)C(=O)O").unwrap();
    let d_st = perceive_stereochemistry(&d_ala);
    assert_eq!(d_st.len(), 1);
    assert_eq!(d_st[0].label, "(R)");

    // Ring chiral center avoids wedging ring bonds when an exocyclic single bond exists
    let ring_chiral = parse_smiles("C[C@@H]1CCCCO1").unwrap();
    let wedged = ring_chiral
        .bonds
        .iter()
        .find(|b| b.stereo != BondStereo::None)
        .expect("wedged bond");
    assert!(
        wedged.a == ring_chiral.atoms[0].id || wedged.b == ring_chiral.atoms[0].id,
        "exocyclic methyl bond should be wedged instead of a ring bond"
    );

    // 5. CDXML case-insensitive <cdxml> + nested <fragment> superatom skipping
    let superatom_cdxml = r#"<?xml version="1.0" encoding="UTF-8"?>
<cdxml BondLength="14.40">
 <page id="1">
  <fragment id="2">
   <n id="3" p="100 100"/>
   <n id="4" p="114.4 100" NodeType="Fragment">
    <t p="114.4 100"><s>CO2Et</s></t>
    <fragment id="5">
     <n id="6" p="100 100" NodeType="ExternalConnectionPoint"/>
     <n id="7" p="114.4 100"/>
     <n id="8" p="128.8 100" Element="8"/>
     <b id="9" B="6" E="7" Order="1"/>
     <b id="10" B="7" E="8" Order="2"/>
    </fragment>
   </n>
   <b id="11" B="3" E="4" Order="1"/>
  </fragment>
 </page>
</cdxml>"#;
    let cdxml_scene = parse_cdxml(superatom_cdxml).expect("parse lowercase superatom cdxml");
    assert_eq!(
        cdxml_scene.atoms.len(),
        2,
        "nested superatom <fragment> must be skipped"
    );
    assert_eq!(cdxml_scene.bonds.len(), 1);
    assert_eq!(cdxml_scene.atoms[1].label.as_deref(), Some("CO2Et"));

    // 6. SDF preserves vertical SNAPCHEM_OFFSET_X / SNAPCHEM_OFFSET_Y layout
    let stacked_sdf = format!(
        "{}\n> <SNAPCHEM_OFFSET_X>\n0.0000\n\n> <SNAPCHEM_OFFSET_Y>\n-90.0000\n\n$$$$\n{}\n> <SNAPCHEM_OFFSET_X>\n0.0000\n\n> <SNAPCHEM_OFFSET_Y>\n90.0000\n\n$$$$\n",
        r#"
  SnapChem-Rust

  2  1  0  0  0  0  0  0  0  0999 V2000
    0.0000    0.0000    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0
    1.5000    0.0000    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0
  1  2  1  0  0  0
M  END"#.trim_start_matches('\n'),
        r#"
  SnapChem-Rust

  2  1  0  0  0  0  0  0  0  0999 V2000
    0.0000    0.0000    0.0000 O   0  0  0  0  0  0  0  0  0  0  0  0
    1.5000    0.0000    0.0000 C   0  0  0  0  0  0  0  0  0  0  0  0
  1  2  1  0  0  0
M  END"#.trim_start_matches('\n'),
    );
    let sdf_scene = parse_sdf(&stacked_sdf).expect("parse vertical SDF");
    let m1_y = 0.5 * (sdf_scene.atoms[0].y + sdf_scene.atoms[1].y);
    let m2_y = 0.5 * (sdf_scene.atoms[2].y + sdf_scene.atoms[3].y);
    assert!(
        m2_y - m1_y > 150.0,
        "expected vertical SDF offset ~180px preserved, got m1_y={m1_y}, m2_y={m2_y}"
    );
}

#[test]
fn outward_only_ring_fusion_and_chordless_side_occupancy() {
    use snapdraw_core::scene::{
        edge_ring_side_occupancy, plan_template_hover, RingTemplateGeometry,
    };

    // 1. Acyclic bond has (false, false) and remains unbiased on both sides
    let mut acyc = SceneSnapshot::empty();
    let m = MoleculeId::new("mol-1");
    let a1 = acyc.allocate_atom_id();
    let a2 = acyc.allocate_atom_id();
    acyc.atoms
        .push(AtomNode::carbon(a1, 200.0, 200.0, m.clone()));
    acyc.atoms.push(AtomNode::carbon(a2, 227.0, 200.0, m));
    acyc.bonds.push(BondEdge::single(BondId(1), a1, a2));
    assert_eq!(edge_ring_side_occupancy(&acyc, a1, a2), (false, false));
    let up_plan = plan_hover(
        &acyc,
        &DrawingTool::Ring {
            sides: 6,
            aromatic: false,
        },
        213.5,
        194.0,
        DEFAULT_BOND_LENGTH,
    );
    let dn_plan = plan_hover(
        &acyc,
        &DrawingTool::Ring {
            sides: 6,
            aromatic: false,
        },
        213.5,
        206.0,
        DEFAULT_BOND_LENGTH,
    );
    assert_eq!(up_plan.mode, HoverMode::Fused);
    assert_eq!(dn_plan.mode, HoverMode::Fused);
    let up_cy = up_plan.new_atoms.iter().map(|p| p.y).sum::<f64>() / 4.0;
    let dn_cy = dn_plan.new_atoms.iter().map(|p| p.y).sum::<f64>() / 4.0;
    assert!(
        up_cy < 200.0 && dn_cy > 200.0,
        "acyclic bond must flip sides freely"
    );

    // 2. Single benzene ring: every bond is single-sided, and inward hover/drag/template/place_ring_fused ALWAYS place outward
    let mut benz = SceneSnapshot::empty();
    place_ring_blank(&mut benz, 200.0, 200.0, 6, true, DEFAULT_BOND_LENGTH).unwrap();
    let bz_center = Point::new(
        benz.atoms.iter().map(|a| a.x).sum::<f64>() / 6.0,
        benz.atoms.iter().map(|a| a.y).sum::<f64>() / 6.0,
    );
    for b in &benz.bonds {
        let (hp, hn) = edge_ring_side_occupancy(&benz, b.a, b.b);
        assert!(
            hp ^ hn,
            "benzene bond {:?} must be single-sided: ({hp}, {hn})",
            b.id
        );
    }
    let b0 = benz.bonds[0].clone();
    let b0_a = benz.atoms.iter().find(|a| a.id == b0.a).unwrap().pos();
    let b0_b = benz.atoms.iter().find(|a| a.id == b0.b).unwrap().pos();
    let mid = Point::new(0.5 * (b0_a.x + b0_b.x), 0.5 * (b0_a.y + b0_b.y));
    // Point INWARD toward benzene center (5.8px inward: > 2.5px dead-center and <= 8.0px HIT_BOND_DISTANCE)
    let inward_x = mid.x + (bz_center.x - mid.x) * 0.25;
    let inward_y = mid.y + (bz_center.y - mid.y) * 0.25;
    let ring6_tool = DrawingTool::Ring {
        sides: 6,
        aromatic: true,
    };

    let hover_inward = plan_hover(&benz, &ring6_tool, inward_x, inward_y, DEFAULT_BOND_LENGTH);
    assert_eq!(hover_inward.mode, HoverMode::Fused);
    assert_eq!(hover_inward.new_atoms.len(), 4);
    let hov_cen = Point::new(
        hover_inward.new_atoms.iter().map(|p| p.x).sum::<f64>() / 4.0,
        hover_inward.new_atoms.iter().map(|p| p.y).sum::<f64>() / 4.0,
    );
    assert!(
        (hov_cen.x - bz_center.x).hypot(hov_cen.y - bz_center.y) > DEFAULT_BOND_LENGTH * 1.4,
        "hover inward on benzene bond must fuse outward, not overlap existing ring"
    );

    let drag_inward = plan_drag_grow_ring_with_snap(
        &benz,
        6,
        true,
        mid.x,
        mid.y,
        None,
        Some(b0.id),
        bz_center.x,
        bz_center.y,
        DEFAULT_BOND_LENGTH,
        false,
    );
    assert_eq!(drag_inward.mode, HoverMode::Fused);
    let drag_cen = Point::new(
        drag_inward.new_atoms.iter().map(|p| p.x).sum::<f64>() / 4.0,
        drag_inward.new_atoms.iter().map(|p| p.y).sum::<f64>() / 4.0,
    );
    assert!(
        (drag_cen.x - bz_center.x).hypot(drag_cen.y - bz_center.y) > DEFAULT_BOND_LENGTH * 1.4,
        "drag inward on benzene bond must fuse outward"
    );

    let pyr = RingTemplateGeometry {
        name: "Pyridine",
        atoms: &[
            ("N", -0.866, 0.5),
            ("C", -0.866, -0.5),
            ("C", 0.0, -1.0),
            ("C", 0.866, -0.5),
            ("C", 0.866, 0.5),
            ("C", 0.0, 1.0),
        ],
        bonds: &[
            (0, 1, 2),
            (1, 2, 1),
            (2, 3, 2),
            (3, 4, 1),
            (4, 5, 2),
            (5, 0, 1),
        ],
    };
    let tpl_inward = plan_template_hover(&benz, &pyr, inward_x, inward_y, DEFAULT_BOND_LENGTH);
    assert_eq!(tpl_inward.mode, HoverMode::Fused);
    let tpl_cen = Point::new(
        tpl_inward.new_atoms.iter().map(|p| p.x).sum::<f64>() / 4.0,
        tpl_inward.new_atoms.iter().map(|p| p.y).sum::<f64>() / 4.0,
    );
    assert!(
        (tpl_cen.x - bz_center.x).hypot(tpl_cen.y - bz_center.y) > DEFAULT_BOND_LENGTH * 1.4,
        "template fused inward must also place outward"
    );

    let mut benz_direct = benz.clone();
    let placed_ids = place_ring_fused(
        &mut benz_direct,
        b0.id,
        6,
        true,
        bz_center.x,
        bz_center.y,
        DEFAULT_BOND_LENGTH,
    )
    .unwrap();
    let direct_cen = Point::new(
        placed_ids
            .iter()
            .map(|id| benz_direct.atoms.iter().find(|a| a.id == *id).unwrap().x)
            .sum::<f64>()
            / 4.0,
        placed_ids
            .iter()
            .map(|id| benz_direct.atoms.iter().find(|a| a.id == *id).unwrap().y)
            .sum::<f64>()
            / 4.0,
    );
    assert!(
        (direct_cen.x - bz_center.x).hypot(direct_cen.y - bz_center.y) > DEFAULT_BOND_LENGTH * 1.4,
        "place_ring_fused with inward cursor must place outward"
    );

    // 3. Naphthalene shared central bond is 2-sided (true, true) and remains unbiased
    assert_eq!(
        edge_ring_side_occupancy(&benz_direct, b0.a, b0.b),
        (true, true)
    );
    let nx = -(b0_b.y - b0_a.y) / DEFAULT_BOND_LENGTH;
    let ny = (b0_b.x - b0_a.x) / DEFAULT_BOND_LENGTH;
    let ring5_tool = DrawingTool::Ring {
        sides: 5,
        aromatic: false,
    };
    let side_pos = plan_hover(
        &benz_direct,
        &ring5_tool,
        mid.x + nx * 5.5,
        mid.y + ny * 5.5,
        DEFAULT_BOND_LENGTH,
    );
    let side_neg = plan_hover(
        &benz_direct,
        &ring5_tool,
        mid.x - nx * 5.5,
        mid.y - ny * 5.5,
        DEFAULT_BOND_LENGTH,
    );
    assert_eq!(side_pos.mode, HoverMode::Fused);
    assert_eq!(side_neg.mode, HoverMode::Fused);
    let cen_pos = Point::new(
        side_pos.new_atoms.iter().map(|p| p.x).sum::<f64>() / side_pos.new_atoms.len() as f64,
        side_pos.new_atoms.iter().map(|p| p.y).sum::<f64>() / side_pos.new_atoms.len() as f64,
    );
    let cen_neg = Point::new(
        side_neg.new_atoms.iter().map(|p| p.x).sum::<f64>() / side_neg.new_atoms.len() as f64,
        side_neg.new_atoms.iter().map(|p| p.y).sum::<f64>() / side_neg.new_atoms.len() as f64,
    );
    assert!(
        (cen_pos.x - cen_neg.x).hypot(cen_pos.y - cen_neg.y) > DEFAULT_BOND_LENGTH * 1.4,
        "shared central naphthalene bond must flip cleanly between both occupied sides"
    );

    // 4. Pentalene (fused 5+5 -> outer 8-atom perimeter): chordless check rejects composite 8-cycle
    let mut pentalene = SceneSnapshot::empty();
    place_ring_blank(&mut pentalene, 200.0, 200.0, 5, false, DEFAULT_BOND_LENGTH).unwrap();
    let p_cen = Point::new(
        pentalene.atoms.iter().map(|a| a.x).sum::<f64>() / 5.0,
        pentalene.atoms.iter().map(|a| a.y).sum::<f64>() / 5.0,
    );
    let p_shared = pentalene.bonds[0].clone();
    place_ring_fused(
        &mut pentalene,
        p_shared.id,
        5,
        false,
        p_cen.x,
        p_cen.y,
        DEFAULT_BOND_LENGTH,
    )
    .unwrap();
    assert_eq!(
        edge_ring_side_occupancy(&pentalene, p_shared.a, p_shared.b),
        (true, true)
    );
    for b in &pentalene.bonds {
        if b.id == p_shared.id {
            continue;
        }
        let (hp, hn) = edge_ring_side_occupancy(&pentalene, b.a, b.b);
        assert!(
            hp ^ hn,
            "outer pentalene bond {:?} must remain single-sided despite 8-atom composite perimeter: ({hp}, {hn})",
            b.id
        );
    }
}

#[test]
fn bond_tool_cycles_double_triple_mixed_double_wedge_flip_and_linear_triple_extension() {
    let mut scene = SceneSnapshot::empty();
    let m = MoleculeId::new("mol-1");
    let a1 = scene.allocate_atom_id();
    let a2 = scene.allocate_atom_id();
    let a3 = scene.allocate_atom_id();
    scene
        .atoms
        .push(AtomNode::carbon(a1, 100.0, 200.0, m.clone()));
    scene
        .atoms
        .push(AtomNode::carbon(a2, 127.0, 200.0, m.clone()));
    scene.atoms.push(AtomNode::carbon(a3, 127.0, 173.0, m));
    // a2 has degree 2, a1 has degree 1 -> smart wedge/dash orientation prefers a2 as root
    scene.bonds.push(BondEdge::single(BondId(1), a1, a2));
    scene.bonds.push(BondEdge::single(BondId(2), a2, a3));

    // Double tool: Single -> Double(Center) -> Double(Left) -> Double(Right) -> Double(Center) (never Triple)
    let p_double_1 = plan_hover_with_cycle_state(
        &scene,
        &DrawingTool::DoubleBond,
        113.5,
        200.0,
        DEFAULT_BOND_LENGTH,
        None,
    );
    apply_hover_plan_with_cycle(&mut scene, &p_double_1, &DrawingTool::DoubleBond, None).unwrap();
    assert_eq!(scene.bonds[0].order, BondOrder::Double);
    let mut seen_orients = vec![scene.bonds[0].double_orient.unwrap()];
    for _ in 0..4 {
        let p = plan_hover_with_cycle_state(
            &scene,
            &DrawingTool::DoubleBond,
            113.5,
            200.0,
            DEFAULT_BOND_LENGTH,
            None,
        );
        apply_hover_plan_with_cycle(&mut scene, &p, &DrawingTool::DoubleBond, None).unwrap();
        assert_eq!(scene.bonds[0].order, BondOrder::Double);
        seen_orients.push(scene.bonds[0].double_orient.unwrap());
    }
    assert_eq!(seen_orients[0], seen_orients[3]);

    // Triple tool: sets Triple when not Triple; no-op HoverMode::None when already Triple
    let p_triple = plan_hover_with_cycle_state(
        &scene,
        &DrawingTool::TripleBond,
        113.5,
        200.0,
        DEFAULT_BOND_LENGTH,
        None,
    );
    assert_eq!(p_triple.mode, HoverMode::Cycle);
    apply_hover_plan_with_cycle(&mut scene, &p_triple, &DrawingTool::TripleBond, None).unwrap();
    assert_eq!(scene.bonds[0].order, BondOrder::Triple);
    let p_triple_noop = plan_hover_with_cycle_state(
        &scene,
        &DrawingTool::TripleBond,
        113.5,
        200.0,
        DEFAULT_BOND_LENGTH,
        None,
    );
    assert_eq!(p_triple_noop.mode, HoverMode::None);

    // Mixed-double tool sets DoubleEither
    let p_de = plan_hover_with_cycle_state(
        &scene,
        &DrawingTool::DoubleEitherBond,
        113.5,
        200.0,
        DEFAULT_BOND_LENGTH,
        None,
    );
    assert_eq!(p_de.mode, HoverMode::Cycle);
    apply_hover_plan_with_cycle(&mut scene, &p_de, &DrawingTool::DoubleEitherBond, None).unwrap();
    assert_eq!(scene.bonds[0].order, BondOrder::Double);
    assert_eq!(scene.bonds[0].stereo, BondStereo::DoubleEither);

    // Wedge tool sets Wedge with smart orientation (narrow root at higher-degree a2), then flips on repeat click
    let p_wedge = plan_hover_with_cycle_state(
        &scene,
        &DrawingTool::WedgeBond,
        113.5,
        200.0,
        DEFAULT_BOND_LENGTH,
        None,
    );
    apply_hover_plan_with_cycle(&mut scene, &p_wedge, &DrawingTool::WedgeBond, None).unwrap();
    assert_eq!(scene.bonds[0].order, BondOrder::Single);
    assert_eq!(scene.bonds[0].stereo, BondStereo::Wedge);
    assert_eq!(
        scene.bonds[0].a, a2,
        "smart orientation must place narrow root on heavier vertex a2"
    );
    assert_eq!(scene.bonds[0].b, a1);

    let p_wedge_flip = plan_hover_with_cycle_state(
        &scene,
        &DrawingTool::WedgeBond,
        113.5,
        200.0,
        DEFAULT_BOND_LENGTH,
        None,
    );
    assert_eq!(p_wedge_flip.mode, HoverMode::Cycle);
    apply_hover_plan_with_cycle(&mut scene, &p_wedge_flip, &DrawingTool::WedgeBond, None).unwrap();
    assert_eq!(scene.bonds[0].stereo, BondStereo::Wedge);
    assert_eq!(
        scene.bonds[0].a, a1,
        "second click with wedge tool must flip direction"
    );
    assert_eq!(scene.bonds[0].b, a2);

    // Clicking single-neighbor atom a1 with TripleBond extends 180° linearly left (73.0, 200.0)
    let p_tri_ext = plan_hover_with_cycle_state(
        &scene,
        &DrawingTool::TripleBond,
        100.0,
        200.0,
        DEFAULT_BOND_LENGTH,
        None,
    );
    assert_eq!(p_tri_ext.mode, HoverMode::Extend);
    assert_eq!(p_tri_ext.new_bonds[0].order, BondOrder::Triple);
    assert!((p_tri_ext.new_atoms[0].x - (100.0 - DEFAULT_BOND_LENGTH)).abs() < 1e-6);
    assert!((p_tri_ext.new_atoms[0].y - 200.0).abs() < 1e-6);
}

#[test]
fn chain_drag_sticky_buckets_hysteresis_and_terminal_stability() {
    let mut scene = SceneSnapshot::empty();
    let m1 = MoleculeId::new("mol-1");
    let a1 = AtomId(1);
    let a2 = AtomId(2);
    scene.atoms.extend([
        AtomNode::carbon(a1, 100.0, 200.0, m1.clone()),
        AtomNode::carbon(a2, 127.0, 200.0, m1),
    ]);
    scene.bonds.push(BondEdge::single(BondId(1), a1, a2));
    scene.next_atom_id = 3;
    scene.next_bond_id = 2;

    // 1. Multi-bond blank drag quantizes to consistent 30° sectors (no wobble across ±4°)
    let dist3 = 3.0 * DEFAULT_BOND_LENGTH * (std::f64::consts::PI / 6.0).cos();
    let a_plus = 4.0_f64.to_radians();
    let a_minus = (-4.0_f64).to_radians();
    let blank_p = plan_drag_grow_bond_with_options(
        &scene,
        &DrawingTool::SingleBond,
        300.0,
        200.0,
        None,
        300.0 + dist3 * a_plus.cos(),
        200.0 + dist3 * a_plus.sin(),
        DEFAULT_BOND_LENGTH,
        true,
        false,
    );
    let blank_m = plan_drag_grow_bond_with_options(
        &scene,
        &DrawingTool::SingleBond,
        300.0,
        200.0,
        None,
        300.0 + dist3 * a_minus.cos(),
        200.0 + dist3 * a_minus.sin(),
        DEFAULT_BOND_LENGTH,
        true,
        false,
    );
    assert_eq!(blank_p.segments.len(), 3);
    assert_eq!(blank_m.segments.len(), 3);
    for (p, q) in blank_p.new_atoms.iter().zip(blank_m.new_atoms.iter()) {
        assert!((p.x - q.x).abs() < 1e-6 && (p.y - q.y).abs() < 1e-6);
    }

    // 2. Terminal bond direction uses eff_axis (never flips when cursor sits near penultimate vertex)
    let ang25 = (-25.0_f64).to_radians();
    let plan_near_penult = plan_drag_grow_bond_with_options(
        &scene,
        &DrawingTool::SingleBond,
        127.0,
        200.0,
        Some(a2),
        127.0 + 50.0 * ang25.cos(),
        200.0 + 50.0 * ang25.sin(),
        DEFAULT_BOND_LENGTH,
        true,
        false,
    );
    let plan_far_penult = plan_drag_grow_bond_with_options(
        &scene,
        &DrawingTool::SingleBond,
        127.0,
        200.0,
        Some(a2),
        127.0 + 58.0 * ang25.cos(),
        200.0 + 58.0 * ang25.sin(),
        DEFAULT_BOND_LENGTH,
        true,
        false,
    );
    assert_eq!(plan_near_penult.segments.len(), 2);
    assert_eq!(plan_far_penult.segments.len(), 2);
    for (s1, s2) in plan_near_penult
        .segments
        .iter()
        .zip(plan_far_penult.segments.iter())
    {
        assert!((s1[2] - s2[2]).abs() < 1e-6 && (s1[3] - s2[3]).abs() < 1e-6);
    }

    // 3. Distance hysteresis holds count steady across bucket boundary tremors
    let mut sticky = ChainDragSticky::default();
    let call_at = |r: f64, deg: f64, st: &mut ChainDragSticky| {
        let th = deg.to_radians();
        plan_drag_grow_bond_stateful(
            &scene,
            &DrawingTool::SingleBond,
            127.0,
            200.0,
            Some(a2),
            127.0 + r * th.cos(),
            200.0 + r * th.sin(),
            DEFAULT_BOND_LENGTH,
            true,
            false,
            Some(st),
        )
    };
    assert_eq!(call_at(32.0, -5.0, &mut sticky).segments.len(), 1);
    assert_eq!(
        call_at(38.0, -5.0, &mut sticky).segments.len(),
        1,
        "1->2 hysteresis deadband must hold 1 bond at r=38"
    );
    assert_eq!(call_at(45.0, -5.0, &mut sticky).segments.len(), 2);
    assert_eq!(
        call_at(35.0, -5.0, &mut sticky).segments.len(),
        2,
        "2->1 hysteresis deadband must hold 2 bonds at r=35"
    );
    assert_eq!(call_at(66.0, -5.0, &mut sticky).segments.len(), 3);
    assert_eq!(
        call_at(56.0, -5.0, &mut sticky).segments.len(),
        3,
        "3->2 hysteresis deadband must hold 3 bonds at r=56"
    );

    // 4. 1-neighbor bisector hysteresis prevents -120° <-> +120° flip on small midline tremor
    let p_up = call_at(70.0, -4.0, &mut sticky);
    let dy_up = p_up.new_atoms[0].y - 200.0;
    assert!(dy_up < -10.0);
    let p_tremor = call_at(70.0, 4.0, &mut sticky);
    assert!(
        p_tremor.new_atoms[0].y < 190.0,
        "midline tremor +4 deg (0.14 rad diff < 0.17 rad hysteresis) must retain upward branch"
    );
    let p_down = call_at(70.0, 25.0, &mut sticky);
    assert!(
        p_down.new_atoms[0].y > 210.0,
        "decisive downward drag +25 deg must switch to downward branch"
    );
}

#[test]
fn policy_bundle_fingerprints_and_di_overrides() {
    let base = EditorPolicy::default();
    assert_eq!(
        base.content_fingerprint(),
        EditorPolicy::default().content_fingerprint()
    );

    let mut p_hit = base.clone();
    p_hit.hit_test.atom_radius_px += 1.0;
    assert_ne!(base.content_fingerprint(), p_hit.content_fingerprint());

    let mut p_chain = base.clone();
    p_chain.chain_drag.max_bonds = 10;
    assert_ne!(base.content_fingerprint(), p_chain.content_fingerprint());

    let mut p_ring = base.clone();
    p_ring.dynamic_ring.ratio_hysteresis = 0.01;
    assert_ne!(base.content_fingerprint(), p_ring.content_fingerprint());

    let mut p_gest = base.clone();
    p_gest.gesture.drag_activation_px = 12.0;
    assert_ne!(base.content_fingerprint(), p_gest.content_fingerprint());

    let mut p_lbl = base.clone();
    p_lbl.label_ranking.max_suggestions = 3;
    assert_ne!(base.content_fingerprint(), p_lbl.content_fingerprint());

    // HitTestPolicy tight radius excludes an atom 6 px away when atom_radius_px = 4.0
    let mut scene = SceneSnapshot::empty();
    let mol = MoleculeId::new("m1");
    scene
        .atoms
        .push(AtomNode::carbon(AtomId(1), 100.0, 100.0, mol.clone()));
    let tight = HitTestPolicy {
        atom_radius_px: 4.0,
        ..HitTestPolicy::default()
    };
    let hover_miss = plan_hover_with_policy(
        &scene,
        &DrawingTool::SingleBond,
        106.0,
        100.0,
        DEFAULT_BOND_LENGTH,
        None,
        &tight,
    );
    assert_eq!(hover_miss.target_atom_id, None);
    let wide = HitTestPolicy {
        atom_radius_px: 12.0,
        ..HitTestPolicy::default()
    };
    let hover_hit = plan_hover_with_policy(
        &scene,
        &DrawingTool::SingleBond,
        106.0,
        100.0,
        DEFAULT_BOND_LENGTH,
        None,
        &wide,
    );
    assert_eq!(hover_hit.target_atom_id, Some(AtomId(1)));

    // ChainDragPolicy max_bonds caps long drag-grow chains
    let mut chain_policy = ChainDragPolicy {
        max_bonds: 3,
        ..ChainDragPolicy::default()
    };
    chain_policy.sector_rad = std::f64::consts::PI / 6.0;
    let chain_plan = plan_drag_grow_bond_with_policy(
        &SceneSnapshot::empty(),
        &DrawingTool::SingleBond,
        0.0,
        0.0,
        None,
        600.0,
        0.0,
        DEFAULT_BOND_LENGTH,
        true,
        false,
        None,
        &chain_policy,
        &HitTestPolicy::default(),
    );
    assert_eq!(chain_plan.segments.len(), 3);

    // DynamicRingPolicy custom bounds + hysteresis override
    let ring_policy = DynamicRingPolicy {
        ratio_bounds: [0.5, 1.0, 1.5, 2.0, 2.5, 3.0],
        specs: [
            (3, false),
            (4, false),
            (5, false),
            (6, false),
            (6, true),
            (7, false),
            (8, false),
        ],
        ratio_hysteresis: 0.25,
        min_bond_length_px: 12.0,
    };
    let mut bucket = None;
    assert_eq!(ring_policy.resolve(20.0, 30.0, &mut bucket), (4, false));
    assert_eq!(bucket, Some(1));
    // With hysteresis 0.25, ratio 1.15 <= 1.0 + 0.25 stays in bucket 1
    assert_eq!(ring_policy.resolve(34.5, 30.0, &mut bucket), (4, false));

    // LabelRankingPolicy + canonicalize_label_case + standalone H-first check
    let custom_rank = LabelRankingPolicy {
        max_suggestions: 2,
        prefix_exact_case: 10,
        short_element_bonus: 0,
        exact_length_match_bonus: 0,
        composite_bonus: 200,
        ..LabelRankingPolicy::default()
    };
    let filtered =
        filter_label_suggestions_with_policy("O", custom_rank.max_suggestions, &custom_rank);
    assert_eq!(filtered.len(), 2);
    assert_eq!(filtered[0].kind, SuggestionKind::Composite);
    assert_eq!(canonicalize_label_case("ome"), Some("OMe"));
    assert_eq!(canonicalize_label_case("unknown"), None);
    assert!(is_h_first_standalone_element("O"));
    assert!(is_h_first_standalone_element("S"));
    assert!(!is_h_first_standalone_element("C"));
    assert!(!is_h_first_standalone_element("N"));

    // GesturePolicy alignment_snap_px & drag-edge auto-zoom fingerprints + bounded edge math
    let mut p_align = base.clone();
    p_align.gesture.alignment_snap_px = 12.0;
    assert_ne!(base.content_fingerprint(), p_align.content_fingerprint());

    let mut p_margin = base.clone();
    p_margin.gesture.drag_edge_auto_zoom_margin_px = 64.0;
    assert_ne!(base.content_fingerprint(), p_margin.content_fingerprint());

    let mut p_rate = base.clone();
    p_rate.gesture.drag_edge_auto_zoom_rate = 0.94;
    assert_ne!(base.content_fingerprint(), p_rate.content_fingerprint());

    let gp = GesturePolicy::default();
    assert_eq!(
        gp.drag_edge_auto_zoom_next_scale(50.0, 260.0, 800.0, 520.0, 1.0),
        None
    );
    assert_eq!(
        gp.drag_edge_auto_zoom_next_scale(60.0, 260.0, 800.0, 520.0, 1.0),
        None
    );
    let edge_next = gp
        .drag_edge_auto_zoom_next_scale(10.0, 260.0, 800.0, 520.0, 1.0)
        .expect("inside 50px edge margin must zoom out");
    assert!((edge_next - 0.976).abs() < 1e-9);
    // Negative overshoot under pointer capture stays bounded at drag_edge_auto_zoom_rate (0.97)
    let overshoot_next = gp
        .drag_edge_auto_zoom_next_scale(-30.0, 260.0, 800.0, 520.0, 1.0)
        .expect("negative overshoot must stay bounded");
    assert!((overshoot_next - 0.97).abs() < 1e-9);
    // Clamped strictly to zoom_min
    let clamp_next = gp
        .drag_edge_auto_zoom_next_scale(0.0, 260.0, 800.0, 520.0, 0.252)
        .expect("just above zoom_min clamps cleanly");
    assert!((clamp_next - gp.zoom_min).abs() < 1e-9);
    assert_eq!(
        gp.drag_edge_auto_zoom_next_scale(0.0, 260.0, 800.0, 520.0, gp.zoom_min),
        None
    );
    let disabled_edge = GesturePolicy {
        drag_edge_auto_zoom_margin_px: 0.0,
        ..GesturePolicy::default()
    };
    assert_eq!(
        disabled_edge.drag_edge_auto_zoom_next_scale(0.0, 0.0, 800.0, 520.0, 1.0),
        None
    );
}

#[test]
fn stretched_edge_normalization_preserves_heavier_anchor_and_canonical_ring() {
    use snapdraw_core::scene::{normalize_edge_by_weight, RingTemplateGeometry};

    // 1. Benzene (6 atoms, heavier) attached to stretched ethyl chain (7-8, 54px bond 6-7, 27px bond 7-8)
    let mut scene = SceneSnapshot::empty();
    let bz = place_ring_blank(&mut scene, 200.0, 200.0, 6, true, DEFAULT_BOND_LENGTH).unwrap();
    let anchor_id = bz[1];
    let anchor_pos = scene
        .atoms
        .iter()
        .find(|a| a.id == anchor_id)
        .unwrap()
        .pos();
    let mol = scene.atoms[0].molecule_id.clone();

    let a7 = scene.allocate_atom_id();
    let a8 = scene.allocate_atom_id();
    scene.atoms.push(AtomNode::carbon(
        a7,
        anchor_pos.x + 54.0,
        anchor_pos.y,
        mol.clone(),
    ));
    scene.atoms.push(AtomNode::carbon(
        a8,
        anchor_pos.x + 54.0 + 13.5,
        anchor_pos.y + 23.3827,
        mol,
    ));
    let stretched_bid = scene.allocate_bond_id();
    scene
        .bonds
        .push(BondEdge::single(stretched_bid, anchor_id, a7));
    let tail_bid = scene.allocate_bond_id();
    scene.bonds.push(BondEdge::single(tail_bid, a7, a8));

    // Boundary check: tolerance <= 2.0px is a strict no-op
    let mut within_tol = scene.clone();
    within_tol.atoms.iter_mut().find(|a| a.id == a7).unwrap().x = anchor_pos.x + 28.5;
    assert_eq!(
        normalize_edge_by_weight(&mut within_tol, stretched_bid, DEFAULT_BOND_LENGTH),
        0
    );

    // Hovering Ring-6 on stretched bond 6-7 plans moved_atoms for {a7, a8} AND canonical 27px segments
    let mid_x = anchor_pos.x + 27.0;
    let plan = plan_hover(
        &scene,
        &DrawingTool::Ring {
            sides: 6,
            aromatic: true,
        },
        mid_x,
        anchor_pos.y - 5.0,
        DEFAULT_BOND_LENGTH,
    );
    assert_eq!(plan.mode, HoverMode::Fused);
    assert_eq!(
        plan.moved_atoms.len(),
        2,
        "lighter ethyl subgraph must shift"
    );
    for seg in &plan.segments {
        let slen = (seg[2] - seg[0]).hypot(seg[3] - seg[1]);
        assert!(
            (slen - DEFAULT_BOND_LENGTH).abs() < 1e-4,
            "ghost fused segment must use canonical 27px, got {slen}"
        );
    }

    // Committing plan moves lighter subgraph rigidly and fuses a canonical 27px ring
    let mut committed = scene.clone();
    apply_hover_plan(
        &mut committed,
        &plan,
        &DrawingTool::Ring {
            sides: 6,
            aromatic: true,
        },
    )
    .unwrap();
    let anchor_after = committed
        .atoms
        .iter()
        .find(|a| a.id == anchor_id)
        .unwrap()
        .pos();
    assert!((anchor_after.x - anchor_pos.x).abs() < 1e-9);
    assert!((anchor_after.y - anchor_pos.y).abs() < 1e-9);
    let a7_after = committed.atoms.iter().find(|a| a.id == a7).unwrap().pos();
    let a8_after = committed.atoms.iter().find(|a| a.id == a8).unwrap().pos();
    assert!(
        ((a7_after.x - anchor_after.x).hypot(a7_after.y - anchor_after.y) - DEFAULT_BOND_LENGTH)
            .abs()
            < 1e-6
    );
    assert!(
        ((a8_after.x - a7_after.x).hypot(a8_after.y - a7_after.y) - DEFAULT_BOND_LENGTH).abs()
            < 1e-4,
        "terminal bond inside lighter subgraph must stay 27px"
    );

    // 2. Direct place_ring_fused & template fusion on stretched 2-atom bond anchor bond.a and produce 27px bonds
    let mut pair = SceneSnapshot::empty();
    let pm = MoleculeId::new("mol-1");
    let p1 = pair.allocate_atom_id();
    let p2 = pair.allocate_atom_id();
    pair.atoms
        .push(AtomNode::carbon(p1, 100.0, 200.0, pm.clone()));
    pair.atoms.push(AtomNode::carbon(p2, 154.0, 200.0, pm));
    let pb = pair.allocate_bond_id();
    pair.bonds.push(BondEdge::single(pb, p1, p2));

    let pyr = RingTemplateGeometry {
        name: "Pyridine",
        atoms: &[
            ("N", -0.866, 0.5),
            ("C", -0.866, -0.5),
            ("C", 0.0, -1.0),
            ("C", 0.866, -0.5),
            ("C", 0.866, 0.5),
            ("C", 0.0, 1.0),
        ],
        bonds: &[
            (0, 1, 2),
            (1, 2, 1),
            (2, 3, 2),
            (3, 4, 1),
            (4, 5, 2),
            (5, 0, 1),
        ],
    };
    let tpl_plan = plan_template_hover(&pair, &pyr, 127.0, 195.0, DEFAULT_BOND_LENGTH);
    assert_eq!(tpl_plan.mode, HoverMode::Fused);
    assert_eq!(tpl_plan.moved_atoms.len(), 1);
    for seg in &tpl_plan.segments {
        let slen = (seg[2] - seg[0]).hypot(seg[3] - seg[1]);
        assert!(
            (slen - DEFAULT_BOND_LENGTH).abs() < 0.2,
            "template fused segment must normalize to 27px, got {slen}"
        );
    }

    place_ring_fused(&mut pair, pb, 6, false, 127.0, 195.0, DEFAULT_BOND_LENGTH).unwrap();
    let p1_pos = pair.atoms.iter().find(|a| a.id == p1).unwrap().pos();
    let p2_pos = pair.atoms.iter().find(|a| a.id == p2).unwrap().pos();
    assert!((p1_pos.x - 100.0).abs() < 1e-6 && (p2_pos.x - 127.0).abs() < 1e-6);
}

#[test]
fn multi_molecule_per_centroid_transforms_and_one_anchor_bond_angle_flips() {
    use snapdraw_core::scene::resolve_transform_plans;

    // 1. Two disconnected whole molecules rotate & flip around their OWN centroids
    let mut scene = SceneSnapshot::empty();
    let m1 = place_ring_blank(&mut scene, 150.0, 200.0, 6, true, DEFAULT_BOND_LENGTH).unwrap();
    let m2 = place_ring_blank(&mut scene, 450.0, 200.0, 5, false, DEFAULT_BOND_LENGTH).unwrap();
    // Make m1 asymmetric + chiral-like wedge and m2 shifted vertically so centroids are distinct
    for a in &mut scene.atoms {
        if m2.contains(&a.id) {
            a.y += 40.0;
        }
    }
    let centroid_of = |sc: &SceneSnapshot, ids: &[AtomId]| {
        let sx = sc
            .atoms
            .iter()
            .filter(|a| ids.contains(&a.id))
            .map(|a| a.x)
            .sum::<f64>();
        let sy = sc
            .atoms
            .iter()
            .filter(|a| ids.contains(&a.id))
            .map(|a| a.y)
            .sum::<f64>();
        Point::new(sx / ids.len() as f64, sy / ids.len() as f64)
    };
    let c1_before = centroid_of(&scene, &m1);
    let c2_before = centroid_of(&scene, &m2);
    let all: Vec<AtomId> = scene.atoms.iter().map(|a| a.id).collect();
    let plans = resolve_transform_plans(&scene, &all, None);
    assert_eq!(plans.len(), 2);

    let a0_before = scene.atoms[0].pos();
    assert!(rotate_atoms(&mut scene, &all, 90.0, None));
    let c1_after = centroid_of(&scene, &m1);
    let c2_after = centroid_of(&scene, &m2);
    assert!((c1_after.x - c1_before.x).abs() < 1e-6 && (c1_after.y - c1_before.y).abs() < 1e-6);
    assert!((c2_after.x - c2_before.x).abs() < 1e-6 && (c2_after.y - c2_before.y).abs() < 1e-6);
    assert!(
        (scene.atoms[0].x - a0_before.x).hypot(scene.atoms[0].y - a0_before.y) > 10.0,
        "atoms inside each molecule must rotate around its own centroid"
    );

    // Custom pivot overrides per-centroid behavior and orbits both molecules together
    let mut custom_sc = scene.clone();
    assert!(rotate_atoms(
        &mut custom_sc,
        &all,
        180.0,
        Some(Point::new(300.0, 200.0))
    ));
    let c1_custom = centroid_of(&custom_sc, &m1);
    assert!((c1_custom.x - 450.0).abs() < 1e-4);

    // Flip H on both molecules keeps both centroids fixed
    assert!(flip_atoms(&mut scene, &all, FlipAxis::Horizontal, None));
    let c1_flip = centroid_of(&scene, &m1);
    let c2_flip = centroid_of(&scene, &m2);
    assert!((c1_flip.x - c1_before.x).abs() < 1e-6 && (c2_flip.x - c2_before.x).abs() < 1e-6);

    // 2. Diagonal (30 deg) 1-anchor pendant flips along bond axis (Horizontal) vs perpendicular (Vertical)
    let mut diag = SceneSnapshot::empty();
    let dm = MoleculeId::new("mol-1");
    let ring = place_ring_blank(&mut diag, 100.0, 100.0, 6, false, DEFAULT_BOND_LENGTH).unwrap();
    let ipso = ring[0];
    let ipso_pos = diag.atoms.iter().find(|a| a.id == ipso).unwrap().pos();
    let theta = 30.0_f64.to_radians();
    let ch2 = diag.allocate_atom_id();
    let ch3 = diag.allocate_atom_id();
    let ch2_init = Point::new(
        ipso_pos.x + DEFAULT_BOND_LENGTH * theta.cos(),
        ipso_pos.y + DEFAULT_BOND_LENGTH * theta.sin(),
    );
    // ch3 offset 60 deg away from bond axis (so NOT collinear)
    let beta = (30.0 + 60.0_f64).to_radians();
    let ch3_init = Point::new(
        ch2_init.x + DEFAULT_BOND_LENGTH * beta.cos(),
        ch2_init.y + DEFAULT_BOND_LENGTH * beta.sin(),
    );
    diag.atoms
        .push(AtomNode::carbon(ch2, ch2_init.x, ch2_init.y, dm.clone()));
    diag.atoms
        .push(AtomNode::carbon(ch3, ch3_init.x, ch3_init.y, dm));
    let b_att = diag.allocate_bond_id();
    let b_ext = diag.allocate_bond_id();
    diag.bonds.push(BondEdge::single(b_att, ipso, ch2));
    diag.bonds.push(BondEdge::single(b_ext, ch2, ch3));

    // Horizontal flip reflects across 30 deg bond axis: ch2 stays fixed, ch3 flips to opposite side of bond line
    let cross_before = (ch2_init.x - ipso_pos.x) * (ch3_init.y - ipso_pos.y)
        - (ch2_init.y - ipso_pos.y) * (ch3_init.x - ipso_pos.x);
    assert!(flip_atoms(
        &mut diag,
        &[ch2, ch3],
        FlipAxis::Horizontal,
        None
    ));
    let ch2_h = diag.atoms.iter().find(|a| a.id == ch2).unwrap().pos();
    let ch3_h = diag.atoms.iter().find(|a| a.id == ch3).unwrap().pos();
    assert!((ch2_h.x - ch2_init.x).abs() < 1e-6 && (ch2_h.y - ch2_init.y).abs() < 1e-6);
    let cross_after = (ch2_h.x - ipso_pos.x) * (ch3_h.y - ipso_pos.y)
        - (ch2_h.y - ipso_pos.y) * (ch3_h.x - ipso_pos.x);
    assert!((cross_after + cross_before).abs() < 1e-5);

    // Vertical flip reflects across perpendicular through ipso: ch2 flips to opposite side of ipso
    assert!(flip_atoms(&mut diag, &[ch2, ch3], FlipAxis::Vertical, None));
    let ch2_v = diag.atoms.iter().find(|a| a.id == ch2).unwrap().pos();
    assert!((ch2_v.x - (2.0 * ipso_pos.x - ch2_init.x)).abs() < 1e-6);
    assert!((ch2_v.y - (2.0 * ipso_pos.y - ch2_init.y)).abs() < 1e-6);

    // 3. Multi-chain selection (two chains on same ring) resolves 2 independent pivots
    let ipso2 = ring[3];
    let ipso2_pos = diag.atoms.iter().find(|a| a.id == ipso2).unwrap().pos();
    let other_c = diag.allocate_atom_id();
    diag.atoms.push(AtomNode::carbon(
        other_c,
        ipso2_pos.x - DEFAULT_BOND_LENGTH,
        ipso2_pos.y,
        diag.atoms[0].molecule_id.clone(),
    ));
    let ob = diag.allocate_bond_id();
    diag.bonds.push(BondEdge::single(ob, ipso2, other_c));
    let multi_plans = resolve_transform_plans(&diag, &[ch2, ch3, other_c], None);
    assert_eq!(multi_plans.len(), 2);
    assert!(rotate_atoms(&mut diag, &[ch2, ch3, other_c], 45.0, None));
    let c2_rot = diag.atoms.iter().find(|a| a.id == ch2).unwrap().pos();
    let oc_rot = diag.atoms.iter().find(|a| a.id == other_c).unwrap().pos();
    assert!(
        ((c2_rot.x - ipso_pos.x).hypot(c2_rot.y - ipso_pos.y) - DEFAULT_BOND_LENGTH).abs() < 1e-6
    );
    assert!(
        ((oc_rot.x - ipso2_pos.x).hypot(oc_rot.y - ipso2_pos.y) - DEFAULT_BOND_LENGTH).abs() < 1e-6
    );
}

#[test]
fn narrow_end_only_wedge_stereo_and_l_alanine_smiles_cdxml_parity() {
    let mol = MoleculeId::new("mol-1");
    let mk_atom = |id: u64, x: f64, y: f64, el: &str| AtomNode {
        id: AtomId(id),
        x,
        y,
        element: el.to_owned(),
        label: None,
        charge: 0,
        isotope: None,
        molecule_id: mol.clone(),
    };

    // Two adjacent chiral-capable centers C1 (I, Br, C2, H) and C2 (F, Cl, C1, H) joined by Wedge (C1 -> C2)
    let mut adj_chiral = SceneSnapshot {
        atoms: vec![
            mk_atom(1, 100.0, 100.0, "C"),  // C1
            mk_atom(2, 127.0, 100.0, "C"),  // C2
            mk_atom(3, 86.5, 76.6, "I"),    // on C1
            mk_atom(4, 86.5, 123.4, "Br"),  // on C1
            mk_atom(5, 140.5, 76.6, "F"),   // on C2
            mk_atom(6, 140.5, 123.4, "Cl"), // on C2
        ],
        bonds: vec![
            BondEdge::new(
                BondId(1),
                AtomId(1),
                AtomId(2),
                BondOrder::Single,
                BondStereo::Wedge,
                None,
            ),
            BondEdge::single(BondId(2), AtomId(1), AtomId(3)),
            BondEdge::single(BondId(3), AtomId(1), AtomId(4)),
            BondEdge::single(BondId(4), AtomId(2), AtomId(5)),
            BondEdge::single(BondId(5), AtomId(2), AtomId(6)),
        ],
        ..SceneSnapshot::empty()
    };

    let anns1 = perceive_stereochemistry(&adj_chiral);
    assert_eq!(
        anns1.len(),
        1,
        "only narrow-end C1 may perceive stereo: {anns1:?}"
    );
    assert_eq!(anns1[0].atom_id, Some(AtomId(1)));
    let c1_label_wedge = anns1[0].label.clone();

    // Flipping bond direction (narrow end -> C2) moves stereo exclusively to C2
    {
        let b0 = &mut adj_chiral.bonds[0];
        std::mem::swap(&mut b0.a, &mut b0.b);
    }
    let anns2 = perceive_stereochemistry(&adj_chiral);
    assert_eq!(
        anns2.len(),
        1,
        "only narrow-end C2 may perceive stereo: {anns2:?}"
    );
    assert_eq!(anns2[0].atom_id, Some(AtomId(2)));

    // Restore narrow end to C1, add a dedicated Dash bond narrow at C2: wide-end C1->C2 must not affect C2
    {
        let b0 = &mut adj_chiral.bonds[0];
        std::mem::swap(&mut b0.a, &mut b0.b);
    }
    adj_chiral.bonds[3].stereo = BondStereo::Dash; // a=C2, b=F (narrow at C2)
    let both_before = perceive_stereochemistry(&adj_chiral);
    assert_eq!(both_before.len(), 2);
    let c2_before = both_before
        .iter()
        .find(|a| a.atom_id == Some(AtomId(2)))
        .unwrap()
        .label
        .clone();
    adj_chiral.bonds[0].stereo = BondStereo::Dash; // invert C1->C2 bond only
    let both_after = perceive_stereochemistry(&adj_chiral);
    let c1_after = both_after
        .iter()
        .find(|a| a.atom_id == Some(AtomId(1)))
        .unwrap()
        .label
        .clone();
    let c2_after = both_after
        .iter()
        .find(|a| a.atom_id == Some(AtomId(2)))
        .unwrap()
        .label
        .clone();
    assert_ne!(c1_after, c1_label_wedge);
    assert_eq!(
        c2_after, c2_before,
        "wide-end wedge at C2 must contribute z=0"
    );

    // Verify L-alanine (S), D-alanine (R), and CDXML WedgeBegin/WedgeEnd narrow-end placement
    let l_ala = parse_smiles("N[C@@H](C)C(=O)O").unwrap();
    let d_ala = parse_smiles("N[C@H](C)C(=O)O").unwrap();
    assert_eq!(perceive_stereochemistry(&l_ala)[0].label, "(S)");
    assert_eq!(perceive_stereochemistry(&d_ala)[0].label, "(R)");

    let cdxml_adj = r#"<CDXML><page id="1"><fragment id="2">
        <n id="10" p="100 100"/>
        <n id="11" p="127 100"/>
        <n id="12" p="86.5 76.6" Element="53"/>
        <n id="13" p="86.5 123.4" Element="35"/>
        <n id="14" p="140.5 76.6" Element="9"/>
        <n id="15" p="140.5 123.4" Element="17"/>
        <b id="20" B="10" E="11" Order="1" Display="WedgeEnd"/>
        <b id="21" B="10" E="12" Order="1"/>
        <b id="22" B="10" E="13" Order="1"/>
        <b id="23" B="11" E="14" Order="1"/>
        <b id="24" B="11" E="15" Order="1"/>
    </fragment></page></CDXML>"#;
    let cdxml_scene = parse_cdxml(cdxml_adj).unwrap();
    let cdxml_stereo = perceive_stereochemistry(&cdxml_scene);
    assert_eq!(cdxml_stereo.len(), 1);
    assert_eq!(
        cdxml_stereo[0].atom_id,
        Some(cdxml_scene.atoms[1].id),
        "CDXML WedgeEnd from 10->11 sets narrow end at atom 11 only"
    );
}

#[test]
fn arrow_proximity_role_inference_and_manual_protection_invariants() {
    let mut scene = SceneSnapshot::empty();
    let left_id = MoleculeId::new("mol-left");
    let right_id = MoleculeId::new("mol-right");

    // Ethane on the left (x in [80, 107], y = 200)
    let a1 = AtomId(1);
    let a2 = AtomId(2);
    scene.atoms.extend([
        AtomNode::carbon(a1, 80.0, 200.0, left_id.clone()),
        AtomNode::carbon(a2, 107.0, 200.0, left_id.clone()),
    ]);
    scene.bonds.push(BondEdge::single(BondId(1), a1, a2));

    // Propane on the right (x in [240, 294], y = 200)
    let a3 = AtomId(3);
    let a4 = AtomId(4);
    let a5 = AtomId(5);
    scene.atoms.extend([
        AtomNode::carbon(a3, 240.0, 200.0, right_id.clone()),
        AtomNode::carbon(a4, 267.0, 200.0, right_id.clone()),
        AtomNode::carbon(a5, 294.0, 200.0, right_id.clone()),
    ]);
    scene.bonds.extend([
        BondEdge::single(BondId(2), a3, a4),
        BondEdge::single(BondId(3), a4, a5),
    ]);
    scene.next_atom_id = 6;
    scene.next_bond_id = 4;
    scene.next_molecule_seq = 3;

    // (a) Left -> right reaction arrow assigns SM (left) + PDT (right)
    scene
        .arrows
        .push(ArrowNode::reaction("arrow-1", 141.0, 200.0, 206.0, 200.0));
    let inferred_lr = infer_reaction_arrow_roles(&scene, 1.0);
    assert_eq!(
        inferred_lr.get(left_id.as_str()),
        Some(&ExperimentRole::Starting)
    );
    assert_eq!(
        inferred_lr.get(right_id.as_str()),
        Some(&ExperimentRole::Product)
    );

    let mut exp = ExperimentState::new();
    exp.sync_from_scene("page-1", &scene).unwrap();
    assert!(exp
        .apply_reaction_arrow_roles("page-1", &scene, 1.0)
        .unwrap());
    let rows_lr = exp.rows("page-1").unwrap();
    assert_eq!(rows_lr[0].role, ExperimentRole::Starting);
    assert_eq!(rows_lr[1].role, ExperimentRole::Product);

    // (b) Reversing the arrow flips inferred roles cleanly
    scene.arrows[0].x1 = 206.0;
    scene.arrows[0].x2 = 141.0;
    assert!(exp
        .apply_reaction_arrow_roles("page-1", &scene, 1.0)
        .unwrap());
    let rows_rl = exp.rows("page-1").unwrap();
    assert_eq!(rows_rl[0].role, ExperimentRole::Product);
    assert_eq!(rows_rl[1].role, ExperimentRole::Starting);

    // (c) Removing the arrow clears auto-inferred roles back to Unassigned
    let saved_arrow = scene.arrows.pop().unwrap();
    assert!(exp
        .apply_reaction_arrow_roles("page-1", &scene, 1.0)
        .unwrap());
    let rows_none = exp.rows("page-1").unwrap();
    assert_eq!(rows_none[0].role, ExperimentRole::Unassigned);
    assert_eq!(rows_none[1].role, ExperimentRole::Unassigned);

    // (d) Restore left -> right arrow, manually assign left SM + 120 mg, and assign right Reagent
    scene.arrows.push(saved_arrow);
    scene.arrows[0].x1 = 141.0;
    scene.arrows[0].x2 = 206.0;
    exp.set_role("page-1", &left_id, ExperimentRole::Starting)
        .unwrap();
    exp.set_weighed_mass_str("page-1", &left_id, "120").unwrap();
    exp.set_role("page-1", &right_id, ExperimentRole::Reagent)
        .unwrap();
    // Flip arrow right -> left: neither manual SM nor manual Reagent may be overwritten,
    // and product side cannot steal Starting when protected SM already exists.
    scene.arrows[0].x1 = 206.0;
    scene.arrows[0].x2 = 141.0;
    assert!(!exp
        .apply_reaction_arrow_roles("page-1", &scene, 1.0)
        .unwrap());
    scene.arrows.clear();
    assert!(!exp
        .apply_reaction_arrow_roles("page-1", &scene, 1.0)
        .unwrap());
    let rows_protected = exp.rows("page-1").unwrap();
    assert_eq!(rows_protected[0].role, ExperimentRole::Starting);
    assert!((rows_protected[0].mass_mg.unwrap().get() - 120.0).abs() < 1e-9);
    assert_eq!(rows_protected[1].role, ExperimentRole::Reagent);

    // (e) Legacy serialized row with "role": "starting" and no arrow flags stays protected
    let legacy_json = r#"{
      "pages": {
        "page-1": {
          "rows": [{
            "id": "mol-right",
            "name": "C3H8",
            "formula": "C3H8",
            "molecularWeight": 44.097,
            "role": "starting",
            "quantity": { "basis": "weighed", "weighedMass": 120.0, "weighedMassRaw": "120" },
            "active": true
          }],
          "protocol": { "title": "", "procedure": "", "conditions": { "solvent": "", "concentration": "", "volume": "", "time": "", "temperature": "", "atmosphere": "" }, "observations": "" }
        }
      }
    }"#;
    let mut legacy_exp: ExperimentState = serde_json::from_str(legacy_json).unwrap();
    let mut split_scene = scene.clone();
    split_scene.atoms.retain(|a| a.molecule_id == right_id);
    split_scene.bonds.retain(|b| b.id.0 == 2 || b.id.0 == 3);
    assert!(!legacy_exp
        .apply_reaction_arrow_roles("page-1", &split_scene, 1.0)
        .unwrap());
    assert_eq!(
        legacy_exp.rows("page-1").unwrap()[0].role,
        ExperimentRole::Starting
    );

    // (f) Larger-fragment split retains winning SM role & 120 mg mass while fresh fragment starts unmeasured
    split_scene.bonds.retain(|b| b.id != BondId(3)); // splits C3H8 (2+1): larger keeps mol-right
    legacy_exp
        .reconcile_scene_edit("page-1", &mut split_scene)
        .unwrap();
    let after_split = legacy_exp.rows("page-1").unwrap();
    assert_eq!(after_split.len(), 2);
    let survivor = after_split.iter().find(|r| r.id == right_id).unwrap();
    let fresh = after_split.iter().find(|r| r.id != right_id).unwrap();
    assert_eq!(survivor.role, ExperimentRole::Starting);
    assert!((survivor.mass_mg.unwrap().get() - 120.0).abs() < 1e-9);
    assert_eq!(fresh.role, ExperimentRole::Unassigned);
    assert!(fresh.mass_mg.is_none());
}
