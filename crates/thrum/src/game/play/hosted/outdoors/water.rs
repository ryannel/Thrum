//! The lakes and rivers that a 3D level holds.
//!
//! The level's survey says where water stands and how it moves; this only shows it. All of a level's
//! water is one chart over the terrain's own heights, whatever its lakes and rivers are, so one short
//! path of the surface shader draws it and a new level changes textures alone.

use std::sync::{Arc, Mutex, PoisonError};

use thrum_app::GameError;
use thrum_render::{
    contribution::{SceneContribution, ScenePlace},
    runtime::FrameError,
    synthetic::SyntheticScene,
};
use thrum_sea_model::{Forcing, Spectrum};
use thrum_water::{Optics, quality::Preset};
use thrum_water_model::{
    Bed, Body, BodyKind, Chart, ChartSamples, Chop, FlowBands, FlowBandsProfile, FlowSample, Gauge,
    Map, River, Stage,
};

use crate::{TestGame, WaterDetail, Weather, level3d::Flooded};

/// The wind that the waves are made for. A calmer one is a share of them, so that a turn of the
/// weather makes no new waves.
const STORM: f64 = 16.0;
/// The wind over water in a scene without weather, in metres a second.
const BREEZE: f64 = 2.5;
/// How rough a bed is, for the ripples its current raises.
const MANNING: f64 = 0.04;
/// What a river's fall must pass before its water turns white, over the distance.
const WHITE: f64 = 1.0 / 25.0;

/// The renderer's settings for the detail a game asks for. They are the same on every device, and a
/// device that is late with its pictures gives way from there.
const fn quality(detail: WaterDetail) -> Preset {
    match detail {
        WaterDetail::Simple => Preset::Low,
        WaterDetail::Standard => Preset::Medium,
        WaterDetail::Fine => Preset::High,
    }
}

/// The water that a picture shows, and where the next is put.
pub(in super::super) struct Lakes {
    place: ScenePlace,
    shown: Mutex<Shown>,
}

#[derive(Default)]
struct Shown {
    land: Option<Arc<Flooded>>,
    map: Option<Arc<Mutex<Map>>>,
    waves: Option<Waves>,
    notice: Option<String>,
}

/// How high each layer of the prepared waves stands in winds up to a storm.
struct Waves {
    /// The metres a second between the entries.
    step: f64,
    shares: Vec<[f64; 4]>,
}

/// Make the water that stands in the level already, and a place for what is poured later.
pub(super) fn prepare(
    game: &TestGame,
    scene: &mut SyntheticScene,
) -> Result<(Lakes, ScenePlace), GameError> {
    scene.sun_path = Some(thrum_water::dormant_sun_path());
    let lakes = Lakes {
        place: ScenePlace::default(),
        shown: Mutex::default(),
    };
    if let Some(land) = game.authority.state.level3d.flooded() {
        let mut shown = lakes.shown.lock().unwrap_or_else(PoisonError::into_inner);
        let water = shown
            .pour(land, wind(game), game.look.water)
            .map_err(FrameError::Scene)?;
        scene.sun_path = water.sun_path_provider().or(scene.sun_path);
        drop(shown);
        lakes.place.put(Some(Box::new(water)));
    }
    let place = lakes.place.clone();
    Ok((lakes, place))
}

/// The wind over the water in x and z, in metres a second.
fn wind(game: &TestGame) -> [f64; 2] {
    let weather = game.authority.state.resources.get::<Weather>();
    weather.map_or([BREEZE, 0.0], |weather| {
        let wind = weather.wind_now();
        [wind.x, wind.z].map(|axis| f64::from(axis.float()))
    })
}

impl Lakes {
    /// Bring the water to the level and the weather of the picture.
    pub(in super::super) fn show(&self, game: &TestGame) {
        let shown = &mut *self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        let land = game.authority.state.level3d.flooded();
        let same = match (&shown.land, land) {
            (Some(shown), Some(land)) => Arc::ptr_eq(shown, land) || shown.id() == land.id(),
            (None, None) => true,
            _ => false,
        };
        if same {
            shown.blow(wind(game));
            return;
        }
        let Some(land) = land else {
            *shown = Shown::default();
            self.place.put(None);
            return;
        };
        let water: Option<Box<dyn SceneContribution>> =
            match shown.pour(land, wind(game), game.look.water) {
                Ok(water) => Some(Box::new(water)),
                Err(why) => {
                    shown.notice = Some(format!("the level's water cannot be drawn: {why}"));
                    None
                }
            };
        self.place.put(water);
    }

    pub(in super::super) fn take_notice(&self) -> Option<String> {
        self.shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .notice
            .take()
    }
}

impl Shown {
    fn pour(
        &mut self,
        land: &Arc<Flooded>,
        wind: [f64; 2],
        detail: WaterDetail,
    ) -> Result<thrum_water::Water, String> {
        // Whatever comes of it, this land is not tried again.
        *self = Self {
            land: Some(Arc::clone(land)),
            ..Self::default()
        };
        let [x, z] = wind;
        let forcing = Forcing {
            wind_speed: STORM,
            wind_direction: z.atan2(x),
            fetch: f64::from(land.lattice().breadth).max(4.0),
            swells: Vec::new(),
        };
        let spectrum = chop(&forcing, STORM)?;
        let waves = Waves::of(&forcing, &spectrum)?;
        let mut map = chart(land)?;
        map.set_wave_gains(0, waves.in_wind(x.hypot(z)))
            .map_err(|error| said(&error))?;
        let map = Arc::new(Mutex::new(map));
        let steepness =
            thrum_sea_model::contraction_bound(&spectrum.long, 1.0).unwrap_or(f64::INFINITY);
        let mut profile = thrum_water::Profile {
            deep_scatter: [0.010, 0.038, 0.030],
            optics: Some(Optics {
                extinction: [0.52, 0.24, 0.32],
                reflection_reach: 145.0,
                ..Optics::default()
            }),
            scene_mirror: true,
            caustics: true,
            underwater: true,
            ..thrum_water::Profile::default()
        };
        profile.waves.choppiness = (0.85 / steepness).min(4.0);
        let mut water = thrum_water::Water::mapped(Arc::clone(&map), spectrum, profile)
            .map_err(|error| error.to_string())?
            .with_quality(quality(detail));
        #[expect(clippy::cast_possible_truncation, reason = "a wind is a few metres")]
        let drift = wind.map(|axis| axis as f32);
        water.enable_foam(drift)?;
        self.map = Some(map);
        self.waves = Some(waves);
        Ok(water)
    }

    /// Raise or lower the waves with the wind. They keep the bearing they were made with.
    fn blow(&self, [x, z]: [f64; 2]) {
        if let (Some(map), Some(waves)) = (&self.map, &self.waves) {
            let mut map = map.lock().unwrap_or_else(PoisonError::into_inner);
            // Gains between none and all are always taken, and the same ones write nothing.
            drop(map.set_wave_gains(0, waves.in_wind(x.hypot(z))));
        }
    }
}

fn said(error: &thrum_water_model::WaterError) -> String {
    format!("{}: {}", error.name, error.reason)
}

fn chop(forcing: &Forcing, speed: f64) -> Result<Spectrum, String> {
    thrum_water_model::wind_chop(&Forcing {
        wind_speed: speed,
        ..forcing.clone()
    })
    .map_err(|error| format!("waves: {error:?}"))
}

impl Waves {
    fn of(forcing: &Forcing, storm: &Spectrum) -> Result<Self, String> {
        const STEPS: u32 = 8;
        let energy = |spectrum: &Spectrum| {
            let of = |waves: &[thrum_sea_model::Component]| -> f64 {
                waves
                    .iter()
                    .map(|wave| wave.amplitude * wave.amplitude)
                    .sum()
            };
            let [a, b, c] = spectrum
                .cascades
                .each_ref()
                .map(|band| of(band.components()));
            [of(&spectrum.long), a, b, c]
        };
        let full = energy(storm);
        let step = STORM / f64::from(STEPS);
        let mut shares = vec![[0.0; 4]];
        for index in 1..=STEPS {
            let here = energy(&chop(forcing, step * f64::from(index))?);
            shares.push(std::array::from_fn(|layer| {
                if full[layer] > 0.0 {
                    (here[layer] / full[layer]).sqrt().min(1.0)
                } else {
                    0.0
                }
            }));
        }
        Ok(Self { step, shares })
    }

    /// The gains in a wind, in steps that nobody sees and that write the map a few times in a turn
    /// of the weather.
    fn in_wind(&self, speed: f64) -> [f64; 4] {
        let at = (speed / self.step).min((self.shares.len() - 1) as f64);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a wind is not negative"
        )]
        let first = (at as usize).min(self.shares.len() - 2);
        let part = at - first as f64;
        std::array::from_fn(|layer| {
            let [low, high] = [first, first + 1].map(|index| self.shares[index][layer]);
            ((low + (high - low) * part) * 64.0).round() / 64.0
        })
    }
}

/// The level's water as one chart on the lattice of its terrain.
fn chart(land: &Flooded) -> Result<Map, String> {
    /// Cells of bank round the lattice: a chart may not lie on its bed's edge, and water that runs
    /// off the terrain has to end there. It stands a little above what is beside it.
    const WALL: usize = 2;
    let lattice = land.lattice();
    let ground = land.ground();
    let cell = f64::from(ground.cell().float());
    let origin = ground.origin();
    let (across, _) = ground.size();
    let [width, depth] = [lattice.width, lattice.depth].map(|count| count + 2 * WALL);
    let count = width * depth;
    let heights = ground.heights();
    let nearest = |at: usize, last: usize| at.saturating_sub(WALL).min(last);
    let mut bed = vec![0.0; count];
    let mut levels = vec![0.0; count];
    let mut currents = vec![[0.0; 2]; count];
    let mut footprint = vec![false; count];
    let mut gains = vec![[0.0; 2]; count];
    let mut loss = vec![0.0; count];
    let bands = FlowBands::new(FlowBandsProfile::default()).map_err(|error| said(&error))?;
    let ripples = Chop {
        band_rms: bands.variances().map(f64::sqrt),
        ..Chop::default()
    };
    let mut runs = false;
    for index in 0..count {
        let column = nearest(index % width, lattice.width - 1);
        let row = nearest(index / width, lattice.depth - 1);
        let here = row * lattice.width + column;
        let height = heights[(row + lattice.first[1]) * across + column + lattice.first[0]];
        bed[index] = f64::from(crate::Num(height).float());
        let level = f64::from(lattice.level[here]);
        if (row + WALL) * width + column + WALL != index {
            bed[index] = bed[index].max(level) + 1.0;
            levels[index] = if level.is_nan() {
                bed[index] - 1.0
            } else {
                level
            };
            continue;
        }
        footprint[index] = !level.is_nan();
        levels[index] = if level.is_nan() {
            bed[index] - 1.0
        } else {
            level
        };
        if !lattice.wet[here] {
            continue;
        }
        let flow = lattice.flow[here].map(f64::from);
        let speed = flow[0].hypot(flow[1]);
        if speed == 0.0 {
            continue;
        }
        runs = true;
        currents[index] = flow;
        let deep = level - bed[index];
        gains[index] = ripples.gains(deep, speed, MANNING);
        let slope = f64::from(lattice.slope[here]);
        if slope > WHITE {
            loss[index] = 0.4 * 9_810.0 * deep * speed * slope;
        }
    }
    // Ground just past the shore may fall away again, as behind a narrow bank. The map asks that
    // whatever stands beside the chart holds its water, and nothing there is drawn from this bed.
    for index in 0..count {
        if footprint[index] {
            for beside in [index - 1, index + 1, index - width, index + width]
                .into_iter()
                .flat_map(|at| [at - 1, at, at + 1])
            {
                if !footprint[beside] {
                    bed[beside] = bed[beside].max(levels[index] + 0.01);
                }
            }
        }
    }
    let first = |axis: usize, from: crate::Num| {
        f64::from(from.float()) + (lattice.first[axis] as f64 - WALL as f64) * cell
    };
    let bed = Bed::new(
        [first(0, origin.x), first(1, origin.z)],
        cell,
        [width, depth],
        bed,
    )
    .map_err(|error| said(&error))?;
    let still = Stage {
        min: 0.0,
        max: 0.0,
        value: 0.0,
    };
    let name = "the level's water";
    let body = Body {
        name: name.into(),
        kind: BodyKind::Chart(Chart {
            levels: levels.clone(),
            currents: currents.clone(),
            footprint,
            ends: Vec::new(),
        }),
        level: 0.0,
        stage: still,
        fetch: f64::from(lattice.breadth),
        gains: [1.0; 4],
    };
    let limits = thrum_water_model::Profile {
        margin_height: 0.5,
        swash_ratio: 0.6,
    };
    let mut map = Map::prepare(bed, vec![body], limits).map_err(|error| said(&error))?;
    // Still water is a river too, whose current is none, so that a lake that gains one draws with
    // the shaders there are.
    map.set_flow_bands(Some(bands));
    map.add_river(River {
        name: name.into(),
        gauge: Gauge::Stage(still),
        gauges: vec![0.0],
        charts: vec![ChartSamples {
            body: 0,
            samples: vec![FlowSample {
                levels,
                currents,
                loss,
                gains,
            }],
            wetting: Vec::new(),
        }],
    })
    .map_err(|error| said(&error))?;
    map.set_flow_bands_enabled(runs);
    Ok(map)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::{Game, Layer, Level3d, LevelMut3d, Num, Result, Scene, Terrain, Water, WaterAt};

    type Height = fn(Num, Num) -> Num;

    /// A pond in level ground, a stream that ends in a tarn, and a steep one that leaves the terrain.
    fn poured(level: &mut LevelMut3d<'_>, which: usize) {
        let ground = Layer::new("ground");
        if which == 0 {
            level.load(&Terrain::flat(96), ground);
            level.pour(Water::lake((4, -6)).dug(20, 3));
            return;
        }
        let shapes: [(i32, Height); 2] = [
            (192, |x, z| x * x / 200 + (Num::from(96) - z) / 100),
            (128, |x, z| x * x / 80 + (Num::from(64) - z) / 14),
        ];
        let (size, shape) = shapes[which - 1];
        level.load(&Terrain::shaped(size, 1, shape), ground);
        let end = if which == 1 {
            level.pour(Water::lake((0, 48)).dug(18, 4));
            48
        } else {
            size / 2
        };
        level.pour(Water::river([
            (5, -size / 2 + 6),
            (-7, -size / 4),
            (0, end),
        ]));
    }

    #[test]
    fn the_water_that_is_drawn_is_the_water_that_rules_read() -> Result {
        for which in 0..3 {
            let mut game = Game::new("Water")
                .scene(move |scene: &mut Scene| {
                    scene.on_enter(move |mut level: LevelMut3d<'_>| poured(&mut level, which));
                })
                .test()?;
            let land = game.authority.state.level3d.flooded().expect("water");
            let land = Arc::clone(land);
            let map = super::chart(&land).expect("a map");
            let lattice = land.lattice();
            let (origin, cell) = (land.ground().origin(), land.ground().cell());
            let mut places = Vec::new();
            for row in 0..(lattice.depth - 1) * 3 {
                for column in 0..(lattice.width - 1) * 3 {
                    let at =
                        |first: usize, step: usize| (first as f32) + (step as f32 + 0.37) / 3.0;
                    places.push([
                        origin.x + cell * Num::from(at(lattice.first[0], column)),
                        origin.z + cell * Num::from(at(lattice.first[1], row)),
                    ]);
                }
            }
            let asked = places.clone();
            let read: Vec<Option<WaterAt>> = game.run(move |level: Level3d<'_>| {
                asked.iter().map(|&[x, z]| level.water((x, z))).collect()
            })?;
            let mut wet = 0;
            for (at, read) in places.iter().zip(read) {
                let at = at.map(|axis| f64::from(axis.float()));
                let drawn = map.wet_sample(at);
                wet += usize::from(read.is_some());
                let (height, depth) =
                    drawn.map_or((f64::NAN, 0.0), |water| (water.row.level, water.depth));
                match read {
                    // The map's ground is curved within a cell, where the level's is two triangles.
                    None => assert!(depth < 0.1, "{which}: only drawn at {at:?}, {depth} deep"),
                    Some(read) if drawn.is_none() => {
                        assert!(read.depth < 0.1, "{which}: not drawn at {at:?}, {read:?}");
                    }
                    Some(read) => {
                        let off = (height - f64::from(read.height.float())).abs();
                        assert!(off < 0.05, "{which}: {off} m apart at {at:?}");
                    }
                }
            }
            assert!(wet > 1000, "{which}: {wet}");
        }
        Ok(())
    }
}
