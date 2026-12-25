use std::mem::offset_of;

use super::*;
use crate::{Game, Scene};

/// What the scene lends, with nothing in it.
const LENT: &str = "
struct ViewRecord { unjittered_view_proj: mat4x4<f32>, previous_view_proj: mat4x4<f32>, camera_xyz_time: vec4<f32> }
struct ViewAuxRecord { inverse_view_proj: mat4x4<f32>, viewport_inv_viewport: vec4<f32> }
struct DirectionalLight { direction_to_light: vec4<f32> }
struct LateAir { transmission: vec3<f32>, scatter: vec3<f32> }
@group(0) @binding(0) var<uniform> view: ViewRecord;
@group(0) @binding(1) var<uniform> view_aux: ViewAuxRecord;
@group(1) @binding(0) var<uniform> light: DirectionalLight;
@group(1) @binding(12) var<uniform> scene_exposure: vec4<f32>;
fn scene_storage_scale() -> f32 { return scene_exposure.x; }
fn late_ambient(at: vec3<f32>, normal: vec3<f32>, open: f32) -> vec3<f32> { return normal * open; }
fn late_sunlight(at: vec3<f32>) -> vec3<f32> { return at; }
fn late_air(at: vec3<f32>, pixel: vec4<f32>) -> LateAir { return LateAir(at, pixel.xyz); }
";

#[test]
fn the_shader_reads_the_record_as_it_is_written() {
    use wgpu::naga;
    let module = naga::front::wgsl::parse_str(&gpu::source(LENT)).expect("WGSL");
    let mut checked = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    );
    checked.validate(&module).expect("a valid shader");
    let mut types = module.types.iter();
    let (_, sea) = types
        .find(|(_, ty)| ty.name.as_deref() == Some("Sea"))
        .expect("a record");
    let naga::TypeInner::Struct { members, span } = &sea.inner else {
        panic!("no struct");
    };
    let read: Vec<_> = members.iter().map(|m| m.offset as usize).collect();
    let written = [
        offset_of!(Sea, top),
        offset_of!(Sea, deep),
        offset_of!(Sea, drift),
    ];
    assert_eq!((read, *span as usize), (written.to_vec(), size_of::<Sea>()));
}

#[test]
fn the_billows_have_no_seam_and_every_size() {
    let picture = billows::picture();
    let side = billows::SIZE as usize;
    let texels: usize = (0..billows::LEVELS)
        .map(|level| (side >> level).pow(2))
        .sum();
    assert_eq!(picture.len(), texels);
    let steepest = |step: &dyn Fn(usize) -> (usize, usize)| {
        let across = (0..side).map(step);
        let apart = across.map(|(a, b)| picture[a].abs_diff(picture[b]));
        apart.max().unwrap_or(0)
    };
    let seam = steepest(&|at| (at * side, at * side + side - 1));
    let inside = steepest(&|at| (at * side + side / 2, at * side + side / 2 - 1));
    assert!(seam <= inside + 40, "{seam} over the seam, {inside} inside");
    let mean = picture[..side * side]
        .iter()
        .map(|&v| f64::from(v))
        .sum::<f64>();
    let mean = mean / (side * side) as f64 / 255.0;
    assert!((0.6..0.85).contains(&mean), "{mean}");
}

#[test]
fn only_a_game_that_starts_over_clouds_draws_them_and_another_is_told() {
    let game = |sky: Sky| {
        let game = Game::new("Sky").scene(move |scene: &mut Scene| scene.sky(sky));
        game.test().expect("a game")
    };
    let over = Sky::clear().over_clouds(-40.0);
    let sea = CloudSea::of(&game(over));
    assert!(sea.drawer().is_some());
    sea.show(&over, &game(over));
    assert_eq!(
        sea.shared.lock().expect("a sea").map(|sea| sea.top),
        Some(-40.0)
    );
    assert_eq!(sea.take_notice(), None);
    sea.show(&Sky::clear().open(), &game(over));
    assert!(sea.shared.lock().expect("no sea").is_none());

    let land = game(Sky::clear());
    let none = CloudSea::of(&land);
    assert!(none.drawer().is_none());
    none.show(&over, &land);
    let told = none.take_notice().expect("a notice");
    assert!(told.contains("over_clouds"), "{told}");
    none.show(&over, &land);
    assert_eq!(none.take_notice(), None, "it is told once");
}

#[cfg(target_os = "macos")]
mod metal;

#[cfg(target_os = "macos")]
#[test]
fn the_sky_goes_on_below_and_clouds_swallow_a_pillar() -> metal::Outcome {
    metal::below_the_horizon()
}

#[cfg(all(target_os = "macos", feature = "outdoors"))]
#[test]
fn an_open_sky_has_no_line_at_its_horizon_under_a_weather() -> metal::Outcome {
    metal::weather_below_the_horizon()
}
