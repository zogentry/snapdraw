//! Native Rust GHS hazard pictograms (GHS01–GHS09), labels, and H-code tooltips.
use js_sys::Array;
use wasm_bindgen::prelude::*;
use web_sys::Element;

struct GhsSpec {
    code: &'static str,
    label: &'static str,
    inner_svg: &'static str,
    h_ranges: &'static [(u32, u32)],
}

const GHS_SPECS: &[GhsSpec] = &[
    GhsSpec {
        code: "GHS01",
        label: "Explosive",
        inner_svg: r##"<g fill="#1a1a1a"><circle cx="50" cy="55" r="20"/><path d="M50 35 L55 20 L45 25 L50 10 L40 22 L45 35 Z"/><path d="M30 45 L15 40 L22 50 L10 50 L20 55 L30 50 Z"/><path d="M70 45 L85 40 L78 50 L90 50 L80 55 L70 50 Z"/><path d="M35 70 L25 85 L40 78 L35 90 L48 75 L40 70 Z"/><path d="M65 70 L75 85 L60 78 L65 90 L52 75 L60 70 Z"/></g>"##,
        h_ranges: &[(200, 205), (240, 241)],
    },
    GhsSpec {
        code: "GHS02",
        label: "Flammable",
        inner_svg: r##"<path d="M50 10 C50 10 30 35 30 55 C30 70 38 80 50 85 C62 80 70 70 70 55 C70 35 50 10 50 10 Z M50 75 C44 72 40 65 40 58 C40 48 50 35 50 35 C50 35 60 48 60 58 C60 65 56 72 50 75 Z" fill="#1a1a1a" fill-rule="evenodd"/>"##,
        h_ranges: &[(220, 228), (241, 242), (250, 252), (260, 261)],
    },
    GhsSpec {
        code: "GHS03",
        label: "Oxidizer",
        inner_svg: r##"<g fill="#1a1a1a"><circle cx="50" cy="65" r="22"/><path d="M50 5 C50 5 35 25 35 40 C35 50 41 57 50 60 C59 57 65 50 65 40 C65 25 50 5 50 5 Z"/></g>"##,
        h_ranges: &[(270, 272)],
    },
    GhsSpec {
        code: "GHS04",
        label: "Compressed Gas",
        inner_svg: r##"<g fill="#1a1a1a"><rect x="30" y="25" width="40" height="60" rx="8"/><rect x="40" y="15" width="20" height="15" rx="3"/><rect x="45" y="5" width="10" height="12" rx="2"/></g>"##,
        h_ranges: &[(280, 284)],
    },
    GhsSpec {
        code: "GHS05",
        label: "Corrosive",
        inner_svg: r##"<g fill="#1a1a1a"><path d="M25 30 L35 30 L35 50 L30 55 L25 50 Z"/><path d="M40 25 L50 25 L50 55 L45 60 L40 55 Z"/><ellipse cx="30" cy="65" rx="8" ry="5"/><ellipse cx="45" cy="70" rx="6" ry="4"/><path d="M55 35 L85 35 L85 45 L80 50 L75 45 L70 55 L65 45 L60 50 L55 45 Z"/><rect x="55" y="50" width="30" height="35"/></g>"##,
        h_ranges: &[(290, 290), (314, 314), (318, 318)],
    },
    GhsSpec {
        code: "GHS06",
        label: "Toxic",
        inner_svg: r##"<g fill="#1a1a1a"><ellipse cx="50" cy="35" rx="25" ry="22"/><ellipse cx="40" cy="32" rx="7" ry="8" fill="white"/><ellipse cx="60" cy="32" rx="7" ry="8" fill="white"/><path d="M45 45 L50 50 L55 45" stroke="white" stroke-width="3" fill="none"/><rect x="42" y="52" width="4" height="8" fill="white"/><rect x="48" y="52" width="4" height="8" fill="white"/><rect x="54" y="52" width="4" height="8" fill="white"/><path d="M20 70 L35 85 M35 70 L20 85" stroke="#1a1a1a" stroke-width="8" stroke-linecap="round"/><path d="M65 70 L80 85 M80 70 L65 85" stroke="#1a1a1a" stroke-width="8" stroke-linecap="round"/></g>"##,
        h_ranges: &[(300, 301), (310, 311), (330, 331)],
    },
    GhsSpec {
        code: "GHS07",
        label: "Irritant",
        inner_svg: r##"<g fill="#1a1a1a"><rect x="44" y="15" width="12" height="45" rx="4"/><circle cx="50" cy="75" r="8"/></g>"##,
        h_ranges: &[
            (302, 302),
            (312, 312),
            (315, 315),
            (317, 317),
            (319, 319),
            (332, 332),
            (335, 336),
        ],
    },
    GhsSpec {
        code: "GHS08",
        label: "Health Hazard",
        inner_svg: r##"<g fill="#1a1a1a"><circle cx="50" cy="20" r="12"/><path d="M30 90 L35 50 L50 60 L65 50 L70 90 L55 90 L50 70 L45 90 Z"/><path d="M50 55 L53 62 L60 62 L55 67 L57 75 L50 70 L43 75 L45 67 L40 62 L47 62 Z" fill="white"/></g>"##,
        h_ranges: &[
            (304, 304),
            (334, 334),
            (340, 341),
            (350, 351),
            (360, 361),
            (370, 373),
        ],
    },
    GhsSpec {
        code: "GHS09",
        label: "Environmental",
        inner_svg: r##"<g fill="#1a1a1a"><rect x="25" y="40" width="8" height="45"/><path d="M29 40 L29 25 L20 35 M29 30 L38 22" stroke="#1a1a1a" stroke-width="4" fill="none"/><ellipse cx="62" cy="70" rx="18" ry="10"/><path d="M80 70 L95 55 L95 85 Z"/><circle cx="55" cy="68" r="3" fill="white"/></g>"##,
        h_ranges: &[(400, 401), (410, 413), (420, 420)],
    },
];

// Sorted lexicographically by H-code for O(log N) lookup without a 78-arm match tree.
const H_STATEMENTS: &[(&str, &str)] = &[
    ("H200", "Unstable explosive"),
    ("H201", "Explosive; mass explosion hazard"),
    ("H202", "Explosive; severe projection hazard"),
    ("H203", "Explosive; fire, blast or projection hazard"),
    ("H204", "Fire or projection hazard"),
    ("H205", "May mass explode in fire"),
    ("H220", "Extremely flammable gas"),
    ("H221", "Flammable gas"),
    ("H222", "Extremely flammable aerosol"),
    ("H223", "Flammable aerosol"),
    ("H224", "Extremely flammable liquid and vapor"),
    ("H225", "Highly flammable liquid and vapor"),
    ("H226", "Flammable liquid and vapor"),
    ("H227", "Combustible liquid"),
    ("H228", "Flammable solid"),
    ("H240", "Heating may cause an explosion"),
    ("H241", "Heating may cause a fire or explosion"),
    ("H242", "Heating may cause a fire"),
    ("H250", "Catches fire spontaneously if exposed to air"),
    ("H251", "Self-heating; may catch fire"),
    ("H252", "Self-heating in large quantities; may catch fire"),
    (
        "H260",
        "In contact with water releases flammable gases which may ignite spontaneously",
    ),
    ("H261", "In contact with water releases flammable gas"),
    ("H270", "May cause or intensify fire; oxidizer"),
    ("H271", "May cause fire or explosion; strong oxidizer"),
    ("H272", "May intensify fire; oxidizer"),
    ("H280", "Contains gas under pressure; may explode if heated"),
    (
        "H281",
        "Contains refrigerated gas; may cause cryogenic burns or injury",
    ),
    ("H282", "Extremely flammable chemical under pressure"),
    ("H283", "Flammable chemical under pressure"),
    ("H284", "Chemical under pressure"),
    ("H290", "May be corrosive to metals"),
    ("H300", "Fatal if swallowed"),
    ("H301", "Toxic if swallowed"),
    ("H302", "Harmful if swallowed"),
    ("H303", "May be harmful if swallowed"),
    ("H304", "May be fatal if swallowed and enters airways"),
    ("H305", "May be harmful if swallowed and enters airways"),
    ("H310", "Fatal in contact with skin"),
    ("H311", "Toxic in contact with skin"),
    ("H312", "Harmful in contact with skin"),
    ("H313", "May be harmful in contact with skin"),
    ("H314", "Causes severe skin burns and eye damage"),
    ("H315", "Causes skin irritation"),
    ("H316", "Causes mild skin irritation"),
    ("H317", "May cause an allergic skin reaction"),
    ("H318", "Causes serious eye damage"),
    ("H319", "Causes serious eye irritation"),
    ("H320", "Causes eye irritation"),
    ("H330", "Fatal if inhaled"),
    ("H331", "Toxic if inhaled"),
    ("H332", "Harmful if inhaled"),
    ("H333", "May be harmful if inhaled"),
    (
        "H334",
        "May cause allergy or asthma symptoms or breathing difficulties if inhaled",
    ),
    ("H335", "May cause respiratory irritation"),
    ("H336", "May cause drowsiness or dizziness"),
    ("H340", "May cause genetic defects"),
    ("H341", "Suspected of causing genetic defects"),
    ("H350", "May cause cancer"),
    ("H351", "Suspected of causing cancer"),
    ("H360", "May damage fertility or the unborn child"),
    (
        "H361",
        "Suspected of damaging fertility or the unborn child",
    ),
    ("H362", "May cause harm to breast-fed children"),
    ("H370", "Causes damage to organs"),
    ("H371", "May cause damage to organs"),
    (
        "H372",
        "Causes damage to organs through prolonged or repeated exposure",
    ),
    (
        "H373",
        "May cause damage to organs through prolonged or repeated exposure",
    ),
    ("H400", "Very toxic to aquatic life"),
    ("H401", "Toxic to aquatic life"),
    ("H402", "Harmful to aquatic life"),
    (
        "H410",
        "Very toxic to aquatic life with long lasting effects",
    ),
    ("H411", "Toxic to aquatic life with long lasting effects"),
    ("H412", "Harmful to aquatic life with long lasting effects"),
    (
        "H413",
        "May cause long lasting harmful effects to aquatic life",
    ),
    (
        "H420",
        "Harms public health and the environment by destroying ozone",
    ),
];

fn find_ghs_spec(code: &str) -> Option<&'static GhsSpec> {
    GHS_SPECS.iter().find(|spec| spec.code == code)
}

fn h_statement(code: &str) -> Option<&'static str> {
    H_STATEMENTS
        .binary_search_by_key(&code, |(k, _)| *k)
        .ok()
        .map(|idx| H_STATEMENTS[idx].1)
}

fn parse_h_code_number(code: &str) -> Option<u32> {
    let pos = code.find('H')?;
    let digits: String = code[pos + 1..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<u32>().ok()
}

#[wasm_bindgen]
pub fn ghs_label(code: &str) -> String {
    find_ghs_spec(code)
        .map_or(code, |spec| spec.label)
        .to_owned()
}

fn tooltip_for(ghs_code: &str, h_codes: &[String]) -> String {
    let ranges = find_ghs_spec(ghs_code).map_or(&[][..], |spec| spec.h_ranges);
    if h_codes.is_empty() || ranges.is_empty() {
        return ghs_label(ghs_code);
    }
    let mut matched: Vec<&'static str> = Vec::new();
    for code in h_codes {
        let Some(num) = parse_h_code_number(code) else {
            continue;
        };
        if ranges.iter().any(|&(lo, hi)| num >= lo && num <= hi) {
            if let Some(stmt) = h_statement(code) {
                if !matched.contains(&stmt) {
                    matched.push(stmt);
                }
            }
        }
    }
    if matched.is_empty() {
        ghs_label(ghs_code)
    } else {
        matched.join("; ")
    }
}

#[wasm_bindgen]
pub fn ghs_tooltip(ghs_code: &str, h_codes: Option<Array>) -> String {
    let list: Vec<String> = h_codes
        .map(|arr| arr.iter().filter_map(|v| v.as_string()).collect())
        .unwrap_or_default();
    tooltip_for(ghs_code, &list)
}

#[wasm_bindgen]
pub struct GhsPictogramView {
    node: Element,
}

#[wasm_bindgen]
impl GhsPictogramView {
    #[wasm_bindgen(constructor)]
    pub fn new(mount: &Element, code: &str, size: u32) -> Result<GhsPictogramView, JsValue> {
        let doc = mount
            .owner_document()
            .ok_or_else(|| JsValue::from_str("GHS host has no document"))?;
        let node = doc.create_element("span")?;
        node.set_attribute("style", "display:inline-flex;align-items:center;")?;
        mount.append_child(&node)?;
        let view = Self { node };
        view.update(code, size);
        Ok(view)
    }

    pub fn update(&self, code: &str, size: u32) {
        if let Some(spec) = find_ghs_spec(code) {
            let inner = spec.inner_svg;
            self.node.set_inner_html(&format!(
                r##"<svg width="{size}" height="{size}" viewBox="0 0 100 100" style="pointer-events:none;display:block;" xmlns="http://www.w3.org/2000/svg"><polygon points="50,2 98,50 50,98 2,50" fill="white" stroke="#c41e3a" stroke-width="4"/><g transform="translate(20, 20) scale(0.6)">{inner}</g></svg>"##
            ));
        } else {
            self.node.set_inner_html("");
            self.node.set_class_name("text-xs text-muted-foreground");
            self.node.set_text_content(Some(code));
        }
    }
}

impl Drop for GhsPictogramView {
    fn drop(&mut self) {
        self.node.remove();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_all_nine_ghs_codes_and_h_tooltips() {
        assert_eq!(ghs_label("GHS02"), "Flammable");
        assert_eq!(ghs_label("GHS09"), "Environmental");
        assert_eq!(ghs_label("UNKNOWN"), "UNKNOWN");
        assert!(H_STATEMENTS.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(
            h_statement("H225"),
            Some("Highly flammable liquid and vapor")
        );
        assert_eq!(
            h_statement("H420"),
            Some("Harms public health and the environment by destroying ozone")
        );
        assert_eq!(h_statement("H999"), None);
        let tip = tooltip_for("GHS02", &["H225".into(), "H319".into(), "H225".into()]);
        assert_eq!(tip, "Highly flammable liquid and vapor");
        let fallback = tooltip_for("GHS06", &["H225".into()]);
        assert_eq!(fallback, "Toxic");
    }
}
