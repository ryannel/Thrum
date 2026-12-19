//! PLATFORM-RUNTIME-WEB WP4's engine client: a small game hosted through `thrum_app::web`'s
//! `PageGame`, with or without the compressed-texture opt-in. It reads the device's profiles at
//! its ready point (`Game::prepare`), fetches CONTENT-LOOP WP24's fixture store for that choice,
//! draws its base colour, and fetches again for every profile notice after a restore. The
//! report says what it was told, what it fetched and what the loader drew.
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex},
};

use thrum_app::{
    Edits, Game, GameError, Gpu, Prepared,
    sky::StillWorld,
    web::{ControlTiming, DeviceOptions, DeviceProfiles, PageGame, PageRuntime},
};
use thrum_asset::{BrowserFetch, DevClient, Fetch, Profile, ProfileChoice, RemoteGeneration};
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedDrawPath, CookedSource, CookedStats, MeshPlacement,
    RemoteFeed,
};
use thrum_controls::Controls;
use thrum_render::{
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{FrameConfig, FrameError, FrameHost, SceneFrame, SceneSource},
    synthetic::{FrameLighting, SyntheticLight, SyntheticScene, SyntheticView},
};
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;

const MESH: &str = "meshes/rock";
const BASE: &str = "textures/base";

fn error(value: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&value.to_string())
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

fn profiles_json(profiles: DeviceProfiles) -> serde_json::Value {
    let families = profiles.families();
    serde_json::json!({
        "generation": profiles.generation(),
        "astc": families.contains(wgpu::Features::TEXTURE_COMPRESSION_ASTC),
        "bc": families.contains(wgpu::Features::TEXTURE_COMPRESSION_BC),
        "textures": names(profiles.choice(None).textures()),
    })
}

#[derive(Clone, Copy)]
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

#[derive(Clone, Default)]
struct NoEdits;

impl Edits for NoEdits {
    fn merge(self, _: Self) -> Self {
        Self
    }

    fn is_empty(&self) -> bool {
        true
    }
}

/// What the client knows, shared by its game, its notice callback and its fetch task.
#[derive(Default)]
struct Client {
    origin: String,
    /// Held between fetches; `None` while one is in flight.
    dev: Option<DevClient<BrowserFetch>>,
    /// A choice that arrived while a fetch was in flight, fetched next.
    pending: Option<ProfileChoice>,
    feed: Option<RemoteFeed>,
    stats: Option<Arc<Mutex<CookedStats>>>,
    ready: Option<serde_json::Value>,
    notices: Vec<serde_json::Value>,
    fetches: Vec<serde_json::Value>,
    fetch_failures: Vec<serde_json::Value>,
}

type Shared = Rc<RefCell<Client>>;

/// Record one fetched publication: its device generation, choice and which base colour
/// variants arrived.
fn fetched(generation: &RemoteGeneration) -> serde_json::Value {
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
    serde_json::json!({
        "device_generation": generation.choice().map(ProfileChoice::generation),
        "textures": generation.choice().map(|choice| names(choice.textures())),
        "head": generation.head().generation,
        "variants": variants,
    })
}

/// Fetch for `choice` and hand the publication to the loader's feed. A choice arriving while a
/// fetch is in flight is fetched after it.
fn fetch_for(shared: &Shared, choice: ProfileChoice) {
    let Some(mut dev) = shared.borrow_mut().dev.take() else {
        shared.borrow_mut().pending = Some(choice);
        return;
    };
    let shared = Rc::clone(shared);
    wasm_bindgen_futures::spawn_local(async move {
        let mut next = Some(choice);
        while let Some(choice) = next {
            dev.choose(&choice);
            let result = dev.poll().await;
            let mut client = shared.borrow_mut();
            match result {
                Ok(Some(generation)) => {
                    let mut record = fetched(&generation);
                    let accepted = client
                        .feed
                        .as_ref()
                        .is_some_and(|feed| feed.try_publish(generation));
                    record["accepted"] = accepted.into();
                    client.fetches.push(record);
                }
                Ok(None) => client.fetch_failures.push(serde_json::json!({
                    "device_generation": choice.generation(),
                    "error": "no publication",
                })),
                Err(failure) => client.fetch_failures.push(serde_json::json!({
                    "device_generation": choice.generation(),
                    "error": failure.to_string(),
                })),
            }
            next = client.pending.take();
        }
        shared.borrow_mut().dev = Some(dev);
    });
}

struct ChoiceGame {
    shared: Shared,
    controls: Controls,
}

impl Game for ChoiceGame {
    type World = StillWorld;
    type Scene = Overhead;
    type Edits = NoEdits;
    type Readback = ();

    async fn prepare<'a>(
        &'a mut self,
        gpu: Gpu<'a>,
        _world_advanced: Box<dyn Fn() + Send>,
    ) -> Result<Prepared<StillWorld, Overhead>, GameError> {
        let rejected = |error: &dyn std::fmt::Display| GameError::Rejected(error.to_string());
        // The ready point: the opened device's generation and families, before any fetch.
        let profiles = DeviceProfiles::of(gpu.capabilities);
        let origin = self.shared.borrow().origin.clone();
        self.shared.borrow_mut().ready = Some(profiles_json(profiles));
        let fetch = BrowserFetch;
        let families = profiles_json(profiles);
        // A marker request so the server's log orders the ready point before content.
        drop(
            fetch
                .get(&format!(
                    "{origin}/ready?generation={}&astc={}&bc={}",
                    profiles.generation(),
                    families["astc"],
                    families["bc"],
                ))
                .await,
        );
        let mut dev = DevClient::new(BrowserFetch, &origin).map_err(|e| rejected(&e))?;
        dev.choose(&profiles.choice(None));
        let generation = dev
            .poll()
            .await
            .map_err(|e| rejected(&e))?
            .ok_or_else(|| GameError::Rejected("no publication".into()))?;
        let mut record = fetched(&generation);
        record["accepted"] = true.into();
        let feed = RemoteFeed::new(generation);
        let mut config = CookedConfig::new(
            CookedSource::Remote(feed.clone()),
            vec![MeshPlacement::new(MESH, BASE).on_ground()],
        );
        config.draw_path = CookedDrawPath::Direct;
        let view = SyntheticView::perspective(
            [0.0, 1.2, 0.01],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            0.9,
            1.0,
            0.05,
            20.0,
        )
        .map_err(|e| rejected(&e))?;
        let mut scene = SyntheticScene::grid(1).map_err(|e| rejected(&e))?;
        scene.view = view;
        scene.instances[0].deactivate();
        let mut host = FrameHost::new(
            gpu.capabilities,
            gpu.queue,
            FrameConfig {
                render_extent: gpu.surface.extent,
                surface: Some(gpu.surface),
            },
            StillWorld::default(),
            Overhead(view),
            scene,
            1.0,
        )
        .await
        .map_err(|e| rejected(&e))?;
        let assets = CookedAssets::new(config).map_err(|e| rejected(&e))?;
        let stats = assets.stats();
        host.set_scene_contribution(Box::new(assets))
            .map_err(|e| rejected(&e))?;
        let mut client = self.shared.borrow_mut();
        client.fetches.push(record);
        client.dev = Some(dev);
        client.feed = Some(feed);
        client.stats = Some(stats);
        Ok(Prepared::inline(host))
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

    fn apply(_: &mut FrameHost<StillWorld, Overhead>, _: NoEdits) -> Result<(), GameError> {
        Ok(())
    }

    fn readback(_: &FrameHost<StillWorld, Overhead>) {}

    fn observe(&mut self, (): ()) {}
}

/// One hosted client and its report.
#[wasm_bindgen]
pub struct TextureChoiceClient {
    page: PageGame<ChoiceGame>,
    shared: Shared,
    opt_in: bool,
}

/// Host the WP4 client on `canvas` through `PageGame`, fetching from `origin`. `opt_in` asks
/// for compressed textures; `remove` names families (`astc`, `bc`) the first device omits.
///
/// # Errors
/// Returns the shell's device, surface or preparation failure.
#[wasm_bindgen]
pub async fn start_texture_choice_client(
    canvas: HtmlCanvasElement,
    origin: String,
    opt_in: bool,
    remove: String,
) -> Result<TextureChoiceClient, JsValue> {
    let shared: Shared = Rc::new(RefCell::new(Client {
        origin,
        ..Client::default()
    }));
    let game = ChoiceGame {
        shared: Rc::clone(&shared),
        controls: Controls::new(),
    };
    let mut options = DeviceOptions::compressed_textures(opt_in);
    options.remove_features = removed(&remove)?;
    let mut page = PageGame::with_options(
        canvas,
        thrum_render::capabilities::FIRST_DEVICE_GENERATION,
        game,
        ControlTiming::Immediate,
        options,
    )
    .await
    .map_err(error)?;
    let notices = Rc::clone(&shared);
    page.on_profile_notice(move |profiles| {
        notices.borrow_mut().notices.push(profiles_json(profiles));
        fetch_for(&notices, profiles.choice(None));
    });
    Ok(TextureChoiceClient {
        page,
        shared,
        opt_in,
    })
}

#[wasm_bindgen]
impl TextureChoiceClient {
    /// Drive one animation callback.
    ///
    /// # Errors
    /// Returns the shell's frame failure.
    pub fn frame(&mut self, now: f64) -> Result<(), JsValue> {
        self.page.frame(now)
    }

    /// Ask for a replacement device after loss.
    ///
    /// # Errors
    /// Refuses a healthy device or an attempt already preparing.
    pub fn request_graphics_recovery(&mut self) -> Result<(), JsValue> {
        self.page.request_graphics_recovery()
    }

    /// Remove `remove`'s families (`astc`, `bc`) from later replacements.
    ///
    /// # Errors
    /// Refuses an unknown family.
    pub fn restrict_replacements(&mut self, remove: &str) -> Result<(), JsValue> {
        self.page.shell.restrict_replacements(removed(remove)?);
        Ok(())
    }

    /// The shell's current profiles as JSON, or `None` while there is no choice.
    pub fn device_profiles(&self) -> Option<String> {
        self.page
            .shell
            .device_profiles()
            .map(|profiles| profiles_json(profiles).to_string())
    }

    /// Everything the client was told, fetched and drew, as JSON.
    ///
    /// # Errors
    /// Returns a poisoned loader statistics lock.
    pub fn report(&self) -> Result<String, JsValue> {
        let shell = &self.page.shell;
        let status = shell.status();
        let client = self.shared.borrow();
        let capabilities = shell.host().device_capabilities();
        let adapter = capabilities.adapter();
        let enabled = capabilities.features();
        let fault = shell.graphics_fault();
        let recovery_error = shell.recovery_error().map(str::to_owned);
        let loader = match &client.stats {
            Some(stats) => {
                let stats = stats.lock().map_err(error)?;
                serde_json::json!({
                    "drawn": stats.drawn,
                    "drawn_device_generation": stats.drawn_device_generation,
                    "drawn_base_colour": stats.drawn_placements.first().map(|p| p.base_colour.to_hex()),
                    "draws": stats.indexed_direct_draws,
                    "swaps": stats.swaps.len(),
                    "swap_profile": stats.swaps.last().and_then(|swap| swap.texture_profile).map(Profile::name),
                    "swap_format": stats.swaps.last().and_then(|swap| swap.base_colour_formats.first()).map(|format| format!("{format:?}")),
                    "live_choice": stats.profile_choice.as_ref().map(|live| serde_json::json!({
                        "generation": live.generation(), "textures": names(live.textures()),
                    })),
                    "errors": stats.errors,
                    "unavailable": stats.unavailable.as_ref().map(|u| serde_json::json!({
                        "reader": u.reader, "name": u.name, "attempts": names(&u.attempts),
                    })),
                })
            }
            None => serde_json::Value::Null,
        };
        Ok(serde_json::json!({
            "opt_in": self.opt_in,
            "adapter": {
                "name": status.adapter_name,
                "backend": format!("{:?}", adapter.backend),
                "device_type": format!("{:?}", adapter.device_type),
                "driver": adapter.driver,
            },
            "device_generation": capabilities.generation(),
            "enabled_features": format!("{enabled:?}"),
            "enabled": {
                "astc": enabled.contains(wgpu::Features::TEXTURE_COMPRESSION_ASTC),
                "bc": enabled.contains(wgpu::Features::TEXTURE_COMPRESSION_BC),
            },
            "shell": {
                "generation": status.generation,
                "recovery_attempts": status.recovery_attempts,
                "recovered": status.recovered,
                "presented": status.presented,
                "fault": fault,
                "recovering": shell.recovering(),
                "recovery_error": recovery_error,
                "restore_offered": fault.is_some() && !shell.recovering(),
                "profiles": shell.device_profiles().map(profiles_json),
            },
            "ready": client.ready,
            "notices": client.notices,
            "fetches": client.fetches,
            "fetch_failures": client.fetch_failures,
            "fetching": client.dev.is_none(),
            "loader": loader,
        })
        .to_string())
    }
}
