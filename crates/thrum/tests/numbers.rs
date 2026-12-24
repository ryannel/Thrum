use thrum::prelude::*;

const GRAVITY: Num = num(-30.0);
const SIZE: Vec2 = Vec2::lit(0.8, 1.4);
const DELAY: Seconds = Seconds::lit(0.4);

#[test]
fn the_numbers_page_compiles_with_the_written_values() {
    let x = num(4.0);
    let speed = num(10.0);
    assert_eq!(speed * 0.9, num(9.0));
    assert_eq!(x + 1.5, num(5.5));
    assert_eq!(x / 2.0, num(2.0));
    assert!(x > 0.0);
    assert_eq!(Num::ZERO, 0.0);
    assert_eq!(x.max(0.0), x);
    assert_eq!(x.clamp(-12.0, 12.0), x);
    assert_eq!(x * 2, num(8.0));
    for (count, value) in [(16_777_216_u32, 16_777_216), (16_777_217, 16_777_216)] {
        assert_eq!(Num::from(count).to_i32(), value);
    }
    let count = 6_u32;
    #[expect(
        clippy::cast_possible_wrap,
        reason = "exercise the reference expression with a small count"
    )]
    let multiplied = count as i32 * 3;
    assert_eq!(multiplied, 18);
    let wish = vec3(1, 0, -1);
    assert_eq!(vec3(wish.x, x, wish.z), Vec3::lit(1.0, 4.0, -1.0));
    assert_eq!(vec2(1.5, 0.0), Vec2::lit(1.5, 0.0));
    assert_eq!(vec2(x, 0.0), Vec2::lit(4.0, 0.0));
    assert_eq!(Angle::degrees(35.0), Angle::turns(num(35.0) / 360));
    assert_eq!(Angle::turns(0.1), Angle::turns(num(0.1)));
    assert_eq!(GRAVITY, Num::from(-30));
    assert_eq!(SIZE, vec2(0.8, 1.4));
    assert_eq!(DELAY, seconds(0.4));
    assert_eq!(Vec2::ZERO.normalized_or_zero(), Vec2::ZERO);
    assert_eq!(Vec3::ZERO.normalized_or_zero(), Vec3::ZERO);
}

/// The marble game's own arithmetic, which it had to write with `num(..)` around every literal.
#[test]
fn whole_numbers_and_literals_mix_with_a_num_on_either_side() {
    let (column, row) = (num(2.5), num(1.0));
    assert!((column * 0.96 - (4 - row) * 0.48 - 0.96).abs() < 0.000_001);
    assert_eq!(1 + row * 2, 3);
    assert_eq!(0.5 * column, 1.25);
    assert_eq!(5 / column, 2);
    assert_eq!(2 * vec2(1, 0.5) + row * vec2(0, 1), vec2(2, 2));
    assert_eq!(0.5 * vec3(2, 4, 6) - column * Vec3::Z, vec3(1, 2, 0.5));
    let mut speed = num(3.0);
    speed += 1;
    speed *= 0.5;
    speed -= row;
    speed /= 4;
    assert_eq!(speed, 0.25);
    let gaps = [num(1.5), num(2.0), num(0.5)];
    assert_eq!(gaps.into_iter().sum::<Num>(), 4);
    assert_eq!([Vec3::X, Vec3::Y].into_iter().sum::<Vec3>(), vec3(1, 1, 0));
}

#[test]
fn a_rotation_turns_about_any_axis() {
    let near = |got: Vec3, want: Vec3| assert!(got.distance(want) < 0.000_01, "{got:?}");
    let over = Rot3::about(Vec3::X, Angle::degrees(180));
    near(over.rotate(Vec3::UP), -Vec3::UP);
    near(over.rotate(Vec3::X), Vec3::X);
    let lean = Rot3::about(Vec3::Z * 3, Angle::degrees(90));
    near(lean.rotate(Vec3::X), Vec3::UP);
    let angle = Angle::degrees(120);
    let corner = Rot3::about(vec3(1, 1, 1), angle);
    near(corner.rotate(Vec3::X), Vec3::Y);
    assert_eq!(Rot3::about(-Vec3::UP, angle), Rot3::about_y(-angle));
    assert_eq!(Rot3::about(Vec3::ZERO, angle), Rot3::IDENTITY);
    assert_eq!(
        Transform3d::from(vec3(1, 2, 3)).rotated(over).position,
        vec3(1, 2, 3)
    );
}

#[test]
fn a_float_literal_alone_cannot_initialize_a_num() {
    let output = crate::support::compile_fixture(
        r"
use thrum::Num;
struct Rock { fall_speed: Num }
const GRAVITY: Num = -30.0;
const ROCK: Rock = Rock { fall_speed: 6.5 };
",
        &["--emit=metadata", "--crate-type=lib"],
    );
    assert!(!output.status.success());
    let errors = String::from_utf8(output.stderr).expect("rustc returned UTF-8");
    assert!(errors.contains("const GRAVITY: Num = -30.0;"), "{errors}");
    assert!(errors.contains("Rock { fall_speed: 6.5 }"), "{errors}");
    assert_eq!(
        errors
            .matches("expected `Num`, found floating-point number")
            .count(),
        2,
        "{errors}"
    );
}

#[test]
fn a_free_angle_scaled_parent_keeps_the_child_within_one_thousandth() -> Result {
    let mut game = Game::new("free-angle parent")
        .scene(|_: &mut Scene| {})
        .test()?;
    let angle = Angle::degrees(37.0);
    let parent = game.spawn((
        Transform2d::at(23.75, -61.0).turned(angle).scaled(1.5),
        Transform3d::at(26.0, 12.5, 9.0).turned_y(angle).scaled(1.5),
    ))?;
    let child2 = Transform2d::at(-34.0, 53.25).turned(Angle::degrees(63.0));
    let child3 = Transform3d::at(-13.25, 6.5, -11.0).turned_y(Angle::degrees(63.0));
    let child = game.spawn((child2, child3))?;
    game.run(move |mut entities: Entities<'_>| entities.attach(child).to(parent).keep_world())?;
    game.run(move |family: Family<'_>| {
        assert_eq!(family.parent(child), Some(parent));
        assert!(family.world2d(child).position.distance(child2.position) < 0.001);
        assert!(family.world3d(child).position.distance(child3.position) < 0.001);
    })?;
    Ok(())
}

#[test]
fn angle_and_rotation_agree_with_the_xy_and_xz_axes() {
    let angle = Angle::degrees(37.0);
    assert!((angle.sin() - 0.601_815).abs() < 0.000_001);
    assert!((angle.cos() - 0.798_635_5).abs() < 0.000_001);
    assert!(
        Angle::of(angle.direction())
            .direction()
            .distance(angle.direction())
            < 0.000_001
    );
    let angle = Angle::degrees(90);
    assert_eq!(angle.rotate(vec2(2, 0)), vec2(0, 2));
    let rot = Rot3::about_y(angle);
    assert_eq!(rot.forward(), vec3(-1, 0, 0));
    assert_eq!(rot.rotate(vec3(0, 4, -3)), vec3(-3, 4, 0));
    assert_eq!((rot * rot).forward(), vec3(0, 0, 1));
    assert_eq!(Rot3::facing(rot.forward()), rot);
}

#[test]
fn three_dimensional_facing_responds_to_rise_and_fall_and_eases_across_heading_wrap() {
    let before = Transform3d::at(0, 0.5, 0);
    let mut rising = before;
    rising.face(vec3(-0.15, 2, -4));
    let falling = before.facing(vec3(0.15, -1, -4));
    let direction = rising.rotation.forward();
    assert!(direction.distance(vec3(-0.15, 2, -4).normalized_or_zero()) < 0.000_01);
    assert!(falling.rotation.forward().y < -0.2);

    let correction = rising.rotation.interpolate(falling.rotation, 0.5);
    let forward = correction.forward();
    assert!(forward.z < -0.98 && forward.y > 0.07 && forward.y < 0.2);
    assert_eq!(
        rising.rotation.interpolate(falling.rotation, 0),
        rising.rotation
    );
    assert_eq!(
        rising.rotation.interpolate(falling.rotation, 1),
        falling.rotation
    );
}

#[test]
fn keep_world_preserves_pitch_as_well_as_yaw() -> Result {
    let mut game = Game::new("Tilted frames")
        .scene(|_: &mut Scene| {})
        .test()?;
    let parent = game.spawn((Transform3d::at(5, 1, 2).facing(vec3(2, 1, -5)),))?;
    let before = Transform3d::at(1, 3, 5).facing(vec3(-3, -4, 6));
    let child = game.spawn((before,))?;
    game.run(move |mut entities: Entities<'_>| entities.attach(child).to(parent).keep_world())?;
    game.run(move |family: Family<'_>| {
        let after = family.world3d(child);
        assert!(after.position.distance(before.position) < 0.000_01);
        for basis in [vec3(1, 0, 0), vec3(0, 1, 0), vec3(0, 0, 1)] {
            assert!(
                after
                    .rotation
                    .rotate(basis)
                    .distance(before.rotation.rotate(basis))
                    < 0.000_01
            );
        }
    })
}
