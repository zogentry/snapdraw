//! Pure-Rust chemical format decoders (`MOL` V2000/V3000, `SDF`, `CDXML`,
//! `SMILES` / `CXSMILES` with aromatic Kekulization) and stoichiometry formula
//! molecular-weight parser.
//!
//! Zero browser/DOM dependencies; coordinates from external formats are scaled
//! cleanly to SnapDraw canonical units (`27.0` px/bond) via [`crate::layout`].

mod cdxml;
pub(crate) mod common;
mod formula;
mod mol;
mod smiles;

pub use cdxml::parse_cdxml;
pub use formula::parse_formula_mw;
pub use mol::{parse_mol, parse_sdf};
pub use smiles::parse_smiles;
