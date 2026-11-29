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

#[derive(Content)]
struct TiledRoom(Tilemap);

fn tiled(rows: &[&str]) -> Result<thrum::TestGame> {
    Game::new("Tiled depth")
        .scene(|scene: &mut Scene| {
            scene.tiles(Tileset::new("stone").solid('#', WALL));
            scene.on_enter(|room: Content<'_, TiledRoom>, mut level: LevelMut2d<'_>| {
                level.load(&room.get(test_id("room")).0);
            });
        })
        .test_setup()
        .with_content("room", TiledRoom(Tilemap::from_rows(rows.iter().copied())))
        .start()
}

#[test]
fn a_tiled_face_uses_the_exterior_for_all_three_contact_kinds() -> Result {
    let game = tiled(&["####", "###", "####", "####", "##", "####"])?;
    let level = game.level2d();
    let from = vec2(0.5, 3.5);
    let toward = vec2(2, 3.5);
    let away = vec2(-3, 4.5);
    for (start, end, depth) in [
        (vec2(-3, 3.5), toward, num(0.0)),
        (vec2(-1, 3.5), toward, num(0.0)),
        (vec2(-1, 3.5), away, num(0.0)),
        (from, toward, num(1.5)),
        (from, away, num(1.5)),
    ] {
        let hit = level
            .sweep_circle(start, end, 1)
            .on(WALL)
            .first_hit()
            .unwrap();
        assert_eq!(hit.normal, vec2(-1, 0));
        assert_eq!(hit.depth, depth);
        assert_eq!(hit.mover_position + hit.remaining_motion, end);
        assert_eq!(hit.fraction == 0, start.x >= -1);
        let corrected = hit.mover_position + hit.normal * hit.depth;
        assert!((corrected.x + 1).abs() <= TOLERANCE * 6);
        let resting = level.sweep_circle(corrected, corrected, 1).on(WALL);
        assert_eq!(resting.first_hit().unwrap().depth, 0);
        assert!(resting.hits().all(|contact| contact.depth == 0));
    }
    let body = Collider2d::circle(1);
    for (step, expected) in [(vec2(-3, 1), vec2(-2.5, 4.5)), (vec2(2, 1), vec2(0.5, 4.5))] {
        let moved = level.move_shape(from, &body, step).on(WALL);
        assert_eq!(moved.contacts()[0].depth, num(1.5));
        assert_eq!(moved.position, expected);
    }
    Ok(())
}

#[test]
fn correction_at_a_concave_corner_clears_both_tile_runs() -> Result {
    let game = tiled(&["# ", "##"])?;
    let level = game.level2d();
    let at = vec2(1, 1);
    for body in [Collider2d::rect(0.5, 0.5), Collider2d::circle(0.25)] {
        let still = level.move_shape(at, &body, Vec2::ZERO).on(WALL);
        let hit = still.contacts()[0];
        let corrected = at + hit.normal * hit.depth;
        assert!((corrected - vec2(1.25, 1.25)).length() <= TOLERANCE * 2);
        let after = level.move_shape(corrected, &body, Vec2::ZERO).on(WALL);
        assert!(after.contacts().iter().all(|contact| contact.depth == 0));
    }
    Ok(())
}
