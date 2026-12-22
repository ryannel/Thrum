//! The one settle of a screen's following 2D camera rig.
//!
//! Every picture settles the rig here, from the world page that picture
//! shows: the test screen's, a window's, a shot's (`thrum shot frame.png`), an MCP picture and
//! both pictures of a trace. `TestGame::draw_sample` calls `settle_before_frame` before the
//! scene's frame functions, so `Screen<Camera2d>::centre()` and `view()` read in one are this
//! picture's before any shake, and `finish_after_frame` after them so a frame function's rig
//! edits, cuts, retargets and shakes land in the same picture. Nothing here touches the world:
//! a rule never reads a camera and the digest never depends on one.
use crate::{
    Camera2d, Entity, Player, Rect, Transform2d,
    data::Stored,
    frame::{
        ScreenState,
        camera::{Followed, RigSnapshot, Target},
    },
    runtime::{Authority, State},
};
use thrum_core::sim::{GameRuntime, PublicationPage};

/// What `settle_before_frame` recorded so `finish_after_frame` can re-settle if a frame function
/// edited the rig, cut or retargeted.
pub(super) struct PictureSettle {
    pre_settle: RigSnapshot,
    settled: Camera2d,
    snap: bool,
}

/// What the rig follows in this picture, as the world page shows it.
fn target_of(camera: &Camera2d, screen: &ScreenState, state: &State) -> Option<(Entity, bool)> {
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

#[expect(
    clippy::too_many_arguments,
    reason = "settle inputs come from the published world page and screen clock"
)]
fn sample_followed(
    camera: &Camera2d,
    screen: &mut ScreenState,
    state: &State,
    runtime: &GameRuntime<Authority>,
    page: &PublicationPage,
    alpha: f32,
    rate: u32,
    snap: bool,
) -> Option<Followed> {
    let target = target_of(camera, screen, state);
    screen.drawn_camera_character = target.and_then(|(entity, mine)| mine.then_some(entity));
    let (target, mine) = target?;
    let handle = runtime.handle(target.stable())?;
    let at = page.component::<Stored<Transform2d>>(handle)?;
    let previous = page.previous_component::<Stored<Transform2d>>(handle);
    let cut = state.cuts.contains(&target);
    let pose = || crate::Pose2d::sample(at.0, previous.map(|at| at.0), alpha, cut, false);
    #[cfg(feature = "multiplayer")]
    let pose = screen.prediction.pose2d(target).unwrap_or_else(pose);
    #[cfg(not(feature = "multiplayer"))]
    let pose = pose();
    let replaced = mine && screen.submitted_camera_character != Some(target);
    #[expect(clippy::cast_precision_loss, reason = "tick rates are small integers")]
    let rate = rate as f32;
    let velocity = match previous {
        Some(before) if !cut => [
            (at.0.position.x - before.0.position.x).float() * rate,
            (at.0.position.y - before.0.position.y).float() * rate,
        ],
        _ => [0.0; 2],
    };
    Some(Followed {
        position: pose.position,
        velocity,
        snap: snap || replaced || screen.pending_camera_cuts.contains(&target),
    })
}

/// Settle the screen's unshaken camera rig before frame functions run.
///
/// The rig lands on its target with no ease when `snap` is set (the first
/// picture of a scene, or a frame function that chose a new target), when the
/// picture has no screen time of its own (unless `keep_camera` holds the rig
/// for a trace's picture), when the followed character was replaced, or when
/// the target was teleported since the last submitted picture.
#[expect(
    clippy::too_many_arguments,
    reason = "settle inputs come from the published world page and screen clock"
)]
pub(super) fn settle_before_frame(
    screen: &mut ScreenState,
    state: &State,
    runtime: &GameRuntime<Authority>,
    page: &PublicationPage,
    alpha: f32,
    dt: f32,
    snap: bool,
    rate: u32,
    viewport: Option<[f32; 2]>,
    level: Option<Rect>,
) -> Option<PictureSettle> {
    // A picture with no screen time of its own (a test's `picture`, a paused
    // session's, a trace's of a recording with no pictures) has nothing to
    // ease over, so it is on its target. A trace's picture after its tick in a
    // recording that holds pictures keeps the rig its last picture left.
    let keep = std::mem::take(&mut screen.keep_camera);
    let snap = std::mem::take(&mut screen.snap_camera) || snap || (dt <= 0.0 && !keep);
    let mut camera = screen.value::<Camera2d>()?;
    let pre_settle = camera.snapshot_rig();
    let followed = sample_followed(&camera, screen, state, runtime, page, alpha, rate, snap);
    camera.settle_rig(viewport, followed, level, dt);
    screen.set_value(camera);
    Some(PictureSettle {
        pre_settle,
        settled: camera,
        snap,
    })
}

/// Re-settle after frame functions when one edited the rig, cut or retargeted,
/// then apply any active shake so the picture's shown view is final.
#[expect(
    clippy::too_many_arguments,
    reason = "settle inputs come from the published world page and screen clock"
)]
pub(super) fn finish_after_frame(
    before: Option<PictureSettle>,
    screen: &mut ScreenState,
    state: &State,
    runtime: &GameRuntime<Authority>,
    page: &PublicationPage,
    alpha: f32,
    dt: f32,
    rate: u32,
    viewport: Option<[f32; 2]>,
    level: Option<Rect>,
) {
    let Some(mut camera) = screen.value::<Camera2d>() else {
        return;
    };
    if let Some(before) = before {
        let retargeted = camera.has_cut()
            || (!matches!(camera.target, Target::Point) && before.settled.target != camera.target);
        if retargeted {
            let followed =
                sample_followed(&camera, screen, state, runtime, page, alpha, rate, true);
            camera.settle_rig(viewport, followed, level, 0.0);
        } else if Camera2d::replaced(before.settled, camera) {
            if matches!(camera.target, Target::Point) {
                camera.apply_framing(viewport, level);
            } else {
                let followed =
                    sample_followed(&camera, screen, state, runtime, page, alpha, rate, true);
                camera.settle_rig(viewport, followed, level, 0.0);
            }
        } else if Camera2d::rig_edited(before.settled, camera) {
            camera.restore_rig(before.pre_settle);
            let followed = sample_followed(
                &camera,
                screen,
                state,
                runtime,
                page,
                alpha,
                rate,
                before.snap,
            );
            camera.settle_rig(viewport, followed, level, dt);
        }
    }
    camera.apply_shake(viewport, screen.seconds);
    screen.set_value(camera);
}

impl super::TestGame {
    /// A picture was submitted: its cuts are shown and its followed character
    /// is the one a later replacement is measured from.
    pub(super) fn commit_camera(&mut self) {
        self.screen.pending_camera_cuts.clear();
        self.screen.submitted_camera_character = self.screen.drawn_camera_character;
    }
}
