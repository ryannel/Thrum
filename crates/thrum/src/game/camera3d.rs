//! The one settle of a screen's 3D camera.
//!
//! Every picture of a 3D scene settles the camera here, as `camera` does for 2D: before the frame
//! functions, so that they read this picture's view, and again after them when one changed the
//! rig. Nothing here touches the world.
use super::stage::Stage;
use crate::{
    Camera3d, Collider3d, Transform3d,
    data::Stored,
    frame::{
        ScreenState,
        camera::Target,
        camera3d::{Followed, Room},
    },
    runtime::{Authority, State},
};
use thrum_core::sim::{GameRuntime, PublicationPage};

/// The world and clock one picture is drawn from.
#[derive(Clone, Copy)]
pub(super) struct Picture<'a> {
    pub(super) state: &'a State,
    pub(super) runtime: &'a GameRuntime<Authority>,
    pub(super) page: &'a PublicationPage,
    /// How far the player's look turns the camera, in radians to the left and up.
    pub(super) turn: Option<[f32; 2]>,
    pub(super) alpha: f32,
    pub(super) dt: f32,
    pub(super) viewport: Option<[f32; 2]>,
    /// The height of the scene's level ground.
    pub(super) ground: Option<f32>,
    /// The scene is new to this screen.
    pub(super) entering: bool,
    /// The picture stands alone, with nothing before it to ease from.
    pub(super) snap: bool,
}

/// What the camera was before and after its first settle, for a frame function's edits.
pub(super) struct Settled {
    before: Camera3d,
    after: Camera3d,
    cut: bool,
}

impl Picture<'_> {
    fn followed(self, camera: &Camera3d, screen: &mut ScreenState) -> Option<Followed> {
        let player = screen.player.unwrap_or(crate::Player::FIRST);
        let (entity, mine) = match camera.target {
            Target::Point => return None,
            Target::Entity(entity) => (entity, false),
            Target::Character => (self.state.roster.get(player)?.character?, true),
        };
        if mine {
            screen.drawn_camera_character = Some(entity);
        }
        let handle = self.runtime.handle(entity.stable())?;
        self.page.component::<Stored<Transform3d>>(handle)?;
        let stage = Stage {
            state: self.state,
            runtime: self.runtime,
            page: self.page,
            alpha: self.alpha,
            #[cfg(feature = "multiplayer")]
            prediction: &screen.prediction,
        };
        // The middle of the body, which stands clear of everything solid.
        let (at, _) = stage.world_at::<Transform3d>(handle, entity);
        let middle = self
            .page
            .component::<Stored<Collider3d>>(handle)
            .and_then(|body| body.0.parts().first())
            .map(|part| (part.centre(at) - at.position).f32());
        let replaced = mine && screen.submitted_camera_character != Some(entity);
        let mut family = stage.family(entity);
        Some(Followed {
            pose: stage.stood3d(entity, None).pose,
            middle,
            snap: replaced || family.any(|entity| screen.pending_camera_cuts.contains(&entity)),
        })
    }

    fn settle(self, camera: &mut Camera3d, screen: &mut ScreenState, dt: f32) -> bool {
        camera.turn_to(self.turn);
        let followed = self.followed(camera, screen);
        let room = Room {
            ground: self.ground,
            level: Some(self.state.level3d.view(None, crate::Num::ZERO)),
        };
        camera.settle(followed, room, self.snap, dt)
    }
}

/// Settle the screen's unshaken 3D view before the frame functions run.
pub(super) fn settle_before_frame(
    screen: &mut ScreenState,
    picture: Picture<'_>,
) -> Option<Settled> {
    let mut camera = screen.value::<Camera3d>()?;
    if let Some(viewport) = picture.viewport {
        camera.observe_viewport(viewport);
    }
    let before = camera;
    let cut = picture.settle(&mut camera, screen, picture.dt) || picture.entering;
    screen.set_value(camera);
    Some(Settled {
        before,
        after: camera,
        cut,
    })
}

/// Settle again after the frame functions when one changed the camera, then lay on the shake and
/// give the picture its view.
pub(super) fn finish_after_frame(
    settled: Option<Settled>,
    screen: &mut ScreenState,
    picture: Picture<'_>,
) {
    let (Some(settled), Some(mut camera)) = (settled, screen.value::<Camera3d>()) else {
        return;
    };
    let mut cut = settled.cut;
    let replaced = !camera.has_track();
    if replaced {
        if let Some(viewport) = picture.viewport {
            camera.observe_viewport(viewport);
        }
        camera.carry_view(&settled.after);
        cut |= picture.settle(&mut camera, screen, picture.dt);
    } else if camera.has_cut() || camera.target != settled.after.target {
        camera.cut();
        cut |= picture.settle(&mut camera, screen, picture.dt);
    } else if !camera.same_rig(&settled.after) {
        camera.rewind(&settled.before);
        cut |= picture.settle(&mut camera, screen, picture.dt);
    }
    screen.heard3d = Some(camera.view());
    camera.apply_shake(screen.seconds);
    screen.view3d = Some(camera.view());
    screen.view3d_cuts += u64::from(cut);
    camera.advance(picture.dt);
    screen.set_value(camera);
}
