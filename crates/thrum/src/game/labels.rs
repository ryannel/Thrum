//! Where the labels over things are in one picture. A frame function names the thing, and the camera
//! and every pose are final only when all of them have run.

use glam::Vec3 as Point;

use crate::{
    Collider2d, Collider3d, Entity, Model, Num, Shape2d, Transform2d, Transform3d,
    frame::{
        camera3d::{Room, View},
        shape::{DEFAULT_VIEWPORT, ShapeView},
        spot::{Spot, Spot3d},
        standing::{Showing, Source},
        ui::{Over, Seen, Thing, key_id, toward},
    },
};

use super::TestGame;

/// The part of its distance over which a label fades away.
const FADES: f32 = 0.2;
/// How far past the edge of the picture, in shares of it, a label may still show a part of itself.
const ASIDE: f32 = 0.15;

/// What the camera of one picture sees.
enum Sight<'a> {
    Deep {
        view: View,
        extent: [f32; 2],
        room: Room<'a>,
    },
    Flat(ShapeView),
}

/// A place in the picture, and how far away it is.
struct Found {
    at: [f32; 2],
    depth: f32,
    /// Whether nothing solid is between.
    clear: bool,
}

impl TestGame {
    pub(super) fn settle_labels(
        &mut self,
        page: &thrum_core::sim::PublicationPage,
        [alpha, dt]: [f32; 2],
        viewport: Option<[f32; 2]>,
    ) {
        let interface = self.screen.interface.get_mut();
        if !interface.draft.iter().any(|group| group.over.is_some()) {
            interface.sighted.clear();
            return;
        }
        let mut groups = std::mem::take(&mut interface.draft);
        let before = std::mem::take(&mut interface.sighted);
        let screen = &self.screen;
        let state = &self.authority.state;
        let extent = viewport.unwrap_or(DEFAULT_VIEWPORT);
        let view = &self.views[state.scene];
        let sight = match screen.view3d {
            Some(seen) if view.camera3d.is_some() => Sight::Deep {
                view: seen,
                extent,
                room: Room {
                    ground: view.floor(),
                    level: Some(state.level3d.view(None, Num::ZERO)),
                },
            },
            _ => {
                let camera = screen.value::<crate::Camera2d>().unwrap_or_default();
                Sight::Flat(ShapeView::from_camera(camera, viewport))
            }
        };
        let looks = screen.looks.borrow();
        let standing = screen.standing(state, &self.runtime, Source::Page(page));
        let showing = standing.showing(alpha, Some(&looks));
        let mut sighted = std::collections::HashMap::new();
        // One thing may have several, and each fades by itself.
        let mut labels = std::collections::HashMap::<u128, u64>::new();
        groups.retain_mut(|group| {
            let Some(over) = &mut group.over else {
                return true;
            };
            let thing = match over.thing {
                Thing::Entity(entity) => entity.0,
                _ => 0,
            };
            let count = labels.entry(thing).or_default();
            *count += 1;
            let key = key_id((thing, *count));
            let place = self.place_of(showing, over);
            let found = place.and_then(|place| sight.find(place, over));
            // A place that is no number, or too far for one, is nowhere in the picture.
            let Some(found) = found.filter(|found| found.at.iter().all(|side| side.is_finite()))
            else {
                return false;
            };
            let to = if found.clear { found.near(over) } else { 0.0 };
            // One that goes behind a wall fades, and one that is new is as it is.
            let eased = before.get(&key).map_or(to, |at| toward(*at, to, dt));
            let alpha = if (eased - to).abs() < 0.02 || dt <= 0.0 {
                to
            } else {
                eased
            };
            sighted.insert(key, alpha);
            over.seen = Seen {
                at: found.at,
                depth: found.depth,
                alpha,
            };
            alpha > 0.0
        });
        drop(looks);
        let interface = self.screen.interface.get_mut();
        interface.draft = groups;
        interface.sighted = sighted;
    }

    /// The point of the world a label stands on. A thing that is gone, hidden or never stood has none.
    fn place_of(&self, showing: Showing<'_>, over: &Over) -> Option<[f32; 3]> {
        let raised = |[x, y, z]: [f32; 3]| [x, y + over.raised, z];
        let entity = match over.thing {
            Thing::Flat([x, y]) => return Some(raised([x, y, 0.0])),
            Thing::Spot(Spot3d(Spot::At(at))) => return Some(raised(at)),
            Thing::Spot(spot @ Spot3d(Spot::On(entity, _))) => {
                self.there(showing, entity)?;
                let events = self.frames_events.as_ref();
                return showing.spot(spot, events).map(|spot| raised(spot.at));
            }
            Thing::Entity(entity) => entity,
        };
        let handle = self.there(showing, entity)?;
        // A page has only what pictures ask it for, and the world has every size.
        let standing = self.committed();
        if let Some(stood) = showing.shown::<Transform3d>(handle, entity) {
            let [x, y, z] = stood.pose.position;
            let pose = standing.ends::<Transform3d>(handle, entity).now;
            let top = standing
                .read::<Collider3d>(handle)
                .map(|body| body.top(pose));
            let top = top.or_else(|| {
                let model = standing.read::<Model>(handle)?;
                Some((model.centre().y + model.size.y / 2) * pose.scale.abs())
            });
            let top = top.map_or(0.0, Num::float);
            return (!stood.hidden).then(|| raised([x, y + top, z]));
        }
        let stood = showing.shown::<Transform2d>(handle, entity)?;
        let [x, y] = stood.pose.position;
        let scale = standing.ends::<Transform2d>(handle, entity).now.scale.abs();
        let top = standing.read::<Collider2d>(handle).map(|body| {
            let up = body.geometry().reach_along(crate::vec2(0, 1));
            (body.offset_now().y + up) * scale
        });
        let top = top.or_else(|| {
            let shape = standing.read::<Shape2d>(handle)?;
            Some(shape.size.y / 2 * scale)
        });
        let top = top.map_or(0.0, Num::float);
        (!stood.hidden).then(|| raised([x, y + top, 0.0]))
    }

    fn there(&self, showing: Showing<'_>, entity: Entity) -> Option<thrum_core::Handle> {
        let state = &self.authority.state;
        let handle = showing.standing.handle(entity)?;
        (!state.tree.is_disabled(entity)).then_some(handle)
    }
}

impl Sight<'_> {
    /// Where a point of the world is in the picture, or none where its label is not shown.
    fn find(&self, place: [f32; 3], over: &Over) -> Option<Found> {
        match self {
            Self::Deep { view, extent, room } => {
                let [from, to] = [view.eye, place].map(Point::from_array);
                let pixel = view.pixel(place, *extent);
                let share = pixel.map(|[x, y]| [x / extent[0], y / extent[1]]);
                let inside = share.is_some_and(inside);
                let at = match share {
                    Some(share) if inside || !over.kept => share,
                    _ if over.kept => view.way_off(place),
                    _ => return None,
                };
                if !inside && !over.kept {
                    return None;
                }
                // What it stands on is a little in front of the wall behind it.
                let clear = !over.walls || !inside || room.clear_way(from, to, 0.02) > 0.98;
                Some(Found {
                    at,
                    depth: from.distance(to),
                    clear,
                })
            }
            Self::Flat(view) => {
                let share = [0, 1].map(|axis| {
                    (place[axis] - view.min[axis]) / (view.max[axis] - view.min[axis]).max(1e-6)
                });
                let at = [share[0], 1.0 - share[1]];
                let inside = inside(at);
                let off =
                    [0, 1].map(|axis| place[axis] - f32::midpoint(view.min[axis], view.max[axis]));
                (inside || over.kept).then(|| Found {
                    at,
                    depth: off[0].hypot(off[1]),
                    clear: true,
                })
            }
        }
    }
}

fn inside(at: [f32; 2]) -> bool {
    at.iter().all(|side| (-ASIDE..=1.0 + ASIDE).contains(side))
}

impl Found {
    /// How clear it is for how far away it is.
    fn near(&self, over: &Over) -> f32 {
        over.within.map_or(1.0, |most| {
            let fades = (most * FADES).max(1e-4);
            ((most - self.depth) / fades).clamp(0.0, 1.0)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::DEFAULT_VIEWPORT;
    use crate::{self as thrum, TestGame};
    use thrum::prelude::*;

    const WALLS: Layer = Layer::new("walls");

    #[derive(Component)]
    struct Moth;

    fn fly(mut moths: Query<'_, &mut Transform3d, With<Moth>>, tick: Tick) {
        for at in &mut moths {
            at.position.x += tick.dt() * 6;
        }
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "frame functions take their parameters by value"
    )]
    fn names(mut ui: Ui<'_>, moths: Query<'_, Entity, With<Moth>>) {
        for moth in &moths {
            ui.over(moth, |ui| ui.text("Seen through walls"));
            ui.over(moth, |ui| ui.text("Hidden by them"))
                .hidden_by_walls();
            ui.over(moth, |ui| ui.text("Near ones only")).within(6.0);
        }
        ui.over([200.0, 0.0, -4.0], |ui| ui.text("The way out"))
            .kept_on_screen();
        ui.over([200.0, 0.0, -4.0], |ui| ui.text("Far aside"));
        ui.over([f32::NAN, 0.0, -4.0], |ui| ui.text("Nowhere"))
            .kept_on_screen();
    }

    /// A wall stands between the eye and the middle of the way the moth flies.
    fn hall(mut level: LevelMut3d<'_>, mut entities: Entities<'_>) {
        let wall = Model::cuboid(2, 6, 0.5).standing();
        level.add(wall, vec3(0, 0, 2), WALLS);
        entities.spawn((
            Transform3d::at(-4, 1, 0),
            Model::sphere(0.5),
            Collider3d::sphere(0.5),
            Moth,
        ));
    }

    fn game() -> TestGame {
        let game = Game::new("Labels").scene(|scene: &mut Scene| {
            scene.camera(Camera3d::looking_at([0.0, 1.0, 8.0], [0.0, 1.0, 0.0]));
            scene.on_enter(hall);
            scene.rules(fly);
            scene.each_frame(names);
        });
        game.test().expect("a game")
    }

    fn draw(game: &mut TestGame, dt: f32, alpha: f32) {
        game.draw_sample(dt, Some(alpha), None).expect("a picture");
        game.submit_screen_interface();
    }

    /// Where a label is, in shares of the picture, and how clear.
    fn label(game: &TestGame, words: &str) -> Option<([f32; 2], f32)> {
        let interface = game.screen.interface.borrow();
        let mut groups = interface.submitted.iter();
        let group = groups.find(|group| group.elements.iter().any(|one| one.says(words)))?;
        let seen = group.over.as_ref()?.seen;
        Some((seen.at, seen.alpha))
    }

    #[test]
    fn a_label_goes_with_its_thing_in_every_picture_between_two_ticks() {
        let mut game = game();
        for _ in 0..4 {
            game.step().expect("a tick");
        }
        let moth = game.find::<With<Moth>>()[0];
        let mut shown = Vec::new();
        for alpha in [0.0, 0.25, 0.5, 0.75, 1.0] {
            draw(&mut game, 0.0, alpha);
            let ([x, y], _) = label(&game, "Seen through walls").expect("a label");
            // Its foot is on top of the moth's own body, where this picture shows it.
            let [across, up, deep] = game.screen().model_pose(moth).expect("a moth").position;
            let camera = game.screen.view3d.expect("a camera");
            let foot = camera.pixel([across, up + 0.5, deep], DEFAULT_VIEWPORT);
            let [right, down] = foot.expect("in the picture");
            let [wide, high] = DEFAULT_VIEWPORT;
            let away = [x - right / wide, y - down / high];
            assert!(away.iter().all(|side| side.abs() < 1e-3), "{away:?}");
            shown.push(x);
        }
        let steps: Vec<_> = shown.windows(2).map(|two| two[1] - two[0]).collect();
        let even = steps.iter().all(|step| (step - steps[0]).abs() < 1e-3);
        assert!(even && steps[0] > 1e-3, "{steps:?}");
    }

    #[test]
    fn a_label_that_asks_to_be_hidden_fades_behind_a_wall_and_the_rest_stay() {
        let mut game = game();
        let mut least = 1.0_f32;
        let mut seen = [false; 3];
        for _ in 0..90 {
            game.step().expect("a tick");
            draw(&mut game, 1.0 / 60.0, 1.0);
            let (_, always) = label(&game, "Seen through walls").expect("over the wall too");
            assert_eq!(always.to_bits(), 1.0_f32.to_bits());
            let hidden = label(&game, "Hidden by them").map_or(0.0, |(_, alpha)| alpha);
            let phase = usize::from(seen[0]) + usize::from(seen[1]);
            seen[phase.min(2)] |= [hidden > 0.99, hidden <= 0.0, hidden > 0.99][phase.min(2)];
            // It goes and comes over a few pictures, and in none by more than a part of itself.
            least = least.min(hidden);
            assert!(label(&game, "Near ones only").is_none(), "eight metres off");
        }
        assert!(seen == [true; 3] && least <= 0.0, "{seen:?}");
    }

    #[test]
    fn a_place_off_the_picture_keeps_only_the_label_that_asks_for_it() {
        let mut game = game();
        game.step().expect("a tick");
        draw(&mut game, 0.0, 1.0);
        let ([x, _], _) = label(&game, "The way out").expect("at the edge");
        assert!(x >= 1.0, "to the right: {x}");
        assert!(label(&game, "Far aside").is_none());
        assert!(label(&game, "Nowhere").is_none());
    }

    #[test]
    fn the_label_of_a_thing_that_is_gone_goes_with_it() {
        let mut game = game();
        game.step().expect("a tick");
        draw(&mut game, 0.0, 1.0);
        assert!(label(&game, "Seen through walls").is_some());
        let moth = game.find::<With<Moth>>()[0];
        game.despawn(moth).expect("a moth");
        game.step().expect("a tick");
        draw(&mut game, 0.0, 1.0);
        assert!(label(&game, "Seen through walls").is_none());
    }
}
