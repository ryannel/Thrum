//! T2 capture through the ordinary Metal presenter submission tap.
use std::{
    collections::BTreeMap,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};

use thrum_app::{
    offscreen::{
        Offscreen,
        clock::{OpportunityClock, Timebase},
    },
    sky::{Look, SkyGame, headless_device},
};
use thrum_asset_gpu::{AnimationStats, CookedStats};
use thrum_render::runtime::{CaptureLimits, SubmittedImage};

pub(super) mod cost;

const EXTENT: [u32; 2] = [1280, 720];
type Scene = Offscreen<SkyGame>;
type Outcome = Result<(), Box<dyn Error>>;

pub(super) fn run(output: &Path) -> Outcome {
    fs::create_dir_all(output)?;
    let (device, queue, caps) = pollster::block_on(headless_device())?;
    fs::write(
        output.join("adapter.txt"),
        format!(
            "T2 submitted SDR on {:?}\nRecipe: {:?}\nExtent: {EXTENT:?}\nFeatures: {:?}\n",
            caps.adapter(),
            caps.recipe(),
            device.features()
        ),
    )?;
    let (game, stats) = super::build(false)?;
    let mut scene = Offscreen::new(
        game.with_look(Look::reference()),
        &device,
        &caps,
        &queue,
        EXTENT,
    )?;
    warm(&mut scene, &device, &stats)?;
    if std::env::var_os("THRUM_HERD_REACH").is_some() {
        return shadow_reach(&mut scene, &device, &stats, output);
    }
    scene.enable_capture_with_limits(
        1,
        CaptureLimits {
            staging_slots: 3,
            cpu_buffers: 4,
            byte_allowance: 32 * 1024 * 1024,
        },
    )?;
    if super::native_rig::enabled() {
        return native_rig_fixed(&mut scene, &device, &stats, output);
    }
    if super::ragdoll::enabled() {
        return ragdoll_stills(&mut scene, &device, &stats, output);
    }
    // `THRUM_CLEARING_TAKES`, a comma-separated list of take names, captures only those.
    let chosen = std::env::var("THRUM_CLEARING_TAKES").ok();
    let wanted = |name: &str| {
        chosen
            .as_ref()
            .is_none_or(|list| list.split(',').any(|n| n == name))
    };
    let herd = ["wide", "travel", "pool"].map(|name| Take {
        name,
        shot: match name {
            "wide" => 0,
            "travel" => 1,
            _ => 2,
        },
        start: 0.,
        step: 0.8,
        extra: &[5.],
        realtime: Some((0., if name == "travel" { 10. } else { 3. })),
    });
    let views = [Take {
        name: "views",
        shot: 0,
        start: 0.5,
        step: 0.6,
        extra: &[4.2, 7.8],
        realtime: Some((0.0, 5.0)),
    }];
    let gather = [Take {
        name: "gather",
        shot: 0,
        start: 0.,
        step: 1.2,
        extra: &[2.7, 3.7, 5.1, 9.35, 11.83, 11.95, 12.1, 14.8],
        realtime: Some((0., super::route::gather::SECONDS)),
    }];
    let takes = if super::fauna::enabled() {
        &FAUNA[..]
    } else if super::route::gather::enabled() {
        &gather[..]
    } else if super::views::enabled() {
        &views[..]
    } else if super::herd::enabled() {
        &herd[..]
    } else {
        &TAKES[..]
    };
    // `THRUM_CLEARING_MOTION` captures instead every 30th of a second of each realtime run at its
    // fixed time, so motion can be judged at full rate on a machine too busy to draw it live.
    let motion = std::env::var_os("THRUM_CLEARING_MOTION").is_some();
    for take in takes.iter().filter(|take| wanted(take.name)) {
        let kind = if motion { "motion" } else { "fixed" };
        let directory = output.join(format!("{}-{kind}", take.name));
        fs::create_dir(&directory)?;
        let mut ledger = ledger(&directory)?;
        let shot = take.shot;
        let samples = if motion { take.motion() } else { take.fixed() };
        for (frame, time) in samples.into_iter().enumerate() {
            parameters(&mut scene, shot, time)?;
            let requested = Instant::now();
            while !scene.step()?.submitted {
                if requested.elapsed() > Duration::from_secs(5) {
                    return Err("fixed frame did not submit".into());
                }
            }
            let image = submitted(&mut scene, &device)?;
            save(
                &directory,
                &mut ledger,
                &image,
                frame,
                time,
                0,
                animation(&stats)?,
            )?;
            scene.recycle(image);
        }
        // `THRUM_CLEARING_FIXED_ONLY` skips the realtime runs, for a quick look at a scene change.
        let live = take
            .realtime
            .filter(|_| !motion && std::env::var_os("THRUM_CLEARING_FIXED_ONLY").is_none());
        if let Some((start, seconds)) = live {
            realtime(
                &mut scene,
                &device,
                &stats,
                &output.join(format!("{}-realtime", take.name)),
                shot,
                (start, seconds),
            )?;
        }
    }
    if scene.omissions() != 0 {
        return Err(format!("{} submitted images omitted", scene.omissions()).into());
    }
    Ok(())
}

fn native_rig_fixed(
    scene: &mut Scene,
    device: &wgpu::Device,
    stats: &Mutex<CookedStats>,
    output: &Path,
) -> Outcome {
    const VIEWS: [(usize, &str); 2] = [(0, "side"), (1, "front34")];
    for (shot, view) in VIEWS {
        let dir = output.join(format!("{view}-fixed"));
        fs::create_dir_all(&dir)?;
        let mut ledger = ledger(&dir)?;
        for (frame, &(time, label)) in super::native_rig::FIXED_FRAMES.iter().enumerate() {
            parameters(scene, shot, time)?;
            let requested = Instant::now();
            while !scene.step()?.submitted {
                if requested.elapsed() > Duration::from_secs(5) {
                    return Err("native rig fixed frame did not submit".into());
                }
            }
            let image = submitted(scene, device)?;
            save(&dir, &mut ledger, &image, frame, time, 0, animation(stats)?)?;
            let numbered = dir.join(format!("{frame:04}.rgba"));
            fs::rename(numbered, dir.join(format!("{frame:02}-{label}.rgba")))?;
            scene.recycle(image);
        }
    }
    if scene.omissions() != 0 {
        return Err(format!("{} submitted images omitted", scene.omissions()).into());
    }
    Ok(())
}

fn ragdoll_stills(
    scene: &mut Scene,
    device: &wgpu::Device,
    stats: &Mutex<CookedStats>,
    output: &Path,
) -> Outcome {
    const SHOTS: [(usize, &str); 6] = [
        (0, "bind-front"),
        (1, "bind-side"),
        (2, "bind-above"),
        (3, "stride-front"),
        (4, "stride-side"),
        (5, "stride-above"),
    ];
    let mut ledger = ledger(output)?;
    for (shot, name) in SHOTS {
        parameters(scene, shot, 0.0)?;
        let requested = Instant::now();
        while !scene.step()?.submitted {
            if requested.elapsed() > Duration::from_secs(5) {
                return Err("ragdoll still frame did not submit".into());
            }
        }
        let image = submitted(scene, device)?;
        save(output, &mut ledger, &image, shot, 0.0, 0, animation(stats)?)?;
        let numbered = output.join(format!("{shot:04}.rgba"));
        fs::rename(numbered, output.join(format!("{name}.rgba")))?;
        scene.recycle(image);
    }
    if scene.omissions() != 0 {
        return Err(format!("{} submitted images omitted", scene.omissions()).into());
    }
    Ok(())
}

fn warm(scene: &mut Scene, device: &wgpu::Device, stats: &Mutex<CookedStats>) -> Outcome {
    let started = Instant::now();
    loop {
        scene.step()?;
        wait(device)?;
        while scene.completed()?.is_some() {}
        if stats
            .lock()
            .map_err(|_| "cook observation")?
            .drawn
            .is_some()
        {
            break;
        }
        if started.elapsed() > Duration::from_secs(12) {
            return Err(format!(
                "clearing not resident: {:?}",
                stats.lock().map_err(|_| "cook observation")?.errors
            )
            .into());
        }
    }
    Ok(())
}

/// One inspection take: a shot, 13 fixed samples from `start` every `step` seconds of the
/// routes and the moments in `extra`, then optionally a realtime run from a start for a length.
/// `scripts/check_mirror_browser.mjs` takes the same list in Chrome.
struct Take {
    name: &'static str,
    shot: usize,
    start: f32,
    step: f32,
    extra: &'static [f32],
    realtime: Option<(f32, f32)>,
}

impl Take {
    #[expect(clippy::cast_precision_loss, reason = "13 samples")]
    fn fixed(&self) -> Vec<f32> {
        let mut samples: Vec<_> = (0..=12)
            .map(|i| self.start + i as f32 * self.step)
            .collect();
        samples.extend(self.extra);
        samples
    }

    /// Every 30th of a second of the realtime run.
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a short take in frames"
    )]
    fn motion(&self) -> Vec<f32> {
        self.realtime.map_or_else(Vec::new, |(start, seconds)| {
            (0..(seconds * 30.0) as usize)
                .map(|i| start + i as f32 / 30.0)
                .collect()
        })
    }
}

/// The fauna take of FOREST-ASSETS WP6, in `src/fauna.rs`: every animal in each of its paces and
/// activities, from the side, three-quarters on, backlit and close on the feet.
const FAUNA: [Take; 15] = [
    Take {
        name: "paces-side",
        shot: 0,
        start: 0.6,
        step: 1.2,
        extra: &[4.8, 5.0, 8.4, 9.0, 9.1, 9.2, 9.3, 9.4, 9.5, 17.4, 18.4],
        realtime: Some((0.0, 18.0)),
    },
    Take {
        name: "paces-front",
        shot: 1,
        start: 0.8,
        step: 1.2,
        extra: &[9.2, 9.3, 9.4, 9.5],
        realtime: Some((4.0, 8.0)),
    },
    Take {
        name: "paces-backlit",
        shot: 2,
        start: 1.8,
        step: 1.0,
        extra: &[9.2, 9.3, 9.4],
        realtime: Some((4.0, 8.0)),
    },
    Take {
        name: "paces-feet",
        shot: 3,
        start: 2.4,
        step: 0.1,
        extra: &[
            5.8, 5.9, 6.0, 6.1, 6.2, 6.3, 9.6, 9.65, 9.7, 9.75, 9.8, 9.85, 9.9, 16.8, 17.2, 17.6,
            18.0, 18.6,
        ],
        realtime: Some((1.0, 18.0)),
    },
    Take {
        name: "fawn-side",
        shot: 4,
        start: 0.8,
        step: 1.2,
        extra: &[9.2, 9.3, 9.4],
        realtime: Some((1.0, 14.0)),
    },
    Take {
        name: "fawn-feet",
        shot: 5,
        start: 2.4,
        step: 0.1,
        extra: &[6.0, 6.1, 6.2, 9.6, 9.7, 9.8],
        realtime: Some((1.0, 6.0)),
    },
    Take {
        name: "drink-side",
        shot: 6,
        start: 18.6,
        step: 0.6,
        extra: &[26.6, 27.0, 27.4, 28.0, 28.6, 29.0, 29.6, 30.4, 31.0],
        realtime: Some((18.0, 14.0)),
    },
    Take {
        name: "drink-backlit",
        shot: 7,
        start: 19.6,
        step: 0.8,
        extra: &[17.6, 18.6, 30.4, 31.6, 32.4],
        realtime: Some((18.0, 9.0)),
    },
    Take {
        name: "drink-feet",
        shot: 8,
        start: 18.6,
        step: 0.5,
        extra: &[25.2, 25.6, 26.0, 31.8, 32.2, 32.6, 33.0, 33.4],
        realtime: Some((30.5, 5.0)),
    },
    Take {
        name: "bed-side",
        shot: 9,
        start: 49.4,
        step: 0.35,
        extra: &[
            37.6, 38.6, 40.0, 42.0, 44.6, 48.0, 54.6, 55.4, 57.0, 58.4, 58.8, 59.2, 59.6, 60.0,
            60.4, 60.8, 61.2, 62.0,
        ],
        realtime: Some((36.0, 27.0)),
    },
    Take {
        name: "bed-fawn",
        shot: 10,
        start: 47.8,
        step: 0.35,
        extra: &[
            38.0, 40.0, 44.0, 53.0, 56.6, 57.2, 57.8, 58.4, 59.0, 59.8, 60.6,
        ],
        realtime: Some((47.0, 13.0)),
    },
    Take {
        name: "bed-backlit",
        shot: 11,
        start: 47.8,
        step: 0.35,
        extra: &[
            38.0, 41.0, 44.0, 53.0, 56.8, 57.4, 58.0, 58.6, 59.2, 59.8, 60.6,
        ],
        realtime: Some((47.0, 6.0)),
    },
    Take {
        name: "hawk-perch",
        shot: 12,
        start: 5.8,
        step: 0.06,
        extra: &[0.5, 1.5, 2.5, 3.5, 4.5],
        realtime: Some((2.0, 6.0)),
    },
    Take {
        name: "hawk-flight",
        shot: 13,
        start: 6.2,
        step: 0.12,
        extra: &[
            8.2, 8.6, 9.0, 9.6, 10.1, 10.4, 10.8, 11.2, 11.6, 12.0, 12.3, 12.6, 12.9,
        ],
        realtime: Some((5.5, 9.5)),
    },
    Take {
        name: "hawk-land",
        shot: 14,
        start: 11.9,
        step: 0.1,
        extra: &[11.6, 13.3, 13.5, 13.7, 13.9, 14.1, 14.4, 15.0, 16.0],
        realtime: Some((10.5, 7.0)),
    },
];

/// Side: the whole route in realtime, and walk to trot fixed. Silhouette: the first steps from
/// standing. Above: the arc, then each turn on the spot. Stop: slowing and settling. Mirror:
/// FAUNA's reflection witness as it was. The ground take (ANIMATION WP2), from 25 s: from the
/// side over the whole course, from the front along the slope, the step and the bank, close on
/// the first animal's feet at the side slope, the step and the bank, and on the first animal
/// while each watches the other walk round and after the target is taken away. The activity take
/// (ANIMATION WP8), from 73 s: the drinker from the side, from across the pool and close on its
/// feet; the lier from the side and close on its feet; the small roe beside the full-size one
/// from the side and close on their feet; the walker from the side, from ahead and close on its
/// feet.
const TAKES: [Take; 20] = [
    Take {
        name: "side",
        shot: 0,
        start: 5.6,
        step: 0.1,
        extra: &[0.8, 2.0, 3.2, 8.6, 11.2, 14.4, 16.8, 20.0, 22.6],
        realtime: Some((0.5, 22.0)),
    },
    Take {
        name: "silhouette",
        shot: 1,
        start: 1.4,
        step: 0.12,
        extra: &[4.0, 6.4, 11.0],
        realtime: Some((1.0, 8.0)),
    },
    Take {
        name: "above",
        shot: 4,
        start: 9.8,
        step: 0.25,
        extra: &[2.6, 6.2, 16.2, 17.0, 19.4, 20.2],
        realtime: Some((9.5, 12.5)),
    },
    Take {
        name: "stop",
        shot: 0,
        start: 12.4,
        step: 0.15,
        extra: &[],
        realtime: None,
    },
    Take {
        name: "turn",
        shot: 4,
        start: 15.6,
        step: 0.35,
        extra: &[],
        realtime: None,
    },
    Take {
        name: "ground-side",
        shot: 5,
        start: 28.0,
        step: 1.6,
        extra: &[50.0, 54.0, 58.0, 62.0, 66.0, 68.5],
        realtime: Some((27.0, 20.0)),
    },
    Take {
        name: "ground-front",
        shot: 6,
        start: 30.6,
        step: 0.5,
        extra: &[40.6, 41.2, 42.4, 43.0, 43.6, 44.4],
        realtime: Some((30.0, 16.0)),
    },
    Take {
        name: "feet",
        shot: 7,
        start: 39.6,
        step: 0.25,
        extra: &[33.0, 34.0, 35.0, 36.0, 44.5, 46.0],
        realtime: Some((38.5, 8.0)),
    },
    Take {
        name: "watch",
        shot: 8,
        start: 49.0,
        step: 1.5,
        extra: &[68.0, 69.5, 70.5],
        realtime: Some((49.0, 21.0)),
    },
    Take {
        name: "mirror",
        shot: 2,
        start: 0.0,
        step: 0.1,
        extra: &[],
        realtime: Some((0.0, 4.1)),
    },
    Take {
        name: "drink-side",
        shot: 9,
        start: 81.8,
        step: 0.25,
        extra: &[
            76.0, 79.0, 87.0, 88.9, 89.0, 89.1, 89.2, 89.3, 89.4, 89.5, 89.6, 89.7, 89.8, 90.0,
            91.0, 93.2, 94.5, 96.8, 96.9, 97.0, 97.1, 97.2, 97.3, 97.4, 97.5, 97.6, 97.7, 97.8,
            98.2, 99.5,
        ],
        realtime: Some((74.0, 30.0)),
    },
    Take {
        name: "drink-front",
        shot: 10,
        start: 74.5,
        step: 0.6,
        extra: &[82.5, 84.0, 86.0, 89.5, 90.5, 92.0, 95.0, 97.5, 98.5],
        realtime: Some((74.0, 26.0)),
    },
    Take {
        name: "drink-feet",
        shot: 11,
        start: 96.6,
        step: 0.15,
        extra: &[81.0, 82.6, 83.4, 84.4, 86.0, 89.6, 93.6],
        realtime: Some((80.0, 20.0)),
    },
    Take {
        name: "rest-side",
        shot: 12,
        start: 82.6,
        step: 0.25,
        extra: &[
            86.5, 88.0, 89.2, 89.6, 90.0, 90.4, 90.8, 91.2, 92.0, 94.0, 97.5, 99.0, 102.0,
        ],
        realtime: Some((80.0, 26.0)),
    },
    Take {
        name: "rest-feet",
        shot: 13,
        start: 88.8,
        step: 0.25,
        extra: &[83.0, 83.6, 84.2, 84.8, 85.6, 87.0],
        realtime: Some((82.0, 12.0)),
    },
    Take {
        name: "pair-side",
        shot: 14,
        start: 79.0,
        step: 0.4,
        extra: &[76.0, 77.0, 88.0, 89.5],
        realtime: Some((74.5, 16.0)),
    },
    Take {
        name: "pair-feet",
        shot: 15,
        start: 80.0,
        step: 0.2,
        extra: &[],
        realtime: Some((79.0, 6.0)),
    },
    Take {
        name: "walker-side",
        shot: 16,
        start: 77.0,
        step: 0.25,
        extra: &[
            74.5, 75.5, 82.0, 84.0, 86.0, 86.8, 86.9, 87.0, 87.1, 87.2, 87.3, 87.4, 87.5, 87.6,
            87.7, 87.8, 88.0, 90.9, 91.0, 91.1, 91.2, 91.3, 91.4, 91.5, 91.6, 91.7, 91.8, 92.0,
            94.0, 96.5, 97.0, 97.1, 97.2, 97.3, 97.4, 97.5, 97.6, 97.7, 97.8, 99.0, 103.0,
        ],
        realtime: Some((73.5, 33.0)),
    },
    Take {
        name: "walker-front",
        shot: 17,
        start: 86.4,
        step: 0.2,
        extra: &[76.0, 78.0, 79.0, 80.5, 91.0, 92.0, 96.8, 97.4, 100.0],
        realtime: Some((76.0, 26.0)),
    },
    Take {
        name: "walker-feet",
        shot: 18,
        start: 77.4,
        step: 0.15,
        extra: &[86.6, 87.0, 87.4, 91.0, 91.4, 96.8, 97.2, 97.6],
        realtime: Some((76.0, 24.0)),
    },
];

fn realtime(
    scene: &mut Scene,
    device: &wgpu::Device,
    stats: &Mutex<CookedStats>,
    directory: &Path,
    shot: usize,
    (start, seconds): (f32, f32),
) -> Outcome {
    fs::create_dir(directory)?;
    let mut ledger = ledger(directory)?;
    let mut clock = OpportunityClock::new(Instant::now(), 30, Timebase::Elapsed)?;
    let mut pending = BTreeMap::new();
    let mut count = 0;
    loop {
        let next = clock.next_opportunity();
        let elapsed = next.scenario_time.as_secs_f32();
        // A late opportunity may fall beyond the last legal sample on a short route.
        // Stop at the take boundary without changing the elapsed clock.
        if elapsed >= seconds && (super::herd::enabled() || super::route::gather::enabled()) {
            break;
        }
        drain(scene, directory, &mut ledger, &mut pending)?;
        // Leave headroom in the tap. A busy readback costs a real opportunity.
        if pending.len() < 3 {
            parameters(scene, shot, start + elapsed)?;
            if scene.step_for(&next)?.submitted {
                let order = scene.last_submission().ok_or("missing submission number")?;
                pending.insert(
                    order,
                    (
                        next.index as usize,
                        start + elapsed,
                        next.skipped_before,
                        animation(stats)?,
                    ),
                );
                count += 1;
            }
        }
        // Preserve the actual elapsed samples. Under contention, keep observing
        // complete loops before invoking the minimum visual coverage guard.
        if (elapsed >= seconds && count >= 18) || elapsed >= 2.0 * seconds {
            break;
        }
    }
    wait(device)?;
    let start = Instant::now();
    while !pending.is_empty() {
        drain(scene, directory, &mut ledger, &mut pending)?;
        if start.elapsed() > Duration::from_secs(8) {
            return Err("uncollected realtime submissions".into());
        }
        if !pending.is_empty() {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    if count < 18 {
        return Err(format!("only {count} realtime submissions").into());
    }
    Ok(())
}

type PendingImages = BTreeMap<u64, (usize, f32, u32, AnimationStats)>;

fn drain(
    scene: &mut Scene,
    directory: &Path,
    ledger: &mut BufWriter<File>,
    pending: &mut PendingImages,
) -> Outcome {
    while scene.completed()?.is_some() {}
    while let Some(image) = scene.image()? {
        let (index, time, skipped, animation) = pending
            .remove(&image.sample.submission_order)
            .ok_or("untracked realtime submission")?;
        save(directory, ledger, &image, index, time, skipped, animation)?;
        scene.recycle(image);
    }
    Ok(())
}

fn animation(stats: &Mutex<CookedStats>) -> Result<AnimationStats, Box<dyn Error>> {
    Ok(stats.lock().map_err(|_| "animation observation")?.animation)
}

fn parameters(scene: &mut Scene, shot: usize, time: f32) -> Outcome {
    scene.parameters(&format!(
        r#"{{"clearing.shot":{shot},"clearing.sample":{time}}}"#
    ))?;
    Ok(())
}

fn wait(device: &wgpu::Device) -> Outcome {
    device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: Some(Duration::from_secs(12)),
    })?;
    Ok(())
}

fn submitted(scene: &mut Scene, device: &wgpu::Device) -> Result<SubmittedImage, Box<dyn Error>> {
    wait(device)?;
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(12) {
        while scene.completed()?.is_some() {}
        if let Some(image) = scene.image()? {
            return Ok(image);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    Err("T2 submitted image timed out".into())
}

fn ledger(directory: &Path) -> std::io::Result<BufWriter<File>> {
    let mut ledger = BufWriter::new(File::create(directory.join("frames.csv"))?);
    writeln!(
        ledger,
        "file,opportunity,scenario_seconds,skipped,submission,tick,alpha,submitted_elapsed_ns,main,secondary,secondary_only,sampled_joints,palette_bytes,locomotion_poses,legs_solved,near,mid,far,record_bytes,far_poses,far_palette_bytes"
    )?;
    Ok(ledger)
}

fn save(
    directory: &Path,
    ledger: &mut BufWriter<File>,
    image: &SubmittedImage,
    index: usize,
    time: f32,
    skipped: u32,
    animation: AnimationStats,
) -> Outcome {
    let file = format!("{index:04}.rgba");
    fs::write(directory.join(&file), &image.rgba)?;
    writeln!(
        ledger,
        "{file},{index},{time},{skipped},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
        image.sample.submission_order,
        image.sample.tick,
        image.sample.presentation_alpha,
        image.submitted_elapsed.as_nanos(),
        animation.main_instances,
        animation.secondary_instances,
        animation.secondary_only_instances,
        animation.sampled_joints,
        animation.palette_bytes,
        animation.locomotion_poses,
        animation.legs_solved,
        animation.near_instances,
        animation.mid_instances,
        animation.far_instances,
        animation.record_bytes,
        animation.far_poses,
        animation.far_palette_bytes,
    )?;
    Ok(())
}

/// Keep the world and camera fixed while varying only the mirror request.
/// Observe the first submitted sample after each change.
fn shadow_reach(
    scene: &mut Scene,
    device: &wgpu::Device,
    stats: &Mutex<CookedStats>,
    output: &Path,
) -> Outcome {
    let knob = scene
        .host()
        .quality_knobs()
        .into_iter()
        .find(|k| k.name.ends_with("view Sun reach metres"))
        .ok_or("pool reach control")?;
    let mut log = File::create(output.join("reach.txt"))?;
    let cascades = scene
        .host()
        .quality_knobs()
        .into_iter()
        .find(|k| k.name.ends_with("view Sun cascade count"))
        .ok_or("pool cascades control")?;
    scene
        .host_mut()
        .set_quality_knob(&cascades.name, 2)
        .map_err(|e| format!("{e:?}"))?;
    let mut witnessed = false;
    for time in [1., 5., 8.] {
        parameters(scene, 2, time)?;
        for (i, reach) in [512, 512, 16, 512, 32, 512, 64, 512, 128, 512]
            .into_iter()
            .enumerate()
        {
            scene
                .host_mut()
                .set_quality_knob(&knob.name, reach)
                .map_err(|e| format!("{e:?}"))?;
            let start = Instant::now();
            while !scene.step()?.submitted {
                wait(device)?;
                if start.elapsed() > Duration::from_secs(8) {
                    return Err("reach sample not submitted".into());
                }
            }
            wait(device)?;
            while scene.completed()?.is_some() {}
            let a = animation(stats)?;
            writeln!(
                log,
                "time {time} submission {:?} reach {reach} near {} mid {} far {} shadow-only change {:?}",
                scene.last_submission(),
                a.near_instances,
                a.mid_instances,
                a.far_instances,
                a.shadow_tier_change
            )?;
            witnessed |= i >= 2 && a.shadow_tier_change.is_some();
        }
    }
    if !witnessed {
        return Err("no shadow-only tier change on first submission".into());
    }
    Ok(())
}
