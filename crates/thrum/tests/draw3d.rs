//! What `Draw3d` draws, read from a windowless screen: where bursts, streams, lights, tracers,
//! trails and decals are, how long they last and what they give way to.
#![expect(
    clippy::needless_pass_by_value,
    reason = "rules and frame functions are lent their parameters by value"
)]

use std::{
    cell::Cell,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

use thrum::{DrawnLineKind3d, TestGame, Unheard, prelude::*};

const PUFF: EffectAsset = EffectAsset::new("effects/puff");
const FLASH: EffectAsset = EffectAsset::new("effects/flash");
const STEAM: EffectAsset = EffectAsset::new("effects/steam");
const SPARK: EffectAsset = EffectAsset::new("effects/spark");
const FLAT: EffectAsset = EffectAsset::new("effects/flat");
const HOLE: SpriteAsset = SpriteAsset::new("marks/hole");
const BANG: SoundAsset = SoundAsset::new("sounds/bang");
const ECHO: SoundAsset = SoundAsset::new("sounds/echo");
const DT: f64 = 1.0 / 60.0;

/// The effect files of these tests, in a folder of their own.
struct Files(PathBuf);

impl Files {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            "thrum-draw3d-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let root = std::env::temp_dir().join(name);
        fs::create_dir_all(root.join("effects")).expect("a folder for effects");
        let files = [
            (
                "puff",
                "Effect3d(look: Puff, count: 40, from: Sphere(0.1), life: 1.0, speed: 2.0, cone: 40.0,
                    drag: 1.0, size: [(0.0, 0.1), (1.0, 0.5)])",
            ),
            (
                "flash",
                "// What stays on the muzzle.\nEffect3d(look: Flame, count: 1, life: 1.0, speed: 1.0, cone: 0.0, follows: true)",
            ),
            (
                "steam",
                "Effect3d(rate: 60.0, life: 1.0, speed: 1.0, cone: 0.0, drag: 2.0, gravity: (0.0, 1.0, 0.0))",
            ),
            (
                "spark",
                "Effect3d(count: 8, life: 1.0, speed: 10.0, stretch: 0.01, cone: 0.0, glow: 4.0)",
            ),
            ("flat", "Effect(count: 4)"),
        ];
        for (name, text) in files {
            let file = root.join(format!("effects/{name}.effect.ron"));
            fs::write(file, text).expect("an effect file");
        }
        Self(root)
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn near(got: [f32; 3], want: [f32; 3]) -> bool {
    got.iter().zip(want).all(|(a, b)| (a - b).abs() < 2e-3)
}

fn length([x, y, z]: [f32; 3]) -> f32 {
    x.hypot(y).hypot(z)
}

fn away(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|axis| a[axis] - b[axis])
}

#[derive(Component)]
struct Rocket;

#[derive(Event)]
struct Burst {
    rocket: Entity,
    /// An entity that stands nowhere.
    pad: Entity,
}

#[derive(Component)]
struct Pad;

#[derive(Resource)]
struct Fuse(u32);

fn fly(mut rockets: Query<'_, &mut Transform3d, With<Rocket>>) {
    for at in &mut rockets {
        at.position.x += num(0.5);
    }
}

fn explode(
    mut fuse: ResMut<'_, Fuse>,
    rockets: Query<'_, Entity, With<Rocket>>,
    pads: Query<'_, Entity, With<Pad>>,
    mut entities: Entities<'_>,
    mut bursts: Emit<'_, Burst>,
) {
    fuse.0 = fuse.0.saturating_sub(1);
    if fuse.0 == 0 {
        for (rocket, pad) in rockets.iter().zip(&pads) {
            bursts.send(Burst { rocket, pad });
            entities.despawn(rocket);
        }
    }
}

fn smoke(bursts: Events<'_, Burst>, mut draw: Draw3d<'_>, mut audio: Audio<'_>) {
    for burst in bursts.read() {
        let nose = Spot3d::on(burst.rocket, [0.0, 0.0, -1.0]);
        draw.burst(PUFF, nose);
        draw.light(Light3d::point(Color::WHITE, 8), nose)
            .lasting(seconds(0.05));
        audio.play(BANG).at(nose);
        audio.play(ECHO).at(Spot3d::on(burst.pad, [0.0; 3]));
    }
}

#[test]
fn a_rocket_bursts_in_the_tick_that_despawns_it() -> Result {
    let files = Files::new();
    let mut game = Game::new("Rocket")
        .component::<Rocket>()
        .component::<Pad>()
        .scene(|scene: &mut Scene| {
            scene.camera(Camera3d::default());
            scene.resource(Fuse(3));
            scene.rules((fly, explode));
            scene.each_frame(smoke);
        })
        .test_setup()
        .__effects_dir(&files.0)
        .start()?;
    game.spawn((Transform3d::at(0, 2, 0), Model::cuboid(0.2, 0.2, 1), Rocket))?;
    game.spawn((Pad,))?;
    game.step_ticks(2)?;
    game.screen().advance(seconds(DT))?;
    assert_eq!(game.screen().bursts3d(), []);
    game.step()?;
    game.screen().advance(seconds(DT))?;
    // It moved a third time before it burst, and its nose is a metre ahead, which is -z.
    let bursts = game.screen().bursts3d();
    assert_eq!(bursts.len(), 1, "{:?}", game.screen().diagnostics());
    assert!(near(bursts[0].at, [1.5, 2.0, -1.0]), "{bursts:?}");
    assert_eq!(bursts[0].effect, PUFF);
    let sounds = game.screen().sounds();
    assert_eq!(sounds.len(), 1, "{sounds:?}");
    assert!(near(sounds[0].at3d.expect("a place").f32(), bursts[0].at));
    let unheard = game.screen().unheard();
    assert_eq!(
        (unheard.len(), unheard[0].sound, unheard[0].why),
        (1, ECHO, Unheard::Nowhere)
    );
    let particles = game.screen().particles3d();
    assert_eq!(particles.len(), 40);
    let start = bursts[0].at;
    assert!(particles.iter().all(|p| length(away(p.at, start)) < 0.1001));
    let lights = game.screen().lights3d();
    assert_eq!(lights.len(), 1);
    assert!(lights[0].entity.is_none() && near(lights[0].at, start));

    // Ahead of a rocket that faces -z, within 20 degrees of it and slowed by the air.
    game.screen().advance(seconds(0.5))?;
    let slowed = 2.0 * (1.0 - (-0.5_f32).exp());
    for particle in game.screen().particles3d() {
        let gone = away(particle.at, start);
        assert!(gone[2] < -slowed * 0.9 + 0.1, "{particle:?}");
        assert!(length(gone) < slowed + 0.1001, "{particle:?}");
    }
    assert_eq!(game.screen().lights3d(), [], "its flash is over");
    game.screen().advance(seconds(0.6))?;
    assert_eq!(game.screen().particles3d(), []);
    assert_eq!(game.screen().bursts3d(), []);
    Ok(())
}

thread_local! {
    static PLAN: Cell<Plan> = const { Cell::new(Plan::NONE) };
    static GUN: Cell<Option<Entity>> = const { Cell::new(None) };
}

#[derive(Clone, Copy)]
struct Plan {
    burst: Option<EffectAsset>,
    steam: bool,
    drift: [f32; 3],
    lights: u32,
    tracer: bool,
    holes: u32,
    on: bool,
    trail: Option<f32>,
    spin: f32,
}

impl Plan {
    const NONE: Self = Self {
        burst: None,
        steam: false,
        drift: [0.0; 3],
        lights: 0,
        tracer: false,
        holes: 0,
        on: false,
        trail: None,
        spin: 0.0,
    };
}

#[derive(Component)]
struct Crate;

/// The gun turns by the plan's angle about the world's origin, two metres from it.
fn drive(mut crates: Query<'_, &mut Transform3d, With<Crate>>) {
    let plan = PLAN.get();
    for at in &mut crates {
        at.position.x += num(0.1);
        if plan.spin != 0.0 {
            at.rotation = Rot3::about_y(Angle::degrees(plan.spin));
            let (sin, cos) = plan.spin.to_radians().sin_cos();
            at.position = vec3(-2.0 * sin, 0, -2.0 * cos);
        }
    }
}

fn act(mut draw: Draw3d<'_>) {
    let plan = PLAN.get();
    let gun = GUN.get();
    let muzzle = gun.map_or(Spot3d::from([0.0; 3]), |gun| {
        Spot3d::on(gun, [0.0, 0.0, -1.0])
    });
    if let Some(effect) = plan.burst {
        draw.burst(effect, muzzle).drift(plan.drift);
    }
    if plan.steam {
        draw.emit(STEAM, muzzle).toward(Vec3::UP).drift(plan.drift);
    }
    for light in 0..plan.lights {
        let lamp = Light3d::point(Color::WHITE, 5).lumens(100 + light);
        draw.light(lamp, [0.0, 1.0, 0.0]);
    }
    if plan.tracer {
        draw.tracer(muzzle, [0.0, 0.0, -31.0]).speed(300.0);
    }
    for hole in 0..plan.holes {
        let up = f32::from(u16::try_from(hole).expect("a few holes")) * 0.01;
        draw.decal(HOLE, [0.5, up, 1.0], [0.0, 0.0, 1.0])
            .on(gun.filter(|_| plan.on))
            .lasting(seconds(2));
    }
    if let Some(lasting) = plan.trail {
        draw.trail(muzzle).lasting(seconds(f64::from(lasting)));
    }
}

fn range(files: &Files) -> Result<TestGame> {
    PLAN.set(Plan::NONE);
    GUN.set(None);
    Game::new("Range")
        .component::<Crate>()
        .scene(|scene: &mut Scene| {
            scene.camera(Camera3d::looking_at([0.0, 1.0, 5.0], [0.0; 3]));
            scene.rules(drive);
            scene.each_frame(act);
        })
        .test_setup()
        .__effects_dir(&files.0)
        .start()
}

fn with_crate(files: &Files) -> Result<TestGame> {
    let mut game = range(files)?;
    let gun = game.spawn((Transform3d::at(0, 0, 0), Model::cuboid(1, 1, 2), Crate))?;
    GUN.set(Some(gun));
    Ok(game)
}

/// One picture in which the plan is drawn, and none of it afterwards.
fn once(game: &mut TestGame, plan: Plan) -> Result {
    PLAN.set(plan);
    game.screen().advance(seconds(DT))?;
    PLAN.set(Plan::NONE);
    Ok(())
}

#[test]
fn what_follows_a_spot_stays_on_it_and_the_rest_stays_behind() -> Result {
    let files = Files::new();
    let mut game = with_crate(&files)?;
    game.step()?;
    for effect in [FLASH, PUFF] {
        let burst = Some(effect);
        once(
            &mut game,
            Plan {
                burst,
                ..Plan::NONE
            },
        )?;
    }
    let of = |game: &mut TestGame, effect: EffectAsset| -> [f32; 3] {
        let all = game.screen().particles3d();
        all.iter()
            .find(|particle| particle.effect == effect)
            .expect("a particle")
            .at
    };
    let puff = of(&mut game, PUFF);
    game.step_ticks(30)?;
    game.screen().advance(seconds(0.5))?;
    // Half a second ahead of a muzzle that went 3 metres to the right.
    let flash = of(&mut game, FLASH);
    let muzzle = game
        .screen()
        .spot(Spot3d::on(GUN.get().expect("a gun"), [0.0, 0.0, -1.0]));
    let ahead = away(flash, muzzle.expect("a muzzle"));
    assert!(near(ahead, [0.0, 0.0, -0.5 - 1.0 / 60.0]), "{ahead:?}");
    assert!((of(&mut game, PUFF)[0] - puff[0]).abs() < 0.5);
    Ok(())
}

#[test]
fn a_stream_is_the_same_at_every_picture_rate_and_drifts_with_the_wind() -> Result {
    let files = Files::new();
    let play = |pictures: u32| -> Result<Vec<[f32; 3]>> {
        let mut game = range(&files)?;
        game.step()?;
        PLAN.set(Plan {
            steam: true,
            drift: [2.0, 0.0, 0.0],
            ..Plan::NONE
        });
        game.screen().picture(true)?;
        for _ in 0..pictures {
            game.screen().advance(seconds(0.5 / f64::from(pictures)))?;
        }
        let mut at: Vec<_> = game.screen().particles3d().iter().map(|p| p.at).collect();
        at.sort_by(|a, b| a[1].total_cmp(&b[1]));
        Ok(at)
    };
    let (often, seldom) = (play(60)?, play(5)?);
    assert_eq!(often.len(), 30);
    assert_eq!(often.len(), seldom.len());
    assert!(often.iter().zip(&seldom).all(|(a, b)| near(*a, *b)));
    // The oldest is nearly half a second old. Air at 2 m/s with a drag of 2 has it up to speed soon.
    let oldest = often.last().expect("a particle");
    let (age, drag) = (29.0_f32 / 60.0, 2.0);
    let own = (1.0 - (-drag * age).exp()) / drag;
    let push = (age - own) / drag;
    assert!(
        near(*oldest, [2.0 * (age - own), own + push, 0.0]),
        "{oldest:?}"
    );
    Ok(())
}

/// Where the oldest of the steam is.
fn oldest(game: &mut TestGame) -> [f32; 3] {
    let all = game.screen().particles3d();
    let oldest = all.iter().max_by(|a, b| a.age.total_cmp(&b.age));
    oldest.expect("some steam").at
}

#[test]
fn a_wind_that_turns_takes_steam_from_where_it_is() -> Result {
    let files = Files::new();
    let mut game = range(&files)?;
    game.step()?;
    let blow = |game: &mut TestGame, x: f32, pictures: u32| -> Result<[f32; 3]> {
        PLAN.set(Plan {
            steam: true,
            drift: [x, 0.0, 0.0],
            ..Plan::NONE
        });
        for _ in 0..pictures {
            game.screen().advance(seconds(DT))?;
        }
        Ok(oldest(game))
    };
    let mut last = blow(&mut game, 0.0, 31)?;
    assert_eq!(last[0], 0.0);
    // No gust moves it further in one picture than wind goes.
    for gust in [8.0, -8.0, 0.0, 3.0] {
        let at = blow(&mut game, gust, 1)?;
        assert!((at[0] - last[0]).abs() < 8.0 / 60.0, "{last:?} to {at:?}");
        last = at;
    }
    // After a calm start it goes with a wind as steam does that is born into it.
    let mut game = range(&files)?;
    game.step()?;
    blow(&mut game, 0.0, 20)?;
    let at = blow(&mut game, 2.0, 30)?;
    let (time, drag) = (29.0_f32 / 60.0, 2.0);
    let far = 2.0 * (time - (1.0 - (-drag * time).exp()) / drag);
    assert!((at[0] - far).abs() < 2e-3, "{at:?}, not {far} along");
    Ok(())
}

#[test]
fn a_line_with_no_length_that_a_number_holds_is_not_drawn() -> Result {
    let mut game = Game::new("Far")
        .scene(|scene: &mut Scene| {
            scene.camera(Camera3d::default());
            scene.each_frame(|mut draw: Draw3d<'_>| {
                draw.tracer([f32::MAX; 3], [-f32::MAX; 3]);
                draw.line([f32::MAX; 3], [0.0; 3]);
                draw.line([1.0, 0.0, 0.0], [0.0; 3]);
            });
        })
        .test()?;
    game.screen().advance(seconds(DT))?;
    let lines = game.screen().lines3d();
    assert_eq!(lines.len(), 1, "{lines:?}");
    Ok(())
}

#[test]
fn a_scene_holds_its_most_particles_and_no_more() -> Result {
    let files = Files::new();
    let mut game = Game::new("Few")
        .scene(|scene: &mut Scene| {
            scene.camera(Camera3d::default());
            scene.max_particles(50);
            scene.each_frame(|mut draw: Draw3d<'_>| {
                draw.burst(PUFF, [0.0, 0.0, -4.0]);
            });
        })
        .test_setup()
        .__effects_dir(&files.0)
        .start()?;
    for _ in 0..3 {
        game.screen().advance(seconds(DT))?;
        assert!((40..=50).contains(&game.screen().particles3d().len()));
    }
    Ok(())
}

#[test]
fn a_spark_is_as_long_as_it_flies_in_its_stretch() -> Result {
    let files = Files::new();
    let mut game = range(&files)?;
    let burst = Some(SPARK);
    once(
        &mut game,
        Plan {
            burst,
            ..Plan::NONE
        },
    )?;
    let sparks = game.screen().particles3d();
    assert_eq!(sparks.len(), 8);
    // From a plain place they go up.
    assert!(near(away(sparks[0].at, sparks[0].tail), [0.0, 0.1, 0.0]));
    assert_eq!(sparks[0].glow.to_bits(), 4.0_f32.to_bits());
    Ok(())
}

#[test]
fn a_flash_puts_no_lamp_out_and_the_strongest_eight_show() -> Result {
    let files = Files::new();
    let mut game = range(&files)?;
    for lamp in 0..70 {
        game.spawn((
            Transform3d::at(lamp, 2, 0),
            Light3d::point(Color::WHITE, 4).lumens(900),
        ))?;
    }
    game.step()?;
    once(
        &mut game,
        Plan {
            lights: 12,
            ..Plan::NONE
        },
    )?;
    let lights = game.screen().lights3d();
    let drawn: Vec<f32> = lights
        .iter()
        .filter(|light| light.entity.is_none())
        .map(|light| light.lumens)
        .collect();
    assert_eq!(lights.len() - drawn.len(), 64);
    assert_eq!(
        drawn,
        [111.0, 110.0, 109.0, 108.0, 107.0, 106.0, 105.0, 104.0]
    );
    game.screen().advance(seconds(DT))?;
    assert_eq!(
        game.screen().lights3d().len(),
        64,
        "a light lasts one picture"
    );
    Ok(())
}

#[test]
fn a_tracer_leaves_the_muzzle_and_flies_once() -> Result {
    let files = Files::new();
    let mut game = with_crate(&files)?;
    game.step()?;
    once(
        &mut game,
        Plan {
            tracer: true,
            ..Plan::NONE
        },
    )?;
    let muzzle = Spot3d::on(GUN.get().expect("a gun"), [0.0, 0.0, -1.0]);
    let from = game.screen().spot(muzzle).expect("a muzzle");
    let line = game.screen().lines3d().pop().expect("a tracer");
    assert_eq!(line.kind, DrawnLineKind3d::Tracer);
    assert!(near(line.points[0], from), "{line:?}");
    assert!((length(away(line.points[1], from)) - 6.0).abs() < 1e-3);
    // The gun goes on, and what it fired does not turn with it.
    game.step_ticks(3)?;
    game.screen().advance(seconds(0.05))?;
    let line = game.screen().lines3d().pop().expect("a tracer");
    assert!(
        (length(away(line.points[0], from)) - 15.0).abs() < 1e-2,
        "{line:?}"
    );
    game.screen().advance(seconds(0.06))?;
    assert_eq!(game.screen().lines3d(), []);
    Ok(())
}

#[test]
fn a_hole_stays_on_a_moving_crate_and_goes_with_it() -> Result {
    let files = Files::new();
    let mut game = with_crate(&files)?;
    game.step()?;
    once(
        &mut game,
        Plan {
            holes: 1,
            on: true,
            ..Plan::NONE
        },
    )?;
    once(
        &mut game,
        Plan {
            holes: 1,
            ..Plan::NONE
        },
    )?;
    let place = |game: &mut TestGame| -> Vec<[f32; 3]> {
        game.screen()
            .decals()
            .iter()
            .map(|decal| decal.at)
            .collect()
    };
    let first = place(&mut game);
    assert_eq!(first.len(), 2);
    game.step_ticks(10)?;
    game.screen().advance(seconds(DT))?;
    let then = place(&mut game);
    let moved = away(then[0], first[0]);
    assert!(near(moved, [1.0, 0.0, 0.0]), "{moved:?}");
    assert!(near(then[1], first[1]));

    // Turned with it as well: the crate now faces the other way.
    PLAN.set(Plan {
        spin: 180.0,
        ..Plan::NONE
    });
    game.step()?;
    game.screen().advance(seconds(DT))?;
    game.step()?;
    game.screen().advance(seconds(1.0))?;
    let hole = game.screen().decals()[0];
    assert!(near(hole.normal, [0.0, 0.0, -1.0]), "{hole:?}");
    let gun = GUN.get().expect("a gun");
    game.run(move |mut entities: Entities<'_>| entities.despawn(gun))?;
    game.step()?;
    PLAN.set(Plan::NONE);
    GUN.set(None);
    game.screen().advance(seconds(DT))?;
    assert_eq!(place(&mut game).len(), 1);
    // The other one fades in its last second and is gone after two.
    assert!(game.screen().decals()[0].alpha < 1.0);
    game.screen().advance(seconds(1.0))?;
    assert_eq!(game.screen().decals(), []);
    Ok(())
}

#[test]
fn the_oldest_hole_gives_way() -> Result {
    let files = Files::new();
    let mut game = range(&files)?;
    once(
        &mut game,
        Plan {
            holes: 200,
            ..Plan::NONE
        },
    )?;
    once(
        &mut game,
        Plan {
            holes: 100,
            ..Plan::NONE
        },
    )?;
    let holes = game.screen().decals();
    assert_eq!(holes.len(), 256);
    assert!((holes[0].at[1] - 0.44).abs() < 1e-3, "{:?}", holes[0]);
    Ok(())
}

#[test]
fn a_trail_bends_with_its_way_and_a_straight_one_stays_cheap() -> Result {
    let files = Files::new();
    let mut game = with_crate(&files)?;
    let trail = Some(1.0);
    PLAN.set(Plan {
        trail,
        ..Plan::NONE
    });
    for _ in 0..30 {
        game.step()?;
        game.screen().advance(seconds(DT))?;
    }
    let line = game.screen().lines3d().pop().expect("a trail");
    assert_eq!(line.kind, DrawnLineKind3d::Trail);
    assert!(line.points.len() < 8, "{}", line.points.len());
    // Now it goes round in a circle, 9 degrees a tick.
    for tick in 1..=30_u8 {
        PLAN.set(Plan {
            trail,
            spin: 9.0 * f32::from(tick),
            ..Plan::NONE
        });
        game.step()?;
        game.screen().advance(seconds(DT))?;
    }
    let line = game.screen().lines3d().pop().expect("a trail");
    let round: Vec<_> = line.points.iter().rev().take(20).collect();
    for pair in round.windows(2) {
        // The muzzle is three metres out.
        assert!((length(*pair[0]) - 3.0).abs() < 1e-2, "{pair:?}");
        assert!(length(away(*pair[0], *pair[1])) < 0.55, "{pair:?}");
    }
    // Asked for no more, its last second lives on from the old end.
    PLAN.set(Plan::NONE);
    let whole = line.points.len();
    game.screen().advance(seconds(0.75))?;
    let left = game.screen().lines3d().pop().expect("its end");
    assert!(left.points.len() < whole / 2);
    assert_eq!(left.points.last(), line.points.last());
    game.screen().advance(seconds(0.3))?;
    assert_eq!(game.screen().lines3d(), []);
    Ok(())
}

#[test]
fn going_back_clears_what_has_not_happened_yet() -> Result {
    let files = Files::new();
    let mut game = with_crate(&files)?;
    game.step()?;
    for _ in 0..3 {
        PLAN.set(Plan {
            holes: 2,
            trail: Some(5.0),
            burst: Some(PUFF),
            ..Plan::NONE
        });
        game.step()?;
        game.screen().advance(seconds(DT))?;
    }
    PLAN.set(Plan::NONE);
    assert_eq!(game.screen().decals().len(), 6);
    assert_eq!(game.screen().lines3d().len(), 1);
    game.rewind(2)?;
    game.screen().advance(seconds(DT))?;
    assert_eq!(game.screen().decals(), []);
    assert_eq!(game.screen().lines3d(), []);
    assert!(!game.screen().particles3d().is_empty(), "smoke drifts on");
    Ok(())
}

#[test]
fn drawing_changes_nothing_in_the_world() -> Result {
    let files = Files::new();
    let play = |drawn: bool| -> Result<Vec<u64>> {
        let mut game = with_crate(&files)?;
        let mut digests = Vec::new();
        for tick in 0..40_u8 {
            if drawn {
                PLAN.set(Plan {
                    burst: (tick % 7 == 0).then_some(PUFF),
                    steam: true,
                    lights: 2,
                    tracer: tick % 5 == 0,
                    holes: 1,
                    on: true,
                    trail: Some(0.5),
                    ..Plan::NONE
                });
            }
            game.step()?;
            game.screen().advance(seconds(DT))?;
            digests.push(game.digest());
        }
        Ok(digests)
    };
    assert_eq!(play(true)?, play(false)?);
    Ok(())
}

#[test]
fn an_effect_of_the_other_kind_and_a_lost_spot_are_named_once() -> Result {
    let files = Files::new();
    let mut game = with_crate(&files)?;
    let gun = GUN.get().expect("a gun");
    game.step()?;
    let burst = Some(FLAT);
    for _ in 0..2 {
        once(
            &mut game,
            Plan {
                burst,
                ..Plan::NONE
            },
        )?;
    }
    let said = |game: &mut TestGame, part: &str| -> Vec<String> {
        let screen = game.screen();
        let lines = screen.diagnostics().iter();
        lines.filter(|line| line.contains(part)).cloned().collect()
    };
    assert_eq!(
        said(&mut game, "2D effect"),
        ["effects/flat is a 2D effect. Write `Effect3d(..)` in its file to play it with `Draw3d`."]
    );
    assert_eq!(game.screen().particles3d(), []);
    game.run(move |mut entities: Entities<'_>| entities.despawn(gun))?;
    game.step_for(seconds(2))?;
    let burst = Some(PUFF);
    for _ in 0..2 {
        once(
            &mut game,
            Plan {
                burst,
                ..Plan::NONE
            },
        )?;
    }
    let lost = said(&mut game, "Draw3d::burst at");
    assert_eq!(lost.len(), 1, "{lost:?}");
    assert!(lost[0].contains("draw3d.rs") && lost[0].contains("more than a second ago"));
    Ok(())
}

/// A cart that rolls over a ridge along x, on a line that knows nothing of it.
#[derive(Component)]
struct Cart;

fn roll(mut carts: Query<'_, &mut Transform3d, With<Cart>>) {
    for at in &mut carts {
        at.position.x += num(0.05);
    }
}

fn skid(carts: Query<'_, Entity, With<Cart>>, mut draw: Draw3d<'_>) {
    for cart in &carts {
        for (key, side) in [(0, -0.6), (1, 0.6)] {
            draw.trail(Spot3d::on(cart, [0.0, 0.0, side]))
                .key(key)
                .flat()
                .lasting(seconds(9));
        }
    }
}

#[test]
fn a_skid_mark_lies_on_the_bumps_it_passes() -> Result {
    fn build(mut level: LevelMut3d<'_>, mut entities: Entities<'_>) {
        let heights = (0..9).map(|_| (0..9).map(|x| if x == 4 { num(0.4) } else { Num::ZERO }));
        level.load(&Terrain::from_heights(heights, 1), Layer::new("ground"));
        entities.spawn((Transform3d::at(-3, 0.2, 0), Cart));
    }
    let mut game = Game::new("Cart")
        .scene(|scene: &mut Scene| {
            scene.camera(Camera3d::looking_at([0.0, 4.0, 6.0], [0.0; 3]));
            scene.on_enter(build);
            scene.rules(roll);
            scene.each_frame(skid);
        })
        .test()?;
    for _ in 0..120 {
        game.step()?;
        game.screen().advance(Seconds::ZERO)?;
    }
    let lines = game.screen().lines3d();
    assert_eq!(lines.len(), 2);
    for line in &lines {
        for [x, y, _] in &line.points {
            let ridge = 0.4 * (1.0 - x.abs()).max(0.0);
            assert!((y - ridge).abs() < 0.01, "{y} for {ridge} at {x}");
        }
        // Few points lie on the ways up and down, and each of its bends has one.
        for bend in [-1.0_f32, 0.0, 1.0] {
            assert!(
                line.points.iter().any(|at| (at[0] - bend).abs() < 0.11),
                "{:?}",
                line.points
            );
        }
        assert!(line.points.len() < 20, "{}", line.points.len());
    }
    Ok(())
}

#[cfg(all(feature = "dev", feature = "ui"))]
#[test]
fn a_trace_lists_what_a_picture_drew() -> Result {
    fn draw(mut draw: Draw3d<'_>, frame: Frame) {
        draw.line([0.0; 3], [0.0, frame.in_scene(), 0.0]);
        draw.decal(HOLE, [frame.in_scene(), 0.0, 0.0], Vec3::UP);
        draw.emit(STEAM, [0.0; 3]);
    }
    let describe = || {
        // A recording wants a game whose rules can be checked. This one has none.
        let rules = thrum::RulesModule::declared(
            module_path!(),
            "crate::draw3d::rules",
            Some("run"),
            None,
            (None, None, "it", None),
        );
        Game::new("Marks").add(rules).scene(|scene: &mut Scene| {
            scene.camera(Camera3d::looking_at([0.0, 1.0, 5.0], [0.0; 3]));
            scene.each_frame(draw);
        })
    };
    let mut game = describe().test()?;
    game.start_recording()?;
    game.step_ticks(12)?;
    let run = game.finish_recording().expect("a recording");
    let report = describe().trace_input(run, 10, None, [640, 360])?;
    let report: serde_json::Value = serde_json::from_str(&report).expect("a JSON trace");
    let text = report["screen"]["changes"].to_string();
    for name in ["decals", "lines", "marks/hole", "Line"] {
        assert!(text.contains(name), "{name} is not in {text}");
    }
    Ok(())
}
