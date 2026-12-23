//! Follow the walking rig from a crouched stop beside a roe to a second walker
//! above the climb. Only the root motion and stance are scripted here.
use super::{Key, Route, drive, key, ticks};
use crate::{
    Arc, Built, Camera, ControlState, Controls, Duration, Error, LOCOMOTION, Ordering,
    SkinnedPlacement, SkyGame, TICK_RATE, WALKER_LOCOMOTION, clothes, coat, ground, landscape,
};
use thrum_asset_gpu::{Label, Published, SkinningRequest};

pub(crate) const SECONDS: f32 = 15.0;

pub(crate) fn enabled() -> bool {
    thrum_app::sky::browser_query_param("gather").is_some()
        || std::env::var_os("THRUM_CLEARING_GATHER").is_some()
}

fn routes() -> [Route; 3] {
    let walk = |x, z, keys: &[Key]| {
        let start = Published::at([x, ground::height(x, z), z], 0.0);
        drive(start, keys, SECONDS, true)
    };
    let approach = [key(0.1, 0.36, 0.64, 0.0), key(2.1, 0.4, 0.0, 0.0)];
    let mut walker = walk(
        -6.2,
        14.0,
        &[
            approach[0],
            approach[1],
            key(5.9, 0.45, 0.79, 0.0),
            key(8.7, 0.4, 0.0, 0.0),
            key(10.3, 0.4, 1.0, 0.0),
            // Briefly stop, then move again during the first settling step.
            key(11.45, 0.20, 0.0, 0.0),
            key(11.94, 0.25, 1.02, 0.0),
            key(13.12, 0.4, 0.0, 0.0),
        ],
    );
    for span in [0..ticks(3.55), ticks(4.85)..ticks(6.6)] {
        for pose in &mut walker[span] {
            *pose = pose.in_stance(Some(Label::new("crouched")));
        }
    }
    let roe = walk(-7.74, 14.1, &approach);
    let second = walk(
        0.1,
        14.0,
        &[key(10.9, 0.3, 0.8, 0.0), key(12.58, 0.3, 0.0, 0.0)],
    );
    [walker, roe, second].map(|path| Route(path.into()))
}

fn follow([x, y, z]: [f32; 3]) -> Camera {
    // Let the framing pass from the roe to the staggered stance on the plateau.
    let lead = ((x + 4.9) / 4.3).clamp(0.0, 1.0);
    let centre = x - 0.85 + 1.9 * lead;
    // See both feet through the restart on the climb.
    let turn = super::smooth((x + 4.6) / 2.8);
    Camera::look_at(
        [centre + 1.95 + 1.1 * turn, y + 1.35, z + 3.6 - 0.45 * turn],
        [centre, y + 0.83, z],
        39.0,
    )
}

pub(crate) fn build(measure: bool, skinning: SkinningRequest) -> Result<Built, Box<dyn Error>> {
    let mut controls = Controls::new();
    controls
        .slider("clearing.shot", "Follow", 0.0..=1.0)
        .step(1.0)
        .add()?;
    let time = controls
        .slider("clearing.sample", "Fixed sample (-1 plays)", -1.0..=SECONDS)
        .default(-1.0)
        .add()?;
    let state = Arc::new(ControlState::default());
    let control = Arc::clone(&state);
    let [walker, roe, human] = routes();
    let camera = walker.clone();
    let game = SkyGame::new(controls, follow(camera.presented(0, 0.0)), move |c, sky| {
        sky.sun_elevation_degrees = 35.0;
        sky.sun_azimuth_degrees = 125.0;
        control.time.store(c.get(time).to_bits(), Ordering::Relaxed);
    })
    .with_ground(None)
    .with_land_colour(crate::LAND)
    .with_tick_duration(Duration::from_secs_f64(1.0 / f64::from(TICK_RATE)))?;
    let floor = ground::shared();
    let actor = |skin: SkinnedPlacement, set, entity, path: Route| {
        let state = Arc::clone(&state);
        skin.moved_by(set, entity, 0, move |tick| path.at(tick))
            .on_ground(Arc::clone(&floor))
            .presented_at(move |t| state.presented(t.tick, t.alpha))
    };
    let skins = vec![
        actor(
            SkinnedPlacement::new(clothes(), "walker/skeleton", "walker/clip"),
            WALKER_LOCOMOTION,
            7,
            walker,
        ),
        actor(
            SkinnedPlacement::new(coat(0), "roe/skeleton", "roe/clip"),
            LOCOMOTION,
            1,
            roe,
        ),
        actor(
            SkinnedPlacement::new(crate::human_clothes(), "human/skeleton", "human/clip"),
            "human/locomotion",
            558,
            human,
        ),
    ];
    let (game, stats) = game.with_skinned_meshes_request(landscape(), skins, measure, skinning)?;
    Ok((
        game.with_endpoint_camera(move |clock, alpha| {
            let (tick, u) = state.presented(clock.tick, alpha);
            follow(camera.presented(tick, u))
        }),
        stats,
    ))
}
