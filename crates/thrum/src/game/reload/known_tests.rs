//! What a tool can say of a world, it can say of the same world under other code.

use crate::{TestGame, data::names, level3d::Drawn, prelude::*};

const SOLID: Layer = Layer::new("solid");
const POST: ModelAsset = ModelAsset::new("reload/post", [-0.5, 0.0, -0.5], [0.5, 2.0, 0.5]);
const DOT: SpriteAsset = SpriteAsset::new("reload/dot");

type Lines = Vec<Option<(&'static str, u32)>>;

/// The line of every piece of the levels and then of every entity that a query finds.
fn lines(game: &mut TestGame, entities: &[Entity]) -> Lines {
    let state = &game.authority.state;
    let pieces = state.level.made_by().chain(state.level3d.recipe.made_by());
    let mut lines: Lines = pieces.map(|(_, made)| made.line()).collect();
    let pool = game.candidate.edit_pool.lock().expect("the pool");
    lines.extend(entities.iter().map(|entity| pool.makers.of(*entity).line()));
    lines
}

/// The game that goes on from another as a save has it, through the words a browser is given.
fn goes_on(game: &mut TestGame, next: Game) -> Result<TestGame> {
    let handoff = game.take_code_handoff()?;
    let words = serde_json::to_string(&handoff).expect("words");
    let (next, kept, why, ..) = next.__start_for_reload(&words)?;
    assert!(kept, "{why:?}");
    Ok(next)
}

#[test]
fn a_3d_world_that_goes_on_knows_its_lines_and_its_assets() -> Result {
    fn yard() -> Game {
        Game::new("Yard").scene(|scene: &mut Scene| {
            scene.camera(Camera3d::default());
            scene.on_enter(|mut level: LevelMut3d<'_>, mut entities: Entities<'_>| {
                level.load(
                    &Terrain::flat(32)
                        .material(SoilAsset::GRASS)
                        .soil(Soil::new(SoilAsset::MUD).below(1, 1)),
                    SOLID,
                );
                level.pour(Water::lake((0, 0)).dug(4, 2));
                level.place(Model::new(POST), vec3(9, 0, 0));
                entities.spawn((Transform3d::at(5, 0, 0), Model::new(POST)));
            });
        })
    }
    names::keep(
        ModelAsset::new("reload/post", [0.0; 3], [1.0; 3]).name.id,
        "reload/post",
    );
    let mut game = yard().test()?;
    // A rule's piece is no part of what entering the scene makes.
    game.run(|mut level: LevelMut3d<'_>| {
        level.place(Model::sphere(1), vec3(0, 9, 0));
    })?;
    let find = |models: Query<'_, (Entity, &Model)>| -> Vec<(Entity, String)> {
        let models = models.iter();
        models
            .map(|(entity, model)| (entity, format!("{model:?}")))
            .collect()
    };
    let there = game.run(find)?;
    let entities: Vec<_> = there.iter().map(|(entity, _)| *entity).collect();
    let before = lines(&mut game, &entities);
    assert!(
        before.len() == 5 && before.iter().all(Option::is_some),
        "{before:?}"
    );
    let drawn = |game: &TestGame| {
        let level = &game.authority.state.level3d;
        let looks = level.drawn().map(|(_, drawn)| match drawn {
            Drawn::Terrain(terrain) => format!("{:?}", terrain.soils()),
            Drawn::Model(model, _) => format!("{model:?}"),
        });
        looks.collect::<Vec<_>>()
    };
    let looks = drawn(&game);

    // Twice, since a second save hands on what the first one gave.
    for _ in 0..2 {
        game = goes_on(&mut game, yard())?;
        assert_eq!(lines(&mut game, &entities), before);
        assert_eq!(game.run(find)?, there);
        assert_eq!(drawn(&game), looks);
        let looks = looks.concat();
        assert!(
            looks.contains("reload/post") && looks.contains("thrum/mud"),
            "{looks}"
        );
    }
    Ok(())
}

#[test]
fn a_2d_world_that_goes_on_knows_its_lines_and_its_assets() -> Result {
    fn board() -> Game {
        Game::new("Board").scene(|scene: &mut Scene| {
            scene.camera(Camera2d::default());
            scene.on_enter(|mut level: LevelMut2d<'_>, mut entities: Entities<'_>| {
                level.add_rect(Rect::new(vec2(0, 0), vec2(4, 1)), SOLID);
                entities.spawn((Transform2d::at(1, 1), Sprite::new(DOT)));
            });
        })
    }
    names::keep(DOT.id, "reload/dot");
    let mut game = board().test()?;
    let find = |sprites: Query<'_, (Entity, &Sprite)>| {
        let (entity, sprite) = sprites.iter().next().expect("a sprite");
        (entity, format!("{:?}", sprite.asset))
    };
    let there = game.run(find)?;
    let before = lines(&mut game, &[there.0]);
    assert!(
        before.len() == 2 && before.iter().all(Option::is_some),
        "{before:?}"
    );
    let mut game = goes_on(&mut game, board())?;
    assert_eq!(lines(&mut game, &[there.0]), before);
    assert_eq!(game.run(find)?, (there.0, "reload/dot".to_owned()));

    // Data alone was edited after that: the code is the same, and so are the lines it has made.
    let told =
        |handoff: super::ReloadHandoff| serde_json::to_string(&handoff.image.made).expect("words");
    game.run(|mut level: LevelMut2d<'_>| {
        level.add_rect(Rect::new(vec2(8, 0), vec2(9, 1)), SOLID);
    })?;
    let content = told(game.take_content_handoff()?);
    assert_eq!(content.matches("before_reload").count(), 2, "{content}");
    let code = told(game.take_code_handoff()?);
    assert_eq!(code.matches("before_reload").count(), 3, "{code}");
    Ok(())
}

/// Ask the game what the tools ask of it.
#[cfg(feature = "dev")]
fn ask(game: &mut TestGame, request: serde_json::Value) -> Result<serde_json::Value> {
    let answer = game.dev_message(&request.to_string());
    let answer: serde_json::Value = serde_json::from_str(&answer).expect("an answer");
    assert!(answer.get("error").is_none(), "{answer}");
    Ok(answer["result"].clone())
}

#[cfg(feature = "dev")]
#[test]
fn a_scene_keeps_what_was_tuned_until_the_tool_lets_go() -> Result {
    use serde_json::json;

    fn hill() -> Game {
        Game::new("Hill").scene(|scene: &mut Scene| {
            scene.camera(Camera3d::default().distance(8));
            scene.sky(Sky::clear().sun(16.0, 118.0));
            scene.on_enter(|mut entities: Entities<'_>| {
                for at in 0..3 {
                    entities.spawn(Transform3d::at(at, 0, 0));
                }
            });
        })
    }
    let height = |game: &mut TestGame| -> Result<f64> {
        let told = ask(game, json!({"request": "scene_values"}))?;
        let rows = told["controls"].as_array().expect("controls");
        let row = rows.iter().find(|row| row["key"] == "sky.sun_height");
        Ok(row.expect("a sky")["value"].as_f64().expect("a number"))
    };
    let mut game = hill().test()?;
    game.frame(1.0 / 60.0)?;
    assert_eq!(height(&mut game)?, 16.0);
    ask(&mut game, json!({"request": "set_scene_value", "key": "sky.sun_height", "value": 30}))?;
    assert_eq!(height(&mut game)?, 30.0);
    let mut game = goes_on(&mut game, hill())?;
    game.frame(1.0 / 60.0)?;
    assert_eq!(height(&mut game)?, 30.0, "the next build has it too");
    let kept = json!({"request": "set_scene_value", "key": "sky.sun_height", "value": 30, "hold": false});
    ask(&mut game, kept)?;
    let mut game = goes_on(&mut game, hill())?;
    game.frame(1.0 / 60.0)?;
    assert_eq!(height(&mut game)?, 16.0, "the source says it from here");

    let made = ask(&mut game, json!({"request": "made"}))?;
    assert_eq!(made["sky"]["file"], file!());
    let entity = game.run(|all: Query<'_, Entity>| all.iter().next().expect("one"))?;
    let made = ask(&mut game, json!({"request": "made", "entity": format!("{:032x}", entity.0)}))?;
    assert_eq!((&made["of_line"], &made["made"]["before_reload"]), (&json!(3), &json!(true)));
    Ok(())
}
