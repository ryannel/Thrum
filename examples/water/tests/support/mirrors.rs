use std::sync::{Arc, Mutex};
use thrum_water::{
    Optics, Profile, Water,
    query::{QueryLimits, QueryMailbox},
};
use thrum_water_model::{Bed, Body, BodyKind, Map, Stage};

use super::optics::{Rig, camera, sun};

pub(crate) const EXTENT: [u32; 2] = [160, 90];

pub(crate) fn fixture(
    gpu: &thrum_test_support::Gpu,
    mirrors: bool,
) -> (Rig, water_scene::SharedReport, QueryMailbox) {
    let (rig, report, queries, _) = fixture_at(gpu, mirrors, thrum_water::quality::Preset::High);
    (rig, report, queries)
}

pub(crate) fn fixture_at(
    gpu: &thrum_test_support::Gpu,
    mirrors: bool,
    preset: thrum_water::quality::Preset,
) -> (
    Rig,
    water_scene::SharedReport,
    QueryMailbox,
    thrum_water::quality::Control,
) {
    // Two dividing banks isolate the basins from the sea and each other.
    let ridge = [-3.0, -3.0, -3.0, 6.0, 2.0, 2.0, 2.0, 10.0, 6.0, 6.0, 10.0];
    let wall = [-3.0, -3.0, -3.0, 6.0, 6.0, 6.0, 6.0, 10.0, 10.0, 10.0, 10.0];
    let heights = [wall, ridge, ridge, ridge, ridge, ridge, wall].concat();
    let body = |kind, name: &str, level| Body {
        kind,
        name: name.into(),
        level,
        stage: Stage {
            min: 0.0,
            max: 0.0,
            value: 0.0,
        },
        fetch: 100.0,
        gains: [0.0; 4],
    };
    let map = Map::prepare(
        Bed::new([-14.0, -12.0], 4.0, [11, 7], heights).expect("fixture bed"),
        vec![
            body(BodyKind::Sea, "sea", 0.0),
            body(BodyKind::Basin { seed: [6.0, 0.0] }, "lake", 4.0),
            body(BodyKind::Basin { seed: [18.0, 0.0] }, "pond", 8.0),
        ],
        thrum_water_model::Profile {
            margin_height: 0.5,
            swash_ratio: 0.7,
        },
    )
    .expect("separate water levels");
    let profile = Profile {
        omit_waves: true,
        scene_mirror: mirrors,
        optics: Some(Optics::default()),
        query: Some(QueryLimits {
            points: 2,
            max_age: 4,
        }),
        ..Profile::default()
    };
    let water = Water::mapped(
        Arc::new(Mutex::new(map)),
        thrum_sea_model::Spectrum::still(),
        profile,
    )
    .expect("fixture water")
    .with_quality(preset);
    let control = water.quality_control();
    let report = water.report();
    let queries = water.query_mailbox().expect("fixture query");
    let camera = camera([1.0, 22.0, -10.0], [1.0, 1.0, 1.0], 0.9, 1.0 / 2048.0);
    let mut rig = Rig::with_extent(gpu, &camera, sun(35.0, 0.0), &[], None, EXTENT);
    rig.host
        .set_scene_contribution(Box::new(water))
        .expect("prepare mirror slots");
    (rig, report, queries, control)
}
