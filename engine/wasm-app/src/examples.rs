use snapdraw_core::import::parse_smiles;
use snapdraw_core::layout::clean_scene_2d;
use snapdraw_core::model::{AtomId, BondId, MoleculeId, SceneSnapshot};
use snapdraw_ui_primitives::ui::icons::{render_svg_icon, ICON_FILE, ICON_FLASK};
#[cfg(target_arch = "wasm32")]
use std::cell::Cell;
#[cfg(target_arch = "wasm32")]
use std::rc::Rc;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{JsCast, JsValue};
#[cfg(target_arch = "wasm32")]
use web_sys::{Document, EventTarget, HtmlButtonElement, HtmlElement, Node, Window};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExampleEntry {
    pub id: &'static str,
    pub label: &'static str,
    pub icon_svg: &'static str,
}

pub const EXAMPLES: &[ExampleEntry] = &[
    ExampleEntry {
        id: "caffeine",
        label: "Caffeine",
        icon_svg: ICON_FLASK,
    },
    ExampleEntry {
        id: "aspirin",
        label: "Aspirin",
        icon_svg: ICON_FLASK,
    },
    ExampleEntry {
        id: "nitro-triples-sulfonate",
        label: "Nitro / Triple / Sulfonate",
        icon_svg: ICON_FLASK,
    },
    ExampleEntry {
        id: "ibuprofen",
        label: "Ibuprofen",
        icon_svg: ICON_FLASK,
    },
    ExampleEntry {
        id: "blank",
        label: "Blank Canvas",
        icon_svg: ICON_FILE,
    },
];

#[must_use]
pub fn example_trigger_title(active_id: Option<&str>) -> String {
    active_id
        .and_then(|id| EXAMPLES.iter().find(|e| e.id == id))
        .map(|entry| format!("Examples: {}", entry.label))
        .unwrap_or_else(|| "Load example structure".to_owned())
}

#[must_use]
pub fn render_example_trigger_icon_svg() -> String {
    render_svg_icon(ICON_FLASK, 18)
}

#[must_use]
pub fn render_example_option_icon_svg(icon_svg: &str) -> String {
    render_svg_icon(icon_svg, 16)
}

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

#[cfg(target_arch = "wasm32")]
#[derive(Clone)]
pub struct ExamplePicker {
    pub wrap: web_sys::Element,
    pub trigger_btn: HtmlButtonElement,
    pub menu: HtmlElement,
    pub items: Vec<(&'static str, HtmlButtonElement)>,
    open: Rc<Cell<bool>>,
}

#[cfg(target_arch = "wasm32")]
impl ExamplePicker {
    pub fn mount(
        doc: &Document,
        parent: &web_sys::Element,
        initial_id: Option<&str>,
    ) -> Result<Self, JsValue> {
        let wrap = doc.create_element("div")?;
        wrap.set_class_name("sd-menu-wrap");

        let trigger_btn: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
        trigger_btn.set_type("button");
        trigger_btn.set_class_name("sd-icon-btn");
        trigger_btn.set_attribute("data-testid", "snapdraw-examples-btn")?;
        trigger_btn.set_attribute("aria-label", "Load example structure")?;
        trigger_btn.set_attribute("aria-haspopup", "menu")?;
        trigger_btn.set_attribute("aria-expanded", "false")?;
        trigger_btn.set_inner_html(&render_example_trigger_icon_svg());
        wrap.append_child(&trigger_btn)?;

        let menu: HtmlElement = doc.create_element("div")?.dyn_into()?;
        menu.set_class_name("sd-examples-menu");
        menu.set_attribute("data-testid", "snapdraw-examples-menu")?;
        menu.set_attribute("role", "menu")?;
        menu.set_attribute("aria-label", "Example structures")?;
        let _ = menu.style().set_property("display", "none");

        let mut items = Vec::with_capacity(EXAMPLES.len());
        for entry in EXAMPLES {
            let item: HtmlButtonElement = doc.create_element("button")?.dyn_into()?;
            item.set_type("button");
            item.set_class_name("sd-examples-option");
            item.set_attribute("role", "menuitem")?;
            item.set_attribute("title", entry.label)?;
            item.set_attribute(
                "data-testid",
                &format!("snapdraw-example-option-{}", entry.id),
            )?;
            item.set_inner_html(&render_example_option_icon_svg(entry.icon_svg));
            let lbl = doc.create_element("span")?;
            lbl.set_text_content(Some(entry.label));
            item.append_child(&lbl)?;
            menu.append_child(&item)?;
            items.push((entry.id, item));
        }

        wrap.append_child(&menu)?;
        parent.append_child(&wrap)?;

        let picker = Self {
            wrap,
            trigger_btn,
            menu,
            items,
            open: Rc::new(Cell::new(false)),
        };
        picker.sync_active(initial_id);
        Ok(picker)
    }

    pub fn sync_active(&self, active_id: Option<&str>) {
        let title = example_trigger_title(active_id);
        if self.trigger_btn.get_attribute("title").as_deref() != Some(title.as_str()) {
            let _ = self.trigger_btn.set_attribute("title", &title);
        }
        for (id, btn) in &self.items {
            let active = if active_id == Some(*id) {
                "true"
            } else {
                "false"
            };
            if btn.get_attribute("data-active").as_deref() != Some(active) {
                let _ = btn.set_attribute("data-active", active);
            }
        }
    }

    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open.get()
    }

    pub fn set_open(&self, win: &Window, open: bool) {
        self.open.set(open);
        let _ = self
            .trigger_btn
            .set_attribute("aria-expanded", if open { "true" } else { "false" });
        if open {
            let _ = self.menu.style().set_property("display", "flex");
            self.reposition(win);
        } else {
            let _ = self.menu.style().set_property("display", "none");
        }
    }

    pub fn reposition(&self, win: &Window) {
        if !self.open.get() {
            return;
        }
        let btn_rect = self.trigger_btn.get_bounding_client_rect();
        let menu_rect = self.menu.get_bounding_client_rect();
        let menu_w = menu_rect.width().max(196.0);
        let menu_h = menu_rect.height().max(44.0);
        let vw = win
            .inner_width()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(1280.0);
        let vh = win
            .inner_height()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(820.0);
        let left = (btn_rect.right() - menu_w)
            .min((vw - menu_w - 8.0).max(8.0))
            .max(8.0);
        let top = if btn_rect.bottom() + 4.0 + menu_h <= vh - 8.0 {
            btn_rect.bottom() + 4.0
        } else {
            (btn_rect.top() - 4.0 - menu_h).max(8.0)
        };
        let st = self.menu.style();
        let _ = st.set_property("left", &format!("{left:.1}px"));
        let _ = st.set_property("top", &format!("{top:.1}px"));
    }

    #[must_use]
    pub fn contains_target(&self, target: Option<EventTarget>) -> bool {
        target
            .and_then(|t| t.dyn_into::<Node>().ok())
            .is_some_and(|node| self.wrap.contains(Some(&node)))
    }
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

    #[test]
    fn example_entries_expose_clean_icons_and_titles() {
        assert_eq!(EXAMPLES.len(), 5);
        assert_eq!(
            example_trigger_title(Some("caffeine")),
            "Examples: Caffeine"
        );
        assert_eq!(
            example_trigger_title(Some("blank")),
            "Examples: Blank Canvas"
        );
        assert_eq!(example_trigger_title(None), "Load example structure");
        let trigger_svg = render_example_trigger_icon_svg();
        assert!(trigger_svg.contains(r#"width="18" height="18""#));
        assert!(trigger_svg.contains("currentColor"));
        for entry in EXAMPLES {
            assert!(!entry.label.is_empty());
            let opt_svg = render_example_option_icon_svg(entry.icon_svg);
            assert!(opt_svg.contains(r#"width="16" height="16""#));
            assert!(opt_svg.contains("currentColor"));
        }
    }
}
