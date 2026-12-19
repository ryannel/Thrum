//! COOKED-DRAW WP7.3's browser probe: draw generated foliage, crown batches and a placement that
//! share sampled products, and report the submitted generation's sampled texture total with what
//! each draw actually bound, on a fresh device and after a forced Portable recovery.
use std::sync::{Arc, Mutex};

use thrum_app::sky::StillWorld;
use thrum_asset::{BrowserFetch, DevClient, Profile};
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedDrawPath, CookedSource, CookedStats, CrownImpostorBatch,
    CrownView, CrownViewTable, FoliageBatch, FoliageInstance, LeaseRequest, MeshPlacement,
    ProductLease, RemoteFeed, profile_choice,
};
use thrum_render::{
    capabilities::{DeviceProfile, DeviceRecipe, OpenedDevice},
    extract::{ExtractReport, RenderExtractor, SourceTick},
    present::SurfaceProfile,
    runtime::{FrameConfig, FrameError, FrameHost, SceneFrame, SceneSource},
    synthetic::{FrameLighting, SyntheticLight, SyntheticScene, SyntheticView},
};
use wasm_bindgen::prelude::*;

const EXTENT: [u32; 2] = [96, 96];
const MESH: &str = "meshes/rock";
const BASE: &str = "textures/base";
const DETAIL: &str = "textures/detail";
const LEAF: &str = "textures/leaf";
const MASK: &str = "textures/mask";
const CROWN: &str = "textures/crown";
const CROWN_DATA: &str = "textures/crown_data";
const UNUSED: &str = "textures/unused";
const FRAMES: usize = 900;

fn error(value: impl std::fmt::Debug) -> JsValue {
    JsValue::from_str(&format!("{value:?}"))
}

async fn yield_tick() -> Result<(), JsValue> {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(window) = web_sys::window() {
            drop(window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 1));
        } else {
            drop(resolve.call0(&JsValue::UNDEFINED));
        }
    });
    drop(wasm_bindgen_futures::JsFuture::from(promise).await?);
    Ok(())
}

struct Overhead(SyntheticView);

impl SceneSource<SourceTick> for Overhead {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        into.extract(*page, [0.0; 3], |_| {})
    }

    fn frame(
        &self,
        _: SourceTick,
        _: f32,
        _: [u32; 2],
        lighting: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        Ok(SceneFrame {
            view: self.0,
            lighting: lighting.unwrap_or(FrameLighting::Diagnostic(SyntheticLight {
                direction_to_light: [0.0, 1.0, 0.3],
                irradiance: [1.0; 3],
            })),
        })
    }
}

fn names(profiles: &[Profile]) -> Vec<&'static str> {
    profiles.iter().map(|profile| profile.name()).collect()
}

fn plants(first: u64, x: f32) -> Vec<FoliageInstance> {
    (0..3_u8)
        .map(|index| FoliageInstance {
            id: first + u64::from(index),
            root: [x, 0.0, -1.0 - f32::from(index)],
            scale: 0.4,
            yaw_degrees: 30.0 * f32::from(index),
        })
        .collect()
}

fn crown(species: &str, id: u64, x: f32) -> Result<CrownImpostorBatch, JsValue> {
    let table = CrownViewTable::new(
        [0.0, 1.0, 0.0],
        [128, 128],
        vec![CrownView {
            direction: [0.0, 0.0, 1.0],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            extent_m: [2.0, 2.0],
            depth_m: [-1.0, 1.0],
            tile: [0, 0, 128, 128],
        }],
        vec![[0, 0, 0]],
    )
    .map_err(error)?;
    Ok(CrownImpostorBatch {
        species: species.into(),
        colour_atlas: CROWN.into(),
        data_atlas: CROWN_DATA.into(),
        view_table: Arc::new(table),
        instances: vec![FoliageInstance {
            id,
            root: [x, 0.0, -6.0],
            scale: 1.0,
            yaw_degrees: 0.0,
        }],
        max_proj_px: 1.0e6,
        hysteresis_px: 0.0,
        transition_band_px: (0.0, 0.0),
        colour_factor: [1.0; 4],
        roughness: 0.8,
        wind: [0.0, 0.0],
        casts_shadows: false,
    })
}

/// A placement with a detail map, foliage batches sharing a mask, one whose mask is the
/// placement's colour product, two crown batches sharing both atlases, and an unused lease.
fn config(feed: RemoteFeed) -> Result<CookedConfig, JsValue> {
    let foliage = |mask: &str, first, x| {
        MeshPlacement::new(MESH, LEAF).foliage(FoliageBatch {
            wind_mask: mask.into(),
            wind: [0.0, 0.0],
            cutout: false,
            instances: plants(first, x),
        })
    };
    let mut config = CookedConfig::new(
        CookedSource::Remote(feed),
        vec![
            MeshPlacement::new(MESH, BASE)
                .at([0.0, 0.0, -2.0])
                .on_ground()
                .detail_normal(DETAIL),
            foliage(MASK, 0x7_0100, -1.5),
            foliage(MASK, 0x7_0200, -0.5),
            foliage(BASE, 0x7_0300, 1.0),
        ],
    );
    config.crown_impostors = vec![crown("near", 0x7_1000, -2.0)?, crown("far", 0x7_1001, 2.0)?];
    config.leased = vec![LeaseRequest {
        name: UNUSED.into(),
        dimension: wgpu::TextureDimension::D2,
    }];
    config.draw_path = CookedDrawPath::Direct;
    Ok(config)
}

async fn open(generation: u64, compressed: bool) -> Result<OpenedDevice, JsValue> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    DeviceRecipe {
        profile: DeviceProfile::Portable,
        generation,
        compressed_textures: compressed,
        ..Default::default()
    }
    .open(&instance, None)
    .await
    .map_err(error)
}

/// What the submitted generation on `device` bound and totalled.
fn observe(
    stats: &CookedStats,
    lease: &ProductLease,
    opened: &OpenedDevice,
    head: u64,
    after: usize,
) -> serde_json::Value {
    let adapter = opened.capabilities.adapter();
    let lent = lease.offered();
    let swap = stats.swaps.last();
    serde_json::json!({
        "adapter": {
            "name": adapter.name,
            "backend": format!("{:?}", adapter.backend),
            "device_type": format!("{:?}", adapter.device_type),
            "driver": adapter.driver,
        },
        "device": opened.capabilities.generation(),
        "enabled": {
            "astc": opened.device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_ASTC),
            "bc": opened.device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC),
        },
        "head": head,
        "drawn": stats.drawn,
        "drawn_device": stats.drawn_device_generation,
        "choice": stats.profile_choice.as_ref().map(|choice| names(choice.textures())),
        "total": stats.draw_residency.sampled_textures,
        "swaps": stats.swaps.len(),
        "swaps_before": after,
        "swap": swap.map(|swap| serde_json::json!({
            "generation": swap.generation,
            "uploaded_bytes": swap.uploaded_bytes,
            "texture_profile": swap.texture_profile.map(Profile::name),
            "base_colour_formats": swap.base_colour_formats.iter().map(|f| format!("{f:?}")).collect::<Vec<_>>(),
        })),
        "placements": stats.drawn_placements.iter().map(|placed| serde_json::json!({
            "base_colour": placed.base_colour.to_hex(),
            "detail": placed.detail_normal.map(|(hash, profile)| (hash.to_hex(), profile.name())),
        })).collect::<Vec<_>>(),
        "leased": lent.as_ref().map(|set| set.products.iter().map(|product| serde_json::json!({
            "name": product.name,
            "hash": product.hash.to_hex(),
            "profile": product.profile.name(),
            "format": format!("{:?}", product.texture.format()),
            "device": product.device_generation,
        })).collect::<Vec<_>>()),
        "foliage": stats.foliage_draws.as_ref().map(|draws| serde_json::json!({
            "forward": draws.forward,
            "impostor_draws": draws.impostor_draws,
            "resident_atlas_bytes": draws.resident_atlas_bytes,
        })),
        "rigid_draws": stats.indexed_direct_draws,
        "errors": stats.errors,
    })
}

type Host = FrameHost<StillWorld, Overhead>;

/// Render until `device` has drawn `head` and submitted `settle` further frames.
async fn draw(
    host: &mut Host,
    stats: &Arc<Mutex<CookedStats>>,
    device: u64,
    head: u64,
    swaps: usize,
) -> Result<(), JsValue> {
    let mut settled = 0;
    for _ in 0..FRAMES {
        host.render_once().map_err(error)?;
        yield_tick().await?;
        let snapshot = stats.lock().map_err(error)?;
        if !snapshot.errors.is_empty() {
            return Err(JsValue::from_str(&format!("loader: {:?}", snapshot.errors)));
        }
        if snapshot.drawn == Some(head)
            && snapshot.drawn_device_generation == Some(device)
            && snapshot.swaps.len() > swaps
        {
            settled += 1;
        }
        drop(snapshot);
        if settled >= 6 {
            return Ok(());
        }
    }
    Err(JsValue::from_str(&format!(
        "device {device} never drew {head}"
    )))
}

/// Open a portable device (`compressed` opts into ASTC and BC), fetch `origin`'s publication for
/// its choice and draw it. With `recover`, then replace the device with a portable one at the
/// unchanged `HEAD`, report the totals observed while it restages, and draw again.
///
/// # Errors
/// Returns device, fetch, loader or rendering failures.
#[wasm_bindgen]
pub async fn qualify_draw_residency(
    origin: String,
    compressed: bool,
    recover: bool,
) -> Result<String, JsValue> {
    let first = open(1, compressed).await?;
    let choice = profile_choice(
        first.capabilities.generation(),
        first.device.features(),
        None,
    );
    let mut client = DevClient::new(BrowserFetch, &origin).map_err(error)?;
    client.choose(&choice);
    let generation = client
        .poll()
        .await
        .map_err(error)?
        .ok_or_else(|| JsValue::from_str("no publication"))?;
    let head = generation.head().generation;
    let feed = RemoteFeed::new(generation);
    let view = SyntheticView::perspective(
        [0.0, 2.5, 4.0],
        [0.0, 0.5, -3.0],
        [0.0, 1.0, 0.0],
        0.95,
        1.0,
        0.05,
        40.0,
    )
    .map_err(error)?;
    let mut scene = SyntheticScene::grid(1).map_err(error)?;
    scene.view = view;
    scene.instances[0].deactivate();
    let mut host = FrameHost::new(
        &first.capabilities,
        &first.queue,
        FrameConfig {
            render_extent: EXTENT,
            surface: Some(SurfaceProfile {
                format: wgpu::TextureFormat::Bgra8Unorm,
                extent: EXTENT,
            }),
        },
        StillWorld::default(),
        Overhead(view),
        scene,
        1.0,
    )
    .await
    .map_err(error)?;
    let assets = CookedAssets::new(config(feed.clone())?).map_err(error)?;
    let stats = assets.stats();
    let lease = assets.lease();
    host.set_scene_contribution(Box::new(assets))
        .map_err(error)?;
    draw(&mut host, &stats, first.capabilities.generation(), head, 0).await?;
    let mut arms = vec![observe(
        &*stats.lock().map_err(error)?,
        &lease,
        &first,
        head,
        0,
    )];
    let mut lost = Vec::new();
    if recover {
        let second = open(2, false).await?;
        let inputs = host.device_prepare_inputs().map_err(error)?;
        let mut candidate = inputs
            .prepare(&second.capabilities, &second.queue, None)
            .await
            .map_err(error)?;
        first.device.destroy();
        host.publish_device(&mut candidate).map_err(error)?;
        let swaps = stats.lock().map_err(error)?.swaps.len();
        // Until the portable fetch arrives, nothing of the lost generation is current.
        for _ in 0..4 {
            host.render_once().map_err(error)?;
            yield_tick().await?;
            let snapshot = stats.lock().map_err(error)?;
            lost.push(serde_json::json!({
                "drawn": snapshot.drawn,
                "drawn_device": snapshot.drawn_device_generation,
                "total": snapshot.draw_residency.sampled_textures,
                "leased": lease.offered().is_some(),
            }));
        }
        let portable = profile_choice(
            second.capabilities.generation(),
            second.device.features(),
            None,
        );
        client.choose(&portable);
        let refetched = client
            .poll()
            .await
            .map_err(error)?
            .ok_or_else(|| JsValue::from_str("no publication after recovery"))?;
        if refetched.head().generation != head {
            return Err(JsValue::from_str("HEAD moved during recovery"));
        }
        if !feed.try_publish(refetched) {
            return Err(JsValue::from_str("the portable fetch was refused"));
        }
        draw(
            &mut host,
            &stats,
            second.capabilities.generation(),
            head,
            swaps,
        )
        .await?;
        arms.push(observe(
            &*stats.lock().map_err(error)?,
            &lease,
            &second,
            head,
            swaps,
        ));
    }
    Ok(serde_json::json!({
        "choice": names(choice.textures()),
        "arms": arms,
        "lost": lost,
    })
    .to_string())
}
