use std::{
    io::Write as _,
    process::{Command, Stdio},
};
use thrum::prelude::*;

use crate::mistakes::{compiler_dependencies, sdk_library};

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

#[test]
fn a_float_literal_alone_cannot_initialize_a_num() {
    let (sdk_directory, dependencies) = compiler_dependencies();
    let sdk = sdk_library(&sdk_directory, &dependencies);
    let mut rustc = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()));
    rustc.args(["--edition=2024", "--emit=metadata", "--crate-type=lib"]);
    for directory in &dependencies {
        rustc
            .arg("-L")
            .arg(format!("dependency={}", directory.display()));
    }
    let mut child = rustc
        .arg("--extern")
        .arg(format!("thrum={}", sdk.display()))
        .arg("-")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start compiler");
    child
        .stdin
        .take()
        .expect("compiler stdin")
        .write_all(
            br"
use thrum::Num;
struct Rock { fall_speed: Num }
const GRAVITY: Num = -30.0;
const ROCK: Rock = Rock { fall_speed: 6.5 };
",
        )
        .expect("write the numbers-page refusals");
    let output = child.wait_with_output().expect("read compiler diagnostics");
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
