//! Two synthetic surveys. The land, mist support, renderer, walking path
//! and numerical probes all use the same half-metre bed. This is a fixed
//! survey fixture. Flood tests continue to use the routed Alder reach.
use thrum_water_model::{
    Bed, Body, BodyKind, Chart, ChartSamples, FlowBands, FlowBandsProfile, FlowSample, Gauge, Map,
    Profile, River, Stage, WaterError,
};

mod channel;
mod replay;
use channel::Station;
pub use replay::{Arm, Replay, Surface, Weather};

/// Original reaches in the water example.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// A meander with two gravel riffles and a pool.
    Bend,
    /// A shaded channel incised into steep volcanic rock.
    Gorge,
}

impl Reach {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Bend => "River Bend",
            Self::Gorge => "Cinder Reach",
        }
    }

    pub(crate) fn bank(self, z: f64) -> f64 {
        let s = Station::at(self, z);
        s.x - s.width
    }
    pub(crate) fn radius(self, z: f64) -> f64 {
        Station::at(self, z).width
    }
    pub(crate) fn level(self, z: f64) -> f64 {
        Station::at(self, z).level
    }
    pub(super) fn height(self, x: f64, z: f64) -> f64 {
        Station::at(self, z).bed(x)
    }
    fn discharge(self) -> f64 {
        match self {
            Self::Bend => 10.5,
            Self::Gorge => 14.5,
        }
    }
}

/// A section integrates to the declared rate. Compare identical heights,
/// currents and geometry while changing only registration or flow gains.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bands {
    /// An ordinary chart with currents and no registration.
    Current,
    /// The same flow registered with both gains set to zero.
    Zero,
    /// Register both the current and two local chop gains.
    #[default]
    Live,
}

const RISE: f64 = 0.16;

// Rate the second survey at the central transect with the same
// roughness and gradient. Supply one discharge for the whole reach.
fn discharge(bed: &Bed, reach: Reach, stage: f64) -> f64 {
    let (_, _, [width, height]) = bed.lattice();
    let a = (height / 2) * width;
    let datum = reach.level(bed.point(a)[1]);
    let conveyance = |h: f64| {
        bed.heights()[a..a + width]
            .iter()
            .map(|&ground| (datum + h - ground).max(0.).powf(5. / 3.))
            .sum::<f64>()
    };
    reach.discharge() * (conveyance(stage) / conveyance(0.))
}

fn profile(bed: &Bed, reach: Reach, live: bool, stage: f64) -> FlowSample {
    let count = bed.heights().len();
    let (_, step, [width, height]) = bed.lattice();
    let mut sample = FlowSample {
        levels: Vec::with_capacity(count),
        currents: Vec::with_capacity(count),
        gains: Vec::with_capacity(count),
        loss: Vec::with_capacity(count),
    };
    let mut fraction = vec![0.; count];
    let rate = discharge(bed, reach, stage);
    // Manning conveyance gives the relative flux per strip. The
    // cumulative fraction labels streamlines at cell centres.
    for (j, row) in bed.heights().chunks_exact(width).enumerate() {
        let start = j * width;
        let level = reach.level(bed.point(start)[1]) + stage;
        let mut flux = 0.;
        for (i, &ground) in row.iter().enumerate() {
            let d = (level - ground).max(0.);
            let weight = d.powf(5. / 3.);
            fraction[start + i] = flux + 0.5 * weight;
            flux += weight;
            sample.levels.push(level);
            sample.currents.push([0., d.powf(2. / 3.)]);
        }
        let norm = flux.max(1.0e-8);
        let z = bed.point(start)[1];
        let spring = ((104.0 - z.abs()) / 5.0).clamp(0., 1.);
        let scale = spring * rate / (step * norm);
        for (f, v) in fraction[start..start + width]
            .iter_mut()
            .zip(&mut sample.currents[start..])
        {
            *f /= norm;
            v[1] *= scale;
        }
    }

    for j in 0..height {
        let lower = j.saturating_sub(1);
        let upper = (j + 1).min(height - 1);
        let dz = bed.point(upper * width)[1] - bed.point(lower * width)[1];
        let grade = (sample.levels[lower * width] - sample.levels[upper * width]) / dz;
        let follow = |row: usize, f: f64| {
            let start = row * width;
            let cuts = &fraction[start..start + width];
            let right = cuts.partition_point(|&v| v < f).clamp(1, width - 1);
            let left = right - 1;
            let t = ((f - cuts[left]) / (cuts[right] - cuts[left]).max(1.0e-12)).clamp(0., 1.);
            bed.point(start + left)[0] + step * t
        };
        for (column, &f) in fraction[j * width..(j + 1) * width].iter().enumerate() {
            let i = j * width + column;
            let d = (sample.levels[i] - bed.heights()[i]).max(0.);
            let v = sample.currents[i][1];
            if v > 0. {
                sample.currents[i][0] = v * (follow(upper, f) - follow(lower, f)) / dz;
            }
            let speed = v.hypot(sample.currents[i][0]);
            let froude = speed / (9.81 * d.max(0.01)).sqrt();
            // The survey supplies a bounded two-band response to local
            // Froude number. The water owner applies its depth limiter.
            sample.gains.push(if live {
                [(1.26 * froude).min(1.), (1.70 * froude).min(1.)]
            } else {
                [0.; 2]
            });
            sample.loss.push(grade.max(0.) * v * d);
        }
    }
    sample
}

pub(super) fn channel(
    reach: Reach,
    bed: Bed,
    mut body: Body,
    limits: Profile,
    bands: Bands,
    wide: bool,
) -> Result<Map, WaterError> {
    let s = profile(&bed, reach, bands == Bands::Live, 0.);
    let footprint = (0..bed.heights().len())
        .map(|i| {
            let [x, z] = bed.point(i);
            let row = Station::at(reach, z);
            z.abs() <= 109. && x.abs() <= 62. && (wide || (x - row.x).abs() <= row.width + 3.0)
        })
        .collect();
    body.kind = BodyKind::Chart(Chart {
        levels: s.levels.clone(),
        currents: s.currents.clone(),
        footprint,
        ends: Vec::new(),
    });
    let mut map = Map::prepare(bed, vec![body], limits)?;
    map.set_flow_bands(Some(FlowBands::new(FlowBandsProfile::default())?));
    if bands != Bands::Current {
        let raised = profile(map.bed(), reach, bands == Bands::Live, RISE);
        let wetting = map
            .bed()
            .heights()
            .iter()
            .enumerate()
            .map(|(i, &ground)| {
                (s.levels[i] <= ground && ground < raised.levels[i])
                    .then(|| (ground - s.levels[i]).clamp(0., RISE))
            })
            .collect();
        map.add_river(River {
            name: reach.name().into(),
            gauges: vec![0., RISE],
            gauge: Gauge::Stage(Stage {
                min: 0.,
                max: RISE,
                value: 0.,
            }),
            charts: vec![ChartSamples {
                body: 0,
                samples: vec![s, raised],
                wetting: vec![wetting],
            }],
        })?;
    }
    Ok(map)
}

#[cfg(test)]
mod tests;
