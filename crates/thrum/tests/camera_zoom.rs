//! Zoom and offset on the 2D camera rig, read from the test screen.

use std::sync::{Arc, Mutex};

use thrum::{TestGame, prelude::*};

const STEP: f64 = 1.0 / 60.0;
const CLOSE: f32 = 2e-3;

#[derive(Component)]
struct Mover;

#[derive(Resource, Default)]
struct Drive {
    velocity: Vec2,
    place: Option<Vec2>,
}

#[derive(Default)]
struct Asks {
    shake: Option<f32>,
    rig: Option<RigChange>,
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
        if let Some(point) = drive.place {
            at.position = point;
        } else {
            at.position += drive.velocity * tick.dt();
        }
    }
    drive.place = None;
}

fn game(camera: Camera2d, probe: &Probe) -> Result<TestGame> {
    let probe = Arc::clone(probe);
    Game::new("Camera zoom")
        .resource(Drive::default())
        .scene(move |scene: &mut Scene| {
            scene.players().spawn(figure);
            scene.rules(drive);
            scene.camera(camera.following_my_character());
            let probe = Arc::clone(&probe);
            scene.each_frame(move |mut camera: Screen<'_, Camera2d>| {
                let mut asks = probe.lock().expect("camera zoom probe");
                if let Some(amount) = asks.shake.take() {
                    camera.shake(amount);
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

fn tick(game: &mut TestGame) -> Result<[f32; 4]> {
    game.step()?;
    game.screen().advance(seconds(STEP))?;
    Ok(view(game))
}

fn view(game: &mut TestGame) -> [f32; 4] {
    let shown = game.screen().camera2d().view();
    [shown.min.x, shown.min.y, shown.max.x, shown.max.y].map(float)
}

#[expect(clippy::cast_precision_loss, reason = "test coordinates are small")]
fn float(value: Num) -> f32 {
    (value * 4096).round().to_i32() as f32 / 4096.0
}

fn size(rect: [f32; 4]) -> [f32; 2] {
    [rect[2] - rect[0], rect[3] - rect[1]]
}

fn centre(rect: [f32; 4]) -> [f32; 2] {
    [
        f32::midpoint(rect[0], rect[2]),
        f32::midpoint(rect[1], rect[3]),
    ]
}

fn set(game: &mut TestGame, drive: Drive) -> Result {
    game.run(move |mut slot: ResMut<'_, Drive>| {
        *slot = drive.clone();
    })
}

fn area(rect: Rect) -> [f32; 4] {
    [rect.min.x, rect.min.y, rect.max.x, rect.max.y].map(float)
}

#[test]
fn zoom_scales_every_camera_in_every_window_about_the_same_centre() -> Result {
    let cameras = [
        ("fit", Camera2d::fit(16.0, 9.0)),
        ("fit_height", Camera2d::fit_height(9.0)),
        ("exactly", Camera2d::exactly(16.0, 9.0)),
    ];
    let windows = [
        ("wide", [1920.0, 1080.0]),
        ("square", [1000.0, 1000.0]),
        ("tall", [1080.0, 1920.0]),
    ];
    for (kind, base) in cameras {
        for (window_name, window) in windows {
            let plain_probe = probe();
            let mut plain = game(base, &plain_probe)?;
            plain.screen().window(window[0], window[1]);
            let one = tick(&mut plain)?;
            let one_size = size(one);
            let one_centre = centre(one);

            for (factor, expected_scale) in [(2.0_f32, 0.5_f32), (0.5_f32, 2.0_f32)] {
                let zoomed_probe = probe();
                let mut zoomed = game(base.zoom(factor), &zoomed_probe)?;
                zoomed.screen().window(window[0], window[1]);
                let shown = tick(&mut zoomed)?;
                let shown_size = size(shown);
                let shown_centre = centre(shown);
                for axis in 0..2 {
                    assert!(
                        (shown_size[axis] - one_size[axis] * expected_scale).abs() < CLOSE,
                        "{kind} in {window_name} at zoom {factor}: size {shown_size:?} vs {one_size:?}"
                    );
                    assert!(
                        (shown_centre[axis] - one_centre[axis]).abs() < CLOSE,
                        "{kind} in {window_name} at zoom {factor}: centre {shown_centre:?} vs {one_centre:?}"
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn frame_function_zoom_applies_immediately_and_clamps_out_of_range_and_non_finite() -> Result {
    let base = Camera2d::exactly(16.0, 9.0);
    let probe = probe();
    let mut game = game(base, &probe)?;
    game.screen().window(1920.0, 1080.0);
    let one = tick(&mut game)?;
    assert!((size(one)[0] - 16.0).abs() < CLOSE && (size(one)[1] - 9.0).abs() < CLOSE);

    // Setting rig().zoom in a frame function takes effect in that picture with no ease.
    probe.lock().expect("camera zoom probe").rig = Some(Box::new(|rig| {
        rig.zoom = 2.0;
    }));
    let two = tick(&mut game)?;
    assert!(
        (size(two)[0] - 8.0).abs() < CLOSE && (size(two)[1] - 4.5).abs() < CLOSE,
        "zoom 2.0 did not apply on the same picture: {two:?}"
    );
    // The next picture holds the exact same size (no ease in progress).
    let two_again = tick(&mut game)?;
    assert_eq!(two_again, two);

    // Reference views at the clamped ends: 0.01 and 100.0.
    let low_probe = super::camera_zoom::probe();
    let mut low_ref = super::camera_zoom::game(base.zoom(0.01), &low_probe)?;
    low_ref.screen().window(1920.0, 1080.0);
    let low_view = tick(&mut low_ref)?;

    let high_probe = super::camera_zoom::probe();
    let mut high_ref = super::camera_zoom::game(base.zoom(100.0), &high_probe)?;
    high_ref.screen().window(1920.0, 1080.0);
    let high_view = tick(&mut high_ref)?;

    for (label, value, expected) in [
        ("zero", 0.0_f32, low_view),
        ("negative", -1.0_f32, low_view),
        ("thousand", 1000.0_f32, high_view),
        ("nan", f32::NAN, low_view),
        ("neg_inf", f32::NEG_INFINITY, low_view),
        ("pos_inf", f32::INFINITY, high_view),
    ] {
        probe.lock().expect("camera zoom probe").rig = Some(Box::new(move |rig| {
            rig.zoom = value;
        }));
        let shown = tick(&mut game)?;
        assert_eq!(
            shown, expected,
            "{label} ({value}) did not match the nearer clamped end"
        );
    }
    Ok(())
}

#[test]
fn zoomed_out_bounds_centre_narrow_axis_and_keep_wide_axis_inside() -> Result {
    // Rectangle is 24 wide by 40 tall.
    // Camera is exactly(16, 9) at zoom 0.5 -> view is 32 wide by 18 tall:
    // wider than the rectangle on X (32 > 24), narrower on Y (18 < 40).
    let rect = Rect::new(vec2(0, 0), vec2(24, 40));
    let bounds = area(rect);
    let probe = probe();
    let mut game = game(Camera2d::exactly(16.0, 9.0).zoom(0.5).inside(rect), &probe)?;
    game.screen().window(1920.0, 1080.0);

    let mid_x = f32::midpoint(bounds[0], bounds[2]);
    for place in [
        vec2(0, 0),
        vec2(24, 0),
        vec2(0, 40),
        vec2(24, 40),
        vec2(5, 12),
        vec2(19, 28),
        vec2(12, 20),
    ] {
        set(
            &mut game,
            Drive {
                place: Some(place),
                ..Drive::default()
            },
        )?;
        let shown = tick(&mut game)?;
        assert!(
            (centre(shown)[0] - mid_x).abs() < CLOSE,
            "narrow X axis not centred at {place:?}: {shown:?}"
        );
        assert!(
            shown[1] >= bounds[1] - CLOSE && shown[3] <= bounds[3] + CLOSE,
            "wide Y axis left bounds at {place:?}: {shown:?} vs {bounds:?}"
        );
    }
    Ok(())
}

#[test]
fn offset_shifts_the_settled_view_stays_inside_bounds_and_shakes_around_it() -> Result {
    // (a) Without bounds, offset(0.0, 3.0) settles 3 units above the same rig with no offset.
    let base = Camera2d::fit_height(10.0).damping(seconds(0.15));
    let plain_probe = probe();
    let mut plain = game(base, &plain_probe)?;
    let offset_probe = probe();
    let mut shifted = game(base.offset(0.0, 3.0), &offset_probe)?;

    for g in [&mut plain, &mut shifted] {
        set(
            g,
            Drive {
                velocity: vec2(4, 1),
                ..Drive::default()
            },
        )?;
    }
    for _ in 0..40 {
        let p = centre(tick(&mut plain)?);
        let s = centre(tick(&mut shifted)?);
        assert!(
            (s[0] - p[0]).abs() < CLOSE && ((s[1] - p[1]) - 3.0).abs() < CLOSE,
            "offset view {s:?} did not sit 3 units above plain {p:?}"
        );
    }

    // (b) With bounds, an offset view stays inside them, and a shake moves it by at most its
    // amount from the offset-settled centre while still staying inside the bounds.
    let rect = Rect::new(vec2(0, 0), vec2(60, 20));
    let bounds = area(rect);
    let bounded_probe = probe();
    let mut bounded = game(
        Camera2d::exactly(16.0, 9.0).offset(0.0, 3.0).inside(rect),
        &bounded_probe,
    )?;
    bounded.screen().window(1920.0, 1080.0);

    // Near the top edge: hero at y=15, offset +3 -> 18, clamped so top <= 20 (centre y <= 15.5).
    set(
        &mut bounded,
        Drive {
            place: Some(vec2(30, 15)),
            ..Drive::default()
        },
    )?;
    let at_top = tick(&mut bounded)?;
    assert!(
        at_top[0] >= bounds[0] - CLOSE
            && at_top[1] >= bounds[1] - CLOSE
            && at_top[2] <= bounds[2] + CLOSE
            && at_top[3] <= bounds[3] + CLOSE,
        "offset view left bounds at top edge: {at_top:?}"
    );
    assert!(
        (centre(at_top)[1] - 15.5).abs() < CLOSE,
        "expected top-clamped centre y=15.5, got {:?}",
        centre(at_top)
    );

    // Away from the edge: hero at (30, 10), offset +3 -> centre (30, 13); shake of 0.5 moves by
    // at most 0.5 from (30, 13).
    set(
        &mut bounded,
        Drive {
            place: Some(vec2(30, 10)),
            ..Drive::default()
        },
    )?;
    let rest = tick(&mut bounded)?;
    let rest_centre = centre(rest);
    assert!((rest_centre[0] - 30.0).abs() < CLOSE && (rest_centre[1] - 13.0).abs() < CLOSE);

    bounded_probe.lock().expect("camera zoom probe").shake = Some(0.5);
    let mut moved = 0;
    for _ in 0..30 {
        let shown = tick(&mut bounded)?;
        let c = centre(shown);
        let dx = (c[0] - rest_centre[0]).abs();
        let dy = (c[1] - rest_centre[1]).abs();
        assert!(
            dx <= 0.5 + CLOSE && dy <= 0.5 + CLOSE,
            "shake moved past 0.5 from offset centre: {c:?} vs {rest_centre:?}"
        );
        if dx > 1e-3 || dy > 1e-3 {
            moved += 1;
        }
    }
    assert!(moved > 0, "shake did not move the offset view");
    Ok(())
}

#[test]
fn frame_function_offset_takes_effect_from_that_picture() -> Result {
    let probe = probe();
    let mut game = game(Camera2d::exactly(16.0, 9.0), &probe)?;
    game.screen().window(1920.0, 1080.0);
    let before = centre(tick(&mut game)?);
    assert!((before[0] - 30.0).abs() < CLOSE && (before[1] - 10.0).abs() < CLOSE);

    probe.lock().expect("camera zoom probe").rig = Some(Box::new(|rig| {
        rig.offset = [2.5, -1.5];
    }));
    let after = centre(tick(&mut game)?);
    assert!(
        (after[0] - 32.5).abs() < CLOSE && (after[1] - 8.5).abs() < CLOSE,
        "rig().offset did not apply on the picture that set it: {after:?}"
    );
    // Persists on subsequent pictures without accumulating.
    let next = centre(tick(&mut game)?);
    assert!(
        (next[0] - 32.5).abs() < CLOSE && (next[1] - 8.5).abs() < CLOSE,
        "rig().offset drifted on the next picture: {next:?}"
    );
    Ok(())
}

#[test]
fn zoom_and_offset_leave_the_world_digest_alone() -> Result {
    let plain_probe = probe();
    let mut plain = game(Camera2d::exactly(16.0, 9.0), &plain_probe)?;
    let rigged_probe = probe();
    let mut rigged = game(
        Camera2d::exactly(16.0, 9.0)
            .damping(seconds(0.15))
            .zoom(2.0)
            .offset(0.0, 3.0)
            .inside(Rect::new(vec2(0, 0), vec2(60, 20))),
        &rigged_probe,
    )?;

    for g in [&mut plain, &mut rigged] {
        set(
            g,
            Drive {
                velocity: vec2(3, 1),
                ..Drive::default()
            },
        )?;
    }
    for i in 0..120 {
        if i == 30 {
            rigged_probe.lock().expect("camera zoom probe").rig = Some(Box::new(|rig| {
                rig.zoom = 0.5;
                rig.offset = [1.0, -2.0];
            }));
            rigged_probe.lock().expect("camera zoom probe").shake = Some(0.4);
        }
        tick(&mut plain)?;
        tick(&mut rigged)?;
    }
    assert_eq!(rigged.digest(), plain.digest());
    Ok(())
}
