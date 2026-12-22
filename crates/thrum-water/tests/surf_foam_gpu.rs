//! The rates handed to the Metal foam stocks on a small plane beach.
use crate::interaction_fixture::Fixture;
use std::f64::consts::TAU;
use thrum_sea_model::{Cascade, Component, LongWaves};
use thrum_water_model::{
    Bed, Body, BodyKind, BreakerSection, Field, Map, Sheet, Stage, SurfProfile, shoaling,
};

const MARGIN: f64 = 0.8;
const SWASH: f64 = 0.7;
const SLOPE: f64 = 0.1;

fn beach(gains: [f64; 4], surf: SurfProfile) -> Map {
    let size = [37, 17];
    let origin = [-32.0, -8.0];
    let bed = Bed::new(
        origin,
        1.0,
        size,
        (0..size[1])
            .flat_map(|_| {
                (0..u32::try_from(size[0]).expect("small beach"))
                    .map(|x| SLOPE * (origin[0] + f64::from(x)))
            })
            .collect(),
    )
    .expect("plane bed");
    from_bed(bed, gains, surf)
}

fn from_bed(bed: Bed, gains: [f64; 4], surf: SurfProfile) -> Map {
    let mut map = Map::prepare(
        bed,
        vec![Body {
            name: "Plane beach".into(),
            kind: BodyKind::Sea,
            level: 0.0,
            stage: Stage {
                min: 0.0,
                max: 0.0,
                value: 0.0,
            },
            fetch: 100_000.0,
            gains,
        }],
        thrum_water_model::Profile {
            margin_height: MARGIN,
            swash_ratio: SWASH,
        },
    )
    .expect("plane map");
    map.enable_surf(surf).expect("plane shore transform");
    map
}

fn wave(amplitude: f64, phase: f64) -> Component {
    Component {
        wave_vector: [TAU / 40.0, 0.0],
        amplitude,
        phase,
    }
}

#[derive(Debug, Default)]
struct Births {
    baseline: f64,
    film_and_air: f64,
    moved_film: f64,
    added_air: f64,
    maximum_index: f64,
}

#[expect(
    clippy::print_stderr,
    reason = "the guard records the submitted birth integrals"
)]
fn measure(map: &Map, wave: Component) -> Option<Births> {
    let mut fixture = Fixture::new_foam(map.clone(), Some(wave), [0.0; 2])?;
    fixture.draw(0);
    fixture.draw(1);
    let (witness, parcels) = fixture.foam_parcels();
    assert_eq!(witness.report.ticks, [0, 1]);
    let dt = Fixture::STEP.as_secs_f64();
    let field = Field {
        layers: std::array::from_fn(|i| {
            LongWaves::new(if i == 0 { vec![wave] } else { vec![] }, 0.7).expect("regular wave")
        }),
    };
    let sheet = map.surf_sheet(&field, 0, dt).expect("surf sheet");
    let transform = map.shore_transform(0).expect("shoaling");
    let profile = map.surf_profile().expect("surf profile");
    let significant_height = 4.0 * wave.amplitude / 2.0_f64.sqrt();
    let swash = (SWASH * significant_height).min(MARGIN);
    let draw = 0.6 / (2.0 * 2.0_f64.sqrt() - 0.6) * swash;
    let spacing = f64::from(witness.spacing[0]);
    let area = spacing * spacing;
    let mut totals = Births::default();
    for z in 0..witness.side {
        for x in 0..witness.side {
            let point = [x, z].map(f64::from);
            let point = std::array::from_fn(|i| {
                f64::from(witness.origins[0][0][i]) + (point[i] + 0.5) * spacing
            });
            let [stocks, movement] = parcels[(z * witness.side + x) as usize];
            let air = -(-f64::from(stocks[0])).ln_1p() / dt;
            let film = f64::from(movement[3]);
            let Some(bed) = map.bed().height(point) else {
                assert_eq!(film, 0.0, "outside the beach at {point:?}");
                continue;
            };
            let depth = -bed;
            let forward = sheet.forward(point);
            // Exclude the transform's lateral boundary from the independent
            // plane-wave calculation. The direction across the beach is +x.
            if point[1].abs() > 6.0 {
                continue;
            }
            if depth + forward.height <= 0.0 {
                assert_eq!([film, air], [0.0, 0.0], "dry at {point:?}");
                continue;
            }
            let sample_depth = depth.max(profile.lag_floor);
            let fade = ((depth - draw) / (0.5 * swash - draw)).clamp(0.0, 1.0);
            let fade = fade * fade * (3.0 - 2.0 * fade);
            let exposure = transform.exposure(0, 0.0, point);
            let gain = exposure.sqrt()
                * (1.0 + (shoaling(wave.wave_vector[0], sample_depth) - 1.0) * fade);
            let amplitude = wave.amplitude * gain;
            let variance = 0.5 * amplitude * amplitude;
            let limit = (0.6 * (depth + swash).max(0.0) / (4.0 * variance.sqrt())).min(1.0);
            let baseline = 0.39 * variance * (1.0 - limit * limit);
            totals.maximum_index = totals
                .maximum_index
                .max(2.0 * amplitude / (0.78 * sample_depth));
            totals.baseline += area * 1.22 * baseline;
            totals.film_and_air += area * (film + air);
            totals.moved_film += area * (film - baseline).max(0.0);
            totals.added_air += area * (air - 0.22 * baseline).max(0.0);
        }
    }
    eprintln!("Metal surf birth integral: {totals:?}");
    assert!(totals.baseline > 0.001);
    assert!(
        (totals.film_and_air - totals.baseline).abs() < 0.005 * totals.baseline,
        "{totals:?}",
    );
    Some(totals)
}

#[test]
fn subcritical_wet_loss_is_distributed() {
    let map = beach([1.0, 0.0, 0.0, 0.0], SurfProfile::default());
    if let Some(totals) = measure(&map, wave(0.12, 0.25)) {
        assert!(totals.maximum_index < 1.0 && totals.moved_film < 0.001 * totals.baseline);
        assert!(totals.added_air < 0.005 * totals.baseline);
    }
}

#[test]
fn breaking_face_receives_a_share_of_the_wet_loss() {
    let map = beach([1.0, 0.0, 0.0, 0.0], SurfProfile::default());
    if let Some(totals) = measure(&map, wave(0.85, 0.5)) {
        assert!(totals.maximum_index > 1.0 && totals.moved_film > 0.005 * totals.baseline);
    }
}

#[test]
fn resolved_lip_releases_air_below_and_spray_above_the_water() {
    let section = BreakerSection::first();
    let (indices, rows) = section
        .rows()
        .map(|(index, row)| {
            let mut row = row.to_vec();
            for sample in &mut row {
                sample.throw *= 4.0;
            }
            (index, row)
        })
        .unzip();
    let profile = SurfProfile {
        section: BreakerSection::new(indices, rows, section.bore_index())
            .expect("test lip resolves on the foam grid"),
        ..SurfProfile::default()
    };
    let map = beach([1.0, 0.0, 0.0, 0.0], profile);
    // Put the falling face in the narrow span that throws. A deeper crest
    // would have no breaking face, and a shallower one would be a bore.
    let point = [-19.125, 0.125];
    let lag = map
        .shore_transform(0)
        .expect("shoaling")
        .sample(0, 40.0, 0.0, point)
        .0;
    let phase = 0.56 - TAU / 40.0 * (point[0] + lag);
    if let Some(totals) = measure(&map, wave(0.85, phase)) {
        assert!(totals.added_air > 0.0002 * totals.baseline, "{totals:?}");
        collapsing_pocket();
    }
}

#[test]
fn calm_and_omitted_waves_make_no_shore_birth() {
    for (gain, component) in [(1.0, None), (0.0, Some(wave(0.85, 0.5)))] {
        let map = beach([gain, 0.0, 0.0, 0.0], SurfProfile::default());
        let Some(mut fixture) = Fixture::new_foam(map, component, [0.0; 2]) else {
            return;
        };
        fixture.draw(0);
        fixture.draw(1);
        let (_, parcels) = fixture.foam_parcels();
        assert!(
            parcels
                .iter()
                .all(|[stock, movement]| stock.iter().all(|&value| value == 0.0)
                    && movement[3] == 0.0)
        );
    }
}

// The solved pocket is narrower than a crest cell. Check the source
// integrated across it against the solver's air volume per metre of crest.
fn collapsing_pocket() {
    let floor = (0..=120)
        .map(|i| ((f64::from(i) - 106.0) * 0.22).clamp(-9.0, -1.3))
        .collect::<Vec<_>>();
    let bed = Bed::new([-100.0, -16.0], 1.0, [121, 33], floor.repeat(33)).expect("reef");
    let mut wave = Component {
        wave_vector: [0.05444, 0.0],
        phase: 0.0,
        amplitude: 2.08,
    };
    let section = BreakerSection::from_swell(&bed, 0.0, [-100.0, 0.0], [20.0, 0.0], wave)
        .expect("sloping reef");
    let run = section.breaker().expect("shoaling run");
    let dt = Fixture::STEP.as_secs_f64();
    let period = TAU / wave.frequency();
    let interval = period / f64::from(u32::try_from(run.venting().len() - 1).expect("small table"));
    let (row, [expected, centre, sigma, _]) = run
        .venting()
        .enumerate()
        .max_by(|a, b| a.1[0].total_cmp(&b.1[0]))
        .expect("cavity vents");
    let at = (f64::from(u32::try_from(row).expect("valid row")) + 0.5) * interval;
    let impact = run.strike().expect("contact");
    assert!(at > impact[0] && expected > 1.);
    let entry = -wave.wave_vector[0] * (run.grid().0 - 100.0);
    wave.phase = entry - wave.frequency() * (at - dt);
    let map = from_bed(
        bed,
        [1., 1., 0., 0.],
        SurfProfile {
            section,
            ..Default::default()
        },
    );
    let mut fixture = Fixture::new_foam(map.clone(), Some(wave), [0.0; 2]).expect("same device");
    fixture.draw(0);
    fixture.draw(1);
    let (witness, parcels) = fixture.foam_parcels();
    let spacing = f64::from(witness.spacing[0]);
    let [x0, z0] = witness.origins[0][0].map(f64::from);
    let mut rate = 0.0;
    let mut moment = 0.0;
    for z in 0..witness.active_side {
        let across = z0 + spacing * (f64::from(z) + 0.5);
        if !(0.0..spacing).contains(&across) {
            continue;
        }
        for x in 0..witness.active_side {
            let s = x0 + spacing * (f64::from(x) + 0.5) + 100.0;
            if (s - centre).abs() > 4.0 * (sigma + spacing) {
                continue;
            }
            let [stocks, movement] = parcels[(z * witness.side + x) as usize];
            let air = -(-f64::from(stocks[0])).ln_1p() / dt;
            let film = f64::from(movement[3]);
            // Eliminate the common distributed loss. Its small neighbour
            // redistribution and the finite receiving cells set the tolerance.
            let gas = spacing * 0.12 * (air - 0.22 * film) / (1.0 - 0.38 * 0.22);
            rate += gas;
            moment += gas * s;
        }
    }
    assert!(
        (rate - expected).abs() < 0.05 * expected,
        "{rate} vs {expected} at {at}, sigma {sigma}"
    );
    assert!(
        (moment / rate - centre).abs() < spacing,
        "gas centroid {} vs {centre}",
        moment / rate
    );
    roller_releases(&mut fixture);
    drop(fixture);
    wave.phase = entry - wave.frequency() * (impact[0] - 2. * dt);
    impact_spray(map, wave, impact);
}

// One oblique short wave crosses the contact line. Its rising faces
// intercept the jet more steeply. No new energy enters that collision.
fn impact_spray(map: Map, wave: Component, impact: [f64; 6]) {
    let mut spectrum = Fixture::spectrum(Some(wave));
    spectrum.cascades[0] = Cascade::new(160., &[(16, 18, 0.01, 0.75)]).expect("crossing wave");
    let ripple = spectrum.cascades[0].components()[0];
    let mut fixture = Fixture::foam_with_spectrum(map, spectrum, [0.; 2]).expect("same device");
    fixture.draw(0);
    // The first presented frame after contact arrives several ticks late.
    fixture.draw(6);
    let parcels = |fixture: &Fixture| {
        let (witness, rows) = fixture.foam();
        let cells = (witness.side * witness.side) as usize;
        rows[4 * cells + 2 + cells / 2..]
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .filter(|s| s[1][2] > 0. && (384.0..448.0).contains(&s[1][3]))
            .collect::<Vec<_>>()
    };
    let first = parcels(&fixture);
    assert!(first.len() > 100, "only {} contact parcels", first.len());
    let speed = impact[3].hypot(impact[4]);
    let [kx, kz] = ripple.wave_vector;
    let k = kx.hypot(kz);
    let mut error = 0.;
    for &[position, launch] in &first {
        let [x, _, z, birth] = position.map(f64::from);
        let [u, v, _, code] = launch.map(f64::from);
        let kick = (code.floor() - 384.) * 0.25;
        assert!((u.hypot(v).hypot(kick) - speed).abs() < 1e-4);
        let (s, c) = ripple.anchored_phase([x, z], birth).sin_cos();
        let slope = -ripple.amplitude * s / (1. - ripple.amplitude * k * c);
        let normal = (impact[4] + impact[3] * slope * kx) / (slope * k).hypot(1.);
        error += (kick - normal).abs();
    }
    // Allow half a 0.25 m/s launch bin on average, including the
    // difference between the analytic wave and its sampled slope.
    let mean = error / f64::from(u32::try_from(first.len()).expect("contact slots"));
    assert!(mean < 0.125, "normal speed error {mean} m/s");
    // A missed presentation must not steer an already airborne parcel.
    fixture.draw(10);
    assert_eq!(first, parcels(&fixture));
}

fn roller_releases(fixture: &mut Fixture) {
    // At peak discharge the vent opens at once. The longer-lived
    // roller keeps ejecting water between presented frames.
    let ticks = [5, 9, 13, 17, 21];
    for tick in ticks {
        fixture.draw(tick);
    }
    let (witness, rows) = fixture.foam();
    let cells = (witness.side * witness.side) as usize;
    // In FoamEndpoints the four stock planes and their two diagnostics
    // precede two scalar handoff planes, then two words per spray slot.
    let start = 4 * cells + 2 + cells / 2;
    let count = 2 * (cells / 16);
    let mut times: Vec<_> = rows[start..start + 2 * count]
        .as_chunks::<2>()
        .0
        .iter()
        .filter(|s| s[1][2] > 0. && (4.0..64.0).contains(&s[1][3]))
        .map(|s| s[0][3])
        .collect();
    let end = 21. * Fixture::STEP.as_secs_f32();
    assert!(times.iter().all(|&t| t >= 0. && t <= end + 1e-6));
    times.sort_unstable_by(f32::total_cmp);
    times.dedup_by_key(|t| t.to_bits());
    assert!(times.len() > ticks.len() + 1, "synchronous spray {times:?}");
}
