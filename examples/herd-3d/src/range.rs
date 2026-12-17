//! The reference range (NPC WP6): 216 characters follow authored itineraries with waits across a
//! 360 × 240 level while two points of interest cross it. Each character scores options of the
//! scene's own without ever reading or branching on its tier; the engine's tiered passes control
//! cadence, neighbour caps, avoidance, and dormant itinerary evaluation.

use std::any::Any;

use thrum_core::{
    Handle, StableId, WorldEpoch,
    profile::{
        Digest, Number as N, StateDecode, StateDecodeError, StateEncode, StateReader, Vector,
    },
    sim::{
        Access, AccessKey, AccessMode, ComponentRegistry, ComponentSchemaId, Edit, EditWriter,
        Executor, GameRuntime, HistoryGame, ReadPermit, RegisteredSystem, RegisteredWorldError,
        Stage, SystemId, SystemSpec, TickGame, WorldRead, WritePermit,
    },
};
use thrum_npc::{
    AvoidRequest, AvoidSettings, AvoidancePass, Avoider, Cadence, Choice, Commitment, Curve,
    EdgeKind, EdgeList, Entity, ForceDormant, Group, Intent, Itinerary, ItineraryStop,
    ItineraryWait, Limits, Mind, NeighbourPass, OptionId, Scoring, ThinkCounter, ThinkView, Tier,
    TierConfig, TierCounts, TierEvent, TierInput, TierPass, TierState, TierTick, WakeReason,
    keep_apart, seek, steer_tiered, think_tiered,
};
use thrum_sim3d::{Collider, ColliderIndex, Shape, Vector3 as V};

use crate::{
    level::{n, v},
    rules::Body,
};

/// Characters in the reference range scene (18 × 12 grid across 360 × 240).
pub const RANGE_CHARACTERS: u32 = 216;
/// Character made dormant beside POI 0 at setup and woken by a rule on tick 30.
pub const SLEEPER_SLOT: u32 = 0;
/// Character kept awake at Reduced far beyond the outermost radius.
pub const CHIEF_SLOT: u32 = 215;

const OPT_TRAVEL: OptionId = OptionId(0);
const OPT_REST: OptionId = OptionId(1);

const TIERS_AND_STEER: SystemId = SystemId(1);
const WALK: SystemId = SystemId(2);

fn dt() -> N {
    N::ONE / n(10)
}

fn travel_speed() -> N {
    n(4)
}

fn range_limits() -> Limits {
    Limits::new(travel_speed(), n(8), N::ONE / n(2), dt()).expect("range limits")
}

pub(crate) fn range_tier_config(full_only: bool) -> TierConfig {
    let cfg = TierConfig::new(n(15), n(30), n(45), n(2))
        .expect("range tier config")
        .with_reduced(3, 3, 6)
        .expect("reduced")
        .with_far(6, 1, 12)
        .expect("far")
        .with_dormant(15, n(20))
        .expect("dormant")
        .with_wake_hold(15);
    if full_only { cfg.only_full() } else { cfg }
}

/// Authored 4-stop looping itinerary with waits around each character's home patch.
fn character_itinerary(slot: u32, home: V) -> Itinerary {
    let dx = n(8);
    let dz = n(8);
    let wait_a = 8 + u64::from(slot % 5);
    let wait_b = 10 + u64::from((slot / 5) % 5);
    let stops = vec![
        ItineraryStop::new(V::new(home.x + dx, N::ZERO, home.z)),
        ItineraryStop::with_wait(
            V::new(home.x + dx, N::ZERO, home.z + dz),
            ItineraryWait::Ticks(wait_a),
        ),
        ItineraryStop::new(V::new(home.x, N::ZERO, home.z + dz)),
        ItineraryStop::with_wait(home, ItineraryWait::Ticks(wait_b)),
    ];
    Itinerary::new(stops, travel_speed(), true).expect("character itinerary")
}

/// The rest of a character's day from the stop it is heading for: its authored loop, rotated so it
/// starts at `first_stop`. The scene gives it on each fall into Dormant, as a town gives each
/// resident the rest of her day.
fn rest_of_day(itinerary: &Itinerary, first_stop: u8) -> Itinerary {
    let mut stops = itinerary.stops.clone();
    let count = stops.len();
    stops.rotate_left(usize::from(first_stop) % count);
    Itinerary::new(stops, itinerary.speed, itinerary.looping).expect("rest of day")
}

/// An account of a looping itinerary of plain and tick-count waits, independent of `thrum-npc`:
/// the character starts at `start` heading for stop 0 and is stepped `ticks` ticks. Each tick it
/// walks `speed × dt` toward its stop and arrives when the stop is within that step (to the
/// ten-thousandth of a step `thrum-npc` allows for rounding); a wait of `w` ticks holds it there
/// for the next `w` ticks. Its place on a segment is the segment's start plus a whole count of
/// steps, so no rounding accumulates over a long segment far from the origin.
fn walk_itinerary(itinerary: &Itinerary, start: V, ticks: u64) -> V {
    let step = itinerary.speed * dt();
    let slack = step / n(10_000);
    let count = itinerary.stops.len();
    let (mut from, mut at) = (start, start);
    let (mut stop, mut taken, mut waiting) = (0_usize, 0_i32, 0_u64);
    for _ in 0..ticks {
        if waiting > 0 {
            waiting -= 1;
            if waiting == 0 {
                stop = (stop + 1) % count;
            }
            continue;
        }
        let target = itinerary.stops[stop];
        let delta = target.place - from;
        let dist = delta.length();
        if step * n(taken + 1) >= dist - slack {
            (from, at, taken) = (target.place, target.place, 0);
            match target.wait {
                ItineraryWait::None | ItineraryWait::Ticks(0) => stop = (stop + 1) % count,
                ItineraryWait::Ticks(w) => waiting = w,
                other => panic!("range itineraries use no {other:?}"),
            }
        } else {
            taken += 1;
            at = from + delta * (step * n(taken) / dist);
        }
    }
    at
}

/// The scene's record of a character's current or last Dormant spell: where and when it began and
/// which stop the rest of its day starts at. The range's witnesses step the itinerary tick by tick
/// from here, an account independent of the tier pass's own cursor.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct DormantSpell {
    pub tick: u64,
    pub position: V,
    pub first_stop: u8,
    /// Spells this character has begun, counting this one.
    pub count: u32,
}

impl StateEncode for DormantSpell {
    fn encode(&self, digest: &mut Digest<'_>) {
        self.tick.encode(digest);
        self.position.x.encode(digest);
        self.position.y.encode(digest);
        self.position.z.encode(digest);
        self.first_stop.encode(digest);
        self.count.encode(digest);
    }

    fn is_finite(&self) -> bool {
        self.position.x.is_finite() && self.position.y.is_finite() && self.position.z.is_finite()
    }
}

impl StateDecode for DormantSpell {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let tick = u64::decode(reader)?;
        let x = N::decode(reader)?;
        let y = N::decode(reader)?;
        let z = N::decode(reader)?;
        Ok(Self {
            tick,
            position: V::new(x, y, z),
            first_stop: u8::decode(reader)?,
            count: u32::decode(reader)?,
        })
    }
}

/// One tick's recorded input to the range scene.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Command {
    /// Tick number.
    pub tick: u64,
    /// Two moving points of interest.
    pub pois: [V; 2],
    /// Whether the scene's rule wakes the sleeper on this tick.
    pub wake_sleeper: bool,
}

/// Shared world state of the range scene: per-character tier states, choices, and needs.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct SharedState {
    pub tiers: Vec<TierState>,
    pub choices: Vec<Choice>,
    pub needs: Vec<N>,
    pub waypoint_idx: Vec<u8>,
    pub spells: Vec<DormantSpell>,
}

impl StateEncode for SharedState {
    fn encode(&self, digest: &mut Digest<'_>) {
        u32::try_from(self.tiers.len())
            .unwrap_or(u32::MAX)
            .encode(digest);
        for t in &self.tiers {
            t.encode(digest);
        }
        for c in &self.choices {
            c.encode(digest);
        }
        for need in &self.needs {
            need.encode(digest);
        }
        for &wp in &self.waypoint_idx {
            wp.encode(digest);
        }
        for spell in &self.spells {
            spell.encode(digest);
        }
    }

    fn is_finite(&self) -> bool {
        self.tiers.iter().all(StateEncode::is_finite)
            && self.needs.iter().all(StateEncode::is_finite)
            && self.spells.iter().all(StateEncode::is_finite)
    }
}

impl StateDecode for SharedState {
    fn decode(reader: &mut StateReader<'_>) -> Result<Self, StateDecodeError> {
        let len = u32::decode(reader)? as usize;
        let mut tiers = Vec::with_capacity(len);
        for _ in 0..len {
            tiers.push(TierState::decode(reader)?);
        }
        let mut choices = Vec::with_capacity(len);
        for _ in 0..len {
            choices.push(Choice::decode(reader)?);
        }
        let mut needs = Vec::with_capacity(len);
        for _ in 0..len {
            needs.push(N::decode(reader)?);
        }
        let mut waypoint_idx = Vec::with_capacity(len);
        for _ in 0..len {
            waypoint_idx.push(u8::decode(reader)?);
        }
        let mut spells = Vec::with_capacity(len);
        for _ in 0..len {
            spells.push(DormantSpell::decode(reader)?);
        }
        Ok(Self {
            tiers,
            choices,
            needs,
            waypoint_idx,
            spells,
        })
    }
}

/// Per-tick witness observations collected outside world state.
#[derive(Clone, Debug, Default)]
pub(super) struct Observations {
    pub tier_counts: TierCounts,
    pub moved_nearer: u64,
    pub moved_farther: u64,
    pub woken_by_poi: u64,
    pub woken_at_itinerary_mismatch: u64,
    pub woken_after_refall: u64,
    pub woken_checked: u64,
    pub dormant_places_checked: u64,
    pub dormant_place_mismatch: u64,
    pub sleeper_dormant_beside_poi: bool,
    pub sleeper_woken_by_rule: bool,
    pub chief_scored_beyond_far: u64,
    pub tier_changes_total: u64,
    pub parallel_jobs: usize,
}

#[derive(Default)]
pub(super) struct Candidate {
    pub shared: SharedState,
    pub intents: Vec<(Handle, Intent)>,
    pub bodies: Vec<(Handle, Body)>,
    pub dormant_places: Vec<(usize, V)>,
    pub observations: Observations,
}

fn intent_of(candidate: &Candidate, index: usize) -> &dyn Any {
    &candidate.intents[index].1
}

fn body_of(candidate: &Candidate, index: usize) -> &dyn Any {
    &candidate.bodies[index].1
}

/// Game-side scoring function: NEVER reads or branches on a character's tier.
fn score_character(view: &ThinkView, need: &mut N, scoring: &mut Scoring) {
    let rate = N::ONE / n(200);
    *need = (*need + rate * n(i32::try_from(view.elapsed).expect("i32"))).min(N::ONE);
    if view.current.option == Some(OPT_REST) {
        *need = (*need - rate * n(2) * n(i32::try_from(view.elapsed).expect("i32"))).max(N::ZERO);
    }
    let _ = scoring
        .score(OPT_TRAVEL)
        .by("energy", N::ONE - *need, Curve::plain());
    let _ = scoring.score(OPT_REST).by("tired", *need, Curve::plain());
}

/// Game-side steering function: NEVER reads or branches on a character's tier.
fn steer_character(
    pos: V,
    vel: V,
    choice: &Choice,
    target: V,
    neighbours: &[thrum_npc::Neighbour],
    all_positions: &[V],
    limits: Limits,
) -> Intent {
    if choice.option == Some(OPT_REST) {
        return Intent {
            velocity: limits.apply(vel, V::ZERO),
            facing: v(1, 0, 0),
        };
    }
    let desired = seek(pos, target, travel_speed());
    let sep = keep_apart(
        pos,
        neighbours.iter().map(|nb| all_positions[nb.slot as usize]),
        n(3),
        travel_speed(),
    );
    let velocity = limits.apply(vel, desired + sep);
    Intent {
        velocity,
        facing: v(1, 0, 0),
    }
}

/// Game-side movement rule: NEVER reads or branches on a character's tier.
fn walk_character(body: Body, intent: Intent) -> Body {
    let next_pos = body.position + intent.velocity * dt();
    Body {
        position: V::new(next_pos.x, N::ZERO, next_pos.z),
        velocity: intent.velocity,
    }
}

pub(super) struct Scene {
    pub shared: SharedState,
    pub command: Command,
    pub config: TierConfig,
    pub itineraries: Vec<Itinerary>,
    pub read_body: ReadPermit<Body>,
    pub write_intent: WritePermit<Intent>,
    pub walk_body: ReadPermit<Body>,
    pub walk_intent: ReadPermit<Intent>,
    pub walk_write: WritePermit<Body>,
}

impl Scene {
    fn tiers_and_steer(
        &self,
        world: &WorldRead<'_>,
        executor: Executor,
        _tick: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let count = RANGE_CHARACTERS as usize;
        let bodies = world.column(&self.read_body)?;
        let mut handles = Vec::with_capacity(count);
        let mut positions = Vec::with_capacity(count);
        let mut velocities = Vec::with_capacity(count);
        for slot in 0..RANGE_CHARACTERS {
            handles.push(world.live_at_slot(slot).expect("handle").handle());
            let b = *bodies.at_slot(slot).expect("body");
            positions.push(b.position);
            velocities.push(b.velocity);
        }

        let mut tiers_next = self.shared.tiers.clone();
        let mut choices_next = self.shared.choices.clone();
        let mut needs_next = self.shared.needs.clone();
        let mut wp_next = self.shared.waypoint_idx.clone();
        let mut spells_next = self.shared.spells.clone();
        let prev_tiers: Vec<Tier> = tiers_next.iter().map(TierState::tier).collect();

        let mut obs = Observations::default();
        if matches!(executor.mode(), thrum_core::sim::ExecutionMode::RayonForced) {
            obs.parallel_jobs += 1;
        }

        let inputs: Vec<TierInput<'_>> = (0..count)
            .map(|i| TierInput {
                entity: Entity(u32::try_from(i).expect("u32")),
                position: positions[i],
                number: choices_next[i].number,
                remaining_path: &[],
                path_speed: N::ZERO,
            })
            .collect();

        let time = TierTick {
            tick: self.command.tick,
            dt: dt(),
            day_clock: None,
        };
        let mut tier_pass = TierPass::default();
        let mut tick_counts = tier_pass
            .update(
                &self.config,
                time,
                &self.command.pois,
                &inputs,
                &mut tiers_next,
                Some(&mut choices_next),
                executor,
            )
            .expect("tier pass");

        // Witness: sleeper forced dormant beside POI 0.
        if tiers_next[SLEEPER_SLOT as usize].tier() == Tier::Dormant
            && (positions[SLEEPER_SLOT as usize] - self.command.pois[0]).length()
                <= self.config.full_radius
        {
            obs.sleeper_dormant_beside_poi = true;
        }

        // Rule: wake sleeper when command requests it.
        if self.command.wake_sleeper
            && let Some(TierEvent::Woke { place, .. }) = tiers_next[SLEEPER_SLOT as usize].wake_now(
                Entity(SLEEPER_SLOT),
                WakeReason::Rule,
                time,
                &self.config,
                positions[SLEEPER_SLOT as usize],
                Some(&mut choices_next[SLEEPER_SLOT as usize]),
            )
        {
            obs.sleeper_woken_by_rule = true;
            let s = SLEEPER_SLOT as usize;
            self.witness_wake(s, place, &spells_next[s], &mut obs);
            wp_next[s] = self.awake_waypoint(&tiers_next[s], &spells_next[s]);
            candidate
                .dormant_places
                .push((SLEEPER_SLOT as usize, place));
            positions[SLEEPER_SLOT as usize] = place;
        }

        // Host applies Dormant and waking places from TierPass.
        for dp in tier_pass.dormant_places() {
            let idx = dp.character.0 as usize;
            candidate.dormant_places.push((idx, dp.place));
            positions[idx] = dp.place;
        }

        // Count tier transitions and POI wakes (verifying itinerary place match).
        for (i, st) in tiers_next.iter().enumerate() {
            let now = st.tier();
            if self.command.tick > 1 {
                if now < prev_tiers[i] {
                    obs.moved_nearer += 1;
                    obs.tier_changes_total += 1;
                } else if now > prev_tiers[i] {
                    obs.moved_farther += 1;
                    obs.tier_changes_total += 1;
                }
            }
        }
        self.rest_of_day_and_witness(
            &tier_pass,
            &positions,
            (&mut tiers_next, &mut wp_next, &mut spells_next),
            &mut obs,
        );

        let cur_tiers: Vec<Tier> = tiers_next.iter().map(TierState::tier).collect();

        // Neighbours pass (Dormant bodies excluded from collider index).
        let colliders: Vec<Collider> = (0..count)
            .map(|i| {
                let pos = if cur_tiers[i] == Tier::Dormant {
                    v(10_000, 10_000, 10_000)
                } else {
                    positions[i]
                };
                Collider {
                    slot: u32::try_from(i).expect("u32"),
                    shape: Shape::Sphere {
                        center: pos,
                        radius: N::ONE / n(2),
                    },
                }
            })
            .collect();
        let mut index = ColliderIndex::default();
        index.build(&colliders).expect("range collider index");
        let members: Vec<(u32, V)> = (0..count)
            .map(|i| (u32::try_from(i).expect("u32"), positions[i]))
            .collect();
        let group = Group {
            radius: n(8),
            count: 6,
        };
        let mut neighbour_pass = NeighbourPass::default();
        neighbour_pass
            .gather_3d_tiered(
                group,
                (&index, &[]),
                &members,
                (&cur_tiers, &self.config, &mut tick_counts),
                executor,
            )
            .expect("range neighbours");

        // Think pass: game's scoring function never reads or branches on tier.
        let mind = Mind {
            cadence: Cadence::every(2).expect("cadence"),
            commitment: Commitment {
                bonus: N::ONE / n(10),
                stay: 4,
            },
            events: &["wake"],
        };
        let mut scoring = Scoring::default();
        for i in 0..count {
            let scored = think_tiered(
                Entity(u32::try_from(i).expect("u32")),
                &mut choices_next[i],
                (cur_tiers[i], &self.config, &mut tick_counts),
                self.command.tick,
                &mind,
                (&mut scoring, None),
                |view, s| score_character(view, &mut needs_next[i], s),
            );
            if i == CHIEF_SLOT as usize && scored {
                let d0 = (positions[i] - self.command.pois[0]).length();
                let d1 = (positions[i] - self.command.pois[1]).length();
                if d0.min(d1) > self.config.far_radius {
                    obs.chief_scored_beyond_far += 1;
                }
            }
        }

        let intents = self.steer_and_avoid(
            (&positions, &velocities),
            (&cur_tiers, &mut tiers_next, &choices_next, &mut wp_next),
            &neighbour_pass,
            &mut tick_counts,
            executor,
        );

        candidate.intents.clear();
        for (i, intent) in intents.into_iter().enumerate() {
            candidate.intents.push((handles[i], intent));
            edits.push(Edit::replace(&self.write_intent, handles[i], i, intent_of));
        }

        obs.tier_counts = tick_counts;
        candidate.shared = SharedState {
            tiers: tiers_next,
            choices: choices_next,
            needs: needs_next,
            waypoint_idx: wp_next,
            spells: spells_next,
        };
        candidate.observations = obs;
        Ok(())
    }

    /// Where the rest of the day begun at `spell` puts character `idx` on this tick, stepped tick
    /// by tick from the spell's start by the scene's own walker.
    fn stepped_place(&self, idx: usize, spell: &DormantSpell) -> V {
        let itinerary = rest_of_day(&self.itineraries[idx], spell.first_stop);
        let ticks = self.command.tick.saturating_sub(spell.tick);
        walk_itinerary(&itinerary, spell.position, ticks)
    }

    fn witness_wake(&self, idx: usize, place: V, spell: &DormantSpell, obs: &mut Observations) {
        obs.woken_checked += 1;
        if (place - self.stepped_place(idx, spell)).length() > N::ONE / n(1000) {
            obs.woken_at_itinerary_mismatch += 1;
        }
    }

    /// The authored stop a woken character walks on to: the one its itinerary was heading for.
    fn awake_waypoint(&self, state: &TierState, spell: &DormantSpell) -> u8 {
        let stops = u32::try_from(self.itineraries[0].stops.len()).expect("stops");
        let stop = (u32::from(spell.first_stop) + state.itinerary_cursor().stop) % stops;
        u8::try_from(stop).expect("u8")
    }

    /// The scene's rule after the tier pass: give each character that fell Dormant the rest of its
    /// day, and walk each woken one on from its itinerary's stop. Witness every place the pass gave.
    fn rest_of_day_and_witness(
        &self,
        tier_pass: &TierPass,
        positions: &[V],
        state: (&mut [TierState], &mut [u8], &mut [DormantSpell]),
        obs: &mut Observations,
    ) {
        let (tiers_next, wp_next, spells_next) = state;
        // Witness every place the pass gave against the itinerary stepped tick by tick from the
        // start of the spell (an account independent of the pass's own cursor).
        for dp in tier_pass.dormant_places() {
            let idx = dp.character.0 as usize;
            if tiers_next[idx].tier() == Tier::Dormant {
                obs.dormant_places_checked += 1;
                let expected = self.stepped_place(idx, &spells_next[idx]);
                if (dp.place - expected).length() > N::ONE / n(1000) {
                    obs.dormant_place_mismatch += 1;
                }
            }
        }
        for ev in tier_pass.events() {
            match *ev {
                TierEvent::Woke {
                    character,
                    place,
                    reason,
                    ..
                } => {
                    let idx = character.0 as usize;
                    if reason == WakeReason::PointOfInterest {
                        obs.woken_by_poi += 1;
                        if spells_next[idx].count >= 2 {
                            obs.woken_after_refall += 1;
                        }
                    }
                    self.witness_wake(idx, place, &spells_next[idx], obs);
                    // Awake, it walks on from the stop the rest of its day was heading for.
                    wp_next[idx] = self.awake_waypoint(&tiers_next[idx], &spells_next[idx]);
                }
                TierEvent::FellDormant { character, .. } => {
                    // The scene's rule after the tier pass gives it the rest of its day from here.
                    let idx = character.0 as usize;
                    let first_stop = wp_next[idx] % 4;
                    tiers_next[idx].set_itinerary(
                        rest_of_day(&self.itineraries[idx], first_stop),
                        positions[idx],
                        self.command.tick,
                    );
                    spells_next[idx] = DormantSpell {
                        tick: self.command.tick,
                        position: positions[idx],
                        first_stop,
                        count: spells_next[idx].count + 1,
                    };
                }
            }
        }
    }

    fn steer_and_avoid(
        &self,
        kinematics: (&[V], &[V]),
        state: (&[Tier], &mut [TierState], &[Choice], &mut [u8]),
        neighbour_pass: &NeighbourPass,
        tick_counts: &mut TierCounts,
        executor: Executor,
    ) -> Vec<Intent> {
        let (positions, velocities) = kinematics;
        let (cur_tiers, tiers_next, choices_next, wp_next) = state;
        let count = positions.len();
        let limits = range_limits();
        let mut intents = Vec::with_capacity(count);
        let mut avoid_reqs = Vec::with_capacity(count);
        for i in 0..count {
            let stops = &self.itineraries[i].stops;
            let wp = (wp_next[i] as usize) % stops.len();
            let target = stops[wp].place;
            if (positions[i] - target).length() <= N::ONE {
                wp_next[i] = u8::try_from((wp + 1) % stops.len()).expect("u8");
            }
            let target_now = stops[(wp_next[i] as usize) % stops.len()].place;
            let intent = steer_tiered(
                &mut tiers_next[i],
                &self.config,
                choices_next[i].number,
                self.command.tick,
                tick_counts,
                || {
                    steer_character(
                        positions[i],
                        velocities[i],
                        &choices_next[i],
                        target_now,
                        neighbour_pass.list(i),
                        positions,
                        limits,
                    )
                },
            );
            intents.push(intent);
            avoid_reqs.push(AvoidRequest {
                me: Avoider {
                    position: Vector {
                        x: positions[i].x,
                        y: positions[i].z,
                    },
                    velocity: Vector {
                        x: velocities[i].x,
                        y: velocities[i].z,
                    },
                    radius: N::ONE / n(2),
                    avoids: true,
                    priority: 0,
                    order: u32::try_from(i).expect("u32"),
                    remaining: N::ZERO,
                },
                wanted: Vector {
                    x: intent.velocity.x,
                    y: intent.velocity.z,
                },
                speed: travel_speed(),
            });
        }

        let edges = EdgeList::new(EdgeKind::Wall, vec![]);
        let avoid_settings = AvoidSettings::new(n(1), n(1), dt()).expect("avoid settings");
        let mut avoid_pass = AvoidancePass::default();
        avoid_pass
            .solve_tiered(
                &avoid_reqs,
                (cur_tiers, &self.config, tick_counts),
                neighbour_pass,
                |nb| {
                    let s = nb.slot as usize;
                    Avoider {
                        position: Vector {
                            x: positions[s].x,
                            y: positions[s].z,
                        },
                        velocity: Vector {
                            x: velocities[s].x,
                            y: velocities[s].z,
                        },
                        radius: N::ONE / n(2),
                        avoids: true,
                        priority: 0,
                        order: nb.slot,
                        remaining: N::ZERO,
                    }
                },
                &edges,
                avoid_settings,
                executor,
            )
            .expect("range avoidance");

        for (i, intent) in intents.iter_mut().enumerate() {
            let solved = avoid_pass.answer(i).velocity;
            intent.velocity = V::new(solved.x, N::ZERO, solved.y);
        }
        intents
    }

    fn walk(
        &self,
        world: &WorldRead<'_>,
        _executor: Executor,
        _tick: u64,
        candidate: &mut Candidate,
        edits: &mut EditWriter<'_, Candidate>,
    ) -> Result<(), RegisteredWorldError> {
        let bodies = world.column(&self.walk_body)?;
        let intents = world.column(&self.walk_intent)?;
        let mut dormant_override = vec![None; RANGE_CHARACTERS as usize];
        for &(idx, place) in &candidate.dormant_places {
            dormant_override[idx] = Some(place);
        }
        candidate.bodies.clear();
        for slot in 0..RANGE_CHARACTERS {
            let i = slot as usize;
            let handle = world.live_at_slot(slot).expect("handle").handle();
            let body = *bodies.at_slot(slot).expect("body");
            let intent = *intents.at_slot(slot).expect("intent");
            let next = if let Some(place) = dormant_override[i] {
                // Host writes Dormant/waking character's place from TierPass.
                Body {
                    position: place,
                    velocity: V::ZERO,
                }
            } else {
                walk_character(body, intent)
            };
            candidate.bodies.push((handle, next));
            edits.push(Edit::replace(&self.walk_write, handle, i, body_of));
        }
        Ok(())
    }
}

impl TickGame for Scene {
    type Error = RegisteredWorldError;
    type Candidate = Candidate;
    type ParallelOutput = ();

    fn reset_candidate(&self, candidate: &mut Candidate) {
        candidate.shared = self.shared.clone();
        candidate.intents.clear();
        candidate.bodies.clear();
        candidate.dormant_places.clear();
        candidate.observations = Observations::default();
    }

    fn reset_parallel_output(&self, (): &mut ()) {}

    fn profile_resources<'a>(&self, candidate: &'a Candidate) -> Option<&'a dyn StateDecode> {
        Some(&candidate.shared)
    }

    fn merge_parallel(
        &self,
        _: SystemId,
        (): &mut (),
        _: &mut Candidate,
        _: u64,
        _: &mut EditWriter<'_, Candidate>,
    ) {
    }

    fn apply(&mut self, _: &WorldRead<'_>, _: u64, candidate: &Candidate) {
        self.shared = candidate.shared.clone();
    }
}

impl HistoryGame for Scene {
    type HistoryState = SharedState;
    type HistoryRecord = Command;
    type TickRequest = Command;

    fn history_revision(&self) -> u64 {
        0
    }

    fn history_state(&self) -> &SharedState {
        &self.shared
    }

    fn restore_history_state(&mut self, state: &SharedState) {
        self.shared = state.clone();
    }

    fn new_history_record(&self) -> Command {
        Command::default()
    }

    fn record_history_tick(&self, request: &Command, record: &mut Command) {
        *record = request.clone();
    }

    fn prepare_history_tick(
        &mut self,
        _: &GameRuntime<Self>,
        tick: u64,
        record: &Command,
    ) -> Result<(), Self::Error> {
        if record.tick != tick {
            return Err(RegisteredWorldError::InvalidHandle);
        }
        self.command = record.clone();
        Ok(())
    }
}

pub(super) fn setup(initial: Command, full_only: bool) -> (GameRuntime<Scene>, Scene, Candidate) {
    let mut registry = ComponentRegistry::default();
    let body = registry
        .register_profile::<Body>(ComponentSchemaId(1))
        .expect("register Body");
    let intent = registry
        .register_profile::<Intent>(ComponentSchemaId(2))
        .expect("register Intent");

    let read = |key| Access {
        key: AccessKey::Component(key),
        mode: AccessMode::Read,
    };
    let write = |key| Access {
        key: AccessKey::Component(key),
        mode: AccessMode::Write,
    };

    let mut runtime = GameRuntime::new_published_with_rule_boundaries(
        WorldEpoch(1),
        RANGE_CHARACTERS as usize,
        registry,
        vec![
            RegisteredSystem::new(
                SystemSpec {
                    id: TIERS_AND_STEER,
                    stage: Stage::Simulate,
                    after: vec![],
                    accesses: vec![read(body), write(intent)],
                },
                Scene::tiers_and_steer,
            ),
            RegisteredSystem::new(
                SystemSpec {
                    id: WALK,
                    stage: Stage::Simulate,
                    after: vec![TIERS_AND_STEER],
                    accesses: vec![write(body), read(intent)],
                },
                Scene::walk,
            ),
        ],
    )
    .expect("range runtime");

    let mut itineraries = Vec::with_capacity(RANGE_CHARACTERS as usize);
    let mut tiers = Vec::with_capacity(RANGE_CHARACTERS as usize);
    let mut choices = Vec::with_capacity(RANGE_CHARACTERS as usize);
    let mut needs = Vec::with_capacity(RANGE_CHARACTERS as usize);
    let mut waypoint_idx = Vec::with_capacity(RANGE_CHARACTERS as usize);
    let mut spells = Vec::with_capacity(RANGE_CHARACTERS as usize);
    let mut counter = ThinkCounter::default();

    for i in 0..RANGE_CHARACTERS {
        let gx = i32::try_from(i % 18).expect("i32");
        let gz = i32::try_from(i / 18).expect("i32");
        let pos = if i == SLEEPER_SLOT {
            // Sleeper starts right beside POI 0's starting position (-160, 0, -40).
            v(-158, 0, -40)
        } else if i == CHIEF_SLOT {
            // Chief stays far beyond far_radius (45) from both POIs.
            v(180, 0, 120)
        } else {
            v(-170 + gx * 20, 0, -110 + gz * 20)
        };

        runtime
            .seed(StableId(u128::from(i) + 1), |writer| {
                writer.add(Body {
                    position: pos,
                    velocity: V::ZERO,
                })?;
                writer.add(Intent::new(V::ZERO, v(1, 0, 0)))?;
                Ok(())
            })
            .expect("seed character");

        let it = character_itinerary(i, pos);
        let mut ts = TierState::new();
        ts.set_itinerary(it.clone(), pos, 0);
        if i == SLEEPER_SLOT && !full_only {
            ts.make_dormant(ForceDormant::Woken);
        }
        if i == CHIEF_SLOT {
            ts.keep_awake(Tier::Reduced, None);
        }
        itineraries.push(it);
        tiers.push(ts);
        choices.push(counter.join(0));
        needs.push(N::ZERO);
        waypoint_idx.push(0);
        // A character that starts Dormant begins its first spell on tick 1 at home, heading for
        // stop 0 (the tier pass anchors its itinerary there).
        spells.push(DormantSpell {
            tick: 1,
            position: pos,
            first_stop: 0,
            count: 1,
        });
    }

    let shared = SharedState {
        tiers,
        choices,
        needs,
        waypoint_idx,
        spells,
    };

    let mut scene = Scene {
        shared,
        command: initial,
        config: range_tier_config(full_only),
        itineraries,
        read_body: runtime.read_permit(TIERS_AND_STEER).expect("body read"),
        write_intent: runtime.write_permit(TIERS_AND_STEER).expect("intent write"),
        walk_body: runtime.read_permit(WALK).expect("walk body read"),
        walk_intent: runtime.read_permit(WALK).expect("walk intent read"),
        walk_write: runtime.write_permit(WALK).expect("walk body write"),
    };
    let mut candidate = Candidate::default();
    runtime.publish_initial(&mut scene, &mut candidate);
    (runtime, scene, candidate)
}
