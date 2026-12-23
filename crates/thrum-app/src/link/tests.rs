//! An engine scene answers its tools over the development link: its settings, its clock, its pictures,
//! what a frame cost and why a pixel looks as it does.

use std::{
    io::{BufRead as _, BufReader, Write as _},
    net::{TcpListener, TcpStream},
    time::Duration,
};

use serde_json::{Value, json};
use thrum_render::capabilities::OpenedDevice;

use crate::{
    offscreen::{Offscreen, open_device},
    sky::{Camera, Controls, Look, SkyGame},
};

const EXTENT: [u32; 2] = [96, 64];

fn scene(ticks: bool) -> SkyGame {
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
struct Tools {
    stream: BufReader<TcpStream>,
    asked: u64,
}

impl Tools {
    fn ask(&mut self, mut request: Value) -> Value {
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
fn linked(test: &str, game: SkyGame, talk: impl FnOnce(Tools) + Send) {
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
        super::serve("test-scene", output, &address).unwrap();
        tools.join().unwrap();
    });
}

#[test]
fn a_scene_answers_its_tools() {
    linked("a_scene_answers_its_tools", scene(true), |mut tools| {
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
        let pixel = tools.ask(json!({"request": "pixel", "x": 48, "y": 60}));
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
    });
}

#[test]
fn a_still_scene_has_no_tick_to_step() {
    linked(
        "a_still_scene_has_no_tick_to_step",
        scene(false),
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
