//! What one submitted 2D frame cost: the report joins each source number, unrounded, to its own
//! pictured submission, keeps host and GPU clocks apart and gives a reason for every gap.

use std::{
    io::{BufRead as _, BufReader, Write as _},
    net::{TcpListener, TcpStream},
};

use serde_json::{Value, json};
use thrum::__frame_costs::{
    Bound, Call, Completed, Gpu, Pass, PassState, Pictured, RETAINED, Recorder, RuleCost, Seen,
    Sheet, Sprites,
};
use thrum::prelude::*;

fn pass(name: &str, state: PassState) -> Pass {
    Pass {
        name: name.into(),
        category: "Forward".into(),
        state,
        at: None,
    }
}

fn at(name: &str, begin: f64, end: f64) -> Pass {
    Pass {
        at: Some([begin, end]),
        ..pass(name, PassState::Timed(end - begin))
    }
}

fn rule(name: &str, nanos: u64) -> RuleCost {
    RuleCost {
        scene: "game::Room".into(),
        phase: None,
        rule: format!("game::{name}"),
        nanos,
        runs: 1,
    }
}

fn sheet(name: &str, bytes: u64) -> Sheet {
    Sheet {
        name: name.into(),
        pages: 2,
        extent: [256, 128],
        format: "Rgba8Srgb".into(),
        bytes,
    }
}

fn bound(session: u64, submission: u64, call: Call) -> Bound {
    Bound {
        session,
        submission,
        digest: format!("{:016x}", session * 31),
        call,
        declared: vec![
            ("sprites".into(), "Forward".into()),
            ("effect".into(), "Forward".into()),
            ("capture copy".into(), "Readback".into()),
            ("clear".into(), "Forward".into()),
        ],
        sheets: vec![sheet("ship", 393_216), sheet("ship", 393_216)],
        publication: Some(4),
        row_storage_bytes: Some(1_048_576),
        view: Some(Seen::Flat([1.5, -2.25], 40.0)),
        scene: None,
    }
}

/// Distinct, deliberately unround numbers for submission `n`, so no number can pass for another's.
fn completed(submission: u64, gpu: Option<Gpu>) -> Completed {
    let n = submission;
    Completed {
        tick: 100 + n,
        submission: n,
        fraction: 1.0,
        extent: [960, 540],
        host_counted_ticks: 1,
        tick_ns: 1_000_003 + n,
        extract_ns: 20_011 + n,
        upload_ns: 30_013 + n,
        encode_ns: 40_017 + n,
        wall_ns: 9_000_019 + n,
        render_ns: 7_000_023 + n,
        gpu,
        sprites: Some(Sprites {
            world_rows: 40 + u32::try_from(n).expect("a small submission"),
            frame_rows: 3,
            draws: 2,
            shaded_pixels: 518_400.125 + n as f64,
            pending_sheet_rows: 1,
            missing_frame_rows: 0,
            world_upload_rows: 7,
            world_upload_bytes: 448,
            order_upload_bytes: 160,
        }),
        solid: None,
        interface_dropped_rows: Some(0),
        uploaded_rows: 9,
        uploaded_bytes: 640,
        sheet_generation: Some(4),
    }
}

fn timed(submission: u64, sprites: f64) -> Gpu {
    Gpu::Timed {
        passes: vec![
            at("sprites", 0.0, sprites),
            at("tone", sprites, sprites),
            pass("effect", PassState::NotRun),
            pass("capture copy", PassState::Unmeasured),
            pass("clear", PassState::Cleared),
        ],
        span: Some(sprites + 1_234.5),
        submission: Some(submission),
    }
}

fn armed() -> Recorder {
    let mut recorder = Recorder::default();
    recorder.arm(true);
    recorder
}

#[test]
fn reports_join_their_own_submission_when_three_complete_out_of_order() {
    let mut recorder = armed();
    let calls = [
        Call {
            ticks: 1,
            rules: vec![rule("steer", 111_111), rule("spawn", 222_223)],
        },
        Call {
            ticks: 2,
            rules: vec![rule("steer", 333_337)],
        },
        Call::default(),
    ];
    for (offset, call) in calls.iter().enumerate() {
        let offset = offset as u64;
        recorder.bind(bound(7 + offset, 40 + offset, call.clone()));
        assert!(recorder.declared(40 + offset).is_some());
    }
    for submission in [40, 41, 42] {
        let pending = recorder.report(7 + submission - 40, submission).unwrap();
        assert_eq!(pending["state"], "pending", "{pending}");
        assert!(pending.get("host").is_none() && pending.get("gpu").is_none());
    }
    // Completion order differs from submission order: 42, 40, 41.
    let sprite_ns = [1_234_567.891_f64, 2_345_678.912, 3_456_789.123];
    for submission in [42, 40, 41] {
        let gpu = timed(
            submission,
            sprite_ns[usize::try_from(submission - 40).expect("an index")],
        );
        recorder.complete(completed(submission, Some(gpu)));
    }
    for (offset, call) in calls.iter().enumerate() {
        let submission = 40 + offset as u64;
        let session = 7 + offset as u64;
        recorder.pictured(
            session,
            submission,
            Pictured {
                device_generation: 3,
                tick: 100 + submission,
            },
        );
        let report = recorder.report(session, submission).unwrap();
        let source = completed(submission, None);
        assert_eq!(report["schema"], "thrum.frame_costs/1");
        assert_eq!(report["state"], "ready");
        assert_eq!(
            (report["session"].as_u64(), report["submission"].as_u64()),
            (Some(session), Some(submission))
        );
        assert_eq!(report["tick"], source.tick);
        assert_eq!(report["picture_tick"], source.tick);
        assert_eq!(report["device_generation"], 3);
        assert_eq!(report["digest"], format!("{:016x}", session * 31));
        let host = &report["host"];
        assert_eq!(host["tick"]["ns"], source.tick_ns);
        assert_eq!(host["extract_ns"], source.extract_ns);
        assert_eq!(host["upload_ns"], source.upload_ns);
        assert_eq!(host["encode_submit_ns"], source.encode_ns);
        assert_eq!(host["wall_ns"], source.wall_ns);
        assert_eq!(host["render_ns"], source.render_ns);
        let sprites = &report["sprites"];
        assert_eq!(sprites["world_rows"], 40 + submission);
        assert_eq!(
            sprites["shaded_pixels"].as_f64(),
            Some(518_400.125 + submission as f64)
        );
        assert_eq!(sprites["output_pixels"], 960 * 540);
        let gpu = &report["gpu"];
        assert_eq!(gpu["state"], "timed");
        let timed_ns = sprite_ns[offset];
        assert_eq!(gpu["passes"][0]["ns"].as_f64(), Some(timed_ns), "unrounded");
        assert_eq!(gpu["timed_span_ns"].as_f64(), Some(timed_ns + 1_234.5));
        // The span splits at the passes' recorded endpoints.
        assert_eq!(gpu["passes"][0]["begin_ns"].as_f64(), Some(0.0));
        assert_eq!(gpu["passes"][0]["end_ns"].as_f64(), Some(timed_ns));
        let split = &gpu["split"];
        assert_eq!(split["state"], "split");
        assert_eq!(split["alone_ns"].as_f64(), Some(timed_ns));
        assert_eq!(split["shared_ns"].as_f64(), Some(0.0));
        assert_eq!(split["uncovered_ns"].as_f64(), Some(1_234.5));
        // Rule times and the named remainder sum to the tick's host time exactly.
        if call.ticks == 0 {
            assert_eq!(host["tick"]["rules"], Value::Null);
            assert!(
                host["tick"]["rules_reason"]
                    .as_str()
                    .unwrap()
                    .contains("no tick")
            );
            assert!(host["tick"].get("outside_rules").is_none());
        } else {
            let rules = host["tick"]["rules"].as_array().unwrap();
            assert_eq!(rules.len(), call.rules.len());
            let ruled: i64 = rules.iter().map(|r| r["ns"].as_i64().unwrap()).sum();
            let outside = &host["tick"]["outside_rules"];
            assert!(
                outside["name"]
                    .as_str()
                    .unwrap()
                    .starts_with("outside rules")
            );
            assert_eq!(
                ruled + outside["ns"].as_i64().unwrap(),
                i64::try_from(source.tick_ns).expect("a tick time")
            );
            assert_eq!(rules[0]["ns"], call.rules[0].nanos);
        }
        // Host steps are never added into GPU time: the GPU section names only GPU passes.
        let gpu_text = gpu.to_string();
        for host_ns in [
            source.tick_ns,
            source.extract_ns,
            source.encode_ns,
            source.wall_ns,
        ] {
            assert!(!gpu_text.contains(&host_ns.to_string()), "{gpu_text}");
        }
        assert_eq!(
            gpu["timed_ns"].as_f64(),
            Some(timed_ns),
            "timed passes only"
        );
        // Every other submission's numbers are absent.
        for other in [40, 41, 42].into_iter().filter(|o| *o != submission) {
            let text = report.to_string();
            assert!(!text.contains(&completed(other, None).wall_ns.to_string()));
            assert!(
                !text.contains(
                    &sprite_ns[usize::try_from(other - 40).expect("an index")].to_string()
                )
            );
        }
    }
}

#[test]
fn passes_and_missing_gpu_time_each_say_what_happened() {
    let mut recorder = armed();
    let cases = [
        (1, Some(timed(1, 0.0))),
        (2, Some(Gpu::NotRequested)),
        (3, Some(Gpu::NoTimestampQueries)),
        (4, Some(Gpu::TimingFault)),
        (5, Some(timed(99, 10.0))),
    ];
    for (submission, gpu) in cases.clone() {
        recorder.bind(bound(submission, submission, Call::default()));
        recorder.complete(completed(submission, gpu));
    }
    // The sprite pass measures coverage only when timing was requested; no timestamp
    // queries still measures it.
    let shaded = |recorder: &mut Recorder, n| recorder.report(n, n).unwrap()["sprites"].clone();
    let unmeasured = shaded(&mut recorder, 2);
    assert_eq!(unmeasured["shaded_pixels"], Value::Null);
    assert!(
        unmeasured["shaded_pixels_reason"]
            .as_str()
            .unwrap()
            .contains("gpu")
    );
    assert!(shaded(&mut recorder, 3)["shaded_pixels"].as_f64().is_some());
    let report = |recorder: &mut Recorder, n| recorder.report(n, n).unwrap()["gpu"].clone();
    let timed = report(&mut recorder, 1);
    let states: Vec<_> = timed["passes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pass| {
            (
                pass["name"].as_str().unwrap(),
                pass["state"].as_str().unwrap(),
                pass["ns"].clone(),
            )
        })
        .collect();
    assert_eq!(
        states,
        [
            ("sprites", "timed", json!(0.0)),
            ("tone", "timed", json!(0.0)),
            ("effect", "not_run", Value::Null),
            ("capture copy", "unmeasured", Value::Null),
            ("clear", "cleared", Value::Null),
        ]
    );
    let mut reasons = Vec::new();
    for n in 2..=5 {
        let gpu = report(&mut recorder, n);
        assert!(gpu.get("passes").is_none(), "{gpu}");
        assert_ne!(gpu["reason"].as_str().unwrap(), "");
        reasons.push(gpu["state"].as_str().unwrap().to_owned());
    }
    assert_eq!(
        reasons,
        [
            "not_requested",
            "no_timestamp_queries",
            "timing_fault",
            "timing_fault"
        ]
    );
    // The report for a submission whose timestamps name another is never given them.
    assert!(
        report(&mut recorder, 5)["reason"]
            .as_str()
            .unwrap()
            .contains("another submission")
    );
}

#[test]
fn each_sheet_counts_once_and_3d_sections_say_why_they_are_empty() {
    let mut recorder = armed();
    let mut one = bound(1, 1, Call::default());
    one.sheets = vec![sheet("ship", 393_216); 5];
    let mut two = bound(2, 2, Call::default());
    two.sheets = vec![
        sheet("ship", 393_216),
        sheet("rocks", 65_536),
        sheet("ship", 393_216),
    ];
    recorder.bind(one);
    recorder.bind(two);
    recorder.complete(completed(1, Some(Gpu::NotRequested)));
    recorder.complete(completed(2, Some(Gpu::NotRequested)));
    let first = recorder.report(1, 1).unwrap();
    let second = recorder.report(2, 2).unwrap();
    assert_eq!(first["memory"]["sheets"].as_array().unwrap().len(), 1);
    assert_eq!(first["memory"]["sheet_bytes"], 393_216);
    assert_eq!(second["memory"]["sheets"].as_array().unwrap().len(), 2);
    assert_eq!(
        second["memory"]["sheet_bytes"].as_u64().unwrap()
            - first["memory"]["sheet_bytes"].as_u64().unwrap(),
        65_536,
        "a second sheet adds its pages' bytes once"
    );
    assert_eq!(first["memory"]["row_storage_bytes"], 1_048_576);
    let inapplicable = first["inapplicable"].as_object().unwrap();
    for section in [
        "culling", "depth", "shadows", "lights", "meshes", "terrain", "plants", "water", "sky",
    ] {
        let reason = inapplicable[section].as_str().unwrap();
        assert!(reason.len() > 20, "{section}: {reason}");
    }
    assert!(
        inapplicable["culling"]
            .as_str()
            .unwrap()
            .contains("no culling stage")
    );
    // A frame drawn with another sheet publication reports why memory is missing.
    let mut stale = bound(3, 3, Call::default());
    stale.publication = Some(5);
    recorder.bind(stale);
    recorder.complete(completed(3, Some(Gpu::NotRequested)));
    let memory = &recorder.report(3, 3).unwrap()["memory"];
    assert_eq!(memory["state"], "unavailable");
    assert!(memory.get("sheet_bytes").is_none());
}

#[test]
fn unknown_expired_and_mismatched_submissions_are_refused() {
    let mut recorder = armed();
    let refused = |recorder: &mut Recorder, session, submission| {
        recorder
            .report(session, submission)
            .unwrap_err()
            .to_string()
    };
    assert!(refused(&mut recorder, 1, 1).contains("unknown"));
    for n in 1..=(RETAINED as u64 + 2) {
        recorder.bind(bound(n, 100 + n, Call::default()));
    }
    assert_eq!(recorder.retained(), RETAINED);
    assert!(refused(&mut recorder, 1, 101).contains("expired"));
    assert!(refused(&mut recorder, 2, 102).contains("expired"));
    assert!(refused(&mut recorder, 99, 1).contains("unknown"));
    let newest = RETAINED as u64 + 2;
    assert!(recorder.report(newest, 100 + newest).is_ok());
    // The right session with another submission is never answered with this one's numbers.
    assert!(refused(&mut recorder, newest, 100 + newest - 1).contains("not"));
    // A picture that shows another submission than the host bound refuses its report.
    recorder.pictured(
        newest,
        7,
        Pictured {
            device_generation: 1,
            tick: 1,
        },
    );
    assert!(refused(&mut recorder, newest, 100 + newest).contains("shows submission 7"));
    // Without an agent asking, nothing is bound and no work is done.
    let mut idle = Recorder::default();
    idle.bind(bound(1, 1, Call::default()));
    idle.complete(completed(1, None));
    assert_eq!((idle.retained(), idle.work()), (0, 0));
    recorder.disarm();
    assert_eq!(recorder.retained(), 0);
}

// A windowless game, a loopback dev link and the rule times of the ticks a call committed.

#[derive(Resource, Default)]
struct Work {
    loops: u32,
    sum: u64,
}

fn busy(mut work: ResMut<'_, Work>) {
    let mut sum = work.sum;
    for i in 0..work.loops {
        sum = std::hint::black_box(sum.wrapping_mul(31).wrapping_add(u64::from(i)));
    }
    work.sum = sum;
}

fn idle(mut work: ResMut<'_, Work>) {
    work.sum = work.sum.wrapping_add(1);
}

pub(super) struct Link {
    pub(super) game: thrum::TestGame,
    tool: BufReader<TcpStream>,
    serial: u64,
}

impl Link {
    fn new(loops: u32) -> Self {
        let game = Game::new("Costs")
            .resource(Work { loops, sum: 0 })
            .scene(|scene: &mut Scene| {
                scene.rules((busy, idle));
            })
            .test()
            .expect("the costs game starts");
        Self::to(game)
    }

    /// Connect a tool to this game.
    pub(super) fn to(mut game: thrum::TestGame) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let address = listener.local_addr().expect("the port's address");
        game.__dev_connect(address).expect("the dev link connects");
        let (tool, _) = listener.accept().expect("the game connects");
        Self {
            game,
            tool: BufReader::new(tool),
            serial: 0,
        }
    }

    pub(super) fn request(&mut self, mut request: Value) -> Value {
        self.serial += 1;
        request["id"] = self.serial.into();
        let stream = self.tool.get_mut();
        stream
            .write_all(format!("{request}\n").as_bytes())
            .expect("the request is sent");
        stream.flush().expect("the request is flushed");
        let mut line = String::new();
        for _ in 0..200 {
            assert!(self.game.__dev_pump());
            self.tool
                .get_ref()
                .set_read_timeout(Some(std::time::Duration::from_millis(5)))
                .expect("a read timeout");
            if self.tool.read_line(&mut line).is_ok_and(|read| read > 0) {
                let reply: Value = serde_json::from_str(&line).expect("a JSON reply");
                assert_eq!(reply["id"], self.serial, "{reply}");
                return reply;
            }
        }
        panic!("no reply to {request}");
    }

    fn work(&mut self) -> (u64, u64) {
        let status = self.request(json!({"request": "status"}))["result"].clone();
        (
            status["frame_cost_work"].as_u64().expect("frame_cost_work"),
            status["profile_work"].as_u64().expect("profile_work"),
        )
    }
}

#[test]
fn a_game_does_no_report_work_until_asked_and_times_the_ticks_a_call_committed() {
    let mut link = Link::new(20_000);
    for _ in 0..30 {
        link.game.step().unwrap();
        assert!(link.game.__dev_cost_call().is_none());
    }
    assert_eq!(
        link.work(),
        (0, 0),
        "no clock read, binding or report while unasked"
    );

    let started = link.request(json!({"request": "frame_costs", "operation": "start"}));
    assert_eq!(started["result"]["armed"], true, "{started}");
    assert_eq!(started["result"]["gpu"], true);
    // Stale ticks before starting belong to no call.
    assert_eq!(link.game.__dev_cost_call().unwrap().ticks, 0);
    for _ in 0..3 {
        link.game.step().unwrap();
    }
    let call = link.game.__dev_cost_call().unwrap();
    assert_eq!(call.ticks, 3);
    let names: Vec<_> = call
        .rules
        .iter()
        .map(|rule| rule.rule.rsplit("::").next().unwrap())
        .collect();
    assert_eq!(
        names,
        ["busy", "idle"],
        "in the order the scene writes them"
    );
    assert!(call.rules.iter().all(|rule| rule.runs == 3), "{call:?}");
    assert!(call.rules[0].nanos > call.rules[1].nanos, "{call:?}");
    assert!(link.work().1 > 0);
    // A take leaves nothing for a picture that served no tick.
    assert_eq!(link.game.__dev_cost_call().unwrap(), Call::default());

    // A windowless game holds no picture, so every read is refused for an unknown session.
    let read = link.request(json!({"request": "frame_costs", "session": 1, "submission": 1}));
    assert!(
        read["error"].as_str().unwrap().contains("unknown"),
        "{read}"
    );
    let missing = link.request(json!({"request": "frame_costs"}));
    assert!(
        missing["error"]
            .as_str()
            .unwrap()
            .contains("session and submission")
    );

    let stopped = link.request(json!({"request": "frame_costs", "operation": "stop"}));
    assert_eq!(stopped["result"]["armed"], false);
    let (_, profile) = link.work();
    link.game.step().unwrap();
    assert_eq!(
        link.work().1,
        profile,
        "stopping costs stops the rule clock"
    );
    assert!(link.game.__dev_cost_call().is_none());
}

#[test]
fn a_rule_given_more_work_takes_more_of_the_call() {
    let time = |loops| {
        let mut link = Link::new(loops);
        link.request(json!({"request": "frame_costs", "operation": "start"}));
        drop(link.game.__dev_cost_call());
        link.game.step().unwrap();
        let call = link.game.__dev_cost_call().unwrap();
        call.rules[0].nanos
    };
    let light = (0..5).map(|_| time(1_000)).min().unwrap();
    let heavy = (0..5).map(|_| time(2_000_000)).min().unwrap();
    assert!(heavy > light * 4, "light {light} ns, heavy {heavy} ns");
}

/// The span cut at recorded pass endpoints into time one pass ran alone, time passes shared and
/// time none ran; the three always sum to the span.
mod span_split {
    use super::*;

    /// The report's GPU section for a frame of these passes over a span.
    fn split(passes: Vec<Pass>, span: Option<f64>) -> Value {
        let mut recorder = armed();
        recorder.bind(bound(1, 1, Call::default()));
        recorder.complete(completed(
            1,
            Some(Gpu::Timed {
                passes,
                span,
                submission: Some(1),
            }),
        ));
        recorder
            .report(1, 1)
            .expect("a bound, completed submission")["gpu"]
            .clone()
    }

    fn ns(value: &Value) -> f64 {
        value.as_f64().expect("a number of nanoseconds")
    }

    /// The three parts, after checking they sum to the span.
    fn parts(gpu: &Value) -> (f64, f64, f64) {
        let split = &gpu["split"];
        assert_eq!(split["state"], "split", "{gpu}");
        let parts = (
            ns(&split["alone_ns"]),
            ns(&split["shared_ns"]),
            ns(&split["uncovered_ns"]),
        );
        assert_eq!(parts.0 + parts.1 + parts.2, ns(&split["span_ns"]), "{gpu}");
        parts
    }

    #[test]
    fn two_overlapping_passes_share_their_overlap_and_charge_it_to_neither() {
        // Durations add to 7 us in a 5 us span: a sum would make the uncovered part negative.
        let gpu = split(
            vec![at("sprites", 0.0, 4_000.0), at("tone", 1_000.0, 4_000.0)],
            Some(5_000.0),
        );
        assert_eq!(ns(&gpu["timed_ns"]), 7_000.0);
        assert_eq!(parts(&gpu), (1_000.0, 3_000.0, 1_000.0));
        assert_eq!(
            gpu["split"]["shared"],
            json!([{"passes": ["sprites", "tone"], "ns": 3_000.0}])
        );
        assert_eq!(ns(&gpu["passes"][0]["alone_ns"]), 1_000.0);
        assert_eq!(ns(&gpu["passes"][1]["alone_ns"]), 0.0);
        assert_eq!(
            ns(&gpu["passes"][0]["ns"]),
            4_000.0,
            "a pass keeps its own time"
        );
    }

    #[test]
    fn one_pass_inside_another_is_all_shared() {
        let gpu = split(
            vec![at("sprites", 0.0, 6_000.0), at("tone", 2_000.0, 3_000.0)],
            Some(6_000.0),
        );
        assert_eq!(parts(&gpu), (5_000.0, 1_000.0, 0.0));
        assert_eq!(ns(&gpu["passes"][0]["alone_ns"]), 5_000.0);
        assert_eq!(ns(&gpu["passes"][1]["alone_ns"]), 0.0);
        assert_eq!(
            gpu["split"]["shared"][0]["passes"],
            json!(["sprites", "tone"])
        );
    }

    #[test]
    fn two_passes_that_touch_share_nothing() {
        let gpu = split(
            vec![at("sprites", 0.0, 2_000.0), at("tone", 2_000.0, 5_000.0)],
            Some(5_000.0),
        );
        assert_eq!(parts(&gpu), (5_000.0, 0.0, 0.0));
        assert_eq!(gpu["split"]["shared"], json!([]));
    }

    #[test]
    fn a_gap_between_two_passes_is_uncovered() {
        let gpu = split(
            vec![at("sprites", 0.0, 2_000.0), at("tone", 2_500.0, 5_000.0)],
            Some(5_000.0),
        );
        assert_eq!(parts(&gpu), (4_500.0, 0.0, 500.0));
    }

    #[test]
    fn a_pass_ending_after_the_span_gives_the_rest_beside_it() {
        // The present pass's end lies 1.5 us after the output's end.
        let gpu = split(
            vec![at("sprites", 0.0, 3_000.0), at("present", 2_000.0, 6_500.0)],
            Some(5_000.0),
        );
        assert_eq!(parts(&gpu), (4_000.0, 1_000.0, 0.0));
        let present = &gpu["passes"][1];
        assert_eq!(ns(&present["end_ns"]), 6_500.0, "given as measured");
        assert_eq!(ns(&present["outside_span_ns"]), 1_500.0);
        assert_eq!(ns(&present["alone_ns"]), 2_000.0);
        assert_eq!(ns(&gpu["passes"][0]["outside_span_ns"]), 0.0);
    }

    #[test]
    fn a_pass_of_no_length_takes_no_time() {
        let gpu = split(
            vec![
                at("sprites", 0.0, 3_000.0),
                at("tone", 3_000.0, 3_000.0),
                at("veil", 1_000.0, 1_000.0),
            ],
            Some(4_000.0),
        );
        assert_eq!(parts(&gpu), (3_000.0, 0.0, 1_000.0));
        assert_eq!(ns(&gpu["passes"][1]["alone_ns"]), 0.0);
        assert_eq!(ns(&gpu["passes"][2]["alone_ns"]), 0.0);
        assert_eq!(gpu["split"]["shared"], json!([]));
    }

    #[test]
    fn a_frame_without_a_timed_span_keeps_its_endpoints_and_says_why_it_has_no_split() {
        let gpu = split(vec![at("sprites", 0.0, 3_000.0)], None);
        assert_eq!(gpu["split"]["state"], "unavailable");
        assert!(
            gpu["split"]["reason"]
                .as_str()
                .unwrap()
                .contains("no timed span")
        );
        assert_eq!(ns(&gpu["passes"][0]["end_ns"]), 3_000.0);
        let gpu = split(
            vec![pass("sprites", PassState::Timed(3_000.0))],
            Some(3_000.0),
        );
        assert!(
            gpu["split"]["reason"]
                .as_str()
                .unwrap()
                .contains("no recorded endpoints")
        );
    }
}
