use super::{HeapedForm, Uniform, weather_shader};

#[test]
fn row_cadence_bounds_weather_time_through_variable_rates_and_hitches() {
    use super::{RowStamp, update_rows};
    use thrum_cloud_model::Parameters;
    let parameters = Parameters {
        coverage: 0.0,
        kind: 0.0,
        wind: [0.0; 2],
        time_scale: 1.0,
    };
    for age in [0.5, 8.0 / 120.0, 32.0 / 120.0, 128.0 / 120.0] {
        let mut time = 0.0;
        let mut rows = vec![
            RowStamp {
                tick: 0,
                time,
                parameters,
                procedural_share: 1.0,
            };
            256
        ];
        let mut full = 0;
        for tick in 1..=10000 {
            let dt = match (tick / 1000) % 5 {
                0 => 1.0 / 60.0,
                1 => 8.0 / 60.0,
                2 => 1.0,
                3 => [0.001, 0.01, 0.02, 0.005, 0.04]
                    [usize::try_from(tick % 5).expect("bounded index")],
                _ => match tick % 17 {
                    0 => 0.0,
                    1 => 0.49,
                    2 => 0.001,
                    3 => 1.0,
                    4 => 8.0 / 60.0,
                    5 => 5.0,
                    _ => 1.0 / 60.0,
                },
            };
            time += dt;
            let (_, count) = update_rows(
                &mut rows,
                RowStamp {
                    tick,
                    time,
                    parameters,
                    procedural_share: 1.0,
                },
                dt,
                age,
                false,
            );
            if dt == 0.0 {
                assert_eq!(count, 0, "paused weather writes nothing");
            }
            if count == 256 {
                full += 1;
            }
            assert!(
                rows.iter().all(|r| time - r.time <= age + 1e-10),
                "weather-time age bound at tick {tick}, dt {dt}, cadence {age}"
            );
        }
        assert!(full > 0, "hitch must refill");
    }
}

#[test]
fn coherent_global_ramp_does_not_leave_half_second_old_rows() {
    use super::{RowStamp, ramp_row_age, update_rows};
    use thrum_cloud_model::Parameters;

    let mut previous = RowStamp {
        tick: 0,
        time: 0.0,
        procedural_share: 1.0,
        parameters: Parameters {
            coverage: 0.72,
            kind: 0.0,
            wind: [10.0, 0.0],
            time_scale: 1.0,
        },
    };
    let mut rows = vec![previous; 256];
    let dt = 1.0 / 60.0;
    for tick in 1..=160 {
        let mut next = previous;
        next.tick = tick;
        next.time += dt;
        next.parameters.coverage -= 0.002 * dt;
        let age = 0.5_f64.min(ramp_row_age(previous, next, dt));
        let (_, count) = update_rows(&mut rows, next, dt, age, false);
        assert!(count > 9 && count < 256, "refresh a larger strip");
        assert!(
            rows.iter()
                .all(|row| row.parameters.coverage - next.parameters.coverage <= 0.00005),
            "the rotating strips sample close points of the coverage ramp"
        );
        previous = next;
    }
    assert!(
        ramp_row_age(previous, previous, dt).is_infinite(),
        "steady controls retain the profile cadence"
    );
}

#[test]
fn shader_validates_and_uniform_offsets_match_rust() {
    use wgpu::naga;
    let source = weather_shader(HeapedForm::Plumes, super::ColumnOpticalDepth::Complete);
    let module = naga::front::wgsl::parse_str(&source).expect("weather WGSL");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .expect("valid weather compute");
    thrum_test_support::records::named(
        "weather shader",
        &source,
        &[thrum_test_support::record!(
            Uniform as "Params",
            integers,
            rows,
            generation,
            regions,
            lattice_time,
            grid,
            deck,
            material
        )],
    );
}

thrum_test_support::macos_gpu_test! {
    fn plume_columns_match_the_model_at_each_submitted_texel() {
        check_plume_columns();
    }
}

#[cfg(target_os = "macos")]
fn check_plume_columns() {
    use super::{WeatherMap, WeatherProfile, WeatherVolumeProfile};
    use std::{io::Write as _, time::Duration};
    use thrum_cloud_model::{Field, Parameters, Profile, State, Type};
    use thrum_render::{contribution::EffectTime, runtime::DeviceSite};
    use thrum_test_support::readback::{Mip, texture};

    let Some(gpu) = thrum_test_support::open(
        "plume weather columns",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    ) else {
        return;
    };
    let model = Profile {
        pitch: 4600.0,
        puff_fade: 300.0,
        puff_erosion: 0.85,
        period: 1800.0,
        detail_mean: 0.5,
        erosion: 0.61,
    };
    let fair = Type {
        base: 1600.0,
        depth: [1450.0, 3800.0],
        liquid_water: 0.00032,
        droplet_radius: 0.000_012,
        deck: 0.0,
        profile: [0.25, 0.47],
    };
    let types = vec![
        Type {
            base: 1700.0,
            depth: [900.0, 2600.0],
            deck: 0.5,
            ..fair
        },
        fair,
    ];
    let field = Field::new(39, model, types.clone())
        .expect("valid field")
        .with_heaped_form(HeapedForm::Plumes);
    let texels = vec![480.0, 3200.0];
    let size = 32;
    let mut map = WeatherMap::new_with_heaped_form(
        &DeviceSite::untracked(gpu.device.clone()),
        39,
        model,
        types,
        WeatherProfile {
            size,
            texels: texels.clone(),
            maximum_age: 0.5,
        },
        WeatherVolumeProfile {
            size: 16,
            voxels: vec![480.0],
            parts: [1, 1],
            key_interval: 2,
        },
        (HeapedForm::Plumes, super::ColumnOpticalDepth::Complete),
    )
    .expect("plume map");
    map.rebuild(1, 1);
    let mut state = State::new(
        Parameters {
            coverage: 0.5,
            kind: 1.0,
            wind: [0.0; 2],
            time_scale: 1.0,
        },
        5.0,
        0,
    )
    .expect("fair weather");
    let frame = Duration::from_secs_f64(1.0 / 60.0);
    for tick in 0..=2 {
        if tick > 0 {
            state.step(tick, frame.as_secs_f64()).expect("weather step");
        }
        let time = EffectTime {
            epoch: 1,
            timeline: 1,
            tick,
            tick_duration: frame,
            alpha: 0.0,
            display_phase: 0.0,
            capture: false,
        };
        map.upload(&gpu.queue, time, &state, [0.0, 16.0])
            .expect("weather upload");
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        map.encode(&mut encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default()));
        gpu.queue.submit([encoder.finish()]);
        map.submitted();
        let columns = texture(
            &gpu.device,
            &gpu.queue,
            &map.textures()[0],
            Mip::level(0),
            ..,
        );
        let optical = texture(
            &gpu.device,
            &gpu.queue,
            &map.textures()[1],
            Mip::level(0),
            ..,
        );
        let mut errors = [0.0_f64; 3];
        let mut counts = [0; 2];
        for (level, (&texel, origin)) in texels.iter().zip(map.origins()).enumerate() {
            for y in 0..size {
                let stamp = map.row_stamps()[level][y as usize];
                for x in 0..size {
                    let air = [
                        origin[0] + (f64::from(x) + 0.5) * texel,
                        origin[1] + (f64::from(y) + 0.5) * texel,
                    ];
                    let source = field.procedural_parts(
                        air,
                        stamp.time,
                        stamp.parameters,
                        stamp.procedural_share,
                    );
                    let at = 16 * (level * (size * size) as usize + (y * size + x) as usize);
                    let read = |bytes: &[u8], channel| {
                        let start = at + channel * 4_usize;
                        f64::from(f32::from_le_bytes(
                            bytes[start..start + 4].try_into().expect("float"),
                        ))
                    };
                    let coverage = read(&columns, 2);
                    assert_eq!(
                        coverage > 0.0,
                        source.column.coverage > 0.0,
                        "texel {level}:{x},{y}"
                    );
                    counts[usize::from(coverage > 0.0)] += 1;
                    let actual = [read(&columns, 1), coverage, read(&optical, 1)];
                    let expected = [
                        source.column.top,
                        source.column.coverage,
                        source.column.optical_depth,
                    ];
                    for (i, bound) in [0.003, 0.000_009, 0.000_5 + 6e-6 * expected[2]]
                        .into_iter()
                        .enumerate()
                    {
                        let error = (actual[i] - expected[i]).abs();
                        assert!(
                            error <= bound,
                            "tick {} texel {level}:{x},{y} channel {i}: {} vs {}",
                            stamp.tick,
                            actual[i],
                            expected[i]
                        );
                        errors[i] = errors[i].max(error);
                    }
                }
            }
        }
        assert!(counts.into_iter().all(|count| count > 0));
        writeln!(std::io::stderr().lock(), "Metal tick {tick}: counts {counts:?}, max error [top, coverage, optical depth] {errors:?}").expect("readback record");
    }
}
