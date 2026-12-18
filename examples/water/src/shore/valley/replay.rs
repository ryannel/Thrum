//! Independent comparison controls for the same two production walks.
use super::{Bands, Reach};
use crate::shore::{Site, SurveyScene, bed, from_map};
use std::error::Error;

/// Water drawing policy. Only the replay uses raster depth.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Surface {
    /// Keep land and the weather surface, but omit the water contribution.
    Off,
    /// Use the ordinary walked surface.
    #[default]
    Live,
    /// Keep all fields and bindings. Bypass the iterative river intersection.
    Raster,
    /// Retain the full precull rectangle to measure chart compaction.
    Rectangle,
}

/// Independent Shade layers. Air and the astronomical Sun remain in every arm.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Weather {
    /// Omit Shade entirely.
    Clear,
    /// Upper cloud with no Ground.
    Upper,
    /// Drifting Ground at zero upper coverage.
    Ground,
    /// Both layers.
    #[default]
    Both,
}

/// Which workload is presented over the fixed survey.
#[derive(Clone, Copy, Debug, Default)]
pub struct Arm {
    /// The presented water surface.
    pub surface: Surface,
    /// Current registration and two chop gains.
    pub bands: Bands,
    /// Enlarge the chart's dry margin without changing its wet support.
    pub wide: bool,
    /// Weather layers to draw.
    pub weather: Weather,
    /// Override only the stride of the visible cloud trace.
    pub stride: Option<u32>,
    /// Measure submitted river work outside of the timing comparisons.
    pub count_work: bool,
}

/// Handles for submission receipts. Timed runs omit the fragment observer.
pub struct Replay {
    /// The same terrain, scene, map and control panel as the walk.
    pub scene: SurveyScene,
    /// The contributed weather products, if requested.
    pub weather: Option<thrum_clouds::WeatherInput>,
    /// Independently observed fixed-tick weather publication.
    pub publication: crate::clouds::Publication,
}

impl Arm {
    /// Prepare the entire walk before warmup.
    ///
    /// # Errors
    /// Invalid weather settings, survey or display resources.
    pub fn build(self, reach: Reach) -> Result<Replay, Box<dyn Error>> {
        let site = Site::Valley(reach);
        let (map, rating) = bed::prepare_chart(site, None, None, self.bands, self.wide)
            .map_err(|e| format!("{e:?}"))?;
        let mut scene =
            from_map(site, true, map, rating, self.surface, self.count_work, None)?.survey;
        let publication = crate::clouds::Publication::default();
        let weather = if self.weather == Weather::Clear {
            None
        } else {
            let query = if self.weather == Weather::Ground {
                "?clouds=sea-fog"
            } else {
                "?clouds=broken"
            };
            let sky =
                crate::clouds::Selection::from_query(query).ok_or("invalid valley weather")?;
            let mist = self.weather != Weather::Upper;
            let (game, weather) = sky.over_valley(
                scene.game,
                &scene.map,
                mist,
                self.stride,
                Some(publication.clone()),
            )?;
            scene.game = game;
            Some(weather)
        };
        Ok(Replay {
            scene,
            weather,
            publication,
        })
    }
}
