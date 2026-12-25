//! The one settle of a screen's 3D camera.
//!
//! Every picture of a 3D scene settles the camera here, as `camera` does for 2D: before the frame
//! functions, so that they read this picture's view, and again after them when one changed the
//! rig. Nothing here touches the world.
use crate::{
    Camera3d, Collider3d, Entity, Transform3d,
    frame::{
        ScreenState,
        camera::Target,
        camera3d::{Followed, Room},
        held::Hand,
        standing::Source,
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
    /// The world's ticks in a second.
    pub(super) rate: u32,
    /// How far the player's look turns the camera, in radians to the left and up.
    pub(super) turn: Option<[f32; 2]>,
    pub(super) alpha: f32,
    pub(super) dt: f32,
    pub(super) viewport: Option<[f32; 2]>,
    /// The height of the scene's level ground.
    pub(super) ground: Option<f32>,
    /// Nothing drawn before belongs in this one: the scene is new to this screen, or a shot begins.
    pub(super) cut: bool,
    /// The picture stands alone, with nothing before it to ease from.
    pub(super) snap: bool,
    /// How many seconds the world went on since the last picture, if that leads up to this one.
    pub(super) went: Option<f32>,
}

/// What the camera was before and after its first settle, for a frame function's edits.
pub(super) struct Settled {
    before: Camera3d,
    after: Camera3d,
    cut: bool,
}

impl Picture<'_> {
    /// The middle of several people, and how far they stand from it.
    fn between(self, people: &[Entity], screen: &ScreenState) -> Option<Followed> {
        let standing = screen.standing(self.state, self.runtime, Source::Page(self.page));
        let stood = standing.showing(self.alpha, None);
        let mut ends: Option<[[f32; 3]; 2]> = None;
        let mut pose = None;
        for &entity in people {
            let Some(handle) = self.runtime.handle(entity.stable()) else {
                continue;
            };
            let Some(place) = stood.place::<Transform3d>(handle, entity) else {
                continue;
            };
            let at = place.pose.position;
            pose.get_or_insert(place.pose);
            let [low, high] = ends.unwrap_or([at; 2]);
            ends = Some([
                std::array::from_fn(|axis| low[axis].min(at[axis])),
                std::array::from_fn(|axis| high[axis].max(at[axis])),
            ]);
        }
        let ([low, high], mut pose) = ends.zip(pose)?;
        pose.position = std::array::from_fn(|axis| f32::midpoint(low[axis], high[axis]));
        Some(Followed {
            pose,
            middle: None,
            reach: std::array::from_fn(|axis| (high[axis] - low[axis]) / 2.0),
            snap: false,
            velocity: [0.0; 3],
            moved: self.went,
        })
    }

    fn followed(self, camera: &Camera3d, screen: &mut ScreenState) -> Option<Followed> {
        let player = screen.player.unwrap_or(crate::Player::FIRST);
        let (entity, mine) = match camera.target {
            Target::Point => return None,
            Target::Entity(entity) => (entity, false),
            Target::Character => (self.state.roster.get(player)?.character?, true),
            Target::Us(_) => {
                let people = super::camera::ours(screen, self.state);
                if people.len() > 1 {
                    return self.between(&people, screen);
                }
                (*people.first()?, true)
            }
        };
        if mine {
            screen.drawn_camera_character = Some(entity);
        }
        let handle = self.runtime.handle(entity.stable())?;
        let source = Source::Page(self.page);
        let standing = screen.standing(self.state, self.runtime, source);
        // The rig settles before frame functions dress anything, so it follows the world.
        let stood = standing.showing(self.alpha, None);
        let pose = stood.place::<Transform3d>(handle, entity)?.pose;
        let ends = standing.ends::<Transform3d>(handle, entity);
        #[expect(clippy::cast_precision_loss, reason = "a rate is a small number")]
        let rate = self.rate as f32;
        let way = ends.now.position - ends.from.position;
        // The middle of the body, which stands clear of everything solid.
        let middle = standing.read::<Collider3d>(handle).and_then(|body| {
            let part = body.parts().first()?;
            Some((part.centre(ends.now) - ends.now.position).f32())
        });
        let jumped = standing.any_carrier(entity, |entity| {
            screen.pending_camera_cuts.contains(&entity)
        });
        let replaced = mine && screen.submitted_camera_character != Some(entity);
        // What a match lets this screen run ahead moves by the screen's own clock.
        let ahead = standing.leads(entity);
        let moved = |went: f32| if ahead && went > 0.0 { self.dt } else { went };
        Some(Followed {
            pose,
            middle,
            reach: [0.0; 3],
            snap: replaced || jumped,
            velocity: way.f32().map(|axis| axis * rate),
            moved: self.went.map(moved),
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
    camera.see_through(screen.value::<crate::Lens>().map_or(0.0, |lens| lens.bow()));
    let before = camera;
    let cut = picture.settle(&mut camera, screen, picture.dt) || picture.cut;
    screen.set_value(camera);
    Some(Settled {
        before,
        after: camera,
        cut,
    })
}

/// Settle again after the frame functions when one changed the camera, then lay on what is only seen,
/// give the picture its view and put what the player holds in front of it.
pub(super) fn finish_after_frame(
    settled: Option<Settled>,
    screen: &mut ScreenState,
    picture: Picture<'_>,
) {
    let (Some(settled), Some(mut camera)) = (settled, screen.value::<Camera3d>()) else {
        return;
    };
    screen.input.hold_looks(camera.is_lent());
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
    } else if !(camera.same_rig(&settled.after) && camera.shows_as(&settled.after)) {
        camera.rewind(&settled.before);
        cut |= picture.settle(&mut camera, screen, picture.dt);
    }
    let steady = camera.view();
    screen.heard3d = Some(steady);
    camera.apply_kicks(screen.seconds_f64);
    camera.apply_shake(screen.seconds, screen.shake());
    let mut view = camera.view();
    let sway = screen
        .sway
        .go_on(steady, screen.seconds_f64, picture.dt, cut || picture.snap);
    let models = &mut screen.looks.get_mut().models;
    models.settle(Hand { view, sway }, screen.seconds_f64);
    if let Some(near) = models.near(view) {
        view.near = view.near.min(near);
    }
    if let Some(mut lens) = screen.value::<crate::Lens>() {
        lens.settle(screen.seconds_f64, screen.comfort().flashes);
        screen.set_value(lens);
    }
    screen.view3d = Some(view);
    screen.view3d_cuts += u64::from(cut);
    camera.advance(picture.dt);
    screen.set_value(camera);
}

#[cfg(test)]
mod tests;
