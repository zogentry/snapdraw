//! Bond paths in local canvas coordinates, shared by the editor kernel and renderer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BondKind {
    Single,
    Double,
    Triple,
    Wedge,
    Hashed,
    Wavy,
    Crossed,
    Ionic,
}

impl From<u32> for BondKind {
    fn from(code: u32) -> Self {
        match code {
            1 => Self::Double,
            2 => Self::Triple,
            3 => Self::Wedge,
            4 => Self::Hashed,
            5 => Self::Wavy,
            6 => Self::Crossed,
            8 => Self::Ionic,
            _ => Self::Single, // Aromatic display uses a single stroke in the reference.
        }
    }
}

pub struct BondStyle {
    pub spacing: f64,
    pub shortening: f64,
    pub wedge: f64,
    pub period: f64,
}

impl BondKind {
    pub fn coordinate_count(self, length: f64) -> usize {
        match self {
            Self::Double | Self::Crossed => 8,
            Self::Triple => 12,
            Self::Wedge => 6,
            Self::Hashed => 24,
            Self::Wavy => 2 * (1 + (length / 2.0).floor().max(30.0) as usize),
            Self::Ionic => 0,
            Self::Single => 4,
        }
    }

    pub fn write(
        self,
        p: &mut [f64],
        orientation: u32,
        labels: u32,
        ends: u32,
        length: f64,
        style: BondStyle,
    ) {
        let BondStyle {
            spacing,
            shortening,
            wedge,
            period,
        } = style;
        let half = spacing / 2.0;
        let start = if ends & 1 != 0 {
            0.0
        } else {
            length * shortening / 2.0
        };
        let end = if ends & 2 != 0 {
            length
        } else {
            length * (1.0 - shortening / 2.0)
        };
        match self {
            Self::Double if orientation == 2 => {
                let trim = if ends != 0 {
                    0.0
                } else {
                    length * shortening / 2.0
                };
                p.copy_from_slice(&[
                    trim,
                    -half,
                    length - trim,
                    -half,
                    trim,
                    half,
                    length - trim,
                    half,
                ]);
            }
            Self::Double => {
                let dy = if orientation == 1 { spacing } else { -spacing };
                p.copy_from_slice(&[0.0, 0.0, length, 0.0, start, dy, end, dy]);
            }
            Self::Triple => {
                let off = spacing * 0.72;
                let t_start = if ends & 1 != 0 {
                    0.0
                } else {
                    length * shortening * 0.125
                };
                let t_end = if ends & 2 != 0 {
                    length
                } else {
                    length * (1.0 - shortening * 0.125)
                };
                p.copy_from_slice(&[
                    0.0, 0.0, length, 0.0, t_start, -off, t_end, -off, t_start, off, t_end, off,
                ]);
            }
            Self::Wedge => {
                let left = if labels & 1 == 0 { 0.0 } else { 0.05 * length };
                let right = if labels & 2 == 0 {
                    length
                } else {
                    0.92 * length
                };
                p.copy_from_slice(&[left, 0.0, right, -wedge / 2.0, right, wedge / 2.0]);
            }
            Self::Hashed => {
                let left = if labels & 1 == 0 { 0.02 } else { 0.08 } * length;
                let right = if labels & 2 == 0 { 0.98 } else { 0.92 } * length;
                for (i, dash) in p.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let x = left + i as f64 * ((right - left) / 5.0);
                    let radius = (wedge / 2.0) * (0.15 + 0.85 * (i as f64 / 5.0));
                    *dash = [x, -radius, x, radius];
                }
            }
            Self::Wavy => {
                let intervals = (p.len() / 2 - 1) as f64;
                for (i, point) in p.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                    let t = i as f64 / intervals;
                    let x = t * length;
                    let y = (x / (period * 3.5) * 2.0 * std::f64::consts::PI).sin()
                        * (wedge * 0.7)
                        * (0.3 + 0.7 * t);
                    *point = [x, y];
                }
            }
            Self::Crossed => {
                p.copy_from_slice(&[0.0, -half, length, half, 0.0, half, length, -half])
            }
            Self::Ionic => (),
            Self::Single => p.copy_from_slice(&[0.0, 0.0, length, 0.0]),
        }
    }
}
