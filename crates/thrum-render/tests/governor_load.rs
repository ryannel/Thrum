//! What the governor gives up under a forced load on each thing that can hold a picture up: the
//! graphics chip, the thread that draws, the world's rules and the display itself.
//!
//! The unevenness of the frames is real. [`STREET`] was recorded on an M3 Max on 24 December 2026,
//! in microseconds of the graphics chip and of the thread that draws, from the street of
//! `examples/lamplight` at 2304 by 1490, while twelve other builds shared the Mac. Each test scales
//! those frames to the load it forces and shows them on a display that works like a real one: a
//! picture that is not ready waits for a later refresh.

use std::time::Duration;
use thrum_render::{
    governor::{
        DisplayRecord, FrameCost, GivesWay, Governor, Limit, Order, QualityState, ThermalState,
        TimingSource,
    },
    synthetic::RenderScale,
};

const STREET: [[u32; 2]; 40] = [
    [22551, 1423],
    [23128, 1407],
    [22498, 1425],
    [23179, 1463],
    [22459, 1372],
    [23310, 1368],
    [22557, 1413],
    [23235, 1391],
    [23415, 1554],
    [23425, 1576],
    [22759, 1319],
    [22050, 1293],
    [22851, 1615],
    [23376, 1826],
    [23325, 1517],
    [22933, 1451],
    [22400, 1376],
    [22736, 1361],
    [23536, 1492],
    [22421, 1275],
    [23157, 1251],
    [22471, 1325],
    [23372, 1265],
    [23045, 1460],
    [23200, 1496],
    [22787, 1580],
    [22589, 1499],
    [23086, 1463],
    [23135, 1456],
    [22811, 1415],
    [23201, 1512],
    [22467, 1308],
    [21935, 1302],
    [22949, 1449],
    [23047, 1550],
    [23371, 1453],
    [22685, 1436],
    [23142, 1457],
    [22195, 1433],
    [22609, 1349],
];

/// A load, in milliseconds of a picture at full size and quality.
#[derive(Clone, Copy)]
struct Load {
    /// The graphics chip's time whatever the picture's size.
    fixed: f64,
    /// Its time that grows with the number of pixels.
    pixels: f64,
    pictures: f64,
    rules: f64,
}

/// Something light enough to change nothing.
const LIGHT: Load = Load {
    fixed: 1.5,
    pixels: 3.0,
    pictures: 1.5,
    rules: 0.5,
};

struct Machine {
    policy: Governor,
    refresh: Duration,
    now: Duration,
    frame: usize,
    /// Refreshes at which no new picture was ready.
    late: u64,
    /// Who measures the graphics chip.
    source: TimingSource,
    /// Whether the frames are as uneven as the recorded ones.
    uneven: bool,
    /// Whether the rules run at every refresh, and not once a picture.
    quick_rules: bool,
}

impl Machine {
    fn new(hertz: u32, order: Order) -> Self {
        let refresh = Duration::from_secs(1) / hertz;
        let display = DisplayRecord {
            interval: refresh,
            thermal: ThermalState::Nominal,
        };
        Self {
            policy: Governor::new(RenderScale::Native, display).with_order(order, &GivesWay::ALL),
            refresh,
            now: Duration::ZERO,
            frame: 0,
            late: 0,
            source: TimingSource::Gpu,
            uneven: true,
            quick_rules: false,
        }
    }

    /// Draw and show one picture, and give the quality of the next.
    fn picture(&mut self, load: Load) -> QualityState {
        let mean = |at: usize| {
            STREET.iter().map(|row| f64::from(row[at])).sum::<f64>() / STREET.len() as f64
        };
        let state = self.policy.state();
        let row = STREET[self.frame % STREET.len()];
        let [chip, thread] = [0, 1].map(|at| {
            if self.uneven {
                f64::from(row[at]) / mean(at)
            } else {
                1.0
            }
        });
        let ms = |time: f64| Duration::from_secs_f64(time / 1e3);
        let share = (f64::from(state.scale.percent()) / 100.0).powi(2);
        // Each step of another part saves a twentieth of what the pixels cost.
        let steps = GivesWay::ALL
            .into_iter()
            .filter(|part| *part != GivesWay::Size)
            .map(|part| i32::from(state.level(part)))
            .sum();
        let pixels = ms(load.pixels * share * 0.95_f64.powi(steps) * chip);
        let elapsed = ms(load.fixed * chip) + pixels;
        let updates = if self.quick_rules { state.refreshes } else { 1 };
        let world = ms(load.rules * f64::from(updates) * thread);
        let processor = ms(load.pictures * thread) + world;
        // The slower of the two says on which refresh the picture is ready.
        let every = u64::from(state.refreshes);
        let ready = elapsed.max(processor).as_secs_f64() / self.refresh.as_secs_f64();
        let mut taken = every;
        while (taken as f64) < ready {
            taken += every;
        }
        let stayed = self.refresh * u32::try_from(taken).expect("few refreshes");
        let cost = match self.source {
            TimingSource::AnimationFrame => {
                self.policy
                    .animation_frame(stayed, processor, Some(elapsed))
            }
            source => FrameCost {
                elapsed: if source == TimingSource::Gpu {
                    elapsed
                } else {
                    processor
                },
                scale_dependent: if source == TimingSource::Gpu {
                    pixels
                } else {
                    Duration::ZERO
                },
                processor,
                world,
                updates: u32::from(updates),
                source,
            },
        };
        self.frame += 1;
        let mark = self.policy.mark();
        self.policy.observe(
            self.frame as u64,
            mark,
            FrameCost {
                world,
                updates: u32::from(updates),
                ..cost
            },
        );
        self.late += (taken - every) / every;
        // A page has no display ticks to count.
        if self.source != TimingSource::AnimationFrame {
            self.policy
                .observe_missed(mark, (taken - every) / every, true);
        }
        self.now += stayed;
        self.policy.commit(self.now);
        let next = self.policy.state();
        // A display link calls at the slow rate once more on its way back to the fast one.
        if next.refreshes < state.refreshes && self.source != TimingSource::AnimationFrame {
            for interval in [self.refresh * 2, self.refresh] {
                let display = DisplayRecord {
                    interval,
                    thermal: ThermalState::Nominal,
                };
                self.policy.boundary(self.now, display, false);
            }
        }
        next
    }

    /// Run for some seconds, and give the last quality and how often it changed.
    fn run(&mut self, seconds: u64, load: Load) -> (QualityState, usize) {
        let end = self.now + Duration::from_secs(seconds);
        let mut state = self.policy.state();
        let mut changes = 0;
        self.late = 0;
        while self.now < end {
            let next = self.picture(load);
            let what = |state: &QualityState| {
                (state.refreshes, GivesWay::ALL.map(|part| state.level(part)))
            };
            changes += usize::from(what(&next) != what(&state));
            state = next;
        }
        (state, changes)
    }
}

/// The parts that have given way, in the order they stand in.
fn given(state: &QualityState) -> Vec<(GivesWay, u8)> {
    GivesWay::ALL
        .into_iter()
        .map(|part| (part, state.level(part)))
        .filter(|(_, level)| *level > 0)
        .collect()
}

#[test]
fn a_picture_with_room_to_spare_gives_nothing() {
    let mut machine = Machine::new(120, Order::STANDARD);
    let (state, changes) = machine.run(10, LIGHT);
    assert_eq!((changes, machine.late), (0, 0), "{state:?}");
    assert_eq!(state.limit, Limit::Nothing);
}

/// The size gives way first and stops at two thirds of the display. Then the rest follows in
/// order, each part to its end before the next.
#[test]
fn a_load_on_the_graphics_chip_takes_the_size_to_two_thirds_and_then_quality() {
    let mut machine = Machine::new(120, Order::STANDARD);
    let (state, _) = machine.run(
        5,
        Load {
            fixed: 2.0,
            pixels: 8.0,
            ..LIGHT
        },
    );
    assert_eq!(
        given(&state),
        [(GivesWay::Size, state.scale as u8)],
        "{state:?}"
    );
    assert_eq!(state.refreshes, 1);
    machine.run(
        5,
        Load {
            fixed: 2.0,
            pixels: 8.0,
            ..LIGHT
        },
    );
    assert_eq!(machine.late, 0, "the smaller picture is in time: {state:?}");

    let mut reached = Vec::new();
    let mut machine = Machine::new(120, Order::STANDARD);
    while reached.last() != Some(&(GivesWay::Reflections, 2)) {
        let state = machine.picture(Load {
            fixed: 6.0,
            pixels: 20.0,
            ..LIGHT
        });
        assert_eq!(
            state.limit,
            if machine.frame < 3 {
                Limit::Nothing
            } else {
                Limit::Graphics
            }
        );
        assert!(
            state.scale.percent() >= 67,
            "never under two thirds: {state:?}"
        );
        assert!(
            machine.frame < 60,
            "each step takes three pictures: {state:?}"
        );
        if let Some(last) = given(&state)
            .last()
            .filter(|last| reached.last() != Some(last))
        {
            reached.push(*last);
        }
    }
    let rest = GivesWay::ALL[1..]
        .iter()
        .flat_map(|part| [(*part, 1), (*part, 2)]);
    let want: Vec<_> = (1..=3)
        .map(|step| (GivesWay::Size, step))
        .chain(rest)
        .collect();
    assert_eq!(reached, want);
}

/// A slow thread is not helped by a plainer picture, so none is drawn. Nor is the wait for the
/// display counted as work: these frames finish on the refresh after the one they were meant for.
#[test]
fn a_load_on_the_processor_costs_no_quality() {
    for (load, limit) in [
        (
            Load {
                pictures: 11.0,
                ..LIGHT
            },
            Limit::Pictures,
        ),
        (
            Load {
                rules: 11.0,
                ..LIGHT
            },
            Limit::Rules,
        ),
    ] {
        let mut machine = Machine::new(60, Order::STANDARD);
        let (state, changes) = machine.run(5, load);
        assert_eq!((changes, machine.late), (0, 0), "11 ms fit a 60 Hz display");
        assert_eq!(state.limit, Limit::Nothing);

        let heavy = Load {
            pictures: load.pictures * 1.6,
            rules: load.rules * 1.6,
            ..load
        };
        let (state, changes) = machine.run(5, heavy);
        assert_eq!(state.limit, limit, "{state:?}");
        assert_eq!((given(&state), changes), (Vec::new(), 0), "{state:?}");
    }
}

/// The chip gives way only for what it costs beyond the slower thread.
#[test]
fn a_load_on_both_gives_way_until_the_processor_is_the_slower() {
    let mut machine = Machine::new(60, Order::STANDARD);
    let load = Load {
        fixed: 4.0,
        pixels: 24.0,
        pictures: 20.0,
        rules: 0.5,
    };
    let (state, _) = machine.run(5, load);
    assert_eq!(state.limit, Limit::Pictures, "{state:?}");
    let sizes = state.level(GivesWay::Size);
    assert!((1..=3).contains(&sizes), "{state:?}");
    assert_eq!(given(&state), [(GivesWay::Size, sizes)]);
}

/// Where nothing more can give, a fast display shows every second refresh: an even 60 instead of
/// an uneven 80. With a refresh twice as long the quality comes back.
#[test]
fn a_fast_display_that_cannot_be_held_shows_every_second_refresh_evenly() {
    let mut machine = Machine::new(120, Order::STANDARD);
    let heavy = Load {
        fixed: 7.0,
        pixels: 6.0,
        ..LIGHT
    };
    machine.run(20, heavy);
    let (state, _) = machine.run(10, heavy);
    assert_eq!(state.refreshes, 2, "{state:?}");
    assert_eq!(
        given(&state),
        [],
        "13 ms fit 60 pictures a second: {state:?}"
    );
    assert_eq!(machine.late, 0);
    // A slow thread ends there too, and gives no quality on the way.
    let mut machine = Machine::new(120, Order::STANDARD);
    let (state, changes) = machine.run(
        10,
        Load {
            pictures: 10.0,
            ..LIGHT
        },
    );
    assert_eq!(
        (state.refreshes, changes, given(&state)),
        (2, 1, Vec::new())
    );
    assert_eq!(state.limit, Limit::Nothing, "{state:?}");
    // Sixty is not halved.
    let mut machine = Machine::new(60, Order::STANDARD);
    let (state, _) = machine.run(
        10,
        Load {
            pictures: 30.0,
            ..LIGHT
        },
    );
    assert_eq!(state.refreshes, 1);
    // A lighter place brings the fast rate back.
    let mut machine = Machine::new(120, Order::STANDARD);
    machine.run(20, heavy);
    let (state, _) = machine.run(5, LIGHT);
    assert_eq!(
        (state.refreshes, given(&state)),
        (1, Vec::new()),
        "{state:?}"
    );
}

/// Rules and pictures that share a thread, with 7.2 of a refresh's 8.33 ms between them.
const NARROW: Load = Load {
    pictures: 2.2,
    rules: 5.0,
    ..LIGHT
};

/// A game may use up the margin that quality keeps. Only a missed refresh costs it the rate.
#[test]
fn a_picture_that_is_in_time_without_a_margin_keeps_the_fast_rate() {
    let chip = Load {
        fixed: 7.5,
        pixels: 0.0,
        ..LIGHT
    };
    let thread = Load {
        pictures: 7.7,
        ..LIGHT
    };
    for (load, limit) in [
        (NARROW, Limit::Rules),
        (thread, Limit::Pictures),
        (chip, Limit::Graphics),
    ] {
        // The maker gives nothing, so nothing but the rate is left.
        let mut machine = Machine::new(120, Order::new(&[]));
        machine.uneven = false;
        let (state, changes) = machine.run(60, load);
        assert_eq!((state.refreshes, changes, machine.late), (1, 0, 0));
        assert_eq!(state.limit, limit, "it has no margin: {state:?}");
    }
    // One picture in forty is late with the recorded unevenness, which is no reason either.
    let mut machine = Machine::new(120, Order::STANDARD);
    let (state, changes) = machine.run(60, NARROW);
    assert_eq!((state.refreshes, changes), (1, 0), "{state:?}");
    assert!(machine.late < 60 * 120 / 30, "{} late", machine.late);
}

/// Whoever measures the chip, a game that fits its refresh has the fast rate back a second after
/// whatever took it, and keeps it.
#[test]
fn the_fast_rate_comes_back_after_a_hitch_and_after_a_heavy_place() {
    let hitch = Load {
        pictures: 12.0,
        ..LIGHT
    };
    // Late even when every part has given way.
    let heavy = Load {
        fixed: 7.2,
        pixels: 6.0,
        ..LIGHT
    };
    for source in [
        TimingSource::Gpu,
        TimingSource::AnimationFrame,
        TimingSource::RenderCpu,
    ] {
        for load in [LIGHT, NARROW] {
            let mut machine = Machine::new(120, Order::STANDARD);
            machine.source = source;
            machine.uneven = false;
            machine.run(2, load);
            let (state, _) = machine.run(1, hitch);
            assert_eq!(state.refreshes, 2, "{source:?}: {state:?}");
            let (state, _) = machine.run(2, load);
            assert_eq!(state.refreshes, 1, "{source:?}: {state:?}");
            let (state, changes) = machine.run(60, load);
            assert_eq!((state.refreshes, changes, machine.late), (1, 0, 0));
        }
        // Nothing sees a chip that is slow where neither it nor the display's ticks are counted.
        if source != TimingSource::RenderCpu {
            let mut machine = Machine::new(120, Order::STANDARD);
            machine.source = source;
            let (state, _) = machine.run(20, heavy);
            assert_eq!(state.refreshes, 2, "{source:?}: {state:?}");
            let (state, _) = machine.run(20, LIGHT);
            assert_eq!((state.refreshes, given(&state)), (1, Vec::new()));
            machine.run(60, LIGHT);
            assert_eq!(machine.late, 0, "{source:?}");
        }
    }
}

/// Nobody times the chip of such a page, so all that speaks is how long each picture stayed. A chip at
/// the very edge of the refresh makes some of them late and never three in a row, which a player
/// sees as well as he sees a run of them.
#[test]
fn an_untimed_page_gives_way_to_pictures_that_are_late_now_and_then() {
    let mut machine = Machine::new(120, Order::STANDARD);
    machine.source = TimingSource::AnimationFrame;
    let edge = Load {
        fixed: 6.5,
        pixels: 4.0,
        ..LIGHT
    };
    machine.run(20, edge);
    let (state, changes) = machine.run(60, edge);
    // One in six was late before. What is left is too seldom to tell from somebody else's work.
    let pictures = 60 * 120 / u64::from(state.refreshes);
    assert!(
        machine.late * 30 < pictures && changes <= 8,
        "{} of {pictures} pictures late, {changes} changes: {:?}",
        machine.late,
        given(&state)
    );
    // One late picture now and then is somebody else's, and costs nothing.
    let mut machine = Machine::new(120, Order::STANDARD);
    machine.source = TimingSource::AnimationFrame;
    for frame in 0..2_000 {
        let load = if frame % 11 == 0 {
            Load {
                fixed: 9.0,
                ..LIGHT
            }
        } else {
            LIGHT
        };
        let state = machine.picture(load);
        assert_eq!((given(&state), state.refreshes), (Vec::new(), 1));
    }
}

/// Rules that run at every refresh run twice for a picture that stays for two. That is not what they
/// would cost one that stays for one.
#[test]
fn rules_at_every_refresh_do_not_keep_the_slow_rate() {
    for source in [TimingSource::Gpu, TimingSource::AnimationFrame] {
        let mut machine = Machine::new(120, Order::STANDARD);
        machine.source = source;
        machine.quick_rules = true;
        let game = Load {
            pictures: 2.0,
            rules: 4.0,
            ..LIGHT
        };
        let (state, _) = machine.run(1, Load { rules: 9.0, ..game });
        assert_eq!(state.refreshes, 2, "{source:?}: {state:?}");
        let (state, _) = machine.run(3, game);
        assert_eq!(state.refreshes, 1, "{source:?}: {state:?}");
        let (_, changes) = machine.run(60, game);
        assert_eq!((changes, machine.late), (0, 0), "{source:?}");
    }
}

/// At the very edge of the refresh the fast rate is tried less and less often.
#[test]
fn the_rate_does_not_pump_at_the_edge_of_the_refresh() {
    for source in [TimingSource::Gpu, TimingSource::AnimationFrame] {
        for fixed in [8.2, 8.3, 8.4] {
            let mut machine = Machine::new(120, Order::new(&[]));
            machine.source = source;
            let edge = Load {
                fixed,
                pixels: 0.0,
                ..LIGHT
            };
            machine.run(60, edge);
            let (state, changes) = machine.run(240, edge);
            assert!(
                changes <= 10,
                "{source:?}, {fixed} ms: {changes} changes in four minutes, {state:?}"
            );
        }
    }
}

/// A step that fits only when it is given is tried again less and less often.
#[test]
fn quality_does_not_pump_at_the_edge_of_the_budget() {
    let mut machine = Machine::new(120, Order::new(&[GivesWay::Contact]));
    // One step of contact shading makes this fit, by less than the policy can foresee.
    let edge = Load {
        fixed: 1.0,
        pixels: 6.3,
        ..LIGHT
    };
    let (_, first) = machine.run(10, edge);
    let (state, later) = machine.run(60, edge);
    assert!(
        first > 1,
        "the test needs a step that comes back: {state:?}"
    );
    assert!(later <= 6, "{later} changes in a minute: {state:?}");
}

/// The maker's order is the order, and a part it leaves out stays as it is.
#[test]
fn the_maker_says_what_gives_way() {
    let order = Order::new(&[GivesWay::Reflections, GivesWay::Size, GivesWay::Reflections]);
    let mut machine = Machine::new(120, order);
    let mut reached = Vec::new();
    for _ in 0..30 {
        let state = machine.picture(Load {
            fixed: 9.0,
            pixels: 20.0,
            ..LIGHT
        });
        if let Some(part) = given(&state).first().copied()
            && reached.last() != Some(&part)
        {
            reached.push(part);
        }
    }
    let state = machine.policy.state();
    assert_eq!(
        reached,
        [
            (GivesWay::Reflections, 1),
            (GivesWay::Reflections, 2),
            (GivesWay::Size, 1),
            (GivesWay::Size, 2),
            (GivesWay::Size, 3),
        ]
    );
    assert!(machine.policy.spent());
    assert_eq!(state.level(GivesWay::Contact), 0);
}

/// A window shown at two thirds of the display already has no smaller picture to give.
#[test]
fn what_is_shown_small_is_not_drawn_smaller_still() {
    let mut machine = Machine::new(120, Order::STANDARD);
    let heavy = Load {
        fixed: 6.0,
        pixels: 20.0,
        ..LIGHT
    };
    machine.run(1, heavy);
    assert_eq!(machine.policy.state().scale, RenderScale::Percent67);
    machine.policy.shown_at(67);
    assert_eq!(machine.policy.state().scale, RenderScale::Native);
    let (state, _) = machine.run(1, heavy);
    assert_eq!(state.scale, RenderScale::Native, "{state:?}");
    assert!(state.tier > 0);
    machine.policy.shown_at(85);
    let (state, _) = machine.run(3, heavy);
    assert_eq!(
        state.scale,
        RenderScale::Percent85,
        "85% of 85% is over two thirds"
    );
}
