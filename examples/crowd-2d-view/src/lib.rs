//! Public sprite scene for the retained Crowd replay.
#[cfg(target_arch = "wasm32")]
mod browser;
pub mod proof;
mod scene;
mod world;

use std::{sync::Arc, time::Duration};

use thrum_app::{Edits, Game, GameError, Gpu, Prepared};
use thrum_controls::Controls;
use thrum_core::sim::PublicationPage;
use thrum_render::runtime::{FrameConfig, FrameHost, FrameWorld, SpriteSceneRequests};

pub use scene::{Arm, CrowdScene};
pub use world::CrowdWorld;

/// Prepare the ordinary Crowd renderer for any world that publishes Crowd tick pages.
///
/// # Errors
/// Returns a renderer preparation failure.
pub async fn prepare_crowd<W: FrameWorld<Page = Arc<PublicationPage>>>(
    gpu: Gpu<'_>,
    world: W,
    count: u32,
    close: bool,
    band: f64,
) -> Result<FrameHost<W, CrowdScene>, GameError> {
    prepare_crowd_scene(gpu, world, CrowdScene::new(close), count, band, None).await
}

/// Prepare the ordinary Crowd sprite configuration with a decorated scene source.
///
/// # Errors
/// Returns a renderer preparation failure.
pub async fn prepare_crowd_scene<W, S>(
    gpu: Gpu<'_>,
    world: W,
    source: S,
    count: u32,
    band: f64,
    contribution: Option<Box<dyn thrum_render::contribution::SceneContribution>>,
) -> Result<FrameHost<W, S>, GameError>
where
    W: FrameWorld<Page = Arc<PublicationPage>>,
    S: thrum_render::runtime::SceneSource<W::Page>,
{
    // Boxed so a caller that embeds the Crowd in a larger scene awaits a small future.
    Box::pin(prepare_configured(
        gpu,
        world,
        source,
        scene::configuration(count, band),
        contribution,
    ))
    .await
}

async fn prepare_configured<W, S>(
    gpu: Gpu<'_>,
    world: W,
    source: S,
    sprites: thrum_render::sprite::SpriteScene,
    contribution: Option<Box<dyn thrum_render::contribution::SceneContribution>>,
) -> Result<FrameHost<W, S>, GameError>
where
    W: FrameWorld<Page = Arc<PublicationPage>>,
    S: thrum_render::runtime::SceneSource<W::Page>,
{
    let config = FrameConfig {
        render_extent: gpu.surface.extent,
        surface: Some(gpu.surface),
    };
    let mut host = FrameHost::new_2d_preparing(
        gpu.capabilities,
        gpu.queue,
        config,
        world,
        source,
        sprites,
        SpriteSceneRequests::default(),
    )
    .await?;
    if let Some(contribution) = contribution {
        host.set_scene_contribution(contribution)?;
    }
    host.finish_preparation();
    Ok(host)
}

/// How the replay's ticks meet its pictures.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Steps {
    /// The fixed clock decides.
    Clock,
    /// One whole tick for each picture.
    Exact,
    /// One whole tick for every second picture.
    TwoPicturesPerTick,
}

/// Replay renderer using the same rule package on every target.
pub struct CrowdView {
    controls: Controls,
    count: u32,
    close: bool,
    steps: Steps,
    timed: bool,
    band: f64,
    arm: Arm,
}

impl CrowdView {
    /// A replay at the given body count, optionally following the first player.
    ///
    /// # Errors
    /// Counts outside the rule package's supported range are refused.
    pub fn new(count: u32, close: bool) -> Result<Self, GameError> {
        if !(4..=10_000).contains(&count) {
            return Err(GameError::InvalidScene(
                "Crowd requires 4 to 10,000 bodies".into(),
            ));
        }
        Ok(Self {
            controls: Controls::new(),
            count,
            close,
            steps: Steps::Clock,
            timed: false,
            band: scene::ORDER_BAND,
            arm: Arm::Plain,
        })
    }

    /// Drive a whole committed tick per callback for endpoint and cost records.
    #[must_use]
    pub fn exact_steps(mut self) -> Self {
        if self.steps == Steps::Clock {
            self.steps = Steps::Exact;
        }
        self
    }

    /// Draw one arm of the sprite essentials' cost record.
    #[must_use]
    pub fn with_arm(mut self, arm: Arm) -> Self {
        self.arm = arm;
        self
    }

    /// Drive whole ticks as `exact_steps` does, drawing a picture that carries
    /// each new tick and one between ticks, as a 120 Hz display shows the 60 Hz replay.
    #[must_use]
    pub fn two_pictures_per_tick(mut self) -> Self {
        self.steps = Steps::TwoPicturesPerTick;
        self
    }

    /// Request the renderer's timestamp queries for a cost record.
    #[must_use]
    pub fn with_timing(mut self, enabled: bool) -> Self {
        self.timed = enabled;
        self
    }

    /// Select the ordering band for the band comparison.
    #[must_use]
    pub fn with_band(mut self, band: f64) -> Self {
        self.band = band;
        self
    }
}

/// This replay has no presentation controls to transfer between owners.
#[derive(Clone, Copy, Default)]
pub struct NoEdits;

impl Edits for NoEdits {
    fn merge(self, _newer: Self) -> Self {
        self
    }

    fn is_empty(&self) -> bool {
        true
    }
}

impl Game for CrowdView {
    #[cfg(target_os = "macos")]
    fn mac_scene_kind(&self) -> thrum_render::runtime::SceneKind {
        thrum_render::runtime::SceneKind::TwoD
    }

    type World = CrowdWorld;
    type Scene = CrowdScene;
    type Edits = NoEdits;
    type Readback = ();

    #[cfg(target_os = "macos")]
    fn inline_world(
        world: &mut CrowdWorld,
    ) -> Option<&mut dyn thrum_app::InlineWorld<Page = <CrowdWorld as FrameWorld>::Page>> {
        Some(world)
    }

    async fn prepare<'a>(
        &'a mut self,
        gpu: Gpu<'a>,
        _world_advanced: Box<dyn Fn() + Send>,
    ) -> Result<Prepared<CrowdWorld, CrowdScene>, GameError> {
        let mut world = CrowdWorld::new(self.count, self.steps != Steps::Clock);
        if self.steps == Steps::TwoPicturesPerTick {
            world = world.two_pictures_per_tick();
        }
        let source = CrowdScene::new(self.close).with_arm(self.arm, self.count);
        let sprites = scene::arm_configuration(self.count, self.band, self.arm);
        let mut host = prepare_configured(gpu, world, source, sprites, None).await?;
        host.set_timing_requested(self.timed);
        Ok(Prepared::inline(host))
    }

    fn supports_edr(&self) -> bool {
        true
    }

    fn controls(&self) -> &Controls {
        &self.controls
    }

    fn controls_mut(&mut self) -> &mut Controls {
        &mut self.controls
    }

    fn take_edits(&mut self) -> (NoEdits, Option<bool>) {
        (NoEdits, None)
    }

    fn replay(&self) -> NoEdits {
        NoEdits
    }

    fn apply(_: &mut FrameHost<CrowdWorld, CrowdScene>, _: NoEdits) -> Result<(), GameError> {
        Ok(())
    }

    fn readback(_: &FrameHost<CrowdWorld, CrowdScene>) {}

    fn observe(&mut self, (): ()) {}
}

impl thrum_app::InlineWorld for CrowdWorld {
    fn pause(&mut self) -> Result<(), GameError> {
        self.pause_clock();
        Ok(())
    }

    fn resume(&mut self, now: Duration) -> Result<(), GameError> {
        self.resume_clock(now)
            .map_err(|error| GameError::Rejected(error.to_string()))
    }
}
