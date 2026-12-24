//! What the walkers of a 3D scene have in mind, drawn over the game for a picture that asks for it:
//! the ground they walk on, everybody's way, what each one sees of the scene and the places he remembers.

use thrum_core::profile::Number;
use thrum_nav::OverlayPolygon;
use thrum_nav_overlay::{NavOverlay, OverlayFeed, OverlaySolid, OverlayStyle};
use thrum_render::contribution::SceneContribution;

use super::World;
use crate::{
    TestGame,
    walkers3d::{WalkersGround3d, words::Around},
};

pub(super) struct Minds(OverlayFeed);

/// What walkers have in mind, to be drawn over the scene of a game that has any, when tools are there
/// to ask for it.
pub(super) fn over(game: &TestGame, world: &mut World) -> Option<Box<dyn SceneContribution>> {
    world.minds = None;
    if world.dev_frames.is_none() || !game.dev_has_minds() {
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
    world.minds = Some(Minds(feed));
    Some(Box::new(overlay))
}

/// The colours of the minds: a cone is yellow, and red while he sees somebody.
const CONE: u8 = 4;
const LOST: [f32; 4] = [0.95, 0.3, 0.05, 1.0];
const HEARD: [f32; 4] = [0.1, 0.6, 0.95, 1.0];

impl Minds {
    /// Show the world as it stands, or nothing. Returns whether the next frame draws it so, for a
    /// picture that is to show it.
    pub(super) fn show(&self, game: &TestGame, wanted: bool) -> bool {
        let Self(feed) = self;
        let shows = game
            .dev_link
            .as_ref()
            .is_some_and(|link| !link.minds.is_empty());
        feed.set_visible(wanted || shows);
        if !wanted && !shows {
            return true;
        }
        let ground = game.authority.state.resource::<WalkersGround3d>();
        let (mut mesh, mut ways) = (thrum_nav::OverlayGeometry::default(), Vec::new());
        let around = Around::new(game.dev_things(false), &game.authority.state.tree);
        if let Some(ground) = ground {
            mesh = ground.shown();
            ways.extend(around.things.iter().filter_map(|thing| {
                let walker = thing.walker.as_ref()?;
                walker.way(ground, thing.collider.as_ref()?, &thing.at)
            }));
        }
        let stage = game.dev_stage(&around);
        let mut places = Vec::new();
        for thing in &around.things {
            let Some(looks) = stage.looks_at(thing) else {
                continue;
            };
            mesh.polygons.push(OverlayPolygon {
                poly: thrum_nav::PolyRef {
                    tile: [0; 2],
                    poly: 0,
                },
                corners: looks.cone,
                area: CONE,
                gate: looks.sees.then_some(0),
            });
            places.extend(looks.remembers.into_iter().map(|(base, somebody)| {
                let (height, radius, colour) = if somebody {
                    (1.8, 0.12, LOST)
                } else {
                    (0.6, 0.12, HEARD)
                };
                OverlaySolid::Capsule {
                    base,
                    height: Number::literal(height),
                    radius: Number::literal(radius),
                    colour,
                }
            }));
        }
        feed.set_mesh(&mesh.polygons, &mesh.portals);
        feed.set_paths(&ways);
        feed.set_solids(&places);
        !wanted || feed.stats().drawn == feed.revisions()
    }
}
