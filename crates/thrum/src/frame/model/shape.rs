//! Shapes that a game makes from a few numbers: turned on a lathe, drawn along a path, or cut from a
//! block.
//!
//! A [`Model`] is a component that rules copy, and such a shape has points without number. So the program
//! keeps each different shape once, for as long as it runs, and a model holds the place. What a world
//! writes of it is the shape itself.
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, OnceLock, PoisonError},
};

use super::{Model, Solid};
use crate::{
    Angle, Collider3d, Data, Num, Rot3, Vec2, Vec3,
    data::{DataReader, DataWriter, InvalidData, schema_hash},
    num, vec2, vec3,
};

mod build;
#[cfg(test)]
mod tests;

pub(crate) use build::Built;
use build::{Section, Turned, arch, drawn, ring, stairs};

/// The most points a shape is turned or drawn through.
const MOST_POINTS: usize = 64;

/// What a shape is made from.
#[derive(Data, Copy)]
enum Form {
    /// A box by its size.
    Block,
    /// Points out from an upright axis, from the foot to the top.
    Turned,
    /// The radius to the middle of a ring's bar, and the bar's.
    Ring,
    /// A round bar through points, by its radius.
    Pipe,
    /// A strip through points, by its width and thickness.
    Band,
    /// A block and what is left of it beside the way through.
    Arch,
    /// A block and how many steps climb it.
    Stairs,
    /// A radius and a height.
    Capsule,
}

/// A shape as a game asked for it.
#[derive(Clone, Debug, PartialEq)]
struct Asked {
    form: Form,
    points: Vec<Vec3>,
    /// What is asked of it beside its points: a size, or a radius and a thickness.
    size: Vec3,
    more: Num,
    /// How far its edges are rounded.
    round: Num,
    /// The thickness of its wall, or zero for a solid one.
    wall: Num,
    /// How wide its top is as a share of its foot.
    top: Num,
    smooth: bool,
}

/// A shape that the program keeps.
#[derive(Debug)]
pub(crate) struct Shape {
    asked: Asked,
    /// The same for the same shape in every build of a game.
    id: u128,
    /// The box round it, on its own axes.
    low: Vec3,
    high: Vec3,
    /// What stands on it, about the middle of its box.
    solid: OnceLock<Built>,
}

/// A shape that the program keeps, as a model holds it.
#[derive(Clone, Copy)]
pub(crate) struct Made(pub(crate) &'static Shape);

impl PartialEq for Made {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl std::fmt::Debug for Made {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.0.asked.form)
    }
}

/// What the identity of every shape begins with.
const FIRST_NAME: u128 = 0x6d61_6465_0000_0000_0000_0000_0000_0001;

/// The shapes that this program was asked for, by all that was asked.
static KEPT: LazyLock<Mutex<HashMap<Vec<u32>, &'static Shape>>> = LazyLock::new(Mutex::default);

impl Asked {
    fn new(form: Form, points: Vec<Vec3>, size: Vec3) -> Self {
        Self {
            form,
            points,
            size,
            more: Num::ZERO,
            round: Num::ZERO,
            wall: Num::ZERO,
            top: Num::ONE,
            smooth: false,
        }
    }

    fn name(&self) -> Vec<u32> {
        let bits = |number: Num| number.float().to_bits();
        let point = |at: &Vec3| [bits(at.x), bits(at.y), bits(at.z)];
        let mut name = vec![self.form as u32, u32::from(self.smooth)];
        name.extend([self.more, self.round, self.wall, self.top].map(bits));
        name.extend(point(&self.size));
        name.extend(self.points.iter().flat_map(point));
        name
    }

    /// The one that the program keeps, however often it is asked for.
    fn keep(mut self) -> Made {
        let number = |number: Num| {
            if number.float().is_finite() {
                number
            } else {
                Num::ZERO
            }
        };
        let point = |at: Vec3| vec3(number(at.x), number(at.y), number(at.z));
        self.points.truncate(MOST_POINTS);
        for at in &mut self.points {
            *at = point(*at);
        }
        self.size = point(self.size);
        for part in [
            &mut self.more,
            &mut self.round,
            &mut self.wall,
            &mut self.top,
        ] {
            *part = number(*part).max(0);
        }
        let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
        let name = self.name();
        let id = name
            .iter()
            .fold(FIRST_NAME, |id, part| schema_hash(id, &part.to_le_bytes()));
        Made(kept.entry(name).or_insert_with(|| {
            let [low, high] = self.build(&|_| 24).reach();
            Box::leak(Box::new(Shape {
                asked: self,
                id,
                low,
                high,
                solid: OnceLock::new(),
            }))
        }))
    }

    fn build(&self, sides: build::Sides<'_>) -> Built {
        let Vec3 { x, y, z } = self.size;
        let turned = |outline: &[Vec2], core: Vec2, boxed: bool| {
            Turned {
                outline,
                core,
                boxed,
                round: self.round,
                wall: self.wall,
                smooth: self.smooth,
            }
            .build(sides)
        };
        let built = match self.form {
            Form::Block => {
                let half = x.min(z) / 2;
                let outline = [vec2(half, 0), vec2(half, y)];
                turned(&outline, vec2(x / 2 - half, z / 2 - half), true)
            }
            Form::Turned => {
                let outline: Vec<_> = self.points.iter().map(|at| vec2(at.x, at.y)).collect();
                turned(&outline, Vec2::ZERO, false)
            }
            Form::Capsule => {
                let quarter = (sides(x) / 4).max(2);
                let arc = |step: i32| Angle::turns(Num::from(step) / (quarter * 4)).direction();
                let low = (0..=quarter).map(|step| vec2(arc(step).y * x, x - arc(step).x * x));
                let straight = (y - x * 2).max(0);
                let high = (0..=quarter)
                    .rev()
                    .map(|step| vec2(arc(step).y * x, x + straight + arc(step).x * x));
                let mut outline: Vec<_> = low.chain(high).collect();
                outline.dedup();
                turned(&outline, Vec2::ZERO, false)
            }
            Form::Ring => ring(x, y, sides),
            Form::Pipe => drawn(&self.points, &Section::Round(x), self.smooth, sides),
            Form::Band => drawn(&self.points, &Section::Flat(x, y), self.smooth, sides),
            Form::Arch => arch(self.size, self.more, sides).build(),
            Form::Stairs => stairs(self.size, self.more.to_i32().clamp(1, 256)).build(),
        };
        if self.top == 1 {
            return built;
        }
        let [low, high] = built.reach();
        let tall = (high.y - low.y).max(num(1e-6));
        let middle = (low + high) / 2;
        built.bent(|corner| {
            let up = (corner.at.y - low.y) / tall;
            let share = (Num::ONE + (self.top - 1) * up).max(num(1e-4));
            let [x, z] = [corner.at.x - middle.x, corner.at.z - middle.z];
            let normal = corner.normal;
            // A side leans in as the shape narrows, and its normal leans up.
            let lean = (x * normal.x + z * normal.z) * (self.top - 1) / tall / share;
            corner.normal =
                vec3(normal.x / share, normal.y - lean, normal.z / share).normalized_or_zero();
            corner.at.x = middle.x + x * share;
            corner.at.z = middle.z + z * share;
        })
    }
}

impl Shape {
    pub(crate) const fn id(&self) -> u128 {
        self.id
    }

    /// What the words that make it call it.
    #[cfg(feature = "dev")]
    pub(crate) const fn called(&self) -> &'static str {
        match self.asked.form {
            Form::Block => "cuboid",
            Form::Turned => "lathe",
            Form::Ring => "ring",
            Form::Pipe => "pipe",
            Form::Band => "band",
            Form::Arch => "arch",
            Form::Stairs => "stairs",
            Form::Capsule => "capsule",
        }
    }

    pub(crate) fn size(&self) -> Vec3 {
        self.high - self.low
    }

    /// The middle of its box.
    fn middle(&self) -> Vec3 {
        (self.low + self.high) / 2
    }

    /// Whether its transform is where its points are counted from, and not in its middle.
    fn has_origin(&self) -> bool {
        matches!(self.asked.form, Form::Pipe | Form::Band)
    }

    /// Whether its texture coordinates hold everywhere, for a pattern that goes along it.
    pub(crate) fn is_drawn(&self) -> bool {
        matches!(self.asked.form, Form::Pipe | Form::Band | Form::Ring)
    }

    /// Whether a pattern goes round it, about its upright axis.
    pub(crate) fn is_round(&self) -> bool {
        matches!(self.asked.form, Form::Turned | Form::Capsule)
    }

    pub(crate) fn is_capsule(&self) -> bool {
        matches!(self.asked.form, Form::Capsule)
    }

    /// Whether there is nothing of it to draw, as of a pipe through one point.
    pub(crate) fn is_nothing(&self) -> bool {
        let size = self.size();
        size.x <= 0 || size.y <= 0 || size.z <= 0
    }

    /// Whether it is a box, whatever its edges are like.
    pub(crate) fn is_block(&self) -> bool {
        matches!(self.asked.form, Form::Block)
    }

    /// Whether it is a box with straight sides and sharp edges.
    pub(crate) fn is_sharp(&self) -> bool {
        self.is_block() && self.asked.round <= 0 && self.asked.wall <= 0 && self.asked.top == 1
    }

    /// The distance round it where it is widest, for a pattern that goes round.
    pub(crate) fn round(&self) -> Num {
        self.size().x * num(std::f32::consts::PI)
    }

    /// Its surface about the middle of its box, with as many sides as `sides` gives a radius.
    pub(crate) fn build(&self, sides: impl Fn(Num) -> i32) -> Built {
        let middle = self.middle();
        self.asked.build(&sides).bent(|corner| corner.at -= middle)
    }

    /// What stands on it, about the middle of its box, within 5 mm of what is drawn.
    pub(crate) fn solid(&self) -> &Built {
        self.solid.get_or_init(|| self.build(near_enough))
    }

    /// How far it reaches in a direction from the middle of its box, stretched `by`.
    fn support(&self, way: Vec3, by: Vec3) -> Num {
        let corners = self.solid().corners.iter();
        corners.fold(Num::ZERO, |most, corner| {
            let at = corner.at;
            most.max(vec3(at.x * by.x, at.y * by.y, at.z * by.z).dot(way))
        })
    }

    /// Solids that a mover meets, about the middle of its box: eight at most.
    fn colliders(&self, by: Vec3) -> Vec<Collider3d> {
        let (asked, size) = (&self.asked, self.size());
        let stretch = |at: Vec3| vec3(at.x * by.x, at.y * by.y, at.z * by.z);
        let cuboid = |low: Vec3, high: Vec3| {
            let [size, middle] = [stretch(high - low), stretch((low + high) / 2)];
            Collider3d::cuboid(size.x, size.y, size.z).offset(middle.x, middle.y, middle.z)
        };
        let half = size / 2;
        let bar = |[a, b]: [Vec3; 2], radius: Num| {
            let [a, b] = [a, b].map(stretch);
            let (way, middle) = (b - a, (a + b) / 2);
            let thick = radius * (by.x + by.y + by.z) / 3;
            Collider3d::capsule(thick, way.length() + thick * 2)
                .turned(upright_to(way))
                .offset(middle.x, middle.y, middle.z)
        };
        match asked.form {
            Form::Ring => (0..8)
                .map(|side| {
                    bar(
                        [side, side + 1].map(|turn| {
                            Angle::turns(Num::from(turn) / 8).direction_xz() * asked.size.x
                        }),
                        asked.size.y,
                    )
                })
                .collect(),
            Form::Pipe | Form::Band => {
                let path: Vec<_> = few(&asked.points)
                    .into_iter()
                    .map(|at| at - self.middle())
                    .collect();
                let ways = path.windows(2).map(|pair| [pair[0], pair[1]]);
                if matches!(asked.form, Form::Pipe) {
                    return ways.map(|ends| bar(ends, asked.size.x)).collect();
                }
                ways.map(|ends| {
                    let [a, b] = ends.map(stretch);
                    let middle = (a + b) / 2;
                    Collider3d::cuboid(asked.size.x, asked.size.y.max(num(0.01)), a.distance(b))
                        .turned(Rot3::facing(b - a))
                        .offset(middle.x, middle.y, middle.z)
                })
                .collect()
            }
            Form::Arch => {
                let side = asked.more.min(half.x);
                let way = (half.x - side).min(size.y - side).max(0);
                let spring = size.y - side - way;
                let [inner, top, low] = [half.x - side, half.y, -half.y];
                let mut all = vec![cuboid(vec3(-half.x, top - side, -half.z), half)];
                for sign in [-1, 1] {
                    let mut block = |from: Num, to: Num, low: Num, high: Num| {
                        let [a, b] = [from * sign, to * sign];
                        all.push(cuboid(
                            vec3(a.min(b), low, -half.z),
                            vec3(a.max(b), high, half.z),
                        ));
                    };
                    block(inner, half.x, low, top - side);
                    // The corner over the round head, as two steps.
                    let head = low + spring;
                    block(inner * num(0.87), inner, head + way * num(0.4), top - side);
                    block(
                        inner * num(0.6),
                        inner * num(0.87),
                        head + way * num(0.75),
                        top - side,
                    );
                }
                all
            }
            Form::Stairs => climbed(asked.more.to_i32().clamp(1, 256), stretch(size)),
            Form::Capsule => vec![bar(
                [-1, 1].map(|end| Vec3::UP * ((half.y - half.x).max(0) * end)),
                half.x,
            )],
            Form::Block | Form::Turned if asked.wall > 0 => {
                let wall = asked.wall.min(half.x.min(half.z));
                let sides = if self.is_block() { 4 } else { 7 };
                let floor = cuboid(-half, vec3(half.x, wall - half.y, half.z));
                let walls = (0..sides).map(|side| {
                    let round = Angle::turns(Num::from(side) / sides);
                    let [out, across] = if side % 2 == 1 && sides == 4 {
                        [half.x * by.x, half.z * by.z]
                    } else if sides == 4 {
                        [half.z * by.z, half.x * by.x]
                    } else {
                        // As long as seven sides of a ring are.
                        [half.x * by.x, half.x * by.x * num(0.4816)]
                    };
                    Collider3d::cuboid(across * 2, size.y * by.y, wall)
                        .offset(0, 0, wall / 2 - out)
                        .turned(Rot3::about_y(round))
                });
                std::iter::once(floor).chain(walls).collect()
            }
            Form::Block | Form::Turned => self.slabs(&cuboid),
        }
    }

    /// Boxes one over another, as many as it takes to follow how wide it is.
    fn slabs(&self, cuboid: &dyn Fn(Vec3, Vec3) -> Collider3d) -> Vec<Collider3d> {
        const SLABS: i32 = 6;
        let half = self.size() / 2;
        let tall = half.y * 2 / SLABS;
        let mut wide = [Vec2::ZERO; SLABS as usize];
        // How far a wall goes out between two of its corners.
        let solid = self.solid();
        for face in &solid.triangles {
            let ends = face.map(|corner| solid.corners[corner as usize].at);
            for (a, b) in [(0, 1), (1, 2), (2, 0)].map(|(a, b)| (ends[a], ends[b])) {
                for (slab, wide) in (0..SLABS).zip(&mut wide) {
                    let level = tall * slab + tall / 2 - half.y;
                    if (a.y - level) * (b.y - level) > 0 || a.y == b.y {
                        continue;
                    }
                    let at = a.lerp(b, (level - a.y) / (b.y - a.y));
                    wide.x = wide.x.max(at.x.abs());
                    wide.y = wide.y.max(at.z.abs());
                }
            }
        }
        let mut boxes: Vec<(Vec2, i32, i32)> = Vec::new();
        for (slab, wide) in (0..SLABS).zip(wide) {
            match boxes.last_mut() {
                Some((same, _, to)) if same.distance(wide) < half.x / 12 => *to = slab + 1,
                _ => boxes.push((wide, slab, slab + 1)),
            }
        }
        boxes
            .into_iter()
            .map(|(wide, from, to)| {
                // The top is the shape's own, to the last digit: somebody steps up to it.
                let high = if to == SLABS {
                    half.y
                } else {
                    tall * to - half.y
                };
                cuboid(
                    vec3(-wide.x, tall * from - half.y, -wide.y),
                    vec3(wide.x, high, wide.y),
                )
            })
            .collect()
    }
}

/// What stairs of this size are climbed on: each step as a box. For more steps than a collider has parts it is a
/// ramp over their edges, with boxes under it, from the first step to the last tread. Nobody walks up a ramp as
/// steep as a ladder, so such stairs are eight higher steps.
fn climbed(steps: i32, size: Vec3) -> Vec<Collider3d> {
    const PARTS: i32 = 8;
    let half = size / 2;
    let steps = if size.y > size.z {
        steps.min(PARTS)
    } else {
        steps
    };
    let [run, rise] = [size.z / steps, size.y / steps];
    // From the foot of the stairs ahead, and up.
    let block = |from: Num, to: Num, high: Num| {
        Collider3d::cuboid(size.x, high, to - from).offset(
            0,
            high / 2 - half.y,
            half.z - (from + to) / 2,
        )
    };
    if steps <= PARTS {
        return (0..steps)
            .map(|step| block(run * step, run * (step + 1), rise * (step + 1)))
            .collect();
    }
    let edge = |step: Num| vec3(0, rise * (step + 1) - half.y, half.z - run * step);
    let [low, high] = [edge(Num::ZERO), edge(Num::from(steps - 1))];
    let up = (high - low).normalized_or_zero();
    // As thick as it can be without coming out at its foot or behind the last tread.
    let deep = (rise / -up.z).min(run / up.y);
    let under = vec3(0, up.z, -up.y);
    let middle = (low + high) / 2 + under * (deep / 2);
    let ramp = Collider3d::cuboid(size.x, deep, low.distance(high))
        .turned(Rot3::facing(up))
        .offset(middle.x, middle.y, middle.z);
    let filled = PARTS - 2;
    let blocks = (0..filled).map(|part| {
        let [from, to] = [part, part + 1].map(|at| Num::from((steps - 1) * at) / filled);
        block(run * from, run * to, rise * (from + 1))
    });
    let top = block(run * (steps - 1), size.z, size.y);
    blocks.chain([ramp, top]).collect()
}

/// The turn that takes the upright axis to a direction.
fn upright_to(way: Vec3) -> Rot3 {
    let way = way.normalized_or_zero();
    // A capsule is the same upside down.
    let way = if way.y < 0 { -way } else { way };
    let axis = Vec3::UP.cross(way);
    if axis.length_squared() < num(1e-10) {
        return Rot3::IDENTITY;
    }
    Rot3::about(axis, Angle::between(vec2(1, 0), vec2(way.y, axis.length())))
}

/// Nine points of a path at most, its ends among them.
fn few(points: &[Vec3]) -> Vec<Vec3> {
    let last = points.len().saturating_sub(1);
    let count = last.min(8);
    (0..=count)
        .filter_map(|at| points.get(at * last / count.max(1)).copied())
        .collect()
}

/// Sides that keep a round of this radius within 5 mm, in fours.
fn near_enough(radius: Num) -> i32 {
    let fours = ((radius * 1_000).sqrt() / 4).ceil().to_i32();
    (fours * 4).clamp(8, 48)
}

impl Data for Made {
    const SCHEMA: &'static str = "thrum::Shape";
    const MAX_ENCODED_BYTES: usize = 64 + MOST_POINTS * Vec3::MAX_ENCODED_BYTES;

    fn same_encoding(&self, other: &Self) -> bool {
        self == other
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        let asked = &self.0.asked;
        asked.form.write(writer);
        asked.smooth.write(writer);
        asked.size.write(writer);
        for part in [asked.more, asked.round, asked.wall, asked.top] {
            part.write(writer);
        }
        u8::try_from(asked.points.len()).unwrap_or(0).write(writer);
        for point in &asked.points {
            point.write(writer);
        }
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        let form = Form::read(reader)?;
        let smooth = bool::read(reader)?;
        let size = Vec3::read(reader)?;
        let [more, round, wall, top] = [(); 4].map(|()| Num::read(reader));
        let count = usize::from(u8::read(reader)?);
        if count > MOST_POINTS {
            return Err(InvalidData);
        }
        let points = (0..count)
            .map(|_| Vec3::read(reader))
            .collect::<Result<_, _>>()?;
        Ok(Asked {
            form,
            points,
            size,
            more: more?,
            round: round?,
            wall: wall?,
            top: top?,
            smooth,
        }
        .keep())
    }
}

/// How a model stands on its entity, beside the turn about its upright axis.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Stance {
    /// The transform is at the middle of its foot.
    pub(crate) standing: bool,
    /// How far it is tipped toward ahead.
    pub(crate) tip: Angle,
    /// It is only as solid as the box around it.
    pub(crate) boxed: bool,
    /// It is solid and not seen, which only a level file asks for.
    pub(crate) unseen: bool,
}

/// The first byte is the one that said, before a model could be tipped, whether it stands. A model that
/// asks for no more is written as it always was.
impl Data for Stance {
    const SCHEMA: &'static str = "thrum::Stance";
    const MAX_ENCODED_BYTES: usize = 1 + Angle::MAX_ENCODED_BYTES;

    fn same_encoding(&self, other: &Self) -> bool {
        let ways = |stance: &Self| [stance.standing, stance.boxed, stance.unseen];
        ways(self) == ways(other) && self.tip.same_encoding(&other.tip)
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        let tipped = self.tip != Angle::ZERO;
        let ways = [self.standing, tipped, self.boxed, self.unseen];
        let ways = (0..).zip(ways).map(|(bit, way)| u8::from(way) << bit);
        ways.sum::<u8>().write(writer);
        if tipped {
            self.tip.write(writer);
        }
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        let ways = u8::read(reader)?;
        if ways > 15 {
            return Err(InvalidData);
        }
        Ok(Self {
            standing: ways & 1 != 0,
            tip: if ways & 2 == 0 {
                Angle::ZERO
            } else {
                Angle::read(reader)?
            },
            boxed: ways & 4 != 0,
            unseen: ways & 8 != 0,
        })
    }
}

fn points<P: Into<Vec3>>(points: impl IntoIterator<Item = P>) -> Vec<Vec3> {
    points.into_iter().map(Into::into).collect()
}

/// Shapes made from a few numbers. The program keeps each different one for as long as it runs, so make
/// one where a scene begins and not a new one in every tick.
impl Model {
    fn of(asked: Asked) -> Self {
        let made = asked.keep();
        Self::solid(Solid::Made(made), made.0.size())
    }

    /// A ring that lies flat, by its radius to the outside and the thickness of its bar.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _handle = Model::ring(0.06, 0.01).lying();
    /// ```
    pub fn ring(radius: impl Into<Num>, thickness: impl Into<Num>) -> Self {
        let bar = (thickness.into() / 2).max(0);
        let middle = (radius.into() - bar).max(bar);
        Self::of(Asked::new(Form::Ring, Vec::new(), vec3(middle, bar, 0)))
    }

    /// A shape turned on a lathe: points of its outline from the foot to the top, each as how far out from
    /// the middle it is and how high. A smooth one curves through them.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _cup = Model::lathe([[0.03, 0.0], [0.04, 0.09]]).hollow(0.004);
    /// let _vase = Model::lathe([[0.05, 0.0], [0.1, 0.12], [0.03, 0.25], [0.05, 0.3]]).smooth().hollow(0.006);
    /// ```
    pub fn lathe<P: Into<Vec2>>(outline: impl IntoIterator<Item = P>) -> Self {
        let outline = outline.into_iter().map(Into::into);
        let mut outline: Vec<_> = outline.map(|at: Vec2| vec3(at.x.max(0), at.y, 0)).collect();
        // A list that begins at the top is the same shape.
        if let [first, .., last] = outline[..]
            && first.y > last.y
        {
            outline.reverse();
        }
        Self::of(Asked::new(Form::Turned, outline, Vec3::ZERO))
    }

    /// A round bar through some points, bent at each: a pipe, a rail or a rope. The points are counted from
    /// the entity.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _pipe = Model::pipe([[0, 0, 0], [0, 2, 0], [3, 2, 0]], 0.05).material(Material::rust(Color::GREY));
    /// let _rope = Model::pipe([[-1.0, 2.0, 0.0], [0.0, 1.6, 0.0], [1.0, 2.0, 0.0]], 0.02).smooth();
    /// ```
    pub fn pipe<P: Into<Vec3>>(along: impl IntoIterator<Item = P>, radius: impl Into<Num>) -> Self {
        let radius = radius.into();
        Self::of(Asked::new(Form::Pipe, points(along), vec3(radius, 0, 0)))
    }

    /// A strip that curves through some points, by its width and thickness: a rag, a banner, a rug or a
    /// strap. The points are counted from the entity, and its width is level.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let over_a_rail = [[0.0, -0.3, 0.05], [0.0, 0.0, 0.03], [0.0, 0.0, -0.03], [0.0, -0.4, -0.06]];
    /// let _rag = Model::band(over_a_rail, 0.3, 0.004).material(Material::cloth(Color::hex(0x9c8560)));
    /// ```
    pub fn band<P: Into<Vec3>>(
        along: impl IntoIterator<Item = P>,
        width: impl Into<Num>,
        thickness: impl Into<Num>,
    ) -> Self {
        let size = vec3(width, thickness, 0);
        Self::of(Asked {
            smooth: true,
            ..Asked::new(Form::Band, points(along), size)
        })
    }

    /// A block by its width, height and depth with a round-headed way through it, which leaves `side` metres
    /// of it on either side and overhead.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _gate = Model::arch(3, 3, 0.5, 0.6).standing().material(Material::stone(Color::GREY));
    /// ```
    pub fn arch(
        width: impl Into<Num>,
        height: impl Into<Num>,
        depth: impl Into<Num>,
        side: impl Into<Num>,
    ) -> Self {
        let size = vec3(width, height, depth);
        // Some way through is left, and something over it.
        let most = (size.x / 2).min(size.y) * num(0.98);
        Self::of(Asked {
            more: side.into().min(most),
            ..Asked::new(Form::Arch, Vec::new(), size)
        })
    }

    /// Steps that climb toward ahead, solid down to the ground, by their whole width, height and depth and
    /// how many there are.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _stoop = Model::stairs(1.2, 0.6, 0.9, 3).standing().material(Material::stone(Color::GREY));
    /// ```
    pub fn stairs(
        width: impl Into<Num>,
        height: impl Into<Num>,
        depth: impl Into<Num>,
        steps: u32,
    ) -> Self {
        Self::of(Asked {
            more: Num::from(i32::try_from(steps.clamp(1, 256)).unwrap_or(1)),
            ..Asked::new(Form::Stairs, Vec::new(), vec3(width, height, depth))
        })
    }

    /// The capsule of this one's size in one piece, for a surface that goes on over all of it.
    pub(crate) fn whole_capsule(self) -> Self {
        let Vec3 { x, y, .. } = self.size;
        let made = Asked::new(Form::Capsule, Vec::new(), vec3(x / 2, y, 0)).keep();
        Self {
            solid: Solid::Made(made),
            ..self
        }
    }

    /// Change what a shape is made from. A box, a cylinder and a cone become made shapes for it.
    fn shaped(self, change: impl FnOnce(&mut Asked)) -> Self {
        let Vec3 { x, y, z } = self.size;
        let mut asked = match self.solid {
            Solid::Made(made) => made.0.asked.clone(),
            Solid::Cuboid => Asked::new(Form::Block, Vec::new(), self.size),
            Solid::Cylinder | Solid::Cone => {
                let top = if matches!(self.solid, Solid::Cone) {
                    Num::ZERO
                } else {
                    x / 2
                };
                let outline = vec![vec3(x / 2, 0, 0), vec3(top, y, 0)];
                Asked::new(Form::Turned, outline, Vec3::ZERO)
            }
            Solid::Sphere | Solid::Capsule | Solid::Asset(_) => return self,
        };
        // A size that was set stays set.
        let stretched = match self.solid {
            Solid::Made(made) => made.0.size() != self.size,
            Solid::Cuboid => false,
            _ => x != z,
        };
        let flat = matches!(asked.form, Form::Pipe | Form::Band);
        change(&mut asked);
        let made = asked.keep();
        Self {
            solid: Solid::Made(made),
            size: if stretched && !flat {
                self.size
            } else {
                made.0.size()
            },
            ..self
        }
    }

    /// Narrow a shape toward its top, which is this share of its foot: 0.8 for a bucket upside down, 0 for a
    /// pyramid from a box, and more than 1 for a lampshade upside down. The collider of a ring, a pipe, a
    /// band, an arch or stairs stays as wide as before.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _pyramid = Model::cuboid(4, 3, 4).tapered(0);
    /// let _post = Model::cylinder(0.1, 1).tapered(0.7);
    /// ```
    #[must_use]
    pub fn tapered(self, top: impl Into<Num>) -> Self {
        let top = top.into();
        self.shaped(|asked| asked.top = top)
    }

    /// Round the edges of a box, a cylinder, a cone or a turned shape by a radius in metres. An edge that
    /// is a little round catches the light, as real ones do.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _soap = Model::cuboid(0.09, 0.03, 0.06).rounded(0.012);
    /// ```
    #[must_use]
    pub fn rounded(self, radius: impl Into<Num>) -> Self {
        let radius = radius.into();
        self.shaped(|asked| asked.round = radius)
    }

    /// Make a box, a cylinder or a turned shape hollow and open at the top, with walls and a floor this
    /// thick: a cup, a crate, a bath.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _bucket = Model::cylinder(0.12, 0.25).tapered(1.3).hollow(0.004);
    /// ```
    #[must_use]
    pub fn hollow(self, wall: impl Into<Num>) -> Self {
        let wall = wall.into();
        self.shaped(|asked| asked.wall = wall)
    }

    /// Curve a turned shape or a pipe through its points, where it had an edge or a bend at each.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _cable = Model::pipe([[0.0, 1.0, 0.0], [0.5, 0.0, 0.0], [1.0, 0.1, 0.4]], 0.01).smooth();
    /// ```
    #[must_use]
    pub fn smooth(self) -> Self {
        self.shaped(|asked| asked.smooth = true)
    }

    /// Lay the shape down, its top toward ahead. [`turned_y`](Self::turned_y) points it elsewhere, and
    /// [`standing`](Self::standing) lets it lie on the ground.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _log = Model::cylinder(0.2, 3).lying().standing().turned_y(Angle::degrees(30));
    /// ```
    #[must_use]
    pub fn lying(self) -> Self {
        self.leaning(Angle::degrees(90))
    }

    /// Lean the shape from upright, its top toward ahead. [`turned_y`](Self::turned_y) makes it lean another
    /// way.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let _ladder = Model::cuboid(0.4, 3, 0.05).leaning(Angle::degrees(15)).standing();
    /// ```
    #[must_use]
    pub fn leaning(mut self, angle: Angle) -> Self {
        self.stance.tip = angle;
        self
    }

    /// How far a made shape is stretched from its own size on each axis.
    pub(crate) fn drawn_out(&self, made: Made) -> Vec3 {
        let by = |size: Num, own: Num| if own > 0 { size / own } else { Num::ONE };
        let own = made.0.size();
        vec3(
            by(self.size.x, own.x),
            by(self.size.y, own.y),
            by(self.size.z, own.z),
        )
    }

    /// How far the shape reaches down from its middle, however it leans.
    pub(crate) fn reaches_down(&self) -> Num {
        if self.stance.tip == Angle::ZERO {
            return self.size.y / 2;
        }
        let half = self.size / 2;
        // Down, on the shape's own axes.
        let down = self.facing().inverse().rotate(-Vec3::UP);
        let round =
            |radius: Vec3| vec3(down.x * radius.x, down.y * radius.y, down.z * radius.z).length();
        match self.solid {
            Solid::Sphere => round(half),
            Solid::Capsule => {
                round(vec3(half.x, half.x, half.z)) + down.y.abs() * (half.y - half.x).max(0)
            }
            Solid::Cylinder => round(vec3(half.x, 0, half.z)) + down.y.abs() * half.y,
            Solid::Cone => (down.y * half.y).max(round(vec3(half.x, 0, half.z)) - down.y * half.y),
            Solid::Made(made) => made.0.support(down, self.drawn_out(made)),
            Solid::Cuboid | Solid::Asset(_) => {
                down.x.abs() * half.x + down.y.abs() * half.y + down.z.abs() * half.z
            }
        }
    }

    /// Where the middle of a shape that is not standing is from its transform, on its own axes.
    pub(crate) fn off_centre(&self) -> Vec3 {
        let Solid::Made(made) = self.solid else {
            return Vec3::ZERO;
        };
        if !made.0.has_origin() {
            return Vec3::ZERO;
        }
        let (middle, by) = (made.0.middle(), self.drawn_out(made));
        vec3(middle.x * by.x, middle.y * by.y, middle.z * by.z)
    }

    /// The collider of a made shape about its middle.
    pub(super) fn made_collider(&self, made: Made) -> Collider3d {
        let parts = made.0.colliders(self.drawn_out(made));
        Collider3d::compound(&parts)
    }
}
