use std::collections::VecDeque;

use thrum_network::session::{Client, ClientState, Controls, Host, SessionError};

use super::{MatchScreen, Result, world::MatchWorld};
use crate::{
    Error, TestGame,
    input::frame::session::{Sample, Wire, controls},
};

pub(super) fn stage(host: &mut Host<MatchWorld, Wire>, tick: u64) -> Result {
    let world = host.world_mut();
    let mut sample = local_controls(world, Some(0));
    sample.actions.extend(screen_orders(&mut world.game)?);
    world.game.stage_match_restore(&mut sample.actions);
    host.stage_local(tick, sample.axes, sample.actions)
        .map_err(link_error)?;
    host.world_mut().game.sampler.finish();
    Ok(())
}

pub(super) fn advance_replica(
    replica: &mut Client<MatchWorld, Wire>,
    ordered: &mut VecDeque<Sample>,
    now: u64,
    budget: u8,
) -> Result {
    let slot = replica.slot();
    if ordered.is_empty() && slot.is_some() {
        ordered.extend(screen_orders(&mut replica.world_mut().game)?);
    }
    while let Some(action) = ordered.front() {
        match replica.command(action) {
            Ok(_) => {
                ordered.pop_front();
            }
            Err(SessionError::Full | SessionError::Closed) => break,
            Err(error) => return Err(link_error(error)),
        }
    }
    let sample = local_controls(replica.world_mut(), slot);
    let mut sampled = false;
    replica
        .advance_with_step_budget(now, budget, |_| {
            sampled = true;
            Controls {
                axes: sample.axes,
                actions: sample.actions.clone(),
            }
        })
        .map_err(link_error)?;
    let slot = replica.slot();
    let refusal = if let ClientState::Refused(reason) = replica.state() {
        Some(*reason)
    } else {
        None
    };
    let world = replica.world_mut();
    if sampled {
        world.game.sampler.finish();
    }
    let player = slot
        .and_then(|seat| world.game.authority.state.roster.occupant(seat))
        .map(|entry| entry.player);
    world.game.screen.player = player;
    world.game.match_screen = Some(
        slot.filter(|_| player.is_some())
            .map_or(MatchScreen::Loading, MatchScreen::Seated),
    );
    if let Some(reason) = refusal {
        world.game.lobby_refused(reason);
    }
    while replica.result().is_some() {}
    Ok(())
}

pub(super) fn link_error(error: impl std::fmt::Display) -> Error {
    Error::invalid("match link", error.to_string())
}

fn screen_orders(game: &mut TestGame) -> Result<Vec<Sample>> {
    let mut orders = Vec::new();
    if let Some(pause) = game.inputs.pause.take() {
        orders.push(Sample::pause(pause));
    }
    game.lobby_orders(&mut orders);
    let tested = (!game.pending_commands.is_empty()).then(|| game.pending_commands.remove(0));
    let screen = game.screen.outbox.get_mut().pop_front();
    for message in tested.into_iter().chain(screen) {
        orders.push(
            Sample::command(&message, &game.authority.program).ok_or_else(|| {
                Error::invalid(
                    message.name(),
                    "the screen command is not registered or exceeds the action limit",
                )
            })?,
        );
    }
    Ok(orders)
}

fn local_controls(world: &mut MatchWorld, seat: Option<usize>) -> Controls<Sample> {
    let game = &mut world.game;
    let Some(seat) = seat else {
        return Controls::axes([0.0; 3]);
    };
    if game.screen.input.physical
        && let Ok(player) = game.my_player()
    {
        if !game.authority.state.paused() {
            game.sampler.poll_match_devices(player, &game.screen.input);
        }
        game.screen.input.finish_tick();
    }
    controls(&game.sampler.frames(&game.authority.state.roster)[seat])
}
