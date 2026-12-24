use thrum::{Hit, prelude::*};

const WHOLE: Layer = Layer::new("whole");
const SPLIT: Layer = Layer::new("split");
const RECTANGLE: Layer = Layer::new("rectangle");
const SEED: u32 = 0x4d3c_2b1a;

#[derive(Content)]
struct Wall {
    whole: Tilemap,
    first: Tilemap,
    second: Tilemap,
}

fn map(width: i32, height: i32, glyph: char) -> Tilemap {
    let row: String = (0..width).map(|_| glyph).collect();
    Tilemap::from_rows((0..height).map(|_| row.as_str()))
}

fn next(state: &mut u32, count: i32) -> i32 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    i32::try_from(*state >> 16).expect("upper 16 bits") % count
}

fn check_hit(
    hit: Option<Hit>,
    normal: Vec2,
    fraction: Option<Num>,
    depth: Num,
    speed: Num,
    point: Vec2,
    tolerance: Num,
    context: &str,
) {
    assert_eq!(hit.is_some(), fraction.is_some(), "{context}: {hit:?}");
    if let (Some(hit), Some(fraction)) = (hit, fraction) {
        assert!(hit.entity.is_none(), "{context}: {hit:?}");
        assert_eq!(hit.normal, normal, "{context}");
        assert!(
            (hit.fraction - fraction).abs() <= tolerance,
            "{context}: {hit:?}"
        );
        assert!((hit.depth - depth).abs() <= tolerance, "{context}: {hit:?}");
        assert!(
            (hit.approach_speed - speed).abs() <= tolerance,
            "{context}: {hit:?}"
        );
        assert!(
            (hit.point - point).length() <= tolerance,
            "{context}: {hit:?}"
        );
    }
}

#[test]
fn queries_match_the_exterior() -> Result {
    let mut state = SEED;
    for case in 0..32 {
        let width = 2 + next(&mut state, 3);
        let height = 2 + next(&mut state, 3);
        let origin = vec2(next(&mut state, 17) - 8, next(&mut state, 17) - 8);
        let across = (case / 8) % 2 == 0;
        let cut = if across {
            1 + next(&mut state, height - 1)
        } else {
            1 + next(&mut state, width - 1)
        };
        let positive = (case / 16) % 2 == 0;
        let (normal, join, first, second, offset) = if across {
            let side = if positive { width } else { 0 };
            (
                vec2(if positive { 1 } else { -1 }, 0),
                vec2(side, cut),
                map(width, cut, '%'),
                map(width, height - cut, '%'),
                vec2(0, cut),
            )
        } else {
            let side = if positive { height } else { 0 };
            (
                vec2(0, if positive { 1 } else { -1 }),
                vec2(cut, side),
                map(cut, height, '%'),
                map(width - cut, height, '%'),
                vec2(cut, 0),
            )
        };
        let game = Game::new("Tiled rectangle")
            .max_entities(4)
            .tick_rate(1)
            .scene(move |scene: &mut Scene| {
                scene.tiles(Tileset::new("wall").solid('#', WHOLE).solid('%', SPLIT));
                scene.on_enter(move |walls: Content<'_, Wall>, mut level: LevelMut2d<'_>| {
                    let wall = walls.get(test_id("wall"));
                    level.add_tiles(&wall.whole, origin);
                    level.add_tiles(&wall.first, origin);
                    level.add_tiles(&wall.second, origin + offset);
                    level.add_rect(Rect::new(origin, origin + vec2(width, height)), RECTANGLE);
                });
            })
            .test_setup()
            .with_content(
                "wall",
                Wall {
                    whole: map(width, height, '#'),
                    first,
                    second,
                },
            )
            .start()?;
        let level = game.level2d();
        let tangent = vec2(-normal.y, normal.x);
        for (name, body, support) in [
            ("point", None, Num::ZERO),
            ("box", Some(Collider2d::rect(1, 1)), num(0.5)),
            ("circle", Some(Collider2d::circle(0.5)), num(0.5)),
        ] {
            let face = origin + join + normal * support;
            let (from, step, fraction, depth) = match case % 8 {
                0 => (face + normal * 2, -normal * 4, Some(num(0.5)), Num::ZERO),
                1 => (
                    face + normal * 2 - tangent * 0.375,
                    -normal * 4 + tangent * 0.75,
                    Some(num(0.5)),
                    Num::ZERO,
                ),
                2 => (face, -normal + tangent * 0.5, Some(Num::ZERO), Num::ZERO),
                3 => (face, tangent * 0.5, Some(Num::ZERO), Num::ZERO),
                4 => (
                    face - normal * 0.25,
                    -normal + tangent * 0.5,
                    Some(Num::ZERO),
                    num(0.25),
                ),
                5 => (
                    face + normal * 1.25 - tangent * 4,
                    tangent * 8,
                    None,
                    Num::ZERO,
                ),
                6 => (
                    face + normal * 1.5 + tangent * 0.375,
                    -normal * 4 - tangent,
                    Some(num(0.375)),
                    Num::ZERO,
                ),
                _ => (face, normal + tangent * 0.5, Some(Num::ZERO), Num::ZERO),
            };
            let tolerance = num(1.0 / 1_048_576.0)
                * from
                    .x
                    .abs()
                    .max(from.y.abs())
                    .max((origin.x + width).abs())
                    .max((origin.y + height).abs())
                    .max(1)
                + step.length() * num(f32::EPSILON);
            let contacted = origin + join;
            let speed = -step.dot(normal);
            for (variant, layer) in [("rectangle", RECTANGLE), ("whole", WHOLE), ("split", SPLIT)] {
                let context = format!(
                    "seed {SEED:#x}, case {case}, {variant} {width}x{height} at {origin:?}, cut {cut}, {name}, from {from:?}, step {step:?}"
                );
                if let Some(body) = body {
                    let moved = level.move_shape(from, &body, step).on(layer);
                    check_hit(
                        moved.contacts().first().copied(),
                        normal,
                        fraction,
                        depth,
                        speed,
                        contacted,
                        tolerance,
                        &context,
                    );
                    let blocked = speed.max(0);
                    let expected = from
                        + step
                        + normal * (blocked * fraction.map_or(Num::ZERO, |t| Num::ONE - t));
                    assert!(
                        (moved.position - expected).length() <= tolerance,
                        "{context}: {:?} vs {expected:?}",
                        moved.position
                    );
                    let slid = if fraction.is_some() {
                        step + normal * blocked
                    } else {
                        step
                    };
                    assert!(
                        (moved.slide(step) - slid).length() <= tolerance,
                        "{context}"
                    );
                } else {
                    let hit = level.ray(from, from + step).on(layer).first_hit();
                    check_hit(
                        hit, normal, fraction, depth, speed, contacted, tolerance, &context,
                    );
                    if let Some(hit) = hit {
                        assert!(
                            (hit.mover_position + hit.remaining_motion - from - step).length()
                                <= tolerance,
                            "{context}"
                        );
                    }
                }
            }
        }
    }

    let game = Game::new("L-shaped wall")
        .max_entities(4)
        .scene(|scene: &mut Scene| {
            scene.tiles(Tileset::new("wall").solid('#', WHOLE));
            scene.on_enter(|walls: Content<'_, Opening>, mut level: LevelMut2d<'_>| {
                level.load(&walls.get(test_id("opening")).0);
                level.add_rect(Rect::new(vec2(0, 1), vec2(1, 2)), RECTANGLE);
            });
        })
        .test_setup()
        .with_content("opening", Opening(Tilemap::from_rows(["# ", "##"])))
        .start()?;
    let level = game.level2d();
    assert!(
        level
            .ray(vec2(2.75, 1.5), vec2(1.25, 1.5))
            .on(WHOLE)
            .first_hit()
            .is_none()
    );
    let hit = level
        .ray(vec2(2.75, 1.5), vec2(0.25, 1.5))
        .on(WHOLE)
        .first_hit()
        .expect("wall beyond the opening");
    assert_eq!((hit.point, hit.normal), (vec2(1, 1.5), vec2(1, 0)));
    let join = level
        .ray(vec2(2.75, 1), vec2(0.25, 1))
        .on(WHOLE)
        .first_hit()
        .expect("grazing the lower row must stop where the upper row begins");
    assert_eq!((join.point, join.normal), (vec2(1, 1), vec2(1, 0)));
    let corner = |layer| {
        level
            .sweep_circle(vec2(2, 3), vec2(0.5, 1.5), 0.5)
            .on(layer)
            .first_hit()
            .expect("convex corner")
    };
    let (tile, rect) = (corner(WHOLE), corner(RECTANGLE));
    assert_eq!(tile.point, vec2(1, 2));
    assert!((tile.normal - rect.normal).length() <= 0.000_01);
    assert!((tile.fraction - rect.fraction).abs() <= 0.000_01);
    assert!((tile.approach_speed - rect.approach_speed).abs() <= 0.000_1);
    super::level_contacts::tiled_face_rays_match_the_same_rect_at_a_row_join()?;
    check_corner_arrivals()
}

#[derive(Content)]
struct Opening(Tilemap);

fn check_corner_arrivals() -> Result {
    let game = Game::new("Rectangle corners")
        .tick_rate(1)
        .scene(|scene: &mut Scene| {
            scene.tiles(Tileset::new("wall").solid('#', WHOLE).solid('%', SPLIT));
            scene.on_enter(|walls: Content<'_, Wall>, mut level: LevelMut2d<'_>| {
                let wall = walls.get(test_id("wall"));
                level.load(&wall.whole);
                level.add_tiles(&wall.first, Vec2::ZERO);
                level.add_tiles(&wall.second, vec2(1, 0));
                level.add_rect(Rect::new(Vec2::ZERO, vec2(3, 3)), RECTANGLE);
            });
        })
        .test_setup()
        .with_content(
            "wall",
            Wall {
                whole: map(3, 3, '#'),
                first: map(1, 3, '%'),
                second: map(2, 3, '%'),
            },
        )
        .start()?;
    let level = game.level2d();
    let ray_from = vec2(-0.00001, 3.000_002);
    let ray_to = vec2(1, 2.95);
    for layer in [RECTANGLE, WHOLE, SPLIT] {
        let hit = level
            .ray(ray_from, ray_to)
            .on(layer)
            .first_hit()
            .expect("ray enters the top");
        assert_eq!((hit.normal, hit.depth), (vec2(0, 1), Num::ZERO));
        assert!((hit.fraction - num(0.000_038_15)).abs() <= 0.000_001);
        assert!((hit.approach_speed - num(0.05)).abs() <= 0.000_004);

        // A nearly perpendicular landing meets the top at the map join.
        let from = vec2(0.9998, 5.5);
        let step = vec2(0.001, -10);
        let endpoint = vec2(from.x + step.x, 3.5);
        let slid = vec2(step.x, 0);
        let tolerance = num(5.5 / 1_048_576.0) + step.length() * num(f32::EPSILON);
        for body in [Collider2d::rect(1, 1), Collider2d::circle(0.5)] {
            let moved = level.move_shape(from, &body, step).on(layer);
            let hit = moved.contacts().first().expect("body lands on the top");
            assert_eq!(hit.normal, vec2(0, 1));
            assert!((hit.mover_position - vec2(1, 3.5)).length() <= tolerance);
            assert!(moved.on_floor());
            assert!(
                (moved.position - endpoint).length() <= tolerance,
                "lost flat-face travel on {layer:?}: {:?} vs {endpoint:?}",
                moved.position
            );
            assert_eq!(moved.slide(step), slid);
        }

        for (corner, outward) in [
            (vec2(3, 3), vec2(1, 1)),
            (vec2(0, 3), vec2(-1, 1)),
            (vec2(3, 0), vec2(1, -1)),
            (Vec2::ZERO, vec2(-1, -1)),
        ] {
            let orient = |x: Num, y: Num| vec2(x * outward.x, y * outward.y);
            let from = corner + orient(num(0.81), num(0.27));
            let step = orient(num(-1.06), num(-0.21));
            let moved = level
                .move_shape(from, &Collider2d::circle(0.5), step)
                .on(layer);
            let hit = moved
                .contacts()
                .first()
                .expect("circle meets convex corner");
            let normal = orient(num(0.916_261_7), num(0.400_580_2));
            let endpoint = corner + orient(num(0.395_992_5), num(0.342_421));
            let slid = orient(num(-0.093_014_4), num(0.212_755_7));
            assert!((hit.fraction - num(0.331_951_98)).abs() <= 0.000_004);
            assert_eq!(hit.point, corner);
            assert!((hit.normal - normal).length() <= 0.000_004);
            assert!((hit.approach_speed - num(1.055_359_4)).abs() <= 0.000_004);
            assert!(
                (moved.position - endpoint).length() <= 0.000_004,
                "lost corner slide on {layer:?} at {corner:?}: {:?} from {:?}",
                moved.position,
                moved.contacts()
            );
            assert!((moved.slide(step) - slid).length() <= 0.000_004);
            assert_eq!(moved.contacts().len(), 1);
        }
    }
    Ok(())
}
