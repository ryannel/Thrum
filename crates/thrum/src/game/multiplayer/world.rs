use thrum_core::{
    WorldEpoch,
    profile::{StateBytes, StateDecodeError},
    sim::{GameRuntime, InputFrame, RuleSetIdentity},
};
use thrum_network::session::{Host, RosterEvents, SLOTS, Settings, World};

use super::{Game, Result};
use crate::{
    Error, TestGame,
    input::frame::session::{Sample, Wire},
    runtime::Authority,
    save::params::ScreenSaveRole,
};

pub(in crate::game) struct Baseline<'a> {
    pub(super) identity: RuleSetIdentity,
    pub(super) expected: u64,
    pub(in crate::game) epoch: WorldEpoch,
    pub(super) bytes: &'a [u8],
    pub(super) limit: usize,
}

impl Baseline<'_> {
    pub(in crate::game) fn install(
        self,
        runtime: &mut GameRuntime<Authority>,
        authority: &mut Authority,
        capacity: usize,
    ) -> Result {
        let state = runtime
            .restore_world_image_with(self.identity, self.bytes, self.limit, |tick, reader| {
                if tick != self.expected {
                    return Err(StateDecodeError::Invalid);
                }
                crate::runtime::State::read_image(
                    reader,
                    &authority.program,
                    &authority.state,
                    tick,
                    capacity,
                )
            })
            .map_err(|why| Error::invalid("match baseline", why.to_string()))?;
        let world = runtime.read();
        let bad_entity = (0..u32::try_from(capacity)
            .map_err(|_| Error::invalid("match baseline", "invalid world capacity"))?)
            .filter_map(|slot| world.live_at_slot(slot))
            .any(|slot| slot.stable_id().0 == 0 || slot.stable_id().0 > state.next_entity);
        if bad_entity {
            return Err(Error::invalid(
                "match baseline",
                "an entity exceeds the image identity counter",
            ));
        }
        for entry in state.roster.iter() {
            if entry
                .character
                .is_some_and(|entity| runtime.handle(entity.stable()).is_none())
            {
                return Err(Error::invalid(
                    "match baseline",
                    "roster character is not in the world",
                ));
            }
        }
        for entity in state
            .tree
            .attached_entities()
            .chain(state.tree.hidden_entities())
        {
            if runtime.handle(entity.stable()).is_none()
                || state
                    .tree
                    .parent(entity)
                    .is_some_and(|parent| runtime.handle(parent.stable()).is_none())
            {
                return Err(Error::invalid(
                    "match baseline",
                    "an entity family references a missing entity",
                ));
            }
        }
        authority.state = state;
        Ok(())
    }
}

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "only the match rehearsal instantiates it until the platform drivers are wired"
    )
)]
pub(super) struct MatchWorld {
    pub(super) game: TestGame,
    pub(super) factory: fn() -> Game,
    pub(super) identity: RuleSetIdentity,
    pub(super) limit: usize,
    pub(super) epoch: WorldEpoch,
    role: Role,
}

#[derive(Clone, Copy)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "only the match rehearsal instantiates it until the platform drivers are wired"
    )
)]
pub(super) enum Role {
    Listen,
    Headless,
    Replica { windowed_host: bool },
}

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "only the match rehearsal instantiates it until the platform drivers are wired"
    )
)]
impl Role {
    const fn screen_saves(self) -> ScreenSaveRole {
        match self {
            Self::Listen => ScreenSaveRole::Local,
            Self::Replica {
                windowed_host: true,
            } => ScreenSaveRole::Guest,
            Self::Headless
            | Self::Replica {
                windowed_host: false,
            } => ScreenSaveRole::WindowlessMatch,
        }
    }

    const fn is_authority(self) -> bool {
        !matches!(self, Self::Replica { .. })
    }
}

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "only the match rehearsal instantiates it until the platform drivers are wired"
    )
)]
impl MatchWorld {
    pub(super) fn host(
        self,
        mut settings: Settings,
        id: [u8; 16],
        now: u64,
    ) -> Result<Host<Self, Wire>> {
        let listen = match self.role {
            Role::Listen => true,
            Role::Headless => false,
            Role::Replica { .. } => {
                return Err(Error::invalid(
                    "match host",
                    "a replica cannot host a match",
                ));
            }
        };
        let options = self.game.multiplayer.as_ref().ok_or_else(|| {
            Error::invalid("match host", "declare Multiplayer::players before hosting")
        })?;
        let player_limit = *options.players.end();
        let rate = self.game.authority.program.rate();
        settings.tick_us = (1_000_000 + rate / 2) / rate;
        // SESSION releases an away seat on a commit, with one tick the
        // shortest possible reservation.
        settings.grace = u16::try_from(options.grace.ticks(rate).max(1)).map_err(|_| {
            Error::invalid(
                "match grace period",
                "the duration exceeds 65535 game ticks",
            )
        })?;
        let seed = self.game.authority.state.seed;
        let wire = self.wire();
        Host::with_player_limit(self, wire, settings, id, seed, listen, now, player_limit)
            .map_err(|why| Error::invalid("match host", why.to_string()))
    }

    pub(super) fn wire(&self) -> Wire {
        Wire::registered(&self.game.authority.program)
    }

    pub(super) fn headless(
        game: Game,
        factory: fn() -> Game,
        identity: RuleSetIdentity,
        seed: u64,
        limit: usize,
    ) -> Result<Self> {
        game.check_multiplayer()?;
        let value = (game.first)();
        let game = game.start_with_entry(
            value,
            seed,
            crate::game::DEFAULT_HISTORY,
            &crate::game::restart::Entry::HeadlessMatch,
        )?;
        Ok(Self::new(game, factory, identity, limit, Role::Headless))
    }

    pub(super) fn new(
        game: TestGame,
        factory: fn() -> Game,
        identity: RuleSetIdentity,
        limit: usize,
        role: Role,
    ) -> Self {
        let mut world = Self {
            game,
            factory,
            identity,
            limit,
            epoch: WorldEpoch(0),
            role,
        };
        world.game.screen.match_saves.role = role.screen_saves();
        #[cfg(feature = "dev")]
        {
            world.game.dev_access = crate::game::dev::Access::MatchReadOnly;
        }
        world
    }
}

impl World for MatchWorld {
    type Action = Sample;
    type Error = Error;

    fn tick(&self) -> u64 {
        self.game.committed_tick()
    }

    fn identity(&self) -> RuleSetIdentity {
        self.identity
    }

    fn step(&mut self, frames: &[InputFrame<Sample>; SLOTS], events: RosterEvents) -> Result {
        #[cfg(feature = "dev")]
        self.game.__dev_pump();
        let windowed = matches!(
            self.role,
            Role::Listen
                | Role::Replica {
                    windowed_host: true
                }
        );
        self.game.commit_session_input(frames, events, windowed)?;
        let saves = std::mem::take(&mut self.game.candidate.save_requests);
        if self.role.is_authority() {
            self.game.save_committed_requests(saves);
            self.game.storage.confirmed_match_host(
                &self.game.authority.state,
                self.game.runtime.tick(),
                self.game.history.oldest_tick(),
            );
        }
        #[cfg(feature = "dev")]
        self.game.publish_dev_tick();
        Ok(())
    }

    fn digest(&self) -> u64 {
        self.game.digest()
    }

    fn digest_with_parts(
        &self,
        partial: &mut dyn FnMut(thrum_network::session::DigestPart),
    ) -> u64 {
        self.game
            .runtime
            .world_digest(&self.game.authority.state, |schema, digest| {
                partial((schema.0, digest));
            })
            .expect("the SDK only registers portable columns")
    }

    fn image(&self, destination: &mut StateBytes) -> Result {
        self.game
            .runtime
            .write_world_image_with(self.identity, destination, |sink| {
                self.game.authority.state.write_image(sink);
            })
            .map_err(|why| Error::invalid("match baseline", why.to_string()))
    }

    fn restore(&mut self, tick: u64, image: &[u8]) -> Result {
        let game = (self.factory)();
        let initial = (game.first)();
        let epoch = WorldEpoch(
            self.epoch
                .0
                .checked_add(1)
                .ok_or_else(|| Error::invalid("match baseline", "world epochs exhausted"))?,
        );
        let mut replica = game.boot(
            initial,
            0,
            self.game.history_ticks,
            &crate::game::restart::Entry::Ordinary,
            Some(Baseline {
                identity: self.identity,
                expected: tick,
                epoch,
                bytes: image,
                limit: self.limit,
            }),
        )?;
        // The image replaces deterministic state, never the machine's slots or screen authority.
        replica.storage = std::mem::take(&mut self.game.storage);
        replica.screen.match_saves.role = self.role.screen_saves();
        #[cfg(feature = "dev")]
        {
            replica.dev_link = self.game.dev_link.take();
            if replica
                .dev_link
                .as_ref()
                .is_some_and(|link| !link.profiles.is_empty())
            {
                let mut profile =
                    crate::dev::Profile::new(replica.authority.program.profile_slots());
                profile.active = true;
                replica.authority.profile = Some(profile);
            }
        }
        self.game = replica;
        self.epoch = epoch;
        Ok(())
    }
}
