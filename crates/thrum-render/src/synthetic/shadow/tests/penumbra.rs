//! The shipping PCSS consumer against independent finite-disk/plane geometry.
use super::observer::{SAMPLE_FLOATS, device, pipeline, read_visibility};
use wgpu::util::DeviceExt;

const SIDE: u32 = 256;
const SAMPLES: usize = 33;
const SCALE: f32 = 0.1;

const OBSERVER: &str = r"
@group(2) @binding(6) var<storage,read_write> result: array<f32>;
@compute @workgroup_size(64)
fn observe(@builtin(global_invocation_id) id:vec3<u32>) {
    if id.x>=66u { return; }
    let cascade=id.x/33u;
    let u=0.4+0.2*f32(id.x%33u)/32.0;
    let slope=light.direction_to_light.w;
    let x=2.0*u-1.0;
    let receiver=ShadowReceiver(vec3(x,0.0,0.25+slope*x),
        vec3(1.0,0.0,slope),vec3(0.0,1.0,0.0),normalize(vec3(-slope,0.0,1.0)));
    result[id.x]=cascade_visibility(cascade,receiver);
}
";

// Probe the worst depth (one) at every disk direction and bilinear
// corner. Some tilted planes reach past a knot the centre alone misses.
fn check_distant_radius(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    samples: &super::super::ShadowCascades,
) {
    const PROBE: &str = r"
@group(2) @binding(6) var<storage,read_write> result: array<f32>;
@compute @workgroup_size(64)
fn observe(@builtin(global_invocation_id) id:vec3<u32>) {
    let i = id.x;
    let size = f32(textureDimensions(shadow_maps).x);
    let at = vec2(0.45,0.55) + vec2(f32(i%8u), f32((i/8u)%8u)) / (8.0*size);
    let angle = f32(i/64u) * 0.7854;
    let gradient = vec2(cos(angle),sin(angle)) * light.direction_to_light.z;
    let metrics = shadows.cascade_metrics[1];
    let receiver = CascadeReceiver(at, 0.8, gradient, 0.0, 0.0, metrics.z, metrics.y, 0.0, 1e30);
    let scale = SUN_TAN_RADIUS / receiver.texel_metres;
    let support = array(8.125,16.0,32.0,64.0)[(i/8u)%4u];
    let bound = distant_radius_bound(receiver, size, support, scale);
    var greatest = 0.0;
    for (var tap = 0u; tap < 32u; tap++) {
        let pixel = at*size - 0.5 + SHADOW_DISK[tap]*support;
        let g = caster_cell_gaps(1u,receiver,floor(pixel),size,vec2(0.0));
        greatest = max(greatest, max(max(g.x,g.y),max(g.z,g.w)) * scale);
    }
    result[i] = select(greatest, -1.0, !(greatest <= bound));
}
";
    let maps = super::observer::constant_depth_maps(device, queue, SIDE, &[1.0, 1.0]);
    let hits = read_visibility(
        device,
        queue,
        &pipeline(device, PROBE),
        bytemuck::from_bytes(bytemuck::bytes_of(samples)),
        &maps.create_view(&wgpu::TextureViewDescriptor::default()),
        [0.0, 0.0, 1.0, 0.0],
        512,
        true,
    );
    // The projected centre reaches 12.8 texels. Require examples both
    // short of the next knot and past it, even at the same centre depth.
    assert!(hits.iter().all(|&radius| radius > 0.0));
    assert!(hits.iter().any(|&radius| radius < 16.0));
    assert!(hits.iter().any(|&radius| radius > 16.0));
}

fn oracle(u: f64, slope: f64, gap: f64) -> f64 {
    let mut visible = 0;
    for radius in 0..64 {
        let r = ((f64::from(radius) + 0.5) / 64.0).sqrt();
        for azimuth in 0..128 {
            let x = r * (std::f64::consts::TAU * (f64::from(azimuth) + 0.5) / 128.0).cos();
            let separation = gap / (1.0 - 2.0 * slope * f64::from(SCALE) * x);
            visible += usize::from(u + f64::from(SCALE) * separation * x < 0.5);
        }
    }
    visible as f64 / 8192.0
}

fn render_planes(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    depth: &wgpu::Texture,
    slope: f32,
    kind: u8,
) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("analytic test blocker depth"),
        source: wgpu::ShaderSource::Wgsl(
            r"
@group(0) @binding(0) var<uniform> parameters:vec4<f32>;
@vertex fn vertex(@builtin(vertex_index) i:u32) -> @builtin(position) vec4<f32> {
    let xy=array(vec2(-1.0,-1.0),vec2(3.0,-1.0),vec2(-1.0,3.0));
    return vec4(xy[i],0.5,1.0);
}
@fragment fn fragment(@builtin(position) p:vec4<f32>) -> @builtin(frag_depth) f32 {
    if parameters.z==1.0 { return 0.0; }
    let x=2.0*p.x/256.0-1.0;
    // A continuous receiver bends toward the light past a concave join at
    // x=+-0.1. Its relative slope 0.5 stays below the slope any finite-disk ray
    // climbs, so geometric visibility is one everywhere on the receiver.
    if parameters.z==4.0 { return clamp(0.25+parameters.x*x+0.5*max(0.0,x-0.1),0.0,1.0); }
    if parameters.z==5.0 { return clamp(0.25+parameters.x*x+0.5*max(0.0,-0.1-x),0.0,1.0); }
    if parameters.z==3.0 && p.x<128.0 {
        return min(0.24,0.26+parameters.x*x);
    }
    // At u=0.45 this nearby texel is in the blocker search but outside
    // its own penumbra. It must not replace the distant half-plane's radius.
    if parameters.z==7.0 && all(vec2<u32>(p.xy)==vec2(121u,131u)) {
        return 0.33;
    }
    // At u=0.45 this strip intersects the 32-texel disk, but lies
    // between both the old eight-texel and 48-texel search taps.
    if parameters.z==8.0 {
        let inside = all(p.xy >= vec2(127.0,118.0)) && all(p.xy < vec2(145.0,134.0));
        return select(0.25, 0.75, inside);
    }
    let covered=select(p.x>=128.0,all(abs(p.xy-vec2(128.0))<=vec2(1.0)),parameters.z==2.0);
    let gap=select(0.0,parameters.y,covered);
    return clamp(0.25+parameters.x*x+gap,0.0,1.0);
}
"
            .into(),
        ),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[],
        }),
        multiview_mask: None,
        cache: None,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    for (layer, gap) in [0.05, 0.4].into_iter().enumerate() {
        let kind = if (6..=8).contains(&kind) && layer == 0 {
            1
        } else {
            kind
        };
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: [slope, gap, f32::from(kind), 0.0]
                .map(f32::to_le_bytes)
                .as_flattened(),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        let view = depth.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2),
            base_array_layer: u32::try_from(layer).expect("two layer depth target"),
            array_layer_count: Some(1),
            ..Default::default()
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
    queue.submit([encoder.finish()]);
}

fn observe(device: &wgpu::Device, queue: &wgpu::Queue, slope: f32, kind: u8) -> Vec<f32> {
    let mut samples = [0_f32; SAMPLE_FLOATS];
    let identity = glam::Mat4::IDENTITY.to_cols_array();
    samples[..16].copy_from_slice(&identity);
    samples[16..32].copy_from_slice(&identity);
    let metrics = std::mem::offset_of!(super::ShadowCascades, cascade_metrics) / 4;
    let profile = std::mem::offset_of!(super::ShadowCascades, profile) / 4;
    let span = 2.0 * SCALE / crate::shader_constants::SUN_ANGULAR_RADIUS.tan();
    for layer in 0..2 {
        let index = metrics + layer * 4;
        // This analytic fixture binds only one drawing per cascade.
        samples[index..index + 4].copy_from_slice(&[
            32.0,
            2.0 / SIDE as f32,
            span.recip(),
            0.000_03,
        ]);
    }
    // Observe each test layer in isolation; the separate nested test exercises the far search.
    samples[profile] = 1.0;
    // The receivers lie a quarter of the way up the range, and a caster may stand at its end.
    let support = std::mem::offset_of!(super::ShadowCascades, height_support) / 4;
    samples[support + 2] = 0.25 + 0.75 * span;
    samples[support + 3] = 4e-7;
    let depth = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("two finite-disk test blocker distances"),
        size: wgpu::Extent3d {
            width: SIDE,
            height: SIDE,
            depth_or_array_layers: 2,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    render_planes(device, queue, &depth, slope, kind);
    let view = depth.create_view(&wgpu::TextureViewDescriptor::default());
    read_visibility(
        device,
        queue,
        &pipeline(device, OBSERVER),
        &samples,
        &view,
        [0.0, 0.0, 1.0, slope],
        u32::try_from(SAMPLES * 2).expect("two small sample rows"),
        true,
    )
}

#[test]
fn distant_sun_penumbra_spans_the_disk_on_the_last_cascade() {
    let Some((device, queue)) = device(
        "distant_sun_penumbra_spans_the_disk_on_the_last_cascade",
        None,
    ) else {
        return;
    };
    let inverse_span = crate::shader_constants::SUN_ANGULAR_RADIUS.tan() / 0.5;
    let mut samples = super::super::ShadowCascades {
        profile: [2.0, 64.0, 40.0, 2.0],
        height_support: [0.0, 0.0, 0.25 + 0.75 / inverse_span, 4e-7],
        ..bytemuck::Zeroable::zeroed()
    };
    for (layer, texel) in [1.0 / SIDE as f32, 2.0 / SIDE as f32]
        .into_iter()
        .enumerate()
    {
        samples.light_view_proj[layer] = glam::Mat4::IDENTITY.to_cols_array_2d();
        samples.cascade_metrics[layer] = [32.0 * (layer + 1) as f32, texel, inverse_span, 0.000_03];
    }
    let depth = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("last cascade oversized penumbra"),
        size: wgpu::Extent3d {
            width: SIDE,
            height: SIDE,
            depth_or_array_layers: 2,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: super::super::DepthStore::Spanned.format(),
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    render_planes(&device, &queue, &depth, 0.0, 6);
    let view = depth.create_view(&wgpu::TextureViewDescriptor::default());
    let observe = |wide| {
        let words = *bytemuck::from_bytes(bytemuck::bytes_of(&samples));
        read_visibility(
            &device,
            &queue,
            &super::observer::mapped_sun_pipeline(&device, OBSERVER, wide),
            &words,
            &view,
            [0.0, 0.0, 1.0, 0.0],
            66,
            true,
        )
    };
    check_distant_radius(&device, &queue, &samples);
    let stock = observe(false);
    let candidate = observe(true);
    // At 0.45 and 0.55 the 0.10 UV disk crosses the half-plane edge.
    // Eight texels cover only 0.031 UV, giving fully lit and fully blocked.
    assert!(stock[8] > 0.98 && stock[24] < 0.02, "{stock:?}");
    assert!((0.72..0.90).contains(&candidate[8]), "{candidate:?}");
    assert!((0.10..0.29).contains(&candidate[24]), "{candidate:?}");
    assert!(
        candidate[..SAMPLES]
            .windows(2)
            .all(|pair| (pair[0] - pair[1]).abs() < 0.15),
        "{candidate:?}"
    );
    render_planes(&device, &queue, &depth, 0.0, 7);
    let mixed = observe(true);
    assert!(
        (mixed[8] - candidate[8]).abs() < 0.03,
        "a short blocker must not erase the ridge penumbra: mixed={}, ridge only={}",
        mixed[8],
        candidate[8]
    );
    render_planes(&device, &queue, &depth, 0.0, 8);
    let strip = observe(true);
    assert!(
        (0.85..0.94).contains(&strip[8]),
        "a far caster between search taps still covers part of the solar disk: {strip:?}"
    );
}

#[test]
fn finite_sun_shadow_width_tracks_blocker_distance_and_tilted_receivers() {
    let Some((device, queue)) = device(
        "finite_sun_shadow_width_tracks_blocker_distance_and_tilted_receivers",
        None,
    ) else {
        return;
    };
    pollster::block_on(async {
        let clear_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        assert!(
            observe(&device, &queue, 3.0, 1)
                .iter()
                .all(|x| (*x - 1.0).abs() < 1e-6),
            "grazing receiver planes never turn empty depth into a blocker"
        );
        assert!(clear_scope.pop().await.is_none());
        // Observed receivers lie on the plane; lanes 0..=24 sit before the
        // right join (x<=0.1) and lanes 8..=32 after the left one (x>=-0.1).
        for (kind, lanes) in [(4, 0..=24), (5, 8..=32)] {
            let join_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let join = observe(&device, &queue, 3.0, kind);
            for cascade in 0..2 {
                for lane in lanes.clone() {
                    let visible = join[cascade * SAMPLES + lane];
                    assert!(
                        visible > 0.99,
                        "a concave join on a grazing receiver is not its own blocker: \
                         kind{kind} cascade{cascade} lane{lane} {visible}"
                    );
                }
            }
            assert!(join_scope.pop().await.is_none());
        }
        let narrow_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let narrow = observe(&device, &queue, 0.0, 2);
        assert!(
            narrow[SAMPLES + SAMPLES / 2] > 0.8,
            "a narrow central caster contributes its finite-source penumbra"
        );
        assert!(narrow_scope.pop().await.is_none());
        let behind_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let reference = observe(&device, &queue, 0.4, 0);
        let behind = observe(&device, &queue, 0.4, 3);
        for lane in 15..18 {
            assert!(
                (reference[SAMPLES + lane] - behind[SAMPLES + lane]).abs() < 0.1,
                "downstream depths cannot collapse an upstream penumbra"
            );
        }
        assert!(behind_scope.pop().await.is_none());
        for slope in [0.0, 0.4] {
            let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let observed = observe(&device, &queue, slope, 0);
            let error = scope.pop().await;
            assert!(error.is_none(), "{error:?}");
            for (cascade, gap) in [0.05, 0.4].into_iter().enumerate() {
                let row = &observed[cascade * SAMPLES..(cascade + 1) * SAMPLES];
                for (i, actual) in row.iter().enumerate() {
                    let u = 0.4 + 0.2 * i as f64 / 32.0;
                    let expected = oracle(u, f64::from(slope), gap);
                    assert!(
                        (f64::from(*actual) - expected).abs() <= 0.12,
                        "slope{slope} gap{gap} u{u}: GPU{actual} reference{expected}"
                    );
                }
                assert!(row.windows(2).all(|v| v[0] >= v[1] - 0.02));
            }
        }
    });
}
