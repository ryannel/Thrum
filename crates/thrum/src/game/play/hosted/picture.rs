//! One picture of the running game: its frame functions, and the 3D scene it shows.
//!
//! The renderer asks for a view at times when no picture is drawn, such as a resize or a new
//! device. Those answers come from the last picture, so the frame functions run exactly once for
//! each picture the player sees.
use std::sync::Arc;

use thrum_app::{GameError, Gpu, device_picture};
use thrum_core::sim::PublicationPage;
use thrum_render::{
    abi::AbiError,
    error::RenderError,
    extract::SourceTick,
    runtime::{FrameConfig, FrameError, FrameHost, SceneFrame, SceneSource},
};

use super::{RunningGame, Source, World, outdoors, solids::Solids};

pub(super) const fn config(gpu: &Gpu<'_>) -> FrameConfig {
    FrameConfig {
        render_extent: gpu.surface.extent,
        surface: Some(gpu.surface),
    }
}

/// Name the limits a game can lower when its rows are more than the device holds.
pub(super) fn too_large(limit: u32, error: FrameError) -> GameError {
    let FrameError::Render(RenderError::Abi(AbiError::TableCapacity)) = error else {
        return error.into();
    };
    let refused = crate::Error::refused(
        "T0217",
        "Game::max_entities",
        format!(
            "this device cannot hold the models of {limit} entities and of the scenes' level_shapes at once"
        ),
        "Lower the number given to Game::max_entities, or to a scene's level_shapes.",
    );
    GameError::Rejected(refused.to_string())
}

/// Prepare the window of a 3D game.
pub(super) async fn prepare3d<V: SceneSource<Arc<PublicationPage>>>(
    gpu: Gpu<'_>,
    world: World,
    mut source: Source,
    governed: bool,
    map_source: impl FnOnce(Source) -> V,
) -> Result<(FrameHost<World, V>, Option<outdoors::Sky>), GameError> {
    let solids = source.solids()?;
    let (look, reconstruction) = solids.look();
    let limit = solids.limit();
    let mut scene = solids.scene().map_err(FrameError::Render)?;
    let clouds = outdoors::prepare(&source.game.borrow_mut(), &mut scene)?;
    let (clouds, sky) = clouds.unzip();
    source.clouds = clouds;
    let mut host = FrameHost::new_preparing(
        gpu.capabilities,
        gpu.queue,
        config(&gpu),
        world,
        map_source(source),
        scene,
        device_picture::FALLBACK_EXPOSURE,
    )
    .await
    .map_err(|error| too_large(limit, error))?;
    if governed {
        device_picture::govern(&look, reconstruction, &mut host)?;
    }
    Ok((host, sky))
}

/// Tell an agent's `status` what each part of the look became, when that changes.
#[cfg(feature = "dev")]
pub(super) fn report_look(host: &FrameHost<World, Source>) {
    let source = host.source();
    let Some(solids) = &source.solids else {
        return;
    };
    let Some(parts) = solids.report(host.resolved_look()) else {
        return;
    };
    if let Some(link) = &mut source.game.borrow_mut().dev_link {
        link.look = Some(parts);
    }
}

impl Source {
    /// The page this picture shows, if it is still the published one.
    pub(super) fn page(
        game: &RunningGame,
        source: SourceTick,
    ) -> Result<Arc<PublicationPage>, String> {
        game.runtime
            .latest()
            .filter(|page| {
                let id = page.id();
                id.epoch.0 == source.epoch
                    && id.tick == source.tick
                    && page.timeline() == source.timeline
            })
            .ok_or_else(|| "the published pair changed before the frame ran".to_owned())
    }

    /// Run the frame functions of one picture, and say how many seconds after the last it is. A
    /// trace already evaluated its own, so its picture shows what they left.
    #[expect(clippy::cast_precision_loss, reason = "surface dimensions fit a float")]
    pub(super) fn draw(
        &self,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
    ) -> Result<f32, String> {
        let mut game = self.game.borrow_mut();
        Self::page(&game, source)?;
        let now = game.screen.observed;
        let dt = now.saturating_sub(self.clock.replace(now)).as_secs_f32();
        let extent = extent.map(|axis| axis as f32);
        #[cfg(all(feature = "ui", feature = "multiplayer", target_os = "macos"))]
        if let Some(written) = self
            .ticket_clipboard
            .lock()
            .expect("ticket clipboard")
            .written
            .take()
        {
            game.screen.session.ticket_copy_result = Some(written);
        }
        if !game.frozen_trace() {
            #[cfg(all(feature = "dev", target_os = "macos"))]
            let dt = game.picture_dt(dt);
            game.draw_sample(dt, Some(alpha), Some(extent))
                .map_err(|error| error.to_string())?;
        }
        #[cfg(all(feature = "ui", feature = "multiplayer", target_os = "macos"))]
        if let Some(ticket) = game.screen.session.ticket_copy.get_mut().take() {
            self.ticket_clipboard.lock().expect("ticket clipboard").copy = Some(ticket);
        }
        #[cfg(all(feature = "ui", feature = "multiplayer", target_arch = "wasm32"))]
        {
            if let Some(written) = super::super::web::take_copy_result() {
                game.screen.session.ticket_copy_result = Some(written);
            }
            if let Some(text) = game.screen.session.ticket_copy.get_mut().take() {
                super::super::web::copy_text(&text);
            }
        }
        self.drawn.set(true);
        Ok(dt)
    }

    fn solids(&self) -> Result<&Solids, FrameError> {
        self.solids
            .as_ref()
            .ok_or(FrameError::InvalidState("the game has a 2D camera"))
    }

    /// Draw one picture of a 3D scene.
    pub(super) fn frame3d(
        &self,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
    ) -> Result<SceneFrame, FrameError> {
        let solids = self.solids()?;
        let seconds = self
            .draw(source, alpha, extent)
            .map_err(FrameError::Scene)?;
        self.show_props(source, alpha);
        if let Some(clouds) = &self.clouds {
            clouds.show(&self.game.borrow_mut(), source.tick)?;
        }
        let mut frame = solids.frame(&self.game.borrow_mut(), extent)?;
        frame.view = frame.view.with_picture_seconds(seconds);
        Ok(frame)
    }

    /// The view of the last picture, or of a scene's first one, for a target that is being
    /// prepared.
    pub(super) fn view3d(&self, extent: [u32; 2]) -> Result<SceneFrame, FrameError> {
        self.solids()?.frame(&self.game.borrow_mut(), extent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_the_device_cannot_hold_names_the_limit_to_lower() {
        let full = || FrameError::Render(RenderError::Abi(AbiError::TableCapacity));
        let said = too_large(900_000, full()).to_string();
        assert!(said.contains("T0217") && said.contains("900000"), "{said}");
        assert!(said.contains("Game::max_entities"), "{said}");
        let other = too_large(9, FrameError::InvalidState("busy")).to_string();
        assert!(other.contains("busy"), "{other}");
    }
}
