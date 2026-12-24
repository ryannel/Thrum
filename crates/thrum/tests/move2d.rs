//! A 2D character that rides a platform, alone and with company, on the public calls alone.

use thrum::{TestGame, prelude::*};

const SOLID: Layer = Layer::new("solid");
const PEOPLE: Layer = Layer::new("people");

/// A platform and the way it moves each second.
#[derive(Component)]
struct Deck(Vec2);

#[derive(Component, Default)]
struct Rider {
    fall: Num,
    deck: Option<Entity>,
}

fn sail(mut decks: Query<'_, (&mut Transform2d, &Deck)>, tick: Tick) {
    for (at, deck) in &mut decks {
        at.position += deck.0 * tick.dt();
    }
}

/// The rule for riding in `docs/sdk/levels.md`, as it is written there but for its layers.
fn ride(
    space: Space2d<'_>,
    mut riders: Query<'_, (Entity, &mut Transform2d, &mut Rider, &Collider2d)>,
    tick: Tick,
) {
    for (me, at, rider, shape) in &mut riders {
        rider.fall -= tick.dt() * 20;
        let carried = rider
            .deck
            .map_or(Vec2::ZERO, |deck| space.motion_of(deck).delta());
        let step = vec2(0, rider.fall * tick.dt()) + carried;
        let moved = space
            .move_shape(at.position, shape, step)
            .except(me)
            .on((SOLID, PEOPLE));
        rider.deck = moved.floor().and_then(|floor| floor.entity);
        rider.fall = moved.slide(vec2(0, rider.fall)).y;
        at.follow(&moved);
    }
}

/// The rule of a game that gives the platform's motion no thought.
fn stand(
    space: Space2d<'_>,
    mut riders: Query<'_, (Entity, &mut Transform2d, &mut Rider, &Collider2d)>,
    tick: Tick,
) {
    for (me, at, rider, shape) in &mut riders {
        rider.fall -= tick.dt() * 20;
        let step = vec2(0, rider.fall * tick.dt());
        let moved = space
            .move_shape(at.position, shape, step)
            .except(me)
            .on((SOLID, PEOPLE));
        rider.fall = moved.slide(vec2(0, rider.fall)).y;
        at.follow(&moved);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Order {
    DeckThenRider,
    RiderThenDeck,
    Thoughtless,
}

/// Ride decks 0.4 thick for two seconds after a second of rest, and return where each rider ends
/// above where it stood on its deck. The deck then stops, and the rider has to stay on it.
fn voyage(ways: &[Vec2], order: Order) -> Result<Vec<Vec2>> {
    let mut game = Game::new("Decks")
        .scene(move |scene: &mut Scene| match order {
            Order::DeckThenRider => scene.rules((sail, ride)),
            Order::RiderThenDeck => scene.rules((ride, sail)),
            Order::Thoughtless => scene.rules((sail, stand)),
        })
        .test()?;
    let shapes = [
        Collider2d::rect(0.6, 1.8),
        Collider2d::capsule(0.3, 1.8),
        Collider2d::circle(0.9),
    ];
    let mut crews = Vec::new();
    for (berth, &way) in (0..).zip(ways) {
        for (side, shape) in (0..).zip(shapes) {
            let at = vec2(side * 100, berth * 100);
            let deck = Collider2d::rect(4, 0.4).on(SOLID);
            let deck = game.spawn((Transform2d::at(at.x, at.y), deck, Deck(Vec2::ZERO)))?;
            let foot = Transform2d::at(at.x, at.y + num(1.1));
            let rider = game.spawn((foot, shape.on(PEOPLE), Rider::default()))?;
            crews.push((deck, rider, way));
        }
    }
    game.step_ticks(60)?;
    for &(deck, _, way) in &crews {
        game.set(deck, Deck(way))?;
    }
    game.step_ticks(120)?;
    let above = |game: &TestGame, deck: Entity, rider: Entity| -> Result<Vec2> {
        let deck = game.get::<Transform2d>(deck)?.position;
        Ok(game.get::<Transform2d>(rider)?.position - deck - vec2(0, 1.1))
    };
    let rode = crews
        .iter()
        .map(|&(deck, rider, _)| above(&game, deck, rider))
        .collect::<Result<Vec<_>>>()?;
    for &(deck, ..) in &crews {
        game.set(deck, Deck(Vec2::ZERO))?;
    }
    game.step_ticks(2)?;
    for &(deck, rider, way) in &crews {
        let left = above(&game, deck, rider)?.y;
        assert!(left.abs() < 0.001, "{way:?} threw it {left:?}");
    }
    Ok(rode)
}

#[test]
fn a_moving_platform_carries_whoever_stands_on_it() -> Result {
    let ways = [
        vec2(0, 0.25),
        vec2(0, 1),
        vec2(0, 4),
        vec2(0, 10),
        vec2(0, -1),
        vec2(5, 0),
        vec2(3, 1),
        vec2(3, -1),
    ];
    for (rest, way) in voyage(&ways, Order::DeckThenRider)?.chunks(3).zip(ways) {
        for at in rest {
            assert!(at.length() < 0.001, "{way:?}: {at:?}");
        }
    }
    for (rest, way) in voyage(&ways[..4], Order::Thoughtless)?.chunks(3).zip(ways) {
        for at in rest {
            assert!(at.length() < 0.001, "{way:?}: {at:?}");
        }
    }
    // A rider that moves before its platform is a tick behind it, and is still lifted.
    for (rest, way) in voyage(&ways[..4], Order::RiderThenDeck)?
        .chunks(3)
        .zip(ways)
    {
        for at in rest {
            let behind = *at + way / 60;
            assert!(behind.length() < 0.001, "{way:?}: {at:?}");
        }
    }
    Ok(())
}

/// Riders side by side and on each other's shoulders rise together, and a fixed ceiling holds one
/// down where another rider only gives way.
#[test]
fn a_crowd_rises_with_its_platform() -> Result {
    let mut game = Game::new("Lift")
        .scene(|scene: &mut Scene| {
            scene.rules((sail, ride));
            scene.on_enter(|mut level: LevelMut2d<'_>| {
                level.add_rect(Rect::centered(vec2(100, 2.7), 4, 1), SOLID);
            });
        })
        .test()?;
    let deck = Collider2d::rect(4, 0.4).on(SOLID);
    let deck = game.spawn((Transform2d::ORIGIN, deck, Deck(vec2(0, 2))))?;
    let person = Collider2d::rect(0.6, 1.8).on(PEOPLE);
    let mut crowd = Vec::new();
    for (x, y) in [(-0.6, 1.1), (0.0, 1.1), (0.6, 1.1), (0.0, 2.9), (0.0, 4.7)] {
        crowd.push(game.spawn((Transform2d::at(x, y), person, Rider::default()))?);
    }
    let under = Collider2d::rect(4, 0.4).on(SOLID);
    game.spawn((Transform2d::at(100, 0), under, Deck(vec2(0, 0.2))))?;
    let held = game.spawn((Transform2d::at(100, 1.1), person, Rider::default()))?;
    game.step_ticks(120)?;
    let deck = game.get::<Transform2d>(deck)?.position;
    for (rider, due) in crowd.into_iter().zip([1.1, 1.1, 1.1, 2.9, 4.7]) {
        let height = game.get::<Transform2d>(rider)?.position.y - deck.y;
        // One on another's shoulders is a tick behind it.
        assert!((height - num(due)).abs() < 0.08, "{height:?} is not {due}");
    }
    let held = game.get::<Transform2d>(held)?.position.y;
    assert!(held < num(1.301), "{held:?} is in the ceiling");
    Ok(())
}
