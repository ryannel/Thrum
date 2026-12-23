//! Apply data-only edits at a frame boundary. Preparing a fresh game reruns
//! every typed content validator. It uses the running module's registrations,
//! compiled Rust and cooked assets, then installs the same WP30 handoff.
use super::{FrameHost, Retained, RunningGame, Source, TestGame, World};
use crate::game::reload::ReloadOutcome;
use serde_json::{Value, json};
use std::cell::RefCell;

pub(super) fn ready(
    game: &mut TestGame,
    prior: &TestGame,
    assets: &crate::game::assets::Assets,
) -> crate::Result<()> {
    assets.verify(game)?;
    game.retain_inputs()?;
    // A structural fallback starts a new scene. Preserve the agent's pause
    // using the same recorded pause commit as an initial MCP start.
    if game.initial_image.is_none()
        && prior.authority.state.paused()
        && !game.authority.state.paused()
    {
        game.pause();
        game.step()?;
    }
    game.hosted = true;
    game.authority.events.clear();
    Ok(())
}

pub(in crate::game::play) fn report(outcome: &ReloadOutcome, tick: u64) -> Value {
    json!({"kept_world":outcome.kept_world,"tick":tick,"diagnostic":outcome.diagnostic,
        "restart_warning":outcome.restart_warning,
        "setting_clamps":outcome.setting_clamps.iter().map(crate::game::reload::SettingClamp::diagnostic).collect::<Vec<_>>()})
}

/// Keep the mix and its device, so that music and loops play on, and tell it what the next game
/// is made of. In a browser, code changes start a new page, which makes its own at boot.
#[cfg(all(
    feature = "sound",
    any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
))]
fn keep_sound(
    current: &mut RunningGame,
    next: &mut TestGame,
    assets: &crate::game::assets::Assets,
) {
    let deep = next.is_3d();
    let speaker = next.screen.speaker.get_mut();
    speaker.carry_on(current.screen.speaker.get_mut());
    if let Some(output) = &mut speaker.output {
        output.catalogue(&assets.sounds, &assets.tracks, deep);
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    crate::sound::output::attach(
        speaker,
        &assets.sounds,
        &assets.tracks,
        assets.store.as_deref(),
        assets.sound_tap.clone(),
        deep,
    );
}

pub(super) fn replace(
    current: &mut RunningGame,
    mut next: TestGame,
    assets: &crate::game::assets::Assets,
) {
    let _ended = current.finish_recording_at_reload();
    #[cfg(all(
        feature = "sound",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    keep_sound(current, &mut next, assets);
    #[cfg(not(all(
        feature = "sound",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    )))]
    let _ = assets;
    next.dev_link = current.dev_link.take();
    next.screen.input.aims.carry_on(&current.screen.input.aims);
    #[cfg(feature = "multiplayer")]
    {
        *current = RunningGame::Solo(Box::new(next));
    }
    #[cfg(not(feature = "multiplayer"))]
    {
        *current = next;
    }
}

pub(super) fn reply(source: &Source, id: u64, result: crate::Result<Value>) {
    let mut game = source.game.borrow_mut();
    let tick = game.committed_tick();
    if let Some(link) = &mut game.dev_link {
        link.send(&match result {
            Ok(value) => json!({"id":id,"tick":tick,"result":value}),
            Err(error) => {
                json!({"id":id,"tick":tick,"error":error.to_string(),"error_code":error.code()})
            }
        });
        link.flush();
    }
}

fn prepare(source: &Source) -> crate::Result<(TestGame, ReloadOutcome)> {
    let current = source.game.borrow_mut();
    let handoff = current.take_reload_handoff()?;
    let entry = current
        .dev_entry
        .ok_or_else(|| crate::Error::invalid("content", "a development entry is required"))?;
    let candidate = crate::library::with_set(current.authority.program.library_set, entry);
    let (mut game, outcome) = candidate.start_for_reload(handoff)?;
    ready(&mut game, &current, &source.assets.catalog)?;
    Ok((game, outcome))
}

pub(super) fn apply(host: &mut FrameHost<World, Source>) {
    let id = host
        .source()
        .game
        .borrow_mut()
        .dev_link
        .as_mut()
        .and_then(|link| link.pending_content.take());
    let Some(id) = id else { return };
    let (next, outcome) = match prepare(host.source()) {
        Ok(value) => value,
        Err(error) => {
            reply(host.source(), id, Err(error));
            return;
        }
    };
    let report = report(&outcome, next.committed_tick());
    install(host, next, None);
    let world = host.world_mut();
    if let Some(entry) = &mut world.scene_entry {
        entry.publish(&world.game.borrow_mut());
    }
    reply(host.source(), id, Ok(report));
}

/// Install a validated world with unchanged prepared sprite and UI resources.
/// Cut extraction history even if the image has the same tick and stable IDs.
pub(super) fn install(
    host: &mut FrameHost<World, Source>,
    next: TestGame,
    assets: Option<crate::game::assets::Assets>,
) {
    #[cfg(feature = "ui")]
    if let Some(display) = &host.source().interface {
        display.borrow_mut().clear_for_reload();
    }
    let capacity = u32::try_from(next.runtime.read().capacity()).expect("validated world capacity");
    let source = host.source_mut();
    if let Some(assets) = assets {
        source.assets.catalog = assets;
    }
    let sprites = if source.assets.catalog.frames.is_empty() {
        0
    } else {
        capacity
    };
    let tiles = if source
        .assets
        .catalog
        .tiles
        .values()
        .any(|tiles| !tiles.is_empty())
    {
        capacity.saturating_add(2048)
    } else {
        0
    };
    replace(&mut source.game.borrow_mut(), next, &source.assets.catalog);
    if let Some(solids) = &mut source.solids {
        *solids = solids.reloaded(&source.game.borrow_mut(), capacity);
    }
    source.retained = RefCell::new(Retained::new(capacity, sprites, tiles));
    source.picture = None;
    source.rows.clear();
    source.changes.clear();
    source.reload_generation = source.reload_generation.saturating_add(1);
}

#[cfg(all(test, target_os = "macos", feature = "sound"))]
mod tests {
    use super::{RunningGame, replace};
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
}
