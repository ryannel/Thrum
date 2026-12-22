//! Thrum's engine proving ground and frozen qualification content (kept at
//! `examples/v1-game` while open engine checks name it).
//!
//! This package is engine test content, not the V1 showcase game. The showcase
//! game lives in the games repository at
//! `/Users/ryannel/Workspace/thrum-projects/thrum-games/v1-game` and is built
//! and verified against Thrum through `python3 scripts/game_gate.py v1-game`.

#[cfg(target_arch = "wasm32")]
mod browser;
mod camera;
pub mod clouds;
pub use clouds::{CloudSelection, GroundWeather, PlacedSky};
mod ambient_occlusion;
#[cfg(not(target_arch = "wasm32"))]
mod content;
#[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
mod content_preview;
pub mod controls;
#[cfg(feature = "proving")]
pub mod cooked;
#[cfg(feature = "proving")]
pub mod effect;
mod exit_scene;
pub mod fauna;
#[cfg(feature = "proving")]
mod forest_day;
#[cfg(feature = "proving")]
pub use exit_scene::SunProofGeometry;
mod field_meshes;
#[cfg(all(feature = "proving", any(target_os = "macos", target_arch = "wasm32")))]
mod governor_load;
mod host;
#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
mod hosted;
#[cfg(feature = "proving")]
mod interface_card;
#[cfg(feature = "proving")]
mod interface_menu;
#[cfg(feature = "proving")]
#[doc(hidden)]
pub mod interface_status;
#[cfg(feature = "proving")]
mod interface_text;
#[cfg(all(feature = "proving", target_os = "ios"))]
#[doc(hidden)]
pub mod mobile_interface;
#[cfg(feature = "proving")]
pub use interface_text::InterfaceText;
#[cfg(feature = "proving")]
pub mod lent;
pub mod navigation;
#[cfg(all(target_os = "macos", feature = "proving"))]
#[doc(hidden)]
pub mod paired_timing;
mod rain;
pub mod wildlife;
pub use rain::{
    FOREST_CLASS, FOREST_DRYING_FLUX, FOREST_RAIN_FLUX, ForestRain, RainSelection, RainValleyError,
    VALLEY_PRODUCT_REVISIONS, prepare_rain_cooked_valley,
};
#[cfg(feature = "proving")]
pub use rain::{RainWitness, rain_witness_points};
mod forest_terrain;
mod scene;
mod showcase;
pub mod simulation;
#[cfg(feature = "proving")]
mod sprite_card;
mod vegetation;

/// Authored RGBA8 bytes of the 256 by 128 sprite registration card.
#[cfg(feature = "proving")]
#[must_use]
pub fn sprite_card_texels() -> Vec<u8> {
    sprite_card::texels()
}

#[cfg(feature = "proving")]
mod sprite_probe;
#[cfg(feature = "proving")]
pub use sprite_probe::SpriteProbe;
#[cfg(feature = "proving")]
mod sprite_field;
#[cfg(target_os = "macos")]
mod window;

#[cfg(feature = "proving")]
use thrum_fixtures::mixed_field as field;
use thrum_fixtures::mixed_field::day_cycle as environment;

#[cfg(target_arch = "wasm32")]
pub use browser::{
    BrowserGame, CookedNavStore, CookedValley, create_browser_game, create_route_game,
    fetch_cooked_nav_store, fetch_cooked_valley,
};
#[cfg(all(target_arch = "wasm32", feature = "draw-probe"))]
pub use browser::{
    BrowserLightProbe, create_light_list_probe, qualify_draw_residency, run_sun_shadow_probe,
};
#[cfg(all(target_arch = "wasm32", feature = "proving"))]
pub use browser::{
    GovernorBrowser, create_cooked_sprite_game, create_field_game, create_governor_game,
    create_interface_game, create_interface_text_game, create_placed_browser_game,
    create_sprite_game, create_sprite_probe, qualify_effect_after_opaque,
    qualify_effect_simulate_draw, qualify_effect_state, qualify_effect_tick, qualify_lent_products,
    qualify_texture_profiles, run_shadow_feedback_proof, run_shadow_timing_probe,
    start_texture_choice_client,
};
#[cfg(all(target_os = "macos", feature = "proving"))]
pub use camera::route_scale_replay;
pub use camera::{CameraRoute, RouteCheckpoint, RouteKey, RoutePose, SceneCamera};
#[cfg(all(feature = "draw-probe", not(target_arch = "wasm32")))]
pub use content::attach_cooked_scene_with_probe;
#[cfg(all(feature = "proving", not(target_arch = "wasm32")))]
pub use content::{CloudQualityError, apply_cloud_quality};
#[cfg(not(target_arch = "wasm32"))]
pub use content::{attach_cooked_scene, ray_traced_shadows_opt_in, selected_setup};
#[cfg(feature = "proving")]
pub use host::ExitEntities;
#[cfg(not(target_arch = "wasm32"))]
pub use host::WorldControls;
#[cfg(feature = "proving")]
#[doc(hidden)]
pub use host::field_in_view_share;
pub use host::{GameHost, GameReconstruction, GameScene, GameSetup, GameWorld, MeshRowSource};
pub use scene::{GameContent, RouteOverlay};
#[doc(hidden)]
pub use scene::{exit_authority, simulation_with_count};
#[doc(hidden)]
pub use showcase::{CookedValleyError, prepare_cooked_valley};
/// Authored valley configuration for qualification through the ordinary game host.
///
/// # Errors
/// Returns an invalid authored camera or placement.
#[cfg(all(target_os = "macos", feature = "draw-probe"))]
#[doc(hidden)]
pub fn valley_config(
    source: thrum_asset_gpu::CookedSource,
) -> Result<(SceneCamera, thrum_asset_gpu::CookedConfig), CookedValleyError> {
    showcase::valley_config(source)
}
#[cfg(all(
    target_os = "macos",
    feature = "proving",
    feature = "creation-counters"
))]
pub use window::CreationProof;
#[cfg(all(target_os = "macos", feature = "proving"))]
pub use window::{
    CAPTURE_OBSERVER_VARIABLE, NATIVE_RECOVERY_VARIABLE, NativeRecovery, RenderScaleTrace,
    RuntimeCaptureOutput, SceneCaptureRequest, StatusCapture, WindowMenu, WindowSolarSweep,
    capture_game, run_runtime_capture, run_scene_capture,
};
#[cfg(target_os = "macos")]
pub use window::{WindowGovernor, run_window};

#[doc(hidden)]
pub use forest_terrain::{
    BankBoulder, DrainagePatch, ForestValley, ForestValleyError, GroundClass, GroundSample,
    RiverDepths,
};
