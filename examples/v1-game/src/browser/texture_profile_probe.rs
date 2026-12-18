//! CONTENT-LOOP WP24's browser probe: open the portable recipe with or without its texture
//! compression opt-in, choose profiles from the enabled device before fetching, and report what
//! was fetched, what the loader made resident and the colour a submitted draw sampled.
use thrum_app::sky::StillWorld;
use thrum_asset::{BrowserFetch, DevClient, Profile};
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedDrawPath, CookedSource, LeaseRequest, MeshPlacement,
    RemoteFeed, profile_choice,
};
use thrum_render::{
    capabilities::{DeviceProfile, DeviceRecipe, DeviceRestriction, OpenedDevice},
    extract::{ExtractReport, RenderExtractor, SourceTick},
    present::SurfaceProfile,
    runtime::{FrameConfig, FrameError, FrameHost, SceneFrame, SceneSource},
    synthetic::{FrameLighting, SyntheticLight, SyntheticScene, SyntheticView},
};
use wasm_bindgen::prelude::*;

const EXTENT: [u32; 2] = [64, 64];
const MESH: &str = "meshes/rock";
const BASE: &str = "textures/base";
const FRAMES: usize = 600;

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
                direction_to_light: [0.0, 1.0, 0.0],
                irradiance: [1.0; 3],
            })),
        })
    }
}

fn removed(list: &str) -> Result<wgpu::Features, JsValue> {
    let mut features = wgpu::Features::empty();
    for name in list.split(',').filter(|name| !name.is_empty()) {
        features |= match name {
            "astc" => wgpu::Features::TEXTURE_COMPRESSION_ASTC,
            "bc" => wgpu::Features::TEXTURE_COMPRESSION_BC,
            other => return Err(JsValue::from_str(&format!("unknown family {other}"))),
        };
    }
    Ok(features)
}

fn names(profiles: &[Profile]) -> Vec<&'static str> {
    profiles.iter().map(|profile| profile.name()).collect()
}

/// Open a portable device (`compressed` opts into ASTC and BC, `remove` names families to take
/// away), fetch `origin`'s publication for the device's choice, draw its base colour on a mesh
/// and return a JSON report. `lease` also leases the base colour, which needs its portable companion.
///
/// # Errors
/// Returns device, fetch or rendering failures. A loader refusal is reported, not returned.
#[wasm_bindgen]
pub async fn qualify_texture_profiles(
    origin: String,
    compressed: bool,
    remove: String,
    lease: bool,
) -> Result<String, JsValue> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let restriction = DeviceRestriction {
        remove_features: removed(&remove)?,
        ..Default::default()
    };
    let OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = DeviceRecipe {
        profile: DeviceProfile::Portable,
        restriction: Some(&restriction),
        compressed_textures: compressed,
        ..Default::default()
    }
    .open(&instance, None)
    .await
    .map_err(error)?;
    let adapter = capabilities.adapter().clone();
    let enabled = device.features();
    // The ready point: an owned generation and ordered profiles before any fetch.
    let choice = profile_choice(capabilities.generation(), enabled, None);
    let mut client = DevClient::new(BrowserFetch, &origin).map_err(error)?;
    client.choose(&choice);
    let generation = client
        .poll()
        .await
        .map_err(error)?
        .ok_or_else(|| JsValue::from_str("no publication"))?;
    let manifest = generation.manifest();
    let variants: Vec<_> = Profile::ALL
        .into_iter()
        .filter_map(|profile| {
            let entry = manifest.resolve(BASE, &[profile])?;
            Some(serde_json::json!({
                "profile": profile.name(),
                "hash": entry.product.to_hex(),
                "fetched": generation.product(&entry.product).is_some(),
            }))
        })
        .collect();
    let head = generation.head();

    let mut config = CookedConfig::new(
        CookedSource::Remote(RemoteFeed::new(generation)),
        vec![MeshPlacement::new(MESH, BASE).on_ground()],
    );
    config.draw_path = CookedDrawPath::Direct;
    if lease {
        config.leased = vec![LeaseRequest {
            name: BASE.into(),
            dimension: wgpu::TextureDimension::D2,
        }];
    }
    let view = SyntheticView::perspective(
        [0.0, 1.2, 0.01],
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        0.9,
        1.0,
        0.05,
        20.0,
    )
    .map_err(error)?;
    let mut scene = SyntheticScene::grid(1).map_err(error)?;
    scene.view = view;
    scene.instances[0].deactivate();
    let mut host = FrameHost::new(
        &capabilities,
        &queue,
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
    let assets = CookedAssets::new(config).map_err(error)?;
    let stats = assets.stats();
    let lease = assets.lease();
    host.set_scene_contribution(Box::new(assets))
        .map_err(error)?;

    let mut frames = 0;
    let mut settled = 0;
    while frames < FRAMES {
        host.render_once().map_err(error)?;
        frames += 1;
        yield_tick().await?;
        let snapshot = stats.lock().map_err(error)?;
        if !snapshot.errors.is_empty() || snapshot.drawn == Some(head.generation) {
            settled += 1;
        }
        drop(snapshot);
        if settled >= 4 {
            break;
        }
    }
    let mut pending = host.begin_capture().map_err(error)?;
    let pixels = loop {
        if let Some(pixels) = host.try_finish_capture(&mut pending).map_err(error)? {
            break pixels;
        }
        yield_tick().await?;
    };
    // Mean of the central quarter, where the mesh covers the view.
    let [width, height] = EXTENT;
    let mut sum = [0_u64; 4];
    let mut count = 0_u64;
    for y in height / 4..height * 3 / 4 {
        for x in width / 4..width * 3 / 4 {
            let at = ((y * width + x) * 4) as usize;
            for (channel, total) in sum.iter_mut().enumerate() {
                *total += u64::from(pixels[at + channel]);
            }
            count += 1;
        }
    }
    let snapshot = stats.lock().map_err(error)?;
    let lent = lease.offered();
    let leased = lent
        .as_ref()
        .and_then(|set| set.products.first())
        .map(|product| {
            serde_json::json!({
                "hash": product.hash.to_hex(),
                "profile": product.profile.name(),
                "format": format!("{:?}", product.texture.format()),
                "device_generation": product.device_generation,
            })
        });
    let report = serde_json::json!({
        "adapter": {
            "name": adapter.name,
            "backend": format!("{:?}", adapter.backend),
            "device_type": format!("{:?}", adapter.device_type),
            "driver": adapter.driver,
        },
        "compressed": compressed,
        "removed": remove,
        "enabled": {
            "astc": enabled.contains(wgpu::Features::TEXTURE_COMPRESSION_ASTC),
            "bc": enabled.contains(wgpu::Features::TEXTURE_COMPRESSION_BC),
        },
        "limits_default": capabilities.limits() == &wgpu::Limits::default(),
        "choice": { "generation": choice.generation(), "textures": names(choice.textures()) },
        "live_choice": snapshot.profile_choice.as_ref().map(|live| names(live.textures())),
        "head": head.generation,
        "variants": variants,
        "drawn": snapshot.drawn,
        "drawn_base_colour": snapshot.drawn_placements.first().map(|p| p.base_colour.to_hex()),
        "draws": snapshot.indexed_direct_draws,
        "swap_profile": snapshot.swaps.last().and_then(|swap| swap.texture_profile).map(Profile::name),
        "swap_format": snapshot.swaps.last().and_then(|swap| swap.base_colour_formats.first()).map(|format| format!("{format:?}")),
        "leased": leased,
        "errors": snapshot.errors,
        "unavailable": snapshot.unavailable.as_ref().map(|u| serde_json::json!({
            "reader": u.reader, "name": u.name, "attempts": names(&u.attempts),
        })),
        "frames": frames,
        "centre_mean": sum.map(|total| total as f64 / count as f64),
        "capture_bytes": pixels.len(),
    });
    Ok(report.to_string())
}
