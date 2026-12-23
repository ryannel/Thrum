//! The island's terrain, water declarations and inspection cameras.
use std::{
    error::Error,
    sync::{Arc, Mutex},
    time::Duration,
};
use thrum_app::sky::{Camera, ContentStatus, Controls, Look, MeshPlacement, SkyGame};
use thrum_sea_model::{Component, Forcing, SeaError, Spectrum};
use thrum_water::Water;
use thrum_water_model::{
    Bed, Body, BodyKind, BreakerSection, Map, Profile, SectionPoint, Stage, SurfProfile,
};

use crate::{SharedMap, SharedReport};

mod dive;
mod rain_yard;
mod storm;
#[doc(hidden)]
pub use crate::live_wind::{ForcingCapture, ForcingRecording};
pub use dive::{
    DiveSite, build_dive, build_dive_controls, build_dive_cost, build_dive_light_cost,
    build_dive_shade, record_dive_controls, record_dive_preparation, replay_dive_controls,
};
pub use storm::{Storm, build_slanted_shelter};

pub(crate) fn island_material(vertical_offset: f32) -> String {
    format!(
        "const ISLAND_DATUM = {vertical_offset:?};\n{}",
        include_str!("../island.wgsl")
    )
}

/// Weather selected when the island is loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wind {
    /// Motionless water for shoreline inspection.
    Calm,
    /// A light local wind without the open-sea swell.
    Breeze,
    /// Wind and swell approaching the beach.
    Trade,
    /// Strong breeze with the trade swell.
    Strong,
    /// High wind waves and the prevailing swell.
    Gale,
}

impl Wind {
    /// Interpret the scene's startup option.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "calm" => Some(Self::Calm),
            "breeze" => Some(Self::Breeze),
            "trade" => Some(Self::Trade),
            "strong" => Some(Self::Strong),
            "gale" => Some(Self::Gale),
            _ => None,
        }
    }

    /// Forcing shared by the island's map and wave field.
    pub fn forcing(self) -> Forcing {
        let mut forcing = crate::forcing();
        match self {
            Self::Calm => {
                forcing.wind_speed = 0.0;
                forcing.swells.clear();
            }
            Self::Breeze => {
                forcing.wind_speed = 5.0;
                forcing.swells.clear();
            }
            Self::Trade | Self::Strong => {
                if matches!(self, Self::Strong) {
                    forcing.wind_speed = 13.0;
                }
                forcing.swells[0].significant_height = 1.1;
                forcing.swells[0].wavelength = 84.0;
            }
            Self::Gale => {
                forcing.wind_speed = 19.0;
                forcing.swells[0].significant_height = 2.6;
                forcing.swells[0].wavelength = 108.0;
            }
        }
        forcing
    }

    fn surf_forcing(self) -> Forcing {
        let mut forcing = self.forcing();
        if let Some(swell) = forcing.swells.first_mut() {
            let period: f64 = if self == Self::Trade { 6.5 } else { 10.0 };
            swell.wavelength = 9.81 * period.powi(2) / std::f64::consts::TAU;
            swell.direction = std::f64::consts::FRAC_PI_4;
            if matches!(self, Self::Trade) {
                swell.significant_height = 2.0;
                // A local trade wind over a limited fetch leaves room for the
                // incoming swell to organize the exposed beach.
                forcing.fetch = 18_000.0;
            }
        }
        forcing
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "authored wind uses bounded metres per second"
    )]
    pub(crate) fn velocity(self) -> [f32; 2] {
        let forcing = self.forcing();
        let (z, x) = forcing.wind_direction.sin_cos();
        [x, z].map(|axis| (axis * forcing.wind_speed) as f32)
    }
}

const SIZE: [usize; 2] = [289, 181];
// The first two glTF buffer views emitted by make_island.py.
const COARSE_MESH: [usize; 2] = [330, 252];
const POND_CELLS: [usize; 2] = [40, 32];
const POND_SUBDIVISIONS: usize = 4;
const POSITIONS_BYTES: usize = (COARSE_MESH[0] * COARSE_MESH[1]
    + (POND_CELLS[0] * POND_SUBDIVISIONS + 1) * (POND_CELLS[1] * POND_SUBDIVISIONS + 1))
    * 12;
const INDEX_BYTES: usize = ((COARSE_MESH[0] - 1) * (COARSE_MESH[1] - 1)
    + POND_CELLS[0] * POND_CELLS[1] * (POND_SUBDIVISIONS * POND_SUBDIVISIONS - 1))
    * 6
    * 4;

/// The bed and bodies, using the same indexed triangles as the opaque terrain.
/// # Errors
/// Returns invalid map or spectrum authoring.
pub fn map(wind: Wind) -> Result<Map, Box<dyn Error>> {
    island_map(&wind.forcing(), None)
}

/// The map and spectrum used by the island's surf scene.
/// # Errors
/// Returns invalid terrain, tide, surf or wave declarations.
pub fn surf_inputs(wind: Wind) -> Result<(Map, Spectrum), Box<dyn Error>> {
    let forcing = wind.surf_forcing();
    let map = island_map(&forcing, Some(true))?;
    let spectrum = surf_spectrum(wind, &forcing)?;
    Ok((map, spectrum))
}

fn surf_spectrum(wind: Wind, forcing: &Forcing) -> Result<Spectrum, SeaError> {
    // Every beach target reserves the same three travelling swell identities.
    // Their powers are authored for Trade. Other presets use the regular basis
    // and hold the reserved modes at zero power.
    travelling_swell(
        forcing,
        Wind::Trade.surf_forcing().swells[0],
        wind == Wind::Trade,
        [-173.0, 0.0],
    )
}

/// Reserve the travelling swell in the shared wave field so shoaling, queries
/// and the surface use the same phase at the selected point on the beach.
pub(crate) fn travelling_swell(
    forcing: &Forcing,
    swell: thrum_sea_model::Swell,
    active: bool,
    anchor: [f64; 2],
) -> Result<Spectrum, SeaError> {
    let mut basis_forcing = forcing.clone();
    if active {
        basis_forcing.swells.clear();
    }
    let mut spectrum = Spectrum::build(&basis_forcing)?;
    let (z, x) = swell.direction.sin_cos();
    let weights = [(0.88_f64, 0.3_f64, 0.9), (1.0, 0.9, 0.0), (1.13, 0.3, -0.9)];
    let norm = weights
        .iter()
        .map(|(_, weight, _)| weight.powi(2))
        .sum::<f64>()
        .sqrt();
    let amplitude = if active {
        swell.significant_height / (2.0 * 2.0_f64.sqrt() * norm)
    } else {
        0.0
    };
    for (slot, (period_ratio, weight, phase)) in spectrum.long.iter_mut().zip(weights) {
        // These lowest wavenumber slots have zero energy in the wind sea.
        debug_assert!(slot.amplitude < f64::EPSILON);
        let k = std::f64::consts::TAU / (swell.wavelength * period_ratio.powi(2));
        let mut component = Component {
            wave_vector: [k * x, k * z],
            amplitude: amplitude * weight,
            phase: 0.0,
        };
        component.phase = phase - component.anchored_phase(anchor, 4.0);
        *slot = component;
    }
    Ok(spectrum)
}

/// The island's shared draw and query parameters for its surf forcing.
pub fn surf_water_profile(spectrum: &Spectrum) -> thrum_water::Profile {
    let mut profile = crate::wind_inspection_profile(spectrum);
    // Refraction raises the crest's local wavenumber. Leave room for the
    // section's forward throw without compounding it with deep-sea chop.
    profile.waves.choppiness = profile.waves.choppiness.min(1.0);
    profile
}

fn island_map(forcing: &Forcing, surf: Option<bool>) -> Result<Map, Box<dyn Error>> {
    prepare_island_map(forcing, surf, None)
}

fn prepare_island_map(
    forcing: &Forcing,
    surf: Option<bool>,
    yard: Option<(&rain_yard::Yard, bool)>,
) -> Result<Map, Box<dyn Error>> {
    prepare_island_map_at(forcing, surf, yard, 0.0, None)
}

fn prepare_island_map_at(
    forcing: &Forcing,
    surf: Option<bool>,
    yard: Option<(&rain_yard::Yard, bool)>,
    vertical_offset: f64,
    lake_stage: Option<Stage>,
) -> Result<Map, Box<dyn Error>> {
    let mut bed = terrain_bed(include_bytes!("../assets/meshes/island.bin"))?;
    let live_stage = lake_stage.is_some_and(|stage| stage.min < stage.max);
    let mut declarations = bodies(
        forcing,
        if surf.is_some() || live_stage {
            0.5
        } else {
            0.0
        },
    );
    if let Some((yard, natural_paving)) = yard {
        declarations.push(yard.body(natural_paving)?);
    }
    if let Some(lake_stage) = lake_stage {
        let lake = declarations
            .iter_mut()
            .find(|body| body.name == "Lake")
            .ok_or("island dive requires a lake")?;
        lake.stage = lake_stage;
    }
    if vertical_offset != 0.0 {
        let (origin, spacing, size) = bed.lattice();
        let heights = bed
            .heights()
            .iter()
            .map(|height| height + vertical_offset)
            .collect();
        bed = Bed::new(origin, spacing, size, heights).map_err(|e| format!("{e:?}"))?;
        for body in &mut declarations {
            body.level += vertical_offset;
        }
    }
    let mut map = Map::prepare(bed, declarations, map_profile(surf.is_some()))
        .map_err(|e| format!("{e:?}"))?;
    map.set_forcing(forcing).map_err(|e| format!("{e:?}"))?;
    if surf == Some(true) {
        map.enable_surf(SurfProfile {
            section: island_breaker_section()?,
            ..SurfProfile::default()
        })
        .map_err(|e| format!("{e:?}"))?;
    }
    Ok(map)
}

pub(crate) fn terrain_bed(mesh: &[u8]) -> Result<Bed, Box<dyn Error>> {
    let triangles = mesh_triangles(mesh, POSITIONS_BYTES, INDEX_BYTES);
    Ok(
        Bed::from_triangles([-320.0, -225.0], 2.5, SIZE, -12.0, &triangles)
            .map_err(|e| format!("{e:?}"))?,
    )
}

fn mesh_triangles(mesh: &[u8], positions_bytes: usize, index_bytes: usize) -> Vec<[[f64; 3]; 3]> {
    let positions: Vec<[f64; 3]> = mesh[..positions_bytes]
        .as_chunks::<12>()
        .0
        .iter()
        .map(|p| {
            let (components, _) = p.as_chunks::<4>();
            std::array::from_fn(|i| f64::from(f32::from_le_bytes(components[i])))
        })
        .collect();
    mesh[positions_bytes..positions_bytes + index_bytes]
        .as_chunks::<12>()
        .0
        .iter()
        .map(|indices| {
            let (indices, _) = indices.as_chunks::<4>();
            std::array::from_fn(|i| positions[u32::from_le_bytes(indices[i]) as usize])
        })
        .collect()
}

pub(super) const ISLAND_BASIN_FETCH: [f64; 2] = [1_000.0, 65.0];

pub(crate) fn bodies(forcing: &Forcing, tide: f64) -> Vec<Body> {
    vec![
        Body {
            name: "Sea".into(),
            kind: BodyKind::Sea,
            level: 0.0,
            stage: Stage {
                min: -tide,
                max: tide,
                value: 0.0,
            },
            fetch: forcing.fetch,
            gains: [1.0; 4],
        },
        Body {
            name: "Lake".into(),
            kind: BodyKind::Basin { seed: [183.0, 5.0] },
            level: 12.0,
            stage: Stage {
                min: 0.0,
                max: 1.0,
                value: 0.0,
            },
            fetch: ISLAND_BASIN_FETCH[0],
            gains: [0.0; 4],
        },
        Body {
            name: "Pond".into(),
            kind: BodyKind::Basin {
                seed: [104.0, 93.0],
            },
            level: 10.6,
            stage: Stage {
                min: 0.0,
                max: 0.0,
                value: 0.0,
            },
            fetch: ISLAND_BASIN_FETCH[1],
            gains: [0.0; 4],
        },
    ]
}

pub(crate) fn map_profile(surf: bool) -> Profile {
    Profile {
        margin_height: 3.5,
        // The exposed surf beach uses a thinner swash on both comparison arms.
        swash_ratio: if surf { 0.45 } else { 0.7 },
    }
}

/// The long island swell steepens on its shoreward face before it throws.
/// Ramp the skew in before the throw so the pitching rows share one height
/// curve and blend as a single monotone shear.
pub(crate) fn island_breaker_section() -> Result<BreakerSection, Box<dyn Error>> {
    const BORE: f64 = 2.0;
    const SAMPLES: u32 = 256;
    let indices = vec![
        0.0, 0.2, 0.4, 0.65, 0.75, 0.8, 0.85, 1.0, 1.15, 1.3, 1.5, 1.75, BORE, 8.0,
    ];
    let smooth = |u: f64| {
        let t = u.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let rows = indices
        .iter()
        .map(|&index| {
            let skew = smooth(index / 0.65);
            // Leave a shared row between the pre-break lift and the throw.
            // Interpolated pitching rows must have one throw at each height.
            let crest_lift = 0.28 * smooth(index / 0.48) * smooth((0.8 - index) / 0.22);
            // Ramp the throw gradually across neighboring sections so the crest ends
            // stay connected as adjacent parts steepen or settle into the bore.
            let throw = 4.8 * smooth((index - 0.8) / 0.5) * smooth((BORE - index) / 0.95);
            (0..SAMPLES)
                .map(|i| {
                    let phase = std::f64::consts::TAU * f64::from(i) / f64::from(SAMPLES);
                    let angle = phase + 0.65 * skew * phase.sin();
                    let wave = (angle + 0.42 * skew * angle.sin().powi(2)).cos();
                    let height = wave + crest_lift * wave.max(0.0).powi(2);
                    SectionPoint {
                        height,
                        throw: throw * (1.0 + wave) * 0.5,
                    }
                })
                .collect()
        })
        .collect();
    BreakerSection::new(indices, rows, BORE).map_err(|e| format!("{e:?}").into())
}

/// Island checkpoint cameras. The close views measure two metres from still water.
pub const CAMERAS: [Camera; 6] = [
    Camera::look_at([-112.0, 2.0, 30.0], [-105.0, -1.0, -7.0], 65.0),
    Camera::look_at([171.0, 14.0, 34.0], [187.0, 11.2, 12.0], 64.0),
    Camera::look_at([95.0, 12.6, 106.0], [105.0, 10.0, 94.0], 63.0),
    Camera::look_at([83.0, 40.0, 140.0], [83.0, 2.0, 0.0], 103.0),
    Camera::look_at([127.0, 400.0, 35.0], [127.0, 0.0, 34.99], 65.0),
    Camera::look_at([208.0, 76.0, 10.0], [208.0, 0.0, 9.99], 65.0),
];
const LAKE_HIGH: Camera = Camera::look_at([161.0, 22.0, 31.0], [195.0, 12.0, -8.0], 56.0);
const SHALLOWS: [Camera; 3] = [
    Camera::look_at([-112.0, 2.0, 30.0], [-103.0, -1.0, 26.0], 64.0),
    Camera::look_at([171.0, 14.0, 34.0], [175.0, 10.7, 28.0], 64.0),
    Camera::look_at([95.0, 12.6, 106.0], [109.0, 10.0, 101.0], 63.0),
];

/// Forty-metre view of the same shore margin as the sand camera.
pub const BEACH_OVERHEAD: Camera = Camera::look_at([-106.0, 40.0, 22.0], [-101.0, 0.0, 12.0], 65.0);

/// Sand, overhead, offshore, lee, whole-island and specialised surf inspection views.
pub const SURF_VIEWS: [Camera; 10] = [
    CAMERAS[0],
    Camera::look_at([-126.0, 40.0, -17.0], [-142.0, 0.0, -54.0], 66.0),
    Camera::look_at([-1126.0, 180.0, -54.0], [-126.0, 0.0, -54.0], 3.8),
    Camera::look_at([253.0, 40.0, 171.0], [237.0, 0.0, 154.0], 59.0),
    Camera::look_at([-101.0, 40.0, -94.0], [-127.0, 0.0, -98.0], 79.0),
    Camera::look_at([360.0, 300.0, 350.0], [125.0, 0.0, 105.0], 72.0),
    Camera::look_at([-101.0, 2.0, -46.0], [-147.0, -0.8, -64.0], 65.0),
    // The 2 m coarse cells put the near window edge at z = -56 m here.
    Camera::look_at([-165.0, 90.0, 200.0], [-128.0, 0.0, -56.0], 20.0),
    // Look along the beach so perspective preserves the relative cross-shore gaps.
    Camera::look_at([-188.0, 105.0, 93.0], [-188.0, 0.0, -8.0], 60.0),
    // Look across the gale set so cross-shore distance and crest relief are visible together.
    Camera::look_at([-175.0, 13.0, 2.0], [-175.0, 0.0, -56.0], 64.0),
];

/// Build the island with its cooked ground and the mapped water contribution.
/// # Errors
/// Returns invalid controls, content or water declarations.
/// # Panics
/// Panics if the scene's map lock is poisoned or its bounded stage control fails.
pub fn build(
    wind: Wind,
    draw_water: bool,
) -> Result<(SkyGame, SharedReport, SharedMap), Box<dyn Error>> {
    build_foam(wind, draw_water, false).map(|(game, report, map, _)| (game, report, map))
}

/// Diagnostics attached to the actual shoreline contribution.
pub struct FoamProbes {
    /// The rendered field's last submitted material banks.
    pub foam: thrum_water::foam::Tap,
    /// The public water query for shoreline columns.
    pub query: thrum_water::query::QueryMailbox,
}

/// Island game, its submitted report, map, and optional whitewater probes.
pub type FoamScene = (SkyGame, SharedReport, SharedMap, Option<FoamProbes>);

/// Build the island with optional transported whitewater.
/// # Errors
/// Returns invalid controls, content or water declarations.
/// # Panics
/// Panics if a scene lock is poisoned or a bounded control fails.
pub fn build_foam(wind: Wind, draw_water: bool, foam: bool) -> Result<FoamScene, Box<dyn Error>> {
    build_island(
        wind,
        draw_water,
        foam,
        None,
        IslandOptics::Screen,
        None,
        None,
        |_| {},
    )
}

/// Use the island's surf profile and tide and beach inspection controls.
/// # Errors
/// Returns invalid controls, content or water declarations.
pub fn build_surf(wind: Wind, draw_water: bool) -> Result<FoamScene, Box<dyn Error>> {
    build_surf_paired(wind, draw_water, true)
}

/// Run the island with the shore field following each body's stage.
///
/// # Errors
/// Returns invalid controls, content, water declarations or shore field.
///
/// # Panics
/// Panics if the island map lock is poisoned or the prepared field stops accepting the map.
pub fn build_wet_shore(wind: Wind, draw_water: bool) -> Result<FoamScene, Box<dyn Error>> {
    use thrum_water::wet_ground::{GroundClass, WetGround};

    let (game, report, map, probes) = build_surf(wind, draw_water)?;
    let spectrum = surf_spectrum(wind, &wind.surf_forcing())?;
    let class = GroundClass {
        steepest: 1.0,
        share: 0.69,
        porosity: 0.96,
        film_roughness: 0.13,
        ..GroundClass::default()
    };
    let island = map.lock().expect("island shore");
    let mut ground =
        WetGround::new_mapped_shore(&island, &spectrum, class).ok_or("island shore field")?;
    let mut levels: Vec<_> = shore_levels(&island).collect();
    let mut margins = vec![0.0; levels.len()];
    drop(island);
    let stage_map = Arc::clone(&map);
    let game = game
        .with_wetness(ground.provider())
        .with_fixed_update_endpoint(move |_, step| {
            let map = stage_map.lock().expect("island shore");
            for ((before, margin), level) in
                levels.iter_mut().zip(&mut margins).zip(shore_levels(&map))
            {
                // The inspection route scales drying so the ebb band
                // recedes over a short take.
                *margin = thrum_rain_model::band_step(
                    *margin,
                    *before,
                    level,
                    step.as_secs_f64(),
                    0.24,
                    0.0015,
                    1.0,
                );
                *before = level;
            }
            assert!(ground.publish_mapped_shore(&map, &margins, class));
        });
    Ok((game, report, map, probes))
}

fn shore_levels(map: &Map) -> impl Iterator<Item = f64> + '_ {
    (0..).map_while(|id| map.body(id).map(|body| body.level + body.stage.value))
}

/// Build a same-view, same-forcing arm with or without the surf capability.
/// # Errors
/// Returns invalid controls, content or water declarations.
pub fn build_surf_paired(
    wind: Wind,
    draw_water: bool,
    surf: bool,
) -> Result<FoamScene, Box<dyn Error>> {
    build_island(
        wind,
        draw_water,
        true,
        Some(surf),
        IslandOptics::None,
        None,
        None,
        |_| {},
    )
}

/// Build the surf island with an observer for the cache's evaluated nodes and table reads.
/// # Errors
/// Returns invalid controls, content or water declarations.
pub fn build_surf_measured(
    wind: Wind,
) -> Result<(FoamScene, thrum_water::SurfTap), Box<dyn Error>> {
    let mut tap = None;
    let scene = build_island(
        wind,
        true,
        true,
        Some(true),
        IslandOptics::None,
        None,
        None,
        |water| {
            tap = Some(water.tap_surf_work());
        },
    )?;
    Ok((scene, tap.ok_or("missing surf work observer")?))
}

/// Same-view island cost arm, with either optical profile.
/// # Errors
/// Propagates scene construction errors.
pub fn build_optics_arm(wind: Wind, optics: bool) -> Result<FoamScene, Box<dyn Error>> {
    build_island(
        wind,
        true,
        false,
        None,
        if optics {
            IslandOptics::Screen
        } else {
            IslandOptics::None
        },
        None,
        None,
        |_| {},
    )
}

/// The yard scene and its latest float/body-query reply.
pub type RainYardScene = (SkyGame, SharedReport, SharedMap, RainYardReplies);

/// The most recent batch consumed by the yard, including the dry test columns.
pub type RainYardReplies = Arc<Mutex<Option<thrum_water::query::BodyAnswers>>>;

/// Build the island with the rain yard's ground and inspection cameras.
///
/// # Errors
/// Propagates scene construction errors.
pub fn build_rain_yard(wind: Wind, draw_water: bool) -> Result<RainYardScene, Box<dyn Error>> {
    build_yard(wind, draw_water, YardRoute::Game)
}

/// Build the rain yard with falling rain, wet ground, secondary mirror views and Sun visibility.
/// # Errors
/// Propagates scene construction errors.
pub fn build_rain_all(wind: Wind, draw_water: bool) -> Result<RainYardScene, Box<dyn Error>> {
    build_yard(wind, draw_water, YardRoute::All)
}

/// Build the yard with matched wet-ground provider and control arms.
///
/// # Errors
/// Propagates scene construction errors.
pub fn build_rain_ground(
    wind: Wind,
    draw_water: bool,
    wetness: bool,
) -> Result<RainYardScene, Box<dyn Error>> {
    build_yard(wind, draw_water, YardRoute::WetGround { wetness })
}

/// Build the still-level yard for the authored fill, depth and float proofs.
///
/// # Errors
/// Propagates scene construction errors.
pub fn build_rain_yard_levels(
    wind: Wind,
    draw_water: bool,
) -> Result<RainYardScene, Box<dyn Error>> {
    build_yard(wind, draw_water, YardRoute::Levels)
}

/// Build matched cost arms with the same opaque ground and no float.
/// # Errors
/// Propagates scene construction errors.
pub fn build_rain_yard_cost(wind: Wind, draw_water: bool) -> Result<RainYardScene, Box<dyn Error>> {
    build_yard(wind, draw_water, YardRoute::Cost)
}

/// Build a rain cost arm with the same weather and authored ground as the other arms.
///
/// # Errors
/// Propagates scene construction errors.
pub fn build_rain_bands_cost(
    wind: Wind,
    draw_water: bool,
    draw_rings: bool,
) -> Result<RainYardScene, Box<dyn Error>> {
    build_yard(wind, draw_water, YardRoute::BandsCost { rings: draw_rings })
}

#[derive(Clone, Copy)]
enum YardRoute {
    All,
    FootfallCost { fine: bool },
    Game,
    WetGround { wetness: bool },
    Levels,
    Cost,
    BandsCost { rings: bool },
}

/// Build a matched cost arm for a moving marker and rain in the yard.
/// # Errors
/// Propagates scene construction errors.
pub fn build_rain_footfall_cost(
    wind: Wind,
    draw_water: bool,
    fine: bool,
) -> Result<RainYardScene, Box<dyn Error>> {
    build_yard(wind, draw_water, YardRoute::FootfallCost { fine })
}

fn build_yard(
    wind: Wind,
    draw_water: bool,
    route: YardRoute,
) -> Result<RainYardScene, Box<dyn Error>> {
    yard_selection(wind, draw_water, route, None)
}

/// The ordinary rain selection with access to the submitted lens coverage.
/// # Errors
/// Propagates rain and island preparation errors.
pub fn observe_rain(
    wind: Wind,
    tap: thrum_water::LensTap,
) -> Result<RainYardScene, Box<dyn Error>> {
    yard_selection(wind, true, YardRoute::Game, Some(tap))
}

fn yard_selection(
    wind: Wind,
    draw_water: bool,
    route: YardRoute,
    lens: Option<thrum_water::LensTap>,
) -> Result<RainYardScene, Box<dyn Error>> {
    let mut profile = thrum_rain_model::Profile::default();
    if matches!(
        route,
        YardRoute::Game
            | YardRoute::All
            | YardRoute::WetGround { .. }
            | YardRoute::BandsCost { .. }
            | YardRoute::FootfallCost { .. }
    ) {
        profile.edge_width = 0.45;
    }
    let wetness = match route {
        YardRoute::All => Some(true),
        YardRoute::WetGround { wetness } => Some(wetness),
        _ => None,
    };
    let mut rain = rain_yard::Yard::prepare(profile, wetness)?;
    rain.draw_float = matches!(
        route,
        YardRoute::Game | YardRoute::All | YardRoute::WetGround { .. } | YardRoute::Levels
    );
    rain.draw_rings = matches!(
        route,
        YardRoute::Game
            | YardRoute::All
            | YardRoute::WetGround { .. }
            | YardRoute::BandsCost { rings: true }
            | YardRoute::FootfallCost { .. }
    );
    rain.measure_regions = matches!(route, YardRoute::BandsCost { .. });
    rain.footfalls = match route {
        YardRoute::Game
        | YardRoute::All
        | YardRoute::WetGround { .. }
        | YardRoute::FootfallCost { fine: true } => Some(rain_yard::FootfallLevels::WithFine),
        YardRoute::FootfallCost { fine: false } => Some(rain_yard::FootfallLevels::NearAndFar),
        _ => None,
    };
    let replies = rain.replies();
    let (game, report, map, _) = build_island(
        wind,
        draw_water,
        false,
        None,
        if matches!(route, YardRoute::All) {
            IslandOptics::RainMirrors
        } else {
            IslandOptics::Screen
        },
        Some(rain),
        None,
        move |water| {
            if let Some(tap) = lens {
                water.observe_lens(tap);
            }
        },
    )?;
    Ok((game, report, map, replies))
}

/// Measure preparation of the selected yard's bed, canopy and hollows.
///
/// # Errors
/// Propagates invalid authored ground or shelter.
pub fn measure_rain_yard_preparation() -> Result<(Duration, usize, usize), Box<dyn Error>> {
    let start = std::time::Instant::now();
    let yard = rain_yard::Yard::prepare(thrum_rain_model::Profile::default(), None)?;
    let elapsed = start.elapsed();
    let (cells, hollows) = yard.size();
    Ok((elapsed, cells, hollows))
}

fn query_points(foam: bool, draw_water: bool, yard: Option<&rain_yard::Yard>) -> Option<u32> {
    if foam {
        Some(512)
    } else {
        (draw_water && yard.is_some_and(|yard| yard.draw_float)).then_some(5)
    }
}

/// The island lake under the selected Ground weather with the forest river's water
/// declaration: mirror, caustics and foam.
pub(crate) fn build_ground_river_view(
    wind: Wind,
    selection: crate::clouds::Selection,
) -> Result<(SkyGame, SharedReport, SharedMap), Box<dyn Error>> {
    build_island(
        wind,
        true,
        true,
        None,
        IslandOptics::ForestRiver,
        None,
        Some((selection, false)),
        |_| {},
    )
    .map(|(game, report, map, _)| (game, report, map))
}

pub(crate) fn build_cloud_view(
    wind: Wind,
    selection: crate::clouds::Selection,
    draw_craft: bool,
) -> Result<(SkyGame, SharedReport, SharedMap), Box<dyn Error>> {
    build_island(
        wind,
        true,
        false,
        None,
        IslandOptics::Screen,
        None,
        Some((selection, draw_craft)),
        |_| {},
    )
    .map(|(game, report, map, _)| (game, report, map))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IslandOptics {
    RainMirrors,
    /// Scene mirror and caustics, as the forest river's water declares them.
    ForestRiver,
    None,
    Screen,
    Mirror,
    MirrorReference,
}

/// Build the island with both scenery mirrors and the screen-space fallback.
/// # Errors
/// Returns invalid controls, content or water declarations.
pub fn build_mirror(wind: Wind) -> Result<FoamScene, Box<dyn Error>> {
    build_island(
        wind,
        true,
        false,
        None,
        IslandOptics::Mirror,
        None,
        None,
        |_| {},
    )
}

/// Build the same island, craft and live scene with screen-space optics only.
/// # Errors
/// Returns invalid controls, content or water declarations.
pub fn build_mirror_reference(wind: Wind) -> Result<FoamScene, Box<dyn Error>> {
    build_island(
        wind,
        true,
        false,
        None,
        IslandOptics::MirrorReference,
        None,
        None,
        |_| {},
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "shared island setup and controls stay together"
)]
fn build_island(
    wind: Wind,
    draw_water: bool,
    foam: bool,
    surf: Option<bool>,
    optics: IslandOptics,
    mut rain: Option<rain_yard::Yard>,
    clouds: Option<(crate::clouds::Selection, bool)>,
    configure: impl FnOnce(&mut Water),
) -> Result<FoamScene, Box<dyn Error>> {
    let surf_route = surf.is_some();
    let forcing = if surf_route {
        wind.surf_forcing()
    } else {
        wind.forcing()
    };
    let yard = rain.is_some();
    let wet_yard = rain
        .as_ref()
        .is_some_and(rain_yard::Yard::has_wet_ground_views);
    let rain_mirrors = optics == IslandOptics::RainMirrors;
    let mirror = matches!(optics, IslandOptics::Mirror | IslandOptics::MirrorReference);
    let mut map = if mirror {
        let mut map = crate::channel::map(&forcing, true)?;
        for body in [1, 2, 3] {
            map.set_wave_gains(body, [1.0; 4])
                .map_err(|error| format!("{error:?}"))?;
        }
        map
    } else {
        prepare_island_map(
            &forcing,
            surf,
            rain.as_ref().map(|yard| (yard, rain_mirrors)),
        )?
    };
    if let Some(yard) = &rain
        && yard.draw_rings
    {
        map.set_rain(Some(yard.bands().map_err(|error| format!("{error:?}"))?));
    }
    let spectrum = if surf_route {
        surf_spectrum(wind, &forcing)
    } else {
        Spectrum::build(&forcing)
    }?;
    let map = Arc::new(Mutex::new(map));
    let mut profile = if surf_route {
        surf_water_profile(&spectrum)
    } else {
        crate::profile(&spectrum)
    };
    if optics != IslandOptics::None {
        profile.optics = Some(thrum_water::Optics {
            // The reflecting bank can be farther along the ray than its trees.
            reflection_reach: 96.0,
            ..thrum_water::Optics::default()
        });
    }
    profile.scene_mirror =
        optics == IslandOptics::Mirror || rain_mirrors || optics == IslandOptics::ForestRiver;
    profile.caustics = optics == IslandOptics::ForestRiver;
    profile.rain_streaks = rain_mirrors;
    profile.underwater =
        rain.as_ref().is_some_and(|yard| yard.draw_rings) && profile.optics.is_some();
    if let Some(points) = query_points(foam, draw_water, rain.as_ref()) {
        profile.query = Some(thrum_water::query::QueryLimits { points, max_age: 8 });
    }
    if rain.as_ref().is_some_and(|yard| yard.measure_regions) {
        profile.interaction = Some(thrum_water::interaction::Limits {
            bodies: 1,
            impulses: 0,
            solves: 1,
        });
    }
    if let Some(levels) = rain.as_ref().and_then(|yard| yard.footfalls) {
        profile.interaction = Some(thrum_water::interaction::Limits {
            bodies: 1,
            impulses: 4,
            solves: 16,
        });
        profile.fine_interaction = matches!(levels, rain_yard::FootfallLevels::WithFine);
    }
    let live = mirror
        .then(|| {
            crate::live_wind::PreparedTarget::new(
                crate::live_wind::Route::IslandMirrors,
                crate::live_wind::Target::Named(wind),
                &forcing,
                spectrum.clone(),
            )
        })
        .transpose()?;
    let mut water = Water::mapped(Arc::clone(&map), spectrum, profile)?
        .with_quality(crate::quality::launch())
        .with_caustic_projection(crate::quality::projection());
    if rain_mirrors && let Some(yard) = &mut rain {
        let field = yard.contacts(
            &map.lock().expect("yard map"),
            Duration::from_secs_f64(1.0 / 60.0),
        )?;
        water = water.with_spatial_rain(field)?;
    }
    configure(&mut water);
    let probes = if foam {
        water.enable_foam(wind.velocity())?;
        Some(FoamProbes {
            foam: water.tap_foam(),
            query: water.query_mailbox().expect("enabled shore query"),
        })
    } else {
        None
    };
    let report = water.report();
    let quality_control = water.quality_control();
    let basin_gains = map.lock().expect("island map").body(1).expect("lake").gains;
    let display_map = Arc::clone(&map);
    let mut controls = Controls::new();
    let live = if let Some(initial) = live {
        let selection = thrum_water::OverlaySelection::default();
        let wind_controls = crate::live_wind::WindControls::declare(
            &mut controls,
            wind,
            crate::live_wind::Route::IslandMirrors,
            selection.clone(),
        )?;
        let field = Arc::new(Mutex::new(None));
        water = water
            .with_live_waves(Arc::clone(&field))?
            .with_field_overlay(selection);
        Some((wind_controls, initial, field))
    } else {
        None
    };
    let overlay = if !mirror && !yard && clouds.is_none() && draw_water {
        let selection = thrum_water::OverlaySelection::default();
        water = water.with_field_overlay(selection.clone());
        Some(crate::live_wind::OverlayControl::new(
            &mut controls,
            selection,
        )?)
    } else {
        None
    };
    let rain_controls = rain
        .as_ref()
        .map(|yard| rain_yard::input_controls(&mut controls, yard.footfalls.is_some()))
        .transpose()?;
    let float_readout = yard
        .then(|| rain_yard::float_readout(&mut controls))
        .transpose()?;
    let weather = rain_controls
        .as_ref()
        .map(|_| Arc::new(Mutex::new(rain_yard::Weather::default())));
    let tick_weather = weather.clone();
    let marker = rain.as_ref().and_then(rain_yard::Yard::marker);
    let camera_marker = marker.clone();
    let camera = controls
        .slider(
            "camera.island",
            if yard {
                "Yard view"
            } else if surf_route {
                "Sand/Top/Sea/Lee/Point/Map/Out/Foam/Rise/Set"
            } else if foam {
                "Beach / Lake / Pond / Hill / Map / Sill / Aerial"
            } else {
                "Island view"
            },
            0.0..=if rain_mirrors {
                27.0
            } else if wet_yard {
                18.0
            } else if marker.is_some() {
                11.0
            } else if yard {
                8.0
            } else if surf_route {
                9.0
            } else if mirror {
                16.0
            } else if foam {
                6.0
            } else {
                11.0
            },
        )
        .step(1.0)
        .default(if yard {
            0.0
        } else if surf_route {
            1.0
        } else {
            3.0
        })
        .add()?;
    let yard_view = rain_mirrors
        .then(|| rain_yard::yard_view(&mut controls))
        .transpose()?;
    let stage = controls
        .slider("lake.stage", "Lake stage", 0.0..=1.0)
        .step(0.01)
        .default(0.0)
        .add()?;
    let yard_footfalls = marker.is_some();
    let sun = controls
        .slider(
            "sun.elevation",
            "Sun elevation",
            if rain_mirrors { -16.0 } else { -8.0 }..=80.0,
        )
        .default(if let Some((clouds, _)) = clouds {
            clouds.sun()
        } else if yard_footfalls {
            44.0
        } else if surf_route && wind == Wind::Trade {
            38.0
        } else {
            60.0
        })
        .add()?;
    let footfall_sun = yard_footfalls
        .then(|| {
            controls
                .slider("sun.azimuth", "Sun azimuth", 0.0..=360.0)
                .step(1.0)
                .default(0.0)
                .add()
        })
        .transpose()?;
    let solar_time = ((!yard || rain_mirrors) && clouds.is_none())
        .then(|| crate::settings::solar_time(&mut controls))
        .transpose()?;
    let tide = (surf_route || mirror)
        .then(|| {
            controls
                .slider("sea.stage", "Tide (m)", -0.5..=0.5)
                .step(0.01)
                .default(0.0)
                .add()
        })
        .transpose()?;
    let pan = controls
        .slider("camera.pan", "Camera pan", -175.0..=175.0)
        .default(0.0)
        .add()?;
    let tilt = controls
        .slider("camera.tilt", "Camera tilt", -45.0..=50.0)
        .default(0.0)
        .add()?;
    let lake_waves = controls
        .slider("lake.waves", "Lake wave gain", 0.0..=1.0)
        .default(1.0)
        .add()?;
    let ranking = mirror
        .then(|| {
            controls
                .slider(
                    "camera.mirror_rank",
                    "Move above the pond and lake",
                    0.0..=1.0,
                )
                .add()
        })
        .transpose()?;
    let initial_camera = if let Some((clouds, _)) = clouds {
        clouds.camera()
    } else if yard {
        rain_yard::camera(0)
    } else {
        CAMERAS[3]
    };
    // The mirror island offers the water quality choice and shows what resolved.
    let quality = mirror
        .then(|| crate::quality::QualityControl::new(&mut controls, quality_control))
        .transpose()?
        .map(Arc::new);
    let panel_quality = quality.clone();
    let game = SkyGame::new(controls, initial_camera, move |c, sky| {
        if let Some(overlay) = &overlay {
            overlay.apply(c);
        }
        if let Some(quality) = &panel_quality {
            quality.apply(c);
        }
        if let (Some(read), Some(weather)) = (&rain_controls, &weather) {
            *weather.lock().expect("yard weather") = read(c);
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "bounded discrete camera control"
        )]
        let index = c.get(camera).round() as usize;
        if mirror || rain_mirrors {
            sky.camera_epoch = u64::try_from(index).expect("bounded camera index");
        }
        sky.camera = if let Some((clouds, _)) = clouds {
            clouds.camera()
        } else if index == 27
            && let Some(view) = &yard_view
        {
            view(c)
        } else if index == 11
            && let Some(marker) = &camera_marker
        {
            rain_yard::walk_camera(marker)
        } else if yard {
            rain_yard::camera(index)
        } else if surf_route {
            SURF_VIEWS[index]
        } else {
            match index {
                7 => LAKE_HIGH,
                12 if mirror => crate::channel::VIEWS[0],
                13 if mirror => Camera::look_at([-165.0, 2.0, 18.0], [-85.0, 0.0, 20.0], 60.0),
                14 if mirror => Camera::look_at([-430.0, 40.0, 15.0], [-85.0, 4.0, 20.0], 34.0),
                15 if mirror => Camera::look_at([183.0, 29.0, 64.0], [186.0, 11.0, 11.0], 70.0),
                16 if mirror => Camera::look_at([417.0, 40.0, 25.0], [273.0, 6.0, 6.0], 62.0),
                11 => Camera::look_at([170.0, 14.0, 18.0], [195.0, 12.0, -8.0], 65.0),
                8..=10 => SHALLOWS[index - 8],
                _ => CAMERAS.get(index).copied().unwrap_or(BEACH_OVERHEAD),
            }
        };
        if index == 3
            && let Some(ranking) = ranking
        {
            let progress = c.get(ranking);
            let start = CAMERAS[3];
            let across = Camera::look_at([179.0, 50.0, 61.0], [195.0, 12.0, 10.0], 91.0);
            let blend = |a, b| {
                glam::Vec3::from_array(a)
                    .lerp(glam::Vec3::from_array(b), progress)
                    .to_array()
            };
            sky.camera = Camera::look_at(
                blend(start.position, across.position),
                blend(start.target, across.target),
                (across.vertical_fov_degrees - start.vertical_fov_degrees)
                    .mul_add(progress, start.vertical_fov_degrees),
            );
        }
        if !surf_route {
            pan_camera(&mut sky.camera, c.get(pan), c.get(tilt));
        }
        sky.sun_elevation_degrees = c.get(sun);
        sky.sun_azimuth_degrees = match (yard, index, surf_route && wind == Wind::Trade) {
            _ if clouds.is_some() => 105.0,
            (true, _, _)
                if rain_mirrors && footfall_sun.is_some_and(|id| c.revision_of(id.id()) > 0) =>
            {
                c.get(footfall_sun.expect("rain Sun control"))
            }
            (true, 12..=18, _) => 22.0,
            (true, 6, _) => 40.0,
            (true, 7, _) => 11.0,
            (true, 8..=11, _) => footfall_sun.map_or(12.0, |azimuth| c.get(azimuth)),
            (_, _, true) => 224.0,
            _ => 228.0,
        };
        if let Some(solar_time) = &solar_time {
            solar_time(c, sky);
        }
        sky.exposure_compensation_ev = 0.3;
        sky.temporal_inputs = true;
        let mut map = display_map.lock().expect("island map");
        if !mirror && clouds.is_none() {
            map.set_stage(1, f64::from(c.get(stage)))
                .expect("bounded stage control");
        }
        if !surf_route {
            let factor = f64::from(c.get(lake_waves));
            map.set_wave_gains(1, basin_gains.map(|gain| gain * factor))
                .expect("bounded lake gain");
        }
        if !mirror && let Some(tide) = tide {
            map.set_stage(0, f64::from(c.get(tide)))
                .expect("bounded tide control");
        }
    })
    .with_look(Look::reference())
    .with_ground(None)
    .with_temporal_sampling(cfg!(target_arch = "wasm32"))
    .with_tick_duration(Duration::from_secs_f64(1.0 / 60.0))?;
    let game = if let (Some(yard), Some(input), Some(readout)) = (rain, tick_weather, float_readout)
    {
        yard.install(game, &water, Arc::clone(&map), input, marker, readout)
    } else {
        game
    };
    let mut meshes = placements(&map, !surf_route, 0.0);
    if mirror {
        meshes[0] = MeshPlacement::new("meshes/channel-island", "textures/white");
    }
    if mirror || rain_mirrors {
        place_mirror_bank_pine(&map, &mut meshes[1..3]);
    }
    if yard {
        meshes.extend(rain_yard::placements(wet_yard));
        if wet_yard {
            meshes.push(
                MeshPlacement::new("meshes/lens-panel", "textures/white")
                    .at([147.6, 18.92, 68.035])
                    .scale(0.82)
                    .material(thrum_app::sky::CookedMaterial {
                        base_colour: [0.32, 0.30, 0.27, 1.0],
                        roughness: 0.49,
                        metalness: 1.0,
                    }),
            );
            for position in [[146.95, 18.21, 67.55], [148.31, 18.18, 67.68]] {
                meshes.push(
                    MeshPlacement::new("meshes/rock", "textures/rain-yard-track")
                        .at(position)
                        .scale(0.145)
                        .material(thrum_app::sky::CookedMaterial {
                            base_colour: [0.29, 0.24, 0.18, 1.0],
                            roughness: 0.94,
                            metalness: 0.0,
                        }),
                );
            }
        }
    }
    let (game, lease) = game.with_meshes_and_texture_lease(
        meshes,
        Some(("water island", &island_material(0.0))),
        if foam { &["textures/foam-rank"] } else { &[] },
    )?;
    if foam {
        water.lend_foam_pattern(lease);
    }
    let game = if let Some((selection, true)) = clouds
        && selection.weather == crate::clouds::Weather::SeaFog
    {
        let eye = selection.camera().position;
        let craft = if selection.bank_view == crate::clouds::BankView::Shore {
            [-237.0, 83.0]
        } else {
            [f64::from(eye[0]) + 12.0, f64::from(eye[2]) + 2.0]
        };
        crate::floating::install_moored_craft(game, &water, craft, 0.0, 1.0, 0.46)
    } else {
        game
    };
    let game = if let Some((controls, initial, field)) = live {
        crate::live_wind::install(
            game,
            controls,
            (tide.expect("mirror sea stage"), Some(stage)),
            wind,
            initial,
            field,
            Arc::clone(&map),
        )?
    } else {
        game
    };
    let game = if let Some(quality) = quality {
        let status = Arc::clone(&report);
        game.with_status_readouts(move |controls| {
            quality.show(
                controls,
                status.lock().expect("water report").quality.as_ref(),
            );
        })
    } else {
        game
    };
    let game = if mirror {
        crate::floating::install_mirror_craft(game, &water)
    } else {
        game
    };
    let game = if draw_water {
        game.with_contribution(Box::new(water), || ContentStatus::Drawn(1))
    } else {
        game
    };
    Ok((game, report, map, probes))
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the authored lake placements use GPU metres"
)]
fn placements(map: &SharedMap, decorate: bool, vertical_offset: f32) -> Vec<MeshPlacement> {
    let mut meshes =
        vec![MeshPlacement::new("meshes/island", "textures/white").at([0.0, vertical_offset, 0.0])];
    if !decorate {
        return meshes;
    }
    let map = map.lock().expect("island map");
    let asset = |name, at, colour| {
        MeshPlacement::new(name, "textures/white")
            .at(at)
            .material(thrum_app::sky::CookedMaterial {
                base_colour: colour,
                roughness: 0.9,
                metalness: 0.0,
            })
    };
    for (x, z, scale) in [
        (198.0, -18.95, 1.0),
        (204.0, -22.0, 0.83),
        (209.0, -25.0, 0.72),
    ] {
        let y = map.bed().height([x, z]).expect("bank") as f32;
        let at = [x as f32, y, z as f32];
        meshes.push(asset("meshes/pine-bark", at, [0.16, 0.084, 0.042, 1.0]).scale(scale));
        meshes.push(asset("meshes/pine-needles", at, [0.044, 0.10, 0.036, 1.0]).scale(scale));
    }
    for (x, z, scale) in [
        (174.0, 31.0, 0.42),
        (175.4, 29.4, 0.78),
        (172.0, 33.9, 0.36),
        (179.5, 33.2, 0.53),
        (106.5, 102.0, 0.43),
    ] {
        let y = map.bed().height([x, z]).expect("shore") as f32 - 0.04;
        meshes.push(
            asset(
                "meshes/float",
                [x as f32, y, z as f32],
                [0.25, 0.22, 0.18, 1.0],
            )
            .scale(scale),
        );
    }
    meshes
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "authored pine positions use GPU metres"
)]
fn place_mirror_bank_pine(map: &SharedMap, pine: &mut [MeshPlacement]) {
    let map = map.lock().expect("mirror island map");
    let x = 198.0;
    let level = map.body(1).expect("mirror lake").level;
    let z = (-270..=-110)
        .map(|step| f64::from(step) / 10.0)
        .filter_map(|z| {
            map.bed()
                .height([x, z])
                .map(|height| (z, (height - level).abs()))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("far shore crossing")
        .0;
    for mesh in pine {
        mesh.transform[3][..3].copy_from_slice(&[x as f32, (level - 0.04) as f32, z as f32]);
    }
}

pub(crate) fn pan_camera(camera: &mut Camera, degrees: f32, tilt: f32) {
    let from = glam::Vec3::from_array(camera.position);
    let aim = glam::Vec3::from_array(camera.target) - from;
    let swivel = glam::Quat::from_rotation_y(degrees.to_radians()) * aim;
    let across = swivel.cross(glam::Vec3::Y).normalize_or_zero();
    camera.target =
        (from + glam::Quat::from_axis_angle(across, tilt.to_radians()) * swivel).to_array();
}
