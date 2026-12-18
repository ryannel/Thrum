//! The shader uses an expanded polynomial. Check it against the three
//! order statistics and integrate it over a uniform unresolved rank.
pub(super) fn check(device: &wgpu::Device, queue: &wgpu::Queue) {
    let source = concat!(
        include_str!("../../src/layer/front/mixing.wgsl"),
        r"
@group(0) @binding(0) var<storage,read> cases:array<vec4<f32>>;
@group(0) @binding(1) var<storage,read_write> results:array<vec4<f32>>;
@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id:vec3<u32>){
    let c=cases[id.x];
    let u=0.5/sqrt(3.0);
    results[id.x]=vec4(wet_profile(c.x,c.y),wet_profile(c.x,0.5-u),
                        wet_profile(c.x,0.5+u),wet_profile(1.0-c.x,1.0-c.y));
}
"
    );
    let samples: Vec<_> = (0..=32_u16)
        .flat_map(|i| (0..=64_u16).map(move |j| [f32::from(j) / 64., f32::from(i) / 32., 0., 0.]))
        .collect();
    let results = super::observe(device, queue, source.to_owned(), &samples);
    assert_eq!(results.len(), samples.len());
    let mut last = 0.;
    for (&[p, rank, _, _], [value, a, b, reverse]) in samples.iter().zip(results) {
        let q = 1. - p;
        let lo = p.powi(3);
        let mid = lo + 3. * p * p * q;
        let hi = 1. - q.powi(3);
        let expected = (1. - rank).powi(2) * lo + 2. * rank * (1. - rank) * mid + rank.powi(2) * hi;
        assert!((value - expected).abs() < 2e-6);
        assert!((value + reverse - 1.).abs() < 2e-6);
        // Two Gauss nodes integrate a quadratic in rank exactly.
        assert!((f32::midpoint(a, b) - p).abs() < 2e-6);
        assert!((0.0..=1.0).contains(&value));
        if p <= 0. || p >= 1. {
            assert_eq!(value, p);
        }
        assert!(p == 0. || value >= last);
        last = value;
    }
}
