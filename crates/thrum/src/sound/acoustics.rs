//! What the level of a 3D scene does to its sounds.

use std::collections::BTreeMap;

use crate::{Entity, Layers, Level3d, vec3};

use super::{EntityVoice, place::Ear};

/// How the place of a 3D scene changes what is heard in it: `scene.acoustics` says it, and a
/// frame function changes it with `Screen<Acoustics>`.
///
/// ```
/// use thrum::prelude::*;
/// const ROCK: Layer = Layer::new("rock");
/// fn quarry(scene: &mut Scene) { scene.acoustics(Acoustics::open().walls(ROCK)); }
/// ```
#[derive(Clone, Debug, Default)]
pub struct Acoustics {
    /// The layers that muffle, or every layer.
    walls: Option<Layers>,
}

impl Acoustics {
    /// Open air: no echo, and every layer of the level muffles what is behind it. A scene that
    /// does not say its acoustics is open.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn outside(mut acoustics: Screen<Acoustics>) { *acoustics = Acoustics::open(); }
    /// ```
    pub const fn open() -> Self {
        Self { walls: None }
    }

    /// Only these layers of the level muffle, so glass or a hedge on another lets sound through.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _town = Acoustics::open().walls((Layer::new("brick"), Layer::new("roof")));
    /// ```
    #[must_use]
    pub fn walls(mut self, layers: impl Into<Layers>) -> Self {
        self.walls = Some(layers.into());
        self
    }

    /// Whether the level stands between an ear and a place.
    fn blocks(&self, level: Level3d<'_>, ear: Ear, place: [f32; 3]) -> bool {
        let distance = ear.distance(place);
        if distance <= f64::from(CLOSE) {
            return false;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the share of a line is between 0 and 1"
        )]
        let share = (1.0 - f64::from(CLOSE) / distance) as f32;
        let end: [f32; 3] =
            std::array::from_fn(|axis| ear.at[axis] + (place[axis] - ear.at[axis]) * share);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the line is longer than 0.3 metres"
        )]
        let [x, y, z] = {
            let beyond = 1.0 + (f64::from(FACE) / distance) as f32;
            let away: [f32; 3] =
                std::array::from_fn(|axis| ear.at[axis] + (place[axis] - ear.at[axis]) * beyond);
            [away[0], away[1] + 2.0 * FACE, away[2]]
        };
        let blocked = |lift: f32| {
            level.blocks(
                vec3(ear.at[0], ear.at[1], ear.at[2]),
                vec3(end[0], end[1] + lift, end[2]),
                vec3(x, y, z),
                self.walls.as_ref(),
            )
        };
        blocked(0.0) && blocked(SUNK)
    }
}

/// How short of a place a line of hearing ends, in metres, so that a wall a sound is on, such as
/// the one a shot has just hit, does not muffle it.
const CLOSE: f32 = 0.3;

/// How far behind and above its place a sound is taken to be, in metres, when its own box is looked
/// for. A sound on the far face of a wall is then outside the wall, and one at the foot of a
/// machine is inside the machine.
const FACE: f32 = 0.01;

/// How far a sound may have sunk into the ground, as a foot does, and still be on top of it, in
/// metres. A line that meets the level is cast once more to this far above its end.
const SUNK: f32 = 0.05;

/// The sounds judged in a picture of those that start in it, and again of the loops.
const LINES: usize = 8;

/// The time a wall takes to open or close between a loop and the listener, in seconds.
const SOFTENED: f32 = 0.15;

#[derive(Clone, Copy)]
struct Wall {
    /// Whether the last line met the level.
    blocked: bool,
    /// What is heard of it, on the way to that.
    muffle: f32,
    /// The picture of the last line.
    judged: u64,
}

/// What the level puts between the listener and each loop, cast for a few loops in every picture.
#[derive(Default)]
pub(super) struct Walls {
    loops: BTreeMap<Entity, Wall>,
    pictures: u64,
    plays: usize,
}

/// What a picture's sounds are judged by.
#[derive(Clone, Copy)]
pub(crate) struct Place<'a> {
    pub(crate) ear: Ear,
    /// The level and acoustics of a 3D scene.
    pub(crate) level: Option<(Level3d<'a>, &'a Acoustics)>,
}

impl Walls {
    /// Begin a picture's lines.
    pub(super) const fn begin(&mut self) {
        self.pictures += 1;
        self.plays = 0;
    }

    /// The muffle of a sound that starts now. Past the picture's lines a sound starts clear.
    pub(super) fn play(&mut self, around: Place<'_>, place: [f32; 3]) -> f32 {
        let Some((level, acoustics)) = around.level else {
            return 0.0;
        };
        if self.plays == LINES {
            return 0.0;
        }
        self.plays += 1;
        f32::from(acoustics.blocks(level, around.ear, place))
    }

    /// Give each loop its muffle. The loops not yet judged and those judged longest ago have
    /// this picture's lines, and a loop keeps what `Shown<Sound>` said for it.
    pub(super) fn loops(
        &mut self,
        around: Place<'_>,
        dt: f32,
        loops: &mut BTreeMap<Entity, EntityVoice>,
        said: impl Fn(Entity) -> bool,
    ) {
        let Some((level, acoustics)) = around.level else {
            self.loops.clear();
            return;
        };
        let mut due = Vec::new();
        for (&entity, voice) in &*loops {
            if let Some((place, radius)) = voice.place
                && !said(entity)
                && around.ear.distance(place) < f64::from(radius)
            {
                let judged = self.loops.get(&entity).map_or(0, |wall| wall.judged);
                due.push((judged, entity, place));
            }
        }
        // A loop out of range is judged afresh when it comes back.
        let in_range = |entity| {
            due.binary_search_by_key(&entity, |&(_, near, _)| near)
                .is_ok()
        };
        self.loops.retain(|&entity, _| in_range(entity));
        due.sort_unstable_by_key(|&(judged, entity, _)| (judged, entity));
        for (_, entity, place) in due.into_iter().take(LINES) {
            let blocked = acoustics.blocks(level, around.ear, place);
            let wall = self.loops.entry(entity).or_insert(Wall {
                blocked,
                muffle: f32::from(blocked),
                judged: 0,
            });
            wall.blocked = blocked;
            wall.judged = self.pictures;
        }
        let step = (dt / SOFTENED).clamp(0.0, 1.0);
        for (entity, wall) in &mut self.loops {
            let target = f32::from(wall.blocked);
            wall.muffle += (target - wall.muffle).clamp(-step, step);
            if let Some(voice) = loops.get_mut(entity) {
                voice.muffle = wall.muffle;
            }
        }
    }
}
