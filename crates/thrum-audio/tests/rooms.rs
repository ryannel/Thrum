mod fixture;
use crate::support::{audio, close, config, exact, mono, pcm, pull};
use fixture::{Crossing, Door, OPENINGS, SOURCE};
use std::io::Write;
use thrum_audio::{
    Config, EmitterId, Handle, Listener, Mix, Place, Play, RoomConfig, RoomPath, RoomScene,
    VoiceSettings,
};
use thrum_test_support::allocations::count;

fn setup(rooms: Option<RoomConfig>, samples: Vec<i16>) -> (Handle, Mix, EmitterId) {
    let (mut h, m) = audio(Config {
        rooms,
        emitters: 1,
        one_shots: 1,
        ..config()
    });
    let sound = mono(&mut h, samples);
    let id = h
        .start_emitter(
            sound,
            VoiceSettings {
                place: Some(Place {
                    position: SOURCE,
                    radius: 8.,
                }),
                ..VoiceSettings::default()
            },
        )
        .expect("fixture emitter");
    (h, m, id)
}

fn change(h: &mut Handle, id: EmitterId, door: Door) -> RoomPath {
    let scene = Crossing::new(door);
    let path = h.update_room(id, &scene);
    h.update();
    path
}

fn length(door: Door) -> f64 {
    let x: f64 = match door {
        Door::Short => 3.,
        Door::Long => 5.,
        _ => 0.,
    };
    x.hypot(2.) + 2_f64.hypot(x)
}

#[test]
fn paths_choose_clear_legs_and_require_coverage() {
    let (mut h, _, id) = setup(Some(RoomConfig::default()), vec![1]);
    for door in [
        Door::Open,
        Door::Short,
        Door::Long,
        Door::Shut,
        Door::Unloaded,
        Door::Shut,
    ] {
        let scene = Crossing::new(door);
        let path = h.update_room(id, &scene);
        let rays = scene.rays.get();
        assert_eq!(
            rays,
            match door {
                Door::Open => 1,
                Door::Unloaded => 0,
                Door::Shut => 4,
                _ => 5,
            }
        );
        match (door, path) {
            (Door::Open, RoomPath::Direct(d))
            | (Door::Short | Door::Long, RoomPath::Opening(d))
            | (Door::Shut, RoomPath::Occluded(d)) => assert!((d - length(door)).abs() < 1e-10),
            (Door::Unloaded, RoomPath::Unknown) => {
                assert_eq!(scene.clear(SOURCE, [0.; 3]), Some(true));
            }
            _ => panic!("{door:?} {path:?}"),
        }
        writeln!(
            std::io::stdout(),
            "{door:?} {path:?} rays={rays} excess frames={}",
            delay(door)
        )
        .unwrap();
    }
    let scene = Crossing::new(Door::Shut);
    assert_eq!(scene.clear(SOURCE, OPENINGS[0]), Some(false));
    assert_eq!(scene.clear(OPENINGS[0], [0.; 3]), Some(true));
    assert_eq!(scene.clear(SOURCE, OPENINGS[1]), Some(true));
    assert_eq!(scene.clear(OPENINGS[1], [0.; 3]), Some(false));
    let mut peak = 0.25;
    let mut frame = 0;
    for gap in [480, 576, 672, 768, 864] {
        frame += gap;
        writeln!(std::io::stdout(), "reflection frame={frame} impulse={peak}").unwrap();
        peak *= 0.5;
    }
}

#[test]
fn paths_fail_closed_to_unknown() {
    struct Failed;
    impl RoomScene for Failed {
        fn openings(&self) -> Option<&[[f32; 3]]> {
            Some(&OPENINGS)
        }
        fn clear(&self, _: [f32; 3], _: [f32; 3]) -> Option<bool> {
            None
        }
    }
    let (mut h, _, id) = setup(Some(RoomConfig::default()), vec![1]);
    assert_eq!(h.update_room(id, &Failed), RoomPath::Unknown);
    let scene = Crossing::new(Door::Short);
    let (mut h, _, id) = setup(
        Some(RoomConfig {
            candidates: 1,
            ..RoomConfig::default()
        }),
        vec![1],
    );
    assert_eq!(h.update_room(id, &scene), RoomPath::Unknown);
    assert_eq!(scene.rays.get(), 0);
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "fixture excess is in 0..=947"
)]
fn delay(door: Door) -> usize {
    ((length(door) - 4.) * 48000. / 343.).round() as usize
}

fn path(door: Door, n: usize, signal: impl Fn(usize) -> f32) -> f32 {
    let (gain, b) = match door {
        Door::Short | Door::Long => (0.65, 0.2),
        Door::Shut => (0.22, 0.46),
        _ => (1., 0.),
    };
    let read = |lag| n.checked_sub(lag).map_or(0., &signal);
    gain * ((1. - b) * read(delay(door)) + b * read(delay(door) + 1))
}

fn echoes(sends: &[f32]) -> f32 {
    [480, 1056, 1728, 2496]
        .into_iter()
        .zip([0.25, 0.125, 0.0625, 0.03125])
        .map(|(lag, gain)| sends.len().checked_sub(lag).map_or(0., |i| sends[i] * gain))
        .sum()
}

fn impulse(door: Door, send: f32) -> Vec<[f32; 2]> {
    let mut samples = vec![0; 8192];
    samples[3000] = 8192;
    let (mut h, mut m, id) = setup(
        Some(RoomConfig {
            send,
            ..RoomConfig::default()
        }),
        samples,
    );
    change(&mut h, id, Door::Open);
    pull(&mut m, 32);
    change(&mut h, id, door);
    pull(&mut m, 2968);
    pull(&mut m, 4096)
}

#[test]
fn response_stereo_arrival_loss_treble_and_tail() {
    let mut samples = vec![0; 8192];
    samples[3000] = 8192;
    let (mut h, mut m, id) = setup(None, samples.clone());
    change(&mut h, id, Door::Open);
    pull(&mut m, 3000);
    let distance_only = pull(&mut m, 4096);
    let (mut h, mut m, id) = setup(
        Some(RoomConfig {
            delay_frames: 100,
            ..RoomConfig::default()
        }),
        samples,
    );
    change(&mut h, id, Door::Long);
    pull(&mut m, 3000);
    assert_eq!(pull(&mut m, 128).iter().position(|v| v[0] > 0.), Some(100));
    let mut last = (0., 0.);
    for door in [
        Door::Shut,
        Door::Long,
        Door::Short,
        Door::Open,
        Door::Unloaded,
    ] {
        let dry = impulse(door, 0.);
        let wet = impulse(door, 1.);
        let mut sends = Vec::new();
        let mut dc = 0.;
        let mut nyquist = 0.;
        for (n, (a, b)) in dry.iter().zip(&wet).enumerate() {
            let expected = path(door, n, |i| if i == 0 { 0.0625 } else { 0. });
            for c in 0..2 {
                close(a[c], expected, 1e-7);
                close(b[c], expected + echoes(&sends), 1e-7);
            }
            sends.push(if door == Door::Unloaded { 0. } else { expected });
            dc += a[0];
            nyquist += if n % 2 == 0 { a[0] } else { -a[0] };
        }
        assert_eq!(dry.iter().position(|v| v[0] > 0.), Some(delay(door)));
        let ratio = nyquist.abs() / dc;
        if matches!(door, Door::Short | Door::Unloaded) {
            close(dc, last.0, 1e-7);
            close(ratio, last.1, 1e-6);
        } else {
            assert!(dc > last.0 && ratio > last.1);
        }
        last = (dc, ratio);
        if door == Door::Unloaded {
            assert_eq!(wet, dry);
            assert_eq!(wet, distance_only);
        } else {
            assert!(wet[delay(door) + 2496][0] > 0.);
        }
    }
}

#[test]
fn response_unplaced_effect_stays_dry() {
    let (mut h, mut m, id) = setup(Some(RoomConfig::default()), vec![0]);
    change(&mut h, id, Door::Shut);
    let sound = mono(&mut h, vec![8192]);
    h.play(Play::new(sound, 1));
    let out = pull(&mut m, 3000);
    exact(out[0], [0.25; 2]);
    for frame in &out[1..] {
        exact(*frame, [0.; 2]);
    }
}

fn loop_sample(i: usize) -> i16 {
    i16::try_from((i % 97) * 137).expect("bounded signal") - 6000
}

fn checked_pull(m: &mut Mix, out: &mut [[f32; 2]]) {
    let (((), alloc), free) =
        crate::allocations::watch_free(0, || count(|| m.pull(out.as_flattened_mut())));
    assert_eq!((alloc.count, free), (0, 0));
}

fn walk(chunks: &[usize]) -> Vec<[f32; 2]> {
    let (mut h, mut m, id) = setup(
        Some(RoomConfig::default()),
        (0..97).map(loop_sample).collect(),
    );
    let mut out = vec![[0.; 2]; 5600];
    h.set_listener(Listener {
        position: [0., 0., 3.],
        ..Listener::default()
    });
    let mut i = 0;
    for (start, end, door) in [
        (0, 128, Door::Open),
        (128, 1300, Door::Open),
        (1300, 1500, Door::Shut),
        (1500, 1503, Door::Short),
        (1503, 1505, Door::Open),
        (1505, 2100, Door::Long),
        (2100, 2700, Door::Short),
        (2700, 5600, Door::Unloaded),
    ] {
        if start == 128 {
            h.set_listener(Listener::default());
        }
        change(&mut h, id, door);
        let mut at = start;
        while at < end {
            let next = end.min(at + chunks[i % chunks.len()]);
            checked_pull(&mut m, &mut out[at..next]);
            at = next;
            i += 1;
        }
    }
    out
}

#[test]
fn crossing_linear_outputs_and_sends_keep_phase() {
    let out = walk(&[6000]);
    let uneven = walk(&[11, 1, 77, 31, 128]);
    let mut gain = 0_f32;
    let mut sends = Vec::new();
    for (n, (frame, other)) in out.into_iter().zip(uneven).enumerate() {
        exact(frame, other);
        // The 1503 request is superseded before the first ramp completes.
        let (start, a, b) = match n {
            0..1300 => (0, Door::Open, Door::Open),
            1300..1500 => (1300, Door::Open, Door::Shut),
            1500..1508 => (1500, Door::Shut, Door::Short),
            1508..2100 => (1508, Door::Short, Door::Long),
            2100..2700 => (2100, Door::Long, Door::Short),
            _ => (2700, Door::Short, Door::Unloaded),
        };
        let t = (n - start + 1).min(8) as f32 / 8.;
        let value = |door| path(door, n, |i| pcm(loop_sample(i)));
        let direct = ((1. - t) * value(a) + t * value(b)) * gain;
        let send = if b == Door::Unloaded {
            (1. - t) * value(a) * gain
        } else {
            direct
        };
        let expected = direct + echoes(&sends);
        for sample in frame {
            close(sample, expected, 1e-7);
        }
        sends.push(send * 0.5);
        let target = if n < 128 { 0.765_625 } else { 0.25 };
        gain += (target - gain).clamp(-0.125, 0.125);
    }
}

#[test]
fn crossing_epoch_clears_live_reflections() {
    let mut samples = vec![0; 4096];
    samples[32] = 8192;
    let (mut h, mut m, id) = setup(Some(RoomConfig::default()), samples);
    change(&mut h, id, Door::Open);
    let response = pull(&mut m, 600);
    assert!(response[512][0] > 0.);
    m.stop_pulling();
    h.end_emitter(id);
    h.update();
    m.start_pulling();
    let mut after = vec![[1.; 2]; 3000];
    checked_pull(&mut m, &mut after);
    for frame in after {
        exact(frame, [0.; 2]);
    }
}

#[test]
fn crossing_warmed_update_and_pull() {
    use std::time::{Duration, Instant};
    let mut base = 0;
    for rooms in [None, Some(RoomConfig::default())] {
        let ((mut h, mut m, id), heap) = count(|| setup(rooms, vec![8192; 97]));
        if rooms.is_none() {
            base = heap.bytes;
        }
        let scenes = [Door::Open, Door::Shut, Door::Short, Door::Unloaded].map(Crossing::new);
        let mut out = [0.; 256];
        let mut updates = Duration::ZERO;
        let mut pulls = Duration::ZERO;
        for i in 0..=64 {
            for scene in &scenes {
                let before = Instant::now();
                h.update_room(id, scene);
                h.update();
                let middle = Instant::now();
                m.pull(std::hint::black_box(&mut out));
                let end = Instant::now();
                if i != 0 {
                    updates += middle - before;
                    pulls += end - middle;
                } else {
                    scene.rays.set(0);
                }
            }
        }
        let rays = scenes.each_ref().map(|s| s.rays.get() / 64);
        assert_eq!(
            rays,
            if rooms.is_some() {
                [1, 4, 5, 0]
            } else {
                [0; 4]
            }
        );
        writeln!(
            std::io::stdout(),
            "rooms={} rays per stop={rays:?} extra retained bytes={} mean update={:?} mean 128-frame pull={:?}",
            rooms.is_some(), heap.bytes - base, updates / 256, pulls / 256
        ).unwrap();
    }
}
