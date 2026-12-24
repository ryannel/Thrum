//! Checks typed glyph placement, rules-module identity, and replay.

extern crate thrum_engine as thrum;

use thrum::prelude::*;

mod save_level;

mod rules {
    use super::outside;
    use thrum::prelude::*;
    #[derive(Component)]
    pub(super) struct Supply(pub(super) i32);

    #[derive(Content)]
    pub(super) struct LevelRecord {
        pub(super) tiles: Tilemap,
        pub(super) amount: i32,
    }

    #[derive(Scene)]
    pub(super) struct Room(pub(super) Id<LevelRecord>);

    ids! { const ROOFTOPS: Id<LevelRecord> = "rooftops"; }
    prefabs! { pub(super) const CRATE: Prefab<Supply> = "crate"; }

    #[derive(Resource, Default)]
    pub(super) struct Readback(pub(super) List<(Vec2, Angle, Num, i32), 4>);

    pub(super) fn switch(mut scenes: Scenes<'_>) {
        scenes.go_to(Room(ROOFTOPS));
    }

    pub(super) fn include(scene: &mut Scene<Room>) {
        scene.tiles(
            Tileset::new("stone")
                .spawns('a', supply_first)
                .spawns('b', place_first),
        );
        scene.on_enter((load, read));
    }

    pub(super) fn invalid(scene: &mut Scene<Room>) {
        scene.tiles(
            Tileset::new("stone")
                .spawns('a', outside)
                .spawns('b', place_first),
        );
        scene.on_enter((load, read));
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the SDK lends rule parameters by value"
    )]
    fn load(room: Res<'_, Room>, levels: Content<'_, LevelRecord>, mut level: LevelMut2d<'_>) {
        level.load(&levels.get(room.0).tiles);
    }

    fn supply_first(placed: Placed, levels: Content<'_, LevelRecord>) -> impl Spawn + use<> {
        assert_eq!(placed.glyph, 'a');
        CRATE
            .with(Supply(
                levels.get(ROOFTOPS).amount
                    + i32::try_from(placed.cell.1).expect("fixture row fits in i32"),
            ))
            .at_point(placed.at)
    }

    fn place_first(placed: Placed, levels: Content<'_, LevelRecord>) -> impl Spawn + use<> {
        assert_eq!(placed.glyph, 'b');
        CRATE.at_point(placed.at).with(Supply(
            levels.get(ROOFTOPS).amount
                + i32::try_from(placed.cell.1).expect("fixture row fits in i32"),
        ))
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the SDK lends rule parameters by value"
    )]
    fn read(query: Query<'_, (&Transform2d, &Supply)>, mut observed: ResMut<'_, Readback>) {
        for (at, supply) in &query {
            assert!(observed.0.push((at.position, at.turn, at.scale, supply.0)));
        }
    }
}

fn outside(placed: Placed) -> impl Spawn {
    rules::CRATE.at_point(placed.at).with(rules::Supply(0))
}

fn description() -> Game {
    save_level::register(
        Game::new("Glyph placement")
            .add(rules_module!(crate::rules))
            .prefab(
                rules::CRATE,
                (Transform2d::ORIGIN.turned(Angle::degrees(90)).scaled(2),),
            )
            .resource(rules::Readback::default())
            .content::<rules::LevelRecord>(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/levels/placed"),
            )
            .scene(|scene: &mut Scene| scene.rules(rules::switch)),
    )
}

fn main() -> Result {
    if std::env::args().nth(1).as_deref() == Some("save-level") {
        return save_level::prove();
    }
    let error = description()
        .scene(rules::invalid)
        .test()
        .err()
        .expect("refuse callback outside rules");
    assert_eq!(error.code(), "T0208");
    let message = error.to_string();
    for word in [
        "Tileset::spawns",
        concat!(env!("CARGO_CRATE_NAME"), "::outside"),
        "crate::rules",
        "Define the function",
    ] {
        assert!(message.contains(word), "{message}");
    }

    let mut game = description().scene(rules::include).test()?;
    game.step()?;
    let endpoint = game.digest();
    let readback = game.resource::<rules::Readback>()?;
    let turn = Angle::degrees(90);
    assert_eq!(
        readback.0,
        List::from([
            (vec2(0.5, 1.5), turn, num(2.0), 7),
            (vec2(1.5, 1.5), turn, num(2.0), 7),
            (vec2(0.5, 0.5), turn, num(2.0), 8),
            (vec2(1.5, 0.5), turn, num(2.0), 8),
        ])
    );
    game.rewind(1)?;
    assert!(game.resource::<rules::Readback>()?.0.is_empty());
    assert!(game.replay_next()?);
    assert_eq!(game.digest(), endpoint);
    assert_eq!(game.resource::<rules::Readback>()?, readback);
    Ok(())
}
