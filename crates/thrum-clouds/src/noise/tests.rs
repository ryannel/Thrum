use std::fmt::Write as _;
use thrum_cloud_model::{Density, Field, HeapedForm, Profile, Type, plume_edge_density};
use thrum_render::runtime::DeviceSite;
use thrum_test_support::readback::Readback;

use super::{Noise, SHAPE_SIZE, heaped_noise};

const SEED: u32 = 39;
const STRENGTH: f64 = 0.85;
const BASE: f64 = 1600.0;
/// Metres above the base at which the controlled responses are taken.
const HEIGHT: f64 = 140.0;

const FRAMES: [[f64; 2]; 4] = [
    [0.0, 0.0],
    [200.0, 0.0],
    [-14_400.0, -14_400.0],
    [400.0, -800.0],
];
const WIDTHS: [f64; 4] = [0.0, 12.0, 60.0, 180.0];
const POINTS: [[f64; 3]; 3] = [
    [335.701_768, 2100.0, 9_518.922_228],
    [-9142.6, 1640.0, -361.25],
    [16_694.6, 2829.25, 30_114.6],
];
const INPUTS: [(f64, f64); 6] = [
    (0.543_594, 0.213_718), // The mature core from the review.
    (0.06, 0.50),           // Only the thin fringe survives.
    (0.32, 0.23),
    (0.8, 0.0), // A zero threshold still uses the ordinary firm profile.
    (0.0, 0.23),
    (1.0, 0.85),
];

#[test]
fn heaped_material_is_invariant_to_sampling_origin_on_metal() {
    let Some(gpu) = thrum_test_support::open(
        "heaped material sampling origins",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let device = DeviceSite::untracked(gpu.device.clone());
    let noise = Noise::new(&device, SHAPE_SIZE, "heaped erosion origin witness");
    gpu.queue.submit([noise.prepare(&device, SEED, "shape")]);

    let weather = Profile {
        pitch: 4600.0,
        period: 1800.0,
        detail_mean: 0.5,
        erosion: 0.0,
        puff_fade: 300.0,
        puff_erosion: STRENGTH,
    };
    let kind = Type {
        base: BASE,
        depth: [1450.0, 3800.0],
        liquid_water: 0.00032,
        droplet_radius: 12e-6,
        deck: 0.0,
        profile: [0.25, 0.47],
    };
    for form in [HeapedForm::Puffs, HeapedForm::Plumes] {
        let plumes = form == HeapedForm::Plumes;
        let field = Field::new(SEED, weather, vec![kind; 2])
            .expect("seeded field")
            .with_heaped_form(form);
        let data = sample(&device, &gpu.queue, &noise, plumes);
        let mut widest_change: f32 = 0.0;
        let mut worst: f32 = 0.0;
        let mut base_mip_error: f64 = 0.0;
        let (thresholds, responses) = data.as_chunks::<{ WIDTHS.len() * FRAMES.len() }>();
        assert_eq!(thresholds.len(), POINTS.len());
        assert_eq!(responses.len(), INPUTS.len());
        for (point, head) in POINTS.into_iter().zip(thresholds) {
            // At footprint zero both paths use the full base noise. The GPU
            // stores UNorm8 texels and filters them at the device's precision.
            let expected = if plumes {
                field.plume_threshold(point, 0.0, BASE, Density::Full)
            } else {
                field.heaped_threshold(point, Density::Full)
            };
            base_mip_error = base_mip_error.max((f64::from(head[0]) - expected).abs());
            for same_width in head.as_chunks::<{ FRAMES.len() }>().0 {
                for value in same_width {
                    worst = worst.max((value - same_width[0]).abs());
                }
            }
            widest_change = widest_change.max((head[0] - head[head.len() - FRAMES.len()]).abs());
        }
        // Fractional lookups can differ by roundoff in the f32 local coordinates.
        assert!(worst < 0.0002, "plumes={plumes}: origin delta {worst}");
        assert!(
            base_mip_error < 0.006,
            "{form:?}: base-mip error {base_mip_error}"
        );
        if plumes {
            assert!(widest_change > 0.001, "probe must exercise different mips");
            for ((profile, threshold), actual) in INPUTS.into_iter().zip(responses) {
                let reference = plume_edge_density(profile, threshold, HEIGHT);
                eprintln!(
                    "profile={profile}, threshold={threshold}: headless={reference}, Metal={actual}"
                );
                assert!(
                    (reference - f64::from(*actual)).abs() < 0.000_002,
                    "profile {profile}, threshold {threshold}: {actual} vs {reference}"
                );
            }
        }
        eprintln!(
            "{form:?}: maximum origin delta={worst}, footprint delta={widest_change}, base-mip error={base_mip_error}"
        );
    }
}

fn sample(device: &DeviceSite, queue: &wgpu::Queue, noise: &Noise, plumes: bool) -> Vec<f32> {
    let mut source = format!(
        "{}\n{}\n{}",
        include_str!("../erosion.wgsl"),
        include_str!("../weather_volume/threshold.wgsl"),
        "
@group(0) @binding(0) var shape: texture_3d<f32>;
@group(0) @binding(1) var noise_sampler: sampler;
@group(0) @binding(2) var<storage, read_write> out_data: array<f32>;
@compute @workgroup_size(1) fn sample_points() {"
    );
    let mut count = 0;
    for [x, y, z] in POINTS {
        for width in WIDTHS {
            for frame @ [ox, oz] in FRAMES {
                let [a, b, c, d] = heaped_noise(frame, plumes);
                writeln!(
                    source,
                    "let p{count} = vec3({:.8}, {y:.8}, {:.8});
                     let phase{count} = vec4({a:.9}, {b:.9}, {c:.9}, {d:.9});",
                    x - ox,
                    z - oz
                )
                .expect("format sample");
                let read = format!("shape, noise_sampler, phase{count}, {STRENGTH}");
                let threshold = if plumes {
                    format!(
                        "plume_thresholds(p{count}, p{count}.y - {BASE:.1}, {read}, {width:.1}, true, vec2(0.0, 1.0)).x"
                    )
                } else {
                    format!("weather_threshold(p{count}, {read}, 0.5, true)")
                };
                writeln!(source, "out_data[{count}] = {threshold};").expect("format threshold");
                count += 1;
            }
        }
    }
    for (profile, threshold) in INPUTS {
        writeln!(
            source,
            "out_data[{count}] = weather_firm({profile:.12}, vec2({threshold:.12}, plume_base_share({HEIGHT:.1})));"
        )
        .expect("format controlled response");
        count += 1;
    }
    source.push('}');
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("heaped material point probes"),
        source: wgpu::ShaderSource::Wgsl(
            crate::weather_volume::key_shader(source, plumes, false).into(),
        ),
    });
    let pipeline = device.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("heaped material point probes"),
        layout: None,
        module: &module,
        entry_point: Some("sample_points"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let result = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("heaped thresholds and edge response"),
        size: 4 * count,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("heaped material witness bindings"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            noise.bind(0),
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&noise.sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: result.as_entire_binding(),
            },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bindings, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    let readback = Readback::buffer(device, &mut encoder, &result, ..);
    readback
        .wait(device, queue.submit([encoder.finish()]))
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(f32::from_le_bytes)
        .collect()
}
