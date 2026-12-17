//! Sense pass execution for 3D and 2D levels: parallel pre-filtering and custom senses,
//! deterministic round-robin line-of-sight ray allowance, parallel raycasting, hearing, and
//! memory renewal/ageing.

use thrum_core::{
    profile::{Digest, Number, StateDecode, StateDecodeError, StateEncode, StateReader, Vector},
    sim::Executor,
};
use thrum_sim2d::{
    CircleIndex, CircleMotion, FixedCollision as Fixed2d, Shape as Shape2d, sweep_circle_shape,
};
use thrum_sim3d::{ColliderIndex, FixedHit, FixedLevel, RayHit, RayMode, Vector3};

use crate::{
    Cadence, Choice, DormantGrid, Entity, Neighbour, NpcError, Tier, TierConfig, TierCounts,
    TierEvent, TierState, TierTick, WakeReason,
    plane::P,
    senses::{Memory, Noise, PerceptNote, SenseKind, Senses},
    unit,
};

/// Read-only callback resolving a [`Neighbour`] entry into `(entity, position, layer_mask)` for
/// 3D proximity sensing.
pub type NeighbourResolver3d<'a> = dyn Fn(Neighbour) -> Option<(Entity, Vector3, u64)> + Sync + 'a;

/// Read-only callback resolving a [`Neighbour`] entry into `(entity, position, layer_mask)` for
/// 2D proximity sensing.
pub type NeighbourResolver2d<'a> = dyn Fn(Neighbour) -> Option<(Entity, Vector, u64)> + Sync + 'a;

/// Read-only callback for a game's custom sense: given `(custom_kind, observer, target)`, returns
/// a percept strength in `[0, 1]` or `None` when not sensed.
pub type CustomSenseTest<'a> = dyn Fn(u16, Entity, Entity) -> Option<Number> + Sync + 'a;

/// World state of the sense pass: the round-robin ray-allowance cursor.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SenseState {
    ray_cursor_observer: u32,
    ray_cursor_target: u32,
}

impl SenseState {
    /// Fresh sense state with the round-robin cursor at the start of entity order.
    pub const fn new() -> Self {
        Self {
            ray_cursor_observer: 0,
            ray_cursor_target: 0,
        }
    }
}

impl StateEncode for SenseState {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.ray_cursor_observer.encode(digest);
        self.ray_cursor_target.encode(digest);
    }
}

impl StateDecode for SenseState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let ray_cursor_observer = u32::decode(reader)?;
        let ray_cursor_target = u32::decode(reader)?;
        Ok(Self {
            ray_cursor_observer,
            ray_cursor_target,
        })
    }
}

/// Work and outcome counts from one tick of [`SensePass`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SenseCounts {
    /// Sight checks that passed range, cone and layer and needed a line-of-sight ray.
    pub sight_candidates: u64,
    /// Line-of-sight rays actually cast this tick (never exceeds the allowance).
    pub rays_cast: u64,
    /// Line-of-sight rays stopped by the level.
    pub rays_blocked: u64,
    /// Sight checks that waited for the ray allowance this tick.
    pub rays_deferred: u64,
    /// Sight percepts formed or renewed this tick.
    pub sight_formed: u64,
    /// Hearing percepts formed or renewed this tick.
    pub hearing_formed: u64,
    /// Told (hearsay) percepts formed or renewed from telling noises this tick.
    pub told_formed: u64,
    /// Told (hearsay) percepts refused because the hearer already held a newer or same-tick percept.
    pub told_refused: u64,
    /// Proximity percepts formed or renewed this tick.
    pub proximity_formed: u64,
    /// Custom-sense percepts formed or renewed this tick.
    pub custom_formed: u64,
    /// Existing percepts renewed this tick.
    pub renewed: u64,
    /// Percepts forgotten by ageing out this tick.
    pub forgotten: u64,
    /// Dormant characters examined in grid cells reached by noises this tick.
    pub dormant_examined: u64,
    /// Dormant characters woken by noises this tick.
    pub dormant_woken: u64,
}

/// One target that can be seen or sensed by custom senses in a 3D level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SenseTarget3d {
    /// Target entity.
    pub entity: Entity,
    /// Target position (world space).
    pub position: Vector3,
    /// Bitmask of layers this target belongs to.
    pub layer: u64,
    /// Visibility factor scaling the observer's sight range (1.0 is normal).
    pub visibility: Number,
}

/// One target that can be seen or sensed by custom senses in a 2D level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SenseTarget2d {
    /// Target entity.
    pub entity: Entity,
    /// Target position in the 2D plane.
    pub position: Vector,
    /// Bitmask of layers this target belongs to.
    pub layer: u64,
    /// Visibility factor scaling the observer's sight range (1.0 is normal).
    pub visibility: Number,
}

/// One character observing a 3D level in the sense pass.
#[derive(Clone, Copy, Debug)]
pub struct Observer3d<'a> {
    /// Character entity.
    pub entity: Entity,
    /// Eye or centre position in world space.
    pub position: Vector3,
    /// Body facing direction.
    pub facing: Vector3,
    /// Optional look direction (used for sight when `senses.sight.follow_look` is true).
    pub look: Option<Vector3>,
    /// Cadence number (typically `choice.number`, or `entity.0` when there is no choice).
    pub number: u32,
    /// Declared senses and memory settings.
    pub senses: &'a Senses,
    /// Neighbour list gathered for this character in the neighbour pass.
    pub neighbours: &'a [Neighbour],
}

/// One character observing a 2D level in the sense pass.
#[derive(Clone, Copy, Debug)]
pub struct Observer2d<'a> {
    /// Character entity.
    pub entity: Entity,
    /// Position in the 2D plane.
    pub position: Vector,
    /// Body facing direction in the 2D plane.
    pub facing: Vector,
    /// Optional look direction (used for sight when `senses.sight.follow_look` is true).
    pub look: Option<Vector>,
    /// Cadence number (typically `choice.number`, or `entity.0` when there is no choice).
    pub number: u32,
    /// Declared senses and memory settings.
    pub senses: &'a Senses,
    /// Neighbour list gathered for this character in the neighbour pass.
    pub neighbours: &'a [Neighbour],
}

/// Borrowed committed world view for one tick of the 3D sense pass.
pub struct SenseWorld3d<'a> {
    /// Current committed tick.
    pub tick: u64,
    /// Group think cadence, used when an observer's senses specify no interval of their own.
    pub think_cadence: Cadence,
    /// Maximum line-of-sight rays to cast this tick.
    pub ray_allowance: usize,
    /// Fixed level collision for line-of-sight rays.
    pub fixed: &'a FixedLevel,
    /// Spatial index of sense targets (slot indexes into `targets`).
    pub target_index: &'a ColliderIndex,
    /// Targets that can be seen or sensed by custom senses.
    pub targets: &'a [SenseTarget3d],
    /// Optional spatial index of observers (slot indexes into `observers`), used to gather
    /// listeners from each noise outward.
    pub observer_index: Option<&'a ColliderIndex>,
    /// Noises emitted since the last sense pass.
    pub noises: &'a [Noise],
    /// Optional resolver mapping a [`Neighbour`] to `(entity, position, layer_mask)` for proximity.
    pub resolve_neighbour: Option<&'a NeighbourResolver3d<'a>>,
    /// Optional game-provided read-only test for [`crate::CustomSense`] entries.
    pub custom_test: Option<&'a CustomSenseTest<'a>>,
}

/// Borrowed committed world view for one tick of the 2D sense pass.
pub struct SenseWorld2d<'a> {
    /// Current committed tick.
    pub tick: u64,
    /// Group think cadence, used when an observer's senses specify no interval of their own.
    pub think_cadence: Cadence,
    /// Maximum line-of-sight rays to cast this tick.
    pub ray_allowance: usize,
    /// Fixed collision index for 2D line-of-sight rays.
    pub fixed: &'a Fixed2d,
    /// Fixed shapes corresponding to `fixed`'s indices.
    pub fixed_shapes: &'a [Shape2d],
    /// Spatial index of sense targets (slot indexes into `targets`).
    pub target_index: &'a CircleIndex,
    /// Targets that can be seen or sensed by custom senses.
    pub targets: &'a [SenseTarget2d],
    /// Optional spatial index of observers (slot indexes into `observers`), used to gather
    /// listeners from each noise outward.
    pub observer_index: Option<&'a CircleIndex>,
    /// Noises emitted since the last sense pass.
    pub noises: &'a [Noise],
    /// Optional resolver mapping a [`Neighbour`] to `(entity, position, layer_mask)` for proximity.
    pub resolve_neighbour: Option<&'a NeighbourResolver2d<'a>>,
    /// Optional game-provided read-only test for [`crate::CustomSense`] entries.
    pub custom_test: Option<&'a CustomSenseTest<'a>>,
}

#[derive(Clone, Copy, Debug)]
struct RayCandidate {
    observer_idx: usize,
    observer_entity: Entity,
    target_entity: Entity,
    origin: Vector3,
    target_pos: Vector3,
    blocking_layers: u64,
    strength: Number,
    blocked: bool,
}

#[derive(Default)]
struct ObserverScratch {
    observer_idx: usize,
    ran: bool,
    sight_ran: bool,
    found3: Vec<thrum_sim3d::Neighbor>,
    found2: Vec<(Number, u32)>,
    ray_candidates: Vec<RayCandidate>,
    immediate_sight: Vec<(Entity, Vector3, Number)>,
    proximity_hits: Vec<(Entity, Vector3, Number)>,
    custom_hits: Vec<(u16, Entity, Vector3, Number)>,
    custom_misses: Vec<Entity>,
    error: Option<NpcError>,
}

impl ObserverScratch {
    fn clear(&mut self, observer_idx: usize) {
        self.observer_idx = observer_idx;
        self.ran = false;
        self.sight_ran = false;
        self.found3.clear();
        self.found2.clear();
        self.ray_candidates.clear();
        self.immediate_sight.clear();
        self.proximity_hits.clear();
        self.custom_hits.clear();
        self.custom_misses.clear();
        self.error = None;
    }
}

/// Reusable scratch for the sense pass.
#[derive(Default)]
pub struct SensePass {
    rows: Vec<ObserverScratch>,
    all_candidates: Vec<RayCandidate>,
    selected_rays: Vec<RayCandidate>,
    deferred_pairs: Vec<(usize, Entity)>,
    ray_hits_3d: Vec<Vec<FixedHit<RayHit>>>,
    hearing_found3: Vec<thrum_sim3d::Neighbor>,
    hearing_found2: Vec<(Number, u32)>,
    hearing_hits: Vec<Vec<PerceptNote>>,
    told_hits: Vec<Vec<PerceptNote>>,
    sensed_this_tick: Vec<Entity>,
    dormant_query_buf: Vec<Entity>,
}

fn to_3d(v: Vector) -> Vector3 {
    Vector3::new(v.x, Number::ZERO, v.y)
}

fn to_2d(v: Vector3) -> Vector {
    Vector { x: v.x, y: v.z }
}

fn strength_linear(dist: Number, max_range: Number) -> Number {
    if max_range <= Number::ZERO {
        return Number::ONE;
    }
    (Number::ONE - dist / max_range).clamp(Number::ZERO, Number::ONE)
}

impl SensePass {
    /// Fresh sense pass with empty scratch buffers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Run one tick of the sense pass on a 3D level.
    ///
    /// # Errors
    /// Refuses invalid sense declarations, invalid noises, mismatched slice lengths, or a refused
    /// spatial query.
    pub fn step_3d(
        &mut self,
        world: &SenseWorld3d<'_>,
        state: &mut SenseState,
        observers: &[Observer3d<'_>],
        memories: &mut [Memory],
        choices: &mut [Option<&mut Choice>],
        executor: Executor,
    ) -> Result<SenseCounts, NpcError> {
        validate_inputs(
            observers.len(),
            memories.len(),
            choices.len(),
            observers.iter().map(|o| o.senses),
            world.noises,
        )?;
        let max_vis = world
            .targets
            .iter()
            .map(|t| t.visibility)
            .filter(|v| v.is_finite() && *v > Number::ZERO)
            .fold(Number::ONE, Number::max);

        self.prepare_rows(observers.len());
        executor.for_each_query_row(&mut self.rows, |row| {
            let obs = &observers[row.observer_idx];
            eval_observer_3d(row, obs, world, max_vis, None);
        });
        self.check_row_errors()?;

        let counts_ray = self.schedule_rays(world.ray_allowance, state);

        // Cast selected rays in parallel.
        self.ray_hits_3d
            .resize_with(self.selected_rays.len(), Vec::new);
        let mut ray_jobs: Vec<(&mut RayCandidate, &mut Vec<FixedHit<RayHit>>)> = self
            .selected_rays
            .iter_mut()
            .zip(self.ray_hits_3d.iter_mut())
            .collect();
        executor.for_each_query_row(&mut ray_jobs, |(cand, hits)| {
            hits.clear();
            let motion = cand.target_pos - cand.origin;
            match world.fixed.ray(
                cand.origin,
                motion,
                cand.blocking_layers,
                RayMode::First,
                hits,
            ) {
                Ok(_) => {
                    cand.blocked = !hits.is_empty();
                }
                Err(_) => {
                    cand.blocked = true;
                }
            }
        });

        // Hearing: query observer index or scan observers.
        self.gather_hearing_3d(
            world.tick,
            world.observer_index,
            world.noises,
            observers,
            None,
        )?;

        Ok(self.apply_results(
            world.tick,
            counts_ray,
            observers.len(),
            |i| observers[i].senses,
            memories,
            choices,
        ))
    }

    /// Run one tick of the 3D sense pass under simulation level of detail.
    ///
    /// Dormant observers never run sight, proximity or custom senses and claim no rays. Reduced
    /// and Far observers run at their tier's sense interval. Noises query `dormant_grid` to wake
    /// only Dormant characters in reached grid cells whose senses mark that noise kind as waking.
    ///
    /// # Errors
    /// Refuses invalid sense declarations, invalid noises, mismatched slice lengths, or a refused
    /// spatial query.
    pub fn step_3d_tiered(
        &mut self,
        world: &SenseWorld3d<'_>,
        state: &mut SenseState,
        observers: &[Observer3d<'_>],
        io: (&mut [Memory], &mut [Option<&mut Choice>]),
        tiered: (&mut [TierState], &TierConfig, &DormantGrid, TierTick<'_>),
        out: (&mut Vec<TierEvent>, &mut TierCounts),
        executor: Executor,
    ) -> Result<SenseCounts, NpcError> {
        let (memories, choices) = io;
        let (tier_states, tier_config, dormant_grid, time) = tiered;
        let (wake_events, tier_counts) = out;
        if tier_states.len() != observers.len() {
            return Err(NpcError::Tiers);
        }
        validate_inputs(
            observers.len(),
            memories.len(),
            choices.len(),
            observers.iter().map(|o| o.senses),
            world.noises,
        )?;
        let pre_tiers: Vec<Tier> = tier_states.iter().map(TierState::tier).collect();
        let max_vis = world
            .targets
            .iter()
            .map(|t| t.visibility)
            .filter(|v| v.is_finite() && *v > Number::ZERO)
            .fold(Number::ONE, Number::max);

        self.prepare_rows(observers.len());
        executor.for_each_query_row(&mut self.rows, |row| {
            let obs = &observers[row.observer_idx];
            let tier = pre_tiers[row.observer_idx];
            eval_observer_3d(row, obs, world, max_vis, Some((tier_config, tier)));
        });
        self.check_row_errors()?;

        for (row, &tier) in self.rows.iter().zip(&pre_tiers) {
            if row.ran {
                tier_counts.senses[tier.index()] += 1;
            }
        }

        let counts_ray = self.schedule_rays(world.ray_allowance, state);

        self.ray_hits_3d
            .resize_with(self.selected_rays.len(), Vec::new);
        let mut ray_jobs: Vec<(&mut RayCandidate, &mut Vec<FixedHit<RayHit>>)> = self
            .selected_rays
            .iter_mut()
            .zip(self.ray_hits_3d.iter_mut())
            .collect();
        executor.for_each_query_row(&mut ray_jobs, |(cand, hits)| {
            hits.clear();
            let motion = cand.target_pos - cand.origin;
            match world.fixed.ray(
                cand.origin,
                motion,
                cand.blocking_layers,
                RayMode::First,
                hits,
            ) {
                Ok(_) => {
                    cand.blocked = !hits.is_empty();
                }
                Err(_) => {
                    cand.blocked = true;
                }
            }
        });

        self.gather_hearing_3d(
            world.tick,
            world.observer_index,
            world.noises,
            observers,
            Some(&pre_tiers),
        )?;

        let mut counts = self.apply_results(
            world.tick,
            counts_ray,
            observers.len(),
            |i| observers[i].senses,
            memories,
            choices,
        );

        let (examined, woken) = self.wake_dormant_by_noises(
            world.noises,
            dormant_grid,
            observers.len(),
            |i| {
                (
                    observers[i].entity,
                    observers[i].position,
                    observers[i].senses,
                )
            },
            (tier_states, tier_config, time),
            (memories, choices, wake_events),
        );
        counts.dormant_examined = examined;
        counts.dormant_woken = woken;
        Ok(counts)
    }

    /// Run one tick of the sense pass on a 2D level.
    ///
    /// # Errors
    /// Refuses invalid sense declarations, invalid noises, mismatched slice lengths, or a refused
    /// spatial query.
    pub fn step_2d(
        &mut self,
        world: &SenseWorld2d<'_>,
        state: &mut SenseState,
        observers: &[Observer2d<'_>],
        memories: &mut [Memory],
        choices: &mut [Option<&mut Choice>],
        executor: Executor,
    ) -> Result<SenseCounts, NpcError> {
        validate_inputs(
            observers.len(),
            memories.len(),
            choices.len(),
            observers.iter().map(|o| o.senses),
            world.noises,
        )?;
        let max_vis = world
            .targets
            .iter()
            .map(|t| t.visibility)
            .filter(|v| v.is_finite() && *v > Number::ZERO)
            .fold(Number::ONE, Number::max);

        self.prepare_rows(observers.len());
        executor.for_each_query_row(&mut self.rows, |row| {
            let obs = &observers[row.observer_idx];
            eval_observer_2d(row, obs, world, max_vis, None);
        });
        self.check_row_errors()?;

        let counts_ray = self.schedule_rays(world.ray_allowance, state);

        // Cast selected 2D rays in parallel using SIM-2D's fixed collision + zero-radius sweep.
        executor.for_each_query_row(&mut self.selected_rays, |cand| {
            if cand.blocking_layers == 0 {
                cand.blocked = false;
                return;
            }
            let from = to_2d(cand.origin);
            let to = to_2d(cand.target_pos);
            let min = Vector {
                x: from.x.min(to.x),
                y: from.y.min(to.y),
            };
            let max = Vector {
                x: from.x.max(to.x),
                y: from.y.max(to.y),
            };
            let motion = CircleMotion {
                from,
                to,
                radius: Number::ZERO,
            };
            let mut blocked = false;
            world.fixed.visit(min, max, |shape_idx| {
                if !blocked
                    && let Some(&shape) = world.fixed_shapes.get(shape_idx)
                    && matches!(
                        sweep_circle_shape(
                            motion,
                            shape,
                            Vector {
                                x: Number::ZERO,
                                y: Number::ZERO,
                            },
                        ),
                        Ok(Some(_))
                    )
                {
                    blocked = true;
                }
            });
            cand.blocked = blocked;
        });

        // Hearing: query observer index or scan observers.
        self.gather_hearing_2d(
            world.tick,
            world.observer_index,
            world.noises,
            observers,
            None,
        )?;

        Ok(self.apply_results(
            world.tick,
            counts_ray,
            observers.len(),
            |i| observers[i].senses,
            memories,
            choices,
        ))
    }

    /// Run one tick of the 2D sense pass under simulation level of detail.
    ///
    /// # Errors
    /// Refuses invalid sense declarations, invalid noises, mismatched slice lengths, or a refused
    /// spatial query.
    pub fn step_2d_tiered(
        &mut self,
        world: &SenseWorld2d<'_>,
        state: &mut SenseState,
        observers: &[Observer2d<'_>],
        io: (&mut [Memory], &mut [Option<&mut Choice>]),
        tiered: (&mut [TierState], &TierConfig, &DormantGrid, TierTick<'_>),
        out: (&mut Vec<TierEvent>, &mut TierCounts),
        executor: Executor,
    ) -> Result<SenseCounts, NpcError> {
        let (memories, choices) = io;
        let (tier_states, tier_config, dormant_grid, time) = tiered;
        let (wake_events, tier_counts) = out;
        if tier_states.len() != observers.len() {
            return Err(NpcError::Tiers);
        }
        validate_inputs(
            observers.len(),
            memories.len(),
            choices.len(),
            observers.iter().map(|o| o.senses),
            world.noises,
        )?;
        let pre_tiers: Vec<Tier> = tier_states.iter().map(TierState::tier).collect();
        let max_vis = world
            .targets
            .iter()
            .map(|t| t.visibility)
            .filter(|v| v.is_finite() && *v > Number::ZERO)
            .fold(Number::ONE, Number::max);

        self.prepare_rows(observers.len());
        executor.for_each_query_row(&mut self.rows, |row| {
            let obs = &observers[row.observer_idx];
            let tier = pre_tiers[row.observer_idx];
            eval_observer_2d(row, obs, world, max_vis, Some((tier_config, tier)));
        });
        self.check_row_errors()?;

        for (row, &tier) in self.rows.iter().zip(&pre_tiers) {
            if row.ran {
                tier_counts.senses[tier.index()] += 1;
            }
        }

        let counts_ray = self.schedule_rays(world.ray_allowance, state);

        executor.for_each_query_row(&mut self.selected_rays, |cand| {
            if cand.blocking_layers == 0 {
                cand.blocked = false;
                return;
            }
            let from = to_2d(cand.origin);
            let to = to_2d(cand.target_pos);
            let min = Vector {
                x: from.x.min(to.x),
                y: from.y.min(to.y),
            };
            let max = Vector {
                x: from.x.max(to.x),
                y: from.y.max(to.y),
            };
            let motion = CircleMotion {
                from,
                to,
                radius: Number::ZERO,
            };
            let mut blocked = false;
            world.fixed.visit(min, max, |shape_idx| {
                if !blocked
                    && let Some(&shape) = world.fixed_shapes.get(shape_idx)
                    && matches!(
                        sweep_circle_shape(
                            motion,
                            shape,
                            Vector {
                                x: Number::ZERO,
                                y: Number::ZERO,
                            },
                        ),
                        Ok(Some(_))
                    )
                {
                    blocked = true;
                }
            });
            cand.blocked = blocked;
        });

        self.gather_hearing_2d(
            world.tick,
            world.observer_index,
            world.noises,
            observers,
            Some(&pre_tiers),
        )?;

        let mut counts = self.apply_results(
            world.tick,
            counts_ray,
            observers.len(),
            |i| observers[i].senses,
            memories,
            choices,
        );

        let (examined, woken) = self.wake_dormant_by_noises(
            world.noises,
            dormant_grid,
            observers.len(),
            |i| {
                (
                    observers[i].entity,
                    to_3d(observers[i].position),
                    observers[i].senses,
                )
            },
            (tier_states, tier_config, time),
            (memories, choices, wake_events),
        );
        counts.dormant_examined = examined;
        counts.dormant_woken = woken;
        Ok(counts)
    }

    fn wake_dormant_by_noises<'a>(
        &mut self,
        noises: &[Noise],
        dormant_grid: &DormantGrid,
        observer_count: usize,
        obs_info: impl Fn(usize) -> (Entity, Vector3, &'a Senses),
        tiered: (&mut [TierState], &TierConfig, TierTick<'_>),
        io: (
            &mut [Memory],
            &mut [Option<&mut Choice>],
            &mut Vec<TierEvent>,
        ),
    ) -> (u64, u64) {
        let (tier_states, tier_config, time) = tiered;
        let (memories, choices, wake_events) = io;
        let tick = time.tick;
        if noises.is_empty() || dormant_grid.is_empty() || observer_count == 0 {
            return (0, 0);
        }
        // Build sorted (Entity, observer_idx) lookup once for O(log N) resolution.
        let mut by_entity: Vec<(Entity, usize)> =
            (0..observer_count).map(|i| (obs_info(i).0, i)).collect();
        by_entity.sort_unstable_by_key(|&(e, _)| e);

        let mut total_examined: u64 = 0;
        let mut total_woken: u64 = 0;

        for noise in noises {
            let examined = dormant_grid.within_radius(
                noise.position,
                noise.radius,
                &mut self.dormant_query_buf,
            );
            total_examined += examined;
            for &entity in &self.dormant_query_buf {
                if noise.maker == Some(entity) {
                    continue;
                }
                let Ok(pos_idx) = by_entity.binary_search_by_key(&entity, |&(e, _)| e) else {
                    continue;
                };
                let obs_idx = by_entity[pos_idx].1;
                let (_, fallback_pos, senses) = obs_info(obs_idx);
                let Some(entry) = senses.hearing_entry(noise.kind) else {
                    continue;
                };
                if !entry.wakes_dormant {
                    continue;
                }
                if tier_states[obs_idx].tier() != Tier::Dormant {
                    continue;
                }
                if let Some(ev) = tier_states[obs_idx].wake_now(
                    entity,
                    WakeReason::Noise,
                    time,
                    tier_config,
                    fallback_pos,
                    choices[obs_idx].as_deref_mut(),
                ) {
                    wake_events.push(ev);
                    total_woken += 1;
                    let dist = (fallback_pos - noise.position).length();
                    let strength = strength_linear(dist, noise.radius);
                    memories[obs_idx].note(
                        PerceptNote {
                            subject: noise.maker,
                            place: noise.position,
                            tick,
                            sense: SenseKind::Noise(noise.kind),
                            strength,
                            think_now: entry.think_now,
                        },
                        &senses.memory,
                        choices[obs_idx].as_deref_mut(),
                    );
                }
            }
        }
        (total_examined, total_woken)
    }

    fn prepare_rows(&mut self, count: usize) {
        self.rows.resize_with(count, ObserverScratch::default);
        for (i, row) in self.rows.iter_mut().enumerate() {
            row.clear(i);
        }
        self.hearing_hits.resize_with(count, Vec::new);
        for h in &mut self.hearing_hits {
            h.clear();
        }
        self.told_hits.resize_with(count, Vec::new);
        for t in &mut self.told_hits {
            t.clear();
        }
    }

    fn check_row_errors(&self) -> Result<(), NpcError> {
        for row in &self.rows {
            if let Some(error) = row.error {
                return Err(error);
            }
        }
        Ok(())
    }

    /// Collect all ray candidates in deterministic `(observer_entity, target_entity)` order,
    /// select up to `ray_allowance` round-robin starting from `state`'s cursor, and advance the
    /// cursor.
    fn schedule_rays(&mut self, ray_allowance: usize, state: &mut SenseState) -> (u64, u64, u64) {
        self.all_candidates.clear();
        for row in &self.rows {
            self.all_candidates
                .extend(row.ray_candidates.iter().copied());
        }
        self.all_candidates
            .sort_unstable_by_key(|c| (c.observer_entity, c.target_entity));

        self.selected_rays.clear();
        self.deferred_pairs.clear();

        let total = self.all_candidates.len();
        if total == 0 {
            return (0, 0, 0);
        }

        let start_key = (
            Entity(state.ray_cursor_observer),
            Entity(state.ray_cursor_target),
        );
        let start_idx = self
            .all_candidates
            .iter()
            .position(|c| (c.observer_entity, c.target_entity) >= start_key)
            .unwrap_or(0);

        let take = ray_allowance.min(total);
        for offset in 0..total {
            let idx = (start_idx + offset) % total;
            let cand = self.all_candidates[idx];
            if offset < take {
                self.selected_rays.push(cand);
            } else {
                self.deferred_pairs
                    .push((cand.observer_idx, cand.target_entity));
            }
        }

        if let Some(last) = self.selected_rays.last() {
            if last.target_entity.0 == u32::MAX {
                state.ray_cursor_observer = last.observer_entity.0.wrapping_add(1);
                state.ray_cursor_target = 0;
            } else {
                state.ray_cursor_observer = last.observer_entity.0;
                state.ray_cursor_target = last.target_entity.0 + 1;
            }
        }

        (
            total as u64,
            self.selected_rays.len() as u64,
            self.deferred_pairs.len() as u64,
        )
    }

    fn gather_hearing_3d(
        &mut self,
        tick: u64,
        observer_index: Option<&ColliderIndex>,
        noises: &[Noise],
        observers: &[Observer3d<'_>],
        tiers: Option<&[Tier]>,
    ) -> Result<(), NpcError> {
        if noises.is_empty() || observers.is_empty() {
            return Ok(());
        }
        for noise in noises {
            if let Some(index) = observer_index {
                self.hearing_found3.clear();
                index
                    .nearest(
                        noise.position,
                        noise.radius,
                        observers.len(),
                        None,
                        &mut self.hearing_found3,
                    )
                    .map_err(NpcError::Member)?;
                self.hearing_found3.sort_unstable_by_key(|n| n.slot);
                for found in &self.hearing_found3 {
                    let obs_idx = found.slot as usize;
                    if tiers.is_some_and(|t| t[obs_idx] == Tier::Dormant) {
                        continue;
                    }
                    let Some(obs) = observers.get(obs_idx) else {
                        continue;
                    };
                    if noise.maker == Some(obs.entity) {
                        continue;
                    }
                    let Some(entry) = obs.senses.hearing_entry(noise.kind) else {
                        continue;
                    };
                    let dist = found.distance_squared.sqrt();
                    if dist <= noise.radius {
                        let strength = strength_linear(dist, noise.radius);
                        self.hearing_hits[obs_idx].push(PerceptNote {
                            subject: noise.maker,
                            place: noise.position,
                            tick,
                            sense: SenseKind::Noise(noise.kind),
                            strength,
                            think_now: entry.think_now,
                        });
                        if let Some(told) = noise.telling
                            && told.subject != Some(obs.entity)
                        {
                            self.told_hits[obs_idx].push(PerceptNote {
                                subject: told.subject,
                                place: told.place,
                                tick: told.tick,
                                sense: SenseKind::Noise(noise.kind),
                                strength,
                                think_now: entry.think_now,
                            });
                        }
                    }
                }
            } else {
                for (obs_idx, obs) in observers.iter().enumerate() {
                    if tiers.is_some_and(|t| t[obs_idx] == Tier::Dormant) {
                        continue;
                    }
                    if noise.maker == Some(obs.entity) {
                        continue;
                    }
                    let Some(entry) = obs.senses.hearing_entry(noise.kind) else {
                        continue;
                    };
                    let dist = (obs.position - noise.position).length();
                    if dist <= noise.radius {
                        let strength = strength_linear(dist, noise.radius);
                        self.hearing_hits[obs_idx].push(PerceptNote {
                            subject: noise.maker,
                            place: noise.position,
                            tick,
                            sense: SenseKind::Noise(noise.kind),
                            strength,
                            think_now: entry.think_now,
                        });
                        if let Some(told) = noise.telling
                            && told.subject != Some(obs.entity)
                        {
                            self.told_hits[obs_idx].push(PerceptNote {
                                subject: told.subject,
                                place: told.place,
                                tick: told.tick,
                                sense: SenseKind::Noise(noise.kind),
                                strength,
                                think_now: entry.think_now,
                            });
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn gather_hearing_2d(
        &mut self,
        tick: u64,
        observer_index: Option<&CircleIndex>,
        noises: &[Noise],
        observers: &[Observer2d<'_>],
        tiers: Option<&[Tier]>,
    ) -> Result<(), NpcError> {
        if noises.is_empty() || observers.is_empty() {
            return Ok(());
        }
        for noise in noises {
            let noise_2d = to_2d(noise.position);
            if let Some(index) = observer_index {
                self.hearing_found2.clear();
                index
                    .nearest(
                        noise_2d,
                        noise.radius,
                        observers.len(),
                        &mut self.hearing_found2,
                    )
                    .map_err(NpcError::Member2d)?;
                self.hearing_found2.sort_unstable_by_key(|&(_, slot)| slot);
                for &(dist_sq, slot) in &self.hearing_found2 {
                    let obs_idx = slot as usize;
                    if tiers.is_some_and(|t| t[obs_idx] == Tier::Dormant) {
                        continue;
                    }
                    let Some(obs) = observers.get(obs_idx) else {
                        continue;
                    };
                    if noise.maker == Some(obs.entity) {
                        continue;
                    }
                    let Some(entry) = obs.senses.hearing_entry(noise.kind) else {
                        continue;
                    };
                    let dist = dist_sq.sqrt();
                    if dist <= noise.radius {
                        let strength = strength_linear(dist, noise.radius);
                        self.hearing_hits[obs_idx].push(PerceptNote {
                            subject: noise.maker,
                            place: noise.position,
                            tick,
                            sense: SenseKind::Noise(noise.kind),
                            strength,
                            think_now: entry.think_now,
                        });
                        if let Some(told) = noise.telling
                            && told.subject != Some(obs.entity)
                        {
                            self.told_hits[obs_idx].push(PerceptNote {
                                subject: told.subject,
                                place: told.place,
                                tick: told.tick,
                                sense: SenseKind::Noise(noise.kind),
                                strength,
                                think_now: entry.think_now,
                            });
                        }
                    }
                }
            } else {
                for (obs_idx, obs) in observers.iter().enumerate() {
                    if tiers.is_some_and(|t| t[obs_idx] == Tier::Dormant) {
                        continue;
                    }
                    if noise.maker == Some(obs.entity) {
                        continue;
                    }
                    let Some(entry) = obs.senses.hearing_entry(noise.kind) else {
                        continue;
                    };
                    let dist = (P::from(obs.position) - P::from(noise_2d)).length();
                    if dist <= noise.radius {
                        let strength = strength_linear(dist, noise.radius);
                        self.hearing_hits[obs_idx].push(PerceptNote {
                            subject: noise.maker,
                            place: noise.position,
                            tick,
                            sense: SenseKind::Noise(noise.kind),
                            strength,
                            think_now: entry.think_now,
                        });
                        if let Some(told) = noise.telling
                            && told.subject != Some(obs.entity)
                        {
                            self.told_hits[obs_idx].push(PerceptNote {
                                subject: told.subject,
                                place: told.place,
                                tick: told.tick,
                                sense: SenseKind::Noise(noise.kind),
                                strength,
                                think_now: entry.think_now,
                            });
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn apply_results<'a>(
        &mut self,
        tick: u64,
        (sight_candidates, rays_cast, rays_deferred): (u64, u64, u64),
        observer_count: usize,
        senses_of: impl Fn(usize) -> &'a Senses,
        memories: &mut [Memory],
        choices: &mut [Option<&mut Choice>],
    ) -> SenseCounts {
        let mut counts = SenseCounts {
            sight_candidates,
            rays_cast,
            rays_blocked: self.selected_rays.iter().filter(|c| c.blocked).count() as u64,
            rays_deferred,
            ..SenseCounts::default()
        };

        // Sort selected rays by (observer_idx, target_entity) so each observer receives its hits
        // in deterministic entity order.
        self.selected_rays
            .sort_unstable_by_key(|c| (c.observer_idx, c.target_entity));
        self.deferred_pairs.sort_unstable();

        let mut ray_cursor = 0;
        let mut defer_cursor = 0;

        for obs_idx in 0..observer_count {
            let senses = senses_of(obs_idx);
            let memory = &mut memories[obs_idx];
            let mut choice = if choices.is_empty() {
                None
            } else {
                choices[obs_idx].as_deref_mut()
            };

            self.sensed_this_tick.clear();

            // 1. Hearing
            for &note in &self.hearing_hits[obs_idx] {
                let (_, renewed) = memory.note_inner(note, &senses.memory, choice.as_deref_mut());
                counts.hearing_formed += 1;
                if renewed {
                    counts.renewed += 1;
                }
                if let Some(subject) = note.subject {
                    self.sensed_this_tick.push(subject);
                }
            }

            // 1b. Told (hearsay) percepts carried by telling noises
            for &note in &self.told_hits[obs_idx] {
                let (id, renewed, refused) =
                    memory.note_told(note, &senses.memory, choice.as_deref_mut());
                if refused {
                    counts.told_refused += 1;
                } else if id.is_some() {
                    counts.told_formed += 1;
                    if renewed {
                        counts.renewed += 1;
                    }
                }
            }

            // 2. Proximity
            for &(entity, place, strength) in &self.rows[obs_idx].proximity_hits {
                let note = PerceptNote {
                    subject: Some(entity),
                    place,
                    tick,
                    sense: SenseKind::Proximity,
                    strength,
                    think_now: None,
                };
                let (_, renewed) = memory.note_inner(note, &senses.memory, choice.as_deref_mut());
                counts.proximity_formed += 1;
                if renewed {
                    counts.renewed += 1;
                }
                self.sensed_this_tick.push(entity);
            }

            // 3. Custom senses
            for &(kind, entity, place, strength) in &self.rows[obs_idx].custom_hits {
                let note = PerceptNote {
                    subject: Some(entity),
                    place,
                    tick,
                    sense: SenseKind::Custom(kind),
                    strength,
                    think_now: None,
                };
                let (_, renewed) = memory.note_inner(note, &senses.memory, choice.as_deref_mut());
                counts.custom_formed += 1;
                if renewed {
                    counts.renewed += 1;
                }
                self.sensed_this_tick.push(entity);
            }

            // 4. Sight (immediate distance-0 hits + unblocked rays)
            for &(entity, place, strength) in &self.rows[obs_idx].immediate_sight {
                let note = PerceptNote {
                    subject: Some(entity),
                    place,
                    tick,
                    sense: SenseKind::Sight,
                    strength,
                    think_now: None,
                };
                let (_, renewed) = memory.note_inner(note, &senses.memory, choice.as_deref_mut());
                counts.sight_formed += 1;
                if renewed {
                    counts.renewed += 1;
                }
                self.sensed_this_tick.push(entity);
            }

            while ray_cursor < self.selected_rays.len()
                && self.selected_rays[ray_cursor].observer_idx == obs_idx
            {
                let cand = self.selected_rays[ray_cursor];
                ray_cursor += 1;
                if !cand.blocked {
                    let note = PerceptNote {
                        subject: Some(cand.target_entity),
                        place: cand.target_pos,
                        tick,
                        sense: SenseKind::Sight,
                        strength: cand.strength,
                        think_now: None,
                    };
                    let (_, renewed) =
                        memory.note_inner(note, &senses.memory, choice.as_deref_mut());
                    counts.sight_formed += 1;
                    if renewed {
                        counts.renewed += 1;
                    }
                    self.sensed_this_tick.push(cand.target_entity);
                }
            }

            // Collect deferred subjects for this observer.
            let defer_start = defer_cursor;
            while defer_cursor < self.deferred_pairs.len()
                && self.deferred_pairs[defer_cursor].0 == obs_idx
            {
                defer_cursor += 1;
            }
            let deferred = &self.deferred_pairs[defer_start..defer_cursor];

            // Mark held percepts as not sensed when a test was actually made and did not sense
            // them:
            // - if sight ran this tick, any subject not sensed this tick and not deferred by the
            //   ray allowance was evaluated by sight and not seen;
            // - any subject explicitly tested by a custom sense that returned None (and not sensed
            //   by another sense this tick) was tested and not sensed.
            if self.rows[obs_idx].sight_ran {
                let mut to_mark = Vec::new();
                for percept in memory.percepts() {
                    if let Some(subject) = percept.subject
                        && !self.sensed_this_tick.contains(&subject)
                        && !deferred.iter().any(|&(_, d)| d == subject)
                    {
                        to_mark.push(subject);
                    }
                }
                for subject in to_mark {
                    memory.mark_not_sensed(subject);
                }
            }

            for &missed in &self.rows[obs_idx].custom_misses {
                if !self.sensed_this_tick.contains(&missed) {
                    memory.mark_not_sensed(missed);
                }
            }

            // 5. Age out expired percepts.
            counts.forgotten += memory.age_out(tick, &senses.memory) as u64;
        }

        counts
    }
}

fn validate_inputs<'a>(
    observers: usize,
    memories: usize,
    choices: usize,
    senses: impl Iterator<Item = &'a Senses>,
    noises: &[Noise],
) -> Result<(), NpcError> {
    if observers != memories || (choices != 0 && choices != observers) {
        return Err(NpcError::Senses);
    }
    for s in senses {
        s.validate()?;
    }
    for noise in noises {
        noise.validate()?;
    }
    Ok(())
}

fn eval_observer_3d(
    row: &mut ObserverScratch,
    obs: &Observer3d<'_>,
    world: &SenseWorld3d<'_>,
    max_vis: Number,
    tiered: Option<(&TierConfig, Tier)>,
) {
    let base_cadence = obs.senses.interval.unwrap_or(world.think_cadence);
    let cadence = match tiered {
        None => base_cadence,
        Some((cfg, tier)) => match cfg.sense_cadence(tier, base_cadence) {
            Some(c) => c,
            None => return,
        },
    };
    if !cadence.turn(obs.number, world.tick) {
        return;
    }
    row.ran = true;

    // Proximity over the character's neighbour list.
    if let (Some(prox), Some(resolve)) = (obs.senses.proximity, world.resolve_neighbour) {
        for &neighbour in obs.neighbours {
            let Some((entity, pos, layer)) = resolve(neighbour) else {
                continue;
            };
            if entity == obs.entity || (layer & prox.layers) == 0 {
                continue;
            }
            let dist = neighbour.distance_squared.sqrt();
            if dist <= prox.radius {
                row.proximity_hits
                    .push((entity, pos, strength_linear(dist, prox.radius)));
            }
        }
    }

    // Gather targets from the index once if sight or custom senses are active.
    let sight_query_range = obs.senses.sight.map_or(Number::ZERO, |s| s.range * max_vis);
    let custom_query_range = obs
        .senses
        .custom
        .iter()
        .map(|c| c.range)
        .fold(Number::ZERO, Number::max);
    let max_range = sight_query_range.max(custom_query_range);

    if obs.senses.sight.is_some() {
        row.sight_ran = true;
    }

    if (obs.senses.sight.is_some() || !obs.senses.custom.is_empty()) && !world.targets.is_empty() {
        if let Err(err) = world.target_index.nearest(
            obs.position,
            max_range,
            world.targets.len(),
            None,
            &mut row.found3,
        ) {
            row.error = Some(NpcError::Member(err));
            return;
        }
        row.found3.sort_unstable_by_key(|n| {
            world
                .targets
                .get(n.slot as usize)
                .map_or(Entity(u32::MAX), |t| t.entity)
        });

        // Sight pre-filter: layer, visibility-scaled range, cone.
        if let Some(sight) = obs.senses.sight {
            let cone_dir = if sight.follow_look {
                obs.look.and_then(unit).or_else(|| unit(obs.facing))
            } else {
                unit(obs.facing)
            };
            if let Some(cone_dir) = cone_dir {
                for found in &row.found3 {
                    let Some(target) = world.targets.get(found.slot as usize) else {
                        continue;
                    };
                    if target.entity == obs.entity || (target.layer & sight.target_layers) == 0 {
                        continue;
                    }
                    if !target.visibility.is_finite() || target.visibility <= Number::ZERO {
                        continue;
                    }
                    let scaled_range = sight.range * target.visibility;
                    if scaled_range <= Number::ZERO {
                        continue;
                    }
                    let delta = target.position - obs.position;
                    let dist = delta.length();
                    if dist > scaled_range {
                        continue;
                    }
                    let strength = strength_linear(dist, scaled_range);
                    let Some(dir) = unit(delta) else {
                        row.immediate_sight
                            .push((target.entity, target.position, Number::ONE));
                        continue;
                    };
                    if dir.dot(cone_dir) < sight.half_angle_cos {
                        continue;
                    }
                    row.ray_candidates.push(RayCandidate {
                        observer_idx: row.observer_idx,
                        observer_entity: obs.entity,
                        target_entity: target.entity,
                        origin: obs.position,
                        target_pos: target.position,
                        blocking_layers: sight.blocking_layers,
                        strength,
                        blocked: false,
                    });
                }
            }
        }

        // Custom senses: range + layer, no ray.
        if let Some(test) = world.custom_test {
            for custom in &obs.senses.custom {
                for found in &row.found3 {
                    let Some(target) = world.targets.get(found.slot as usize) else {
                        continue;
                    };
                    if target.entity == obs.entity || (target.layer & custom.layers) == 0 {
                        continue;
                    }
                    let dist = (target.position - obs.position).length();
                    if dist > custom.range {
                        continue;
                    }
                    match test(custom.kind, obs.entity, target.entity) {
                        Some(strength) => {
                            row.custom_hits.push((
                                custom.kind,
                                target.entity,
                                target.position,
                                strength.clamp(Number::ZERO, Number::ONE),
                            ));
                        }
                        None => {
                            row.custom_misses.push(target.entity);
                        }
                    }
                }
            }
        }
    }
}

fn eval_observer_2d(
    row: &mut ObserverScratch,
    obs: &Observer2d<'_>,
    world: &SenseWorld2d<'_>,
    max_vis: Number,
    tiered: Option<(&TierConfig, Tier)>,
) {
    let base_cadence = obs.senses.interval.unwrap_or(world.think_cadence);
    let cadence = match tiered {
        None => base_cadence,
        Some((cfg, tier)) => match cfg.sense_cadence(tier, base_cadence) {
            Some(c) => c,
            None => return,
        },
    };
    if !cadence.turn(obs.number, world.tick) {
        return;
    }
    row.ran = true;

    // Proximity over the character's neighbour list.
    if let (Some(prox), Some(resolve)) = (obs.senses.proximity, world.resolve_neighbour) {
        for &neighbour in obs.neighbours {
            let Some((entity, pos, layer)) = resolve(neighbour) else {
                continue;
            };
            if entity == obs.entity || (layer & prox.layers) == 0 {
                continue;
            }
            let dist = neighbour.distance_squared.sqrt();
            if dist <= prox.radius {
                row.proximity_hits
                    .push((entity, to_3d(pos), strength_linear(dist, prox.radius)));
            }
        }
    }

    let sight_query_range = obs.senses.sight.map_or(Number::ZERO, |s| s.range * max_vis);
    let custom_query_range = obs
        .senses
        .custom
        .iter()
        .map(|c| c.range)
        .fold(Number::ZERO, Number::max);
    let max_range = sight_query_range.max(custom_query_range);

    if obs.senses.sight.is_some() {
        row.sight_ran = true;
    }

    if (obs.senses.sight.is_some() || !obs.senses.custom.is_empty()) && !world.targets.is_empty() {
        if let Err(err) = world.target_index.nearest(
            obs.position,
            max_range,
            world.targets.len(),
            &mut row.found2,
        ) {
            row.error = Some(NpcError::Member2d(err));
            return;
        }
        row.found2.sort_unstable_by_key(|&(_, slot)| {
            world
                .targets
                .get(slot as usize)
                .map_or(Entity(u32::MAX), |t| t.entity)
        });

        if let Some(sight) = obs.senses.sight {
            let cone_dir = if sight.follow_look {
                obs.look
                    .and_then(|l| P::from(l).unit())
                    .or_else(|| P::from(obs.facing).unit())
            } else {
                P::from(obs.facing).unit()
            };
            if let Some(cone_dir) = cone_dir {
                for &(_, slot) in &row.found2 {
                    let Some(target) = world.targets.get(slot as usize) else {
                        continue;
                    };
                    if target.entity == obs.entity || (target.layer & sight.target_layers) == 0 {
                        continue;
                    }
                    if !target.visibility.is_finite() || target.visibility <= Number::ZERO {
                        continue;
                    }
                    let scaled_range = sight.range * target.visibility;
                    if scaled_range <= Number::ZERO {
                        continue;
                    }
                    let delta = P::from(target.position) - P::from(obs.position);
                    let dist = delta.length();
                    if dist > scaled_range {
                        continue;
                    }
                    let strength = strength_linear(dist, scaled_range);
                    let Some(dir) = delta.unit() else {
                        row.immediate_sight.push((
                            target.entity,
                            to_3d(target.position),
                            Number::ONE,
                        ));
                        continue;
                    };
                    if dir.dot(cone_dir) < sight.half_angle_cos {
                        continue;
                    }
                    row.ray_candidates.push(RayCandidate {
                        observer_idx: row.observer_idx,
                        observer_entity: obs.entity,
                        target_entity: target.entity,
                        origin: to_3d(obs.position),
                        target_pos: to_3d(target.position),
                        blocking_layers: sight.blocking_layers,
                        strength,
                        blocked: false,
                    });
                }
            }
        }

        if let Some(test) = world.custom_test {
            for custom in &obs.senses.custom {
                for &(_, slot) in &row.found2 {
                    let Some(target) = world.targets.get(slot as usize) else {
                        continue;
                    };
                    if target.entity == obs.entity || (target.layer & custom.layers) == 0 {
                        continue;
                    }
                    let dist = (P::from(target.position) - P::from(obs.position)).length();
                    if dist > custom.range {
                        continue;
                    }
                    match test(custom.kind, obs.entity, target.entity) {
                        Some(strength) => {
                            row.custom_hits.push((
                                custom.kind,
                                target.entity,
                                to_3d(target.position),
                                strength.clamp(Number::ZERO, Number::ONE),
                            ));
                        }
                        None => {
                            row.custom_misses.push(target.entity);
                        }
                    }
                }
            }
        }
    }
}
