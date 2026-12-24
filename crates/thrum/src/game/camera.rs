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
    frame::{
        ScreenState,
        camera::{Followed, RigSnapshot, Target},
        standing::Source,
    },
    player::SEAT_COUNT,
    runtime::{Authority, State},
};
use smallvec::SmallVec;
use thrum_core::sim::{GameRuntime, PublicationPage};

/// What `settle_before_frame` recorded so `finish_after_frame` can re-settle if a frame function
/// edited the rig, cut or retargeted.
pub(super) struct PictureSettle {
    pre_settle: RigSnapshot,
    settled: Camera2d,
    snap: bool,
}

/// The characters of everybody who plays at this machine, the first player's first.
pub(super) fn ours(screen: &ScreenState, state: &State) -> SmallVec<[Entity; SEAT_COUNT]> {
    let first = screen.player.unwrap_or(Player::FIRST);
    let friends = screen.input.friends.iter().map(|friend| friend.player);
    std::iter::once(first)
        .chain(friends)
        .filter_map(|player| state.roster.get(player)?.character)
        .collect()
}

/// What the rig follows in this picture, as the world page shows it, and whether it is the first
/// player's character.
fn target_of(
    camera: &Camera2d,
    screen: &ScreenState,
    state: &State,
) -> (SmallVec<[Entity; SEAT_COUNT]>, bool) {
    match camera.target {
        Target::Point => (SmallVec::new(), false),
        Target::Character => {
            let player = screen.player.unwrap_or(Player::FIRST);
            let entry = state.roster.get(player);
            let mine = entry.and_then(|entry| entry.character);
            (mine.into_iter().collect(), true)
        }
        Target::Entity(entity) => (std::iter::once(entity).collect(), false),
        Target::Us(_) => (ours(screen, state), true),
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
    let (targets, mine) = target_of(camera, screen, state);
    let first = targets.first().copied();
    screen.drawn_camera_character = first.filter(|_| mine);
    let standing = screen.standing(state, runtime, Source::Page(page));
    // The rig settles before frame functions dress anything, so it follows the world.
    let stood = standing.showing(alpha, None);
    let mut places = SmallVec::<[_; SEAT_COUNT]>::new();
    for &target in &targets {
        let Some(handle) = runtime.handle(target.stable()) else {
            continue;
        };
        let Some(place) = stood.place::<Transform2d>(handle, target) else {
            continue;
        };
        let ends = standing.ends::<Transform2d>(handle, target);
        places.push((place.pose.position, ends.now.position - ends.from.position));
    }
    #[expect(clippy::cast_precision_loss, reason = "tick rates are small integers")]
    let rate = rate as f32;
    let &(position, step) = places.first()?;
    if places.len() > 1 {
        // The view stands in the middle of them, and leads nobody's run.
        let ends = |axis: usize| {
            let along = places.iter().map(move |(place, _)| place[axis]);
            let low = along.clone().fold(f32::INFINITY, f32::min);
            (low, along.fold(f32::NEG_INFINITY, f32::max))
        };
        return Some(Followed {
            position: std::array::from_fn(|axis| f32::midpoint(ends(axis).0, ends(axis).1)),
            velocity: [0.0; 2],
            reach: std::array::from_fn(|axis| (ends(axis).1 - ends(axis).0) / 2.0),
            snap,
        });
    }
    let target = first?;
    let jumped = standing.any_carrier(target, |entity| {
        screen.pending_camera_cuts.contains(&entity)
    });
    let replaced = mine && screen.submitted_camera_character != Some(target);
    Some(Followed {
        position,
        velocity: step.f32().map(|axis| axis * rate),
        reach: [0.0; 2],
        snap: snap || replaced || jumped,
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
    camera.apply_shake(viewport, screen.seconds, screen.shake());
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
