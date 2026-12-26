//! A game made ready to draw: its world, its pictures and the renderer over them.

use std::{
    cell::{Cell, RefCell},
    sync::Arc,
    time::Duration,
};

use thrum_app::GameError;
use thrum_core::sim::PublicationPage;
#[cfg(thrum_flat)]
use thrum_render::runtime::FrameError;
use thrum_render::runtime::{FrameHost, SceneSource, SpriteSceneRequests};

#[cfg(feature = "ui")]
use super::interface;
#[cfg(feature = "dev")]
use super::overlay;
#[cfg(target_os = "macos")]
use super::watched;
use super::{
    AssetReader, Gpu, Hosted, Prepared, Retained, SceneState, Solid, Source, World, clock_of,
    drawn3d, lands, outdoors, picture, rejected, scene_lighting, shape_sprite_scene, solids,
};

#[cfg(feature = "dev")]
fn adapter_told(
    capabilities: &thrum_render::capabilities::DeviceCapabilities,
) -> serde_json::Value {
    let adapter = capabilities.adapter();
    #[cfg(target_os = "macos")]
    let pid = Some(std::process::id());
    #[cfg(not(target_os = "macos"))]
    let pid = None::<u32>;
    serde_json::json!({
        "name":adapter.name,
        "backend":format!("{:?}",adapter.backend),
        "device_type":format!("{:?}",adapter.device_type),
        "fallback":adapter.device_type==wgpu::DeviceType::Cpu,
        "generation":capabilities.generation(),
        "pid":pid,
    })
}

impl Hosted {
    pub(super) async fn prepare_scene<V: SceneSource<Arc<PublicationPage>>>(
        &mut self,
        gpu: Gpu<'_>,
        map_source: impl FnOnce(Source) -> V,
    ) -> Result<Prepared<World, V>, GameError> {
        let game = self
            .game
            .take()
            .ok_or_else(|| GameError::Rejected("game was already prepared".into()))?;
        let capacity = u32::try_from(game.runtime.read().capacity()).unwrap_or(u32::MAX);
        let clock = clock_of(&game)?;
        let game = SceneState::new(game);
        #[cfg(feature = "dev")]
        if let Some(link) = &mut game.borrow_mut().dev_link {
            link.adapter = Some(adapter_told(gpu.capabilities));
        }
        #[cfg(feature = "ui")]
        let bare = {
            #[cfg(feature = "dev")]
            {
                !self.has_interface && self.dev_frames.is_some()
            }
            #[cfg(not(feature = "dev"))]
            false
        };
        #[cfg(feature = "ui")]
        let interface = (self.has_interface || bare)
            .then(|| interface::Display::new(&game.borrow_mut().theme))
            .transpose()?
            .map(|display| SceneState::new(display.read_by(&self.reader)));
        let mut world = World {
            #[cfg(feature = "ui")]
            interface: interface.clone().filter(|_| !bare),
            #[cfg(all(feature = "ui", target_os = "macos"))]
            window_interface: self
                .interface_script
                .as_ref()
                .map(|_| Arc::clone(&self.window_interface)),
            #[cfg(all(feature = "ui", any(target_os = "macos", target_arch = "wasm32")))]
            pointer_position: [0.0; 2],
            #[cfg(all(feature = "ui", any(target_os = "macos", target_arch = "wasm32")))]
            pointer_buttons: [false; 3],
            scene_entry: self.scene_entry.take(),
            #[cfg(target_os = "macos")]
            proof_input: self.proof_input.take(),
            #[cfg(target_os = "macos")]
            window_record: self
                .window_witness
                .as_ref()
                .map(watched::Watched::record)
                .transpose()
                .map_err(rejected)?,

            game: game.clone(),
            input: Arc::clone(&self.input),
            clock,
            host_paused: false,
            #[cfg(feature = "dev")]
            dev_frames: self.dev_frames.clone(),
            #[cfg(feature = "dev")]
            next_dev_frame: None,
            #[cfg(feature = "dev")]
            overlay: None,
            overload: None,
            pad: self.pad.take(),
            loading: None,
            held: false,
        };
        if let Some(entry) = &mut world.scene_entry {
            entry.publish(&game.borrow_mut());
        }
        // A game can put a shape and a cooked sprite on the same entity.
        // Keep their renderer slots distinct without growing shape-only hosts.
        let sprite_capacity = if self.assets.frames.is_empty() {
            0
        } else {
            capacity
        };
        let frame_capacity = capacity
            .saturating_add(2048)
            .saturating_add(game.borrow_mut().max_particle_capacity());
        let tile_capacity = if self.assets.tiles.values().any(|tiles| !tiles.is_empty()) {
            frame_capacity
        } else {
            0
        };
        let mut scene = shape_sprite_scene(frame_capacity);
        scene.set_lighting(scene_lighting(&game.borrow_mut().views));
        if !self.assets.shaders.is_empty() {
            let game = game.borrow_mut();
            self.assets.shaders.retain(|name, _| {
                game.views
                    .iter()
                    .any(|view| view.shader.is_some_and(|asset| asset.0 == name))
            });
        }
        scene.world_capacity = capacity
            .checked_add(sprite_capacity)
            .and_then(|total| total.checked_add(tile_capacity))
            .ok_or_else(|| rejected("too many world sprite slots"))?;
        let cooked = self.cooked.clone();
        let (assets, contribution) = AssetReader::prepare(
            std::mem::take(&mut self.assets),
            self.cooked.take(),
            &mut scene,
            (&game.borrow_mut(), true),
        )?;
        world.loading.clone_from(&assets.loading);
        #[cfg(all(feature = "dev", any(target_os = "macos", target_arch = "wasm32")))]
        if let Some(link) = &mut game.borrow_mut().dev_link {
            link.cooked = contribution
                .as_ref()
                .map(thrum_asset_gpu::CookedAssets::stats);
            if let Some(frames) = &self.dev_frames {
                frames.costs.lock().expect("frame costs").lease = contribution
                    .as_ref()
                    .map(thrum_asset_gpu::CookedAssets::lease);
            }
        }
        let (drawn, drawer) = drawn3d::prepare(&game.borrow_mut(), contribution.as_ref()).unzip();
        #[cfg(feature = "dev")]
        let over = overlay::over(&game.borrow_mut(), &mut world);
        #[cfg(not(feature = "dev"))]
        let over = None;
        let solids = {
            let game = game.borrow_mut();
            game.is_3d().then(|| {
                Solid::new(solids::Solids::new(
                    &game,
                    capacity,
                    gpu.capabilities,
                    cooked,
                    contribution.as_ref(),
                ))
            })
        };
        let source = Source {
            game,
            solids,
            drawn3d: drawn,
            outdoors: None,
            #[cfg(feature = "dev")]
            overlay: world.overlay.clone(),
            clock: Cell::new(Duration::ZERO),
            drawn: Cell::new(false),
            picture: None,
            rows: Vec::with_capacity(capacity as usize + 32),
            changes: Vec::new(),
            lights: Vec::new(),
            shader_values: Vec::new(),
            prior_submission: Cell::new(None),
            #[cfg(all(feature = "ui", feature = "multiplayer", target_os = "macos"))]
            ticket_clipboard: Arc::clone(&self.ticket_clipboard),
            #[cfg(feature = "ui")]
            interface,
            #[cfg(all(feature = "dev", feature = "ui"))]
            bare,
            #[cfg(feature = "dev")]
            asked: None,
            #[cfg(all(feature = "dev", feature = "ui", target_os = "macos"))]
            reader: self.reader.clone(),
            #[cfg(all(feature = "dev", feature = "ui", target_os = "macos"))]
            interface_output: None,
            assets,
            retained: RefCell::new(Retained::new(capacity, sprite_capacity, tile_capacity)),
            reload_generation: 0,
            dropped_drawn: 0,
            #[cfg(target_arch = "wasm32")]
            last_particles: std::rc::Rc::clone(&self.last_particles),
        };
        #[cfg(target_os = "macos")]
        if let Some(record) = &world.window_record {
            record.device(gpu.capabilities).map_err(rejected)?;
        }
        #[cfg(target_os = "macos")]
        let governed = !self.offscreen;
        #[cfg(not(any(target_os = "macos", thrum_flat)))]
        let governed = true;
        #[cfg(target_os = "macos")]
        let still = self.still;
        #[cfg(not(target_os = "macos"))]
        let still = false;
        let hills = lands::ground(source.solids.as_deref(), still);
        let sea = source.solids.as_ref().and_then(|solids| solids.cloud_sea());
        let (mut host, parts) = if source.solids.is_some() {
            #[cfg(thrum_flat)]
            return Err(FrameError::InvalidState("this program holds 2D scenes only").into());
            #[cfg(not(thrum_flat))]
            Box::pin(picture::prepare3d(gpu, world, source, governed, map_source)).await?
        } else {
            let host = FrameHost::new_2d_preparing(
                gpu.capabilities,
                gpu.queue,
                picture::config(&gpu),
                world,
                map_source(source),
                scene,
                SpriteSceneRequests::default(),
            )
            .await?;
            (host, None)
        };
        outdoors::attach(&mut host, contribution, hills, parts, [sea, drawer, over])?;
        host.finish_preparation();
        Ok(Prepared::inline(host))
    }
}
