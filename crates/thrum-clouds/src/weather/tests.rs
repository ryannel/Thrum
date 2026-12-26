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
        tower: None,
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
            tower: None,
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
    for cache in [false, true] {
        let source = weather_shader(
            HeapedForm::Plumes,
            super::ColumnOpticalDepth::Complete,
            cache,
        );
        let module = naga::front::wgsl::parse_str(&source).expect("weather WGSL");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .expect("valid weather compute");
        let (_, payload) = module
            .types
            .iter()
            .find(|(_, ty)| ty.name.as_deref() == Some("ColumnPayload"))
            .expect("weather column payload");
        let naga::TypeInner::Struct { span, .. } = payload.inner else {
            panic!("column payload must be a struct");
        };
        assert_eq!(span as usize, super::COLUMN_BYTES);
    }
    let source = weather_shader(
        HeapedForm::Plumes,
        super::ColumnOpticalDepth::Complete,
        true,
    );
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
    /// One device case for the weather map's submitted columns: plume columns
    /// match the model at each texel, only changed column payloads are stored,
    /// and a discarded recentre leaves the submitted columns unchanged.
    fn weather_columns_match_the_model_store_changes_only_and_survive_discarded_recentres() {
        check_plume_columns();
        metal_column_retention(false);
        metal_column_retention(true);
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
            coarse: Vec::new(),
            coarse_slots: 0,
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
            tower: None,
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

#[cfg(target_os = "macos")]
fn metal_column_retention(check_discard: bool) {
    use super::{
        COLUMN_BYTES, ColumnOpticalDepth, WeatherMap, WeatherProfile, WeatherVolumeProfile,
    };
    use std::{io::Write as _, time::Duration};
    use thrum_cloud_model::{Parameters, Profile, State, Type};
    use thrum_render::{contribution::EffectTime, runtime::DeviceSite};
    use thrum_test_support::readback::{Mip, buffer, texture};

    let Some(gpu) = thrum_test_support::open(
        "weather column retention",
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
    let size = 32;
    let levels = 2;
    let plane = (size * size) as usize;
    let read = |map: &WeatherMap| {
        map.textures()
            .each_ref()
            .map(|t| texture(&gpu.device, &gpu.queue, t, Mip::level(0), ..))
    };
    let frame = Duration::from_secs_f64(1.0 / 60.0);
    let time = |tick| EffectTime {
        epoch: 1,
        timeline: 1,
        tick,
        tick_duration: frame,
        alpha: 0.0,
        display_phase: 0.0,
        capture: false,
    };
    let record = |map: &mut WeatherMap, tick, state: &State, x, submit| {
        map.upload(&gpu.queue, time(tick), state, [x, 16.0])
            .expect("weather upload");
        assert!(map.runs(), "the recording selects column updates");
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        map.encode(&mut encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default()));
        if submit {
            gpu.queue.submit([encoder.finish()]);
            map.submitted();
        }
    };
    let run = |discard| {
        let types = vec![
            Type {
                base: 1700.0,
                depth: [900.0, 2600.0],
                deck: 0.5,
                ..fair
            },
            fair,
        ];
        let mut map = WeatherMap::new_with_heaped_form(
            &DeviceSite::untracked(gpu.device.clone()),
            39,
            model,
            types,
            WeatherProfile {
                size,
                texels: vec![480.0, 3200.0],
                maximum_age: 0.5,
            },
            WeatherVolumeProfile {
                size: 16,
                voxels: vec![480.0],
                parts: [1, 1],
                key_interval: 2,
                coarse: Vec::new(),
                coarse_slots: 0,
            },
            (HeapedForm::Plumes, ColumnOpticalDepth::DeckOnly),
        )
        .expect("plume map");
        map.rebuild(1, 1);
        let mut state = State::new(
            Parameters {
                coverage: if check_discard { 0.69 } else { 0.5 },
                kind: if check_discard { 0.0 } else { 1.0 },
                wind: [0.0; 2],
                time_scale: 1.0,
                tower: None,
            },
            5.0,
            0,
        )
        .expect("weather");
        record(&mut map, 0, &state, 0.0, true);
        let prior = (!check_discard).then(|| read(&map));
        if discard {
            record(&mut map, 0, &state, -1.0, false);
        }
        state.step(1, frame.as_secs_f64()).expect("weather step");
        record(&mut map, 1, &state, 0.0, true);
        let current = read(&map);
        if let Some(prior) = prior {
            let mut visits = 0;
            let mut changes = 0;
            let mut stores = 0;
            assert_eq!(map.column_cache().len(), levels);
            for (lev, cache) in map.column_cache().iter().enumerate() {
                let bytes = buffer(&gpu.device, &gpu.queue, cache, ..);
                let (start, count) = map.pending.ranges[lev];
                visits += size * count;
                for (column, entry) in bytes.as_chunks::<COLUMN_BYTES>().0.iter().enumerate() {
                    let at = lev * plane + column;
                    let differs = |field: usize, index: usize| {
                        prior[field][16 * index..16 * (index + 1)]
                            != current[field][16 * index..16 * (index + 1)]
                    };
                    let changed = differs(0, at)
                        || differs(2, at)
                        || (0..3).any(|layer| differs(1, at + layer * levels * plane));
                    let row = u32::try_from(column / size as usize).expect("bounded column");
                    let visited = (row + size - start) % size < count;
                    let stored =
                        u32::from_le_bytes(entry[56..60].try_into().expect("store stamp")) == 1;
                    assert!(!changed || visited, "untouched row changed");
                    assert_eq!(stored, changed, "a store is issued iff the payload changes");
                    changes += u32::from(changed);
                    stores += u32::from(stored);
                }
            }
            assert!(0 < changes && changes < visits);
            writeln!(std::io::stderr().lock(),
                "Metal seed 39, tick 1: {visits} visits, {changes} changed payloads, {stores} stores of {COLUMN_BYTES}-byte columns"
            ).expect("readback record");
        }
        current
    };
    let straight = run(false);
    if check_discard {
        let interrupted = run(true);
        let differences = straight
            .each_ref()
            .iter()
            .zip(&interrupted)
            .map(|(a, b)| {
                a.as_chunks::<16>()
                    .0
                    .iter()
                    .zip(b.as_chunks::<16>().0)
                    .filter(|(x, y)| x != y)
                    .count()
            })
            .collect::<Vec<_>>();
        writeln!(std::io::stderr().lock(), "Metal column, optical and identity texel differences after discarded recenter: {differences:?}")
            .expect("record the comparison");
        assert_eq!(differences, [0; 3]);
    }
}
