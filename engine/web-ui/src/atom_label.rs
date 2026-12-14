//! Atom-label glyphs and the positioning of adjacent chemical text runs.
use crate::canvas_color::CanvasColor;
use std::cell::RefCell;
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

thread_local! {
    static METRICS: RefCell<Option<CanvasRenderingContext2d>> = const { RefCell::new(None) };
}

/// Measure with the browser's loaded typeface and shaping engine, like the scene.
#[wasm_bindgen]
pub fn atom_glyph_width(font: &str, text: &str) -> Result<f64, JsValue> {
    METRICS.with(|slot| {
        let mut cached = slot.borrow_mut();
        if cached.is_none() {
            let document = web_sys::window()
                .and_then(|w| w.document())
                .ok_or_else(|| JsValue::from_str("No document for atom font metrics"))?;
            let canvas: HtmlCanvasElement = document.create_element("canvas")?.dyn_into()?;
            let ctx = canvas
                .get_context("2d")?
                .ok_or_else(|| JsValue::from_str("Canvas2D unavailable"))?
                .dyn_into()?;
            *cached = Some(ctx);
        }
        let ctx = cached.as_ref().unwrap();
        ctx.set_font(font);
        Ok(ctx.measure_text(text)?.width())
    })
}

/// The scene graph has already set the device-pixel, zoom and local transforms,
/// opacity, and clipping. Chemical glyphs use an unpadded left-aligned box.
#[wasm_bindgen]
pub fn paint_atom_glyph(
    context: &CanvasRenderingContext2d,
    text: &str,
    font: &str,
    color: &CanvasColor,
    line_height: f64,
    alphabetic: bool,
) -> Result<(), JsValue> {
    if text.is_empty() {
        return Ok(());
    }
    if !line_height.is_finite() || line_height < 0.0 {
        return Err("Invalid atom-label line height".into());
    }
    context.save();
    let result = (|| {
        context.set_font(font);
        color.set_fill(context)?;
        context.set_text_align("left");
        let mut y = line_height / 2.0;
        if alphabetic {
            context.set_text_baseline("alphabetic");
            let metrics = context.measure_text("M")?;
            y += (metrics.font_bounding_box_ascent() - metrics.font_bounding_box_descent()) / 2.0;
        } else {
            context.set_text_baseline("middle");
        }
        for line in text.split('\n') {
            context.fill_text(line, 0.0, y)?;
            y += line_height;
        }
        Ok(())
    })();
    context.restore();
    result
}

/// Metrics for each run: right bound, bottom bound, first-letter center,
/// baseline box center Y, and whether the run must follow its predecessor LTR.
#[wasm_bindgen]
pub fn atom_segment_positions(
    metrics: &[f64],
    direction: f64,
    first_letter: bool,
) -> Result<Vec<f64>, JsValue> {
    layout(metrics, direction, first_letter).map_err(JsValue::from_str)
}

fn layout(metrics: &[f64], direction: f64, first_letter: bool) -> Result<Vec<f64>, &'static str> {
    let direction = match direction {
        0.0 => 0,
        1.0 => 1,
        2.0 => 2,
        3.0 => 3,
        _ => return Err("Unknown atom-label writing direction"),
    };
    let (records, remainder) = metrics.as_chunks::<5>();
    if !remainder.is_empty() {
        return Err("Incomplete atom-label metrics record");
    }
    let mut runs = records.iter();
    if runs
        .clone()
        .any(|run| !run[..4].iter().all(|v| v.is_finite()) || !matches!(run[4], 0.0 | 1.0))
    {
        return Err("Invalid atom-label metrics record");
    }
    let Some(first) = runs.next() else {
        return Ok(Vec::new());
    };
    let mut x = if runs.len() == 0 || (direction <= 1 && first_letter) {
        -first[2]
    } else {
        -first[0] / 2.0
    };
    let mut y = -first[3];
    let mut positions = Vec::with_capacity(metrics.len() / 5 * 2);
    positions.extend([x, y]);
    let mut prev = first;
    for run in runs {
        let dir = if run[4] != 0.0 { 0 } else { direction };
        match dir {
            0 => x += prev[0],
            1 => x -= run[0],
            2 | 3 => {
                x += prev[2] - run[2];
                y += if dir == 2 { -run[1] } else { prev[1] };
            }
            _ => {}
        }
        positions.extend([x, y]);
        prev = run;
    }
    Ok(positions)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_malformed_native_layout_requests() {
        assert!(layout(&[0.; 4], 0.0, true).is_err());
        assert!(layout(&[], 4.0, true).is_err());
        assert!(layout(&[], 1.5, true).is_err());
        assert!(layout(&[], f64::NAN, false).is_err());
        assert!(layout(&[f64::NAN, 1., 2., 3., 0.], 1.0, true).is_err());
        assert!(layout(&[1., 2., 3., 4., 2.], 0.0, false).is_err());
    }
    #[test]
    fn directions_and_unbreakable_suffix() {
        let mut m = [12., 14., 4., 6., 0., 8., 10., 2., 5., 0.];
        assert_eq!(layout(&m, 0.0, true).unwrap(), [-4., -6., 8., -6.]);
        assert_eq!(layout(&m, 1.0, false).unwrap(), [-6., -6., -14., -6.]);
        assert_eq!(layout(&m, 2.0, true).unwrap(), [-6., -6., -4., -16.]);
        assert_eq!(layout(&m, 3.0, true).unwrap(), [-6., -6., -4., 8.]);
        m[9] = 1.;
        assert_eq!(layout(&m, 2.0, true).unwrap(), [-6., -6., 6., -6.]);
        assert_eq!(layout(&m[..5], 2.0, false).unwrap(), [-4., -6.]);
    }
}

pub const LABEL_PAD_X: f64 = 1.9;
pub const LABEL_PAD_Y: f64 = 1.8;
const CAP_HALF_H_RATIO: f64 = 0.36;
const BOND_HALF_WIDTH_MARGIN: f64 = 1.0;
const INCIDENT_ENDPOINT_TOL: f64 = 0.5;
const VERTICAL_CLEARANCE_GAP: f64 = 4.0;
const DEFAULT_FONT_HEIGHT: f64 = 15.6;
pub const SUBSCRIPT_FONT_RATIO: f64 = 0.74;
pub const SUPERSCRIPT_FONT_RATIO: f64 = 0.66;
pub const SUBSCRIPT_DY_RATIO: f64 = 0.24;
pub const SUPERSCRIPT_DY_RATIO: f64 = -0.34;
pub const CHARGE_KERN_X_RATIO: f64 = -0.05;
const SCRIPT_VERTICAL_EXTENT_RATIO: f64 = 0.16;
const STACK_LINE_DY_RATIO: f64 = 0.88;
pub const TRIPLE_BOND_SPACING_RATIO: f64 = 0.72;
pub const TRIPLE_BOND_TRIM_SCALE: f64 = 0.25;

/// Resolved placement and display orientation for an atom label.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug, PartialEq)]
pub struct AtomLabelPlacement {
    pub text: String,
    pub anchor_right: bool,
    pub dx: f64,
    pub dy: f64,
}

/// Visual role of one atom-label text run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelRunKind {
    Normal = 0,
    Subscript = 1,
    Superscript = 2,
}

/// One parsed contiguous run before measurement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedLabelRun {
    pub text: String,
    pub kind: LabelRunKind,
}

/// One parsed line of an atom label (single-line or vertically stacked).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedLabelLine {
    pub raw_line: String,
    pub body_text: String,
    pub runs: Vec<ParsedLabelRun>,
    pub is_attachment_line: bool,
    pub is_stacked_h: bool,
    pub has_leading_iso: bool,
    pub has_charge_sup: bool,
}

/// One measured and positioned run ready for Canvas2D or SVG emission.
#[derive(Clone, Debug, PartialEq)]
pub struct PositionedLabelRun {
    pub text: String,
    pub kind: LabelRunKind,
    pub x: f64,
    pub y: f64,
    pub width: f64,
}

/// One measured and positioned line of an atom label.
#[derive(Clone, Debug, PartialEq)]
pub struct PositionedLabelLine {
    pub start_x: f64,
    pub y_offset: f64,
    pub width: f64,
    pub is_attachment_line: bool,
    pub is_stacked_h: bool,
    pub leading_iso_w: f64,
    pub charge_w: f64,
    pub runs: Vec<PositionedLabelRun>,
}

/// Complete anchored geometry for an atom label relative to `(0, 0)`.
#[derive(Clone, Debug, PartialEq)]
pub struct AnchoredLabelMetrics {
    pub rel_start_x: f64,
    pub total_w: f64,
    pub clip_rect: [f64; 4],
    pub body_clip_rect: [f64; 4],
    pub script_rects: Vec<[f64; 4]>,
    pub lines: Vec<PositionedLabelLine>,
}

/// A clipped world-space bond stroke segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClippedStroke {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

/// Geometry and clearance parameters for clipping a styled bond's strokes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BondGeometrySpec {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub shape: u32,
    pub orient: u32,
    pub ends: u32,
    pub spacing: f64,
    pub shortening: f64,
    pub r1: [f64; 4],
    pub r2: [f64; 4],
}

/// Typed bond or arrow obstacle passed into [`solve_atom_label_placement_measured`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BondObstacle {
    pub a_id: u64,
    pub b_id: u64,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub half_width: f64,
}

/// Structured input for [`solve_atom_label_placement_measured`].
pub struct PlacementQuery<'a> {
    pub atom_id: u64,
    pub atom_x: f64,
    pub atom_y: f64,
    pub base_text: &'a str,
    pub element: &'a str,
    pub charge: i32,
    pub neighbors: &'a [f64],
    pub bond_obstacles: &'a [BondObstacle],
    pub box_obstacles: &'a [f64],
    pub font_width: f64,
    pub font_height: f64,
}

#[derive(Clone, Copy)]
struct PlacementCandidateSpec<'a> {
    text_kind: CandidateTextKind,
    anchor_right: bool,
    dx: f64,
    dy: f64,
    base_bias: f64,
    is_displaced: bool,
    stack_dir: i8,
    _marker: std::marker::PhantomData<&'a ()>,
}

#[derive(Clone, Copy)]
enum CandidateTextKind {
    Right,
    Left,
    StackUp,
    StackDown,
}

struct EvaluatedCandidate {
    text: String,
    anchor_right: bool,
    dx: f64,
    dy: f64,
    score: f64,
    aabb: [f64; 4],
}

fn unicode_sup_to_ascii(ch: char) -> Option<char> {
    Some(match ch {
        '⁰' => '0',
        '¹' => '1',
        '²' => '2',
        '³' => '3',
        '⁴' => '4',
        '⁵' => '5',
        '⁶' => '6',
        '⁷' => '7',
        '⁸' => '8',
        '⁹' => '9',
        '⁺' => '+',
        '⁻' => '−',
        _ => return None,
    })
}

fn ascii_digit_to_unicode_sup(ch: char) -> Option<char> {
    Some(match ch {
        '0' => '⁰',
        '1' => '¹',
        '2' => '²',
        '3' => '³',
        '4' => '⁴',
        '5' => '⁵',
        '6' => '⁶',
        '7' => '⁷',
        '8' => '⁸',
        '9' => '⁹',
        _ => return None,
    })
}

fn to_unicode_sup_digits(digits: &str) -> String {
    digits
        .chars()
        .filter_map(ascii_digit_to_unicode_sup)
        .collect()
}

/// Extract optional leading isotope digits (1..=3 ASCII digits directly followed by an uppercase
/// letter, or leading Unicode superscript digits) and return `(isotope_ascii, rest)`.
fn split_leading_isotope(s: &str) -> (Option<String>, &str) {
    let mut sup_bytes = 0usize;
    let mut sup_ascii = String::new();
    for ch in s.chars() {
        if let Some(asc) = unicode_sup_to_ascii(ch).filter(char::is_ascii_digit) {
            sup_ascii.push(asc);
            sup_bytes += ch.len_utf8();
        } else {
            break;
        }
    }
    if sup_bytes > 0 {
        return (Some(sup_ascii), &s[sup_bytes..]);
    }
    let bytes = s.as_bytes();
    let mut n = 0usize;
    while n < bytes.len() && n < 3 && bytes[n].is_ascii_digit() {
        n += 1;
    }
    if n > 0 && n < bytes.len() && bytes[n].is_ascii_uppercase() {
        return (Some(s[..n].to_owned()), &s[n..]);
    }
    (None, s)
}

/// Extract an optional trailing inline charge sign (`+`, `-`, `−`) when `s.len() > 1`.
fn split_trailing_inline_charge(s: &str) -> (&str, Option<char>) {
    if let Some(last) = s.chars().next_back() {
        if matches!(last, '+' | '-' | '−') && s.len() > last.len_utf8() {
            return (&s[..s.len() - last.len_utf8()], Some(last));
        }
    }
    (s, None)
}

/// Format a formal charge integer (`+`, `−`, `2+`, `2−`).
#[must_use]
pub fn format_charge_text(charge: i32) -> String {
    if charge == 0 {
        return String::new();
    }
    let sign = if charge > 0 { "+" } else { "−" };
    let abs_c = charge.unsigned_abs();
    if abs_c == 1 {
        sign.to_owned()
    } else {
        format!("{abs_c}{sign}")
    }
}

/// Convert an attachment-first chemical label (e.g. `"OMe"`, `"NH2"`, `"CO2Me"`) into its
/// chemically proper left-extending form (`"MeO"`, `"H2N"`, `"MeO2C"`) when anchored on the right.
/// Unrecognized multi-character group names (e.g. `"Boc"`, `"Ph"`) keep their text unchanged
/// and rely on `anchor_right = true`.
#[wasm_bindgen]
pub fn reverse_atom_label_for_left(base_text: &str) -> String {
    let s = base_text.trim();
    if s.is_empty() || s.chars().count() <= 1 {
        return s.to_owned();
    }
    let (without_chg, inline_chg) = split_trailing_inline_charge(s);
    let (iso_opt, core) = split_leading_isotope(without_chg);
    let rev_core = reverse_core_label(core);

    let mut out = if let Some(iso) = iso_opt {
        let attach_el = derive_attachment_element(core);
        if rev_core == attach_el {
            format!("{iso}{rev_core}")
        } else if let Some(prefix) = rev_core.strip_suffix(attach_el) {
            format!("{prefix}{}{attach_el}", to_unicode_sup_digits(&iso))
        } else {
            format!("{iso}{rev_core}")
        }
    } else {
        rev_core
    };
    if let Some(ch) = inline_chg {
        out.push(ch);
    }
    out
}

fn reverse_core_label(s: &str) -> String {
    if s.is_empty() || s.chars().count() <= 1 {
        return s.to_owned();
    }
    if let Some(reversed) = exact_left_reversal(s) {
        return reversed.to_owned();
    }
    if let Some(rev_eh) = reverse_element_hydride(s) {
        return rev_eh;
    }
    if let Some(rev_comp) = reverse_composite_group(s) {
        return rev_comp;
    }
    s.to_owned()
}

fn reverse_element_hydride(s: &str) -> Option<String> {
    for el in [
        "Si", "Se", "As", "Ge", "Sn", "Pb", "Te", "C", "N", "O", "S", "P", "B",
    ] {
        if let Some(rest) = s.strip_prefix(el) {
            if rest == "H"
                || (rest.starts_with('H')
                    && rest.len() > 1
                    && rest[1..].bytes().all(|b| b.is_ascii_digit()))
            {
                return Some(format!("{rest}{el}"));
            }
        }
    }
    None
}

fn reverse_composite_group(s: &str) -> Option<String> {
    const KNOWN_GROUPS: &[&str] = &[
        "Me", "Et", "Pr", "nPr", "iPr", "i-Pr", "Bu", "nBu", "iBu", "sBu", "tBu", "t-Bu", "All",
        "Vinyl", "Cy", "cPr", "cBu", "cPent", "cHex", "Ph", "Tol", "Bn", "Ac", "Bz", "Ms", "Ts",
        "Tf", "Ns", "Boc", "Cbz", "Fmoc", "Alloc", "Troc", "Teoc", "THP", "MOM", "BOM", "SEM",
        "PMB", "TMS", "TES", "TIPS", "TBS", "TBDMS", "Tr", "CF3", "CCl3", "CHF2", "SO2Me",
    ];
    for (prefix, reversed_head) in [
        ("CONH", "HNOC"),
        ("NHCO", "OCNH"),
        ("CO2", "O2C"),
        ("SO2", "O2S"),
        ("OSO2", "O2SO"),
        ("NH", "HN"),
        ("O", "O"),
        ("S", "S"),
        ("N", "N"),
    ] {
        if let Some(group) = s.strip_prefix(prefix) {
            if KNOWN_GROUPS.contains(&group) {
                let rev_g = match group {
                    "CF3" => "F3C",
                    "CCl3" => "Cl3C",
                    "CHF2" => "F2HC",
                    "SO2Me" => "MeO2S",
                    other => other,
                };
                return Some(format!("{rev_g}{reversed_head}"));
            }
            if let Some(base) = group.strip_suffix('2') {
                if KNOWN_GROUPS.contains(&base) {
                    return Some(format!("{group}{reversed_head}"));
                }
            }
        }
    }
    None
}

const EXACT_LEFT_REVERSALS: &[(&str, &str)] = &[
    ("OMe", "MeO"),
    ("OEt", "EtO"),
    ("OiPr", "iPrO"),
    ("Oi-Pr", "i-PrO"),
    ("OtBu", "tBuO"),
    ("Ot-Bu", "t-BuO"),
    ("OBn", "BnO"),
    ("OPh", "PhO"),
    ("OAc", "AcO"),
    ("OBz", "BzO"),
    ("OAll", "AllO"),
    ("OCy", "CyO"),
    ("OMs", "MsO"),
    ("OTs", "TsO"),
    ("OTf", "TfO"),
    ("OTBS", "TBSO"),
    ("OTBDMS", "TBDMSO"),
    ("OTIPS", "TIPSO"),
    ("OTES", "TESO"),
    ("OTMS", "TMSO"),
    ("OTHP", "THPO"),
    ("OPMB", "PMBO"),
    ("OMOM", "MOMO"),
    ("OCF3", "F3CO"),
    ("OSO2Me", "MeO2SO"),
    ("OH", "HO"),
    ("SH", "HS"),
    ("SMe", "MeS"),
    ("SEt", "EtS"),
    ("SPh", "PhS"),
    ("SBn", "BnS"),
    ("SAc", "AcS"),
    ("SCF3", "F3CS"),
    ("NH2", "H2N"),
    ("NH", "HN"),
    ("NH3", "H3N"),
    ("NH4", "H4N"),
    ("NMe2", "Me2N"),
    ("NEt2", "Et2N"),
    ("NiPr2", "iPr2N"),
    ("NHMe", "MeHN"),
    ("NHEt", "EtHN"),
    ("NHiPr", "iPrHN"),
    ("NHPh", "PhHN"),
    ("NHBn", "BnHN"),
    ("NHAc", "AcHN"),
    ("NHBoc", "BocHN"),
    ("NHCbz", "CbzHN"),
    ("NHFmoc", "FmocHN"),
    ("NHTs", "TsHN"),
    ("NHMs", "MsHN"),
    ("NHTf", "TfHN"),
    ("NHSO2Me", "MeO2SHN"),
    ("NHCOMe", "MeCOHN"),
    ("NHCOPh", "PhCOHN"),
    ("NHCO2Me", "MeO2CHN"),
    ("NHCO2tBu", "tBuO2CHN"),
    ("NBoc", "BocN"),
    ("NCbz", "CbzN"),
    ("NCO", "OCN"),
    ("NCS", "SCN"),
    ("CO2", "O2C"),
    ("CO2Me", "MeO2C"),
    ("CO2Et", "EtO2C"),
    ("CO2iPr", "iPrO2C"),
    ("CO2tBu", "tBuO2C"),
    ("CO2t-Bu", "t-BuO2C"),
    ("CO2Bn", "BnO2C"),
    ("CO2Ph", "PhO2C"),
    ("CO2H", "HO2C"),
    ("COOH", "HOOC"),
    ("CONH2", "H2NOC"),
    ("CONHMe", "MeHNOC"),
    ("CONHEt", "EtHNOC"),
    ("CONHiPr", "iPrHNOC"),
    ("CONHBn", "BnHNOC"),
    ("CONHPh", "PhHNOC"),
    ("CONMe2", "Me2NOC"),
    ("CONEt2", "Et2NOC"),
    ("CHO", "OHC"),
    ("CN", "NC"),
    ("NO2", "O2N"),
    ("CF3", "F3C"),
    ("CCl3", "Cl3C"),
    ("CHF2", "F2HC"),
    ("CH3", "H3C"),
    ("CH2", "H2C"),
    ("CH", "HC"),
    ("CH4", "H4C"),
    ("CH2OH", "HOCH2"),
    ("CH2NH2", "H2NCH2"),
    ("CH2CN", "NCCH2"),
    ("CH2Cl", "ClH2C"),
    ("CH2Br", "BrH2C"),
    ("CH2F", "FH2C"),
    ("SO2Me", "MeO2S"),
    ("SO2CF3", "F3CO2S"),
    ("SO2NH2", "H2NO2S"),
    ("SO3", "O3S"),
    ("SO3H", "HO3S"),
    ("PO3", "O3P"),
    ("PO3H", "HO3P"),
    ("PO3H2", "H2O3P"),
    ("PO2H", "HO2P"),
    ("B(OH)2", "(HO)2B"),
    ("SiMe3", "Me3Si"),
    ("SiEt3", "Et3Si"),
];

fn exact_left_reversal(s: &str) -> Option<&'static str> {
    EXACT_LEFT_REVERSALS
        .iter()
        .find_map(|&(k, v)| (k == s).then_some(v))
}

const TWO_CHAR_ELEMENTS: &[&str] = &[
    "Cl", "Br", "Si", "Se", "As", "Ge", "Sn", "Pb", "Te", "Pd", "Pt", "Fe", "Na", "Mg", "Ca", "Zn",
    "Li", "Al", "Cu", "Ag", "Au", "Hg", "Rh", "Ru", "Xe", "Kr", "Ar", "Ne", "He",
];

fn derive_attachment_element(base_text: &str) -> &str {
    let (_, core) = split_leading_isotope(base_text);
    for two in TWO_CHAR_ELEMENTS {
        if core.starts_with(two) {
            return two;
        }
    }
    if let Some(first) = core.chars().next() {
        if first.is_ascii_uppercase() {
            return &core[..first.len_utf8()];
        }
    }
    "C"
}

fn trailing_two_char_element(s: &str) -> Option<&'static str> {
    TWO_CHAR_ELEMENTS
        .iter()
        .copied()
        .find(|two| s.ends_with(two))
}

/// Pure-Rust glyph width approximation matching SnapChem 0.33.1 Inter/sans-serif proportions.
#[must_use]
pub fn estimate_label_width(text: &str, char_unit: f64) -> f64 {
    let mut w = 0.0;
    for ch in text.chars() {
        w += if ch.is_ascii_digit() {
            char_unit * 0.62
        } else if ch.is_ascii_uppercase() {
            match ch {
                'M' | 'W' => char_unit * 1.18,
                'I' => char_unit * 0.45,
                'O' | 'Q' | 'G' | 'C' | 'D' => char_unit * 1.05,
                _ => char_unit * 0.96,
            }
        } else if ch.is_ascii_lowercase() {
            match ch {
                'i' | 'l' | 't' | 'f' | 'r' | 'j' => char_unit * 0.48,
                'm' | 'w' => char_unit * 1.10,
                _ => char_unit * 0.78,
            }
        } else {
            char_unit * 0.85
        };
    }
    w
}

fn push_run(runs: &mut Vec<ParsedLabelRun>, buf: &mut String, kind: LabelRunKind) {
    if !buf.is_empty() {
        runs.push(ParsedLabelRun {
            text: std::mem::take(buf),
            kind,
        });
    }
}

fn parse_single_label_line(
    raw_line: &str,
    explicit_charge: i32,
    is_attachment_line: bool,
    is_stacked_h: bool,
) -> ParsedLabelLine {
    let mut body = raw_line;
    let mut inline_charge_ch = None;
    if is_attachment_line {
        let (b, ch) = split_trailing_inline_charge(raw_line);
        body = b;
        inline_charge_ch = ch;
    }

    let (lead_iso_opt, after_iso) = if is_stacked_h {
        (None, body)
    } else {
        split_leading_isotope(body)
    };

    let mut runs = Vec::new();
    let mut has_leading_iso = false;
    if let Some(iso) = &lead_iso_opt {
        runs.push(ParsedLabelRun {
            text: iso.clone(),
            kind: LabelRunKind::Superscript,
        });
        has_leading_iso = true;
    }

    let mut buf = String::new();
    let mut cur_kind = LabelRunKind::Normal;
    for ch in after_iso.chars() {
        let (out_ch, kind) = if let Some(sup_c) = unicode_sup_to_ascii(ch) {
            (sup_c, LabelRunKind::Superscript)
        } else if ch.is_ascii_digit() {
            (ch, LabelRunKind::Subscript)
        } else {
            (ch, LabelRunKind::Normal)
        };
        if kind != cur_kind {
            push_run(&mut runs, &mut buf, cur_kind);
            cur_kind = kind;
        }
        buf.push(out_ch);
    }
    push_run(&mut runs, &mut buf, cur_kind);

    let mut has_charge_sup = false;
    if is_attachment_line {
        if explicit_charge != 0 {
            runs.push(ParsedLabelRun {
                text: format_charge_text(explicit_charge),
                kind: LabelRunKind::Superscript,
            });
            has_charge_sup = true;
        } else if let Some(ch) = inline_charge_ch {
            let sign = if ch == '+' { "+" } else { "−" };
            runs.push(ParsedLabelRun {
                text: sign.to_owned(),
                kind: LabelRunKind::Superscript,
            });
            has_charge_sup = true;
        }
    }

    ParsedLabelLine {
        raw_line: raw_line.to_owned(),
        body_text: after_iso.to_owned(),
        runs,
        is_attachment_line,
        is_stacked_h,
        has_leading_iso,
        has_charge_sup,
    }
}

/// Split an atom label string (including `\n`-stacked H lines, leading or inline superscript
/// isotopes, subscript counts, and formal charges) into lines and typed runs.
#[must_use]
pub fn split_atom_label_lines(element: &str, text: &str, charge: i32) -> Vec<ParsedLabelLine> {
    if text.is_empty() {
        return Vec::new();
    }
    let parts: Vec<&str> = text.split('\n').collect();
    if parts.len() == 1 {
        return vec![parse_single_label_line(parts[0], charge, true, false)];
    }
    // Two-line vertical stack: locate which line holds the attachment element.
    let attach_idx = detect_attachment_line(&parts, element);
    parts
        .iter()
        .enumerate()
        .map(|(idx, part)| {
            parse_single_label_line(part, charge, idx == attach_idx, idx != attach_idx)
        })
        .collect()
}

fn detect_attachment_line(parts: &[&str], element: &str) -> usize {
    for (idx, part) in parts.iter().enumerate() {
        let (no_chg, _) = split_trailing_inline_charge(part);
        let (_, core) = split_leading_isotope(no_chg);
        if core == element {
            return idx;
        }
    }
    // Fallback: non-hydrogen line is attachment line.
    for (idx, part) in parts.iter().enumerate() {
        let is_h_line = part.starts_with('H')
            && (part.len() == 1 || part[1..].bytes().all(|b| b.is_ascii_digit()));
        if !is_h_line {
            return idx;
        }
    }
    0
}

fn compute_line_start_x<F>(
    line: &ParsedLabelLine,
    element: &str,
    anchor_right: bool,
    widths: [f64; 3],
    _is_multiline: bool,
    measure_run: &mut F,
) -> f64
where
    F: FnMut(&str, LabelRunKind) -> f64,
{
    let [base_w, leading_iso_w, _charge_w] = widths;
    if line.is_stacked_h || !line.is_attachment_line {
        return -base_w * 0.5;
    }
    let elem_w = if element.is_empty() {
        0.0
    } else {
        measure_run(element, LabelRunKind::Normal)
    };
    let is_single_elem_body = !element.is_empty() && line.body_text == element;
    if is_single_elem_body {
        return -(leading_iso_w + elem_w * 0.5);
    }

    if anchor_right {
        let anchor_w = if !element.is_empty() && line.body_text.ends_with(element) {
            elem_w
        } else if let Some(two) = trailing_two_char_element(&line.body_text) {
            measure_run(two, LabelRunKind::Normal)
        } else if let Some(last) = line.body_text.chars().next_back() {
            let mut buf = [0u8; 4];
            let kind = if last.is_ascii_digit() {
                LabelRunKind::Subscript
            } else {
                LabelRunKind::Normal
            };
            measure_run(last.encode_utf8(&mut buf), kind)
        } else {
            elem_w
        };
        -base_w + anchor_w * 0.5
    } else {
        let anchor_w = if !element.is_empty() && line.body_text.starts_with(element) {
            elem_w
        } else {
            let derived = derive_attachment_element(&line.body_text);
            if line.body_text.starts_with(derived) {
                measure_run(derived, LabelRunKind::Normal)
            } else if let Some(first) = line.body_text.chars().next() {
                let mut buf = [0u8; 4];
                let kind = if first.is_ascii_digit() {
                    LabelRunKind::Subscript
                } else {
                    LabelRunKind::Normal
                };
                measure_run(first.encode_utf8(&mut buf), kind)
            } else {
                elem_w
            }
        };
        -(leading_iso_w + anchor_w * 0.5)
    }
}

fn superscript_run_box(x: f64, y: f64, width: f64, text: &str, font_size: f64) -> [f64; 4] {
    let sup_h = if text == "−" || text == "-" {
        font_size * SUPERSCRIPT_FONT_RATIO * 0.16
    } else {
        font_size * SUPERSCRIPT_FONT_RATIO * 0.34
    };
    let pad = 1.1;
    [x - pad, y - sup_h - pad, x + width + pad, y + sup_h + pad]
}

fn expand_bounds(bounds: &mut [f64; 4], x0: f64, y0: f64, x1: f64, y1: f64) {
    bounds[0] = bounds[0].min(x0);
    bounds[1] = bounds[1].min(y0);
    bounds[2] = bounds[2].max(x1);
    bounds[3] = bounds[3].max(y1);
}

/// Measure runs and compute exact anchored coordinates and clearance box relative to `(0, 0)`.
/// Shared single source of truth across `CanvasViewport`, `RenderCache`, and `export_scene_svg`.
pub fn compute_anchored_layout_with<F>(
    element: &str,
    text: &str,
    charge: i32,
    anchor_right: bool,
    font_size: f64,
    pad: [f64; 2],
    mut measure_run: F,
) -> AnchoredLabelMetrics
where
    F: FnMut(&str, LabelRunKind) -> f64,
{
    let [pad_x, pad_y] = pad;
    let parsed_lines = split_atom_label_lines(element, text, charge);
    if parsed_lines.is_empty() {
        return AnchoredLabelMetrics {
            rel_start_x: 0.0,
            total_w: 0.0,
            clip_rect: [0.0, 0.0, 0.0, 0.0],
            body_clip_rect: [0.0, 0.0, 0.0, 0.0],
            script_rects: Vec::new(),
            lines: Vec::new(),
        };
    }

    let is_multiline = parsed_lines.len() > 1;
    let attach_idx = parsed_lines
        .iter()
        .position(|l| l.is_attachment_line)
        .unwrap_or(0);
    let stack_step = font_size * STACK_LINE_DY_RATIO;
    let half_h = font_size * CAP_HALF_H_RATIO;
    let charge_kern = font_size * CHARGE_KERN_X_RATIO;

    let mut out_lines = Vec::with_capacity(parsed_lines.len());
    let mut full_b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let mut body_b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let mut script_rects = Vec::new();
    let mut primary_start_x = 0.0;
    let mut primary_total_w = 0.0;

    for (idx, pline) in parsed_lines.iter().enumerate() {
        let y_offset = (idx as f64 - attach_idx as f64) * stack_step;
        let run_count = pline.runs.len();
        let charge_idx = pline.has_charge_sup.then(|| run_count.saturating_sub(1));

        let mut base_w = 0.0;
        let mut charge_w = 0.0;
        let mut leading_iso_w = 0.0;
        let mut measured_runs = Vec::with_capacity(run_count);

        for (r_idx, r) in pline.runs.iter().enumerate() {
            let w = measure_run(&r.text, r.kind);
            if Some(r_idx) == charge_idx {
                charge_w += w;
            } else {
                base_w += w;
                if r_idx == 0 && pline.has_leading_iso {
                    leading_iso_w = w;
                }
            }
            measured_runs.push((r.text.clone(), r.kind, w));
        }

        let start_x = compute_line_start_x(
            pline,
            element,
            anchor_right,
            [base_w, leading_iso_w, charge_w],
            is_multiline,
            &mut measure_run,
        );
        let eff_charge_w = if charge_w > 0.0 {
            (charge_w + charge_kern).max(0.0)
        } else {
            0.0
        };
        let line_w = base_w + eff_charge_w;
        if pline.is_attachment_line {
            primary_start_x = start_x;
            primary_total_w = line_w;
        }

        let mut cursor_x = start_x;
        let mut positioned_runs = Vec::with_capacity(measured_runs.len());
        let mut has_sub = false;
        let mut has_sup = false;
        for (r_idx, (seg, kind, w)) in measured_runs.into_iter().enumerate() {
            let is_charge = Some(r_idx) == charge_idx;
            let run_x = if is_charge {
                cursor_x + charge_kern
            } else {
                cursor_x
            };
            let run_dy = match kind {
                LabelRunKind::Subscript => {
                    has_sub = true;
                    font_size * SUBSCRIPT_DY_RATIO
                }
                LabelRunKind::Superscript => {
                    has_sup = true;
                    font_size * SUPERSCRIPT_DY_RATIO
                }
                LabelRunKind::Normal => 0.0,
            };
            let run_y = y_offset + run_dy;
            if kind == LabelRunKind::Superscript {
                script_rects.push(superscript_run_box(run_x, run_y, w, &seg, font_size));
            } else {
                let bot = if kind == LabelRunKind::Subscript {
                    half_h + font_size * SCRIPT_VERTICAL_EXTENT_RATIO
                } else {
                    half_h
                };
                expand_bounds(
                    &mut body_b,
                    run_x,
                    y_offset - half_h,
                    run_x + w,
                    y_offset + bot,
                );
            }
            positioned_runs.push(PositionedLabelRun {
                text: seg,
                kind,
                x: run_x,
                y: run_y,
                width: w,
            });
            cursor_x = run_x + w;
        }

        let top_ext = half_h
            + if has_sup {
                font_size * SCRIPT_VERTICAL_EXTENT_RATIO
            } else {
                0.0
            };
        let bot_ext = half_h
            + if has_sub {
                font_size * SCRIPT_VERTICAL_EXTENT_RATIO
            } else {
                0.0
            };
        expand_bounds(
            &mut full_b,
            start_x,
            y_offset - top_ext,
            start_x + line_w,
            y_offset + bot_ext,
        );

        out_lines.push(PositionedLabelLine {
            start_x,
            y_offset,
            width: line_w,
            is_attachment_line: pline.is_attachment_line,
            is_stacked_h: pline.is_stacked_h,
            leading_iso_w,
            charge_w: eff_charge_w,
            runs: positioned_runs,
        });
    }

    let clip_rect = [
        full_b[0] - pad_x,
        full_b[1] - pad_y,
        full_b[2] + pad_x,
        full_b[3] + pad_y,
    ];
    let body_clip_rect = if body_b[0].is_finite() {
        [
            body_b[0] - pad_x,
            body_b[1] - pad_y,
            body_b[2] + pad_x,
            body_b[3] + pad_y,
        ]
    } else {
        clip_rect
    };

    AnchoredLabelMetrics {
        rel_start_x: primary_start_x,
        total_w: primary_total_w,
        clip_rect,
        body_clip_rect,
        script_rects,
        lines: out_lines,
    }
}

/// Pure-Rust anchored layout estimate using unified glyph proportions.
#[must_use]
pub fn estimate_anchored_label_layout(
    element: &str,
    text: &str,
    charge: i32,
    anchor_right: bool,
    font_size: f64,
) -> AnchoredLabelMetrics {
    let size = if font_size.is_finite() && font_size > 0.0 {
        font_size
    } else {
        DEFAULT_FONT_HEIGHT
    };
    let char_unit = size * 0.68;
    compute_anchored_layout_with(
        element,
        text,
        charge,
        anchor_right,
        size,
        [LABEL_PAD_X, LABEL_PAD_Y],
        |seg, kind| {
            let unit = match kind {
                LabelRunKind::Normal => char_unit,
                LabelRunKind::Subscript => char_unit * SUBSCRIPT_FONT_RATIO,
                LabelRunKind::Superscript => char_unit * SUPERSCRIPT_FONT_RATIO,
            };
            estimate_label_width(seg, unit)
        },
    )
}

/// Pure-Rust fallback anchored clearance box `[min_x, min_y, max_x, max_y]` relative to `(0, 0)`.
#[must_use]
pub fn estimate_anchored_label_box(
    element: &str,
    text: &str,
    charge: i32,
    anchor_right: bool,
    font_size: f64,
) -> [f64; 4] {
    estimate_anchored_label_layout(element, text, charge, anchor_right, font_size).clip_rect
}

/// Choose the tightest clearance rectangle for one bond endpoint leaving `(0, 0)` along `(ux, uy)`:
/// uses `body_rect` when no bond stroke intersects any superscript box, and expands only to cover
/// superscript boxes that a stroke actually enters.
#[must_use]
pub fn bond_endpoint_clip_rect(
    body_rect: [f64; 4],
    script_rects: &[[f64; 4]],
    ux: f64,
    uy: f64,
    len: f64,
    offsets: &[f64],
) -> [f64; 4] {
    if script_rects.is_empty() || !rect_covers_origin(body_rect) {
        return body_rect;
    }
    let nx = -uy;
    let ny = ux;
    let center_c = rect_ray_clearance(ux, uy, body_rect);
    let mut out = body_rect;
    for &off in offsets {
        let ox = nx * off;
        let oy = ny * off;
        let t_body = offset_ray_exit(ox, oy, ux, uy, len, body_rect, center_c);
        if t_body >= len - 0.5 {
            continue;
        }
        let x1 = ox + ux * t_body;
        let y1 = oy + uy * t_body;
        let x2 = ox + ux * len;
        let y2 = oy + uy * len;
        for &sr in script_rects {
            if segment_aabb_overlap(x1, y1, x2, y2, sr) > 0.0 {
                expand_bounds(&mut out, sr[0], sr[1], sr[2], sr[3]);
            }
        }
    }
    out
}

/// Clearance distance along unit ray `(ux, uy)` from `(0, 0)` to exit `rect` (or `0.0` if `(0, 0)` is outside).
#[must_use]
pub fn rect_ray_clearance(ux: f64, uy: f64, rect: [f64; 4]) -> f64 {
    let [min_x, min_y, max_x, max_y] = rect;
    if !(max_x > min_x && max_y > min_y) {
        return 0.0;
    }
    if !(min_x <= 0.0 && 0.0 <= max_x && min_y <= 0.0 && 0.0 <= max_y) {
        return 0.0;
    }
    let tx = if ux > 1e-9 {
        max_x / ux
    } else if ux < -1e-9 {
        min_x / ux
    } else {
        f64::INFINITY
    };
    let ty = if uy > 1e-9 {
        max_y / uy
    } else if uy < -1e-9 {
        min_y / uy
    } else {
        f64::INFINITY
    };
    tx.min(ty).max(0.0)
}

fn rect_covers_origin(rect: [f64; 4]) -> bool {
    let [min_x, min_y, max_x, max_y] = rect;
    max_x > min_x && max_y > min_y && min_x <= 0.0 && 0.0 <= max_x && min_y <= 0.0 && 0.0 <= max_y
}

/// Compute exit distance `t_exit` along ray `(ox + t * ux, oy + t * uy)` (`0 <= t <= len`)
/// from an origin clearance rectangle `rect`, falling back to `center_c` if the ray misses `rect`.
fn offset_ray_exit(
    ox: f64,
    oy: f64,
    ux: f64,
    uy: f64,
    len: f64,
    rect: [f64; 4],
    center_c: f64,
) -> f64 {
    if !rect_covers_origin(rect) {
        return 0.0;
    }
    if ox.abs() < 1e-9 && oy.abs() < 1e-9 {
        return center_c;
    }
    let [min_x, min_y, max_x, max_y] = rect;
    let mut t0 = 0.0_f64;
    let mut t1 = len;
    for &(p, q) in &[
        (-ux, ox - min_x),
        (ux, max_x - ox),
        (-uy, oy - min_y),
        (uy, max_y - oy),
    ] {
        if p.abs() < 1e-12 {
            if q < 0.0 {
                return center_c;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return center_c;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return center_c;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    if t1 > t0 {
        t1.max(0.0)
    } else {
        center_c
    }
}

/// Clip a parallel bond stroke (offset by `off` along normal `(-uy, ux)`) against endpoint clearance boxes.
#[must_use]
pub fn clip_offset_stroke_by_rects(
    spec: &BondGeometrySpec,
    off: f64,
    trim_start_frac: f64,
    trim_end_frac: f64,
) -> Option<ClippedStroke> {
    let dx = spec.x2 - spec.x1;
    let dy = spec.y2 - spec.y1;
    let len = dx.hypot(dy);
    if !len.is_finite() || len < 1e-4 {
        return None;
    }
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;
    let ox = nx * off;
    let oy = ny * off;

    let center_c1 = rect_ray_clearance(ux, uy, spec.r1);
    let center_c2 = rect_ray_clearance(-ux, -uy, spec.r2);
    let c1 = offset_ray_exit(ox, oy, ux, uy, len, spec.r1, center_c1);
    let c2 = offset_ray_exit(ox, oy, -ux, -uy, len, spec.r2, center_c2);

    let t1 = (len * trim_start_frac).max(c1);
    let t2 = (len * (1.0 - trim_end_frac)).min(len - c2);
    if t2 - t1 < 0.5 {
        return None;
    }
    Some(ClippedStroke {
        x1: spec.x1 + ox + ux * t1,
        y1: spec.y1 + oy + uy * t1,
        x2: spec.x1 + ox + ux * t2,
        y2: spec.y1 + oy + uy * t2,
    })
}

/// Compute exact clipped world-space stroke segments for `Single`, `Double`, `Triple`, and `Crossed` bonds.
#[must_use]
pub fn compute_styled_bond_strokes(spec: &BondGeometrySpec) -> Vec<ClippedStroke> {
    let dx = spec.x2 - spec.x1;
    let dy = spec.y2 - spec.y1;
    let len = dx.hypot(dy);
    if !len.is_finite() || len < 1e-4 {
        return Vec::new();
    }
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;
    let trim_start = if spec.ends & 1 != 0 {
        0.0
    } else {
        spec.shortening * 0.5
    };
    let trim_end = if spec.ends & 2 != 0 {
        0.0
    } else {
        spec.shortening * 0.5
    };

    match spec.shape {
        1 => match spec.orient {
            0 | 1 => {
                let side = if spec.orient == 0 { -1.0 } else { 1.0 };
                let mut out = Vec::with_capacity(2);
                if let Some(main) = clip_offset_stroke_by_rects(spec, 0.0, 0.0, 0.0) {
                    out.push(main);
                }
                if let Some(pi) =
                    clip_offset_stroke_by_rects(spec, side * spec.spacing, trim_start, trim_end)
                {
                    out.push(pi);
                }
                out
            }
            _ => {
                let half = spec.spacing * 0.5;
                let sym_trim = if spec.ends != 0 {
                    0.0
                } else {
                    spec.shortening * 0.5
                };
                let mut out = Vec::with_capacity(2);
                let s_neg = clip_offset_stroke_by_rects(spec, -half, sym_trim, sym_trim);
                let s_pos = clip_offset_stroke_by_rects(spec, half, sym_trim, sym_trim);
                if let (Some(a), Some(b)) = (s_neg, s_pos) {
                    let proj = |x: f64, y: f64| (x - spec.x1) * ux + (y - spec.y1) * uy;
                    let t1 = proj(a.x1, a.y1).max(proj(b.x1, b.y1));
                    let t2 = proj(a.x2, a.y2).min(proj(b.x2, b.y2));
                    if t2 - t1 >= 3.5 {
                        for off in [-half, half] {
                            let ox = nx * off;
                            let oy = ny * off;
                            out.push(ClippedStroke {
                                x1: spec.x1 + ox + ux * t1,
                                y1: spec.y1 + oy + uy * t1,
                                x2: spec.x1 + ox + ux * t2,
                                y2: spec.y1 + oy + uy * t2,
                            });
                        }
                        return out;
                    }
                    out.push(a);
                    out.push(b);
                } else {
                    if let Some(a) = s_neg {
                        out.push(a);
                    }
                    if let Some(b) = s_pos {
                        out.push(b);
                    }
                }
                out
            }
        },
        2 => {
            let mut out = Vec::with_capacity(3);
            if let Some(main) = clip_offset_stroke_by_rects(spec, 0.0, 0.0, 0.0) {
                out.push(main);
            }
            let triple_off = spec.spacing * TRIPLE_BOND_SPACING_RATIO;
            let t_start = trim_start * TRIPLE_BOND_TRIM_SCALE;
            let t_end = trim_end * TRIPLE_BOND_TRIM_SCALE;
            for off in [-triple_off, triple_off] {
                if let Some(s) = clip_offset_stroke_by_rects(spec, off, t_start, t_end) {
                    out.push(s);
                }
            }
            out
        }
        6 => {
            let half = spec.spacing * 0.5;
            let c1 = rect_ray_clearance(ux, uy, spec.r1);
            let c2 = rect_ray_clearance(-ux, -uy, spec.r2);
            if c1 + c2 >= len - 0.5 {
                return Vec::new();
            }
            let cx1 = spec.x1 + ux * c1;
            let cy1 = spec.y1 + uy * c1;
            let cx2 = spec.x2 - ux * c2;
            let cy2 = spec.y2 - uy * c2;
            vec![
                ClippedStroke {
                    x1: cx1 + nx * half,
                    y1: cy1 + ny * half,
                    x2: cx2 - nx * half,
                    y2: cy2 - ny * half,
                },
                ClippedStroke {
                    x1: cx1 - nx * half,
                    y1: cy1 - ny * half,
                    x2: cx2 + nx * half,
                    y2: cy2 + ny * half,
                },
            ]
        }
        _ => clip_offset_stroke_by_rects(spec, 0.0, 0.0, 0.0)
            .into_iter()
            .collect(),
    }
}

/// Partition of an existing bond's clipped world-space strokes during a bond-cycle hover preview.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BondCycleStrokePartition {
    /// Existing strokes that persist at the same position in the upcoming bond style.
    pub surviving: Vec<ClippedStroke>,
    /// Existing strokes that will disappear or move in the upcoming bond style (rendered muted).
    pub disappearing: Vec<ClippedStroke>,
}

const fn is_line_stroke_bond_shape(shape: u32) -> bool {
    matches!(shape, 0 | 1 | 2 | 6)
}

fn strokes_coincide(a: ClippedStroke, b: ClippedStroke) -> bool {
    const EPS: f64 = 0.75;
    let same_dir =
        (a.x1 - b.x1).hypot(a.y1 - b.y1) <= EPS && (a.x2 - b.x2).hypot(a.y2 - b.y2) <= EPS;
    let rev_dir =
        (a.x1 - b.x2).hypot(a.y1 - b.y2) <= EPS && (a.x2 - b.x1).hypot(a.y2 - b.y1) <= EPS;
    same_dir || rev_dir
}

/// Partition the current bond's strokes into `surviving` vs `disappearing` relative to the
/// upcoming `next_shape` and `next_orient` in a bond-order/stereo cycle preview.
///
/// Only line-stroke shapes (`Single=0`, `Double=1`, `Triple=2`, `Crossed=6`) produce world
/// strokes here; non-line stereo shapes (`Wedge=3`, `Hashed=4`, `Wavy=5`) return empty vectors
/// and are muted as a whole when transitioning to a different shape.
#[must_use]
pub fn partition_bond_cycle_strokes(
    current: &BondGeometrySpec,
    next_shape: u32,
    next_orient: u32,
) -> BondCycleStrokePartition {
    if !is_line_stroke_bond_shape(current.shape) {
        return BondCycleStrokePartition::default();
    }
    let cur_strokes = compute_styled_bond_strokes(current);
    if !is_line_stroke_bond_shape(next_shape) {
        return BondCycleStrokePartition {
            surviving: Vec::new(),
            disappearing: cur_strokes,
        };
    }
    let next_spec = BondGeometrySpec {
        shape: next_shape,
        orient: next_orient,
        ..*current
    };
    let next_strokes = compute_styled_bond_strokes(&next_spec);
    let mut surviving = Vec::with_capacity(cur_strokes.len());
    let mut disappearing = Vec::with_capacity(cur_strokes.len());
    for stroke in cur_strokes {
        if next_strokes.iter().any(|&ns| strokes_coincide(stroke, ns)) {
            surviving.push(stroke);
        } else {
            disappearing.push(stroke);
        }
    }
    BondCycleStrokePartition {
        surviving,
        disappearing,
    }
}

/// Compute clipped endpoints `(cx1, cy1, cx2, cy2)` for wedge/hashed/wavy bonds taking
/// the wide-end half-width into account so diagonal corners never poke inside label glyphs.
#[must_use]
pub fn compute_wedge_or_hash_endpoints(
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    wedge: f64,
    r1: [f64; 4],
    r2: [f64; 4],
) -> Option<(f64, f64, f64, f64)> {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = dx.hypot(dy);
    if !len.is_finite() || len < 1e-4 {
        return None;
    }
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;
    let c1 = rect_ray_clearance(ux, uy, r1);
    let center_c2 = rect_ray_clearance(-ux, -uy, r2);
    let hw = wedge * 0.5;
    let c2_pos = offset_ray_exit(nx * hw, ny * hw, -ux, -uy, len, r2, center_c2);
    let c2_neg = offset_ray_exit(-nx * hw, -ny * hw, -ux, -uy, len, r2, center_c2);
    let c2 = center_c2.max(c2_pos).max(c2_neg);
    if c1 + c2 >= len - 0.5 {
        return None;
    }
    Some((x1 + ux * c1, y1 + uy * c1, x2 - ux * c2, y2 - uy * c2))
}

/// Exact Liang-Barsky segment-vs-AABB overlap length (`0.0` when disjoint).
pub(crate) fn segment_aabb_overlap(x1: f64, y1: f64, x2: f64, y2: f64, aabb: [f64; 4]) -> f64 {
    let [min_x, min_y, max_x, max_y] = aabb;
    if !(max_x > min_x && max_y > min_y) {
        return 0.0;
    }
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = dx.hypot(dy);
    if !len.is_finite() || len < 1e-9 {
        return if x1 >= min_x && x1 <= max_x && y1 >= min_y && y1 <= max_y {
            1.0
        } else {
            0.0
        };
    }
    let mut t0 = 0.0_f64;
    let mut t1 = 1.0_f64;
    for &(p, q) in &[
        (-dx, x1 - min_x),
        (dx, max_x - x1),
        (-dy, y1 - min_y),
        (dy, max_y - y1),
    ] {
        if p.abs() < 1e-12 {
            if q < 0.0 {
                return 0.0;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return 0.0;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return 0.0;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    if t1 > t0 {
        (t1 - t0) * len
    } else {
        0.0
    }
}

fn aabb_overlap_area(a: [f64; 4], b: [f64; 4]) -> f64 {
    let ix = a[2].min(b[2]) - a[0].max(b[0]);
    let iy = a[3].min(b[3]) - a[1].max(b[1]);
    if ix > 0.0 && iy > 0.0 {
        ix * iy
    } else {
        0.0
    }
}

fn is_incident_bond(x1: f64, y1: f64, x2: f64, y2: f64, atom_x: f64, atom_y: f64) -> bool {
    (x1 - atom_x).hypot(y1 - atom_y) < INCIDENT_ENDPOINT_TOL
        || (x2 - atom_x).hypot(y2 - atom_y) < INCIDENT_ENDPOINT_TOL
}

/// Extract `(primary_line, h_line)` when `base_text` is a vertically stackable `<iso?><El>H<digits?><charge?>` label.
fn extract_vertical_stack_parts(base_text: &str, elem: &str) -> Option<(String, String)> {
    if elem.is_empty() || elem == "H" {
        return None;
    }
    let (without_chg, inline_chg) = split_trailing_inline_charge(base_text);
    let (iso_opt, core) = split_leading_isotope(without_chg);
    let rest = core.strip_prefix(elem)?;
    let is_h_group = rest == "H"
        || (rest.starts_with('H')
            && rest.len() > 1
            && rest[1..].bytes().all(|b| b.is_ascii_digit()));
    if !is_h_group {
        return None;
    }
    let mut primary = String::new();
    if let Some(iso) = iso_opt {
        primary.push_str(&iso);
    }
    primary.push_str(elem);
    if let Some(ch) = inline_chg {
        primary.push(ch);
    }
    Some((primary, rest.to_owned()))
}

fn build_placement_candidates(
    base_text: &str,
    elem: &str,
    charge: i32,
    font_h: f64,
    centered_dx: f64,
) -> Vec<PlacementCandidateSpec<'static>> {
    let (core_no_chg, _) = split_trailing_inline_charge(base_text);
    let (iso_opt, core_body) = split_leading_isotope(core_no_chg);
    let is_single_element = core_body == elem && charge == 0 && core_no_chg == base_text;
    let can_anchor_right = !is_single_element && !(core_body == elem && iso_opt.is_some());
    let prefers_right_anchor = can_anchor_right
        && !elem.is_empty()
        && !core_body.starts_with(elem)
        && core_body.ends_with(elem);
    let stack_pair = extract_vertical_stack_parts(base_text, elem);

    let mut specs = Vec::with_capacity(14);
    specs.push(PlacementCandidateSpec {
        text_kind: CandidateTextKind::Right,
        anchor_right: false,
        dx: 0.0,
        dy: 0.0,
        base_bias: if prefers_right_anchor { 5.0 } else { 0.0 },
        is_displaced: false,
        stack_dir: 0,
        _marker: std::marker::PhantomData,
    });
    if can_anchor_right {
        specs.push(PlacementCandidateSpec {
            text_kind: CandidateTextKind::Left,
            anchor_right: true,
            dx: 0.0,
            dy: 0.0,
            base_bias: if prefers_right_anchor { 0.0 } else { 5.0 },
            is_displaced: false,
            stack_dir: 0,
            _marker: std::marker::PhantomData,
        });
    }
    if stack_pair.is_some() {
        specs.push(PlacementCandidateSpec {
            text_kind: CandidateTextKind::StackUp,
            anchor_right: false,
            dx: 0.0,
            dy: 0.0,
            base_bias: 85.0,
            is_displaced: false,
            stack_dir: -1,
            _marker: std::marker::PhantomData,
        });
        specs.push(PlacementCandidateSpec {
            text_kind: CandidateTextKind::StackDown,
            anchor_right: false,
            dx: 0.0,
            dy: 0.0,
            base_bias: 90.0,
            is_displaced: false,
            stack_dir: 1,
            _marker: std::marker::PhantomData,
        });
    }

    let vert_step_1 = font_h * 0.5 + LABEL_PAD_Y + VERTICAL_CLEARANCE_GAP;
    let vert_step_2 = font_h + LABEL_PAD_Y * 2.0 + 2.0;
    for (tier_bias, step) in [(450.0, vert_step_1), (530.0, vert_step_2)] {
        specs.push(PlacementCandidateSpec {
            text_kind: CandidateTextKind::Right,
            anchor_right: false,
            dx: centered_dx,
            dy: -step,
            base_bias: tier_bias,
            is_displaced: true,
            stack_dir: 0,
            _marker: std::marker::PhantomData,
        });
        specs.push(PlacementCandidateSpec {
            text_kind: CandidateTextKind::Right,
            anchor_right: false,
            dx: centered_dx,
            dy: step,
            base_bias: tier_bias + 5.0,
            is_displaced: true,
            stack_dir: 0,
            _marker: std::marker::PhantomData,
        });
        if can_anchor_right {
            for &(text_kind, anchor_right, dy, off) in &[
                (CandidateTextKind::Right, false, -step, 20.0),
                (CandidateTextKind::Left, true, -step, 25.0),
                (CandidateTextKind::Right, false, step, 30.0),
                (CandidateTextKind::Left, true, step, 35.0),
            ] {
                specs.push(PlacementCandidateSpec {
                    text_kind,
                    anchor_right,
                    dx: 0.0,
                    dy,
                    base_bias: tier_bias + off,
                    is_displaced: true,
                    stack_dir: 0,
                    _marker: std::marker::PhantomData,
                });
            }
        }
    }
    specs
}

fn resolve_candidate_text(
    kind: CandidateTextKind,
    right_text: &str,
    left_text: &str,
    stack_pair: Option<&(String, String)>,
) -> String {
    match kind {
        CandidateTextKind::Right => right_text.to_owned(),
        CandidateTextKind::Left => left_text.to_owned(),
        CandidateTextKind::StackUp => stack_pair.map_or_else(
            || right_text.to_owned(),
            |(primary, h_part)| format!("{h_part}\n{primary}"),
        ),
        CandidateTextKind::StackDown => stack_pair.map_or_else(
            || right_text.to_owned(),
            |(primary, h_part)| format!("{primary}\n{h_part}"),
        ),
    }
}

fn score_bond_obstacles(atom_id: u64, aabb: [f64; 4], obstacles: &[BondObstacle]) -> f64 {
    let mut penalty = 0.0;
    for obs in obstacles {
        if obs.a_id == atom_id || obs.b_id == atom_id {
            continue;
        }
        if !(obs.x1.is_finite() && obs.y1.is_finite() && obs.x2.is_finite() && obs.y2.is_finite()) {
            continue;
        }
        let m = obs.half_width;
        let inflated = [aabb[0] - m, aabb[1] - m, aabb[2] + m, aabb[3] + m];
        let overlap = segment_aabb_overlap(obs.x1, obs.y1, obs.x2, obs.y2, inflated);
        if overlap > 0.0 {
            penalty += 1000.0 + 50.0 * overlap;
        }
    }
    penalty
}

fn score_box_obstacles(aabb: [f64; 4], boxes: &[f64]) -> f64 {
    let mut penalty = 0.0;
    for &[px0, py0, px1, py1] in boxes.as_chunks::<4>().0 {
        if !(px0.is_finite() && py0.is_finite() && px1.is_finite() && py1.is_finite()) {
            continue;
        }
        let area = aabb_overlap_area(aabb, [px0, py0, px1, py1]);
        if area > 0.0 {
            penalty += 900.0 + 10.0 * area;
        }
    }
    penalty
}

fn candidate_extension_dir(
    atom_x: f64,
    atom_y: f64,
    aabb: [f64; 4],
    spec: &PlacementCandidateSpec<'_>,
    is_single_element: bool,
) -> (f64, f64) {
    if spec.stack_dir != 0 {
        return (0.0, f64::from(spec.stack_dir));
    }
    if !spec.is_displaced {
        if is_single_element {
            return (0.0, 0.0);
        }
        return if spec.anchor_right {
            (-1.0, 0.0)
        } else {
            (1.0, 0.0)
        };
    }
    let cx = (aabb[0] + aabb[2]) * 0.5 - atom_x;
    let cy = (aabb[1] + aabb[3]) * 0.5 - atom_y;
    let clen = cx.hypot(cy);
    if clen > 1e-6 {
        (cx / clen, cy / clen)
    } else {
        (0.0, 0.0)
    }
}

fn score_incident_neighbors(
    atom_x: f64,
    atom_y: f64,
    aabb: [f64; 4],
    spec: &PlacementCandidateSpec<'_>,
    is_single_element: bool,
    neighbors: &[f64],
) -> f64 {
    let (ex, ey) = candidate_extension_dir(atom_x, atom_y, aabb, spec, is_single_element);
    let mut penalty = 0.0;
    for &[nx, ny] in neighbors.as_chunks::<2>().0 {
        if !(nx.is_finite() && ny.is_finite()) {
            continue;
        }
        let dx_n = nx - atom_x;
        let dy_n = ny - atom_y;
        let len_n = dx_n.hypot(dy_n);
        if !len_n.is_finite() || len_n < 1e-6 {
            continue;
        }
        let ux = dx_n / len_n;
        let uy = dy_n / len_n;
        let align = ux * ex + uy * ey;
        if align > 0.0 {
            penalty += 120.0 * align;
        }
        let inc_overlap = segment_aabb_overlap(atom_x, atom_y, nx, ny, aabb);
        if spec.is_displaced {
            if inc_overlap > 0.0 {
                penalty += 800.0 + 40.0 * inc_overlap;
            }
        } else if !is_single_element || spec.stack_dir != 0 {
            let clip_fraction = inc_overlap / len_n;
            if clip_fraction > 0.85 && align > 0.88 {
                penalty += 550.0;
            } else if clip_fraction > 0.65 && align > 0.70 {
                penalty += 80.0 * clip_fraction;
            }
        }
    }
    penalty
}

/// Evaluate placement candidates using a caller-provided exact clearance box measurer
/// (`Canvas2D` in browser, [`estimate_anchored_label_box`] natively).
/// Returns `(placement, world_aabb, best_score)`.
pub fn solve_atom_label_placement_measured(
    query: &PlacementQuery<'_>,
    measure_box: &mut impl FnMut(&str, &str, i32, bool) -> [f64; 4],
) -> (AtomLabelPlacement, [f64; 4], f64) {
    let trimmed = query.base_text.trim();
    if trimmed.is_empty() || !query.atom_x.is_finite() || !query.atom_y.is_finite() {
        return (
            AtomLabelPlacement {
                text: String::new(),
                anchor_right: false,
                dx: 0.0,
                dy: 0.0,
            },
            [0.0; 4],
            0.0,
        );
    }
    let font_h = if query.font_height.is_finite() && query.font_height > 0.0 {
        query.font_height
    } else {
        DEFAULT_FONT_HEIGHT
    };
    let elem = if query.element.trim().is_empty() {
        derive_attachment_element(trimmed)
    } else {
        query.element.trim()
    };
    let is_single_element = trimmed == elem && query.charge == 0;
    let right_text = trimmed.to_owned();
    let left_text = reverse_atom_label_for_left(trimmed);
    let stack_pair = extract_vertical_stack_parts(trimmed, elem);

    let right_rect = measure_box(elem, &right_text, query.charge, false);
    let centered_dx = -((right_rect[0] + right_rect[2]) * 0.5);
    let specs = build_placement_candidates(trimmed, elem, query.charge, font_h, centered_dx);

    let mut best: Option<EvaluatedCandidate> = None;
    for spec in &specs {
        let text =
            resolve_candidate_text(spec.text_kind, &right_text, &left_text, stack_pair.as_ref());
        let raw_rect = measure_box(elem, &text, query.charge, spec.anchor_right);
        let aabb = [
            query.atom_x + spec.dx + raw_rect[0],
            query.atom_y + spec.dy + raw_rect[1],
            query.atom_x + spec.dx + raw_rect[2],
            query.atom_y + spec.dy + raw_rect[3],
        ];
        let score = spec.base_bias
            + score_bond_obstacles(query.atom_id, aabb, query.bond_obstacles)
            + score_box_obstacles(aabb, query.box_obstacles)
            + score_incident_neighbors(
                query.atom_x,
                query.atom_y,
                aabb,
                spec,
                is_single_element,
                query.neighbors,
            );
        if best.as_ref().is_none_or(|b| score < b.score) {
            best = Some(EvaluatedCandidate {
                text,
                anchor_right: spec.anchor_right,
                dx: spec.dx,
                dy: spec.dy,
                score,
                aabb,
            });
        }
    }

    let chosen = best.expect("at least one candidate");
    (
        AtomLabelPlacement {
            text: chosen.text,
            anchor_right: chosen.anchor_right,
            dx: chosen.dx,
            dy: chosen.dy,
        },
        chosen.aabb,
        chosen.score,
    )
}

/// Choose the lowest-clash placement (`Right`, `Left`, attached `StackUp`/`StackDown`, or
/// vertically displaced `Up`/`Down`) for an atom label given incident neighbor coordinates,
/// all bond segments, and already-placed label AABBs.
#[allow(clippy::too_many_arguments)]
#[wasm_bindgen]
pub fn solve_atom_label_placement(
    atom_x: f64,
    atom_y: f64,
    base_text: &str,
    element: &str,
    charge: i32,
    neighbors: &[f64],
    bonds: &[f64],
    placed_boxes: &[f64],
    _font_width: f64,
    font_height: f64,
) -> AtomLabelPlacement {
    let font_h = if font_height.is_finite() && font_height > 0.0 {
        font_height
    } else {
        DEFAULT_FONT_HEIGHT
    };
    let mut bond_obstacles = Vec::with_capacity(bonds.len() / 4);
    for (idx, &[x1, y1, x2, y2]) in bonds.as_chunks::<4>().0.iter().enumerate() {
        let incident = is_incident_bond(x1, y1, x2, y2, atom_x, atom_y);
        let endpoint_id = if incident { 1 } else { 2 + idx as u64 };
        bond_obstacles.push(BondObstacle {
            a_id: endpoint_id,
            b_id: endpoint_id,
            x1,
            y1,
            x2,
            y2,
            half_width: BOND_HALF_WIDTH_MARGIN,
        });
    }
    let query = PlacementQuery {
        atom_id: 1,
        atom_x,
        atom_y,
        base_text,
        element,
        charge,
        neighbors,
        bond_obstacles: &bond_obstacles,
        box_obstacles: placed_boxes,
        font_width: font_h * 0.68,
        font_height: font_h,
    };
    let (placement, _, _) =
        solve_atom_label_placement_measured(&query, &mut |el, text, chg, ar| {
            estimate_anchored_label_box(el, text, chg, ar, font_h)
        });
    placement
}

/// Input geometry for placing an independent formal charge object (`+`, `−`, `2+`, `2−`).
pub struct ChargePlacementQuery<'a> {
    pub atom_id: u64,
    pub atom_x: f64,
    pub atom_y: f64,
    pub charge: i32,
    /// Placed atom-body clip rect in world coordinates, or `None` for unlabeled carbon vertices.
    pub body_world_rect: Option<[f64; 4]>,
    /// Flat `[nx, ny, ...]` world coordinates of bonded neighbor atoms.
    pub neighbors: &'a [f64],
    /// All scene bond obstacles (both incident and non-incident).
    pub bond_obstacles: &'a [BondObstacle],
    /// Flat `[min_x, min_y, max_x, max_y, ...]` world boxes for other labels, placed charges, and texts.
    pub box_obstacles: &'a [f64],
    pub font_height: f64,
}

/// Resolved world-space placement for an independent formal charge object.
#[derive(Clone, Debug, PartialEq)]
pub struct ChargePlacement {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub bbox: [f64; 4],
    pub circled: bool,
}

fn visible_bond_segment(
    obs: &BondObstacle,
    atom_id: u64,
    atom_x: f64,
    atom_y: f64,
    body_rel_rect: Option<[f64; 4]>,
) -> Option<(f64, f64, f64, f64)> {
    if !(obs.x1.is_finite() && obs.y1.is_finite() && obs.x2.is_finite() && obs.y2.is_finite()) {
        return None;
    }
    let Some(rel) = body_rel_rect else {
        return Some((obs.x1, obs.y1, obs.x2, obs.y2));
    };
    let is_a = obs.a_id == atom_id && (obs.x1 - atom_x).hypot(obs.y1 - atom_y) < 1.0;
    let is_b = obs.b_id == atom_id && (obs.x2 - atom_x).hypot(obs.y2 - atom_y) < 1.0;
    if !is_a && !is_b {
        return Some((obs.x1, obs.y1, obs.x2, obs.y2));
    }
    let (sx, sy, ex, ey) = if is_a {
        (obs.x1, obs.y1, obs.x2, obs.y2)
    } else {
        (obs.x2, obs.y2, obs.x1, obs.y1)
    };
    let dx = ex - sx;
    let dy = ey - sy;
    let len = dx.hypot(dy);
    if !len.is_finite() || len < 1e-4 {
        return None;
    }
    let ux = dx / len;
    let uy = dy / len;
    let c = rect_ray_clearance(ux, uy, rel).min(len);
    if c >= len - 0.5 {
        return None;
    }
    Some((sx + ux * c, sy + uy * c, ex, ey))
}

fn point_to_aabb_distance(px: f64, py: f64, b: [f64; 4]) -> f64 {
    let dx = (b[0] - px).max(0.0).max(px - b[2]);
    let dy = (b[1] - py).max(0.0).max(py - b[3]);
    dx.hypot(dy)
}

fn point_to_segment_distance(px: f64, py: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let l2 = dx * dx + dy * dy;
    if l2 <= 1e-12 {
        return (px - x1).hypot(py - y1);
    }
    let t = (((px - x1) * dx + (py - y1) * dy) / l2).clamp(0.0, 1.0);
    (px - (x1 + dx * t)).hypot(py - (y1 + dy * t))
}

fn segment_aabb_distance(x1: f64, y1: f64, x2: f64, y2: f64, b: [f64; 4]) -> f64 {
    if segment_aabb_overlap(x1, y1, x2, y2, b) > 0.0
        || (x1 >= b[0] && x1 <= b[2] && y1 >= b[1] && y1 <= b[3])
    {
        return 0.0;
    }
    let mut best = point_to_aabb_distance(x1, y1, b).min(point_to_aabb_distance(x2, y2, b));
    for (cx, cy) in [(b[0], b[1]), (b[2], b[1]), (b[0], b[3]), (b[2], b[3])] {
        best = best.min(point_to_segment_distance(cx, cy, x1, y1, x2, y2));
    }
    best
}

#[allow(clippy::too_many_arguments)]
fn score_charge_candidate(
    atom_id: u64,
    atom_x: f64,
    atom_y: f64,
    body_rel_rect: Option<[f64; 4]>,
    bbox: [f64; 4],
    dir: (f64, f64),
    base_bias: f64,
    unit_neighbors: &[(f64, f64)],
    mean_bond: Option<(f64, f64)>,
    bond_obstacles: &[BondObstacle],
    box_obstacles: &[f64],
) -> f64 {
    let mut score = base_bias;

    // 1. Avoid ALL visible bond segments (both incident exterior strokes and non-incident bonds).
    for obs in bond_obstacles {
        let Some((x1, y1, x2, y2)) =
            visible_bond_segment(obs, atom_id, atom_x, atom_y, body_rel_rect)
        else {
            continue;
        };
        let dist = segment_aabb_distance(x1, y1, x2, y2, bbox);
        let clear = dist - obs.half_width;
        if clear < 0.5 {
            score += 1000.0 + (0.5 - clear) * 180.0;
        } else if clear < 3.0 {
            score += (3.0 - clear).powi(2) * 20.0;
        }
    }

    // 2. Avoid other atom labels, previously placed charges, and text annotations.
    let hard_pad = [bbox[0] - 1.5, bbox[1] - 1.5, bbox[2] + 1.5, bbox[3] + 1.5];
    let soft_pad = [bbox[0] - 3.5, bbox[1] - 3.5, bbox[2] + 3.5, bbox[3] + 3.5];
    for &[px0, py0, px1, py1] in box_obstacles.as_chunks::<4>().0 {
        if !(px0.is_finite() && py0.is_finite() && px1.is_finite() && py1.is_finite()) {
            continue;
        }
        let obs_box = [px0, py0, px1, py1];
        let hard_area = aabb_overlap_area(hard_pad, obs_box);
        if hard_area > 0.0 {
            score += 900.0 + 20.0 * hard_area;
        } else {
            let soft_area = aabb_overlap_area(soft_pad, obs_box);
            if soft_area > 0.0 {
                score += 10.0 + 2.0 * soft_area;
            }
        }
    }

    // 3. Angular clearance away from incident bonds + strong outside-the-molecule preference.
    for &(ux, uy) in unit_neighbors {
        let dot = dir.0 * ux + dir.1 * uy;
        if dot > 0.0 {
            score += dot * dot * 18.0;
        }
    }
    if let Some((mx, my)) = mean_bond {
        let inward = dir.0 * mx + dir.1 * my;
        if inward > 0.15 {
            score += 30.0 * inward;
        }
    }

    score
}

/// Solve an independent, spatially-aware position for an atom's formal charge (`+`, `−`, `2+`, `2−`).
/// Charges never modify the host atom label's clearance box or bond clipping; instead they sit
/// cleanly outside the atom glyph (preferring outside-right when unobstructed, and sliding to the
/// widest open outside sector whenever a bond or neighboring label occupies the corner).
#[must_use]
pub fn solve_charge_placement(query: &ChargePlacementQuery<'_>) -> Option<ChargePlacement> {
    if query.charge == 0 || !query.atom_x.is_finite() || !query.atom_y.is_finite() {
        return None;
    }
    let font_h = if query.font_height.is_finite() && query.font_height > 0.0 {
        query.font_height
    } else {
        DEFAULT_FONT_HEIGHT
    };
    let text = format_charge_text(query.charge);

    let mut unit_neighbors = Vec::new();
    let mut sum_x = 0.0;
    let mut sum_y = 0.0;
    for &[nx, ny] in query.neighbors.as_chunks::<2>().0 {
        if !(nx.is_finite() && ny.is_finite()) {
            continue;
        }
        let dx = nx - query.atom_x;
        let dy = ny - query.atom_y;
        let len = dx.hypot(dy);
        if len > 1e-4 && len.is_finite() {
            let ux = dx / len;
            let uy = dy / len;
            unit_neighbors.push((ux, uy));
            sum_x += ux;
            sum_y += uy;
        }
    }
    let mean_len = sum_x.hypot(sum_y);
    let mean_bond = (mean_len > 0.25).then_some((sum_x / mean_len, sum_y / mean_len));
    let body_rel_rect = query.body_world_rect.map(|r| {
        [
            r[0] - query.atom_x,
            r[1] - query.atom_y,
            r[2] - query.atom_x,
            r[3] - query.atom_y,
        ]
    });

    struct ChargeCandidate {
        cx: f64,
        cy: f64,
        bbox: [f64; 4],
        dir: (f64, f64),
        bias: f64,
    }

    let diag = std::f64::consts::FRAC_1_SQRT_2;
    let (circled, candidates): (bool, Vec<ChargeCandidate>) =
        if let Some([lx0, ly0, lx1, ly1]) = query.body_world_rect {
            let ix0 = (lx0 + LABEL_PAD_X).min(query.atom_x);
            let iy0 = (ly0 + LABEL_PAD_Y).min(query.atom_y);
            let ix1 = (lx1 - LABEL_PAD_X).max(query.atom_x);
            let iy1 = (ly1 - LABEL_PAD_Y).max(query.atom_y);
            let sup_size = (font_h * SUPERSCRIPT_FONT_RATIO).max(7.5);
            let cw = estimate_label_width(&text, sup_size * 0.58).max(sup_size * 0.56);
            let ch_half = sup_size * 0.36;
            let gap_x = 1.2;
            let gap_y = 1.0;
            let mid_x = (ix0 + ix1) * 0.5;
            let mid_y = (iy0 + iy1) * 0.5;

            let raw = [
                (ix1 + gap_x + cw * 0.5, iy0 + 0.5, (diag, -diag), 0.0), // NE (default outside-right)
                (ix0 - gap_x - cw * 0.5, iy0 + 0.5, (-diag, -diag), 0.2), // NW (outside-left)
                (ix1 + gap_x + 0.8 + cw * 0.5, mid_y, (1.0, 0.0), 0.4),  // E  (right)
                (ix0 - gap_x - 0.8 - cw * 0.5, mid_y, (-1.0, 0.0), 0.5), // W  (left)
                (ix1 + gap_x + cw * 0.5, iy1 - 0.5, (diag, diag), 0.6),  // SE (lower-right)
                (ix0 - gap_x - cw * 0.5, iy1 - 0.5, (-diag, diag), 0.7), // SW (lower-left)
                (mid_x, iy0 - gap_y - ch_half, (0.0, -1.0), 0.8),        // N  (top)
                (mid_x, iy1 + gap_y + ch_half, (0.0, 1.0), 0.9),         // S  (bottom)
            ];
            let list = raw
                .into_iter()
                .map(|(cx, cy, dir, bias)| ChargeCandidate {
                    cx,
                    cy,
                    bbox: [cx - cw * 0.5, cy - ch_half, cx + cw * 0.5, cy + ch_half],
                    dir,
                    bias,
                })
                .collect();
            (false, list)
        } else {
            let badge_r = font_h * 0.78 * 0.45;
            let orbit = font_h * 0.72;
            let dirs = [
                ((diag, -diag), 0.0),
                ((-diag, -diag), 0.2),
                ((1.0, 0.0), 0.35),
                ((-1.0, 0.0), 0.45),
                ((diag, diag), 0.55),
                ((-diag, diag), 0.65),
                ((0.0, -1.0), 0.75),
                ((0.0, 1.0), 0.85),
            ];
            let list = dirs
                .into_iter()
                .map(|(dir, bias)| {
                    let cx = query.atom_x + dir.0 * orbit;
                    let cy = query.atom_y + dir.1 * orbit;
                    ChargeCandidate {
                        cx,
                        cy,
                        bbox: [cx - badge_r, cy - badge_r, cx + badge_r, cy + badge_r],
                        dir,
                        bias,
                    }
                })
                .collect();
            (true, list)
        };

    let mut best: Option<(f64, ChargePlacement)> = None;
    for cand in candidates {
        let score = score_charge_candidate(
            query.atom_id,
            query.atom_x,
            query.atom_y,
            body_rel_rect,
            cand.bbox,
            cand.dir,
            cand.bias,
            &unit_neighbors,
            mean_bond,
            query.bond_obstacles,
            query.box_obstacles,
        );
        if best.as_ref().is_none_or(|(bs, _)| score < *bs) {
            best = Some((
                score,
                ChargePlacement {
                    text: text.clone(),
                    x: cand.cx,
                    y: cand.cy,
                    bbox: cand.bbox,
                    circled,
                },
            ));
        }
    }

    best.map(|(_, p)| p)
}

/// Stereo anchor kind for collision-aware `(R)`/`(S)` & `(E)`/`(Z)` label placement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StereoTargetKind {
    AtomCenter,
    DoubleBond,
}

/// Input geometry for placing a collision-aware `(R)`/`(S)` or `(E)`/`(Z)` stereo label.
pub struct StereoPlacementQuery<'a> {
    pub label: &'a str,
    pub kind: StereoTargetKind,
    /// Anchor coordinates (`atom.x, atom.y` or double-bond midpoint).
    pub anchor_x: f64,
    pub anchor_y: f64,
    /// Bond vector `(dx, dy)` for `DoubleBond` (ignored for `AtomCenter`).
    pub bond_dx: f64,
    pub bond_dy: f64,
    /// Flat `[nx, ny, ...]` world coordinates of bonded neighbors.
    pub neighbors: &'a [f64],
    /// Flat `[cx, cy, ...]` ring centroids so labels strongly prefer exterior placement.
    pub ring_centroids: &'a [f64],
    /// All scene bond and arrow obstacles.
    pub bond_obstacles: &'a [BondObstacle],
    /// Flat `[min_x, min_y, max_x, max_y, ...]` world boxes for labels, charges, texts, and peer stereo labels.
    pub box_obstacles: &'a [f64],
}

/// Resolved world-space placement for one stereochemistry label.
#[derive(Clone, Debug, PartialEq)]
pub struct StereoPlacement {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub bbox: [f64; 4],
}

#[must_use]
pub fn solve_stereo_label_placement(query: &StereoPlacementQuery<'_>) -> StereoPlacement {
    let char_count = query.label.chars().count().max(2) as f64;
    let width = char_count * 6.8 + 4.0;
    let height = 13.5;
    let hw = width * 0.5;
    let hh = height * 0.5;
    let pad = 1.8;

    let mut candidates: Vec<(f64, f64, f64, f64)> = Vec::new();
    match query.kind {
        StereoTargetKind::DoubleBond if query.bond_dx.hypot(query.bond_dy) > 1e-4 => {
            let len = query.bond_dx.hypot(query.bond_dy);
            let tx = query.bond_dx / len;
            let ty = query.bond_dy / len;
            let nx = -ty;
            let ny = tx;
            let mut order_bias = 0.0_f64;
            for &dist in &[13.0_f64, 17.5, 22.5, 28.0] {
                for &tang in &[0.0_f64, -5.0, 5.0] {
                    for &side in &[1.0_f64, -1.0] {
                        let cx = query.anchor_x + side * nx * dist + tx * tang;
                        let cy = query.anchor_y + side * ny * dist + ty * tang;
                        candidates.push((cx, cy, dist, order_bias));
                        order_bias += 1.0;
                    }
                }
            }
        }
        _ => {
            let mut angles: Vec<f64> = Vec::new();
            let mut n_angles: Vec<f64> = query
                .neighbors
                .as_chunks::<2>()
                .0
                .iter()
                .filter_map(|p| {
                    let dx = p[0] - query.anchor_x;
                    let dy = p[1] - query.anchor_y;
                    (dx.hypot(dy) > 1e-4).then(|| dy.atan2(dx).rem_euclid(std::f64::consts::TAU))
                })
                .collect();
            n_angles.sort_by(|a, b| a.total_cmp(b));
            if !n_angles.is_empty() {
                let mut gaps: Vec<(f64, f64)> = Vec::with_capacity(n_angles.len());
                for i in 0..n_angles.len() {
                    let a0 = n_angles[i];
                    let a1 = if i + 1 < n_angles.len() {
                        n_angles[i + 1]
                    } else {
                        n_angles[0] + std::f64::consts::TAU
                    };
                    let width_ang = (a1 - a0).max(0.0);
                    let mid = (a0 + width_ang * 0.5).rem_euclid(std::f64::consts::TAU);
                    gaps.push((width_ang, mid));
                }
                gaps.sort_by(|a, b| b.0.total_cmp(&a.0));
                for &(_, mid) in &gaps {
                    angles.push(mid);
                }
            }
            for step in 0..16 {
                let ang = ((step as f64) * std::f64::consts::TAU / 16.0
                    - std::f64::consts::FRAC_PI_4)
                    .rem_euclid(std::f64::consts::TAU);
                let duplicate = angles.iter().any(|&prev| {
                    let diff = (prev - ang).abs();
                    diff.min(std::f64::consts::TAU - diff) < 0.14
                });
                if !duplicate {
                    angles.push(ang);
                }
            }

            let mut order_bias = 0.0_f64;
            for &dist in &[15.0_f64, 19.5, 24.5, 30.0] {
                for &ang in &angles {
                    let cx = query.anchor_x + ang.cos() * dist;
                    let cy = query.anchor_y + ang.sin() * dist;
                    candidates.push((cx, cy, dist, order_bias));
                    order_bias += 0.6;
                }
            }
        }
    }

    let mut best: Option<(f64, StereoPlacement)> = None;
    for (cx, cy, radial_dist, order_bias) in candidates {
        let tight = [cx - hw, cy - hh, cx + hw, cy + hh];
        let padded = [cx - hw - pad, cy - hh - pad, cx + hw + pad, cy + hh + pad];

        let mut score = radial_dist * 3.0 + order_bias * 0.8;
        if cx < query.anchor_x {
            score += 0.1;
        }
        for obs in query.bond_obstacles {
            let overlap = segment_aabb_overlap(obs.x1, obs.y1, obs.x2, obs.y2, padded);
            if overlap > 0.0 {
                score += overlap * 80_000.0 + 5_000.0;
            }
            let dist = segment_aabb_distance(obs.x1, obs.y1, obs.x2, obs.y2, tight);
            let min_clear = obs.half_width + 2.5;
            if dist < min_clear {
                score += 4_000.0 * (min_clear - dist) + 1_500.0;
            }
        }
        for b in query.box_obstacles.as_chunks::<4>().0 {
            let obs_padded = [b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad];
            let area = aabb_overlap_area(padded, obs_padded);
            if area > 0.0 {
                score += area * 80_000.0 + 1_500.0;
            }
        }
        for rc in query.ring_centroids.as_chunks::<2>().0 {
            let d_ring = (cx - rc[0]).hypot(cy - rc[1]);
            let d_anchor = (query.anchor_x - rc[0]).hypot(query.anchor_y - rc[1]);
            if d_ring < d_anchor + 2.0 {
                score += 650.0 + (d_anchor + 8.0 - d_ring).max(0.0) * 40.0;
            }
        }

        if best.as_ref().is_none_or(|(bs, _)| score < *bs) {
            best = Some((
                score,
                StereoPlacement {
                    x: cx,
                    y: cy,
                    width,
                    height,
                    bbox: tight,
                },
            ));
        }
    }

    best.map(|(_, p)| p).unwrap_or(StereoPlacement {
        x: query.anchor_x + 15.0,
        y: query.anchor_y - 12.0,
        width,
        height,
        bbox: [
            query.anchor_x + 15.0 - hw,
            query.anchor_y - 12.0 - hh,
            query.anchor_x + 15.0 + hw,
            query.anchor_y - 12.0 + hh,
        ],
    })
}

#[cfg(test)]
mod placement_tests {
    use super::*;

    const FONT_W: f64 = 15.6 * 0.68;
    const FONT_H: f64 = 15.6;

    type AdamantaneGeometry = (Vec<(f64, f64)>, Vec<(usize, usize)>, Vec<f64>);

    fn adamantane_geometry() -> AdamantaneGeometry {
        let l = 27.0;
        let raw_atoms = [
            (1.40802, 0.53597),
            (0.57401, 1.09168),
            (-0.41727, 1.01170),
            (-0.69225, -0.03701),
            (0.13451, -0.59019),
            (1.13318, -0.51497),
            (0.42869, -1.09168),
            (-0.40815, -0.53228),
            (-0.13434, 0.52687),
            (-1.40802, -0.60982),
        ];
        let atoms: Vec<(f64, f64)> = raw_atoms
            .iter()
            .map(|&(x, y)| (200.0 + x * l, 200.0 + y * l))
            .collect();
        let edges = vec![
            (0, 1),
            (1, 2),
            (2, 3),
            (3, 4),
            (4, 5),
            (5, 6),
            (6, 7),
            (7, 8),
            (7, 9),
            (5, 0),
            (8, 1),
            (9, 3),
        ];
        let mut bonds = Vec::with_capacity(edges.len() * 4);
        for &(a, b) in &edges {
            bonds.extend_from_slice(&[atoms[a].0, atoms[a].1, atoms[b].0, atoms[b].1]);
        }
        (atoms, edges, bonds)
    }

    fn neighbors_of(idx: usize, atoms: &[(f64, f64)], edges: &[(usize, usize)]) -> Vec<f64> {
        let mut out = Vec::new();
        for &(a, b) in edges {
            if a == idx {
                out.extend_from_slice(&[atoms[b].0, atoms[b].1]);
            } else if b == idx {
                out.extend_from_slice(&[atoms[a].0, atoms[a].1]);
            }
        }
        out
    }

    fn placement_aabb(
        atom_x: f64,
        atom_y: f64,
        element: &str,
        charge: i32,
        p: &AtomLabelPlacement,
    ) -> [f64; 4] {
        let r = estimate_anchored_label_box(element, &p.text, charge, p.anchor_right, FONT_H);
        [
            atom_x + p.dx + r[0],
            atom_y + p.dy + r[1],
            atom_x + p.dx + r[2],
            atom_y + p.dy + r[3],
        ]
    }

    #[test]
    fn reverses_all_standard_functional_groups_for_left_extension() {
        let cases = [
            ("OMe", "MeO"),
            ("OEt", "EtO"),
            ("OiPr", "iPrO"),
            ("OtBu", "tBuO"),
            ("OBn", "BnO"),
            ("OPh", "PhO"),
            ("OH", "HO"),
            ("SH", "HS"),
            ("NH2", "H2N"),
            ("NH", "HN"),
            ("NH3", "H3N"),
            ("NH3+", "H3N+"),
            ("O-", "O-"),
            ("NHAc", "AcHN"),
            ("NHBoc", "BocHN"),
            ("NHMe", "MeHN"),
            ("CO2Me", "MeO2C"),
            ("CO2Et", "EtO2C"),
            ("CO2H", "HO2C"),
            ("COOH", "HOOC"),
            ("CHO", "OHC"),
            ("CN", "NC"),
            ("NO2", "O2N"),
            ("CF3", "F3C"),
            ("CH3", "H3C"),
            ("CH2", "H2C"),
            ("SO2Me", "MeO2S"),
            ("SO2CF3", "F3CO2S"),
            ("SO3H", "HO3S"),
            ("SO3-", "O3S-"),
            ("13CH3", "H3¹³C"),
            ("15NH2", "H2¹⁵N"),
            ("13C", "13C"),
            ("2H", "2H"),
            // Fallback multi-char labels remain unreversed (anchored right)
            ("Boc", "Boc"),
            ("Ph", "Ph"),
            ("Ms", "Ms"),
            ("N3", "N3"),
        ];
        for (input, expected) in cases {
            assert_eq!(reverse_atom_label_for_left(input), expected, "for {input}");
            // Already-reversed forms must never double-reverse.
            if !matches!(input, "N3" | "Boc" | "Ph" | "Ms" | "13C" | "2H" | "O-") {
                assert_eq!(
                    reverse_atom_label_for_left(expected),
                    expected,
                    "double reversal guard for {expected}"
                );
            }
        }
    }

    #[test]
    fn split_runs_and_anchored_metrics_cover_isotopes_charges_and_subscripts() {
        // 13CH3 right-extending: C is centered at 0, 13 sits on left, H3 on right.
        let right_13c = estimate_anchored_label_layout("C", "13CH3", 0, false, FONT_H);
        assert_eq!(right_13c.lines.len(), 1);
        assert_eq!(right_13c.lines[0].runs.len(), 3);
        assert_eq!(right_13c.lines[0].runs[0].kind, LabelRunKind::Superscript);
        assert_eq!(right_13c.lines[0].runs[0].text, "13");
        let c_run = &right_13c.lines[0].runs[1];
        assert_eq!(c_run.text, "CH");
        let c_w = estimate_label_width("C", FONT_W);
        assert!(
            (c_run.x + c_w * 0.5).abs() < 1e-6,
            "C glyph in 13CH3 must be centered on x=0, got {}",
            c_run.x + c_w * 0.5
        );

        // H3¹³C left-extending: C is centered at 0, 13 is superscript immediately before C.
        let left_13c = estimate_anchored_label_layout("C", "H3¹³C", 0, true, FONT_H);
        assert_eq!(left_13c.lines[0].runs.len(), 4);
        assert_eq!(left_13c.lines[0].runs[2].kind, LabelRunKind::Superscript);
        assert_eq!(left_13c.lines[0].runs[2].text, "13");
        let trailing_c = &left_13c.lines[0].runs[3];
        assert_eq!(trailing_c.text, "C");
        assert!(
            (trailing_c.x + c_w * 0.5).abs() < 1e-6,
            "C glyph in H3¹³C must be centered on x=0, got {}",
            trailing_c.x + c_w * 0.5
        );

        // H3N+ left-extending: attachment atom N stays centered on x=0 (charge floats neatly in upper-right).
        let left_nh3_pos = estimate_anchored_label_layout("N", "H3N", 1, true, FONT_H);
        let n_w = estimate_label_width("N", FONT_W);
        let n_run = left_nh3_pos.lines[0]
            .runs
            .iter()
            .find(|r| r.text == "N")
            .unwrap();
        assert!(
            (n_run.x + n_w * 0.5).abs() < 1e-6,
            "Attachment atom N in H3N+ must be centered on x=0, got {}",
            n_run.x + n_w * 0.5
        );
        let right_nh3_pos = estimate_anchored_label_layout("N", "NH3", 1, false, FONT_H);
        assert!(
            (left_nh3_pos.body_clip_rect[0] + right_nh3_pos.body_clip_rect[2]).abs() < 1e-6
                && (left_nh3_pos.body_clip_rect[2] + right_nh3_pos.body_clip_rect[0]).abs() < 1e-6,
            "NH3+ and H3N+ body clip rects must be mirror-symmetric: {:?} vs {:?}",
            left_nh3_pos.body_clip_rect,
            right_nh3_pos.body_clip_rect
        );

        // Single charged atom O- stays centered on x=0 regardless of anchor_right, and horizontal
        // bonds leaving along y=0 clip tightly to O's body_clip_rect without an awkward gap under '-'.
        let o_left = estimate_anchored_label_layout("O", "O", -1, true, FONT_H);
        let o_right = estimate_anchored_label_layout("O", "O", -1, false, FONT_H);
        assert_eq!(o_left.rel_start_x, o_right.rel_start_x);
        let horiz_clip = bond_endpoint_clip_rect(
            o_left.body_clip_rect,
            &o_left.script_rects,
            1.0,
            0.0,
            27.0,
            &[0.0],
        );
        assert_eq!(horiz_clip, o_left.body_clip_rect);

        // Inline charge "NH3+" matches explicit charge=1 width/bounds.
        let inline_nh3_pos = estimate_anchored_label_layout("N", "NH3+", 0, false, FONT_H);
        assert_eq!(inline_nh3_pos.clip_rect, right_nh3_pos.clip_rect);
    }

    #[test]
    fn adamantane_left_and_right_vertices_extend_outward_with_zero_bond_intersections() {
        let (atoms, edges, bonds) = adamantane_geometry();

        let left_idx = 9;
        let left_nb = neighbors_of(left_idx, &atoms, &edges);
        let left_res = solve_atom_label_placement(
            atoms[left_idx].0,
            atoms[left_idx].1,
            "OMe",
            "O",
            0,
            &left_nb,
            &bonds,
            &[],
            FONT_W,
            FONT_H,
        );
        assert_eq!(left_res.text, "MeO");
        assert!(left_res.anchor_right);
        assert_eq!(left_res.dx, 0.0);
        assert_eq!(left_res.dy, 0.0);
        let left_box = placement_aabb(atoms[left_idx].0, atoms[left_idx].1, "O", 0, &left_res);
        for &[x1, y1, x2, y2] in bonds.as_chunks::<4>().0 {
            if !is_incident_bond(x1, y1, x2, y2, atoms[left_idx].0, atoms[left_idx].1) {
                assert_eq!(
                    segment_aabb_overlap(x1, y1, x2, y2, left_box),
                    0.0,
                    "MeO on Adamantane left vertex must not intersect any non-incident bond"
                );
            }
        }

        let right_idx = 0;
        let right_nb = neighbors_of(right_idx, &atoms, &edges);
        let right_res = solve_atom_label_placement(
            atoms[right_idx].0,
            atoms[right_idx].1,
            "OMe",
            "O",
            0,
            &right_nb,
            &bonds,
            &[],
            FONT_W,
            FONT_H,
        );
        assert_eq!(right_res.text, "OMe");
        assert!(!right_res.anchor_right);
        assert_eq!(right_res.dx, 0.0);
        assert_eq!(right_res.dy, 0.0);
        let right_box = placement_aabb(atoms[right_idx].0, atoms[right_idx].1, "O", 0, &right_res);
        for &[x1, y1, x2, y2] in bonds.as_chunks::<4>().0 {
            if !is_incident_bond(x1, y1, x2, y2, atoms[right_idx].0, atoms[right_idx].1) {
                assert_eq!(
                    segment_aabb_overlap(x1, y1, x2, y2, right_box),
                    0.0,
                    "OMe on Adamantane right vertex must not intersect any non-incident bond"
                );
            }
        }
    }

    #[test]
    fn fallback_multichar_label_anchors_right_on_left_vertex() {
        let (atoms, edges, bonds) = adamantane_geometry();
        let left_nb = neighbors_of(9, &atoms, &edges);
        let res = solve_atom_label_placement(
            atoms[9].0,
            atoms[9].1,
            "Boc",
            "B",
            0,
            &left_nb,
            &bonds,
            &[],
            FONT_W,
            FONT_H,
        );
        assert_eq!(res.text, "Boc");
        assert!(res.anchor_right);
        assert_eq!(res.dx, 0.0);
        assert_eq!(res.dy, 0.0);
    }

    #[test]
    fn attached_vertical_stack_wins_for_ring_nh_and_crowded_amines() {
        // Top vertex of a 5/6-ring with two downward bonds: (-23.4, +13.5) and (+23.4, +13.5).
        let ax = 200.0;
        let ay = 100.0;
        let neighbors = [ax - 23.4, ay + 13.5, ax + 23.4, ay + 13.5];
        let bonds = [ax, ay, ax - 23.4, ay + 13.5, ax, ay, ax + 23.4, ay + 13.5];
        let top_nh = solve_atom_label_placement(
            ax,
            ay,
            "NH",
            "N",
            0,
            &neighbors,
            &bonds,
            &[],
            FONT_W,
            FONT_H,
        );
        assert_eq!(top_nh.text, "H\nN", "Top ring NH must stack H above N");
        assert_eq!(top_nh.dx, 0.0);
        assert_eq!(top_nh.dy, 0.0);
        let box_top = placement_aabb(ax, ay, "N", 0, &top_nh);
        assert!(
            box_top[0] <= ax && ax <= box_top[2] && box_top[1] <= ay && ay <= box_top[3],
            "Stacked H\\nN box must still cover vertex (ax, ay) for bond clipping"
        );

        // Bottom vertex of a ring with two upward bonds -> stacks H below N!
        let bot_neighbors = [ax - 23.4, ay - 13.5, ax + 23.4, ay - 13.5];
        let bot_bonds = [ax, ay, ax - 23.4, ay - 13.5, ax, ay, ax + 23.4, ay - 13.5];
        let bot_nh = solve_atom_label_placement(
            ax,
            ay,
            "NH",
            "N",
            0,
            &bot_neighbors,
            &bot_bonds,
            &[],
            FONT_W,
            FONT_H,
        );
        assert_eq!(bot_nh.text, "N\nH", "Bottom ring NH must stack H below N");
        assert_eq!(bot_nh.dx, 0.0);
        assert_eq!(bot_nh.dy, 0.0);
    }

    #[test]
    fn vertical_escape_and_placed_label_clash_avoidance() {
        let ax = 150.0;
        let ay = 150.0;
        let neighbors = [123.0, 150.0, 177.0, 150.0];
        let bonds = [
            123.0, 150.0, 150.0, 150.0, 150.0, 150.0, 177.0, 150.0, 125.0, 138.0, 125.0, 162.0,
            175.0, 138.0, 175.0, 162.0,
        ];
        let res = solve_atom_label_placement(
            ax,
            ay,
            "OMe",
            "O",
            0,
            &neighbors,
            &bonds,
            &[],
            FONT_W,
            FONT_H,
        );
        assert_ne!(
            res.dy, 0.0,
            "Should displace vertically when both horizontal sides collide"
        );
        let box1 = placement_aabb(ax, ay, "O", 0, &res);
        assert!(
            box1[3] < ay || box1[1] > ay,
            "Displaced box {box1:?} must clear vertex y={ay}"
        );

        let res2 = solve_atom_label_placement(
            ax, ay, "OMe", "O", 0, &neighbors, &bonds, &box1, FONT_W, FONT_H,
        );
        assert_ne!(res2.dy, 0.0);
        assert!(res2.dy * res.dy < 0.0);
        let box2 = placement_aabb(ax, ay, "O", 0, &res2);
        assert_eq!(aabb_overlap_area(box1, box2), 0.0);
    }

    #[test]
    fn diagonal_double_and_triple_bond_clipping_stops_flush_outside_glyph_box() {
        // 30-deg triple bond from (-23.4, +13.5) into N at (0, 0) with box [-8.1, -10.4, +8.1, +10.4].
        let rect = [-8.1, -10.4, 8.1, 10.4];
        let strokes = compute_styled_bond_strokes(&BondGeometrySpec {
            x1: -23.4,
            y1: 13.5,
            x2: 0.0,
            y2: 0.0,
            shape: 2,
            orient: 2,
            ends: 2,
            spacing: 6.0,
            shortening: 0.35,
            r1: [0.0; 4],
            r2: rect,
        });
        assert_eq!(strokes.len(), 3);
        for s in &strokes {
            // None of the three stroke endpoints may penetrate strictly inside `rect`.
            assert!(
                s.x2 <= rect[0] + 1e-6 || s.y2 >= rect[3] - 1e-6,
                "Triple bond stroke endpoint ({:.2}, {:.2}) penetrated inside {rect:?}",
                s.x2,
                s.y2
            );
        }
    }

    #[test]
    fn internal_alkyne_triple_bond_spacing_and_length_remain_proportional() {
        let strokes = compute_styled_bond_strokes(&BondGeometrySpec {
            x1: 100.0,
            y1: 120.0,
            x2: 127.0,
            y2: 120.0,
            shape: 2,
            orient: 2,
            ends: 0,
            spacing: 6.0,
            shortening: 0.35,
            r1: [0.0; 4],
            r2: [0.0; 4],
        });
        assert_eq!(strokes.len(), 3);
        let center_len = (strokes[0].x2 - strokes[0].x1).hypot(strokes[0].y2 - strokes[0].y1);
        assert!((center_len - 27.0).abs() < 1e-6);
        for outer in &strokes[1..] {
            let perp = (outer.y1 - 120.0).abs();
            assert!(
                (perp - 4.32).abs() < 0.01,
                "Expected 4.32px outer spacing, got {perp}"
            );
            let len = (outer.x2 - outer.x1).hypot(outer.y2 - outer.y1);
            assert!(
                len >= 23.0,
                "Expected alkyne outer stroke >= 23px, got {len:.2}"
            );
        }
    }

    #[test]
    fn benzonitrile_triple_bond_strokes_clear_n_and_preserve_length() {
        let r_n = estimate_anchored_label_box("N", "N", 0, false, FONT_H);
        let strokes = compute_styled_bond_strokes(&BondGeometrySpec {
            x1: 100.0,
            y1: 120.0,
            x2: 127.0,
            y2: 120.0,
            shape: 2,
            orient: 2,
            ends: 2,
            spacing: 6.0,
            shortening: 0.35,
            r1: [0.0; 4],
            r2: r_n,
        });
        assert_eq!(strokes.len(), 3);
        for s in &strokes {
            assert!(
                s.x2 <= 127.0 + r_n[0] + 1e-6,
                "Benzonitrile stroke x2={:.2} entered N clearance box {:.2}",
                s.x2,
                127.0 + r_n[0]
            );
            let len = (s.x2 - s.x1).hypot(s.y2 - s.y1);
            assert!(len >= 15.0, "Expected C#N stroke >= 15px, got {len:.2}");
        }
    }

    #[test]
    fn dense_cage_interior_vertex_avoids_non_incident_cage_bonds() {
        let l = 27.0;
        let raw = [
            (-0.65228, -0.62413),
            (-0.16915, 0.40468),
            (0.85874, -0.07673),
            (0.37738, -1.10528),
            (0.17037, -0.41502),
            (0.64452, 0.61751),
            (-0.38339, 1.10528),
            (-0.85874, 0.07289),
        ];
        let atoms: Vec<(f64, f64)> = raw
            .iter()
            .map(|&(x, y)| (200.0 + x * l, 200.0 + y * l))
            .collect();
        let edges = vec![
            (0, 1),
            (1, 2),
            (2, 3),
            (3, 4),
            (4, 5),
            (5, 6),
            (6, 7),
            (3, 0),
            (7, 0),
            (6, 1),
            (5, 2),
            (7, 4),
        ];
        let mut bonds = Vec::with_capacity(edges.len() * 4);
        for &(a, b) in &edges {
            bonds.extend_from_slice(&[atoms[a].0, atoms[a].1, atoms[b].0, atoms[b].1]);
        }

        let nb7 = neighbors_of(7, &atoms, &edges);
        let r7 = solve_atom_label_placement(
            atoms[7].0,
            atoms[7].1,
            "OMe",
            "O",
            0,
            &nb7,
            &bonds,
            &[],
            FONT_W,
            FONT_H,
        );
        assert_eq!(r7.text, "MeO");
        assert!(r7.anchor_right);
        let b7 = placement_aabb(atoms[7].0, atoms[7].1, "O", 0, &r7);
        for &[x1, y1, x2, y2] in bonds.as_chunks::<4>().0 {
            if !is_incident_bond(x1, y1, x2, y2, atoms[7].0, atoms[7].1) {
                assert_eq!(segment_aabb_overlap(x1, y1, x2, y2, b7), 0.0);
            }
        }

        let nb4 = neighbors_of(4, &atoms, &edges);
        let r4 = solve_atom_label_placement(
            atoms[4].0, atoms[4].1, "CO2Me", "C", 0, &nb4, &bonds, &b7, FONT_W, FONT_H,
        );
        let b4 = placement_aabb(atoms[4].0, atoms[4].1, "C", 0, &r4);
        assert_eq!(aabb_overlap_area(b7, b4), 0.0);
    }

    #[test]
    fn independent_charge_places_outside_bonds_and_avoids_collisions() {
        let o_rect = estimate_anchored_label_box("O", "O", 0, false, FONT_H);
        let n_rect = estimate_anchored_label_box("N", "N", 0, false, FONT_H);
        let shift = |x: f64, y: f64, r: [f64; 4]| [x + r[0], y + r[1], x + r[2], y + r[3]];

        // 1. Left-side terminal O- (bond exits right): '-' must land outside-left (NW), not over the bond.
        let left_o_obs = [BondObstacle {
            a_id: 1,
            b_id: 2,
            x1: 100.0,
            y1: 100.0,
            x2: 127.0,
            y2: 100.0,
            half_width: 1.5,
        }];
        let left_o = solve_charge_placement(&ChargePlacementQuery {
            atom_id: 1,
            atom_x: 100.0,
            atom_y: 100.0,
            charge: -1,
            body_world_rect: Some(shift(100.0, 100.0, o_rect)),
            neighbors: &[127.0, 100.0],
            bond_obstacles: &left_o_obs,
            box_obstacles: &[],
            font_height: FONT_H,
        })
        .unwrap();
        assert!(
            left_o.x < 100.0 && left_o.y < 100.0,
            "left O- should sit NW: {left_o:?}"
        );
        assert!(!left_o.circled);

        // 2. Right-side terminal O- (bond exits left): '-' must land outside-right (NE).
        let right_o_obs = [BondObstacle {
            a_id: 1,
            b_id: 2,
            x1: 100.0,
            y1: 100.0,
            x2: 73.0,
            y2: 100.0,
            half_width: 1.5,
        }];
        let right_o = solve_charge_placement(&ChargePlacementQuery {
            atom_id: 1,
            atom_x: 100.0,
            atom_y: 100.0,
            charge: -1,
            body_world_rect: Some(shift(100.0, 100.0, o_rect)),
            neighbors: &[73.0, 100.0],
            bond_obstacles: &right_o_obs,
            box_obstacles: &[],
            font_height: FONT_H,
        })
        .unwrap();
        assert!(
            right_o.x > 100.0 && right_o.y < 100.0,
            "right O- should sit NE: {right_o:?}"
        );

        // 3. Nitro N+ with N-O- left, N=O upper-right (-60 deg), N-Ph lower-right (+60 deg):
        //    '+' must avoid the N=O double bond at NE and land cleanly in the open east pocket.
        let nitro_obs = [
            BondObstacle {
                a_id: 2,
                b_id: 1,
                x1: 100.0,
                y1: 100.0,
                x2: 73.0,
                y2: 100.0,
                half_width: 1.5,
            },
            BondObstacle {
                a_id: 2,
                b_id: 3,
                x1: 100.0,
                y1: 100.0,
                x2: 113.5,
                y2: 76.62,
                half_width: 4.1,
            },
            BondObstacle {
                a_id: 2,
                b_id: 4,
                x1: 100.0,
                y1: 100.0,
                x2: 113.5,
                y2: 123.38,
                half_width: 1.5,
            },
        ];
        let nitro_n = solve_charge_placement(&ChargePlacementQuery {
            atom_id: 2,
            atom_x: 100.0,
            atom_y: 100.0,
            charge: 1,
            body_world_rect: Some(shift(100.0, 100.0, n_rect)),
            neighbors: &[73.0, 100.0, 113.5, 76.62, 113.5, 123.38],
            bond_obstacles: &nitro_obs,
            box_obstacles: &[],
            font_height: FONT_H,
        })
        .unwrap();
        assert!(
            nitro_n.x > 100.0 && (nitro_n.y - 100.0).abs() < 1.0,
            "Nitro N+ should land in the wide open east pocket between N=O and N-Ph: {nitro_n:?}"
        );
        for obs in &nitro_obs {
            let (x1, y1, x2, y2) =
                visible_bond_segment(obs, 2, 100.0, 100.0, Some(n_rect)).unwrap();
            let dist = segment_aabb_distance(x1, y1, x2, y2, nitro_n.bbox);
            assert!(
                dist > obs.half_width,
                "Nitro N+ charge {nitro_n:?} too close ({dist:.2}px <= {:.2}px) to visible bond {obs:?}",
                obs.half_width
            );
        }

        // 4. Unlabeled carbon carbocation produces a circled '+' badge outside its bonds.
        let carbocation = solve_charge_placement(&ChargePlacementQuery {
            atom_id: 9,
            atom_x: 200.0,
            atom_y: 200.0,
            charge: 1,
            body_world_rect: None,
            neighbors: &[173.0, 200.0, 213.5, 223.38],
            bond_obstacles: &[],
            box_obstacles: &[],
            font_height: FONT_H,
        })
        .unwrap();
        assert!(carbocation.circled && carbocation.text == "+");
        assert!(
            carbocation.y < 200.0,
            "carbocation badge should sit above bonds: {carbocation:?}"
        );
    }

    #[test]
    fn bond_cycle_stroke_partition_marks_disappearing_vs_surviving_strokes() {
        let base = |shape: u32, orient: u32| BondGeometrySpec {
            x1: 0.0,
            y1: 0.0,
            x2: 40.0,
            y2: 0.0,
            shape,
            orient,
            ends: 3,
            spacing: 6.0,
            shortening: 0.16,
            r1: [0.0; 4],
            r2: [0.0; 4],
        };

        // Single (center y=0) -> Double(Center) (y=+-3): center disappears.
        let s_to_dc = partition_bond_cycle_strokes(&base(0, 2), 1, 2);
        assert!(s_to_dc.surviving.is_empty());
        assert_eq!(s_to_dc.disappearing.len(), 1);
        assert!((s_to_dc.disappearing[0].y1).abs() < 1e-6);

        // Single (center y=0) -> Double(Left) (y=0, y=-6): center survives, nothing disappears.
        let s_to_dl = partition_bond_cycle_strokes(&base(0, 2), 1, 0);
        assert_eq!(s_to_dl.surviving.len(), 1);
        assert!(s_to_dl.disappearing.is_empty());

        // Double(Center) (y=+-3) -> Double(Left) (y=0, y=-6): both +-3 strokes disappear.
        let dc_to_dl = partition_bond_cycle_strokes(&base(1, 2), 1, 0);
        assert!(dc_to_dl.surviving.is_empty());
        assert_eq!(dc_to_dl.disappearing.len(), 2);

        // Double(Left) (y=0, y=-6) -> Double(Right) (y=0, y=+6): center survives, y=-6 disappears.
        let dl_to_dr = partition_bond_cycle_strokes(&base(1, 0), 1, 1);
        assert_eq!(dl_to_dr.surviving.len(), 1);
        assert!((dl_to_dr.surviving[0].y1).abs() < 1e-6);
        assert_eq!(dl_to_dr.disappearing.len(), 1);
        assert!((dl_to_dr.disappearing[0].y1 + 6.0).abs() < 1e-6);

        // Double(Right) (y=0, y=+6) -> Triple (y=0, y=+-4.32): center survives, y=+6 disappears.
        let dr_to_t = partition_bond_cycle_strokes(&base(1, 1), 2, 2);
        assert_eq!(dr_to_t.surviving.len(), 1);
        assert!((dr_to_t.surviving[0].y1).abs() < 1e-6);
        assert_eq!(dr_to_t.disappearing.len(), 1);
        assert!((dr_to_t.disappearing[0].y1 - 6.0).abs() < 1e-6);

        // Double(Right) -> Double(Center): both center and y=+6 disappear.
        let dr_to_dc = partition_bond_cycle_strokes(&base(1, 1), 1, 2);
        assert!(dr_to_dc.surviving.is_empty());
        assert_eq!(dr_to_dc.disappearing.len(), 2);

        // Triple (y=0, y=+-4.32) -> Single (y=0): center survives, both outer bars disappear.
        let t_to_s = partition_bond_cycle_strokes(&base(2, 2), 0, 2);
        assert_eq!(t_to_s.surviving.len(), 1);
        assert!((t_to_s.surviving[0].y1).abs() < 1e-6);
        assert_eq!(t_to_s.disappearing.len(), 2);
        assert!(t_to_s
            .disappearing
            .iter()
            .all(|s| (s.y1.abs() - 6.0 * TRIPLE_BOND_SPACING_RATIO).abs() < 1e-6));

        // Single -> Wedge (shape 3): center disappears.
        let s_to_w = partition_bond_cycle_strokes(&base(0, 2), 3, 2);
        assert!(s_to_w.surviving.is_empty());
        assert_eq!(s_to_w.disappearing.len(), 1);

        // Crossed (shape 6) -> Triple (shape 2): both diagonals disappear.
        let x_to_t = partition_bond_cycle_strokes(&base(6, 2), 2, 2);
        assert!(x_to_t.surviving.is_empty());
        assert_eq!(x_to_t.disappearing.len(), 2);

        // Label-clipped endpoints preserve exact surviving/disappearing classification.
        let mut clipped = base(2, 2);
        clipped.r2 = [-8.0, -7.0, 8.0, 7.0];
        let clipped_t_to_s = partition_bond_cycle_strokes(&clipped, 0, 2);
        assert_eq!(clipped_t_to_s.surviving.len(), 1);
        assert_eq!(clipped_t_to_s.disappearing.len(), 2);
        assert!(clipped_t_to_s.surviving[0].x2 < 35.0);
    }

    #[test]
    fn standalone_h_first_hydrides_center_heavy_atom_via_right_anchor() {
        for (el, text) in [("O", "H2O"), ("S", "H2S"), ("Cl", "HCl"), ("F", "HF")] {
            let pl = solve_atom_label_placement(
                100.0,
                100.0,
                text,
                el,
                0,
                &[],
                &[],
                &[],
                FONT_H * 0.68,
                FONT_H,
            );
            assert_eq!(pl.text, text);
            assert!(
                pl.anchor_right,
                "standalone {text} must anchor_right so {el} centers on atom position"
            );
            assert_eq!((pl.dx, pl.dy), (0.0, 0.0));
        }

        for (el, text) in [("N", "NH3"), ("P", "PH3"), ("H", "H2"), ("B", "BH3")] {
            let pl = solve_atom_label_placement(
                100.0,
                100.0,
                text,
                el,
                0,
                &[],
                &[],
                &[],
                FONT_H * 0.68,
                FONT_H,
            );
            assert_eq!(pl.text, text);
            assert!(
                !pl.anchor_right,
                "standalone {text} must stay left-anchored"
            );
            assert_eq!((pl.dx, pl.dy), (0.0, 0.0));
        }
    }

    #[test]
    fn stereo_labels_avoid_bonds_rings_charges_texts_and_peer_stereo_labels() {
        // Stereocenter inside a vertical bond corner with a ring centroid to the left and a text box above-right
        let bond_obstacles = vec![
            BondObstacle {
                a_id: 1,
                b_id: 2,
                x1: 200.0,
                y1: 200.0,
                x2: 176.6,
                y2: 213.5,
                half_width: 2.5,
            },
            BondObstacle {
                a_id: 1,
                b_id: 3,
                x1: 200.0,
                y1: 200.0,
                x2: 176.6,
                y2: 186.5,
                half_width: 2.5,
            },
            BondObstacle {
                a_id: 1,
                b_id: 4,
                x1: 200.0,
                y1: 200.0,
                x2: 227.0,
                y2: 200.0,
                half_width: 2.5,
            },
        ];
        // Text box directly below-right + atom box near (200, 178)
        let mut box_obstacles = vec![206.0, 206.0, 240.0, 224.0, 190.0, 170.0, 214.0, 186.0];
        let p1 = solve_stereo_label_placement(&StereoPlacementQuery {
            label: "(R)",
            kind: StereoTargetKind::AtomCenter,
            anchor_x: 200.0,
            anchor_y: 200.0,
            bond_dx: 0.0,
            bond_dy: 0.0,
            neighbors: &[176.6, 213.5, 176.6, 186.5, 227.0, 200.0],
            ring_centroids: &[160.0, 200.0],
            bond_obstacles: &bond_obstacles,
            box_obstacles: &box_obstacles,
        });
        for obs in &bond_obstacles {
            assert_eq!(
                segment_aabb_overlap(obs.x1, obs.y1, obs.x2, obs.y2, p1.bbox),
                0.0,
                "stereo label {:?} overlapped bond {:?}",
                p1.bbox,
                obs
            );
        }
        for b in box_obstacles.as_chunks::<4>().0 {
            assert_eq!(
                aabb_overlap_area(p1.bbox, [b[0], b[1], b[2], b[3]]),
                0.0,
                "stereo label {:?} overlapped box obstacle {:?}",
                p1.bbox,
                b
            );
        }

        // Second adjacent stereocenter right beside first must avoid peer label bbox
        box_obstacles.extend_from_slice(&p1.bbox);
        let p2 = solve_stereo_label_placement(&StereoPlacementQuery {
            label: "(S)",
            kind: StereoTargetKind::AtomCenter,
            anchor_x: 227.0,
            anchor_y: 200.0,
            bond_dx: 0.0,
            bond_dy: 0.0,
            neighbors: &[200.0, 200.0, 250.4, 213.5],
            ring_centroids: &[],
            bond_obstacles: &bond_obstacles,
            box_obstacles: &box_obstacles,
        });
        assert_eq!(
            aabb_overlap_area(p1.bbox, p2.bbox),
            0.0,
            "adjacent (R) and (S) stereo labels must never overlap each other"
        );
    }
}
