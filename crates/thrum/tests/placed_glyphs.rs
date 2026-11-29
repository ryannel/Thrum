#[test]
fn typed_glyph_spawns_keep_placement_order_through_replay_and_check_the_rules_module() {
    let output = crate::prefabs::rustc(include_str!("fixtures/placed_glyphs.rs.in"), true);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
use thrum::prelude::*;

#[derive(Actions)]
struct Buttons {
    #[bind(Key::Space)]
    jump: Button,
}

#[derive(Content)]
struct Room(Tilemap);

#[derive(Component)]
struct Pressed(bool);

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn pickup(_: Placed, inputs: Inputs<'_, Buttons>) -> impl Spawn + use<> {
    (Pressed(inputs.of(Player::FIRST).jump.pressed),)
}

#[test]
fn a_glyph_callback_can_be_the_only_reader_of_an_action_map() -> Result {
    let mut game = Game::new("Glyph input")
        .component::<Pressed>()
        .scene(|scene: &mut Scene| {
            scene.tiles(Tileset::new("kit").spawns('o', pickup));
            scene.rules(|room: Content<'_, Room>, mut level: LevelMut2d<'_>| {
                level.load(&room.get(test_id("room")).0);
            });
        })
        .test_setup()
        .with_content("room", Room(Tilemap::from_rows(["o"])))
        .start()?;
    game.press(Buttons::JUMP);
    game.step()?;
    assert!(game.get::<Pressed>(game.single::<With<Pressed>>()?)?.0);
    let digest = game.digest();
    game.rewind(1)?;
    assert!(game.replay_next()?);
    assert_eq!(game.digest(), digest);
    assert!(game.get::<Pressed>(game.single::<With<Pressed>>()?)?.0);
    Ok(())
}
