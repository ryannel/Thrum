//! The one settle of a screen's following 2D camera rig.
//!
//! Every picture settles the rig here, from the world page that picture
//! shows: the test screen's, a window's, a shot's (`thrum shot frame.png`), an MCP picture and
//! both pictures of a trace. `TestGame::draw_sample` calls it before the
//! scene's frame functions, so `Screen<Camera2d>::centre()` read in one is the
//! centre of the picture being drawn, and once more after them when a frame
//! function chose a new followed thing. Nothing here touches the world: a rule
//! never reads a camera and the digest never depends on one.
use crate::{
    Camera2d, Entity, Player, Transform2d,
    data::Stored,
    frame::{ScreenState, camera::Target},
    runtime::{Authority, State},
};
use thrum_core::sim::{GameRuntime, PublicationPage};

/// What the rig follows in this picture, as the world page shows it.
fn followed(camera: &Camera2d, screen: &ScreenState, state: &State) -> Option<(Entity, bool)> {
    match camera.target {
        Target::Point => None,
        Target::Character => state
            .roster
            .get(screen.player.unwrap_or(Player::FIRST))
            .and_then(|entry| entry.character)
            .map(|entity| (entity, true)),
        Target::Entity(entity) => Some((entity, false)),
    }
}

/// Settle the screen's camera rig for the picture drawn from `page`.
///
/// The rig lands on its target with no ease when `snap` is set (the first
/// picture of a scene, or a frame function that chose a new target), when the
/// picture has no screen time of its own (unless `keep_camera` holds the rig
/// for a trace's picture), when the followed character was
/// replaced, or when the target was teleported since the last submitted
/// picture. Otherwise it closes the gap by its damping over `dt` seconds of
/// screen time.
pub(super) fn settle(
    screen: &mut ScreenState,
    state: &State,
    runtime: &GameRuntime<Authority>,
    page: &PublicationPage,
    alpha: f32,
    dt: f32,
    snap: bool,
) {
    // A picture with no screen time of its own (a test's `picture`, a paused
    // session's, a trace's of a recording with no pictures) has nothing to
    // ease over, so it is on its target. A trace's picture after its tick in a
    // recording that holds pictures keeps the rig its last picture left.
    let keep = std::mem::take(&mut screen.keep_camera);
    let snap = std::mem::take(&mut screen.snap_camera) || snap || (dt <= 0.0 && !keep);
    let Some(mut camera) = screen.value::<Camera2d>() else {
        return;
    };
    let target = followed(&camera, screen, state);
    screen.drawn_camera_character = target.and_then(|(entity, mine)| mine.then_some(entity));
    let Some((target, mine)) = target else {
        screen.set_value(camera);
        return;
    };
    let Some(handle) = runtime.handle(target.stable()) else {
        return;
    };
    let Some(at) = page.component::<Stored<Transform2d>>(handle) else {
        return;
    };
    let previous = page.previous_component::<Stored<Transform2d>>(handle);
    let cut = state.cuts.contains(&target);
    let pose = || crate::Pose2d::sample(at.0, previous.map(|at| at.0), alpha, cut, false);
    #[cfg(feature = "multiplayer")]
    let pose = screen.prediction.pose2d(target).unwrap_or_else(pose);
    #[cfg(not(feature = "multiplayer"))]
    let pose = pose();
    let replaced = mine && screen.submitted_camera_character != Some(target);
    camera.follow_position(
        pose.position,
        dt,
        snap || replaced || screen.pending_camera_cuts.contains(&target),
    );
    screen.set_value(camera);
}

/// The followed thing a frame function's edit left on the rig, when it differs
/// from the one the picture was settled on.
pub(super) fn retargeted(before: Option<Camera2d>, screen: &ScreenState) -> bool {
    let after = screen.value::<Camera2d>();
    match (before, after) {
        (Some(before), Some(after)) => {
            !matches!(after.target, Target::Point)
                && (before.target != after.target
                    || before.centre.map(f32::to_bits) != after.centre.map(f32::to_bits))
        }
        _ => false,
    }
}

impl super::TestGame {
    /// A picture was submitted: its cuts are shown and its followed character
    /// is the one a later replacement is measured from.
    pub(super) fn commit_camera(&mut self) {
        self.screen.pending_camera_cuts.clear();
        self.screen.submitted_camera_character = self.screen.drawn_camera_character;
    }
}
