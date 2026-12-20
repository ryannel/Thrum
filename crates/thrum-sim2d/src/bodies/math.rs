//! Planar vector helpers over the profile number. Every operation is one of the
//! profile's: add, subtract, multiply, divide and square root, each rounded once.
use thrum_core::profile::{Number as N, Vector};

pub(super) fn vector(x: N, y: N) -> Vector {
    Vector { x, y }
}
pub(super) fn add(a: Vector, b: Vector) -> Vector {
    vector(a.x + b.x, a.y + b.y)
}
pub(super) fn sub(a: Vector, b: Vector) -> Vector {
    vector(a.x - b.x, a.y - b.y)
}
pub(super) fn scale(a: Vector, s: N) -> Vector {
    vector(a.x * s, a.y * s)
}
pub(super) fn neg(a: Vector) -> Vector {
    vector(-a.x, -a.y)
}
pub(super) fn dot(a: Vector, b: Vector) -> N {
    a.x * b.x + a.y * b.y
}
/// The scalar cross product a × b.
pub(super) fn cross(a: Vector, b: Vector) -> N {
    a.x * b.y - a.y * b.x
}
/// The cross product of an angular speed with an offset, s × v.
pub(super) fn spin(s: N, v: Vector) -> Vector {
    vector(-(s * v.y), s * v.x)
}
pub(super) fn length(a: Vector) -> N {
    dot(a, a).sqrt()
}
pub(super) fn half() -> N {
    N::ONE / N::from_i32(2)
}
