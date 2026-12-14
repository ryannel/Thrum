//! WP3.2: what a tile store holds, and when its bytes arrive, changes no
//! tick, no nav state and no answer; it only saves builds.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    fmt::Write,
};

use thrum_core::profile::Number;
use thrum_nav::{
    BuildJob, Demand, Interest, MemoryStore, NavLevel, NavMesh, NavState, NoStore, ReadyCounts,
    TileBuilder, TileId, TileStore, level_tiles, tile_price,
};
use thrum_nav_fixtures::levels::{n, strip, v, vi, walker};
use thrum_sim3d::FixedLevel;

const TICKS: i32 = 60;
const ALLOWANCE: u64 = 9_000;

fn demand() -> Demand {
    Demand {
        allowance: ALLOWANCE,
        margin: n(4),
    }
}

/// The point of interest walks east along the strip, so no tile it leaves
/// behind is wanted again and every tile made usable is readied once.
fn interest(tick: i32) -> Interest {
    Interest {
        at: v(n(4 + tick), Number::ZERO, n(12)),
        radius: n(10),
    }
}

fn serial(jobs: &mut [BuildJob], run: &(dyn Fn(&mut BuildJob) + Sync)) {
    jobs.iter_mut().for_each(run);
}

/// Every tile of the strip in its stored form, under its identity.
fn full_store(fixed: &FixedLevel) -> MemoryStore {
    let level = NavLevel::new(fixed);
    let agent = walker();
    let mut store = MemoryStore::default();
    let mut builder = TileBuilder::default();
    for coord in level_tiles(level, &agent) {
        let identity = tile_price(level, &agent, coord).identity;
        store.put(
            identity,
            builder.build(level, &agent, coord).to_stored(identity),
        );
    }
    store
}

/// Every identity asked for, and fetches answered only for some.
struct Probe<'a> {
    full: &'a MemoryStore,
    kind: Kind,
    requested: RefCell<BTreeSet<TileId>>,
    fetched: RefCell<BTreeSet<TileId>>,
    refused: RefCell<BTreeSet<TileId>>,
    unrequested: Cell<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Every,
    Half,
    /// Bytes arrive only after the first time the tile is needed.
    Late,
    /// A quarter of the tiles come back cut short.
    Refusing,
}

impl<'a> Probe<'a> {
    fn new(full: &'a MemoryStore, kind: Kind) -> Self {
        Self {
            full,
            kind,
            requested: RefCell::default(),
            fetched: RefCell::default(),
            refused: RefCell::default(),
            unrequested: Cell::new(0),
        }
    }
}

impl TileStore for Probe<'_> {
    fn request(&self, identity: TileId) {
        self.requested.borrow_mut().insert(identity);
    }

    fn fetch(&self, identity: TileId) -> Option<Vec<u8>> {
        if !self.requested.borrow().contains(&identity) {
            self.unrequested.set(self.unrequested.get() + 1);
        }
        let first = self.fetched.borrow_mut().insert(identity);
        let bytes = self.full.fetch(identity)?;
        match self.kind {
            Kind::Half => identity.0[0].is_multiple_of(2).then_some(bytes),
            Kind::Late => (!first).then_some(bytes),
            Kind::Refusing if identity.0[0].is_multiple_of(4) => {
                self.refused.borrow_mut().insert(identity);
                Some(bytes[..bytes.len() / 2].to_vec())
            }
            Kind::Every | Kind::Refusing => Some(bytes),
        }
    }
}

#[derive(Debug, Default, PartialEq)]
struct Record {
    /// Tile and the tick it became usable.
    usable: Vec<([i32; 2], i32)>,
    /// The nav state after every tick.
    states: Vec<NavState>,
    /// Each tick's answers to the fixed path questions.
    answers: Vec<String>,
}

struct Outcome {
    record: Record,
    counts: ReadyCounts,
    made_usable: usize,
}

fn questions(mesh: &NavMesh, tick: i32) -> String {
    let at = interest(tick).at;
    let mut out = format!("{tick}");
    for goal in [
        v(at.x + n(6), Number::ZERO, n(4)),
        v(at.x + n(3), Number::ZERO, n(20)),
        vi(20, 0, 10),
    ] {
        let path = mesh.path(at, goal, 10_000).map(|p| (p.outcome, p.corners));
        let near = mesh.nearest_point(goal).map(|p| p.at);
        write!(out, " {near:?} {path:?}").expect("writing to a String");
    }
    out
}

fn run(fixed: &FixedLevel, store: &dyn TileStore, empty_at: Option<i32>) -> Outcome {
    let level = NavLevel::new(fixed);
    let mut mesh = NavMesh::new(walker());
    let mut record = Record::default();
    let mut counts = ReadyCounts::default();
    let mut made_usable = 0;
    for tick in 0..TICKS {
        if empty_at == Some(tick) {
            mesh.empty_cache();
        }
        let report = mesh.step_with_store(level, &[interest(tick)], demand(), store);
        made_usable += report.usable.len();
        record
            .usable
            .extend(report.usable.iter().map(|coord| (*coord, tick)));
        let ready = mesh.ready(level, store, serial);
        counts.cached += ready.cached;
        counts.stored += ready.stored;
        counts.built += ready.built;
        counts.refused += ready.refused;
        record.states.push(mesh.state().clone());
        record.answers.push(questions(&mesh, tick));
    }
    // The tiles admitted on the last tick become usable on the next.
    made_usable += mesh
        .step_with_store(level, &[interest(TICKS - 1)], demand(), store)
        .usable
        .len();
    Outcome {
        record,
        counts,
        made_usable,
    }
}

#[test]
fn every_store_gives_the_same_ticks_state_and_answers() {
    let fixed = strip();
    let full = full_store(&fixed);
    let cold = run(&fixed, &NoStore, None);
    assert!(cold.made_usable >= 20, "{} tiles", cold.made_usable);
    assert_eq!(cold.counts.built, cold.made_usable);
    assert_eq!(cold.counts.cached, 0, "the walk wants no tile twice");
    for kind in [Kind::Every, Kind::Half, Kind::Late, Kind::Refusing] {
        let store = Probe::new(&full, kind);
        let warm = run(&fixed, &store, None);
        assert_eq!(
            warm.record.usable, cold.record.usable,
            "{kind:?}: usable ticks"
        );
        assert_eq!(
            warm.record.states, cold.record.states,
            "{kind:?}: nav state"
        );
        assert_eq!(
            warm.record.answers, cold.record.answers,
            "{kind:?}: answers"
        );
        let c = warm.counts;
        assert_eq!(c.cached, 0, "{kind:?}");
        assert_eq!(
            c.stored + c.built,
            warm.made_usable,
            "{kind:?}: taken from the store plus built is made usable"
        );
        assert_eq!(warm.made_usable, cold.made_usable, "{kind:?}");
        assert_eq!(
            store.unrequested.get(),
            0,
            "{kind:?}: every tile asked for when queued"
        );
        match kind {
            Kind::Every => assert_eq!((c.built, c.refused), (0, 0), "{kind:?}"),
            Kind::Half => assert!(c.stored > 0 && c.built > 0 && c.refused == 0, "{c:?}"),
            Kind::Late => assert_eq!((c.stored, c.refused), (0, 0), "{kind:?}"),
            Kind::Refusing => {
                let refused = store.refused.borrow().len();
                assert!(refused > 0, "some tiles refused");
                assert_eq!(c.refused, refused, "one refusal per refused tile");
                assert_eq!(c.built, refused, "each refused tile is built");
            }
        }
        println!(
            "{kind:?}: usable {} stored {} built {} refused {}",
            warm.made_usable, c.stored, c.built, c.refused
        );
    }
}

#[test]
fn an_emptied_cache_is_filled_again_from_the_store() {
    let fixed = strip();
    let full = full_store(&fixed);
    let cold = run(&fixed, &NoStore, None);
    for tick in [7, 23, 41] {
        let store = Probe::new(&full, Kind::Every);
        let emptied = run(&fixed, &store, Some(tick));
        assert_eq!(
            emptied.record, cold.record,
            "cache emptied before tick {tick}"
        );
        assert_eq!(
            emptied.counts.built, 0,
            "nothing is built after tick {tick}"
        );
        assert!(
            emptied.counts.stored > emptied.made_usable,
            "the usable tiles came from the store again"
        );
    }
    // The same emptying with no store rebuilds what the store gave.
    let rebuilt = run(&fixed, &NoStore, Some(23));
    assert_eq!(rebuilt.record, cold.record);
    let refetched = run(&fixed, &Probe::new(&full, Kind::Every), Some(23));
    assert_eq!(
        refetched.counts.stored, rebuilt.counts.built,
        "every tile rebuilt without a store is fetched with one"
    );
}
