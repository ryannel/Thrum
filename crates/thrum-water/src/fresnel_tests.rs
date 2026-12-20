//! Independent area integration, rather than a second copy of the shader rule.
use wgpu::util::DeviceExt;

fn dielectric(c: f64) -> f64 {
    let c = c.clamp(0.0, 1.0);
    let t = (1.0 - (1.0 - c * c) / 1.333_f64.powi(2)).sqrt();
    let perpendicular = ((c - 1.333 * t) / (c + 1.333 * t)).powi(2);
    let parallel = ((1.333 * c - t) / (1.333 * c + t)).powi(2);
    perpendicular.midpoint(parallel)
}

fn reference(input: [f32; 4]) -> f64 {
    let [cosine, xx, xz, zz] = input.map(f64::from);
    if xx + zz == 0.0 {
        return dielectric(cosine);
    }
    let vx = (1.0 - cosine * cosine).sqrt();
    let a = xx.sqrt();
    let b = xz / a;
    let c = (zz - b * b).sqrt();
    let mut visible = 0.0;
    let mut reflected = 0.0;
    // Uniform area in a Box-Muller disk is a Gaussian in slope space. The
    // independent 64x128 grid shares no nodes or weights with Gauss-Hermite.
    for radial in 0..64 {
        let radius = (-2.0 * ((f64::from(radial) + 0.5) / 64.0).ln()).sqrt();
        for angular in 0..128 {
            let phi = std::f64::consts::TAU * (f64::from(angular) + 0.5) / 128.0;
            let x = radius * phi.cos();
            let z = radius * phi.sin();
            let sx = a * x;
            let sz = b * x + c * z;
            let ny = (1.0 + sx * sx + sz * sz).sqrt().recip();
            let nv = (cosine - vx * sx) * ny;
            let weight = (cosine - vx * sx).max(0.0);
            visible += weight;
            reflected += weight * dielectric(nv);
        }
    }
    reflected / visible
}

#[test]
fn unresolved_grazing_slopes_do_not_become_a_flat_perfect_mirror() {
    let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
        "water Fresnel",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let inputs = [
        [0.3_f32, 0.0, 0.0, 0.0],
        [0.01, 0.01, 0.0, 0.01],
        [0.03, 0.02, 0.01, 0.03],
        [0.1, 0.04, -0.01, 0.02],
    ];
    let input = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Fresnel inputs"),
        contents: bytemuck::cast_slice(&inputs),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let output = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Fresnel results"),
        size: 272,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let source = format!(
        "{}\n{}\n{}\n{}\n{}",
        include_str!("fresnel.wgsl"),
        include_str!("surface/glitter.wgsl"),
        include_str!("underwater/bubbles.wgsl"),
        include_str!("optics/column.wgsl"),
        r"
@group(0) @binding(0) var<storage,read> inputs:array<vec4<f32>>;
@group(0) @binding(1) var<storage,read_write> results:array<vec4<f32>>;
@compute @workgroup_size(4) fn probe(@builtin(global_invocation_id) id:vec3<u32>) {
    let p=inputs[id.x];let v=vec3(sqrt(1.0-p.x*p.x),p.x,0.0);
    let depth=f32(id.x)*0.25;
    let column=select(0.,1.,id.x>0u);
    let light=cloud_light(depth,column,vec3(0.18));
    results[id.x]=vec4(water_fresnel(p.x),water_mean_fresnel(vec2(0.0),p.yzw,v),
        bubble_transport(depth,column),light.x);
    let beam=vec3(-v.x,v.y,0.);
    let r=0.00465;
    let s=vec2(0.06,0.04);
    let up=vec3(0.,1.,0.);
    results[id.x+4u]=vec4(
        solar_glitter(vec2(0.),p.yzw,v,beam,r),
        solar_glitter(s,p.yzw,up,up,r),
        solar_glitter(s.yx,p.wzy,up,up,r),
        solar_glitter(s,p.yzw,up,-up,r));
    let distance = array<f32,4>(0.,0.001,2.4,60.)[id.x];
    let cosine = array<f32,4>(1.,0.4,0.65,0.93)[id.x];
    let c = vec3(0.53,0.18,0.20);
    let k = vec3(0.34,0.16,0.);
    let viewed = exp(-c*distance);
    let supplied = exp(-k*cosine*distance);
    let lit=column_scatter(c,k,cosine,viewed,supplied);
    results[id.x+9u]=vec4(lit,column_scatter(c,k,cosine,vec3(0.),supplied).y);
    let stock = array<f32,4>(0.,0.005,0.1,1.)[id.x];
    results[id.x+13u]=vec4(bubble_return(AIR_OPACITY * stock),0.,0.,0.);
    if id.x==0u {
        // The entire quadrature can lie on the hidden side of a
        // locally tilted patch. Its last visible facet is tangent.
        let eye=normalize(vec3(1.,0.04,0.));
        let tilted=vec2(0.20,0.);
        let moment=vec3(0.001,0.,0.001);
        let edge=vec2(0.04+2.334414218*sqrt(moment.x)-1e-5,0.);
        // A shared grazing elevation and a Sun 23 degrees away in
        // azimuth. Even the nearest limb requires a slope over 50.
        let grazing=normalize(vec3(1.,0.001,0.));
        let aligned=normalize(vec3(-1.,0.001,0.));
        let aside=normalize(vec3(-cos(0.4),0.001,sin(0.4)));
        let rough=vec3(0.01,0.,0.01);
        results[8]=vec4(water_mean_fresnel(tilted,moment,eye),
                        water_mean_fresnel(edge,moment,eye),
                        solar_glitter(vec2(0.),rough,grazing,aligned,r),
                        solar_glitter(vec2(0.),rough,grazing,aside,r));
    }
}"
    );
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Fresnel probe"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let site = thrum_render::runtime::DeviceSite::untracked(device.clone());
    let pipeline = site.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("Fresnel probe"),
        layout: None,
        module: &module,
        entry_point: Some("probe"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Fresnel probe"),
        layout: &pipeline.get_bind_group_layout(0),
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
        pass.dispatch_workgroups(1, 1, 1);
    }
    let readback =
        thrum_test_support::readback::Readback::buffer(&device, &mut encoder, &output, 0..272);
    let submission = queue.submit([encoder.finish()]);
    let mapped = readback.wait(&device, submission);
    let values: &[f32] = bytemuck::cast_slice(&mapped);
    check_column(&values[36..52]);
    check_bubbles(&values[..16], &values[52..]);
    check_glitter(&values[16..32], &inputs);
    assert!((values[32] - 1.0).abs() < 1e-6);
    assert!((values[33] - values[32]).abs() < 1e-4);
    assert!(values[34].is_finite() && values[34] > 0.01);
    assert_eq!(values[35].to_bits(), 0, "the entire sea lit up at sunset");
    for (index, (input, value)) in inputs
        .into_iter()
        .zip(values.as_chunks::<4>().0)
        .enumerate()
    {
        let flat = f64::from(value[0]);
        let mean = f64::from(value[1]);
        let expected = reference(input);
        assert!((0.0..=1.0).contains(&mean));
        if index == 0 {
            assert!((mean - expected).abs() < 1e-6);
        } else {
            assert!(
                (mean - expected).abs() < 0.08,
                "{index}: {mean} vs {expected}"
            );
            assert!((mean - expected).abs() < 0.5 * (flat - expected).abs());
        }
    }
}

// Directions after zero or more internal reflections of a collimated
// bundle. Equal annular area gives equal probability in sin²(incidence).
fn bubble_moments() -> (f64, f64) {
    let count = 16384;
    let mut g = 0.0;
    let mut reversed = 0.0;
    for i in 0..count {
        let q = (f64::from(i) + 0.5) / f64::from(count);
        let reflected = 2.0 * q - 1.0;
        let sine = q.sqrt();
        let into = 1.333 * sine;
        if into >= 1.0 {
            g += reflected;
            if reflected < 0.0 {
                reversed += 1.0;
            }
            continue;
        }
        let incidence = sine.asin();
        let bent = into.asin();
        let a = incidence.cos();
        let b = bent.cos();
        for (u, v) in [(1.333 * a, b), (a, 1.333 * b)] {
            let fresnel = ((u - v) / (u + v)).powi(2);
            let mut cosine = fresnel * reflected;
            if reflected < 0.0 {
                reversed += 0.5 * fresnel;
            }
            let mut exit = (1.0 - fresnel).powi(2);
            let mut angle = 2.0 * (incidence - bent);
            while exit > 1e-12 {
                let outgoing = angle.cos();
                cosine += exit * outgoing;
                if outgoing < 0.0 {
                    reversed += 0.5 * exit;
                }
                exit *= fresnel;
                angle += std::f64::consts::PI - 2.0 * bent;
            }
            g += 0.5 * cosine;
        }
    }
    (g / f64::from(count), reversed / f64::from(count))
}

// Integrate first interactions against the two escape probabilities
// in a conservative layer with no incoming diffuse light at its base.
fn check_return(values: &[f32], column: f64, reversed: f64) {
    for (&amount, sample) in [0.0, 0.005, 0.1, 1.0].iter().zip(values.as_chunks::<4>().0) {
        let optical = column * amount;
        let width = optical / 4096.0;
        let mut reflected = 0.0;
        let mut transmitted = (-optical).exp();
        for j in 0..4096 {
            let at = (f64::from(j) + 0.5) * width;
            let source = (-at).exp() * width;
            let back = optical - at;
            let escape_up = (1.0 + 0.75 * back) / (1.0 + 0.75 * optical);
            let escape_down = 0.75 * back / (1.0 + 0.75 * optical);
            let upward = reversed * escape_up + (1.0 - reversed) * escape_down;
            reflected += source * upward;
            transmitted += source * (1.0 - upward);
        }
        let device = f64::from(sample[0]);
        assert!((0.0..=1.0).contains(&device));
        assert!(
            (device - reflected).abs() < 0.00005,
            "{device} vs {reflected}"
        );
        assert!((transmitted + device - 1.0).abs() < 0.00005);
    }
}

fn check_bubbles(values: &[f32], returns: &[f32]) {
    let radius = 0.00125;
    let height = 2.4 * (9.81_f64 * radius + 0.0728 / (1000.0 * radius)).sqrt();
    let (mean, back) = bubble_moments();
    let column = 0.12 * 3.0 * (1.0 - mean) / (4.0 * radius);
    check_return(returns, column, back / (1.0 - mean));
    let samples = values.as_chunks::<4>().0;
    assert_eq!(&samples[0][2..], &[0.0, 1.0]);
    let mut expected_light = 1.0;
    for (k, pair) in (0..3).zip(samples.windows(2)) {
        let start = 0.25 * f64::from(k);
        let extinction = |z: f64| column * (-z / height).exp() / height;
        let expected = extinction(start + 0.25);
        assert!((f64::from(pair[1][2]) - expected).abs() < 0.0001 * expected);
        // Independent segment integration of the downward path.
        for j in 0..512 {
            let ds = 0.25 / 512.0;
            let z = start + (f64::from(j) + 0.5) * ds;
            expected_light *= (-ds * (0.18 + (3.0 * 0.18 * extinction(z)).sqrt())).exp();
        }
        assert!(pair[1][3] < pair[0][3]);
        assert!((f64::from(pair[1][3]) - expected_light).abs() < 0.0001);
    }
}

// Look straight into the reflected disc. Integrate the visible area for
// each direction independently of the rational shader approximation.
fn check_glitter(values: &[f32], inputs: &[[f32; 4]]) {
    let radius = 0.00465_f64;
    let pi = std::f64::consts::PI;
    for (p, glint) in inputs.iter().zip(values.as_chunks::<4>().0) {
        let [mu, x, b, z] = p.map(f64::from);
        let std = ((1. - mu * mu) * x).sqrt();
        let dt = 16.0 / 8192.;
        let area = (0..8192)
            .map(|i| {
                let t = dt * (f64::from(i) + 0.5) - 8.;
                (mu + t * std).max(0.) * (-0.5 * t * t).exp() * dt / (2. * pi).sqrt()
            })
            .sum::<f64>();
        // Reflection halves angular width in the plane of incidence.
        // Transverse angular width also scales by the grazing secant.
        let disc = (radius / 4.).powi(2);
        let determinant = (x + disc) * (z + disc / (mu * mu)) - b * b;
        let density = 1. / (2. * pi * determinant.sqrt());
        let target = dielectric(mu) * density * mu / (4. * area * area);
        let actual = f64::from(glint[0]);
        assert!(
            (actual / target - 1.).abs() < 0.008,
            "{p:?} {actual} vs {target}"
        );
        assert!(
            (glint[1] - glint[2]).abs() < 1e-5,
            "axis exchange changed the glint"
        );
        assert_eq!(glint[3].to_bits(), 0);
    }
}

// Integrate downwelling to each quadrature point and extinction back
// to the interface separately, with the same units as the lens path.
fn check_column(values: &[f32]) {
    let paths = [(0., 1.), (0.001, 0.4), (2.4, 0.65), (60., 0.93)];
    for ((length, cosine), sample) in paths.into_iter().zip(values.as_chunks::<4>().0) {
        for (i, (c, k)) in [(0.53, 0.34), (0.18, 0.16), (0.20, 0.)]
            .into_iter()
            .enumerate()
        {
            const N: u32 = 16384;
            let ds = length / f64::from(N);
            let integrated: f64 = (0..N)
                .map(|j| {
                    let s = ds * (f64::from(j) + 0.5);
                    c * ds * (-k * s * cosine).exp() * (-c * s).exp()
                })
                .sum();
            assert!(
                (integrated - f64::from(sample[i])).abs() < 4e-6,
                "length {length} cosine {cosine}, channel {i} {sample:?} vs {integrated}"
            );
        }
        let deep = 0.18 / (0.18 + 0.16 * cosine);
        assert!((f64::from(sample[3]) - deep).abs() < 2e-6);
    }
}
