//! The yard those pictures show, and what the test reads from them.
use std::time::Duration;

use thrum_app::offscreen::Offscreen;
use thrum_render::capabilities::{DeviceRecipe, OpenedDevice};

use super::super::{
    Assets, Hosted,
    sprite_looks_tests::{cooked, readback},
};
use crate::{
    TestGame,
    game::rope_tests::{assert_in_proportion, things},
    prelude::*,
};

pub(super) type Outcome<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

const EXTENT: [u32; 2] = [320, 160];
/// Pixels across one world unit.
const DENSITY: f32 = 20.0;
const HULL: Color = Color::rgb(0.0, 0.0, 1.0);
const TURRET: Color = Color::rgb(1.0, 0.0, 0.0);

#[derive(Component)]
struct Tank;

thread_local! {
    /// How far the frame function moves the tank in the next picture, or `None` to hide it.
    static DRESS: std::cell::Cell<Option<[f32; 2]>> = const { std::cell::Cell::new(Some([0.0; 2])) };
}

/// The guide's tank: a hull with a turret half a unit ahead of its middle. Another stands still.
fn yard(mut entities: Entities<'_>) {
    let turret = || (Transform2d::ORIGIN, Shape2d::rect(0.3, 1.0).color(TURRET));
    let hull = || Shape2d::rect(2.0, 1.2).color(HULL);
    let tank = entities.spawn((Transform2d::at(-4, 0), hull(), Tank));
    let still = entities.spawn((Transform2d::at(6, 3), Shape2d::rect(1, 1)));
    for parent in [tank, still] {
        let part = entities.spawn(turret());
        entities
            .attach(part)
            .to(parent)
            .keep_local(Transform2d::at(0, 0.5));
    }
}

fn drive(mut tanks: Query<'_, &mut Transform2d, With<Tank>>, tick: Tick) {
    if tick.number() > Tick::test(30).number() {
        return;
    }
    for at in &mut tanks {
        at.position.x += num(0.25);
        at.turn += Angle::degrees(25);
    }
}

#[derive(Component)]
struct Loose;

/// One tank, with the only attachment there is.
fn alone(mut entities: Entities<'_>) {
    let hull = Shape2d::rect(2.0, 1.2).color(HULL);
    let tank = entities.spawn((Transform2d::at(-4, 0), hull));
    let turret = Shape2d::rect(0.3, 1.0).color(TURRET);
    let turret = entities.spawn((Transform2d::ORIGIN, turret, Loose));
    let mount = Transform2d::at(0, 0.5);
    entities.attach(turret).to(tank).keep_local(mount);
}

/// Lets the turret go at one tick, where its own transform puts it in the world.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn let_go(parts: Query<'_, Entity, With<Loose>>, mut entities: Entities<'_>, tick: Tick) {
    if tick.number() == Tick::test(3).number() {
        for part in &parts {
            entities.detach(part).keep_local();
        }
    }
}

/// A tank drawn from art, with the same turret.
fn painted(mut entities: Entities<'_>) {
    let hull = Sprite::new(SpriteAsset::new("looks/dot"));
    let tank = entities.spawn((Transform2d::ORIGIN, hull, Tank));
    let turret = Shape2d::rect(0.3, 1.0).color(TURRET);
    let turret = entities.spawn((Transform2d::ORIGIN, turret));
    let mount = Transform2d::at(0, 0.5);
    entities.attach(turret).to(tank).keep_local(mount);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends frame parameters by value"
)]
fn dress(tanks: Query<'_, Entity, With<Tank>>, mut shown: Shown<'_, Sprite>) {
    for tank in &tanks {
        match DRESS.get() {
            Some(offset) => shown.of(tank).offset(offset),
            None => shown.of(tank).hide(),
        }
    }
}

/// How many turret pixels a picture has left of the still tank, and their middle in the world.
/// Nothing else there has any red, so its soft edges weigh alike over the hull and beside it.
fn turret(rgba: &[u8]) -> (usize, [f32; 2]) {
    let (mut count, mut whole, mut sum) = (0_usize, 0.0_f32, [0.0_f32; 2]);
    let places = (0..EXTENT[1]).flat_map(|y| (0..EXTENT[0]).map(move |x| (x, y)));
    for ((x, y), pixel) in places.zip(rgba.as_chunks::<4>().0) {
        if x < 260 {
            let red = f32::from(pixel[0]);
            count += usize::from(pixel[0] > 128);
            whole += red;
            sum[0] += red * ((x as f32 + 0.5) / DENSITY - 8.0);
            sum[1] += red * (4.0 - (y as f32 + 0.5) / DENSITY);
        }
    }
    (count, sum.map(|axis| axis / whole))
}

pub(super) fn parts() -> Outcome {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let device = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    drives(&device)?;
    a_rope_costs_its_length(&device)?;
    the_last_part_let_go_moves_once(&device)?;
    follows_its_dressed_parent(&device)
}

/// Everything a picture does with a rope, from its rows to what it hears, places each link a few
/// times and not once for every link below it.
fn a_rope_costs_its_length(device: &OpenedDevice) -> Outcome {
    for (flat, what) in [
        (true, "a hosted picture in 2D"),
        (false, "a hosted picture in 3D"),
    ] {
        let mut failed = None;
        assert_in_proportion(what, |links, hung| {
            let cost = || -> Outcome<usize> {
                let mut host = host(device, things(links, hung, flat), Assets::default())?;
                let mut cost = 0;
                for millis in [50, 150, 250, 350] {
                    let before = TestGame::attached_places();
                    assert!(host.step_at(Duration::from_millis(millis))?.submitted);
                    cost = TestGame::attached_places() - before;
                    readback(&mut host)?;
                }
                Ok(cost)
            };
            Ok(cost().unwrap_or_else(|error| {
                failed = Some(error);
                0
            }))
        })?;
        failed.map_or(Ok(()), Err)?;
    }
    Ok(())
}

fn play(
    device: &OpenedDevice,
    assets: Assets,
    scene: fn(&mut Scene),
) -> Outcome<Offscreen<Hosted>> {
    let game = Game::new("Tank yard").tick_rate(10).scene(scene);
    host(device, game, assets)
}

fn host(device: &OpenedDevice, game: Game, assets: Assets) -> Outcome<Offscreen<Hosted>> {
    let cooked = assets.store.clone().map(Into::into);
    let mut host = Offscreen::new(
        Hosted::new(game.test()?, assets, cooked)?.offscreen(),
        &device.device,
        &device.capabilities,
        &device.queue,
        EXTENT,
    )?;
    host.enable_capture(1)?;
    Ok(host)
}

fn turret_at(host: &mut Offscreen<Hosted>, millis: u32) -> Outcome<(usize, [f32; 2])> {
    let time = Duration::from_millis(millis.into());
    assert!(host.step_at(time)?.submitted);
    Ok(turret(&readback(host)?.rgba))
}

/// Once nothing is attached to anything, what was let go last is at its place and stays there.
fn the_last_part_let_go_moves_once(device: &OpenedDevice) -> Outcome {
    let mut host = play(device, Assets::default(), |scene| {
        scene.background(Color::BLACK);
        scene.camera(Camera2d::exactly(16.0, 8.0));
        scene.on_enter(alone);
        scene.rules(let_go);
    })?;
    for millis in [50, 150] {
        turret_at(&mut host, millis)?;
    }
    // Tick 3 is drawn from 300 ms: the turret goes from the tank to the middle of the world.
    for (millis, at, slots) in [
        (250, [-4.0, 0.5], 0),
        (350, [-2.0, 0.5], 1),
        (450, [0.0, 0.5], 1),
        (550, [0.0, 0.5], 0),
        (625, [0.0, 0.5], 0),
    ] {
        let (_, middle) = turret_at(&mut host, millis)?;
        assert!(near(middle, at), "at {millis} ms: {middle:?}");
        let source = host.host().source();
        assert_eq!(source.retained.borrow().work[0], slots, "at {millis} ms");
    }
    Ok(())
}

/// A dressed parent takes its part with it in that picture alone, and hides it.
fn follows_its_dressed_parent(device: &OpenedDevice) -> Outcome {
    let mut host = play(device, cooked()?, |scene| {
        scene.background(Color::BLACK);
        scene.camera(Camera2d::exactly(16.0, 8.0));
        scene.on_enter(painted);
        scene.each_frame(dress);
    })?;
    // Pictures of a sheet still loading are not judged.
    turret_at(&mut host, 0)?;
    while host.host().world().waits() {
        turret_at(&mut host, 0)?;
    }
    for millis in [100, 200, 300] {
        turret_at(&mut host, millis)?;
    }
    for (millis, offset, at) in [
        (400, Some([3.0, 1.0]), Some([3.0, 1.5])),
        (410, Some([-2.0, 0.0]), Some([-2.0, 0.5])),
        (420, None, None),
        (430, Some([0.0, 0.0]), Some([0.0, 0.5])),
    ] {
        DRESS.set(offset);
        let (count, middle) = turret_at(&mut host, millis)?;
        assert_eq!(count > 0, at.is_some(), "at {millis} ms");
        if let Some(at) = at {
            assert!(near(middle, at), "at {millis} ms: {middle:?}");
        }
    }
    Ok(())
}

fn near(a: [f32; 2], b: [f32; 2]) -> bool {
    (0..2).all(|axis| (a[axis] - b[axis]).abs() < 0.03)
}

fn drives(device: &OpenedDevice) -> Outcome {
    let mut host = play(device, Assets::default(), |scene| {
        scene.background(Color::BLACK);
        scene.camera(Camera2d::exactly(16.0, 8.0));
        scene.on_enter(yard);
        scene.rules(drive);
    })?;
    turret_at(&mut host, 0)?;
    // Halfway between two ticks, at each step of a full turn. The step is off the quarter turns,
    // so the turret is above, beside and below the hull's middle.
    for tick in 1..=30_u32 {
        let (count, middle) = turret_at(&mut host, tick * 100 + 50)?;
        // The hull's middle and the turret's, drawn between the world's two places for it.
        let ends = [tick as f32 - 1.0, tick as f32].map(|tick| {
            let (sin, cos) = (tick * 25.0).to_radians().sin_cos();
            [tick * 0.25 - 4.0 - 0.5 * sin, 0.5 * cos]
        });
        let expected = [0, 1].map(|axis| f32::midpoint(ends[0][axis], ends[1][axis]));
        // The whole turret shows: it is over the hull whichever way the tank points.
        let area = 0.3 * DENSITY * DENSITY;
        assert!(
            (count as f32 - area).abs() < area * 0.2,
            "tick {tick}: {count}"
        );
        assert!(
            near(middle, expected),
            "tick {tick}: {middle:?}, expected {expected:?}"
        );
        // The tank and its turret are visited. The still pair costs nothing once its turret, which
        // was attached at tick 0, has settled.
        let slots = if tick == 1 { 3 } else { 2 };
        let source = host.host().source();
        assert_eq!(source.retained.borrow().work[0], slots, "tick {tick}");
    }
    // It stops. The pair settles in one tick, at its place, and then costs nothing either.
    let mut stopped = None;
    for (tick, slots) in [(31, 2), (32, 0)] {
        let (_, middle) = turret_at(&mut host, tick * 100 + 50)?;
        assert!(near(middle, *stopped.get_or_insert(middle)), "tick {tick}");
        assert_eq!(host.host().source().retained.borrow().work[0], slots);
    }
    Ok(())
}
