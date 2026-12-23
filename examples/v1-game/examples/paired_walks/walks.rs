//! The proving ground's named walks, drawn one frame at a time.

use std::collections::BTreeMap;

use thrum_bench::paired::{
    Frame,
    exchange::{Prepare, Prepared, Program, serve},
};
use thrum_test_support::paired::{
    ADDS_WORK, AddedWork, Stage, mid_tick, run_ticks, scale, shader_edits, try_shader_edits,
};
use v1_game::paired_timing::{self, Walk};

/// Frames drawn before the walk so that history and exposure have settled.
const SETTLING_FRAMES: u64 = 12;

#[derive(Default)]
struct Game(Option<(Stage, paired_timing::Prepared)>);

impl Program for Game {
    type Error = String;

    fn prepare(&mut self, request: &Prepare) -> Result<Prepared, String> {
        let walk = Walk::named(&request.walk)
            .ok_or_else(|| format!("v1-game has no walk named {}", request.walk))?;
        let stage =
            pollster::block_on(Stage::open(request.output, wgpu::TextureFormat::Bgra8Unorm))
                .map_err(|error| error.to_string())?;
        let opened = &stage.opened;
        let mut walk = pollster::block_on(paired_timing::prepare(
            walk,
            request.sun_hour,
            (&opened.device, &opened.queue, &opened.capabilities),
            stage.config(),
            &stage.surface(),
            added_work(),
        ))
        // An edited shader that does not compile says more than the pipeline that wanted it.
        .map_err(|error| {
            shader_edits().map_or_else(|refused| refused.to_string(), |_| error.to_string())
        })?;
        let edited = shader_edits().map_err(|error| error.to_string())?;
        walk.host
            .set_render_scale(scale(request.scale_percent).map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;
        walk.host.set_timing_requested(true);
        let start = walk.tick(0);
        let settled = start.saturating_sub(SETTLING_FRAMES).max(1);
        run_ticks(&mut walk.host, 1..=settled - 1).map_err(|error| error.to_string())?;
        walk.settle_sun().map_err(|error| error.to_string())?;
        for tick in settled..start {
            stage
                .draw(&mut walk.host, mid_tick(tick))
                .map_err(|error| error.to_string())?;
        }
        let mut settings: BTreeMap<String, String> = BTreeMap::from([
            ("recipe", format!("{:?}", opened.capabilities.recipe())),
            (
                "reconstruction",
                format!("{:?}", walk.host.reconstruction()),
            ),
            ("culling", format!("{:?}", walk.host.camera_culling())),
            ("Sun hour", format!("{:.2}", walk.sun_hour())),
        ])
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect();
        if let Some(shaders) = edited {
            settings.insert("shaders each edit changed".to_owned(), shaders);
        }
        let frames = walk.frames;
        self.0 = Some((stage, walk));
        Ok(Prepared { frames, settings })
    }

    fn draw(&mut self, frame: u32) -> Result<Frame, String> {
        let (stage, walk) = self.0.as_mut().ok_or("draw before prepare")?;
        let tick = walk.tick(frame);
        walk.place(tick).map_err(|error| error.to_string())?;
        let next = walk.host.world().tick() + 1;
        run_ticks(&mut walk.host, next..=tick - 1).map_err(|error| error.to_string())?;
        let drawn = stage
            .draw(&mut walk.host, mid_tick(tick))
            .map_err(|error| error.to_string())?;
        if drawn.sample.tick != tick {
            return Err(format!("drew tick {} for tick {tick}", drawn.sample.tick));
        }
        Ok(Frame {
            frame,
            pose: walk.pose(tick, drawn.sample.presentation_alpha),
            output: stage.profile.extent,
            drawn: drawn.sample.render_extent,
            gpu_ms: drawn.gpu_ms,
            cpu_ms: drawn.cpu_ms(),
            draw_calls: walk.draw_calls(),
        })
    }
}

/// Extra GPU work, in the build that proves the timing finds it.
fn added_work() -> Option<Box<dyn thrum_render::contribution::SceneContribution>> {
    if ADDS_WORK {
        Some(Box::new(AddedWork::default()))
    } else {
        None
    }
}

/// Runs the exchange. The one argument, if any, names a file of shader edits.
pub(crate) fn run() -> std::io::Result<()> {
    if let Some(edits) = std::env::args_os().nth(1) {
        try_shader_edits(&std::fs::read_to_string(edits)?).map_err(std::io::Error::other)?;
    }
    serve(
        &mut Game::default(),
        std::io::stdin().lock(),
        std::io::stdout(),
    )
}
