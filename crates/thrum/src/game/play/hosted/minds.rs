//! What the walkers of a 3D scene have in mind, drawn over the game for a picture that asks for it:
//! the ground they walk on and everybody's way.

use std::any::TypeId;

use thrum_nav_overlay::{NavOverlay, OverlayFeed, OverlayStyle};
use thrum_render::contribution::{SceneContribution, SceneContributions};

use super::World;
use crate::{Collider3d, TestGame, Transform3d, Walker3d, walkers3d::WalkersGround3d};

pub(super) struct Minds(OverlayFeed);

/// Have what walkers have in mind drawn over the scene of a game that has any, besides what it draws
/// already, when tools are there to ask for it.
pub(super) fn over(
    game: &TestGame,
    scene: Option<Box<dyn SceneContribution>>,
    world: &mut World,
) -> Option<Box<dyn SceneContribution>> {
    world.minds = None;
    let mut columns = game.authority.program.columns.iter();
    if world.dev_frames.is_none()
        || !columns.any(|column| column.type_id == TypeId::of::<Walker3d>())
    {
        return scene;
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
    world.minds = Some(Minds(feed));
    let overlay: Box<dyn SceneContribution> = Box::new(overlay);
    let all = scene.into_iter().chain([overlay]).collect();
    Some(Box::new(SceneContributions::new(all)))
}

impl Minds {
    /// Show the world as it stands, or nothing. Returns whether the next frame draws it so.
    pub(super) fn show(&self, game: &TestGame, wanted: bool) -> bool {
        let Self(feed) = self;
        feed.set_visible(wanted);
        if !wanted {
            return true;
        }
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
        feed.set_mesh(&mesh.polygons, &mesh.portals);
        feed.set_paths(&ways);
        feed.stats().drawn == feed.revisions()
    }
}
