//! What a screen holds of a thing goes with the thing when its number changes.
//!
//! A guest's machine steps the last ticks of a match again when a guess was wrong. What those ticks make can come out
//! under other numbers, and the screen has drawn some of it by then. A flash, a smoke trail or a loop that is under way
//! belongs to the thing and not to its number. A part of the screen that keeps something of an entity from one picture
//! to the next is named here, or keeps it by [`called`](super::standing::Standing::called).
use super::{
    ScreenState,
    camera::Target,
    spot::{Spot, Spot3d},
};
use crate::game::multiplayer::prediction::births::Renumbered;

impl ScreenState {
    pub(crate) fn renumber(&mut self, renumbered: &Renumbered) {
        self.prediction.whole.renumber(renumbered);
        for cuts in [&mut self.pending_pose_cuts, &mut self.pending_camera_cuts] {
            *cuts = cuts.iter().filter_map(|&cut| renumbered.of(cut)).collect();
        }
        // The renderer goes by the number, and what now has it did not come from where the other was.
        self.pending_pose_cuts.extend(renumbered.taken());
        for followed in [
            &mut self.submitted_camera_character,
            &mut self.drawn_camera_character,
        ] {
            *followed = followed.and_then(|followed| renumbered.of(followed));
        }
        if let Some(mut camera) = self.value::<crate::Camera2d>() {
            camera.target.renumber(renumbered);
            self.set_value(camera);
        }
        if let Some(mut camera) = self.value::<crate::Camera3d>() {
            camera.target.renumber(renumbered);
            self.set_value(camera);
        }
        let looks = self.looks.get_mut();
        looks.dressing.renumber(renumbered);
        looks.models.renumber(renumbered);
        if let Some(particles) = &mut looks.particles {
            particles.renumber(renumbered);
        }
        if let Some(drawn) = &mut looks.drawn3d {
            drawn.renumber(renumbered);
        }
        self.figures.renumber(renumbered);
        self.speaker.get_mut().renumber(renumbered);
    }
}

impl Target {
    fn renumber(&mut self, renumbered: &Renumbered) {
        if let Self::Entity(entity) = self {
            // One that did not come to be is followed until the game says otherwise, as one that is gone is.
            *entity = renumbered.of(*entity).unwrap_or(*entity);
        }
    }
}

impl Spot3d {
    /// Whether what it is on is still there.
    pub(super) fn renumber(&mut self, renumbered: &Renumbered) -> bool {
        let Spot::On(entity, _) = &mut self.0 else {
            return true;
        };
        let now = renumbered.of(*entity);
        *entity = now.unwrap_or(*entity);
        now.is_some()
    }
}
