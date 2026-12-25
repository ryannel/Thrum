//! Apply data-only edits at a frame boundary. Preparing a fresh game reruns
//! every typed content validator. It uses the running module's registrations,
//! compiled Rust and cooked assets, then installs the same WP30 handoff.
use super::{FrameHost, RunningGame, Source, TestGame, World};
use crate::game::reload::{ReloadHandoff, ReloadOutcome};
use serde_json::{Value, json};
use std::cell::RefCell;

/// Start the next build on the running game's world and save slots.
pub(super) fn start(
    running: &TestGame,
    mut next: crate::Game,
    handoff: ReloadHandoff,
) -> crate::Result<(TestGame, ReloadOutcome)> {
    next.description.save_setup = running.storage.hand_on();
    next.description.save_setup.options = running.options_now();
    next.start_for_reload(handoff)
}

pub(super) fn ready(
    game: &mut TestGame,
    prior: &TestGame,
    assets: &crate::game::assets::Assets,
) -> crate::Result<()> {
    assets.verify(game)?;
    // First, so that the recording that begins here knows of it.
    game.screen.tool_hold = prior.screen.tool_hold;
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
    #[cfg(not(target_arch = "wasm32"))]
    if speaker.output.is_none() {
        crate::sound::output::attach(
            speaker,
            &assets.sounds,
            &assets.tracks,
            assets.store.as_deref(),
            deep,
            true,
        );
    }
    if let Some(output) = &mut speaker.output {
        output.catalogue(&assets.sounds, &assets.tracks, deep);
    }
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
    next.__walk_on_from(current);
    next.dev_link = current.dev_link.take();
    // It still knows what it holds.
    next.held_before.clear();
    {
        let earlier = current.candidate.edit_pool.lock();
        let makers = &earlier.expect("structural edit pool").makers;
        let mut pool = next.candidate.edit_pool.lock();
        let pool = pool.as_mut().expect("structural edit pool");
        pool.makers.inherit(makers);
    }
    // What it draws next owes nothing to the last game's pictures.
    #[cfg(target_os = "macos")]
    if let Some(link) = &mut next.dev_link {
        link.unseen_ticks = crate::game::screen::MOST_UNSEEN;
    }
    next.screen.tool_hold = current.screen.tool_hold;
    next.screen.input.aims.carry_on(&current.screen.input.aims);
    next.screen
        .input
        .zooms
        .carry_on(&current.screen.input.zooms);
    next.carry_seats(current);
    next.screen.input.touch.visible |= current.screen.input.touch.visible;
    next.screen.input.device = current.screen.input.device;
    next.storage.carry_on(&mut current.storage);
    next.carry_choices(current);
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
    let mut current = source.game.borrow_mut();
    let handoff = current.take_code_handoff()?;
    let entry = current
        .dev_entry
        .ok_or_else(|| crate::Error::invalid("content", "a development entry is required"))?;
    let candidate = crate::library::with_set(current.authority.program.library_set, entry);
    let (mut game, outcome) = start(&current, candidate, handoff)?;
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
        display.borrow_mut().clear_for_reload(&next.theme);
    }
    let capacity = u32::try_from(next.runtime.read().capacity()).expect("validated world capacity");
    let source = host.source_mut();
    if let Some(assets) = assets {
        source.assets.catalog = assets;
    }
    replace(&mut source.game.borrow_mut(), next, &source.assets.catalog);
    if let Some(solids) = &mut source.solids {
        **solids = solids.reloaded(&source.game.borrow_mut(), capacity);
    }
    let retained = source.retained.get_mut().emptied();
    source.retained = RefCell::new(retained);
    source.picture = None;
    source.rows.clear();
    source.changes.clear();
    source.reload_generation = source.reload_generation.saturating_add(1);
}
