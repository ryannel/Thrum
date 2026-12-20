//! Worlds whose step a cost record times: circles awake in a walled box, and a pile of
//! 2,000 circles poured into a box until every one sleeps. Stepped directly, with no
//! runtime, so the record holds the step's own time.
use thrum_core::{
    StableId,
    profile::{Number as N, Vector},
};
use thrum_sim2d::bodies::{
    Body, BodyEntry, BodyShape, BodyStep, ContactEvent, Contacts, Settings, StepStats,
};

/// A world stepped tick by tick for timing.
pub struct CostWorld {
    step: BodyStep,
    settings: Settings,
    bodies: Vec<BodyEntry>,
    contacts: Contacts,
    events: Vec<ContactEvent>,
    pending: Vec<(u64, BodyEntry)>,
    tick: u64,
}

fn n(value: f32) -> N {
    N::literal(value)
}
fn at(x: N, y: N) -> Vector {
    Vector { x, y }
}
fn walls(half_width: i32) -> Vec<BodyEntry> {
    let side = N::from_i32(half_width) + n(0.5);
    let wall = |id, x, y, hx: f32, hy: f32| BodyEntry {
        id: StableId(id),
        body: Body::fixed(BodyShape::Box {
            half: at(n(hx), n(hy)),
        })
        .at(at(x, y)),
        acceleration: thrum_core::profile::Vector::default(),
    };
    vec![
        wall(1, N::ZERO, n(-0.5), 100.0, 0.5),
        wall(2, -side, N::from_i32(60), 0.5, 60.0),
        wall(3, side, N::from_i32(60), 0.5, 60.0),
    ]
}
fn circle(index: i32) -> BodyShape {
    BodyShape::Circle {
        radius: [n(0.22), n(0.25), n(0.28)][usize::try_from(index % 3).expect("size")],
    }
}

impl CostWorld {
    fn new(bodies: Vec<BodyEntry>, pending: Vec<(u64, BodyEntry)>) -> Self {
        Self {
            step: BodyStep::new(),
            settings: Settings::new(N::ONE / N::from_i32(60)),
            bodies,
            contacts: Contacts::new(),
            events: Vec::new(),
            pending,
            tick: 0,
        }
    }

    /// `count` circles set in rows over a box 40 units wide, falling and bouncing, so
    /// every one is awake for the first seconds.
    ///
    /// # Panics
    /// If count is not positive.
    pub fn awake(count: u32) -> Self {
        assert!(count > 0, "a circle");
        let mut bodies = walls(20);
        let per_row = 64;
        for index in 0..i32::try_from(count).expect("count fits") {
            let row = index / per_row;
            let column = index % per_row;
            let x = n(-19.0) + N::from_i32(column) * n(0.6) + N::from_i32(row % 2) * n(0.3);
            let y = n(0.5) + N::from_i32(row) * n(0.6);
            let body = Body::dynamic(circle(index), N::ONE)
                .at(at(x, y))
                .moving(at(N::from_i32(index % 7 - 3), N::from_i32(index % 5)))
                .bounce(n(0.5));
            bodies.push(BodyEntry {
                id: StableId(100 + u128::try_from(index).expect("index")),
                body,
                acceleration: thrum_core::profile::Vector::default(),
            });
        }
        Self::new(bodies, Vec::new())
    }

    /// 2,000 circles poured in rows into a box 20 units wide, a row every fifteen ticks:
    /// the settled pile of `SIM-2D` WP12.1, once [`CostWorld::settle`] has stepped it asleep.
    ///
    /// # Panics
    /// Never: the counts are constants that fit.
    pub fn pile() -> Self {
        let per_row = 19;
        let mut pending = Vec::new();
        for index in 0..2_000 {
            let row = index / per_row;
            let column = index % per_row;
            let x = N::from_i32(column) - N::from_i32(per_row - 1) * n(0.5)
                + N::from_i32(row % 2) * n(0.1);
            let body = Body::dynamic(circle(index), N::ONE)
                .at(at(x, N::from_i32(40)))
                .moving(at(N::ZERO, N::from_i32(-10)));
            pending.push((
                1 + u64::try_from(row).expect("row") * 15,
                BodyEntry {
                    id: StableId(100 + u128::try_from(index).expect("index")),
                    body,
                    acceleration: thrum_core::profile::Vector::default(),
                },
            ));
        }
        pending.reverse();
        Self::new(walls(10), pending)
    }

    /// Step until every body sleeps, at most `limit` ticks; the ticks it took, or `None`.
    pub fn settle(&mut self, limit: u64) -> Option<u64> {
        let start = self.tick;
        while self.tick - start < limit {
            let stats = self.tick();
            if self.pending.is_empty() && stats.awake == 0 {
                return Some(self.tick - start);
            }
        }
        None
    }

    /// Step one tick, adding what the pour holds for it first.
    ///
    /// # Panics
    /// If the step refuses the world.
    pub fn tick(&mut self) -> StepStats {
        self.tick += 1;
        while self
            .pending
            .last()
            .is_some_and(|(when, _)| *when == self.tick)
        {
            let (_, entry) = self.pending.pop().expect("a pending body");
            self.bodies.push(entry);
        }
        self.events.clear();
        self.step
            .step(
                &self.settings,
                &mut self.bodies,
                &mut self.contacts,
                &mut self.events,
            )
            .expect("cost world steps");
        self.step.stats()
    }

    /// Dynamic bodies in the world.
    pub fn dynamic(&self) -> usize {
        self.bodies
            .iter()
            .filter(|entry| entry.body.mass() > N::ZERO)
            .count()
    }
}
