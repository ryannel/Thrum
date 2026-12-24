use thrum::prelude::*;

#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD, Keys::ARROWS, Pad::LEFT_STICK, Touch::stick())]
    direction: Stick,
}

#[derive(Component)]
struct Follower;

#[derive(Resource, Default)]
pub(super) struct Crowd {
    pub count: u16,
}

pub(super) fn arena(scene: &mut Scene) {
    scene.resource(Crowd::default());
    scene.players().spawn(hero).control(steer);
    scene.on_enter(populate);
    scene.rules(follow);
}

fn hero() -> impl Spawn {
    (
        Transform2d::at(0, 0),
        Shape2d::triangle(0.85).color(Color::rgb(0.22, 0.91, 0.79)),
    )
}

fn steer(at: &mut Transform2d, walk: &Walk, tick: Tick) {
    let next = at.position + walk.direction * (Num::from(7) * tick.dt());
    at.position = vec2(next.x.clamp(-11, 11), next.y.clamp(-8, 8));
}

fn populate(mut entities: Entities<'_>, mut crowd: ResMut<'_, Crowd>) {
    for row in 0..4 {
        for column in 0..8 {
            let y = if row < 2 { -7 + row * 2 } else { 3 + row };
            entities.spawn((
                Follower,
                Transform2d::at(num(-10.5) + Num::from(column) * 3, y),
                Shape2d::circle(0.36).color(Color::rgb(0.92, 0.43, 0.29)),
            ));
            crowd.count += 1;
        }
    }
}

fn follow(
    heroes: Query<'_, &Transform2d, With<Player>>,
    mut followers: Query<'_, &mut Transform2d, With<Follower>>,
    tick: Tick,
) {
    let Some(hero) = heroes.of_player(Player::FIRST) else {
        return;
    };
    for follower in &mut followers {
        let delta = hero.position - follower.position;
        // Approach from where the follower stands and avoid crowding the hero's centre.
        if delta.length_squared() > 2 {
            follower.position += delta * (num(0.25) * tick.dt());
        }
    }
}
