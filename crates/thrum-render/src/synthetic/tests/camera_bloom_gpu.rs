//! POST-PROCESS WP1 on Metal: camera chain absence (creation counters and byte identity
//! on TAAU and MetalFX, SDR and EDR), bloom energy conservation, uniform-grey invariance,
//! linear intensity scaling outside the highlight, resize, replaced device, and discarded frame.

use std::collections::BTreeSet;

use super::*;
use crate::capabilities::{CameraChainRequest, CameraEffects, DeviceProfile, Recipe};
use crate::graph::{
    Access, AccessKind, FrameGraph, GraphTextures, PassBody, PassScope, PipelineKey,
    ResourceDescriptor, ResourceScope, TextureKind,
};
use crate::pass_key::PassKey;
use crate::present::{SurfacePresenter, SurfaceProfile};
use crate::synthetic::camera_bloom::{BloomPipelines, BloomResources, BloomTarget, Glow};
use crate::test_device::Opened;
use wgpu::util::DeviceExt;

const EXTENT: u32 = 64;
const TEST_GRID: u32 = 128;
/// Relative tolerance for summed-light energy conservation across the 6-level fp16 pyramid.
const ENERGY_REL_TOL: f64 = 0.02;
/// Relative tolerance for doubling intensity doubling light outside the bright texel.
const DOUBLE_REL_TOL: f64 = 0.01;
/// Absolute per-channel tolerance for uniform grey invariance in fp16.
const UNIFORM_ABS_TOL: f32 = 0.002;

pub(crate) fn verify() {
    off_creates_nothing_and_matches_bytes_on_taau_and_metalfx_sdr_and_edr();
    bloom_spreads_bright_texel_conserves_energy_preserves_uniform_grey_and_doubles_outside_light();
    resize_replaced_device_and_discarded_frame();
}

fn open_metal(name: &str, profile: DeviceProfile) -> Option<Opened> {
    crate::test_device::open(
        name,
        Some(wgpu::Backend::Metal),
        profile,
        &support::NO_FEATURES,
    )
}

fn bright_scene(reconstruction: Reconstruction, bloom: bool, intensity: f32) -> SyntheticScene {
    let mut scene = SyntheticScene::grid(2).unwrap();
    let base_view = SyntheticView::perspective(
        [0.0, 0.5, 4.0],
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        0.9,
        1.0,
        0.1,
        50.0,
    )
    .unwrap()
    .with_temporal_inputs(reconstruction != Reconstruction::Off)
    .with_camera_effects(
        CameraEffects::default()
            .with_bloom_intensity(intensity)
            .unwrap(),
    )
    .unwrap();
    scene.view = match reconstruction {
        Reconstruction::MetalFx => base_view.with_metalfx(),
        Reconstruction::Taau => base_view.with_reconstruction(true),
        Reconstruction::Off | Reconstruction::Reference => base_view,
    };
    scene.materials = vec![
        // Dark matte backdrop
        MaterialRecord {
            base_rgba: [0.05, 0.05, 0.06, 1.0],
            ..Default::default()
        },
        // Hot warm emissive cube that triggers strong bloom
        MaterialRecord {
            base_rgba: [0.0, 0.0, 0.0, 1.0],
            emissive_cutoff: [40.0, 18.0, 4.0, 0.0],
            ..Default::default()
        },
    ];
    let mut back = InstanceRecord::identity(0, 0);
    back.current[0][0] = 4.0;
    back.current[1][1] = 4.0;
    back.current[2][2] = 0.1;
    back.current[3][2] = -1.5;
    back.normal[0][0] = 0.25;
    back.normal[1][1] = 0.25;
    back.normal[2][2] = 10.0;
    back.previous = back.current;

    let mut lamp = InstanceRecord::identity(1, 1);
    lamp.current[0][0] = 0.25;
    lamp.current[1][1] = 0.25;
    lamp.current[2][2] = 0.25;
    lamp.normal[0][0] = 4.0;
    lamp.normal[1][1] = 4.0;
    lamp.normal[2][2] = 4.0;
    lamp.previous = lamp.current;

    scene.instances = vec![back, lamp];
    scene.camera_chain = if bloom {
        CameraChainRequest::NONE.with_bloom()
    } else {
        CameraChainRequest::NONE
    };
    scene
}

fn dim_light() -> FrameLighting {
    FrameLighting::Photometric(PhotometricEnvironment {
        toward_sun: [0.4, 0.6, 0.7],
        sun_lux: 0.5,
        sun_colour: [1.0; 3],
        ambient_lux: [0.05; 3],
        background_radiance: [0.0; 3],
    })
}

fn draw_sdr(
    gpu: &Opened,
    prepared: &mut PreparedSynthetic,
    target: &mut OffscreenTarget,
    scene: &SyntheticScene,
) -> Vec<u8> {
    let generation = gpu.capabilities.generation();
    prepared
        .update_frame(&gpu.queue, target, scene, dim_light(), 0.0)
        .unwrap();
    let mut readback = target.readback(&gpu.device);
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let native = target.reserve_native(&scene.view).unwrap();
    let mut segments = Vec::new();
    prepared
        .encode_contributed(
            &mut encoder,
            generation,
            target,
            None,
            Some(&mut readback),
            None,
            native.as_ref(),
            &mut segments,
            None,
        )
        .unwrap();
    segments.push(encoder.finish());
    let submission = gpu.queue.submit(segments);
    prepared.commit_frame();
    gpu.device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(std::time::Duration::from_secs(10)),
        })
        .unwrap();
    readback.try_collect(generation).unwrap().unwrap()
}

fn draw_edr(
    gpu: &Opened,
    prepared: &mut PreparedSynthetic,
    target: &mut OffscreenTarget,
    scene: &SyntheticScene,
) -> Vec<u8> {
    let generation = gpu.capabilities.generation();
    let [width, height] = target.extent();
    let profile = SurfaceProfile {
        extent: [width, height],
        format: wgpu::TextureFormat::Rgba16Float,
    };
    let presenter = pollster::block_on(SurfacePresenter::prepare(
        &gpu.capabilities,
        [width, height],
        profile,
    ))
    .unwrap();
    target.bind_surface_graph(prepared, profile).unwrap();
    let binding = presenter.bind_target(&gpu.device, target).unwrap();
    let surface_tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("camera bloom EDR test surface"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let surface_view = surface_tex.create_view(&wgpu::TextureViewDescriptor::default());
    prepared
        .update_frame(&gpu.queue, target, scene, dim_light(), 0.0)
        .unwrap();
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let native = target.reserve_native(&scene.view).unwrap();
    let mut segments = Vec::new();
    prepared
        .encode_contributed(
            &mut encoder,
            generation,
            target,
            None,
            None,
            None,
            native.as_ref(),
            &mut segments,
            None,
        )
        .unwrap();
    prepared
        .encode_surface(
            target,
            &mut encoder,
            (&presenter, &binding, &surface_view, [width, height]),
            None,
            false,
            false,
            None,
        )
        .unwrap();
    let bytes = readback_rgba16f(&gpu.device, &gpu.queue, segments, encoder, &surface_tex);
    prepared.commit_frame();
    bytes
}

fn readback_rgba16f(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    mut segments: Vec<wgpu::CommandBuffer>,
    mut encoder: wgpu::CommandEncoder,
    texture: &wgpu::Texture,
) -> Vec<u8> {
    let readback = thrum_test_support::readback::Readback::texture(
        device,
        &mut encoder,
        texture,
        thrum_test_support::readback::Mip::level(0),
        ..,
    );
    segments.push(encoder.finish());
    let submission = queue.submit(segments);
    readback.wait(device, submission)
}

fn off_creates_nothing_and_matches_bytes_on_taau_and_metalfx_sdr_and_edr() {
    use thrum_test_support::creation_trace::{Creations, with_default};

    let Some(gpu) = open_metal(
        "camera_bloom_gpu_absent_and_identity",
        DeviceProfile::Native,
    ) else {
        return;
    };

    for reconstruction in [Reconstruction::Taau, Reconstruction::MetalFx] {
        let off_scene = bright_scene(reconstruction, false, 0.0);
        let on_zero_scene = bright_scene(reconstruction, true, 0.0);

        let bloom_pipelines = || -> u64 {
            gpu.capabilities
                .site()
                .ledger()
                .report()
                .named_pipelines
                .iter()
                .filter(|(label, _)| label.contains("bloom"))
                .map(|(_, &count)| count)
                .sum()
        };
        let bloom_before_off = bloom_pipelines();
        let off_trace = Creations::default();
        let (mut off_prepared, mut off_target) = with_default(&off_trace.dispatch(), || {
            let prepared = pollster::block_on(PreparedSynthetic::prepare_with_capabilities(
                &gpu.capabilities,
                &gpu.queue,
                &off_scene,
                dim_light(),
                1.0,
            ))
            .unwrap();
            let target = OffscreenTarget::with_capture_source(
                &gpu.device,
                &prepared,
                EXTENT,
                EXTENT,
                CaptureSource::Sdr,
            )
            .unwrap();
            (prepared, target)
        });
        let off_events: Vec<String> = off_trace
            .on(std::thread::current().id())
            .into_iter()
            .map(ToString::to_string)
            .collect();

        // Off scene creates no bloom pass, texture, or pipeline.
        assert!(off_prepared.bloom.is_none());
        assert!(off_target.bloom.is_none());
        assert_eq!(
            bloom_pipelines(),
            bloom_before_off,
            "off scene must create no bloom pipelines on {reconstruction:?}"
        );
        let off_bloom_passes = off_target
            .day_graphs
            .scene
            .plan()
            .pass_bindings()
            .filter(|(_, p)| matches!(p.key, Some(PassKey::CameraBloom(_))))
            .count();
        assert_eq!(
            off_bloom_passes, 0,
            "off scene must declare zero bloom passes"
        );

        let on_trace = Creations::default();
        let (mut on_prepared, mut on_target) = with_default(&on_trace.dispatch(), || {
            let prepared = pollster::block_on(PreparedSynthetic::prepare_with_capabilities(
                &gpu.capabilities,
                &gpu.queue,
                &on_zero_scene,
                dim_light(),
                1.0,
            ))
            .unwrap();
            let target = OffscreenTarget::with_capture_source(
                &gpu.device,
                &prepared,
                EXTENT,
                EXTENT,
                CaptureSource::Sdr,
            )
            .unwrap();
            (prepared, target)
        });
        let on_events: Vec<String> = on_trace
            .on(std::thread::current().id())
            .into_iter()
            .map(ToString::to_string)
            .collect();

        assert!(on_prepared.bloom.is_some());
        assert!(on_target.bloom.is_some());
        for kind in ["Device::create_texture", "Device::create_bind_group"] {
            let off_n = off_events.iter().filter(|e| e.starts_with(kind)).count();
            let on_n = on_events.iter().filter(|e| e.starts_with(kind)).count();
            assert!(
                on_n > off_n,
                "{reconstruction:?} {kind}: expected on ({on_n}) > off ({off_n})"
            );
        }
        let report = gpu.capabilities.site().ledger().report();
        for label in ["camera bloom downsample", "camera bloom upsample"] {
            assert!(
                report.named_pipelines.get(label).copied().unwrap_or(0) >= 1,
                "expected DeviceSite pipeline '{label}' to be created when bloom is on"
            );
        }

        // Byte-for-byte identity on SDR surface (off vs bloom-at-0.0).
        let off_sdr = draw_sdr(&gpu, &mut off_prepared, &mut off_target, &off_scene);
        let on_zero_sdr = draw_sdr(&gpu, &mut on_prepared, &mut on_target, &on_zero_scene);
        assert_eq!(
            off_sdr, on_zero_sdr,
            "SDR output must be byte-identical on {reconstruction:?}"
        );

        // Byte-for-byte identity on EDR surface (off vs bloom-at-0.0).
        let off_edr = draw_edr(&gpu, &mut off_prepared, &mut off_target, &off_scene);
        let on_zero_edr = draw_edr(&gpu, &mut on_prepared, &mut on_target, &on_zero_scene);
        assert_eq!(
            off_edr, on_zero_edr,
            "EDR output must be byte-identical on {reconstruction:?}"
        );
    }
}

/// The picture with its glow as the display pass reads it, before any tone.
fn with_glow(
    gpu: &Opened,
    encoder: &mut wgpu::CommandEncoder,
    input: &wgpu::Texture,
    glow: Glow<'_>,
) -> wgpu::Texture {
    use crate::shaders::wgsl;
    let device = &gpu.device;
    let source = [
        wgsl!("synthetic/camera_bloom/source.wgsl"),
        wgsl!("synthetic/display/glow.wgsl"),
        "@group(0) @binding(0) var scene: texture_2d<f32>;
        @vertex fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
            return vec4(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
        }
        @fragment fn fragment(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
            let colour = textureLoad(scene, vec2<i32>(at.xy), 0).rgb;
            return vec4(picture_glow(colour, at.xy / vec2<f32>(textureDimensions(scene))), 1.0);
        }",
    ]
    .concat();
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let mut layout = vec![crate::binding::texture(
        0,
        wgpu::ShaderStages::FRAGMENT,
        wgpu::TextureSampleType::Float { filterable: false },
        wgpu::TextureViewDimension::D2,
    )];
    layout.extend(Glow::layout(5));
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &layout,
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vertex"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fragment"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(SCENE_FORMAT.into())],
        }),
        multiview_mask: None,
        cache: None,
    });
    let scene = input.create_view(&wgpu::TextureViewDescriptor::default());
    let mut entries = vec![wgpu::BindGroupEntry {
        binding: 0,
        resource: wgpu::BindingResource::TextureView(&scene),
    }];
    entries.extend(glow.entries(5));
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &layout,
        entries: &entries,
    });
    let output = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("camera bloom test picture"),
        size: input.size(),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: SCENE_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = output.create_view(&wgpu::TextureViewDescriptor::default());
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations::default(),
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(&pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..1);
    drop(pass);
    output
}

fn run_bloom_standalone(gpu: &Opened, input_pixels: &[[f32; 4]], intensity: f32) -> Vec<[f32; 4]> {
    let w = TEST_GRID;
    let h = TEST_GRID;
    let generation = gpu.capabilities.generation();
    let half_data: Vec<u16> = input_pixels
        .iter()
        .flat_map(|px| px.map(|v| half::f16::from_f32(v).to_bits()))
        .collect();
    let input_tex = gpu.device.create_texture_with_data(
        &gpu.queue,
        &wgpu::TextureDescriptor {
            label: Some("camera bloom standalone input"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SCENE_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(&half_data),
    );
    let input_view = input_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let pipelines = BloomPipelines::new(gpu.capabilities.site());
    let base_key = PipelineKey {
        device_generation: generation,
        revision: 1,
        role: 0,
    };
    let mut graph = FrameGraph::default();
    let mut keys = BTreeSet::new();
    let input_id = graph
        .resource(
            ResourceDescriptor::Texture {
                dimension: TextureKind::D2,
                width: w,
                height: h,
                layers: 1,
                mips: 1,
                samples: 1,
                format: SCENE_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            },
            ResourceScope::Imported { initialized: true },
        )
        .unwrap();
    let dummy_producer = graph.declare(
        PassKey::ContributionUpload,
        PassBody {
            scope: PassScope::View(1),
            pipeline: None,
            accesses: vec![Access::new(input_id.clone(), 0..1, AccessKind::CopyWrite)],
            external_side_effect: false,
        },
    );
    let resources = BloomResources::append_graph(
        &mut graph,
        &mut keys,
        base_key,
        &input_id,
        dummy_producer,
        [w, h],
    )
    .unwrap();
    let shown = graph.declare(
        PassKey::Readback,
        PassBody {
            scope: PassScope::View(1),
            pipeline: None,
            accesses: vec![Access::new(
                resources.mips[0].clone(),
                0..1,
                AccessKind::SampledRead,
            )],
            external_side_effect: true,
        },
    );
    graph
        .select_producer(resources.last, shown, &resources.mips[0])
        .unwrap();
    let compiled = graph.compile(generation, &keys).unwrap();
    let textures = GraphTextures::new(&gpu.device, &compiled, Recipe::Portable);
    let target = BloomTarget::new(
        &gpu.device,
        &pipelines,
        &textures,
        &resources,
        &input_view,
        intensity,
    )
    .unwrap();

    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    for (_, pass) in compiled.pass_bindings() {
        if let Some(PassKey::CameraBloom(stage)) = pass.key {
            target
                .encode(
                    &pipelines,
                    &resources,
                    stage,
                    &mut encoder,
                    generation,
                    pass,
                    None,
                )
                .unwrap();
        }
    }
    let out_tex = with_glow(gpu, &mut encoder, &input_tex, target.glow());
    let raw = readback_rgba16f(&gpu.device, &gpu.queue, Vec::new(), encoder, &out_tex);
    let words: &[u16] = bytemuck::cast_slice(&raw);
    words
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| [0, 1, 2, 3].map(|i| half::f16::from_bits(c[i]).to_f32()))
        .collect()
}

fn bloom_spreads_bright_texel_conserves_energy_preserves_uniform_grey_and_doubles_outside_light() {
    let Some(gpu) = open_metal("camera_bloom_gpu_physics", DeviceProfile::Portable) else {
        return;
    };
    let n = (TEST_GRID * TEST_GRID) as usize;
    let cx = (TEST_GRID / 2) as usize;
    let cy = (TEST_GRID / 2) as usize;
    let center_idx = cy * TEST_GRID as usize + cx;

    // 1. One bright texel on black.
    let mut impulse = vec![[0.0, 0.0, 0.0, 1.0]; n];
    let peak = [64.0_f32, 32.0, 16.0, 1.0];
    impulse[center_idx] = peak;

    let out_25 = run_bloom_standalone(&gpu, &impulse, 0.25);
    let out_50 = run_bloom_standalone(&gpu, &impulse, 0.50);

    // Neighbours receive soft glow in the highlight's own colour.
    for (dx, dy) in [(1, 0), (0, 1), (4, 0), (0, 4)] {
        let px = out_25[(cy + dy) * TEST_GRID as usize + (cx + dx)];
        assert!(
            px[0] > px[1] && px[1] > px[2] && px[2] > 0.0,
            "neighbour ({dx},{dy}) should glow in highlight colour, got {px:?}"
        );
    }

    // Summed light is conserved within ENERGY_REL_TOL.
    let sum_rgb = |pixels: &[[f32; 4]], skip_center: bool| -> [f64; 3] {
        let mut s = [0.0_f64; 3];
        for (i, px) in pixels.iter().enumerate() {
            if skip_center && i == center_idx {
                continue;
            }
            for c in 0..3 {
                s[c] += f64::from(px[c]);
            }
        }
        s
    };
    let total_25 = sum_rgb(&out_25, false);
    for c in 0..3 {
        let expected = f64::from(peak[c]);
        let rel_err = (total_25[c] - expected).abs() / expected;
        assert!(
            rel_err <= ENERGY_REL_TOL,
            "channel {c} summed light {:.4} vs input {:.4} (rel_err {:.4} > {ENERGY_REL_TOL})",
            total_25[c],
            expected,
            rel_err
        );
    }

    // Doubling intensity doubles light outside the bright texel.
    let outside_25 = sum_rgb(&out_25, true);
    let outside_50 = sum_rgb(&out_50, true);
    for c in 0..3 {
        let ratio = outside_50[c] / outside_25[c];
        assert!(
            (ratio - 2.0).abs() <= DOUBLE_REL_TOL * 2.0,
            "channel {c} outside-texel ratio {ratio:.4} expected ~2.0"
        );
    }

    // 2. Uniform grey image is unchanged within UNIFORM_ABS_TOL.
    let grey = vec![[0.5, 0.5, 0.5, 1.0]; n];
    let out_grey = run_bloom_standalone(&gpu, &grey, 0.25);
    let max_diff = out_grey
        .iter()
        .flat_map(|px| px[..3].iter().map(|v| (v - 0.5).abs()))
        .fold(0.0_f32, f32::max);
    assert!(
        max_diff <= UNIFORM_ABS_TOL,
        "uniform grey max deviation {max_diff} > {UNIFORM_ABS_TOL}"
    );

    very_bright_sources_glow_softly(&gpu);
}

/// A highlight's glow is strongest beside it and falls all the way out, a Sun's disc at the
/// storage maximum gives a glow that has fallen below white 24 texels out, and a highlight's
/// glow follows only weakly how far above white its samples land.
fn very_bright_sources_glow_softly(gpu: &Opened) {
    let grid = TEST_GRID as usize;
    let centre = grid / 2;
    let lit = |peak: f32, radius_squared: usize| {
        let mut pixels = vec![[0.0, 0.0, 0.0, 1.0]; grid * grid];
        for y in 0..grid {
            for x in 0..grid {
                if x.abs_diff(centre).pow(2) + y.abs_diff(centre).pow(2) <= radius_squared {
                    pixels[y * grid + x] = [peak, peak, peak, 1.0];
                }
            }
        }
        run_bloom_standalone(gpu, &pixels, 0.05)
    };
    let at = |pixels: &[[f32; 4]], distance: usize| pixels[centre * grid + centre + distance][0];

    // A wide, even haze would leave the far samples as bright as the near ones.
    let highlight = lit(64.0, 16);
    let glow = [6, 10, 16, 28, 48].map(|distance| at(&highlight, distance));
    assert!(
        glow.windows(2).all(|pair| pair[0] > pair[1]) && glow[0] > 20.0 * glow[4],
        "the glow must fall away from the highlight: {glow:?}"
    );

    // Four texels across: a larger disc would light the whole of this small picture.
    let sun = lit(65_504.0, 4);
    let (near, far) = (at(&sun, 8), at(&sun, 24));
    assert!(
        near > far && far > 0.0 && far < 1.0,
        "the Sun's glow must fall below white: {near} at 8 texels, {far} at 24"
    );

    let (brighter, dimmer) = (at(&lit(65_504.0, 0), 5), at(&lit(4_000.0, 0), 5));
    assert!(
        brighter < dimmer * 2.0,
        "a sixteen times brighter sample must not multiply the glow: {dimmer} to {brighter}"
    );
}

fn resize_replaced_device_and_discarded_frame() {
    let Some(gpu1) = open_metal("camera_bloom_gpu_lifecycle_1", DeviceProfile::Portable) else {
        return;
    };
    let scene_bloom = bright_scene(Reconstruction::Taau, true, 0.20);
    let scene_zero = bright_scene(Reconstruction::Taau, true, 0.0);
    let scene_high = bright_scene(Reconstruction::Taau, true, 0.50);

    let mut prepared = pollster::block_on(PreparedSynthetic::prepare_with_capabilities(
        &gpu1.capabilities,
        &gpu1.queue,
        &scene_bloom,
        dim_light(),
        1.0,
    ))
    .unwrap();
    let mut target = OffscreenTarget::with_capture_source(
        &gpu1.device,
        &prepared,
        EXTENT,
        EXTENT,
        CaptureSource::Sdr,
    )
    .unwrap();
    let img_zero = draw_sdr(&gpu1, &mut prepared, &mut target, &scene_zero);
    let img_bloom = draw_sdr(&gpu1, &mut prepared, &mut target, &scene_bloom);
    assert_ne!(img_zero, img_bloom, "bloom must alter bright-cube picture");

    // Resize: rebuild target at 96 x 64 from same PreparedSynthetic.
    let mut resized =
        OffscreenTarget::with_capture_source(&gpu1.device, &prepared, 96, 64, CaptureSource::Sdr)
            .unwrap();
    let resized_zero = draw_sdr(&gpu1, &mut prepared, &mut resized, &scene_zero);
    let resized_bloom = draw_sdr(&gpu1, &mut prepared, &mut resized, &scene_bloom);
    assert_ne!(resized_zero, resized_bloom, "bloom must work after resize");

    // Discarded frame: prepare with high bloom, do NOT submit, then submit with zero bloom.
    // Compare against a clean twin at the exact same TAAU jitter phase.
    let mut clean_prepared = pollster::block_on(PreparedSynthetic::prepare_with_capabilities(
        &gpu1.capabilities,
        &gpu1.queue,
        &scene_bloom,
        dim_light(),
        1.0,
    ))
    .unwrap();
    let mut clean_target = OffscreenTarget::with_capture_source(
        &gpu1.device,
        &clean_prepared,
        96,
        64,
        CaptureSource::Sdr,
    )
    .unwrap();
    let mut discard_prepared = pollster::block_on(PreparedSynthetic::prepare_with_capabilities(
        &gpu1.capabilities,
        &gpu1.queue,
        &scene_bloom,
        dim_light(),
        1.0,
    ))
    .unwrap();
    let mut discard_target = OffscreenTarget::with_capture_source(
        &gpu1.device,
        &discard_prepared,
        96,
        64,
        CaptureSource::Sdr,
    )
    .unwrap();
    discard_prepared
        .update_frame(
            &gpu1.queue,
            &mut discard_target,
            &scene_high,
            dim_light(),
            0.0,
        )
        .unwrap();
    let clean_after = draw_sdr(&gpu1, &mut clean_prepared, &mut clean_target, &scene_zero);
    let after_discard = draw_sdr(
        &gpu1,
        &mut discard_prepared,
        &mut discard_target,
        &scene_zero,
    );
    assert_eq!(
        clean_after, after_discard,
        "discarded frame must leave nothing behind"
    );

    // Replaced device: fresh device rebuilds bloom before the first ready frame.
    let Some(gpu2) = open_metal("camera_bloom_gpu_lifecycle_2", DeviceProfile::Portable) else {
        return;
    };
    let mut prepared2 = pollster::block_on(PreparedSynthetic::prepare_with_capabilities(
        &gpu2.capabilities,
        &gpu2.queue,
        &scene_bloom,
        dim_light(),
        1.0,
    ))
    .unwrap();
    let mut target2 = OffscreenTarget::with_capture_source(
        &gpu2.device,
        &prepared2,
        EXTENT,
        EXTENT,
        CaptureSource::Sdr,
    )
    .unwrap();
    let gen2_bloom = draw_sdr(&gpu2, &mut prepared2, &mut target2, &scene_bloom);
    let gen2_zero = draw_sdr(&gpu2, &mut prepared2, &mut target2, &scene_zero);
    assert_ne!(
        gen2_bloom, gen2_zero,
        "replaced device must rebuild bloom before first ready frame"
    );
}
