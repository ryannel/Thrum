//! The solid part of a 3D scene: what rules add to it, what it answers and how it is kept.

use thrum::{TestGame, prelude::*};

const GROUND: Layer = Layer::new("ground");
const ROCKS: Layer = Layer::new("rocks");
const START: Mark = Mark::new("start");
const CAMP: Mark = Mark::new("camp");

/// A 4 by 4 field of 2 m cells that rises 1 m a cell towards +x, with a spike in its middle.
fn hill() -> Terrain {
    Terrain::from_heights(
        (0..5)
            .map(|row| (0..5).map(move |column| if (row, column) == (2, 2) { 5 } else { column })),
        2,
    )
}

fn furnish(mut level: LevelMut3d<'_>) {
    level.load(&hill(), GROUND);
    let post = Model::cylinder(1, 2);
    level.add(post, Transform3d::at(20, 1, 0), ROCKS);
    level.place(Model::cuboid(1, 1, 1), Transform3d::at(24, 1, 0));
    level.add_box(vec3(28, 1, 0), vec3(2, 2, 2), ROCKS);
    level.set_mark(START, vec3(1, 2, 3));
    level.set_mark(CAMP, vec3(4, 0, 0));
    level.set_mark(CAMP, vec3(-4, 0, 0));
}

fn field() -> Result<TestGame> {
    Game::new("Field")
        .scene(|scene: &mut Scene| scene.on_enter(furnish))
        .test()
}

#[test]
fn a_level_answers_for_terrain_models_boxes_and_marks() -> Result {
    let game = field()?;
    let level = game.level3d();
    assert_eq!(level.piece_count(), 4);
    // The field is centred on the origin, and its corners have the heights it was given.
    assert_eq!(level.ground_height(-4, -4), Some(num(0.0)));
    assert_eq!(level.ground_height(4, 4), Some(num(4.0)));
    assert_eq!(level.ground_height(0, 0), Some(num(5.0)));
    assert_eq!(level.ground_height(1, 4), Some(num(2.5)));
    assert_eq!(level.ground_height(12, 0), None);
    assert_eq!(level.ground_height(28, 0), Some(num(2.0)));

    // A round post is round: the corner of its box is open, and its side is not.
    assert_eq!(level.solid_at(vec3(20.7, 1, 0.6)), Some(ROCKS));
    assert_eq!(level.solid_at(vec3(20.8, 1, 0.8)), None);
    let side = level
        .ray(vec3(15, 1, 0), vec3(25, 1, 0))
        .first_hit()
        .unwrap();
    assert!((side.point.x - 19).abs() < 0.03, "{side:?}");
    // What is only placed is not there to be met.
    assert_eq!(level.solid_at(vec3(24, 1, 0)), None);

    let ball = Collider3d::sphere(0.5);
    let met = level.touching(vec3(27, 1, 0), &ball);
    assert_eq!((met.iter().count(), met.first().unwrap().layer), (1, ROCKS));
    assert!(!level.touching(vec3(27, 1, 0), &ball).on(GROUND).any());
    assert!(level.standing(vec3(28, 2, 0), &ball.standing()));
    assert!(!level.standing(vec3(28, 2.5, 0), &ball.standing()));

    assert_eq!(level.mark(START), vec3(1, 2, 3));
    assert_eq!(
        level.marks(CAMP).collect::<Vec<_>>(),
        [vec3(4, 0, 0), vec3(-4, 0, 0)]
    );
    let bounds = level.bounds();
    assert_eq!(
        (bounds.min.x, bounds.max.x, bounds.max.y),
        (num(-4.0), num(29.0), num(5.0))
    );
    Ok(())
}

#[derive(Resource, Default)]
struct Gate(Option<LevelPiece>, u32);

/// Put a wall up on the second tick and take it down on the fourth.
fn work(mut level: LevelMut3d<'_>, mut gate: ResMut<'_, Gate>) {
    gate.1 += 1;
    if gate.1 == 2 {
        gate.0 = Some(level.add_box(vec3(0, 1, 0), vec3(1, 2, 4), ROCKS));
        level.set_mark(START, vec3(9, 0, 0));
    } else if gate.1 == 4 {
        let wall = gate.0.take().expect("the wall of tick 2");
        assert!(level.remove(wall));
        assert!(!level.remove(wall));
    }
}

fn raise(mut level: LevelMut3d<'_>) {
    level.load(&hill(), GROUND);
}

fn gated() -> Game {
    Game::new("Gate")
        .add(thrum::RulesModule::declared(
            module_path!(),
            "crate::level3d",
            Some("gate rules"),
            None,
            (None, None, "it", None),
        ))
        .resource(Gate::default())
        .scene(|scene: &mut Scene| {
            scene.ground(Ground::flat().on(GROUND));
            scene.on_enter(raise);
            scene.rules(work);
        })
}

fn open(game: &TestGame) -> bool {
    let level = game.level3d();
    level
        .ray(vec3(-5, 1, 0), vec3(5, 1, 0))
        .on(ROCKS)
        .first_hit()
        .is_none()
}

#[test]
fn a_level_edit_is_state_that_rewinds_records_and_replays() -> Result {
    let mut game = gated().test()?;
    game.start_recording()?;
    let mut seen = Vec::new();
    for _ in 0..5 {
        game.step()?;
        seen.push((
            open(&game),
            game.level3d().marks(START).count(),
            game.digest(),
        ));
    }
    let shut: Vec<_> = seen.iter().map(|tick| (tick.0, tick.1)).collect();
    assert_eq!(
        shut,
        [(true, 0), (false, 1), (false, 1), (true, 1), (true, 1)]
    );
    assert_eq!(game.level3d().ground_height(20, 3), Some(Num::ZERO));
    let run = game.finish_recording().expect("recording");

    game.rewind(3)?;
    assert_eq!((open(&game), game.digest()), (false, seen[1].2));
    game.step_ticks(3)?;
    assert_eq!((open(&game), game.digest()), (true, seen[4].2));

    let place = thrum_test_support::Scratch::new("level3d-recording");
    let path = place.join("gate.run");
    run.write(&path)?;
    assert_eq!(gated().play_recording(&path)?.digest(), seen[4].2);
    #[cfg(all(feature = "dev", feature = "ui"))]
    {
        let report = gated().trace_input(run, 2, None, [640, 480])?;
        assert!(report.contains("\"kind\":\"level3d\""), "{report}");
    }
    Ok(())
}

/// A recording begun later starts from an image, which holds the terrain, the wall and the mark.
#[test]
fn a_recording_begun_with_the_wall_up_carries_the_level() -> Result {
    let mut game = gated().test()?;
    game.step_ticks(3)?;
    game.start_recording()?;
    game.step_ticks(3)?;
    let run = game.finish_recording().expect("recording");
    assert!(run.starts_from_image());
    let place = thrum_test_support::Scratch::new("level3d-image");
    let path = place.join("gate.run");
    run.write(&path)?;
    let replayed = gated().play_recording(&path)?;
    assert_eq!((open(&replayed), replayed.digest()), (true, game.digest()));
    let level = replayed.level3d();
    assert_eq!(level.ground_height(0, 0), Some(num(5.0)));
    assert_eq!(level.mark(START), vec3(9, 0, 0));
    Ok(())
}

#[test]
fn an_edit_that_cannot_be_kept_is_refused_whole() -> Result {
    type Edit = fn(&mut LevelMut3d<'_>);
    let cases: [(&str, &str, Edit); 7] = [
        ("T0607", "all 4 piece slots", |level| {
            for x in 0..5 {
                level.add_box(vec3(x * 2, 0, 0), vec3(1, 1, 1), ROCKS);
            }
        }),
        ("T0609", "size", |level| {
            level.add_box(Vec3::ZERO, vec3(1, -1, 1), ROCKS);
        }),
        ("T0609", "center", |level| {
            level.add_box(vec3(40_000, 0, 0), vec3(1, 1, 1), ROCKS);
        }),
        ("T0609", "model: every size", |level| {
            level.add(Model::sphere(-1), Transform3d::ORIGIN, ROCKS);
        }),
        ("T0609", "the scale", |level| {
            level.add(Model::sphere(1), Transform3d::ORIGIN.scaled(0), ROCKS);
        }),
        ("T0609", "row 1 has 2 where row 0 has 3", |level| {
            level.load(
                &Terrain::from_heights([vec![0, 0, 0], vec![0, 0]], 1),
                GROUND,
            );
        }),
        ("T0609", "cell", |level| {
            level.load(&Terrain::from_heights([[0, 0], [0, 0]], 0), GROUND);
        }),
    ];
    for (code, words, edit) in cases {
        let mut game = Game::new("Refused")
            .scene(move |scene: &mut Scene| {
                scene.level_shapes(4);
                scene.rules(move |mut level: LevelMut3d<'_>| edit(&mut level));
            })
            .test()?;
        let before = game.digest();
        let error = game.step().unwrap_err();
        assert_eq!(error.code(), code, "{words}: {error}");
        assert!(error.to_string().contains(words), "{words}: {error}");
        assert_eq!((game.digest(), game.level3d().piece_count()), (before, 0));
    }
    let mut game = field()?;
    for (mark, found) in [(CAMP, 2), (Mark::new("nowhere"), 0)] {
        let error = game
            .run(move |level: Level3d<'_>| level.mark(mark))
            .unwrap_err();
        assert_eq!(error.code(), "T0608");
        assert!(
            error
                .to_string()
                .contains(&format!("found {found} occurrences")),
            "{error}"
        );
    }
    Ok(())
}

const LAND: Noise = Noise::new(44);

/// Hills with a cliff along x = 40.
fn hills(x: Num, z: Num) -> Num {
    LAND.hills(x, z, 120) * 6 + if x > 40 { num(20.0) } else { num(0.0) }
}

fn valley() -> Terrain {
    Terrain::shaped(256, 1, hills)
        .material(SoilAsset::GRASS)
        .soil(Soil::new(SoilAsset::ROCK).steep(40, 50))
        .soil(Soil::new(SoilAsset::SNOW).above(18, 20))
}

fn standing_on(ground: impl Into<Ground> + Clone + Send + Sync + 'static) -> Result<TestGame> {
    Game::new("Valley")
        .scene(move |scene: &mut Scene| {
            scene.ground(ground.clone());
            scene.rules(|_: Level3d<'_>| {});
        })
        .test()
}

#[test]
fn a_scene_stands_on_ground_from_a_function() -> Result {
    let mut game = standing_on(valley().on(GROUND))?;
    game.step()?;
    let level = game.level3d();
    for (x, z) in [(0, 0), (-128, 128), (63, 64), (100, -90)] {
        // The ground is looked for from 32 km up, where a number's steps are 2 mm.
        let height = level.ground_height(x, z).expect("ground");
        assert!(
            (height - hills(x.into(), z.into())).abs() < 0.002,
            "{x} {z}"
        );
    }
    assert_eq!(level.ground_height(129, 0), None);
    let wall = level.ray(vec3(0, 12, 5), vec3(60, 12, 5)).first_hit();
    assert!((wall.expect("the cliff").point.x - 40).abs() < 1);
    assert_eq!(level.solid_at(vec3(0, -20, 0)), Some(GROUND));
    assert_eq!(level.solid_at(vec3(0, 20, 0)), None);
    // It is the scene's own, so no rule added it.
    assert_eq!(
        (level.piece_count(), level.bounds()),
        (0, Bounds3d::default())
    );

    assert_eq!(level.soil_at(vec3(-20, 0, 7)), Some(SoilAsset::GRASS));
    assert_eq!(level.soil_at(vec3(40.5, 9, 7)), Some(SoilAsset::ROCK));
    assert_eq!(level.soil_at(vec3(400, 0, 0)), None);
    Ok(())
}

#[test]
fn a_loaded_terrain_has_its_soils_in_the_digest() -> Result {
    fn enter(mut level: LevelMut3d<'_>) {
        level.load(
            &hill()
                .material(Color::GREEN)
                .soil(Soil::new(SoilAsset::ROCK).above(2, 3)),
            GROUND,
        );
    }
    let game = || Game::new("Field").scene(|scene: &mut Scene| scene.on_enter(enter));
    let mut played = game().test()?;
    let rock = |game: &TestGame| game.level3d().soil_at(vec3(4, 0, 0));
    assert_eq!(rock(&played), Some(SoilAsset::ROCK), "high on the hill");
    assert_eq!(
        played.level3d().soil_at(vec3(-4, 0, 4)),
        Some(Color::GREEN.into())
    );
    played.step()?;
    let digest = played.digest();
    let plain = field()?.digest();
    assert_ne!(digest, plain);
    Ok(())
}

#[test]
fn a_scene_has_one_terrain() {
    fn load(mut level: LevelMut3d<'_>) {
        level.load(&hill(), GROUND);
    }
    let refused = Game::new("Two")
        .scene(|scene: &mut Scene| {
            scene.ground(valley().on(GROUND));
            scene.on_enter(load);
        })
        .test()
        .err()
        .expect("two grounds");
    assert!(refused.to_string().contains("T0609"), "{refused}");
}

#[test]
fn ground_of_no_size_is_refused_with_the_nearest_one() {
    let refused = |across: i32, cell: Num| {
        standing_on(Terrain::shaped(across, cell, hills))
            .err()
            .map_or_default(|error| error.to_string())
    };
    let odd = refused(1_000, num(1.0));
    assert!(odd.contains("T0631"), "{odd}");
    assert!(odd.contains("Make it 1024 m across"), "{odd}");
    let vast = refused(20_000, num(1.0));
    assert!(vast.contains("T0631") && vast.contains("2048"), "{vast}");
    assert!(refused(0, num(1.0)).contains("T0631"));
    assert_eq!(refused(2_048, num(2.0)), "");
}

#[test]
fn ground_has_no_more_soils_with_pictures_than_a_device_holds() {
    let laid = |count: usize| {
        let soil = |index: usize| {
            let name: &'static str = format!("soils/{index}").leak();
            Soil::new(SoilAsset::new(name)).above(4, 5)
        };
        // One that lies twice has its pictures once, and a colour has none.
        let soils = (0..count).chain(0..count).map(soil);
        let plain = (0..60).map(|_| Soil::new(Color::GREEN).above(4, 5));
        let land = soils.chain(plain).fold(valley(), Terrain::soil);
        standing_on(land.on(GROUND)).err()
    };
    // The valley has three of its own.
    assert!(laid(29).is_none());
    let refused = laid(30).expect("one too many").to_string();
    assert!(refused.contains("33 soils with pictures"), "{refused}");
}

#[test]
fn a_height_that_changes_is_named_at_the_next_tick() -> Result {
    static ASKED: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
    fn fickle(x: Num, _: Num) -> Num {
        x / 100 + ASKED.fetch_add(1, std::sync::atomic::Ordering::Relaxed) / 5_000
    }
    let mut game = standing_on(Terrain::shaped(256, 1, fickle).on(GROUND))?;
    game.step()?;
    // Along a line that crosses a tile which is asked twice.
    for x in -120..120 {
        let _found = game.level3d().ground_height(x, -60);
    }
    let fault = game.step().expect_err("two answers").to_string();
    assert!(
        fault.contains("T0632") && fault.contains("at x "),
        "{fault}"
    );
    assert!(!fault.contains("Num"), "{fault}");
    Ok(())
}
