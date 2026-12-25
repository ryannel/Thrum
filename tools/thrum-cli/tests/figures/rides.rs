//! A person on a lift, on a deck that slides and turns, on a ladder and in the air.
use thrum::{FigureLook, TestGame, prelude::*};

use super::{
    people::{BRAWLER, MANNEQUIN},
    with_people,
};
use works::{Order, works};

pub(super) mod works {
    use thrum::prelude::*;

    use crate::figures::rules::PERSON;

    const SOLID: Layer = Layer::new("solid");
    const PEOPLE: Layer = Layer::new("people");
    pub(crate) const SPEED: Num = num(4.0);

    /// What a test has the person do.
    #[derive(Component, Default)]
    pub(crate) struct Order {
        pub(crate) go: Vec3,
        pub(crate) jump: bool,
        /// How fast it goes up a ladder, when it is on one.
        pub(crate) climb: Option<Num>,
    }

    #[derive(Component, Default)]
    pub(crate) struct Rider {
        velocity: Vec3,
        deck: Option<Entity>,
        on_floor: bool,
    }

    /// Goes back and forth this far each way, and turns this much a second.
    #[derive(Component)]
    pub(crate) struct Deck {
        pub(crate) from: Vec3,
        pub(crate) by: Vec3,
        pub(crate) turns: Angle,
        pub(crate) seconds: Num,
    }

    pub(crate) fn works(scene: &mut Scene) {
        scene.ground(Ground::flat().on(SOLID));
        scene.camera(Camera3d::looking_at([0.0, 3.0, 9.0], [0.0, 1.0, 0.0]));
        scene.on_enter(build);
        scene.rules((sail, ride));
    }

    fn build(mut entities: Entities<'_>) {
        let deck = |x, by, turns, seconds| {
            let from = vec3(x, num(0.2), 0);
            let body = Collider3d::cuboid(6, num(0.4), 6).on(SOLID);
            let deck = Deck {
                from,
                by,
                turns,
                seconds: num(seconds),
            };
            let at = Transform3d::at(from.x, from.y, from.z);
            (at, body, Model::cuboid(6, 0.4, 6), deck)
        };
        entities.spawn(deck(0, vec3(0, 2, 0), Angle::degrees(0), 4.0));
        entities.spawn(deck(20, vec3(3, 0, 1), Angle::degrees(40), 5.0));
        for x in [0, 20, 40] {
            let body = Collider3d::capsule(0.3, 1.7).standing().on(PEOPLE);
            let at = Transform3d::at(x, if x < 40 { num(0.4) } else { num(0.0) }, 0);
            let person = (Model::new(PERSON), Figure::new().on(SOLID));
            entities.spawn((
                at,
                body,
                Order::default(),
                Rider::default(),
                person.0,
                person.1,
            ));
        }
    }

    fn sail(mut decks: Query<'_, (&mut Transform3d, &Deck)>, tick: Tick) {
        for (at, deck) in &mut decks {
            let share = Angle::turns(tick.seconds().num() / deck.seconds);
            // It starts from rest and comes back.
            let gone = (num(1.0) - share.cos()) / 2;
            at.position = deck.from + deck.by * gone;
            at.turn_y(deck.turns * tick.dt());
        }
    }

    type Mounted<'w> = (
        Entity,
        &'w mut Transform3d,
        &'w mut Rider,
        &'w mut Order,
        &'w mut Figure,
        &'w Collider3d,
    );

    #[expect(
        clippy::needless_pass_by_value,
        reason = "a rule takes its parameters so"
    )]
    fn ride(
        space: Space3d<'_>,
        decks: Query<'_, (&Transform3d, &Deck)>,
        mut riders: Query<'_, Mounted<'_>, Without<Deck>>,
        tick: Tick,
    ) {
        for (me, at, rider, order, figure, shape) in &mut riders {
            figure.climbing = order.climb.is_some();
            if let Some(speed) = order.climb {
                at.position.y += speed * tick.dt();
                rider.velocity = Vec3::ZERO;
                continue;
            }
            if order.go != Vec3::ZERO {
                at.face(order.go);
            }
            let run = vec3(rider.velocity.x, 0, rider.velocity.z);
            let mut velocity = run + (order.go * SPEED - run).clamp_length(tick.dt() * 25);
            velocity.y = rider.velocity.y - tick.dt() * 20;
            if std::mem::take(&mut order.jump) && rider.on_floor {
                velocity.y = num(7.0);
            }
            let mut step = velocity * tick.dt();
            if let Some(on) = rider.deck
                && let Some((now, deck)) = decks.get(on)
            {
                let gone = space.motion_of(on).delta();
                let turn = Transform3d::ORIGIN
                    .turned_y(deck.turns * tick.dt())
                    .rotation;
                let from = at.position - (now.position - gone);
                step += gone + turn.rotate(from) - from;
                at.turn_y(deck.turns * tick.dt());
            }
            let moved = space
                .move_shape(at.position, shape, step)
                .except(me)
                .on(SOLID);
            rider.velocity = moved.slide(velocity);
            rider.on_floor = moved.on_floor();
            rider.deck = moved.floor().and_then(|floor| floor.entity);
            at.follow(&moved);
        }
    }
}

/// Who a test watches, by where it starts.
const LIFTED: i32 = 0;
const CARRIED: i32 = 20;
const GROUNDED: i32 = 40;

fn started(who: i32) -> Result<(TestGame, Entity)> {
    let rules = with_people(module_path!(), "crate::figures::rides::works");
    let mut game = Game::new("Works").add(rules).scene(works).test()?;
    game.step()?;
    let near = |rider: &Entity| -> Result<bool> {
        Ok((game.get::<Transform3d>(*rider)?.position.x - who).abs() < 5)
    };
    let riders = game.find::<With<Order>>();
    let rider = riders
        .into_iter()
        .find(|rider| near(rider).unwrap_or(false));
    let rider = rider.expect("somebody there");
    Ok((game, rider))
}

/// Tell somebody what to do from now on.
fn order(game: &mut TestGame, rider: Entity, go: Vec3, jump: bool, climb: Option<Num>) -> Result {
    game.set(rider, Order { go, jump, climb })
}

/// Step, look twice and check that no foot that is down slides or leaves what it stands on.
fn pictures(game: &mut TestGame, rider: Entity, when: &str) -> Result<FigureLook> {
    game.step()?;
    let mut last = None;
    for _ in 0..2 {
        game.screen().advance(seconds(1.0 / 120.0))?;
        let look = game.screen().figure(rider).expect("a person");
        for foot in look.planted() {
            assert!(foot.slide < 0.01, "{when}: a foot slid: {look:?}");
            assert!(foot.gap.abs() < 0.02, "{when}: a foot is off: {look:?}");
        }
        last = Some(look);
    }
    Ok(last.expect("a picture"))
}

#[test]
fn an_idle_person_stands_on_a_lift_that_goes_up_and_down() -> Result {
    let (mut game, rider) = started(LIFTED)?;
    let mut highest = 0.0_f32;
    for tick in 0..240 {
        let look = pictures(&mut game, rider, &format!("tick {tick}"))?;
        assert_eq!(
            (look.clip.as_str(), look.in_air),
            ("Idle", false),
            "tick {tick}"
        );
        assert_eq!(look.planted().count(), 2, "tick {tick}: {look:?}");
        assert!(look.speed < 0.01, "tick {tick}: {look:?}");
        highest = highest.max(look.feet[0].place[1]);
    }
    assert!(highest > 2.3, "the lift goes up to {highest}");
    Ok(())
}

/// The deck slides and turns under it, and only what it walks over the deck counts as walking.
#[test]
fn a_person_walks_on_a_deck_that_slides_and_turns() -> Result {
    let (mut game, rider) = started(CARRIED)?;
    let mut steps = 0;
    let mut down = [true; 2];
    for tick in 0..300_u16 {
        let when = format!("tick {tick}");
        let go = match tick {
            60..180 => vec3(num(0.3), 0, 0),
            180..240 => vec3(num(-0.35), 0, num(0.2)),
            _ => Vec3::ZERO,
        };
        order(&mut game, rider, go, false, None)?;
        let look = pictures(&mut game, rider, &when)?;
        assert!(!look.in_air, "{when}: {look:?}");
        if tick < 60 {
            assert!(look.clip == "Idle" && look.speed < 0.02, "{when}: {look:?}");
        } else if (100..180).contains(&tick) {
            assert!((look.speed - 1.2).abs() < 0.05, "{when}: {look:?}");
        }
        for (down, foot) in down.iter_mut().zip(&look.feet) {
            let stood = std::mem::replace(down, foot.planted);
            steps += u32::from(foot.planted && !stood);
        }
    }
    assert!(steps > 5, "{steps} steps");
    Ok(())
}

/// The clips that a person plays from tick to tick, each once, and how many ticks it was in the air.
fn jump(game: &mut TestGame, rider: Entity, go: Vec3) -> Result<(Vec<String>, u32)> {
    let mut clips: Vec<String> = Vec::new();
    let mut flew = 0;
    for tick in 0..150 {
        order(game, rider, go, tick == 60, None)?;
        let look = pictures(game, rider, &format!("tick {tick}"))?;
        flew += u32::from(look.in_air);
        if tick >= 59 && clips.last() != Some(&look.clip) {
            clips.push(look.clip);
        }
    }
    Ok((clips, flew))
}

#[test]
fn a_person_jumps_from_standing_and_lands_with_its_own_clips() -> Result {
    let (mut game, rider) = started(GROUNDED)?;
    let (clips, flew) = jump(&mut game, rider, Vec3::ZERO)?;
    assert_eq!(clips, ["Idle", "Jump_Start", "Fall", "Land", "Idle"]);
    assert!((38..=44).contains(&flew), "{flew} ticks in the air");
    Ok(())
}

/// One that lands running goes on running, on the foot that is nearer to the ground.
#[test]
fn a_person_jumps_from_a_run_and_runs_on() -> Result {
    let (mut game, rider) = started(GROUNDED)?;
    let (clips, _) = jump(&mut game, rider, vec3(1, 0, 0))?;
    assert_eq!(clips, ["Run", "Jump_Start", "Fall", "Run"]);
    Ok(())
}

/// The two without a clip of a climb go up by one that the tool wrote for them.
#[test]
fn a_person_climbs_at_the_pace_it_goes_up_and_stops_with_it() -> Result {
    for person in [super::rules::PERSON, BRAWLER, MANNEQUIN] {
        climbs(person)?;
    }
    Ok(())
}

fn climbs(person: ModelAsset) -> Result {
    let (mut game, rider) = started(GROUNDED)?;
    game.set(rider, Model::new(person))?;
    let mut climb = |speed: Option<Num>, ticks: u16| -> Result<Vec<FigureLook>> {
        let looks = (0..ticks).map(|tick| {
            order(&mut game, rider, Vec3::ZERO, false, speed)?;
            pictures(&mut game, rider, &format!("{speed:?}, tick {tick}"))
        });
        looks.collect()
    };
    let up = climb(Some(num(0.6)), 60)?;
    let hold = climb(Some(num(0.0)), 60)?;
    let lets_go = climb(None, 90)?;
    let feet = |looks: &[FigureLook]| {
        let first = &looks[20].feet;
        let far = |look: &FigureLook| {
            let apart = look
                .feet
                .iter()
                .zip(first)
                .map(|(a, b)| (a.place[1] - b.place[1]).abs());
            apart.fold(0.0, f32::max)
        };
        looks[20..].iter().map(far).fold(0.0, f32::max)
    };
    assert!(
        up[30..]
            .iter()
            .all(|look| look.clip == "Climb" && !look.in_air)
    );
    assert!(feet(&up) > 0.2, "the feet go up: {}", feet(&up));
    assert!(feet(&hold) < 0.005, "it hangs still: {}", feet(&hold));
    let clip = &lets_go.last().expect("a look").clip;
    assert!(clip.starts_with("Idle"), "{clip}");
    Ok(())
}
