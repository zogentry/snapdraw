use crate::elements::element_by_symbol;

fn parse_ascii_uint(bytes: &[u8], pos: &mut usize) -> Option<u32> {
    let d_start = *pos;
    let mut val = 0u32;
    while *pos < bytes.len() && bytes[*pos].is_ascii_digit() {
        val = val
            .saturating_mul(10)
            .saturating_add(u32::from(bytes[*pos] - b'0'));
        *pos += 1;
    }
    (*pos > d_start).then_some(val)
}

fn parse_formula_segment(chars: &[u8], pos: &mut usize) -> Option<f64> {
    let mut total = 0.0f64;
    let mut any_element = false;
    while *pos < chars.len() {
        let ch = chars[*pos];
        if ch == b')' {
            break;
        }
        if ch == b'(' {
            *pos += 1;
            let inner = parse_formula_segment(chars, pos)?;
            if *pos >= chars.len() || chars[*pos] != b')' {
                return None;
            }
            *pos += 1;
            let factor = parse_ascii_uint(chars, pos).map_or(1.0, f64::from);
            total += inner * factor;
            any_element = true;
        } else if ch.is_ascii_uppercase() {
            let start = *pos;
            *pos += 1;
            while *pos < chars.len() && chars[*pos].is_ascii_lowercase() {
                *pos += 1;
            }
            let sym = std::str::from_utf8(&chars[start..*pos]).ok()?;
            let el = element_by_symbol(sym)?;
            let factor = parse_ascii_uint(chars, pos).map_or(1.0, f64::from);
            total += el.atomic_mass * factor;
            any_element = true;
        } else {
            return None;
        }
    }
    any_element.then_some(total)
}

/// Parse a chemical formula such as `K2CO3`, `NaBH4`, `Pd(PPh3)4` (after expansion)
/// or `CuSO4.5H2O` into its standard molar mass in `g/mol`.
#[must_use]
pub fn parse_formula_mw(formula: &str) -> Option<f64> {
    let compact: String = formula.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return None;
    }
    let mut sum = 0.0f64;
    for part in compact.split(['.', '\u{00b7}', '\u{2022}', '*']) {
        if part.is_empty() {
            continue;
        }
        let bytes = part.as_bytes();
        let mut idx = 0usize;
        let mult = parse_ascii_uint(bytes, &mut idx).map_or(1.0, f64::from);
        let seg = parse_formula_segment(bytes, &mut idx)?;
        if idx != bytes.len() {
            return None;
        }
        sum += mult * seg;
    }
    (sum.is_finite() && sum > 0.0).then_some((sum * 1000.0).round() / 1000.0)
}
