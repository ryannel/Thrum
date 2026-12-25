//! An engine scene answers its tools over the development link: its settings, its clock, its pictures,
//! what a frame cost and why a pixel looks as it does.

use std::{
    io::{BufRead as _, BufReader, Write as _},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
    time::Duration,
};

use serde_json::{Value, json};
use thrum_render::{
    capabilities::OpenedDevice,
    contribution::{ContributionFrame, ContributionPasses, SceneContribution, SceneSurface},
    runtime::FrameError,
    timing::{ContributedPass, PassOwners},
};

use super::Followed;
use crate::{
    offscreen::{Offscreen, open_device},
    sky::{Camera, ContentStatus, Controls, Look, SkyGame},
};

const EXTENT: [u32; 2] = [96, 64];

pub(super) fn scene(ticks: bool) -> SkyGame {
    let mut controls = Controls::new();
    let sun = controls
        .slider("sun.elevation", "Sun height", -10.0..=60.0)
        .default(40.0)
        .step(0.5)
        .add()
        .unwrap();
    let camera = Camera::look_at([0.0, 2.0, 10.0], [0.0, 1.0, 0.0], 60.0);
    let game = SkyGame::new(controls, camera, move |controls, sky| {
        sky.sun_elevation_degrees = controls.get(sun);
    })
    .with_look(Look::reference());
    if ticks {
        game.with_tick_duration(Duration::from_millis(20)).unwrap()
    } else {
        game
    }
}

/// The tools' end of the link.
pub(super) struct Tools {
    stream: BufReader<TcpStream>,
    asked: u64,
}

impl Tools {
    pub(super) fn ask(&mut self, mut request: Value) -> Value {
        self.asked += 1;
        request["id"] = self.asked.into();
        writeln!(self.stream.get_mut(), "{request}").unwrap();
        loop {
            let mut line = String::new();
            self.stream.read_line(&mut line).unwrap();
            let reply: Value = serde_json::from_str(&line).expect("a reply");
            assert_eq!(reply["id"], self.asked);
            if reply.get("progress").is_none() {
                return reply;
            }
        }
    }
}

/// Serve `game` to `talk` until it hangs up.
pub(super) fn linked(
    test: &str,
    game: SkyGame,
    parameters: Option<Followed>,
    talk: impl FnOnce(Tools) + Send,
) {
    let Some(gpu) = thrum_test_support::gpu(test, Some(wgpu::Backend::Metal)) else {
        return;
    };
    drop(gpu);
    let OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = pollster::block_on(open_device(&game)).unwrap();
    let output = Offscreen::new(game, &device, &capabilities, &queue, EXTENT).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    std::thread::scope(|scope| {
        let tools = scope.spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(20)))
                .unwrap();
            talk(Tools {
                stream: BufReader::new(stream),
                asked: 0,
            });
        });
        super::serve("test-scene", output, parameters, &address).unwrap();
        tools.join().unwrap();
    });
}

#[test]
fn a_scene_answers_its_tools() {
    linked(
        "a_scene_answers_its_tools",
        scene(true),
        None,
        |mut tools| {
            let status = tools.ask(json!({"request": "status"}));
            assert_eq!(status["result"]["kind"], "engine scene");
            assert_eq!(status["result"]["paused"], true);
            assert_eq!(status["result"]["extent"], json!(EXTENT));

            tools.ask(json!({"request": "frame_costs", "operation": "start"}));
            let noon = tools.ask(json!({"request": "picture"}));
            assert_eq!(noon["tick"], 0);
            let again = tools.ask(json!({"request": "picture"}));
            assert_eq!(
                noon["result"]["png"], again["result"]["png"],
                "a held clock"
            );

            let refused = tools.ask(json!({
                "request": "set_setting", "key": "sun.elevatoin", "value": 4,
            }));
            assert!(refused["error"].as_str().unwrap().contains("sun.elevation"));
            let set = json!({"request": "set_setting", "key": "sun.elevation", "value": 4});
            assert_eq!(tools.ask(set)["result"]["changed"], true);
            let settings = tools.ask(json!({"request": "settings"}));
            assert_eq!(settings["result"]["controls"][0]["value"], 4.0);
            assert_eq!(settings["result"]["controls"][0]["editable"], true);
            let set = json!({"request": "set_setting", "key": "sun.elevation", "value": 1e39});
            assert!(
                tools.ask(set)["error"]
                    .as_str()
                    .unwrap()
                    .contains("too large")
            );

            assert_eq!(tools.ask(json!({"request": "step", "ticks": 5}))["tick"], 5);
            let evening = tools.ask(json!({"request": "picture", "step": 2}));
            assert_eq!(evening["result"]["newer_tick"], 7);
            assert_ne!(noon["result"]["png"], evening["result"]["png"]);

            let costs = tools.ask(json!({
            "request": "frame_costs", "operation": "read",
            "session": evening["result"]["session"], "submission": evening["result"]["submission"],
        }));
            let costs = &costs["result"];
            assert_eq!(costs["state"], "ready", "{costs}");
            assert_eq!(costs["host"]["host_counted_ticks"], 1);
            assert!(costs["memory"]["owned_bytes"].as_u64().unwrap() > 0);
            assert_eq!(costs["choices"][0]["part"], "culling");
            assert!(costs["culling"]["reason"].is_string());

            // The bottom of the picture is ground, lit by the low Sun, and the top is sky.
            let pixel = tools.ask(json!({"request": "pixel", "x": 48, "y": 60, "parts": true}));
            let pixel = &pixel["result"];
            assert!(
                pixel["surface"]["world"][1].as_f64().unwrap().abs() < 0.05,
                "{pixel}"
            );
            assert!(pixel["light"]["luminance"].as_f64().unwrap() > 0.0);
            assert_eq!(pixel["parts"][0]["part"], "Sun shadows");
            assert_eq!(pixel["parts"][0]["effect"], "nothing");
            assert_eq!(pixel["parts"][1]["reason"], "the scene does not ask for it");
            let sky = tools.ask(json!({"request": "pixel", "x": 48, "y": 2, "parts": false}));
            assert_eq!(sky["result"]["surface"]["opaque"], false);
            assert_eq!(sky["result"]["parts"], json!([]));
            let outside = tools.ask(json!({"request": "pixel", "x": 96, "y": 2}));
            assert!(outside["error"].as_str().unwrap().contains("96x64"));

            let refused = tools.ask(json!({"request": "rewind"}));
            assert_eq!(refused["error_code"], "not-in-a-scene");
            tools.ask(json!({"request": "resume"}));
            assert_eq!(
                tools.ask(json!({"request": "status"}))["result"]["paused"],
                false
            );
        },
    );
}

#[test]
fn a_still_scene_has_no_tick_to_step() {
    linked(
        "a_still_scene_has_no_tick_to_step",
        scene(false),
        None,
        |mut tools| {
            for request in [
                json!({"request": "step", "ticks": 1}),
                json!({"request": "picture", "step": 1}),
            ] {
                let refused = tools.ask(request);
                assert!(
                    refused["error"].as_str().unwrap().contains("no clock"),
                    "{refused}"
                );
            }
            assert!(tools.ask(json!({"request": "picture"}))["result"]["png"].is_string());
        },
    );
}

/// Something whose material is not back until it was asked about ten times, each time the scene is
/// prepared.
struct Slow {
    left: u32,
    prepared: Arc<AtomicU32>,
    /// Frames drawn with a plain material.
    plain: Arc<AtomicU32>,
}

impl SceneContribution for Slow {
    fn passes(&self) -> ContributionPasses {
        ContributionPasses::default()
    }

    fn rebuild(&mut self, _: &SceneSurface<'_>) -> Result<(), FrameError> {
        self.left = 10;
        self.prepared.fetch_add(1, Relaxed);
        Ok(())
    }

    fn encode_upload(&mut self, _: &mut wgpu::CommandEncoder, _: &ContributionFrame) {}

    fn submitted(&mut self, _: bool) {
        self.plain.fetch_add(u32::from(self.left > 0), Relaxed);
    }

    fn reprepare_ready(&mut self) -> bool {
        self.left = self.left.saturating_sub(1);
        self.left == 0
    }

    fn pass_owners(&self, _: ContributedPass) -> PassOwners {
        PassOwners::system("slow paint")
    }
}

#[test]
fn a_part_is_read_once_the_scenes_materials_are_back() {
    let (prepared, plain) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
    let slow = Slow {
        left: 0,
        prepared: Arc::clone(&prepared),
        plain: Arc::clone(&plain),
    };
    let game = scene(false).with_contribution(Box::new(slow), || ContentStatus::Drawn(1));
    linked(
        "a_part_is_read_once_the_scenes_materials_are_back",
        game,
        None,
        |mut tools| {
            tools.ask(json!({"request": "frame_costs", "operation": "start", "gpu": false}));
            let picture = &tools.ask(json!({"request": "picture"}))["result"];
            assert!(picture["settled_frames"].as_u64().unwrap() > 0);
            let costs = tools.ask(json!({
                "request": "frame_costs", "operation": "read",
                "session": picture["session"], "submission": picture["submission"],
            }));
            let owners = costs["result"]["memory"]["owners"].to_string();
            assert!(owners.contains("slow paint"), "{owners}");

            let before = (prepared.load(Relaxed), plain.load(Relaxed));
            assert!(before.1 > 0, "the first frames had no material to wait for");
            let pixel = tools.ask(json!({"request": "pixel", "x": 48, "y": 60, "parts": true}));
            assert_eq!(pixel["result"]["parts"][0]["effect"], "nothing", "{pixel}");
            // The Sun's shadows are the one part this look draws: it is left out and put back.
            assert_eq!(prepared.load(Relaxed) - before.0, 2);
            assert_eq!(
                plain.load(Relaxed),
                before.1,
                "no reading holds a plain frame"
            );
        },
    );
}
