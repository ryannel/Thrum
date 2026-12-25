//! What the level of a 3D scene does to its sounds.

use std::collections::BTreeMap;

use crate::{Entity, Layers, Level3d, Num, doors3d::Doorway, vec3};

use super::{EntityVoice, place::Ear};

/// How the place of a 3D scene changes what is heard in it: `scene.acoustics` says it, and a
/// frame function changes it with `Screen<Acoustics>`.
///
/// ```
/// use thrum::prelude::*;
/// const ROCK: Layer = Layer::new("rock");
/// fn quarry(scene: &mut Scene) { scene.acoustics(Acoustics::valley().walls(ROCK)); }
/// ```
#[derive(Clone, Debug, Default)]
pub struct Acoustics {
    /// The layers that muffle, or every layer.
    walls: Option<Layers>,
    echo: Option<Echo>,
}

/// What a place gives back of the sounds in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Echo {
    /// Metres to the nearest wall or slope.
    pub(crate) size: f32,
    /// The gain of the first answer.
    pub(crate) answers: f32,
    /// How loud the tail is against its sound.
    pub(crate) wash: f32,
    /// Seconds in which the tail falls by 60 decibels.
    pub(crate) tail: f32,
    /// Hertz above which an answer loses its treble.
    pub(crate) treble: f32,
    /// How far an answer is spread out in time, from 0 for a bare wall to 1 for a wooded slope.
    pub(crate) ragged: f32,
}

const ROOM: Echo = Echo {
    size: 3.0,
    answers: 0.35,
    wash: 0.5,
    tail: 0.5,
    treble: 6_000.0,
    ragged: 0.3,
};
const HALL: Echo = Echo {
    size: 14.0,
    answers: 0.3,
    wash: 0.5,
    tail: 2.2,
    treble: 5_000.0,
    ragged: 0.4,
};
const CAVE: Echo = Echo {
    size: 9.0,
    answers: 0.45,
    wash: 0.7,
    tail: 3.5,
    treble: 3_500.0,
    ragged: 0.6,
};
const VALLEY: Echo = Echo {
    size: 120.0,
    answers: 0.5,
    // Quiet, so that each slope is heard by itself.
    wash: 0.1,
    tail: 2.5,
    treble: 2_500.0,
    ragged: 0.4,
};
/// The nearest and farthest that `size` puts the walls, in metres.
const SIZES: [f32; 2] = [1.0, 170.0];
/// The shortest and longest a tail lasts, in seconds, however large the place.
const TAILS: [f32; 2] = [0.15, 8.0];

impl Acoustics {
    /// Open air: no echo, and every layer of the level muffles what is behind it. A scene that
    /// does not say its acoustics is open.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn outside(mut acoustics: Screen<Acoustics>) { *acoustics = Acoustics::open(); }
    /// ```
    pub const fn open() -> Self {
        Self {
            walls: None,
            echo: None,
        }
    }

    const fn with(echo: Echo) -> Self {
        Self {
            walls: None,
            echo: Some(echo),
        }
    }

    /// A valley: the nearest slope answers a shot after 0.7 seconds, the others after it, each from
    /// its own side and the later the duller.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn river(scene: &mut Scene) { scene.acoustics(Acoustics::valley().size(150)); }
    /// ```
    pub const fn valley() -> Self {
        Self::with(VALLEY)
    }

    /// A furnished room of six metres: close, short and a little dull.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn kitchen(scene: &mut Scene) { scene.acoustics(Acoustics::room()); }
    /// ```
    pub const fn room() -> Self {
        Self::with(ROOM)
    }

    /// A hall or a church, whose tail lasts two seconds.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn nave(scene: &mut Scene) { scene.acoustics(Acoustics::hall()); }
    /// ```
    pub const fn hall() -> Self {
        Self::with(HALL)
    }

    /// A cave: loud, dull and long.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn grotto(scene: &mut Scene) { scene.acoustics(Acoustics::cave().echo(0.6)); }
    /// ```
    pub const fn cave() -> Self {
        Self::with(CAVE)
    }

    /// How loud the echo is: 0.5 for half as loud as the place gives it, 0 for none, and at most 2.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _carpeted = Acoustics::room().echo(0.5);
    /// ```
    #[must_use]
    pub fn echo(mut self, loud: f32) -> Self {
        let loud = if loud.is_finite() {
            loud.clamp(0.0, 2.0)
        } else {
            0.0
        };
        if let Some(echo) = &mut self.echo {
            echo.answers = (echo.answers * loud).min(1.0);
            echo.wash = (echo.wash * loud).min(1.0);
        }
        self
    }

    /// How far off the nearest wall or slope is, from 1 to 170 metres. The first echo comes when a
    /// sound has gone there and back, and a larger place rings for longer.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _small = Acoustics::cave().size(4);
    /// ```
    #[must_use]
    pub fn size(mut self, metres: impl Into<Num>) -> Self {
        let metres = metres.into().float().clamp(SIZES[0], SIZES[1]);
        if let Some(echo) = &mut self.echo {
            echo.tail = (echo.tail * metres / echo.size).clamp(TAILS[0], TAILS[1]);
            echo.size = metres;
        }
        self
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

    /// What the place gives back, if anything.
    #[cfg(feature = "sound")]
    pub(super) fn gives_back(&self) -> Option<Echo> {
        self.echo
            .filter(|echo| echo.answers > 0.0 || echo.wash > 0.0)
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
    /// How much the last line said is taken of it.
    takes: f32,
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
    /// The doorways whose leaves are not open, and how much each muffles.
    pub(crate) doors: &'a [(Doorway, f32)],
}

impl Place<'_> {
    /// How much of a sound is taken on its way to the ear: all by the level, and some by a door.
    fn muffles(&self, place: [f32; 3]) -> f32 {
        let Some((level, acoustics)) = self.level else {
            return 0.0;
        };
        if acoustics.blocks(level, self.ear, place) {
            return 1.0;
        }
        // A door's own creak is in its doorway, and is not behind it.
        let away = self.ear.distance(place);
        if self.doors.is_empty() || away <= f64::from(CLOSE) {
            return 0.0;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the share of a line is between 0 and 1"
        )]
        let share = (1.0 - f64::from(CLOSE) / away) as f32;
        let [x, y, z] = self.ear.at;
        let ear = vec3(x, y, z);
        let [x, y, z] = std::array::from_fn(|axis| {
            self.ear.at[axis] + (place[axis] - self.ear.at[axis]) * share
        });
        let end = vec3(x, y, z);
        let behind = self.doors.iter().filter(|(way, _)| {
            way.crossed(ear, end, [Num::ZERO, crate::num(0.05)])
                .is_some()
        });
        behind.map(|(_, takes)| *takes).fold(0.0, f32::max)
    }
}

impl Walls {
    #[cfg(feature = "multiplayer")]
    pub(super) fn renumber(
        &mut self,
        renumbered: &crate::game::multiplayer::prediction::births::Renumbered,
    ) {
        renumbered.keys(&mut self.loops);
    }

    /// Begin a picture's lines.
    pub(super) const fn begin(&mut self) {
        self.pictures += 1;
        self.plays = 0;
    }

    /// The muffle of a sound that starts now. Past the picture's lines a sound starts clear.
    pub(super) fn play(&mut self, around: Place<'_>, place: [f32; 3]) -> f32 {
        if around.level.is_none() || self.plays == LINES {
            return 0.0;
        }
        self.plays += 1;
        around.muffles(place)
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
        if around.level.is_none() {
            self.loops.clear();
            return;
        }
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
            let takes = around.muffles(place);
            let wall = self.loops.entry(entity).or_insert(Wall {
                takes,
                muffle: takes,
                judged: 0,
            });
            wall.takes = takes;
            wall.judged = self.pictures;
        }
        let step = (dt / SOFTENED).clamp(0.0, 1.0);
        for (entity, wall) in &mut self.loops {
            wall.muffle += (wall.takes - wall.muffle).clamp(-step, step);
            if let Some(voice) = loops.get_mut(entity) {
                voice.muffle = wall.muffle;
            }
        }
    }
}
