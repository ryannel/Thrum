//! Synthetic renderer coverage, including automatic Metal regression checks.
#![cfg(not(target_arch = "wasm32"))]

use thrum_render::abi::{InstanceRecord, MaterialRecord};
use thrum_render::capabilities::DeviceCapabilities;
#[cfg(target_os = "macos")]
use thrum_render::synthetic::DEPTH_FORMAT;
use thrum_render::synthetic::{
    FrameLighting, OffscreenTarget, PreparedSynthetic, SyntheticLight, SyntheticPointLight,
    SyntheticScene, SyntheticView,
};
use thrum_render::timing::TimingCategory;
use thrum_render::timing::{GpuTimings, TimingError};

#[test]
#[cfg(target_os = "macos")]
fn scene_depth_uses_32_bit_float() {
    pollster::block_on(async {
        let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
            "scene_depth_uses_32_bit_float",
            Some(wgpu::Backend::Metal),
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction {
                features: Some(wgpu::Features::empty()),
                ..Default::default()
            },
        ) else {
            return;
        };
        let depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("production scene depth format regression"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = depth.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clear production depth"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.25),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        }
        let readback = thrum_test_support::readback::Readback::texture(
            &device,
            &mut encoder,
            &depth,
            thrum_test_support::readback::Mip::level(0),
            ..,
        );
        let submission = queue.submit([encoder.finish()]);
        let mapped = readback.wait(&device, submission);
        let value = f32::from_le_bytes(mapped[..4].try_into().expect("four depth bytes"));
        assert!(
            (value - 0.25).abs() < 1e-6,
            "32-bit depth clear read back {value}"
        );
    });
}

/// Opt-in integration test: a real adapter is required, never replaced by a mock.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one explicitly opted-in adapter/device lifecycle proves the coupled render, readback and timing paths"
)]
fn prepared_scene_pixels_timestamps_and_disabled_path() {
    pollster::block_on(async {
        // The profile can only enable timing features the adapter has, so this mask is
        // `DeviceCapabilities::requested_timing_features` of the admitted adapter.
        let Some(thrum_test_support::Opened {
            gpu: test_gpu,
            device,
            queue,
            ..
        }) = thrum_test_support::open(
            "prepared_scene_pixels_timestamps_and_disabled_path",
            None,
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction {
                features: Some(
                    wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::MAPPABLE_PRIMARY_BUFFERS,
                ),
                ..Default::default()
            },
        )
        else {
            return;
        };
        let adapter = test_gpu.adapter.clone();
        let info = adapter.get_info();
        let capabilities = DeviceCapabilities::capture(&adapter, &device, 41);
        assert_eq!(capabilities.adapter().name, info.name);
        assert_eq!(capabilities.features(), device.features());
        assert_eq!(
            capabilities.limits().max_texture_dimension_2d,
            device.limits().max_texture_dimension_2d
        );
        assert!(capabilities.matches(&device));
        let mut scene = SyntheticScene::grid(1).unwrap();
        // Axis-aligned front face gives an independent, constant-normal oracle.
        scene.instances[0].current = [
            [0.6, 0.0, 0.0, 0.0],
            [0.0, 0.6, 0.0, 0.0],
            [0.0, 0.0, 0.1, 0.0],
            [0.0, 0.0, 0.5, 1.0],
        ];
        scene.instances[0].previous = scene.instances[0].current;
        scene.instances[0].normal = [
            [1.0 / 0.6, 0.0, 0.0, 0.0],
            [0.0, 1.0 / 0.6, 0.0, 0.0],
            [0.0, 0.0, 10.0, 0.0],
        ];
        let prepare_start = std::time::Instant::now();
        let prepared = PreparedSynthetic::prepare_with_capabilities(
            &capabilities,
            &queue,
            &scene,
            FrameLighting::Diagnostic(SyntheticLight::default()),
            1.0,
        )
        .await
        .unwrap();
        eprintln!(
            "cold prepare forward+display pipelines: {} ns",
            prepare_start.elapsed().as_nanos()
        );
        // Non-square/non-aligned row extent catches padded-row copy mistakes.
        let target = OffscreenTarget::new(&device, &prepared, 65, 33).unwrap();
        let other_preparation = PreparedSynthetic::prepare(&device, &queue, 41, &scene)
            .await
            .unwrap();
        let mut stale_encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        assert!(matches!(
            other_preparation.encode(&mut stale_encoder, 41, &target, None),
            Err(thrum_render::error::RenderError::StaleTarget)
        ));
        let graph = prepared.graph(&target, true).unwrap();
        // Reactive and the 1x1 temporal exposure texture add two distinct slots.
        assert_eq!(graph.transient_slots, 6);
        // Exposure resolve feeds forward, the temporal texture, tone encode and
        // capture; capture also reads tone encode's final colour.
        assert_eq!(
            graph.dependencies,
            [(0, 1), (0, 3), (0, 4), (0, 5), (1, 2), (1, 4), (4, 5)]
        );
        assert_eq!(
            prepared.graph(&target, false).unwrap().dependencies,
            [(0, 1), (0, 3), (0, 4), (1, 2), (1, 4)]
        );
        let mut pixels = target.readback(&device);
        let mut timings = GpuTimings::new(&capabilities, &queue, 5).unwrap();
        let enabled = timings.is_enabled();
        if enabled {
            let mut one_pass = GpuTimings::new(&capabilities, &queue, 1).unwrap();
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            assert!(matches!(
                prepared.encode(&mut encoder, 41, &target, Some(&mut one_pass)),
                Err(thrum_render::error::RenderError::Timing(
                    TimingError::Capacity
                ))
            ));
            // No timestamp labels were reserved by the rejected whole-view check.
            assert!(
                one_pass
                    .pass_writes(41, "still unused", TimingCategory::Effects)
                    .unwrap()
                    .is_some()
            );
            prepared
                .encode(&mut encoder, 41, &target, Some(&mut timings))
                .unwrap();
            // Dropping an unsubmitted encoder must release its reservations
            // without recreating the reusable timestamp batch.
            drop(encoder);
            assert_eq!(
                timings.discard_unsubmitted(42),
                Err(TimingError::StaleGeneration)
            );
            assert!(matches!(
                timings.pass_writes(41, "still full", TimingCategory::Effects),
                Err(TimingError::Capacity)
            ));
            timings.discard_unsubmitted(41).unwrap();
            // Discarding an empty batch is harmless, too. The submitted frame
            // below reuses both reserved pairs and their retained labels.
            timings.discard_unsubmitted(41).unwrap();
        }

        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        for _ in 0..2 {
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            assert!(prepared.encode(&mut encoder, 42, &target, None).is_err());
            prepared
                .encode_with_readback(&mut encoder, 41, &target, Some(&mut timings), &mut pixels)
                .unwrap();
            assert!(
                prepared
                    .encode_with_readback(&mut encoder, 41, &target, None, &mut pixels)
                    .is_err()
            );
            timings.finish_render(41, &encoder).unwrap();
            if enabled {
                assert_eq!(timings.discard_unsubmitted(41), Err(TimingError::Busy));
            }
            // The render encoder has not been submitted; collection must return
            // immediately without recording a same-submission resolve.
            let mut early =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            assert!(!timings.resolve_if_ready(41, &mut early).unwrap());
            let submission = queue.submit([encoder.finish()]);
            device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(submission),
                    timeout: Some(std::time::Duration::from_secs(10)),
                })
                .unwrap();
            let rgba = pixels
                .try_collect(41)
                .unwrap()
                .expect("mapped pixel output");
            assert_eq!(rgba.len(), 65 * 33 * 4);
            let center = (16 * 65 + 32) * 4;
            let expected = reference_pixel(
                &scene.materials[0],
                [0.0, 0.0, -1.0],
                SyntheticLight::default(),
            );
            for (actual, expected) in rgba[center..center + 4].iter().zip(expected) {
                assert!(
                    actual.abs_diff(expected) <= 1,
                    "center {actual} expected {expected}"
                );
            }
            for (actual, expected) in rgba[..4]
                .iter()
                .zip(reference_display([0.02, 0.03, 0.04], 1.0))
            {
                assert!(
                    actual.abs_diff(expected) <= 1,
                    "background {actual} expected {expected}"
                );
            }
            if enabled {
                let mut resolve =
                    device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                assert!(timings.resolve_if_ready(41, &mut resolve).unwrap());
                assert_eq!(timings.discard_unsubmitted(41), Err(TimingError::Busy));
                let submission = queue.submit([resolve.finish()]);
                device
                    .poll(wgpu::PollType::Wait {
                        submission_index: Some(submission),
                        timeout: Some(std::time::Duration::from_secs(10)),
                    })
                    .unwrap();
            }
            let measured = timings.try_collect(41).unwrap();
            if enabled {
                let measured = measured.unwrap();
                assert_eq!(measured.len(), 5);
                assert_eq!(measured[0].name.as_ref(), "synthetic exposure resolve");
                assert_eq!(measured[1].name.as_ref(), "synthetic forward opaque");
                assert_eq!(measured[2].name.as_ref(), "synthetic transform history");
                assert_eq!(measured[3].name.as_ref(), "temporal exposure texture");
                assert_eq!(measured[4].name.as_ref(), "synthetic tone encode");
                assert!(measured[0].nanoseconds.is_finite() && measured[0].nanoseconds >= 0.0);
                eprintln!("GPU pass diagnostic: {} ns", measured[0].nanoseconds);
            } else {
                assert!(measured.is_none());
            }
        }
        assert!(scope.pop().await.is_none());
        assert!(timings.try_collect(42).is_err());
        assert!(pixels.try_collect(42).is_err());
        // Nonzero instance/material rows exercise both GPU strides.
        let indexed =
            PreparedSynthetic::prepare(&device, &queue, 41, &SyntheticScene::grid(2).unwrap())
                .await
                .unwrap();
        let indexed_target = OffscreenTarget::new(&device, &indexed, 65, 33).unwrap();
        let mut indexed_pixels = indexed_target.readback(&device);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        indexed
            .encode_with_readback(&mut encoder, 41, &indexed_target, None, &mut indexed_pixels)
            .unwrap();
        let submission = queue.submit([encoder.finish()]);
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .unwrap();
        let rgba = indexed_pixels.try_collect(41).unwrap().unwrap();
        let grid = SyntheticScene::grid(2).unwrap();
        let normal = grid.instances[0].normal[2][..3]
            .iter()
            .map(|v| -f64::from(*v))
            .collect::<Vec<_>>();
        for (row, x) in [(0, 18), (1, 47)] {
            let expected = reference_pixel(
                &grid.materials[row],
                [normal[0], normal[1], normal[2]],
                SyntheticLight::default(),
            );
            assert_pixel(&rgba, 65, x, 24, expected);
        }
        // Material and source changes must affect transport, with emission
        // remaining visible when direct illumination is disabled/back-facing.
        for (roughness, metalness, light) in [
            (0.0, 0.0, SyntheticLight::default()),
            (
                0.0,
                0.0,
                SyntheticLight {
                    direction_to_light: [0.0, 0.0, -1.0],
                    irradiance: [0.001; 3],
                },
            ),
            (0.3, 1.0, SyntheticLight::default()),
            (
                1.0,
                0.0,
                SyntheticLight {
                    irradiance: [0.0; 3],
                    ..Default::default()
                },
            ),
            (
                0.4,
                0.5,
                SyntheticLight {
                    direction_to_light: [0.0, 0.0, 1.0],
                    ..Default::default()
                },
            ),
        ] {
            let mut variant = scene.clone();
            variant.materials[0].surface = [0.0, roughness, metalness, 1.0];
            variant.materials[0].emissive_cutoff = [0.03, 0.02, 0.01, 0.0];
            let prepared =
                PreparedSynthetic::prepare_with_light(&device, &queue, 41, &variant, light)
                    .await
                    .unwrap();
            let rgba = render_pixels(&device, &queue, &prepared, &target);
            assert_pixel(
                &rgba,
                65,
                32,
                16,
                reference_pixel(&variant.materials[0], [0.0, 0.0, -1.0], light),
            );
        }
        // Nearly antiparallel half-vector and grazing cosines remain finite;
        // zero-source emission must survive even when squared lengths underflow.
        let mut grazing = scene.clone();
        grazing.instances[0].normal[2] = [-1.0, 0.0, 1e-24, 0.0];
        grazing.materials[0].emissive_cutoff = [0.2, 0.1, 0.05, 0.0];
        for irradiance in [[0.0; 3], [2.0; 3]] {
            let light = SyntheticLight {
                direction_to_light: [1e-23, 0.0, 1.0],
                irradiance,
            };
            let prepared =
                PreparedSynthetic::prepare_with_light(&device, &queue, 41, &grazing, light)
                    .await
                    .unwrap();
            let rgba = render_pixels(&device, &queue, &prepared, &target);
            assert_pixel(
                &rgba,
                65,
                32,
                16,
                // The shader lifts a normal within 0.01 of V's tangent plane
                // onto V's visible side before lighting.
                reference_pixel(&grazing.materials[0], [1.0, 0.0, -0.01], light),
            );
        }
        // Submit near geometry FIRST; a later far draw must not overwrite it.
        // Reversing order also preserves the near material. Emission is exact
        // with the source disabled, independent of the BRDF oracle.
        for reversed in [false, true] {
            let mut overlap = scene.clone();
            overlap.materials[0].emissive_cutoff = [0.2, 0.1, 0.0, 0.0];
            overlap.materials[1].emissive_cutoff = [0.0, 0.1, 0.4, 0.0];
            let mut far = overlap.instances[0];
            far.ids = [1, 1, 0, 1];
            far.current[3][2] = 0.8;
            far.previous = far.current;
            overlap.instances.push(far);
            if reversed {
                overlap.instances.reverse();
                for (slot, instance) in overlap.instances.iter_mut().enumerate() {
                    instance.set_logical_slot(u32::try_from(slot).expect("two diagnostic slots"));
                }
            }
            let prepared = PreparedSynthetic::prepare_with_light(
                &device,
                &queue,
                41,
                &overlap,
                SyntheticLight {
                    irradiance: [0.0; 3],
                    ..Default::default()
                },
            )
            .await
            .unwrap();
            let rgba = render_pixels(&device, &queue, &prepared, &target);
            assert_pixel(&rgba, 65, 32, 16, reference_display([0.2, 0.1, 0.0], 1.0));
        }
        // Above-one radiance must retain brightness contrast through fp16;
        // pre-clamping the forward output would make both cards identical.
        for exposure in [0.25, 1.0] {
            let mut emitted = Vec::new();
            for radiance in [2.0, 8.0] {
                let mut card = scene.clone();
                card.materials[0].emissive_cutoff = [radiance; 4];
                card.materials[0].emissive_cutoff[3] = 0.0;
                let prepared = PreparedSynthetic::prepare_with_light_and_exposure(
                    &device,
                    &queue,
                    41,
                    &card,
                    SyntheticLight {
                        irradiance: [0.0; 3],
                        ..Default::default()
                    },
                    exposure,
                )
                .await
                .unwrap();
                let card_target = OffscreenTarget::new(&device, &prepared, 65, 33).unwrap();
                let rgba = render_pixels(&device, &queue, &prepared, &card_target);
                assert_pixel(
                    &rgba,
                    65,
                    32,
                    16,
                    reference_display([f64::from(radiance); 3], f64::from(exposure)),
                );
                assert_pixel(
                    &rgba,
                    65,
                    0,
                    0,
                    reference_display([0.02, 0.03, 0.04], f64::from(exposure)),
                );
                emitted.push(rgba[(16 * 65 + 32) * 4]);
                if exposure.to_bits() != 1.0_f32.to_bits() {
                    let mut encoder =
                        device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                    assert!(prepared.encode(&mut encoder, 41, &target, None).is_err());
                    assert!(prepared.graph(&target, false).is_err());
                }
            }
            assert!(
                emitted[1] > emitted[0] + 10,
                "HDR contrast survives: {emitted:?}"
            );
        }
        // Saturated HDR must preserve channel ratios through the shared gamut
        // compression rather than clipping each exposed channel separately.
        // Each prepared pipeline also renders two extents without preparation.
        // Finite maximum emission tests bounded white at the SDR asymptote;
        // the oracle need not reproduce the intermediate fp16 clamp to know it.
        for emission in [[8.0, 0.5, 0.125], [0.25, 0.5, 16.0], [f32::MAX; 3]] {
            let mut card = scene.clone();
            card.materials[0].emissive_cutoff = [emission[0], emission[1], emission[2], 0.0];
            let prepared = PreparedSynthetic::prepare_with_light(
                &device,
                &queue,
                41,
                &card,
                SyntheticLight {
                    irradiance: [0.0; 3],
                    ..Default::default()
                },
            )
            .await
            .unwrap();
            let expected = reference_display(emission.map(f64::from), 1.0);
            assert_eq!(expected[..3].iter().copied().max(), Some(255));
            for [width, height] in [[65, 33], [97, 49]] {
                let resized = OffscreenTarget::new(&device, &prepared, width, height).unwrap();
                assert_eq!(
                    prepared.graph(&resized, true).unwrap().dependencies,
                    [(0, 1), (0, 3), (0, 4), (0, 5), (1, 2), (1, 4), (4, 5)]
                );
                let rgba = render_pixels(&device, &queue, &prepared, &resized);
                assert_eq!(rgba.len(), width as usize * height as usize * 4);
                assert_pixel(
                    &rgba,
                    width as usize,
                    (width / 2) as usize,
                    (height / 2) as usize,
                    expected,
                );
                assert_pixel(
                    &rgba,
                    width as usize,
                    0,
                    0,
                    reference_display([0.02, 0.03, 0.04], 1.0),
                );
            }
        }
        // 10k real lit cubes at 1080p, prepared/graph-compiled before timing.
        let large =
            PreparedSynthetic::prepare(&device, &queue, 41, &SyntheticScene::grid(10_000).unwrap())
                .await
                .unwrap();
        let large_target = OffscreenTarget::new(&device, &large, 1920, 1080).unwrap();
        let _graph = large.graph(&large_target, false).unwrap();
        let mut gpu_ns = Vec::new();
        let mut display_gpu_ns = Vec::new();
        let mut enabled_cpu_ns = Vec::new();
        let mut disabled_cpu_ns = Vec::new();
        for frame in 0..37 {
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let start = std::time::Instant::now();
            large
                .encode(&mut encoder, 41, &large_target, Some(&mut timings))
                .unwrap();
            timings.finish_render(41, &encoder).unwrap();
            let cpu_ns = start.elapsed().as_nanos() as f64;
            submit_wait(&device, &queue, encoder);
            if enabled {
                let mut resolve =
                    device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                assert!(timings.resolve_if_ready(41, &mut resolve).unwrap());
                submit_wait(&device, &queue, resolve);
                let values = timings.try_collect(41).unwrap().unwrap();
                assert_eq!(values[1].name.as_ref(), "synthetic forward opaque");
                if frame >= 5 {
                    gpu_ns.push(values[1].nanoseconds);
                    assert_eq!(values[0].name.as_ref(), "synthetic exposure resolve");
                    assert_eq!(values[3].name.as_ref(), "temporal exposure texture");
                    assert_eq!(values[4].name.as_ref(), "synthetic tone encode");
                    display_gpu_ns.push(values[0].nanoseconds + values[4].nanoseconds);
                }
            }
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let start = std::time::Instant::now();
            large.encode(&mut encoder, 41, &large_target, None).unwrap();
            let plain_cpu_ns = start.elapsed().as_nanos() as f64;
            submit_wait(&device, &queue, encoder);
            if frame >= 5 {
                enabled_cpu_ns.push(cpu_ns);
                disabled_cpu_ns.push(plain_cpu_ns);
            }
        }
        report("10k cubes 1920x1080 GPU forward opaque ns", &gpu_ns);
        report("1920x1080 GPU tone encode ns", &display_gpu_ns);
        report(
            if enabled {
                "CPU encode+finish_render timestamp-enabled ns"
            } else {
                "CPU encode+finish_render unsupported-timing ns"
            },
            &enabled_cpu_ns,
        );
        report("CPU encode timestamp-disabled ns", &disabled_cpu_ns);
        let rgba = render_pixels(&device, &queue, &large, &large_target);
        assert!(
            rgba.as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[0] > 60 || p[1] > 60 || p[2] > 60)
                .count()
                > 100_000,
            "10k lit geometry must cover meaningful pixels"
        );
        if let Ok(path) = std::env::var("THRUM_RENDER_CAPTURE") {
            // sRGB encoded after authored exposure and tone/gamut mapping.
            thrum_test_support::ppm::write(
                path,
                [1920, 1080],
                &rgba,
                thrum_test_support::ppm::Pixels::Rgba8,
            )
            .unwrap();
        }
        // Feature not enabled on a device means successful unsupported behavior,
        // even when the physical adapter does support timestamps.
        let (plain_device, plain_queue) = test_gpu
            .fresh_adapter()
            .portable(Some(wgpu::Features::empty()));
        let plain_capabilities = DeviceCapabilities::capture(&adapter, &plain_device, 42);
        let mut disabled = GpuTimings::new(&plain_capabilities, &plain_queue, 1).unwrap();
        assert!(!disabled.is_enabled());
        assert!(
            disabled
                .pass_writes(42, "unsupported", TimingCategory::Effects)
                .unwrap()
                .is_none()
        );
        disabled.discard_unsubmitted(42).unwrap();
        assert_eq!(
            disabled.discard_unsubmitted(41),
            Err(TimingError::StaleGeneration)
        );
        let mut encoder =
            plain_device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        disabled.finish_render(42, &encoder).unwrap();
        assert!(!disabled.resolve_if_ready(42, &mut encoder).unwrap());
        assert!(disabled.try_collect(42).unwrap().is_none());
        eprintln!(
            "adapter={} backend={:?} driver={} timestamps={enabled}; directional BRDF/emission/depth, HDR contrast, authored exposure and tone/sRGB pixel checks plus 10,000-cube 1080p run passed",
            info.name, info.backend, info.driver
        );
    });
}

#[test]
fn live_frame_matches_fresh_preparation_without_recreating_the_target() {
    pollster::block_on(async {
        let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
            "live_frame_matches_fresh_preparation_without_recreating_the_target",
            None,
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction {
                features: Some(wgpu::Features::empty()),
                ..Default::default()
            },
        ) else {
            return;
        };
        let view = |eye| {
            SyntheticView::perspective(eye, [0.0; 3], [0.0, 1.0, 0.0], 1.0, 1.0, 0.1, 20.0)
                .expect("finite camera")
        };
        let mut scene = SyntheticScene::grid(2).expect("two boxes");
        scene.view = view([0.0, 0.0, 3.0]);
        scene.sun_shadows = true;
        scene.local_lights.push(SyntheticPointLight {
            position: [-0.4, 0.1, 1.0],
            radius: 1.2,
            candela: [3.0, 1.0, 0.3],
            ..SyntheticPointLight::DARK
        });
        scene.local_lights.extend(
            [SyntheticPointLight {
                position: [0.0; 3],
                radius: 1.0,
                candela: [0.0; 3],
                ..SyntheticPointLight::DARK
            }; 3],
        );
        let light = SyntheticLight {
            direction_to_light: [0.4, -0.6, 1.0],
            irradiance: [0.0; 3],
        };
        let mut prepared =
            PreparedSynthetic::prepare_with_light(&device, &queue, 41, &scene, light)
                .await
                .expect("prepared scene");
        let mut target = OffscreenTarget::new(&device, &prepared, 129, 129).expect("target");
        let stale = OffscreenTarget::new(&device, &prepared, 129, 129).expect("held old target");
        let before = render_pixels_bound(&device, &queue, &prepared, &target);
        scene.view = view([0.35, 0.1, 2.7]);
        scene.local_lights[0].position = [0.4, -0.2, 1.1];
        let changed_light = SyntheticLight {
            direction_to_light: [-0.4, -0.6, 1.0],
            irradiance: [4.0; 3],
        };
        prepared
            .update_frame(
                &queue,
                &mut target,
                &scene,
                FrameLighting::Diagnostic(changed_light),
                1.0,
            )
            .expect("live update");
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        assert!(matches!(
            prepared.encode(&mut encoder, 41, &stale, None),
            Err(thrum_render::error::RenderError::StaleTarget)
        ));
        let after = render_pixels_bound(&device, &queue, &prepared, &target);
        prepared.commit_frame();
        // A full CPU clustered preparation is the image oracle. These dark
        // extras force that path without changing scene illumination.
        scene.local_lights.extend(
            [SyntheticPointLight {
                position: [0.0; 3],
                radius: 1.0,
                candela: [0.0; 3],
                ..SyntheticPointLight::DARK
            }; 1],
        );
        let fresh =
            PreparedSynthetic::prepare_with_light(&device, &queue, 41, &scene, changed_light)
                .await
                .expect("fresh reference");
        let fresh_target =
            OffscreenTarget::new(&device, &fresh, 129, 129).expect("reference target");
        let reference = render_pixels_bound(&device, &queue, &fresh, &fresh_target);
        assert!(before != after, "the live scene must visibly change");
        assert!(
            after == reference,
            "live and freshly prepared pixels differ"
        );
    });
}

#[test]
fn two_submitted_views_keep_their_own_camera_and_exposure_pixels() {
    pollster::block_on(async {
        let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
            "two_submitted_views_keep_their_own_camera_and_exposure_pixels",
            None,
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction {
                features: Some(wgpu::Features::empty()),
                ..Default::default()
            },
        ) else {
            return;
        };
        let view = |eye| {
            SyntheticView::perspective(eye, [0.0; 3], [0.0, 1.0, 0.0], 1.0, 1.0, 0.1, 20.0)
                .expect("finite camera")
        };
        let mut scene = SyntheticScene::grid(2).expect("two boxes");
        scene.view = view([0.0, 0.0, 3.0])
            .with_exposure(0.25)
            .expect("first view exposure");
        let mut prepared = PreparedSynthetic::prepare(&device, &queue, 41, &scene)
            .await
            .expect("prepared scene");
        let first_target =
            OffscreenTarget::new(&device, &prepared, 129, 129).expect("first target");
        let mut second_target =
            OffscreenTarget::new(&device, &prepared, 129, 129).expect("second target");
        let first_reference = render_pixels_bound(&device, &queue, &prepared, &first_target);

        let mut first_pixels = first_target.readback(&device);
        let mut first_encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        prepared
            .encode_with_readback(
                &mut first_encoder,
                41,
                &first_target,
                None,
                &mut first_pixels,
            )
            .expect("first frame");
        queue.submit([first_encoder.finish()]);
        prepared.commit_frame();

        scene.view = view([0.8, 0.2, 2.7])
            .with_exposure(1.0)
            .expect("second view exposure");
        prepared
            .update_frame(
                &queue,
                &mut second_target,
                &scene,
                FrameLighting::Diagnostic(SyntheticLight::default()),
                1.0,
            )
            .expect("second camera update");
        let mut second_pixels = second_target.readback(&device);
        let mut second_encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        prepared
            .encode_with_readback(
                &mut second_encoder,
                41,
                &second_target,
                None,
                &mut second_pixels,
            )
            .expect("second frame");
        let second_submission = queue.submit([second_encoder.finish()]);
        prepared.commit_frame();
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(second_submission),
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .expect("both frames submitted and completed");

        let first = first_pixels
            .try_collect(41)
            .expect("first readback")
            .expect("first pixels available");
        let second = second_pixels
            .try_collect(41)
            .expect("second readback")
            .expect("second pixels available");
        let fresh = PreparedSynthetic::prepare(&device, &queue, 41, &scene)
            .await
            .expect("fresh second-camera reference");
        let fresh_target = OffscreenTarget::new(&device, &fresh, 129, 129).expect("fresh target");
        let second_reference = render_pixels_bound(&device, &queue, &fresh, &fresh_target);
        assert_ne!(
            first_reference, second_reference,
            "camera must alter pixels"
        );
        assert_eq!(
            first, first_reference,
            "first submission used the wrong camera or exposure"
        );
        assert_eq!(
            second, second_reference,
            "second submission used the wrong camera or exposure"
        );
    });
}

#[test]
fn clustered_local_light_changes_only_its_receiver_region() {
    pollster::block_on(async {
        let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
            "clustered_local_light_changes_only_its_receiver_region",
            None,
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction {
                features: Some(wgpu::Features::empty()),
                ..Default::default()
            },
        ) else {
            return;
        };
        let mut scene = SyntheticScene::grid(1).expect("fixture");
        scene.instances[0].current = [
            [0.6, 0.0, 0.0, 0.0],
            [0.0, 0.6, 0.0, 0.0],
            [0.0, 0.0, 0.1, 0.0],
            [0.0, 0.0, 0.5, 1.0],
        ];
        scene.instances[0].previous = scene.instances[0].current;
        scene.instances[0].normal = [
            [1.0 / 0.6, 0.0, 0.0, 0.0],
            [0.0, 1.0 / 0.6, 0.0, 0.0],
            [0.0, 0.0, 10.0, 0.0],
        ];
        let unlit = SyntheticLight {
            direction_to_light: [0.0, 0.0, -1.0],
            irradiance: [0.0; 3],
        };
        let baseline = PreparedSynthetic::prepare_with_light(&device, &queue, 41, &scene, unlit)
            .await
            .expect("baseline prepare");
        let baseline_target = OffscreenTarget::new(&device, &baseline, 65, 33).expect("target");
        let dark = render_pixels(&device, &queue, &baseline, &baseline_target);
        scene.local_lights.push(SyntheticPointLight {
            position: [0.0, 0.0, 0.0],
            radius: 0.9,
            candela: [4.0, 0.2, 0.1],
            ..SyntheticPointLight::DARK
        });
        let lit = PreparedSynthetic::prepare_with_light(&device, &queue, 41, &scene, unlit)
            .await
            .expect("clustered prepare");
        assert_eq!(lit.dropped_light_references(), 0);
        let lit_target = OffscreenTarget::new(&device, &lit, 65, 33).expect("lit target");
        let bright = render_pixels(&device, &queue, &lit, &lit_target);
        let center = (16 * 65 + 32) * 4;
        assert_eq!(&dark[center..center + 3], &[0, 0, 0]);
        assert!(bright[center] > 100, "local source must light cube center");
        assert!(bright[center] > bright[center + 1]);
        assert_eq!(&dark[..4], &bright[..4], "background stays unlit");
        scene.local_lights[0].position = [0.0, 0.0, 0.4];
        let coincident = PreparedSynthetic::prepare_with_light(&device, &queue, 41, &scene, unlit)
            .await
            .expect("coincident light prepare");
        let coincident_target =
            OffscreenTarget::new(&device, &coincident, 65, 33).expect("coincident target");
        let near = render_pixels(&device, &queue, &coincident, &coincident_target);
        assert!(
            near[center] > 100,
            "near-field source must not create a dark core"
        );
        scene.local_lights[0].candela = [0.0; 3];
        let disabled = PreparedSynthetic::prepare_with_light(&device, &queue, 41, &scene, unlit)
            .await
            .expect("disabled source prepare");
        let disabled_target =
            OffscreenTarget::new(&device, &disabled, 65, 33).expect("disabled target");
        let disabled_pixels = render_pixels(&device, &queue, &disabled, &disabled_target);
        assert_eq!(
            disabled_pixels, dark,
            "zero-candela light must not illuminate"
        );
    });
}

#[test]
fn perspective_cluster_and_target_aux_light_visible_pixels() {
    pollster::block_on(async {
        let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
            "perspective_cluster_and_target_aux_light_visible_pixels",
            None,
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction {
                features: Some(wgpu::Features::empty()),
                ..Default::default()
            },
        ) else {
            return;
        };
        let mut scene = SyntheticScene::grid(1).expect("fixture");
        scene.view = SyntheticView::perspective(
            [0.0, 0.0, 2.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            1.0,
            65.0 / 33.0,
            0.1,
            20.0,
        )
        .expect("finite perspective");
        scene.instances[0].current = [
            [0.6, 0.0, 0.0, 0.0],
            [0.0, 0.6, 0.0, 0.0],
            [0.0, 0.0, 0.1, 0.0],
            [0.0, 0.0, 0.5, 1.0],
        ];
        scene.instances[0].previous = scene.instances[0].current;
        scene.instances[0].normal = [
            [1.0 / 0.6, 0.0, 0.0, 0.0],
            [0.0, 1.0 / 0.6, 0.0, 0.0],
            [0.0, 0.0, 10.0, 0.0],
        ];
        let unlit = SyntheticLight {
            direction_to_light: [0.0, 0.0, 1.0],
            irradiance: [0.0; 3],
        };
        let dark = PreparedSynthetic::prepare_with_light(&device, &queue, 41, &scene, unlit)
            .await
            .expect("dark prepare");
        let dark_target = OffscreenTarget::new(&device, &dark, 65, 33).expect("dark target");
        let baseline = render_pixels(&device, &queue, &dark, &dark_target);
        scene.local_lights.push(SyntheticPointLight {
            position: [0.35, 0.0, 0.8],
            radius: 0.35,
            candela: [4.0, 0.2, 0.1],
            ..SyntheticPointLight::DARK
        });
        let lit = PreparedSynthetic::prepare_with_light(&device, &queue, 41, &scene, unlit)
            .await
            .expect("perspective prepare");
        assert_eq!(lit.dropped_light_references(), 0);
        let lit_target = OffscreenTarget::new(&device, &lit, 65, 33).expect("lit target");
        let pixels = render_pixels(&device, &queue, &lit, &lit_target);
        let center = (16 * 65 + 32) * 4;
        let receiver = (16 * 65 + 40) * 4;
        assert_eq!(&baseline[center..center + 3], &[0, 0, 0]);
        assert_eq!(&pixels[center..center + 3], &baseline[center..center + 3]);
        assert!(
            pixels[receiver] > 100,
            "off-axis local light reaches only its projected receiver"
        );
        assert_eq!(&baseline[..4], &pixels[..4], "background remains unchanged");
        let resized = OffscreenTarget::new(&device, &lit, 130, 66).expect("resized target");
        let resized_pixels = render_pixels(&device, &queue, &lit, &resized);
        assert!(
            resized_pixels[(33 * 130 + 80) * 4] > 100,
            "resized target has correct view aux"
        );
        let original_view = scene.view;
        scene.view = SyntheticView::perspective(
            [0.1, 0.0, 2.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            1.0,
            65.0 / 33.0,
            0.1,
            20.0,
        )
        .expect("moved view");
        let moved = PreparedSynthetic::prepare_with_light(&device, &queue, 41, &scene, unlit)
            .await
            .expect("moved prepare");
        let mut stale_encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        assert!(matches!(
            moved.encode(&mut stale_encoder, 41, &lit_target, None),
            Err(thrum_render::error::RenderError::StaleTarget)
        ));
        scene.view = original_view;
        scene.local_lights[0].position = [5.0, 0.0, 0.8];
        let offscreen = PreparedSynthetic::prepare_with_light(&device, &queue, 41, &scene, unlit)
            .await
            .expect("offscreen prepare");
        let offscreen_target = OffscreenTarget::new(&device, &offscreen, 65, 33).expect("target");
        assert_eq!(
            render_pixels(&device, &queue, &offscreen, &offscreen_target),
            baseline
        );
    });
}

fn place_box(instance: &mut InstanceRecord, center: [f32; 3], scale: [f32; 3]) {
    instance.current = [
        [scale[0], 0.0, 0.0, 0.0],
        [0.0, scale[1], 0.0, 0.0],
        [0.0, 0.0, scale[2], 0.0],
        [center[0], center[1], center[2], 1.0],
    ];
    instance.previous = instance.current;
    instance.normal = [
        [1.0 / scale[0], 0.0, 0.0, 0.0],
        [0.0, 1.0 / scale[1], 0.0, 0.0],
        [0.0, 0.0, 1.0 / scale[2], 0.0],
    ];
}

#[test]
#[cfg(target_os = "macos")]
fn sun_cascades_shadow_near_and_far_receivers_from_off_camera_casters() {
    // Ten cascade bases, nine additional outline positions, and the height layer.
    const SHADOW_PASSES: usize = 20;
    pollster::block_on(async {
        let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
            "sun_cascades_shadow_near_and_far_receivers_from_off_camera_casters",
            Some(wgpu::Backend::Metal),
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction {
                features: Some(wgpu::Features::empty()),
                ..Default::default()
            },
        ) else {
            return;
        };
        let light = SyntheticLight {
            direction_to_light: [1.0, 0.0, 1.0],
            irradiance: [4.0; 3],
        };
        for (receiver, caster, receiver_scale, sample_x) in [
            ([0.0, 0.0, 0.0], [1.5, 0.0, 1.0], [1.0, 1.0, 0.01], 84),
            ([4.0, 0.0, -8.0], [9.0, 0.0, -3.0], [1.0, 1.0, 0.01], 107),
        ] {
            let mut scene = SyntheticScene::grid(2).expect("two boxes");
            scene.view = SyntheticView::perspective(
                [0.0, 0.0, 3.0],
                [0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                1.0,
                1.0,
                0.1,
                20.0,
            )
            .expect("perspective camera");
            place_box(&mut scene.instances[0], receiver, receiver_scale);
            place_box(&mut scene.instances[1], caster, [0.2; 3]);
            let unshadowed =
                PreparedSynthetic::prepare_with_light(&device, &queue, 41, &scene, light)
                    .await
                    .expect("direct Sun prepare");
            let unshadowed_target =
                OffscreenTarget::new(&device, &unshadowed, 129, 129).expect("direct target");
            let direct = render_pixels(&device, &queue, &unshadowed, &unshadowed_target);
            scene.sun_shadows = true;
            let mut shadowed =
                PreparedSynthetic::prepare_with_light(&device, &queue, 41, &scene, light)
                    .await
                    .expect("cascades prepare");
            let target = OffscreenTarget::new(&device, &shadowed, 129, 129).expect("shadow target");
            let graph = shadowed
                .graph(&target, true)
                .expect("Sun shadow graph with readback");
            let passes = graph.pass_names().collect::<Vec<_>>();
            let forward = passes
                .iter()
                .position(|name| *name == "synthetic forward opaque")
                .expect("forward opaque pass");
            let mut shadow_passes = 0;
            for (index, name) in passes.iter().enumerate() {
                if name.starts_with("synthetic Sun shadow ")
                    || name.starts_with("synthetic Sun cascade ")
                    || *name == "synthetic Sun horizon heights"
                {
                    assert!(
                        graph
                            .dependencies
                            .contains(&(graph.pass_order[index], graph.pass_order[forward])),
                        "{name}"
                    );
                    shadow_passes += 1;
                }
            }
            assert_eq!(shadow_passes, SHADOW_PASSES);
            let shaded = render_pixels(&device, &queue, &shadowed, &target);
            if let Some(dir) = std::env::var_os("THRUM_SHADOW_CAPTURE_DIR") {
                let name = if sample_x == 84 { "near" } else { "far" };
                for (suffix, pixels) in [("direct", &direct), ("shadow", &shaded)] {
                    thrum_test_support::ppm::write(
                        std::path::Path::new(&dir).join(format!("{name}-{suffix}.ppm")),
                        [129, 129],
                        pixels,
                        thrum_test_support::ppm::Pixels::Rgba8,
                    )
                    .expect("optional shadow proof capture");
                }
            }
            let pixel = (64 * 129 + sample_x) * 4;
            assert!(
                direct[pixel] > 80,
                "receiver is Sun-lit before shadowing: {direct_pixel:?}",
                direct_pixel = &direct[pixel..pixel + 4]
            );
            assert!(
                u16::from(shaded[pixel]) + 25 < u16::from(direct[pixel]),
                "off-camera caster shadows receiver: direct={direct_pixel:?}, shadow={shadow_pixel:?}",
                direct_pixel = &direct[pixel..pixel + 4],
                shadow_pixel = &shaded[pixel..pixel + 4]
            );
            if sample_x == 84 {
                let other_light = SyntheticLight {
                    direction_to_light: [-1.0, 0.0, 1.0],
                    ..light
                };
                let other =
                    PreparedSynthetic::prepare_with_light(&device, &queue, 41, &scene, other_light)
                        .await
                        .expect("changed Sun prepare");
                let mut encoder =
                    device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                assert!(
                    matches!(
                        other.encode(&mut encoder, 41, &target, None),
                        Err(thrum_render::error::RenderError::StaleTarget)
                    ),
                    "target cannot sample a previous Sun projection"
                );

                scene.instances[1].current[3][0] = 50.0;
                scene.instances[1].current[3][2] = 50.0;
                let report = shadowed
                    .upload_instances(&queue, &scene.instances, &[1])
                    .expect("out-of-envelope presentation update is accepted");
                assert_eq!(report.changed_rows, 1);
                assert_eq!(report.clamped_shadow_casters, 1);
                assert!(
                    shadowed
                        .upload_instances(&queue, &scene.instances, &[1, 1])
                        .is_err()
                );
                let steady = shadowed
                    .upload_instances(&queue, &scene.instances, &[])
                    .expect("unchanged frame retains clamp telemetry");
                assert_eq!((steady.changed_rows, steady.clamped_shadow_casters), (0, 1));
                assert_ne!(
                    render_pixels(&device, &queue, &shadowed, &target),
                    shaded,
                    "moved caster must not remain at its previous GPU pose"
                );
            }
        }
        let mut off = SyntheticScene::grid(1).expect("off-state fixture");
        off.view = SyntheticView::perspective(
            [0.0, 0.0, 3.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            1.0,
            1.0,
            0.1,
            20.0,
        )
        .expect("camera");
        off.sun_shadows = true;
        let off_light = SyntheticLight {
            irradiance: [0.0; 3],
            ..light
        };
        let off_prepared =
            PreparedSynthetic::prepare_with_light(&device, &queue, 41, &off, off_light)
                .await
                .expect("disabled Sun prepare");
        let off_target =
            OffscreenTarget::new(&device, &off_prepared, 65, 33).expect("off-state target");
        let caster_cull = SHADOW_PASSES;
        let forward = caster_cull + 1;
        assert_eq!(
            off_prepared
                .graph(&off_target, false)
                .expect("off-state graph")
                .dependencies,
            (0..forward)
                .map(|pass| (pass, forward))
                .chain([
                    (caster_cull, forward + 2),
                    (caster_cull, forward + 3),
                    (forward, forward + 1),
                    (forward, forward + 3),
                ])
                .collect::<Vec<_>>(),
            "configured shadow and horizon maps remain ready for a live Sun activation"
        );
    });
}

#[test]
fn cascade_overlap_keeps_caster_occlusion_across_split() {
    pollster::block_on(async {
        let Some(thrum_test_support::Opened { device, queue, .. }) = thrum_test_support::open(
            "cascade_overlap_keeps_caster_occlusion_across_split",
            None,
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction {
                features: Some(wgpu::Features::empty()),
                ..Default::default()
            },
        ) else {
            return;
        };
        let light = SyntheticLight {
            direction_to_light: [1.0, 0.0, 1.0],
            irradiance: [4.0; 3],
        };
        for depth in [5.5_f32, 5.732, 5.95] {
            let mut scene = SyntheticScene::grid(2).expect("two boxes");
            scene.view = SyntheticView::perspective(
                [0.0, 0.0, 3.0],
                [0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                1.0,
                1.0,
                0.1,
                20.0,
            )
            .expect("camera");
            let receiver_z = 3.0 - depth;
            place_box(
                &mut scene.instances[0],
                [0.0, 0.0, receiver_z],
                [0.5, 0.5, 0.01],
            );
            place_box(
                &mut scene.instances[1],
                [1.0, 0.0, receiver_z + 1.0],
                [0.2; 3],
            );
            let direct = PreparedSynthetic::prepare_with_light(&device, &queue, 41, &scene, light)
                .await
                .expect("direct prepare");
            let direct_target = OffscreenTarget::new(&device, &direct, 129, 129).expect("target");
            let before = render_pixels(&device, &queue, &direct, &direct_target);
            scene.sun_shadows = true;
            let shadowed =
                PreparedSynthetic::prepare_with_light(&device, &queue, 41, &scene, light)
                    .await
                    .expect("shadowed prepare");
            let shadow_target = OffscreenTarget::new(&device, &shadowed, 129, 129).expect("target");
            let after = render_pixels(&device, &queue, &shadowed, &shadow_target);
            let center = (64 * 129 + 64) * 4;
            assert!(before[center] > 80, "direct receiver at depth {depth}");
            assert!(
                u16::from(after[center]) + 25 < u16::from(before[center]),
                "caster must stay visible through cascade blend at depth {depth}"
            );
        }
    });
}

fn submit_wait(device: &wgpu::Device, queue: &wgpu::Queue, encoder: wgpu::CommandEncoder) {
    let submission = queue.submit([encoder.finish()]);
    device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(std::time::Duration::from_secs(10)),
        })
        .expect("explicit GPU host operation must succeed");
}
fn render_pixels(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &PreparedSynthetic,
    target: &OffscreenTarget,
) -> Vec<u8> {
    let extent = target.extent();
    let target = OffscreenTarget::new(device, prepared, extent[0], extent[1])
        .expect("one target belongs to its preparation");
    render_pixels_bound(device, queue, prepared, &target)
}

fn render_pixels_bound(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &PreparedSynthetic,
    target: &OffscreenTarget,
) -> Vec<u8> {
    let mut pixels = target.readback(device);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    prepared
        .encode_with_readback(&mut encoder, 41, target, None, &mut pixels)
        .expect("explicit GPU host operation must succeed");
    submit_wait(device, queue, encoder);
    pixels
        .try_collect(41)
        .expect("pixel map must succeed")
        .expect("submission completed pixel map")
}
fn assert_pixel(rgba: &[u8], width: usize, x: usize, y: usize, expected: [u8; 4]) {
    let offset = (y * width + x) * 4;
    for (actual, expected) in rgba[offset..offset + 4].iter().zip(expected) {
        assert!(
            actual.abs_diff(expected) <= 2,
            "pixel ({x},{y}) got {:?}, expected channel {expected}",
            &rgba[offset..offset + 4]
        );
    }
}
#[expect(
    clippy::print_stderr,
    reason = "the opt-in GPU evidence harness explicitly reports bounded timing diagnostics"
)]
fn report(name: &str, samples: &[f64]) {
    if samples.is_empty() {
        return;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    eprintln!(
        "{name}: n={} min={:.0} median={:.0} p95={:.0} max={:.0}",
        sorted.len(),
        sorted[0],
        sorted[sorted.len() / 2],
        sorted[(sorted.len() * 95 / 100).min(sorted.len() - 1)],
        sorted[sorted.len() - 1]
    );
}
/// Independent f64 evaluation of the literal specification, without the shader's
/// Smith cancellation. Default texture texels are all multiplicative identities.
fn reference_pixel(material: &MaterialRecord, normal: [f64; 3], light: SyntheticLight) -> [u8; 4] {
    let dot = |a: [f64; 3], b: [f64; 3]| a.into_iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    let normalize = |a: [f64; 3]| {
        let length = dot(a, a).sqrt();
        a.map(|v| v / length)
    };
    let n = normalize(normal);
    let l = normalize(light.direction_to_light.map(f64::from));
    let v = [0.0, 0.0, -1.0];
    let ci = dot(n, l).max(0.0);
    let co = dot(n, v).max(0.0);
    let mut out = [0.0; 3];
    for (channel, output) in out.iter_mut().enumerate() {
        let mut radiance = f64::from(material.emissive_cutoff[channel]);
        if ci > 0.0 && co > 0.0 {
            let h = normalize(std::array::from_fn(|i| l[i] + v[i]));
            let ch = dot(n, h).clamp(0.0, 1.0);
            let vh = dot(v, h).clamp(0.0, 1.0);
            let a2 = f64::from(material.surface[1]).max(0.045).powi(4);
            let d = a2 / (std::f64::consts::PI * (1.0 + ch * ch * (a2 - 1.0)).powi(2));
            let g = 2.0 * ci * co
                / (ci * (a2 + (1.0 - a2) * co * co).sqrt()
                    + co * (a2 + (1.0 - a2) * ci * ci).sqrt());
            let m = f64::from(material.surface[2]);
            let base = f64::from(material.base_rgba[channel]);
            let f0 = 0.04 * (1.0 - m) + base * m;
            let f = f0 + (1.0 - f0) * (1.0 - vh).powi(5);
            radiance += ((1.0 - m) * (1.0 - f) * base / std::f64::consts::PI
                + d * g * f / (4.0 * ci * co))
                * f64::from(light.irradiance[channel])
                * ci;
        }
        *output = radiance;
    }
    reference_display(out, 1.0)
}

/// Independent literal f64 scene-to-SDR policy, with no shader rearrangement.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the oracle clamps display output and rounds it to [0,255]"
)]
fn reference_display(radiance: [f64; 3], exposure: f64) -> [u8; 4] {
    let exposed = radiance.map(|v| v * exposure);
    let luminance = exposed[0] * 0.2126 + exposed[1] * 0.7152 + exposed[2] * 0.0722;
    let tone = exposed.map(|v| v / (1.0 + luminance));
    let peak = tone.into_iter().fold(1.0, f64::max);
    let rgb = tone.map(|v| {
        let linear = (v / peak).clamp(0.0, 1.0);
        let encoded = if linear <= 0.003_130_8 {
            12.92 * linear
        } else {
            1.055 * linear.powf(1.0 / 2.4) - 0.055
        };
        (encoded * 255.0).round() as u8
    });
    [rgb[0], rgb[1], rgb[2], 255]
}
