//! The scripted runs, their rewinds, recordings taken on the way, and what each run saw.

use std::num::NonZeroUsize;

use thrum::{TestGame, prelude::*};

use crate::rules::{Crate, GROUND, Hero, SHOP_DOOR, Shopper, Tour, Walk};

/// How many guards the manor has.
pub const GUARDS: u32 = 6;

/// Which scene a number of people stands for in a run: one visits the house, six guard the manor, up to
/// 200 are in the square and more in the town.
fn game(people: u32) -> Game {
    match people {
        0 | 1 => crate::house(),
        GUARDS => crate::manor(),
        2..=200 => crate::square(people),
        _ => crate::town(people),
    }
}

/// Where the player goes in the square, and how long he then stands there.
const TOUR: [(Vec3, u32); 11] = [
    (Vec3::lit(3.5, 0.0, 18.0), 300),
    (Vec3::lit(3.5, 0.0, 9.0), 0),
    (Vec3::lit(0.0, 0.0, 0.0), 120),
    (Vec3::lit(10.8, 0.0, 0.0), 300),
    (Vec3::lit(-9.0, 0.0, 2.0), 120),
    (Vec3::lit(3.5, 0.0, -9.0), 0),
    (Vec3::lit(3.5, 0.0, -18.0), 0),
    (Vec3::lit(0.0, 0.0, -21.0), 0),
    // He blocks the only door for a minute.
    (SHOP_DOOR, 3_600),
    (Vec3::lit(0.0, 0.0, -20.0), 0),
    (Vec3::lit(3.5, 0.0, -9.0), 1_800),
];
/// Which of them is the door.
const AT_DOOR: usize = 8;

/// Where the player is on his tour.
#[derive(Clone, Copy, Debug, Default)]
struct Player1 {
    leg: usize,
    stood: u32,
}

impl Player1 {
    /// The way he holds his stick from here, as the tick goes by.
    fn steer(&mut self, at: Vec3) -> Vec2 {
        let (place, rest) = TOUR[self.leg % TOUR.len()];
        let to = vec2(place.x - at.x, at.z - place.z);
        if to.length() > 0.15 {
            return to.clamp_length(1);
        }
        self.stood += 1;
        if self.stood > rest {
            *self = Self {
                leg: self.leg + 1,
                stood: 0,
            };
        }
        Vec2::ZERO
    }

    /// Whether he stands in the shop's door.
    fn shuts_the_door(self) -> bool {
        self.leg % TOUR.len() == AT_DOOR && self.stood > 0
    }
}

/// What a run saw.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Witnesses {
    /// Places the visitor has stood at, and how many were up on the terrace.
    pub visited: u32,
    /// Those up on the terrace.
    pub high: u32,
    /// Walls raised across his way.
    pub raised: u32,
    /// Ticks he waited, and ticks no way led where he was sent.
    pub waited: u32,
    /// Ticks no way led where he was sent.
    pub shut_out: u32,
    /// Ticks somebody stood in a wall.
    pub in_walls: u32,
    /// Orders the people of a square or a town have carried out, or doors the guards have opened.
    pub trips: u32,
    /// Recordings taken part way and played again.
    pub replays: u32,
}

/// One run.
pub struct Trace {
    /// Fold over the corrected timeline in tick order.
    pub fold: u64,
    /// Corrected digests every 120 ticks, and the first and last.
    pub checkpoints: Vec<(u32, u64)>,
    /// One corrected digest per tick.
    pub timeline: Vec<u64>,
    /// Behaviour witnessed by the run.
    pub witnesses: Witnesses,
    /// Rewinds performed.
    pub rewinds: u32,
    /// Rewinds whose re-stepped digests differ from the ones they replaced.
    pub changed_rewinds: u32,
}

/// The ticks of history a rewind steps back through.
const HISTORY: NonZeroUsize = NonZeroUsize::new(8).unwrap();

/// A run of a scene, tick by tick.
pub struct Run {
    /// The game itself.
    pub game: TestGame,
    player: Player1,
    hero: Option<Entity>,
    /// Ticks stepped.
    pub ticks: u32,
}

impl Run {
    /// Start a scene.
    ///
    /// # Errors
    /// The scene was refused.
    pub fn new(people: u32) -> Result<Self> {
        let game = game(people).test_setup().history_ticks(HISTORY).start()?;
        Ok(Self {
            game,
            player: Player1::default(),
            hero: None,
            ticks: 0,
        })
    }

    /// Step once with the player on his tour, or with a wrong input that a rewind corrects.
    ///
    /// # Errors
    /// The tick was refused.
    pub fn step(&mut self, wrong: bool) -> Result<u64> {
        let hero = self
            .hero
            .and_then(|hero| self.game.get::<Transform3d>(hero).ok());
        let mut way = hero.map_or(Vec2::ZERO, |at| self.player.steer(at.position));
        if wrong {
            way = vec2(0.9, 0);
        }
        self.game.player(Player::FIRST).steer(Walk::GO, way);
        self.game.step()?;
        self.ticks += 1;
        if self.hero.is_none() {
            self.hero = self.game.single::<With<Hero>>().ok();
        }
        Ok(self.game.digest())
    }

    /// Whether the player stands in the shop's door.
    pub fn door_is_shut(&self) -> bool {
        self.player.shuts_the_door()
    }

    /// Whether a wall is inside the visitor, or inside anybody in the square.
    ///
    /// # Errors
    /// The rule was refused.
    pub fn in_walls(&mut self) -> Result<u32> {
        self.game.run(
            |walkers: Query<'_, (&Walker3d, &Transform3d)>, level: Level3d<'_>| {
                // His middle, thinner than he is, and above any step that he takes.
                let core = Collider3d::capsule(0.28, 1.4).standing();
                let bad = walkers.iter().filter(|(_, at)| {
                    let raised = at.position + vec3(0, 0.35, 0);
                    level.touching(raised, &core).on(GROUND).any()
                });
                u32::try_from(bad.count()).unwrap_or(u32::MAX)
            },
        )
    }
}

/// Run a scene. A straight run steps from start to end. Otherwise every 120 ticks the last eight are
/// rewound, the first of them having been stepped with a wrong input, and three times a recording is
/// begun while ground and ways wait and is played again to the same digests.
///
/// # Errors
/// A tick was refused.
///
/// # Panics
/// A replay did not go as the run did.
pub fn trace(people: u32, ticks: u32, straight: bool) -> Result<Trace> {
    let mut run = Run::new(people)?;
    let mut timeline = Vec::new();
    let mut seen = Witnesses::default();
    let (mut rewinds, mut changed_rewinds) = (0, 0);
    let mut kept = run.player;
    let mut recorded_since = None;
    let mut raised = 0;
    for tick in 1..=ticks {
        if !straight && tick % 120 == 113 {
            kept = run.player;
        }
        timeline.push(run.step(!straight && tick % 120 == 113)?);
        if !straight && tick % 120 == 0 && recorded_since.is_none() {
            run.game.rewind(8)?;
            run.player = kept;
            let mut changed = false;
            for again in tick - 7..=tick {
                let digest = run.step(false)?;
                let slot = &mut timeline[(again - 1) as usize];
                changed |= *slot != digest;
                *slot = digest;
            }
            rewinds += 1;
            changed_rewinds += u32::from(changed);
        }
        if !straight && people > 1 && [1, 31].contains(&(tick % 1_200)) && tick < 2_400 {
            recorded_since = Some(tick);
            run.game.start_recording()?;
        }
        if people <= 1 {
            let tour: Tour = run.game.resource()?;
            if !straight && tour.raised != raised && recorded_since.is_none() && seen.replays < 9 {
                recorded_since = Some(tick);
                run.game.start_recording()?;
            }
            raised = tour.raised;
            seen.in_walls += run.in_walls()?;
        }
        if recorded_since.is_some_and(|since| tick == since + 24)
            && let Some(recording) = run.game.finish_recording()
        {
            let again = game(people).play_run(recording)?;
            assert_eq!(
                Some(&again.digest()),
                timeline.last(),
                "the replay from tick {recorded_since:?}"
            );
            recorded_since = None;
            seen.replays += 1;
        }
    }
    if people <= 1 {
        let tour: Tour = run.game.resource()?;
        seen = Witnesses {
            visited: tour.visited,
            high: tour.high,
            raised: tour.raised,
            waited: tour.waited,
            shut_out: tour.shut_out,
            ..seen
        };
    } else {
        seen.trips = run
            .game
            .run(|people: Query<'_, &Shopper>| people.iter().map(|who| who.trips).sum())?;
    }
    let mut fold = 0xcbf2_9ce4_8422_2325_u64;
    for byte in timeline.iter().flat_map(|digest| digest.to_le_bytes()) {
        fold = (fold ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    let checkpoints = (1..=ticks)
        .filter(|&tick| tick == 1 || tick % 120 == 0 || tick == ticks)
        .map(|tick| (tick, timeline[(tick - 1) as usize]))
        .collect();
    Ok(Trace {
        fold,
        checkpoints,
        timeline,
        witnesses: seen,
        rewinds,
        changed_rewinds,
    })
}

/// Whether a thrown crate is back where it came from, having met somebody.
///
/// # Errors
/// The scene was refused.
pub fn throw_a_crate(game: &mut TestGame, from: Vec3, velocity: Vec3) -> Result<Entity> {
    game.run(move |mut entities: Entities<'_>| crate::rules::throw(&mut entities, from, velocity))?;
    game.single::<With<Crate>>()
}
