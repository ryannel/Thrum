//! RENDER-2D WP16.1: `Draw2d` shapes are screen state reported by `TestScreen::drawn_shapes`,
//! counted against frame-row capacity whole, clipped to the view when dashed, and leave the
//! world's digest unchanged.

use std::cell::RefCell;

use thrum::{DrawnShape, DrawnShapeKind, TestGame, prelude::*};

#[derive(Component)]
struct Walker;

#[derive(Default, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "test switches for each draw_shapes case"
)]
struct Plan {
    all_shapes: bool,
    dashed_line: bool,
    camera_wide: bool,
    lasting: bool,
    invalid: bool,
    count_rects: usize,
    overflow_polyline: bool,
}

thread_local! {
    static PLAN: RefCell<Plan> = RefCell::new(Plan::default());
}

fn set_plan(plan: Plan) {
    PLAN.with(|slot| *slot.borrow_mut() = plan);
}

fn spawn_walker(mut entities: Entities<'_>) {
    entities.spawn((Transform2d::ORIGIN, Walker));
}

fn step_walker(mut walkers: Query<'_, &mut Transform2d, With<Walker>>) {
    for transform in &mut walkers {
        transform.position.x += num(0.25);
    }
}

fn draw_frame(mut draw: Draw2d<'_>, mut camera: Screen<'_, Camera2d>) {
    let plan = PLAN.with(|slot| slot.borrow().clone());
    if plan.dashed_line {
        *camera = if plan.camera_wide {
            Camera2d::exactly(12.0, 4.0).centered_on(vec2(5, 0))
        } else {
            Camera2d::exactly(6.0, 4.0).centered_on(vec2(0, 0))
        };
        let _ = draw
            .line(vec2(0, 0), vec2(10, 0))
            .dashed(1.0, 1.0)
            .color(Color::WHITE);
        return;
    }
    if plan.all_shapes {
        let _ = draw
            .rect(Rect::centered(vec2(1, 2), 40, 30))
            .color(Color::rgba(1.0, 0.5, 0.25, 0.5))
            .layer(2)
            .sort(3.5)
            .unlit()
            .glow(0.25);
        let _ = draw
            .line(vec2(0, 0), vec2(4, 3))
            .width(0.2)
            .color(Color::rgb(0.2, 0.8, 0.4))
            .layer(1)
            .sort(-1.0);
        let points = [
            vec2(0, 0),
            vec2(1, 1),
            vec2(2, 0),
            vec2(3, 1),
            vec2(4, 0),
            vec2(5, 1),
        ];
        let _ = draw
            .polyline(&points)
            .width(0.15)
            .color(Color::GREY)
            .layer(-1);
        let _ = draw
            .circle(vec2(-3, 2), 25.0)
            .color(Color::rgb(0.9, 0.1, 0.2))
            .layer(3);
        let _ = draw
            .ring(vec2(2, -1), 0.5)
            .width(0.1)
            .color(Color::WHITE)
            .layer(4);
        let _ = draw.ring(vec2(0, 0), 50.0).color(Color::WHITE).layer(4);
        let _ = draw
            .shape(
                Shape2d::triangle(2).color(Color::rgb(0.1, 0.2, 0.9)),
                vec2(-1, -2),
            )
            .layer(5)
            .sort(0.5);
    }
    if plan.lasting {
        draw.circle(vec2(1, 1), 0.75)
            .color(Color::WHITE)
            .lasting(seconds(0.4));
    }
    if plan.invalid {
        let _ = draw.line(vec2(0, 0), vec2(2, 0)).width(f32::NAN);
        let _ = draw.line(vec2(0, 0), vec2(2, 0)).width(f32::INFINITY);
        let _ = draw.circle(vec2(0, 0), f32::NAN);
        let _ = draw.ring(vec2(0, 0), -1.0);
        let _ = draw.line(vec2(f32::NAN, 0.0), vec2(1, 1));
        let _ = draw.polyline(&[vec2(0, 0), vec2(f32::INFINITY, 0.0)]);
        let _ = draw
            .rect(Rect::new(vec2(0, 0), vec2(2, 2)))
            .color(Color::WHITE);
    }
    for i in 0..plan.count_rects {
        #[expect(clippy::cast_precision_loss, reason = "test loop index fits f32")]
        let x = i as f32;
        let _ = draw.rect(Rect::centered(vec2(x, 0.0), 1, 1));
    }
    if plan.overflow_polyline {
        let points = [
            vec2(0, 0),
            vec2(1, 0),
            vec2(2, 0),
            vec2(3, 0),
            vec2(4, 0),
            vec2(5, 0),
        ];
        let _ = draw.polyline(&points);
    }
}

fn make_game(capacity: u32) -> Result<TestGame> {
    Game::new("Draw shapes")
        .max_entities(capacity)
        .scene(|scene: &mut Scene| {
            scene.camera(Camera2d::exactly(16.0, 9.0));
            scene.on_enter(spawn_walker);
            scene.rules(step_walker);
            scene.each_frame(draw_frame);
        })
        .test()
}

#[test]
fn test_screen_reports_every_shape_kind_and_row_counts() -> Result {
    let mut game = make_game(512)?;
    set_plan(Plan {
        all_shapes: true,
        ..Plan::default()
    });
    game.screen().picture(true)?;
    let shapes = game.screen().drawn_shapes();
    assert_eq!(shapes.len(), 7);

    // 1. Rectangle: 1 row whatever its size.
    assert_eq!(
        shapes[0],
        DrawnShape {
            kind: DrawnShapeKind::Rect,
            at: vec2(1, 2),
            size: vec2(40, 30),
            color: Color::rgba(1.0, 0.5, 0.25, 0.5),
            width: None,
            dashed: None,
            layer: 2,
            sort: Some(3.5),
            unlit: true,
            glow: 0.25,
            rows: 1,
        }
    );

    // 2. Line: 1 row.
    assert_eq!(
        shapes[1],
        DrawnShape {
            kind: DrawnShapeKind::Line { to: vec2(4, 3) },
            at: vec2(0, 0),
            size: vec2(4, 3),
            color: Color::rgb(0.2, 0.8, 0.4),
            width: Some(0.2),
            dashed: None,
            layer: 1,
            sort: Some(-1.0),
            unlit: false,
            glow: 0.0,
            rows: 1,
        }
    );

    // 3. Polyline of 6 points: 5 rows.
    assert_eq!(
        shapes[2].kind,
        DrawnShapeKind::Polyline {
            points: vec![
                vec2(0, 0),
                vec2(1, 1),
                vec2(2, 0),
                vec2(3, 1),
                vec2(4, 0),
                vec2(5, 1),
            ],
        }
    );
    assert_eq!(shapes[2].at, vec2(0, 0));
    assert_eq!(shapes[2].size, vec2(5, 1));
    assert_eq!(shapes[2].width, Some(0.15));
    assert_eq!(shapes[2].layer, -1);
    assert_eq!(shapes[2].rows, 5);

    // 4. Disc: 1 row whatever its size.
    assert_eq!(shapes[3].kind, DrawnShapeKind::Circle);
    assert_eq!(shapes[3].at, vec2(-3, 2));
    assert_eq!(shapes[3].size, vec2(50, 50));
    assert_eq!(shapes[3].rows, 1);

    // 5. Ring of radius 0.5: at most 128 rows.
    assert_eq!(shapes[4].kind, DrawnShapeKind::Ring);
    assert_eq!(shapes[4].at, vec2(2, -1));
    assert_eq!(shapes[4].size, vec2(1, 1));
    assert_eq!(shapes[4].width, Some(0.1));
    assert!(
        (12..=128).contains(&shapes[4].rows),
        "small ring rows {}",
        shapes[4].rows
    );

    // 6. Ring of radius 50: at most 128 rows.
    assert_eq!(shapes[5].kind, DrawnShapeKind::Ring);
    assert_eq!(shapes[5].size, vec2(100, 100));
    assert_eq!(shapes[5].width, None);
    assert!(
        (12..=128).contains(&shapes[5].rows),
        "large ring rows {}",
        shapes[5].rows
    );

    // 7. Shape2d: 1 row.
    assert_eq!(
        shapes[6].kind,
        DrawnShapeKind::Shape(Shape2d::triangle(2).color(Color::rgb(0.1, 0.2, 0.9)))
    );
    assert_eq!(shapes[6].at, vec2(-1, -2));
    assert_eq!(shapes[6].size, vec2(2, 2));
    assert_eq!(shapes[6].layer, 5);
    assert_eq!(shapes[6].sort, Some(0.5));
    assert_eq!(shapes[6].rows, 1);

    // Next picture with nothing drawn reports no shapes.
    set_plan(Plan::default());
    game.screen().picture(true)?;
    assert_eq!(game.screen().drawn_shapes(), []);
    Ok(())
}

#[test]
fn dashed_line_counts_only_dashes_in_view() -> Result {
    let mut game = make_game(64)?;
    // Full 10-unit line in view -> 5 dashes for (1.0, 1.0).
    set_plan(Plan {
        dashed_line: true,
        camera_wide: true,
        ..Plan::default()
    });
    game.screen().picture(true)?;
    let full = game.screen().drawn_shapes();
    assert_eq!(full.len(), 1);
    assert_eq!(full[0].dashed, Some([1.0, 1.0]));
    assert_eq!(full[0].rows, 5);

    // View holding only the first 3 units (x in [-3, 3]) -> 2 dashes ([0, 1] and [2, 3]).
    set_plan(Plan {
        dashed_line: true,
        camera_wide: false,
        ..Plan::default()
    });
    game.screen().picture(true)?;
    let clipped = game.screen().drawn_shapes();
    assert_eq!(clipped.len(), 1);
    assert_eq!(clipped[0].rows, 2);
    Ok(())
}

#[test]
fn lasting_shape_runs_on_screen_clock_and_expires() -> Result {
    let mut game = make_game(32)?;
    set_plan(Plan {
        lasting: true,
        ..Plan::default()
    });
    // Discarded picture does not start its lasting clock.
    game.screen().picture(false)?;
    set_plan(Plan::default());
    assert_eq!(game.screen().drawn_shapes().len(), 1);
    game.screen().advance(seconds(0.5))?;
    assert_eq!(game.screen().drawn_shapes().len(), 1);

    // First submitted picture starts the 0.4 s clock, which runs through a pause.
    game.screen().picture(true)?;
    game.pause();
    game.step()?;
    for (step, shown) in [
        (0.1, true),
        (0.2, true),
        (0.09, true),
        (0.02, false),
        (0.5, false),
    ] {
        game.screen().advance(seconds(step))?;
        game.screen().picture(true)?;
        assert_eq!(
            game.screen().drawn_shapes().len(),
            usize::from(shown),
            "after {step}"
        );
    }
    Ok(())
}

#[test]
fn non_finite_values_drop_the_shape_and_count_it() -> Result {
    let mut game = make_game(32)?;
    set_plan(Plan {
        invalid: true,
        ..Plan::default()
    });
    game.screen().picture(true)?;
    // Six invalid shapes dropped, one valid rect stands.
    let shapes = game.screen().drawn_shapes();
    assert_eq!(shapes.len(), 1);
    assert_eq!(shapes[0].kind, DrawnShapeKind::Rect);
    assert!(
        game.screen()
            .diagnostics()
            .iter()
            .any(|msg| msg.contains("6 shapes with non-finite")),
        "{:?}",
        game.screen().diagnostics()
    );
    Ok(())
}

#[test]
fn capacity_100_drops_101st_shape_whole_and_counts_it() -> Result {
    let mut game = make_game(100)?;
    set_plan(Plan {
        count_rects: 101,
        ..Plan::default()
    });
    game.screen().picture(true)?;
    assert_eq!(game.screen().drawn_shapes().len(), 100);
    assert!(
        game.screen()
            .diagnostics()
            .iter()
            .any(|msg| msg.contains("1 shapes past the scene's frame-row limit of 100")),
        "{:?}",
        game.screen().diagnostics()
    );

    // A clean picture resets the diagnostic latch, then 98 rects + a 5-row polyline drops
    // the polyline whole (0 of its 5 rows drawn).
    set_plan(Plan::default());
    game.screen().picture(true)?;
    assert_eq!(game.screen().drawn_shapes(), []);

    set_plan(Plan {
        count_rects: 98,
        overflow_polyline: true,
        ..Plan::default()
    });
    game.screen().picture(true)?;
    assert_eq!(game.screen().drawn_shapes().len(), 98);
    assert!(
        game.screen()
            .drawn_shapes()
            .iter()
            .all(|s| matches!(s.kind, DrawnShapeKind::Rect))
    );
    assert_eq!(
        game.screen()
            .diagnostics()
            .iter()
            .filter(|msg| msg.contains("past the scene's frame-row limit of 100"))
            .count(),
        2
    );
    Ok(())
}

#[test]
fn shapes_leave_world_digest_unchanged_over_120_ticks() -> Result {
    let mut with_shapes = make_game(512)?;
    let mut bare = Game::new("Draw shapes")
        .max_entities(512)
        .scene(|scene: &mut Scene| {
            scene.camera(Camera2d::exactly(16.0, 9.0));
            scene.on_enter(spawn_walker);
            scene.rules(step_walker);
        })
        .test()?;

    set_plan(Plan {
        all_shapes: true,
        ..Plan::default()
    });
    for _ in 0..120 {
        with_shapes.step()?;
        with_shapes.screen().advance(seconds(1.0 / 60.0))?;
        with_shapes.screen().picture(true)?;
        bare.step()?;
    }
    assert_eq!(with_shapes.screen().drawn_shapes().len(), 7);
    assert_eq!(with_shapes.digest(), bare.digest());
    Ok(())
}
