use super::profile_occupancy;
use crate::weather_volume::{READ_SHADER, WeatherVolume, WeatherVolumeProfile, key_shader};
use std::{fmt::Write as _, time::Duration};
use thrum_cloud_model::{Density, Field, HeapedForm, Parameters, Profile, State, Type};
use thrum_render::{contribution::EffectTime, runtime::DeviceSite};
use thrum_test_support::readback::Readback;

#[test]
fn occupied_profile_bricks_include_interpolation_at_both_sides_of_a_face() {
    // A nonzero voxel exactly on the x/y/z centre planes can be seen
    // by the eight adjacent bricks. No others should be visited.
    let mut voxels = [0; 5_usize.pow(3)];
    voxels[(2 * 5 + 2) * 5 + 2] = 1;
    let mask = profile_occupancy(&voxels, 5);
    let bricks: Vec<_> = (0..64)
        .filter(|&bit| mask[bit / 32] & (1 << (bit % 32)) != 0)
        .collect();
    assert_eq!(bricks, [21, 22, 25, 26, 37, 38, 41, 42]);
}

// Bank centre, the clear corridor beside it, and the partial-depth shoulder
// across that corridor. The last coordinate was clear before the new lower rank.
const RAYS: [[f64; 2]; 3] = [
    [425.0, 10_325.0],
    [-2_325.0, 10_325.0],
    [-4_575.0, 10_325.0],
];

#[test]
fn conservative_index_keeps_world_rays_through_the_handover() {
    let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
        "world cloud rays through the near and far join",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let site = DeviceSite::untracked(device.clone());
    let (field, mut volume) = seeded_volume(&site);
    let parameters = Parameters {
        coverage: 0.5,
        kind: 1.0,
        wind: [0.0; 2],
        time_scale: 1.0,
    };
    let tagged = field.cell(0, 2, -1);
    let when = tagged.birth + 0.53 * tagged.life;
    let prepare = |p, tick| {
        let mut state = State::new(p, 1.0, 0)
            .expect("committed weather")
            .with_initial_time(when)
            .expect("seeded age");
        for i in 1..=tick {
            state.step(i, 1.0 / 120.0).expect("committed tick");
        }
        state
    };
    let state = prepare(parameters, 0);
    let cpu = |state: &State, [x, z]: [f64; 2]| {
        (0..192)
            .map(|i| {
                let y = 1600.0 + 20.0 * (f64::from(i) + 0.5);
                20.0 * field.density([x, y, z], state, Density::Uneroded, |_| None, 0.0)
            })
            .sum::<f64>()
    };
    let expected = RAYS.map(|ray| cpu(&state, ray));
    // Move the cache window around identical ray points. The last camera
    // crosses a 16 km far-index station as well as a weather-volume station.
    for (tick, shift, key) in [
        (0, 0.0, &state),
        (0, 500.0, &state),
        (0, 17_000.0, &state),
        (
            8,
            17_000.0,
            &prepare(
                Parameters {
                    coverage: 0.0,
                    ..parameters
                },
                8,
            ),
        ),
    ] {
        if shift > 0.0 {
            // With a held tick C04 does not move the windows. Explicitly
            // reseed the same key to obtain the independent cross-section.
            volume.invalidate();
        }
        let camera = [RAYS[0][0] + shift, RAYS[0][1]];
        volume
            .upload(
                &queue,
                EffectTime {
                    epoch: 1,
                    timeline: 1,
                    tick,
                    tick_duration: Duration::from_secs_f64(1.0 / 120.0),
                    alpha: 0.0,
                    display_phase: 0.0,
                    capture: false,
                },
                key,
                camera,
            )
            .expect("populate both keys");
        volume.upload_view(&queue, [0.0, 0.0]);
        let actual = ray_depths(&site, &queue, &volume);
        volume.submitted();
        assert_eq!(volume.keys().expect("published keys").0, tick);
        eprintln!(
            "shift={shift} m tick={tick} CPU tau={:?} GPU [integrated tau, skipped nonzero] = {actual:?}",
            RAYS.map(|p| cpu(key, p))
        );
        for (index, [tau, missed]) in actual.into_iter().enumerate() {
            assert_eq!(missed.to_bits(), 0.0_f32.to_bits());
            let reference = if tick == 8 { 0.0 } else { expected[index] };
            assert!((f64::from(tau) - reference).abs() <= 0.35_f64.max(reference * 0.18));
        }
    }
    assert!(expected[0] > 0.1);
    assert_eq!(expected[1].to_bits(), 0.0_f64.to_bits());
    assert!((0.10..2.0).contains(&expected[2]));
}

fn seeded_volume(site: &DeviceSite) -> (Field, WeatherVolume) {
    let model = Profile {
        pitch: 4600.0,
        period: 1800.0,
        detail_mean: 0.5,
        erosion: 0.0,
        puff_fade: 300.0,
        puff_erosion: 0.0,
    };
    let kind = Type {
        base: 1600.0,
        depth: [1450.0, 3800.0],
        liquid_water: 0.00032,
        droplet_radius: 12e-6,
        deck: 0.0,
        profile: [0.25, 0.47],
    };
    let field = Field::new(39, model, vec![kind; 2])
        .expect("field")
        .with_heaped_form(HeapedForm::Plumes);
    let profile = WeatherVolumeProfile {
        size: 12,
        voxels: vec![100.0],
        parts: [2, 1],
        key_interval: 4,
    };
    let mut volume = WeatherVolume::new_with_heaped_form(
        site,
        39,
        model,
        vec![kind; 2],
        profile,
        HeapedForm::Plumes,
    )
    .expect("shared weather");
    volume.rebuild(1, 1);
    (field, volume)
}

fn ray_depths(
    site: &DeviceSite,
    queue: &wgpu::Queue,
    volume: &WeatherVolume,
) -> [[f32; 2]; RAYS.len()] {
    let mut source = key_shader(READ_SHADER.to_owned(), true);
    source.push_str("const PROBES = array(");
    for [x, z] in RAYS {
        write!(source, "vec2({x:.1}, {z:.1}),").expect("ray coordinates");
    }
    source.push_str(");");
    source.push_str(
        r"
@group(0) @binding(0) var<storage, read> weather_profiles: array<u32>;
@group(0) @binding(1) var<storage, read> weather_volume: WeatherVolumeView;
@group(0) @binding(2) var<storage, read_write> results: array<vec2<f32>>;
@compute @workgroup_size(1)
fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
    var tau = 0.0;
    var missed = 0.0;
    for (var i = 0u; i < 192u; i++) {
        let p = vec3(PROBES[id.x].x, 1610.0 + 20.0 * f32(i), PROBES[id.x].y);
        let near = weather_heaped(p, vec2(0.0));
        let density = near.x + (1.0 - near.y) * weather_far_heaped(p, 10.0, vec2(0.0));
        tau += density * 20.0;
        if density > 0.0 && weather_ray_interval(p, vec3(0.0, 1.0, 0.0), 0.0).x > 0.0 {
            missed += 1.0;
        }
    }
    results[id.x] = vec2(tau, missed);
}
",
    );
    let shader = site.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shared air-frame ray probe"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline = site.compute(&wgpu::ComputePipelineDescriptor {
        label: Some("shared air-frame ray probe"),
        layout: None,
        module: &shader,
        entry_point: Some("probe"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let result = site.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ray depth and skip witness"),
        size: size_of::<[[f32; 2]; RAYS.len()]>() as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let [profile, data] = volume.read_entries(0, 1);
    let group = site.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shared air-frame ray probe"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            profile,
            data,
            wgpu::BindGroupEntry {
                binding: 2,
                resource: result.as_entire_binding(),
            },
        ],
    });
    let mut encoder = site.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        volume.encode(&mut pass);
    }
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(u32::try_from(RAYS.len()).expect("ray count"), 1, 1);
    }
    let read = Readback::buffer(site, &mut encoder, &result, ..);
    bytemuck::pod_read_unaligned(&read.wait(site, queue.submit([encoder.finish()])))
}
