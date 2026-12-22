//! The cooked volume through the contribution a game uses, with the scene's Sun
//! optical depth on, so the cooked shader's cloud-factor variant draws it.
use std::{path::Path, time::Duration};
use thrum_core::{
    WorldEpoch,
    sim::{SnapshotId, WorldAdvance, WorldPublication},
};
use thrum_render::{
    atmosphere::{AtmosphereFrame, SunOpticalDepth},
    capabilities::DeviceCapabilities,
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{FrameConfig, FrameError, FrameHost, FrameWorld, SceneFrame, SceneSource},
    synthetic::{FrameLighting, SyntheticScene, SyntheticView},
};

use crate::{CookedAssets, CookedConfig, Drawn, VolumePlacement, await_drawn};

const PAGE: SourceTick = SourceTick {
    epoch: 1,
    tick: 0,
    timeline: 1,
};
const SIDE: u32 = 32;

struct World;
impl FrameWorld for World {
    type Page = SourceTick;
    fn source(&self) -> SourceTick {
        PAGE
    }
    fn has_current_page(&self) -> bool {
        true
    }
    fn is_threaded(&self) -> bool {
        false
    }
    fn advance(&mut self, _: Duration) -> Result<WorldAdvance, FrameError> {
        Ok(WorldAdvance {
            tick: 0,
            overload: None,
            completed_ticks: 0,
            queued_ticks: 0,
            projected_changes: 0,
            projection_lost_ticks: 0,
            skipped_publications: 0,
            recovered_publication: false,
            tick_cpu: Duration::ZERO,
        })
    }
    fn publication(&mut self) -> Result<WorldPublication<Self::Page>, FrameError> {
        Ok(WorldPublication {
            id: SnapshotId {
                epoch: WorldEpoch(1),
                tick: 0,
            },
            timeline: 1,
            page: PAGE,
        })
    }
    fn presentation_alpha_at(&self, _: Duration) -> f32 {
        1.0
    }
    fn display_phase_at(&self, _: Duration) -> f32 {
        1.0
    }
    fn is_interpolating(&self) -> bool {
        false
    }
    fn tick_due_time(&self) -> Option<Duration> {
        None
    }
}

struct Source(SyntheticView, FrameLighting);
impl SceneSource<SourceTick> for Source {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        into.extract(*page, [0.0; 3], |_| {})
    }
    fn frame(
        &self,
        _: SourceTick,
        _: f32,
        _: [u32; 2],
        _: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        Ok(SceneFrame {
            view: self.0,
            lighting: self.1,
        })
    }
}

/// The frame's captured pixels, drawn with the named cooked volume, or without
/// the cooked contribution when `volume` is `None`. `cloud` is the Sun optical
/// depth of the cloud layer above the volume.
fn draw(
    caps: &DeviceCapabilities,
    queue: &wgpu::Queue,
    volume: Option<&str>,
    cloud: f32,
) -> Vec<u8> {
    // Looking up at the volume with the Sun behind it, so the brightest sky
    // fills the frame behind the volume.
    let view = SyntheticView::perspective(
        [0.0, 2.0, 6.0],
        [0.0, 6.0, 0.0],
        [0.0, 1.0, 0.0],
        0.9,
        1.0,
        0.1,
        4000.0,
    )
    .expect("camera");
    let lighting = FrameLighting::Atmosphere(
        AtmosphereFrame::new([0.0, 0.5547, -0.8321], 100_000.0, [1.0; 3], 2.0, 1).expect("Sun"),
    );
    let mut scene = SyntheticScene::grid(1).expect("scene");
    scene.view = view;
    scene.instances[0].deactivate();
    scene.sun_optical_depth = Some(
        SunOpticalDepth::new(
            [2, 2],
            &[cloud; 4],
            20.0,
            [-64.0, -64.0, 64.0, 64.0],
            0.1,
            1,
        )
        .expect("Sun optical depth"),
    );
    let mut host = pollster::block_on(FrameHost::new(
        caps,
        queue,
        FrameConfig {
            render_extent: [SIDE; 2],
            surface: None,
        },
        World,
        Source(view, lighting),
        scene,
        1.0,
    ))
    .expect("host");
    let Some(name) = volume else {
        return host.capture_pixels().expect("sky frame");
    };
    let mut config = CookedConfig::new(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cloud-volumes"),
        Vec::new(),
    );
    let scale = 4.0;
    config.volume = Some(VolumePlacement {
        name: name.into(),
        transform: glam::Mat4::from_scale_rotation_translation(
            glam::Vec3::splat(scale),
            glam::Quat::IDENTITY,
            glam::Vec3::new(-scale * 0.5, 4.0, -scale * 0.5),
        )
        .to_cols_array_2d(),
        extinction: 4.0,
        steps: 16,
        light_steps: 4,
    });
    let cooked = CookedAssets::new(config).expect("cooked");
    let stats = cooked.stats();
    host.set_scene_contribution(Box::new(cooked))
        .expect("cooked contribution");
    if let Err(error) = await_drawn(&mut host, &stats, Drawn::Any) {
        panic!("cooked volume never drew: {error}");
    }
    host.capture_pixels().expect("volume frame")
}

fn luminance(pixels: &[u8]) -> u64 {
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|texel| texel[..3].iter().map(|&c| u64::from(c)).sum::<u64>())
        .sum()
}

#[test]
fn a_cloud_shadowed_cooked_volume_keeps_the_sky_when_empty_and_darkens_it_when_dense() {
    let Some(thrum_test_support::Opened {
        gpu, device, queue, ..
    }) = thrum_test_support::open(
        "cloud-shadowed cooked volume",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    )
    else {
        return;
    };
    let caps = DeviceCapabilities::capture(&gpu.adapter, &device, 1);
    // Under a thick cloud layer the volume's Sun term is the cloud factor's
    // to remove: only the cloud-factor variant lets density darken the sky.
    let shade = 8.0;
    let sky = draw(&caps, &queue, None, shade);
    let clear = draw(&caps, &queue, Some("volumes/clear"), shade);
    let dense = draw(&caps, &queue, Some("volumes/dense"), shade);
    let sunlit = draw(&caps, &queue, Some("volumes/dense"), 0.0);
    eprintln!(
        "luminance sky={} clear={} dense={} dense without cloud shade={}",
        luminance(&sky),
        luminance(&clear),
        luminance(&dense),
        luminance(&sunlit)
    );
    assert!(clear == sky, "zero density changed the sky");
    assert!(
        luminance(&dense) < luminance(&sky),
        "density did not darken the sky"
    );
    assert!(
        luminance(&dense) < luminance(&sunlit),
        "the cloud layer's Sun optical depth did not reach the cooked volume"
    );
}

#[test]
fn placed_material_keeps_legacy_lanes_when_detail_is_neutral() {
    use crate::{CookedMaterial, MeshPlacement};

    let material = CookedMaterial {
        base_colour: [0.4, 0.3, 0.2, 1.0],
        roughness: 0.71,
        metalness: 0.13,
    };
    let placement = MeshPlacement::new("rock", "stone").material(material);
    let neutral = super::material_record(&placement);
    assert_eq!(neutral.base_rgba, material.base_colour);
    assert_eq!(neutral.surface, [1.0, 0.71, 0.13, 1.0]);
    assert_eq!(neutral.flags, [0; 4]);
    let detail = super::material_record(
        &placement
            .clone()
            .detail_normal("strata")
            .detail_relief(4.0, 0.6),
    );
    assert_eq!(detail.base_rgba, neutral.base_rgba);
    assert_eq!(detail.surface, [1.0, 0.71, 0.13, 0.6]);
    assert_eq!(detail.flags, [0, 4.0_f32.to_bits(), 0, 0]);
    let muted = super::material_record(&placement.detail_normal("strata").detail_relief(4.0, 0.0));
    assert_eq!(bytemuck::bytes_of(&muted), bytemuck::bytes_of(&neutral));
}

#[test]
fn material_occlusion_encodes_its_factor_and_occlusion_only_flag_on_every_placement_kind() {
    use crate::{CookedMaterial, FoliageBatch, MeshPlacement, SkinnedPlacement};

    // Three-field struct literals keep compiling.
    let material = CookedMaterial {
        base_colour: [0.4, 0.3, 0.2, 1.0],
        roughness: 0.71,
        metalness: 0.13,
    };
    let rock = MeshPlacement::new("rock", "stone").material(material);
    assert_eq!(rock.occlusion, 1.0);
    assert_eq!(rock.occlusion_texture, None);
    let plain = super::material_record(&rock);
    assert_eq!(plain.surface[0], 1.0);
    assert_eq!(plain.flags[0] & super::OCCLUSION_ONLY, 0);

    let factor = super::material_record(&rock.clone().occlusion(0.4));
    assert_eq!(factor.surface, [0.4, 0.71, 0.13, 1.0]);
    assert_eq!(
        factor.flags, [0; 4],
        "a factor alone binds no occlusion texture"
    );

    let mapped = rock
        .clone()
        .occlusion(0.8)
        .occlusion_texture("textures/rock_ao.linear")
        .detail_normal("strata")
        .detail_relief(4.0, 0.6);
    let record = super::material_record(&mapped);
    assert_eq!(record.surface, [0.8, 0.71, 0.13, 0.6]);
    assert_eq!(
        record.flags,
        [1, 4.0_f32.to_bits(), 0, 0],
        "detail lanes are kept"
    );

    let skin = SkinnedPlacement::new(
        rock.clone()
            .occlusion(0.5)
            .occlusion_texture("textures/hide_ao.linear"),
        "skeletons/deer",
        "clips/walk",
    );
    let skinned = super::skin_material_record(&skin);
    assert_eq!(skinned.surface, [0.5, 0.71, 0.13, 1.0]);
    assert_eq!(skinned.flags[0], 1);
    let bare_skin = super::skin_material_record(&SkinnedPlacement::new(
        rock.clone(),
        "skeletons/deer",
        "clips/walk",
    ));
    assert_eq!(bare_skin.surface[0], 1.0);
    assert_eq!(bare_skin.flags[0], 0);

    // A foliage batch binds the record its placement builds.
    let fern = rock
        .occlusion(0.6)
        .occlusion_texture("textures/fern_ao.linear")
        .foliage(FoliageBatch {
            wind_mask: "textures/fern_wind".into(),
            wind: [0.0; 2],
            cutout: false,
            instances: Vec::new(),
        });
    let foliage = super::material_record(&fern);
    assert_eq!(foliage.surface[0], 0.6);
    assert_eq!(foliage.flags[0], 1);
}

#[test]
fn material_occlusion_factors_outside_zero_to_one_are_refused_by_name() {
    use crate::{MeshPlacement, PlacementFault};

    for factor in [0.0, 0.25, 1.0] {
        MeshPlacement::new("rock", "stone")
            .occlusion(factor)
            .check(0)
            .expect("a factor within 0–1");
    }
    for factor in [-0.01, 1.01, f32::NAN, f32::INFINITY] {
        let refused = MeshPlacement::new("rock", "stone")
            .occlusion(factor)
            .check(3)
            .expect_err("a factor outside 0–1");
        assert_eq!(refused.index, 3);
        assert!(matches!(refused.fault, PlacementFault::Occlusion(_)));
        assert!(
            refused.to_string().contains("material occlusion"),
            "{refused}"
        );
    }
}

#[test]
fn material_occlusion_glue_compiles_legacy_and_occlusion_hooks_and_keeps_flags() {
    const STUB: &str = "
struct MaterialRecord {
    base: vec4<f32>,
    emissive_cutoff: vec4<f32>,
    surface: vec4<f32>,
    flags: vec4<u32>,
    texture_layers: vec4<u32>,
    transmission: vec4<f32>,
}
struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world_position: vec3<f32>,
    @location(2) normal: vec3<f32>,
}
@group(0) @binding(0) var<storage, read_write> out: array<MaterialRecord>;
@fragment fn shade(input: VertexOutput) -> @location(0) vec4<f32> {
    let material = cooked_hooked_material(out[0], input);
    out[1] = material;
    return material.base;
}
";
    let glue = include_str!("../material.wgsl");
    // The glue keeps flags whole and carries occlusion through surface.x.
    assert!(glue.contains("var result = record;"));
    assert!(!glue.contains("result.flags"));
    assert!(glue.contains(
        "result.surface.x = clamp(cooked_glue_finite(hooked.occlusion, given.occlusion), 0.0, 1.0);"
    ));
    for hook in [
        // A legacy hook that edits factors without naming occlusion.
        "fn cooked_surface(surface: CookedSurface, point: CookedSurfacePoint) -> CookedSurface {
            var out = surface;
            out.roughness = 0.5 + 0.1 * point.uv.x;
            out.base_colour = vec4(out.base_colour.rgb * 0.9, out.base_colour.a);
            return out;
        }",
        // A hook that supplies material occlusion.
        "fn cooked_surface(surface: CookedSurface, point: CookedSurfacePoint) -> CookedSurface {
            var out = surface;
            out.occlusion = surface.occlusion * mix(0.3, 1.0, saturate(point.world.y));
            return out;
        }",
    ] {
        let source = format!("{STUB}\n{glue}\n{hook}");
        let module = wgpu::naga::front::wgsl::parse_str(&source).expect("hooked material WGSL");
        wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("valid hooked material");
    }
}
