//! A wood on a level's ground: where its plants stand, what stops them and what never moves them.

use thrum::{TestGame, prelude::*};

const GROUND: Layer = Layer::new("ground");
const TREES: Layer = Layer::new("trees");

type Build = fn(&mut LevelMut3d<'_>);

fn opened(build: Build) -> Result<TestGame> {
    Game::new("Woods")
        .scene(move |scene: &mut Scene| {
            scene.on_enter(move |mut level: LevelMut3d<'_>| build(&mut level));
        })
        .test()
}

fn pines() -> Plants {
    let pine = Model::cone(1.6, 7).standing();
    Plants::of(pine).apart(5).solid(0.3, TREES)
}

/// Two hillsides that are too steep near their tops and level above, with a lake and a river between them, a cabin
/// that is turned a little and a crate.
fn valley(level: &mut LevelMut3d<'_>) {
    let sides = |x: Num, z: Num| {
        let across = x.abs().min(46);
        across * across / 120 + (num(128.0) - z) / 200
    };
    level.load(&Terrain::shaped(256, 1, sides), GROUND);
    level.pour(Water::lake((0, 60)).dug(24, 3));
    level.pour(Water::river([(4, -120), (-6, -40), (0, 60)]).width(6));
    let cabin = Transform3d::at(24, 7, 0).turned_y(Angle::degrees(30));
    level.add(Model::cuboid(12, 6, 8), cabin, GROUND);
}

const CRATE: (i32, i32) = (-20, 20);

fn crate_stands(level: &mut LevelMut3d<'_>) -> LevelPiece {
    level.add_box(vec3(CRATE.0, 5, CRATE.1), vec3(14, 8, 14), GROUND)
}

fn apart(a: Vec3, b: Vec3) -> Num {
    ((a.x - b.x) * (a.x - b.x) + (a.z - b.z) * (a.z - b.z)).sqrt()
}

/// The trunk at each of these places, at the height of a chest.
fn trunks(game: &TestGame, places: &[Transform3d]) -> Vec<bool> {
    let level = game.level3d();
    let chest = |at: &Transform3d| at.position + Vec3::UP;
    places
        .iter()
        .map(|at| level.solid_at(chest(at)) == Some(TREES))
        .collect()
}

#[test]
fn a_wood_keeps_off_water_cliffs_clearings_and_what_stands() -> Result {
    let mut game = opened(valley)?;
    game.run(|mut level: LevelMut3d<'_>| {
        crate_stands(&mut level);
    })?;
    let all: Vec<_> = game
        .level3d()
        .scatter(pines().keep_clear((40, 40), 15))
        .collect();
    let level = game.level3d();
    // Half of the squares hold one where nothing keeps it out.
    assert!((600..1_100).contains(&all.len()), "{}", all.len());
    for (index, tree) in all.iter().enumerate() {
        let at = tree.position;
        for other in &all[..index] {
            assert!(apart(at, other.position) >= num(4.999));
        }
        let ground = level.ground_height(at.x, at.z).expect("ground");
        assert!(
            at.y < ground + 0.001 && at.y > ground - 0.4,
            "{at:?} on {ground:?}"
        );
        for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
            assert_eq!(level.water((at.x + dx, at.z + dz)), None, "{at:?}");
        }
        let height = |x: i32, z: i32| level.ground_height(at.x + x, at.z + z).unwrap_or(ground);
        let [across, along] = [height(1, 0) - height(-1, 0), height(0, 1) - height(0, -1)];
        assert!(
            (across * across + along * along).sqrt() / 2 < num(0.7),
            "too steep: {at:?}"
        );
        assert!(apart(at, vec3(40, 0, 40)) > 15);
        let near = level.sweep_sphere(at + Vec3::UP * 30, at + Vec3::UP * num(1.0), 0.5);
        assert!(near.first_hit().is_none(), "{at:?} is under something");
        assert!((0.7..1.3).contains(&tree.scale.f32()));
    }
    // They fill the ground between.
    let near = |x: i32, z: i32| all.iter().any(|at| apart(at.position, vec3(x, 0, z)) < 9);
    assert!((-10..10).all(|step| near(-28, step * 12) || (step - 1).abs() < 2));
    Ok(())
}

#[test]
fn a_second_planting_stands_in_the_gaps_of_the_first() -> Result {
    let mut game = opened(valley)?;
    let oaks = || pines().apart(9).seed(5);
    let alone: Vec<_> = game.level3d().scatter(oaks()).collect();
    let pines: Vec<_> = game.level3d().scatter(pines()).collect();
    let [first, _] = game.run(move |mut level: LevelMut3d<'_>| {
        // Without trunks, so that what is found below is an oak.
        let pines = Plants::of(Model::cone(1.6, 7)).apart(5);
        [level.plant(pines), level.plant(oaks())]
    })?;
    let stand = trunks(&game, &alone);
    let left = stand.iter().filter(|stands| **stands).count();
    assert!(left > 60 && left < alone.len(), "{left} of {}", alone.len());
    for (oak, stands) in alone.iter().zip(stand) {
        let near = |pine: &Transform3d| apart(oak.position, pine.position) < num(3.5);
        assert_eq!(!stands, pines.iter().any(near), "{oak:?}");
    }
    // They have the ground to themselves when the first are gone.
    game.run(move |mut level: LevelMut3d<'_>| assert!(level.remove(first)))?;
    assert!(trunks(&game, &alone).iter().all(|stands| *stands));
    Ok(())
}

#[test]
fn nothing_moves_a_planted_tree_and_water_takes_it_away() -> Result {
    let mut game = opened(valley)?;
    let bare: Vec<_> = game.level3d().scatter(pines()).collect();
    let box_piece = game.run(|mut level: LevelMut3d<'_>| crate_stands(&mut level))?;
    let places: Vec<_> = game.level3d().scatter(pines()).collect();
    let wood = game.run(|mut level: LevelMut3d<'_>| level.plant(pines()))?;
    assert!(places.len() < bare.len() && places.iter().all(|at| bare.contains(at)));
    assert!(trunks(&game, &places).iter().all(|stands| *stands));
    // A crate that goes leaves its ground bare, and the rest of the wood stands where it stood.
    game.run(move |mut level: LevelMut3d<'_>| assert!(level.remove(box_piece)))?;
    let stand = trunks(&game, &bare);
    for (at, stands) in bare.iter().zip(&stand) {
        assert_eq!(*stands, places.contains(at), "{at:?}");
    }
    // A pond takes the trees that it covers, and those on the banks that are cut for it.
    let digest = game.digest();
    game.run(|mut level: LevelMut3d<'_>| {
        level.pour(Water::lake((-20, -60)).dug(12, 2));
    })?;
    let left = trunks(&game, &places);
    let gone = places.iter().zip(&left).filter(|(_, stands)| !**stands);
    let gone: Vec<_> = gone.map(|(at, _)| at.position).collect();
    assert!((3..20).contains(&gone.len()), "{gone:?}");
    let pond = vec3(-20, 0, -60);
    assert!(gone.iter().all(|at| apart(*at, pond) < 36), "{gone:?}");
    assert_ne!(game.digest(), digest);
    game.run(move |mut level: LevelMut3d<'_>| assert!(level.remove(wood)))?;
    assert!(trunks(&game, &places).iter().all(|stands| !stands));
    Ok(())
}

#[test]
fn a_seed_scatters_another_wood_and_a_colour_the_same() -> Result {
    let game = opened(|level| {
        level.load(&Terrain::flat(128), GROUND);
    })?;
    let places = |plants: Plants| -> Vec<_> { game.level3d().scatter(plants).collect() };
    let wood = places(pines());
    let green = Model::cone(1.6, 7).material(Color::GREEN);
    // A shape stands on its foot, said or not.
    assert_eq!(wood, places(Plants::of(green).apart(5)));
    let other = places(pines().seed(1));
    assert!(wood.iter().filter(|at| other.contains(at)).count() < 3);
    let first = wood[0].position;
    assert_eq!(
        game.level3d().ground_height(first.x, first.z),
        Some(Num::ZERO)
    );
    // The world is the same on every machine, and this is the tree a page and a phone give too.
    let sum = wood
        .iter()
        .fold(Vec3::ZERO, |sum, at| sum + at.position * at.scale);
    assert_eq!((wood.len(), sum), (287, vec3(-269.70377, 0, -71.98815)));
    Ok(())
}

#[test]
fn a_walker_goes_round_a_trunk_and_a_ray_stops_at_it() -> Result {
    let mut game = opened(|level| {
        level.load(&Terrain::flat(64), GROUND);
    })?;
    let trees = game.level3d().scatter(pines().apart(9));
    let tree = { trees }.next().expect("a tree");
    game.run(|mut level: LevelMut3d<'_>| level.plant(pines().apart(9)))?;
    game.step()?;
    let level = game.level3d();
    let (foot, radius) = (tree.position, tree.scale * num(0.3));
    let chest = foot + Vec3::UP;
    let hit = level
        .ray(chest + Vec3::X * 3, chest - Vec3::X * 3)
        .on(TREES);
    let hit = hit.first_hit().expect("the trunk");
    assert!((hit.point.x - foot.x - radius).abs() < num(0.03), "{hit:?}");
    // Straight at it, a little off its middle.
    let shape = Collider3d::capsule(0.4, 1.8).standing();
    let mut at = foot + vec3(3, 0.1, 0.1);
    for _ in 0..180 {
        let step = level.move_shape(at, &shape, vec3(num(-0.05), 0, 0));
        at = step.on((GROUND, TREES)).position;
        assert!(apart(at, foot) > radius + num(0.37), "{at:?} in {foot:?}");
    }
    assert!(at.x < foot.x - 1, "{at:?} is still behind {foot:?}");
    Ok(())
}

#[test]
fn a_low_plant_holds_what_lands_on_it_and_stops_a_ray_from_above() -> Result {
    fn stones() -> Plants {
        let stone = Model::cylinder(1.3, 1.2);
        Plants::of(stone).apart(9).solid(1.3, TREES)
    }
    let mut game = opened(|level| {
        level.load(&Terrain::flat(64), GROUND);
    })?;
    let stone = game.level3d().scatter(stones()).next().expect("a stone");
    game.run(|mut level: LevelMut3d<'_>| level.plant(stones()))?;
    game.step()?;
    let level = game.level3d();
    let (foot, top) = (stone.position, stone.position.y + stone.scale * num(1.2));
    let shape = Collider3d::capsule(0.4, 1.8).standing();
    // On its middle, and near its edge all round.
    for (x, z) in [
        (0.0, 0.0),
        (0.8, 0.1),
        (-0.7, 0.4),
        (0.2, -0.8),
        (-0.1, 0.8),
    ] {
        let over = foot + vec3(num(x), 3, num(z));
        let hit = level.ray(over, over - Vec3::UP * 4).first_hit();
        let hit = hit.expect("the stone");
        assert!(
            hit.layer == TREES && (hit.point.y - top).abs() < num(0.01),
            "{hit:?}"
        );
        let mut at = over;
        for _ in 0..90 {
            let step = level.move_shape(at, &shape, vec3(0, num(-0.05), 0));
            at = step.on((GROUND, TREES)).position;
        }
        assert!(
            (at.y - top).abs() < num(0.02),
            "{at:?} on a stone {top:?} high"
        );
        // And walks off it.
        for _ in 0..60 {
            let step = level.move_shape(at, &shape, vec3(num(0.05), 0, 0));
            at = step.on((GROUND, TREES)).position;
        }
        assert!(
            at.x - foot.x > 2,
            "{at:?} is still on the stone at {foot:?}"
        );
    }
    Ok(())
}

#[test]
fn a_file_that_is_drawn_anew_grows_the_same_wood() -> Result {
    let game = opened(|level| {
        level.load(&Terrain::flat(128), GROUND);
    })?;
    let places = |model: Model| -> Vec<Vec3> {
        let plants = Plants::of(model).apart(6);
        let places = game.level3d().scatter(plants);
        places.map(|place| place.position).collect()
    };
    let spruce = |tall: f32| {
        Model::new(ModelAsset::new(
            "spruce",
            [-2.0, 0.0, -2.0],
            [2.0, tall, 2.0],
        ))
    };
    let wood = places(spruce(9.0));
    assert!(wood.len() > 150);
    assert_eq!(wood, places(spruce(9.01)));
    // Made as high by the rule both times. Saplings of the same file stand elsewhere.
    let small = |tall| places(spruce(tall).height(3));
    assert_eq!(small(9.0), small(9.01));
    assert!(small(9.0).iter().filter(|at| wood.contains(at)).count() < 3);
    Ok(())
}

#[test]
fn a_wood_that_cannot_stand_is_refused_with_what_would() -> Result {
    let cases: [(&str, &str, Build); 9] = [
        ("T0622", "no terrain for its plants", |level| {
            level.plant(pines());
        }),
        ("T0622", "already planted", |level| {
            level.load(&Terrain::flat(64), GROUND);
            level.plant(pines());
            level.load(&Terrain::flat(64), GROUND);
        }),
        ("T0622", ".apart(5) fits", |level| {
            level.load(&Terrain::flat(1_024), GROUND);
            level.plant(pines().apart(4));
        }),
        ("T0622", ".apart(5) fits", |level| {
            level.load(&Terrain::flat(1_024), GROUND);
            level.plant(pines().apart(0.25));
        }),
        ("T0609", "apart: 0 m is not a size", |level| {
            level.load(&Terrain::flat(64), GROUND);
            level.plant(pines().apart(0));
        }),
        ("T0609", "solid: -1 m", |level| {
            level.load(&Terrain::flat(64), GROUND);
            level.plant(pines().solid(-1, TREES));
        }),
        ("T0609", "keep_clear", |level| {
            level.load(&Terrain::flat(64), GROUND);
            level.plant(pines().keep_clear((0, 1e30), 4));
        }),
        ("T0609", "as one model in a file", |level| {
            level.load(&Terrain::flat(64), GROUND);
            let shape = || Model::sphere(1);
            level.plant((0..17).fold(pines(), |plant, up| plant.with(shape(), vec3(0, up, 0))));
        }),
        ("T0609", "every part of the plant in its file", |level| {
            level.load(&Terrain::flat(64), GROUND);
            let spruce = ModelAsset::new("spruce", [-2.0, 0.0, -2.0], [2.0, 9.0, 2.0]);
            level.plant(pines().with(Model::new(spruce), vec3(0, 1, 0)));
        }),
    ];
    for (code, says, build) in cases {
        let error = match opened(build) {
            Ok(_) => panic!("{says}: it was planted"),
            Err(error) => error.to_string(),
        };
        assert!(error.contains(code) && error.contains(says), "{error}");
    }
    // What the message gives is a wood that stands.
    let _game = opened(|level| {
        level.load(&Terrain::flat(1_024), GROUND);
        level.plant(pines().apart(5));
    })?;
    Ok(())
}

mod rules {
    use super::{GROUND, pines};
    use thrum::prelude::*;

    /// Plant a wood, and pour a lake into it a little later.
    pub(super) fn grow(tick: Tick, mut level: LevelMut3d<'_>) {
        let now = |at| tick.number() == Tick::test(at).number();
        if now(1) {
            level.load(&Terrain::flat(96), GROUND);
        } else if now(30) {
            level.plant(pines().keep_clear((10, 0), 6));
        } else if now(50) {
            level.pour(Water::lake((-12, 8)).dug(14, 2));
        }
    }
}

#[test]
fn a_wood_rewinds() -> Result {
    let grown = || {
        Game::new("Woods")
            .add(rules_module!(crate::plants3d::rules))
            .scene(|scene: &mut Scene| scene.rules(rules::grow))
    };
    let mut game = grown().test()?;
    let places: Vec<_> = {
        game.step_ticks(20)?;
        let clear = pines().keep_clear((10, 0), 6);
        game.level3d().scatter(clear).collect()
    };
    game.step_ticks(50)?;
    let (digest, stand) = (game.digest(), trunks(&game, &places));
    let count = stand.iter().filter(|stands| **stands).count();
    assert!(count > 80 && count < places.len(), "{count}");
    // Before the lake, and then before the trees.
    game.rewind(25)?;
    assert!(trunks(&game, &places).iter().all(|stands| *stands));
    game.rewind(20)?;
    assert!(trunks(&game, &places).iter().all(|stands| !stands));
    game.step_ticks(45)?;
    assert_eq!(game.digest(), digest);
    Ok(())
}
