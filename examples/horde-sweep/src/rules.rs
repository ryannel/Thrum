//! The sweep scene's rules: a figure walks a fixed round through the eight headings and swings
//! about once a second, removing the bodies its sweep reaches; the crowd closes in and is
//! replaced at the edges. The cost scenes move a packed crowd that bounces inside the view.

use thrum::prelude::*;

use crate::art::{crowd::LURKER, crowd::SHAMBLER, hero::STAND};

/// The sweep scene, seen whole. Its first scene, so `thrum run` opens it.
#[derive(Scene)]
pub struct Sweep {
    /// How many bodies the crowd keeps.
    pub bodies: u32,
}

impl Default for Sweep {
    fn default() -> Self {
        Self { bodies: 2_400 }
    }
}

/// The same scene, with the camera close on the figure.
#[derive(Scene)]
pub struct Close {
    /// How many bodies the crowd keeps.
    pub bodies: u32,
}

impl Default for Close {
    fn default() -> Self {
        Self { bodies: 2_400 }
    }
}

/// A packed crowd with no frame function: the cost account's plain arm.
#[derive(Scene)]
pub struct Plain {
    /// Bodies in the crowd.
    pub bodies: u32,
}

/// The packed crowd, every sprite turned, mirrored, squashed and faded in every picture.
#[derive(Scene)]
pub struct Dressed {
    /// Bodies in the crowd.
    pub bodies: u32,
}

/// The packed crowd's bodies with no sprite, each drawn by a frame function where it is shown.
#[derive(Scene)]
pub struct Drawn {
    /// Bodies in the crowd.
    pub bodies: u32,
}

/// The figure who walks and sweeps.
#[derive(Component, Default)]
pub struct Figure {
    /// Which of the eight headings it walks: 0 is east, counting counterclockwise.
    pub heading: u32,
    /// Sweeps swung so far.
    pub sweeps: u32,
}

/// A body of the crowd.
#[derive(Component)]
pub struct Body {
    /// Units a second.
    pub velocity: Vec2,
}

/// The figure swung a sweep toward a heading.
#[derive(Event)]
pub struct Swung {
    /// Which of the eight headings.
    pub heading: u32,
}

/// A body the sweep reached was removed here.
#[derive(Event)]
pub struct Fell {
    /// Where the body was.
    pub at: Vec2,
}

/// Seconds the figure walks each heading.
pub const LEG: Num = num(1.5);
/// The figure's walking speed in units a second.
pub const PACE: Num = num(2.4);
/// How far the sweep reaches from the figure, in units.
pub const REACH: Num = num(2.0);
/// Half the field the crowd fills, in units.
pub const FIELD: [Num; 2] = [num(21.0), num(12.0)];
/// Half the packed crowd's field, in units.
pub const PACKED: [Num; 2] = [num(39.0), num(21.5)];

/// The unit vector of each heading, east first and counterclockwise.
pub const HEADINGS: [Vec2; 8] = [
    Vec2::lit(1.0, 0.0),
    Vec2::lit(0.707_106_77, 0.707_106_77),
    Vec2::lit(0.0, 1.0),
    Vec2::lit(-0.707_106_77, 0.707_106_77),
    Vec2::lit(-1.0, 0.0),
    Vec2::lit(-0.707_106_77, -0.707_106_77),
    Vec2::lit(0.0, -1.0),
    Vec2::lit(0.707_106_77, -0.707_106_77),
];

fn place_in(field: [Num; 2], random: &mut Random) -> Vec2 {
    vec2(
        random.between(-field[0], field[0]),
        random.between(-field[1], field[1]),
    )
}

fn body(at: Vec2, velocity: Vec2, kind: u32) -> impl Spawn {
    let art = if kind.is_multiple_of(3) {
        LURKER
    } else {
        SHAMBLER
    };
    (
        Transform2d::at(at.x, at.y),
        Sprite::new(art),
        Body { velocity },
    )
}

/// Fill the field around the figure, keeping a clearing where it starts.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub fn populate_sweep(scene: Res<'_, Sweep>, entities: Entities<'_>, random: Random) {
    populate(scene.bodies, entities, random);
}

/// The close view's crowd, the same as the sweep scene's.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub fn populate_close(scene: Res<'_, Close>, entities: Entities<'_>, random: Random) {
    populate(scene.bodies, entities, random);
}

fn populate(bodies: u32, mut entities: Entities<'_>, mut random: Random) {
    entities.spawn((
        Transform2d::at(-3, -3),
        Sprite::new(STAND).layer(2),
        Figure::default(),
    ));
    let mut placed = 0;
    while placed < bodies {
        let at = place_in(FIELD, &mut random);
        if at.length_squared() > num(2.25) {
            entities.spawn(body(at, Vec2::ZERO, placed));
            placed += 1;
        }
    }
}

/// The figure walks each heading for `LEG`, then turns a eighth counterclockwise, so it walks a
/// closed round.
pub fn walk(tick: Tick, mut figures: Query<'_, (&mut Figure, &mut Transform2d)>) {
    let legs = (tick.in_scene().num() / LEG).floor().to_i32();
    for (figure, at) in &mut figures {
        figure.heading = u32::try_from(legs.rem_euclid(8)).unwrap_or_default();
        at.position += HEADINGS[figure.heading as usize] * PACE * tick.dt();
    }
}

/// About once a second the figure swings toward its heading, and every body within its reach
/// and within 75 degrees of the heading falls.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub fn swing(
    tick: Tick,
    mut figures: Query<'_, (&mut Figure, &Transform2d)>,
    bodies: Query<'_, (Entity, &Transform2d), With<Body>>,
    mut entities: Entities<'_>,
    mut swung: Emit<'_, Swung>,
    mut fell: Emit<'_, Fell>,
) {
    if !tick.every(seconds(1)) {
        return;
    }
    for (figure, from) in &mut figures {
        figure.sweeps += 1;
        swung.send(Swung {
            heading: figure.heading,
        });
        let toward = HEADINGS[figure.heading as usize];
        for (entity, at) in &bodies {
            let apart = at.position - from.position;
            let distance = apart.length_squared();
            let along = apart.dot(toward);
            // Within 75 degrees: cos 75 is about 0.2588, so along^2 >= 0.067 * distance.
            if distance <= REACH * REACH
                && along > Num::ZERO
                && along * along >= num(0.067) * distance
            {
                entities.despawn(entity);
                fell.send(Fell { at: at.position });
            }
        }
    }
}

/// The close view's tally follows committed removals, even between presented frames.
#[derive(Resource, Default)]
pub struct Hits(pub u32);

/// Count the same events that replace the bodies and send out the motes.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub fn tally(fell: Events<'_, Fell>, mut hits: ResMut<'_, Hits>) {
    for _ in fell.read() {
        hits.0 = hits.0.saturating_add(1);
    }
}

/// The crowd shuffles toward the figure and stops at arm's length.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub fn close_in(
    tick: Tick,
    figures: Query<'_, &Transform2d, With<Figure>>,
    mut bodies: Query<'_, &mut Transform2d, With<Body>>,
) {
    let Some(figure) = figures.iter().next().map(|at| at.position) else {
        return;
    };
    for at in &mut bodies {
        let toward = figure - at.position;
        if toward.length_squared() > num(1.7) {
            at.position += toward.normalized_or_zero() * num(0.4) * tick.dt();
        }
    }
}

/// Each fallen body is replaced at an edge of the field, so the crowd keeps its size.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub fn replace(fell: Events<'_, Fell>, mut entities: Entities<'_>, mut random: Random) {
    for (index, _) in fell.read().enumerate() {
        let along = random.between(-Num::ONE, Num::ONE);
        let side = random.below(4);
        let at = match side {
            0 => vec2(FIELD[0], along * FIELD[1]),
            1 => vec2(-FIELD[0], along * FIELD[1]),
            2 => vec2(along * FIELD[0], FIELD[1]),
            _ => vec2(along * FIELD[0], -FIELD[1]),
        };
        entities.spawn(body(
            at,
            Vec2::ZERO,
            u32::try_from(index).unwrap_or_default(),
        ));
    }
}

/// Spawn the packed crowd, with or without its sprites, each with its own drift.
pub fn packed(bodies: u32, sprites: bool, mut entities: Entities<'_>, mut random: Random) {
    for index in 0..bodies {
        let at = place_in(PACKED, &mut random);
        let velocity = vec2(
            random.between(num(-3.0), num(3.0)),
            random.between(num(-3.0), num(3.0)),
        );
        if sprites {
            entities.spawn(body(at, velocity, index));
        } else {
            entities.spawn((Transform2d::at(at.x, at.y), Body { velocity }));
        }
    }
}

/// The plain arm's crowd.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub fn populate_plain(scene: Res<'_, Plain>, entities: Entities<'_>, random: Random) {
    packed(scene.bodies, true, entities, random);
}

/// The dressed arm's crowd: the plain arm's.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub fn populate_dressed(scene: Res<'_, Dressed>, entities: Entities<'_>, random: Random) {
    packed(scene.bodies, true, entities, random);
}

/// The drawn arm's crowd: the same bodies, with no sprite.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
pub fn populate_drawn(scene: Res<'_, Drawn>, entities: Entities<'_>, random: Random) {
    packed(scene.bodies, false, entities, random);
}

/// Every packed body drifts and bounces off the field's edges, so every tick moves them all.
pub fn drift(tick: Tick, mut bodies: Query<'_, (&mut Body, &mut Transform2d)>) {
    for (body, at) in &mut bodies {
        at.position += body.velocity * tick.dt();
        if at.position.x.abs() > PACKED[0] {
            body.velocity.x = -body.velocity.x;
        }
        if at.position.y.abs() > PACKED[1] {
            body.velocity.y = -body.velocity.y;
        }
    }
}
