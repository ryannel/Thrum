//! Windowless particle effects checks (RENDER-2D WP17.1): burst lifetimes, closed-form physics
//! with and without drag, frame-rate independence across 120 Hz and 15 Hz with a dropped picture,
//! stream path interpolation, keyed streams, capacity skips, particle amount scaling, and
//! zero-cost / identical world digest when unused.

use std::{
    fs,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use thrum::prelude::*;

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);
static SERIAL: Mutex<()> = Mutex::new(());

struct EffectDir(PathBuf);

impl EffectDir {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "thrum-particles-cpu-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        drop(fs::remove_dir_all(&dir));
        fs::create_dir_all(dir.join("effects")).expect("create effects dir");
        Self(dir)
    }

    fn write(&self, name: &str, ron: &str) {
        fs::write(
            self.0.join("effects").join(format!("{name}.effect.ron")),
            ron,
        )
        .expect("write effect file");
    }
}

impl Drop for EffectDir {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

const BURST24: EffectAsset = EffectAsset::new("effects/burst24");
const BALLISTIC: EffectAsset = EffectAsset::new("effects/ballistic");
const DRAGGED: EffectAsset = EffectAsset::new("effects/dragged");
const STREAM60: EffectAsset = EffectAsset::new("effects/stream60");

#[derive(Clone, Copy, Default)]
struct Mode {
    burst: Option<(EffectAsset, [f32; 2])>,
    stream: bool,
    stream_pos: [f32; 2],
    two_keys: bool,
}

static MODE: Mutex<Mode> = Mutex::new(Mode {
    burst: None,
    stream: false,
    stream_pos: [0.0, 0.0],
    two_keys: false,
});

fn drive_particles(mut draw: Draw2d<'_>) {
    let mut mode = MODE.lock().expect("mode");
    if let Some((effect, at)) = mode.burst.take() {
        draw.burst(effect, vec2(at[0], at[1]));
    }
    if mode.stream {
        let _ = draw.emit(STREAM60, vec2(mode.stream_pos[0], mode.stream_pos[1]));
    }
    if mode.two_keys {
        for (k, x) in [(1_u64, -5.0_f32), (2_u64, 5.0_f32)] {
            let _ = draw.emit(STREAM60, vec2(x, 0.0)).key(k);
        }
    }
}

fn make_standard_dir() -> EffectDir {
    let dir = EffectDir::new();
    dir.write(
        "burst24",
        r"Effect(
            count: 24,
            life: (0.2, 0.5),
            speed: (1.0, 3.0),
            direction: (0.0, 6.2831855),
            size: [(0.0, 0.2), (1.0, 0.05)],
            color: [(0.0, (1.0, 0.8, 0.2, 1.0)), (1.0, (1.0, 0.2, 0.0, 0.0))],
        )",
    );
    dir.write(
        "ballistic",
        r"Effect(
            count: 1,
            life: (1.0, 1.0),
            speed: (4.0, 4.0),
            direction: (0.0, 0.0),
            spread: (0.0, 0.0),
            gravity: (0.0, -9.8),
            drag: 0.0,
            size: [(0.0, 0.2), (0.5, 0.6), (1.0, 0.1)],
            color: [
                (0.0, (1.0, 0.0, 0.0, 1.0)),
                (0.5, (0.0, 1.0, 0.0, 0.5)),
                (1.0, (0.0, 0.0, 1.0, 0.0)),
            ],
        )",
    );
    dir.write(
        "dragged",
        r"Effect(
            count: 1,
            life: (1.0, 1.0),
            speed: (10.0, 10.0),
            direction: (0.0, 0.0),
            spread: (0.0, 0.0),
            gravity: (0.0, -9.8),
            drag: 2.0,
            size: [(0.0, 0.2), (1.0, 0.2)],
            color: [(0.0, (1.0, 1.0, 1.0, 1.0))],
        )",
    );
    dir.write(
        "stream60",
        r"Effect(
            rate: 60.0,
            life: (2.0, 2.0),
            speed: (0.0, 0.0),
            direction: (0.0, 0.0),
            size: [(0.0, 0.1), (1.0, 0.1)],
            color: [(0.0, (1.0, 1.0, 1.0, 1.0))],
        )",
    );
    dir
}

#[test]
fn burst_reports_24_until_longest_life_passes_and_none_after() -> Result {
    let _guard = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = make_standard_dir();
    *MODE.lock().unwrap() = Mode::default();
    let mut game = Game::new("Particles")
        .scene(|scene: &mut Scene| {
            scene.camera(Camera2d::exactly(20.0, 12.0));
            scene.each_frame(drive_particles);
        })
        .test_setup()
        .__effects_dir(&dir.0)
        .start()?;

    MODE.lock().unwrap().burst = Some((BURST24, [1.0, 2.0]));
    game.screen().picture(true)?;
    assert_eq!(game.screen().particles().len(), 24);

    // At 0.19 s, shortest life (0.2) has not passed -> all 24 still alive.
    game.screen().advance(seconds(0.19))?;
    assert_eq!(game.screen().particles().len(), 24);

    // At 0.35 s, some have expired and some remain.
    game.screen().advance(seconds(0.16))?;
    let mid = game.screen().particles().len();
    assert!(mid > 0 && mid < 24, "expected partial survival, got {mid}");

    // Past longest life (0.5 s) -> none remain.
    game.screen().advance(seconds(0.2))?;
    assert_eq!(game.screen().particles(), []);
    Ok(())
}

#[test]
fn closed_form_ballistic_drag_and_keys_match_within_tolerance() -> Result {
    let _guard = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = make_standard_dir();
    *MODE.lock().unwrap() = Mode::default();
    let mut game = Game::new("Physics")
        .scene(|scene: &mut Scene| {
            scene.camera(Camera2d::exactly(20.0, 12.0));
            scene.each_frame(drive_particles);
        })
        .test_setup()
        .__effects_dir(&dir.0)
        .start()?;

    let origin = [1.5_f32, 2.5_f32];
    MODE.lock().unwrap().burst = Some((BALLISTIC, origin));
    game.screen().picture(true)?;

    for (dt, t, expected_size, expected_color) in [
        (0.25_f64, 0.25_f64, 0.4_f32, [0.5_f32, 0.5, 0.0, 0.75]),
        (0.25_f64, 0.5_f64, 0.6_f32, [0.0_f32, 1.0, 0.0, 0.5]),
        (0.5_f64, 1.0_f64, 0.1_f32, [0.0_f32, 0.0, 1.0, 0.0]),
    ] {
        game.screen().advance(seconds(dt))?;
        let ps = game.screen().particles();
        assert_eq!(ps.len(), 1, "ballistic particle alive at t={t}");
        let p = &ps[0];
        let ex = f64::from(origin[0]) + 4.0 * t;
        let ey = f64::from(origin[1]) + 0.5 * (-9.8) * t * t;
        assert!(
            (f64::from(p.at[0]) - ex).abs() < 1e-4 && (f64::from(p.at[1]) - ey).abs() < 1e-4,
            "at t={t}: got {:?}, expected [{ex}, {ey}]",
            p.at
        );
        assert!(
            (p.size - expected_size).abs() < 1e-4,
            "size at t={t}: got {}, expected {expected_size}",
            p.size
        );
        for (c, expected) in expected_color.iter().enumerate() {
            assert!(
                (p.color[c] - expected).abs() < 1e-4,
                "color[{c}] at t={t}: got {}, expected {expected}",
                p.color[c],
            );
        }
    }

    // Now test with drag = 2.0, v0 = (10, 0), g = (0, -9.8).
    game.screen().advance(seconds(0.1))?; // expire ballistic
    assert_eq!(game.screen().particles(), []);

    MODE.lock().unwrap().burst = Some((DRAGGED, origin));
    game.screen().picture(true)?;
    for (dt, t) in [
        (0.25_f64, 0.25_f64),
        (0.25_f64, 0.5_f64),
        (0.5_f64, 1.0_f64),
    ] {
        game.screen().advance(seconds(dt))?;
        let ps = game.screen().particles();
        assert_eq!(ps.len(), 1, "dragged particle alive at t={t}");
        let p = &ps[0];
        let k = 2.0_f64;
        let a = (1.0 - (-k * t).exp()) / k;
        let b = (t - a) / k;
        let ex = f64::from(origin[0]) + 10.0 * a;
        let ey = f64::from(origin[1]) + (-9.8) * b;
        assert!(
            (f64::from(p.at[0]) - ex).abs() < 1e-4 && (f64::from(p.at[1]) - ey).abs() < 1e-4,
            "dragged at t={t}: got {:?}, expected [{ex}, {ey}]",
            p.at
        );
    }
    Ok(())
}

#[test]
fn frame_rate_independence_120hz_vs_15hz_with_dropped_picture() -> Result {
    let _guard = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = make_standard_dir();
    dir.write(
        "burst_long",
        r"Effect(
            count: 16,
            life: (1.0, 1.0),
            speed: (2.0, 6.0),
            direction: (0.0, 6.2831855),
            gravity: (0.0, -9.8),
            drag: 1.2,
            size: [(0.0, 0.2), (1.0, 0.0)],
            color: [(0.0, (1.0, 0.8, 0.3, 1.0)), (1.0, (0.2, 0.1, 0.9, 0.0))],
        )",
    );
    let burst_long = EffectAsset::new("effects/burst_long");

    let run = |steps: &[f64]| -> Result<Vec<thrum::DrawnParticle>> {
        *MODE.lock().unwrap() = Mode::default();
        let mut game = Game::new("Rate")
            .scene(|scene: &mut Scene| {
                scene.camera(Camera2d::exactly(20.0, 12.0));
                scene.each_frame(drive_particles);
            })
            .test_setup()
            .__effects_dir(&dir.0)
            .start()?;
        MODE.lock().unwrap().burst = Some((burst_long, [0.0, 0.0]));
        game.screen().picture(true)?;
        for &dt in steps {
            game.screen().advance(seconds(dt))?;
        }
        Ok(game.screen().particles())
    };

    // 72 pictures at 1/120 s = 0.6 s.
    let steps_120 = vec![1.0_f64 / 120.0; 72];
    // 15 Hz with one dropped picture (a 2/15 s step): 7 * (1/15) + 1 * (2/15) = 9/15 = 0.6 s.
    let mut steps_15 = vec![1.0_f64 / 15.0; 7];
    steps_15.insert(3, 2.0_f64 / 15.0);

    let p120 = run(&steps_120)?;
    let p15 = run(&steps_15)?;
    assert_eq!(p120.len(), 16);
    assert_eq!(p120.len(), p15.len());
    for (a, b) in p120.iter().zip(&p15) {
        assert!(
            (a.at[0] - b.at[0]).abs() < 1e-3 && (a.at[1] - b.at[1]).abs() < 1e-3,
            "mismatch at 0.6s: {:?} vs {:?}",
            a.at,
            b.at
        );
        assert!((a.size - b.size).abs() < 1e-3);
    }
    Ok(())
}

#[test]
fn stream_rate_path_spacing_and_stop_behaviour() -> Result {
    let _guard = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = make_standard_dir();

    for (label, steps) in [
        ("120Hz", vec![1.0_f64 / 120.0; 120]),
        ("15Hz+drop", {
            let mut s = vec![1.0_f64 / 15.0; 13];
            s.insert(5, 2.0_f64 / 15.0);
            s
        }),
    ] {
        *MODE.lock().unwrap() = Mode {
            stream: true,
            stream_pos: [0.0, 0.0],
            ..Mode::default()
        };
        let mut game = Game::new("Stream")
            .scene(|scene: &mut Scene| {
                scene.camera(Camera2d::exactly(80.0, 20.0));
                scene.each_frame(drive_particles);
            })
            .test_setup()
            .__effects_dir(&dir.0)
            .start()?;

        // Picture 0 at t=0, x=0.
        game.screen().picture(true)?;
        let mut elapsed = 0.0_f64;
        for &dt in &steps {
            elapsed += dt;
            #[expect(clippy::cast_possible_truncation, reason = "test path coordinate")]
            let x = (60.0 * elapsed) as f32;
            MODE.lock().unwrap().stream_pos = [x, 0.0];
            game.screen().advance(seconds(dt))?;
        }
        let ps = game.screen().particles();
        assert!(
            (59..=61).contains(&ps.len()),
            "{label}: expected 60 births within 1, got {}",
            ps.len()
        );
        let mut xs: Vec<f32> = ps.iter().map(|p| p.at[0]).collect();
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for pair in xs.windows(2) {
            let gap = pair[1] - pair[0];
            assert!(
                gap <= 1.5,
                "{label}: gap {gap} between {} and {} exceeds 1.5 units",
                pair[0],
                pair[1]
            );
        }

        // Stop asking: no new particles born, existing live out their 2.0 s life.
        MODE.lock().unwrap().stream = false;
        let count_at_stop = ps.len();
        game.screen().advance(seconds(0.5))?;
        assert_eq!(game.screen().particles().len(), count_at_stop);
        game.screen().advance(seconds(2.1))?;
        assert_eq!(game.screen().particles(), []);
    }
    Ok(())
}

#[test]
fn keyed_streams_stay_separate_and_deterministic_across_runs() -> Result {
    let _guard = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = make_standard_dir();
    let run = || -> Result<Vec<thrum::DrawnParticle>> {
        *MODE.lock().unwrap() = Mode {
            two_keys: true,
            ..Mode::default()
        };
        let mut game = Game::new("Keys")
            .scene(|scene: &mut Scene| {
                scene.camera(Camera2d::exactly(20.0, 12.0));
                scene.each_frame(drive_particles);
            })
            .test_setup()
            .__effects_dir(&dir.0)
            .start()?;
        game.screen().picture(true)?;
        for _ in 0..10 {
            game.screen().advance(seconds(0.05))?;
        }
        Ok(game.screen().particles())
    };

    let first = run()?;
    let second = run()?;
    assert_eq!(
        first, second,
        "two runs must report the exact same particles"
    );
    let left = first.iter().filter(|p| p.at[0] < 0.0).count();
    let right = first.iter().filter(|p| p.at[0] > 0.0).count();
    assert!(
        left > 0 && right > 0,
        "both keyed streams must emit: left={left}, right={right}"
    );
    assert_eq!(left, right);
    Ok(())
}

#[test]
fn max_particles_skips_births_without_removing_live_ones() -> Result {
    let _guard = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = make_standard_dir();
    *MODE.lock().unwrap() = Mode::default();
    let mut game = Game::new("Cap")
        .scene(|scene: &mut Scene| {
            scene.camera(Camera2d::exactly(20.0, 12.0));
            scene.max_particles(100);
            scene.each_frame(drive_particles);
        })
        .test_setup()
        .__effects_dir(&dir.0)
        .start()?;

    // 5 bursts of 24 = 120 requested -> 100 alive, 20 skipped, first 24 still alive.
    MODE.lock().unwrap().burst = Some((BURST24, [0.0, 0.0]));
    game.screen().picture(true)?;
    let first_batch = game.screen().particles();
    assert_eq!(first_batch.len(), 24);
    for _ in 0..4 {
        MODE.lock().unwrap().burst = Some((BURST24, [1.0, 0.0]));
        game.screen().picture(true)?;
    }
    let after = game.screen().particles();
    assert_eq!(after.len(), 100);
    assert_eq!(game.screen().skipped_particles(), 20);
    assert_eq!(
        &after[..24],
        &first_batch[..],
        "existing live particles must not be removed"
    );
    Ok(())
}

#[test]
fn particle_amount_scales_bursts_and_streams() -> Result {
    let _guard = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = make_standard_dir();
    *MODE.lock().unwrap() = Mode::default();
    let mut game = Game::new("Amount")
        .scene(|scene: &mut Scene| {
            scene.camera(Camera2d::exactly(20.0, 12.0));
            scene.each_frame(drive_particles);
        })
        .test_setup()
        .__effects_dir(&dir.0)
        .start()?;

    game.screen().edit_setting("particles.amount", 0.5_f32)?;
    MODE.lock().unwrap().burst = Some((BURST24, [0.0, 0.0]));
    game.screen().picture(true)?;
    assert_eq!(game.screen().particles().len(), 12);

    // Expire burst, then run a 60/s stream for 1 second -> 30 births within 1.
    game.screen().advance(seconds(0.6))?;
    assert_eq!(game.screen().particles(), []);

    MODE.lock().unwrap().stream = true;
    game.screen().picture(true)?;
    for _ in 0..60 {
        game.screen().advance(seconds(1.0 / 60.0))?;
    }
    let streamed = game.screen().particles().len();
    assert!(
        (29..=31).contains(&streamed),
        "expected 30 births at amount 0.5, got {streamed}"
    );
    Ok(())
}

#[test]
fn unused_particles_allocate_no_storage_and_world_digest_is_unchanged() -> Result {
    #[derive(Component)]
    struct Mover;

    fn spawn(mut entities: Entities<'_>) {
        entities.spawn((Transform2d::at(0, 0), Mover));
    }
    fn step(mut q: Query<'_, &mut Transform2d, With<Mover>>) {
        for at in &mut q {
            at.position.x += num(0.1);
        }
    }

    let _guard = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = make_standard_dir();

    // Plain game with no effects.
    let mut plain = Game::new("Plain")
        .component::<Mover>()
        .scene(|scene: &mut Scene| {
            scene.camera(Camera2d::exactly(20.0, 12.0));
            scene.on_enter(spawn);
            scene.rules(step);
        })
        .test()?;
    plain.screen().picture(true)?;
    assert!(!plain.screen().__has_particle_storage());
    for _ in 0..120 {
        plain.step()?;
        plain.screen().advance(seconds(1.0 / 60.0))?;
    }
    assert!(!plain.screen().__has_particle_storage());

    // Same game with active bursts & streams.
    *MODE.lock().unwrap() = Mode {
        stream: true,
        stream_pos: [0.0, 0.0],
        ..Mode::default()
    };
    let mut with_fx = Game::new("WithFx")
        .component::<Mover>()
        .scene(|scene: &mut Scene| {
            scene.camera(Camera2d::exactly(20.0, 12.0));
            scene.on_enter(spawn);
            scene.rules(step);
            scene.each_frame(drive_particles);
        })
        .test_setup()
        .__effects_dir(&dir.0)
        .start()?;
    MODE.lock().unwrap().burst = Some((BURST24, [0.0, 0.0]));
    with_fx.screen().picture(true)?;
    for _ in 0..120 {
        with_fx.step()?;
        with_fx.screen().advance(seconds(1.0 / 60.0))?;
    }
    assert_ne!(with_fx.screen().particles(), []);
    assert_eq!(
        plain.digest(),
        with_fx.digest(),
        "particles are screen-only and must not affect the world digest"
    );
    Ok(())
}
