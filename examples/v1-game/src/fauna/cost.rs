//! WP2.4 paired near/far animation cost measurement on Mac Metal with the real
//! FOREST-ASSETS WP3 deer & bird on the real TERRAIN WP2 valley and river.

use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use thrum_app::{
    offscreen::Offscreen,
    sky::{Camera, ContentStatus, Controls, Look, SkyGame, headless_device},
};
use thrum_cloud_model::{DayChange, DayEdit, GroundState, Parameters, State};
use thrum_core::WorldEpoch;

use super::{FaunaError, FaunaFeed, FaunaState, ValleyFaunaGround, prepare_fauna_assets};
use crate::{
    ForestValley,
    simulation::{Command, SimConfig, Simulation, Weather},
};

const EXTENT: [u32; 2] = [1280, 720];
const COST_NAME: &str = "skinned draw";

fn camera(far: bool) -> Camera {
    if far {
        // ~46 m from both deer and bird (> 32 m far_distance), keeping both in main view.
        Camera::look_at([-4.0, 22.0, 38.0], [-15.5, 9.5, -6.5], 36.0)
    } else {
        // Gameplay bank distance (~10 m), both deer at bank and hawk in flight visible.
        Camera::look_at([-9.2, 10.6, 2.2], [-15.0, 9.2, -6.0], 46.0)
    }
}

fn precompute_interval(valley: &Arc<ForestValley>) -> Result<Vec<Arc<FaunaState>>, String> {
    let config = SimConfig {
        tick_hz: std::num::NonZeroU32::new(60).expect("60 Hz"),
        entity_capacity: 1,
        peer_capacity: 2,
        actions_per_frame: 4,
        movement_speed: 6.0,
    };
    let mut sim = Simulation::new_clouded(WorldEpoch(1), config).map_err(|e| format!("{e:?}"))?;
    let fog = crate::clouds::ground::for_content(
        crate::GroundWeather::ForestMist,
        crate::GameContent::Exit,
    )
    .map_err(|e| e.to_string())?
    .fog;
    let mut state = State::new(
        Parameters {
            coverage: 0.0,
            kind: 0.66,
            wind: [2.0, 0.0],
            time_scale: 1.0,
            tower: None,
        },
        0.7,
        0,
    )
    .map_err(|e| e.to_string())?;
    state.set_ground(
        GroundState::new(vec![0.0; fog.rows().len()], 0.0, 244_000.0).map_err(|e| e.to_string())?,
    );
    let ground = Arc::new(ValleyFaunaGround::new(Arc::clone(valley), 7.086));
    let weather = Weather::forest_with_rain(state, fog, 16.2 / 24.0, None)
        .map_err(|e| e.to_string())?
        .with_fauna(FaunaState::new(20_261_209, ground));
    sim.seed_weather(Some(weather))
        .map_err(|e| format!("{e:?}"))?;

    sim.step(&[Command::EditForestDay(DayEdit {
        tick: 1,
        change: DayChange::Hold(true),
    })])
    .map_err(|e| format!("{e:?}"))?;
    // Advance to tick 180 so the deer is walking toward the bank and the bird is actively flying.
    for _ in 2..=180 {
        sim.step(&[]).map_err(|e| format!("{e:?}"))?;
    }
    let mut states = Vec::with_capacity(72);
    for _ in 0..72 {
        sim.step(&[]).map_err(|e| format!("{e:?}"))?;
        let page = sim.published_page().map_err(|e| format!("{e:?}"))?;
        let fauna = page
            .fauna()
            .cloned()
            .ok_or_else(|| "missing fauna state".to_owned())?;
        states.push(fauna);
    }
    Ok(states)
}

/// Run the paired near/far Metal cost tripwire for WP2.4 and write `adapter.txt`, `near.csv`, `far.csv`.
///
/// # Errors
/// Returns an error if the valley/fauna stores cannot open or if GPU timestamps/visibility fail.
pub fn run(
    output: &Path,
    fauna_store: &Path,
    valley_dir: &Path,
    valley_store: &Path,
) -> Result<(), FaunaError> {
    run_inner(output, fauna_store, valley_dir, valley_store).map_err(FaunaError::new)
}

fn run_inner(
    output: &Path,
    fauna_store: &Path,
    valley_dir: &Path,
    valley_store: &Path,
) -> Result<(), String> {
    let dir = valley_dir;
    let manifest = fs::read_to_string(dir.join("valley.json")).map_err(|e| e.to_string())?;
    let ground_bytes = fs::read(dir.join("ground.bin")).map_err(|e| e.to_string())?;
    let surface = fs::read(dir.join("surface.bin")).ok();
    let river = fs::read(dir.join("river.bin")).ok();
    let valley = Arc::new(
        ForestValley::open_with_extras(
            &manifest,
            &ground_bytes,
            surface.as_deref(),
            river.as_deref(),
        )
        .map_err(|e| e.to_string())?,
    );
    let states = precompute_interval(&valley)?;

    fs::create_dir_all(output).map_err(|e| e.to_string())?;
    let (device, queue, caps) =
        pollster::block_on(headless_device()).map_err(|e| format!("headless device: {e}"))?;
    fs::write(
        output.join("adapter.txt"),
        format!(
            "Adapter: {:?}\nRecipe: {:?}\nViewport: {}x{}\nMode: isolated main-view cooked skin pass on real forest valley and river, capture off\n",
            caps.adapter(),
            caps.recipe(),
            EXTENT[0],
            EXTENT[1],
        ),
    )
    .map_err(|e| e.to_string())?;

    for (label, far) in [("near", false), ("far", true)] {
        let feed = FaunaFeed::new();
        feed.publish(Arc::clone(&states[0]));

        let terrain_assets = valley
            .prepare(PathBuf::from(valley_store).into())
            .map_err(|e| e.to_string())?;
        let terrain_stats = terrain_assets.stats();
        let river_map = valley.prepare_river_map().map_err(|e| e.to_string())?;
        let fauna_assets =
            prepare_fauna_assets(PathBuf::from(fauna_store).into(), feed.clone(), true)
                .map_err(|e| e.to_string())?;
        let fauna_stats = fauna_assets.stats();

        let mut contributions: Vec<Box<dyn thrum_render::contribution::SceneContribution>> =
            vec![Box::new(terrain_assets), Box::new(fauna_assets)];
        if let Some(map) = river_map {
            let water = ForestValley::prepare_river_water(Arc::new(std::sync::Mutex::new(map)))
                .map_err(|e| e.to_string())?;
            contributions.push(Box::new(water));
        }

        let mut controls = Controls::new();
        let _dummy = controls
            .slider("fauna.cost", "Cost sample", 0.0..=72.0)
            .default(0.0)
            .add()
            .map_err(|e| e.to_string())?;
        let cam = camera(far);
        let game = SkyGame::new(controls, cam, move |_c, sky| {
            sky.camera = cam;
            sky.sun_elevation_degrees = 24.0;
            sky.sun_azimuth_degrees = 140.0;
        })
        .with_look(Look::reference())
        .with_ground(None)
        .with_tick_duration(Duration::from_secs_f64(1.0 / 60.0))
        .map_err(|e| e.to_string())?
        .with_contribution(
            Box::new(thrum_render::contribution::SceneContributions::new(
                contributions,
            )),
            || ContentStatus::Drawn(2),
        );

        let mut scene = Offscreen::new(game, &device, &caps, &queue, EXTENT)
            .map_err(|e| format!("offscreen: {e}"))?;
        scene.set_timing_requested(true);

        // Warm until both terrain and fauna cooked stores have drawn.
        let warm_start = Instant::now();
        loop {
            let _ = scene.step().map_err(|e| e.to_string())?;
            device
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(|e| format!("poll: {e:?}"))?;
            while scene.completed().map_err(|e| e.to_string())?.is_some() {}
            let t_ready = terrain_stats
                .lock()
                .map_err(|_| "terrain stats")?
                .drawn_manifest_hash
                .is_some();
            let (f_ready, main_instances) = {
                let s = fauna_stats.lock().map_err(|_| "fauna stats")?;
                (s.drawn_manifest_hash.is_some(), s.animation.main_instances)
            };
            if t_ready && f_ready && main_instances == 2 {
                break;
            }
            if warm_start.elapsed() > Duration::from_secs(30) {
                return Err(format!(
                    "{label}: timed out waiting for valley+fauna residency (terrain={t_ready}, fauna={f_ready}, main_instances={main_instances})"
                ));
            }
        }

        let mut out = BufWriter::new(
            File::create(output.join(format!("{label}.csv"))).map_err(|e| e.to_string())?,
        );
        writeln!(
            out,
            "sample,seconds,submission,instances,joints,sampled_joints,animation_cpu_ns,palette_bytes,skinned_draw_gpu_ns"
        )
        .map_err(|e| e.to_string())?;

        for (sample, state) in states.iter().enumerate() {
            feed.publish(Arc::clone(state));
            let seconds = 3.0 + sample as f32 / 60.0;
            let start = Instant::now();
            while !scene.step().map_err(|e| e.to_string())?.submitted {
                device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .map_err(|e| format!("poll: {e:?}"))?;
                while scene.completed().map_err(|e| e.to_string())?.is_some() {}
                if start.elapsed() > Duration::from_secs(10) {
                    return Err(format!("{label}: frame {sample} did not submit"));
                }
            }
            let order = scene.last_submission().ok_or("no submission order")?;
            let frame = complete(&mut scene, &device, order)?;
            let animation = fauna_stats.lock().map_err(|_| "fauna stats")?.animation;
            let duration = frame
                .gpu_pass_ns
                .as_ref()
                .and_then(|report| {
                    report
                        .passes()
                        .iter()
                        .find(|pass| pass.name.ends_with(COST_NAME))
                })
                .ok_or("missing isolated skinned draw GPU sample")?
                .nanoseconds;
            if animation.main_instances != 2 || frame.render_extent != EXTENT {
                return Err(format!(
                    "{label} sample {sample}: expected 2 visible instances at {:?}, got {} at {:?}",
                    EXTENT, animation.main_instances, frame.render_extent
                ));
            }
            writeln!(
                out,
                "{sample},{seconds},{order},{},{},{},{},{},{duration}",
                animation.instances,
                animation.joints,
                animation.sampled_joints,
                animation.cpu_time.as_nanos(),
                animation.palette_bytes,
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn complete(
    scene: &mut Offscreen<SkyGame>,
    device: &wgpu::Device,
    order: u64,
) -> Result<thrum_render::runtime::FrameSample, String> {
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| format!("poll: {e:?}"))?;
    let start = Instant::now();
    loop {
        if let Some(frame) = scene.completed().map_err(|e| e.to_string())?
            && frame.submission_order == order
        {
            return Ok(frame);
        }
        if start.elapsed() > Duration::from_secs(10) {
            return Err("diagnostic submission did not complete".into());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}
