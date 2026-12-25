use super::*;

#[test]
fn encoding_cannot_observe_nan_sign_or_payload() {
    let mut canonical = Digest::default();
    0x7fc0_0000_u32.encode(&mut canonical);
    for bits in [0x7fc0_0001, 0x7fa0_0002, 0xffc0_0042, 0xffa0_4321] {
        let value = Number(f32::from_bits(bits));
        let mut actual = Digest::default();
        value.encode(&mut actual);
        assert_eq!(actual.finish(), canonical.finish());
        assert!(!actual.finite);
    }
}

#[test]
fn two_word_matches_random123_published_known_answers() {
    // https://github.com/DEShawResearch/random123/blob/main/tests/kat_vectors
    for (counter, key, expected) in [
        (0, 0, 0xff1d_ae59_6cd1_0df2),
        (u64::MAX, 0xffff_ffff, 0x2c3f_628b_ab4f_d7ad),
        (0x85a3_08d3_243f_6a88, 0x1319_8a2e, 0xdd7c_e038_f62a_4c12),
    ] {
        let draw = philox2x32_10(counter, key);
        assert_eq!(draw, expected);
        let fraction = Number((expected >> 40) as f32 / 16_777_216.0);
        assert_eq!(random_fraction(draw), fraction);
    }
}

#[test]
fn keyed_draw_matches_random123_published_known_answers() {
    // https://github.com/DEShawResearch/random123/blob/main/tests/kat_vectors
    // Each row is counter, key, then the four output words.
    for (counter, key, expected) in [
        (
            [0; 4],
            [0; 2],
            [
                0x1655_4d9e_ca36_314c,
                0xdb20_fe9d_672d_0fdc,
                0xd7e7_72ce_e186_176b,
                0x7e68_b68a_ec7b_a23b,
            ],
        ),
        (
            [u64::MAX; 4],
            [u64::MAX; 2],
            [
                0x87b0_92c3_013f_e90b,
                0x438c_3c67_be8d_0224,
                0x9cc7_d7c6_9cd7_77b6,
                0xa09c_aebf_594f_0ba0,
            ],
        ),
        (
            [
                0x243f_6a88_85a3_08d3,
                0x1319_8a2e_0370_7344,
                0xa409_3822_299f_31d0,
                0x082e_fa98_ec4e_6c89,
            ],
            [0x4528_21e6_38d0_1377, 0xbe54_66cf_34e9_0c6c],
            [
                0xa528_f454_03e6_1d95,
                0x38c7_2dbd_566e_9788,
                0xa5a1_610e_72fd_18b5,
                0x57bd_43b5_e52b_7fe6,
            ],
        ),
    ] {
        assert_eq!(philox4x64_10(counter, key), expected);
    }

    let zero = random_u64(0, 0, 0, 0);
    assert_eq!(zero, 0x1655_4d9e_ca36_314c);
    assert_eq!(random(0, 0, 0, 0), random_fraction(zero));
}

#[test]
fn keyed_draw_changes_when_each_key_bit_is_flipped() {
    let mixed = (
        0x0123_4567_89ab_cdef,
        0xfedc_ba98_7654_3210,
        0x1357_9bdf_2468_ace0_0f1e_2d3c_4b5a_6978,
        0x99aa_55cc,
    );
    for (seed, tick, entity, stream) in [
        (0, 0, 0, 0),
        (u64::MAX, u64::MAX, u128::MAX, u32::MAX),
        mixed,
    ] {
        let expected = random_u64(seed, tick, entity, stream);
        for bit in 0..u64::BITS {
            assert_ne!(
                random_u64(seed ^ (1 << bit), tick, entity, stream),
                expected,
                "seed bit {bit}"
            );
            assert_ne!(
                random_u64(seed, tick ^ (1 << bit), entity, stream),
                expected,
                "tick bit {bit}"
            );
        }
        for bit in 0..u128::BITS {
            assert_ne!(
                random_u64(seed, tick, entity ^ (1 << bit), stream),
                expected,
                "entity bit {bit}"
            );
        }
        for bit in 0..u32::BITS {
            assert_ne!(
                random_u64(seed, tick, entity, stream ^ (1 << bit)),
                expected,
                "stream bit {bit}"
            );
        }
    }
}

#[test]
fn keyed_draw_distinguishes_keys_that_folded_together() {
    const SEED: u64 = 123;
    let diagonal: std::collections::BTreeSet<_> = (0..1000)
        .map(|case| random_u64(SEED, case, u128::from(case), 0))
        .collect();
    assert_eq!(diagonal.len(), 1000);

    for t in 0..64 {
        for u in t + 1..64 {
            for e in 0..64 {
                assert_ne!(
                    random_u64(SEED, t, u128::from(e), 0),
                    random_u64(SEED, u, u128::from(e ^ t ^ u), 0),
                    "ticks {t} and {u}, entity {e}",
                );
            }
        }
    }
    assert_ne!(random_u64(1, 0, 0, 0), random_u64(1 << 32, 0, 0, 0));
    assert_ne!(random_u64(0, 0, 0, 0), random_u64((1 << 32) + 1, 0, 0, 0));
    for x in 1..=64 {
        assert_ne!(
            random_u64(SEED, 0, u128::from(x) << 32, 0),
            random_u64(SEED, 0, 0, x),
            "entity word and stream {x}",
        );
        assert_ne!(
            random_u64(SEED, 0, u128::from(x), 0),
            random_u64(SEED, 0, u128::from(x) << 64, 0),
            "entity halves {x}",
        );
    }
}

#[test]
fn random_fraction_uses_only_the_top_24_bits() {
    assert_eq!(random_fraction((1 << 40) - 1), Number::ZERO);
    assert_eq!(random_fraction(1 << 40), Number(1.0 / 16_777_216.0));
    assert_eq!(random_fraction(u64::MAX), Number(1.0_f32.next_down()));
}

#[test]
fn arithmetic_fixture_matches_retained_words() {
    let retained = include_str!("vectors.json");
    let expected: Vec<u32> = retained
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|word| word.trim().parse().expect("retained word"))
        .collect();
    assert_eq!(conformance_vectors(), expected);
}

#[test]
fn fixture_includes_every_wire_value_and_rounding_boundary() {
    let vectors = conformance_vectors();
    let arithmetic_words = 3787;
    let keyed_draw_words = 12 * 3;
    let wire_offset = arithmetic_words + keyed_draw_words;
    let wire_values = 65535;
    let boundary_values = 65534 * 3;
    assert_eq!(
        vectors.len(),
        wire_offset + wire_values + boundary_values + 10
    );
    for (index, value) in (-32767_i32..=32767).enumerate() {
        let decoded = value as f32 / 32767.0;
        // Both encodings of zero canonicalize to positive zero on the wire.
        assert_eq!(vectors[wire_offset + index], decoded.to_bits());
    }
}

#[test]
fn keyed_draw_has_no_call_order_or_thread_state() {
    let draw = |tick| random_u64(123, tick, 42, 7);
    let expected: Vec<_> = (0..256).map(draw).collect();
    assert!(expected.windows(2).any(|pair| pair[0] != pair[1]));
    let mut reverse: Vec<_> = std::thread::spawn(move || (0..256).rev().map(draw).collect())
        .join()
        .expect("draws on another thread");
    reverse.reverse();
    assert_eq!(reverse, expected);
}

#[test]
fn sdk_rotations_match_retained_words() {
    let expected: Vec<u32> = include_str!("rotation_vectors.json")
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|word| word.trim().parse().expect("retained rotation word"))
        .collect();
    assert_eq!(rotation_vectors(), expected);
}

#[test]
fn direction_turn_matches_axes_octants_and_an_off_axis_vector() {
    for ((x, y), expected) in [
        ((0, 0), 0.0),
        ((1, 0), 0.0),
        ((1, 1), 0.125),
        ((0, 1), 0.25),
        ((-1, 1), 0.375),
        ((-1, 0), 0.5),
        ((-1, -1), 0.625),
        ((0, -1), 0.75),
        ((1, -1), 0.875),
    ] {
        let turn = direction_turn(Vector {
            x: Number::from_i32(x),
            y: Number::from_i32(y),
        });
        assert_eq!(turn.to_bits(), Number::literal(expected).to_bits());
    }
    let turn = direction_turn(Vector {
        x: Number::from_i32(2),
        y: Number::ONE,
    });
    assert!((turn - Number::literal(0.073_791_81)).abs() < Number::literal(0.000_000_1));
}
