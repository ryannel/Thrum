//! The presentation rig follows a sampled world page. Keep a cut pending
//! through skipped submissions in both playback tracing and hosted drawing.
use super::{Camera2d, Entity, Player, PublicationPage, Stored, TestGame, Transform2d};
use crate::frame::camera::Target;

impl TestGame {
    pub(in crate::game) fn begin_camera_frame(&mut self) {
        let screen = &mut self.screen;
        screen.pending_camera_cuts.extend(&screen.pending_pose_cuts);
    }

    pub(in crate::game) fn camera_for_picture(
        &mut self,
        page: &PublicationPage,
        alpha: f32,
        dt: f32,
        entering: bool,
    ) -> (Camera2d, Option<Entity>) {
        let mut camera = self.screen.value::<Camera2d>().unwrap_or_default();
        let target = match camera.target {
            Target::Point => None,
            Target::Character => self
                .authority
                .state
                .roster
                .get(self.screen.player.unwrap_or(Player::FIRST))
                .and_then(|entry| entry.character),
            Target::Entity(entity) => Some(entity),
        };
        let mut followed_character = None;
        if !self.frozen_trace()
            && let Some(target) = target
            && let Some(handle) = self.runtime.handle(target.stable())
            && let Some(at) = page.component::<Stored<Transform2d>>(handle)
        {
            let previous = page.previous_component::<Stored<Transform2d>>(handle);
            let cut = self.authority.state.cuts.contains(&target);
            let p = || crate::Pose2d::sample(at.0, previous.map(|at| at.0), alpha, cut, false);
            #[cfg(feature = "multiplayer")]
            let p = self.screen.prediction.pose2d(target).unwrap_or_else(p);
            #[cfg(not(feature = "multiplayer"))]
            let p = p();
            if matches!(camera.target, Target::Character) {
                followed_character = Some(target);
            }
            let replacement = followed_character.is_some()
                && self.screen.submitted_camera_character != followed_character;
            camera.follow_position(
                p.position,
                dt,
                entering || replacement || self.screen.pending_camera_cuts.contains(&target),
            );
        }
        self.screen.set_value(camera);
        (camera, followed_character)
    }

    pub(in crate::game) fn commit_camera(&mut self, character: Option<Entity>) {
        self.screen.pending_camera_cuts.clear();
        self.screen.submitted_camera_character = character;
    }
}
