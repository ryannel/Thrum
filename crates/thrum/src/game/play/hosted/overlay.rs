//! What the tools draw over a 3D game: the ground its walkers know and everybody's way, and what
//! holds and carries its bodies.
//!
//! The ways of walkers stand still between ticks, so they are worked out as a frame begins. What
//! holds a body moves with it, so that is worked out for each picture, where the picture shows the
//! body.
mod physics;

use std::sync::Arc;

use thrum_nav_overlay::{NavOverlay, OverlayFeed, OverlayLayers, OverlayStyle};
use thrum_render::{contribution::SceneContribution, extract::SourceTick};

use super::{DevFrames, Source, World};
use crate::{
    Collider3d, TestGame, Transform3d, Walker3d, dev::Connection, dev::Layers,
    walkers3d::WalkersGround3d,
};

#[derive(Clone)]
pub(super) struct Overlay {
    feed: OverlayFeed,
    frames: Arc<DevFrames>,
}

/// What the tools can ask to see, to be drawn over the scene of a game that has any of it, when
/// there are tools to ask.
pub(super) fn over(game: &TestGame, world: &mut World) -> Option<Box<dyn SceneContribution>> {
    world.overlay = None;
    let frames = world.dev_frames.as_ref()?;
    if game.layers() == Layers::default() {
        return None;
    }
    let overlay = NavOverlay::new(OverlayStyle {
        // As wide as a hand, so that the ways of many can be told apart.
        path_half_m: 0.05,
        path_half_px: 1.5,
        corner_m: 0.1,
        corner_px: 3.0,
        ..OverlayStyle::default()
    });
    let feed = overlay.feed();
    feed.set_visible(false);
    world.overlay = Some(Overlay {
        feed,
        frames: Arc::clone(frames),
    });
    Some(Box::new(overlay))
}

impl Overlay {
    /// Begin a frame with what the tools want to see now. Returns whether the picture that they
    /// asked for can be taken of it, or has to wait for the ground to be on its way.
    pub(super) fn begin(&self, game: &mut TestGame) -> crate::Result<bool> {
        let link = game.dev_link.as_deref();
        let wanted = link.map_or_default(Connection::shows);
        self.feed.set_visible(wanted != Layers::default());
        self.feed.set_layers(OverlayLayers {
            mesh: wanted.minds,
            portals: wanted.minds,
            path: wanted.minds,
            marks: wanted.physics,
            ..OverlayLayers::default()
        });
        if !wanted.minds {
            return Ok(true);
        }
        #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
        game.step_for_minds()?;
        Ok(self.show_minds(game))
    }

    /// Show the walkers' ground and ways as they stand. Returns whether the next frame draws them so.
    fn show_minds(&self, game: &TestGame) -> bool {
        let ground = game.authority.state.resource::<WalkersGround3d>();
        let (mut mesh, mut ways) = (thrum_nav::OverlayGeometry::default(), Vec::new());
        if let Some(ground) = ground {
            mesh = ground.shown();
            ways.extend(game.dev_lives().into_iter().filter_map(|entity| {
                let walker = game.get::<Walker3d>(entity).ok()?;
                let body = game.get::<Collider3d>(entity).ok()?;
                walker.way(ground, &body, &game.get::<Transform3d>(entity).ok()?)
            }));
        }
        self.feed.set_mesh(&mesh.polygons, &mesh.portals);
        self.feed.set_paths(&ways);
        let (drawn, asked) = (self.feed.stats().drawn, self.feed.revisions());
        drawn[..3] == asked[..3]
    }

    /// Show what holds and carries the bodies, each where this picture has it.
    fn show_physics(&self, game: &TestGame, source: SourceTick, alpha: f32, extent: [u32; 2]) {
        if !self.feed.visible() || !self.feed.layers().marks {
            return;
        }
        let Some(page) = game.runtime.latest() else {
            return;
        };
        if page.id().tick != source.tick || page.timeline() != source.timeline {
            return;
        }
        let looks = game.screen.looks.borrow();
        let showing = game.standing(&page).showing(alpha, Some(&looks));
        let seen = physics::Seen::of(game, &page, showing);
        self.feed.set_marks(&seen.marks);
        let mut pictures = self.frames.pictures.lock().expect("dev pictures");
        if let Some(view) = game.screen.view3d
            && pictures.request.is_some()
        {
            pictures.name(seen.named(view, extent));
        }
    }
}

impl Source {
    /// Show over this picture what the tools want to see of it.
    pub(super) fn show_overlay(&self, source: SourceTick, alpha: f32, extent: [u32; 2]) {
        if let Some(overlay) = &self.overlay {
            overlay.show_physics(&self.game.borrow_mut(), source, alpha, extent);
        }
    }
}
