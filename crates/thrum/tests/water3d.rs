//! Lakes and rivers: where a level's water stands, how it moves and what it does to the ground.

use thrum::{TestGame, prelude::*};

const GROUND: Layer = Layer::new("ground");

mod rules {
    use super::GROUND;
    use thrum::prelude::*;

    /// The valley of the outdoors chapter: a hollow near its south end, and a slope to run down to it.
    pub(super) fn valley(x: Num, z: Num) -> Num {
        let sides = x * x / 200;
        let fall = (z - 60).abs() / 100;
        let hollow = (Num::ONE - (x * x + (z - 60) * (z - 60)) / 2000).max(Num::ZERO) * 4;
        sides + fall - hollow
    }

    pub(super) const COURSE: [(i32, i32); 4] = [(6, -120), (-8, -70), (8, -20), (0, 20)];

    pub(super) fn open(mut level: LevelMut3d<'_>) {
        flood(&mut level);
    }

    /// Pour a pond half a second in.
    pub(super) fn another(mut level: LevelMut3d<'_>, tick: Tick) {
        if tick.number() == Tick::test(30).number() {
            level.pour(Water::lake((60, -60)).dug(20, 3));
        }
    }

    pub(super) fn flood(level: &mut LevelMut3d<'_>) {
        level.load(&Terrain::shaped(256, 1, valley), GROUND);
        level.pour(Water::lake((0, 60)));
        level.pour(Water::river(COURSE).width(6).depth(0.6));
    }

    #[derive(Resource, Default)]
    pub(super) struct Waded {
        pub(super) at: Vec3,
        pub(super) line: Option<Num>,
        pub(super) chest: Num,
    }

    /// Walk east from the middle of the shore's bank into the lake, and note where the feet get wet.
    pub(super) fn wade(mut waded: ResMut<'_, Waded>, level: Level3d<'_>, tick: Tick) {
        let shape = Collider3d::capsule(0.4, 1.8).standing();
        if waded.chest >= 1.5 {
            return;
        }
        let step = vec3(2, -3, 0) * tick.dt();
        waded.at = level.move_shape(waded.at, &shape, step).on(GROUND).position;
        if let Some(water) = level.water(waded.at) {
            let x = waded.at.x;
            waded.line.get_or_insert(x);
            waded.chest = water.height - waded.at.y;
        }
    }

    #[derive(Component, Default)]
    pub(super) struct Leaf {
        pub(super) still: u32,
    }

    #[cfg(feature = "multiplayer")]
    pub(super) fn guest(_: Joined) -> impl Spawn {
        (Transform3d::ORIGIN,)
    }

    pub(super) fn cast(mut entities: Entities<'_>) {
        // Fifty leaves over the width of the river's first reach.
        for index in 0..50 {
            let (across, along) = (index % 10, index / 10);
            let at = vec3(num(3.4) + num(0.45) * across, 0, num(0.5) * along - 119);
            entities.spawn((Transform3d::from(at), Leaf::default()));
        }
    }

    pub(super) fn drift(
        level: Level3d<'_>,
        mut leaves: Query<'_, (&mut Transform3d, &mut Leaf)>,
        tick: Tick,
    ) {
        for (at, leaf) in &mut leaves {
            let Some(water) = level.water(at.position) else {
                leaf.still += 1;
                continue;
            };
            at.position += water.flow * tick.dt();
            at.position.y = water.height;
        }
    }
}
use rules::{COURSE, Leaf, Waded, flood, valley};

type Build = fn(&mut LevelMut3d<'_>);

fn opened(build: Build) -> Result<TestGame> {
    Game::new("Water")
        .scene(move |scene: &mut Scene| {
            scene.on_enter(move |mut level: LevelMut3d<'_>| build(&mut level));
        })
        .test()
}

/// Every half metre of a square about the origin.
fn places(half: i32) -> impl Iterator<Item = (Num, Num)> {
    (-half..=half)
        .flat_map(move |z| (-half..=half).map(move |x| (Num::from(x) / 2, Num::from(z) / 2)))
}

fn long(flow: Vec3) -> Num {
    (flow.x * flow.x + flow.z * flow.z).sqrt()
}

fn bowl(level: &mut LevelMut3d<'_>) {
    level.load(
        &Terrain::shaped(40, num(0.625), |x, z| (x * x + z * z) / 100),
        GROUND,
    );
    level.pour(Water::lake((3, 2)).height(2));
}

#[test]
fn a_lake_fills_its_hollow_to_the_height_a_rule_gives() -> Result {
    let game = opened(bowl)?;
    let level = game.level3d();
    let middle = level.water((0, 0)).expect("the middle is wet");
    assert_eq!((middle.height, middle.depth), (num(2.0), num(2.0)));
    assert_eq!(middle.flow, Vec3::ZERO);
    // A place is any vector too, whatever its height. The shore is where the ground is as high.
    assert!(level.water(vec3(14, -9, 0)).is_some());
    assert_eq!(level.water((14.5, 0)), None);
    assert_eq!(level.water((400, 0)), None);
    for (x, z) in places(40) {
        let ground = level.ground_height(x, z).expect("ground");
        let depth = level.water((x, z)).map_or(Num::ZERO, |water| water.depth);
        assert!(
            (depth - (num(2.0) - ground).max(Num::ZERO)).abs() < 0.002,
            "{x:?} {z:?}: {depth:?} over {ground:?}"
        );
    }
    Ok(())
}

#[test]
fn water_cuts_the_hills_a_scene_stands_on_and_gives_them_back() -> Result {
    let sand = SoilAsset::SAND;
    let mut game = Game::new("Hills")
        .scene(move |scene: &mut Scene| {
            let land = Terrain::shaped(256, 1, valley).material(SoilAsset::GRASS);
            scene.ground(land.shore(sand).on(GROUND));
        })
        .test()?;
    let bed = |game: &TestGame| game.level3d().ground_height(8, -20).expect("ground");
    let (before, digest) = (bed(&game), game.digest());
    assert_eq!(
        game.level3d().soil_at(vec3(8, 0, -20)),
        Some(SoilAsset::GRASS)
    );
    let river = game.run(|mut level: LevelMut3d<'_>| {
        level.pour(Water::lake((0, 60)));
        level.pour(Water::river(COURSE))
    })?;
    assert!(
        bed(&game) < before - 0.4,
        "the bed is cut: {:?}",
        bed(&game)
    );
    assert!(game.level3d().water((8, -20)).is_some());
    // The shore's soil lies under the water and beside it, and nowhere else.
    assert_eq!(game.level3d().soil_at(vec3(8, 0, -20)), Some(sand));
    assert_eq!(
        game.level3d().soil_at(vec3(40, 0, -20)),
        Some(SoilAsset::GRASS)
    );
    game.run(move |mut level: LevelMut3d<'_>| assert!(level.remove(river)))?;
    assert_eq!(bed(&game), before);
    assert_eq!(
        game.level3d().soil_at(vec3(8, 0, -20)),
        Some(SoilAsset::GRASS)
    );
    assert_ne!(game.digest(), digest, "the lake is left");
    Ok(())
}

#[test]
fn a_dug_lake_stands_below_the_ground_around_it_and_inside_its_radius() -> Result {
    let game = opened(|level| {
        level.load(&Terrain::flat(128), GROUND);
        level.pour(Water::lake((4, -6)).dug(20, 3));
    })?;
    let level = game.level3d();
    let middle = level.water((4, -6)).expect("water");
    assert_eq!(middle.height, num(-0.3));
    assert!((middle.depth - 2.7).abs() < 0.001, "{middle:?}");
    let far = |(x, z): (Num, Num)| ((x - 4) * (x - 4) + (z + 6) * (z + 6)).sqrt();
    let wet: Vec<_> = places(120)
        .filter(|at| level.water(*at).is_some())
        .collect();
    let shores = [16, 20].map(|radius| wet.iter().filter(|at| far(**at) > radius).count());
    assert!(shores[0] > 40 && shores[1] == 0, "{shores:?}");
    assert_eq!(level.ground_height(40, 40), Some(Num::ZERO));
    Ok(())
}

#[test]
fn a_walker_wades_in_to_the_neck_where_the_shore_is_drawn() -> Result {
    let mut game = Game::new("Wade")
        .resource(Waded {
            at: vec3(-18, 6, 0),
            ..Waded::default()
        })
        .scene(|scene: &mut Scene| {
            scene.on_enter(|mut level: LevelMut3d<'_>| {
                level.load(
                    &Terrain::shaped(48, num(0.75), |x, z| (x * x + z * z) / 60),
                    GROUND,
                );
                level.pour(Water::lake((0, 0)).height(2.4));
            });
            scene.rules(rules::wade);
        })
        .test()?;
    game.step_for(seconds(9))?;
    let waded = game.resource::<Waded>()?;
    // The ground is 2.4 m high 12 m out, and 0.9 m high 7.35 m out.
    let line = waded.line.expect("the walker reached the water");
    assert!((line + 12).abs() < 0.1, "{line:?}");
    assert!(
        waded.chest >= 1.5 && (waded.at.x + 7.3).abs() < 0.2,
        "{:?}",
        waded.at
    );
    Ok(())
}

#[test]
fn the_ground_closes_when_its_water_is_taken_out() -> Result {
    let mut game = opened(|level| {
        level.load(&Terrain::shaped(256, 1, valley), GROUND);
    })?;
    let heights = |game: &TestGame| -> Vec<_> {
        let level = game.level3d();
        places(250)
            .step_by(23)
            .map(|(x, z)| level.ground_height(x, z))
            .collect()
    };
    let before = heights(&game);
    let digest = game.digest();
    let [pond, river] = game.run(|mut level: LevelMut3d<'_>| {
        level.pour(Water::lake((0, 60)));
        [
            level.pour(Water::lake((60, -60)).dug(20, 3)),
            level.pour(Water::river(COURSE)),
        ]
    })?;
    assert_ne!(heights(&game), before);
    let bed = game.level3d().ground_height(8, -20).expect("ground");
    assert!(bed < 0.4, "the bed is cut: {bed:?}");
    game.run(move |mut level: LevelMut3d<'_>| {
        assert!(level.remove(pond) && level.remove(river));
    })?;
    // The lake that is left was a hollow already.
    assert_eq!(heights(&game), before);
    assert!(game.level3d().water((0, 60)).is_some());
    assert_eq!(game.level3d().water((60, -60)), None);
    assert_ne!(game.digest(), digest);
    Ok(())
}

fn checked(name: &'static str) -> thrum::NewGame {
    Game::new(name).add(thrum::RulesModule::declared(
        module_path!(),
        "crate::water3d::rules",
        Some("water rules"),
        None,
        (None, None, "it", None),
    ))
}

fn autumn_of(players: impl Fn(&mut Scene) + Send + Sync + 'static) -> Game {
    checked("Autumn").scene(move |scene: &mut Scene| {
        scene.on_enter((rules::open, rules::cast));
        scene.rules(rules::drift);
        players(scene);
    })
}

fn autumn() -> Game {
    autumn_of(|_| ())
}

#[test]
fn fifty_leaves_ride_from_the_source_to_the_lake() -> Result {
    let mut game = autumn().test()?;
    let mut last = 0;
    let leaves = |game: &mut TestGame| -> Result<Vec<(Vec3, u32)>> {
        game.run(|leaves: Query<'_, (&Transform3d, &Leaf)>| {
            leaves
                .iter()
                .map(|(at, leaf)| (at.position, leaf.still))
                .collect()
        })
    };
    game.step()?;
    let mut before = leaves(&mut game)?;
    for second in 1..400 {
        game.step_for(seconds(1))?;
        let now = leaves(&mut game)?;
        for ((from, _), (to, still)) in before.iter().zip(&now) {
            assert_eq!(*still, 0, "a leaf is on dry land at {to:?}");
            assert!(to.y <= from.y + 0.001, "water runs down: {from:?} {to:?}");
            // Nothing stops until it is in the lake.
            assert!(
                to.z > 18 || to.z > from.z + 0.02,
                "{second}: {from:?} {to:?}"
            );
        }
        before = now;
        if before.iter().all(|(at, _)| at.z > 21) {
            last = second;
            break;
        }
    }
    assert!((60..300).contains(&last), "all arrived after {last} s");
    // The world is the same on every machine, and this is the number a page and a phone give too.
    assert_eq!(game.digest(), 8_576_032_583_808_635_239);
    Ok(())
}

#[test]
fn a_river_falls_all_the_way_and_runs_flush_into_its_lake() -> Result {
    let game = opened(flood)?;
    let level = game.level3d();
    let lake = level.water((0, 60)).expect("lake");
    assert!((lake.height - 0.38).abs() < 0.001, "{lake:?}");
    assert_eq!(lake.flow, Vec3::ZERO);
    let mut last = Num::from(100);
    for z in -127..24 {
        // The river is a few metres wide at each z, and slopes along it only.
        let across = (-24..=24).filter_map(|x| level.water((Num::from(x) / 2, z)));
        let deepest = across.reduce(|a, b| if b.depth > a.depth { b } else { a });
        let water = deepest.unwrap_or_else(|| panic!("the river is dry at {z}"));
        assert!(water.height < last + 0.01, "{z}: {water:?} after {last:?}");
        if z < 14 {
            assert!((0.45..0.65).contains(&water.depth.f32()), "{z}: {water:?}");
            assert!(
                (0.5..4.0).contains(&long(water.flow).f32()),
                "{z}: {water:?}"
            );
            assert!(water.flow.z > 0);
        }
        last = water.height;
    }
    assert_eq!(last, lake.height);
    // The outside of a bend is the deeper side. This one turns east, round its west bank.
    let depths = [-9.0, -6.5].map(|x| level.water((x, -70)).map_or(Num::ZERO, |at| at.depth));
    assert!(depths[0] > depths[1], "{depths:?}");
    Ok(())
}

#[test]
fn rivers_meet_leave_lakes_and_run_off_the_edge() -> Result {
    let game = opened(|level| {
        level.load(
            &Terrain::shaped(192, 1, |_, z| (num(96.0) - z) / 40),
            GROUND,
        );
        level.pour(Water::lake((0, -30)).dug(16, 3));
        // Out of the lake and off the south edge, with a brook into it from the east.
        level.pour(Water::river([(0, -30), (4, 10), (-4, 40), (0, 94)]).width(8));
        level.pour(
            Water::river([(50, -10), (25, 0), (3, 12)])
                .width(4)
                .depth(0.4),
        );
    })?;
    let level = game.level3d();
    let lake = level.water((0, -30)).expect("lake").height;
    let heights = [(0, -10), (4, 10), (-4, 40), (0, 95)].map(|at| {
        let water = level.water(at).unwrap_or_else(|| panic!("dry at {at:?}"));
        assert!(water.flow.z > 0.3, "{at:?} {water:?}");
        water.height
    });
    assert!(
        heights[0] <= lake && lake - heights[0] < 0.3,
        "{lake:?} {heights:?}"
    );
    assert!(heights.is_sorted_by(|a, b| a > b), "{heights:?}");
    let brook = level.water((25, 0)).expect("the brook");
    assert!(brook.flow.x < -0.3, "{brook:?}");
    assert!(
        (level.water((9, 9)).expect("join").height - level.water((4, 12)).expect("river").height)
            < 0.3
    );
    Ok(())
}

#[test]
fn water_that_cannot_stand_is_refused_with_what_would() -> Result {
    let flat = || Terrain::flat(64);
    let cases: [(&str, &str, Build); 23] = [
        ("T0620", "no hollow to fill", |level| {
            level.load(&Terrain::flat(64), GROUND);
            level.pour(Water::lake((0, 0)));
        }),
        ("T0620", "the most .height that holds is 3.99", |level| {
            level.load(
                &Terrain::shaped(40, num(0.625), |x, z| (x * x + z * z) / 100),
                GROUND,
            );
            level.pour(Water::lake((0, 0)).height(4));
        }),
        ("T0620", "no lower than 0.00 m", |level| {
            level.load(
                &Terrain::shaped(40, num(0.625), |x, z| (x * x + z * z) / 100),
                GROUND,
            );
            level.pour(Water::lake((0, 0)).height(-1));
        }),
        ("T0620", "another lake near", |level| {
            level.load(&Terrain::flat(64), GROUND);
            level.pour(Water::lake((0, 0)).dug(12, 2));
            level.pour(Water::lake((6, 0)).dug(12, 2));
        }),
        ("T0620", "outside the level's terrain", |level| {
            level.load(&Terrain::flat(64), GROUND);
            level.pour(Water::lake((90, 0)));
        }),
        ("T0620", "dug, radius", |level| {
            level.load(&Terrain::flat(64), GROUND);
            level.pour(Water::lake((0, 0)).dug(0, 2));
        }),
        (
            "T0620",
            "its hollow is 0.20 m deep, and the water stands 0.3 m under",
            |level| {
                level.load(&Terrain::flat(64), GROUND);
                level.pour(Water::lake((0, 0)).dug(20, 0.2));
            },
        ),
        ("T0620", "Dig it deeper or wider", |level| {
            level.load(&Terrain::flat(64), GROUND);
            level.pour(Water::lake((0.5, 0.5)).dug(0.5, 3));
        }),
        ("T0621", "a river takes 4.0", |level| {
            level.load(&Terrain::flat(64), GROUND);
            level.pour(Water::river([(0, -30), (0, 30)]).width(3));
        }),
        ("T0621", "1 in 8 is the most", |level| {
            level.load(&Terrain::shaped(64, 1, |_, z| z / -5), GROUND);
            level.pour(Water::river([(0, -30), (0, 30)]));
        }),
        ("T0621", "through a hill", |level| {
            level.load(
                &Terrain::shaped(128, 1, |_, z| (num(20.0) - z.abs()).max(Num::ZERO)),
                GROUND,
            );
            level.pour(Water::river([(0, -60), (0, 60)]));
        }),
        ("T0621", "ends on dry land at (0, 5)", |level| {
            level.load(&Terrain::flat(64), GROUND);
            level.pour(Water::river([(0, -30), (0, 5)]));
        }),
        ("T0621", "uphill", |level| {
            level.load(&Terrain::shaped(128, 1, |_, z| z / 20), GROUND);
            level.pour(Water::lake((0, 40)).dug(12, 2));
            level.pour(Water::river([(0, -40), (0, 40)]));
        }),
        ("T0621", "runs into itself", |level| {
            level.load(&Terrain::flat(128), GROUND);
            level.pour(Water::river([
                (-60, 0),
                (20, 0),
                (20, 30),
                (0, 30),
                (0, -60),
            ]));
        }),
        ("T0621", "point 1 is over 32,768 m", |level| {
            level.load(&Terrain::flat(64), GROUND);
            level.pour(Water::river([(0, -30.0), (0, 1e30)]));
        }),
        ("T0621", "is the most", |level| {
            level.load(&Terrain::flat(64), GROUND);
            let to_and_fro = (0..256).map(|index| (index, index % 2 * 60_000 - 30_000));
            level.pour(Water::river(to_and_fro));
        }),
        ("T0621", "the terrain is 64 across", |level| {
            level.load(&Terrain::flat(64), GROUND);
            level.pour(Water::river([(0, -30), (0, 30)]).width(30_000));
        }),
        ("T0621", "into other water near (0, -1", |level| {
            level.load(
                &Terrain::shaped(256, 1, |_, z| (num(128.0) - z) / 50),
                GROUND,
            );
            level.pour(Water::lake((0, 0)).dug(16, 3));
            level.pour(Water::river([(0, -110), (0, 0), (0, 120)]));
        }),
        ("T0621", "pour a second river on from there", |level| {
            level.load(
                &Terrain::shaped(128, 1, |_, z| (num(64.0) - z) / 50),
                GROUND,
            );
            level.pour(Water::river([(0, -60), (0, 60)]));
            level.pour(Water::river([(-50, 0), (50, 20)]));
        }),
        ("T0621", "back onto it near", |level| {
            level.load(&Terrain::flat(128), GROUND);
            level.pour(Water::river([(-30, -40), (-30, 100), (30, 100), (30, 0)]));
        }),
        ("T0621", "already", |level| {
            level.load(&Terrain::flat(64), GROUND);
            level.pour(Water::lake((0, 0)).dug(20, 3));
            level.pour(Water::river([(-6, 0), (6, 0)]));
        }),
        ("T0622", "no terrain", |level| {
            level.pour(Water::lake((0, 0)).dug(12, 2));
        }),
        ("T0622", "already poured", |level| {
            level.load(&Terrain::flat(64), GROUND);
            level.pour(Water::lake((0, 0)).dug(12, 2));
            level.load(&Terrain::flat(64), GROUND);
        }),
    ];
    for (code, words, build) in cases {
        let mut game = opened(|_| ())?;
        let before = game.digest();
        let error = game
            .run(move |mut level: LevelMut3d<'_>| build(&mut level))
            .expect_err(words);
        assert_eq!(error.code(), code, "{words}: {error}");
        assert!(error.to_string().contains(words), "{words}: {error}");
        assert_eq!(game.digest(), before);
    }
    let error = Game::new("Paved")
        .scene(move |scene: &mut Scene| {
            scene.ground(Ground::flat().on(GROUND));
            scene.on_enter(move |mut level: LevelMut3d<'_>| {
                level.load(&flat(), GROUND);
                level.pour(Water::lake((0, 0)).dug(12, 2));
            });
        })
        .test()
        .err()
        .expect("level ground covers the lake");
    assert!(error.to_string().contains("T0622"), "{error}");
    assert!(error.to_string().contains("scene.ground"), "{error}");
    Ok(())
}

#[test]
fn water_rewinds_records_and_replays() -> Result {
    let pond = || {
        autumn_of(|scene| {
            scene.rules(rules::another);
        })
    };
    let mut game = pond().test()?;
    game.start_recording()?;
    game.step_ticks(60)?;
    let digest = game.digest();
    let run = game.finish_recording().expect("recording");
    let place = thrum_test_support::Scratch::new("water3d-recording");
    let path = place.join("autumn.run");
    run.write(&path)?;
    let again = pond().play_recording(&path)?;
    assert_eq!(again.digest(), digest);
    let water = |game: &TestGame| game.level3d().water((60, -60));
    assert!(water(&again).is_some());
    assert_eq!(water(&again), water(&game));
    game.rewind(20)?;
    game.step_ticks(20)?;
    assert_eq!(game.digest(), digest);
    Ok(())
}

#[test]
fn a_record_holds_water_beside_its_terrain() -> Result {
    #[derive(Content)]
    struct Place {
        ground: Terrain,
        water: Vec<Water>,
    }
    let place = Place {
        ground: Terrain::flat(64),
        water: Vec::new(),
    };
    let folder = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/water");
    let mut game = Game::new("Record")
        .content::<Place>(folder)
        .scene(|scene: &mut Scene| {
            scene.on_enter(|places: Content<'_, Place>, mut level: LevelMut3d<'_>| {
                level.load(&Terrain::shaped(256, 1, valley), GROUND);
                let place = places.get(test_id("valley"));
                assert_eq!(place.ground, Terrain::from_heights([[0, 0], [0, 0]], 1));
                for water in &place.water {
                    level.pour(water.clone());
                }
            });
        })
        .test_setup()
        .with_content("empty", place)
        .start()?;
    game.step()?;
    let level = game.level3d();
    assert_eq!(level.water((0, 60)).map(|at| at.height), Some(num(0.25)));
    assert!(level.water((60, -60)).is_some_and(|at| at.depth > 2));
    assert!(level.water((8, -20)).is_some_and(|at| at.flow.z > 0));
    Ok(())
}

#[cfg(feature = "multiplayer")]
#[test]
fn a_late_joiner_sees_the_same_water() -> Result {
    let mut table = TestMatch::new(|| {
        autumn_of(|scene| {
            scene.players().spawn(rules::guest);
        })
        .multiplayer(Multiplayer::players(1..=4))
    })?;
    table.step_for(seconds(2))?;
    let late = table.join(Link::delayed(seconds(0.06)))?;
    table.step_for(seconds(2))?;
    assert!(table.digests_agree());
    let water = |game: &TestGame| -> Vec<_> {
        let level = game.level3d();
        places(250).map(|at| level.water(at)).collect()
    };
    let host = water(table.host());
    assert!(host.iter().flatten().count() > 5_000);
    assert_eq!(host, water(table.peer(late)));
    Ok(())
}
