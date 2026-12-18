//! Local balance and angular integration, before quantising the light field.

const EQUATIONS: &str = concat!(
    "const WATER_SIGMA:f32=0.03;\n",
    include_str!("../../src/layer/front/scatter.wgsl"),
    include_str!("../../src/layer/front/moments.wgsl"),
    r"
@group(0) @binding(0) var<storage,read> cases:array<vec4<f32>>;
@group(0) @binding(1) var<storage,read_write> result:array<vec4<f32>>;
"
);

pub(super) fn check(device: &wgpu::Device, queue: &wgpu::Queue) {
    check_faces(device, queue);
    check_angular_integral(device, queue);
}

fn check_faces(device: &wgpu::Device, queue: &wgpu::Queue) {
    let source = EQUATIONS.to_owned()
        + r"
@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id:vec3<u32>){
    let p=cases[id.x];
    let bits=flux_bits(p.x*MAX_TRANSPORT,p.y,1.25);
    let adjacent=vec3(select(0u,bits,p.w>0.0));
    let sun=vec3(0.6,0.8,0.0);
    let step=p.z*vec3(1.0,2.0,3.0);
    let value=balance(bits,adjacent,adjacent,step,sun,WATER_G);
    result[id.x]=vec4(value.phi,value.flow);
}
";
    let mut cases = Vec::new();
    for depth in [1. / 255., 0.2, 1.] {
        for beam in [0., 0.2, 0.8] {
            for width in [12., 180., 680.] {
                for inside in [0., 1.] {
                    cases.push([depth, beam, width, inside]);
                }
            }
        }
    }
    let measured = super::observe(device, queue, source, &cases);
    assert_eq!(measured.len(), cases.len());
    for (p, [phi, x, y, z]) in cases.into_iter().zip(measured) {
        let [depth, beam, width, inside] = p;
        // A cell in vacuum loses phi/(r+2) at each face on average.
        // Six identical neighbours instead exchange (phi-1.25)/(2r).
        // Opposite faces cancel the beam in the scalar equation.
        let g = 0.8505;
        let k = depth * 0.03 * (1. - g);
        let source = k * (1. + 1. / g) * beam;
        let r = |dx: f32| 0.5_f32.hypot(1.5 * k * dx);
        let resistance = |dx: f32| if inside > 0. { 2. * r(dx) } else { r(dx) + 2. };
        let rate = [width, 2. * width, 3. * width]
            .map(|dx| 2. / (resistance(dx) * dx))
            .into_iter()
            .sum::<f32>();
        let expected = inside * 1.25 + source / rate;
        let flux = |dx: f32| -beam * (1. + inside) * r(dx) / resistance(dx);
        assert!(
            (phi - expected).abs() < 2e-5,
            "fluence {p:?} {phi} {expected}"
        );
        assert!((x - 0.6 * flux(width)).abs() < 2e-6, "x {p:?} {x}");
        assert!((y - 0.8 * flux(2. * width)).abs() < 2e-6, "y {p:?} {y}");
        assert!(z.abs() < 2e-6, "z {p:?} {z}");
    }
}

fn check_angular_integral(device: &wgpu::Device, queue: &wgpu::Queue) {
    const N: u16 = 1024;
    let source = EQUATIONS.to_owned()
        + r"
@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id:vec3<u32>){
    let p=cases[id.x];
    let sun=vec3(0.0,-1.0,0.0);
    let phi=Balance(1.0,vec3(p.y,p.z,0.0));
    let side=sqrt(1.0-p.x*p.x);
    let a=vec3(side,p.x,0.0);
    let b=vec3(-side,p.x,0.0);
    result[id.x]=vec4(
        angular_source(phi,sun,a,p.w,WATER_G),
        angular_source(phi,sun,b,p.w,WATER_G),
        angular_source(phi,sun,a,p.w,ICE_G),
        angular_source(phi,sun,b,p.w,ICE_G));
}
";
    // The azimuth dependence is linear. Opposite directions integrate
    // it exactly. Stress the limiter with fluxes above the speed bound.
    let states = [
        [0., 0., 0.],
        [0., 1., 0.75],
        [0.6, 0.8, 0.3],
        [1., -0.1, 0.],
        [1., 2., 0.9],
    ];
    let mut cases = Vec::new();
    for [x, y, beam] in states {
        cases.extend((0..N).map(|i| [(2. * f32::from(i) + 1.) / f32::from(N) - 1., x, y, beam]));
    }
    let measured = super::observe(device, queue, source, &cases);
    assert_eq!(measured.len(), cases.len());
    for (set, rows) in states.iter().zip(measured.chunks_exact(usize::from(N))) {
        assert!(
            rows.iter().flatten().all(|v| *v >= -1e-7),
            "negative {set:?}"
        );
        for phase in [0, 2] {
            let flux = rows
                .iter()
                .map(|r| f64::from(r[phase] + r[phase + 1]))
                .sum::<f64>()
                * std::f64::consts::TAU
                / f64::from(N);
            assert!(
                (flux - 1.).abs() < 0.0001,
                "angular integral {set:?} {phase} {flux}"
            );
        }
    }
}
