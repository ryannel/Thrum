//! Portable rules for the SDK crowd.

use thrum::prelude::*;

#[derive(Actions)]
pub(crate) struct Steer {
    #[bind(Keys::WASD, Keys::ARROWS, Touch::stick())]
    pub(crate) walk: Stick,
    #[bind(Key::R)]
    pub(crate) refuse: Button,
}

pub(crate) const HEROES: Layer = Layer::new("heroes");
pub(crate) const ENEMIES: Layer = Layer::new("enemies");
pub(crate) const SHOTS: Layer = Layer::new("shots");
pub(crate) const GEMS: Layer = Layer::new("gems");

prefabs! {
    pub(crate) const HERO: Prefab = "hero";
    pub(crate) const BAT: Prefab = "bat";
    pub(crate) const BOLT: Prefab<(Shot, Velocity)> = "bolt";
    pub(crate) const GEM: Prefab = "gem";
    pub(crate) const ROTOR: Prefab = "rotor";
}

#[derive(Component)]
pub(crate) struct Hero(pub(crate) Cooldown);

#[derive(Component)]
pub(crate) struct Enemy;

#[derive(Component)]
pub(crate) struct Health(pub(crate) u32);

#[derive(Component)]
pub(crate) struct Velocity(pub(crate) Vec2);

#[derive(Component)]
pub(crate) struct Shot(pub(crate) Timer);

#[derive(Component)]
pub(crate) struct Rotor;

#[derive(Component)]
struct Gem(TickNumber);

#[derive(Resource)]
pub(crate) struct CrowdSize(pub(crate) u32);

#[derive(Resource, Default)]
pub(crate) struct Run {
    pub(crate) hits: u32,
    pub(crate) deaths: u32,
    pub(crate) gems: u32,
    pub(crate) same_tick_gems: u32,
    pub(crate) respawns: u32,
    pub(crate) rotation_degrees: u32,
    seen: [bool; 4],
}

pub(crate) fn prefabs(game: Game) -> Game {
    game.prefab(
        HERO,
        (Hero(Cooldown::READY), Collider2d::circle(0.4).on(HEROES)),
    )
    .prefab(
        BAT,
        (
            Enemy,
            Health(1),
            Velocity(Vec2::ZERO),
            Collider2d::circle(0.32).on(ENEMIES),
        ),
    )
    .prefab(BOLT, (Collider2d::circle(0.12).on(SHOTS),))
    .prefab(GEM, (Collider2d::circle(0.24).on(GEMS),))
    .prefab(ROTOR, (Rotor,))
}

pub(crate) fn arena(scene: &mut Scene) {
    scene.space2d(Space2d::cells(2.0));
    scene.resource(Run::default());
    scene.on_enter(populate);
    scene.players().spawn(hero_in_line).control(move_hero);
    scene.rules((steer_enemies, fire_at_nearest, move_bodies, shots_hit));
    scene.rules((
        enemies_die,
        collect_gems,
        respawn_heroes,
        count_arrivals,
        turn_rotor,
        refuse,
    ));
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn populate(size: Res<'_, CrowdSize>, mut entities: Entities<'_>) {
    entities.spawn(ROTOR.at(0, 0));
    for body in 0..size.0.saturating_sub(5) {
        let (x, y) = if body < 4 {
            (Num::from(body) * num(3.0) - num(4.5), num(0.75))
        } else {
            (
                Num::from(body % 112) * num(1.25) - num(70.0),
                Num::from(body / 112) * num(1.25) + num(5.0),
            )
        };
        entities.spawn(BAT.at(x, y));
    }
}

fn hero_in_line(joined: Joined) -> impl Spawn {
    HERO.at(Num::from(joined.player.index()) * num(3.0) - num(4.5), 0)
}

fn move_hero(at: &mut Transform2d, steer: &Steer, tick: Tick) {
    at.position += steer.walk * num(6.0) * tick.dt();
}

fn steer_enemies(
    mut enemies: Query<'_, (Entity, &Transform2d, &mut Velocity), With<Enemy>>,
    space: Space2d<'_>,
) {
    enemies.par_each(|(entity, at, velocity)| {
        let Some(hero) = space.nearest(at.position).on(HEROES).first() else {
            return;
        };
        let chase = (hero.position - at.position).normalized_or_zero();
        let mut apart = Vec2::ZERO;
        for other in space
            .within(at.position, 1.25)
            .on(ENEMIES)
            .except(entity)
            .iter()
        {
            let away = at.position - other.position;
            apart += away / away.length_squared().max(0.02);
        }
        velocity.0 = (chase * num(2.5) + apart * num(0.6)).clamp_length(3);
    });
}

fn fire_at_nearest(
    mut heroes: Query<'_, (&mut Hero, &Transform2d)>,
    space: Space2d<'_>,
    mut entities: Entities<'_>,
    tick: Tick,
) {
    for (hero, at) in &mut heroes {
        if let Some(target) = space.nearest(at.position).on(ENEMIES).within(12).first()
            && hero.0.take(tick, seconds(0.1))
        {
            let aim = (target.position - at.position).normalized_or_zero();
            entities.spawn(
                BOLT.with((Shot(Timer::after(tick, seconds(0.3))), Velocity(aim * 24)))
                    .at_point(at.position),
            );
        }
    }
}

fn move_bodies(mut bodies: Query<'_, (&mut Transform2d, &Velocity)>, tick: Tick) {
    bodies.par_each(|(at, velocity)| at.position += velocity.0 * tick.dt());
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn shots_hit(
    shots: Query<'_, (Entity, &Shot)>,
    mut enemies: Query<'_, &mut Health, With<Enemy>>,
    space: Space2d<'_>,
    mut entities: Entities<'_>,
    tick: Tick,
    mut run: ResMut<'_, Run>,
) {
    for (shot, timer) in &shots {
        if let Some(hit) = space.motion_of(shot).sweep().on(ENEMIES).first_hit() {
            if let Some(health) = enemies.get_mut(hit.entity) {
                health.0 = health.0.saturating_sub(1);
                run.hits += 1;
            }
            entities.despawn(shot);
        } else if timer.0.finished(tick) {
            entities.despawn(shot);
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn enemies_die(
    enemies: Query<'_, (Entity, &Health, &Transform2d), With<Enemy>>,
    mut entities: Entities<'_>,
    mut run: ResMut<'_, Run>,
    tick: Tick,
) {
    for (enemy, health, at) in &enemies {
        if health.0 == 0 && entities.despawn(enemy) {
            entities.spawn(GEM.at_point(at.position).with(Gem(tick.number())));
            run.deaths += 1;
            let offset = Num::from(run.deaths % 32) * num(1.25);
            entities.spawn(BAT.at(offset - 20, 118));
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn collect_gems(
    heroes: Query<'_, &Transform2d, With<Hero>>,
    space: Space2d<'_>,
    mut entities: Entities<'_>,
    mut run: ResMut<'_, Run>,
    gems: Query<'_, &Gem>,
    tick: Tick,
) {
    for at in &heroes {
        for gem in space.within(at.position, 1.5).on(GEMS).iter() {
            if entities.despawn(gem.entity) {
                run.gems += 1;
                if gems
                    .get(gem.entity)
                    .is_some_and(|drop| drop.0 == tick.number())
                {
                    run.same_tick_gems += 1;
                }
            }
        }
    }
}

fn respawn_heroes(mut players: PlayersMut<'_>, tick: Tick) {
    if [26, 49, 73, 97, 121, 145]
        .iter()
        .any(|&at| tick.number() == Tick::test(at).number())
    {
        for player in players.iter() {
            players.respawn(player);
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn count_arrivals(arrivals: Events<'_, CharacterSpawned>, mut run: ResMut<'_, Run>) {
    for arrival in arrivals.read() {
        let seat = arrival.player.index() as usize;
        if run.seen[seat] {
            run.respawns += 1;
        }
        run.seen[seat] = true;
    }
}

fn turn_rotor(mut rotor: Query<'_, &mut Transform2d, With<Rotor>>, mut run: ResMut<'_, Run>) {
    for at in &mut rotor {
        let before = at.turn;
        at.turn = at.turn + Angle::degrees(1);
        if at.turn != before {
            run.rotation_degrees += 1;
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK lends rule parameters by value"
)]
fn refuse(input: Inputs<'_, Steer>) -> Result {
    if input.any(|steer| steer.refuse.held) {
        return Err(Error::invalid("scripted tick", "crowd refusal probe"));
    }
    Ok(())
}
