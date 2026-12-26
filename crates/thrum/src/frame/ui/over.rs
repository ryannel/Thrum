//! What stands over a thing in the world: a name, a bar of health, a mark on a goal.
//!
//! A frame function names the thing and never its place on the screen. Where that is depends on the
//! camera, which a later frame function may still move, so it is worked out when the picture's view
//! and every pose are final: a label is where its thing is in the same picture.

use crate::{Entity, Spot3d, Vec2, Vec3};

use super::{
    BoxView, Group, Panel, Place, Ui, key_id,
    nest::{At, sound},
};

/// What something is shown over: an [`Entity`], a [`Spot3d`], a [`Vec3`] or `[f32; 3]` of a 3D scene,
/// or a [`Vec2`] or `[f32; 2]` of a 2D one. Over an entity it stands just above it.
///
/// ```
/// use thrum::prelude::*;
/// fn both(hero: Entity) -> [thrum::Anchor; 2] { [hero.into(), vec2(3, 4).into()] }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor(pub(crate) Thing);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Thing {
    Entity(Entity),
    Spot(Spot3d),
    Flat([f32; 2]),
}

impl From<Entity> for Anchor {
    fn from(entity: Entity) -> Self {
        Self(Thing::Entity(entity))
    }
}

impl From<Spot3d> for Anchor {
    fn from(spot: Spot3d) -> Self {
        Self(Thing::Spot(spot))
    }
}

impl From<Vec3> for Anchor {
    fn from(place: Vec3) -> Self {
        Self(Thing::Spot(place.into()))
    }
}

impl From<[f32; 3]> for Anchor {
    fn from(place: [f32; 3]) -> Self {
        Self(Thing::Spot(place.into()))
    }
}

impl From<Vec2> for Anchor {
    fn from(place: Vec2) -> Self {
        [place.x.float(), place.y.float()].into()
    }
}

impl From<[f32; 2]> for Anchor {
    fn from(place: [f32; 2]) -> Self {
        Self(Thing::Flat(place))
    }
}

/// Where a group stands in the world, and what it asks of the way there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Over {
    pub(crate) thing: Thing,
    /// How much higher than it would, in the world's units.
    pub(crate) raised: f32,
    /// Whether a wall between it and the eye hides it.
    pub(crate) walls: bool,
    /// How far from the eye it can still be read.
    pub(crate) within: Option<f32>,
    /// Whether it waits at the edge of the screen while its thing is off it.
    pub(crate) kept: bool,
    /// Where this picture has it.
    pub(crate) seen: Seen,
}

/// Where one picture has a thing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Seen {
    /// Across and down, as shares of the picture.
    pub(crate) at: [f32; 2],
    /// How far away it is, to draw a nearer one over a farther one.
    pub(crate) depth: f32,
    pub(crate) alpha: f32,
}

/// Something over a thing in the world, which may say when it shows.
///
/// ```
/// use thrum::prelude::*;
/// fn name(mut ui: Ui, hero: Screen<Option<Entity>>) {
///     if let Some(hero) = *hero {
///         let label: thrum::OverView<'_> = ui.over(hero, |ui| ui.text("Ada"));
///         label.hidden_by_walls();
///     }
/// }
/// ```
pub struct OverView<'a>(BoxView<'a>);

#[expect(
    clippy::return_self_not_must_use,
    reason = "a label is already described, and each word says more about it"
)]
impl OverView<'_> {
    fn over(self, change: impl FnOnce(&mut Over)) -> Self {
        let At { state, group, .. } = self.0.at;
        if let Some(over) = &mut state.borrow_mut().draft[group].over {
            change(over);
        }
        self
    }

    /// Hide it while a wall of a 3D scene's level, or its ground, is between the camera and the
    /// thing. Nothing is between them in a 2D scene.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn rival(mut ui: Ui) { ui.over([4.0, 2.0, -9.0], |ui| ui.text("Rival")).hidden_by_walls(); }
    /// ```
    pub fn hidden_by_walls(self) -> Self {
        self.over(|over| over.walls = true)
    }

    /// Show it only this close to the camera in a 3D scene, or to the middle of the picture in a 2D
    /// one, in the world's units. It fades over the last fifth of the way.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn sign(mut ui: Ui) { ui.over([4.0, 2.0, -9.0], |ui| ui.text("Bakery")).within(12.0); }
    /// ```
    pub fn within(self, distance: f32) -> Self {
        self.over(|over| over.within = Some(sound(distance, f32::MAX).max(0.0)))
    }

    /// Keep it on the screen while its thing is off it, at the edge in the thing's direction: the way
    /// to a goal.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn goal(mut ui: Ui) { ui.over([0.0, 3.0, -80.0], |ui| ui.text("Finish")).kept_on_screen(); }
    /// ```
    pub fn kept_on_screen(self) -> Self {
        self.over(|over| over.kept = true)
    }

    /// Stand this much higher over the thing, in the world's units, or lower where it is negative.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn name(mut ui: Ui, bird: Screen<Option<Entity>>) {
    ///     if let Some(bird) = *bird { ui.over(bird, |ui| ui.text("Wren")).raised(0.4); }
    /// }
    /// ```
    pub fn raised(self, units: f32) -> Self {
        self.over(|over| over.raised = sound(units, 0.0))
    }

    /// Draw this behind it: the theme's panel, a colour or a picture. Without it the words stand on
    /// the scene with a soft shadow.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn says(mut ui: Ui) { ui.over(vec2(3, 4), |ui| ui.text("Hello!")).panel(Panel::Theme); }
    /// ```
    pub fn panel(self, panel: Panel) -> Self {
        Self(self.0.panel(panel))
    }

    /// Draw it at this opacity, from 0 to 1.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn faint(mut ui: Ui) { ui.over(vec2(3, 4), |ui| ui.text("...")).alpha(0.5); }
    /// ```
    pub fn alpha(self, alpha: f32) -> Self {
        Self(self.0.alpha(alpha))
    }

    /// Draw it this many points to the right and down of where it stands, as a number that floats
    /// away does.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn hit(mut ui: Ui, since: Screen<f32>) { ui.over(vec2(3, 4), |ui| ui.text("-12")).offset([0.0, -40.0 * *since]); }
    /// ```
    pub fn offset(self, points: [f32; 2]) -> Self {
        Self(self.0.offset(points))
    }

    /// Draw it this many times as large.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn crit(mut ui: Ui) { ui.over(vec2(3, 4), |ui| ui.text("CRIT")).grown(1.5); }
    /// ```
    pub fn grown(self, times: f32) -> Self {
        Self(self.0.grown(times))
    }
}

impl<'a> Ui<'a> {
    /// Describe something that stands over a thing in the world and follows it: a name, a bar of
    /// health, the way to a goal. It is centred there with its foot on the thing, it keeps its size
    /// however far away the thing is, and it stands under the rest of the interface. It is not there
    /// while its thing is off the screen or gone.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// # #[derive(Component)] struct Health { left: Num }
    /// fn names(mut ui: Ui, heroes: Query<(Entity, &Health)>) {
    ///     for (hero, health) in heroes.iter() {
    ///         ui.over(hero, |ui| {
    ///             ui.text("Ada");
    ///             ui.bar(health.left.f32());
    ///         });
    ///     }
    /// }
    /// ```
    pub fn over<R>(
        &mut self,
        thing: impl Into<Anchor>,
        content: impl FnOnce(&mut Self) -> R,
    ) -> OverView<'a> {
        let thing = thing.into().0;
        // The thing itself tells its label from the others, whatever order they come in. Two over one
        // thing are told apart by their own.
        let ordinal = match thing {
            Thing::Entity(entity)
            | Thing::Spot(Spot3d(crate::frame::spot::Spot::On(entity, _))) => {
                let own = key_id(entity.0);
                let mut state = self.state.borrow_mut();
                let count = state.labelled.entry(own).or_default();
                *count += 1;
                Some(own.wrapping_add(*count))
            }
            _ => None,
        };
        let group = Group {
            over: Some(Over {
                thing,
                raised: 0.0,
                walls: false,
                within: None,
                kept: false,
                seen: Seen {
                    at: [0.5; 2],
                    depth: 0.0,
                    alpha: 1.0,
                },
            }),
            ..Group::new(Place::Over)
        };
        OverView(self.placed(group, ordinal, content))
    }
}
