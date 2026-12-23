//! The proving ground's walks for paired timing: the forest walk, the valley route and the exit
//! route, each prepared once and then placed frame by frame. `examples/paired_walks.rs` answers
//! the exchange with them.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use thrum_asset_gpu::{CookedStats, Drawn, await_drawn_on_surface};
use thrum_render::{
    capabilities::DeviceCapabilities,
    contribution::SceneContribution,
    runtime::{FrameConfig, FrameHost, SurfaceOutput},
};

use crate::{CameraRoute, GameHost as _, GameScene, GameWorld};

/// The proving ground's host.
pub type Host = FrameHost<GameWorld, GameScene>;

const TICKS_PER_SECOND: f64 = 60.0;
/// The forest walk's Sun, as `scripts/prove_vegetation_walk.py` sets it.
const FOREST_HOUR: f32 = 15.8;
/// Ticks the forest world runs before the walk starts.
const FOREST_ORIGIN: u64 = 60;

/// Why a walk could not be prepared or placed.
#[derive(Debug, PartialEq, Eq)]
pub enum WalkError {
    /// The launch selects another scene than this one, which the walk needs.
    Scene(&'static str),
    /// The scene has no cooked content or no camera to walk with.
    Content(&'static str),
    /// The game refused a setting, its content or a camera, in its own words.
    Game(String),
}

impl std::fmt::Display for WalkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Scene(name) => write!(f, "the walk needs THRUM_SCENE={name}"),
            Self::Content(what) => write!(f, "the walk needs {what}"),
            Self::Game(error) => f.write_str(error),
        }
    }
}

impl std::error::Error for WalkError {}

impl From<String> for WalkError {
    fn from(error: String) -> Self {
        Self::Game(error)
    }
}

/// A walk by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Walk {
    /// VEGETATION WP20's 25 seconds along the bank.
    Forest,
    /// `routes/moving-v1.json`.
    Valley,
    /// `routes/exit-flythrough.json`.
    Exit,
}

impl Walk {
    /// The walk called `name`, if this program draws it.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "forest" => Some(Self::Forest),
            "valley" => Some(Self::Valley),
            "exit" => Some(Self::Exit),
            _ => None,
        }
    }

    fn scene(self) -> &'static str {
        match self {
            Self::Forest => "vegetation",
            Self::Valley => "valley",
            Self::Exit => "exit",
        }
    }

    fn route(self) -> Option<&'static str> {
        match self {
            Self::Forest => None,
            Self::Valley => Some(include_str!("../routes/moving-v1.json")),
            Self::Exit => Some(include_str!("../routes/exit-flythrough.json")),
        }
    }

    /// Ticks from one timed frame to the next. The world runs every tick between.
    fn stride(self) -> u64 {
        match self {
            Self::Valley => 2,
            Self::Forest | Self::Exit => 6,
        }
    }
}

/// A walk ready to be drawn from its first frame.
pub struct Prepared {
    /// The host, whose next tick is the first of the settling frames.
    pub host: Host,
    /// Frames on the walk.
    pub frames: u32,
    walk: Walk,
    origin: u64,
    route: Option<CameraRoute>,
    stats: Arc<Mutex<CookedStats>>,
}

/// Load a walk and everything it draws. The launch variables choose the store and the settings,
/// as they do for the game; `beside` is drawn with the scene.
///
/// # Errors
/// A launch that selects another scene, or content that does not draw.
pub async fn prepare(
    walk: Walk,
    sun_hour: Option<f32>,
    device: (&wgpu::Device, &wgpu::Queue, &DeviceCapabilities),
    config: FrameConfig,
    surface: &SurfaceOutput<'_>,
    beside: Option<Box<dyn SceneContribution>>,
) -> Result<Prepared, WalkError> {
    let selected = crate::content::launch_value("THRUM_SCENE");
    if selected.as_deref() != Ok(walk.scene()) {
        return Err(WalkError::Scene(walk.scene()));
    }
    let route = walk
        .route()
        .map(|text| at_hour(text, sun_hour))
        .transpose()?;
    let mut setup = crate::content::selected_setup_with_route(route.as_deref())?;
    if let Some(route) = &route {
        setup.route_overlay = CameraRoute::declared(route)?.1;
    }
    let (device, queue, capabilities) = device;
    let mut host = setup.prepare(device, queue, capabilities, config).await?;
    host.source_mut().alongside = beside;
    let stats =
        crate::attach_cooked_scene(&mut host)?.ok_or(WalkError::Content("a cooked scene"))?;
    host.world_mut().pause()?;
    await_drawn_on_surface(&mut host, &stats, Drawn::Generation(1), surface)
        .map_err(|error| error.to_string())?;
    host.world_mut().resume(Duration::ZERO)?;
    let route = if let Some(text) = route {
        let camera = host
            .scene_camera()
            .ok_or(WalkError::Content("a scene camera"))?;
        let hz = thrum_core::ClockConfig::default().tick_hz.get();
        let route = CameraRoute::parse_long_capture(&text, camera, hz)
            .map_err(|error| error.to_string())?;
        Some(route)
    } else {
        crate::host::set_time_of_day(&mut host, sun_hour.unwrap_or(FOREST_HOUR) / 24.0)?;
        crate::host::hold_capture_sun(&mut host);
        None
    };
    let (origin, ticks) = route.as_ref().map_or_else(
        || {
            (
                FOREST_ORIGIN,
                whole_ticks(crate::vegetation::walk::ROUTE_SECONDS),
            )
        },
        |route| {
            (
                route.origin_tick,
                route.keys.last().map_or(0, |key| key.tick),
            )
        },
    );
    let mut prepared = Prepared {
        frames: u32::try_from(ticks / walk.stride() + 1).map_err(|error| error.to_string())?,
        host,
        walk,
        origin,
        route,
        stats,
    };
    prepared.place(prepared.origin)?;
    Ok(prepared)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a walk's seconds are positive and short"
)]
fn whole_ticks(seconds: f64) -> u64 {
    (seconds * TICKS_PER_SECOND) as u64
}

/// The route file with its Sun at `hour`.
fn at_hour(text: &str, hour: Option<f32>) -> Result<String, String> {
    let Some(hour) = hour else {
        return Ok(text.to_owned());
    };
    let mut file: serde_json::Value =
        serde_json::from_str(text).map_err(|error| error.to_string())?;
    file["start"]["solar_hours"] = hour.into();
    Ok(file.to_string())
}

impl Prepared {
    /// Give the frames drawn before a route starts the hour the route starts at. Call it after
    /// running the ticks before them, because the day goes on through those.
    ///
    /// # Errors
    /// An hour the game refuses.
    pub fn settle_sun(&mut self) -> Result<(), WalkError> {
        if let Some(route) = &self.route {
            crate::host::set_time_of_day(&mut self.host, route.solar_hours / 24.0)?;
        }
        Ok(())
    }

    /// The tick that shows `frame`.
    #[must_use]
    pub fn tick(&self, frame: u32) -> u64 {
        self.origin + u64::from(frame) * self.walk.stride()
    }

    /// Put the camera where the walk has it at `tick`, before running the ticks that lead to it.
    /// A route takes over the camera at its own origin and needs no placing after that.
    ///
    /// # Errors
    /// A camera or route the scene refuses.
    pub fn place(&mut self, tick: u64) -> Result<(), WalkError> {
        if self.walk != Walk::Forest {
            if self.host.world().tick() + 1 == self.origin
                && let Some(route) = self.route.take()
            {
                self.host.set_camera_route(route)?;
            }
            return Ok(());
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "a walk lasts a few thousand ticks"
        )]
        let seconds = tick.saturating_sub(self.origin) as f64 / TICKS_PER_SECOND;
        let (eye, pitch, yaw) = crate::vegetation::walk::route(seconds);
        crate::host::set_haze_eye(&mut self.host, eye, false)?;
        self.host.set_camera_pitch(pitch)?;
        Ok(self.host.set_camera_yaw(yaw)?)
    }

    /// Eye, pitch and yaw of the frame just drawn at `tick` and `alpha`.
    #[must_use]
    pub fn pose(&self, tick: u64, alpha: f32) -> Vec<f64> {
        let (eye, pitch, yaw) = self.host.route_pose(tick, alpha).map_or_else(
            || {
                let [pitch, yaw] = self.host.camera_orientation();
                let eye = self
                    .host
                    .scene_camera()
                    .map_or([0.0; 3], crate::SceneCamera::eye);
                (eye, pitch, yaw)
            },
            |pose| (pose.eye, pose.pitch, pose.yaw),
        );
        eye.into_iter().chain([pitch, yaw]).map(f64::from).collect()
    }

    /// The Sun's hour at the last committed tick.
    #[must_use]
    pub fn sun_hour(&self) -> f32 {
        self.host.time_of_day() * 24.0
    }

    /// Draw calls of the cooked scene in the last submitted frame, by view.
    #[must_use]
    pub fn draw_calls(&self) -> BTreeMap<String, u64> {
        let Ok(stats) = self.stats.lock() else {
            return BTreeMap::new();
        };
        let mut counts = vec![(
            "main",
            stats.indexed_direct_draws + stats.indexed_indirect_draws + stats.mesh_stage_draws,
        )];
        if let Some(plants) = &stats.foliage_draws {
            counts.push(("plants", plants.forward + plants.impostor_draws));
            counts.push(("plant shadows", plants.sun));
            counts.push((
                "plant mirrors",
                plants
                    .secondary_views
                    .iter()
                    .map(|view| view.geometry_draws + view.impostor_draws)
                    .sum(),
            ));
        }
        counts
            .into_iter()
            .map(|(name, count)| (name.to_owned(), count as u64))
            .collect()
    }
}
