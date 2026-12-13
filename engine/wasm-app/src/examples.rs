use snapdraw_core::import::parse_smiles;
use snapdraw_core::layout::clean_scene_2d;
use snapdraw_core::model::{AtomId, BondId, MoleculeId, SceneSnapshot};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExampleEntry {
    pub id: &'static str,
    pub label: &'static str,
}

pub const EXAMPLES: &[ExampleEntry] = &[
    ExampleEntry {
        id: "caffeine",
        label: "Example: Caffeine",
    },
    ExampleEntry {
        id: "aspirin",
        label: "Example: Aspirin",
    },
    ExampleEntry {
        id: "nitro-triples-sulfonate",
        label: "Example: Nitro / Triple / Sulfonate",
    },
    ExampleEntry {
        id: "ibuprofen",
        label: "Example: Ibuprofen",
    },
    ExampleEntry {
        id: "blank",
        label: "Blank Canvas",
    },
];

pub fn build_example_scene(id: &str) -> Option<SceneSnapshot> {
    match id {
        "blank" => Some(SceneSnapshot::empty()),
        "caffeine" => smiles_scene("Cn1cnc2c1c(=O)n(C)c(=O)n2C"),
        "aspirin" => smiles_scene("CC(=O)Oc1ccccc1C(=O)O"),
        "ibuprofen" => smiles_scene("CC(C)Cc1ccc(C(C)C(=O)O)cc1"),
        "nitro-triples-sulfonate" => Some(showcase_scene()),
        _ => None,
    }
}

fn smiles_scene(smiles: &str) -> Option<SceneSnapshot> {
    let mut scene = clean_scene_2d(&parse_smiles(smiles).ok()?, None);
    center_scene(&mut scene, 460.0, 250.0);
    Some(scene)
}

fn center_scene(scene: &mut SceneSnapshot, target_x: f64, target_y: f64) {
    if scene.atoms.is_empty() {
        return;
    }
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for a in &scene.atoms {
        min_x = min_x.min(a.x);
        max_x = max_x.max(a.x);
        min_y = min_y.min(a.y);
        max_y = max_y.max(a.y);
    }
    let dx = target_x - 0.5 * (min_x + max_x);
    let dy = target_y - 0.5 * (min_y + max_y);
    for a in &mut scene.atoms {
        a.x += dx;
        a.y += dy;
    }
}

fn showcase_scene() -> SceneSnapshot {
    let mut scene = SceneSnapshot::empty();
    let specs: &[(&str, f64, f64)] = &[
        ("O=[N+]([O-])c1ccccc1", 210.0, 240.0),
        ("N#Cc1ccccc1", 430.0, 240.0),
        ("O=S(=O)([O-])c1ccccc1", 650.0, 240.0),
    ];
    let mut next_atom = 1u64;
    let mut next_bond = 1u64;
    let mut next_mol = 1u64;

    for &(smiles, cx, cy) in specs {
        let Ok(parsed) = parse_smiles(smiles) else {
            continue;
        };
        let mut part = clean_scene_2d(&parsed, None);
        center_scene(&mut part, cx, cy);
        let mid = MoleculeId::new(format!("showcase-{next_mol}"));
        next_mol += 1;
        let mut atom_map = std::collections::HashMap::new();
        for mut a in part.atoms {
            let nid = AtomId(next_atom);
            next_atom += 1;
            atom_map.insert(a.id, nid);
            a.id = nid;
            a.molecule_id = mid.clone();
            scene.atoms.push(a);
        }
        for mut b in part.bonds {
            let (Some(&a1), Some(&a2)) = (atom_map.get(&b.a), atom_map.get(&b.b)) else {
                continue;
            };
            b.id = BondId(next_bond);
            next_bond += 1;
            b.a = a1;
            b.b = a2;
            scene.bonds.push(b);
        }
    }
    scene
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_builtin_examples_parse_and_clean() {
        for entry in EXAMPLES {
            let scene = build_example_scene(entry.id).expect("example must build");
            if entry.id == "blank" {
                assert!(scene.atoms.is_empty());
            } else {
                assert!(
                    !scene.atoms.is_empty(),
                    "example {} should have atoms",
                    entry.id
                );
                assert!(
                    !scene.bonds.is_empty(),
                    "example {} should have bonds",
                    entry.id
                );
            }
        }
    }
}
