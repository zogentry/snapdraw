//! Rotation gesture coordinates and snap policy, shared by the kernel ABI and browser controls.

pub fn dragging(was_dragging: bool, dx: f64, dy: f64) -> bool {
    was_dragging || dx.hypot(dy) >= 4.0
}

pub fn angle(dx: f64, dy: f64, interval: f64) -> f64 {
    // Half-way ties on the original dial snap toward positive infinity.
    ((dx.atan2(-dy).to_degrees() / interval) + 0.5).floor() * interval
}

pub fn delta(previous: f64, next: f64) -> f64 {
    let delta = next - previous;
    if delta > 180.0 {
        delta - 360.0
    } else if delta < -180.0 {
        delta + 360.0
    } else {
        delta
    }
}
