//! A channel cut by a spit beside a separate lake, and an unbounded sea.
#![allow(
    clippy::cast_possible_truncation,
    reason = "bounded test path expressed in grid cells"
)]
use super::super::super::{CELL_METRES, FINE};
use super::WetHollows;
use super::{Arc, Request, Schedule, Window};
use thrum_water_model::{Bed, Body, BodyKind, Chart, Map, Profile, Stage};

fn water(kind: BodyKind, level: f64) -> Body {
    Body {
        name: format!("test {level}"),
        kind,
        level,
        fetch: 100.0,
        stage: Stage {
            min: 0.0,
            max: 0.75,
            value: 0.0,
        },
        gains: [1.0; 4],
    }
}

fn strait() -> Map {
    let bed = (-32..=32)
        .flat_map(|z| {
            (-90..=90).map(move |x| {
                let p = f64::from(x);
                let q = f64::from(z);
                let shore = 0.61 * (q - 6.0) + 0.4 * (p * 0.15).sin();
                let spit = (0.45 * (3.3 - (p + 5.0).abs())).min(0.35 * (q + 7.0));
                let pool = 1.0 + 0.74 * p.hypot(q - 19.0);
                shore.max(spit).min(pool)
            })
        })
        .collect();
    Map::prepare(
        Bed::new([-90.0, -32.0], 1.0, [181, 65], bed).unwrap(),
        vec![
            water(BodyKind::Sea, 0.0),
            water(BodyKind::Basin { seed: [0.0, 19.0] }, 3.0),
        ],
        Profile {
            margin_height: 0.25,
            swash_ratio: 0.7,
        },
    )
    .unwrap()
}

fn deep() -> Map {
    Map::prepare(
        Bed::new([-1.0; 2], 2.0, [2, 2], vec![-1000.0; 4]).unwrap(),
        vec![water(BodyKind::Sea, 0.0)],
        Profile {
            margin_height: 2.0,
            swash_ratio: 0.7,
        },
    )
    .unwrap()
}

fn same(a: &Window, b: &Window) {
    assert_eq!(a.key, b.key);
    assert_eq!(a.depths, b.depths);
    assert_eq!(a.current.map(f32::to_bits), b.current.map(f32::to_bits));
    assert_eq!(a.hollow_regions, b.hollow_regions);
    let compare = |x: &[u8], y: &[u8]| {
        assert_eq!(x.len(), y.len());
        assert!(
            x.eq(y),
            "first differing byte at {:?}",
            x.iter().zip(y).position(|(a, b)| a != b)
        );
    };
    compare(
        bytemuck::cast_slice(&a.cells),
        bytemuck::cast_slice(&b.cells),
    );
    if let Some(ladder) = &a.carriage {
        let other = b.carriage.as_ref().unwrap();
        compare(
            bytemuck::cast_slice(&ladder.rows),
            bytemuck::cast_slice(&other.rows),
        );
    }
}

// Simulate preparation completing as early as possible off the frame
// thread. The other schedule gets only its slice, right up to delivery.
fn finish_now(schedule: &mut Schedule) {
    if let Some(pending) = &mut schedule.pending {
        let countdown = pending.remaining;
        while pending.ready.is_none() {
            pending.advance();
        }
        pending.remaining = countdown;
    }
}

#[derive(Default)]
struct Crossing {
    expected: Option<Window>,
    snapshot: Option<(u32, Map)>,
    previous: Option<[i32; 2]>,
    activated: u32,
}

impl Crossing {
    fn check(&mut self, step: &Schedule, tick: u32, level: usize, uploaded: bool, map: &Map) {
        let origin = step.origin();
        if let Some(old) = self.previous
            && old != origin
        {
            assert!(origin[0].abs_diff(old[0]).max(origin[1].abs_diff(old[1])) >= 8);
            assert!(uploaded);
        }
        self.previous = Some(origin);
        if uploaded {
            self.activated += 1;
            let source = if tick == 0 {
                map
            } else {
                let (begin, snapshot) = self.snapshot.as_ref().unwrap();
                assert!(*begin < tick);
                snapshot
            };
            let request = Request {
                map: source.clone(),
                origin,
                hollows: Arc::default(),
                level,
            };
            let old = self.expected.take().unwrap_or_default();
            let key = old.key;
            let (fresh, _) = request.immediate(old, &Window::default());
            assert_ne!(key, fresh.key);
            self.expected = Some(fresh);
        }
        same(&step.active, self.expected.as_ref().unwrap());
        if step.next.is_some() {
            self.snapshot = Some((tick, map.clone()));
        }
    }
}

fn passage(rising: bool) {
    let mut map = strait();
    let hollows = Arc::new(WetHollows::default());
    let fresh = Request {
        origin: [-128; 2],
        level: 0,
        map: map.clone(),
        hollows: Arc::clone(&hollows),
    };
    let (_, full) = fresh.immediate(Window::default(), &Window::default());
    let levels = || CELL_METRES.map(|_| Schedule::new(false));
    let (mut steps, mut early) = (levels(), levels());
    let mut crossings = CELL_METRES.map(|_| Crossing::default());
    for tick in 0..=600_u32 {
        if rising {
            let at = f64::from(tick) * 0.75 / 600.0;
            map.set_stage(0, at).unwrap();
            map.set_stage(1, at).unwrap();
        }
        let x = 0.25 * f64::from(tick) - 75.0;
        let mut work = 0;
        for (level, m) in CELL_METRES.map(f64::from).into_iter().enumerate() {
            let target = [(x / m).floor() as i32 - 160, -128];
            let motion = [(0.25 / m).round() as i32, 0];
            let step = &mut steps[level];
            let reference = &mut early[level];
            let upload = step.select(&map, &hollows, level, target, motion);
            assert_eq!(
                upload,
                reference.select(&map, &hollows, level, target, motion)
            );
            crossings[level].check(step, tick, level, upload, &map);
            same(&step.active, &reference.active);
            if level != FINE {
                let at = x / m - f64::from(step.origin()[0]);
                assert!(
                    at - 1.6 / m > 32.0 && at + 1.6 / m < 224.0,
                    "{tick} level {level} at {at}"
                );
            }
            step.submit();
            reference.submit();
            finish_now(reference);
            work += step.work;
        }
        if tick > 0 {
            assert!(
                work <= full / 2,
                "tick {tick}: {work} cells, one flood {full}"
            );
        }
    }
    for crossing in crossings {
        assert!(
            (3..=77).contains(&crossing.activated),
            "{} uploads",
            crossing.activated
        );
    }
}

#[test]
fn window_labels_strait_steady() {
    passage(false);
}
#[test]
fn window_labels_strait_rising() {
    passage(true);
}

#[test]
fn window_labels_constant_sea_never_rewrites_the_layer_after_loading() {
    let map = deep();
    let hollows = Arc::default();
    for level in 0..3 {
        let mut labels = Schedule::new(false);
        for x in [0, 7, 9, 16, 207, 800, 4000] {
            assert_eq!(labels.select(&map, &hollows, level, [x, 0], [1, 0]), x == 0);
            labels.submit();
            if x != 0 {
                assert_eq!(labels.work, 0);
            }
            let request = Request {
                origin: labels.origin(),
                map: map.clone(),
                hollows: Arc::default(),
                level,
            };
            same(
                &labels.active,
                &request.immediate(Window::default(), &Window::default()).0,
            );
        }
    }
}

// A full near window charges the maximum search and current sweeps.
// Change the gauge mid-flight: the accepted result is still the field
// requested ten passes ago, including every coefficient of the fit.
#[test]
fn window_labels_full_river_keeps_the_requested_stage_and_deadline() {
    let grid = (-36_i32..=36).flat_map(|z| (-36_i32..=36).map(move |x| (x, z)));
    let bank = |(x, z): (i32, i32)| x.abs().max(z.abs()) == 36;
    let heights = grid
        .clone()
        .map(|p| if bank(p) { 2.0 } else { -2.0 })
        .collect();
    let river = Chart {
        levels: vec![0.0; 73 * 73],
        currents: grid
            .clone()
            .map(|(x, z)| [0.2 + 0.002 * f64::from(z), 0.002 * f64::from(x)])
            .collect(),
        footprint: grid.map(|p| !bank(p)).collect(),
        ends: Vec::new(),
    };
    let mut map = Map::prepare(
        Bed::new([-36.0; 2], 1.0, [73; 2], heights).unwrap(),
        vec![water(BodyKind::Chart(river), 0.0)],
        Profile {
            margin_height: 0.25,
            swash_ratio: 0.7,
        },
    )
    .unwrap();
    let origin = [-128; 2];
    let hollows = Arc::default();
    let mut labels = Schedule::new(true);
    assert!(labels.select(&map, &hollows, 0, origin, [0; 2]));
    labels.submit();
    map.set_stage(0, 0.2).unwrap();
    let exact = |map: &Map| {
        Request {
            origin,
            level: 0,
            map: map.clone(),
            hollows: Arc::clone(&hollows),
        }
        .immediate(Window::new(true), &Window::new(true))
        .0
    };
    let rise = exact(&map);
    for tick in 0..10 {
        assert!(!labels.select(&map, &hollows, 0, origin, [0; 2]));
        assert!(labels.submit() <= super::CELLS);
        if tick == 0 {
            map.set_stage(0, 0.5).unwrap();
        }
    }
    assert!(labels.select(&map, &hollows, 0, origin, [0; 2]));
    same(&labels.active, &rise);
    for _ in 0..9 {
        assert!(labels.submit() <= super::CELLS);
        assert!(!labels.select(&map, &hollows, 0, origin, [0; 2]));
    }
    assert!(labels.submit() <= super::CELLS);
    assert!(labels.select(&map, &hollows, 0, origin, [0; 2]));
    same(&labels.active, &exact(&map));
}
