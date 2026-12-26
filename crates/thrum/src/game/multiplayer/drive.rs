use std::collections::VecDeque;

use thrum_network::session::{ClientState, Controls, Host, PredictionEvent, SessionError};

use super::{MatchScreen, Result, SessionState, world::MatchWorld};
use crate::{
    Error, TestGame,
    input::frame::session::{Sample, Wire, controls},
};

pub(super) fn stage(host: &mut Host<MatchWorld, Wire>, tick: u64) -> Result {
    let world = host.world_mut();
    #[cfg(feature = "dev")]
    world.game.__dev_pump();
    let mut sample = local_controls(world, Some(0));
    let reserve_scene = usize::from(world.game.screen.requested_scene.get_mut().is_some());
    let budget = thrum_network::input_batch::MAX_ACTIONS
        .saturating_sub(sample.actions.len() + reserve_scene);
    sample
        .actions
        .extend(screen_orders(&mut world.game, budget)?);
    world.game.stage_match_scene(&mut sample.actions)?;
    host.stage_local(tick, sample.axes, sample.actions)
        .map_err(link_error)?;
    host.world_mut().game.sampler.finish();
    Ok(())
}

pub(super) fn advance_replica(
    replica: &mut super::prediction::Replica,
    ordered: &mut VecDeque<Sample>,
    now: u64,
    budget: u8,
    mut observe: impl FnMut(PredictionEvent<super::prediction::Snapshot>),
) -> Result<Option<u64>> {
    #[cfg(feature = "dev")]
    replica.world_mut().game.__dev_pump();
    let slot = replica.slot();
    if let Some(slot) = slot
        && let Some(piece) = replica.world_mut().profile_piece(slot)
    {
        match replica.command(&piece) {
            Ok(_) => replica.world_mut().sent_profile_piece(),
            Err(SessionError::Full | SessionError::Closed) => {}
            Err(error) => return Err(link_error(error)),
        }
    }
    if ordered.is_empty() && replica.world().game.my_player().is_ok() {
        let game = &mut replica.world_mut().game;
        game.screen.requested_scene.get_mut().take();
        ordered.extend(screen_orders(
            game,
            thrum_network::input_batch::MAX_ACTIONS,
        )?);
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
    let playing = slot.filter(|_| replica.world().game.my_player().is_ok());
    let sample = local_controls(replica.world_mut(), playing);
    let mut corrected = false;
    let mut authored = None;
    replica
        .advance_with_prediction_events(
            now,
            budget,
            |tick| {
                authored = Some(tick);
                Controls {
                    axes: sample.axes,
                    actions: sample.actions.clone(),
                }
            },
            |event| {
                corrected |= matches!(
                    event,
                    PredictionEvent::Corrected(_) | PredictionEvent::Replayed { .. }
                );
                observe(event);
            },
        )
        .map_err(link_error)?;
    #[cfg(feature = "dev")]
    {
        let confirmed = replica.stepped();
        let authored_tick = replica.last_frame().0;
        let lead = authored_tick.saturating_sub(confirmed);
        let net = &mut replica.world_mut().game.match_network;
        net.ticks_ahead = lead;
        if corrected {
            net.corrections = net.corrections.saturating_add(1);
        }
    }
    let view = replica.controller(now);
    let ahead = replica.played_ahead();
    #[cfg(feature = "dev")]
    replica.world_mut().tell_what_is_ahead(ahead);
    let ahead = ahead.is_some_and(|ahead| ahead.world);
    let position = replica.playout(now).map(|playout| playout.position);
    let slot = replica.slot();
    let refusal = if let ClientState::Refused(reason) = replica.state() {
        Some(*reason)
    } else {
        None
    };
    let closed = matches!(
        replica.state(),
        ClientState::Refused(_) | ClientState::Ended(..) | ClientState::Closed(_)
    );
    // Welcome reserves a slot before installing its world image. A fresh
    // guest can still have a solo occupant in that slot, not the admitted stay.
    let seated = matches!(
        replica.state(),
        ClientState::Playing | ClientState::Behind | ClientState::Ended(..)
    );
    let status = match replica.state() {
        ClientState::Refused(reason) => SessionState::Closed {
            reason: super::closing::refused(*reason).into(),
        },
        ClientState::Ended(reason, _) => SessionState::Closed {
            reason: super::closing::ended(*reason).into(),
        },
        ClientState::Closed(reason) => SessionState::Closed {
            reason: super::closing::closed(reason, replica.slot().is_some()).into(),
        },
        ClientState::Playing | ClientState::Behind
            if replica.world().game.screen.session.hosted =>
        {
            SessionState::Hosting {
                ticket: None,
                invite: replica.world().game.screen.session.invite.clone(),
                players: replica.world().game.players().count(),
            }
        }
        ClientState::Playing | ClientState::Behind => SessionState::Playing,
        ClientState::Connecting | ClientState::Negotiating => SessionState::Joining {
            progress: "Contacting the host",
        },
        ClientState::Synchronizing | ClientState::Repairing => SessionState::Joining {
            progress: "Receiving the match",
        },
    };
    let token = replica.token();
    let world = replica.world_mut();
    world.game.keep_stay(token);
    world.game.screen.session.state = status;
    world.game.screen.outbox_closed = closed;
    if closed {
        world.game.screen.outbox.get_mut().clear();
        world.game.pending_commands.clear();
        ordered.clear();
    }
    if let Some(view) = &view
        && view.predicted
        && !view.current.failed
    {
        view.current.emissions.display(
            &mut world.game.screen.predicted_events,
            world.game.runtime.tick(),
        );
    }
    if ahead {
        world.show_ahead(position);
    } else {
        world.stop_playing_ahead();
        world.game.screen.predicted_events.reach(
            view.as_ref()
                .filter(|view| !view.current.failed)
                .map_or(u64::MAX, |view| {
                    crate::frame::events::reached(view.tick, 1.0 - view.interpolation)
                }),
        );
        world
            .game
            .screen
            .prediction
            .update(view.as_ref(), corrected);
    }
    if authored.is_some() {
        world.game.sampler.finish();
    }
    let player = world.bind_local(slot.filter(|_| seated));
    world.game.screen.player = player;
    world.game.match_screen = Some(
        slot.filter(|_| player.is_some())
            .map_or(MatchScreen::Loading, MatchScreen::Seated),
    );
    if let Some(reason) = refusal {
        world.game.lobby_refused(reason);
    }
    while replica.result().is_some() {}
    Ok(authored)
}

pub(super) fn link_error(error: impl std::fmt::Display) -> Error {
    Error::invalid("match link", error.to_string())
}

fn screen_orders(game: &mut TestGame, max_orders: usize) -> Result<Vec<Sample>> {
    let mut orders = Vec::new();
    while orders.len() < max_orders && !game.inputs.pause.is_empty() {
        let request = game.inputs.pause.remove(0);
        orders.push(Sample::pause(request.ask));
    }
    while orders.len() < max_orders && !game.inputs.settings.is_empty() {
        let setting = game.inputs.settings.remove(0);
        if let Some(sample) = Sample::shared_setting(setting.as_ref(), &game.shared_settings) {
            orders.push(sample);
            #[cfg(feature = "dev")]
            game.in_flight_setting_replies.push_back(None);
        }
    }
    #[cfg(feature = "dev")]
    while orders.len() < max_orders
        && let Some((setting, id)) = game.pending_match_settings.pop_front()
    {
        if let Some(sample) = Sample::shared_setting(setting.as_ref(), &game.shared_settings) {
            orders.push(sample);
            game.in_flight_setting_replies.push_back(Some(id));
        }
    }
    #[cfg(feature = "dev")]
    if orders.len() < max_orders
        && let Some((edit, id)) = game.pending_match_edits.pop_front()
        && let Some(sample) = Sample::dev_edit(&edit)
    {
        orders.push(sample);
        game.in_flight_edit_replies.push_back(id);
    }
    if orders.len() < max_orders {
        let mut lobby = Vec::new();
        game.lobby_orders(&mut lobby);
        for order in lobby.into_iter().take(max_orders - orders.len()) {
            orders.push(order);
        }
    }
    if orders.len() < max_orders {
        let replies = game.screen.replies.get_mut();
        if !replies.is_empty() {
            let reply = replies.remove(0);
            if let Some(card) = game.authority.state.offers.reply_card(&reply) {
                orders.push(Sample::offer_reply(reply.key().1, card));
            }
        }
    }
    if orders.len() < max_orders {
        let tested = (!game.pending_commands.is_empty()).then(|| game.pending_commands.remove(0));
        let screen = if orders.len() + usize::from(tested.is_some()) < max_orders {
            game.screen.outbox.get_mut().pop_front()
        } else {
            None
        };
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
    }
    Ok(orders)
}

fn local_controls(world: &mut MatchWorld, seat: Option<usize>) -> Controls<Sample> {
    let game = &mut world.game;
    let Some(seat) = seat else {
        return Controls::axes([0.0; 3]);
    };
    #[cfg(feature = "dev")]
    drop(game.sample_dev_actions(false));
    if game.screen.input.speaks()
        && let Ok(player) = game.my_player()
    {
        if !game.authority.state.paused() {
            game.sampler.poll_devices(player, &game.screen.input);
        }
        game.screen.input.finish_tick();
    }
    #[cfg(feature = "dev")]
    game.count_dev_action_tick();
    controls(&game.sampler.frames(&game.authority.state.roster)[seat])
}
