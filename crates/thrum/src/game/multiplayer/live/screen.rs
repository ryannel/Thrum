use thrum_core::{profile::StateBytes, sim::RuleSetIdentity};
use thrum_network::session::{Settings, World};

use super::{MatchTicket, RunningGame, guest_link, mode_identity};
use crate::{
    Error, Result, TestGame,
    game::multiplayer::{SessionState, drive, screen::Intent, world::MatchWorld},
};

impl RunningGame {
    pub(super) fn apply_screen_request(&mut self, now: u64) -> Result {
        match self.screen.session.intent.get_mut().take() {
            None => Ok(()),
            Some(Intent::Leave) => self.return_home(now),
            Some(Intent::Host) => {
                #[cfg(target_os = "macos")]
                if let Self::Solo(game) = self
                    && let Some(identity) = game.screen.session.identity
                {
                    game.save_session_home(mode_identity(identity, true))?;
                    if let Some(checkpoint) = &game.lobby_checkpoint {
                        checkpoint.seed(&mut game.authority, &mut game.storage, false);
                    }
                    let game = self.take_solo();
                    *self = Self::listen(game, identity, ([127, 0, 0, 1], 0).into(), true)?;
                }
                Ok(())
            }
            Some(Intent::Join(text)) => self.join_from_screen(text, now),
        }
    }

    fn join_from_screen(&mut self, text: String, now: u64) -> Result {
        let ticket = MatchTicket::read(text.trim())
            .and_then(|ticket| guest_link(&ticket.carrier).map(|link| (ticket, link)));
        match ticket {
            Ok((ticket, link)) => {
                self.return_home(now)?;
                if let Some(identity) = self.screen.session.identity {
                    self.save_session_home(mode_identity(identity, ticket.windowed))?;
                    *self = Self::join_link(self.take_solo(), identity, &ticket, link, now);
                }
            }
            Err(error) => {
                self.screen.outbox_closed = true;
                self.screen.session.last_ticket = Some(text);
                self.screen.session.state = SessionState::Closed {
                    reason: error.to_string(),
                };
            }
        }
        Ok(())
    }

    fn take_solo(&mut self) -> TestGame {
        let Self::Solo(game) = std::mem::replace(self, Self::Switching) else {
            unreachable!("only a solo world can start hosting or joining")
        };
        *game
    }

    fn return_home(&mut self, now: u64) -> Result {
        let mut game = match std::mem::replace(self, Self::Switching) {
            Self::Solo(game) => game,
            #[cfg(target_os = "macos")]
            Self::Listen(mut listen) => {
                listen.session.stop();
                listen.session.advance(now, listen.session.world().tick());
                Box::new(restore_home(listen.session.into_world())?)
            }
            Self::Guest(mut guest) => {
                let mut session = guest.session.take().expect("guest session");
                let _ = session.goodbye(now);
                Box::new(restore_home(session.into_world())?)
            }
            Self::Switching => unreachable!("match role is being replaced"),
        };
        game.screen.session.state = SessionState::Alone;
        game.screen.session.last_ticket = None;
        #[cfg(target_os = "macos")]
        {
            *game.screen.session.ticket_copy.get_mut() = None;
            game.screen.session.ticket_copy_result = None;
        }
        game.screen.outbox_closed = false;
        *self = Self::Solo(game);
        Ok(())
    }
}

fn restore_home(mut world: MatchWorld) -> Result<TestGame> {
    let (tick, bytes) = world
        .game
        .screen
        .session
        .home
        .take()
        .ok_or_else(|| Error::invalid("session", "there is no solo session to return to"))?;
    world.restore(tick, &bytes)?;
    let mut game = world.game;
    game.return_to_solo_lobby();
    Ok(game)
}

impl TestGame {
    pub(in crate::game) fn set_session_identity(&mut self, identity: Option<RuleSetIdentity>) {
        self.screen.session.identity = identity;
    }

    pub(super) fn save_session_home(&mut self, identity: RuleSetIdentity) -> Result {
        let mut bytes = StateBytes::new(Settings::default().image_limit as usize);
        self.runtime
            .write_world_image_with(identity, &mut bytes, |sink| {
                self.authority.state.write_image(sink);
            })
            .map_err(drive::link_error)?;
        let bytes = bytes
            .into_bytes()
            .ok_or_else(|| Error::invalid("session", "solo world exceeds the match image limit"))?;
        self.screen.session.home = Some((self.committed_tick(), bytes));
        Ok(())
    }
}
