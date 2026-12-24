//! The 2D camera rig: bounds, a dead zone, a lead and a shake, read from the test screen.

use std::sync::{Arc, Mutex};

use thrum::{TestGame, prelude::*};

const WALLS: Layer = Layer::new("walls");
const STEP: f64 = 1.0 / 60.0;
const CLOSE: f32 = 1e-3;

#[derive(Component)]
struct Mover;

/// What the rules do to the followed figure this tick.
#[derive(Resource, Default)]
struct Drive {
    velocity: Vec2,
    place: Option<Vec2>,
    teleport: Option<Vec2>,
}

/// What the frame function asks of the camera in the next picture, and what it read.
#[derive(Default)]
struct Asks {
    shake: Option<f32>,
    cut: bool,
    rig: Option<RigChange>,
    read_view: Option<Rect>,
}

type Probe = Arc<Mutex<Asks>>;
type RigChange = Box<dyn FnOnce(&mut Camera2d) + Send>;

fn figure() -> impl Spawn {
    (Mover, Transform2d::at(30, 10))
}

fn drive(
    mut drive: ResMut<'_, Drive>,
    mut movers: Query<'_, (&Mover, &mut Transform2d)>,
    tick: Tick,
) {
    for (_, at) in &mut movers {
        if let Some(point) = drive.teleport {
            at.teleport(point);
        } else if let Some(point) = drive.place {
            at.position = point;
        } else {
            at.position += drive.velocity * tick.dt();
        }
    }
    drive.teleport = None;
    drive.place = None;
}

fn level(mut level: LevelMut2d<'_>) {
    level.add_rect(Rect::new(vec2(0, 0), vec2(60, 20)), WALLS);
}

fn game(camera: Camera2d, probe: &Probe) -> Result<TestGame> {
    let probe = Arc::clone(probe);
    Game::new("Camera rig")
        .resource(Drive::default())
        .scene(move |scene: &mut Scene| {
            scene.tiles(Tileset::new("stone").solid('#', WALLS));
            scene.on_enter(level);
            scene.players().spawn(figure);
            scene.rules(drive);
            scene.camera(camera.following_my_character());
            let probe = Arc::clone(&probe);
            scene.each_frame(move |mut camera: Screen<'_, Camera2d>| {
                let mut asks = probe.lock().expect("camera probe");
                asks.read_view = Some(camera.view());
                if let Some(amount) = asks.shake.take() {
                    camera.shake(amount);
                }
                if std::mem::take(&mut asks.cut) {
                    camera.cut();
                }
                if let Some(change) = asks.rig.take() {
                    change(camera.rig());
                }
            });
        })
        .test()
}

fn probe() -> Probe {
    Arc::new(Mutex::new(Asks::default()))
}

/// One tick and one picture a tick later on the screen's clock.
fn tick(game: &mut TestGame) -> Result<[f32; 4]> {
    game.step()?;
    game.screen().advance(seconds(STEP))?;
    Ok(view(game))
}

fn view(game: &mut TestGame) -> [f32; 4] {
    let shown = game.screen().camera2d().view();
    [shown.min.x, shown.min.y, shown.max.x, shown.max.y].map(float)
}

/// A world number as the test reads it, to a 4096th of a unit.
#[expect(clippy::cast_precision_loss, reason = "test coordinates are small")]
fn float(value: Num) -> f32 {
    (value * 4096).round().to_i32() as f32 / 4096.0
}

fn centre(view: [f32; 4]) -> [f32; 2] {
    [
        f32::midpoint(view[0], view[2]),
        f32::midpoint(view[1], view[3]),
    ]
}

fn figure_at(game: &mut TestGame) -> Result<[f32; 2]> {
    let at = game.run(|movers: Query<'_, (&Mover, &Transform2d)>| {
        movers
            .iter()
            .next()
            .map(|(_, at)| at.position)
            .expect("figure")
    })?;
    Ok([float(at.x), float(at.y)])
}

fn set(game: &mut TestGame, drive: Drive) -> Result {
    game.set_resource(drive)
}

fn inside(view: [f32; 4], area: [f32; 4]) -> bool {
    view[0] >= area[0] - CLOSE
        && view[1] >= area[1] - CLOSE
        && view[2] <= area[2] + CLOSE
        && view[3] <= area[3] + CLOSE
}

/// Whether a view keeps to its bounds: inside them on an axis where they are wider than the
/// view, and centred on them where they are narrower.
fn held(view: [f32; 4], bounds: [f32; 4]) -> bool {
    let middle = centre(view);
    (0..2).all(|axis| {
        let (low, high) = (bounds[axis], bounds[axis + 2]);
        if high - low < view[axis + 2] - view[axis] {
            (middle[axis] - f32::midpoint(low, high)).abs() < CLOSE
        } else {
            view[axis] >= low - CLOSE && view[axis + 2] <= high + CLOSE
        }
    })
}

fn area(rect: Rect) -> [f32; 4] {
    [rect.min.x, rect.min.y, rect.max.x, rect.max.y].map(float)
}

const CAMERAS: [(&str, Camera2d); 3] = [
    ("fit", Camera2d::fit(16.0, 9.0)),
    ("fit_height", Camera2d::fit_height(9.0)),
    ("exactly", Camera2d::exactly(16.0, 9.0)),
];

const WINDOWS: [(&str, [f32; 2]); 3] = [
    ("wide", [1920.0, 1080.0]),
    ("square", [1000.0, 1000.0]),
    ("tall", [1080.0, 1920.0]),
];

/// The figure visits places from ten units past each side of the rectangle to ten units inside it,
/// where a side can hold the view, and a few on the way between, where none does.
fn visits(rect: [f32; 4]) -> Vec<Vec2> {
    let mut places = Vec::new();
    let step = if rect[2] - rect[0] < 10.0 { 2.5 } else { 5.0 };
    let span = |low: f32, high: f32| {
        let mut values = Vec::new();
        let mut value = low - 10.0;
        while value <= high + 10.0 {
            values.push(value);
            let free = value >= low + 10.0 && value < high - 10.0;
            value += if free { 10.0 } else { step };
        }
        values
    };
    for y in span(rect[1], rect[3]) {
        for x in span(rect[0], rect[2]) {
            places.push(vec2(x, y));
        }
    }
    places
}

#[test]
fn bounds_hold_every_camera_in_every_window() -> Result {
    let wide = Rect::new(vec2(0, 0), vec2(60, 20));
    let narrow = Rect::new(vec2(0, 0), vec2(4, 3));
    for (name, camera) in CAMERAS {
        for (window, size) in WINDOWS {
            for (rect, damping) in [(wide, 0.0_f64), (wide, 0.15), (narrow, 0.15)] {
                let probe = probe();
                let mut game = game(camera.inside(rect).damping(seconds(damping)), &probe)?;
                game.screen().window(size[0], size[1]);
                let bounds = area(rect);
                let mut pictures = 0;
                for place in visits(bounds) {
                    set(
                        &mut game,
                        Drive {
                            place: Some(place),
                            ..Drive::default()
                        },
                    )?;
                    // Without damping the first picture already stands where the later ones would.
                    for _ in 0..if damping == 0.0 { 1 } else { 3 } {
                        let shown = tick(&mut game)?;
                        pictures += 1;
                        let width = shown[2] - shown[0];
                        let height = shown[3] - shown[1];
                        let middle = centre(shown);
                        for (axis, size, low, high) in [
                            (0, width, bounds[0], bounds[2]),
                            (1, height, bounds[1], bounds[3]),
                        ] {
                            if high - low < size {
                                assert!(
                                    (middle[axis] - f32::midpoint(low, high)).abs() < CLOSE,
                                    "{name} in a {window} window: axis {axis} of {shown:?} is not centred on {bounds:?}"
                                );
                            } else {
                                assert!(
                                    shown[axis] >= low - CLOSE && shown[axis + 2] <= high + CLOSE,
                                    "{name} in a {window} window at {place:?}: {shown:?} leaves {bounds:?}"
                                );
                            }
                        }
                    }
                }
                assert!(pictures > 100);
            }
        }
    }
    Ok(())
}

#[test]
fn inside_level_takes_the_level_bounds() -> Result {
    let probe = probe();
    let mut game = game(Camera2d::fit_height(9.0).inside_level(), &probe)?;
    let level = area(game.level2d().bounds());
    assert_eq!(level, [0.0, 0.0, 60.0, 20.0]);
    for place in visits(level) {
        set(
            &mut game,
            Drive {
                place: Some(place),
                ..Drive::default()
            },
        )?;
        let shown = tick(&mut game)?;
        assert!(
            inside(shown, level),
            "{shown:?} leaves the level at {place:?}"
        );
    }
    Ok(())
}

#[derive(Scene, Default)]
struct Empty;

#[test]
fn inside_level_without_a_level_is_refused_by_name() {
    let error = Game::new("No level")
        .scene(|scene: &mut Scene<Empty>| {
            scene.camera(Camera2d::fit_height(9.0).inside_level());
        })
        .test()
        .err()
        .expect("a scene with no level is refused")
        .to_string();
    assert!(error.contains("T0214"), "{error}");
    assert!(error.contains("Empty"), "{error}");
    assert!(error.contains("inside_level"), "{error}");
}

#[test]
fn a_dead_zone_holds_the_view_until_the_figure_reaches_its_edge() -> Result {
    let probe = probe();
    let mut game = game(Camera2d::fit_height(9.0).dead_zone(4, 2), &probe)?;
    let start = centre(tick(&mut game)?);
    assert_eq!(start, [30.0, 10.0]);
    for (x, y) in [
        (31.9, 10.0),
        (28.1, 10.0),
        (30.0, 10.9),
        (30.0, 9.1),
        (31.5, 10.5),
        (28.5, 9.5),
    ] {
        set(
            &mut game,
            Drive {
                place: Some(vec2(x, y)),
                ..Drive::default()
            },
        )?;
        assert_eq!(
            centre(tick(&mut game)?),
            start,
            "the figure at ({x}, {y}) moved the view"
        );
    }
    // Beyond the zone the view moves so the figure stays on its edge.
    for (x, y, expected) in [
        (33.0, 10.0, [31.0, 10.0]),
        (35.0, 12.0, [33.0, 11.0]),
        (34.0, 11.5, [33.0, 11.0]),
        (28.0, 8.0, [30.0, 9.0]),
    ] {
        set(
            &mut game,
            Drive {
                place: Some(vec2(x, y)),
                ..Drive::default()
            },
        )?;
        let shown = centre(tick(&mut game)?);
        for axis in 0..2 {
            assert!(
                (shown[axis] - expected[axis]).abs() < CLOSE,
                "({x}, {y}): {shown:?}, not {expected:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn the_view_leads_the_run_and_turns_without_passing_the_lead() -> Result {
    let probe = probe();
    let mut game = game(Camera2d::fit_height(9.0).look_ahead(seconds(0.5)), &probe)?;
    tick(&mut game)?;
    let lead = |game: &mut TestGame| -> Result<f32> {
        let shown = centre(tick(game)?);
        Ok(shown[0] - figure_at(game)?[0])
    };
    set(
        &mut game,
        Drive {
            velocity: vec2(4, 0),
            ..Drive::default()
        },
    )?;
    let mut ahead = 0.0;
    for _ in 0..300 {
        ahead = lead(&mut game)?;
        assert!(ahead <= 2.0 + CLOSE, "{ahead}");
    }
    assert!((ahead - 2.0).abs() < CLOSE, "settled {ahead} ahead, not 2");
    set(
        &mut game,
        Drive {
            velocity: vec2(-4, 0),
            ..Drive::default()
        },
    )?;
    for _ in 0..300 {
        ahead = lead(&mut game)?;
        assert!(ahead >= -2.0 - CLOSE, "passed the lead: {ahead}");
    }
    assert!(
        (ahead + 2.0).abs() < CLOSE,
        "settled {ahead} ahead after turning, not -2"
    );
    set(&mut game, Drive::default())?;
    for _ in 0..300 {
        ahead = lead(&mut game)?;
    }
    assert!(
        ahead.abs() < CLOSE,
        "settled {ahead} from the stopped figure"
    );

    // With damping the lead eases across with no step between pictures.
    let mut game = self::game(
        Camera2d::fit_height(9.0)
            .look_ahead(seconds(0.5))
            .damping(seconds(0.15)),
        &probe,
    )?;
    tick(&mut game)?;
    set(
        &mut game,
        Drive {
            velocity: vec2(4, 0),
            ..Drive::default()
        },
    )?;
    for _ in 0..120 {
        tick(&mut game)?;
    }
    set(
        &mut game,
        Drive {
            velocity: vec2(-4, 0),
            ..Drive::default()
        },
    )?;
    let mut last = centre(view(&mut game))[0];
    for _ in 0..120 {
        let now = centre(tick(&mut game)?)[0];
        assert!(
            (now - last).abs() < 0.2,
            "the view jumped from {last} to {now}"
        );
        last = now;
    }
    Ok(())
}

fn shaking_run(shakes: &[(usize, f32)], pictures: usize) -> Result<Vec<[f32; 4]>> {
    let probe = probe();
    let mut game = game(
        Camera2d::fit_height(9.0).inside(Rect::new(vec2(0, 0), vec2(60, 20))),
        &probe,
    )?;
    let mut views = Vec::new();
    for picture in 0..pictures {
        if let Some(&(_, amount)) = shakes.iter().find(|(at, _)| *at == picture) {
            probe.lock().expect("camera probe").shake = Some(amount);
        }
        views.push(tick(&mut game)?);
    }
    Ok(views)
}

#[test]
fn a_shake_is_bounded_irregular_brief_and_leaves_the_view_where_it_was() -> Result {
    let plain = shaking_run(&[], 120)?;
    let shaken = shaking_run(&[(10, 0.5)], 120)?;
    let displacement = |picture: usize| {
        centre(shaken[picture])
            .map(|value| value)
            .iter()
            .zip(centre(plain[picture]))
            .map(|(a, b)| a - b)
            .collect::<Vec<_>>()
    };
    // The shake time is 0.4 seconds: 24 pictures of a sixtieth of a second.
    let mut moved = 0;
    for picture in 10..34 {
        let now = displacement(picture);
        assert!(
            now.iter().all(|axis| axis.abs() <= 0.5 + 1e-5),
            "{picture}: {now:?}"
        );
        assert_ne!(
            now,
            displacement(picture + 1),
            "pictures {picture} and {} shake alike",
            picture + 1
        );
        moved += usize::from(now.iter().any(|axis| axis.abs() > 1e-4));
    }
    assert!(moved > 18, "the shake moved only {moved} pictures");
    for picture in (0..10).chain(35..120) {
        assert_eq!(
            shaken[picture], plain[picture],
            "picture {picture} shook outside the shake"
        );
    }
    // A smaller shake asked for during one leaves its bound at the larger amount.
    let again = shaking_run(&[(10, 0.5), (20, 0.2)], 120)?;
    let mut largest: f32 = 0.0;
    for picture in 20..44 {
        for axis in 0..2 {
            let offset = centre(again[picture])[axis] - centre(plain[picture])[axis];
            assert!(offset.abs() <= 0.5 + 1e-5);
            largest = largest.max(offset.abs());
        }
    }
    assert!(largest > 0.2, "the restarted shake reached only {largest}");
    assert_eq!(again[50..], plain[50..]);
    // Two runs at the same screen times shake alike.
    assert_eq!(shaking_run(&[(10, 0.5)], 120)?, shaken);
    Ok(())
}

#[test]
fn bounds_a_lead_and_a_shake_together_stay_inside_at_a_corner() -> Result {
    let probe = probe();
    let bounds = Rect::new(vec2(0, 0), vec2(60, 20));
    for (name, camera) in CAMERAS {
        for (_, size) in WINDOWS {
            let mut game = game(
                camera
                    .inside(bounds)
                    .look_ahead(seconds(0.5))
                    .dead_zone(2, 1)
                    .damping(seconds(0.1)),
                &probe,
            )?;
            game.screen().window(size[0], size[1]);
            set(
                &mut game,
                Drive {
                    velocity: vec2(-8, -4),
                    ..Drive::default()
                },
            )?;
            for picture in 0..240 {
                if picture % 15 == 0 {
                    probe.lock().expect("camera probe").shake = Some(1.5);
                }
                let shown = tick(&mut game)?;
                assert!(
                    held(shown, area(bounds)),
                    "{name}: picture {picture} shows {shown:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn a_teleport_and_a_cut_show_the_followed_point_with_no_lead() -> Result {
    let probe = probe();
    let bounds = Rect::new(vec2(0, 0), vec2(60, 20));
    let mut game = game(
        Camera2d::fit_height(9.0)
            .inside(bounds)
            .look_ahead(seconds(0.5))
            .dead_zone(3, 2)
            .damping(seconds(0.2)),
        &probe,
    )?;
    set(
        &mut game,
        Drive {
            velocity: vec2(4, 0),
            ..Drive::default()
        },
    )?;
    for _ in 0..60 {
        tick(&mut game)?;
    }
    set(
        &mut game,
        Drive {
            teleport: Some(vec2(12, 6)),
            velocity: vec2(4, 0),
            ..Drive::default()
        },
    )?;
    let shown = centre(tick(&mut game)?);
    let at = figure_at(&mut game)?;
    assert_eq!(at, [12.0, 6.0]);
    assert_eq!(shown, at, "the teleport carried the old view or a lead");
    // A teleport near the edge lands inside the bounds.
    set(
        &mut game,
        Drive {
            teleport: Some(vec2(1, 1)),
            velocity: vec2(4, 0),
            ..Drive::default()
        },
    )?;
    let shown = tick(&mut game)?;
    assert!(inside(shown, area(bounds)));
    assert!(
        (shown[0]).abs() < CLOSE && (shown[1]).abs() < CLOSE,
        "{shown:?}"
    );
    // A cut in the middle of the level, while the figure runs, drops the lead and the damping.
    set(
        &mut game,
        Drive {
            teleport: Some(vec2(30, 10)),
            velocity: vec2(4, 0),
            ..Drive::default()
        },
    )?;
    for _ in 0..30 {
        tick(&mut game)?;
    }
    let before = centre(view(&mut game));
    probe.lock().expect("camera probe").cut = true;
    let shown = centre(tick(&mut game)?);
    let at = figure_at(&mut game)?;
    assert!(
        (before[0] - at[0]).abs() > 0.5,
        "the view was already on the figure"
    );
    for axis in 0..2 {
        assert!(
            (shown[axis] - at[axis]).abs() < CLOSE,
            "the cut shows {shown:?}, not {at:?}"
        );
    }
    Ok(())
}

#[test]
fn a_frame_function_changes_the_rig_and_reads_the_last_view() -> Result {
    let probe = probe();
    let mut game = game(Camera2d::fit_height(9.0), &probe)?;
    let first = tick(&mut game)?;
    let room = Rect::new(vec2(20, 4), vec2(50, 16));
    let change = |probe: &Probe, change: RigChange| {
        probe.lock().expect("camera probe").rig = Some(change);
    };
    change(
        &probe,
        Box::new(move |rig: &mut Camera2d| {
            rig.bounds = Some(room);
            rig.dead_zone = vec2(4, 2);
            rig.shake_time = seconds(1);
        }),
    );
    set(
        &mut game,
        Drive {
            place: Some(vec2(10, 10)),
            ..Drive::default()
        },
    )?;
    let second = tick(&mut game)?;
    // Since WP103 settles the rig before frame functions run, camera.view() read inside the frame
    // function is this picture's settled view before the frame function's own edit, centred on
    // the moved figure at (10, 10).
    let read = probe.lock().expect("camera probe").read_view.map(area);
    assert_eq!(read.map(centre), Some([10.0, 10.0]));
    assert!(
        (first[2] - first[0] - (second[2] - second[0])).abs() < CLOSE,
        "view width changed: {first:?} -> {second:?}"
    );
    assert!(inside(second, area(room)), "{second:?}");
    let rig = game.screen().camera2d();
    assert_eq!(
        (rig.bounds.map(area), rig.dead_zone, rig.shake_time),
        (Some(area(room)), vec2(4, 2), seconds(1))
    );
    // The new dead zone holds: a small move inside it leaves the view.
    set(
        &mut game,
        Drive {
            place: Some(vec2(34, 10)),
            ..Drive::default()
        },
    )?;
    let settled = tick(&mut game)?;
    assert_eq!(centre(settled), [32.0, 10.0]);
    set(
        &mut game,
        Drive {
            place: Some(vec2(31.5, 10.5)),
            ..Drive::default()
        },
    )?;
    assert_eq!(tick(&mut game)?, settled);
    assert_eq!(
        probe.lock().expect("camera probe").read_view.map(area),
        Some(settled)
    );
    // The new lead: with no dead zone the view settles 2 units ahead of a figure at 4 a second.
    change(
        &probe,
        Box::new(|rig: &mut Camera2d| {
            rig.dead_zone = Vec2::ZERO;
            rig.look_ahead = seconds(0.5);
        }),
    );
    set(
        &mut game,
        Drive {
            place: Some(vec2(21, 10)),
            velocity: vec2(4, 0),
            ..Drive::default()
        },
    )?;
    tick(&mut game)?;
    set(
        &mut game,
        Drive {
            velocity: vec2(4, 0),
            ..Drive::default()
        },
    )?;
    for _ in 0..240 {
        tick(&mut game)?;
    }
    let ahead = centre(view(&mut game))[0] - figure_at(&mut game)?[0];
    assert!((ahead - 2.0).abs() < 0.01, "{ahead}");
    assert_eq!(game.screen().camera2d().look_ahead, seconds(0.5));
    // The new shake time: a shake still moves the view after 0.4 seconds.
    set(&mut game, Drive::default())?;
    for _ in 0..300 {
        tick(&mut game)?;
    }
    let settled = view(&mut game);
    probe.lock().expect("camera probe").shake = Some(0.5);
    let mut late = Vec::new();
    for picture in 0..70 {
        let shown = tick(&mut game)?;
        if picture > 30 {
            late.push(shown);
        }
    }
    assert!(
        late[..20]
            .iter()
            .any(|shown| shown.iter().zip(settled).any(|(a, b)| (a - b).abs() > 1e-6)),
        "the shake ended before its new time"
    );
    assert_eq!(*late.last().expect("pictures"), settled);
    Ok(())
}

#[test]
fn the_rig_leaves_the_world_digest_alone() -> Result {
    let run = |camera: Camera2d, shake: bool| -> Result<u64> {
        let probe = probe();
        let mut game = game(camera, &probe)?;
        set(
            &mut game,
            Drive {
                velocity: vec2(3, 1),
                ..Drive::default()
            },
        )?;
        for picture in 0..120 {
            if shake && picture % 20 == 0 {
                probe.lock().expect("camera probe").shake = Some(0.7);
            }
            tick(&mut game)?;
        }
        Ok(game.digest())
    };
    let plain = run(Camera2d::fit_height(9.0), false)?;
    let rigged = run(
        Camera2d::fit_height(9.0)
            .inside_level()
            .dead_zone(4, 2)
            .look_ahead(seconds(0.5))
            .damping(seconds(0.15)),
        true,
    )?;
    assert_eq!(rigged, plain);
    Ok(())
}
