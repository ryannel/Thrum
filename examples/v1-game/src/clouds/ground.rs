//! Ground condensate presets and each scene's authored surface field.
use crate::GameContent;
use std::sync::Arc;
use thrum_cloud_model::{Affinity, Error, Fog, Ground, GroundProfile, Surface, SurfacePoint};
use thrum_clouds::GroundConfig;

// One authored valley day at 1×. The cooling model receives solar seconds
// within that day, while cloud advection still uses actual simulation seconds.
pub(crate) const SOLAR_DAY_SECONDS: f64 = 300.0;

#[expect(
    clippy::cast_precision_loss,
    reason = "the game uses f64 seconds for its 60 Hz presentation clock"
)]
pub(crate) fn sun(time: f32, tick: u64, alpha: f32) -> crate::environment::SunSample {
    let offset = (time - 0.5).rem_euclid(1.0);
    let offset = if offset >= 1.0 { 0.0 } else { offset };
    let mut sun = crate::environment::DayCycle::sample(0, 0.0, offset);
    if tick != 0 {
        sun.simulation_time_seconds = ((tick - 1) as f64 + f64::from(alpha.clamp(0.0, 1.0))) / 60.0;
    }
    sun
}

/// Authored control settings for the valley's mist and fog bank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroundWeather {
    /// Amount zero, keeping the Ground resources declared.
    Clear,
    /// Valley mist at half amount.
    HalfMist,
    /// Valley mist at full amount.
    Mist,
    /// Fog with 50 m visual range in the bank's core.
    Fog,
    /// The same fog bank with its edge crossing the lookout's receivers.
    FogEdge,
    /// The same fog bank displaced beyond the lookout's receivers.
    FogOutside,
    /// Full mist and a thinner bank in the same valley.
    MistAndBank,
    /// A valley-wide dawn mist with a separate bank at the far bend.
    FarMist,
    /// Radiative mist driven by the game's solar day.
    DawnMist,
    /// A finite radiative mist pocket in the forest proving ground.
    ForestMist,
    /// An advected fog bank under moist air.
    SeaFog,
    /// Cloud below the valley's summits, with dawn mist beneath it.
    LowDeck,
    /// A bank on the valley shelf at an authored distance from the inspection pose.
    HandoverBank(u16),
}

impl GroundWeather {
    fn amounts(self) -> [f64; 2] {
        match self {
            Self::Clear => [0.0, 0.0],
            Self::HalfMist => [0.5, 0.0],
            Self::Mist | Self::DawnMist | Self::ForestMist => [1.0, 0.0],
            Self::Fog | Self::FogEdge | Self::FogOutside | Self::HandoverBank(_) => [0.0, 1.0],
            Self::MistAndBank => [1.0, 0.25],
            Self::SeaFog => [0.0, 0.75],
            Self::FarMist => [1.0, 0.35],
            Self::LowDeck => [0.0, 0.35],
        }
    }
}

/// Targets shared by the game controls and the weather tick, in engine units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundTargets {
    /// Amounts of valley mist and the advected bank.
    pub amounts: [f64; 2],
    /// Moisture available to form radiative mist.
    pub moisture: f64,
    /// Clear-air visual range in metres.
    pub visual_range: f64,
    /// Spectral exponent of the clear-air aerosol.
    pub angstrom_exponent: f64,
    /// Enable the cooling and warming cycle for the mist row.
    pub radiative_day: bool,
}

impl GroundWeather {
    pub(crate) fn targets(self) -> GroundTargets {
        let (moisture, visual_range, radiative_day) = match self {
            Self::DawnMist | Self::ForestMist => (1.0, 60_000.0, true),
            Self::SeaFog => (0.9, 35_000.0, false),
            _ => (0.0, 244_000.0, false),
        };
        GroundTargets {
            amounts: self.amounts(),
            moisture,
            visual_range,
            angstrom_exponent: 0.0,
            radiative_day,
        }
    }
}

impl GroundTargets {
    pub(crate) fn apply(self, state: &mut thrum_cloud_model::GroundState) -> Result<(), Error> {
        if !self.valid() {
            return Err(Error::Invalid);
        }
        state.set_targets(&self.amounts, self.moisture, self.visual_range)?;
        state.set_angstrom_target(self.angstrom_exponent)?;
        state.set_radiative_day(self.radiative_day);
        Ok(())
    }

    pub(crate) fn valid(self) -> bool {
        self.amounts
            .into_iter()
            .chain([self.moisture])
            .all(|value| (0.0..=1.0).contains(&value))
            && (3000.0..=300_000.0).contains(&self.visual_range)
            && (0.0..=2.0).contains(&self.angstrom_exponent)
    }

    pub(crate) fn state(self) -> Result<thrum_cloud_model::GroundState, Error> {
        let mut state = thrum_cloud_model::GroundState::new(
            self.amounts.to_vec(),
            self.moisture,
            self.visual_range,
        )?;
        self.apply(&mut state)?;
        Ok(state)
    }
}

pub(crate) fn for_content(
    preset: GroundWeather,
    content: GameContent,
) -> Result<GroundConfig, Error> {
    let forest = preset == GroundWeather::ForestMist;
    let bank_centre_x = match preset {
        GroundWeather::FogEdge => 49.0,
        GroundWeather::FogOutside => 72.0,
        _ => 0.0,
    };
    let (bank_centre, bank_radius, bank_depth, bank_softness, bank_noise) = match preset {
        GroundWeather::FarMist
        | GroundWeather::DawnMist
        | GroundWeather::SeaFog
        | GroundWeather::LowDeck => ([120.0, -2350.0], [1050.0, 340.0], 88.0, 39.0, 0.15),
        // The fixed eye is at z = 810. The near face starts one radius
        // north of the centre and the camera sees both a shoulder and its flank.
        GroundWeather::HandoverBank(distance) => (
            [
                -510.0 + 0.14 * (f64::from(distance) + 150.0),
                660.0 - f64::from(distance),
            ],
            [118.0, 150.0],
            60.0,
            16.0,
            0.0,
        ),
        GroundWeather::ForestMist => ([-60.0, -25.0], [180.0, 140.0], 110.0, 28.0, 0.12),
        _ => ([bank_centre_x, 8.0], [60.0, 47.0], 32.0, 11.0, 0.08),
    };
    let profile = GroundProfile {
        shore_margin: 40.0,
        calm: [2.0, 8.0],
        twilight: [-6.0, 10.0],
        cooling_seconds: 10_800.0,
        // Morning insolation thins the shallow forest pockets as the
        // ordinary solar day advances.
        warming_seconds: if forest { 320.0 } else { 3600.0 },
    };
    let mut rows = vec![
        Fog {
            liquid_water: match preset {
                _ if forest => 0.000_128,
                GroundWeather::DawnMist => 0.000_018,
                GroundWeather::FarMist | GroundWeather::SeaFog => 0.000_012,
                _ => 0.000_054,
            },
            droplet_radius: 10e-6,
            depth: match preset {
                _ if forest => 65.0,
                GroundWeather::FarMist | GroundWeather::DawnMist | GroundWeather::SeaFog => 37.0,
                _ => 36.0,
            },
            depression: 12.0,
            softness: if forest { 9.0 } else { 18.0 },
            // The forest route looks diagonally along local hollows.
            // A finite drifting pocket lets the ridge emerge through
            // the veil instead of filling the skyline at one height.
            pooling: if forest { 0.48 } else { 1.0 },
            drifting: forest,
            affinity: Affinity::Land,
            centre: if forest { [-214.0, -296.0] } else { [0.0; 2] },
            radius: if forest { [370.0, 139.0] } else { [1.0; 2] },
            noise: if forest { 0.98 } else { 0.18 },
            noise_scale: if forest { 24.0 } else { 85.0 },
            radiative: true,
        },
        Fog {
            liquid_water: (3.912 / 50.0 - 3.912 / 100_000.0) * (2.0 * 1000.0 * 10e-6 / 3.0),
            droplet_radius: 10e-6,
            depth: bank_depth,
            depression: 0.0,
            softness: bank_softness,
            pooling: 0.0,
            drifting: true,
            affinity: Affinity::Land,
            // The lookout bank thickens across the level shelf, giving
            // the scene a shallow edge before the polished receiver.
            centre: bank_centre,
            radius: bank_radius,
            noise: bank_noise,
            noise_scale: 30.0,
            radiative: false,
        },
    ];
    if forest {
        // The hollow has two separated ribbons at different heights, plus
        // the farther pocket. Clear air between them keeps the terrain visible
        // when there is no direct sunlight to distinguish the droplets.
        rows.push(Fog {
            liquid_water: 0.000_064,
            centre: [-390.0, -363.0],
            radius: [315.0, 160.0],
            depth: 43.0,
            softness: 16.0,
            pooling: 0.30,
            ..rows[0]
        });
        // A broader, soft-topped ribbon lies below the farther saddle.
        // It is distinct from the cliff-foot mist even when both are shaded.
        rows.push(Fog {
            liquid_water: 0.000_062,
            centre: [-900.0, -980.0],
            radius: [490.0, 240.0],
            depth: 78.0,
            softness: 31.0,
            pooling: 0.33,
            depression: 9.0,
            noise_scale: 70.0,
            ..rows[0]
        });
        // A shallow radiative valley-floor pocket below the central landmark ridge
        // visible from the high lookout (eye z = +16, yaw = -71°, left canyon floor
        // spans x ~ -260..-40, z ~ -20..+160, h ~ 81-110 m) while staying well below
        // the ridge crest (h ~ 210-235 m).
        rows.push(Fog {
            liquid_water: 0.000_95,
            centre: [-160.0, 40.0],
            radius: [220.0, 180.0],
            depth: 105.0,
            softness: 14.0,
            pooling: 0.50,
            depression: 0.0,
            noise: 0.28,
            noise_scale: 28.0,
            ..rows[0]
        });
    }
    let fog = Ground::new(profile, rows)?;
    let fog = if forest {
        // Resolve the elongated wisps in the near volume rather than
        // substituting the mean density for every sample in the valley.
        // The small filaments evolve on the weather clock. The footprint
        // still travels with the world wind and cools with the solar clock.
        fog.with_noise_stretch([2.6, 0.78])?
            .with_noise_rate(64.0)?
            .with_top_variation(28.0)?
    } else {
        fog
    };
    let grid: &[u8] = if content == GameContent::Exit {
        include_bytes!("../../assets/exit/weather/surface-field.bin")
    } else {
        include_bytes!("../../assets/showcase/surface-field.bin")
    };
    let read_float = |i| {
        f64::from(f32::from_le_bytes(
            grid[i..i + 4].try_into().expect("surface header"),
        ))
    };
    let read_size =
        |i| u32::from_le_bytes(grid[i..i + 4].try_into().expect("surface header")) as usize;
    let nodes: Vec<_> = grid[20..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&bits| SurfacePoint {
            ground: f64::from(f32::from_le_bytes(bits)),
            water: None,
        })
        .collect();
    let surface = Surface::new(
        [read_float(0), read_float(4)],
        [read_size(12), read_size(16)],
        read_float(8),
        3000.0,
        &nodes,
    )?;
    Ok(GroundConfig {
        surface: Arc::new(surface),
        fog: Arc::new(fog),
    })
}
