//! The 191 poses of the bend that `scripts/valley_cost.py` records, drawn one at a time.

use std::{collections::BTreeMap, io::Write as _, time::Duration};

use thrum_app::{
    Game as _, Gpu,
    sky::{SkyGame, SkyScene, StillWorld},
};
use thrum_bench::paired::{
    Frame,
    exchange::{Prepare, Prepared, Program, serve},
};
use thrum_render::{
    runtime::{FrameHost, FrameWorld as _, SceneSource as _},
    synthetic::OUTPUT_FORMAT,
};
use thrum_test_support::paired::{
    ADDS_WORK, AddedWork, Stage, scale, shader_edits, try_shader_edits,
};
use water_scene::shore::valley::{Arm, Reach};

const FRAMES: u32 = 191;
/// Frames held on the first pose so that history, waves and exposure have settled.
const SETTLING_FRAMES: u32 = 12;
const FRAME_TIME: Duration = Duration::from_nanos(16_666_667);

struct Walk {
    stage: Stage,
    game: SkyGame,
    host: FrameHost<StillWorld, SkyScene>,
    sun_hour: Option<f32>,
}

/// Where the bend's walk is on `frame`: hold, walk the reach, then turn to look up and back.
/// `tests/valley_cost.rs` draws the same poses for the river's cost record.
fn pose(frame: u32, sun_hour: Option<f32>) -> serde_json::Value {
    let position = f64::from(frame.saturating_sub(23).min(95)) / 95.0;
    let turn = f64::from(frame.saturating_sub(118).min(190 - frame)) / 36.0;
    let turn = turn * turn * (3.0 - 2.0 * turn);
    let mut pose = serde_json::json!({
        "walk.auto": false, "walk.contact": false, "walk.progress": position,
        "walk.pan": -11.0 + 16.0 * turn, "walk.tilt": -14.0 + 83.0 * turn,
    });
    if let Some(hour) = sun_hour {
        pose["sky.solar_time"] = hour.into();
    }
    pose
}

impl Walk {
    fn draw(&mut self, frame: u32, now: u32) -> Result<thrum_test_support::paired::Drawn, String> {
        let report = self
            .game
            .controls_mut()
            .apply_file(&pose(frame, self.sun_hour).to_string())
            .map_err(|error| error.to_string())?;
        if !report.problems.is_empty() {
            return Err(report.to_string());
        }
        let (edits, _) = self.game.take_edits();
        SkyGame::apply(&mut self.host, edits).map_err(|error| error.to_string())?;
        self.stage
            .draw(&mut self.host, FRAME_TIME * now)
            .map_err(|error| error.to_string())
    }
}

#[derive(Default)]
struct River(Option<Walk>);

impl Program for River {
    type Error = String;

    fn prepare(&mut self, request: &Prepare) -> Result<Prepared, String> {
        if request.walk != "river" {
            return Err(format!(
                "the water example has no walk named {}",
                request.walk
            ));
        }
        let stage = pollster::block_on(Stage::open(request.output, OUTPUT_FORMAT))
            .map_err(|error| error.to_string())?;
        let replay = Arm::default()
            .build(Reach::Bend)
            .map_err(|error| error.to_string())?;
        let mut game = added_work(replay.scene.game.with_recipe_temporal_sampling());
        let opened = &stage.opened;
        let mut host = pollster::block_on(game.prepare(
            Gpu {
                device: &opened.device,
                queue: &opened.queue,
                capabilities: &opened.capabilities,
                surface: stage.profile,
            },
            Box::new(|| {}),
        ))
        // An edited shader that does not compile says more than the pipeline that wanted it.
        .map_err(|error| {
            shader_edits().map_or_else(|refused| refused.to_string(), |_| error.to_string())
        })?
        .host;
        host.set_render_scale(scale(request.scale_percent).map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;
        host.set_timing_requested(true);
        let mut settings = BTreeMap::from([
            (
                "recipe".to_owned(),
                format!("{:?}", opened.capabilities.recipe()),
            ),
            (
                "reconstruction".to_owned(),
                format!("{:?}", host.reconstruction()),
            ),
        ]);
        settings.extend(
            host.quality_knobs()
                .into_iter()
                .map(|knob| (knob.name, knob.value.to_string())),
        );
        if let Some(shaders) = shader_edits().map_err(|error| error.to_string())? {
            settings.insert("shaders each edit changed".to_owned(), shaders);
        }
        let mut walk = Walk {
            stage,
            game,
            host,
            sun_hour: request.sun_hour,
        };
        for now in 0..SETTLING_FRAMES {
            walk.draw(0, now)?;
        }
        self.0 = Some(walk);
        Ok(Prepared {
            frames: FRAMES,
            settings,
        })
    }

    fn draw(&mut self, frame: u32) -> Result<Frame, String> {
        let walk = self.0.as_mut().ok_or("draw before prepare")?;
        let drawn = walk.draw(frame, SETTLING_FRAMES + frame)?;
        let source = thrum_render::extract::SourceTick {
            tick: drawn.sample.tick,
            ..walk.host.world().source()
        };
        let output = walk.stage.profile.extent;
        let view = walk
            .host
            .source()
            .frame(source, drawn.sample.presentation_alpha, output, None)
            .map_err(|error| error.to_string())?
            .view;
        let pose = view
            .camera_position()
            .into_iter()
            .chain(view.view_proj_columns().into_iter().flatten())
            .map(f64::from)
            .collect();
        Ok(Frame {
            frame,
            pose,
            output,
            drawn: drawn.sample.render_extent,
            gpu_ms: drawn.gpu_ms,
            cpu_ms: drawn.cpu_ms(),
            // The water example keeps no count of its draws.
            draw_calls: BTreeMap::new(),
        })
    }
}

/// The game, with extra GPU work in the build that proves the timing finds it.
fn added_work(game: SkyGame) -> SkyGame {
    if ADDS_WORK {
        game.with_contribution(Box::new(AddedWork::default()), || {
            thrum_app::sky::ContentStatus::Drawn(1)
        })
    } else {
        game
    }
}

/// Runs the exchange. The first argument is the water quality, in the words of
/// `THRUM_WATER_QUALITY`, and a second names a file of shader edits. The first may also be
/// `added-work-alone` to time the added work by itself.
pub(crate) fn run() -> std::io::Result<()> {
    let argument = std::env::args().nth(1);
    if argument.as_deref() == Some("added-work-alone") {
        let times = pollster::block_on(AddedWork::alone(100)).map_err(std::io::Error::other)?;
        let line = serde_json::to_string(&times)?;
        return std::io::stdout().write_all(format!("{line}\n").as_bytes());
    }
    if let Some(edits) = std::env::args_os().nth(2) {
        try_shader_edits(&std::fs::read_to_string(edits)?).map_err(std::io::Error::other)?;
    }
    let quality = water_scene::settings::quality_from_variables(|_| argument.clone())
        .map_err(std::io::Error::other)?;
    water_scene::quality::set_launch(quality);
    serve(
        &mut River::default(),
        std::io::stdin().lock(),
        std::io::stdout(),
    )
}
