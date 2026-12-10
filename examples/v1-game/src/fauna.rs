//! Committed-tick wildlife behaviour (woodland deer buck and red-tailed hawk)
//! driven by ENVIRONMENT day phase and wet weather on the real TERRAIN valley.

use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};
use std::fmt;
use std::sync::{Arc, RwLock};

use glam::{Quat, Vec2, Vec3};
use serde::Serialize;
use thrum_asset_gpu::{
    AnimationSample, ClipSample, CookedAssets, CookedConfig, CookedMaterial, CookedSource,
    LimbReach, MAX_LIMB_REACHES, MeshPlacement, SkinnedPlacement,
};
use thrum_cloud_model::{DayPhase, WeatherSelection};
use thrum_render::contribution::EffectTime;

use crate::ForestValley;

/// Backward sweep of each stance hoof in the cooked `deer_walk` clip, in metres. `fauna.json`
/// calls this `walk_stride_m`; it is covered in the stance fraction of the cycle only.
pub const DEER_WALK_STANCE_SWEEP_M: f32 = 0.46;
/// Fraction of the `deer_walk` cycle each hoof spends in stance (`58` of `84` frames).
pub const DEER_WALK_STANCE_DUTY: f32 = 0.68;
/// Ground distance per full `deer_walk` cycle in metres: the stance sweep over the stance
/// fraction (`0.676 m`). Walk phase advances by achieved distance over this length, so a
/// stance hoof moves back in the model exactly as far as the body moves forward.
pub const DEER_WALK_CYCLE_M: f32 = DEER_WALK_STANCE_SWEEP_M / DEER_WALK_STANCE_DUTY;
/// Per-hoof phase offsets (`[bl, br, fl, fr]`): a hoof is in stance while
/// `(phase + offset) mod 1 < DEER_WALK_STANCE_DUTY` (lateral-sequence four-beat walk).
pub const DEER_WALK_HOOF_OFFSETS: [f32; 4] = [0.0, 0.5, 0.25, 0.75];
/// Model-space hoof-tip rest position `[x, z]` (`[bl, br, fl, fr]`); stance hooves sweep from
/// `x + sweep / 2` back to `x - sweep / 2` at `y = 0`.
pub const DEER_HOOF_REST_XZ: [[f32; 2]; 4] =
    [[-0.36, -0.11], [-0.36, 0.11], [0.36, -0.105], [0.36, 0.105]];
/// Model-space lateral `z` where each walk hoof touches down (`[bl, br, fl, fr]`); the clip's
/// spine sway carries the forehooves in towards the midline as they swing.
pub const DEER_WALK_TOUCHDOWN_Z: [f32; 4] = [-0.11, 0.11, -0.07, 0.07];
/// Lowest muzzle point of the cooked `deer_drink` clip in model space (frames `60`-`180`).
pub const DEER_DRINK_MUZZLE: [f32; 3] = [0.587, 0.132, 0.0];
/// Authored `deer_walk` clip duration in seconds (`84` frames at 60 Hz).
pub const DEER_WALK_DURATION_S: f32 = 1.4;
/// Authored `deer_idle` clip duration in seconds (`144` frames at 60 Hz).
pub const DEER_IDLE_DURATION_S: f32 = 2.4;
/// Authored `deer_drink` clip duration in seconds (`265` frames at 60 Hz).
pub const DEER_DRINK_DURATION_S: f32 = 4.4;

/// Authored `bird_takeoff` clip duration in seconds (`109` frames at 60 Hz).
pub const BIRD_TAKEOFF_DURATION_S: f32 = 1.8;
/// Authored `bird_flap` clip duration in seconds (`42` frames at 60 Hz).
pub const BIRD_FLAP_DURATION_S: f32 = 0.7;
/// Authored `bird_glide` clip duration in seconds (`120` frames at 60 Hz).
pub const BIRD_GLIDE_DURATION_S: f32 = 2.0;

/// Deer clip indices in [`SkinnedPlacement`] order.
pub const DEER_CLIP_IDLE: usize = 0;
/// Deer walk clip index.
pub const DEER_CLIP_WALK: usize = 1;
/// Deer drink clip index.
pub const DEER_CLIP_DRINK: usize = 2;

/// Bird clip indices in [`SkinnedPlacement`] order.
pub const BIRD_CLIP_TAKEOFF: usize = 0;
/// Bird flap clip index.
pub const BIRD_CLIP_FLAP: usize = 1;
/// Bird glide clip index.
pub const BIRD_CLIP_GLIDE: usize = 2;

/// Deer hoof-tip joint indices (`leg_bl_hoof`, `leg_br_hoof`, `leg_fl_hoof`, `leg_fr_hoof`).
pub const DEER_HOOF_JOINTS: [usize; 4] = [23, 28, 14, 18];
/// Deer head joint index.
pub const DEER_HEAD_JOINT: usize = 6;
/// Deer jaw joint index.
pub const DEER_JAW_JOINT: usize = 7;
/// Bird wingtip joint indices (`wing_l_primaries`, `wing_r_primaries`).
pub const BIRD_WINGTIP_JOINTS: [usize; 2] = [12, 16];
/// Fraction of swing over which a lifted hoof lets go of its held point.
const DEER_PIN_RELEASE: f32 = 0.2;
/// Deepest water a forehoof stands in to drink, in metres.
const DEER_MAX_WADE_M: f32 = 0.15;
/// Speed of the deer backing away from the water's edge, in metres per second.
const DEER_BACK_SPEED_MPS: f32 = 0.3;
/// Steepest body pitch on a bank, in radians (about 34 degrees).
const DEER_MAX_PITCH: f32 = 0.6;

const DEER_WALK_SPEED_MPS: f32 = 0.56;
const DEER_MAX_YAW_RATE_RPS: f32 = 1.65;
const DEER_BLEND_DURATION_S: f32 = 0.35;
const DEER_BANK_SETTLE_S: f32 = 0.65;
const DEER_POST_DRINK_PAUSE_S: f32 = 0.75;
const DEER_COVER_REST_S: f32 = 2.2;
const DEER_ARRIVAL_RADIUS_M: f32 = 0.02;
const DEER_DAYLIGHT_START_H: f64 = 6.0;
const DEER_DAYLIGHT_END_H: f64 = 19.5;

const BIRD_BLEND_DURATION_S: f32 = 0.32;
const BIRD_FLAP_DURATION_PHASE_S: f32 = 2.8;
const BIRD_GLIDE_DURATION_PHASE_S: f32 = 4.2;

/// Terrain and river query surface used by the committed wildlife tick.
pub trait FaunaGround: Send + Sync {
    /// Fine triangle ground height in metres and upward unit normal at `(x, z)`.
    fn ground_sample(&self, x: f32, z: f32) -> (f32, [f32; 3]);

    /// River water surface elevation in metres if `(x, z)` lies over positive river depth.
    fn water_level(&self, x: f32, z: f32) -> Option<f32>;

    /// Authored static obstacles (`(center_xz, clearance_radius_m)`) kept clear on the route.
    fn obstacles(&self) -> &[([f32; 2], f32)];
}

/// Simple analytic sloped bank for deterministic CPU unit tests.
#[derive(Clone, Debug)]
pub struct AnalyticBankGround {
    /// Water surface elevation in metres.
    pub water_y: f32,
    /// X coordinate of the waterline (`x < waterline_x` is wet).
    pub waterline_x: f32,
    /// Eastward bank slope (`dy/dx`).
    pub slope: f32,
    /// Static obstacles along the bank.
    pub obstacles: Vec<([f32; 2], f32)>,
}

impl Default for AnalyticBankGround {
    fn default() -> Self {
        Self {
            water_y: 7.086,
            waterline_x: -13.7,
            slope: 0.42,
            obstacles: Vec::new(),
        }
    }
}

impl FaunaGround for AnalyticBankGround {
    fn ground_sample(&self, x: f32, _z: f32) -> (f32, [f32; 3]) {
        let dx = x - self.waterline_x;
        let h = self.water_y + dx * self.slope;
        let n = Vec3::new(-self.slope, 1.0, 0.0).normalize().to_array();
        (h, n)
    }

    fn water_level(&self, x: f32, _z: f32) -> Option<f32> {
        let (h, _) = self.ground_sample(x, 0.0);
        (h < self.water_y).then_some(self.water_y)
    }

    fn obstacles(&self) -> &[([f32; 2], f32)] {
        &self.obstacles
    }
}

/// Real forest valley ground + solved river water level + bank prop clearance.
pub struct ValleyFaunaGround {
    valley: Arc<ForestValley>,
    pool_water_level: f32,
    obstacles: Vec<([f32; 2], f32)>,
}

impl ValleyFaunaGround {
    /// Wrap a loaded [`ForestValley`] and its solved quiet-pool water surface level.
    #[must_use]
    pub fn new(valley: Arc<ForestValley>, pool_water_level: f32) -> Self {
        // Keep authored clearance from the east-bank boulders and deadwood logs.
        let obstacles = vec![
            ([-13.8, -19.0], 1.15),
            ([-14.6, -7.5], 1.15),
            ([-16.2, 1.5], 1.15),
            ([-10.8, 3.8], 1.15),
            ([-9.8, -1.5], 1.10),
            ([-7.4, -16.5], 1.10),
            ([-7.6, -11.8], 1.15),
        ];
        Self {
            valley,
            pool_water_level,
            obstacles,
        }
    }
}

impl FaunaGround for ValleyFaunaGround {
    fn ground_sample(&self, x: f32, z: f32) -> (f32, [f32; 3]) {
        if let Ok(Some(sample)) = self.valley.ground_sample(x, z) {
            return (sample.height_m, sample.normal);
        }
        (self.pool_water_level, [0.0, 1.0, 0.0])
    }

    fn water_level(&self, x: f32, z: f32) -> Option<f32> {
        let (h, _) = self.ground_sample(x, z);
        (h < self.pool_water_level && (-30.0..=-12.0).contains(&x)).then_some(self.pool_water_level)
    }

    fn obstacles(&self) -> &[([f32; 2], f32)] {
        &self.obstacles
    }
}

#[derive(Clone)]
struct GroundHandle(Arc<dyn FaunaGround>);

impl PartialEq for GroundHandle {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Effective-tick wildlife edit command (e.g. shortened/blocked step constraint).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FaunaEdit {
    /// Scale the deer's achieved horizontal step (`0.0` = blocked, `< 1.0` = shortened, `1.0` = normal).
    StepScale(f32),
}

/// High-level activity committed for the deer on each fixed tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeerActivity {
    /// Walking down from cover toward the river bank waypoint.
    ApproachingBank,
    /// Brief alert pause at the bank edge before lowering head to drink.
    SettlingAtBank,
    /// Lowering muzzle to the river water, sipping, and raising head.
    Drinking,
    /// Brief alert pause after drinking before turning back to cover.
    PausingAfterDrink,
    /// Walking back uphill toward cover.
    ReturningToCover,
    /// Resting in cover while dark, raining, or between visits.
    RestingInCover,
}

/// High-level activity committed for the red-tailed hawk on each fixed tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BirdActivity {
    /// Perched above the bank with folded wings before takeoff.
    Perched,
    /// Unfolding wings and pushing off the perch into climbing flight.
    TakingOff,
    /// Active rhythmic wingbeats across the river valley.
    Flapping,
    /// Soaring glide with extended wings and gentle bank across the skyline.
    Gliding,
}

/// Committed endpoint pose for the deer on one fixed tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeerEndpoint {
    /// Committed activity state.
    pub activity: DeerActivity,
    /// Committed world root position `[x, y, z]` on the fine ground surface.
    pub position: [f32; 3],
    /// World heading in radians (`0` faces `+X`, `PI` faces `-X` toward the river).
    pub yaw: f32,
    /// Local bank-slope pitch in radians.
    pub pitch: f32,
    /// Active clip index (`DEER_CLIP_*`).
    pub clip_index: usize,
    /// Active clip time in seconds.
    pub clip_seconds: f32,
    /// Whether the active clip wraps modulo duration.
    pub clip_loop: bool,
    /// Optional previous clip cursor during a cross-fade.
    pub blend_from: Option<ClipSample>,
    /// Blend weight in `[0, 1]` from `blend_from` into the active clip.
    pub blend: f32,
    /// Resolved hoof stance contact flags (`[bl, br, fl, fr]`).
    pub hoof_contacts: [bool; 4],
    /// World point each stance hoof is held on, set where it touched down (`[bl, br, fl, fr]`).
    pub hoof_pins: [[f32; 3]; 4],
    /// Weight of each held point in `[0, 1]`; zero in swing and outside the walk.
    pub pin_weights: [f32; 4],
    /// Achieved horizontal ground distance on this tick in metres.
    pub achieved_distance_m: f32,
}

/// Committed endpoint pose for the red-tailed hawk on one fixed tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BirdEndpoint {
    /// Committed activity state.
    pub activity: BirdActivity,
    /// Committed world root position `[x, y, z]`.
    pub position: [f32; 3],
    /// World heading in radians (`0` faces `+X`).
    pub yaw: f32,
    /// Pitch angle in radians.
    pub pitch: f32,
    /// Bank roll angle in radians.
    pub roll: f32,
    /// Active clip index (`BIRD_CLIP_*`).
    pub clip_index: usize,
    /// Active clip time in seconds.
    pub clip_seconds: f32,
    /// Whether the active clip wraps modulo duration.
    pub clip_loop: bool,
    /// Optional previous clip cursor during a cross-fade.
    pub blend_from: Option<ClipSample>,
    /// Blend weight in `[0, 1]`.
    pub blend: f32,
}

/// Transactional wildlife state committed with the simulation world on every fixed tick.
#[derive(Clone, PartialEq)]
pub struct FaunaState {
    seed: u64,
    ground: GroundHandle,
    cover_xz: [f32; 2],
    bank_xz: [f32; 2],
    perch_pos: [f32; 3],
    deer_phase_offset: f32,
    bird_phase_offset: f32,
    deer_prev: DeerEndpoint,
    deer_curr: DeerEndpoint,
    deer_state_time: f32,
    deer_blend_time: f32,
    deer_blend_from: Option<ClipSample>,
    bird_prev: BirdEndpoint,
    bird_curr: BirdEndpoint,
    bird_state_time: f32,
    bird_orbit_angle: f32,
    bird_blend_time: f32,
    bird_blend_from: Option<ClipSample>,
    step_scale: f32,
    last_cut_epoch: u64,
    last_tick: u64,
}

impl FaunaState {
    /// Create a seeded wildlife state on the given ground/river surface.
    #[must_use]
    pub fn new(seed: u64, ground: Arc<dyn FaunaGround>) -> Self {
        let (deer_phase_offset, bird_phase_offset) = seeded_offsets(seed);
        let cover_xz = [-9.8, -4.6];
        let bank_xz = find_bank_drinking_spot(ground.as_ref(), cover_xz, [-16.0, -4.2]);
        let start_xz = lerp_xz(cover_xz, bank_xz, 0.22 + 0.10 * deer_phase_offset);
        let start_yaw = heading_toward(start_xz, bank_xz);
        let (start_y, start_pitch) = body_on_ground(ground.as_ref(), start_xz, start_yaw);
        let initial_walk_s = deer_phase_offset * DEER_WALK_DURATION_S;
        let deer = DeerEndpoint {
            activity: DeerActivity::ApproachingBank,
            position: [start_xz[0], start_y, start_xz[1]],
            yaw: start_yaw,
            pitch: start_pitch,
            clip_index: DEER_CLIP_WALK,
            clip_seconds: initial_walk_s,
            clip_loop: true,
            blend_from: None,
            blend: 1.0,
            hoof_contacts: deer_walk_contacts(initial_walk_s),
            hoof_pins: [[0.0; 3]; 4],
            pin_weights: [0.0; 4],
            achieved_distance_m: 0.0,
        };
        let mut deer = deer;
        resolve_hoof_pins(ground.as_ref(), &mut deer, None);

        // Perch on the near bank overlooking the quiet pool, clearly separated from the deer corridor.
        let perch_xz = [-15.2, 0.8];
        let (perch_y, _) = ground.ground_sample(perch_xz[0], perch_xz[1]);
        let perch_pos = [perch_xz[0], perch_y + 0.02, perch_xz[1]];
        let perch_yaw = heading_toward(perch_xz, [-20.5, -5.5]);
        let bird = BirdEndpoint {
            activity: BirdActivity::Perched,
            position: perch_pos,
            yaw: perch_yaw,
            pitch: 0.0,
            roll: 0.0,
            clip_index: BIRD_CLIP_TAKEOFF,
            clip_seconds: 0.0,
            clip_loop: false,
            blend_from: None,
            blend: 1.0,
        };

        Self {
            seed,
            ground: GroundHandle(ground),
            cover_xz,
            bank_xz,
            perch_pos,
            deer_phase_offset,
            bird_phase_offset,
            deer_prev: deer,
            deer_curr: deer,
            deer_state_time: 0.0,
            deer_blend_time: DEER_BLEND_DURATION_S,
            deer_blend_from: None,
            bird_prev: bird,
            bird_curr: bird,
            bird_state_time: 0.0,
            bird_orbit_angle: bird_phase_offset * 0.45,
            bird_blend_time: BIRD_BLEND_DURATION_S,
            bird_blend_from: None,
            step_scale: 1.0,
            last_cut_epoch: 0,
            last_tick: 0,
        }
    }

    /// Seed used for deterministic wildlife phase offsets.
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// Independent seeded phase offsets `(deer, bird)` in `[0, 1)`.
    #[must_use]
    pub const fn phase_offsets(&self) -> (f32, f32) {
        (self.deer_phase_offset, self.bird_phase_offset)
    }

    /// Authored bank drinking waypoint `[x, z]`.
    #[must_use]
    pub const fn bank_waypoint(&self) -> [f32; 2] {
        self.bank_xz
    }

    /// Authored cover waypoint `[x, z]`.
    #[must_use]
    pub const fn cover_waypoint(&self) -> [f32; 2] {
        self.cover_xz
    }

    /// Committed tick index of the current endpoint.
    #[must_use]
    pub const fn tick(&self) -> u64 {
        self.last_tick
    }

    /// Previous committed deer endpoint.
    #[must_use]
    pub const fn deer_previous(&self) -> DeerEndpoint {
        self.deer_prev
    }

    /// Current committed deer endpoint.
    #[must_use]
    pub const fn deer(&self) -> DeerEndpoint {
        self.deer_curr
    }

    /// Previous committed bird endpoint.
    #[must_use]
    pub const fn bird_previous(&self) -> BirdEndpoint {
        self.bird_prev
    }

    /// Current committed bird endpoint.
    #[must_use]
    pub const fn bird(&self) -> BirdEndpoint {
        self.bird_curr
    }

    /// Apply one effective-tick fauna edit.
    pub fn apply_edit(&mut self, edit: FaunaEdit) {
        match edit {
            FaunaEdit::StepScale(scale) => {
                if scale.is_finite() {
                    self.step_scale = scale.clamp(0.0, 1.0);
                }
            }
        }
    }

    /// Advance wildlife by one fixed world tick (`dt_s` in world seconds) using committed
    /// ENVIRONMENT day phase and wet-weather status.
    pub fn step(&mut self, tick: u64, dt_s: f64, phase: DayPhase, rain_flux: f64) {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "world tick duration fits in f32 without precision loss"
        )]
        let dt = (dt_s as f32).clamp(0.0, 0.1);
        self.last_tick = tick;
        self.deer_prev = self.deer_curr;
        self.bird_prev = self.bird_curr;

        let solar_hour = phase.sample(1.0) * 24.0;
        let is_wet = phase.weather() == WeatherSelection::Rain || rain_flux > 0.0;
        let is_dark = !(DEER_DAYLIGHT_START_H..=DEER_DAYLIGHT_END_H).contains(&solar_hour);
        let wants_cover = is_wet || is_dark;
        let hour_jumped = phase.cut_epoch() != self.last_cut_epoch;
        self.last_cut_epoch = phase.cut_epoch();

        self.step_deer(dt, wants_cover, hour_jumped);
        self.step_bird(dt);
    }

    fn step_deer(&mut self, dt: f32, wants_cover: bool, hour_jumped: bool) {
        let mut curr = self.deer_curr;
        let start_activity = curr.activity;
        curr.achieved_distance_m = 0.0;

        // Re-evaluate intent on every committed tick (and in place on an hour jump).
        if wants_cover {
            match curr.activity {
                DeerActivity::ApproachingBank
                | DeerActivity::SettlingAtBank
                | DeerActivity::Drinking
                | DeerActivity::PausingAfterDrink => {
                    curr.activity = DeerActivity::ReturningToCover;
                }
                DeerActivity::ReturningToCover | DeerActivity::RestingInCover => {}
            }
        } else if curr.activity == DeerActivity::RestingInCover
            && (self.deer_state_time >= DEER_COVER_REST_S || hour_jumped)
        {
            curr.activity = DeerActivity::ApproachingBank;
        }

        if curr.activity != start_activity {
            self.begin_deer_transition(&mut curr);
        }

        // Advance active state in world time (bounded physical rates regardless of solar rate).
        self.deer_state_time += dt;
        match curr.activity {
            DeerActivity::ApproachingBank => {
                let target = self.bank_xz;
                let arrived = self.advance_deer_walk(&mut curr, target, dt, hour_jumped);
                if arrived {
                    curr.activity = DeerActivity::SettlingAtBank;
                    self.begin_deer_transition(&mut curr);
                }
            }
            DeerActivity::SettlingAtBank => {
                // Smoothly align heading directly toward the water while settling.
                let water_yaw = heading_toward(
                    [curr.position[0], curr.position[2]],
                    [-16.0, curr.position[2]],
                );
                curr.yaw = turn_toward(curr.yaw, water_yaw, DEER_MAX_YAW_RATE_RPS * dt);
                place_body(self.ground.0.as_ref(), &mut curr);
                curr.clip_index = DEER_CLIP_IDLE;
                curr.clip_loop = true;
                curr.clip_seconds = (curr.clip_seconds + dt).rem_euclid(DEER_IDLE_DURATION_S);
                curr.hoof_contacts = [true; 4];
                if self.deer_state_time >= DEER_BANK_SETTLE_S {
                    curr.activity = DeerActivity::Drinking;
                    self.begin_deer_transition(&mut curr);
                }
            }
            DeerActivity::Drinking => {
                place_body(self.ground.0.as_ref(), &mut curr);
                curr.clip_index = DEER_CLIP_DRINK;
                curr.clip_loop = false;
                curr.clip_seconds = (curr.clip_seconds + dt).min(DEER_DRINK_DURATION_S);
                curr.hoof_contacts = [true; 4];
                if curr.clip_seconds >= DEER_DRINK_DURATION_S - 1e-4 {
                    curr.activity = DeerActivity::PausingAfterDrink;
                    self.begin_deer_transition(&mut curr);
                }
            }
            DeerActivity::PausingAfterDrink => {
                place_body(self.ground.0.as_ref(), &mut curr);
                curr.clip_index = DEER_CLIP_IDLE;
                curr.clip_loop = true;
                curr.clip_seconds = (curr.clip_seconds + dt).rem_euclid(DEER_IDLE_DURATION_S);
                curr.hoof_contacts = [true; 4];
                if self.deer_state_time >= DEER_POST_DRINK_PAUSE_S {
                    curr.activity = DeerActivity::ReturningToCover;
                    self.begin_deer_transition(&mut curr);
                }
            }
            DeerActivity::ReturningToCover => {
                let target = self.cover_xz;
                let arrived = self.advance_deer_walk(&mut curr, target, dt, hour_jumped);
                if arrived {
                    curr.activity = DeerActivity::RestingInCover;
                    self.begin_deer_transition(&mut curr);
                }
            }
            DeerActivity::RestingInCover => {
                place_body(self.ground.0.as_ref(), &mut curr);
                curr.clip_index = DEER_CLIP_IDLE;
                curr.clip_loop = true;
                curr.clip_seconds = (curr.clip_seconds + dt).rem_euclid(DEER_IDLE_DURATION_S);
                curr.hoof_contacts = [true; 4];
            }
        }

        // Advance active clip cross-fade.
        if let Some(mut from) = self.deer_blend_from {
            self.deer_blend_time += dt;
            if from.looping {
                let dur = deer_clip_duration(from.clip_index);
                from.seconds = (from.seconds + dt).rem_euclid(dur);
            } else {
                let dur = deer_clip_duration(from.clip_index);
                from.seconds = (from.seconds + dt).min(dur);
            }
            let w = (self.deer_blend_time / DEER_BLEND_DURATION_S).clamp(0.0, 1.0);
            if w >= 1.0 {
                self.deer_blend_from = None;
                curr.blend_from = None;
                curr.blend = 1.0;
            } else {
                self.deer_blend_from = Some(from);
                curr.blend_from = Some(from);
                curr.blend = smoothstep(w);
            }
        } else {
            curr.blend_from = None;
            curr.blend = 1.0;
        }

        resolve_hoof_pins(self.ground.0.as_ref(), &mut curr, Some(&self.deer_prev));
        self.deer_curr = curr;
    }

    fn begin_deer_transition(&mut self, curr: &mut DeerEndpoint) {
        let from = ClipSample {
            clip_index: curr.clip_index,
            seconds: curr.clip_seconds,
            looping: curr.clip_loop,
        };
        let (next_clip, next_loop, reset_time) = match curr.activity {
            DeerActivity::ApproachingBank | DeerActivity::ReturningToCover => {
                (DEER_CLIP_WALK, true, false)
            }
            DeerActivity::SettlingAtBank
            | DeerActivity::PausingAfterDrink
            | DeerActivity::RestingInCover => (DEER_CLIP_IDLE, true, true),
            DeerActivity::Drinking => (DEER_CLIP_DRINK, false, true),
        };
        self.deer_state_time = 0.0;
        if from.clip_index == next_clip {
            // Continuing in walk (e.g. turning from approach to cover on rain or night jump):
            // preserve exact gait phase and position continuously!
            curr.clip_index = next_clip;
            curr.clip_loop = next_loop;
        } else {
            self.deer_blend_from = Some(from);
            self.deer_blend_time = 0.0;
            curr.blend_from = Some(from);
            curr.blend = 0.0;
            curr.clip_index = next_clip;
            curr.clip_loop = next_loop;
            if reset_time {
                curr.clip_seconds = 0.0;
            }
        }
    }

    fn advance_deer_walk(
        &self,
        curr: &mut DeerEndpoint,
        target: [f32; 2],
        dt: f32,
        in_place_re_eval: bool,
    ) -> bool {
        let from = Vec2::new(curr.position[0], curr.position[2]);
        let to = Vec2::from(target);
        let diff = to - from;
        let dist = diff.length();
        if dist <= DEER_ARRIVAL_RADIUS_M {
            curr.clip_index = DEER_CLIP_WALK;
            curr.clip_loop = true;
            curr.hoof_contacts = deer_walk_contacts(curr.clip_seconds);
            return true;
        }

        let desired_yaw = heading_toward([from.x, from.y], target);
        let yaw_err = shortest_angle(curr.yaw, desired_yaw);
        // A constrained step constrains the turn that comes with it.
        let previous_yaw = curr.yaw;
        let wanted_turn = shortest_angle(
            previous_yaw,
            turn_toward(
                previous_yaw,
                desired_yaw,
                DEER_MAX_YAW_RATE_RPS * dt * self.step_scale,
            ),
        );
        // The walk clip cannot pivot in place, so turns happen while travelling. With the
        // target behind and the water ahead, the deer backs away from the edge while it turns.
        let heading = Vec2::new(previous_yaw.cos(), -previous_yaw.sin());
        let ahead = from + heading * 0.5;
        let backing =
            yaw_err.abs() > PI * 0.5 && self.ground.0.water_level(ahead.x, ahead.y).is_some();
        let speed = if backing {
            -DEER_BACK_SPEED_MPS
        } else {
            DEER_WALK_SPEED_MPS * yaw_err.abs().cos().clamp(0.6, 1.0)
        };
        let desired_step_len = if in_place_re_eval {
            0.0
        } else {
            (speed * dt).clamp(-dist, dist)
        };
        let start = *curr;
        let mut resolved = from;
        // The body turns only as far as the hooves still held on the ground allow.
        for share in [1.0, 0.75, 0.5, 0.25, 0.0] {
            *curr = start;
            curr.yaw = previous_yaw + wanted_turn * share;
            let forward_xz = Vec2::new(curr.yaw.cos(), -curr.yaw.sin());
            let desired_xz = from + forward_xz * desired_step_len;
            // C03 physics/clearance resolution: apply step_scale and obstacle clearance.
            resolved = resolve_deer_step(self.ground.0.as_ref(), from, desired_xz, self.step_scale);
            let achieved_dist = resolved.distance(from);
            curr.achieved_distance_m = achieved_dist;
            curr.position = [resolved.x, 0.0, resolved.y];
            // Advance walk phase by the achieved ground distance over the distance per cycle,
            // backwards when the body backs up. A shortened step advances proportionally less;
            // a blocked step consumes zero stride.
            let signed = if (resolved - from).dot(forward_xz) < 0.0 {
                -achieved_dist
            } else {
                achieved_dist
            };
            curr.clip_index = DEER_CLIP_WALK;
            curr.clip_loop = true;
            let delta_cycles = signed / DEER_WALK_CYCLE_M;
            curr.clip_seconds = (curr.clip_seconds + delta_cycles * DEER_WALK_DURATION_S)
                .rem_euclid(DEER_WALK_DURATION_S);
            curr.hoof_contacts = deer_walk_contacts(curr.clip_seconds);
            if held_hooves_fit(curr, &self.deer_curr) {
                break;
            }
        }
        place_body(self.ground.0.as_ref(), curr);
        resolved.distance(to) <= DEER_ARRIVAL_RADIUS_M
    }

    fn step_bird(&mut self, dt: f32) {
        let mut curr = self.bird_curr;
        self.bird_state_time += dt;
        let perch_hold_s = 0.45 + 0.35 * self.bird_phase_offset;

        match curr.activity {
            BirdActivity::Perched => {
                curr.position = self.perch_pos;
                curr.pitch = 0.0;
                curr.roll = 0.0;
                curr.clip_index = BIRD_CLIP_TAKEOFF;
                curr.clip_loop = false;
                curr.clip_seconds = 0.0;
                if self.bird_state_time >= perch_hold_s {
                    curr.activity = BirdActivity::TakingOff;
                    self.bird_state_time = 0.0;
                }
            }
            BirdActivity::TakingOff => {
                curr.clip_index = BIRD_CLIP_TAKEOFF;
                curr.clip_loop = false;
                curr.clip_seconds = (curr.clip_seconds + dt).min(BIRD_TAKEOFF_DURATION_S);
                // First 0.9 s is crouch/unfold on perch; last 0.9 s launches upward & outward over the pool.
                let launch_t =
                    ((curr.clip_seconds - 0.85) / (BIRD_TAKEOFF_DURATION_S - 0.85)).clamp(0.0, 1.0);
                let ease = launch_t * launch_t * (3.0 - 2.0 * launch_t);
                let launch_target = bird_orbit_position(self.bird_orbit_angle);
                let start = Vec3::from(self.perch_pos);
                let pos = start.lerp(launch_target, ease)
                    + Vec3::new(0.0, 0.35 * (launch_t * PI).sin(), 0.0);
                let vel = pos - Vec3::from(curr.position);
                curr.position = pos.to_array();
                if vel.length_squared() > 1e-6 {
                    curr.yaw = (-vel.z).atan2(vel.x);
                    curr.pitch = (vel.y / vel.x.hypot(vel.z).max(0.1))
                        .atan()
                        .clamp(-0.35, 0.45);
                }
                curr.roll = 0.0;
                if curr.clip_seconds >= BIRD_TAKEOFF_DURATION_S - 1e-4 {
                    self.begin_bird_transition(
                        &mut curr,
                        BirdActivity::Flapping,
                        BIRD_CLIP_FLAP,
                        true,
                    );
                }
            }
            BirdActivity::Flapping => {
                let speed_rad_s = 0.56;
                self.bird_orbit_angle = (self.bird_orbit_angle + speed_rad_s * dt).rem_euclid(TAU);
                let pos = bird_orbit_position(self.bird_orbit_angle);
                let tangent = bird_orbit_tangent(self.bird_orbit_angle);
                curr.position = pos.to_array();
                curr.yaw = (-tangent.z).atan2(tangent.x);
                curr.pitch = (tangent.y / tangent.x.hypot(tangent.z).max(0.1))
                    .atan()
                    .clamp(-0.28, 0.32);
                curr.roll = 0.20;
                curr.clip_index = BIRD_CLIP_FLAP;
                curr.clip_loop = true;
                curr.clip_seconds = (curr.clip_seconds + dt).rem_euclid(BIRD_FLAP_DURATION_S);
                if self.bird_state_time >= BIRD_FLAP_DURATION_PHASE_S {
                    self.begin_bird_transition(
                        &mut curr,
                        BirdActivity::Gliding,
                        BIRD_CLIP_GLIDE,
                        true,
                    );
                }
            }
            BirdActivity::Gliding => {
                let speed_rad_s = 0.48;
                self.bird_orbit_angle = (self.bird_orbit_angle + speed_rad_s * dt).rem_euclid(TAU);
                let pos = bird_orbit_position(self.bird_orbit_angle);
                let tangent = bird_orbit_tangent(self.bird_orbit_angle);
                curr.position = pos.to_array();
                curr.yaw = (-tangent.z).atan2(tangent.x);
                curr.pitch = (tangent.y / tangent.x.hypot(tangent.z).max(0.1))
                    .atan()
                    .clamp(-0.22, 0.20);
                curr.roll = 0.28;
                curr.clip_index = BIRD_CLIP_GLIDE;
                curr.clip_loop = true;
                curr.clip_seconds = (curr.clip_seconds + dt).rem_euclid(BIRD_GLIDE_DURATION_S);
                if self.bird_state_time >= BIRD_GLIDE_DURATION_PHASE_S {
                    self.begin_bird_transition(
                        &mut curr,
                        BirdActivity::Flapping,
                        BIRD_CLIP_FLAP,
                        true,
                    );
                }
            }
        }

        if let Some(mut from) = self.bird_blend_from {
            self.bird_blend_time += dt;
            let dur = bird_clip_duration(from.clip_index);
            if from.looping {
                from.seconds = (from.seconds + dt).rem_euclid(dur);
            } else {
                from.seconds = (from.seconds + dt).min(dur);
            }
            let w = (self.bird_blend_time / BIRD_BLEND_DURATION_S).clamp(0.0, 1.0);
            if w >= 1.0 {
                self.bird_blend_from = None;
                curr.blend_from = None;
                curr.blend = 1.0;
            } else {
                self.bird_blend_from = Some(from);
                curr.blend_from = Some(from);
                curr.blend = smoothstep(w);
            }
        } else {
            curr.blend_from = None;
            curr.blend = 1.0;
        }

        self.bird_curr = curr;
    }

    fn begin_bird_transition(
        &mut self,
        curr: &mut BirdEndpoint,
        next_activity: BirdActivity,
        next_clip: usize,
        next_loop: bool,
    ) {
        let from = ClipSample {
            clip_index: curr.clip_index,
            seconds: curr.clip_seconds,
            looping: curr.clip_loop,
        };
        curr.activity = next_activity;
        curr.clip_index = next_clip;
        curr.clip_loop = next_loop;
        curr.clip_seconds = 0.0;
        self.bird_state_time = 0.0;
        self.bird_blend_from = Some(from);
        self.bird_blend_time = 0.0;
        curr.blend_from = Some(from);
        curr.blend = 0.0;
    }

    /// Interpolate the deer's [`AnimationSample`] at presentation fraction `alpha` in `[0, 1]`.
    #[must_use]
    pub fn deer_sample(&self, alpha: f32) -> AnimationSample {
        let a = alpha.clamp(0.0, 1.0);
        let p0 = self.deer_prev;
        let p1 = self.deer_curr;
        let pos = Vec3::from(p0.position).lerp(Vec3::from(p1.position), a);
        let yaw = p0.yaw + shortest_angle(p0.yaw, p1.yaw) * a;
        let pitch = p0.pitch + (p1.pitch - p0.pitch) * a;
        let rot = Quat::from_rotation_y(yaw) * Quat::from_rotation_z(pitch);
        let (clip_seconds, blend_from, blend) = interpolate_clip_sample(
            p0.clip_index,
            p0.clip_seconds,
            p0.clip_loop,
            p0.blend,
            p1.clip_index,
            p1.clip_seconds,
            p1.clip_loop,
            p1.blend_from,
            p1.blend,
            deer_clip_duration(p1.clip_index),
            a,
        );
        let blend_from = interpolate_blend_from(p0.blend_from, blend_from, a, deer_clip_duration);
        let mut at = p1;
        at.position = pos.to_array();
        at.yaw = yaw;
        at.pitch = pitch;
        at.clip_seconds = clip_seconds;
        at.blend_from = blend_from;
        at.blend = blend;
        let reach = self.deer_reach(&p0, &p1, &at, a);
        AnimationSample {
            clip_index: p1.clip_index,
            clip_seconds,
            clip_loop: p1.clip_loop,
            blend_from,
            blend,
            translation: pos.to_array(),
            rotation: rot.to_array(),
            active: true,
            casts_shadows: true,
            reach,
        }
    }

    /// Hoof placements at presentation fraction `a`: every hoof keeps its clip clearance above
    /// the ground plane under it, and a stance hoof is drawn to its held point.
    fn deer_reach(
        &self,
        p0: &DeerEndpoint,
        p1: &DeerEndpoint,
        at: &DeerEndpoint,
        a: f32,
    ) -> [Option<LimbReach>; MAX_LIMB_REACHES] {
        let mut out = [None; MAX_LIMB_REACHES];
        for (hoof, slot) in out.iter_mut().enumerate() {
            let (pin, weight) = if p1.pin_weights[hoof] > 0.0 {
                let from = if p0.pin_weights[hoof] > 0.0
                    && same_point(p0.hoof_pins[hoof], p1.hoof_pins[hoof])
                {
                    p0.pin_weights[hoof]
                } else {
                    0.0
                };
                (p1.hoof_pins[hoof], from + (p1.pin_weights[hoof] - from) * a)
            } else {
                (p0.hoof_pins[hoof], p0.pin_weights[hoof] * (1.0 - a))
            };
            let [x, z] = if weight > 0.0 {
                [pin[0], pin[2]]
            } else {
                model_to_world_xz(at, deer_hoof_model_xz(at, hoof))
            };
            let (h, n) = self.ground.0.ground_sample(x, z);
            let n = Vec3::from(n).normalize_or(Vec3::Y);
            // A standing hoof (idle or drinking) rests on the ground under its clip position.
            let (pin, weight) =
                if weight <= 0.0 && at.hoof_contacts[hoof] && at.clip_index != DEER_CLIP_WALK {
                    ([x, h, z], 1.0)
                } else {
                    (pin, weight)
                };
            #[expect(clippy::cast_possible_truncation, reason = "four hooves")]
            let effector = DEER_HOOF_JOINTS[hoof] as u16;
            *slot = Some(LimbReach {
                effector,
                ground: [n.x, n.y, n.z, -n.dot(Vec3::new(x, h, z))],
                pin,
                pin_weight: weight.clamp(0.0, 1.0),
            });
        }
        out
    }

    /// Interpolate the bird's [`AnimationSample`] at presentation fraction `alpha` in `[0, 1]`.
    #[must_use]
    pub fn bird_sample(&self, alpha: f32) -> AnimationSample {
        let a = alpha.clamp(0.0, 1.0);
        let p0 = self.bird_prev;
        let p1 = self.bird_curr;
        let pos = Vec3::from(p0.position).lerp(Vec3::from(p1.position), a);
        let yaw = p0.yaw + shortest_angle(p0.yaw, p1.yaw) * a;
        let pitch = p0.pitch + (p1.pitch - p0.pitch) * a;
        let roll = p0.roll + (p1.roll - p0.roll) * a;
        let rot =
            Quat::from_rotation_y(yaw) * Quat::from_rotation_z(pitch) * Quat::from_rotation_x(roll);
        let (clip_seconds, blend_from, blend) = interpolate_clip_sample(
            p0.clip_index,
            p0.clip_seconds,
            p0.clip_loop,
            p0.blend,
            p1.clip_index,
            p1.clip_seconds,
            p1.clip_loop,
            p1.blend_from,
            p1.blend,
            bird_clip_duration(p1.clip_index),
            a,
        );
        let blend_from = interpolate_blend_from(p0.blend_from, blend_from, a, bird_clip_duration);
        AnimationSample {
            clip_index: p1.clip_index,
            clip_seconds,
            clip_loop: p1.clip_loop,
            blend_from,
            blend,
            translation: pos.to_array(),
            rotation: rot.to_array(),
            active: true,
            casts_shadows: true,
            reach: [None; MAX_LIMB_REACHES],
        }
    }
}

/// Named bank-scene scenarios exercised by WP2.1, WP2.2 and WP2.3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaunaScenario {
    /// Ordinary daylight: deer approaches, pauses, drinks and leaves; bird takes off, flaps and glides.
    Visit,
    /// Accelerated daylight (`DayRate::TimeLapse` / `Fastest`): Sun sweeps while strides and wingbeats stay physical.
    Timelapse,
    /// Held daylight hour in clear weather: approaching deer continues to the bank and drinks.
    Clear,
    /// Same held daylight hour with rain edited mid-approach: deer turns back toward cover on rain's effective tick.
    Rain,
}

impl FaunaScenario {
    /// Parse a scenario name from CLI/environment or browser arguments.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "visit" | "bank-visit" => Some(Self::Visit),
            "timelapse" | "bank-timelapse" => Some(Self::Timelapse),
            "clear" | "bank-clear" => Some(Self::Clear),
            "rain" | "bank-rain" => Some(Self::Rain),
            _ => None,
        }
    }

    /// Emit deterministic effective-tick `ENVIRONMENT` commands for this scenario.
    pub fn edits(self, tick: u64, out: &mut Vec<crate::simulation::Command>) {
        use thrum_cloud_model::{DayChange, DayEdit, DayRate};
        let changes: &[DayChange] = match self {
            Self::Visit => match tick {
                1 => &[
                    DayChange::Jump(16.3 / 24.0),
                    DayChange::Hold(false),
                    DayChange::Rate(DayRate::Ordinary),
                    DayChange::Weather(WeatherSelection::Clear),
                ],
                _ => &[],
            },
            Self::Timelapse => match tick {
                1 => &[
                    DayChange::Jump(15.2 / 24.0),
                    DayChange::Hold(false),
                    DayChange::Rate(DayRate::Fastest),
                    DayChange::Weather(WeatherSelection::Clear),
                ],
                _ => &[],
            },
            Self::Clear => match tick {
                1 => &[
                    DayChange::Jump(16.2 / 24.0),
                    DayChange::Hold(true),
                    DayChange::Weather(WeatherSelection::Clear),
                ],
                _ => &[],
            },
            Self::Rain => match tick {
                1 => &[
                    DayChange::Jump(16.2 / 24.0),
                    DayChange::Hold(true),
                    DayChange::Weather(WeatherSelection::Clear),
                ],
                // Rain starts on effective tick 90 while deer is approaching the bank.
                90 => &[DayChange::Weather(WeatherSelection::Rain)],
                _ => &[],
            },
        };
        out.extend(
            changes
                .iter()
                .copied()
                .map(|change| crate::simulation::Command::EditForestDay(DayEdit { tick, change })),
        );
    }
}

/// Committed wildlife states the world has published, newest last, read by the skinned draw
/// drivers by the tick they present. A threaded world may publish a tick before the renderer
/// presents it, so drawing reads the state committed at the presented tick, not the newest.
#[derive(Clone, Default)]
pub struct FaunaFeed {
    inner: Arc<RwLock<VecDeque<Arc<FaunaState>>>>,
}

/// Published states kept for presentation; a world runs at most a few ticks ahead.
const FAUNA_FEED_DEPTH: usize = 32;

impl FaunaFeed {
    /// Create an empty feed updated on each world publication.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Publish a committed wildlife state from `PublishedPage`. A tick at or before a kept one
    /// starts a new branch (restore or replay), so the kept states after it are dropped.
    pub fn publish(&self, state: Arc<FaunaState>) {
        if let Ok(mut ring) = self.inner.write() {
            while ring.back().is_some_and(|kept| kept.tick() >= state.tick()) {
                ring.pop_back();
            }
            if ring.len() == FAUNA_FEED_DEPTH {
                ring.pop_front();
            }
            ring.push_back(state);
        }
    }

    /// Read the newest published wildlife state.
    #[must_use]
    pub fn latest(&self) -> Option<Arc<FaunaState>> {
        self.inner.read().ok().and_then(|ring| ring.back().cloned())
    }

    /// Read the state committed at the presented `tick`: the newest kept state at or before
    /// it, or the oldest kept state when presentation trails the kept window.
    #[must_use]
    pub fn at_tick(&self, tick: u64) -> Option<Arc<FaunaState>> {
        let ring = self.inner.read().ok()?;
        ring.iter()
            .rev()
            .find(|state| state.tick() <= tick)
            .or_else(|| ring.front())
            .cloned()
    }

    /// Deer pose a draw at `time` submits.
    #[must_use]
    pub fn deer_sample(&self, time: EffectTime) -> AnimationSample {
        self.at_tick(time.tick)
            .map_or_else(AnimationSample::default, |state| {
                state.deer_sample(time.alpha)
            })
    }

    /// Bird pose a draw at `time` submits.
    #[must_use]
    pub fn bird_sample(&self, time: EffectTime) -> AnimationSample {
        self.at_tick(time.tick)
            .map_or_else(AnimationSample::default, |state| {
                state.bird_sample(time.alpha)
            })
    }
}

/// Boundary error returned by wildlife preparation, witness and cost routines.
#[derive(Debug)]
pub struct FaunaError(String);

impl FaunaError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for FaunaError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.0)
    }
}

impl std::error::Error for FaunaError {}

/// Build the [`CookedAssets`] contribution for the selected FOREST-ASSETS WP3 deer and bird.
///
/// # Errors
/// Returns a cooked-asset configuration error if the store cannot be opened.
pub fn prepare_fauna_assets(
    source: CookedSource,
    feed: FaunaFeed,
    isolate_skin_draw: bool,
) -> Result<CookedAssets, FaunaError> {
    let deer_feed = feed.clone();
    let deer_geom = MeshPlacement::new("deer/skin", "deer_coat")
        .detail_normal("deer_coat_normal")
        .material(CookedMaterial {
            base_colour: [1.0, 1.0, 1.0, 1.0],
            roughness: 0.86,
            metalness: 0.0,
        });
    let deer = SkinnedPlacement::new(deer_geom, "deer/skeleton", "deer_idle/clip")
        .with_clips(["deer_walk/clip", "deer_drink/clip"])
        .with_far_distance(32.0)
        .driven_by(move |time: EffectTime| deer_feed.deer_sample(time));

    let bird_feed = feed;
    let bird_geom = MeshPlacement::new("bird/skin", "bird_plumage")
        .detail_normal("bird_plumage_normal")
        .material(CookedMaterial {
            base_colour: [1.0, 1.0, 1.0, 1.0],
            roughness: 0.84,
            metalness: 0.0,
        });
    let bird = SkinnedPlacement::new(bird_geom, "bird/skeleton", "bird_takeoff/clip")
        .with_clips(["bird_flap/clip", "bird_glide/clip"])
        .with_far_distance(32.0)
        .driven_by(move |time: EffectTime| bird_feed.bird_sample(time));

    let mut config = CookedConfig::new(source, Vec::new());
    config.skinned = vec![deer, bird];
    config.isolate_skin_draw = isolate_skin_draw;
    CookedAssets::new(config).map_err(|e| FaunaError::new(e.to_string()))
}

/// Snapshot of the committed wildlife state for T2 capture receipts.
#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
#[must_use]
pub fn observe(state: &FaunaState) -> serde_json::Value {
    let deer = state.deer();
    let bird = state.bird();
    serde_json::json!({
        "tick": state.tick(),
        "seed": state.seed(),
        "deer": {
            "activity": deer.activity,
            "position": deer.position,
            "yaw": deer.yaw,
            "pitch": deer.pitch,
            "clip_index": deer.clip_index,
            "clip_seconds": deer.clip_seconds,
            "blend": deer.blend,
            "hoof_contacts": deer.hoof_contacts,
            "achieved_distance_m": deer.achieved_distance_m,
        },
        "bird": {
            "activity": bird.activity,
            "position": bird.position,
            "yaw": bird.yaw,
            "pitch": bird.pitch,
            "roll": bird.roll,
            "clip_index": bird.clip_index,
            "clip_seconds": bird.clip_seconds,
            "blend": bird.blend,
        }
    })
}

fn seeded_offsets(seed: u64) -> (f32, f32) {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut next = || {
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let bits = z ^ (z >> 31);
        #[expect(
            clippy::cast_precision_loss,
            reason = "24-bit mantissa maps cleanly into [0, 1)"
        )]
        let u = ((bits >> 40) as f32) / ((1_u32 << 24) as f32);
        u
    };
    let a = next();
    let mut b = next();
    // Guarantee independent non-synchronized wildlife offsets.
    if (a - b).abs() < 0.25 {
        b = (b + 0.37).rem_euclid(1.0);
    }
    (a, b)
}

/// Where the deer stands to drink: on the approach line from cover, the root position whose
/// lowered muzzle (the cooked drink clip's lowest point, through the bank-slope pitch and the
/// water-facing heading) meets the river surface, with the hooves no deeper than a wade.
fn find_bank_drinking_spot(
    ground: &dyn FaunaGround,
    cover: [f32; 2],
    channel_probe: [f32; 2],
) -> [f32; 2] {
    const STEPS: usize = 400;
    // Clip muzzle height aimed for above the surface. Drawn, the forelegs bend to reach the
    // lower bank and settle the body a few centimetres more, which dips the muzzle in.
    const MUZZLE_AIM_M: f32 = 0.015;
    let muzzle = Vec3::from(DEER_DRINK_MUZZLE);
    let mut best: Option<([f32; 2], f32)> = None;
    let mut last_dry = cover;
    for i in 1..=STEPS {
        #[expect(clippy::cast_precision_loss, reason = "small step count")]
        let t = i as f32 / STEPS as f32;
        let p = lerp_xz(cover, channel_probe, t);
        let (h, _) = ground.ground_sample(p[0], p[1]);
        if let Some(water) = ground.water_level(p[0], p[1]) {
            if water - h > 0.08 {
                break;
            }
        } else {
            last_dry = p;
        }
        let yaw = heading_toward(p, [channel_probe[0], p[1]]);
        let (body_y, pitch) = body_on_ground(ground, p, yaw);
        let rot = Quat::from_rotation_y(yaw) * Quat::from_rotation_z(pitch);
        let tip = Vec3::new(p[0], body_y, p[1]) + rot * muzzle;
        let Some(water) = ground.water_level(tip.x, tip.z) else {
            continue;
        };
        let wading = [2_usize, 3].iter().any(|&hoof| {
            let model = if hoof == 2 {
                [0.52, -0.105]
            } else {
                [0.16, 0.105]
            };
            let (s, c) = yaw.sin_cos();
            let x = p[0] + c * model[0] + s * model[1];
            let z = p[1] - s * model[0] + c * model[1];
            ground
                .water_level(x, z)
                .is_some_and(|w| w - ground.ground_sample(x, z).0 > DEER_MAX_WADE_M)
        });
        if wading {
            continue;
        }
        let miss = (tip.y - (water + MUZZLE_AIM_M)).abs();
        if best.is_none_or(|(_, m)| miss < m) {
            best = Some((p, miss));
        }
    }
    best.map_or(last_dry, |(p, _)| p)
}

fn resolve_deer_step(ground: &dyn FaunaGround, from: Vec2, desired: Vec2, step_scale: f32) -> Vec2 {
    let scaled = from + (desired - from) * step_scale.clamp(0.0, 1.0);
    let mut candidate = scaled;
    // Keep authored clearance from boulders and deadwood.
    for &(center, radius) in ground.obstacles() {
        let c = Vec2::from(center);
        let d = candidate - c;
        let len = d.length();
        if len < radius && len > 1e-5 {
            candidate = c + d * (radius / len);
        }
    }
    // Never step into deep water.
    if let Some(water_y) = ground.water_level(candidate.x, candidate.y) {
        let (h, _) = ground.ground_sample(candidate.x, candidate.y);
        if water_y - h > 0.08 {
            return from;
        }
    }
    candidate
}

/// Stance fraction `[0, 1)` of each hoof (`[bl, br, fl, fr]`) at a walk clip time, or `None`
/// in swing, from the cooked `deer_walk` clip's lateral-sequence stance windows.
#[must_use]
pub fn deer_walk_stance(clip_seconds: f32) -> [Option<f32>; 4] {
    let phase = (clip_seconds / DEER_WALK_DURATION_S).rem_euclid(1.0);
    DEER_WALK_HOOF_OFFSETS.map(|offset| {
        let local = (phase + offset).rem_euclid(1.0);
        (local < DEER_WALK_STANCE_DUTY).then_some(local / DEER_WALK_STANCE_DUTY)
    })
}

/// Hoof stance contacts (`[bl, br, fl, fr]`) at a walk clip time.
#[must_use]
pub fn deer_walk_contacts(clip_seconds: f32) -> [bool; 4] {
    deer_walk_stance(clip_seconds).map(|stance| stance.is_some())
}

/// Model-space `[x, z]` of a hoof under the endpoint's clips (blended as drawn), used to find
/// the ground under it.
fn deer_hoof_model_xz(endpoint: &DeerEndpoint, hoof: usize) -> [f32; 2] {
    let to = clip_hoof_model_xz(endpoint.clip_index, endpoint.clip_seconds, hoof);
    match endpoint.blend_from {
        Some(from) => {
            let from = clip_hoof_model_xz(from.clip_index, from.seconds, hoof);
            lerp_xz(from, to, endpoint.blend)
        }
        None => to,
    }
}

fn clip_hoof_model_xz(clip_index: usize, seconds: f32, hoof: usize) -> [f32; 2] {
    match clip_index {
        DEER_CLIP_WALK => deer_walk_stance(seconds)[hoof]
            .map_or(DEER_HOOF_REST_XZ[hoof], |stance| {
                walk_stance_hoof_xz(hoof, stance)
            }),
        // The drink clip braces the forelegs apart (`fl` forward, `fr` back).
        DEER_CLIP_DRINK => match hoof {
            2 => [0.52, DEER_HOOF_REST_XZ[2][1]],
            3 => [0.16, DEER_HOOF_REST_XZ[3][1]],
            _ => DEER_HOOF_REST_XZ[hoof],
        },
        _ => DEER_HOOF_REST_XZ[hoof],
    }
}

/// Largest horizontal distance a held hoof may sit from its clip position before the body
/// stops turning about it, in metres.
const DEER_HELD_HOOF_TOLERANCE_M: f32 = 0.2;

/// Whether every hoof still held from `prev` stays within reach of its clip position at `curr`.
fn held_hooves_fit(curr: &DeerEndpoint, prev: &DeerEndpoint) -> bool {
    let stance = deer_walk_stance(curr.clip_seconds);
    (0..4).all(|hoof| {
        let held = prev.clip_index == DEER_CLIP_WALK
            && prev.hoof_contacts[hoof]
            && prev.pin_weights[hoof] > 0.0;
        match (held, stance[hoof]) {
            (true, Some(fraction)) => {
                let [x, z] = model_to_world_xz(curr, walk_stance_hoof_xz(hoof, fraction));
                let pin = prev.hoof_pins[hoof];
                Vec2::new(x - pin[0], z - pin[2]).length() <= DEER_HELD_HOOF_TOLERANCE_M
            }
            _ => true,
        }
    })
}

/// Model-space `[x, z]` of a walk stance hoof at its stance fraction.
fn walk_stance_hoof_xz(hoof: usize, stance: f32) -> [f32; 2] {
    [
        DEER_HOOF_REST_XZ[hoof][0] + DEER_WALK_STANCE_SWEEP_M * (0.5 - stance),
        DEER_WALK_TOUCHDOWN_Z[hoof],
    ]
}

/// Swing fraction `[0, 1)` of each hoof at a walk clip time, or `None` in stance.
fn deer_walk_swing(clip_seconds: f32) -> [Option<f32>; 4] {
    let phase = (clip_seconds / DEER_WALK_DURATION_S).rem_euclid(1.0);
    DEER_WALK_HOOF_OFFSETS.map(|offset| {
        let local = (phase + offset).rem_euclid(1.0);
        (local >= DEER_WALK_STANCE_DUTY)
            .then(|| (local - DEER_WALK_STANCE_DUTY) / (1.0 - DEER_WALK_STANCE_DUTY))
    })
}

/// World `[x, z]` of a model-space ground point (`y = 0`) under the endpoint's root
/// transform, including the body pitch on a slope.
fn model_to_world_xz(endpoint: &DeerEndpoint, model_xz: [f32; 2]) -> [f32; 2] {
    let rotation = Quat::from_rotation_y(endpoint.yaw) * Quat::from_rotation_z(endpoint.pitch);
    let world = Vec3::from(endpoint.position) + rotation * Vec3::new(model_xz[0], 0.0, model_xz[1]);
    [world.x, world.z]
}

/// Resolve each hoof's held ground point for a committed walk endpoint. A hoof that touches
/// down takes the ground point under its clip position; through stance it keeps that point,
/// so turning, shortened and blocked steps cannot slide it. Outside the walk the hooves are
/// placed on the ground under the clip pose with no held point.
fn resolve_hoof_pins(
    ground: &dyn FaunaGround,
    curr: &mut DeerEndpoint,
    prev: Option<&DeerEndpoint>,
) {
    let walking = curr.clip_index == DEER_CLIP_WALK;
    let stance = if walking {
        deer_walk_stance(curr.clip_seconds)
    } else {
        [None; 4]
    };
    // A walk cross-fading out releases its held points with the fade.
    let walk_share = if walking {
        match curr.blend_from {
            Some(from) if from.clip_index != DEER_CLIP_WALK => curr.blend,
            _ => 1.0,
        }
    } else {
        0.0
    };
    let swing = if walking {
        deer_walk_swing(curr.clip_seconds)
    } else {
        [None; 4]
    };
    for hoof in 0..4 {
        let held = prev.filter(|p| p.pin_weights[hoof] > 0.0);
        match stance[hoof] {
            Some(_) if held.is_some_and(|p| p.hoof_contacts[hoof]) => {
                curr.hoof_pins[hoof] = held.map_or(curr.hoof_pins[hoof], |p| p.hoof_pins[hoof]);
                curr.pin_weights[hoof] = walk_share.max(1e-3);
            }
            Some(fraction) => {
                // Touchdown: hold the ground under the clip's hoof for the rest of stance.
                let [x, z] = model_to_world_xz(curr, walk_stance_hoof_xz(hoof, fraction));
                curr.hoof_pins[hoof] = [x, ground.ground_sample(x, z).0, z];
                curr.pin_weights[hoof] = walk_share.max(1e-3);
            }
            None => {
                if let Some(p) = prev {
                    curr.hoof_pins[hoof] = p.hoof_pins[hoof];
                }
                // Lift-off: the hoof rises from its held point and lets go early in swing.
                curr.pin_weights[hoof] = match (held, swing[hoof]) {
                    (Some(_), Some(fraction)) if fraction < DEER_PIN_RELEASE => {
                        walk_share * (1.0 - smoothstep(fraction / DEER_PIN_RELEASE))
                    }
                    _ => 0.0,
                };
            }
        }
    }
    if !walking {
        curr.hoof_contacts = [true; 4];
        // Leaving the walk, the clip blends the hooves into the standing pose: a hoof that was
        // in swing lands over the blend, and a held hoof lets go of its point with the blend.
        if let Some(from) = curr
            .blend_from
            .filter(|from| from.clip_index == DEER_CLIP_WALK)
        {
            let from_stance = deer_walk_stance(from.seconds);
            for (hoof, stance) in from_stance.iter().enumerate() {
                curr.hoof_contacts[hoof] = stance.is_some();
                if let Some(p) = prev.filter(|p| p.pin_weights[hoof] > 0.0 && stance.is_some()) {
                    curr.hoof_pins[hoof] = p.hoof_pins[hoof];
                    curr.pin_weights[hoof] = (1.0 - curr.blend).clamp(0.0, 1.0);
                }
            }
        }
    }
}

fn bird_orbit_position(angle: f32) -> Vec3 {
    // Wide natural soaring oval over the quiet reflective pool and western skyline,
    // staying clearly legible in the gameplay bank framing.
    let cx = -18.5;
    let cz = -7.5;
    let rx = 5.5;
    let rz = 4.0;
    let x = cx + rx * angle.cos();
    let z = cz + rz * angle.sin();
    let y = 10.6 + 0.8 * (angle + 0.5).sin();
    Vec3::new(x, y, z)
}

fn bird_orbit_tangent(angle: f32) -> Vec3 {
    let dx = -5.5 * angle.sin();
    let dz = 4.0 * angle.cos();
    let dy = 0.8 * (angle + 0.5).cos();
    Vec3::new(dx, dy, dz)
}

fn deer_clip_duration(clip_index: usize) -> f32 {
    match clip_index {
        DEER_CLIP_WALK => DEER_WALK_DURATION_S,
        DEER_CLIP_DRINK => DEER_DRINK_DURATION_S,
        _ => DEER_IDLE_DURATION_S,
    }
}

fn bird_clip_duration(clip_index: usize) -> f32 {
    match clip_index {
        BIRD_CLIP_FLAP => BIRD_FLAP_DURATION_S,
        BIRD_CLIP_GLIDE => BIRD_GLIDE_DURATION_S,
        _ => BIRD_TAKEOFF_DURATION_S,
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "interpolates two committed clip endpoints at presentation alpha"
)]
fn interpolate_clip_sample(
    prev_clip: usize,
    prev_seconds: f32,
    _prev_loop: bool,
    prev_blend: f32,
    curr_clip: usize,
    curr_seconds: f32,
    curr_loop: bool,
    curr_blend_from: Option<ClipSample>,
    curr_blend: f32,
    curr_duration: f32,
    alpha: f32,
) -> (f32, Option<ClipSample>, f32) {
    let seconds = if prev_clip == curr_clip {
        if curr_loop {
            let mut delta = curr_seconds - prev_seconds;
            if delta < -0.5 * curr_duration {
                delta += curr_duration;
            } else if delta > 0.5 * curr_duration {
                delta -= curr_duration;
            }
            (prev_seconds + delta * alpha).rem_euclid(curr_duration)
        } else {
            prev_seconds + (curr_seconds - prev_seconds) * alpha
        }
    } else {
        curr_seconds
    };
    let blend = if prev_clip == curr_clip {
        prev_blend + (curr_blend - prev_blend) * alpha
    } else {
        curr_blend * alpha
    };
    (seconds, curr_blend_from, blend.clamp(0.0, 1.0))
}

/// The cross-fade source at presentation fraction `alpha`: its clip time advances between the
/// two endpoints like the active clip's, so a fade stays continuous across tick boundaries.
fn interpolate_blend_from(
    prev: Option<ClipSample>,
    curr: Option<ClipSample>,
    alpha: f32,
    duration: impl Fn(usize) -> f32,
) -> Option<ClipSample> {
    let curr = curr?;
    let Some(prev) = prev.filter(|p| p.clip_index == curr.clip_index) else {
        return Some(curr);
    };
    let span = duration(curr.clip_index);
    let mut delta = curr.seconds - prev.seconds;
    if curr.looping {
        if delta < -0.5 * span {
            delta += span;
        } else if delta > 0.5 * span {
            delta -= span;
        }
    }
    let seconds = prev.seconds + delta * alpha;
    Some(ClipSample {
        seconds: if curr.looping {
            seconds.rem_euclid(span)
        } else {
            seconds
        },
        ..curr
    })
}

fn heading_toward(from: [f32; 2], to: [f32; 2]) -> f32 {
    let dx = to[0] - from[0];
    let dz = to[1] - from[1];
    (-dz).atan2(dx)
}

fn shortest_angle(from: f32, to: f32) -> f32 {
    let mut diff = (to - from).rem_euclid(TAU);
    if diff > PI {
        diff -= TAU;
    }
    diff
}

fn turn_toward(current: f32, target: f32, max_delta: f32) -> f32 {
    let diff = shortest_angle(current, target);
    current + diff.clamp(-max_delta, max_delta)
}

/// Root height and pitch that rest the body on the ground under its fore and hind hooves,
/// so a bank that steepens or flattens under the animal stays within each leg's reach.
fn body_on_ground(ground: &dyn FaunaGround, xz: [f32; 2], yaw: f32) -> (f32, f32) {
    let endpoint = DeerEndpoint {
        activity: DeerActivity::RestingInCover,
        position: [xz[0], 0.0, xz[1]],
        yaw,
        pitch: 0.0,
        clip_index: DEER_CLIP_IDLE,
        clip_seconds: 0.0,
        clip_loop: true,
        blend_from: None,
        blend: 1.0,
        hoof_contacts: [true; 4],
        hoof_pins: [[0.0; 3]; 4],
        pin_weights: [0.0; 4],
        achieved_distance_m: 0.0,
    };
    let height = |hoof: usize| {
        let [x, z] = model_to_world_xz(&endpoint, DEER_HOOF_REST_XZ[hoof]);
        ground.ground_sample(x, z).0
    };
    let hind = f32::midpoint(height(0), height(1));
    let fore = f32::midpoint(height(2), height(3));
    let span = DEER_HOOF_REST_XZ[2][0] - DEER_HOOF_REST_XZ[0][0];
    let pitch = ((fore - hind) / span)
        .atan()
        .clamp(-DEER_MAX_PITCH, DEER_MAX_PITCH);
    // The root sits midway between the fore and hind hooves (`x = 0`).
    (f32::midpoint(fore, hind), pitch)
}

fn place_body(ground: &dyn FaunaGround, curr: &mut DeerEndpoint) {
    let (y, pitch) = body_on_ground(ground, [curr.position[0], curr.position[2]], curr.yaw);
    curr.position[1] = y;
    curr.pitch = pitch;
}

fn lerp_xz(a: [f32; 2], b: [f32; 2], t: f32) -> [f32; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(all(target_os = "macos", feature = "proving"))]
pub mod cost;
#[cfg(all(target_os = "macos", feature = "proving"))]
pub mod witness;

#[cfg(test)]
mod tests;

/// Whether two held points are the same committed point, bit for bit.
pub(crate) fn same_point(a: [f32; 3], b: [f32; 3]) -> bool {
    a.map(f32::to_bits) == b.map(f32::to_bits)
}
