//! Course-specific scenario types, metrics, and [`thrum_playtest::TrialRunner`] implementation.

use std::num::NonZeroUsize;

use serde::{Deserialize, Serialize};
use thrum::prelude::*;
use thrum_playtest::{
    MetricDirection, MetricSpec, Scenario, StopCondition, StopReason, TrialOutcome, TrialRunner,
};

use crate::{
    game, rule_set_id,
    rules::{CourseState, Helm, Pilot, REFERENCE_MAX_TICKS, Ship, TARGET_X},
};

/// Parameter key for the shared steering setting.
pub const STEERING_PARAM: &str = "helm.steering";

/// Initial ship state loaded before tick 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CourseStart {
    /// Initial horizontal position of the ship.
    pub x: f32,
    /// Initial horizontal velocity of the ship.
    pub velocity_x: f32,
}

/// One scheduled steering change delivered through [`Pilot::STEER`] before `tick` steps.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SteerEvent {
    /// 1-based tick on which this steering value takes effect.
    pub tick: u64,
    /// Axis value in `[-1.0, 1.0]` (`0.0` releases steering).
    pub steer: f32,
}

/// Fixed input plan of steering actions and releases.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InputPlan {
    /// Steering changes ordered by tick.
    pub events: Vec<SteerEvent>,
}

impl InputPlan {
    /// Reference plan: steer right (`+1.0`) for six ticks, then release (`0.0`).
    pub fn reference() -> Self {
        Self::steer_right_for(6)
    }

    /// Steer right (`+1.0`) for `hold_ticks` ticks, then release (`0.0`) on the next tick.
    pub fn steer_right_for(hold_ticks: u64) -> Self {
        if hold_ticks == 0 {
            return Self { events: Vec::new() };
        }
        Self {
            events: vec![
                SteerEvent {
                    tick: 1,
                    steer: 1.0,
                },
                SteerEvent {
                    tick: hold_ticks + 1,
                    steer: 0.0,
                },
            ],
        }
    }

    /// Planned steering axis value active on 1-based `tick`.
    pub fn steer_at_tick(&self, tick: u64) -> f32 {
        let mut active = 0.0_f32;
        for event in &self.events {
            if event.tick <= tick {
                active = event.steer;
            }
        }
        active
    }
}

/// Compact course metrics retained for every trial in sweep storage.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompactCourseMetrics {
    /// Positive part of `peak_x - TARGET_X`.
    #[serde(rename = "o")]
    pub overshoot: f32,
    /// First tick of the ten-tick settling streak, if settled.
    #[serde(rename = "st")]
    pub settling_tick: Option<u64>,
    /// Final horizontal position at the end of the trial.
    #[serde(rename = "x")]
    pub final_x: f32,
}

impl From<&CourseMetrics> for CompactCourseMetrics {
    fn from(metrics: &CourseMetrics) -> Self {
        Self {
            overshoot: metrics.overshoot,
            settling_tick: metrics.settling_tick,
            final_x: metrics.final_x,
        }
    }
}

/// One per-tick snapshot recorded in a full course trace.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TraceFrame {
    /// 1-based tick number.
    pub tick: u64,
    /// Steering control value read by `step_ship` on this tick.
    pub steer_read: f32,
    /// Ship horizontal position after stepping this tick.
    pub x: f32,
    /// Ship horizontal velocity after stepping this tick.
    pub velocity_x: f32,
    /// Authoritative world digest after stepping this tick.
    pub digest: u64,
}

/// Metric name for overshoot in sweep reports.
pub const OVERSHOOT_METRIC: &str = "overshoot";

/// Metric name for settling time (in ticks) in sweep reports.
pub const SETTLING_TICK_METRIC: &str = "settling_tick";

/// Metric specifications for helm-course sweep reports.
pub fn course_metric_specs() -> Vec<MetricSpec<CourseMetrics>> {
    vec![
        MetricSpec::new(OVERSHOOT_METRIC, |m: &CourseMetrics| {
            Some(f64::from(m.overshoot))
        })
        .with_direction(MetricDirection::LowerIsBetter),
        MetricSpec::new(SETTLING_TICK_METRIC, |m: &CourseMetrics| {
            #[expect(
                clippy::cast_precision_loss,
                reason = "settling ticks in the course fit well within exact f64 integer range"
            )]
            m.settling_tick.map(|tick| tick as f64)
        })
        .with_direction(MetricDirection::LowerIsBetter),
    ]
}

/// Whether a completed course trial missed its settling goal.
pub const fn goal_missed(metrics: &CourseMetrics) -> bool {
    !metrics.settled
}

/// Severity score for selecting the worst missed-goal run (distance from target at stop).
pub fn miss_severity(metrics: &CourseMetrics) -> f64 {
    f64::from((metrics.final_x - TARGET_X).abs())
}

/// Course-defined metrics reported by a completed trial.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CourseMetrics {
    /// Final horizontal position at the end of the trial.
    pub final_x: f32,
    /// Peak horizontal position observed during the trial.
    pub peak_x: f32,
    /// Positive part of `peak_x - TARGET_X`.
    pub overshoot: f32,
    /// First tick of the first ten consecutive ticks within 0.05 of `TARGET_X`, if settled.
    pub settling_tick: Option<u64>,
    /// Whether the ship settled within the trial.
    pub settled: bool,
    /// Seeded lateral gust acceleration per tick during ticks 7..=10 (`0.0` for no wind).
    pub gust_accel: f32,
    /// Ship position at tick 6, if the trial reached tick 6.
    pub x_at_tick_6: Option<f32>,
    /// Whether the ship crossed `TARGET_X` by tick 12.
    pub crossed_target_by_tick_12: bool,
}

/// Type alias for a helm-course scenario.
pub type CourseScenario = Scenario<CourseStart, InputPlan>;

/// Build the reference scenario for `seed`: start at `x = 0`, steer right for 6 ticks,
/// release, and run to tick 120 without early stop.
pub fn reference_scenario(seed: u64) -> CourseScenario {
    Scenario::new(
        rule_set_id(),
        seed,
        CourseStart::default(),
        InputPlan::reference(),
        StopCondition::ticks(REFERENCE_MAX_TICKS),
    )
    .with_parameter(STEERING_PARAM, 1.0_f64)
}

/// Convert a portable [`Num`] in the course's range to `f32` using exact dyadic decomposition.
#[expect(
    clippy::cast_possible_truncation,
    reason = "Num is portable binary32 so narrowing the exact dyadic sum recovers the exact f32"
)]
pub fn num_to_f32(value: Num) -> f32 {
    const SCALE: f32 = 16_777_216.0; // 2^24
    let whole = value.floor().to_i32();
    let frac = value - Num::from(whole);
    let high = (frac * num(SCALE)).floor().to_i32();
    let rem = frac * num(SCALE) - Num::from(high);
    let low = (rem * num(SCALE)).round().to_i32();
    (f64::from(whole) + (f64::from(high) + f64::from(low) / f64::from(SCALE)) / f64::from(SCALE))
        as f32
}

/// Execute one helm-course scenario directly in-process using [`thrum::TestGame`].
///
/// # Errors
/// Returns an SDK error if the game fails to start, apply settings, or step.
pub fn run_direct(scenario: &CourseScenario) -> Result<TrialOutcome<CourseMetrics>> {
    let (outcome, _) = run_direct_inner(scenario, false)?;
    Ok(outcome)
}

/// Execute one helm-course scenario directly in-process and capture a per-tick [`TraceFrame`] log.
///
/// # Errors
/// Returns an SDK error if the game fails to start, apply settings, or step.
pub fn run_direct_with_trace(
    scenario: &CourseScenario,
) -> Result<(TrialOutcome<CourseMetrics>, Vec<TraceFrame>)> {
    run_direct_inner(scenario, true)
}

fn run_direct_inner(
    scenario: &CourseScenario,
    record_trace: bool,
) -> Result<(TrialOutcome<CourseMetrics>, Vec<TraceFrame>)> {
    let mut test_game = game()
        .test_setup()
        .history_ticks(NonZeroUsize::MIN)
        .seed(scenario.seed)
        .start()?;

    if let Some(steering) = scenario.number_parameter(STEERING_PARAM) {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "shared settings use portable binary32 Num values"
        )]
        let steering_num = num(steering as f32);
        test_game.set_settings(Helm {
            steering: steering_num,
        })?;
    }

    let ship_entity = test_game.character(Player::FIRST)?;
    let start_x = num(scenario.start.x);
    let start_vx = num(scenario.start.velocity_x);
    test_game.set(ship_entity, Transform2d::at(start_x, Num::ZERO))?;
    test_game.set(
        ship_entity,
        Ship {
            velocity_x: start_vx,
        },
    )?;
    test_game.set_resource(CourseState {
        peak_x: start_x,
        ..CourseState::default()
    })?;

    let mut x_at_tick_6 = None;
    let mut crossed_target_by_tick_12 = scenario.start.x >= TARGET_X;
    let mut stop_reason = StopReason::TickLimit;
    let mut ticks_run = 0_u64;
    let mut frames = if record_trace {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "trace frame counts are bounded by max_ticks in tests"
        )]
        Vec::with_capacity(scenario.stop.max_ticks as usize)
    } else {
        Vec::new()
    };

    for tick in 1..=scenario.stop.max_ticks {
        for event in &scenario.input.events {
            if event.tick == tick {
                test_game.steer(Pilot::STEER, num(event.steer));
            }
        }
        test_game.step()?;
        ticks_run = tick;

        let x = num_to_f32(test_game.get::<Transform2d>(ship_entity)?.position.x);
        if tick == 6 {
            x_at_tick_6 = Some(x);
        }
        if tick <= 12 && x >= TARGET_X {
            crossed_target_by_tick_12 = true;
        }

        if record_trace {
            let velocity_x = num_to_f32(test_game.get::<Ship>(ship_entity)?.velocity_x);
            let steer_read = num_to_f32(test_game.resource::<CourseState>()?.last_steer_read);
            frames.push(TraceFrame {
                tick,
                steer_read,
                x,
                velocity_x,
                digest: test_game.digest(),
            });
        }

        if scenario.stop.stop_on_game_condition && test_game.resource::<CourseState>()?.settled {
            stop_reason = StopReason::GameStop;
            break;
        }
    }

    let final_x = num_to_f32(test_game.get::<Transform2d>(ship_entity)?.position.x);
    let state = test_game.resource::<CourseState>()?;
    let peak_x = num_to_f32(state.peak_x);
    let overshoot = (peak_x - TARGET_X).max(0.0);
    let gust_accel = num_to_f32(state.gust_accel);
    let digest = test_game.digest();

    Ok((
        TrialOutcome {
            digest,
            ticks_run,
            stop_reason,
            metrics: CourseMetrics {
                final_x,
                peak_x,
                overshoot,
                settling_tick: state.settling_tick,
                settled: state.settled,
                gust_accel,
                x_at_tick_6,
                crossed_target_by_tick_12,
            },
        },
        frames,
    ))
}

/// [`TrialRunner`] implementation for the helm-course headless worker process.
#[derive(Default)]
pub struct CourseRunner;

impl TrialRunner for CourseRunner {
    type Start = CourseStart;
    type Input = InputPlan;
    type Metrics = CourseMetrics;
    type Error = Error;

    fn run_trial(
        &mut self,
        scenario: &CourseScenario,
    ) -> std::result::Result<TrialOutcome<Self::Metrics>, Self::Error> {
        run_direct(scenario)
    }
}
