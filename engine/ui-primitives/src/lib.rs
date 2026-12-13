#![deny(clippy::all)]
#![forbid(unsafe_code)]
#![allow(dead_code)]

//! Pure-Rust DOM primitives, Phosphor vector icons, and tactile component CSS classes.

pub mod dom;
pub mod ui;

pub use dom::{
    contains_hardcoded_bw_color, format_byte_size, noop0, noop1, noop2, normalize_hex_digest,
    truncate_hash, Callback0, Callback1, Callback2, ViewError, ViewResult,
};
pub use ui::{
    render_svg_class, render_svg_em, render_svg_icon, render_svg_icon_class, SNAPCHEM_UI_CSS,
};
