//! What a hosted game's sound does when a saved change replaces the game.
use super::{RunningGame, content::replace};
use crate::{TestGame, game::assets::Assets, prelude::*};

const NIGHT: MusicAsset = MusicAsset::new("music/night", &[]);
const HUM: SoundAsset = SoundAsset::new("sounds/hum");

fn game() -> TestGame {
    let mut game = Game::new("Night")
        .scene(|scene: &mut Scene| {
            scene.on_enter(|mut entities: Entities<'_>| {
                entities.spawn((Sound::looping(HUM),));
            });
            scene.each_frame(|mut music: Screen<'_, Music>| music.track = NIGHT);
        })
        .test()
        .expect("a game");
    game.step().expect("a tick");
    game
}

fn picture(game: &mut TestGame) -> crate::__Heard {
    game.screen().advance(seconds(0.1)).expect("a picture");
    game.screen().__listen(4800)
}

/// The music and a loop go on from where they were when a saved change replaces the game.
#[test]
fn a_live_reload_plays_on() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sound");
    let product = |name: &str, file: &str| {
        let bytes = std::fs::read(folder.join(file)).expect("a cooked fixture");
        (name.to_owned(), bytes)
    };
    let mut before = game();
    before.screen().__mix(vec![
        product("music/night.music", "music-night.music"),
        product("sounds/hum", "sounds-hum.sound"),
    ]);
    for _ in 0..4 {
        picture(&mut before);
    }
    let position = picture(&mut before).music_position.expect("music plays");
    let assets = Assets {
        tracks: vec![("music/night".to_owned(), Vec::new())],
        sounds: vec!["sounds/hum".to_owned()],
        ..Assets::default()
    };
    #[cfg(feature = "multiplayer")]
    let mut running = RunningGame::Solo(Box::new(before));
    #[cfg(not(feature = "multiplayer"))]
    let mut running: RunningGame = before;
    replace(&mut running, game(), &assets);
    let heard = picture(&mut running);
    assert_eq!(heard.music_position, Some(position + 4800));
    assert_eq!(heard.voiced_emitters, 1);
    assert!(heard.samples.iter().any(|frame| frame[0].abs() > 0.05));
}
