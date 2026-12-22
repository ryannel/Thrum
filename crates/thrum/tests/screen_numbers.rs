//! WP106.1: frame functions draw with a rule's numbers through `.f32()`,
//! vectors take `-=`, `*=` and `/=`, `Num::powi` multiplies in one fixed order,
//! and `Color::hex` / `Color::srgb` / `Color::rgb` are `const`.

use std::cell::RefCell;

use thrum::prelude::*;

const CREAM_HEX: Color = Color::hex(0xefe6d2);
const CREAM_SRGB: Color = Color::srgb(0.937, 0.902, 0.824);
const MID_LINEAR: Color = Color::rgb(0.5, 0.5, 0.5);
const MARK: SpriteAsset = SpriteAsset::new("marks/ring");

#[derive(Component)]
struct Scale(Num);

#[derive(Default)]
struct Captured {
    nums: Vec<(u32, u32)>,
    vec2: [u32; 2],
    vec3: [u32; 3],
}

thread_local! {
    static CAPTURED: RefCell<Captured> = RefCell::default();
}

const SAMPLE_NUMS: [f32; 7] = [
    0.1,
    -2.5,
    16_777_216.0,
    f32::MAX,
    f32::MIN,
    f32::MIN_POSITIVE,
    f32::from_bits(1),
];

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn draw_scaled(scales: Query<'_, &Scale>, mut draw: Draw2d<'_>) {
    let nums = SAMPLE_NUMS
        .iter()
        .map(|&raw| (num(raw).f32().to_bits(), raw.to_bits()))
        .collect();
    let v2 = vec2(num(0.1), num(-2.5)).f32();
    let v3 = vec3(num(16_777_216.0), num(f32::MAX), num(f32::MIN)).f32();
    CAPTURED.with(|cell| {
        *cell.borrow_mut() = Captured {
            nums,
            vec2: [v2[0].to_bits(), v2[1].to_bits()],
            vec3: [v3[0].to_bits(), v3[1].to_bits(), v3[2].to_bits()],
        };
    });
    for scale in &scales {
        let _ = draw.sprite(MARK, Vec2::ZERO).scale(scale.0.f32());
    }
}

fn spawn_scaled(mut entities: Entities<'_>) {
    entities.spawn((Transform2d::ORIGIN, Scale(num(2.25))));
}

fn scene(scene: &mut Scene) {
    scene.camera(Camera2d::exactly(8.0, 4.0));
    scene.on_enter(spawn_scaled);
    scene.each_frame(draw_scaled);
}

#[test]
fn frame_reads_rule_numbers_bit_for_bit_and_scales_drawn_sprite() -> Result {
    CAPTURED.with(|cell| *cell.borrow_mut() = Captured::default());
    let mut game = Game::new("Screen numbers").scene(scene).test()?;
    game.step()?;
    game.screen().picture(true)?;
    let drawn = game.screen().drawn_sprites();

    CAPTURED.with(|cell| {
        let captured = cell.borrow();
        assert_eq!(captured.nums.len(), SAMPLE_NUMS.len());
        for (actual, expected) in &captured.nums {
            assert_eq!(actual, expected);
        }
        assert_eq!(captured.vec2, [0.1_f32.to_bits(), (-2.5_f32).to_bits()]);
        assert_eq!(
            captured.vec3,
            [
                16_777_216.0_f32.to_bits(),
                f32::MAX.to_bits(),
                f32::MIN.to_bits(),
            ]
        );
    });

    assert_eq!(drawn.len(), 1);
    let expected = num(2.25).f32().to_bits();
    assert_eq!(drawn[0].look.scale[0].to_bits(), expected);
    assert_eq!(drawn[0].look.scale[1].to_bits(), expected);
    Ok(())
}

#[test]
fn vec2_and_vec3_compound_assignments_match_binary_ops() {
    let base2 = vec2(num(3.5), num(-4.25));
    let delta2 = vec2(num(1.25), num(2.5));
    let mut sub2 = base2;
    sub2 -= delta2;
    assert_eq!(sub2, base2 - delta2);

    let mut mul2_num = base2;
    mul2_num *= num(0.75);
    assert_eq!(mul2_num, base2 * num(0.75));

    let mut mul2_lit = base2;
    mul2_lit *= 0.75_f32;
    assert_eq!(mul2_lit, base2 * 0.75_f32);

    let mut mul2_int = base2;
    mul2_int *= 3;
    assert_eq!(mul2_int, base2 * 3);

    let mut div2_num = base2;
    div2_num /= num(1.5);
    assert_eq!(div2_num, base2 / num(1.5));

    let mut div2_lit = base2;
    div2_lit /= 1.5_f32;
    assert_eq!(div2_lit, base2 / 1.5_f32);

    let mut div2_int = base2;
    div2_int /= 2;
    assert_eq!(div2_int, base2 / 2);

    let base3 = vec3(num(3.5), num(-4.25), num(6.0));
    let delta3 = vec3(num(1.25), num(2.5), num(-1.5));
    let mut sub3 = base3;
    sub3 -= delta3;
    assert_eq!(sub3, base3 - delta3);

    let mut mul3_num = base3;
    mul3_num *= num(0.75);
    assert_eq!(mul3_num, base3 * num(0.75));

    let mut mul3_lit = base3;
    mul3_lit *= 0.75_f32;
    assert_eq!(mul3_lit, base3 * 0.75_f32);

    let mut mul3_int = base3;
    mul3_int *= 3;
    assert_eq!(mul3_int, base3 * 3);

    let mut div3_num = base3;
    div3_num /= num(1.5);
    assert_eq!(div3_num, base3 / num(1.5));

    let mut div3_lit = base3;
    div3_lit /= 1.5_f32;
    assert_eq!(div3_lit, base3 / 1.5_f32);

    let mut div3_int = base3;
    div3_int /= 2;
    assert_eq!(div3_int, base3 / 2);
}

#[test]
fn powi_matches_repeated_product_bit_for_bit() {
    let bases = [num(0.1), num(-2.5), num(1.25), num(3.0), num(-0.75)];
    assert_eq!(Num::ZERO.powi(0).f32().to_bits(), Num::ONE.f32().to_bits());
    for base in bases {
        assert_eq!(base.powi(0).f32().to_bits(), Num::ONE.f32().to_bits());
        for n in -8..=16_i32 {
            let expected = if n == 0 {
                Num::ONE
            } else {
                let mut product = Num::ONE;
                for _ in 0..n.unsigned_abs() {
                    product = product * base;
                }
                if n < 0 { Num::ONE / product } else { product }
            };
            assert_eq!(
                base.powi(n).f32().to_bits(),
                expected.f32().to_bits(),
                "base={base:?}, n={n}"
            );
        }
    }
}

fn linear_to_srgb_code(linear: f32) -> i32 {
    let encoded = if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped sRGB code fits in 0..=255"
    )]
    let code = (encoded.clamp(0.0, 1.0) * 255.0).round() as i32;
    code
}

fn linear_channels(color: Color) -> [f32; 4] {
    let debug = format!("{color:?}");
    let values: Vec<f32> = debug
        .split("Number(")
        .skip(1)
        .map(|part| {
            part.split(')')
                .next()
                .expect("closing paren")
                .parse::<f32>()
                .expect("linear channel")
        })
        .collect();
    values.try_into().expect("four RGBA channels")
}

#[test]
fn const_hex_srgb_and_rgb_colours() {
    assert_eq!(MID_LINEAR, Color::GREY);
    assert_eq!(Color::rgb(1.0, 1.0, 1.0), Color::WHITE);
    assert_eq!(linear_channels(MID_LINEAR), [0.5, 0.5, 0.5, 1.0]);

    let hex_channels = linear_channels(CREAM_HEX);
    let srgb_channels = linear_channels(CREAM_SRGB);
    assert_eq!(hex_channels[3], 1.0);
    assert_eq!(srgb_channels[3], 1.0);
    for (channel, expected_code) in [0xef_i32, 0xe6, 0xd2].into_iter().enumerate() {
        let hex_code = linear_to_srgb_code(hex_channels[channel]);
        let srgb_code = linear_to_srgb_code(srgb_channels[channel]);
        assert_eq!(hex_code, expected_code, "hex channel {channel}");
        assert!(
            (hex_code - srgb_code).abs() <= 1,
            "channel {channel}: hex={hex_code}, srgb={srgb_code}"
        );
    }

    let grey_hex = linear_channels(Color::hex(0x808080));
    for channel in 0..3 {
        assert_eq!(linear_to_srgb_code(grey_hex[channel]), 128);
    }
    for channel in 0..3 {
        assert_eq!(
            linear_to_srgb_code(linear_channels(MID_LINEAR)[channel]),
            188
        );
    }
}
