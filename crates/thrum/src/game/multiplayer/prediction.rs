pub(crate) mod births;
mod emissions;
pub(crate) mod told;
pub(crate) mod whole;
pub(crate) use emissions::{Happened, Range as EmissionRange, ScreenEmissions};
pub(crate) mod presentation;
pub(crate) use presentation::Presentation;

use std::{any::TypeId, collections::VecDeque, sync::Arc};

use thrum_network::session::{Client, ControllerInput, PredictedController, World};

use super::world::MatchWorld;
use crate::{
    Data, Entity, Player, PlayerStatus,
    input::frame::session::{Sample, Wire, admitted},
    runtime::{Resources, State, ValueRef},
    scene::ControllerRules,
};

#[derive(Clone, Default)]
pub(crate) struct Columns(Vec<(TypeId, Option<ValueRef>)>);

impl Columns {
    pub(crate) fn get<T: Data>(&self) -> Option<&T> {
        self.0
            .iter()
            .find_map(|(_, column)| column.as_ref()?.any().downcast_ref())
    }

    pub(crate) fn set<T: Data>(&mut self, value: T) {
        let (_, column) = self
            .0
            .iter_mut()
            .find(|(kind, _)| *kind == TypeId::of::<T>())
            .expect("declared controller column");
        *column = Some(Arc::new(value));
    }

    fn matches(&self, other: &Self) -> bool {
        self.0.len() == other.0.len()
            && self
                .0
                .iter()
                .zip(&other.0)
                .all(|((first, a), (second, b))| {
                    first == second
                        && match (a, b) {
                            (Some(a), Some(b)) => a.equals(b.as_ref()),
                            (None, None) => true,
                            _ => false,
                        }
                })
    }
}

/// One local character and the read state of its registered control lines.
/// It cannot reach the authoritative world, its slots, or its other rows.
#[derive(Clone)]
pub(crate) struct Snapshot {
    pub(crate) tick: u64,
    pub(crate) entity: Entity,
    pub(crate) player: Player,
    pub(crate) state: State,
    pub(crate) columns: Columns,
    pub(crate) resources: Arc<Resources>,
    pub(super) failed: bool,
    pub(crate) emissions: EventHistory,
}

#[derive(Clone, Default)]
pub(crate) struct EventHistory(VecDeque<Arc<emissions::Batch>>);

impl EventHistory {
    pub(super) fn display(&self, screen: &mut ScreenEmissions, confirmed: u64) {
        screen.predict(&self.0, confirmed);
    }

    pub(crate) fn record(
        &mut self,
        tick: u64,
        span: u64,
        events: crate::runtime::EventBuffers,
        ranges: Vec<EmissionRange>,
        answers: Vec<crate::frame::events::Answer>,
    ) {
        self.0
            .retain(|batch| batch.tick.saturating_add(span) > tick);
        if !ranges.is_empty() {
            self.0.push_back(Arc::new(emissions::Batch {
                tick,
                events,
                ranges,
                answers,
            }));
        }
    }
}

pub(super) enum Controller {}

pub(super) type Replica = Client<MatchWorld, Wire, Controller>;

pub(super) fn connect(world: MatchWorld, link: thrum_transport::Link, now: u64) -> Replica {
    let wire = world.wire();
    let rules = world.controller_rules.clone();
    Replica::with_controller(world, wire, link, now, None, rules)
}

impl PredictedController<MatchWorld> for Controller {
    type State = Snapshot;
    type Rules = Arc<ControllerRules>;

    fn read(world: &MatchWorld, slot: usize) -> Option<Snapshot> {
        let game = &world.game;
        let confirmed = &game.authority.state;
        let occupant = confirmed.roster.occupant(slot)?;
        let entity = occupant
            .character
            .filter(|_| occupant.status == PlayerStatus::Here)?;
        let handle = game.runtime.handle(entity.stable())?;
        let reads = world.controller_rules.as_ref()?.reads(confirmed.scene);
        let bindings = game.authority.program.bindings();
        let view = game.runtime.read();
        let columns = Columns(
            reads
                .columns
                .iter()
                .map(|column| (column.type_id, (column.keep)(bindings, &view, handle)))
                .collect(),
        );
        let state = State {
            scene: confirmed.scene,
            scene_entry: confirmed.scene_entry,
            scene_entered: confirmed.scene_entered,
            scene_value: confirmed.scene_value.clone(),
            phase: confirmed.phase,
            phase_clock: confirmed.phase_clock,
            pause: confirmed.pause.clone(),
            level: Arc::clone(&confirmed.level),
            level_built: confirmed.level_built.clone(),
            level3d: confirmed.level3d.clone(),
            seed: confirmed.seed,
            input: confirmed.input.controller(occupant.player),
            presentation: true,
            cuts: confirmed
                .cuts
                .iter()
                .copied()
                .filter(|cut| *cut == entity)
                .collect(),
            ..State::default()
        };
        let mut resources = Resources::default();
        for kind in &reads.resources {
            if let Some(value) = confirmed.resources.value(*kind) {
                resources.install(value, false);
            }
        }
        let player = occupant.player;
        Some(Snapshot {
            tick: world.tick(),
            entity,
            player,
            state,
            columns,
            resources: Arc::new(resources),
            failed: false,
            emissions: EventHistory::default(),
        })
    }

    fn step(
        mut snapshot: Snapshot,
        input: ControllerInput<'_, Sample>,
        rules: &Self::Rules,
    ) -> Snapshot {
        snapshot.tick += 1;
        snapshot.state.cuts.clear();
        if !snapshot.state.paused()
            && let Some(pause) = &mut snapshot.state.pause
        {
            pause.begin_tick();
        }
        if !snapshot.state.rules_wait() {
            if let Some(pause) = &mut snapshot.state.pause {
                pause.game_tick += 1;
            }
            if snapshot.state.phase.is_some() {
                snapshot.state.phase_clock.advance();
            }
            // A control rule that reads the wind must read what the host's will.
            if snapshot.resources.get::<crate::Weather>().is_some() {
                let resources = Arc::make_mut(&mut snapshot.resources);
                crate::weather::step(resources);
            }
            snapshot.state.input.admit(
                snapshot.player,
                &admitted(input.axes, input.actions),
                false,
            );
        }
        if !snapshot.failed {
            snapshot.failed = rules.step(&mut snapshot).is_err();
        }
        snapshot
    }

    fn same_bits(first: &Snapshot, second: &Snapshot) -> bool {
        let a = &first.state;
        let b = &second.state;
        !first.failed
            && !second.failed
            && first.tick == second.tick
            && first.player == second.player
            && first.entity == second.entity
            && first.columns.matches(&second.columns)
            && a.scene == b.scene
            && a.scene_value == b.scene_value
            && a.scene_entry == b.scene_entry
            && a.scene_entered == b.scene_entered
            && a.phase == b.phase
            && a.phase_clock.same_encoding(&b.phase_clock)
            && a.pause == b.pause
            && a.seed == b.seed
            && (Arc::ptr_eq(&first.resources, &second.resources)
                || first.resources == second.resources)
            && a.input.controller_matches(&b.input, first.player.seat())
            && (Arc::ptr_eq(&a.level, &b.level) || a.level.same_recipe(&b.level))
            && a.level3d.same(&b.level3d)
    }
}

mod sealed {
    pub trait Pose {}
    impl Pose for crate::Pose2d {}
    impl Pose for crate::Pose3d {}
}

/// A 2D or 3D pose read from a match picture.
pub trait MatchPose: sealed::Pose + Sized {
    /// Read the shown endpoint of this entity.
    ///
    /// # Errors
    /// The entity does not have a transform of the requested dimension.
    ///
    /// ```
    /// use thrum::{Entity, MatchPose, Pose2d, TestGame};
    /// fn pose(game: &TestGame, hero: Entity) -> thrum::Result<Pose2d> {
    ///     Pose2d::read(game, hero)
    /// }
    /// ```
    fn read(game: &crate::TestGame, entity: Entity) -> crate::Result<Self>;
}

macro_rules! shown_pose {
    ($pose:ident, $transform:ident) => {
        impl MatchPose for crate::$pose {
            fn read(game: &crate::TestGame, entity: Entity) -> crate::Result<Self> {
                game.get::<crate::$transform>(entity)?;
                let live = "an entity with a transform is alive";
                let handle = game.runtime.handle(entity.stable()).expect(live);
                let whole = &game.screen.prediction.whole;
                if whole.on()
                    && let Some(page) = game.runtime.latest()
                    && page.id().tick == game.runtime.tick()
                {
                    // A page holds what its pictures draw, and a game can draw nothing that has a place.
                    let showing = game.standing(&page).showing(whole.alpha(), None);
                    if let Some(stood) = showing.place::<crate::$transform>(handle, entity) {
                        return Ok(stood.pose);
                    }
                }
                // This reads the committed world, which can be ahead of the last page.
                let showing = game.committed().showing(1.0, None);
                let stood = showing.place::<crate::$transform>(handle, entity);
                Ok(stood.expect(live).pose)
            }
        }
    };
}

shown_pose!(Pose2d, Transform2d);
shown_pose!(Pose3d, Transform3d);
