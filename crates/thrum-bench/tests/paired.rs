//! Paired timing's arithmetic, on made-up frame times and on the light lab's retained tables.

use std::collections::BTreeMap;

use serde::Deserialize;
use thrum_bench::paired::{
    Answer, FEWEST_PAIRS, Finding, Frame, Launch, PairedError, Turns, compare,
};

fn frame(number: usize, gpu_ms: f64, cpu_ms: f64) -> Frame {
    Frame {
        frame: u32::try_from(number).expect("small"),
        pose: vec![1.0, 2.0, 3.0, 0.1, 0.2],
        output: [2560, 1440],
        drawn: [1280, 720],
        gpu_ms,
        cpu_ms,
        draw_calls: BTreeMap::new(),
    }
}

fn turns(names: [&str; 2], pairs: &[[f64; 2]]) -> Turns {
    let side = |side: usize| {
        let times = pairs.iter().enumerate();
        times
            .map(|(number, pair)| frame(number, pair[side], pair[side] / 10.0))
            .collect()
    };
    Turns {
        versions: names.map(str::to_owned),
        launches: vec![Launch {
            frames: [side(0), side(1)],
        }],
    }
}

/// Values spread evenly over -1 to 1 in a scrambled order, the same for every caller.
fn wobble(index: u32) -> f64 {
    f64::from(index * 37 % 101) / 50.0 - 1.0
}

/// A version against another that takes `gap` longer, on a machine whose load swings by 20 ms.
fn loaded(names: [&str; 2], gap: f64, noise: f64) -> Turns {
    let pairs: Vec<_> = (0..202)
        .map(|i| {
            let load = 10.0 * (1.0 + (f64::from(i) / 30.0).sin());
            [20.0 + load, 20.0 + load + gap + noise * wobble(i)]
        })
        .collect();
    turns(names, &pairs)
}

fn swapped(turns: &Turns) -> Turns {
    let mut turns = turns.clone();
    turns.versions.reverse();
    for launch in &mut turns.launches {
        launch.frames.reverse();
    }
    turns
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1.0e-9, "{a} is not {b}");
}

#[test]
fn the_gap_is_the_median_paired_difference_and_not_the_difference_of_medians() {
    // Differences 1, 1, -4 in turn: their median is 1. The own medians are 10 and 11, then 10 and
    // 10 once every third pair is much slower in both.
    let pairs: Vec<_> = (0..60)
        .map(|i| [[10.0, 11.0], [30.0, 31.0], [9.0, 5.0]][i % 3])
        .collect();
    let gap = turns(["a", "b"], &pairs).gap().expect("gap");
    close(gap.interval.median, 1.0);
    close(gap.own[0].gpu_ms, 10.0);
    close(gap.own[1].gpu_ms, 11.0);
    close(gap.own[0].cpu_ms, 1.0);
    close(gap.own[1].cpu_ms, 1.1);
    assert_eq!(gap.pairs, 60);
    let equal = turns(["a", "b"], &[[10.0, 10.5]; 40]).gap().expect("gap");
    let interval = equal.interval;
    for end in [interval.low, interval.median, interval.high] {
        close(end, 0.5);
    }
}

#[test]
fn the_interval_covers_the_true_median_about_nineteen_times_in_twenty() {
    // Independent draws from a skewed distribution whose median is zero.
    let mut state = 7_u64;
    let mut unit = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        f64::from(u32::try_from(state >> 33).expect("31 bits")) / f64::from(1_u32 << 31)
    };
    let covered = (0..200)
        .filter(|_| {
            let pairs: Vec<_> = (0..150)
                .map(|_| {
                    let u = unit();
                    let skewed = if u < 0.5 {
                        2.0 * u - 1.0
                    } else {
                        6.0 * (u - 0.5)
                    };
                    [20.0, 20.0 + skewed]
                })
                .collect();
            let interval = turns(["a", "b"], &pairs).gap().expect("gap").interval;
            interval.low <= 0.0 && 0.0 <= interval.high
        })
        .count();
    assert!((178..=199).contains(&covered), "{covered} of 200");
}

#[test]
fn stretches_of_load_widen_the_interval() {
    // The same differences, once scattered and once gathered into two halves.
    let scattered: Vec<_> = (0..200)
        .map(|i| [20.0, if i % 2 == 0 { 21.0 } else { 19.0 } + wobble(i)])
        .collect();
    let mut gathered = scattered.clone();
    gathered.sort_by(|a, b| a[1].total_cmp(&b[1]));
    let width = |pairs: &[[f64; 2]]| {
        let interval = turns(["a", "b"], pairs).gap().expect("gap").interval;
        interval.high - interval.low
    };
    assert!(width(&gathered) > 1.5 * width(&scattered));
}

#[test]
fn a_run_resolves_the_far_end_of_the_copys_interval() {
    let copy = loaded(["a", "a (copy)"], -0.3, 0.4);
    let found = compare(&loaded(["a", "b"], 2.0, 0.4), &copy).expect("finding");
    let interval = found.copy.interval;
    assert!(interval.low < -0.3 && interval.high > -0.3 && interval.high < 0.0);
    close(found.resolves_ms, -interval.low);
}

#[test]
fn only_a_whole_interval_beyond_what_the_run_resolves_is_an_answer() {
    let copy = loaded(["a", "a (copy)"], 0.0, 1.5);
    let answer =
        |gap: f64| -> Finding { compare(&loaded(["a", "b"], gap, 1.5), &copy).expect("finding") };
    assert_eq!(answer(3.0).answer, Answer::Slower);
    assert_eq!(answer(-3.0).answer, Answer::Faster);
    // Two copies are neither equal nor a win: the run says what it could resolve.
    let same = answer(0.0);
    assert_eq!(same.answer, Answer::CannotTell);
    assert!(same.resolves_ms > 0.0);
    // The interval clears zero, but not what the run can resolve.
    let near = answer(1.5 * same.resolves_ms);
    assert!(near.gap.interval.low > 0.0 && near.gap.interval.low < near.resolves_ms);
    assert_eq!(near.answer, Answer::CannotTell);
}

#[test]
fn swapping_the_versions_swaps_the_answer() {
    let copy = loaded(["a", "a (copy)"], 0.1, 0.8);
    for gap in [-4.0, -0.2, 0.0, 0.3, 4.0] {
        let turns = loaded(["a", "b"], gap, 0.8);
        let forward = compare(&turns, &copy).expect("forward");
        let back = compare(&swapped(&turns), &copy).expect("back");
        let expected = match forward.answer {
            Answer::Faster => Answer::Slower,
            Answer::Slower => Answer::Faster,
            Answer::CannotTell => Answer::CannotTell,
        };
        assert_eq!(back.answer, expected);
        close(back.gap.interval.median, -forward.gap.interval.median);
        close(back.gap.interval.low, -forward.gap.interval.high);
        close(back.gap.interval.high, -forward.gap.interval.low);
        assert_eq!(back.gap.own[0], forward.gap.own[1]);
    }
}

#[derive(Deserialize)]
struct Table {
    #[serde(rename = "table")]
    name: String,
    gpu_ms: Vec<[f64; 2]>,
    cpu_ms: Vec<[f64; 2]>,
}

/// The lab's pairs from `CLOUDS`' `crossing-light/lab/pairs`, after its first simulated second.
fn lab(name: &str) -> Turns {
    let tables: Vec<Table> =
        serde_json::from_str(include_str!("fixtures/lab-pairs.json")).expect("tables");
    let table = tables
        .into_iter()
        .find(|table| table.name == name)
        .expect("a retained table");
    let mut lab = turns(["first", "second"], &table.gpu_ms);
    for (side, frames) in lab.launches[0].frames.iter_mut().enumerate() {
        for (frame, cpu) in frames.iter_mut().zip(&table.cpu_ms) {
            frame.cpu_ms = cpu[side];
        }
    }
    lab
}

#[test]
fn the_labs_tables_give_the_labs_conclusions() {
    let answer =
        |versions: &str, copy: &str| compare(&lab(versions), &lab(copy)).expect("finding").answer;
    assert_eq!(answer("dawn bound", "dawn copy"), Answer::Faster);
    // The bound is the first version here, so the unbounded second one is slower.
    assert_eq!(answer("dawn bound swapped", "dawn copy"), Answer::Slower);
    assert_eq!(
        answer("dawn bound, repeat", "dawn copy, repeat"),
        Answer::Faster
    );
    assert_eq!(
        answer("dawn bound swapped, repeat", "dawn copy, repeat"),
        Answer::Slower
    );
    assert_eq!(answer("dawn shadow bypass", "dawn copy"), Answer::Faster);
    assert_eq!(
        answer("crossing shadow bypass", "crossing copy"),
        Answer::Faster
    );
    assert_eq!(
        answer("crossing bound", "crossing copy"),
        Answer::CannotTell
    );
    assert_eq!(
        answer("crossing bound swapped", "crossing copy"),
        Answer::CannotTell
    );
    // The lab's own figure for the first of them.
    let gap = lab("dawn bound").gap().expect("gap").interval.median;
    assert!((gap + 2.539).abs() < 0.001, "{gap}");
}

#[test]
fn versions_that_drew_different_frames_are_refused_by_name() {
    let good = loaded(["main", "mine"], 0.0, 0.5);
    let refusal = |change: fn(&mut Launch)| {
        let mut bad = good.clone();
        change(&mut bad.launches[0]);
        let refused = compare(&bad, &good).expect_err("refused");
        // The copy's frames are held to the same rules.
        assert_eq!(compare(&good, &bad).expect_err("refused"), refused);
        let text = refused.to_string();
        assert!(text.contains("`main`") && text.contains("`mine`"), "{text}");
        refused
    };
    let count = refusal(|launch| drop(launch.frames[1].pop()));
    assert!(matches!(
        count,
        PairedError::FrameCount {
            frames: [202, 201],
            ..
        }
    ));
    assert!(count.to_string().contains("different number of frames"));
    let pose = refusal(|launch| launch.frames[1][7].pose[0] += 0.01);
    assert!(matches!(pose, PairedError::Pose { frame: 7, .. }));
    assert!(pose.to_string().contains("different pose"));
    for change in [
        |launch: &mut Launch| launch.frames[1][9].drawn = [1715, 965],
        |launch: &mut Launch| launch.frames[1][9].output = [1280, 720],
    ] {
        let size = refusal(change);
        assert!(matches!(size, PairedError::Size { frame: 9, .. }));
        assert!(size.to_string().contains("different size"));
    }
    let number = refusal(|launch| launch.frames[1][3].frame = 4);
    assert!(matches!(
        number,
        PairedError::FrameNumber { frames: [3, 4], .. }
    ));

    let mut untimed = good.clone();
    untimed.launches[0].frames[1][5].gpu_ms = 0.0;
    assert!(matches!(
        untimed.gap(),
        Err(PairedError::Time { frame: 5, .. })
    ));
    let few = turns(["a", "b"], &vec![[1.0, 1.0]; FEWEST_PAIRS - 1]);
    assert!(matches!(few.gap(), Err(PairedError::TooFewPairs { .. })));
}

#[test]
fn different_draw_calls_are_not_refused() {
    let mut fewer = loaded(["a", "b"], -4.0, 0.5);
    for (side, calls) in [900_u64, 120].into_iter().enumerate() {
        for frame in &mut fewer.launches[0].frames[side] {
            frame.draw_calls.insert("main".to_owned(), calls);
        }
    }
    let copy = loaded(["a", "a (copy)"], 0.0, 0.5);
    assert_eq!(
        compare(&fewer, &copy).expect("finding").answer,
        Answer::Faster
    );
}
