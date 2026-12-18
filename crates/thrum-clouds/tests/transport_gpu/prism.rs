//! Compare the shader's angular power with transmission through two
//! nonadjacent side faces of a randomly oriented regular hexagonal prism.
use std::f64::consts::PI;

fn transmission(outside: f64, inside: f64, index: f64) -> f64 {
    let a = (outside - inside) / (outside + inside);
    let b = (index * index * outside - inside) / (index * index * outside + inside);
    1. - f64::midpoint(a * a, b * b)
}

// Radius one, length four. Average the two polarisations at each
// interface independently. Return power and its first cosine moment.
fn through_sides(index: f64) -> (f64, f64) {
    const N: u16 = 128;
    let a = 3_f64.sqrt() / 2.;
    let node = |i: u16| (f64::from(i) + 0.5) / f64::from(N);
    let mut power = 0.;
    let mut moment = 0.;
    for i in 0..N {
        for j in 0..N {
            // Projected solid angle is uniform over the disk. Both
            // tangent coordinates are positive by mirror symmetry.
            let (y, z) = (node(i), node(j));
            let radius = y * y + z * z;
            if radius >= 1. {
                continue;
            }
            let enter = (1. - radius).sqrt();
            // The incident direction is (-enter,y,z). Inside, the
            // optical momentum is (-x,y,z) by Snell's law.
            let x = (index * index - radius).sqrt();
            let dot = 0.5 * x + a * y;
            let transmitted = 1. - index * index + dot * dot;
            if transmitted <= 0. {
                continue;
            }
            let leave = transmitted.sqrt();
            let fresnel = transmission(enter, x, index) * transmission(leave, dot, index);
            let cosine = enter * (x + 0.5 * (leave - dot)) + y * (y + a * (leave - dot)) + z * z;
            // Sample the illuminated side at (a,u). A ray reaching
            // the next-but-one face must land within its width and
            // avoid both end caps. Integrate along the axis exactly.
            for k in 0..N {
                let u = node(k) - 0.5;
                let path = a * (1.5 - u) / dot;
                let offset = -a * (a - x * path) - f64::midpoint(u, y * path);
                if offset.abs() <= 0.5 {
                    let flux = fresnel * (1. - path * z / 4.).max(0.);
                    power += flux;
                    moment += cosine * flux;
                }
            }
        }
    }
    // A quarter disk with the side area as a fraction of all faces.
    let scale = 4. / (PI * f64::from(N).powi(3)) * 4. / (4. + a);
    (power * scale, moment * scale)
}

pub(super) fn check(device: &wgpu::Device, queue: &wgpu::Queue) {
    const N: u16 = 4096;
    let source = concat!(
        include_str!("../../src/layer/front/scatter.wgsl"),
        r"
@group(0) @binding(0) var<storage,read> cases:array<vec4<f32>>;
@group(0) @binding(1) var<storage,read_write> result:array<vec4<f32>>;
@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id:vec3<u32>){
    let p=cases[id.x];
    result[id.x]=vec4(cirrus_phase(p.x,p.y),phase_hg(0.5,p.x));
}
"
    );
    let mut samples = Vec::new();
    for share in [0., 0.3, 1.] {
        for i in 0..N {
            let mu = 1. - (2. * f32::from(i) + 1.) / f32::from(N);
            samples.push([mu, share, 0., 0.]);
        }
    }
    let rows = super::observe(device, queue, source.to_owned(), &samples);
    assert_eq!(samples.len(), rows.len());
    let scale = 4. * PI / f64::from(N);
    for (channel, index) in [1.3073, 1.311, 1.3163].into_iter().enumerate() {
        let (energy, moment) = through_sides(index);
        for (angles, values) in samples
            .chunks_exact(usize::from(N))
            .zip(rows.chunks_exact(usize::from(N)))
        {
            let share = f64::from(angles[0][1]);
            let mut total = 0.;
            let mut first = 0.;
            let mut peak = (0., 0.);
            for (p, value) in angles.iter().zip(values) {
                let light = f64::from(value[channel]);
                let mu = f64::from(p[0]);
                assert!(light >= 0.);
                total += scale * light;
                first += scale * light * mu;
                let excess = light - f64::from(value[3]);
                if excess > peak.0 {
                    peak = (excess, mu);
                }
            }
            assert!((total - 1.).abs() < 1e-4);
            let target = 0.5 + share * (moment - 0.5 * energy);
            assert!((first - target).abs() < 0.001);
            if share > 0. {
                let turn = 2. * (index * 0.5).asin() - PI / 3.;
                assert!((peak.1.acos() - turn).to_degrees().abs() < 1.3);
            } else {
                assert_eq!(peak, (0., 0.));
            }
        }
    }
}
