use super::super::*;
use wgpu::util::DeviceExt;

fn depth_probe_source() -> String {
    format!(
        "{}\n{}",
        crate::shaders::wgsl!("synthetic/taau.wgsl"),
        include_str!("depth_probe.wgsl")
    )
}

#[test]
fn taau_shaders_validate() {
    for source in [
        crate::shaders::wgsl!("synthetic/taau.wgsl").to_owned(),
        crate::shaders::Shader::VolumeReconstruction
            .source()
            .into_owned(),
        crate::shaders::wgsl!("synthetic/reference.wgsl").to_owned(),
        depth_probe_source(),
    ] {
        let module = wgpu::naga::front::wgsl::parse_str(&source).expect("WGSL");
        wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .expect("valid temporal shader");
    }
}

fn depth_probe_pipeline(device: &wgpu::Device) -> wgpu::ComputePipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("production TAAU depth helper probe"),
        source: wgpu::ShaderSource::Wgsl(depth_probe_source().into()),
    });
    let mut entries: Vec<_> = [0, 5]
        .into_iter()
        .map(|binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        })
        .collect();
    entries.push(crate::binding::sampler(
        13,
        wgpu::ShaderStages::COMPUTE,
        wgpu::SamplerBindingType::NonFiltering,
    ));
    entries.extend(
        [14, 15]
            .into_iter()
            .map(|binding| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage {
                        read_only: binding == 15,
                    },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }),
    );
    let bindings = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &entries,
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&bindings)],
        immediate_size: 0,
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: Some(&layout),
        module: &shader,
        entry_point: Some("probe_depth"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

fn depth_probe_texture(device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: 2,
            height: 10,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

#[test]
fn taau_depth_reprojection_rejects_mixed_surfaces_on_metal() {
    let Some(crate::test_device::Opened {
        gpu, device, queue, ..
    }) = crate::test_device::open(
        "taau_depth_reprojection_rejects_mixed_surfaces_on_metal",
        Some(wgpu::Backend::Metal),
        crate::capabilities::DeviceProfile::Portable,
        &tests::support::NO_FEATURES,
    )
    else {
        return;
    };
    pollster::block_on(async {
        let adapter = gpu.adapter;
        let pipeline = depth_probe_pipeline(&device);
        // Independent scene model: reciprocal view depth is the affine plane
        // 0.031*x + 0.019*y + 0.12. Evaluate the requested ray directly.
        let expected = 1.0 / (0.031 * 0.31 + 0.019 * 0.73 + 0.12);
        let cases: [[f32; 4]; 5] = [
            [expected, 0.31, 0.73, 0.0],
            [8.0, 0.5, 0.5, 0.0],
            [0.0, 0.5, 0.5, 1.0],
            [12.0, 0.5, 0.5, 0.0],
            [12.0, 0.5, 0.5, 0.0],
        ];
        let depths: [f32; 20] = [
            1.0 / 0.12,
            1.0 / (0.12 + 0.031),
            1.0 / (0.12 + 0.019),
            1.0 / (0.12 + 0.031 + 0.019),
            4.0,
            4.0,
            12.0,
            12.0, // Foreground/background discontinuity.
            0.0,
            0.0,
            0.0,
            0.0, // Sky.
            0.0,
            0.0,
            12.0,
            12.0, // Sky/geometry boundary.
            4.0,
            4.0,
            12.0,
            12.0, // Only half the footprint supports the requested surface.
        ];
        let colour = depth_probe_texture(&device, wgpu::TextureFormat::Rgba16Float);
        let depth = depth_probe_texture(&device, wgpu::TextureFormat::R32Float);
        queue.write_texture(
            depth.as_image_copy(),
            &depths
                .iter()
                .flat_map(|value| value.to_le_bytes())
                .collect::<Vec<_>>(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(8),
                rows_per_image: Some(10),
            },
            depth.size(),
        );
        let inputs = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: &cases
                .iter()
                .flatten()
                .flat_map(|value| value.to_le_bytes())
                .collect::<Vec<_>>(),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let output = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 400,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let single = device.create_sampler(&wgpu::SamplerDescriptor::default());
        let colour_view = colour.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&colour_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 13,
                    resource: wgpu::BindingResource::Sampler(&single),
                },
                wgpu::BindGroupEntry {
                    binding: 14,
                    resource: output.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 15,
                    resource: inputs.as_entire_binding(),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(5, 1, 1);
        }
        let readback =
            thrum_test_support::readback::Readback::buffer(&device, &mut encoder, &output, ..400);
        let submission = queue.submit([encoder.finish()]);
        let mapped = readback.wait(&device, submission);
        let values: Vec<[f32; 4]> = mapped
            .as_chunks::<16>()
            .0
            .iter()
            .map(|row| {
                std::array::from_fn(|i| {
                    f32::from_le_bytes(row[i * 4..i * 4 + 4].try_into().unwrap())
                })
            })
            .collect();
        eprintln!(
            "depth probe adapter={:?}; samples={values:?}",
            adapter.get_info()
        );
        let (values, skyline) = values.split_at(15);
        check_skyline(skyline);
        let (values, highlights) = values.split_at(10);
        check_highlights(highlights);
        assert!((values[0][2] - expected).abs() < 0.00002);
        assert_eq!(
            values
                .iter()
                .step_by(2)
                .map(|row| row[3].to_bits())
                .collect::<Vec<_>>(),
            [1.0_f32, 0.0, 1.0, 0.0, 0.5].map(f32::to_bits),
            "accept plane and sky, reject unrelated surfaces, retain partial footprint support"
        );
        assert_eq!(
            values[3][0].to_bits(),
            1.0_f32.to_bits(),
            "old range control accepts stale foreground"
        );
        assert_eq!(
            values[9][0].to_bits(),
            1.0_f32.to_bits(),
            "old range fully accepts a mixed footprint"
        );
        for row in values.iter().skip(1).step_by(2) {
            assert!(
                (row[1] - row[2]).abs() < 0.000_002,
                "analytic quadratic history field"
            );
            assert!(
                (row[3] - row[2]).abs() > 0.1,
                "bilinear blur control must fail"
            );
        }
    });
}

fn check_skyline(samples: &[[f32; 4]]) {
    assert_eq!(samples.len(), 10);
    let (skyline, moving) = samples.split_at(5);
    for (tap, spatial) in moving.iter().zip([0.0, 0.25, 0.5, 0.75, 1.0]) {
        // Two different spatial coverages, with one occupied raster tap
        // in two. The first coverage must survive the half-float store.
        let recent = f32::midpoint(spatial, 0.25);
        let t = 2.0_f32 / 7.;
        let expected = recent + (0.5 - recent) * t * t * (3. - 2. * t);
        assert!((tap[1] - expected).abs() < 1e-5, "moving fraction {tap:?}");
        assert_eq!(
            [tap[0], tap[2], tap[3]].map(f32::to_bits),
            [spatial, 256.0, 9.0].map(f32::to_bits),
            "moving edge, reset and recovery of the held mask"
        );
    }
    for (tap, covered) in skyline.iter().zip([0.0, 1.0, 11.0, 31.0, 32.0]) {
        assert_eq!(
            tap.map(f32::to_bits),
            [covered / 32.0, 0.0, 2.0, 1.0].map(f32::to_bits),
            "held skyline over three jitter cycles and a motion reset"
        );
    }
}

fn check_highlights(samples: &[[f32; 4]]) {
    let centre = [0.125_f32, 0.25, 0.5].map(f32::to_bits);
    for sample in &samples[..2] {
        assert!(
            sample[3].abs() < f32::EPSILON,
            "negative lobe must cancel red in the control"
        );
        assert_eq!(sample.map(f32::to_bits)[..3], centre, "keep the source hue");
    }
    assert!(
        samples[2][0].abs() < f32::EPSILON,
        "a real black channel belongs to the support"
    );
    assert!(samples[3][0] > 0.0 && samples[3][0] < 0.125);
    for sample in &samples[2..] {
        assert_eq!(
            sample[0].to_bits(),
            sample[3].to_bits(),
            "keep supported spatial samples"
        );
    }
}

#[test]
fn taau_prepares_and_resets_on_real_metal() {
    let Some(crate::test_device::Opened { device, queue, .. }) = crate::test_device::open(
        "taau_prepares_and_resets_on_real_metal",
        Some(wgpu::Backend::Metal),
        crate::capabilities::DeviceProfile::Portable,
        &tests::support::NO_FEATURES,
    ) else {
        return;
    };
    pollster::block_on(async {
        let mut scene = SyntheticScene::grid(4).unwrap();
        scene.view = scene
            .view
            .with_jitter_sequence(0, [64, 64])
            .with_reconstruction(true);
        let mut prepared = PreparedSynthetic::prepare(&device, &queue, 41, &scene)
            .await
            .unwrap();
        let mut targets: Vec<_> = (0..2)
            .map(|_| OffscreenTarget::new(&device, &prepared, 64, 64).unwrap())
            .collect();
        let (first, second) = targets.split_at_mut(1);
        second[0].share_view_history(&prepared.target_inputs(), &first[0]);
        for i in 0..4 {
            let target = &mut targets[i % 2];
            let scale = if i < 3 {
                RenderScale::Half
            } else {
                RenderScale::Native
            };
            scene.view = scene
                .view
                .with_render_scale(scale)
                .with_history_reset(i == 3);
            prepared
                .update_frame(
                    &queue,
                    target,
                    &scene,
                    FrameLighting::Diagnostic(SyntheticLight::default()),
                    1.0,
                )
                .unwrap();
            assert_eq!(target.drawn, scale.extent([64, 64]));
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            prepared.encode(&mut encoder, 41, target, None).unwrap();
            queue.submit([encoder.finish()]);
            prepared.commit_frame();
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        }
        assert!(prepared.history_identity()[1] > 0);

        // A volume view has two precompiled paths on the same pair of
        // histories. Compare the submitted SDR bytes through a cut, both
        // scale directions, and held frames on a non-workgroup-sized grid.
        let site = crate::runtime::DeviceSite::untracked(device.clone());
        let volume = super::Taau::new(&site, false, true);
        let full = volume.full_scale.as_ref().unwrap();
        assert_eq!(volume.pipeline_for([65, 37], [65, 37]), full);
        assert_eq!(volume.pipeline_for([65, 36], [65, 37]), &volume.pipeline);
        let mut generic = volume.clone();
        generic.full_scale = None;
        let expected = scale_sequence(&device, &queue, generic).await;
        let actual = scale_sequence(&device, &queue, volume).await;
        for (frame, (a, b)) in expected.iter().zip(&actual).enumerate() {
            assert!(a == b, "full-scale specialization changed frame {frame}");
        }
    });
}

async fn scale_sequence(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    resolve: super::Taau,
) -> Vec<Vec<u8>> {
    use RenderScale::{Half, Native, Percent67};
    let mut scene = SyntheticScene::grid(4).unwrap();
    scene.view = scene
        .view
        .with_jitter_sequence(0, [65, 37])
        .with_reconstruction(true);
    let mut prepared = Box::pin(PreparedSynthetic::prepare(device, queue, 41, &scene))
        .await
        .unwrap();
    prepared.taau = Some(resolve);
    let mut target = OffscreenTarget::new(device, &prepared, 65, 37).unwrap();
    let mut frames = Vec::new();
    for (i, scale) in [
        Half, Native, Native, Native, Percent67, Percent67, Native, Native,
    ]
    .into_iter()
    .enumerate()
    {
        scene.view = scene
            .view
            .with_render_scale(scale)
            .with_history_reset(i == 3);
        prepared
            .update_frame(
                queue,
                &mut target,
                &scene,
                FrameLighting::Diagnostic(SyntheticLight::default()),
                1.0,
            )
            .unwrap();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut pixels = target.readback(device);
        prepared
            .encode_with_readback(&mut encoder, 41, &target, None, &mut pixels)
            .unwrap();
        queue.submit([encoder.finish()]);
        prepared.commit_frame();
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        frames.push(pixels.try_collect(41).unwrap().unwrap());
    }
    frames
}
