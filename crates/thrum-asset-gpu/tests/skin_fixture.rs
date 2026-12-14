use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use thrum_asset::{AssetStore, Head, Profile};
use thrum_asset_gpu::{
    AnimationSample, CookedAssets, CookedConfig, CookedDrawPath, CookedStats, MeshPlacement,
    SkinnedPlacement, SkinningRequest,
};
use thrum_cook::{CookConfig, Cooker, Durability, Quality, demo};
use thrum_render::{
    present::SurfaceProfile,
    runtime::{FrameConfig, FrameHost},
    synthetic::{SyntheticScene, SyntheticView},
};
use thrum_test_support::{Opened, Restriction, Scratch};

use super::static_scene::{Source, World};

pub(super) const EXTENT: [u32; 2] = [96; 2];
pub(super) type Host = FrameHost<World, Source>;
pub(super) type Driver = Arc<Mutex<AnimationSample>>;

pub(super) fn open(test: &str) -> Option<Opened> {
    thrum_test_support::open(
        test,
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &Restriction::default(),
    )
}

pub(super) fn source() -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/fauna/strip.thanim"),
    )
    .expect("authored twelve-joint fixture")
}

pub(super) fn cook(scratch: &Scratch, source: &str) -> (AssetStore, Head) {
    let assets = scratch.join("assets");
    fs::create_dir_all(assets.join("meshes")).expect("meshes");
    fs::write(assets.join("strip.thanim"), source).expect("fixture source");
    demo::write_checker_png(&assets.join("white.png"), 1, [230; 3]).expect("colour");
    demo::write_grid_gltf(&assets.join("meshes"), "ground", 1, 0.0).expect("static mesh");
    cook_current(scratch)
}

pub(super) fn cook_current(scratch: &Scratch) -> (AssetStore, Head) {
    let store = AssetStore::new(scratch.join("store"));
    let mut cooker = Cooker::open(CookConfig {
        source: scratch.join("assets"),
        store: store.root().to_path_buf(),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("cooker");
    let report = cooker.cook_all().expect("cook");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    (store, report.published.expect("published rig"))
}

pub(super) fn view() -> SyntheticView {
    SyntheticView::perspective(
        [0.0, 0.0, 3.0],
        [0.0; 3],
        [0.0, 1.0, 0.0],
        0.72,
        1.0,
        0.1,
        32.0,
    )
    .expect("camera")
}

pub(super) fn host(
    device: &Opened,
    root: PathBuf,
    placements: &[([f32; 3], Driver)],
    static_mesh: bool,
) -> (Host, Arc<Mutex<CookedStats>>) {
    host_detail(device, root, placements, static_mesh, None, false)
}

pub(super) fn host_detail(
    device: &Opened,
    root: PathBuf,
    placements: &[([f32; 3], Driver)],
    static_mesh: bool,
    detail: Option<&str>,
    sun_shadows: bool,
) -> (Host, Arc<Mutex<CookedStats>>) {
    host_with_mesh(
        device,
        root,
        placements,
        static_mesh.then(ground),
        detail,
        sun_shadows,
    )
}

pub(super) fn ground() -> MeshPlacement {
    MeshPlacement::new("meshes/ground", "white")
        .scale(0.06)
        .rotate_degrees([1.0, 0.0, 0.0], 90.0)
        .at([0.0, -0.8, 0.0])
}

pub(super) fn host_with_skinning(
    device: &Opened,
    root: PathBuf,
    placements: &[([f32; 3], Driver)],
    skinning: SkinningRequest,
) -> (Host, Arc<Mutex<CookedStats>>) {
    host_with_mesh_and_skinning(device, root, placements, None, None, false, skinning)
}

pub(super) fn host_with_mesh(
    device: &Opened,
    root: PathBuf,
    placements: &[([f32; 3], Driver)],
    static_mesh: Option<MeshPlacement>,
    detail: Option<&str>,
    sun_shadows: bool,
) -> (Host, Arc<Mutex<CookedStats>>) {
    host_with_mesh_and_skinning(
        device,
        root,
        placements,
        static_mesh,
        detail,
        sun_shadows,
        SkinningRequest::Auto,
    )
}

fn host_with_mesh_and_skinning(
    device: &Opened,
    root: PathBuf,
    placements: &[([f32; 3], Driver)],
    static_mesh: Option<MeshPlacement>,
    detail: Option<&str>,
    sun_shadows: bool,
    skinning: SkinningRequest,
) -> (Host, Arc<Mutex<CookedStats>>) {
    let view = if sun_shadows {
        view()
            .with_sun_shadow_profile(1, 8.0)
            .expect("short caster witness")
    } else {
        view()
    };
    #[cfg(feature = "draw-probe")]
    let view = if sun_shadows {
        view.with_sun_shadow_readback()
    } else {
        view
    };
    let mut scene = SyntheticScene::grid(1).expect("scene");
    scene.view = view;
    scene.sun_shadows = sun_shadows;
    scene.instances[0].deactivate();
    let surface = SurfaceProfile {
        format: wgpu::TextureFormat::Bgra8Unorm,
        extent: EXTENT,
    };
    let config = FrameConfig {
        render_extent: EXTENT,
        surface: Some(surface),
    };
    let mut host = pollster::block_on(FrameHost::new(
        &device.capabilities,
        &device.queue,
        config,
        World,
        Source(view),
        scene,
        1.0,
    ))
    .expect("host");
    let mut config = CookedConfig::new(root, static_mesh.into_iter().collect());
    config.draw_path = CookedDrawPath::Direct;
    config.skinning = skinning;
    config.skinned = placements
        .iter()
        .map(|(origin, driver)| {
            let driver = Arc::clone(driver);
            let mesh = MeshPlacement::new("strip/skin", "white").at(*origin);
            let mesh = if let Some(name) = detail {
                mesh.detail_normal(name)
            } else {
                mesh
            };
            SkinnedPlacement::new(mesh, "strip/skeleton", "strip/clip")
                .driven_by(move |_| *driver.lock().expect("pose"))
        })
        .collect();
    let assets = CookedAssets::new(config).expect("assets");
    let stats = assets.stats();
    host.set_scene_contribution(Box::new(assets))
        .expect("attach");
    (host, stats)
}

pub(super) fn motion_frame(
    host: &mut Host,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> Vec<[f32; 2]> {
    let (texture, buffer) =
        thrum_test_support::wait::until("skin frame", Duration::from_secs(2), || {
            let advanced = host.advance(Duration::from_secs(3)).expect("advance");
            if !advanced.can_acquire_serial() {
                return None;
            }
            let frame = advanced.encode_scene().expect("encode");
            if !frame.can_acquire_surface() {
                return None;
            }
            let texture = frame
                .reconstruction_motion_witness()
                .expect("real motion input")
                .clone();
            assert!(frame.submit(None).expect("submit").submitted);
            let buffer = thrum_test_support::readback::texture(
                device,
                queue,
                &texture,
                thrum_test_support::readback::Mip::level(0),
                ..,
            );
            Some((texture, buffer))
        });
    let row = texture.width() as usize * 4;
    buffer
        .chunks_exact(row)
        .take(EXTENT[1] as usize)
        .flat_map(|line| {
            line[..EXTENT[0] as usize * 4]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| {
                    [
                        half::f16::from_le_bytes([p[0], p[1]]).to_f32(),
                        half::f16::from_le_bytes([p[2], p[3]]).to_f32(),
                    ]
                })
        })
        .collect()
}

pub(super) fn pixel(position: glam::Vec3) -> glam::Vec2 {
    let vp = glam::Mat4::from_cols_array_2d(&view().view_proj_columns());
    let p = vp * position.extend(1.0);
    glam::Vec2::new(0.5 + 0.5 * p.x / p.w, 0.5 - 0.5 * p.y / p.w) * EXTENT[0] as f32
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "fixture projection is strictly inside the 96-pixel extent"
)]
pub(super) fn at(image: &[[f32; 2]], p: glam::Vec2) -> glam::Vec2 {
    glam::Vec2::from_array(image[p.y as usize * EXTENT[0] as usize + p.x as usize])
}
