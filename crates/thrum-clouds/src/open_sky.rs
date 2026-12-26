//! The one sky that every scene outdoors stands under.
//!
//! A game made with the SDK, the valley and the water scene all draw this sky, so a better cloud is
//! better in all of them. The weather that a scene publishes says which clouds there are; what is
//! here says how they look and what they cost.

use thrum_cloud_model::{HeapedForm, Profile, Type};

use crate::{
    CoarseLevel, Error, GroundConfig, Shade, ShadeConfig, SkyProfile, SunLevel, SunProfile,
    WeatherProfile, WeatherVolumeProfile,
};

/// The light cache refreshes this many of its columns and bricks a frame, and all of them within
/// this many seconds. The clouds' own light changes over minutes, and a view that sees them turn
/// asks for its own part sooner.
const LIGHT_FILL: u32 = 64;
const LIGHT_SECONDS: u32 = 16;

/// A ray's step has doubled after this many samples. The few rays that pass many distant clouds
/// set the time of all of them.
const STEPS_TO_DOUBLE: u32 = 8;

/// The percentage of the usual sunlight that lit clouds return, so that a heap with the Sun behind
/// the viewer is white beside sunlit ground.
const SUNLIGHT: u32 = 250;

/// The optical depth of the thickest cirrus: enough for its fibres to show white, and the blue
/// through them.
const HIGH_ICE: f64 = 0.45;

/// The sky of every outdoor scene. Its heaps and banks are drawn from the weather that the scene
/// publishes, over a flat condensation level and under a sheet of high ice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpenSky {
    /// Which clouds there are and where.
    pub seed: u32,
    /// How far every cloud base is raised, in metres, for land that is itself high.
    pub raised: f64,
}

impl Default for OpenSky {
    fn default() -> Self {
        Self {
            seed: 39,
            raised: 0.0,
        }
    }
}

impl OpenSky {
    /// The kind of weather whose deck brings a storm.
    pub const STORM: f64 = 0.0;
    /// The kind of weather that is one closed deck.
    pub const OVERCAST: f64 = 0.333;
    /// The kind of weather whose heaps meet in banks.
    pub const BANKS: f64 = 0.667;
    /// The kind of weather of separate heaps.
    pub const HEAPS: f64 = 1.0;

    /// The height of the lowest base of any kind over land that is not raised, in metres.
    pub const LOWEST_BASE: f64 = 750.0;

    /// The kinds of cloud, from a storm's deck to separate heaps.
    fn kinds(self) -> Vec<Type> {
        // A called-up thunderhead rises as far as the depth of banks and heaps, and they take seven
        // tenths of it at the most. A deeper sky would not fit in the 128 MiB that every device binds.
        const HEAPED: [f64; 2] = [600.0, 4350.0];
        [
            (
                Self::LOWEST_BASE,
                [2500.0, 3000.0],
                0.001_2,
                0.000_012,
                1.0,
                [0.65, 0.19],
            ),
            (
                950.0,
                [465.0, 680.0],
                0.000_35,
                0.000_010,
                1.0,
                [0.65, 0.19],
            ),
            (1150.0, HEAPED, 0.000_335, 0.000_011, 0.0, [0.45, 0.33]),
            (1200.0, HEAPED, 0.000_32, 0.000_012, 0.0, [0.25, 0.47]),
        ]
        .into_iter()
        .map(
            |(base, depth, liquid_water, droplet_radius, deck, profile)| Type {
                base: base + self.raised,
                depth,
                liquid_water,
                droplet_radius,
                deck,
                profile,
            },
        )
        .collect()
    }

    /// Everything that the clouds and their shade are made from.
    #[must_use]
    pub fn config(self) -> ShadeConfig {
        ShadeConfig {
            seed: self.seed,
            model: Profile {
                pitch: 3200.0,
                puff_fade: 300.0,
                puff_erosion: 0.78,
                period: 1800.0,
                detail_mean: 0.5,
                erosion: 0.61,
            },
            types: self.kinds(),
            weather: WeatherProfile {
                size: 128,
                texels: vec![160.0, 480.0, 1200.0, 3200.0],
                maximum_age: 4.0,
            },
            volume: WeatherVolumeProfile {
                size: 192,
                // Distant banks read coarse levels out to the horizon, finer in height than across
                // because the ground sees them edge-on.
                coarse: [
                    ([100.0, 50.0], 60),
                    ([200.0, 100.0], 60),
                    ([400.0, 200.0], 60),
                    ([800.0, 400.0], 60),
                    ([1600.0, 800.0], 38),
                ]
                .map(|(voxel, side)| CoarseLevel { voxel, side })
                .to_vec(),
                coarse_slots: 36_864,
                ..WeatherVolumeProfile::default()
            },
            sun: SunProfile {
                size: 96,
                levels: [(100.0, 96, 1.5), (300.0, 112, 3.0), (1200.0, 112, 6.0)].map(
                    |(texel, slices, maximum_age)| SunLevel {
                        texel,
                        slices,
                        maximum_age,
                    },
                ),
                ground_size: 1024,
                lowest_elevation: 2.0_f64.to_radians(),
                border_fraction: 0.1,
            },
        }
    }

    /// How finely the clouds are drawn. The layer takes the size of the picture it is prepared for.
    #[must_use]
    pub fn sky() -> SkyProfile {
        SkyProfile {
            extent: [2, 2],
            step: 42.0,
            light_samples: 0,
            refresh_stride: 2,
        }
    }

    /// The clouds of this sky, with their light and the shade that they cast.
    /// # Errors
    /// Refuses a seed or a height that the cloud model does not take.
    pub fn shade(self) -> Result<Shade, Error> {
        Self::dressed(self.config(), Some(Self::sky()))
    }

    /// The clouds of this sky over ground weather, such as mist or a fog bank.
    /// # Errors
    /// Refuses a seed or a height that the cloud model does not take.
    pub fn shade_over(self, ground: GroundConfig) -> Result<Shade, Error> {
        let sky = Self::sky_over_ground(Self::sky());
        Ok(Self::dressed(self.config(), Some(sky))?.with_ground(ground))
    }

    /// Ground weather leaves no room for the light cache, so the clouds above it are lit by samples.
    #[must_use]
    pub fn sky_over_ground(sky: SkyProfile) -> SkyProfile {
        SkyProfile {
            light_samples: 3,
            ..sky
        }
    }

    /// Clouds of these settings with the look of every open sky: their form, their light and the
    /// ice above them. With no `sky` they are not seen, and only shade the ground.
    /// # Errors
    /// Refuses settings that the cloud model does not take.
    pub fn dressed(config: ShadeConfig, sky: Option<SkyProfile>) -> Result<Shade, Error> {
        let shade = Shade::new(config)?.with_heaped_form(HeapedForm::Plumes);
        let Some(sky) = sky else {
            return Ok(shade);
        };
        Ok(shade
            .with_sky_following_extent(sky)?
            .with_local_light_refresh(LIGHT_FILL, LIGHT_SECONDS)?
            .with_lengthening_steps(STEPS_TO_DOUBLE)?
            .with_sunlight(SUNLIGHT)?
            .with_governed_refresh()?
            .with_shared_light()
            .with_high_ice(HIGH_ICE))
    }
}
