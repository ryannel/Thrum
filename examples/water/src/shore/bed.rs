//! The terrain mesh, chart, shore and wading camera share this metre lattice.
use super::Site;
use std::f64::consts::TAU;
use thrum_water_model::{
    Bed, Body, BodyKind, Chart, ChartSamples, FlowBands, FlowBandsProfile, FlowSample, Gauge, Map,
    Profile, River, RiverRouting, Stage, WaterError,
};

pub(super) const HALF_COAST: usize = 84;
// Leave room for both ends of the Point to slope down into the
// incident sea without cutting into the beach beside the ride.
const HALF_REEF: usize = 96;
pub(crate) const POOL: f64 = -0.10;
pub(crate) const POOL_START: f64 = 23.0;
pub(crate) const RATES: [f64; 5] = [0.0, 4.0, 9.0, 15.0, 23.0];
pub(crate) fn centre(z: f64) -> f64 {
    2.44 * (0.133 * z + 0.27).sin() + 0.58 * (0.246 * z - 0.8).sin() + 0.032 * z
}
pub(crate) fn datum(z: f64) -> f64 {
    -0.0035 * z
}
pub(crate) fn radius(z: f64) -> f64 {
    4.65 + 0.62 * (0.238 * z + 0.43).cos() + 0.41 * (0.44 * z + 0.7).sin()
}
pub(crate) fn sea_edge(z: f64) -> f64 {
    1.15 * (z * 0.14).sin() + 0.35 * (z * 0.31).sin()
}
pub(crate) fn lake_edge(z: f64) -> f64 {
    1.15 * (z * 0.23).sin() + 0.58 * (z * 0.48 - 0.1).cos() + 0.009 * z * z
}

pub(crate) fn rough(x: f64, z: f64) -> f64 {
    (x * 0.52 + 0.65 * z).sin() * (z * 0.59 - x * 0.19).cos() * 0.094
        + 0.033 * (1.73 * x + z * 2.7).sin()
        + 0.027 * (z * 2.2 - 1.42 * x).sin()
        + 0.16 * (x * 0.11 + z * 0.23).cos() * (x * 0.43 - z * 0.19).sin()
}

fn height(site: Site, x: f64, z: f64) -> f64 {
    let noise = rough(x, z);
    match site {
        Site::Valley(reach) => reach.height(x, z),
        Site::River => {
            let r = radius(z);
            let d = (x - centre(z)).abs() - r;
            let rise =
                (d * 0.34 + 0.021 * d.min(2.0).powi(2)).max(-1.16) - 0.165 * (d - 2.0).max(0.0);
            let bank = 0.011 * (d - 3.5).max(0.0).powi(2);
            let hill =
                (0.62 + 0.22 * (x * 0.37 - z * 0.24).sin() + 0.17 * (x * 0.41 + z * 0.56).cos())
                    * bank;
            let pool = -0.42 * (-0.036 * ((z + 10.0).powi(2) + (x + 1.5).powi(2))).exp();
            let shoal = 0.36 * (-0.14 * (z - 2.0).powi(2)).exp();
            // End the finite reach in dry banks outside the inlet and outlet sections.
            let ends = ((z + 8.0).abs() - 38.5).max(0.0) * 3.1;
            let river = datum(z) + rise + hill + pool + shoal + noise * (0.71 + 0.072 * d.max(0.0));
            let basin = (-1.6 + 0.04 * noise + 1.8 * (x.abs() - 7.0).max(0.0)).max(-1.7);
            let f = ((z - 16.5) / 6.0).clamp(0.0, 1.0);
            let s = f * f * (3.0 - 2.0 * f);
            river.max(rock(x, z)) * (1.0 - s) + basin * s + ends
        }
        Site::Lake => {
            let rim = (lake_edge(z).min(18.0) - x)
                .max(x - 65.0 + 0.008 * z * z)
                .max(z.abs() - 44.0);
            let isle = 2.1 - 0.28 * (x - 26.0).hypot(z + 16.0);
            let basin = (rim * 0.23).max(-5.4).max(isle);
            let rise =
                (0.0016 + 0.0013 * (x * 0.14 + z * 0.082).sin()) * (rim - 3.0).max(0.0).powi(2);
            basin + rise + noise * (0.65 + 0.1 * rim.max(0.0))
        }
        Site::Sea | Site::Reef(_) => {
            let land = sea_edge(z) - x;
            let promontory = 1.0 + 1.6 * (-0.012 * (z + 34.0).powi(2)).exp();
            let dune = 0.013 * (land - 5.0).max(0.0).powi(2);
            // Carry the bays and spurs of sand below the waterline so
            // the shallow flow can bend and separate over the shoals.
            // Return to the 1 in 12 plane before the run-up inlet.
            let t = ((9.0 - x) / 7.0).clamp(0.0, 1.0);
            let strand = t * t * (3.0 - 2.0 * t);
            // Low beach cusps divide the returning flow into channels.
            let cusp = (0.61 * z + 0.86 * (0.22 * z).sin()).sin();
            // Oblique ridges of shingle leave shallow gullies between
            // the cusps. Resolve both sides on the metre survey.
            let ridge = (1.55 * z + 0.64 * (0.46 * z).sin() + 0.28 * land).sin() * (0.5 * z).sin();
            let (apron, shoal) = if site == Site::Sea {
                (
                    (-0.083 * (land + 1.3).powi(2)).exp(),
                    (-0.22 * (land + 3.8).powi(2)).exp(),
                )
            } else {
                (0., 0.)
            };
            let dry = land * 0.105
                + dune * promontory
                + noise * (0.32 + 0.10 * land.max(0.0))
                + 0.19 * cusp * apron
                + 0.32 * ridge * shoal;
            if let Site::Reef(input) = site {
                let span = HALF_REEF as f64;
                // Keep the measured grade on the submerged shelf. The
                // sand, including the dry beach, also has to meet the
                // nine-metre inlet where the depth limiter ends.
                let grade = input.slope.max((9.0 - input.depth) / span);
                let flank = 9.0 - grade * (span - z.abs());
                let reef = (input.slope * (x - 22.0))
                    .max(flank)
                    .clamp(input.depth, 9.0);
                let shore = if land < 0.0 {
                    -reef.min(-land * 0.21)
                } else {
                    dry
                };
                // Round each headland into the inlet with a level join.
                let run = 20. + 5. * (x * 0.08 + z.signum()).sin() + 2. * noise;
                let margin = ((span - z.abs()) / run).clamp(0., 1.);
                let shelf = margin * margin * (3. - 2. * margin);
                return shore * shelf - 9. * (1. - shelf);
            }
            // A submerged sand bar cut by channels outside the breaking
            // slope. The middle transect keeps its one-in-twelve grade.
            let bar = (std::f64::consts::PI * ((x - 50.) / 30.).clamp(0., 1.))
                .sin()
                .powi(2);
            let shoals = 1.65 * (0.16 * z).sin() + 0.85 * (0.31 * z).sin();
            let wet = -x / 12.0 + bar * shoals;
            wet + (dry - wet) * strand
        }
    }
}

// Eroded ribs of bedrock, in metres relative to the channel axis.
// The solver and the terrain both use the same upper surface.
fn rock(x: f64, z: f64) -> f64 {
    let mut top = -6.0_f64;
    for [across, along, width, length, cap, skew] in [
        [-1.4, 8.5, 1.4, 1.5, 0.32, 0.47],
        [0.4, 7.8, 0.8, 1.4, 0.1, 0.26],
        [2.5, 5.3, 1.4, 1.8, 0.57, -0.1],
        [-2.2, 1.7, 1.33, 1.62, 0.27, 0.45],
        [0.7, 2.4, 1.39, 2.05, 0.05, 0.16],
        [-0.3, 3.2, 1.31, 1.18, -0.14, 0.15],
        [1.4, -4.7, 1.75, 2.5, 0.56, -0.32],
        [2.7, -3.1, 1.3, 1.6, 0.23, -0.27],
        [-2.3, -8.1, 1.4, 1.85, 0.35, -0.43],
        [-1.9, -14.8, 1.4, 1.4, 0.52, -0.24],
        [1.7, -16.9, 1.55, 1.8, 0.14, 0.26],
    ] {
        let v = z - along;
        let u = (x - centre(along) - across - skew * v) / width;
        let v = v / length;
        // A broad worn shoulder, drawn out downstream. The shallow
        // crown lets gravel settle on top of the exposed rib.
        let r2 = u * u + v * v;
        let fall = r2 * (0.29 + 0.84 * r2 / (0.66 + r2));
        let crown = cap - fall * (1.0 - 0.43 * v / (1.0 + r2)) - 0.1 * v;
        top = top.max(datum(along) + crown);
    }
    top + 0.053 * (4.17 * x + 3.19 * z).sin() + 0.42 * rough(x, z)
}

pub(crate) fn terrain(site: Site) -> Result<Bed, WaterError> {
    let (origin, size, step) = match site {
        Site::Valley(_) => ([-65., -115.], [261, 461], 0.5),
        Site::River => ([-29.0, -49.0], [117, 165], 0.5),
        Site::Lake => ([-24.0, -66.0], [213, 249], 0.5),
        Site::Reef(_) | Site::Sea => {
            let half = if site.reef() { HALF_REEF } else { HALF_COAST };
            ([-32., -(half as f64)], [193, 2 * half + 1], 1.)
        }
    };
    let samples = (0..size[1])
        .flat_map(|z| {
            (0..size[0]).map(move |x| {
                height(
                    site,
                    origin[0] + x as f64 * step,
                    origin[1] + z as f64 * step,
                )
            })
        })
        .collect();
    Bed::new(origin, step, size, samples)
}

// The independent survey fixture integrates a fixed flow across each cross-section.
// A depth-weighted profile slows at the bed and at the wetted banks.
fn survey(bed: &Bed, gauge: f64, rate: f64) -> FlowSample {
    let (_, step, [width, _]) = bed.lattice();
    let mut sample = FlowSample {
        levels: Vec::new(),
        currents: Vec::new(),
        loss: Vec::new(),
        gains: Vec::new(),
    };
    for (j, heights) in bed.heights().chunks(width).enumerate() {
        let z = bed.point(j * width)[1];
        let level = datum(z) + gauge;
        let section = step
            * heights
                .iter()
                .map(|h| (level - h).max(0.0).powf(5.0 / 3.0))
                .sum::<f64>();
        let turn = (centre(z + step) - centre(z - step)) / (2.0 * step);
        for &ground in heights {
            let depth = (level - ground).max(0.0);
            let along = rate * depth.powf(2.0 / 3.0) / section.max(0.01);
            let roughness = (along * 0.57).min(1.0);
            let ledge = (-0.16 * (z - 1.8).powi(2)).exp();
            sample.levels.push(level);
            sample.currents.push([along * turn, along]);
            sample.gains.push([
                roughness * (0.57 + ledge * 0.27),
                roughness * (0.55 + ledge * 0.41),
            ]);
            sample.loss.push(ledge * roughness * 0.03);
        }
    }
    sample
}

fn channel(
    bed: Bed,
    mut body: Body,
    profile: Profile,
    fixed: Option<bool>,
    store: Option<&std::path::Path>,
) -> Result<(Map, Option<RiverRouting>), WaterError> {
    let Some(registered) = fixed else {
        return alder(bed, body, profile, store);
    };
    let samples = vec![survey(&bed, 0.0, RATES[1])];
    let footprint = (0..bed.heights().len())
        .map(|i| {
            let [x, z] = bed.point(i);
            (x - centre(z)).abs() < 12.0 && (z + 8.0).abs() < 40.0
        })
        .collect();
    body.kind = BodyKind::Chart(Chart {
        footprint,
        levels: samples[0].levels.clone(),
        currents: samples[0].currents.clone(),
        ends: vec![],
    });
    let mut map = Map::prepare(bed, vec![body], profile)?;
    map.set_flow_bands(Some(FlowBands::new(FlowBandsProfile::default())?));
    if !registered {
        return Ok((map, None));
    }
    map.add_river(River {
        name: "Alder".into(),
        gauges: vec![0.0],
        gauge: Gauge::Stage(Stage {
            min: 0.0,
            max: 0.0,
            value: 0.0,
        }),
        charts: vec![ChartSamples {
            body: 0,
            samples,
            wetting: vec![],
        }],
    })?;
    Ok((map, None))
}

fn alder(
    bed: Bed,
    mut body: Body,
    profile: Profile,
    store: Option<&std::path::Path>,
) -> Result<(Map, Option<RiverRouting>), WaterError> {
    let file = crate::river::alder(&bed, store).map_err(|error| WaterError {
        name: format!("Alder ({error})"),
        reason: "could not prepare river file",
    })?;
    if file.gauges().len() != RATES.len()
        || file.reaches.len() != 1
        || !file.falls.is_empty()
        || file.upper.iter().any(|sample| !sample.falls.is_empty())
    {
        return Err(WaterError {
            name: "Alder".into(),
            reason: "expected one continuous rated channel",
        });
    }
    // The receiver is held at one still level for every solve. Continue
    // that same boundary to the far bank on the same lattice. Its constant
    // volume cancels in the storage differences used by the rating.
    let mut chart = file.reaches[0].chart(&bed, |_| Some(0))?;
    chart.ends.clear();
    let [min, max] = file.gauge_range();
    let gauge = Gauge::Stage(Stage {
        min,
        max,
        value: file.gauges()[1],
    });
    let mut river = file.river(&bed, "Alder", &[0], gauge)?;
    let flows = &mut river.charts[0];
    for (i, inside) in chart.footprint.iter_mut().enumerate() {
        let [x, z] = bed.point(i);
        if (POOL_START..=32.0).contains(&z) && x.abs() <= 12.0 {
            *inside = true;
            chart.levels[i] = POOL;
            chart.currents[i] = [0.0; 2];
            for sample in &mut flows.samples {
                sample.levels[i] = POOL;
                sample.currents[i] = [0.0; 2];
                sample.loss[i] = 0.0;
                sample.gains[i] = [0.0; 2];
            }
            for gauges in &mut flows.wetting {
                gauges[i] = None;
            }
        }
    }
    body.kind = BodyKind::Chart(chart);
    let mut map = Map::prepare(bed, vec![body], profile)?;
    map.set_flow_bands(Some(FlowBands::new(FlowBandsProfile::default())?));
    map.add_river(river)?;
    let rating = RiverRouting::prepare(&map, 0, &RATES)?;
    Ok((map, Some(rating)))
}

pub(crate) fn prepare(
    site: Site,
    store: Option<&std::path::Path>,
) -> Result<(Map, Option<RiverRouting>), WaterError> {
    prepare_reach(site, None, store)
}

pub(super) fn prepare_reach(
    site: Site,
    fixed: Option<bool>,
    store: Option<&std::path::Path>,
) -> Result<(Map, Option<RiverRouting>), WaterError> {
    prepare_chart(site, fixed, store, super::valley::Bands::Live, false)
}

pub(super) fn prepare_chart(
    site: Site,
    fixed: Option<bool>,
    store: Option<&std::path::Path>,
    bands: super::valley::Bands,
    wide: bool,
) -> Result<(Map, Option<RiverRouting>), WaterError> {
    let bed = terrain(site)?;
    let (kind, stage) = match site {
        Site::River | Site::Valley(_) => (BodyKind::Sea, 0.0),
        Site::Lake => (BodyKind::Basin { seed: [12.0, 1.0] }, 0.28),
        Site::Reef(_) | Site::Sea => (BodyKind::Sea, 0.5),
    };
    // These are single-body walks. Generate the spectrum at the
    // declared fetch once, including the unresolved slope tail.
    let wind = forcing(site);
    let body = Body {
        name: site.name().into(),
        kind,
        level: 0.0,
        stage: Stage {
            min: -stage,
            max: stage,
            value: 0.0,
        },
        fetch: wind.fetch,
        gains: [1.0; 4],
    };
    let profile = Profile {
        margin_height: if site.ocean() { 3.5 } else { 0.52 },
        swash_ratio: if site.ocean() { 0.45 } else { 0.62 },
    };
    let (mut map, rating) = if site == Site::River {
        channel(bed, body, profile, fixed, store)?
    } else if let Site::Valley(reach) = site {
        (
            super::valley::channel(reach, bed, body, profile, bands, wide)?,
            None,
        )
    } else {
        (Map::prepare(bed, vec![body], profile)?, None)
    };
    map.set_forcing(&wind)?;
    Ok((map, rating))
}

pub(crate) const LAKE_FETCH: f64 = 71.;

pub(super) fn forcing(site: Site) -> thrum_sea_model::Forcing {
    use thrum_sea_model::{Forcing, Swell};
    let (speed, fetch, swells) = match site {
        Site::River | Site::Valley(_) => (3.0, 24.0, vec![]),
        Site::Lake => (1.92, LAKE_FETCH, vec![]),
        Site::Reef(input) => (
            input.wind,
            25_000.0,
            vec![Swell {
                significant_height: input.height,
                wavelength: 9.81 * input.period * input.period / TAU,
                direction: input.direction,
            }],
        ),
        Site::Sea => (
            7.1,
            28_000.0,
            vec![Swell {
                significant_height: 2.10,
                wavelength: 9.81 * 6.4 * 6.4 / TAU,
                direction: 3.34,
            }],
        ),
    };
    Forcing {
        wind_speed: speed,
        wind_direction: if site.reef() { 0.13 } else { 3.34 },
        fetch,
        swells,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn compare_wet_columns(map: &Map) {
        for j in -99..=72 {
            for i in -67..=67 {
                let p = [
                    f64::from(i) * 0.25,
                    f64::from(j) * 0.5 + f64::from(i % 3) * 0.125,
                ];
                let full = map.sample(p).filter(|q| q.depth > 0.);
                assert_eq!(map.wet_sample(p), full, "{p:?}");
            }
        }
        assert!(map.wet_sample([f64::NAN, 0.]).is_none());
    }

    #[test]
    fn walk_has_connected_shores_and_conserves_each_surveyed_discharge() {
        for site in [Site::Lake, Site::Sea, Site::River] {
            let (mut map, rating) = prepare(site, None).expect("water walk");
            compare_wet_columns(&map);
            let body = map.body(0).unwrap();
            if site.ocean() {
                assert!(body.fetch >= forcing(site).fetch);
                assert_eq!(
                    body.gains, [1.0; 4],
                    "an exposed sea must admit the travelling swell"
                );
            } else {
                assert_eq!(body.fetch.to_bits(), forcing(site).fetch.to_bits());
                let spectrum = thrum_water_model::wind_chop(&forcing(site)).unwrap();
                for (gain, energy) in body.gains.into_iter().zip(spectrum.band_variances()) {
                    assert!(
                        energy < 1e-14 || gain.to_bits() == 1.0_f64.to_bits(),
                        "double shelter at {site:?}"
                    );
                }
            }
            assert!(
                map.sample([if site == Site::River { 0.0 } else { 10.0 }, 0.0])
                    .is_some()
            );
            if let Some(river) = map.river(0) {
                let bed = map.bed();
                let (_, step, [width, height]) = bed.lattice();
                // Keep the independent survey oracle and check every
                // section where it is fed. Open water at both ends stops
                // before the dry margin and the held receiver.
                for (gauge, q) in [-0.22, 0.0, 0.31, 0.62, 0.95].into_iter().zip(RATES) {
                    let survey = survey(bed, gauge, q);
                    for z in 3..height - 3 {
                        if !(-38.0..=21.0).contains(&bed.point(z * width)[1]) {
                            continue;
                        }
                        let flux = (z * width..(z + 1) * width)
                            .map(|i| {
                                step * (survey.levels[i] - bed.heights()[i]).max(0.0)
                                    * survey.currents[i][1]
                            })
                            .sum::<f64>();
                        assert!((flux - q).abs() < 1e-8);
                    }
                }
                let samples = &river.charts[0].samples;
                assert_eq!(samples.len(), RATES.len());
                assert!(
                    samples[0]
                        .currents
                        .iter()
                        .all(|q| q[0] == 0.0 && q[1] == 0.0)
                );
                assert!(samples[0].loss.iter().all(|&q| q == 0.0));
                let base = &samples[1];
                let speed = |v: [f64; 2]| v[0].hypot(v[1]);
                let section = |z: f64| {
                    let i = bed
                        .heights()
                        .chunks(width)
                        .enumerate()
                        .find(|(j, _)| (bed.point(j * width)[1] - z).abs() < 0.5 * step)
                        .unwrap()
                        .0
                        * width;
                    let cells = i..i + width;
                    let peak = cells
                        .clone()
                        .map(|k| speed(base.currents[k]))
                        .fold(0.0, f64::max);
                    let lost = cells.map(|k| base.loss[k]).sum::<f64>();
                    (peak, lost)
                };
                let (pool, calm) = section(-10.0);
                let (chute, breaking) = section(8.0);
                assert!(
                    chute > 2.0 * pool && breaking > 5.0 * calm,
                    "chute {chute}, pool {pool}"
                );
                let min = base.currents.iter().map(|q| q[0]).fold(0.0, f64::min);
                let max = base.currents.iter().map(|q| q[0]).fold(0.0, f64::max);
                assert!(
                    min < 0.0 && max > 0.0 && max - min > 1.0,
                    "lateral speed range {min} .. {max}"
                );
                let rating = rating.unwrap();
                let storage = |map: &Map| {
                    let BodyKind::Chart(chart) = &map.body(0).unwrap().kind else {
                        unreachable!()
                    };
                    let bed = map.bed();
                    let columns = chart
                        .footprint
                        .iter()
                        .enumerate()
                        .filter(|&(_, inside)| *inside)
                        .map(|(i, _)| (map.row(0, bed.point(i)).level - bed.heights()[i]).max(0.0))
                        .sum::<f64>();
                    columns * step * step
                };
                super::super::from_map(
                    site,
                    true,
                    map.clone(),
                    Some(rating.clone()),
                    super::super::valley::Surface::Live,
                    false,
                    None,
                )
                .expect("playable reach");
                let initial = map.gauge(0);
                let point = [0.0, 0.0];
                let start = map.row(0, point).level;
                let rise = rating.route(initial, 4.0, 4.0 * 116.0).unwrap();
                map.set_gauge(0, rise.gauge_m).unwrap();
                compare_wet_columns(&map);
                let high = map.row(0, point).level;
                let wet = storage(&map);
                assert!(
                    (rise.volume_m3 - wet).abs() < 1e-8,
                    "filling {} vs {wet}",
                    rise.volume_m3
                );
                let drained = rating.route(rise.gauge_m, 60.0, 0.0).unwrap();
                map.set_gauge(0, drained.gauge_m).unwrap();
                compare_wet_columns(&map);
                let low = map.row(0, point).level;
                let wet = storage(&map);
                assert!(
                    (drained.volume_m3 - wet).abs() < 1e-8,
                    "receding {} vs {wet}",
                    drained.volume_m3
                );
                assert!(
                    high > start + 0.25 && low < high - 0.1,
                    "at the bend {start} -> {high} -> {low}"
                );
                assert!((rise.volume_m3 - drained.delivered_m3 - drained.volume_m3).abs() < 1e-8);
            }
        }
    }
}
