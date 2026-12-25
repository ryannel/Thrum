//! One picture of the running game: its frame functions, and the 3D scene it shows.
//!
//! The renderer asks for a view at times when no picture is drawn, such as a resize or a new
//! device. Those answers come from the last picture, so the frame functions run exactly once for
//! each picture the player sees.
use std::sync::Arc;

use thrum_app::{GameError, Gpu, device_picture};
use thrum_core::sim::PublicationPage;
#[cfg(feature = "dev")]
use thrum_render::governor::{ChangeReason, GivesWay, Order, QualityState};
use thrum_render::{
    abi::AbiError,
    error::RenderError,
    extract::SourceTick,
    runtime::{FrameConfig, FrameError, FrameHost, SceneFrame, SceneSource},
};

use super::{RunningGame, Source, World, outdoors, solids::Solids};
use crate::frame::draw3d::UsesDraw3d;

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
) -> Result<(FrameHost<World, V>, Option<outdoors::Parts>), GameError> {
    let solids = source.solids()?;
    let (look, reconstruction) = solids.look();
    let limit = solids.limit();
    let mut scene = solids.scene().map_err(FrameError::Render)?;
    let outdoors = outdoors::prepare(&source.game.borrow_mut(), &mut scene)?;
    let (outdoors, parts) = outdoors.unzip();
    source.outdoors = outdoors;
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
    Ok((host, parts))
}

/// The governor's answers that an agent reads.
#[cfg(feature = "dev")]
struct Governed {
    state: QualityState,
    order: Order,
    spent: bool,
    budget: std::time::Duration,
}

/// What a governed picture has given up to hold the display's rate, and why.
#[cfg(feature = "dev")]
fn rate(governed: Option<Governed>, screen_hertz: u32) -> serde_json::Value {
    let Some(governed) = governed else {
        return serde_json::json!({
            "governed": false,
            "why": "Only smooth edges in a window, a page or a phone give way. An offscreen picture keeps its full size and quality.",
        });
    };
    let state = governed.state;
    let gave_way: Vec<_> = governed
        .order
        .parts()
        .filter(|part| state.level(*part) > 0)
        .map(|part| match part {
            GivesWay::Size => serde_json::json!({
                "part": part.name(), "to_percent": state.scale.percent(),
            }),
            _ if state.level(part) == 1 => {
                serde_json::json!({"part": part.name(), "how": "a step"})
            }
            _ => serde_json::json!({"part": part.name(), "how": "all it can"}),
        })
        .collect();
    let why = match state.reason {
        _ if gave_way.is_empty() && state.refreshes == 1 => "Nothing gives way.",
        ChangeReason::Thermal => "The device is hot.",
        ChangeReason::Recovery => "Pictures were late, and there is room to give some of it back.",
        ChangeReason::Initial | ChangeReason::OverBudget => "Pictures were late.",
    };
    serde_json::json!({
        "governed": true,
        "screen_hertz": screen_hertz,
        "pictures_a_second": screen_hertz / u32::from(state.refreshes.max(1)),
        "picture_may_take_ms": governed.budget.as_secs_f64() * 1e3,
        "order": governed.order.parts().map(GivesWay::name).collect::<Vec<_>>(),
        "gave_way": gave_way,
        "all_given": governed.spent,
        "limited_by": state.limit.name(),
        "why": why,
    })
}

/// Tell an agent's `status` what a picture gave up to hold the display's rate, when that changes.
#[cfg(feature = "dev")]
fn report_rate(host: &FrameHost<World, Source>, solids: &Solids) {
    let interval = host.governor_interval();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a display shows a few hundred pictures a second at most"
    )]
    let hertz = interval
        .filter(|interval| !interval.is_zero())
        .map_or(0, |interval| interval.as_secs_f64().recip().round() as u32);
    if !solids.rate_changed(host.governor_state(), hertz) {
        return;
    }
    let governed = host.governor_frame().map(|frame| Governed {
        state: frame.state,
        order: frame.order,
        spent: frame.spent,
        budget: frame.budget,
    });
    let rate = rate(governed, hertz);
    if let Some(link) = &mut host.source().game.borrow_mut().dev_link {
        link.rate = Some(rate);
    }
}

/// Tell an agent's `status` what each part of the look became, when that changes.
#[cfg(feature = "dev")]
pub(super) fn report_look(host: &FrameHost<World, Source>) {
    let source = host.source();
    let Some(solids) = &source.solids else {
        return;
    };
    report_rate(host, solids);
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
        // A replay on a page has them from nowhere else, and needs them before it goes on.
        self.lend_gaits(&mut game);
        if !game.frozen_trace() {
            #[cfg(feature = "dev")]
            let dt = game.picture_dt(dt, extent);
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
            .as_deref()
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
        if let Some(drawn) = &self.drawn3d {
            let game = self.game.borrow_mut();
            let uses = |uses: Option<&UsesDraw3d>| uses.map(|uses| uses.thrown.set(drawn.thrown()));
            game.screen.with_value::<UsesDraw3d, _>(uses);
        }
        let seconds = self
            .draw(source, alpha, extent)
            .map_err(FrameError::Scene)?;
        self.show_props(source, alpha);
        #[cfg(feature = "dev")]
        self.show_overlay(source, alpha, extent);
        if let Some(outdoors) = &self.outdoors {
            let moment = (source, alpha);
            outdoors.show(&self.game.borrow_mut(), &self.assets, moment)?;
        }
        solids.show_grass(&self.game.borrow_mut(), source, alpha);
        let mut frame = solids.frame(&self.game.borrow_mut(), extent)?;
        frame.view = frame.view.with_picture_seconds(seconds);
        if let Some(drawn) = &self.drawn3d {
            let game = self.game.borrow_mut();
            drawn.write(&game, &self.assets.catalog);
            #[cfg(target_arch = "wasm32")]
            {
                let looks = game.screen.looks.borrow();
                let info = looks.particles.as_deref();
                let info = info.map_or((0, 0), |p| (p.last_settle_ns, p.settled3d.len()));
                self.last_particles.set(info);
            }
        }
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
    /// What an agent reads after a second of pictures that each took the graphics chip and the
    /// slowest thread so long, on a 120 Hz screen.
    #[cfg(feature = "dev")]
    fn told(graphics_ms: u64, processor_ms: u64) -> serde_json::Value {
        use std::time::Duration;
        use thrum_render::{
            governor::{DisplayRecord, FrameCost, Governor, ThermalState, TimingSource},
            synthetic::RenderScale,
        };

        let display = DisplayRecord {
            interval: Duration::from_secs_f64(1.0 / 120.0),
            thermal: ThermalState::Nominal,
        };
        let order = Order::new(&[GivesWay::Air, GivesWay::Size]);
        let mut governor =
            Governor::new(RenderScale::Native, display).with_order(order, &GivesWay::ALL);
        for picture in 1..=8_u64 {
            let now = display.interval * u32::try_from(picture).expect("a few pictures");
            governor.boundary(now, display, false);
            let graphics = Duration::from_millis(graphics_ms);
            governor.observe(
                picture,
                governor.mark(),
                FrameCost {
                    elapsed: graphics,
                    scale_dependent: graphics,
                    processor: Duration::from_millis(processor_ms),
                    world: Duration::ZERO,
                    updates: 0,
                    source: TimingSource::Gpu,
                },
            );
            governor.commit(now);
        }
        rate(
            Some(Governed {
                state: governor.state(),
                order: governor.order(),
                spent: governor.spent(),
                budget: governor.budget(),
            }),
            120,
        )
    }

    #[cfg(feature = "dev")]
    #[test]
    fn status_says_what_gave_way_and_what_held_the_pictures_up() {
        let heavy = told(20, 2);
        assert_eq!(heavy["order"], serde_json::json!(["air", "size"]));
        assert_eq!(heavy["limited_by"], "the graphics chip", "{heavy}");
        assert_eq!(heavy["gave_way"][0]["part"], "air", "{heavy}");
        assert_eq!(heavy["why"], "Pictures were late.", "{heavy}");
        assert_eq!(heavy["screen_hertz"], 120, "{heavy}");

        // A slow thread takes no quality with it.
        let slow = told(2, 20);
        assert_eq!(slow["gave_way"], serde_json::json!([]), "{slow}");
        assert_ne!(slow["limited_by"], heavy["limited_by"], "{slow}");

        assert_eq!(rate(None, 0)["governed"], false);
    }
}
