//! Wind, moving rain shadows and deposits on the actual world tick.
use thrum_cloud_model::{ColdPool, Condensate, Front, FrontFrame, Parameters, Sounding, State};
use thrum_rain_model::{
    Precipitation, PrecipitationSample, Profile, RainSource, Shelter, ShelterGrid,
};

fn roof(x: [f64; 2], y: f64, share: f64) -> Shelter {
    let [a, b] = x;
    Shelter {
        name: "roof".into(),
        share,
        triangles: vec![
            [[a, y, -3.0], [b, y, -3.0], [b, y, 3.0]],
            [[a, y, -3.0], [b, y, 3.0], [a, y, 3.0]],
        ],
    }
}

fn wall(x: f64) -> Shelter {
    Shelter {
        name: "wall".into(),
        share: 0.0,
        triangles: vec![
            [[x, 0.0, -3.0], [x, 2.4, -3.0], [x, 2.4, 3.0]],
            [[x, 0.0, -3.0], [x, 2.4, 3.0], [x, 0.0, 3.0]],
        ],
    }
}

fn grid(shelters: &[Shelter], edge: f64) -> ShelterGrid {
    ShelterGrid::prepare(
        [-8.0, -4.0],
        [160, 80],
        shelters,
        &Profile {
            edge_width: edge,
            ..Profile::default()
        },
    )
    .expect("valid shelter geometry")
}

fn frame() -> (FrontFrame, State) {
    let air = Sounding {
        temperature: 25.0,
        dew_point: 19.0,
        lapse_rate: 7.6,
        cap: 10200.0,
        shear: [13.0, -4.0],
    };
    let pool = ColdPool {
        origin: [0.0, 0.0, -21000.0],
        direction: [0.0, 1.0],
        depth: 1200.0,
        deficit: 7.0,
    };
    let weather = State::new(
        Parameters {
            coverage: 0.9,
            kind: 1.0,
            wind: [3.0, -1.0],
            time_scale: 32.0,
        },
        2.0,
        0,
    )
    .expect("weather controls")
    .with_initial_time(1450.0)
    .expect("weather age");
    let frame = Front::new(31, air, pool)
        .expect("convective front")
        .frame(&weather);
    (frame, weather)
}

#[test]
fn the_front_supplies_world_rate_and_shear_or_typed_absence() {
    let (weather, state) = frame();
    let source = RainSource::Front(Some((&weather, &state)));
    let mut next = state.clone();
    next.step(1, 1.0 / 60.0).expect("advance the weather");
    assert_eq!(
        RainSource::Front(Some((&weather, &next))).sample([0.0; 3], 1),
        PrecipitationSample::Stale
    );
    let [ox, oy, oz] = weather.origin();
    let mut wet = 0;
    for p in weather
        .parcels()
        .iter()
        .filter(|p| p.phase == Condensate::Rain && p.descent[1] < 0.0)
    {
        let centre = [
            ox + p.centre[0] + p.descent[0],
            oy,
            oz + p.centre[2] + p.descent[2],
        ];
        let c = weather.concentrations(centre).expect("shaft centre")[2];
        if c <= 0.0 {
            continue;
        }
        let PrecipitationSample::Valid(sample) = source.sample(centre, 0) else {
            panic!("missing shaft")
        };
        assert_eq!(sample.flux, c * Front::RAIN_WATER * Front::RAIN_FALL_SPEED);
        assert_eq!(sample.velocity[1], -Front::RAIN_FALL_SPEED);
        // All rain cells share this sounding. The mean wind is augmented by
        // half the shear at cloud base, not by propagation of the front.
        let shear = -0.5 * p.descent[1] / 10200.0;
        assert!((sample.velocity[0] - (3.0 + 13.0 * shear)).abs() < 1e-10);
        assert!((sample.velocity[2] - (-1.0 - 4.0 * shear)).abs() < 1e-10);
        wet += 1;
    }
    assert!(wet > 0);
    assert_eq!(source.sample([0.0; 3], 1), PrecipitationSample::Stale);
    assert_eq!(
        source.sample([f64::NAN; 3], 0),
        PrecipitationSample::Outside
    );
    assert_eq!(
        RainSource::Front(None).sample([0.0; 3], 0),
        PrecipitationSample::Unavailable
    );
    let invalid = RainSource::Authored(Precipitation {
        flux: 0.1,
        velocity: [0.0; 3],
    });
    assert_eq!(
        invalid.sample([0.0; 3], 0),
        PrecipitationSample::Unsupported
    );
}

#[test]
fn projected_flux_respects_true_area_and_windward_faces() {
    for wind in [-20.0, 0.0, 5.0, 20.0] {
        let rain = Precipitation {
            flux: 0.025,
            velocity: [wind, -8.0, 3.0],
        };
        assert_eq!(rain.incident([0.0, 1.0, 0.0]), rain.flux);
        assert_eq!(rain.incident([0.0, -1.0, 0.0]), 0.0);
        let caught = rain.incident([-1.0, 0.0, 0.0]);
        assert!((caught - 0.025 * wind.max(0.0) / 8.0).abs() < 1e-14);
        let normal = [0.8, 0.6, 0.0];
        let slope = rain.incident(normal);
        assert!((slope - (0.015 - 0.0025 * wind).max(0.0)).abs() < 1e-14);
        if wind > 10.0 {
            assert_eq!(slope, 0.0);
        }
    }
}

#[test]
fn calm_is_bit_exact_and_wind_moves_the_lee_on_the_same_grid() {
    let mut slab = roof([0.0, 4.0], 2.4, 0.0);
    slab.triangles.extend(roof([0.0, 4.0], 2.2, 0.0).triangles);
    let canopy = grid(&[slab, wall(-3.0)], 0.3);
    for i in -240..250 {
        let point = [f64::from(i) * 0.03, 0.0, 0.3];
        assert_eq!(
            canopy.exposure(point, [0.0, -7.0, 0.0]).to_bits(),
            canopy.canopy().exposure(point).to_bits()
        );
    }
    let east = [8.0, -8.0, 0.0];
    let west = [-8.0, -8.0, 0.0];
    assert_eq!(canopy.exposure([1.0, 0.0, 0.0], east), 1.0);
    assert_eq!(canopy.exposure([1.0, 0.0, 0.0], west), 0.0);
    assert_eq!(canopy.exposure([5.0, 0.0, 0.0], east), 0.0);
    assert_eq!(canopy.exposure([-2.0, 0.0, 0.0], east), 0.0);
    assert_eq!(canopy.exposure([-2.0, 0.0, 0.0], west), 0.0);
    assert_eq!(canopy.exposure([-3.5, 0.0, 0.0], east), 1.0);
    assert_eq!(canopy.exposure([-3.5, 0.0, 0.0], west), 0.0);
    assert!(matches!(canopy.exposure([2.2,0.0,0.0],east),v if v>0.0 && v<1.0));
    let mut hits = Vec::new();
    canopy.crossings([-4.0, 3.0, 0.0], [-1.0, 0.0, 0.0], &mut hits);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].shelter, 1);
    assert_eq!(hits[0].point, [-3.0, 2.0, 0.0]);
    assert_eq!(hits[0].normal, [-1.0, 0.0, 0.0]);
    canopy.crossings([0.0, 4.0, 0.0], [4.0, 0.0, 0.0], &mut hits);
    assert_eq!(hits.len(), 1);
    assert!((hits[0].point[1] - 2.4).abs() < 1e-12);
}

#[test]
fn each_crown_counts_only_once_and_a_vertical_third_layer_is_refused() {
    let mut crown = roof([-2.0, 2.0], 2.0, 0.6);
    crown
        .triangles
        .extend(roof([-2.0, 2.0], 2.4, 0.6).triangles);
    let other = roof([-2.0, 2.0], 3.0, 0.5);
    let canopy = grid(&[crown.clone(), other.clone()], 0.0);
    assert_eq!(canopy.exposure([0.0, 0.0, 0.0], [3.0, -8.0, 0.0]), 0.3);
    let refusal = ShelterGrid::prepare(
        [-4.0; 2],
        [80; 2],
        &[crown, other, wall(0.0)],
        &Profile::default(),
    )
    .unwrap_err();
    assert!(refusal.to_string().contains("third shelter"));
}

use thrum_rain_model::{
    DropHistory, DropScratch, DropSurface, FallingDrop, Impact, RainField, RainRegion, Receiver,
};

const DOMAIN: RainRegion = RainRegion {
    origin: [-8.0, -4.0],
    spacing: 1.0,
    size: [16, 8],
};

fn wind_change(before: f64, after: f64) -> DropHistory {
    let mut history = DropHistory::new(1.0 / 60.0).expect("60 Hz");
    for tick in 0..180 {
        let wind = if tick < 120 { before } else { after };
        let rain = Precipitation {
            flux: 0.0007,
            velocity: [wind, -8.0, 0.0],
        };
        history
            .commit(
                RainField::sample(DOMAIN, RainSource::Authored(rain), tick, 0.0)
                    .expect("authored weather"),
            )
            .expect("next interval");
    }
    history
}

// Construct a ray which would reach the base at x, t if unobstructed.
// The hash schedule instead picks its upper end first.
fn ray(
    history: &DropHistory,
    canopy: &ShelterGrid,
    x: f64,
    t: f64,
    u: f64,
    base: Receiver,
) -> Impact {
    let launch = t - 0.5;
    let [a, _] = history.drift(launch).expect("release in history");
    let [b, _] = history.drift(t).expect("landing in history");
    FallingDrop {
        start: [x - (b - a), 4.0, 0.0],
        time: launch,
        fall: 8.0,
        class: 0,
        birth: 0.0,
        shelter: u,
    }
    .trace(history, canopy, &mut DropScratch::default(), |_, _| {
        Some(DropSurface {
            height: 0.0,
            normal: [0.0, 1.0, 0.0],
            receiver: base,
        })
    })
    .expect("hit")
}

#[test]
fn the_first_and_last_slanted_drops_clear_the_eave_in_flight() {
    let shelter = grid(&[roof([-4.0, 0.0], 2.4, 0.0)], 0.0);
    let onset = wind_change(0.0, -8.0);
    let easing = wind_change(-8.0, 0.0);
    let mut roof_hits = 0;
    let mut ground_hits = 0;
    for base in [Receiver::Ground, Receiver::Water(0.16)] {
        for lane in 1..=11 {
            let distance = f64::from(lane) * 0.20;
            for step in 0..=39 {
                let elapsed = (f64::from(step) + 0.25) / 100.0;
                let t = 2.0 + elapsed;
                for (wind, through) in [
                    (&onset, elapsed > distance / 8.0),
                    (&easing, elapsed < 0.30 - distance / 8.0),
                ] {
                    let hit = ray(wind, &shelter, -distance, t, 0.7, base);
                    let phases = hit.phases(wind, hit.time, 1.0 / 90.0);
                    assert_eq!(phases.streak.expect("contact frame")[0], hit.point);
                    assert_eq!(phases.splash, Some(0.0));
                    assert_eq!(
                        phases.ring.is_some(),
                        through && matches!(base, Receiver::Water(_))
                    );
                    let before = hit.phases(wind, hit.time - 0.001, 1.0 / 90.0);
                    assert!(
                        before.streak.is_some() && before.ring.is_none() && before.splash.is_none()
                    );
                    if through {
                        ground_hits += 1;
                        assert_eq!(hit.receiver, base);
                        assert!((hit.point[0] + distance).abs() < 1e-10);
                        assert!((hit.time - t).abs() < 1e-12);
                    } else {
                        roof_hits += 1;
                        assert_eq!(hit.receiver, Receiver::Shelter(0));
                        assert!((hit.point[1] - 2.4).abs() < 1e-12);
                        assert!((hit.time - (t - 0.3)).abs() < 1e-12);
                        assert_eq!(
                            hit.phases(wind, t, 0.01),
                            thrum_rain_model::DropPhases::default()
                        );
                    }
                }
            }
        }
    }
    assert!(roof_hits > 0 && ground_hits > 0);
    // Cleared before the wind eased. A present-frame ray here is dry.
    let hit = ray(&easing, &shelter, -1.0, 2.1, 0.1, Receiver::Water(0.3));
    assert_eq!(shelter.exposure(hit.point, [0.0, -8.0, 0.0]), 0.0);
    assert!(hit.phases(&easing, 3.099, 0.01).ring.is_some());
    assert!(hit.phases(&easing, 3.101, 0.01).ring.is_none());
    eprintln!(
        "{roof_hits} roof contacts and {ground_hits} sheltered-fringe arrivals, 11 strips each direction, 0 early or late"
    );
}

#[test]
fn a_drop_rounds_the_wind_step_and_never_teleports_or_passes_a_solid() {
    let wind = wind_change(0.0, -8.0);
    let shelter = grid(&[wall(-1.0)], 0.0);
    let hit = ray(&wind, &shelter, -1.2, 2.2, 0.5, Receiver::Water(0.3));
    assert_eq!(hit.receiver, Receiver::Shelter(0));
    assert!((hit.time - 2.175).abs() < 1e-12);
    assert!((hit.point[0] + 1.0).abs() < 1e-12);
    assert_eq!(hit.normal, [1.0, 0.0, 0.0]);
    assert_eq!(hit.velocity(&wind), Some([-8.0, -8.0, 0.0]));
    let vertical = ray(&wind, &shelter, 0.5, 2.0, 0.5, Receiver::Ground);
    assert_eq!(vertical.velocity(&wind), Some([0.0, -8.0, 0.0]));
    let at_step = hit.drop.point(&wind, 2.0).expect("wind step");
    assert!((at_step[0] - 0.4).abs() < 1e-12);
    assert_eq!(
        hit.drop.point(&wind, 1.95).expect("before gust")[0],
        at_step[0]
    );
    assert!(hit.phases(&wind, 2.201, 0.01).streak.is_none());
    let partial = grid(&[roof([-4.0, 4.0], 2.4, 0.4)], 0.0);
    let intercepted = ray(&wind, &partial, -1.2, 2.2, 0.41, Receiver::Water(0.3));
    let through = ray(&wind, &partial, -1.2, 2.2, 0.39, Receiver::Water(0.3));
    assert_eq!(intercepted.receiver, Receiver::Crown(0));
    assert_eq!(
        intercepted.phases(&wind, 2.2, 0.01),
        thrum_rain_model::DropPhases::default()
    );
    assert_eq!(through.phases(&wind, 2.2, 0.01).ring, Some(0.0));
}

#[test]
fn time_bins_stay_half_open_through_the_entire_retained_history() {
    let mut history = DropHistory::new(1.0 / 60.0).expect("60 Hz");
    for tick in 0..814 {
        let speed = if tick % 2 == 0 { 8.0 } else { -2.0 };
        let sample = Precipitation {
            flux: tick as f64 / 1e6,
            velocity: [speed, -8.0, 0.0],
        };
        let page = RainField::sample(DOMAIN, RainSource::Authored(sample), tick, 0.0)
            .expect("authored weather");
        history.commit(page.clone()).expect("next page");
        history.commit(page).expect("duplicate");
    }
    let start = history.start().expect("retained time");
    assert!(history.drift(start.next_down()).is_none());
    for tick in 694..814 {
        let t = f64::from(tick) * history.step();
        for (now, expected) in [(t.next_down(), tick - 1), (t, tick), (t.next_up(), tick)] {
            let sample = history.sample(now, [0.0, 0.0]).expect("retained interval");
            assert_eq!(sample.flux.to_bits(), (f64::from(expected) / 1e6).to_bits());
        }
    }
    assert!(
        history
            .sample(history.end().expect("history end"), [0.0; 2])
            .is_none()
    );
    let [end, _] = history
        .drift(history.end().expect("history end"))
        .expect("completed drift");
    assert!((end - 407.0 * 6.0 / 60.0).abs() < 1e-10);
}

#[test]
fn a_roof_face_only_catches_drops_inside_its_prepared_columns() {
    let grid = ShelterGrid::prepare(
        [-1.0; 2],
        [20; 2],
        &[roof([-4.0, 2.0], 2.4, 0.0)],
        &Profile {
            edge_width: 0.0,
            ..Profile::default()
        },
    )
    .expect("roof extending beyond both edges");
    // Both paths end inside. Only the shallow slant crosses the top
    // inside the physical domain.
    assert_eq!(grid.exposure([0.0; 3], [8.0, -8.0, 0.0]), 1.0);
    assert_eq!(grid.exposure([0.0; 3], [1.0, -8.0, 0.0]), 0.0);
    let mut hits = Vec::new();
    grid.crossings([-3.0, 3.0, 0.0], [0.0; 3], &mut hits);
    assert_eq!(hits, []);
}

use std::sync::Arc;
use thrum_rain_model::{
    Drain, Ground, GroundClass, RainInterval, RainPatch, RainState, RainTerrain, RainTiles, Tree,
};

const TILES: RainRegion = RainRegion {
    origin: [-8.0, -4.0],
    spacing: 0.25,
    size: [64, 32],
};

fn terrain() -> RainTiles {
    terrain_with_edge(0.2)
}

fn terrain_with_edge(edge: f64) -> RainTiles {
    let shelters = Arc::new(grid(
        &[
            roof([-4.0, -2.0], 2.4, 0.0),
            wall(1.0),
            roof([4.0, 5.0], 2.4, 0.35),
        ],
        edge,
    ));
    let mut patches = Vec::new();
    let mut bed = Vec::new();
    for i in 0..TILES.size[0] * TILES.size[1] {
        let [x, z] = TILES.centre(i);
        let y = if (x - 0.1).hypot(z - 2.0) < 0.8 {
            -0.03
        } else {
            0.0
        };
        bed.push(y);
    }
    let ground =
        Ground::new(TILES.origin, TILES.spacing, TILES.size, bed).expect("complete ground");
    let tree =
        Tree::prepare(&ground, shelters.canopy(), &Profile::default()).expect("one depression");
    assert_eq!(tree.hollow_count(), 1);
    let mut state = RainState::new(&tree);
    state.pour(&tree, 0, 0.012).expect("initial shallow pool");
    for (i, &height) in tree.ground().heights().iter().enumerate() {
        let [x, z] = TILES.centre(i);
        let drain = if x > 6.0 {
            Drain::Reservoir(0.35)
        } else if tree.labels()[i] == 0 {
            Drain::Hollow(0)
        } else {
            Drain::Edge
        };
        let normal = if z < -2.0 && (-1.0..1.0).contains(&x) {
            if x < 0.0 {
                [-0.6, 0.8, 0.0]
            } else {
                [0.6, 0.8, 0.0]
            }
        } else {
            [0.0, 1.0, 0.0]
        };
        patches.push(RainPatch {
            bed: height,
            normal,
            class: 0,
            drain,
        });
    }
    let stone = GroundClass {
        pores: 0.00004,
        soak: 0.004,
        percolation: 0.001,
        relief: 0.00002,
        steepest: 1.0,
        share: 0.45,
        porosity: 0.8,
        film_roughness: 0.19,
    };
    RainTiles::new(
        RainTerrain {
            weather: DOMAIN,
            region: TILES,
            ground: patches,
            classes: vec![stone],
            shelters,
            tree: Some(Arc::new(tree)),
        },
        Some(state),
        1.0 / 60.0,
    )
    .expect("tile domain")
}

fn weather_page(tick: u64) -> (RainInterval, RainField) {
    let shift = tick as f64 / 7.0;
    let mut cells = Vec::new();
    for id in 0..DOMAIN.count().expect("coarse weather") {
        let [x, _] = DOMAIN.centre(id);
        let flux = if (x + 7.0 - shift).abs() < 2.0 {
            0.025
        } else {
            0.0
        };
        let u = if tick < 62 { 5.0 } else { -2.0 };
        cells.push(Precipitation {
            flux,
            velocity: [u, -8.0, 0.0],
        });
    }
    let field = RainField::from_cells(DOMAIN, tick, cells).expect("moving shaft");
    let interval = RainInterval {
        from_tick: tick,
        to_tick: tick + 1,
        source_revision: 38,
        control_epoch: 4,
        product_revisions: [31, 9],
        flux: field.peak(),
        drying: 0.0003,
        world_dt: 1.0 / 60.0,
    };
    (interval, field)
}

#[test]
fn one_partition_keeps_every_receiver_and_carried_store_in_balance() {
    let mut tiles = terrain();
    let mut totals = [0.0; 6];
    let mut maximum = 0.0_f64;
    let mut previous = 0.0;
    let mut initial = 0.0;
    let mut net = 0.0;
    for tick in 0..184 {
        let (interval, page) = weather_page(tick);
        let r = tiles.apply(interval, page.clone()).expect("physical step");
        if tick == 0 {
            initial = r.before;
        } else {
            assert!((r.before - previous).abs() < 1e-10);
        }
        previous = r.after;
        maximum = maximum
            .max(r.first_hit_error().abs())
            .max(r.balance_error().abs());
        for (sum, value) in totals.iter_mut().zip([
            r.roofs,
            r.walls,
            r.intercepted,
            r.ground,
            r.puddles,
            r.external_reservoir,
        ]) {
            *sum += value;
        }
        net += r.incident - r.percolated - r.dried - r.intercepted - r.external_reservoir - r.edge;
        if tick == 22 {
            let wet = TILES.index([-5.0, 0.0]).expect("behind front");
            let dry = TILES.index([3.5, 0.0]).expect("ahead of front");
            assert!(tiles.stores()[wet].fill > 0.0);
            assert_eq!(tiles.stores()[dry].fill, 0.0);
        }
        if tick > 130 {
            assert_eq!(r.incident, 0.0);
        }
    }
    assert!(maximum < 1e-9);
    assert!((previous - initial - net).abs() < 1e-9);
    assert!(totals.iter().all(|&kg| kg > 0.0), "{totals:?}");
    assert!(tiles.levels()[0] > -0.03);
    eprintln!(
        "first-hit masses kg {totals:?}, worst single-step error {maximum:e}, cumulative error {:e}",
        (previous - initial - net).abs()
    );
}

#[test]
fn save_after_history_rollover_restores_flight_wetness_and_first_hit_receipts() {
    let mut current = terrain();
    for tick in 0..125 {
        let (interval, field) = weather_page(tick);
        current.apply(interval, field).expect("weather page");
    }
    let saved = current.encode();
    let mut restored = terrain();
    assert!(restored.restore(&saved, [99, 0]).is_err());
    restored
        .restore(&saved, [31, 9])
        .expect("load exact products and cursor");
    assert_eq!(restored.encode(), saved);
    // Pause and repeated display samples cannot advance a receipt.
    for _ in 0..10 {
        let _ = restored.surface([0.0, 2.0]);
        let _ = restored.history().drift(2.0);
    }
    let (interval, field) = weather_page(124);
    assert_eq!(
        restored.apply(interval, field.clone()).expect("duplicate"),
        current.receipt()
    );
    let mut conflicting = field.cells().to_vec();
    conflicting[0].velocity[0] += 0.125;
    assert!(
        restored
            .apply(
                interval,
                RainField::from_cells(DOMAIN, 124, conflicting).expect("valid alternative")
            )
            .is_err()
    );
    let (skipped, page) = weather_page(126);
    assert!(restored.apply(skipped, page).is_err());
    assert!(
        restored
            .restore(&saved[..saved.len() - 1], [31, 9])
            .is_err()
    );
    assert_eq!(restored.encode(), saved);
    for tick in 125..149 {
        let (interval, field) = weather_page(tick);
        let a = current
            .apply(interval, field.clone())
            .expect("uninterrupted");
        let b = restored.apply(interval, field).expect("replay");
        assert_eq!(a, b);
        assert_eq!(current.cursor(), restored.cursor());
    }
    assert_eq!(current.encode(), restored.encode());
}

#[test]
fn shared_schedule_is_anchored_and_quality_never_writes_physical_water() {
    use thrum_rain_model::{ImpactSchedule, RainImpacts, RainWindow, RingProfile};
    use thrum_water_model::{RainBands, RainBandsProfile, RateHistory};
    let mut tiles = terrain();
    let mut history = RateHistory::dry(1.0 / 60.0, -1, 62);
    for tick in 0..103 {
        let (mut interval, _) = weather_page(tick);
        let rain = Precipitation {
            velocity: [-1.0, -7.0, 0.25],
            flux: 0.002,
        };
        let field =
            RainField::sample(DOMAIN, RainSource::Authored(rain), tick, 0.0).expect("steady rain");
        history.commit(field.peak());
        interval.flux = field.peak();
        tiles.apply(interval, field).expect("rain arrives");
    }
    let bands = RainBands::new(
        RainBandsProfile::default(),
        Arc::new(RingProfile::default().table()),
        history,
        Arc::new(tiles.terrain().shelters.canopy().clone()),
    )
    .expect("periodic control");
    let stored = tiles.encode();
    let now = 1.70;
    let eye = [5.0, 1.7, 0.0];
    let view = RainWindow::new(eye, [1.0, 0.0, 0.0], 4.0, -0.1);
    let mut schedule = ImpactSchedule::default();
    let before = bands.sample([6.7, 0.1], now);
    let all = schedule
        .evaluate(&tiles, &bands, RainImpacts::High, view, now, 0.01)
        .to_vec();
    let mut seen = [false; 3];
    for drop in &all {
        seen[0] |= drop.phases.streak.is_some();
        seen[1] |= drop.phases.splash.is_some();
        seen[2] |= drop.phases.ring.is_some();
    }
    assert!(
        seen.into_iter().all(|v| v),
        "{seen:?} in {} drops",
        all.len()
    );
    let shifted = RainWindow::new([4.75, 1.75, 0.0], [1.0, 0.0, 0.0], 4.0, -0.1);
    let moved = schedule.evaluate(&tiles, &bands, RainImpacts::High, shifted, now, 0.01);
    let mut matched = 0;
    for event in &all {
        let [x, _, z] = event
            .phases
            .streak
            .map_or(event.impact.point, |[head, _]| head);
        if shifted.weight([x, z]) > 0.0 {
            let other = moved
                .iter()
                .find(|other| event.impact.drop == other.impact.drop)
                .expect("same world key");
            assert_eq!(other.phases, event.phases);
            assert_eq!(other.impact, event.impact);
            matched += 1;
        }
    }
    assert!(matched > 10);
    for quality in [
        RainImpacts::Off,
        RainImpacts::Low,
        RainImpacts::Medium,
        RainImpacts::High,
        RainImpacts::Ultra,
    ] {
        let events = schedule.evaluate(&tiles, &bands, quality, view, now, 0.01);
        assert_eq!(events.is_empty(), quality == RainImpacts::Off);
        for total in [1.0, 6.0, 125.0, 400.0] {
            for step in 0..=100 {
                let w = f64::from(step) / 100.0;
                let [close, far] = quality.rates(total, w);
                assert!((close + far - total).abs() < 1e-12);
                if total <= quality.ceiling() && step == 100 {
                    assert_eq!(far, 0.0);
                }
            }
        }
        assert_eq!(before, bands.sample([6.7, 0.1], now));
        assert_eq!(tiles.encode(), stored);
    }
    let replay = schedule.evaluate(&tiles, &bands, RainImpacts::High, view, now, 0.01);
    assert_eq!(replay, all);
    eprintln!("{matched} identical arrivals across a 25cm moving view crop");
}

#[test]
fn calm_ground_and_partial_crown_receipts_use_the_exact_vertical_footprint() {
    // Both roof and crown cross the integration footprint of ground tiles.
    let mut scene = terrain_with_edge(0.3);
    let (mut interval, _) = weather_page(0);
    let rain = Precipitation {
        velocity: [0.0, -7.0, 0.0],
        flux: 0.005,
    };
    interval.flux = rain.flux;
    let field = RainField::sample(DOMAIN, RainSource::Authored(rain), 0, 0.0).expect("calm");
    let account = scene.apply(interval, field).expect("calm partition");
    let t = scene.terrain();
    let mut partial = 0;
    for (i, &share) in scene.exposures().iter().enumerate() {
        let [x, z] = t.region.centre(i);
        let y = t.ground[i].bed;
        let wanted = t.shelters.canopy().exposure([x, y, z]);
        assert_eq!(share.to_bits(), wanted.to_bits());
        partial += usize::from(share > 0.01 && share < 0.99 && (share - 0.35).abs() > 0.001);
    }
    assert!(partial > 40, "only {partial} soft contacts");
    assert!(account.roofs > 0.0 && account.intercepted > 0.0);
    assert_eq!(account.walls, 0.0);
    assert!(account.first_hit_error().abs() < 1e-9 && account.balance_error().abs() < 1e-9);
}

#[test]
fn a_rising_pool_and_a_spreading_film_cannot_retime_old_impacts() {
    use thrum_rain_model::{ImpactSchedule, RainImpacts, RainWindow, RingProfile};
    use thrum_water_model::{RainBands, RainBandsProfile, RateHistory};
    let mut scene = terrain();
    let mut history = RateHistory::dry(1.0 / 60.0, -1, 62);
    let advance = |tiles: &mut RainTiles, tick| {
        let (mut interval, _) = weather_page(tick);
        let rain = Precipitation {
            velocity: [0.0, -7.0, 0.0],
            flux: 0.025,
        };
        let page =
            RainField::sample(DOMAIN, RainSource::Authored(rain), tick, 0.0).expect("downpour");
        interval.flux = rain.flux;
        tiles.apply(interval, page).expect("fill");
    };
    let bare = scene.surface([-0.5, 0.0]);
    for tick in 0..65 {
        advance(&mut scene, tick);
        history.commit(0.025);
    }
    let bands = RainBands::new(
        RainBandsProfile::default(),
        Arc::new(RingProfile::default().table()),
        history,
        Arc::new(scene.terrain().shelters.canopy().clone()),
    )
    .expect("reference bands");
    let mut schedule = ImpactSchedule::default();
    let view = RainWindow::new([0.0, 1.7, 0.0], [0.0, 0.0, 1.0], 3.25, -0.05);
    let before = schedule
        .evaluate(&scene, &bands, RainImpacts::High, view, 1.07, 0.01)
        .to_vec();
    let level = scene.levels()[0];
    for tick in 65..86 {
        advance(&mut scene, tick);
    }
    assert!(scene.levels()[0] > level);
    assert_ne!(bare, scene.surface([-0.5, 0.0]));
    assert_eq!(bare, scene.surface_at([-0.5, 0.0], 0.0));
    let now = 1.42;
    let later = schedule.evaluate(&scene, &bands, RainImpacts::High, view, now, 0.01);
    let mut persistent = 0;
    for event in &before {
        if event.phases.ring.is_some()
            && now - event.impact.time < 1.0
            && matches!(event.impact.receiver,Receiver::Water(depth) if depth>0.001)
        {
            let aged = later
                .iter()
                .find(|p| p.impact.drop == event.impact.drop)
                .expect("same ring");
            assert_eq!(aged.impact, event.impact);
            assert_eq!(aged.phases.ring, Some(now - event.impact.time));
            persistent += 1;
        }
    }
    assert!(persistent > 10, "{persistent} advancing rings");
    eprintln!("{persistent} water contacts aged in place across a rising puddle");
}

#[test]
fn oblique_rays_keep_exact_hits_on_block_corners_and_in_partial_blocks() {
    // At 12.5 cm a power-of-two grid edge is exactly representable. Aim
    // through the top plane from every quadrant, including off-grid
    // endpoints and rays running along grid lines.
    let shade = ShelterGrid::prepare(
        [-3.0; 2],
        [46, 47],
        &[roof([-2.875, 2.625], 2.0, 0.0)],
        &Profile {
            canopy_cell: 0.125,
            edge_width: 0.0,
            ..Profile::default()
        },
    )
    .expect("sparse grid with partial edge blocks");
    let mut hits = Vec::new();
    for x in [-2.5, -2.0, -1.0, 0.0, 1.0, 2.0, 2.5, 2.6875] {
        for z in [-2.875, -2.0, 0.0, 1.0, 2.0, 2.75, 2.9375] {
            for dx in [-8.0, -0.5, 0.0, 0.75, 5.0] {
                for dz in [-4.25, -1.0, 0.0, 0.5, 7.0] {
                    let a = [x - dx, 4.0, z - dz];
                    let b = [x + dx, 0.0, z + dz];
                    shade.crossings(a, b, &mut hits);
                    let covered = x < 2.625 && z < 2.875;
                    assert_eq!(hits.len(), usize::from(covered), "{a:?} to {b:?}");
                    if covered {
                        assert_eq!(hits[0].fraction, 0.5);
                        assert_eq!(hits[0].point, [x, 2.0, z]);
                    }
                }
            }
        }
    }
}
