//! Smooth rail, fender and ring profiles for the launch. Keep the steel
//! cylindrical even when only a few of the sides cover a pixel.
use super::{BRIGHT, COAMING, METAL, STRAKE, TAU, Vec3, Vertex, cap, vec3};

fn vertex(p: Vec3, n: Vec3, colour: [f32; 3]) -> Vertex {
    Vertex {
        position: p.to_array(),
        normal: n.to_array(),
        colour,
    }
}

fn span<const N: usize>(out: &mut Vec<Vertex>, bottom: [Vertex; N], top: [Vertex; N]) {
    for (i, b) in bottom.iter().enumerate() {
        let j = (i + 1) % N;
        out.extend([*b, top[j], bottom[j], *b, top[i], top[j]]);
    }
}

fn section(axis: Vec3, u: Vec3, i: u8, count: u8) -> Vec3 {
    let (s, c) = (TAU * f32::from(i) / f32::from(count)).sin_cos();
    u * c + u.cross(axis) * s
}

pub(super) fn tube(out: &mut Vec<Vertex>, a: Vec3, b: Vec3, r: f32, c: [f32; 3]) {
    let axis = (b - a).normalize();
    let u = axis.any_orthonormal_vector();
    let at = |p| {
        std::array::from_fn::<_, 10, _>(|i| {
            let n = section(axis, u, u8::try_from(i).expect("ten radial samples"), 10);
            vertex(p + r * n, n, c)
        })
    };
    let bottom = at(a);
    let top = at(b);
    span(out, bottom, top);
    cap(out, top.map(|v| Vec3::from_array(v.position)), c);
}

pub(super) fn fender(out: &mut Vec<Vertex>, p: Vec3, from: Vec3) {
    tube(out, from, p + Vec3::Y * 0.058, 0.009, COAMING);
    tube(out, p, p + Vec3::Y * 0.071, 0.021, METAL);
    // Axial profile from lower eye to upper eye. Shared normals across
    // the rolled shoulder keep the reflection continuous through the stripe.
    let mut previous = (-0.398, 0.019, -0.97);
    for (height, radius, up, colour) in [
        (-0.38, 0.057, -0.75, BRIGHT),
        (-0.352, 0.077, -0.37, BRIGHT),
        (-0.323, 0.082, 0.0, STRAKE),
        (-0.090, 0.082, 0., BRIGHT),
        (-0.061, 0.080, 0.23, STRAKE),
        (-0.030, 0.069, 0.53, BRIGHT),
        (-0.006, 0.042, 0.84, BRIGHT),
        (0., 0.018, 0.99, BRIGHT),
    ] {
        let ring = |(y, r, s): (f32, f32, f32)| {
            std::array::from_fn::<_, 10, _>(|i| {
                let radial = section(
                    Vec3::Y,
                    Vec3::X,
                    u8::try_from(i).expect("ten radial samples"),
                    10,
                );
                vertex(
                    p + Vec3::Y * y + radial * r,
                    Vec3::Y * s + radial * (1. - s * s).sqrt(),
                    colour,
                )
            })
        };
        let next = (height, radius, up);
        let a = ring(previous);
        let b = ring(next);
        if up < -0.74 {
            let mut bottom = a.map(|v| Vec3::from_array(v.position));
            bottom.reverse();
            cap(out, bottom, colour);
        }
        span(out, a, b);
        previous = next;
    }
}

pub(super) fn ring(out: &mut Vec<Vertex>) {
    let centre = vec3(-2.51, 1.511, 0.);
    for i in 0..32_u8 {
        let c = if i % 8 < 2 {
            BRIGHT
        } else {
            [0.87, 0.069, 0.012]
        };
        let row = |index: u8| {
            let radial = section(Vec3::NEG_X, Vec3::Y, index, 32);
            let path = Vec3::X.cross(radial);
            std::array::from_fn::<_, 8, _>(|j| {
                let n = section(
                    path,
                    radial,
                    u8::try_from(j).expect("eight radial samples"),
                    8,
                );
                vertex(centre + radial * 0.264 + n * 0.066, n, c)
            })
        };
        span(out, row(i), row(i + 1));
    }
}
