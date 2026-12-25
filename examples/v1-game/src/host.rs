//! V1 scene/rules facade over the engine-owned bounded frame runtime.

use crate::{
    camera::{CameraRoute, SceneCamera},
    environment::DayCycle,
    scene::{GameContent, RouteOverlay},
};
use runtime::FrameConfig;
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(any(feature = "proving", target_os = "macos", target_arch = "wasm32", test))]
use thrum_render::synthetic::DisplayOverlay;
use thrum_render::{
    capabilities::DeviceCapabilities,
    runtime,
    synthetic::{CullMode, SunShadowMethod},
};

#[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
pub(crate) mod haze_capture;

pub(crate) mod scene_source;
mod world;
pub use scene_source::GameScene;
#[cfg(feature = "proving")]
pub use scene_source::field_in_view_share;
pub use world::GameWorld;
use world::{WorldDriver, WorldPort};
#[cfg(target_arch = "wasm32")]
pub(crate) mod web;
#[cfg(not(target_arch = "wasm32"))]
mod world_thread;
#[cfg(not(target_arch = "wasm32"))]
use world_thread::WorldClient;
#[cfg(not(target_arch = "wasm32"))]
pub use world_thread::WorldControls;

#[cfg(feature = "proving")]
const PROVING_WET_GROUND_WGSL: &str = r"
fn wet_material(
    position: vec3<f32>,
    normal: vec3<f32>,
    base: vec3<f32>,
    roughness: f32,
    metalness: f32,
) -> vec4<f32> {
    let params = textureLoad(wetness_field, vec2<i32>(0, 0), 0);
    let upward = smoothstep(0.65, 0.92, normal.y) * (1.0 - metalness);
    let wet_base = mix(base, base * params.y, upward);
    let wet_rough = mix(roughness, min(roughness, params.x), upward);
    return vec4<f32>(wet_base, wet_rough);
}
";

/// Content and camera culling chosen when the host is prepared.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MeshRowSource {
    /// Meshes authored directly in game code.
    #[default]
    Code,
    /// Named mesh products participating in cooked publications.
    Cooked,
}

impl From<bool> for MeshRowSource {
    fn from(cooked: bool) -> Self {
        if cooked { Self::Cooked } else { Self::Code }
    }
}

/// Visual selection for the exit scene's entity population.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg(feature = "proving")]
pub enum ExitEntities {
    /// Draw the populated scene.
    #[default]
    Draw,
    /// Diagnostic comparison with the same store and no drawn entities.
    Omit,
}

/// Reconstruction modes available to the proving ground, including the reference.
#[cfg(feature = "proving")]
pub use thrum_render::synthetic::Reconstruction as GameReconstruction;

/// Reconstruction modes available to the game.
#[cfg(not(feature = "proving"))]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GameReconstruction {
    /// Spatial output with no temporal history.
    #[default]
    Off,
    /// Portable temporal reconstruction.
    Taau,
    /// Apple temporal reconstruction with a portable twin.
    MetalFx,
}

/// Content and camera culling chosen when the host is prepared.
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent opt-in presentation selections"
)]
pub struct GameSetup {
    /// Whole-number output scale of the panel card, when selected.
    #[cfg(feature = "proving")]
    pub interface_scale: Option<u8>,
    /// Use the empty or measured paint list in place of the panel card.
    #[cfg(feature = "proving")]
    pub interface_rows: Option<u32>,
    /// Select a cooked-font card in the interface scene.
    #[cfg(feature = "proving")]
    pub interface_text: Option<crate::InterfaceText>,
    /// Select the sprite test card at this integer output scale.
    #[cfg(feature = "proving")]
    pub sprite_scale: Option<u16>,
    /// If selected with sprites, map this many simulated entities instead of the card.
    #[cfg(feature = "proving")]
    pub sprite_rows: Option<u32>,
    /// Use a sprite scene authored for sampling inspection.
    #[cfg(feature = "proving")]
    pub sprite_probe: Option<crate::SpriteProbe>,
    /// Valley entity meshes follow cooked publications instead of code-authored props.
    pub cooked_mesh_rows: MeshRowSource,
    /// Opt-in CPU Weather and GPU Shade, with no cloud layer. Off by default.
    pub clouds: crate::CloudSelection,
    /// Opt-in CPU forest day/weather authority for wildlife without adding GPU cloud passes.
    pub forest_fauna_day: bool,
    /// Opt into a shower and a hollows patch in the populated valley.
    pub rain: crate::RainSelection,
    /// Initial authoritative weather controls; ignored when clouds are off.
    pub cloud_weather: thrum_cloud_model::Parameters,
    /// Weather seconds at tick zero for reproducible inspection takes.
    #[cfg(feature = "proving")]
    pub cloud_initial_time: f64,
    /// Optional tick-driven sequence for the selected weather.
    #[cfg(feature = "proving")]
    pub cloud_sequence: crate::clouds::WeatherSequence,
    /// Admit portable temporal reconstruction at native scale.
    pub reconstruction: GameReconstruction,
    /// Initial display diagnostic; TemporalInputs also prepares stored reconstruction inputs.
    #[cfg(feature = "proving")]
    pub display_overlay: DisplayOverlay,
    /// Prepare the forest valley’s sunset aerial perspective.
    pub forest_air: bool,
    /// Main view's Sun shadow method.
    pub sun_shadow_method: SunShadowMethod,
    /// Optional Sun cascade count and coarsest radius in metres.
    pub sun_shadow_profile: Option<(u32, f32)>,
    /// Prepare soft visibility for the traced Sun.
    pub sun_penumbra: bool,
    /// Opt-in geometry for Sun shadow captures in the exit scene.
    #[cfg(feature = "proving")]
    pub sun_proof_geometry: crate::SunProofGeometry,
    /// Trace hard shadows from the main view's local lights.
    pub lamp_shadows: bool,
    /// Ambient occlusion requested during scene preparation.
    pub ambient_occlusion: thrum_render::capabilities::AmbientOcclusionRequest,
    /// LIGHTING: global illumination requested during scene preparation. Off by default.
    pub global_illumination: thrum_render::capabilities::GlobalIlluminationRequest,
    /// POST-PROCESS: camera chain stages requested during scene preparation. Off by default.
    pub camera_chain: thrum_render::capabilities::CameraChainRequest,
    /// POST-PROCESS: per-view camera effects values. All off by default.
    pub camera_effects: thrum_render::capabilities::CameraEffects,
    /// LIGHTING: reflections requested during scene preparation. Off by default.
    pub reflections: thrum_render::capabilities::ReflectionsRequest,
    /// LIGHTING WP4 proving launch: wet upward-facing valley ground through the renderer's
    /// existing `WetnessProvider`. Off by default.
    #[cfg(feature = "proving")]
    pub wet_ground: bool,
    /// Opt-in analytic Sun-path optical depth, a diagnostic cloud-shade stand-in.
    #[cfg(feature = "proving")]
    pub diagnostic_clouds: bool,
    /// The diagnostic view volume's clear-air aerosol. Absent in ordinary scenes.
    #[cfg(feature = "proving")]
    pub haze: Option<thrum_render::atmosphere::Aerosol>,
    /// Opt-in analytic test bank stand-in for weather-provided fog.
    #[cfg(feature = "proving")]
    pub test_bank: bool,
    /// The grid or the dense flythrough field.
    pub content: GameContent,
    /// Draw the exit terrain and sample objects with its entity population suppressed.
    #[cfg(feature = "proving")]
    pub exit_entities: ExitEntities,
    /// How the camera's opaque draw is culled; Direct draws every instance.
    pub camera_culling: CullMode,
    /// Prepare the authored valley's star field. Ignored for the flythrough field.
    pub valley_stars: bool,
    /// Reseed the moving-route proof overlay (11 static grid slots at valley metres,
    /// one mirrored basis and one retuned local light). Grid content only; off by default.
    #[cfg(feature = "proving")]
    pub route_overlay: RouteOverlay,
    /// Narrow two overlay props for the realtime render-scale witness.
    #[cfg(feature = "proving")]
    pub route_scale_props: bool,
    /// Draw the flythrough field's props as a rock, a column and a spruce,
    /// some mirrored, instead of boxes. Also selects meshes for valley entities. Occlusion uses
    /// the same mesh buckets with a class-matched depth prepass.
    pub field_meshes: bool,
    /// Commit every due tick in one inline drive up to the clock's per-call cap,
    /// clearing the real-time tick-work slice for synthetic fixed-step capture.
    pub fixed_capture: bool,
}

impl GameSetup {
    pub(crate) fn route_overlay(&self) -> RouteOverlay {
        #[cfg(feature = "proving")]
        {
            self.route_overlay
        }
        #[cfg(not(feature = "proving"))]
        {
            let _ = self;
            RouteOverlay::Off
        }
    }
}

impl Default for GameSetup {
    fn default() -> Self {
        Self {
            #[cfg(feature = "proving")]
            interface_scale: None,
            #[cfg(feature = "proving")]
            interface_rows: None,
            #[cfg(feature = "proving")]
            interface_text: None,
            #[cfg(feature = "proving")]
            sprite_scale: None,
            #[cfg(feature = "proving")]
            sprite_rows: None,
            #[cfg(feature = "proving")]
            sprite_probe: None,
            cooked_mesh_rows: MeshRowSource::Code,
            clouds: crate::CloudSelection::Off,
            forest_fauna_day: false,
            rain: crate::RainSelection::Off,
            cloud_weather: crate::clouds::initial_state().parameters(),
            #[cfg(feature = "proving")]
            cloud_initial_time: 0.0,
            #[cfg(feature = "proving")]
            cloud_sequence: crate::clouds::WeatherSequence::Held,
            reconstruction: GameReconstruction::Off,
            #[cfg(feature = "proving")]
            display_overlay: DisplayOverlay::Off,
            forest_air: false,
            sun_shadow_method: SunShadowMethod::Maps,
            sun_shadow_profile: None,
            sun_penumbra: false,
            #[cfg(feature = "proving")]
            sun_proof_geometry: crate::SunProofGeometry::Off,
            lamp_shadows: false,
            ambient_occlusion: thrum_render::capabilities::AmbientOcclusionRequest::Off,
            global_illumination: thrum_render::capabilities::GlobalIlluminationRequest::Off,
            camera_chain: thrum_render::capabilities::CameraChainRequest::NONE,
            camera_effects: thrum_render::capabilities::CameraEffects::default(),
            reflections: thrum_render::capabilities::ReflectionsRequest::Off,
            #[cfg(feature = "proving")]
            wet_ground: false,
            #[cfg(feature = "proving")]
            diagnostic_clouds: false,
            #[cfg(feature = "proving")]
            haze: None,
            #[cfg(feature = "proving")]
            test_bank: false,
            content: GameContent::Grid,
            #[cfg(feature = "proving")]
            exit_entities: ExitEntities::Draw,
            camera_culling: CullMode::Direct,
            valley_stars: false,
            #[cfg(feature = "proving")]
            route_overlay: RouteOverlay::Off,
            #[cfg(feature = "proving")]
            route_scale_props: false,
            field_meshes: false,
            fixed_capture: false,
        }
    }
}

#[cfg(feature = "proving")]
pub(crate) fn haze_selection(
    value: Option<&str>,
) -> Result<Option<thrum_render::atmosphere::Aerosol>, String> {
    use thrum_render::atmosphere::Aerosol;
    let Some(value) = value else {
        return Ok(None);
    };
    if value == scene_source::test_bank::SELECTION {
        return Ok(Some(Aerosol::default()));
    }
    if value == "default" {
        return Ok(Some(Aerosol::default()));
    }
    let (range, kind) = value
        .split_once(',')
        .ok_or("haze takes visual range in km and Ångström exponent")?;
    let range = range.parse::<f32>().map_err(|error| error.to_string())?;
    let kind = kind.parse::<f32>().map_err(|error| error.to_string())?;
    if !(3.0..=300.0).contains(&range) {
        return Err("haze visual range must be within 3–300 km".to_owned());
    }
    let aerosol = thrum_cloud_model::aerosol_extinction(f64::from(range) * 1000.0, 11.6e-6)
        .map_err(|error| format!("haze extinction: {error:?}"))?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the admitted visual range has a bounded f32 GPU extinction"
    )]
    let aerosol = aerosol as f32;
    Aerosol::new(aerosol, kind)
        .map(Some)
        .map_err(|error| format!("haze profile: {error:?}"))
}

impl GameSetup {
    /// Valley entities use conservative Frustum; promotion to Occlusion requires
    /// two paired moving-route runs winning both behind cover and in the open.
    pub fn valley_default_culling() -> CullMode {
        CullMode::Frustum
    }

    /// Two paired 1080p runs favour Occlusion on mixed meshes in cover and open
    /// views (CULLING's M2 record, .orchestrate/evidence/CULLING/M2.md). The cube field retains Frustum.
    #[cfg(feature = "proving")]
    pub(crate) fn field_default_culling(meshes: bool) -> CullMode {
        if meshes {
            CullMode::Occlusion
        } else {
            CullMode::Frustum
        }
    }
}

/// Prepared V1 game held by the engine's frame host, whose world clock and frame executor belong
/// to the engine.
pub(crate) type Runtime = runtime::FrameHost<GameWorld, GameScene>;

impl GameSetup {
    /// Prepare the selected content on the engine's frame host, from the platform's capability
    /// record.
    /// # Errors
    /// Refuses a mismatched device or game/engine preparation failure.
    pub async fn prepare(
        self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        capabilities: &DeviceCapabilities,
        config: FrameConfig,
    ) -> Result<Runtime, String> {
        let mut host = self
            .prepare_startup(device, queue, capabilities, config, None)
            .await?;
        host.finish_preparation();
        Ok(host)
    }

    pub(crate) async fn prepare_startup(
        self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        capabilities: &DeviceCapabilities,
        config: FrameConfig,
        shapes: Option<crate::PlacedSky>,
    ) -> Result<Runtime, String> {
        #[cfg(all(feature = "proving", not(target_arch = "wasm32")))]
        let sheet_source = if self.sprite_scale.is_some() {
            let store = if self.interface_text.is_some() {
                "THRUM_FONT_STORE"
            } else {
                "THRUM_SPRITE_SHEETS_STORE"
            };
            match crate::content::launch_value(store) {
                Ok(store) => Some(std::path::PathBuf::from(store).into()),
                Err(std::env::VarError::NotPresent) if self.interface_text.is_none() => None,
                Err(error) => return Err(error.to_string()),
            }
        } else {
            None
        };
        #[cfg(not(all(feature = "proving", not(target_arch = "wasm32"))))]
        let sheet_source = None;
        Box::pin(self.prepare_scene(
            device,
            queue,
            capabilities,
            config,
            None,
            shapes,
            sheet_source,
            None,
        ))
        .await
        .map_err(|error| error.to_string())
    }

    /// Prepare on a device whose first generation the caller opened, recording its
    /// capabilities from the device alone.
    /// # Errors
    /// Returns a scene, world or engine preparation failure.
    pub async fn prepare_on(
        self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        config: FrameConfig,
    ) -> Result<Runtime, String> {
        let capabilities = DeviceCapabilities::capture_device(
            device,
            thrum_render::capabilities::FIRST_DEVICE_GENERATION,
        );
        self.prepare(device, queue, &capabilities, config).await
    }

    /// Prepare entity geometry from cooked rows with stable slot choices.
    /// # Errors
    /// Returns the ordinary scene or device preparation failure.
    pub async fn prepare_with_rows(
        self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        capabilities: &DeviceCapabilities,
        config: FrameConfig,
        rows: Option<thrum_asset_gpu::rows::CookedRows>,
    ) -> Result<Runtime, runtime::FrameError> {
        let mut host = Box::pin(self.prepare_scene(
            device,
            queue,
            capabilities,
            config,
            rows,
            None,
            None,
            None,
        ))
        .await?;
        host.finish_preparation();
        Ok(host)
    }

    /// Prepare the game with a ground wetness provider on its forward surfaces.
    ///
    /// # Errors
    /// Refuses invalid device, scene or field preparation.
    pub async fn prepare_with_wetness(
        self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        capabilities: &DeviceCapabilities,
        config: FrameConfig,
        wetness: thrum_render::wetness::WetnessProvider,
    ) -> Result<Runtime, runtime::FrameError> {
        let mut host = Box::pin(self.prepare_scene(
            device,
            queue,
            capabilities,
            config,
            None,
            None,
            None,
            Some(wetness),
        ))
        .await?;
        host.finish_preparation();
        Ok(host)
    }

    /// Prepare the same scene with the game's opt-in placed sky.
    ///
    /// # Errors
    /// Refuses incompatible scenes, invalid content or an unavailable device.
    pub async fn prepare_placed(
        self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        capabilities: &DeviceCapabilities,
        config: FrameConfig,
        sky: crate::PlacedSky,
    ) -> Result<Runtime, runtime::FrameError> {
        let mut host = Box::pin(self.prepare_scene(
            device,
            queue,
            capabilities,
            config,
            None,
            Some(sky),
            None,
            None,
        ))
        .await?;
        host.finish_preparation();
        Ok(host)
    }

    /// Prepare the moving sprite field with cooked art followed through a content lease.
    ///
    /// # Errors
    /// Refuses an incompatible scene or any failure opening the renderer or attaching residency.
    #[cfg(feature = "proving")]
    pub async fn prepare_with_sheet_source(
        self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        capabilities: &DeviceCapabilities,
        config: FrameConfig,
        source: thrum_asset_gpu::CookedSource,
    ) -> Result<Runtime, runtime::FrameError> {
        let mut host = Box::pin(self.prepare_scene(
            device,
            queue,
            capabilities,
            config,
            None,
            None,
            Some(source),
            None,
        ))
        .await?;
        host.finish_preparation();
        Ok(host)
    }

    #[cfg(feature = "proving")]
    async fn prepare_sprite_scene(
        self,
        queue: &wgpu::Queue,
        capabilities: &DeviceCapabilities,
        config: FrameConfig,
        scale: u16,
        has_cooked_rows: bool,
        sheet_source: Option<thrum_asset_gpu::CookedSource>,
    ) -> Result<Runtime, runtime::FrameError> {
        use runtime::FrameError;
        let setup = self;
        if setup.sprite_probe.is_some() && setup.sprite_rows.is_some() {
            return Err(FrameError::InvalidState(
                "a sprite sampling probe and a sprite field cannot be selected together",
            ));
        }
        let temporal_sampling = match setup.display_overlay {
            DisplayOverlay::Off | DisplayOverlay::Undithered => false,
            DisplayOverlay::TemporalInputs => true,
            DisplayOverlay::TracedGeometry => {
                return Err(FrameError::InvalidState(
                    "2D scene refuses traced geometry view (THRUM_TRACED_VIEW=on)",
                ));
            }
            DisplayOverlay::TracedReflection => {
                return Err(FrameError::InvalidState(
                    "2D scene refuses traced reflection view (THRUM_TRACED_VIEW=reflection)",
                ));
            }
            DisplayOverlay::Motion => {
                return Err(FrameError::InvalidState("2D scene refuses motion view"));
            }
            DisplayOverlay::ExposureZones => {
                return Err(FrameError::InvalidState(
                    "2D scene refuses exposure zones view",
                ));
            }
        };
        if setup.sun_shadow_method == SunShadowMethod::Traced {
            return Err(FrameError::InvalidState(
                "2D scene refuses traced sun shadows",
            ));
        }
        if setup.lamp_shadows {
            return Err(FrameError::InvalidState("2D scene refuses lamp shadows"));
        }
        if has_cooked_rows || setup.cooked_mesh_rows == MeshRowSource::Cooked {
            return Err(FrameError::InvalidState(
                "2D scene refuses cooked placements",
            ));
        }
        match setup.clouds {
            crate::CloudSelection::Off => {}
            crate::CloudSelection::Shade => {
                return Err(FrameError::InvalidState("2D scene refuses cloud shade"));
            }
            crate::CloudSelection::Sky
            | crate::CloudSelection::WorldLight
            | crate::CloudSelection::Front
            | crate::CloudSelection::WorldLightLocalVolumes
            | crate::CloudSelection::Ground(_) => {
                return Err(FrameError::InvalidState("2D scene refuses cloud sky"));
            }
        }
        for (requested, message) in [
            (
                setup.diagnostic_clouds,
                "2D scene refuses diagnostic clouds",
            ),
            (setup.valley_stars, "2D scene refuses valley stars"),
            (
                setup.field_meshes,
                "2D scene refuses field or valley meshes",
            ),
            (
                setup.content == GameContent::Field,
                "2D scene refuses the flythrough field",
            ),
            (
                setup.content == GameContent::Exit,
                "2D scene refuses the exit scene",
            ),
            (
                setup.route_overlay != RouteOverlay::Off,
                "2D scene refuses the route overlay",
            ),
        ] {
            if requested {
                return Err(FrameError::InvalidState(message));
            }
        }
        let world = GameWorld(WorldPort::Inline(Box::new(
            match setup.sprite_rows {
                Some(count) => WorldDriver::sprite_field(
                    count,
                    setup.interface_text == Some(crate::InterfaceText::Menu),
                ),
                None => WorldDriver::new(setup.content, RouteOverlay::Off),
            }
            .map_err(FrameError::World)?,
        )));
        let mut game = GameScene::new(setup);
        let mut scene = match (setup.sprite_probe, setup.sprite_rows) {
            (Some(probe), _) => crate::sprite_probe::assets(probe),
            (None, Some(count)) => crate::sprite_field::scene(count),
            (None, None) => crate::sprite_card::scene(scale)?,
        };
        #[cfg(target_os = "ios")]
        if setup.sprite_rows.is_some() && setup.sprite_probe.is_none() {
            crate::sprite_card::add_to_mobile_field(&mut scene)?;
        }
        let assets = if let Some(mode) = setup.interface_text {
            let source = sheet_source.ok_or(FrameError::InvalidState(
                "interface text needs a cooked font store",
            ))?;
            let (card, assets) =
                crate::interface_text::FontCard::attach(source, mode, setup.interface_scale)?;
            game.font_card = Some(Box::new(card));
            game.sheet_stats = Some(assets.stats());
            Some(assets)
        } else if let Some(source) = sheet_source {
            if setup.sprite_rows.is_none() {
                return Err(FrameError::InvalidState(
                    "cooked sprite sheets require the moving sprite field",
                ));
            }
            let (sheets, assets) = crate::sprite_field::cooked_sheets(&mut scene, source)?;
            game.field_sheets = Some(sheets);
            game.sheet_stats = Some(assets.stats());
            Some(assets)
        } else {
            None
        };
        let mut inner = Runtime::new_2d_preparing(
            capabilities,
            queue,
            config,
            world,
            game,
            scene,
            runtime::SpriteSceneRequests {
                temporal_sampling,
                culling: (setup.camera_culling != CullMode::Direct).then_some(setup.camera_culling),
                reconstruction: setup.reconstruction,
                camera_chain: self.camera_chain,
            },
        )
        .await?;
        if let Some(assets) = assets {
            inner.set_scene_contribution(Box::new(assets))?;
        }
        Ok(inner)
    }

    async fn prepare_scene(
        self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        capabilities: &DeviceCapabilities,
        config: FrameConfig,
        rows: Option<thrum_asset_gpu::rows::CookedRows>,
        shapes: Option<crate::PlacedSky>,
        sheet_source: Option<thrum_asset_gpu::CookedSource>,
        wetness: Option<thrum_render::wetness::WetnessProvider>,
    ) -> Result<Runtime, runtime::FrameError> {
        use runtime::FrameError;
        let setup = self;
        #[cfg(feature = "proving")]
        let sprites = setup.sprite_scale.is_some();
        #[cfg(not(feature = "proving"))]
        let sprites = false;
        if sprites && setup.rain != crate::RainSelection::Off {
            return Err(FrameError::InvalidState("2D scene refuses rain"));
        }
        if sheet_source.is_some() && !sprites {
            return Err(FrameError::InvalidState(
                "cooked sprite sheets require a 2D scene",
            ));
        }
        if shapes.is_some()
            && (setup.clouds == crate::CloudSelection::Off
                || setup.content == GameContent::Exit
                || sprites)
        {
            return Err(FrameError::InvalidState(
                "placed skies require an opt-in 3D cloud selection",
            ));
        }

        if !capabilities.matches(device) {
            return Err(FrameError::InvalidState(
                "capability record does not match the host device",
            ));
        }
        #[cfg(feature = "proving")]
        if let Some(scale) = setup.sprite_scale {
            return Box::pin(setup.prepare_sprite_scene(
                queue,
                capabilities,
                config,
                scale,
                rows.is_some(),
                sheet_source,
            ))
            .await;
        }
        #[cfg(feature = "proving")]
        let forest_rain_mode = setup.cloud_sequence == crate::clouds::WeatherSequence::ForestRain
            || setup.forest_environment();
        #[cfg(not(feature = "proving"))]
        let forest_rain_mode = setup.forest_environment();
        let (rain_world, mut forest_rain_world, rain_surface) = if forest_rain_mode {
            if setup.content != GameContent::Exit || wetness.is_some() {
                return Err(FrameError::InvalidState(
                    "forest rain needs the populated valley and its own wetness field",
                ));
            }
            let (world, surface) = crate::rain::ForestRain::prepare_valley(
                crate::rain::FOREST_RAIN_FLUX,
                crate::rain::FOREST_DRYING_FLUX,
            )
            .map_err(FrameError::Scene)?;
            (None, Some(world), Some(surface))
        } else if setup.rain == crate::RainSelection::Off {
            (None, None, None)
        } else {
            if setup.content != GameContent::Exit || wetness.is_some() {
                return Err(FrameError::InvalidState(
                    "rain needs the populated valley and its own wetness field",
                ));
            }
            #[cfg(feature = "proving")]
            if setup.sun_proof_geometry != crate::SunProofGeometry::Off
                || setup.exit_entities != ExitEntities::Draw
            {
                return Err(FrameError::InvalidState(
                    "rain needs the ordinary valley entities",
                ));
            }
            let (world, surface) =
                crate::rain::ValleyRain::prepare(setup.rain).map_err(FrameError::Scene)?;
            (Some(world), None, Some(surface))
        };
        let mut scene = GameScene::scene(config.render_extent, setup)?;
        scene.wetness = wetness;
        #[cfg(not(target_arch = "wasm32"))]
        let rows = if rows.is_none() && setup.cooked_mesh_rows == MeshRowSource::Cooked {
            Some(
                crate::content::selected_rows(
                    setup.content,
                    device.limits().max_storage_buffer_binding_size,
                )
                .map_err(|error| FrameError::Scene(error.to_string()))?,
            )
        } else {
            rows
        };
        if let Some(rows) = &rows {
            let slots = scene
                .meshes
                .as_ref()
                .ok_or(FrameError::InvalidState(
                    "cooked rows require a mesh selection",
                ))?
                .slots
                .clone();
            scene.meshes = Some(rows.selection(slots));
        }
        if let Some(surface) = &rain_surface {
            scene.wetness = Some(surface.provider());
        }
        #[cfg(feature = "proving")]
        if scene.wetness.is_none() && setup.wet_ground {
            scene.wetness = thrum_render::wetness::WetnessProvider::new(
                PROVING_WET_GROUND_WGSL,
                1,
                vec![[0.16, 0.62, 0.0, 0.0]],
                Vec::new(),
            );
        }
        #[cfg(feature = "proving")]
        if setup.content == GameContent::Exit {
            setup.sun_proof_geometry.prepare(&mut scene);
        }
        let cloud_sky = cloud_sky_profile(setup, config.render_extent, capabilities);
        let ground = ground_config(setup)?;
        let weather = clouded_weather(
            setup,
            shapes.as_ref(),
            ground.as_ref(),
            forest_rain_world.take(),
        )?;
        let weather_edits = (rain_world.is_some()
            || weather.is_some()
                && (ground.is_some() || cfg!(any(target_os = "macos", target_arch = "wasm32"))))
        .then(WeatherEdits::default);
        let world = GameWorld(WorldPort::Inline(Box::new(
            WorldDriver::for_setup(&setup, weather, weather_edits.clone(), rain_world)
                .map_err(FrameError::World)?,
        )));
        let shade = (setup.clouds != crate::CloudSelection::Off)
            .then(|| {
                crate::clouds::prepare_shade(
                    setup.clouds,
                    cloud_sky,
                    shapes.as_ref(),
                    ground.as_ref(),
                )
            })
            .transpose()
            .map_err(|error| FrameError::Scene(error.to_string()))?;
        if let Some(shade) = &shade {
            scene.sun_optical_depth = Some(shade.provider()?);
        }
        let cloud_input = shade.as_ref().map(thrum_clouds::Shade::input);
        let mut source = GameScene::new(setup);
        source.cloud_input = cloud_input;
        source.weather_edits = weather_edits;
        source.cloud_sky = cloud_sky;
        source.cloud_ground = ground;
        source.cloud_shapes.clone_from(&shapes);
        source.cooked_rows = rows;
        source.rain = rain_surface.map(std::cell::RefCell::new);
        let mut inner = Box::pin(Runtime::new_preparing(
            capabilities,
            queue,
            config,
            world,
            source,
            scene,
            1.0 / 16_000.0,
        ))
        .await?;
        #[cfg(feature = "proving")]
        if setup.test_bank {
            inner.attach_scene_contribution(Box::new(
                scene_source::test_bank::TestBank::default(),
            ))?;
        }
        if let Some(shade) = shade {
            let contribution: Box<dyn thrum_render::contribution::SceneContribution> =
                if setup.clouds == crate::CloudSelection::Front {
                    crate::clouds::front_sky(shade, shapes.as_ref()).map_err(FrameError::Scene)?
                } else if let Some(shapes) = shapes {
                    let (assets, shade) = shapes.shade(shade).map_err(FrameError::Scene)?;
                    Box::new(thrum_render::contribution::SceneContributions::new(vec![
                        Box::new(assets),
                        Box::new(shade),
                    ]))
                } else {
                    Box::new(shade)
                };
            inner.attach_scene_contribution(contribution)?;
        }
        Ok(inner)
    }
}

fn cloud_sky_profile(
    setup: GameSetup,
    extent: [u32; 2],
    capabilities: &DeviceCapabilities,
) -> Option<thrum_clouds::SkyProfile> {
    let selection = setup.clouds;
    let mut sky = setup.selected_cloud_sky(extent)?;
    if !selection.local_volumes()
        && matches!(
            capabilities.recipe(),
            Ok(thrum_render::capabilities::Recipe::AppleTile)
        )
    {
        // Trace one member of each 2×2 block and reproject the other three
        // with the cloud's world-space travel between submissions.
        sky.refresh_stride = 2;
        sky.step = sky.step.max(22.5);
    }
    Some(sky)
}

#[derive(Clone, Default)]
struct WeatherEdits(std::sync::Arc<std::sync::Mutex<WeatherInbox>>);

#[derive(Default)]
struct WeatherInbox {
    pending: WeatherTargets,
    acked: std::collections::VecDeque<(u64, u64)>,
    last_acked_seq: u64,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct WeatherTargets {
    sky: Option<thrum_cloud_model::Parameters>,
    ground: Option<crate::clouds::GroundTargets>,
    solar: Option<(f32, bool)>,
    rain: crate::controls::RainEdits,
    forest: crate::controls::ForestEdits,
}

impl WeatherEdits {
    fn pending(&self) -> WeatherTargets {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pending
    }

    fn committed(&self, tick: u64, target: WeatherTargets) {
        let mut inbox = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let pending = &mut inbox.pending;
        if pending.sky == target.sky {
            pending.sky = None;
        }
        if pending.ground == target.ground {
            pending.ground = None;
        }
        if pending.solar == target.solar {
            pending.solar = None;
        }
        if pending.rain == target.rain {
            pending.rain = crate::controls::RainEdits::default();
        }
        if pending.forest.weather == target.forest.weather {
            pending.forest.weather = None;
        }
        if pending.forest.jump_hour == target.forest.jump_hour {
            pending.forest.jump_hour = None;
        }
        if pending.forest.hold == target.forest.hold {
            pending.forest.hold = None;
        }
        if pending.forest.rate == target.forest.rate {
            pending.forest.rate = None;
        }
        if target.forest.seq > 0 {
            if pending.forest.is_empty() && pending.forest.seq == target.forest.seq {
                pending.forest.seq = 0;
            }
            if inbox.acked.len() >= 32
                && let Some((_, old_seq)) = inbox.acked.pop_front()
            {
                inbox.last_acked_seq = inbox.last_acked_seq.max(old_seq);
            }
            inbox.acked.push_back((tick, target.forest.seq));
        }
    }

    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    fn acked_seq_at(&self, extracted_tick: u64) -> u64 {
        let inbox = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut acked = inbox.last_acked_seq;
        for &(tick, seq) in &inbox.acked {
            if tick <= extracted_tick {
                acked = acked.max(seq);
            }
        }
        acked
    }
}

impl GameSetup {
    /// Whether this setup runs the interactive `ENVIRONMENT` forest weather, solar day
    /// and rain authority (as opposed to a scripted proving sequence).
    #[must_use]
    pub(crate) fn forest_environment(&self) -> bool {
        let scripted = {
            #[cfg(feature = "proving")]
            {
                matches!(
                    self.cloud_sequence,
                    crate::clouds::WeatherSequence::ForestDay
                        | crate::clouds::WeatherSequence::ForestRain
                )
            }
            #[cfg(not(feature = "proving"))]
            {
                false
            }
        };
        !scripted
            && self.content == GameContent::Exit
            && self.clouds == crate::CloudSelection::Ground(crate::GroundWeather::ForestMist)
    }

    pub(crate) fn selected_cloud_sky(self, extent: [u32; 2]) -> Option<thrum_clouds::SkyProfile> {
        let sky = self.clouds.sky_profile(extent)?;
        let forest = self.forest_environment() || {
            #[cfg(feature = "proving")]
            {
                matches!(
                    self.cloud_sequence,
                    crate::clouds::WeatherSequence::ForestDay
                        | crate::clouds::WeatherSequence::ForestRain
                )
            }
            #[cfg(not(feature = "proving"))]
            {
                false
            }
        };
        if forest {
            // Resolve the grazing beams against the bank before handing
            // them to the shared Sun-path windows. Keep the per-pixel stops.
            return Some(thrum_clouds::SkyProfile {
                step: 28.0,
                light_samples: 1,
                refresh_stride: 2,
                ..sky
            });
        }
        Some(sky)
    }
}

#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
impl GameSetup {
    /// Declare controls for the selected scene capabilities.
    /// # Errors
    /// Refuses invalid initial control values.
    pub fn game_controls(
        self,
    ) -> Result<crate::controls::GameControls, thrum_controls::ControlError> {
        if self.forest_environment() {
            return crate::controls::GameControls::for_forest();
        }
        crate::controls::GameControls::with_cloud_ground(
            (self.clouds != crate::CloudSelection::Off).then_some(self.cloud_weather),
            self.clouds.sky_profile([1; 2]).is_some(),
            match self.clouds {
                crate::CloudSelection::Ground(preset) => Some(preset.targets()),
                _ => None,
            },
        )?
        .with_rain(self.rain != crate::RainSelection::Off)
    }
}

#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
pub(crate) fn apply_weather_edits(
    runtime: &Runtime,
    edits: crate::controls::CloudEdits,
    rain: crate::controls::RainEdits,
    forest: crate::controls::ForestEdits,
) -> Result<(), String> {
    let source = runtime.source();
    if let Some(inbox) = &source.weather_edits {
        let mut guard = inbox
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let pending = &mut guard.pending;
        pending.sky = edits.weather.or(pending.sky);
        pending.ground = edits.ground.or(pending.ground);
        pending.rain.apply(rain);
        if !forest.is_empty() {
            pending.forest.merge(forest);
        }
    }
    if let (Some(input), Some(overlay)) = (&source.cloud_input, edits.overlay) {
        input
            .set_field_overlay(overlay)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Apply live solar-time edits continuously in cloud-enabled scenes.
#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
pub(crate) fn edit_solar_time(runtime: &mut Runtime, fraction: f32) -> Result<(), String> {
    if runtime.source().cloud_input.is_none() {
        return set_time_of_day(runtime, fraction);
    }
    let tick = runtime
        .source()
        .held_solar_tick()
        .unwrap_or(runtime.world().tick());
    if let Some(offset) = day_phase_edit(tick, runtime.source(), fraction)? {
        runtime.continuous_source_mut().day_phase_offset = offset;
    }
    queue_ground_solar(runtime.source(), fraction);
    Ok(())
}

fn ground_config(
    setup: GameSetup,
) -> Result<Option<thrum_clouds::GroundConfig>, runtime::FrameError> {
    match setup.clouds {
        crate::CloudSelection::Ground(preset) => {
            crate::clouds::ground::for_content(preset, setup.content)
                .map(Some)
                .map_err(|error| runtime::FrameError::Scene(error.to_string()))
        }
        _ => Ok(None),
    }
}

fn clouded_weather(
    setup: GameSetup,
    shapes: Option<&crate::PlacedSky>,
    ground: Option<&thrum_clouds::GroundConfig>,
    forest_rain: Option<crate::rain::ForestRain>,
) -> Result<Option<crate::simulation::Weather>, runtime::FrameError> {
    #[cfg(feature = "proving")]
    if matches!(
        setup.cloud_sequence,
        crate::clouds::WeatherSequence::ForestDay | crate::clouds::WeatherSequence::ForestRain
    ) && (setup.clouds != crate::CloudSelection::Ground(crate::GroundWeather::ForestMist)
        || setup.content != GameContent::Exit)
    {
        return Err(runtime::FrameError::InvalidState(
            "forest day needs the exit valley and forest-ground resources",
        ));
    }
    if setup.clouds == crate::CloudSelection::Off {
        if setup.forest_fauna_day {
            let fog = crate::clouds::ground::for_content(
                crate::GroundWeather::ForestMist,
                GameContent::Exit,
            )
            .map_err(|error| runtime::FrameError::World(error.to_string()))?
            .fog;
            let mut state = thrum_cloud_model::State::new(
                thrum_cloud_model::Parameters {
                    coverage: 0.0,
                    kind: 0.66,
                    wind: [2.0, 0.0],
                    time_scale: 1.0,
                    tower: None,
                },
                0.7,
                0,
            )
            .map_err(|error| runtime::FrameError::World(error.to_string()))?;
            state.set_ground(
                thrum_cloud_model::GroundState::new(vec![0.0; fog.rows().len()], 0.0, 244_000.0)
                    .map_err(|error| runtime::FrameError::World(error.to_string()))?,
            );
            return crate::simulation::Weather::forest_with_rain(state, fog, 16.2 / 24.0, None)
                .map(Some)
                .map_err(|error| runtime::FrameError::World(error.to_string()));
        }
        return Ok(None);
    }
    #[cfg(feature = "proving")]
    if setup.cloud_sequence == crate::clouds::WeatherSequence::MistSweep
        && setup.clouds != crate::CloudSelection::Ground(crate::GroundWeather::Clear)
    {
        return Err(runtime::FrameError::InvalidState(
            "mist sweep needs Ground with zero initial amount",
        ));
    }
    #[cfg(feature = "proving")]
    let initial = setup.cloud_sequence.target(setup.cloud_weather, 0.0);
    #[cfg(not(feature = "proving"))]
    let initial = setup.cloud_weather;
    let initial = setup.clouds.weather(initial);
    #[cfg(feature = "proving")]
    if setup.cloud_sequence == crate::clouds::WeatherSequence::ForestDay {
        let ground =
            ground
                .filter(|_| shapes.is_none())
                .ok_or(runtime::FrameError::InvalidState(
                    "forest day needs the ground cloud profile",
                ))?;
        return crate::forest_day::weather(&ground.fog)
            .map(Some)
            .map_err(|error| runtime::FrameError::World(error.to_string()));
    }
    #[cfg(feature = "proving")]
    if setup.cloud_sequence == crate::clouds::WeatherSequence::ForestRain {
        let ground =
            ground
                .filter(|_| shapes.is_none())
                .ok_or(runtime::FrameError::InvalidState(
                    "forest rain needs the ground cloud profile",
                ))?;
        let rain = forest_rain.ok_or(runtime::FrameError::InvalidState(
            "forest rain requires transactional valley rain state",
        ))?;
        return crate::forest_day::rain_weather(&ground.fog, rain)
            .map(Some)
            .map_err(|error| runtime::FrameError::World(error.to_string()));
    }
    if setup.forest_environment() {
        let ground =
            ground
                .filter(|_| shapes.is_none())
                .ok_or(runtime::FrameError::InvalidState(
                    "forest environment needs the ground cloud profile",
                ))?;
        let rain = forest_rain.ok_or(runtime::FrameError::InvalidState(
            "forest environment requires transactional valley rain state",
        ))?;
        return crate::simulation::Weather::forest_environment(
            std::sync::Arc::clone(&ground.fog),
            rain,
        )
        .map(Some)
        .map_err(|error| runtime::FrameError::World(error.to_string()));
    }
    if setup.clouds == crate::CloudSelection::Ground(crate::GroundWeather::ForestMist)
        && shapes.is_none()
        && let Some(ground) = ground
    {
        let mut state = thrum_cloud_model::State::new(
            thrum_cloud_model::Parameters {
                coverage: 0.0,
                kind: 0.66,
                wind: [2.0, 0.0],
                time_scale: 1.0,
                tower: None,
            },
            0.7,
            0,
        )
        .map_err(|error| runtime::FrameError::World(error.to_string()))?;
        state.set_ground(
            thrum_cloud_model::GroundState::new(vec![0.0; ground.fog.rows().len()], 0.0, 244_000.0)
                .map_err(|error| runtime::FrameError::World(error.to_string()))?,
        );
        return crate::simulation::Weather::forest_with_rain(
            state,
            std::sync::Arc::clone(&ground.fog),
            16.2 / 24.0,
            None,
        )
        .map(Some)
        .map_err(|error| runtime::FrameError::World(error.to_string()));
    }
    drop(forest_rain);
    let state = shapes.map_or_else(
        || thrum_cloud_model::State::new(initial, 5.0, 0),
        |placed| placed.state(initial),
    );
    #[cfg(feature = "proving")]
    let state = state.and_then(|state| state.with_initial_time(setup.cloud_initial_time));
    state
        .and_then(|mut state| {
            if let crate::CloudSelection::Ground(preset) = setup.clouds {
                state.set_ground(preset.targets().state()?);
            }
            let weather =
                crate::simulation::Weather::new(state, shapes.and_then(crate::PlacedSky::demo));
            let weather = if let Some(ground) = ground {
                weather.with_ground(std::sync::Arc::clone(&ground.fog))
            } else {
                weather
            };
            #[cfg(feature = "proving")]
            let weather = weather.with_sequence(setup.cloud_sequence, initial);
            Ok(Some(weather))
        })
        .map_err(|error| runtime::FrameError::World(error.to_string()))
}

/// The game's own operations on the engine's frame host: its solar day, camera, moving route,
/// display diagnostics, controls, clouds and cooked content. Everything else a shell needs it
/// calls on the frame host itself.
pub trait GameHost {
    /// Change the game-authored day phase and reset presentation history.
    /// # Errors
    /// Refuses a nonfinite or out-of-range normalized time, or an installed route.
    fn set_time_of_day(&mut self, fraction: f32) -> Result<(), String>;
    /// Current committed solar time: midnight is zero, noon one half.
    /// This observes the world's clock; display interpolation may lag one tick.
    fn time_of_day(&self) -> f32;
    /// Solar time in the current tick's display interval at the submitted frame's alpha.
    /// Read it before advancing the host or editing the solar phase.
    fn rendered_time_of_day(&self, alpha: f32) -> f32;
    /// Change the game camera elevation continuously.
    /// # Errors
    /// Refuses a nonfinite pitch outside the supported scene range.
    fn set_camera_pitch(&mut self, radians: f32) -> Result<(), String>;
    /// Turn the game camera continuously.
    /// # Errors
    /// Refuses a nonfinite yaw or one outside ±π radians.
    fn set_camera_yaw(&mut self, radians: f32) -> Result<(), String>;
    /// Current presentation camera pitch and yaw, in radians.
    fn camera_orientation(&self) -> [f32; 2];
    /// Draw a display diagnostic, such as exposure zones, in place of the tone-mapped scene.
    #[cfg(feature = "proving")]
    fn set_display_overlay(&mut self, overlay: DisplayOverlay);
    /// The authored scene camera, when content selected one.
    fn scene_camera(&self) -> Option<SceneCamera>;
    /// Select a checked authored camera and reset presentation history.
    /// # Errors
    /// Refuses while a moving route is installed.
    fn set_scene_camera(&mut self, camera: SceneCamera) -> Result<(), String>;
    /// Install a moving camera route when the committed tick is `origin_tick − 1`.
    /// From then on the authored camera follows the route and camera, time and
    /// control edits are refused. History resets so both targets align at the origin.
    /// # Errors
    /// See the route's installation refusals.
    fn set_camera_route(&mut self, route: CameraRoute) -> Result<(), String>;
    /// Play the clouds-off proof through the same solar sampling windows as Ground.
    #[doc(hidden)]
    #[cfg(all(target_os = "macos", feature = "proving"))]
    fn set_cost_solar_sweep(&mut self, ticks: [u64; 2], hours: [f32; 2]);
    /// The installed route's pose and history epoch for `tick` presented at `alpha`.
    fn route_pose(&self, tick: u64, alpha: f32) -> Option<crate::RoutePose>;
    /// World time, in milliseconds from the clock origin, of the next tick boundary
    /// plus `phi` of a period: `(tick + 1 + φ)·P` for the committed tick.
    fn route_step_ms(&self, phi: f64) -> f64;
    /// Validate and replace continuous local input.
    /// # Errors
    /// Refuses invalid controls, an installed route or a stopped owner.
    fn set_controls(&mut self, axes: [f32; 3]) -> Result<(), String>;
    /// Draw an engine contribution (for example cooked G5 products) inside the scene's forward
    /// pass with the scene's selected lighting, sharing the game's cloud Shade when clouds are
    /// selected. It is rebuilt across visual and device republication.
    /// # Errors
    /// The contribution's refusal to draw into the current scene.
    fn set_game_contribution(
        &mut self,
        contribution: Box<dyn thrum_render::contribution::SceneContribution>,
    ) -> Result<(), String>;
    /// Stage a quality change for the next frame boundary, keeping the game's cloud sky
    /// profile in step with the cloud knobs.
    /// # Errors
    /// Refuses unknown names and values outside the declared range.
    fn set_game_quality_knob(
        &mut self,
        name: &str,
        value: u32,
    ) -> Result<(), thrum_render::contribution::QualityError>;
    /// Cooked entity rows selected at preparation, shared with residency.
    fn cooked_rows(&self) -> Option<thrum_asset_gpu::rows::CookedRows>;
    /// Optional submitted cloud transport and lighting products for inspection.
    #[cfg(feature = "proving")]
    fn cloud_sky_products(&self) -> Option<thrum_clouds::SkyProducts>;
    /// Submit a proving weather edit through the same tick inbox as the live controls.
    #[doc(hidden)]
    #[cfg(all(feature = "proving", target_os = "macos"))]
    fn edit_cloud_weather_for_test(&self, target: thrum_cloud_model::Parameters);
    /// Apply a parsed cloud-control edit through the game inbox on Metal.
    #[doc(hidden)]
    #[cfg(all(feature = "proving", target_os = "macos"))]
    fn edit_cloud_controls_for_test(&self, edits: crate::controls::CloudEdits);
    /// Current Weather and Shade product, for optional GPU inspection.
    #[cfg(feature = "proving")]
    fn cloud_ground_product(&self) -> Option<(wgpu::Texture, wgpu::Buffer)>;
    /// Submitted cloud products and their placement reports for a placed sky.
    #[cfg(feature = "proving")]
    fn cloud_placed_input(&self) -> Option<&thrum_clouds::WeatherInput>;
    /// Prepared cloud resource payload bytes, excluding driver overhead.
    #[cfg(feature = "proving")]
    fn cloud_resource_bytes(&self) -> Vec<(String, u64)>;
    /// Input for the paired cloud work measurement.
    #[cfg(feature = "proving")]
    fn cloud_cost_input(&self) -> Option<&thrum_clouds::WeatherInput>;
    /// Move the inline clock and rules onto the engine's world lane. The frame host then
    /// renders the lane's publications, and the returned controls drive the world.
    /// # Errors
    /// Returns world-lane startup or initial-publication failure.
    #[cfg(not(target_arch = "wasm32"))]
    fn into_threaded(
        self,
        origin: Instant,
        wake: impl Fn() + Send + 'static,
    ) -> Result<(Runtime, WorldControls), String>;

    /// Move the game to its resident lane with a monotonic qualification clock.
    /// # Errors
    /// Returns world-lane startup or initial-publication failure.
    #[doc(hidden)]
    #[cfg(all(not(target_arch = "wasm32"), feature = "proving"))]
    fn into_threaded_with_clock(
        self,
        now: impl Fn() -> Duration + Send + 'static,
        wake: impl Fn() + Send + 'static,
    ) -> Result<(Runtime, WorldControls), runtime::FrameError>;
}

impl GameHost for Runtime {
    fn set_time_of_day(&mut self, fraction: f32) -> Result<(), String> {
        set_time_of_day(self, fraction)
    }
    fn time_of_day(&self) -> f32 {
        time_of_day(self)
    }
    fn rendered_time_of_day(&self, alpha: f32) -> f32 {
        rendered_time_of_day(self.source(), self.world().tick(), alpha)
    }
    fn set_camera_pitch(&mut self, radians: f32) -> Result<(), String> {
        set_camera_pitch(self, radians)
    }
    fn set_camera_yaw(&mut self, radians: f32) -> Result<(), String> {
        set_camera_yaw(self, radians)
    }
    fn camera_orientation(&self) -> [f32; 2] {
        let source = self.source();
        [source.camera_pitch, source.camera_yaw]
    }
    #[cfg(feature = "proving")]
    fn set_display_overlay(&mut self, overlay: DisplayOverlay) {
        set_display_overlay(self, overlay);
    }
    fn scene_camera(&self) -> Option<SceneCamera> {
        self.source().authored_camera()
    }
    fn set_scene_camera(&mut self, camera: SceneCamera) -> Result<(), String> {
        self.source_mut().select_camera(camera)?;
        self.invalidate_history();
        Ok(())
    }
    fn set_camera_route(&mut self, route: CameraRoute) -> Result<(), String> {
        let tick = self.world().tick();
        self.source_mut().install_route(route, tick)?;
        self.invalidate_history();
        Ok(())
    }
    #[cfg(all(target_os = "macos", feature = "proving"))]
    fn set_cost_solar_sweep(&mut self, ticks: [u64; 2], hours: [f32; 2]) {
        self.continuous_source_mut().solar_sweep = Some((ticks, hours));
    }
    fn route_pose(&self, tick: u64, alpha: f32) -> Option<crate::RoutePose> {
        self.source().route_pose(tick, alpha)
    }
    fn route_step_ms(&self, phi: f64) -> f64 {
        scene_source::route_step_ms(self.world().tick(), phi)
    }
    fn set_controls(&mut self, axes: [f32; 3]) -> Result<(), String> {
        self.source().route_guard()?;
        self.world_mut().0.set_controls(axes)
    }
    fn set_game_contribution(
        &mut self,
        contribution: Box<dyn thrum_render::contribution::SceneContribution>,
    ) -> Result<(), String> {
        let source = self.source();
        let contribution = crate::clouds::with_shade(
            contribution,
            source.cloud_input.as_ref(),
            source.cloud_sky,
            source.cloud_shapes.as_ref(),
            source.cloud_ground.as_ref(),
            source.cloud_selection,
        )?;
        #[cfg(feature = "proving")]
        let contribution = if source.uses_test_bank() {
            scene_source::test_bank::alongside(contribution)
        } else {
            contribution
        };
        let contribution = source.with_rain(contribution)?;
        #[cfg(feature = "proving")]
        let contribution = match self.source_mut().alongside.take() {
            Some(beside) => Box::new(thrum_render::contribution::SceneContributions::new(vec![
                contribution,
                beside,
            ])),
            None => contribution,
        };
        #[cfg(all(feature = "proving", not(target_arch = "wasm32")))]
        let source = self.source();
        #[cfg(all(feature = "proving", not(target_arch = "wasm32")))]
        let clouds = source.cloud_input.is_some();
        self.set_scene_contribution(contribution)
            .map_err(String::from)?;
        // The game contribution carries a fresh cloud Shade, so launch cloud
        // knobs staged on the startup contribution apply again here. Launch
        // knobs are native environment values; the browser sets its own.
        #[cfg(all(feature = "proving", not(target_arch = "wasm32")))]
        if clouds {
            crate::apply_cloud_quality(self).map_err(|error| error.to_string())?;
        }
        Ok(())
    }
    fn set_game_quality_knob(
        &mut self,
        name: &str,
        value: u32,
    ) -> Result<(), thrum_render::contribution::QualityError> {
        self.set_quality_knob(name, value)?;
        if let Some(profile) = &mut self.continuous_source_mut().cloud_sky {
            if name.ends_with("cloud refresh exponent") {
                profile.refresh_stride = 1 << value;
            }
            if name.ends_with("cloud local light samples") {
                profile.light_samples = value;
            }
        }
        Ok(())
    }
    fn cooked_rows(&self) -> Option<thrum_asset_gpu::rows::CookedRows> {
        self.source().cooked_rows.clone()
    }
    #[cfg(feature = "proving")]
    fn cloud_sky_products(&self) -> Option<thrum_clouds::SkyProducts> {
        self.source().cloud_input.as_ref()?.sky_products()
    }
    #[cfg(all(feature = "proving", target_os = "macos"))]
    fn edit_cloud_weather_for_test(&self, target: thrum_cloud_model::Parameters) {
        self.edit_cloud_controls_for_test(crate::controls::CloudEdits {
            weather: Some(target),
            ..Default::default()
        });
    }
    #[cfg(all(feature = "proving", target_os = "macos"))]
    fn edit_cloud_controls_for_test(&self, edits: crate::controls::CloudEdits) {
        apply_weather_edits(
            self,
            edits,
            crate::controls::RainEdits::default(),
            crate::controls::ForestEdits::default(),
        )
        .expect("cloud edit inbox");
    }
    #[cfg(feature = "proving")]
    fn cloud_ground_product(&self) -> Option<(wgpu::Texture, wgpu::Buffer)> {
        self.source().cloud_input.as_ref()?.ground_product()
    }
    #[cfg(feature = "proving")]
    fn cloud_placed_input(&self) -> Option<&thrum_clouds::WeatherInput> {
        self.source()
            .cloud_input
            .as_ref()
            .filter(|_| self.source().cloud_shapes.is_some())
    }
    #[cfg(feature = "proving")]
    fn cloud_resource_bytes(&self) -> Vec<(String, u64)> {
        self.source()
            .cloud_input
            .as_ref()
            .map_or_else(Vec::new, thrum_clouds::WeatherInput::resource_bytes)
    }
    #[cfg(feature = "proving")]
    fn cloud_cost_input(&self) -> Option<&thrum_clouds::WeatherInput> {
        self.source().cloud_input.as_ref()
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn into_threaded(
        self,
        origin: Instant,
        wake: impl Fn() + Send + 'static,
    ) -> Result<(Runtime, WorldControls), String> {
        thread_world(self, |driver| WorldClient::start(driver, origin, wake))
    }

    #[cfg(all(not(target_arch = "wasm32"), feature = "proving"))]
    fn into_threaded_with_clock(
        self,
        now: impl Fn() -> Duration + Send + 'static,
        wake: impl Fn() + Send + 'static,
    ) -> Result<(Runtime, WorldControls), runtime::FrameError> {
        thread_world(self, |driver| {
            WorldClient::start_with_clock(driver, now, wake)
        })
        .map_err(runtime::FrameError::World)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn thread_world(
    mut host: Runtime,
    start: impl FnOnce(WorldDriver) -> Result<(WorldClient, WorldControls), String>,
) -> Result<(Runtime, WorldControls), String> {
    let WorldPort::Inline(driver) = std::mem::replace(&mut host.world_mut().0, WorldPort::Starting)
    else {
        return Err("world is already threaded".to_owned());
    };
    let (client, controls) = start(*driver)?;
    host.world_mut().0 = WorldPort::Threaded(Box::new(client));
    Ok((host, controls))
}

impl GameWorld {
    /// Latest committed authority tick.
    #[must_use]
    pub fn tick(&self) -> u64 {
        self.0.tick()
    }
    #[cfg(all(target_os = "macos", feature = "proving"))]
    pub(crate) fn inline_authority_hash(&self) -> Option<u64> {
        self.0.inline_authority_hash()
    }
    #[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
    pub(crate) fn drain_env_tick_samples(&mut self) -> Vec<serde_json::Value> {
        self.0.drain_env_tick_samples()
    }

    /// Delay before the next inline world deadline.
    #[must_use]
    pub fn next_due_in(&self) -> Option<Duration> {
        self.0.next_due_in()
    }
    /// Stop inline wall-time admission, retaining accepted ticks.
    /// Native threaded transitions use `WorldControls` requests and replies.
    /// # Errors
    /// Refuses a threaded world instead of presenting enqueueing as completion.
    pub fn pause(&mut self) -> Result<(), String> {
        self.0.pause()
    }
    /// Resume the drained inline world from a new monotonic origin.
    /// # Errors
    /// Returns a clock state/timestamp failure, or refuses a threaded world.
    pub fn resume(&mut self, now: Duration) -> Result<(), String> {
        self.0.resume(now)
    }
    /// Position of the game fixture's controlled actor in the latest published page.
    #[must_use]
    pub fn controlled_position(&self) -> Option<[f64; 3]> {
        self.0.controlled_position()
    }
}

/// Change the game-authored day phase and reset presentation history.
pub(crate) fn set_time_of_day(runtime: &mut Runtime, fraction: f32) -> Result<(), String> {
    if let Some(offset) = day_phase_edit(runtime.world().tick(), runtime.source(), fraction)? {
        runtime.phase_source_mut().day_phase_offset = offset;
    }
    queue_ground_solar(runtime.source(), fraction);
    Ok(())
}

fn queue_ground_solar(source: &GameScene, fraction: f32) {
    queue_ground_sun(source, fraction, source.held_solar_tick().is_some());
}

fn queue_ground_sun(source: &GameScene, fraction: f32, held: bool) {
    if matches!(source.cloud_selection, crate::CloudSelection::Ground(_))
        && let Some(inbox) = &source.weather_edits
    {
        inbox
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pending
            .solar = Some((fraction, held));
    }
}

#[cfg(all(target_os = "macos", feature = "proving"))]
pub(crate) fn hold_capture_sun(runtime: &mut Runtime) {
    let phase = time_of_day(runtime);
    let tick = runtime.world().tick();
    runtime.continuous_source_mut().capture_solar_tick = Some(tick);
    queue_ground_solar(runtime.source(), phase);
}

#[cfg(all(target_os = "macos", feature = "proving"))]
pub(crate) fn scrub_haze_sun(runtime: &mut Runtime, fraction: f32) -> Result<(), String> {
    if let Some(offset) = day_phase_edit(runtime.world().tick(), runtime.source(), fraction)? {
        runtime.continuous_source_mut().day_phase_offset = offset;
    }
    queue_ground_solar(runtime.source(), fraction);
    Ok(())
}

/// Committed solar time of the runtime's latest world tick.
pub(crate) fn time_of_day(runtime: &Runtime) -> f32 {
    let source = runtime.source();
    let tick = runtime.world().tick();
    source.ground_time_of_day(1.0).unwrap_or_else(|| {
        if let Some(held) = source.held_solar_tick() {
            return DayCycle::time_of_day(held, source.day_phase_offset);
        }
        DayCycle::time_of_day(tick, source.solar_offset(tick, 1.0))
    })
}

fn rendered_time_of_day(source: &GameScene, tick: u64, alpha: f32) -> f32 {
    source.ground_time_of_day(alpha).unwrap_or_else(|| {
        if let Some(held) = source.held_solar_tick() {
            return DayCycle::rendered_time_of_day(held, 1.0, source.day_phase_offset);
        }
        DayCycle::rendered_time_of_day(tick, alpha, source.solar_offset(tick, alpha))
    })
}

/// Change the game camera elevation continuously.
pub(crate) fn set_camera_pitch(runtime: &mut Runtime, radians: f32) -> Result<(), String> {
    if let Some(pitch) = camera_pitch_edit(runtime.source(), radians)? {
        runtime.continuous_source_mut().camera_pitch = pitch;
    }
    Ok(())
}

/// Turn the game camera continuously.
pub(crate) fn set_camera_yaw(runtime: &mut Runtime, radians: f32) -> Result<(), String> {
    if let Some(yaw) = camera_yaw_edit(runtime.source(), radians)? {
        runtime.continuous_source_mut().camera_yaw = yaw;
    }
    Ok(())
}

#[cfg(all(target_os = "macos", feature = "proving"))]
pub(crate) fn set_haze_eye(runtime: &mut Runtime, eye: [f32; 3], cut: bool) -> Result<(), String> {
    let unchanged = runtime
        .source()
        .authored_camera()
        .is_some_and(|camera| camera.eye().map(f32::to_bits) == eye.map(f32::to_bits));
    if !unchanged {
        runtime.continuous_source_mut().move_capture_eye(eye)?;
    }
    if cut {
        runtime.invalidate_history();
    }
    Ok(())
}

/// Select the display diagnostic. It replaces only the display encode, so history stays valid.
#[cfg(any(feature = "proving", target_os = "macos", target_arch = "wasm32", test))]
pub(crate) fn set_display_overlay(runtime: &mut Runtime, overlay: DisplayOverlay) {
    runtime.phase_source_mut().display_overlay = overlay;
}

/// The day phase offset that shows `fraction` at `tick`, or `None` when it is already shown.
fn day_phase_edit(tick: u64, scene: &GameScene, fraction: f32) -> Result<Option<f32>, String> {
    scene.route_guard()?;
    let offset = DayCycle::offset_for_time(tick, fraction)
        .ok_or_else(|| "time of day must be finite and in [0, 1]".to_owned())?;
    Ok((scene.day_phase_offset.to_bits() != offset.to_bits()).then_some(offset))
}

/// A checked camera pitch, or `None` when it is already selected.
fn camera_pitch_edit(scene: &GameScene, radians: f32) -> Result<Option<f32>, String> {
    scene.route_guard()?;
    if !radians.is_finite() || !(-0.6..=0.6).contains(&radians) {
        return Err("camera pitch must be finite and within ±0.6 rad".to_owned());
    }
    Ok((scene.camera_pitch.to_bits() != radians.to_bits()).then_some(radians))
}

/// A checked camera yaw, or `None` when it is already selected.
fn camera_yaw_edit(scene: &GameScene, radians: f32) -> Result<Option<f32>, String> {
    scene.route_guard()?;
    if !radians.is_finite() || !(-std::f32::consts::PI..=std::f32::consts::PI).contains(&radians) {
        return Err("camera yaw must be finite and within ±π rad".to_owned());
    }
    Ok((scene.camera_yaw.to_bits() != radians.to_bits()).then_some(radians))
}

#[cfg(test)]
mod tests;
