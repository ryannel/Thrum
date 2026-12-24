//! The drawn forward sheet and every filtered mip texel, on native and portable Metal.
use crate::support;
use std::fmt::Write as _;

#[test]
fn held_visual_band_and_long_cache_keep_their_filtered_texels() {
    let Some(mut h) = support::Harness::new(true) else {
        return;
    };
    let spectrum = support::spectrum(20.0);
    let query = [support::ANCHOR];
    let first = h.frame(&spectrum, 1.0, &query, true).expect("initial view");
    let mip = |h: &support::Harness, field, level| {
        read(
            &h.device,
            &h.queue,
            h.sea.filtered_texture(field).unwrap(),
            level,
        )
    };
    let first_mips = [mip(&h, 0, 1), mip(&h, 0, 5), mip(&h, 1, 5)];

    // Hold a band in the middle to exercise the compacted dispatch indices.
    h.sea.set_display_work([true, false, true], false);
    let held = h.frame(&spectrum, 1.02, &query, true).expect("held view");
    let held_mips = [mip(&h, 0, 1), mip(&h, 0, 5), mip(&h, 1, 5)];

    h.sea.set_display_work([true; 3], true);
    let all = h.frame(&spectrum, 1.02, &query, true).expect("fresh view");
    let all_mips = [mip(&h, 0, 1), mip(&h, 0, 5)];
    let cascade = thrum_sea::PIXELS as usize * 12;
    for (band, actual) in held.cascades.chunks_exact(cascade).enumerate() {
        let expected = if band == 1 { &first } else { &all };
        assert_eq!(
            actual,
            &expected.cascades[band * cascade..(band + 1) * cascade]
        );
    }
    for level in 0..2 {
        let band_size = held_mips[level].len() / 3;
        for (band, actual) in held_mips[level].chunks_exact(band_size).enumerate() {
            let expected = if band == 1 {
                &first_mips[level]
            } else {
                &all_mips[level]
            };
            assert_eq!(actual, &expected[band * band_size..(band + 1) * band_size]);
        }
    }
    let cache = thrum_sea::MAX_QUERIES as usize * 12;
    assert_eq!(held.long[cache..], first.long[cache..]);
    assert_eq!(held_mips[2], first_mips[2]);
    assert_ne!(held.long[..12], first.long[..12]);
    assert_eq!(held.long[..12], all.long[..12]);
    assert_ne!(
        first.cascades[cascade..2 * cascade],
        all.cascades[cascade..2 * cascade]
    );
    h.save("held-display-fields");
}

#[test]
fn reduced_reach_skips_outer_cache_levels_and_preserves_queries() {
    let Some(mut h) = support::Harness::new(true) else {
        return;
    };
    let mut spectrum = support::spectrum(0.0);
    spectrum.long = vec![thrum_sea_model::Component {
        wave_vector: [std::f64::consts::TAU / 900.0, 0.0],
        amplitude: 0.65,
        phase: 0.2,
    }];
    let [x, z] = support::ANCHOR;
    let query = [[x - 6_000.0, z], [x + 0.10, z + 1.0]];
    let first = h.frame(&spectrum, 1.0, &query, true).expect("initial view");
    let outer_mip = |h: &support::Harness| {
        let texture = h.sea.filtered_texture(1).expect("long cache");
        read(&h.device, &h.queue, texture, 7)
    };
    let first_mip = outer_mip(&h);
    let levels = thrum_sea::MIN_ACTIVE_CACHE_LEVELS;
    h.sea.set_active_cache_levels(levels);
    let reduced = h
        .frame(&spectrum, 2.75, &query, true)
        .expect("reduced view");
    let reduced_mip = outer_mip(&h);
    let end = ((thrum_sea::MAX_QUERIES + levels * thrum_sea::CACHE_SIZE.pow(2)) * 12) as usize;
    let planes = (levels * 5 * 4) as usize;
    assert_eq!(
        reduced.long[end..],
        first.long[end..],
        "unused levels were rewritten"
    );
    assert_eq!(
        reduced_mip[planes..],
        first_mip[planes..],
        "unused mip planes were rewritten"
    );

    h.sea.set_active_cache_levels(thrum_sea::LEVELS);
    let full = h
        .frame(&spectrum, 2.75, &query, true)
        .expect("restored view");
    let full_mip = outer_mip(&h);
    assert_eq!(
        full.long[..end],
        reduced.long[..end],
        "active levels or explicit queries changed"
    );
    assert_eq!(full.cascades, reduced.cascades);
    assert_eq!(full_mip[..planes], reduced_mip[..planes]);
    assert_ne!(
        full.long[end..],
        reduced.long[end..],
        "restored levels stayed stale"
    );
    assert_ne!(full_mip[planes..], reduced_mip[planes..]);
}

// Each device profile and wind is one test, so the runner spreads them over the cores.
#[test]
fn forward_fields_and_full_lean_pyramids_match_the_model_native_light_wind() {
    forward_fields_and_full_lean_pyramids(false, 8.0);
}

#[test]
#[ignore = "long: the portable production-size forward cache and complete mip sweep"]
fn forward_fields_and_full_lean_pyramids_match_the_model_portable_light_wind() {
    forward_fields_and_full_lean_pyramids(true, 8.0);
}

#[test]
fn forward_fields_and_full_lean_pyramids_match_the_model_native_high_wind() {
    forward_fields_and_full_lean_pyramids(false, 20.0);
}

#[test]
#[ignore = "long: the portable production-size forward cache and complete mip sweep"]
fn forward_fields_and_full_lean_pyramids_match_the_model_portable_high_wind() {
    forward_fields_and_full_lean_pyramids(true, 20.0);
}

fn forward_fields_and_full_lean_pyramids(portable: bool, wind: f64) {
    let spectrum = support::spectrum(wind);
    let choppiness =
        (0.85 / thrum_sea_model::contraction_bound(&spectrum.long, 1.0).expect("bound")).min(4.0);
    let Some(mut h) = support::Harness::with_profile(
        portable,
        thrum_sea::Profile {
            choppiness,
            ..Default::default()
        },
    ) else {
        return;
    };
    for time in [10.125, 86400.125] {
        let output = h.frame(&spectrum, time, &[], true).expect("submitted");
        // Each texel of the cache is held to the model below, through the texture that is drawn.
        support::check_long(&mut h, &output, &spectrum, time, &[], false);
        for index in 0..2 {
            let texture = h.sea.filtered_texture(index).expect("forward texture");
            let width = texture.width() as usize;
            let layers = texture.depth_or_array_layers() as usize;
            let fields = if index == 0 {
                &output.cascades[..]
            } else {
                &output.long[4096 * 12..]
            };
            let base = read(&h.device, &h.queue, texture, 0);
            if index == 1 {
                let (height, slope) =
                    check_cache(&base, &h.sea.levels, &spectrum, time, choppiness);
                writeln!(h.record,"filtered cache time {time}: max height {height:.9} m; max rest slope {slope:.9}").expect("record");
            }
            // Every plane, including rest derivatives, rates, J and J^2.
            for layer in 0..layers {
                for pixel in 0..width * width {
                    let start = ((layer / 5) * width * width + pixel) * 12;
                    let f: [f64; 12] = std::array::from_fn(|c| f64::from(fields[start + c]));
                    let expected = match layer % 5 {
                        0 => [f[0], f[1], f[2], f[3]],
                        1 => [f[4], f[5], f[6], f[7]],
                        2 => [f[8], f[9], f[10], f[11]],
                        3 => [f[4] * f[4], f[4] * f[5], f[5] * f[5], f[11]],
                        _ => {
                            let high = ((layer - 4) * width * width + pixel) * 4;
                            [
                                f[3] * f[3],
                                f[0] - base[high],
                                f[1] - base[high + 1],
                                f[2] - base[high + 2],
                            ]
                        }
                    };
                    let offset = (layer * width * width + pixel) * 4;
                    for channel in 0..4 {
                        let mut actual = base[offset + channel];
                        let mut budget = 0.001 * expected[channel].abs() + 0.000_001;
                        if layer % 5 == 0 && channel < 3 {
                            actual += base[offset + 4 * width * width * 4 + channel + 1];
                            budget = 0.000_001 * expected[channel].abs() + 0.000_000_1;
                        }
                        let error = (actual - expected[channel]).abs();
                        assert!(error <= budget, "base plane {layer} pixel {pixel}: {error}");
                    }
                }
            }
            // Direct base-block averages, rather than trusting the parent mip.
            for mip in 1..texture.mip_level_count() {
                let values = read(&h.device, &h.queue, texture, mip);
                let block = 1_usize << mip;
                let child_width = width / block;
                for layer in 0..layers {
                    for z in 0..child_width {
                        for x in 0..child_width {
                            let mut sum = [0.0; 4];
                            let mut magnitude = [0.0; 4];
                            for dz in 0..block {
                                for dx in 0..block {
                                    let offset = (layer * width * width
                                        + (z * block + dz) * width
                                        + x * block
                                        + dx)
                                        * 4;
                                    for channel in 0..4 {
                                        let mut value = base[offset + channel];
                                        if layer % 5 == 0 && channel < 3 {
                                            value +=
                                                base[offset + 4 * width * width * 4 + channel + 1];
                                        }
                                        sum[channel] += value;
                                        magnitude[channel] += value.abs();
                                    }
                                }
                            }
                            let offset =
                                (layer * child_width * child_width + z * child_width + x) * 4;
                            for channel in 0..4 {
                                if layer % 5 == 4 && channel > 0 {
                                    continue;
                                }
                                let expected = sum[channel] / (block * block) as f64;
                                // Half storage can round each parent by one ULP.
                                // Bound accumulated error by the mean absolute
                                // input, since signed derivatives cancel to zero.
                                let rounding = (1.0 + 1.0 / 1024.0_f64).powf(f64::from(mip)) - 1.0;
                                let mut budget = rounding * magnitude[channel]
                                    / (block * block) as f64
                                    + f64::from(mip) * 0.000_000_1;
                                let mut actual = values[offset + channel];
                                if layer % 5 == 0 && channel < 3 {
                                    actual += values
                                        [offset + 4 * child_width * child_width * 4 + channel + 1];
                                    // The high/low encoding retains about twenty
                                    // significant bits; bound each residual carry
                                    // by parent magnitude, including cancellation.
                                    let paired_rounding =
                                        (1.0 + 0.000_002_5_f64).powf(f64::from(mip)) - 1.0;
                                    budget = paired_rounding * magnitude[channel]
                                        / (block * block) as f64
                                        + f64::from(mip) * 0.000_000_1;
                                }
                                assert!(
                                    (actual - expected).abs() <= budget,
                                    "mip {mip} layer {layer} ({x},{z}) channel {channel}: {} vs {expected}",
                                    values[offset + channel]
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    h.record.push_str("All forward-cache texels and all five planes of every texture mip passed. Half-float storage checked against direct base-block means.\n");
    h.save(match (portable, wind > 8.0) {
        (false, false) => "forward-cache-native",
        (true, false) => "forward-cache-portable",
        (false, true) => "forward-cache-high-wind-native",
        (true, true) => "forward-cache-high-wind-portable",
    });
}

fn check_cache(
    base: &[f64],
    levels: &[thrum_sea::CacheLevel; 8],
    spectrum: &thrum_sea_model::Spectrum,
    time: f64,
    choppiness: f64,
) -> (f64, f64) {
    let mut height = 0.0_f64;
    let mut slope = 0.0_f64;
    for (level, info) in levels.iter().enumerate() {
        let model = thrum_sea_model::LongWaves::new(
            spectrum
                .long
                .iter()
                .copied()
                .filter(|c| c.wave_vector[0].hypot(c.wave_vector[1]) <= info.max_wavenumber)
                .collect(),
            choppiness,
        )
        .expect("restricted model");
        for pixel in 0..128 * 128 {
            let rest = [
                info.origin[0] + ((pixel % 128) as f64 + 0.5) * info.texel,
                info.origin[1] + ((pixel / 128) as f64 + 0.5) * info.texel,
            ];
            let cpu = model.forward(rest, time).expect("forward");
            let offset = (level * 5 * 128 * 128 + pixel) * 4;
            for (axis, expected) in cpu.displacement.into_iter().enumerate() {
                let actual = base[offset + axis] + base[offset + 4 * 128 * 128 * 4 + axis + 1];
                assert!((actual - expected).abs() < 0.002, "texture displacement");
                if axis == 1 {
                    height = height.max((actual - expected).abs());
                }
            }
            for axis in 0..2 {
                slope = slope.max((base[offset + 128 * 128 * 4 + axis] - cpu.slope[axis]).abs());
            }
        }
    }
    assert!(height < 0.002, "texture height {height}");
    assert!(slope < 0.002, "texture slope {slope}");
    (height, slope)
}

fn half(bits: u16) -> f64 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exponent = i32::from((bits >> 10) & 31);
    let mantissa = f64::from(bits & 1023);
    assert_ne!(exponent, 31, "nonfinite field moment");
    sign * if exponent == 0 {
        mantissa * 2.0_f64.powi(-24)
    } else {
        (1.0 + mantissa / 1024.0) * 2.0_f64.powi(exponent - 15)
    }
}
fn read(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture, mip: u32) -> Vec<f64> {
    thrum_test_support::readback::texture(
        device,
        queue,
        texture,
        thrum_test_support::readback::Mip::level(mip),
        ..,
    )
    .as_chunks::<2>()
    .0
    .iter()
    .map(|b| half(u16::from_le_bytes(*b)))
    .collect()
}
