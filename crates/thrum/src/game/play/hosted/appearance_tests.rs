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
        .borrow_mut()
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
    let game = source.game.borrow_mut();
    let hero = game.character(Player::FIRST)?;
    let handle = game.runtime.handle(hero.stable()).expect("live character");
    let page = game.runtime.latest().expect("published pair");
    let from = super::sprite_pose(
        page.previous_component::<super::Stored<Transform2d>>(handle)
            .unwrap()
            .0,
    )
    .position;
    let to = super::sprite_pose(
        page.component::<super::Stored<Transform2d>>(handle)
            .unwrap()
            .0,
    )
    .position;
    assert!(from[0] < to[0]);
    let tick = page.id().tick;
    assert_eq!(image.sample.tick, tick);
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
        Hosted::new(game, assets, cooked)?,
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
    Hosted::apply(frame_host, ScreenEdits::default())?;
    let dropped = frame_host.advance(drop_time)?.encode_scene()?.skip();
    assert!(dropped.dropped_view && !dropped.submitted);
    drop(Hosted::readback(frame_host));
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
    prove_sparse_extraction(&device, &queue, &capabilities, module)?;
    prove_full_tile_pool(&device, &queue, &capabilities, module)?;
    prove_replacement_camera(&device, &queue, &capabilities, module, &output)?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn replace_character(
    tick: Tick,
    mut actors: Query<'_, (Entity, &mut Transform2d), With<Player>>,
    mut entities: Entities<'_>,
    mut players: PlayersMut<'_>,
) {
    let tick = tick.number();
    for (entity, at) in &mut actors {
        if tick == Tick::test(2).number() {
            at.teleport(vec2(2.5, 0));
        } else if tick == Tick::test(4).number() {
            entities.despawn(entity);
        } else if tick >= Tick::test(7).number() {
            at.position.x += num(1.0);
        }
    }
    if tick == Tick::test(6).number() {
        players.respawn(Player::FIRST);
    }
}

#[cfg(target_os = "macos")]
fn prove_replacement_camera(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    capabilities: &thrum_render::capabilities::DeviceCapabilities,
    module: crate::RulesModule,
    output: &Path,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let game = Game::new("Follow a replacement character")
        .max_entities(4)
        .tick_rate(10)
        .scene(|scene: &mut Scene| {
            scene.background(Color::NIGHT);
            scene.camera(
                Camera2d::exactly(8.0, 4.0)
                    .following_my_character()
                    .damping(seconds(0.5)),
            );
            scene
                .players()
                .spawn(|| (Transform2d::ORIGIN, Shape2d::circle(0.8).color(Color::GREY)));
            scene.rules(replace_character);
        })
        .test()?;
    let original = game.character(Player::FIRST)?;
    let mut host = Offscreen::new(
        Hosted::new(game, Assets::load(module)?, None)?,
        device,
        capabilities,
        queue,
        [320, 160],
    )?;
    super::super::mac::settle(&mut host, Duration::ZERO)?;
    host.enable_capture(1)?;
    for millis in [0, 100, 200, 300, 400, 500, 600, 750] {
        assert!(host.step_at(Duration::from_millis(millis))?.submitted);
        let image = readback(&mut host)?;
        let tick = image.sample.tick;
        assert_eq!(tick, millis / 100);
        if (2..=7).contains(&tick) {
            let game = host.host().source().game.borrow_mut();
            let actor = game.players().character(Player::FIRST);
            let centre = game.screen.value::<Camera2d>().unwrap().centre;
            match tick {
                2 | 3 => assert_eq!((actor, centre), (Some(original), [2.5, 0.0])),
                4 | 5 => assert_eq!((actor, centre), (None, [2.5, 0.0])),
                6 => {
                    assert!(actor.is_some_and(|entity| entity != original));
                    assert_eq!(centre, [0.0, 0.0]);
                    let pixels = image.rgba.as_chunks::<4>().0;
                    let xs = pixels
                        .iter()
                        .enumerate()
                        .filter(|&(_, pixel)| *pixel != pixels[0])
                        .map(|(index, _)| index % 320);
                    assert_eq!(xs.clone().min().unwrap() + xs.max().unwrap(), 319);
                    image::save_buffer(
                        output.join("replacement-centred.png"),
                        &image.rgba,
                        320,
                        160,
                        image::ColorType::Rgba8,
                    )?;
                }
                7 => assert!(
                    (0.0..image.sample.presentation_alpha).contains(&centre[0]) && centre[0] > 0.0
                ),
                _ => unreachable!(),
            }
            println!(
                "replacement camera: tick={tick} actor={actor:?} centre={centre:?} alpha={:.6} submission={}",
                image.sample.presentation_alpha, image.sample.submission_order
            );
        }
        host.recycle(image);
    }
    Ok(())
}

#[cfg(target_os = "macos")]
#[derive(Content)]
struct Floor(Tilemap);

#[cfg(target_os = "macos")]
#[derive(Resource, Default)]
struct ReplaceFloor(Option<LevelPiece>);

#[cfg(target_os = "macos")]
fn sparse_scene(scene: &mut Scene) {
    scene.camera(Camera2d::exactly(8.0, 4.0));
    scene.tiles(Tileset::new("mark").draws('#', "floor"));
    scene.on_enter(
        |floor: Content<'_, Floor>,
         mut level: LevelMut2d<'_>,
         mut entities: Entities<'_>,
         mut replace: ResMut<'_, ReplaceFloor>| {
            let map = &floor.get(test_id("floor")).0;
            level.add_tiles(map, vec2(-3, -1));
            replace.0 = Some(level.add_tiles(map, vec2(2, -1)).piece());
            entities.spawn((Transform2d::at(-2, 1), Shape2d::circle(0.5)));
            entities.spawn((Transform2d::at(2, 1), Shape2d::circle(0.5)));
            entities.spawn((Transform2d::ORIGIN, Sprite::named("mark/marked")));
        },
    );
    scene.rules((
        move_sprite,
        |tick: Tick,
         floor: Content<'_, Floor>,
         mut level: LevelMut2d<'_>,
         mut replace: ResMut<'_, ReplaceFloor>| {
            if tick.number() == Tick::test(2).number() {
                assert!(level.remove(replace.0.take().unwrap()));
                replace.0 = Some(
                    level
                        .add_tiles(&floor.get(test_id("floor")).0, vec2(3, -1))
                        .piece(),
                );
            }
        },
    ));
}

/// A level with more tiles than the scene draws says so once, and draws the rest.
#[cfg(target_os = "macos")]
fn prove_full_tile_pool(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    capabilities: &thrum_render::capabilities::DeviceCapabilities,
    module: crate::RulesModule,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let assets = Assets::load(module)?;
    let cooked = assets.store.clone().map(Into::into);
    let wide = Game::new("Too many tiles")
        .resource(ReplaceFloor::default())
        .tick_rate(10)
        .max_entities(8)
        .scene(|scene: &mut Scene| {
            scene.camera(Camera2d::exactly(8.0, 4.0));
            scene.tiles(Tileset::new("mark").draws('#', "floor"));
            scene.on_enter(|floor: Content<'_, Floor>, mut level: LevelMut2d<'_>| {
                level.add_tiles(&floor.get(test_id("floor")).0, vec2(-3, -1));
            });
        })
        .test_setup()
        .with_content("floor", Floor(Tilemap::from_rows(vec!["#".repeat(64); 64])))
        .start()?;
    assets.verify(&wide)?;
    let room = 8 + 2048 + wide.max_particle_capacity();
    let mut host = Offscreen::new(
        Hosted::new(wide, assets, cooked)?,
        device,
        capabilities,
        queue,
        [160, 80],
    )?;
    super::super::mac::settle(&mut host, Duration::ZERO)?;
    for tick in 0..4 {
        assert!(host.step_at(Duration::from_millis(tick * 100))?.submitted);
        super::super::mac::wait_frames(&mut host)?;
    }
    let source = host.host().source();
    let said = source.game.borrow_mut().screen().diagnostics().join("\n");
    let expected = format!(
        "T0317: {} tiles past the scene's limit of {room}",
        4096 - room
    );
    assert_eq!(said.matches("T0317").count(), 1, "{said}");
    assert!(said.contains(&expected), "{said}");
    Ok(())
}

#[cfg(target_os = "macos")]
fn prove_sparse_extraction(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    capabilities: &thrum_render::capabilities::DeviceCapabilities,
    module: crate::RulesModule,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let assets = Assets::load(module)?;
    let cooked = assets.store.clone().map(Into::into);
    let game = Game::new("Sparse extraction")
        .resource(ReplaceFloor::default())
        .tick_rate(10)
        .max_entities(8)
        .scene(sparse_scene)
        .test_setup()
        .with_content("floor", Floor(Tilemap::from_rows(["#"])))
        .start()?;
    assets.verify(&game)?;
    let mut host = Offscreen::new(
        Hosted::new(game, assets, cooked)?,
        device,
        capabilities,
        queue,
        [160, 80],
    )?;
    super::super::mac::settle(&mut host, Duration::ZERO)?;
    for (tick, expected) in [
        (0, [3, 2, 2]),
        (1, [1, 2, 0]),
        (2, [1, 2, 1]),
        (3, [1, 2, 0]),
    ] {
        let report = host.step_at(Duration::from_millis(tick * 100))?;
        assert!(report.submitted);
        super::super::mac::wait_frames(&mut host)?;
        let retained = host.host().source().retained.borrow();
        let work = retained.work;
        println!(
            "tick={tick} patch={} entity_slots_visited={} loaded_tile_layers={} tile_layers_extracted={}",
            retained.patch, work[0], work[1], work[2]
        );
        assert_eq!(work, expected, "tick {tick}");
        assert_eq!(host.host().sprite_world_order().unwrap().len(), 5);
    }
    Ok(())
}
