//! `ZunMath.hpp` — scalar helpers and the game's f32 vectors.

use crate::compat::{D3DXMATRIX, D3DXVECTOR3};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Float2 {
    pub x: f32,
    pub y: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Float3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FloatRect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

const _: () = assert!(std::mem::size_of::<Float2>() == 0x8);
const _: () = assert!(std::mem::size_of::<Float3>() == 0xc);
const _: () = assert!(std::mem::size_of::<FloatRect>() == 0x10);

pub const ZUN_PI: f32 = std::f32::consts::PI;
pub const ZUN_2PI: f32 = ZUN_PI * 2.0;
pub const ZUN_HALF_PI: f32 = ZUN_PI / 2.0;

/// `ZUN_SQUARE(x)` — the original evaluates the argument twice.
#[must_use]
pub fn zun_square(x: f32) -> f32 {
    x * x
}

#[must_use]
pub fn zun_min(x: f32, y: f32) -> f32 {
    if x > y {
        y
    } else {
        x
    }
}

#[must_use]
pub fn radians(degrees: f32) -> f32 {
    degrees * ZUN_PI / 180.0
}

/// `sincos`/`fsincos_wrapper`: writes `(sin, cos)` through out-parameters.
pub fn fsincos_wrapper(out_sine: &mut f32, out_cosine: &mut f32, angle: f32) {
    let (s, c) = angle.sin_cos();
    *out_sine = s;
    *out_cosine = c;
}

/// `sincosmul`: stores `sin(input) * multiplier` and `cos(input) * multiplier`
/// into `out_vel.x` and `out_vel.y` respectively.
pub fn sincosmul(out_vel: &mut D3DXVECTOR3, input: f32, multiplier: f32) {
    let (s, c) = input.sin_cos();
    out_vel.x = s * multiplier;
    out_vel.y = c * multiplier;
}

/// `rintf`: round to nearest, ties to even (the x87 `frndint` default mode).
#[must_use]
pub fn rintf(value: f32) -> f32 {
    value.round()
}

#[must_use]
pub fn set_vec_corners(
    top_left: &mut D3DXVECTOR3,
    bottom_right: &mut D3DXVECTOR3,
    center: &D3DXVECTOR3,
    size: &D3DXVECTOR3,
) {
    top_left.x = center.x - size.x / 2.0;
    top_left.y = center.y - size.y / 2.0;
    bottom_right.x = size.x / 2.0 + center.x;
    bottom_right.y = size.y / 2.0 + center.y;
}

#[must_use]
pub fn zun_lerp(start: f32, end: f32, time: f32) -> f32 {
    (end - start) * time + start
}

#[must_use]
pub fn ramp_up(val: f32, time: f32, duration: f32) -> f32 {
    time * val / duration
}

#[must_use]
pub fn ramp_up_range(low: f32, high: f32, time: f32, duration: f32) -> f32 {
    low + ramp_up(high, time, duration)
}

#[must_use]
pub fn ramp_down_range(high: f32, low: f32, time: f32, duration: f32) -> f32 {
    high - ramp_up(low, time, duration)
}

#[must_use]
pub fn ramp_down(val: f32, time: f32, duration: f32) -> f32 {
    ramp_down_range(val, val, time, duration)
}

/// Keeps an angle in `[0, TAU)`. Mirrors `ReduceAngleAdd`.
#[must_use]
pub fn reduce_angle_add(angle: f32, add: f32) -> f32 {
    let mut value = (angle + add) % ZUN_2PI;
    if value < 0.0 {
        value += ZUN_2PI;
    }
    value
}

#[must_use]
pub fn reduce_angle(angle: f32) -> f32 {
    reduce_angle_add(angle, 0.0)
}

#[must_use]
pub fn rotate_point(out: &mut D3DXVECTOR3, point: &D3DXVECTOR3, angle: f32) {
    let (s, c) = angle.sin_cos();
    out.x = point.x * c - point.y * s;
    out.y = point.x * s + point.y * c;
    out.z = point.z;
}

#[must_use]
pub fn rotate_matrix(out: &mut D3DXMATRIX, angle: f32) {
    *out = crate::compat::d3dx_matrix_rotation_z(angle);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_are_reduced() {
        assert!((reduce_angle(-ZUN_PI) - ZUN_PI).abs() < 1e-6);
        assert!((reduce_angle(ZUN_2PI + 0.5) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn trig_writes_both_outputs() {
        let (mut s, mut c) = (0.0, 0.0);
        fsincos_wrapper(&mut s, &mut c, 0.0);
        assert!(s.abs() < 1e-6);
        assert!((c - 1.0).abs() < 1e-6);
    }
}
