use crate::art;
use thrum::prelude::*;

#[derive(Scene, Default)]
pub(super) struct Arena;

#[derive(Scene)]
pub(super) struct Ended {
    pub wave: u16,
    pub kills: u32,
}

#[derive(Phase)]
enum Stage {
    Wave,
    Intermission,
}

#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD, Keys::ARROWS, Pad::LEFT_STICK, Touch::stick())]
    direction: Stick,
}

const HEROES: Layer = Layer::new("heroes");
const ENEMIES: Layer = Layer::new("enemies");
const GEMS: Layer = Layer::new("gems");

#[derive(Component)]
pub(super) struct Hero {
    fire: Cooldown,
    interval: Seconds,
    pub damage: u32,
}

#[derive(Component)]
struct Enemy(u32);

#[derive(Component)]
struct Velocity(Vec2);

#[derive(Component)]
struct Shot {
    damage: u32,
    lifetime: Timer,
}

#[derive(Component)]
struct Gem;

#[derive(Data)]
pub(super) enum Upgrade {
    FasterFire,
    MoreDamage,
    Heal,
}

#[derive(Component)]
pub(super) struct Health(pub u32);

#[derive(Resource, Default)]
pub(super) struct Wave {
    pub number: u16,
    pub count: u16,
    pub hits: u32,
    pub kills: u32,
    pub gems: u32,
    pub upgrades: [u32; 4],
}

pub(super) fn arena(scene: &mut Scene<Arena>) {
    scene.accepts::<Ended>();
    scene.space2d(Space2d::cells(2));
    scene.resource(Wave::default());
    scene.players().spawn(hero).control(steer);
    scene.on_enter(resume);
    scene.phases(Stage::Wave);
    scene
        .phase(Stage::Wave)
        .on_enter(populate)
        .rules((
            follow,
            fire_at_nearest,
            move_bodies,
            shots_hit,
            enemies_die,
            collect_gems,
        ))
        .rules(enemies_hurt_heroes.every(seconds(0.35)))
        .rules(heroes_fall)
        .on_exit(clear_wave)
        .lasts(seconds(5))
        .then(Stage::Intermission);
    scene
        .phase(Stage::Intermission)
        .on_enter(offer_upgrades)
        .rules(take_upgrades)
        .lasts(seconds(4))
        .then(Stage::Wave);
}

fn heroes_fall(
    heroes: Query<'_, &Health, With<Hero>>,
    wave: Res<'_, Wave>,
    mut scenes: Scenes<'_>,
) {
    if !heroes.is_empty() && heroes.iter().all(|health| health.0 == 0) {
        scenes.go_to(Ended {
            wave: wave.number,
            kills: wave.kills,
        });
    }
}

fn hero(joined: Joined) -> impl Spawn {
    let x = Num::from(joined.player.index()) * 2 - 3;
    (
        Transform2d::at(x, 0),
        Sprite::new(art::ship::SHIP),
        Collider2d::circle(0.5).on(HEROES),
        Hero {
            fire: Cooldown::READY,
            interval: seconds(0.24),
            damage: 1,
        },
        Health(100),
    )
}

fn steer(at: &mut Transform2d, walk: &Walk, tick: Tick) {
    let next = at.position + walk.direction * (Num::from(7) * tick.dt());
    at.position = vec2(next.x.clamp(-11, 11), next.y.clamp(-8, 8));
}

#[derive(Save)]
pub(super) struct Journey {
    wave: u16,
}

pub(super) fn capture(wave: Res<'_, Wave>) -> Journey {
    Journey { wave: wave.number }
}

fn resume(save: Restored<'_, Journey>, mut wave: ResMut<'_, Wave>) {
    if let Some(save) = save.get() {
        wave.number = save.wave;
    }
}

fn populate(mut entities: Entities<'_>, mut wave: ResMut<'_, Wave>, mut saving: Saving<'_>) {
    wave.number = wave.number.saturating_add(1);
    let count = (28 + u32::from(wave.number) * 4).min(700) as u16;
    for index in 0..count {
        let column = index % 20;
        let row = index / 20;
        let y = if row % 2 == 0 { num(5.5) } else { num(-5.5) };
        let spread = Num::from(row / 2) * num(0.42);
        entities.spawn((
            Enemy(2),
            Transform2d::at(Num::from(column) * num(1.1) - num(10.5), y + spread),
            Velocity(Vec2::ZERO),
            Collider2d::circle(0.24).on(ENEMIES),
            Shape2d::circle(0.30).color(Color::rgb(0.92, 0.43, 0.29)),
        ));
    }
    wave.count = count;
    saving.request::<Journey>(Slot::AUTO);
}

fn follow(
    mut enemies: Query<'_, (Entity, &Transform2d, &mut Velocity), With<Enemy>>,
    space: Space2d<'_>,
) {
    enemies.par_each(|(enemy, at, speed)| {
        let Some(hero) = space.nearest(at.position).on(HEROES).first() else {
            return;
        };
        let chase = (hero.position - at.position).normalized_or_zero();
        let mut apart = Vec2::ZERO;
        for other in space
            .within(at.position, 0.75)
            .on(ENEMIES)
            .except(enemy)
            .iter()
        {
            apart += (at.position - other.position).normalized_or_zero();
        }
        speed.0 = (chase * num(2.4) + apart * num(0.6)).clamp_length(3);
    });
}

fn fire_at_nearest(
    mut heroes: Query<'_, (&mut Hero, &Transform2d)>,
    space: Space2d<'_>,
    mut entities: Entities<'_>,
    tick: Tick,
) {
    for (hero, at) in &mut heroes {
        let interval = hero.interval;
        if let Some(target) = space.nearest(at.position).on(ENEMIES).within(12).first()
            && hero.fire.take(tick, interval)
        {
            let aim = (target.position - at.position).normalized_or_zero();
            entities.spawn((
                Transform2d::at(at.position.x, at.position.y),
                Velocity(aim * 22),
                Shot {
                    damage: hero.damage,
                    lifetime: Timer::after(tick, seconds(0.6)),
                },
                Collider2d::circle(0.12),
                Shape2d::circle(0.14).color(Color::rgb(1.0, 0.79, 0.24)),
            ));
        }
    }
}

fn move_bodies(mut bodies: Query<'_, (&mut Transform2d, &Velocity)>, tick: Tick) {
    bodies.par_each(|(at, velocity)| at.position += velocity.0 * tick.dt());
}

fn shots_hit(
    shots: Query<'_, (Entity, &Shot)>,
    mut enemies: Query<'_, &mut Enemy>,
    space: Space2d<'_>,
    mut entities: Entities<'_>,
    tick: Tick,
    mut wave: ResMut<'_, Wave>,
) {
    for (entity, shot) in &shots {
        if let Some(hit) = space.motion_of(entity).sweep().on(ENEMIES).first_hit() {
            if let Some(enemy) = enemies.get_mut(hit.entity) {
                enemy.0 = enemy.0.saturating_sub(shot.damage);
                wave.hits += 1;
            }
            entities.despawn(entity);
        } else if shot.lifetime.finished(tick) {
            entities.despawn(entity);
        }
    }
}

fn enemies_die(
    enemies: Query<'_, (Entity, &Enemy, &Transform2d)>,
    mut entities: Entities<'_>,
    mut wave: ResMut<'_, Wave>,
) {
    for (enemy, health, at) in &enemies {
        if health.0 == 0 && entities.despawn(enemy) {
            wave.count -= 1;
            wave.kills += 1;
            entities.spawn((
                Gem,
                Transform2d::at(at.position.x, at.position.y),
                Collider2d::circle(0.24).on(GEMS),
                Shape2d::circle(0.16).color(Color::rgb(0.3, 0.78, 0.94)),
            ));
        }
    }
}

fn collect_gems(
    heroes: Query<'_, &Transform2d, With<Hero>>,
    space: Space2d<'_>,
    mut entities: Entities<'_>,
    mut wave: ResMut<'_, Wave>,
) {
    for at in &heroes {
        for gem in space.within(at.position, 1.1).on(GEMS).iter() {
            if entities.despawn(gem.entity) {
                wave.gems += 1;
            }
        }
    }
}

fn enemies_hurt_heroes(
    mut heroes: Query<'_, (Entity, &mut Health), With<Hero>>,
    space: Space2d<'_>,
) {
    for (entity, health) in &mut heroes {
        let hits = space.touching(entity).on(ENEMIES).iter().count() as u32;
        health.0 = health.0.saturating_sub(hits);
    }
}

fn clear_wave(
    enemies: Query<'_, Entity, With<Enemy>>,
    shots: Query<'_, Entity, With<Shot>>,
    gems: Query<'_, Entity, With<Gem>>,
    mut entities: Entities<'_>,
    mut wave: ResMut<'_, Wave>,
) {
    for entity in enemies.iter().chain(shots.iter()).chain(gems.iter()) {
        entities.despawn(entity);
    }
    wave.count = 0;
}

fn offer_upgrades(mut offers: Offers<'_, Upgrade>) {
    offers.open(
        Offer::to_each_player()
            .choices([Upgrade::FasterFire, Upgrade::MoreDamage, Upgrade::Heal])
            .until_phase_ends(),
    );
}

fn take_upgrades(
    mut offers: Offers<'_, Upgrade>,
    mut heroes: Query<'_, (&mut Hero, &mut Health)>,
    players: Players<'_>,
    mut wave: ResMut<'_, Wave>,
) {
    for answer in offers.accept() {
        let Some(entity) = players.character(answer.player) else {
            continue;
        };
        let Some((hero, health)) = heroes.get_mut(entity) else {
            continue;
        };
        match answer.choice {
            Upgrade::FasterFire => hero.interval *= num(0.85),
            Upgrade::MoreDamage => hero.damage += 1,
            Upgrade::Heal => health.0 = 100,
        }
        wave.upgrades[answer.player.index() as usize] += 1;
    }
}
