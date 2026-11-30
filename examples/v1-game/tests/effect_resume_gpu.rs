//! Submitted effect times across inline and resident-world lifecycle boundaries.
#[cfg(target_os = "macos")]
use crate::support;
#[cfg(target_os = "macos")]
use std::{
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};
#[cfg(target_os = "macos")]
use thrum_core::sim::{WorldLifecycle, WorldLifecycleReply};
#[cfg(target_os = "macos")]
use thrum_render::runtime::{FrameConfig, FrameHost, FrameSample, FrameWorld, SurfaceOutput};
#[cfg(target_os = "macos")]
use v1_game::{
    GameHost, GameScene, GameSetup, GameWorld, WorldControls,
    effect::{DiagnosticEffect, EffectHandle},
};

#[cfg(target_os = "macos")]
type Game = FrameHost<GameWorld, GameScene>;
#[cfg(target_os = "macos")]
const WAIT_LIMIT: Duration = Duration::from_secs(2);

#[cfg(target_os = "macos")]
fn display(sample: &FrameSample) -> f64 {
    assert_eq!(
        sample.presentation_alpha.to_bits(),
        sample.display_phase.min(1.0).to_bits()
    );
    if sample.clock_interpolating {
        let due = sample.tick_due_time.expect("interpolating due time");
        let world = (sample.tick as f64 - 1.0 + f64::from(sample.display_phase)) / 60.0;
        if sample.display_phase < 4.0 {
            let independent = (sample.tick as f64 - 1.0) / 60.0
                + (sample.observation + sample.presentation_lead).as_secs_f64()
                - due.as_secs_f64();
            assert!((world - independent).abs() < 0.000_002);
        }
        world
    } else {
        assert_eq!(
            (sample.presentation_alpha, sample.display_phase),
            (1.0, 1.0)
        );
        assert_eq!(sample.tick_due_time, None);
        sample.tick as f64 / 60.0
    }
}

/// Advance only at scripted times, except during the resume exchange. The
/// caller and the worker map that short wall-clock interval to the same span.
#[cfg(target_os = "macos")]
enum ClockInput {
    Stepped(Duration),
    ResumeBracket {
        began: Instant,
        offset: Duration,
        last_sample: Duration,
    },
}

#[cfg(target_os = "macos")]
struct Resident {
    controls: WorldControls,
    wakes: mpsc::Receiver<mpsc::Sender<()>>,
    clock: Arc<Mutex<ClockInput>>,
}

#[cfg(target_os = "macos")]
impl Resident {
    fn start(host: Game, initial: Duration) -> (Game, Self) {
        let clock = Arc::new(Mutex::new(ClockInput::Stepped(initial)));
        let worker_clock = Arc::clone(&clock);
        let (notify, wakes) = mpsc::channel();
        let (host, controls) = host
            .into_threaded_with_clock(
                move || match &mut *worker_clock.lock().expect("worker clock") {
                    ClockInput::Stepped(at) => *at,
                    ClockInput::ResumeBracket {
                        began,
                        offset,
                        last_sample,
                    } => {
                        *last_sample = *offset + began.elapsed();
                        *last_sample
                    }
                },
                move || {
                    // The lane calls this after storing its update and reply.
                    // Hold it outside its locks until the caller advances the script.
                    let (release, parked) = mpsc::channel();
                    if notify.send(release).is_ok() {
                        let _ = parked.recv();
                    }
                },
            )
            .expect("resident world");
        (
            host,
            Self {
                controls,
                wakes,
                clock,
            },
        )
    }

    fn published(&self, tick: u64) -> mpsc::Sender<()> {
        let release = self
            .wakes
            .recv_timeout(WAIT_LIMIT)
            .unwrap_or_else(|error| panic!("world did not acknowledge tick {tick}: {error}"));
        assert_eq!(self.controls.check_health().expect("world health"), tick);
        release
    }

    fn reply(&self, request: WorldLifecycle) -> WorldLifecycleReply {
        let reply = self
            .controls
            .poll_lifecycle_reply()
            .expect("world lifecycle")
            .expect("acknowledged world lifecycle");
        assert_eq!(reply.request, request);
        assert!(!reply.clock.is_interpolating());
        reply
    }

    fn step(&self, release: mpsc::Sender<()>, at: Duration, tick: u64) -> mpsc::Sender<()> {
        *self.clock.lock().expect("step clock") = ClockInput::Stepped(at);
        drop(release);
        self.published(tick)
    }
}

#[cfg(target_os = "macos")]
fn submit_frame(
    host: &mut Game,
    effect: &EffectHandle,
    surface: &SurfaceOutput<'_>,
    observation: Duration,
    lead: Duration,
    tick: u64,
) {
    effect.lock().expect("effect").time = None;
    host.set_presentation_lead(lead);
    let report = host
        .drive(observation, Some(surface))
        .expect("timing fixture drive");
    assert_eq!(report.overload, None, "{report:?}");
    assert_eq!(report.tick, tick, "{report:?}");
    assert!(report.submitted && !report.dropped_view, "{report:?}");
}

#[cfg(target_os = "macos")]
#[track_caller]
fn completed_frame(
    host: &mut Game,
    effect: &EffectHandle,
    observation: Duration,
    lead: Duration,
    tick: u64,
    due: Option<Duration>,
) -> FrameSample {
    let s = thrum_test_support::wait::until("submitted Metal frame", WAIT_LIMIT, || {
        host.poll_completed().expect("completion")
    });
    let time = effect
        .lock()
        .expect("effect")
        .time
        .expect("time from this drive");
    assert_eq!((s.observation, s.presentation_lead), (observation, lead));
    assert_eq!(s.tick, tick);
    assert_eq!(s.clock_interpolating, due.is_some());
    assert_eq!(s.tick_due_time, due);
    assert_eq!(
        (time.tick, time.alpha, time.display_phase),
        (s.tick, s.presentation_alpha, s.display_phase)
    );
    let expected = due.map_or(tick as f64 / 60.0, |due| {
        let elapsed = (observation + lead)
            .checked_sub(due)
            .expect("consumed target follows the due time")
            .as_secs_f64();
        assert!(elapsed < 4.0 / 60.0, "script must exercise unclamped phase");
        (tick as f64 - 1.0) / 60.0 + elapsed
    });
    assert!((display(&s) - expected).abs() < 0.000_002, "{s:?}");
    s
}

#[cfg(target_os = "macos")]
fn tick_offset(ticks: u64) -> Duration {
    Duration::from_nanos((ticks * 1_000_000_000).div_ceil(60))
}

#[cfg(target_os = "macos")]
#[track_caller]
fn observe_publication(host: &mut Game, observation: Duration, tick: u64) {
    let observed = host
        .advance_without_rendering(observation)
        .expect("observe publication");
    assert_eq!((observed.tick, observed.overload), (tick, None));
    assert!(
        host.world().has_current_page(),
        "missing publication for tick {tick}"
    );
}

#[cfg(target_os = "macos")]
fn resident_frames(
    host: Game,
    effect: &EffectHandle,
    surface: &SurfaceOutput<'_>,
    gap: Duration,
    records: &mut Vec<serde_json::Value>,
) {
    let partial = Duration::from_millis(58);
    let stopped_tick = 3;
    let long_lead = Duration::from_millis(50);
    let (mut host, resident) = Resident::start(host, partial);
    // This initial update has committed three ticks and sampled the discarded fraction.
    let release = resident.published(stopped_tick);
    submit_frame(
        &mut host,
        effect,
        surface,
        partial,
        Duration::ZERO,
        stopped_tick,
    );
    completed_frame(
        &mut host,
        effect,
        partial,
        Duration::ZERO,
        stopped_tick,
        Some(tick_offset(stopped_tick)),
    );

    resident
        .controls
        .request_lifecycle(WorldLifecycle::Pause)
        .expect("pause");
    drop(release);
    let release = resident.published(stopped_tick);
    let paused = resident.reply(WorldLifecycle::Pause);
    let resume_offset = Duration::from_millis(1058);
    submit_frame(
        &mut host,
        effect,
        surface,
        resume_offset,
        long_lead,
        stopped_tick,
    );
    let stopped = completed_frame(
        &mut host,
        effect,
        resume_offset,
        long_lead,
        stopped_tick,
        None,
    );

    let began = Instant::now();
    *resident.clock.lock().expect("resume clock") = ClockInput::ResumeBracket {
        began,
        offset: resume_offset,
        last_sample: resume_offset,
    };
    let asked = resume_offset + began.elapsed();
    resident
        .controls
        .request_lifecycle(WorldLifecycle::Resume)
        .expect("resume");
    drop(release);
    let mut release = resident.published(stopped_tick);
    let resumed = resident.reply(WorldLifecycle::Resume);
    let answered = resume_offset + began.elapsed();
    assert_eq!((resumed.id, resumed.timeline), (paused.id, paused.timeline));
    let resume_at = {
        let mut clock = resident.clock.lock().expect("resume sample");
        let ClockInput::ResumeBracket { last_sample, .. } = *clock else {
            panic!("resume clock mapping");
        };
        // The worker is parked at its reply, before it can sample another deadline.
        *clock = ClockInput::Stepped(last_sample);
        last_sample
    };
    assert!(
        (asked..=answered).contains(&resume_at),
        "resume {resume_at:?} outside {asked:?}..={answered:?}"
    );
    submit_frame(
        &mut host,
        effect,
        surface,
        resume_at,
        long_lead,
        stopped_tick,
    );
    let held = completed_frame(&mut host, effect, resume_at, long_lead, stopped_tick, None);
    for (state, s) in [("paused", stopped), ("held", held)] {
        records.push(serde_json::json!({"mode":"threaded","state":state,"gap_ms":gap.as_millis(),
            "tick":s.tick,"observation_ns":s.observation.as_nanos(),
            "lead_ns":s.presentation_lead.as_nanos(),"submission":s.submission_order,
            "phase":s.display_phase,"alpha":s.presentation_alpha,"interpolating":s.clock_interpolating}));
    }

    for (since_resume, lead_ms) in [(1, 0), (4, 10), (7, 50)] {
        let tick = stopped_tick + since_resume;
        let due = resume_at + tick_offset(since_resume);
        let observation = due + Duration::from_millis(3);
        let lead = Duration::from_millis(lead_ms);
        release = resident.step(release, observation, tick);
        let mut published_at_drive = tick;
        if !gap.is_zero() {
            // Retain the eligible pair, then let the worker publish past the
            // observation. A delayed drive still owes the earlier pair.
            observe_publication(&mut host, observation, tick);
            published_at_drive = tick + 1;
            release = resident.step(release, observation + gap, published_at_drive);
        }
        submit_frame(&mut host, effect, surface, observation, lead, tick);
        if !gap.is_zero() {
            observe_publication(&mut host, observation + gap, published_at_drive);
        }
        // Observe a newer publication on the render owner before draining the
        // completion. The completed sample must still describe the submitted pair.
        let published_at_completion = tick + 2;
        let completion_observation = resume_at + tick_offset(since_resume + 2);
        release = resident.step(release, completion_observation, published_at_completion);
        observe_publication(&mut host, completion_observation, published_at_completion);
        let s = completed_frame(&mut host, effect, observation, lead, tick, Some(due));
        let anchor = s
            .tick_due_time
            .expect("running due time")
            .checked_sub(tick_offset(since_resume))
            .expect("due time contains the resumed tick offset");
        assert_eq!(anchor, resume_at, "each resumed tick shares one origin");
        if since_resume == 1 {
            assert!(display(&s) >= stopped_tick as f64 / 60.0);
        }
        records.push(serde_json::json!({"mode":"threaded","state":"running","gap_ms":gap.as_millis(),
            "resume_tick":stopped_tick,"asked_ns":asked.as_nanos(),"answered_ns":answered.as_nanos(),
            "resume_ns":anchor.as_nanos(),"tick":s.tick,"due_ns":due.as_nanos(),
            "observation_ns":s.observation.as_nanos(),"lead_ns":s.presentation_lead.as_nanos(),
            "submission":s.submission_order,"published_at_drive":published_at_drive,
            "published_at_completion":published_at_completion,
            "phase":s.display_phase,"alpha":s.presentation_alpha,"interpolating":s.clock_interpolating}));
    }
}

#[cfg(target_os = "macos")]
fn inline_frames(
    mut host: Game,
    effect: &EffectHandle,
    surface: &SurfaceOutput<'_>,
    records: &mut Vec<serde_json::Value>,
) {
    let partial = Duration::from_millis(58);
    let stopped_tick = 3;
    let resume = Duration::from_millis(1058);
    let leads = [0, 10, 50];

    submit_frame(
        &mut host,
        effect,
        surface,
        partial,
        Duration::ZERO,
        stopped_tick,
    );
    completed_frame(
        &mut host,
        effect,
        partial,
        Duration::ZERO,
        stopped_tick,
        Some(tick_offset(stopped_tick)),
    );
    host.world_mut().pause().expect("pause");
    for ms in [58, 958, 1058] {
        let observation = Duration::from_millis(ms);
        for lead_ms in leads {
            let lead = Duration::from_millis(lead_ms);
            submit_frame(&mut host, effect, surface, observation, lead, stopped_tick);
            let s = completed_frame(&mut host, effect, observation, lead, stopped_tick, None);
            records.push(serde_json::json!({"mode":"inline","state":"paused","lead_ms":lead_ms,
                "observation_ns":observation.as_nanos(),"tick":s.tick,
                "phase":s.display_phase,"alpha":s.presentation_alpha,"interpolating":s.clock_interpolating}));
        }
    }

    host.world_mut().resume(resume).expect("resume");
    for after_ms in [0, 5, 16, 25, 40, 55, 75] {
        let observation = resume + Duration::from_millis(after_ms);
        // Scripted resume and elapsed intervals supply the due time.
        let since_resume = after_ms * 60 / 1000;
        let tick = stopped_tick + since_resume;
        let due = (since_resume != 0).then(|| resume + tick_offset(since_resume));
        for lead_ms in leads {
            let lead = Duration::from_millis(lead_ms);
            submit_frame(&mut host, effect, surface, observation, lead, tick);
            let s = completed_frame(&mut host, effect, observation, lead, tick, due);
            assert!(display(&s) >= stopped_tick as f64 / 60.0);
            records.push(serde_json::json!({"mode":"inline","lead_ms":lead_ms,
                "resume_ns":resume.as_nanos(),"observation_ns":observation.as_nanos(),
                "tick":s.tick,"due_ns":s.tick_due_time.map(|d| d.as_nanos()),
                "phase":s.display_phase,"alpha":s.presentation_alpha,"interpolating":s.clock_interpolating}));
        }
    }
}

#[test]
#[cfg(target_os = "macos")]
fn submitted_frames_exclude_stopped_time_and_discarded_fraction() {
    let Some(test_gpu) = thrum_test_support::gpu(
        "submitted_frames_exclude_stopped_time_and_discarded_fraction",
        Some(wgpu::Backend::Metal),
    ) else {
        return;
    };
    pollster::block_on(async {
        let (_, device, queue, _) = support::device(&test_gpu, "portable", false);
        let extent = [96, 54];
        let (view, profile) = support::presentation(&device, extent);
        let surface = SurfaceOutput {
            view: &view,
            extent,
        };
        let setup = GameSetup {
            sun_shadow_profile: Some((2, 40.0)),
            ..GameSetup::default()
        };
        let prepare = || async {
            let mut host = setup
                .prepare_on(
                    &device,
                    &queue,
                    FrameConfig {
                        render_extent: extent,
                        surface: Some(profile),
                    },
                )
                .await
                .expect("V1 host");
            let (effect, handle) = DiagnosticEffect::new();
            host.set_game_contribution(Box::new(effect))
                .expect("effect");
            (host, handle)
        };

        let mut records = Vec::new();
        let (host, effect) = prepare().await;
        inline_frames(host, &effect, &surface, &mut records);
        for gap_ms in [0, 20] {
            let (host, effect) = prepare().await;
            resident_frames(
                host,
                &effect,
                &surface,
                Duration::from_millis(gap_ms),
                &mut records,
            );
        }
        let output =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/effect-graph-wp8");
        std::fs::create_dir_all(&output).expect("output");
        std::fs::write(
            output.join("resume-frames.json"),
            serde_json::to_vec_pretty(&records).expect("JSON"),
        )
        .expect("record");
    });
}
