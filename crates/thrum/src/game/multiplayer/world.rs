use thrum_core::{
    WorldEpoch,
    profile::{StateBytes, StateDecodeError},
    sim::{GameRuntime, InputFrame, RuleSetIdentity},
};
use thrum_network::session::{RosterEvents, SLOTS, World};

use super::{Game, Result};
use crate::{Error, TestGame, input::frame::session::Sample, runtime::Authority};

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

pub(super) struct MatchWorld {
    pub(super) game: TestGame,
    pub(super) factory: fn() -> Game,
    pub(super) identity: RuleSetIdentity,
    pub(super) limit: usize,
    pub(super) epoch: WorldEpoch,
}

impl MatchWorld {
    pub(super) fn new(
        game: TestGame,
        factory: fn() -> Game,
        identity: RuleSetIdentity,
        limit: usize,
    ) -> Self {
        let mut world = Self {
            game,
            factory,
            identity,
            limit,
            epoch: WorldEpoch(0),
        };
        #[cfg(feature = "dev")]
        {
            world.game.dev_access = crate::game::dev::Access::MatchReadOnly;
        }
        #[cfg(not(feature = "dev"))]
        let _ = &mut world;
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
        self.game.commit_session_input(frames, events)?;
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
        let replica = game.boot(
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
        #[cfg(feature = "dev")]
        let replica = {
            let mut replica = replica;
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
            replica
        };
        self.game = replica;
        self.epoch = epoch;
        Ok(())
    }
}
