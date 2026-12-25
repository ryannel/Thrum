//! One tick of every leaf: what was asked of it, how far it may go, and who is in its way.
//!
//! A leaf never moves into anybody or anything. It waits, and what it waits for decides how that ends: a
//! person is passed through after a moment, with the leaf not solid while he is in it, and a crate or a
//! cupboard keeps the door as it is. So nobody is pinned behind a leaf, thrown by it or shut in by it.

use thrum_sim3d::{Shape, overlap};

use crate::{
    Body3d, Collider3d, Emit, Entity, Error, Family, Level3d, Num, Params, Players, Query, Result,
    Rot3, Seconds, Tick, Transform3d, Vec3, Walker3d, Without, num, space3d::Solid,
    transform::Transform, vec3,
};

use super::{Asked, Door3d, DoorUse, DoorUsed3d, Doorway, Goes};

/// How long a leaf that opens waits for somebody to step out of its way.
const PATIENCE: Seconds = Seconds::lit(1.0);
/// How long a thing keeps a leaf from opening before that is said.
const STUCK: Seconds = Seconds::lit(1.5);
/// The room a leaf keeps to a person, and how far it goes into what a body gives way by.
const ROOM: Num = num(0.03);
const GIVES: Num = num(-0.012);
/// How much of its time a leaf takes that is forced.
const FLIES: Num = num(0.35);
/// Into how many parts a swing is cut to see how much of it is free.
const LOOKS: i32 = 8;
/// How near the free ends of two leaves come that are one door, in metres.
const MEETS: Num = num(0.12);
/// The part of a leaf at its hinge that turns inside the frame.
const IN_FRAME: Num = num(0.3);
/// How far from the leaf's edge its frame begins, at most.
const FRAME: Num = num(0.05);
/// Half the depth of the doorway that somebody stands in, from the leaf.
const DEEP: Num = num(0.45);

/// One tick of the doors.
pub(super) fn step(
    leaves: &mut Leaves<'_, '_, '_, '_>,
    bodies: &Bodies<'_, '_, '_, '_, '_>,
    posts: Doorposts<'_>,
) -> Result {
    let Doorposts {
        _hung,
        level,
        family,
        players,
        tick,
        mut used,
    } = posts;
    let mut rows = Vec::new();
    for (entity, door, at, collider) in &*leaves {
        let Some(collider) = collider else {
            return Err(bare(entity));
        };
        rows.push(Row::new(entity, *door, *at, collider, &family));
    }
    if rows.is_empty() {
        return Ok(());
    }
    // One that is new, or was moved by a rule, may be the other half of another, and a pair that comes
    // from a save has other entities than it had.
    if rows.iter().any(|row| row.settled || !row.has_twin(&rows)) {
        pair(&mut rows);
    }
    for index in 0..rows.len() {
        hear(&mut rows, index, &mut used);
    }
    let characters: Vec<Entity> = players
        .iter()
        .filter_map(|player| players.character(player))
        .collect();
    let dt = Seconds::lit(1.0) * tick.dt();
    for row in &mut rows {
        if row.rests() {
            continue;
        }
        let near = near(row, bodies, &family, &characters);
        row.turn(&near, &level, dt, &mut used);
    }
    for (row, (_, door, at, collider)) in rows.into_iter().zip(leaves.iter_mut()) {
        if *at != row.door.posed {
            *at = row.door.posed;
        }
        if let Some(collider) = collider
            && row.door.yields != row.yielded
        {
            collider.set_solid(!row.door.yields);
        }
        if *door != row.door {
            *door = row.door;
        }
    }
    Ok(())
}

/// The step's leaves, whose references each have a lifetime of their own.
pub(super) type Leaves<'t, 'a, 'b, 'c> = Query<
    't,
    (
        Entity,
        &'a mut Door3d,
        &'b mut Transform3d,
        Option<&'c mut Collider3d>,
    ),
>;

/// Everything else that a leaf can meet.
pub(super) type Bodies<'t, 'a, 'b, 'c, 'd> = Query<
    't,
    (
        Entity,
        &'a Transform3d,
        &'b Collider3d,
        Option<&'c Body3d>,
        Option<&'d Walker3d>,
    ),
    Without<Door3d>,
>;

/// That a scene names the doors' step.
/// ```
/// assert_eq!(thrum::doors3d::Hung, thrum::doors3d::Hung);
/// ```
#[doc(hidden)]
#[derive(crate::Resource, Copy, Default)]
pub struct Hung;

/// What the step reads and says besides the leaves and the bodies.
/// ```
/// use thrum::prelude::*;
/// fn yard(scene: &mut Scene) { scene.rules(doors3d::step); }
/// ```
#[doc(hidden)]
#[derive(Params)]
pub struct Doorposts<'t> {
    _hung: crate::Res<'t, Hung>,
    level: Level3d<'t>,
    family: Family<'t>,
    players: Players<'t>,
    tick: Tick,
    used: Emit<'t, DoorUsed3d>,
}

/// Refuse a door in a scene that never moves it.
pub(crate) fn unstepped(rule: &str) -> Error {
    Error::refused(
        "T0633",
        rule,
        "the scene has doors, and none of its rules is doors3d::step",
        "Name doors3d::step in scene.rules, after the rules that open doors and before walkers3d::step.",
    )
}

fn bare(entity: Entity) -> Error {
    Error::refused(
        "T0634",
        format!("doors3d::step, {entity:?}"),
        "a Door3d has no Collider3d",
        "Give the leaf a box as large as its Model, as in Collider3d::cuboid(0.9, 2.1, 0.05).standing().",
    )
}

/// One leaf of the tick.
struct Row {
    entity: Entity,
    door: Door3d,
    /// What it is a part of, whose own things are in nobody's way.
    whole: Entity,
    parent: Option<Transform3d>,
    collider: Collider3d,
    /// The leaf's lowest and highest corner about its entity.
    size: [Vec3; 2],
    /// Whether where it stands shut is new.
    settled: bool,
    yielded: bool,
}

/// Somebody or something near a leaf.
struct Near {
    shapes: Vec<Shape>,
    at: Vec3,
    what: What,
    /// Whether its body is fixed, as that of a wall which is no level piece is.
    fixed: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum What {
    /// Somebody who steps aside.
    Person,
    /// A body that a leaf can push a little.
    Loose,
    /// Anything else.
    Thing,
}

impl Row {
    fn new(
        entity: Entity,
        mut door: Door3d,
        at: Transform3d,
        collider: &Collider3d,
        family: &Family<'_>,
    ) -> Self {
        let size = extent(collider);
        let tree = family.tree();
        let parent = tree.parent(entity).map(|parent| family.world3d(parent));
        let yielded = door.yields;
        // Where a rule has moved the leaf, the whole doorway has gone along.
        let settled = door.shut.is_none() || at != door.posed;
        if settled {
            let gone = door.motion(size, door.gone(door.share));
            let rotation = at.rotation * gone.rotation.inverse();
            let shift = rotation.rotate(gone.position * at.scale);
            door.shut = Some(if door.shut.is_none() {
                at
            } else {
                Transform3d {
                    position: at.position - shift,
                    rotation,
                    scale: at.scale,
                }
            });
        }
        let mut row = Self {
            entity,
            door,
            whole: tree.ancestors(entity).last().unwrap_or(entity),
            parent,
            collider: *collider,
            size,
            settled,
            yielded,
        };
        if settled {
            row.door.posed = row.own(door.share);
        }
        row.place();
        row
    }

    /// Whether it stands as it should and nobody is in it.
    fn rests(&self) -> bool {
        let door = &self.door;
        let there = if door.wanted { Num::ONE } else { Num::ZERO };
        let shuts = door.wanted && door.shuts_after.is_some();
        door.share == there && !shuts && !door.yields
    }

    /// The leaf's own transform when it has had this share of its time.
    fn own(&self, share: Num) -> Transform3d {
        let shut = self.door.shut.unwrap_or(self.door.posed);
        if share == 0 {
            shut
        } else {
            shut.compose(self.door.motion(self.size, self.door.gone(share)))
        }
    }

    fn world(&self, own: Transform3d) -> Transform3d {
        self.parent.map_or(own, |parent| parent.compose(own))
    }

    /// Take in where the doorway and the leaf are in the world.
    fn place(&mut self) {
        let shut = self.world(self.own(Num::ZERO));
        let [low, high] = self.size;
        let middle = vec3((low.x + high.x) / 2, low.y, (low.z + high.z) / 2);
        let across = shut.rotation.rotate(Vec3::X);
        let now = self.world(self.door.posed);
        let high_up = vec3(0, (high.y - low.y) / 2, 0);
        let way = Doorway {
            sill: shut.compose(Transform3d::from(middle)).position,
            along: vec3(across.x, 0, across.z).normalized_or_zero(),
            half: (high.x - low.x) / 2 * shut.scale.abs(),
            height: (high.y - low.y) * shut.scale.abs(),
            leaf: now.compose(Transform3d::from(middle + high_up)).position,
        };
        if self.door.way != way {
            self.door.way = way;
        }
    }

    /// Whether the leaf it has for its other half still is that.
    fn has_twin(&self, rows: &[Self]) -> bool {
        self.door.twin.is_none_or(|twin| {
            let other = rows.binary_search_by_key(&twin, |row| row.entity);
            other.is_ok_and(|other| self.meets(&rows[other]))
        })
    }

    /// Whether another leaf is the other half of this one.
    fn meets(&self, other: &Self) -> bool {
        self.entity != other.entity
            && self.free_end().distance(other.free_end()) < MEETS
            && self.door.way.along.dot(other.door.way.along).abs() > num(0.99)
            && self.parent == other.parent
    }

    /// The world's place of the end that is not hung.
    fn free_end(&self) -> Vec3 {
        let way = &self.door.way;
        let out = if self.door.right { -way.half } else { way.half };
        way.sill + way.along * out
    }

    /// Move the leaf as far as it may go, and say what came of it.
    fn turn(
        &mut self,
        near: &[Near],
        level: &Level3d<'_>,
        dt: Seconds,
        used: &mut Emit<'_, DoorUsed3d>,
    ) {
        let there = if self.door.wanted {
            Num::ONE
        } else {
            Num::ZERO
        };
        let before = self.door.share;
        let mut stopped = None;
        if before != there {
            if self.door.wanted && before == 0 {
                self.choose_side(level);
            }
            let takes = self.door.takes.num().max(num(0.01));
            let takes = if self.door.burst {
                takes * FLIES
            } else {
                takes
            };
            let most = dt.num() / takes;
            // It comes as near as it can, to an eighth of a step.
            for part in [8, 4, 2, 1] {
                let next = before + (there - before).clamp(-most, most) * Num::from(part) / 8;
                stopped = self.met(near, before, next);
                if stopped.is_none() {
                    self.door.share = next;
                    break;
                }
            }
            self.wait(stopped, dt, used);
            self.door.posed = self.own(self.door.share);
            self.place();
        }
        if self.door.share == 0 && before > 0 {
            self.door.burst = false;
            self.say(DoorUse::Shut, used);
        }
        let inside = |near: &Near| near.what == What::Person && self.in_doorway(near.at);
        let kept = near.iter().any(inside);
        // As far open as it goes, whether a wall that is a body stops it or one of the level.
        let held = stopped.is_some_and(|what| what != What::Person);
        let stays = self.door.share == 1 || held && self.door.is_open();
        if self.door.wanted && stays && !kept {
            self.door.stood += dt;
            let after = self.door.shuts_after;
            if after.is_some_and(|after| self.door.stood >= after) {
                self.door.asked = Some(Asked::Shut { by: None });
            }
        } else if self.door.stood != Seconds::ZERO {
            self.door.stood = Seconds::ZERO;
        }
        // One who presses against a leaf that goes on through him is let through it.
        let passes = self.door.wanted && self.door.waits >= PATIENCE;
        let leaf = self.shapes(self.door.share, if passes { ROOM * 2 } else { Num::ZERO });
        self.door.yields = near
            .iter()
            .any(|near| near.what == What::Person && touch(&leaf, &near.shapes));
    }

    /// Count how long something has been in the way, and go on through a person at last.
    fn wait(&mut self, stopped: Option<What>, dt: Seconds, used: &mut Emit<'_, DoorUsed3d>) {
        let Some(what) = stopped else {
            // Whoever it goes on through is not waited for again on the same way.
            if !self.door.wanted || self.door.waits < PATIENCE || self.door.share == 1 {
                self.door.waits = Seconds::ZERO;
            }
            self.door.jammed = false;
            return;
        };
        let before = self.door.waits;
        self.door.waits += dt;
        if self.door.wanted
            && what != What::Person
            && !self.door.is_open()
            && before < STUCK
            && self.door.waits >= STUCK
        {
            self.door.jammed = true;
            self.say(DoorUse::Blocked, used);
        }
    }

    fn say(&self, how: DoorUse, used: &mut Emit<'_, DoorUsed3d>) {
        // The other leaf says it for both.
        if self.door.twin.is_some_and(|twin| twin < self.entity) {
            return;
        }
        used.send(DoorUsed3d {
            door: self.entity,
            by: self.door.by,
            place: self.door.place(),
            how,
        });
    }

    /// What keeps the leaf from going on, if anything does.
    fn met(&self, near: &[Near], before: Num, next: Num) -> Option<What> {
        // Whoever has had time to step aside is passed through, and so is one before whom it is forced.
        let passes = self.door.wanted && (self.door.burst || self.door.waits >= PATIENCE);
        let shapes = |share, room| self.shapes(share, room);
        let person = [shapes(before, Num::ZERO), shapes(next, ROOM)];
        let thing = [shapes(before, GIVES), shapes(next, GIVES)];
        let frame = self.frame();
        let hung = [before, next].map(|share| self.outer(self.world(self.own(share))));
        let swings = matches!(self.door.goes, Goes::Swings(_));
        let mut met = None;
        for near in near {
            if near.what == What::Person && passes {
                continue;
            }
            let stops = |part: &Shape| {
                let part = std::slice::from_ref(part);
                // What a leaf hangs on, or slides into, is no more in its way than a wall of the level is.
                let holds = near.what == What::Thing && touch(&frame, part);
                let [now, then] = match near.what {
                    What::Person => &person,
                    What::Thing if !swings && (holds || near.fixed) => return false,
                    What::Thing if holds => &hung,
                    What::Loose | What::Thing => &thing,
                };
                // It does not wait for whoever is in it already.
                touch(then, part) && (near.what == What::Loose || !touch(now, part))
            };
            if near.shapes.iter().any(stops) {
                met = Some(match (met, near.what) {
                    (Some(What::Person) | None, what) => what,
                    (Some(met), _) => met,
                });
            }
        }
        met
    }

    /// The leaf's solids in the world, each larger all round by some room.
    fn shapes(&self, share: Num, room: Num) -> Vec<Shape> {
        let pose = self.world(self.own(share));
        let grown = |mut part: crate::space3d::Part| {
            if let Solid::Cuboid(half) = &mut part.solid {
                *half = vec3(
                    (half.x + room).max(0),
                    (half.y + room).max(0),
                    (half.z + room).max(0),
                );
            }
            part.placed(pose)
        };
        self.collider.parts().iter().copied().map(grown).collect()
    }

    fn in_doorway(&self, at: Vec3) -> bool {
        let way = &self.door.way;
        let to = at - way.sill;
        to.dot(way.along).abs() <= way.half + DEEP
            && to.dot(way.faces()).abs() <= DEEP + num(0.3)
            && to.y < way.height
            && to.y > num(-2.0)
    }

    /// Find which side it opens to and how far. It opens away from whoever opens it, or toward him
    /// where only that side has room.
    fn choose_side(&mut self, level: &Level3d<'_>) {
        if !matches!(self.door.goes, Goes::Swings(_)) {
            self.door.most = Num::ONE;
            return;
        }
        self.door.most = self.free(level);
        if self.door.most < self.door.clears() && !self.door.one_way {
            let away = self.door.most;
            self.door.ahead = !self.door.ahead;
            let toward = self.free(level);
            if toward > away {
                self.door.most = toward;
            } else {
                self.door.ahead = !self.door.ahead;
            }
        }
    }

    /// How much of the swing no wall is in the way of.
    fn free(&self, level: &Level3d<'_>) -> Num {
        let shut = self.own(Num::ZERO);
        for look in 1..=LOOKS {
            let gone = Num::from(look) / LOOKS;
            let pose = self.world(shut.compose(self.door.motion(self.size, gone)));
            let [low, high] = self.outside();
            if level.touching(pose.position, &part(low, high, pose)).any() {
                return Num::from(look - 1) / LOOKS;
            }
        }
        Num::ONE
    }

    /// The lowest and highest corner of the part of the leaf that leaves the frame when it swings: all
    /// but the edge at the hinge, the sill and the lintel, and half as thick.
    fn outside(&self) -> [Vec3; 2] {
        let [mut low, mut high] = self.size;
        let hinge = (high.x - low.x) * IN_FRAME;
        if self.door.right {
            high.x -= hinge;
        } else {
            low.x += hinge;
        }
        let edge = vec3(0, 0.08, (high.z - low.z) / 4);
        [low + edge, high - edge]
    }

    /// The same as a solid in the world where the leaf is somewhere.
    fn outer(&self, pose: Transform3d) -> Vec<Shape> {
        let [low, high] = self.outside();
        solid(&part(low, high, pose), pose.position)
    }

    /// A post beside the edge that the shut leaf is hung on or slides toward. What it touches is the
    /// frame or the wall that holds the leaf.
    fn frame(&self) -> Vec<Shape> {
        let [low, high] = self.size;
        let deep = (high.z - low.z) / 2;
        // The corner at the hinge comes out by half the leaf's thickness, and a leaf may hang on the
        // face of the wall as well as in it.
        let room = FRAME + deep;
        let (low, high) = match self.door.goes {
            Goes::Lifts => (
                vec3(low.x, high.y - GIVES, low.z),
                vec3(high.x, high.y + room, high.z),
            ),
            Goes::Swings(_) | Goes::Slides => {
                let around = if matches!(self.door.goes, Goes::Slides) {
                    GIVES
                } else {
                    room
                };
                let [from, to] = if self.door.right {
                    [high.x - GIVES, high.x + room]
                } else {
                    [low.x - room, low.x + GIVES]
                };
                (
                    vec3(from, low.y, low.z - around),
                    vec3(to, high.y, high.z + around),
                )
            }
        };
        let pose = self.world(self.own(Num::ZERO));
        solid(&part(low, high, pose), pose.position)
    }
}

/// The box between two corners about a leaf's entity, as a collider for where that is in the world.
fn part(low: Vec3, high: Vec3, pose: Transform3d) -> Collider3d {
    let scale = pose.scale.abs();
    let size = (high - low) * scale;
    let middle = (low + high) / 2 * scale;
    let least = num(0.01);
    Collider3d::cuboid(size.x.max(least), size.y.max(least), size.z.max(least))
        .offset(middle.x, middle.y, middle.z)
        .turned(pose.rotation)
}

fn solid(part: &Collider3d, at: Vec3) -> Vec<Shape> {
    let parts = part.parts().iter();
    parts
        .map(|part| part.placed(Transform3d::from(at)))
        .collect()
}

impl Door3d {
    /// How the leaf has moved from where it is shut, about its own entity, when it has gone so much of
    /// its whole way.
    fn motion(&self, [low, high]: [Vec3; 2], gone: Num) -> Transform3d {
        match self.goes {
            Goes::Swings(turns) => {
                let edge = if self.right { high.x } else { low.x };
                let hinge = vec3(edge, 0, (low.z + high.z) / 2);
                let turns = turns * gone;
                let turns = if self.right == self.ahead {
                    -turns
                } else {
                    turns
                };
                let rotation = Rot3::about_y(crate::Angle::turns(turns));
                Transform3d {
                    position: hinge - rotation.rotate(hinge),
                    rotation,
                    scale: Num::ONE,
                }
            }
            Goes::Slides => {
                let wide = (high.x - low.x) * gone;
                Transform3d::from(vec3(if self.right { wide } else { -wide }, 0, 0))
            }
            Goes::Lifts => Transform3d::from(vec3(0, (high.y - low.y) * gone, 0)),
        }
    }
}

/// The bounds of a leaf about its own entity.
fn extent(collider: &Collider3d) -> [Vec3; 2] {
    let bounds = collider.parts().iter().map(|part| {
        let (low, high) = part.placed(Transform3d::ORIGIN).bounds();
        [low, high].map(crate::space3d::from_point)
    });
    let both = |[low, high]: [Vec3; 2], [lower, higher]: [Vec3; 2]| {
        [
            vec3(low.x.min(lower.x), low.y.min(lower.y), low.z.min(lower.z)),
            vec3(
                high.x.max(higher.x),
                high.y.max(higher.y),
                high.z.max(higher.z),
            ),
        ]
    };
    bounds.reduce(both).unwrap_or([Vec3::ZERO; 2])
}

/// Whether any of these solids is in any of those.
fn touch(these: &[Shape], those: &[Shape]) -> bool {
    these
        .iter()
        .any(|&one| those.iter().any(|&two| overlap(one, two).unwrap_or(false)))
}

/// Everybody and everything that a leaf could meet on its way.
fn near(
    row: &Row,
    bodies: &Bodies<'_, '_, '_, '_, '_>,
    family: &Family<'_>,
    characters: &[Entity],
) -> Vec<Near> {
    let way = &row.door.way;
    let middle = way.sill + Vec3::UP * (way.height / 2);
    let reach = way.half * 2 + way.height + 1;
    let tree = family.tree();
    let mut near = Vec::new();
    for (who, own, collider, body, walker) in bodies {
        if collider.is_sensor() {
            continue;
        }
        let whole = tree.ancestors(who).last().unwrap_or(who);
        if tree.parent(who).is_none() && own.position.distance(middle) > reach + 8 {
            continue;
        }
        if whole == row.whole {
            continue;
        }
        let at = match tree.parent(who) {
            Some(_) => family.world3d(who),
            None => *own,
        };
        let shapes: Vec<Shape> = collider
            .parts()
            .iter()
            .map(|part| part.placed(at))
            .collect();
        let far = |shape: &Shape| {
            let (low, high) = shape.bounds();
            let [low, high] = [low, high].map(crate::space3d::from_point);
            let gap = |low: Num, high: Num, at: Num| (low - at).max(at - high).max(0);
            let gaps = vec3(
                gap(low.x, high.x, middle.x),
                gap(low.y, high.y, middle.y),
                gap(low.z, high.z, middle.z),
            );
            gaps.length() > reach
        };
        if shapes.iter().all(far) {
            continue;
        }
        // A capsule that no force moves is somebody whom a rule moves.
        let loose = body.is_some_and(Body3d::is_dynamic);
        let stands = matches!(collider.parts(), [part] if matches!(part.solid, Solid::Capsule(..)));
        let what = if walker.is_some() || characters.contains(&whole) || stands && !loose {
            What::Person
        } else if loose {
            What::Loose
        } else {
            What::Thing
        };
        near.push(Near {
            shapes,
            at: at.position,
            what,
            fixed: body.is_some_and(|body| !loose && !body.is_kinematic()),
        });
    }
    near
}

/// Find the leaves that are one double door.
fn pair(rows: &mut [Row]) {
    let twins: Vec<Option<Entity>> = rows
        .iter()
        .map(|row| {
            let twin = rows.iter().find(|other| row.meets(other));
            twin.map(|twin| twin.entity)
        })
        .collect();
    for (row, twin) in rows.iter_mut().zip(twins) {
        row.door.twin = twin;
    }
}

/// Take in what was asked of one leaf since the last step, which its other half is asked as well.
fn hear(rows: &mut [Row], index: usize, used: &mut Emit<'_, DoorUsed3d>) {
    let twin = rows[index].door.twin;
    let twin = twin.and_then(|twin| rows.binary_search_by_key(&twin, |row| row.entity).ok());
    if std::mem::take(&mut rows[index].door.turned)
        && let Some(twin) = twin
    {
        rows[twin].door.locked = rows[index].door.locked;
    }
    let Some(asked) = rows[index].door.asked.take() else {
        return;
    };
    let was_shut = !rows[index].door.wanted && rows[index].door.share == 0;
    let place = rows[index].door.place();
    let entity = rows[index].entity;
    let mut say = |by, how| {
        used.send(DoorUsed3d {
            door: entity,
            by,
            place,
            how,
        });
    };
    if let Asked::Open { by, burst, .. } = asked {
        if rows[index].door.locked && was_shut && !burst {
            say(by, DoorUse::Locked);
            return;
        }
        if burst && !rows[index].door.is_open() {
            say(by, DoorUse::Burst);
        } else if was_shut {
            say(by, DoorUse::Opened);
        }
    }
    for index in [Some(index), twin].into_iter().flatten() {
        let door = &mut rows[index].door;
        door.waits = Seconds::ZERO;
        door.jammed = false;
        door.stood = Seconds::ZERO;
        match asked {
            Asked::Open { from, by, burst } => {
                if door.share == 0 {
                    let ahead = (from - door.way.sill).dot(door.way.faces()) > 0;
                    door.ahead = door.one_way || !ahead;
                }
                door.wanted = true;
                door.burst = burst;
                if burst {
                    door.locked = false;
                }
                door.by = by;
            }
            Asked::Shut { by } => {
                door.wanted = false;
                door.burst = false;
                door.by = by;
            }
        }
    }
}
