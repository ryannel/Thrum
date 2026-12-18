//! Production cloud transport against Beer, slab and free-flight references.
use wgpu::util::DeviceExt;

mod diffusion;
mod mixing;
mod prism;

const QUERY: &str = r"
@group(0) @binding(0) var<storage,read> inputs:array<vec4<f32>>;
@group(0) @binding(1) var<storage,read_write> outputs:array<vec4<f32>>;
@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id:vec3<u32>) {
    let p=inputs[id.x];
    var result=CloudTransport(vec3(0.0),1.0,0.0);
    var distance=0.0;
    while distance<p.z {
        let step=min(p.w,p.z-distance);
        let source=vec3(p.y);
        result=cloud_then(result,cloud_beer(p.x,source,step));
        distance+=step;
    }
    let aerial=cloud_with_air(result,vec3(0.7),vec3(0.04));
    let pixel=vec3(0.2)*aerial.transmittance+aerial.scattering;
    outputs[id.x]=vec4(result.transmittance,result.scattering.x,pixel.x,result.scattering.y);
}
";

#[test]
fn known_slabs_conserve_and_compose_once_at_coarse_and_fine_steps() {
    let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
        "cloud slab transport",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let rows: Vec<Vec<f32>> = include_str!("data/transport.txt")
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            l.split_whitespace()
                .map(|v| v.parse().expect("retained float"))
                .collect()
        })
        .collect();
    assert_eq!(rows.len(), 5);
    let mut inputs = Vec::new();
    let mut expected = Vec::new();
    for row in &rows {
        assert_eq!(row.len(), 8);
        for step in [row[3], row[4]] {
            inputs.push([row[0], row[1], row[2], step]);
            expected.push([row[5], row[6], row[7], row[6]]);
        }
    }
    inputs.push([0.0, 0.0, 800.0, 25.0]);
    expected.push([1.0, 0.0, 0.2, 0.0]);
    let source = format!("{}\n{QUERY}", include_str!("../src/layer/transport.wgsl"));
    let actual = observe(&device, &queue, source, &inputs);
    assert_eq!(actual.len(), expected.len());
    for (i, (got, want)) in actual.iter().zip(expected).enumerate() {
        for channel in 0..4 {
            let bound = 3e-5 * (1.0 + want[channel].abs());
            assert!(
                (got[channel] - want[channel]).abs() <= bound,
                "case {i} channel {channel}: {got:?} expected {want:?}"
            );
        }
        assert!((0.0..=1.0).contains(&got[0]));
        if inputs[i][0] > 0.0 && inputs[i][1] > 0.0 {
            let energy = got[0] + got[1] / (inputs[i][1] / inputs[i][0]);
            assert!(
                energy <= 1.0 + 3e-5,
                "constant slab creates energy: {energy}"
            );
        }
    }
    assert_eq!(actual.last(), Some(&[1.0, 0.0, 0.2, 0.0]));
    check_sky_moments(&device, &queue);
    check_freezing(&device, &queue);
    check_beam_path(&device, &queue);
    check_solar_slab(&device, &queue);
    check_ground_return(&device, &queue);
    check_dusk_precision(&device, &queue);
    check_horizon_paths(&device, &queue);
    diffusion::check(&device, &queue);
    mixing::check(&device, &queue);
    prism::check(&device, &queue);
}

fn observe(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    source: String,
    inputs: &[[f32; 4]],
) -> Vec<[f32; 4]> {
    let site = thrum_render::runtime::DeviceSite::untracked(device.clone());
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("cloud retained slab observer"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[entry(0, true), entry(1, false)],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = site.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("cloud retained slab observer"),
        layout: Some(&pipeline_layout),
        module: &module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let input = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(inputs),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let bytes = input.size();
    let output = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: input.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: output.as_entire_binding(),
            },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(u32::try_from(inputs.len()).expect("case count"), 1, 1);
    }
    let readback =
        thrum_test_support::readback::Readback::buffer(device, &mut encoder, &output, ..);
    let submission = queue.submit([encoder.finish()]);
    readback
        .wait(device, submission)
        .as_chunks::<16>()
        .0
        .iter()
        .map(|chunk| bytemuck::cast::<[u8; 16], [f32; 4]>(*chunk))
        .collect()
}

// The cached step is 190 m after a 55 m gap. Replace that whole span
// with an independently integrated local profile. Keep the rest once,
// including after mass weighting and an eight-bit storage round trip.
fn check_beam_path(device: &wgpu::Device, queue: &wgpu::Queue) {
    let source = concat!(
        include_str!("../src/layer/front/scatter.wgsl"),
        r"
@group(0) @binding(0) var<storage,read> cases:array<vec4<f32>>;
@group(0) @binding(1) var<storage,read_write> result:array<vec4<f32>>;
@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id:vec3<u32>){
    let p=cases[id.x];
    let span=245.0;
    let x=sun_node(span)/span;
    let next=p.x+p.y*x+p.z*x*x;
    let near=near_depth(span,p.x,next);
    let first=190.0*(p.x+0.006);
    let value=pack_beam(first+p.w,first,true);
    let byte=unpack4x8unorm(pack4x8unorm(vec4(value*0.6))).r;
    let fine=unpack_beam(min(1.0,byte/0.6),true)*exp(-BEAM_RATE*near);
    let coarse=unpack_beam(pack_beam(first+p.w,first,false),false);
    result[id.x]=vec4(near,value,pow(fine,1.0/BEAM_RATE),coarse);
}
"
    );
    let mut cases = Vec::new();
    for far in [0., 0.03, 0.5, 1., 2., 4., 8., 16., 64., 320.] {
        for [a, b, c] in [
            [0., 0., 0.],
            [0.001, 0., 0.],
            [0., 0.006, 0.],
            [0.03, -0.06, 0.03],
            [0., 0., 0.03],
        ] {
            cases.push([a, b, c, far]);
        }
    }
    let observed = observe(device, queue, source.to_owned(), &cases);
    assert_eq!(cases.len(), observed.len());
    for (p, [depth, encoded, beam, coarse]) in cases.into_iter().zip(observed) {
        let [a, b, c, far] = p;
        let integral = 245. * (a + 0.5 * b + c / 3.);
        let original = 190. * (a + 0.006) + far;
        assert!((depth - integral).abs() < 2e-5, "depth {p:?}");
        assert!((encoded - (1. + far).recip()).abs() < 2e-6, "cache {p:?}");
        assert!(
            (coarse - (-0.15 * original).exp()).abs() < 2e-5,
            "coarse {p:?}"
        );
        assert!(
            (beam - (-integral - far).exp()).abs() < 0.006,
            "resolved {p:?}"
        );
    }
}

fn check_freezing(device: &wgpu::Device, queue: &wgpu::Queue) {
    // At -19 C half of the same volume is ice. Its optical weight
    // differs from both its volume and the moving outflow fraction.
    let source = concat!(
        include_str!("../src/layer/front/scatter.wgsl"),
        r"
@group(0) @binding(0) var<storage,read> cases:array<vec4<f32>>;
@group(0) @binding(1) var<storage,read_write> result:array<vec4<f32>>;
@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id:vec3<u32>){
    let c=cases[id.x];
    let f=vec3(-19.0/38.0,9.5/38000.0,c.w);
    result[id.x]=vec4(mixed_extinction(c.x,c.y,c.z,f,0.00405/0.03),0.);
}
"
    );
    let cases = [
        [0., 1., 0., 9000.],
        [2000., 0.5, 0., 9000.],
        [4000., 1., 0., 9000.],
        [6000., 1., 0., 9000.],
        [8000., 1., 0., 4000.],
        [4000., 0.2, 0.135, 9000.],
        [4000., 0., 0.07, 9000.],
        [4000., 0., 0., 9000.],
    ];
    let actual = observe(device, queue, source.to_owned(), &cases);
    assert_eq!(actual.len(), cases.len());
    for ([h, cloud, outflow, cap], row) in cases.into_iter().zip(actual) {
        let t = ((9.5 * h.min(cap) * 0.001 - 19.) / 38.).clamp(0., 1.);
        let fraction = t * t * (3. - 2. * t);
        let ice = cloud * fraction * 0.135;
        let total = (cloud * (1. - fraction) + ice).max(outflow);
        let frozen = ice.max(outflow);
        let expected = [
            total,
            frozen / total.max(1e-6),
            (total - frozen) / cloud.max(1e-6),
        ];
        for (x, y) in row.into_iter().zip(expected) {
            assert!(
                (x - y).abs() < 1e-5,
                "height {h} m, got {row:?}, expected {expected:?}"
            );
        }
    }
}

fn check_sky_moments(device: &wgpu::Device, queue: &wgpu::Queue) {
    // The same lookup serves two different integrals. A bright horizon
    // has little projected area on the upper boundary of a cloud.
    let source = concat!(
        include_str!("../src/layer/front/scatter.wgsl"),
        r"
@group(0) @binding(0) var<storage,read> cases:array<vec4<f32>>;
@group(0) @binding(1) var<storage,read_write> result:array<vec4<f32>>;
@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id:vec3<u32>){
    let p=cases[id.x].xy;
    let low=3.0*(p.x+p.y*SKY_LOW);
    let high=3.0*(p.x+p.y*SKY_HIGH);
    let light=sky_moments(vec3(low),vec3(high));
    let beam=vec3(3.14159265,2.0*3.14159265,3.0*3.14159265);
    let at_night=ground_beam_share(beam,-0.01,light.projected);
    let tangent=ground_beam_share(beam,0.0,light.projected);
    let day=ground_beam_share(beam,0.5,vec3(1.0));
    result[id.x]=vec4(light.mean.x,light.projected.x,length(at_night)+length(tangent),
                     length(day-vec3(1.0/3.0,0.5,0.6)));
}
"
    );
    let cases = [
        [1., 0., 1., 1.],
        [1., -1., 0.5, 1. / 3.],
        [0., 1., 0.5, 2. / 3.],
    ];
    let actual = observe(device, queue, source.to_owned(), &cases);
    assert_eq!(actual.len(), cases.len());
    for ([_, _, mean, projected], row) in cases.into_iter().zip(actual) {
        assert!((row[0] - mean).abs() < 1e-6 && (row[1] - projected).abs() < 1e-6);
        assert!(row[2].abs() < 1e-6 && row[3].abs() < 1e-6);
    }
}

// Round the production source to the same eight bits as both lighting
// volumes. Check the ensemble as well as a point. Rows of a uniform
// deck used to jump together as the Sun crossed three degrees.
fn check_dusk_precision(device: &wgpu::Device, queue: &wgpu::Queue) {
    const COLUMNS: usize = 16 * 16;
    let source = concat!(
        include_str!("../src/layer/front/scatter.wgsl"),
        r"
@group(0) @binding(0) var<storage,read> cases:array<vec4<f32>>;
@group(0) @binding(1) var<storage,read_write> result:array<vec4<f32>>;
@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id:vec3<u32>){
    let p=cases[id.x];
    let span=solar_span(p.x,p.w>0.0);
    let s=solar_diffuse(p.y,32.0,p.x*p.y,p.x,p.w<=0.0,WATER_G);
    let goal=s*p.z/span;
    var mean=0.0;
    var worst=0.0;
    for(var z=0u;z<16u;z++){
        let cell=vec3(id.x%16u,(id.x/16u)%16u,z);
        let packed=store_diffuse(s,p.z,span,cell);
        let actual=unpack4x8unorm(pack4x8unorm(vec4(packed))).r;
        worst=max(worst,abs(actual-goal));
        mean+=actual/16.0;
    }
    result[id.x]=vec4(span,goal,mean,worst);
}
"
    );
    let mut cases = Vec::new();
    for h in [0., 0.0001, 0.054, 0.055, 0.25, 1.] {
        for depth in [0.1, 2., 12., 64.] {
            for mass in [0., 0.35, 1.] {
                cases.extend([[h, depth, mass, 1.], [h, depth, mass, 0.]]);
            }
        }
    }
    let inputs = cases
        .iter()
        .flat_map(|&p| std::iter::repeat_n(p, COLUMNS))
        .collect::<Vec<_>>();
    let actual = observe(device, queue, source.to_owned(), &inputs);
    assert_eq!(actual.len(), inputs.len());
    for (p, rows) in cases.into_iter().zip(actual.as_chunks::<COLUMNS>().0) {
        let span = if p[3] > 0. { 0.5 * p[0].max(1e-6) } else { 0.5 };
        let mut sum = 0.;
        for &[scale, goal, mean, worst] in rows {
            assert_eq!(scale, span);
            assert!((0.0..=1.0).contains(&goal));
            assert!(worst <= 1.0001 / 255., "case {p:?}, worst {worst}");
            if p[2] == 0. || (p[0] == 0. && p[3] > 0.) {
                assert_eq!(mean, 0.);
            }
            sum += mean - goal;
        }
        let codes = sum * (255. / 256.);
        assert!(codes.abs() < 0.01, "case {p:?}, average bias {codes} codes");
    }
}

// Clip the production curved ray against the same box for the eye,
// reflection cube and shadow receivers. Evaluate the original height
// polynomial at the returned endpoints independently in double precision.
fn check_horizon_paths(device: &wgpu::Device, queue: &wgpu::Queue) {
    let source = concat!(
        include_str!("../src/layer/front/clip.wgsl"),
        r"
@group(0) @binding(0) var<storage,read> cases:array<vec4<f32>>;
@group(0) @binding(1) var<storage,read_write> clips:array<vec4<f32>>;
@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id:vec3<u32>){
    let p=cases[id.x];
    let origin=vec3(0.,p.x,0.);
    let ray=vec3(sqrt(1.-p.y*p.y),p.y,0.);
    let low=vec3(-340000.,245.,-340000.);
    let high=vec3(p.z,2538.,340000.);
    let curved=clip_front(origin,ray,low,high,p.w*ray.x*ray.x,300000.);
    let flat=clip_front(origin,ray,low,high,0.,300000.);
    clips[id.x]=vec4(curved,flat);
}
"
    );
    let bend = 0.5 / thrum_render::atmosphere::PLANET_RADIUS_METRES;
    // The local deck starts 245 m above the datum. The observer sees
    // it at a horizontal tangent only when the surface curves away.
    let cases = [
        [4., 0., 340_000., bend],
        [4., 0.0005, 340_000., bend],
        [4., -0.0005, 340_000., bend],
        [4., 0.999, 340_000., bend],
        [1200., -0.018, 340_000., bend],
        [4000., -0.026, 340_000., bend],
        [4000., -0.999, 340_000., bend],
        [1200., -0.018, 100_000., bend],
        [4000., -0.002, 340_000., bend],
        [4., 0., 40_000., bend],
        [4., 0., 100_000., bend],
        [4000., 0.02, 340_000., bend],
        [4., 1., 340_000., bend],
        [4000., -1., 340_000., bend],
    ];
    let clips = observe(device, queue, source.to_owned(), &cases);
    for (i, (path, [a, b, _, _])) in cases.iter().zip(&clips).take(8).enumerate() {
        let [y, slope, _, curvature] = path.map(f64::from);
        let height = |t: f32| {
            let t = f64::from(t);
            y + t * (slope + t * curvature * (1. - slope * slope))
        };
        let enter = [245., 245., 245., 245., 1200., 2538., 2538., 1200.][i];
        let exit = if i < 6 { 2538. } else { 245. };
        assert!(
            *a >= 0.
                && a < b
                && (height(*a) - enter).abs() < 0.01
                && (height(*b) - exit).abs() < 0.01,
            "slant {i}, interval {:?}",
            clips[i]
        );
    }
    assert!(
        clips[8][0] >= clips[8][1],
        "above the deck even at the tangent"
    );
    assert!(clips[9][0] >= clips[9][1], "left through the side");
    assert!(
        clips[0][2] >= clips[0][3],
        "a flat horizontal ray must miss"
    );
    assert!((clips[10][1] - 100_000.).abs() < 0.1);
    assert!(clips[11][0] >= clips[11][1], "ascending above the layer");
    assert_eq!(&clips[12][..2], &[241., 2534.]);
    assert_eq!(&clips[13][..2], &[1462., 3755.]);
}

fn entry(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

// Integrate the production source through either face of a uniform
// slab. Sun and view cosines refer to the normal to the slab.
const SOLAR: &str = r"
@group(0) @binding(0) var<storage,read> cases:array<vec4<f32>>;
@group(0) @binding(1) var<storage,read_write> flux:array<vec4<f32>>;

fn integrate(t:f32, h:f32, v:f32, x:f32, frozen:bool, top:bool)->f32{
    let g=select(WATER_G,ICE_G,frozen);
    let mu=x+select(v,-v,top)*h;
    let angular=select(liquid_lobes(mu),ice_lobes(mu),frozen);
    let step=min(t/v,16.0)/128.0;
    var result=0.0;
    for(var i=0u;i<128u;i++) {
        let path=(f32(i)+0.5)*step;
        let z=select(t-path*v,path*v,top);
        let beam=solar_beam(exp(-BEAM_RATE*z/h),g,angular);
        let diffuse=solar_diffuse(z/h,(t-z)/h,z,h,false,g);
        result+=exp(-path)*(beam+diffuse)*step;
    }
    return result;
}

@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id:vec3<u32>){
    let sample=cases[id.x];
    let t=abs(sample.x);
    let h=sample.y;
    let v=1.0-sample.z*sample.z;
    let x=sqrt((1.0-h*h)*(1.0-v*v))*cos(sample.w);
    let reflected=integrate(t,h,v,x,sample.x<0.0,true);
    let transmitted=integrate(t,h,v,x,sample.x<0.0,false);
    // Cosine-weighted hemisphere, concentrated toward the pole
    // to resolve the narrow forward peak under the overhead Sun.
    let measure=4.0*3.14159265*sample.z*v/h;
    // Reverse the incident ray, looking up at a unit sky from below.
    // Sample the conditional first free path in the same stratum.
    let g=select(WATER_G,ICE_G,sample.x<0.0);
    let loss=1.0-exp(-t/h);
    let d=-h*log(1.0-sample.z*loss);
    let upper=resistance(t-d,g);
    let lower=resistance(d,g);
    let deep=sky_response(upper,lower,g,h);
    let layer=layer_response(sky_response(upper,lower,g,0.0),g,h);
    flux[id.x]=vec4(measure*vec2(reflected,transmitted),mix(vec2(1.0),vec2(deep,layer),loss));
}
";

// Independent free-flight reference. Only the vertical coordinate
// and direction cosine matter in an infinite plane-parallel layer.
fn reflected_fraction(depth: f32, sun: Option<f32>, ice: bool) -> f64 {
    const COUNT: u32 = 16_384;
    let mut bits = 0x5c46_6935_a05b_cbad_u64;
    let mut random = || {
        bits ^= bits >> 12;
        bits ^= bits << 25;
        bits ^= bits >> 27;
        let n = bits.wrapping_mul(2_685_821_657_736_338_717) >> 32;
        (f64::from(u32::try_from(n).expect("high word")) + 0.5) / 4_294_967_296.
    };
    let mut top = 0_u32;
    for _ in 0..COUNT {
        let mut z = 0.;
        // For a unit diffuse sky sample the incident flux, proportional
        // to the cosine of incidence. A direct beam fixes this direction.
        let mut v = sun.map_or_else(|| random().sqrt(), f64::from);
        loop {
            z -= v * random().ln();
            if z <= 0. || z >= f64::from(depth) {
                top += u32::from(z <= 0.);
                break;
            }
            let g = if ice {
                0.75
            } else if random() < 0.955 {
                0.90
            } else {
                -0.20
            };
            let s = (1. - g * g) / (1. - g + 2. * g * random());
            let c = ((1. + g * g - s * s) / (2. * g)).clamp(-1., 1.);
            let radius = ((1. - c * c) * (1. - v * v)).max(0.).sqrt();
            v = c * v + radius * (std::f64::consts::TAU * random()).cos();
        }
    }
    f64::from(top) / f64::from(COUNT)
}

fn check_solar_slab(device: &wgpu::Device, queue: &wgpu::Queue) {
    const RINGS: u16 = 32;
    let mut cases = Vec::new();
    let mut samples = Vec::new();
    for ice in [false, true] {
        for sun in [0.25, 0.5, 1.0] {
            for depth in [2., 8., 32., 64.] {
                cases.push((depth, sun, ice));
                let coord = |i: u16| (f32::from(i) + 0.5) / f32::from(RINGS);
                for i in 0..RINGS {
                    for j in 0..RINGS {
                        samples.push([
                            if ice { -depth } else { depth },
                            sun,
                            coord(i),
                            std::f32::consts::PI * coord(j),
                        ]);
                    }
                }
            }
        }
    }
    let source = format!(
        "{}\n{SOLAR}",
        include_str!("../src/layer/front/scatter.wgsl")
    );
    let actual = observe(device, queue, source, &samples);
    let count = usize::from(RINGS).pow(2);
    assert_eq!(actual.len(), cases.len() * count);
    for ((depth, sun, ice), rows) in cases.into_iter().zip(actual.chunks_exact(count)) {
        let estimate = |k: usize| {
            rows.iter().map(|row| f64::from(row[k])).sum::<f64>() / f64::from(RINGS).powi(2)
        };
        let reflected = estimate(0);
        let transmitted = estimate(1) + f64::from(-depth / sun).exp();
        let reference = reflected_fraction(depth, Some(sun), ice);
        let residual = (reflected + transmitted - 1.).abs();
        // Incident energy units. The two-stream approximation has
        // a separate partition error even when its total is one.
        assert!(
            (reflected - reference).abs() < 0.075
                && (transmitted - (1. - reference)).abs() < 0.075
                && residual < 0.10,
            "ice {ice}, Sun {sun}, depth {depth}, R {reflected}, T {transmitted}, expected R {reference}"
        );
        // By reciprocity a unit sky over a black surface gives the
        // escape probability of the reversed ray through the slab.
        let escape = 1. - reference;
        let deep = estimate(2);
        let layer = estimate(3);
        assert!(
            (deep - escape).abs() < 0.095 && (layer - escape).abs() < 0.095,
            "ice {ice}, cosine {sun}, depth {depth}, sky {deep}, layer {layer}, expected {escape}"
        );
    }
}

// The first ground return under a diffuse sky needs two independent
// trips through the cloud. The sky lights the ground with the
// transmitted flux. By reversibility the fraction of light arriving
// from the ground in the view is the reversed beam's reflectance.
fn check_ground_return(device: &wgpu::Device, queue: &wgpu::Queue) {
    const RAYS: u16 = 64;
    let source = concat!(
        include_str!("../src/layer/front/scatter.wgsl"),
        r"
@group(0) @binding(0) var<storage,read> cases:array<vec4<f32>>;
@group(0) @binding(1) var<storage,read_write> result:array<vec4<f32>>;
fn ground(s:f32,mu:f32)->f32{
    return (1.0-s)*diffuse_transmission(s,mu);
}
@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id:vec3<u32>){
    let sample=cases[id.x];
    let t=abs(sample.x);
    let h=sample.y;
    let g=select(WATER_G,ICE_G,sample.x<0.0);
    let loss=1.0-exp(-t/h);
    let d=-h*log(1.0-sample.z*loss);
    let upper=resistance(t-d,g);
    let lower=resistance(d,g);
    let s=sky_response(upper,lower,g,h);
    let a=layer_response(sky_response(upper,lower,g,0.0),g,h);
    result[id.x]=loss*vec4(ground(s,h),ground(a,h),ground(1.-s,-h),ground(1.-a,-h));
}
"
    );
    let mut cases = Vec::new();
    let mut samples = Vec::new();
    for ice in [false, true] {
        for depth in [2_f32, 8., 32., 64.] {
            let flux = 1. - reflected_fraction(depth, None, ice);
            for h in [0.25_f32, 0.5, 1.0] {
                let r = reflected_fraction(depth, Some(h), ice);
                let unscattered = f64::from(-depth / h).exp();
                cases.push((depth, h, ice, [flux * r, flux * (1. - r - unscattered)]));
                for i in 0..RAYS {
                    let u = (f32::from(i) + 0.5) / f32::from(RAYS);
                    samples.push([if ice { -depth } else { depth }, h, u, 0.]);
                }
            }
        }
    }
    let actual = observe(device, queue, source.to_owned(), &samples);
    assert_eq!(actual.len(), cases.len() * usize::from(RAYS));
    for ((depth, h, ice, reference), rows) in cases
        .into_iter()
        .zip(actual.chunks_exact(usize::from(RAYS)))
    {
        for k in 0..4 {
            let value = rows.iter().map(|row| f64::from(row[k])).sum::<f64>() / f64::from(RAYS);
            let expected = reference[k / 2];
            assert!(
                (value - expected).abs() < 0.095,
                "ice {ice} depth {depth} cosine {h} case {k} return {value} expected {expected}"
            );
        }
    }
}
