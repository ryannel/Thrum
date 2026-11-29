use thrum::prelude::*;

const WALL: Layer = Layer::new("wall");
const TOLERANCE: Num = num(1.0 / 1_048_576.0);

fn arena() -> Result<thrum::TestGame> {
    Game::new("Depth")
        .scene(|scene: &mut Scene| {
            scene.on_enter(|mut level: LevelMut2d<'_>| {
                level.add_rect(Rect::new(vec2(0, -10), vec2(4, 10)), WALL);
            });
        })
        .test()
}

#[test]
fn a_level_sweep_distinguishes_arrival_touching_and_starting_inside() -> Result {
    let game = arena()?;
    let level = game.level2d();
    let end = vec2(2, 0);
    let arriving = level
        .sweep_circle(vec2(-3, 0), end, 1)
        .on(WALL)
        .first_hit()
        .unwrap();
    assert_eq!(arriving.normal, vec2(-1, 0));
    assert!((arriving.mover_position.x + 1).abs() <= TOLERANCE * 4);
    assert_eq!(arriving.mover_position, vec2(-1, 0));
    assert_eq!(arriving.depth, 0);
    assert_eq!(arriving.mover_position + arriving.remaining_motion, end);

    for (from, expected_depth) in [(vec2(-1, 0), num(0.0)), (vec2(0.5, 0), num(1.5))] {
        for end in [end, vec2(-3, 0)] {
            let hit = level
                .sweep_circle(from, end, 1)
                .on(WALL)
                .first_hit()
                .unwrap();
            assert_eq!(hit.fraction, 0);
            assert_eq!(hit.mover_position, from);
            assert_eq!(hit.normal, vec2(-1, 0));
            assert_eq!(hit.depth, expected_depth);
            assert_eq!(hit.remaining_motion, end - from);
            let corrected = from + hit.normal * hit.depth;
            assert_eq!(corrected, vec2(-1, 0));
            let touches = level
                .sweep_circle(corrected, vec2(-3, 0), 1)
                .on(WALL)
                .first_hit()
                .unwrap();
            assert_eq!(touches.fraction, 0);
            assert_eq!(touches.depth, 0);
        }
    }
    Ok(())
}

#[test]
fn a_move_inside_a_wall_slides_or_leaves_without_a_push() -> Result {
    let game = arena()?;
    let level = game.level2d();
    let from = vec2(0.5, 0);
    let body = Collider2d::circle(1);
    for (delta, expected) in [(vec2(2, 3), vec2(0.5, 3)), (vec2(-3, 3), vec2(-2.5, 3))] {
        let moved = level.move_shape(from, &body, delta).on(WALL);
        let hit = moved.contacts()[0];
        assert_eq!(hit.fraction, 0);
        assert_eq!(hit.mover_position, from);
        assert_eq!(hit.depth, num(1.5));
        assert_eq!(hit.normal, vec2(-1, 0));
        assert_eq!(moved.position, expected);
    }
    Ok(())
}
