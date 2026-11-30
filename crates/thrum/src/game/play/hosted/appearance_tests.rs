//! Metal submitted-output diagnostic. The proof driver cooks its fixture first.

#[cfg(target_os = "macos")]
use std::{path::Path, time::Duration};

#[cfg(target_os = "macos")]
use thrum_app::{Game as _, offscreen::Offscreen};
#[cfg(target_os = "macos")]
use thrum_render::{
    capabilities::{DeviceRecipe, OpenedDevice},
    runtime::SubmittedImage,
    synthetic::CaptureSource,
};

#[cfg(target_os = "macos")]
use super::{Assets, Hosted, ScreenEdits};
#[cfg(target_os = "macos")]
use crate::prelude::*;

#[cfg(target_os = "macos")]
#[derive(Clone, Copy, Default)]
struct Witness {
    screen_seconds: f32,
    scene_seconds: f32,
    flashes: u32,
    transforms: u32,
}

#[cfg(target_os = "macos")]
fn dress(
    frame: Frame,
    players: Players<'_>,
    mut shown: Shown<'_, Sprite>,
    mut witness: Screen<'_, Witness>,
) {
    witness.screen_seconds = frame.seconds();
    witness.scene_seconds = frame.in_scene();
    if let Some(hero) = players.character(Player::FIRST) {
        let mut sprite = shown.of(hero);
        if frame.seconds() > 0.94 && witness.flashes == 0 {
            sprite.flash(seconds(0.3));
            witness.flashes += 1;
        }
        if frame.seconds() > 1.04 && witness.transforms == 0 {
            sprite.scale(2.0);
            sprite.offset([1.25, 0.0]);
            witness.transforms += 1;
        }
    }
}

#[cfg(target_os = "macos")]
fn proof_scene(scene: &mut Scene) {
    scene.background(Color::NIGHT);
    scene.camera(Camera2d::exactly(8.0, 4.0));
    scene
        .players()
        .spawn(|| (Transform2d::at(-2, 0), Sprite::named("mark/marked")));
    scene.rules(move_sprite);
    scene.each_frame(dress);
}

#[cfg(target_os = "macos")]
fn move_sprite(mut actors: Query<'_, (&Sprite, &mut Transform2d)>) {
    for (_, at) in &mut actors {
        at.position.x += num(0.25);
    }
}

#[cfg(target_os = "macos")]
fn observed(host: &Offscreen<Hosted>) -> Witness {
    host.host()
        .source()
        .game
        .lock()
        .expect("proof game")
        .screen
        .value::<Witness>()
        .expect("proof frame function ran")
}

#[cfg(target_os = "macos")]
fn readback(
    host: &mut Offscreen<Hosted>,
) -> std::result::Result<SubmittedImage, Box<dyn std::error::Error>> {
    super::super::mac::wait_frames(host)?;
    let limit = std::time::Instant::now() + Duration::from_secs(8);
    while std::time::Instant::now() < limit {
        host.completed()?;
        if let Some(image) = host.image()? {
            return Ok(image);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    Err("no submitted image".into())
}

#[cfg(target_os = "macos")]
#[expect(clippy::cast_precision_loss, reason = "proof coordinates fit a float")]
fn verify_picture(
    host: &Offscreen<Hosted>,
    image: &SubmittedImage,
    path: &Path,
    offset: f64,
    width: usize,
    mark: [u8; 4],
) -> std::result::Result<String, Box<dyn std::error::Error>> {
    assert_eq!(image.pixel_source, CaptureSource::Sdr);
    let alpha = image.sample.presentation_alpha;
    assert!((0.05..0.95).contains(&alpha), "{alpha}");
    let stats = image.sample.sprites.expect("sprite pass recorded");
    assert_eq!(
        stats.world_rows,
        1,
        "{stats:?}, retained order {:?}",
        host.host().sprite_world_order()
    );
    assert_eq!(stats.dropped_appearance_changes, 0);
    assert_eq!(stats.pending_sheet_rows, 0);

    let source = host.host().source();
    let world = source.world_rows.borrow();
    let admitted = &world.visible_sprites[0];
    assert_eq!(host.host().sprite_world_order(), Some(&[admitted.slot][..]));
    let row = world.sprites[(admitted.slot - world.sprite_slot_start) as usize]
        .expect("retained sprite row");
    let from = row.previous.expect("previous published pose").position;
    let to = row.current.position;
    assert!(from[0] < to[0]);
    let tick = world.endpoint.expect("extracted publication").0.tick;
    assert_eq!(image.sample.tick, tick);
    let game = source.game.lock().expect("proof game");
    let witness = game
        .screen
        .value::<Witness>()
        .expect("proof frame function ran");
    let state = &game.authority.state;
    let scene_tick = state.tick_number(tick).saturating_sub(state.scene_entered);
    let sampled_time = (scene_tick as f32 - 1.0 + alpha) / 10.0;
    assert!((witness.scene_seconds - sampled_time).abs() < 0.0001);
    assert_eq!((witness.flashes, witness.transforms), (1, 1));

    let pixels = image.rgba.as_chunks::<4>().0;
    let mut bounds = [320, 160, 0, 0];
    for (index, pixel) in pixels.iter().enumerate() {
        if *pixel != pixels[0] {
            let (x, y) = (index % 320, index / 320);
            bounds = [
                bounds[0].min(x),
                bounds[1].min(y),
                bounds[2].max(x),
                bounds[3].max(y),
            ];
        }
    }
    assert_eq!(
        [bounds[2] + 1 - bounds[0], bounds[3] + 1 - bounds[1]],
        [width; 2]
    );
    let centre = [
        (bounds[0] + bounds[2]).div_ceil(2),
        (bounds[1] + bounds[3]).div_ceil(2),
    ];
    let pivot_x = 160.0 + (from[0] + f64::from(alpha) * (to[0] - from[0]) + offset) * 40.0;
    assert!(
        (centre[0] as f64 - pivot_x).abs() < 1.1,
        "{centre:?}, {pivot_x}"
    );
    assert_eq!(centre[1], 80);
    assert_eq!(pixels[centre[1] * 320 + centre[0]], mark);
    assert_eq!(pixels[bounds[1] * 320 + bounds[0]], pixels[0]);

    image::save_buffer(path, &image.rgba, 320, 160, image::ColorType::Rgba8)?;
    Ok(format!(
        "{} screen_seconds={:.2} pair={}-{} from={from:?} to={to:?} alpha={alpha:.6} submission={} bounds={bounds:?} pivot={centre:?} marking={mark:?} T2={}",
        path.display(),
        witness.screen_seconds,
        tick - 1,
        tick,
        image.sample.submission_order,
        thrum_asset::ContentHash::of(&image.rgba),
    ))
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "diagnostic: cooks a sprite and records Metal submissions"]
fn retained_sprite_appearance() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let output = std::path::PathBuf::from(std::env::var_os("THRUM_SPRITE_PROOF_OUTPUT").unwrap());
    let module = crate::RulesModule::declared(
        "",
        "",
        None,
        None,
        (None, None, "sprite-appearance-proof", None),
    );
    let assets = Assets::load(module)?;
    let game = Game::new("Sprite appearance")
        .max_entities(8)
        .tick_rate(10)
        .scene(proof_scene)
        .test()?;
    assets.verify(&game)?;
    let cooked = assets.store.clone().map(Into::into);
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    println!("device={}", capabilities.adapter().name);
    let mut host = Offscreen::new(
        Hosted::new(game, assets, cooked),
        &device,
        &capabilities,
        &queue,
        [320, 160],
    )?;
    for frame in 0..10 {
        host.step_at(Duration::from_millis(100 * frame))?;
        super::super::mac::wait_frames(&mut host)?;
    }
    host.enable_capture(1)?;
    let prior = host.last_submission().expect("warmup submitted a picture");
    let drop_time = Duration::from_millis(950);
    let frame_host = host.host_mut();
    Hosted::apply(frame_host, ScreenEdits)?;
    let dropped = frame_host.advance(drop_time)?.encode_scene()?.skip();
    assert!(dropped.dropped_view && !dropped.submitted);
    let _ = Hosted::readback(frame_host);
    assert_eq!(host.last_submission(), Some(prior));
    let witness = observed(&host);
    assert_eq!((witness.flashes, witness.transforms), (1, 0));
    println!(
        "discarded at screen_seconds={:.2}, publication={}, last submission={prior}",
        witness.screen_seconds, dropped.tick
    );

    assert!(
        host.step_at(drop_time + Duration::from_millis(100))?
            .submitted
    );
    assert!((observed(&host).screen_seconds - witness.screen_seconds - 0.1).abs() < 0.0001);
    let lit = readback(&mut host)?;
    assert_eq!(lit.sample.submission_order, prior + 1);
    let lit_witness = verify_picture(
        &host,
        &lit,
        &output.join("flash-at-0.10.png"),
        1.25,
        80,
        [255; 4],
    )?;
    println!("{lit_witness}");
    host.recycle(lit);

    assert!(
        host.step_at(drop_time + Duration::from_millis(310))?
            .submitted
    );
    assert!((observed(&host).screen_seconds - witness.screen_seconds - 0.31).abs() < 0.0001);
    let expired = readback(&mut host)?;
    assert_eq!(expired.sample.submission_order, prior + 2);
    let expired_witness = verify_picture(
        &host,
        &expired,
        &output.join("flash-at-0.31.png"),
        0.0,
        40,
        [0, 0, 0, 255],
    )?;
    println!("{expired_witness}");
    Ok(())
}
