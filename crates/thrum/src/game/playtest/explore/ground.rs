//! Where in a level a player's body would fit, whether or not anybody can get there.

use thrum_playtest::explore::{Level, Never, Thing, clusters, missing};

use super::player::Known;
use crate::{
    Collider2d, Collider3d, Layer, Layers, Num, Transform2d, Transform3d, Vec3, game::TestGame,
    num, vec2, vec3,
};

/// The most cells across a level is looked at. A larger one is looked at in larger steps.
const ACROSS: f32 = 160.0;
/// Parts of a level that are told. The rest are counted.
const TOLD: usize = 8;

/// What the level is like, as far as the places somebody stood tell.
pub(super) struct Ground {
    /// The layers a player stands on, or in a level seen from above, those it does not enter.
    layers: Vec<Layer>,
    /// Whether a player falls until something holds it.
    falls: bool,
}

/// A body to try places with.
enum Shape {
    Flat(Box<Collider2d>),
    Deep(Box<Collider3d>),
}

fn point(at: [f32; 3]) -> Vec3 {
    vec3(num(at[0]), num(at[1]), num(at[2]))
}

impl TestGame {
    fn shape(&self, entity: crate::Entity) -> Option<Shape> {
        if self.get::<Transform2d>(entity).is_ok() {
            return self
                .get::<Collider2d>(entity)
                .ok()
                .map(|body| Shape::Flat(Box::new(body)));
        }
        self.get::<Transform3d>(entity).ok()?;
        self.get::<Collider3d>(entity)
            .ok()
            .map(|body| Shape::Deep(Box::new(body)))
    }

    /// How wide and how tall a thing's body is. A thing with none is taken for a unit.
    pub(super) fn size_of(&self, entity: crate::Entity) -> [f32; 2] {
        use crate::space::Geometry;
        let size = match self.shape(entity) {
            Some(Shape::Flat(body)) => match body.geometry() {
                Geometry::Circle(radius) => [radius * 2; 2],
                Geometry::Rect(half) => [half.x * 2, half.y * 2],
                Geometry::Capsule(radius, half) => [radius * 2, (radius + half) * 2],
                Geometry::Polygon(points, count) => {
                    let used = &points[..usize::from(count).min(points.len())];
                    let of = |axis: fn(&crate::Vec2) -> Num| {
                        let ends = used.iter().map(axis);
                        let (low, high) = ends.fold((num(0.0), num(0.0)), |(low, high), at| {
                            (low.min(at), high.max(at))
                        });
                        high - low
                    };
                    [of(|at| at.x), of(|at| at.y)]
                }
            },
            Some(Shape::Deep(body)) => {
                let (mut across, mut up) = (Num::ZERO, Num::ZERO);
                for part in body.parts() {
                    let (low, high) = part.placed(Transform3d::ORIGIN).bounds();
                    across = across
                        .max(Num(high.x) - Num(low.x))
                        .max(Num(high.z) - Num(low.z));
                    up = up.max(Num(high.y) - Num(low.y));
                }
                [across, up]
            }
            None => [Num::ONE; 2],
        };
        // The scale of the thing itself is part of how large it is.
        let scale = self.get::<Transform2d>(entity).map_or_else(
            |_| {
                self.get::<Transform3d>(entity)
                    .map_or(1.0, |at| at.scale.float())
            },
            |at| at.scale.float(),
        );
        size.map(|side| (side.float() * scale).max(0.05))
    }

    /// Whether a body has room there. One that only touches a wall or the ground has none, by a
    /// hair.
    fn fits(&self, shape: &Shape, at: [f32; 3], layers: &Layers) -> bool {
        !match shape {
            Shape::Flat(body) => {
                let at = vec2(num(at[0]), num(at[1]));
                self.level2d().touching(at, body).on(layers.clone()).any()
            }
            Shape::Deep(body) => {
                let touching = self.level3d().touching(point(at), body);
                touching.on(layers.clone()).any()
            }
        }
    }

    /// Whether the middle of a body is in something solid on this layer.
    fn is_within(&self, shape: &Shape, at: [f32; 3], layer: Layer) -> bool {
        match shape {
            Shape::Flat(_) => self.level2d().solid_at(vec2(num(at[0]), num(at[1]))) == Some(layer),
            Shape::Deep(body) => {
                let at = Transform3d::from(point(at));
                let parts = body.parts();
                let mut middles = parts.iter().map(|part| part.centre(at));
                middles.any(|middle| self.level3d().solid_at(middle) == Some(layer))
            }
        }
    }

    /// Move a body a little way down on these layers. Says where it came to, and whether a floor
    /// holds it there.
    fn lower(&self, shape: &Shape, at: [f32; 3], down: f32, layers: &Layers) -> ([f32; 3], bool) {
        match shape {
            Shape::Flat(body) => {
                let level = self.level2d();
                let from = vec2(num(at[0]), num(at[1]));
                let moved = level
                    .move_shape(from, body, vec2(0, num(-down)))
                    .on(layers.clone());
                (
                    [moved.position.x.float(), moved.position.y.float(), 0.0],
                    moved.on_floor(),
                )
            }
            Shape::Deep(body) => {
                let level = self.level3d();
                let moved = level
                    .move_shape(point(at), body, vec3(0, num(-down), 0))
                    .snap_down(0)
                    .on(layers.clone());
                let to = moved.position;
                ([to.x.float(), to.y.float(), to.z.float()], moved.on_floor())
            }
        }
    }

    /// Whether a body gets straight from one place to another on foot.
    fn walks(&self, shape: &Shape, from: [f32; 3], to: [f32; 3], layers: &Layers) -> bool {
        let arrived = match shape {
            Shape::Flat(body) => {
                let step = vec2(num(to[0] - from[0]), num(to[1] - from[1]));
                let from = vec2(num(from[0]), num(from[1]));
                let to = self
                    .level2d()
                    .move_shape(from, body, step)
                    .on(layers.clone());
                [to.position.x.float(), to.position.y.float(), 0.0]
            }
            Shape::Deep(body) => {
                let step = point(to) - point(from);
                let to = self
                    .level3d()
                    .move_shape(point(from), body, step)
                    .on(layers.clone());
                [to.position.x, to.position.y, to.position.z].map(Num::float)
            }
        };
        (0..3).all(|axis| (arrived[axis] - to[axis]).abs() < 0.35)
    }

    /// Learn from places somebody was at what holds a player and whether it falls.
    pub(super) fn learn_ground(&self, entity: crate::Entity, stood: &[[f32; 3]]) -> Option<Ground> {
        let shape = self.shape(entity)?;
        let mut layers: Vec<Layer> = match shape {
            Shape::Flat(_) => self.level2d().solids().map(|(layer, _)| layer).collect(),
            Shape::Deep(_) => self.level3d().layers().to_vec(),
        };
        layers.sort_unstable();
        layers.dedup();
        // Some from everywhere.
        let every = stood.len().div_ceil(200).max(1);
        let stood: Vec<_> = stood.iter().step_by(every).collect();
        if stood.is_empty() || layers.is_empty() {
            return None;
        }
        let (mut holds, mut entered) = (Vec::new(), Vec::new());
        let mut held = 0;
        for layer in layers {
            let one = Layers::of(layer);
            let down = |at: &&&[f32; 3]| {
                // From a little above, because a body can rest a hair deep in what holds it.
                let (to, floor) = self.lower(&shape, [at[0], at[1] + 0.05, at[2]], 0.12, &one);
                floor && (to[1] - at[1]).abs() < 0.05
            };
            let on = stood.iter().filter(down).count();
            let inside = |at: &&&[f32; 3]| self.is_within(&shape, ***at, layer);
            if on * 50 >= stood.len() {
                holds.push(layer);
                held += on;
            } else if stood.iter().filter(inside).count() == 0 {
                entered.push(layer);
            }
        }
        let falls = held * 3 >= stood.len();
        // From above, a level is what a player does not go into.
        let mut layers = holds;
        if !falls {
            layers.extend(entered);
        }
        Some(Ground { layers, falls })
    }
}

/// Look over the level for places a body would stand, and tell which of them nobody got to.
pub(super) fn survey(
    game: &TestGame,
    entity: Option<crate::Entity>,
    known: &Known,
    places: Vec<([f32; 3], u64, bool)>,
    mut things: Vec<Thing>,
) -> Level {
    let cell = known.cell;
    let stood: Vec<_> = places
        .iter()
        .filter(|place| place.2)
        .map(|place| place.0)
        .collect();
    let ground = entity.and_then(|entity| game.learn_ground(entity, &stood));
    let falls = ground.as_ref().is_some_and(|ground| ground.falls);
    let deep = entity.is_some_and(|entity| matches!(game.shape(entity), Some(Shape::Deep(_))))
        || game.authority.state.space3d;
    for thing in &mut things {
        thing.reached = places.iter().any(|(at, ..)| touches(*at, thing.at, known));
    }
    let mut level = Level {
        above: deep || !falls,
        places,
        things,
        ..Level::default()
    };
    let (mut low, mut high) = extent(game, deep, &level);
    // A player that fell out went on for ever, and the picture is of the level.
    let beside = 3.0 * known.height;
    let [lowest, highest] = [
        low.map(|axis| axis - beside),
        high.map(|axis| axis + beside),
    ];
    for (at, ..) in &level.places {
        for axis in 0..3 {
            low[axis] = low[axis].min((at[axis] - cell).max(lowest[axis]));
            high[axis] = high[axis].max((at[axis] + cell).min(highest[axis]));
        }
    }
    (level.min, level.max) = (low, high);
    if !deep {
        let solids = game.level2d().solids();
        level.solid = solids
            .map(|(_, box_)| [box_.min.x, box_.min.y, box_.max.x, box_.max.y].map(Num::float))
            .collect();
    }
    let step = cell.max((high[0] - low[0]).max(high[2] - low[2]) / ACROSS);
    if deep {
        level.ground = Some(heights(game, low, high, step));
    }
    let (Some(ground), Some(shape)) = (ground, entity.and_then(|entity| game.shape(entity))) else {
        return level;
    };
    let layers = ground
        .layers
        .iter()
        .fold(None, |all: Option<Layers>, layer| {
            Some(all.map_or_else(|| Layers::of(*layer), |all| all.with(*layer)))
        });
    let Some(layers) = layers else { return level };
    let mut fits = Vec::new();
    // The same grid as the places, so that each has one to be compared with.
    let columns = |axis: usize| {
        let first = (low[axis] / step).floor();
        (0..)
            .map(move |index| (first + index as f32 + 0.5) * step)
            .take_while(move |at| *at < high[axis])
    };
    for x in columns(0) {
        let across: Vec<f32> = if deep {
            columns(2).collect()
        } else {
            vec![0.0]
        };
        for z in across {
            if falls {
                stands(
                    game,
                    &shape,
                    [x, z],
                    (low[1], high[1]),
                    known,
                    &layers,
                    &mut fits,
                );
            } else {
                for y in columns(1) {
                    if game.fits(&shape, [x, y, z], &layers) {
                        fits.push([x, y, z]);
                    }
                }
            }
        }
    }
    // A step up is a step nobody makes by standing a little to the side, so height counts more.
    let squeeze = if falls {
        step / (0.45 * known.height).min(step)
    } else {
        1.0
    };
    let squeezed = |at: &[f32; 3]| [at[0], at[1] * squeeze, at[2]];
    let near = 1.45 * step;
    let here: Vec<_> = stood.iter().map(squeezed).collect();
    let all: Vec<_> = fits.iter().map(squeezed).collect();
    let gone = missing(&all, &here, near);
    level.standing = Some([fits.len() - gone.len(), fits.len()]);
    let gone: Vec<[f32; 3]> = gone.into_iter().map(|index| fits[index]).collect();
    let tight: Vec<_> = gone.iter().map(squeezed).collect();
    for part in clusters(&tight, near) {
        let part: Vec<[f32; 3]> = part.into_iter().map(|index| gone[index]).collect();
        let Some(never) = told(game, &shape, &layers, &part, &stood, &level, known, falls) else {
            continue;
        };
        level.unreached.extend(&part);
        level.never.push(never);
    }
    // What holds something matters most, and then what looks as if a player should get there.
    let far = |never: &Never| never.off[0].hypot(never.off[1]);
    level.never.sort_by(|a, b| {
        let held = a.holds.is_empty().cmp(&b.holds.is_empty());
        held.then(far(a).total_cmp(&far(b)))
    });
    // The top of a wall is a place to stand that nobody is meant to get to. High over everywhere
    // the player was, only what holds something is told.
    let all = level.never.len();
    let high = 2.5 * known.height;
    level
        .never
        .retain(|never| !never.holds.is_empty() || never.off[1] < high);
    level.never.truncate(TOLD);
    level.more = all - level.never.len();
    level
}

fn touches(player: [f32; 3], thing: [f32; 3], known: &Known) -> bool {
    let across = (player[0] - thing[0]).hypot(player[2] - thing[2]);
    let up = thing[1] - player[1];
    across <= 1.3 * known.cell && up.abs() <= known.height.max(known.cell) * 1.3
}

/// A part of the level nobody got to, unless it is only farther along ground somebody was on.
fn told(
    game: &TestGame,
    shape: &Shape,
    layers: &Layers,
    part: &[[f32; 3]],
    stood: &[[f32; 3]],
    level: &Level,
    known: &Known,
    falls: bool,
) -> Option<Never> {
    let mut nearest = (f32::MAX, [0.0; 3], part[0]);
    for at in part {
        for near in stood {
            let far = (0..3)
                .map(|axis| (at[axis] - near[axis]).powi(2))
                .sum::<f32>();
            if far < nearest.0 {
                nearest = (far, *near, *at);
            }
        }
    }
    let (_, from, to) = nearest;
    let across = (to[0] - from[0]).hypot(to[2] - from[2]);
    let level_with = (to[1] - from[1]).abs() < 0.35 * known.height || level.above && !falls;
    if across <= 2.5 * known.cell && level_with && game.walks(shape, from, to, layers) {
        return None;
    }
    let holds: Vec<_> = level
        .things
        .iter()
        .filter(|thing| !thing.reached && part.iter().any(|at| touches(*at, thing.at, known)))
        .map(|thing| thing.name.clone())
        .collect();
    // One corner of a slope is no part of a level, unless something is there.
    if part.len() < 2 && holds.is_empty() {
        return None;
    }
    let mut middle = [0.0; 3];
    for at in part {
        for axis in 0..3 {
            middle[axis] += at[axis] / part.len() as f32;
        }
    }
    Some(Never {
        at: middle,
        places: part.len(),
        holds,
        off: [across, to[1] - from[1]],
        nearest: from,
    })
}

fn extent(game: &TestGame, deep: bool, level: &Level) -> ([f32; 3], [f32; 3]) {
    let mut ends = Vec::new();
    if deep && game.authority.state.level3d.recipe.piece_count() > 0 {
        let bounds = game.level3d().bounds();
        ends.push([bounds.min.x, bounds.min.y, bounds.min.z].map(Num::float));
        ends.push([bounds.max.x, bounds.max.y, bounds.max.z].map(Num::float));
    } else if game.level2d().piece_count() > 0 {
        let bounds = game.level2d().bounds();
        ends.push([bounds.min.x.float(), bounds.min.y.float(), 0.0]);
        ends.push([bounds.max.x.float(), bounds.max.y.float(), 0.0]);
    }
    if ends.iter().flatten().any(|axis| !axis.is_finite()) || ends.is_empty() {
        ends = level.places.iter().map(|place| place.0).collect();
    }
    let of = |pick: fn(f32, f32) -> f32, from: f32| {
        [0, 1, 2].map(|axis| ends.iter().map(|end| end[axis]).fold(from, pick))
    };
    if ends.is_empty() {
        return ([0.0; 3], [0.0; 3]);
    }
    (of(f32::min, f32::MAX), of(f32::max, f32::MIN))
}

/// Every height at one place across the level where a body would stand, from the top down.
fn stands(
    game: &TestGame,
    shape: &Shape,
    [x, z]: [f32; 2],
    (low, high): (f32, f32),
    known: &Known,
    layers: &Layers,
    fits: &mut Vec<[f32; 3]>,
) {
    let step = (0.45 * known.height).max(0.1);
    let mut y = high + known.height;
    let mut inside = 0;
    while y > low - known.height {
        if !game.fits(shape, [x, y, z], layers) {
            y -= step;
            // Under the ground of a terrain there is nothing more to find.
            inside += 1;
            if inside > 400 {
                return;
            }
            continue;
        }
        let (at, floor) = game.lower(shape, [x, y, z], step, layers);
        if floor {
            fits.push(at);
            y = at[1] - step;
        } else {
            y = at[1].min(y - step * 0.5);
        }
    }
}

/// How high the ground is over a level in space, for a picture of it from above.
fn heights(game: &TestGame, low: [f32; 3], high: [f32; 3], step: f32) -> (usize, Vec<Option<f32>>) {
    let level = game.level3d();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a level is at most 320 of these steps across"
    )]
    let count = |axis: usize| {
        (((high[axis] - low[axis]) / step * 2.0).ceil() as usize).clamp(1, 2 * ACROSS as usize + 2)
    };
    let (columns, rows) = (count(0), count(2));
    let mut heights = Vec::with_capacity(columns * rows);
    for row in 0..rows {
        for column in 0..columns {
            let x = low[0] + (column as f32 + 0.5) * step / 2.0;
            let z = low[2] + (row as f32 + 0.5) * step / 2.0;
            heights.push(level.ground_height(num(x), num(z)).map(Num::float));
        }
    }
    (columns, heights)
}
