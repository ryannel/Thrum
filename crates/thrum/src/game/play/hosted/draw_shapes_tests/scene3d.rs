//! The 3D half of the drawing proof: the play host draws a 3D scene of the public SDK in
//! submitted Metal pixels, shows a late look and a frame function's change in the very next
//! picture, runs its frame functions once for each picture and keeps its world and view through
//! a reload.
use std::{
    fmt::Write as _,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
    time::Duration,
};

use thrum_app::offscreen::Offscreen;
use thrum_render::capabilities::OpenedDevice;

#[cfg(feature = "dev")]
use super::super::reload::install_program;
use super::{
    super::{super::super::assets::Assets, Hosted, sprite_looks_tests::readback},
    Image, Outcome,
};
use crate::{TestGame, prelude::*};

const EXTENT: [u32; 2] = [320, 180];

#[derive(Component)]
struct Post;

/// What the screen does, set from outside between pictures.
#[derive(Clone, Default)]
struct Screenplay {
    pictures: Arc<AtomicU32>,
    act: Arc<AtomicU32>,
}

const SOLID: Layer = Layer::new("solid");

const PLAIN: u32 = 0;
const HIDDEN: u32 = 1;
const GLOWING: u32 = 2;

fn game(play: &Screenplay, capacity: u32) -> Game {
    let play = play.clone();
    Game::new("Solids")
        .max_entities(capacity)
        .tick_rate(10)
        .scene(move |scene: &mut Scene| {
            let play = play.clone();
            scene.sky(Sky::clear().sun(50.0, 160.0));
            scene.ground(Ground::flat().material(Color::GREEN));
            scene.camera(Camera3d::looking_at([0.0, 2.0, 8.0], [0.0, 1.0, 0.0]).fov(40.0));
            scene.each_frame(
                move |posts: Query<'_, Entity, With<Post>>, mut shown: Shown<'_, Model>| {
                    play.pictures.fetch_add(1, Relaxed);
                    for post in &posts {
                        let mut post = shown.of(post);
                        match play.act.load(Relaxed) {
                            HIDDEN => post.hide(),
                            GLOWING => post.material(Material::glowing(Color::RED)),
                            _ => {}
                        }
                    }
                },
            );
        })
}

type Host = Offscreen<Hosted>;

fn open(game: TestGame, device: &OpenedDevice) -> Outcome<Host> {
    Ok(Offscreen::new(
        Hosted::new(game, Assets::default(), None)?,
        &device.device,
        &device.capabilities,
        &device.queue,
        EXTENT,
    )?)
}

/// Draw one picture and read it back.
fn picture(host: &mut Host, millis: u64, output: &std::path::Path, name: &str) -> Outcome<Image> {
    assert!(host.step_at(Duration::from_millis(millis))?.submitted);
    let submitted = readback(host)?;
    let path = output.join(format!("solids_{name}.png"));
    image::save_buffer(
        path,
        &submitted.rgba,
        EXTENT[0],
        EXTENT[1],
        image::ColorType::Rgba8,
    )?;
    Ok(Image {
        extent: EXTENT,
        rgba: submitted.rgba,
    })
}

fn spawn(host: &mut Host, what: impl Spawn) -> Outcome {
    let source = host.host().source();
    source.game.borrow_mut().spawn(what)?;
    Ok(())
}

/// Which of red, green and blue a pixel is, when one stands clear of the others.
fn hue([r, g, b]: [u8; 3]) -> &'static str {
    let clear = |a: u8, b: u8, c: u8| a > 60 && f32::from(a) > 1.4 * f32::from(b.max(c));
    if clear(r, g, b) {
        "red"
    } else if clear(g, r, b) {
        "green"
    } else if clear(b, r, g) {
        "blue"
    } else {
        "none"
    }
}

/// The middle of the picture, where the late post stands.
const POST: [u32; 2] = [160, 92];

pub(super) fn check(device: &OpenedDevice, output: &std::path::Path, log: &mut String) -> Outcome {
    let play = Screenplay::default();
    let pictures = || play.pictures.load(Relaxed);
    let mut host = open(game(&play, 64).test()?, device)?;
    assert_eq!(pictures(), 0, "preparing a window draws no picture");
    host.enable_capture(1)?;
    let at_post = |image: &Image| image.px(POST[0], POST[1]);

    let empty = picture(&mut host, 100, output, "empty")?;
    assert_eq!(pictures(), 1, "one picture runs the frame functions once");
    drop(host.host().device_prepare_inputs()?);
    assert_eq!(pictures(), 1, "a replacement device draws no picture");
    for extent in [[160, 90], EXTENT] {
        assert!(host.host_mut().resize_scene_surface(extent)?);
    }
    assert_eq!(pictures(), 1, "a resize draws no picture");
    assert_eq!(hue(at_post(&empty)), "green", "{:?}", at_post(&empty));

    // A colour, shape and material no picture has shown, first spawned late.
    let post = Model::cuboid(1.2, 2, 1.2)
        .standing()
        .material(Material::matte(Color::BLUE));
    spawn(&mut host, (Transform3d::ORIGIN, Post, post))?;
    let late = picture(&mut host, 200, output, "late")?;
    assert_eq!(hue(at_post(&late)), "blue", "{:?}", at_post(&late));
    let sky = late.px(160, 6);
    assert!(sky[2] > sky[0] && sky[2] > 90, "the sky is blue: {sky:?}");

    // The next pictures fall within the same tick: only the screen changes.
    play.act.store(GLOWING, Relaxed);
    let glowing = picture(&mut host, 220, output, "glowing")?;
    assert_eq!(hue(at_post(&glowing)), "red", "{:?}", at_post(&glowing));
    play.act.store(HIDDEN, Relaxed);
    let hidden = picture(&mut host, 240, output, "hidden")?;
    assert_eq!(hue(at_post(&hidden)), "green", "{:?}", at_post(&hidden));
    play.act.store(PLAIN, Relaxed);
    let again = picture(&mut host, 260, output, "again")?;
    assert_eq!(hue(at_post(&again)), "blue", "{:?}", at_post(&again));
    assert_eq!(pictures(), 5);

    let run = |host: &mut Host, change: fn(LevelMut3d<'_>)| {
        host.host().source().game.borrow_mut().run(change)
    };
    // A piece of the level is drawn from the tick it is put in to the tick it is taken out.
    run(&mut host, |mut level| {
        level.add(
            Model::cuboid(1, 2, 1).material(Color::RED),
            vec3(0, 1, 3),
            SOLID,
        );
    })?;
    let piece = picture(&mut host, 300, output, "level_piece")?;
    assert_eq!(hue(at_post(&piece)), "red", "{:?}", at_post(&piece));
    run(&mut host, |mut level| level.clear())?;
    let cleared = picture(&mut host, 400, output, "level_cleared")?;
    assert_eq!(hue(at_post(&cleared)), "blue", "{:?}", at_post(&cleared));
    // A slope that no picture has shown covers the post at once.
    run(&mut host, |mut level| {
        let slope = Terrain::from_heights([[3.0, 3.0], [0.2, 0.2]], 4);
        level.load(&slope.material(Color::RED), SOLID);
    })?;
    let slope = picture(&mut host, 500, output, "terrain")?;
    assert_eq!(hue(at_post(&slope)), "red", "{:?}", at_post(&slope));
    run(&mut host, |mut level| level.clear())?;

    // A part is drawn at its place on its parent.
    let part = |mut entities: Entities<'_>| {
        let part = entities.spawn((Model::cuboid(1, 2, 1).material(Color::RED),));
        let parent = entities.spawn((Transform3d::at(3, 0, 3),));
        let place = Transform3d::at(-3, 1, 0);
        entities.attach(part).to(parent).keep_local(place);
        parent
    };
    let parent = host.host().source().game.borrow_mut().run(part)?;
    let part = picture(&mut host, 600, output, "part")?;
    assert_eq!(hue(at_post(&part)), "red", "{:?}", at_post(&part));
    host.host().source().game.borrow_mut().despawn(parent)?;
    assert_eq!(pictures(), 9);

    #[cfg(feature = "dev")]
    {
        let reloaded = game(&play, 128).test()?;
        install_program(host.host_mut(), reloaded, Assets::default(), false)?;
        assert_eq!(pictures(), 9, "a reload draws no picture of its own");
        spawn(&mut host, (Transform3d::ORIGIN, Post, post))?;
        let after = picture(&mut host, 700, output, "reloaded")?;
        assert_eq!(hue(at_post(&after)), "blue", "{:?}", at_post(&after));
        assert_eq!(pictures(), 10);
    }
    check_level_model(device, output)?;
    writeln!(
        log,
        "3D solids: late look, screen looks, one frame pass a picture, a level, a part and a level's own model OK"
    )?;
    Ok(())
}

/// A model file that the level holds is drawn in its own colours, where and as large as it was
/// placed: one that stands when the scene opens, and one that comes later.
fn check_level_model(device: &OpenedDevice, output: &std::path::Path) -> Outcome {
    // A post one metre wide and two high, blue in its lower half and red in its upper.
    const FILE: ModelAsset = ModelAsset::new("looks/post", [-0.5, 0.0, -0.5], [0.5, 2.0, 0.5]);
    // A game's generated catalog does this when it lists a model.
    crate::__derive::link_models();
    let assets = super::super::sprite_looks_tests::cooked()?;
    let game = Game::new("Posts")
        .tick_rate(10)
        .scene(|scene: &mut Scene| {
            scene.sky(Sky::clear().sun(50.0, 160.0));
            scene.ground(Ground::flat().material(Color::GREEN));
            scene.camera(Camera3d::looking_at([0.0, 1.0, 9.0], [0.0, 1.0, 0.0]).fov(40.0));
            scene.on_enter(|mut level: LevelMut3d<'_>| {
                level.place(Model::new(FILE), vec3(-2, 0, 0));
            });
        })
        .test()?;
    assets.verify(&game)?;
    let store = assets.store.clone().map(Into::into);
    let mut host = Offscreen::new(
        Hosted::new(game, assets, store)?,
        &device.device,
        &device.capabilities,
        &device.queue,
        EXTENT,
    )?;
    // The store hands the file over in the first pictures.
    for millis in [0, 20, 40, 60] {
        host.step_at(Duration::from_millis(millis))?;
        super::super::super::mac::wait_frames(&mut host)?;
    }
    host.enable_capture(1)?;
    // The picture is 6.55 m high at the posts: 27.5 pixels to a metre, and the eye at 1 m.
    let [left, right] = [105, 215];
    let halves = |image: &Image, x: u32| [104, 76].map(|y| hue(image.px(x, y)));
    let stood = picture(&mut host, 100, output, "level_model")?;
    assert_eq!(
        halves(&stood, left),
        ["blue", "red"],
        "the model's own colours"
    );
    assert_ne!(
        halves(&stood, right),
        ["blue", "red"],
        "nothing stands there yet"
    );
    host.host()
        .source()
        .game
        .borrow_mut()
        .run(|mut level: LevelMut3d<'_>| {
            level.place(Model::new(FILE), Transform3d::at(2, 0, 0).scaled(1.5));
        })?;
    let both = picture(&mut host, 200, output, "level_models")?;
    for x in [left, right] {
        assert_eq!(halves(&both, x)[0], "blue", "at {x}");
    }
    // The larger one is red at 2.5 m, where the other has ended.
    assert_eq!(hue(both.px(right, 49)), "red");
    assert_ne!(hue(both.px(left, 49)), "red");
    Ok(())
}
