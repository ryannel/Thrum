//! NPC WP5.7: a walker comes down from the ridge toward the herd at the riverbank, first hidden
//! behind the bank boulders and then in the open, then leaves the way it came. The herd senses
//! the walker through `thrum-npc`'s `SensePass`, reacts first where animals face or are nearest
//! to it, raises a shared group alarm, bolts together on walkable ground, stays away while the
//! walker is remembered, and returns to the bank once the percepts are forgotten.

use thrum_core::{
    profile::{Digest, Number, StateEncode, random},
    sim::Executor,
};
use thrum_nav::NavMesh;
use thrum_npc::{
    Cadence, Entity, HearingEntry, Memory, MemoryConfig, Noise, Observer3d, SenseKind, SensePass,
    SenseState, SenseTarget3d, SenseWorld3d, Senses, Sight,
};
use thrum_sim3d::{Collider, ColliderIndex, FixedLevel, Shape, Vector3};

use super::{Errand, Herd, across, dt, ground, n, num};
use crate::navigation::NavValley;

const LEVEL_LAYER: u64 = 1 << 0;
const WALKER_LAYER: u64 = 1 << 1;
const WALKER_ENTITY: Entity = Entity(10_000);
const NOISE_ALARM: u16 = 1;

/// Tick when the walker starts descending from the ridge (after the herd has settled at the bank).
pub const WALKER_START_TICK: u64 = 900;

/// Ray allowance per tick for the valley herd (24 animals; 8 rays/tick serves all within 3 ticks).
const RAY_ALLOWANCE: usize = 8;
/// Memory lifetime: 11 seconds at 60 Hz so the herd stays away in the southern meadow until
/// after the walker has completely left, then returns calmly to the riverbank.
const MEMORY_LIFETIME: u64 = 660;
/// Sight range in metres (tuned so the walker is out of range uphill, then screened by boulders
/// [10] and [9] until stepping into the open west of boulder [9]).
const SIGHT_RANGE: f32 = 12.0;
/// Sight cone half-angle cosine (~72 degrees each side of facing).
const SIGHT_COS: f32 = 0.30;
/// Alarm bark hearing radius in metres.
const ALARM_RADIUS: f32 = 34.0;
/// Walker speed in m/s.
const WALKER_SPEED: f32 = 2.8;
/// Seed for natural stagger of herd reaction and return.
const SEED: u64 = 0x5741_4c4b_0005;

/// Waypoints the walker follows: starts uphill east of boulder [10], walks directly behind
/// boulders [10] (4.59, 6.14) and [9] (-1.38, 8.85) while screened from the herd on the bank,
/// then steps out into the open west of boulder [9] at (-4.5, 9.5), pauses, and leaves the way
/// it came.
const APPROACH: &[[f32; 2]] = &[[13.0, 9.5], [6.5, 7.2], [0.5, 10.2], [-4.5, 9.5]];
/// Ticks the walker pauses in the open before turning back.
const PAUSE_TICKS: u64 = 120;

/// Per-animal reaction state for the valley walker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Reaction {
    /// Tick when this animal first saw the walker directly (if ever).
    saw_at: Option<u64>,
    /// Tick when this animal is scheduled to start bolting.
    bolt_at: Option<u64>,
    /// Whether this animal is currently on its flee errand.
    fleeing: bool,
    /// Tick when this animal is scheduled to return to the bank after calm returns.
    return_at: Option<u64>,
}

/// Summary witnesses of the valley walker scenario, for diagnostics and tests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WalkerCounts {
    /// Total sight percepts formed of the walker.
    pub sight_formed: u64,
    /// Total alarm hearing percepts formed.
    pub hearing_formed: u64,
    /// Total rays blocked by terrain/boulders.
    pub rays_blocked: u64,
    /// Tick of the very first deer sighting.
    pub first_sight_tick: Option<u64>,
    /// Tick when the first deer started bolting.
    pub first_bolt_tick: Option<u64>,
    /// Tick when the last deer started bolting.
    pub last_bolt_tick: Option<u64>,
    /// Tick when the group alarm cleared after percepts were forgotten.
    pub calm_tick: Option<u64>,
    /// Number of deer that have returned to stand at the bank after bolting.
    pub returned_count: usize,
}

/// The valley walker, the herd's senses/memories, and the fleeing/returning rules.
pub struct ValleyWalker {
    foot: Vector3,
    velocity: Vector3,
    facing: Vector3,
    active: bool,
    /// Waypoint leg: 0..APPROACH.len()-1 approaching, pausing, then returning.
    phase: WalkPhase,
    senses: Senses,
    sense_state: SenseState,
    sense_pass: SensePass,
    memories: Vec<Memory>,
    reactions: Vec<Reaction>,
    rally_places: Vec<Errand>,
    alarm: Option<Vector3>,
    alarm_emitted: bool,
    counts: WalkerCounts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WalkPhase {
    Waiting,
    Approaching(usize),
    Pausing(u64),
    Leaving(usize),
    Gone,
}

impl ValleyWalker {
    /// Create the valley walker and initialise the herd's senses and rally places on the mesh.
    ///
    /// # Panics
    /// If the constant sight or cadence declarations are invalid.
    #[must_use]
    pub fn new(valley: &NavValley, herd: &Herd) -> Self {
        let fixed = valley.fixed(herd.gate_closed());
        let start = APPROACH[0];
        let y = ground(fixed, num(start[0]), num(start[1])).unwrap_or(Number::ZERO);
        let foot = Vector3::new(num(start[0]), y, num(start[1]));

        let senses = Senses::new(MemoryConfig::new(8, MEMORY_LIFETIME))
            .with_sight(
                Sight::new(num(SIGHT_RANGE), num(SIGHT_COS), WALKER_LAYER, LEVEL_LAYER)
                    .expect("valley sight"),
            )
            .with_hearing(HearingEntry::new(NOISE_ALARM))
            .with_interval(Cadence::every(2).expect("sense interval"));

        let count = herd.animals().len();
        let rally_places = pick_rally_places(herd.mesh(), valley, count);

        Self {
            foot,
            velocity: Vector3::ZERO,
            facing: Vector3::new(-Number::ONE, Number::ZERO, Number::ZERO),
            active: false,
            phase: WalkPhase::Waiting,
            senses,
            sense_state: SenseState::new(),
            sense_pass: SensePass::new(),
            memories: vec![Memory::new(); count],
            reactions: vec![Reaction::default(); count],
            rally_places,
            alarm: None,
            alarm_emitted: false,
            counts: WalkerCounts::default(),
        }
    }

    /// Walker's current foot position.
    #[must_use]
    pub fn foot(&self) -> Vector3 {
        self.foot
    }

    /// Walker's current horizontal velocity.
    #[must_use]
    pub fn velocity(&self) -> Vector3 {
        self.velocity
    }

    /// Walker's current facing direction.
    #[must_use]
    pub fn facing(&self) -> Vector3 {
        self.facing
    }

    /// Whether the walker is currently present in the valley (drawn and sensed).
    #[must_use]
    pub fn active(&self) -> bool {
        self.active
    }

    /// Whether the herd is currently alarmed or fleeing (used to pause drinking turns).
    #[must_use]
    pub fn alarmed(&self) -> bool {
        self.alarm.is_some()
            || self
                .reactions
                .iter()
                .any(|r| r.fleeing || r.bolt_at.is_some())
    }

    /// Summary witness counts.
    #[must_use]
    pub fn counts(&self) -> WalkerCounts {
        self.counts
    }

    /// Advance the walker, run the herd's sense pass, and apply the fleeing/returning rules.
    ///
    /// # Panics
    /// If building the collider indexes or stepping the sense pass fails on finite valley poses.
    pub fn tick(&mut self, valley: &NavValley, herd: &mut Herd) {
        let tick = herd.ticks();
        let fixed = valley.fixed(herd.gate_closed());

        // 1. Advance the walker along its approach -> pause -> leave path.
        self.advance_walker(tick, fixed);

        // Give the herd the walker's position on its second avoidance layer while active.
        if self.active {
            herd.set_walker(Some((self.foot, self.velocity)));
        } else {
            herd.set_walker(None);
        }

        // 2. Run `thrum-npc`'s SensePass for the herd.
        let animals = herd.animals();
        let count = animals.len();
        // Roe deer eye height (~0.65 m) to walker torso (~0.55 m) so 1.2 m bank boulders screen
        // line-of-sight rays when the walker approaches behind them.
        let eye_offset = Vector3::new(Number::ZERO, num(0.65), Number::ZERO);

        let mut targets = Vec::new();
        let mut target_colliders = Vec::new();
        if self.active {
            let walker_eye = self.foot + Vector3::new(Number::ZERO, num(0.55), Number::ZERO);
            targets.push(SenseTarget3d {
                entity: WALKER_ENTITY,
                position: walker_eye,
                layer: WALKER_LAYER,
                visibility: Number::ONE,
            });
            target_colliders.push(Collider {
                slot: 0,
                shape: Shape::Sphere {
                    center: walker_eye,
                    radius: num(0.5),
                },
            });
        }
        let mut target_index = ColliderIndex::default();
        if !target_colliders.is_empty() {
            target_index
                .build(&target_colliders)
                .expect("walker target index");
        }

        let obs_colliders: Vec<Collider> = animals
            .iter()
            .enumerate()
            .map(|(i, a)| Collider {
                slot: u32::try_from(i).expect("slot"),
                shape: Shape::Sphere {
                    center: a.foot + eye_offset,
                    radius: num(0.5),
                },
            })
            .collect();
        let mut obs_index = ColliderIndex::default();
        obs_index.build(&obs_colliders).expect("herd obs index");

        // Emit an alarm bark noise on the tick after the first deer sees the walker, so the rest
        // of the herd hears it and follows within a moment.
        let mut noises = Vec::new();
        if !self.alarm_emitted
            && let Some(first_idx) = self.reactions.iter().position(|r| r.saw_at.is_some())
        {
            let bark_pos = animals[first_idx].foot + eye_offset;
            noises.push(
                Noise::new(
                    bark_pos,
                    num(ALARM_RADIUS),
                    NOISE_ALARM,
                    Some(Entity(u32::try_from(first_idx).expect("slot"))),
                )
                .expect("alarm bark"),
            );
            self.alarm_emitted = true;
        }

        let observers: Vec<Observer3d<'_>> = animals
            .iter()
            .enumerate()
            .map(|(i, a)| Observer3d {
                entity: Entity(u32::try_from(i).expect("slot")),
                position: a.foot + eye_offset,
                facing: a.facing,
                look: None,
                number: u32::try_from(i).expect("slot"),
                senses: &self.senses,
                neighbours: &[],
            })
            .collect();

        let sense_world = SenseWorld3d {
            tick,
            think_cadence: Cadence::every(2).expect("cadence"),
            ray_allowance: RAY_ALLOWANCE,
            fixed,
            target_index: &target_index,
            targets: &targets,
            observer_index: Some(&obs_index),
            noises: &noises,
            resolve_neighbour: None,
            custom_test: None,
        };
        let sc = self
            .sense_pass
            .step_3d(
                &sense_world,
                &mut self.sense_state,
                &observers,
                &mut self.memories,
                &mut [],
                Executor::serial(),
            )
            .expect("valley sense pass");

        self.counts.sight_formed += sc.sight_formed;
        self.counts.hearing_formed += sc.hearing_formed;
        self.counts.rays_blocked += sc.rays_blocked;

        // 3. Apply the scene's fleeing and returning rules on percepts and the group alarm.
        let mut freshest_threat: Option<(u64, Vector3)> = None;
        for (i, mem) in self.memories.iter().enumerate() {
            for p in mem.percepts() {
                let is_walker = p.subject == Some(WALKER_ENTITY);
                let is_alarm = p.sense == SenseKind::Noise(NOISE_ALARM);
                if is_walker || is_alarm {
                    match freshest_threat {
                        None => freshest_threat = Some((p.tick, p.place)),
                        Some((best, _)) if p.tick > best => {
                            freshest_threat = Some((p.tick, p.place));
                        }
                        _ => {}
                    }
                }
                if is_walker && self.reactions[i].saw_at.is_none() {
                    self.reactions[i].saw_at = Some(tick);
                    if self.counts.first_sight_tick.is_none() {
                        self.counts.first_sight_tick = Some(tick);
                    }
                    // Animals that directly see the walker bolt immediately!
                    if self.reactions[i].bolt_at.is_none() {
                        self.reactions[i].bolt_at = Some(tick);
                    }
                } else if is_alarm && self.reactions[i].bolt_at.is_none() {
                    // Animals that hear the alarm follow within a short natural moment (0.25-0.75s),
                    // staggered by distance to the walker and keyed random so they never snap on
                    // one frame.
                    let dist = across(animals[i].foot, self.foot);
                    let dist_delay =
                        u64::try_from((dist * num(1.2)).to_i32().clamp(0, 24)).unwrap_or(0);
                    let jitter = u64::try_from(
                        (random(SEED, 0, i as u128, 1) * n(22))
                            .to_i32()
                            .clamp(0, 22),
                    )
                    .unwrap_or(0);
                    self.reactions[i].bolt_at = Some(tick + 12 + dist_delay + jitter);
                }
            }
        }

        let was_alarmed = self.alarm.is_some();
        self.alarm = freshest_threat.map(|(_, place)| place);

        // If alarm is active, any deer whose bolt_at has arrived bolts to its rally place!
        if self.alarm.is_some() {
            for i in 0..count {
                self.reactions[i].return_at = None;
                if let Some(bolt_at) = self.reactions[i].bolt_at
                    && tick >= bolt_at
                    && !self.reactions[i].fleeing
                {
                    self.reactions[i].fleeing = true;
                    if self.counts.first_bolt_tick.is_none() {
                        self.counts.first_bolt_tick = Some(tick);
                    }
                    self.counts.last_bolt_tick = Some(tick);
                    herd.set_fleeing(i, true);
                    herd.send(i, self.rally_places[i]);
                }
            }
        } else if was_alarmed {
            // Percepts have aged out and alarm just cleared: schedule a calm staggered return.
            self.counts.calm_tick = Some(tick);
            for (i, reaction) in self.reactions.iter_mut().enumerate().take(count) {
                if reaction.fleeing {
                    let jitter = u64::try_from(
                        (random(SEED, 1, i as u128, 2) * n(90))
                            .to_i32()
                            .clamp(0, 90),
                    )
                    .unwrap_or(0);
                    reaction.return_at = Some(tick + 30 + jitter);
                }
            }
        } else {
            // Calm: return any deer whose staggered return tick has arrived.
            for (i, reaction) in self.reactions.iter_mut().enumerate().take(count) {
                if let Some(ret) = reaction.return_at
                    && tick >= ret
                {
                    reaction.return_at = None;
                    reaction.fleeing = false;
                    reaction.bolt_at = None;
                    reaction.saw_at = None;
                    herd.set_fleeing(i, false);
                    herd.send_back(i);
                }
            }
        }

        // Count how many deer have returned to stand at the bank after calm returned.
        if self.counts.calm_tick.is_some() {
            self.counts.returned_count = herd
                .animals()
                .iter()
                .enumerate()
                .filter(|&(i, a)| !self.reactions[i].fleeing && a.errand.is_none() && a.standing)
                .count();
        }
    }

    fn advance_walker(&mut self, tick: u64, fixed: &FixedLevel) {
        let step_toward = |foot: Vector3, goal_xz: [f32; 2]| -> (Vector3, Vector3, bool) {
            let goal = Vector3::new(num(goal_xz[0]), foot.y, num(goal_xz[1]));
            let delta = Vector3::new(goal.x - foot.x, Number::ZERO, goal.z - foot.z);
            let dist = delta.length();
            let step = num(WALKER_SPEED) * dt();
            if dist <= step {
                let y = ground(fixed, goal.x, goal.z).unwrap_or(foot.y);
                let next = Vector3::new(goal.x, y, goal.z);
                (next, Vector3::ZERO, true)
            } else {
                let dir = delta / dist;
                let nx = foot.x + dir.x * step;
                let nz = foot.z + dir.z * step;
                let y = ground(fixed, nx, nz).unwrap_or(foot.y);
                let next = Vector3::new(nx, y, nz);
                (next, dir * num(WALKER_SPEED), false)
            }
        };

        match self.phase {
            WalkPhase::Waiting => {
                self.velocity = Vector3::ZERO;
                if tick >= WALKER_START_TICK {
                    self.active = true;
                    self.phase = WalkPhase::Approaching(1);
                }
            }
            WalkPhase::Approaching(idx) => {
                let (next, vel, reached) = step_toward(self.foot, APPROACH[idx]);
                self.foot = next;
                self.velocity = vel;
                if vel.length() > num(0.1) {
                    self.facing = vel / vel.length();
                }
                if reached {
                    if idx + 1 < APPROACH.len() {
                        self.phase = WalkPhase::Approaching(idx + 1);
                    } else {
                        self.phase = WalkPhase::Pausing(PAUSE_TICKS);
                    }
                }
            }
            WalkPhase::Pausing(left) => {
                self.velocity = Vector3::ZERO;
                if left <= 1 {
                    self.phase = WalkPhase::Leaving(APPROACH.len() - 2);
                } else {
                    self.phase = WalkPhase::Pausing(left - 1);
                }
            }
            WalkPhase::Leaving(idx) => {
                let (next, vel, reached) = step_toward(self.foot, APPROACH[idx]);
                self.foot = next;
                self.velocity = vel;
                if vel.length() > num(0.1) {
                    self.facing = vel / vel.length();
                }
                if reached {
                    if idx > 0 {
                        self.phase = WalkPhase::Leaving(idx - 1);
                    } else {
                        self.active = false;
                        self.velocity = Vector3::ZERO;
                        self.phase = WalkPhase::Gone;
                    }
                }
            }
            WalkPhase::Gone => {
                self.active = false;
                self.velocity = Vector3::ZERO;
            }
        }
    }
}

impl StateEncode for ValleyWalker {
    fn encode(&self, digest: &mut Digest<'_>) {
        [self.foot.x, self.foot.y, self.foot.z].encode(digest);
        self.active.encode(digest);
        self.sense_state.encode(digest);
        for mem in &self.memories {
            mem.encode(digest);
        }
    }
}

/// Choose `count` well-spaced rally points on the walkable navigation mesh north along the valley
/// (well away from the walker's approach at z ~ -5 and clear of boulders and the deep river).
fn pick_rally_places(mesh: &NavMesh, valley: &NavValley, count: usize) -> Vec<Errand> {
    let mut places = Vec::with_capacity(count);
    let fixed = valley.fixed(false);
    let boulders = valley.boulders();

    // Candidate grid in the wide open southern meadow well south of the walker: x in [-10..+2], z in [-26..-14].
    let mut ring = 0_i32;
    while places.len() < count && ring < 240 {
        let col = ring % 6;
        let row = ring / 6;
        let x = -9.5 + (col as f32) * 2.1;
        let z = -14.5 - (row as f32) * 2.1;
        ring += 1;
        let Some(y) = ground(fixed, num(x), num(z)) else {
            continue;
        };
        let probe = Vector3::new(num(x), y, num(z));
        let Some(hit) = mesh.nearest_point(probe) else {
            continue;
        };
        let pt = hit.at;
        if across(pt, probe) > num(2.0) {
            continue;
        }
        let clear_boulders = boulders.iter().all(|b| across(pt, b.center) > num(2.4));
        let clear_others = places.iter().all(|e: &Errand| across(pt, e.at) > num(2.0));
        if clear_boulders && clear_others {
            places.push(Errand {
                at: pt,
                facing: Vector3::new(Number::ZERO, Number::ZERO, Number::ONE),
                approach: None,
            });
        }
    }
    // Fallback if fewer than `count` distinct grid spots fit: reuse the last valid spot.
    let fallback = places.last().copied().unwrap_or(Errand {
        at: Vector3::new(num(-6.0), Number::ZERO, num(-18.0)),
        facing: Vector3::new(Number::ZERO, Number::ZERO, Number::ONE),
        approach: None,
    });
    while places.len() < count {
        places.push(fallback);
    }
    places
}
