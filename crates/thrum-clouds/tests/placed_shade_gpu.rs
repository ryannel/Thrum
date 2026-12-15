//! A leaning, internally uneven volume exercises the same density in both GPU marches.

#[cfg(target_os = "macos")]
mod placed_fixture;
#[cfg(target_os = "macos")]
mod scene_fixture;

thrum_test_support::macos_gpu_test! {
    fn a_twenty_degree_sun_sees_the_leaning_volume() {
        run(20.0, &[(1.0, [25.0, 40.0]), (0.0, [0.0, 10.0])]);
    }
}
thrum_test_support::macos_gpu_test! {
    fn a_sixty_degree_sun_sees_the_leaning_volume() {
        run(60.0, &[(1.0, [25.0, 40.0]), (0.0, [0.0, 10.0])]);
    }
}
thrum_test_support::macos_gpu_test! {
    fn a_twenty_degree_sun_and_trace_read_the_same_blend() {
        run(20.0, &[(0.5, [0.0, 40.0])]);
    }
}
thrum_test_support::macos_gpu_test! {
    fn a_sixty_degree_sun_and_trace_read_the_same_blend() {
        run(60.0, &[(0.5, [0.0, 40.0])]);
    }
}
thrum_test_support::macos_gpu_test! {
    fn local_volume_traversal_keeps_placed_cloud_and_shadow_in_clear_weather() {
        use std::sync::Arc;
        use thrum_cloud_model::{Field, HeapedForm, State};

        let Some(gpu) = thrum_test_support::open(
            "placed cloud in empty procedural bins",
            Some(wgpu::Backend::Metal),
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction::default(),
        ) else {
            return;
        };
        let mut fixture = placed_fixture::Fixture::new();
        fixture.heaped_form = HeapedForm::Plumes;
        let field = Field::new(fixture.config.seed, fixture.config.model, fixture.config.types.clone())
            .expect("model");
        let elevation = 20.0_f32.to_radians();
        let sun = [elevation.cos(), elevation.sin(), 0.0];
        let (mut host, input) = pollster::block_on(fixture.submit(&gpu, [25.0, 40.0], true, true, sun));
        compare_sun(&gpu, &input, &fixture, &field, sun, 1.0);
        compare_trace(&gpu, &input, &field, &fixture, 1.0);

        let mut clear = State::new(fixture.state.parameters(), 0.5, 16).expect("clear state");
        clear.step(1, 1.0).expect("match the placed tick");
        input.publish(Arc::new(clear)).expect("clear the held caster");
        let output = placed_fixture::output(&gpu);
        let full_turn = sun_strip_full_turn(&fixture.config.sun);
        let mut now = std::time::Duration::from_secs(2);
        for _ in 0..full_turn {
            placed_fixture::frame(&gpu, &mut host, &output, now);
            now += std::time::Duration::from_millis(16);
        }
        let depth = placed_fixture::ground(&gpu, &input);
        assert!(depth.as_chunks::<8>().0.iter().all(|texel| texel[..2] == [0, 0]));
        let sky = input.sky_products().expect("replacement trace");
        let bytes = thrum_test_support::readback::texture(
            &gpu.device,
            &gpu.queue,
            &sky.fresh_transport,
            thrum_test_support::readback::Mip::level(0),
            ..,
        );
        let clear_transmission = 0x3c00_u16.to_le_bytes();
        assert!(bytes.as_chunks::<8>().0.iter().all(|texel| texel[6..8] == clear_transmission));
        host.source_mut().view = placed_fixture::column_view(180.0);
        placed_fixture::frame(&gpu, &mut host, &output, now);
        let moved = placed_fixture::ground(&gpu, &input);
        assert_eq!(moved, depth, "moving the window revived a cleared caster");
    }
}
thrum_test_support::macos_gpu_test! {
    fn paused_camera_uses_the_current_placed_form_and_sun_windows() {
        use placed_fixture::{Fixture, column_view, frame, ground, output};
        use std::time::Duration;

        let Some(gpu) = thrum_test_support::open(
            "paused placed shade",
            Some(wgpu::Backend::Metal),
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction::default(),
        ) else {
            return;
        };
        let fixture = Fixture::new();
        let elevation = 20.0_f32.to_radians();
        let sun = [elevation.cos(), elevation.sin(), 0.0];
        let range = [25.0, 40.0];
        let (mut host, input) = pollster::block_on(fixture.submit(&gpu, range, true, true, sun));
        input.observe_cost_work();
        let output = output(&gpu);
        let read_ground = |input: &thrum_clouds::WeatherInput| {
            let (_, mapping) = input.ground_product().expect("ground mapping");
            (
                ground(&gpu, input),
                thrum_test_support::readback::buffer(&gpu.device, &gpu.queue, &mapping, ..),
            )
        };
        let sun_profile = &fixture.config.sun;
        let full_level_work: [u64; 3] = std::array::from_fn(|level| {
            u64::from(sun_profile.size)
                * u64::from(sun_profile.size)
                * u64::from(sun_profile.levels[level].slices)
        });
        let full_turn = sun_strip_full_turn(sun_profile);
        assert_eq!(input.shapes_report().expect("volume report").volume_instances, 1);
        let (volume, initial_mapping) = read_ground(&input);
        let mut now = Duration::from_secs(1);
        let mut previous_mapping = initial_mapping;
        for (camera_z, moves_windows) in [(36.0, false), (180.0, true)] {
            host.source_mut().view = column_view(camera_z);
            frame(&gpu, &mut host, &output, now);
            let report = input.shapes_report().expect("column report");
            assert_eq!(report.volume_instances, 0);
            // The first move changes the form at fixed origins. The next
            // moves Sun windows while the already-column placement is unchanged.
            assert_eq!(report.placed_map_updated, !moves_windows);
            assert_eq!(report.placement_upload_bytes > 0, !moves_windows);
            assert_eq!(input.placed_map().expect("placed state").2.tick(), fixture.state.tick());
            let work = input.cost_work().expect("Sun path work on camera move");
            if moves_windows {
                assert_eq!(
                    work[2].1, full_level_work[0],
                    "shifted Sun window must refill in its frame"
                );
                assert!(work[5].1 > 0, "ground field must recompose after window refill");
            } else {
                for level in 0..3 {
                    assert!(
                        work[2 + level].1 > 0 && work[2 + level].1 < full_level_work[level],
                        "placed-map change wrote {} work units on level {level} (full={})",
                        work[2 + level].1,
                        full_level_work[level]
                    );
                }
                for step in 1..full_turn {
                    now += Duration::from_millis(16);
                    frame(&gpu, &mut host, &output, now);
                    let drain = input.shapes_report().expect("drain report");
                    assert_eq!(drain.placement_upload_bytes, 0);
                    assert!(!drain.placed_map_updated);
                    let drain_work = input.cost_work().expect("Sun path work during strip turn");
                    for level in 0..3 {
                        assert!(
                            drain_work[2 + level].1 < full_level_work[level],
                            "strip frame {step} refilled level {level}"
                        );
                    }
                }
            }
            let (actual, mapping) = read_ground(&input);
            let (_fresh, reference) = pollster::block_on(
                fixture.submit_at(&gpu, range, true, true, sun, camera_z),
            );
            let (expected, expected_mapping) = read_ground(&reference);
            let (texels, _) = expected.as_chunks::<8>();
            assert!(texels.iter().any(|texel| texel[..2] != [0, 0]));
            assert!(moves_windows || expected != volume, "the two forms must cast different shade");
            assert!(actual == expected, "stale ground field at fixed tick, camera z={camera_z}");
            assert_eq!(mapping, expected_mapping, "ground mapping at camera z={camera_z}");
            // The far-value slot can change with the density even if the windows stay put.
            assert_eq!(mapping[64..] != previous_mapping[64..], moves_windows);

            now += Duration::from_millis(16);
            frame(&gpu, &mut host, &output, now);
            let unchanged = input.shapes_report().expect("unchanged report");
            assert_eq!(unchanged.placement_upload_bytes, 0);
            assert!(!unchanged.placed_map_updated);
            let idle_work = input.cost_work().expect("Sun path work at still camera");
            for &(pass, count) in &idle_work[2..] {
                assert_eq!(count, 0, "still camera wrote {count} work units in {pass}");
            }
            let (repeated, repeated_mapping) = read_ground(&input);
            assert!(repeated == actual, "unchanged camera changed ground optical depth");
            assert_eq!(repeated_mapping, mapping);
            previous_mapping = mapping;
            now += Duration::from_millis(16);
        }
    }
}

#[cfg(target_os = "macos")]
fn sun_strip_full_turn(sun: &thrum_clouds::SunProfile) -> u32 {
    sun.levels
        .iter()
        .map(|level| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped strip count fits in u32"
            )]
            let strip = ((1.0 / 60.0) / level.maximum_age * f64::from(sun.size))
                .ceil()
                .clamp(1.0, f64::from(sun.size - 1)) as u32;
            sun.size.div_ceil(strip)
        })
        .max()
        .expect("three Sun levels")
}

#[cfg(target_os = "macos")]
fn run(elevation: f32, arms: &[(f64, [f64; 2])]) {
    use placed_fixture::Fixture;
    let Some(gpu) = thrum_test_support::open(
        "placed Sun and trace",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let fixture = Fixture::new();
    let field = thrum_cloud_model::Field::new(
        fixture.config.seed,
        fixture.config.model,
        fixture.config.types.clone(),
    )
    .expect("model");
    let radians = elevation.to_radians();
    let sun = [radians.cos(), radians.sin(), 0.0];
    let mut controls = Vec::new();
    pollster::block_on(async {
        for &(weight, range) in arms {
            let (_host, input) = fixture.submit(&gpu, range, true, true, sun).await;
            controls.push(compare_sun(&gpu, &input, &fixture, &field, sun, weight));
            compare_trace(&gpu, &input, &field, &fixture, weight);
        }
    });
    if let [volume, column] = controls.as_slice() {
        assert!(
            volume.iter().zip(column).any(|(a, b)| (a - b).abs() > 0.03),
            "a footprint substitution must fail on the oblique probes"
        );
    }
}

#[cfg(target_os = "macos")]
fn compare_sun(
    gpu: &thrum_test_support::Opened,
    input: &thrum_clouds::WeatherInput,
    fixture: &placed_fixture::Fixture,
    field: &thrum_cloud_model::Field,
    sun: [f32; 3],
    weight: f64,
) -> Vec<f64> {
    use thrum_cloud_model::{Density, Sample};
    let (_, buffer) = input.ground_product().expect("mapping");
    let bytes = thrum_test_support::readback::buffer(&gpu.device, &gpu.queue, &buffer, ..);
    let map: thrum_render::atmosphere::GpuSunMapping = bytemuck::pod_read_unaligned(&bytes);
    let raw = placed_fixture::ground(gpu, input);
    let side = placed_fixture::GROUND;
    let direction = sun.map(f64::from);
    let spacing = f64::from(map.near[2]) / f64::from(side / 2);
    let mut values = Vec::new();
    for z in 4..12 {
        for x in 1..15 {
            let texture_before = usize::try_from((z * side + x) * 8).expect("texel");
            let actual = fp16(&raw[texture_before..][..2]);
            let xx = f64::from(map.near[0]) + (f64::from(x) + 0.5) * spacing;
            let zz = f64::from(map.near[1]) + (f64::from(z) + 0.5) * spacing;
            let mut expected = 0.0;
            // A ground texel averages four cached rays at half a path texel.
            for dx in [-5.0, 5.0] {
                for dz in [-5.0, 5.0] {
                    let ray = Sample {
                        tick: fixture.state.tick(),
                        origin: [xx + dx, f64::from(map.plane_drift[0]), zz + dz],
                        direction,
                        length: 160.0 / direction[1],
                        steps: 768,
                    };
                    expected += field.optical_depth(
                        &ray,
                        &fixture.state,
                        Density::Uneroded,
                        |_| Some(&fixture.shape),
                        weight,
                    ) * 0.25;
                }
            }
            // The cache filters discretely stepped, trilinear R8 samples. The model uses exact
            // vertical slabs. Their absolute tolerance is small beside a second column.
            assert!(
                (actual - expected).abs() < 0.10 + 0.15 * expected,
                "Sun {sun:?}, weight {weight}: {x}, {z}: {actual} versus {expected}"
            );
            values.push(actual);
        }
    }
    assert!(
        values.iter().any(|&value| value > 0.1),
        "the selected body casts shade"
    );
    values
}

#[cfg(target_os = "macos")]
fn compare_trace(
    gpu: &thrum_test_support::Opened,
    input: &thrum_clouds::WeatherInput,
    field: &thrum_cloud_model::Field,
    fixture: &placed_fixture::Fixture,
    weight: f64,
) {
    use thrum_cloud_model::{Density, Sample};
    let sky = input.sky_products().expect("submitted trace");
    let texture = &sky.fresh_transport;
    let bytes = thrum_test_support::readback::texture(
        &gpu.device,
        &gpu.queue,
        texture,
        thrum_test_support::readback::Mip::level(0),
        ..,
    );
    let side = texture.width() as usize;
    let index = ((side / 2) * side + side / 2) * 8;
    assert_eq!(side % 2, 1, "one trace ray is exactly vertical");
    let actual = -fp16(&bytes[index + 6..index + 8]).ln();
    let expected = field.query([0.0; 3], &fixture.state).optical_depth;
    let allowance = 0.09;
    assert!(actual.is_finite() && actual > expected * 0.60);
    assert!(
        actual <= expected + allowance,
        "drawn {actual} exceeds headless {expected}"
    );
    assert!(
        actual * 2.0 > expected + allowance,
        "double density must fail"
    );
    // Reconstruct off-axis pixel rays in the camera's -X/right and -Z/up
    // basis. Require an occupied core and clear air at least one source texel
    // beyond the most distant occupied footprint column.
    let tangent = f64::from(placed_fixture::TRACE_FOV * 0.5).tan();
    let mut occupied = 0;
    let mut clear = 0;
    for y in (1..side - 1).step_by(2) {
        for x in (1..side - 1).step_by(2) {
            let u = (x as f64 + 0.5) / side as f64;
            let v = (y as f64 + 0.5) / side as f64;
            let ray = [(1.0 - 2.0 * u) * tangent, 1.0, (2.0 * v - 1.0) * tangent];
            let norm = ray
                .into_iter()
                .map(|value| value * value)
                .sum::<f64>()
                .sqrt();
            let at = (y * side + x) * 8 + 6;
            let drawn = -fp16(&bytes[at..at + 2]).ln();
            let sample = Sample {
                tick: fixture.state.tick(),
                origin: [0.0, 40.0, 0.0],
                direction: ray.map(|value| value / norm),
                length: 200.0 * norm,
                steps: 160,
            };
            let depth = field.optical_depth(
                &sample,
                &fixture.state,
                Density::Uneroded,
                |_| Some(&fixture.shape),
                weight,
            );
            if depth > 0.24 {
                assert!(
                    drawn > 0.04,
                    "weight {weight} missed a known body at {x}, {y}"
                );
                occupied += 1;
            }
            // The fixture's occupied z range is [-40, 40], no occupied
            // column starts below y=100, and a source texel spans 20 metres.
            if (60.0 * ray[2]).abs() > 60.0 {
                assert!(
                    drawn < 0.002,
                    "weight {weight} drew in clear air at {x}, {y}"
                );
                clear += 1;
            }
        }
    }
    assert!(occupied > 8 && clear > 8, "fixture must witness both cases");
}

#[cfg(target_os = "macos")]
fn fp16(bytes: &[u8]) -> f64 {
    let bits = u16::from_le_bytes(bytes.try_into().expect("fp16"));
    let exp = i32::from((bits >> 10) & 31);
    let fraction = f64::from(bits & 1023) / 1024.0;
    if exp == 0 {
        fraction * 2.0_f64.powi(-14)
    } else {
        (1.0 + fraction) * 2.0_f64.powi(exp - 15)
    }
}
