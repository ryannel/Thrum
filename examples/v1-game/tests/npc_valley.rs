//! NPC WP3.3: the wildlife selection connects the engine's modules as the
//! NPC design says, over the valley's crop `nav_valley` reads. The crossing
//! is proved in two legs that each fit the merge tier's ten seconds: twenty
//! animals in the stand going round the log that falls across their way,
//! and twenty between the log and the river crossing past the bank
//! boulders to stand along the bank. Each member holds a NAVIGATION route
//! and walks to its corner, avoidance reads NAVIGATION's boundary edges as
//! boundary edges, and SIM-3D's kinematic move carries each body. The
//! flock circles the stand above its canopy.

use sha2::{Digest, Sha256};
use thrum_core::profile::{Number, Vector};
use thrum_nav::Next;
use thrum_npc::{EdgeKind, EdgeSource};
use thrum_sim3d::Vector3;
use v1_game::ForestValley;
use v1_game::navigation::{NavValley, SolidBox, ValleyCrop, walker};
use v1_game::wildlife::{Flock, FlockPlan, Herd, HerdPlan, NavEdges, Need, Wildlife, across};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/navigation");
/// How far two bodies' discs may overlap across the ground, and a body
/// reach into a boulder, a post or the log: the move's contact skin.
const TOLERANCE: f32 = 0.01;
/// How far a member's feet may sit off the ground: the body is a sphere,
/// which on a slope of up to the walker's 45 degrees touches the ground
/// uphill of the point under its middle, lifting the feet by at most
/// radius times (1 / cos 45 - 1), about 0.21 m.
const OFF_GROUND: f32 = 0.21;

fn crop() -> ValleyCrop {
    ValleyCrop::read(std::path::Path::new(FIXTURE)).expect("valley crop")
}

fn selection() -> NavValley {
    crop().selection().expect("navigation selection")
}

/// Twenty animals in the stand east of the log, bound for the bank: the
/// log falls across their way as they set off.
fn log_plan() -> HerdPlan {
    HerdPlan {
        count: 20,
        start: [14.0, 2.0],
        start_reach: 4.5,
        log_near: Some(2.0),
        set_off: 30,
        ..HerdPlan::crossing()
    }
}

/// Twenty animals between the log and the bank, bound for the bank.
fn bank_plan() -> HerdPlan {
    HerdPlan {
        count: 20,
        start: [2.0, 1.0],
        start_reach: 4.5,
        log_near: None,
        set_off: 30,
        ..HerdPlan::crossing()
    }
}

/// Twenty birds circling the stand.
fn flock_plan() -> FlockPlan {
    FlockPlan {
        count: 20,
        ..FlockPlan::circling()
    }
}

fn real(value: Number) -> f32 {
    f32::from_bits(value.to_bits())
}

/// How far a member's body, a sphere resting on its feet, reaches into a
/// box: zero or less when it stays clear.
fn reach_into(solid: &SolidBox, foot: Vector3, radius: f32) -> f32 {
    let lift = radius + 1.0 / 64.0;
    let middle = [real(foot.x), real(foot.y) + lift, real(foot.z)];
    let centre = [
        real(solid.center.x),
        real(solid.center.y),
        real(solid.center.z),
    ];
    let local = [
        middle[0] - centre[0],
        middle[1] - centre[1],
        middle[2] - centre[2],
    ];
    let mut outside = 0.0_f32;
    for edge in solid.half_edges {
        let e = [real(edge.x), real(edge.y), real(edge.z)];
        let half = (e[0] * e[0] + e[1] * e[1] + e[2] * e[2]).sqrt();
        let along = (local[0] * e[0] + local[1] * e[1] + local[2] * e[2]) / half;
        let beyond = (along.abs() - half).max(0.0);
        outside += beyond * beyond;
    }
    radius - outside.sqrt()
}

/// What a run showed, tick by tick.
#[derive(Default)]
struct Witness {
    worst_pair: f32,
    worst_solid: f32,
    worst_log: f32,
    off_mesh: Vec<(u64, usize)>,
    corners_followed: u64,
    corners_other: u64,
    edges_read: u64,
    edge_questions: u64,
    off_ground: f32,
}

impl Witness {
    fn new() -> Self {
        Self {
            worst_pair: f32::NEG_INFINITY,
            worst_solid: f32::NEG_INFINITY,
            worst_log: f32::NEG_INFINITY,
            ..Self::default()
        }
    }

    /// Every member of the herd after a tick.
    fn see(&mut self, tick: u64, valley: &NavValley, herd: &Herd) {
        let radius = real(herd.radius());
        let animals = herd.animals();
        let fixed = valley.fixed(herd.gate_closed());
        for (i, a) in animals.iter().enumerate() {
            if herd.mesh().nearest_point(a.foot).is_none() {
                self.off_mesh.push((tick, i));
            }
            for b in &animals[i + 1..] {
                self.worst_pair = self
                    .worst_pair
                    .max(2.0 * radius - real(across(a.foot, b.foot)));
            }
            for solid in valley.boulders().iter().chain(valley.posts()) {
                self.worst_solid = self.worst_solid.max(reach_into(solid, a.foot, radius));
            }
            if herd.gate_closed() {
                self.worst_log = self
                    .worst_log
                    .max(reach_into(&valley.gate(), a.foot, radius));
            }
            // The movement rule's kinematic move keeps a body's feet on the ground.
            let ground = fixed
                .ground_height(a.foot.x, a.foot.z, 1)
                .expect("inside the crop")
                .expect("over ground");
            self.off_ground = self.off_ground.max((real(a.foot.y) - real(ground)).abs());
            // The route term steers to the corner the route gave, and to nothing else.
            match (herd.mesh().next_step(a.id), a.steered_to) {
                (Some(Next::Corner { at, .. }), Some(to)) if at == to => self.corners_followed += 1,
                (Some(Next::Corner { .. }), _) => self.corners_other += 1,
                _ => {}
            }
        }
        let counts = herd.counts();
        self.edges_read += counts.edges_read;
        self.edge_questions += counts.edge_questions;
    }

    /// No member left the mesh, overlapped another or a solid beyond the
    /// tolerance, or left the ground, and each walked to its route's corner.
    fn hold(&self) {
        assert!(
            self.off_mesh.is_empty(),
            "off the mesh: {:?}",
            &self.off_mesh[..self.off_mesh.len().min(8)]
        );
        assert!(
            self.worst_pair <= TOLERANCE,
            "two members overlap by {}",
            self.worst_pair
        );
        assert!(
            self.worst_solid <= TOLERANCE,
            "a member reaches {} into a boulder or post",
            self.worst_solid
        );
        assert!(
            self.worst_log <= TOLERANCE,
            "a member reaches {} into the fallen log",
            self.worst_log
        );
        assert!(
            self.off_ground <= OFF_GROUND,
            "a member's feet {} off the ground",
            self.off_ground
        );
        assert!(
            self.corners_followed > 1_000 && self.corners_other == 0,
            "{} corners followed, {} not",
            self.corners_followed,
            self.corners_other
        );
        assert!(
            self.edges_read > 0 && self.edge_questions > 0,
            "avoidance read no edges"
        );
    }
}

/// The herd's bodies are the radius the mesh was built for.
fn same_radius(herd: &Herd) {
    assert_eq!(herd.radius(), herd.mesh().agent().radius);
    assert_eq!(herd.radius(), walker().radius);
}

#[test]
fn the_herd_goes_round_when_the_falling_log_makes_its_paths_stale() {
    let valley = selection();
    let plan = log_plan();
    let mut herd = Herd::new(&valley, plan);
    same_radius(&herd);
    let log_west = real(valley.gate().bounds().0.x);
    let mut w = Witness::new();
    let mut round = None;
    for tick in 1..=1_500 {
        herd.tick(&valley, &mut |_| {});
        w.see(tick, &valley, &herd);
        if herd.gate_closed() && herd.animals().iter().all(|a| real(a.foot.x) < log_west) {
            round = Some(tick);
            break;
        }
    }
    let counts = herd.counts();
    let fell = counts.log_fell.expect("the log fell on the way");
    assert!(
        fell > plan.set_off,
        "the log fell after the herd set off, at {fell}"
    );
    assert!(
        counts.stale_after_log >= u64::from(plan.count) / 2,
        "{} routes' paths went stale when the log fell and were searched again",
        counts.stale_after_log
    );
    assert!(
        round.is_some(),
        "the herd went round the fallen log to its west side"
    );
    w.hold();
}

#[test]
fn the_herd_crosses_on_routes_to_the_bank_and_stands_spread_along_it() {
    crosses_to_the_bank_and_stands_spread_along_it(bank_plan().seed);
}

/// The same leg on another seed, so a rule that served one arrangement of
/// the herd alone shows here.
#[test]
fn another_seeds_herd_crosses_to_the_bank_and_stands_spread_along_it() {
    crosses_to_the_bank_and_stands_spread_along_it(3);
}

/// The bank leg on `seed`: the herd passes the bank boulders without packing
/// into a knot, every member stands at its place on the bank, few stand short
/// of it, and the herd spreads along the water.
fn crosses_to_the_bank_and_stands_spread_along_it(seed: u64) {
    let valley = selection();
    let plan = HerdPlan {
        seed,
        ..bank_plan()
    };
    let mut herd = Herd::new(&valley, plan);
    same_radius(&herd);
    assert!(
        herd.places() >= herd.animals().len(),
        "a place on the bank for each member"
    );
    let mut w = Witness::new();
    let (mut settled, mut run, mut longest) = (None, 0_u32, 0_u32);
    for tick in 1..=2_100 {
        herd.tick(&valley, &mut |_| {});
        w.see(tick, &valley, &herd);
        // A knot: seven or more walking members within 2 m of one of them.
        let walking: Vec<Vector3> = herd
            .animals()
            .iter()
            .filter(|a| !a.standing)
            .map(|a| a.foot)
            .collect();
        let most = walking
            .iter()
            .map(|&p| {
                walking
                    .iter()
                    .filter(|&&q| across(p, q) <= Number::from_i32(2))
                    .count()
            })
            .max()
            .unwrap_or(0);
        run = if most >= 7 { run + 1 } else { 0 };
        longest = longest.max(run);
        if herd.settled() {
            settled = Some(tick);
            break;
        }
    }
    assert!(
        settled.is_some(),
        "seed {seed}: every member stands within 2100 ticks"
    );
    assert!(
        longest < 60,
        "seed {seed}: a knot of seven walkers held {longest} ticks"
    );
    // Each stands at its own place: reached, or the nearest the herd let it
    // come, which then is its place; and few stand short of where they set
    // off for.
    for a in herd.animals() {
        let place = a.place.expect("a member on the bank holds a place");
        let off = across(a.foot, place);
        assert!(
            off <= Number::literal(2.0),
            "{:?} stands {} from its place",
            a.id,
            real(off)
        );
    }
    let short = herd.counts().stood_short;
    assert!(
        short * 4 <= u64::try_from(herd.animals().len()).expect("a small herd"),
        "{short} of {} members stood short",
        herd.animals().len()
    );
    // Each stands on the bank, water-side of the bank boulders: within the
    // bank's extent along the water and inland, and the two metres round it
    // where a member takes its place on the bank.
    let [half, depth] = plan.bank;
    let inland = Vector3::new(
        Number::literal(plan.inland[0]),
        Number::ZERO,
        Number::literal(plan.inland[1]),
    );
    let mut along = Vec::new();
    for a in herd.animals() {
        let off = a.foot - herd.goal();
        let (way, deep) = (
            off.dot(Vector3::new(-inland.z, Number::ZERO, inland.x)),
            off.dot(inland),
        );
        assert!(
            real(way).abs() <= half + 2.0 && real(deep) <= depth + 2.0,
            "seed {seed}: {:?} stands {} along the bank and {} inland",
            a.id,
            real(way),
            real(deep)
        );
        along.push(real(a.foot.z));
    }
    // Spread along the bank, not bunched: the members' places span metres of it.
    along.sort_by(f32::total_cmp);
    assert!(
        along[along.len() - 1] - along[0] > 10.0,
        "the herd stands spread along the bank: {along:?}"
    );
    w.hold();
}

#[test]
fn the_flock_keeps_above_the_ground_and_the_canopy_over_the_stand() {
    let valley = selection();
    let plan = flock_plan();
    let mut flock = Flock::new(&valley, plan);
    assert!(flock.birds().len() >= 20);
    let fixed = valley.fixed(false);
    let mut low = Vec::new();
    let mut guarded = 0;
    // One circuit of the stand: 16 s at 60 ticks a second.
    let ticks = 16 * 60;
    assert_eq!(plan.period, 16.0);
    for tick in 1..=ticks {
        flock.tick(fixed);
        guarded += flock.counts().guarded;
        // One body: every bird within 30 m of the flock's middle, which
        // stays within 10 m of the circuit.
        let birds = flock.birds();
        let middle = birds.iter().fold(Vector3::ZERO, |sum, b| {
            sum + Vector3::new(b.position.x, Number::ZERO, b.position.z)
        }) / Number::from_i32(i32::try_from(birds.len()).expect("a small flock"));
        let off = middle
            - Vector3::new(
                Number::literal(plan.centre[0]),
                Number::ZERO,
                Number::literal(plan.centre[1]),
            );
        assert!(
            off.length() < Number::literal(plan.radius + 10.0),
            "the flock left its circuit at tick {tick}"
        );
        assert!(
            birds.iter().all(|b| {
                (Vector3::new(b.position.x, Number::ZERO, b.position.z) - middle).length()
                    < Number::literal(30.0)
            }),
            "a bird left the flock at tick {tick}"
        );
        for (i, bird) in flock.birds().iter().enumerate() {
            // The floor is the ground, or the canopy's top over the stand.
            let floor = flock.floor_at(fixed, bird.position.x, bird.position.z);
            if bird.position.y <= floor {
                low.push((tick, i));
            }
        }
    }
    assert!(
        low.is_empty(),
        "birds below the ground or canopy: {:?}",
        &low[..low.len().min(8)]
    );
    // The floor guard is a backstop, not how the flock keeps its height.
    let bird_ticks = ticks * flock.birds().len() as u64;
    assert!(
        guarded * 100 < bird_ticks,
        "the floor guard lifted {guarded} of {bird_ticks} bird-ticks"
    );
}

#[test]
fn avoidance_reads_navigation_boundary_edges_as_boundary_edges() {
    let valley = selection();
    let herd = Herd::new(&valley, log_plan());
    let mut heights: Vec<(u64, Number)> = herd
        .animals()
        .iter()
        .map(|a| {
            (
                (u64::from(a.foot.x.to_bits()) << 32) | u64::from(a.foot.z.to_bits()),
                a.foot.y,
            )
        })
        .collect();
    heights.sort_by_key(|&(k, _)| k);
    let source = NavEdges::new(herd.mesh(), &heights);
    assert_eq!(source.kind(), EdgeKind::Boundary);
    let mut total = 0;
    for a in herd.animals() {
        let reach = Number::from_i32(3);
        let mut given = Vec::new();
        source.edges_near(
            Vector {
                x: a.foot.x,
                y: a.foot.z,
            },
            reach,
            &mut given,
        );
        let mut asked = Vec::new();
        herd.mesh().boundary_edges(a.foot, reach, &mut asked);
        assert_eq!(given.len(), asked.len());
        for (edge, [p, q]) in given.iter().zip(&asked) {
            assert_eq!(
                (edge.a.x, edge.a.y, edge.b.x, edge.b.y),
                (p.x, p.z, q.x, q.z)
            );
        }
        total += given.len();
    }
    assert!(
        total > 0,
        "the stand's posts give edges where the herd starts"
    );
}

/// Ticks the digest runs compare: past the log's fall and the searches it makes.
const DIGEST_TICKS: u64 = 400;

#[test]
fn two_runs_give_the_same_digest_on_every_tick() {
    let valley = selection();
    let run = || {
        let mut wildlife = Wildlife::new(&valley, log_plan(), flock_plan());
        (0..DIGEST_TICKS)
            .map(|_| {
                wildlife.tick(&valley);
                wildlife.digest()
            })
            .collect::<Vec<u64>>()
    };
    let (first, second) = (run(), run());
    let differs = first.iter().zip(&second).position(|(a, b)| a != b);
    assert_eq!(differs, None, "the runs part at tick {differs:?}");
}

/// The wildlife selection holds no path of its own: every path it walks is a route's.
#[test]
fn the_selection_follows_no_path_in_code_of_its_own() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/src/wildlife");
    for name in ["herd.rs", "flock.rs", "drive.rs"] {
        let text = std::fs::read_to_string(format!("{folder}/{name}")).expect("source");
        for held in ["NavPath", "long_path", ".path(", "path_with", "corners"] {
            assert!(
                !text.contains(held),
                "{name} holds or asks for a path: {held}"
            );
        }
    }
}

fn collision_digest(valley: &ForestValley) -> String {
    let level = valley.collision();
    let mut hash = Sha256::new();
    hash.update((level.pieces().len() as u64).to_le_bytes());
    for piece in level.pieces() {
        let (min, max) = piece.world_bounds();
        for v in [min, max] {
            for c in [v.x, v.y, v.z] {
                hash.update(c.to_bits().to_le_bytes());
            }
        }
    }
    for x in (-48..=64).step_by(4) {
        for z in (-40..=48).step_by(4) {
            let h = valley.ground_height(x as f32, z as f32).expect("height");
            hash.update(h.map_or(u32::MAX, f32::to_bits).to_le_bytes());
        }
    }
    format!("{:x}", hash.finalize())
}

fn open_valley(ground: &[u8]) -> ForestValley {
    let manifest = serde_json::json!({
        "schema": 1,
        "ground_sha256": format!("{:x}", Sha256::digest(ground)),
        "cooked_root": "0".repeat(64),
        "cooked_epoch": 1,
        "cooked_generation": 1,
        "landmarks": {},
        "tiles": [{
            "texture": "stone-00-00",
            "min": [-48.0, 0.0, -40.0],
            "max": [64.0, 60.0, 48.0],
            "lods": [{"mesh": "ground-00-00-1", "error_m": 0.0}]
        }],
        "routes": {
            "open-bank": [{"position_m": [0.0, 20.0, 0.0], "target_m": [1.0, 10.0, 1.0]}]
        }
    })
    .to_string();
    ForestValley::open(&manifest, ground).expect("cropped valley")
}

#[test]
fn the_valley_collision_is_the_same_with_the_wildlife_selection_on_and_off() {
    let crop = crop();
    let before = collision_digest(&open_valley(&crop.ground));
    let on = open_valley(&crop.ground);
    let valley = NavValley::assemble(
        on.ground_piece(),
        &crop.boulders,
        Some(&crop.depths),
        &walker(),
    )
    .expect("navigation selection");
    let mut wildlife = Wildlife::new(&valley, log_plan(), flock_plan());
    for _ in 0..120 {
        wildlife.tick(&valley);
    }
    assert_eq!(on.collision().pieces().len(), 1);
    assert_eq!(collision_digest(&on), before);
}

/// NPC WP4.8's guard: twenty animals that stand along the bank take turns at
/// its three drinking spots and twenty birds at the stand's perches, with
/// never two animals at one spot and no animal moved while it drinks.
#[test]
fn the_herd_takes_turns_at_the_drinking_spots_and_the_flock_at_the_perches() {
    let valley = selection();
    let plan = HerdPlan {
        drinking: HerdPlan::drinking().drinking,
        ..bank_plan()
    };
    let mut wildlife = Wildlife::with_turns(&valley, plan, flock_plan());
    let spots = wildlife.herd().drinking_spots().to_vec();
    assert_eq!(spots.len(), 3);
    let mut last_drink = [None; 3];
    let mut changed_hands = [false; 3];
    let been = |needs: &mut dyn Iterator<Item = Need>| needs.filter(|need| need.turns > 0).count();
    // A minute and a quarter at most, and no longer than it takes to see every turn.
    for tick in 0..4_500 {
        wildlife.tick(&valley);
        for (k, spot) in spots.iter().enumerate() {
            if let Some(drinker) = wildlife
                .herd()
                .animals()
                .iter()
                .position(|a| a.standing && a.errand.is_some_and(|e| e.at == spot.at))
            {
                if let Some((previous, end)) = last_drink[k]
                    && previous != drinker
                {
                    // In this busy fixture the next deer has time to walk
                    // up while the first drinks. Allow ten seconds to swap.
                    assert!(tick - end <= 600, "spot {k} idle from {end} to {tick}");
                    changed_hands[k] = true;
                }
                last_drink[k] = Some((drinker, tick));
            }
        }
        let turns = wildlife.turns().expect("turns");
        if changed_hands == [true; 3]
            && been(&mut turns.thirst()) > spots.len()
            && been(&mut turns.tiredness()) >= 12
        {
            break;
        }
    }
    let turns = wildlife.turns().expect("turns");
    let counts = turns.counts();
    assert_eq!(counts.crowded, 0, "ticks with two animals at a spot");
    assert_eq!(counts.pushed, 0, "moves of an animal while it drank");
    assert_eq!(changed_hands, [true; 3], "each spot changed hands");
    let drank = been(&mut turns.thirst());
    let perched = been(&mut turns.tiredness());
    assert!(drank > spots.len(), "{drank} of 20 animals drank");
    assert!(perched >= 12, "{perched} of 20 birds perched");
}
