//! Single-source-of-truth interaction, autocomplete, hit-testing, and geometry
//! policies injected downward through constructors rather than buried inline.
//!
//! All policy structs are pure data (`Serialize`/`Deserialize`), carry deterministic
//! [`content_fingerprint`](EditorPolicy::content_fingerprint) digests, and default
//! identically to the SnapDraw 0.33.1 baselines.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Deterministic 64-bit FNV-1a builder (no `RandomState` nondeterminism across runs/targets).
#[derive(Debug, Clone, Copy)]
pub struct Fnv64(u64);

impl Default for Fnv64 {
    fn default() -> Self {
        Self::new()
    }
}

impl Fnv64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;

    #[must_use]
    pub const fn new() -> Self {
        Self(Self::OFFSET_BASIS)
    }

    pub fn feed_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(Self::PRIME);
        }
    }

    pub fn feed_u64(&mut self, val: u64) {
        self.feed_bytes(&val.to_le_bytes());
    }

    pub fn feed_i32(&mut self, val: i32) {
        self.feed_bytes(&val.to_le_bytes());
    }

    pub fn feed_u16(&mut self, val: u16) {
        self.feed_bytes(&val.to_le_bytes());
    }

    pub fn feed_u8(&mut self, val: u8) {
        self.feed_bytes(&[val]);
    }

    pub fn feed_usize(&mut self, val: usize) {
        self.feed_u64(val as u64);
    }

    pub fn feed_bool(&mut self, val: bool) {
        self.feed_bytes(&[u8::from(val)]);
    }

    pub fn feed_f64(&mut self, val: f64) {
        let normalized = if val == 0.0 {
            0.0_f64
        } else if val.is_nan() {
            f64::NAN
        } else {
            val
        };
        self.feed_u64(normalized.to_bits());
    }

    pub fn feed_str(&mut self, s: &str) {
        self.feed_usize(s.len());
        self.feed_bytes(s.as_bytes());
    }

    #[must_use]
    pub const fn finish(self) -> u64 {
        self.0
    }
}

/// World-space hit-testing tolerances and proximity-merge rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HitTestPolicy {
    pub atom_radius_px: f64,
    pub bond_distance_px: f64,
    pub arrow_distance_px: f64,
    pub rect_border_distance_px: f64,
    pub handle_distance_px: f64,
    pub handle_min_zoom_divisor: f64,
    pub bond_center_deadzone_px: f64,
    pub proximity_merge_factor: f64,
}

impl Default for HitTestPolicy {
    fn default() -> Self {
        Self {
            atom_radius_px: 10.0,
            bond_distance_px: 8.0,
            arrow_distance_px: 8.0,
            rect_border_distance_px: 7.0,
            handle_distance_px: 8.0,
            handle_min_zoom_divisor: 0.25,
            bond_center_deadzone_px: 2.5,
            proximity_merge_factor: 0.3,
        }
    }
}

impl HitTestPolicy {
    /// World-space tolerance for corner/endpoint selection handles adjusted for zoom.
    #[must_use]
    pub fn handle_tolerance_at_zoom(&self, scale: f64) -> f64 {
        self.handle_distance_px / scale.max(self.handle_min_zoom_divisor)
    }

    /// Deterministic 64-bit content fingerprint of all hit-test policy fields.
    #[must_use]
    pub fn content_fingerprint(&self) -> u64 {
        let mut h = Fnv64::new();
        h.feed_str("HitTestPolicy:v1");
        h.feed_f64(self.atom_radius_px);
        h.feed_f64(self.bond_distance_px);
        h.feed_f64(self.arrow_distance_px);
        h.feed_f64(self.rect_border_distance_px);
        h.feed_f64(self.handle_distance_px);
        h.feed_f64(self.handle_min_zoom_divisor);
        h.feed_f64(self.bond_center_deadzone_px);
        h.feed_f64(self.proximity_merge_factor);
        h.finish()
    }
}

/// Bucket quantization, angular/distance hysteresis, and crowding rules for drag-grow chains.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChainDragPolicy {
    pub sector_rad: f64,
    pub angle_hysteresis_rad: f64,
    pub branch_hysteresis_rad: f64,
    pub distance_hysteresis_fraction: f64,
    pub free_first_shell_factor: f64,
    pub snapped_first_shell_factor: f64,
    pub max_bonds: usize,
    pub crowding_cutoff_factor: f64,
    pub crowding_search_factor: f64,
    pub crowding_angle_weight: f64,
}

impl Default for ChainDragPolicy {
    fn default() -> Self {
        Self {
            sector_rad: PI / 6.0,
            angle_hysteresis_rad: 0.105,
            branch_hysteresis_rad: 0.17,
            distance_hysteresis_fraction: 0.20,
            free_first_shell_factor: 1.35,
            snapped_first_shell_factor: 1.45,
            max_bonds: 24,
            crowding_cutoff_factor: 0.1,
            crowding_search_factor: 3.0,
            crowding_angle_weight: 0.3,
        }
    }
}

impl ChainDragPolicy {
    /// Deterministic 64-bit content fingerprint of all chain-drag policy fields.
    #[must_use]
    pub fn content_fingerprint(&self) -> u64 {
        let mut h = Fnv64::new();
        h.feed_str("ChainDragPolicy:v1");
        h.feed_f64(self.sector_rad);
        h.feed_f64(self.angle_hysteresis_rad);
        h.feed_f64(self.branch_hysteresis_rad);
        h.feed_f64(self.distance_hysteresis_fraction);
        h.feed_f64(self.free_first_shell_factor);
        h.feed_f64(self.snapped_first_shell_factor);
        h.feed_usize(self.max_bonds);
        h.feed_f64(self.crowding_cutoff_factor);
        h.feed_f64(self.crowding_search_factor);
        h.feed_f64(self.crowding_angle_weight);
        h.finish()
    }
}

/// Distance-bucket thresholds and hysteresis for dynamic edge-drag ring fusion (`3..=8` / phenyl).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DynamicRingPolicy {
    pub ratio_bounds: [f64; 6],
    pub specs: [(u8, bool); 7],
    pub ratio_hysteresis: f64,
    pub min_bond_length_px: f64,
}

impl Default for DynamicRingPolicy {
    fn default() -> Self {
        Self {
            ratio_bounds: [0.75, 1.18, 1.62, 2.20, 2.85, 3.55],
            specs: [
                (3, false),
                (4, false),
                (5, false),
                (6, false),
                (6, true),
                (7, false),
                (8, false),
            ],
            ratio_hysteresis: 0.10,
            min_bond_length_px: 12.0,
        }
    }
}

impl DynamicRingPolicy {
    /// Resolve `(sides, aromatic)` from drag distance `dist`, updating `last_bucket` with hysteresis.
    #[must_use]
    pub fn resolve(
        &self,
        dist: f64,
        bond_length_px: f64,
        last_bucket: &mut Option<usize>,
    ) -> (u8, bool) {
        let ratio = dist / bond_length_px.max(self.min_bond_length_px);
        let raw_idx = self.ratio_bounds.partition_point(|&b| ratio >= b);
        let idx = match *last_bucket {
            Some(prev) if prev < self.specs.len() => {
                let lower = if prev == 0 {
                    0.0
                } else {
                    self.ratio_bounds[prev - 1] - self.ratio_hysteresis
                };
                let upper = if prev >= self.ratio_bounds.len() {
                    f64::INFINITY
                } else {
                    self.ratio_bounds[prev] + self.ratio_hysteresis
                };
                if ratio >= lower && ratio <= upper {
                    prev
                } else {
                    raw_idx
                }
            }
            _ => raw_idx,
        }
        .min(self.specs.len() - 1);
        *last_bucket = Some(idx);
        self.specs[idx]
    }

    /// Deterministic 64-bit content fingerprint of all dynamic-ring policy fields.
    #[must_use]
    pub fn content_fingerprint(&self) -> u64 {
        let mut h = Fnv64::new();
        h.feed_str("DynamicRingPolicy:v1");
        for &b in &self.ratio_bounds {
            h.feed_f64(b);
        }
        for &(sides, aromatic) in &self.specs {
            h.feed_u8(sides);
            h.feed_bool(aromatic);
        }
        h.feed_f64(self.ratio_hysteresis);
        h.feed_f64(self.min_bond_length_px);
        h.finish()
    }
}

/// Pointer activation thresholds, keyboard transform steps, shape size bounds, and zoom limits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GesturePolicy {
    pub drag_activation_px: f64,
    pub selection_drag_threshold_px: f64,
    pub handle_drag_threshold_px: f64,
    pub lasso_point_spacing_px: f64,
    pub alignment_snap_px: f64,
    pub drag_edge_auto_zoom_margin_px: f64,
    pub drag_edge_auto_zoom_rate: f64,
    pub min_shape_size_px: f64,
    pub max_shape_size_px: f64,
    pub nudge_step_px: f64,
    pub fine_nudge_step_px: f64,
    pub rotate_step_deg: f64,
    pub duplicate_offset_px: f64,
    pub counterion_offset_px: f64,
    pub zoom_min: f64,
    pub zoom_max: f64,
    pub zoom_step_in: f64,
    pub zoom_step_out: f64,
    pub wheel_zoom_factor: f64,
}

impl Default for GesturePolicy {
    fn default() -> Self {
        Self {
            drag_activation_px: 6.0,
            selection_drag_threshold_px: 4.0,
            handle_drag_threshold_px: 2.0,
            lasso_point_spacing_px: 3.0,
            alignment_snap_px: 8.0,
            drag_edge_auto_zoom_margin_px: 50.0,
            drag_edge_auto_zoom_rate: 0.97,
            min_shape_size_px: 16.0,
            max_shape_size_px: 4000.0,
            nudge_step_px: 10.0,
            fine_nudge_step_px: 2.0,
            rotate_step_deg: 15.0,
            duplicate_offset_px: 24.0,
            counterion_offset_px: 24.0,
            zoom_min: 0.25,
            zoom_max: 4.0,
            zoom_step_in: 1.25,
            zoom_step_out: 0.8,
            wheel_zoom_factor: 1.1,
        }
    }
}

impl GesturePolicy {
    /// Compute the bounded next zoom scale when dragging near a viewport edge,
    /// clamped strictly to `[zoom_min, zoom_max]` so zoom never runs away.
    #[must_use]
    pub fn drag_edge_auto_zoom_next_scale(
        &self,
        sx: f64,
        sy: f64,
        width: f64,
        height: f64,
        current_scale: f64,
    ) -> Option<f64> {
        let margin = self.drag_edge_auto_zoom_margin_px;
        let rate = self.drag_edge_auto_zoom_rate;
        if !sx.is_finite()
            || !sy.is_finite()
            || !width.is_finite()
            || !height.is_finite()
            || !current_scale.is_finite()
            || !margin.is_finite()
            || !rate.is_finite()
            || width <= 0.0
            || height <= 0.0
            || margin <= 0.0
            || rate <= 0.0
            || rate >= 1.0
            || current_scale <= self.zoom_min
        {
            return None;
        }
        let min_dist = sx.min(width - sx).min(sy).min(height - sy);
        if min_dist >= margin {
            return None;
        }
        let proximity = (1.0 - min_dist / margin).clamp(0.0, 1.0);
        if proximity <= 0.0 {
            return None;
        }
        let multiplier = (1.0 - (1.0 - rate) * proximity).clamp(rate, 1.0);
        let next = (current_scale * multiplier).clamp(self.zoom_min, self.zoom_max);
        (next < current_scale - 1e-9).then_some(next)
    }

    /// Deterministic 64-bit content fingerprint of all gesture policy fields.
    #[must_use]
    pub fn content_fingerprint(&self) -> u64 {
        let mut h = Fnv64::new();
        h.feed_str("GesturePolicy:v1");
        h.feed_f64(self.drag_activation_px);
        h.feed_f64(self.selection_drag_threshold_px);
        h.feed_f64(self.handle_drag_threshold_px);
        h.feed_f64(self.lasso_point_spacing_px);
        h.feed_f64(self.alignment_snap_px);
        h.feed_f64(self.drag_edge_auto_zoom_margin_px);
        h.feed_f64(self.drag_edge_auto_zoom_rate);
        h.feed_f64(self.min_shape_size_px);
        h.feed_f64(self.max_shape_size_px);
        h.feed_f64(self.nudge_step_px);
        h.feed_f64(self.fine_nudge_step_px);
        h.feed_f64(self.rotate_step_deg);
        h.feed_f64(self.duplicate_offset_px);
        h.feed_f64(self.counterion_offset_px);
        h.feed_f64(self.zoom_min);
        h.feed_f64(self.zoom_max);
        h.feed_f64(self.zoom_step_in);
        h.feed_f64(self.zoom_step_out);
        h.feed_f64(self.wheel_zoom_factor);
        h.finish()
    }
}

/// Scoring weights and result cap shared by headless autocomplete (`chem-core`) and DOM `LabelEditor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LabelRankingPolicy {
    pub prefix_exact_case: i32,
    pub prefix_fold_case: i32,
    pub substring_match: i32,
    pub short_element_bonus: i32,
    pub composite_bonus: i32,
    pub exact_length_match_bonus: i32,
    pub max_suggestions: usize,
}

impl Default for LabelRankingPolicy {
    fn default() -> Self {
        Self {
            prefix_exact_case: 100,
            prefix_fold_case: 50,
            substring_match: 10,
            short_element_bonus: 20,
            composite_bonus: 5,
            exact_length_match_bonus: 50,
            max_suggestions: 8,
        }
    }
}

impl LabelRankingPolicy {
    /// Score an autocomplete candidate against `query` (`None` when candidate does not match).
    #[must_use]
    pub fn score_candidate(
        &self,
        query: &str,
        query_lower: &str,
        label: &str,
        label_lower: &str,
        is_element: bool,
        is_composite: bool,
    ) -> Option<i32> {
        let mut score = if label.starts_with(query) {
            self.prefix_exact_case
        } else if label_lower.starts_with(query_lower) {
            self.prefix_fold_case
        } else if label_lower.contains(query_lower) {
            self.substring_match
        } else {
            return None;
        };
        if query.encode_utf16().count() == 1 && is_element {
            score += self.short_element_bonus;
        }
        if is_composite {
            score += self.composite_bonus;
        }
        if label_lower == query_lower
            && label.encode_utf16().count() == query.encode_utf16().count()
        {
            score += self.exact_length_match_bonus;
        }
        Some(score)
    }

    /// Deterministic 64-bit content fingerprint of all label-ranking policy fields.
    #[must_use]
    pub fn content_fingerprint(&self) -> u64 {
        let mut h = Fnv64::new();
        h.feed_str("LabelRankingPolicy:v1");
        h.feed_i32(self.prefix_exact_case);
        h.feed_i32(self.prefix_fold_case);
        h.feed_i32(self.substring_match);
        h.feed_i32(self.short_element_bonus);
        h.feed_i32(self.composite_bonus);
        h.feed_i32(self.exact_length_match_bonus);
        h.feed_usize(self.max_suggestions);
        h.finish()
    }
}

/// Composite injectable policy bundle governing all high-leverage editor decisions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EditorPolicy {
    pub hit_test: HitTestPolicy,
    pub chain_drag: ChainDragPolicy,
    pub dynamic_ring: DynamicRingPolicy,
    pub gesture: GesturePolicy,
    pub label_ranking: LabelRankingPolicy,
}

impl EditorPolicy {
    /// Deterministic 64-bit content fingerprint across all nested policy packs.
    #[must_use]
    pub fn content_fingerprint(&self) -> u64 {
        let mut h = Fnv64::new();
        h.feed_str("EditorPolicy:v1");
        h.feed_u64(self.hit_test.content_fingerprint());
        h.feed_u64(self.chain_drag.content_fingerprint());
        h.feed_u64(self.dynamic_ring.content_fingerprint());
        h.feed_u64(self.gesture.content_fingerprint());
        h.feed_u64(self.label_ranking.content_fingerprint());
        h.finish()
    }
}
