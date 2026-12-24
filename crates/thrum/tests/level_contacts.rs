use thrum::{Hit, prelude::*};

const FLOOR: Layer = Layer::new("floor");
const WALL: Layer = Layer::new("wall");
const CEILING: Layer = Layer::new("ceiling");
const LEDGE: Layer = Layer::new("ledge");
const ACTORS: Layer = Layer::new("actors");
const MOVER: Layer = Layer::new("mover");
const SOLID_TILES: Layer = Layer::new("solid-tiles");
const SOLID_SEGMENT: Layer = Layer::new("solid-segment");

#[derive(Content)]
struct Room {
    map: Tilemap,
}

fn fixtures(room: Content<'_, Room>, mut level: LevelMut2d<'_>) {
    level.add_tiles(&room.get(test_id("ledge")).map, vec2(-1, 2));
    level.add_rect(Rect::new(vec2(-10, -1), vec2(10, 0)), FLOOR);
    level.add_rect(Rect::new(vec2(4, 0), vec2(5, 6)), WALL);
    level.add_rect(Rect::new(vec2(-10, 6), vec2(10, 7)), CEILING);
}

#[test]
fn box_and_circle_land_slide_and_cross_one_way_from_below() -> Result {
    let game = Game::new("Fixed contacts")
        .scene(|scene: &mut Scene| {
            scene.tiles(Tileset::new("stone").one_way('=', LEDGE));
            scene.on_enter(fixtures);
        })
        .test_setup()
        .with_content(
            "ledge",
            Room {
                map: Tilemap::from_rows(["=="]),
            },
        )
        .start()?;
    let level = game.level2d();
    for body in [Collider2d::rect(1, 1), Collider2d::circle(0.5)] {
        let fall = level.move_shape(vec2(0, 2), &body, vec2(1, -3)).on(FLOOR);
        assert_eq!(fall.position, vec2(1, 0.5));
        assert!(fall.on_floor() && fall.blocked());
        assert_eq!(fall.floor().unwrap().normal, vec2(0, 1));
        assert_eq!(fall.slide(vec2(2, -8)), vec2(2, 0));
        let wall = level.move_shape(vec2(0, 1), &body, vec2(5, 3)).on(WALL);
        assert_eq!(wall.position, vec2(3.5, 4));
        assert_eq!(wall.wall(), Some(Side::Right));
        assert_eq!(wall.contacts()[0].normal, vec2(-1, 0));
        assert_eq!(wall.slide(vec2(8, 2)), vec2(0, 2));
        assert_eq!(
            level
                .move_shape(wall.position, &body, Vec2::ZERO)
                .on(WALL)
                .wall(),
            Some(Side::Right)
        );
        let ceiling = level.move_shape(vec2(0, 4), &body, vec2(0, 3)).on(CEILING);
        assert!(ceiling.on_ceiling());
        assert_eq!(ceiling.position, vec2(0, 5.5));
        assert_eq!(ceiling.contacts()[0].normal, vec2(0, -1));

        let up = level.move_shape(vec2(0, 1), &body, vec2(0, 4)).on(LEDGE);
        assert_eq!(up.contacts(), []);
        assert_eq!(up.position, vec2(0, 5));
        let down = level.move_shape(up.position, &body, vec2(0, -4)).on(LEDGE);
        assert!(down.on_floor());
        assert_eq!(down.position, vec2(0, 3.5));
    }
    Ok(())
}

#[test]
fn box_and_circle_report_both_impacts_on_a_simultaneous_landing() -> Result {
    let floor = Rect::new(vec2(-4, -1), vec2(4, 0));
    let wall = Rect::new(vec2(2, 0), vec2(3, 4));
    let end = vec2(1.5, 0.5);
    for recipe in [[floor, wall], [wall, floor]] {
        let game = Game::new("Simultaneous landing")
            .tick_rate(1)
            .scene(move |scene: &mut Scene| {
                scene.on_enter(move |mut level: LevelMut2d<'_>| {
                    for rect in recipe {
                        level.add_rect(rect, FLOOR);
                    }
                });
            })
            .test()?;
        for body in [Collider2d::rect(1, 1), Collider2d::circle(0.5)] {
            for scale in [1, 2] {
                let step = vec2(1, -1) * scale;
                let moved = game
                    .level2d()
                    .move_shape(vec2(0.5, 1.5), &body, step)
                    .on(FLOOR);
                assert_eq!(moved.position, end);
                assert!(moved.on_floor());
                assert_eq!(moved.wall(), Some(Side::Right));
                assert_eq!(moved.contacts().len(), 2);
                for normal in [vec2(0, 1), vec2(-1, 0)] {
                    let hit = moved
                        .contacts()
                        .iter()
                        .find(|hit| hit.normal == normal)
                        .expect("impact on the approached face");
                    assert_eq!(hit.fraction, Num::ONE / Num::from(scale));
                    assert_eq!(hit.depth, Num::ZERO);
                    assert_eq!(hit.mover_position, end);
                    assert_eq!(hit.remaining_motion, Vec2::ZERO);
                    assert_eq!(hit.approach_speed, Num::from(scale));
                }
                assert_eq!(moved.slide(step), Vec2::ZERO);
                assert_eq!(moved.slide(-step), -step);
            }
        }
    }
    Ok(())
}

#[test]
fn long_drop_ends_at_rest_on_solid_floor() -> Result {
    let game = Game::new("Solid-floor landing")
        .scene(|scene: &mut Scene| {
            scene.tiles(Tileset::new("stone").solid('#', SOLID_TILES));
            scene.on_enter(|room: Content<'_, Room>, mut level: LevelMut2d<'_>| {
                level.load(&room.get(test_id("floor")).map);
                level.add_rect(Rect::new(Vec2::ZERO, vec2(3, 3)), FLOOR);
                level.add_segment(vec2(0, 3), vec2(3, 3), SOLID_SEGMENT);
            });
        })
        .test_setup()
        .with_content(
            "floor",
            Room {
                map: Tilemap::from_rows(["###"; 3]),
            },
        )
        .start()?;
    let level = game.level2d();
    for body in [Collider2d::rect(1, 1), Collider2d::circle(0.5)] {
        for layer in [FLOOR, SOLID_TILES, SOLID_SEGMENT] {
            let fall = level
                .move_shape(vec2(1.5, 46), &body, vec2(0, -79))
                .on(layer);
            let hit = fall.contacts().first().expect("floor impact");
            assert!(hit.fraction > 0);
            assert_eq!((hit.normal, hit.depth), (vec2(0, 1), Num::ZERO));
            assert_eq!(fall.position, vec2(1.5, 3.5));
            assert!(fall.on_floor());
            let next = level
                .move_shape(fall.position, &body, vec2(0, -0.1))
                .on(layer);
            assert!(next.on_floor());
            assert_eq!(next.contacts()[0].fraction, Num::ZERO);
            assert_eq!(next.position, fall.position);
        }
    }
    Ok(())
}

#[derive(Resource, Default)]
struct Travel {
    mover: Option<Entity>,
    end: Vec2,
    teleport: bool,
    after_cut: Vec2,
}

#[derive(Resource, Default)]
struct Contacts(Option<Hit>, Vec2);

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn travel(travel: Res<'_, Travel>, mut at: Query<'_, &mut Transform2d>) {
    let at = at.get_mut(travel.mover).expect("mover");
    if travel.teleport {
        at.teleport(travel.end);
        at.position += travel.after_cut;
    } else {
        at.position = travel.end;
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn sweep(travel: Res<'_, Travel>, space: Space2d<'_>, mut contacts: ResMut<'_, Contacts>) {
    let path = space.motion_of(travel.mover.expect("mover"));
    contacts.0 = path.sweep().on((WALL, ACTORS)).first_hit();
    contacts.1 = path.delta();
}

fn mixed() -> Result<thrum::TestGame> {
    Game::new("Mixed contacts")
        .resource(Travel::default())
        .resource(Contacts::default())
        .scene(|scene: &mut Scene| {
            scene.on_enter(|mut level: LevelMut2d<'_>| {
                level.add_rect(Rect::new(vec2(4, 0), vec2(5, 2)), WALL);
            });
            scene.rules((travel, sweep));
        })
        .test()
}

#[test]
fn ray_and_motion_choose_the_earliest_layer_and_teleport_starts_at_its_destination() -> Result {
    for (other_x, teleport) in [(2, false), (7, false), (2, true)] {
        let mut game = mixed()?;
        let mover = game.spawn((Transform2d::at(0, 1), Collider2d::circle(0.25).on(MOVER)))?;
        let struck = game.spawn((
            Transform2d::at(other_x, 1),
            Collider2d::circle(0.25).on(ACTORS),
        ))?;
        let ray = game
            .run(|space: Space2d<'_>| {
                space
                    .ray(vec2(0, 1), vec2(10, 1))
                    .on((WALL, ACTORS))
                    .first_hit()
            })?
            .unwrap();
        let expected = if other_x == 2 {
            (ACTORS, Some(struck))
        } else {
            (WALL, None)
        };
        assert_eq!((ray.layer, ray.entity), expected);
        game.set_resource(Travel {
            mover: Some(mover),
            end: vec2(10, 1),
            teleport,
            after_cut: Vec2::ZERO,
        })?;
        game.step()?;
        let contacts = game.resource::<Contacts>()?;
        if teleport {
            assert_eq!(contacts.0, None);
            assert_eq!(contacts.1, Vec2::ZERO);
        } else {
            let hit = contacts.0.unwrap();
            assert_eq!((hit.layer, hit.entity), expected);
            assert_eq!(hit.mover_position + hit.remaining_motion, vec2(10, 1));
        }
    }
    Ok(())
}

#[test]
fn a_parented_teleport_sweeps_the_composed_path_after_the_cut() -> Result {
    for turn in [Angle::degrees(0), Angle::degrees(90)] {
        let mut game = mixed()?;
        let origin = vec2(10, 10);
        let parent = game.spawn((Transform2d::at(origin.x, origin.y).turned(turn).scaled(2),))?;
        let mover = game.spawn((Transform2d::ORIGIN, Collider2d::circle(0.125).on(MOVER)))?;
        game.run(move |mut entities: Entities<'_>| {
            entities
                .attach(mover)
                .to(parent)
                .keep_local(Transform2d::ORIGIN);
        })?;
        let watch = origin + turn.rotate(vec2(5, 0));
        let struck = game.spawn((
            Transform2d::at(watch.x, watch.y),
            Collider2d::circle(0.125).on(ACTORS),
        ))?;
        let skipped = origin + turn.rotate(vec2(2, 0));
        game.spawn((
            Transform2d::at(skipped.x, skipped.y),
            Collider2d::circle(0.125).on(ACTORS),
        ))?;
        game.set_resource(Travel {
            mover: Some(mover),
            end: vec2(2, 0),
            teleport: true,
            after_cut: vec2(2, 0),
        })?;
        game.step()?;
        let contacts = game.resource::<Contacts>()?;
        let hit = contacts.0.expect("contact after the cut");
        assert_eq!(hit.entity, Some(struck));
        assert!((hit.fraction - num(0.15625)).abs() <= 0.000_01);
        assert!((contacts.1 - turn.rotate(vec2(4, 0))).length() <= 0.000_01);
        let end = hit.mover_position + hit.remaining_motion;
        assert!((end - (origin + turn.rotate(vec2(8, 0)))).length() <= 0.000_01);
        let digest = game.digest();
        game.rewind(1)?;
        assert!(game.replay_next()?);
        assert_eq!(game.resource::<Contacts>()?, contacts);
        assert_eq!(game.digest(), digest);
    }
    Ok(())
}

#[test]
fn rays_enter_the_solid_union_at_tile_and_map_joins() -> Result {
    let mut game = Game::new("Tiled wall ray")
        .scene(|scene: &mut Scene| {
            scene.tiles(Tileset::new("stone").solid('#', WALL));
            scene.on_enter(|room: Content<'_, Room>, mut level: LevelMut2d<'_>| {
                let column = &room.get(test_id("column")).map;
                level.load(column);
                level.add_tiles(column, vec2(1, 0));
            });
        })
        .test_setup()
        .with_content(
            "column",
            Room {
                map: Tilemap::from_rows(["#", "#"]),
            },
        )
        .start()?;
    let actor = game.spawn((Transform2d::at(2.5, 1), Collider2d::circle(0.25).on(ACTORS)))?;
    let from = vec2(-2, 1);
    let to = vec2(3, 1);
    let level = game.level2d();
    for (from, to, point, normal) in [
        (from, to, vec2(0, 1), vec2(-1, 0)),
        (vec2(4, 1), vec2(-1, 1), vec2(2, 1), vec2(1, 0)),
        (vec2(1, -2), vec2(1, 3), vec2(1, 0), vec2(0, -1)),
        (vec2(1, 4), vec2(1, -1), vec2(1, 2), vec2(0, 1)),
    ] {
        let hit = level
            .ray(from, to)
            .on(WALL)
            .first_hit()
            .unwrap_or_else(|| panic!("ray from {from:?} to {to:?} missed the wall"));
        assert_eq!((hit.entity, hit.layer, hit.normal), (None, WALL, normal));
        assert!((hit.fraction - num(0.4)).abs() <= 0.000_01);
        assert!((hit.point - point).length() <= 0.000_01);
        assert!((hit.approach_speed - num(300.0)).abs() <= 0.001);
        assert!((hit.mover_position + hit.remaining_motion - to).length() <= 0.000_01);
    }
    for y in [0, 2] {
        assert!(
            level
                .ray(vec2(-2, y), vec2(3, y))
                .on(WALL)
                .first_hit()
                .is_none(),
            "a ray gliding along an outer face does not enter the solid"
        );
    }
    game.run(move |space: Space2d<'_>| {
        let hit = space.ray(from, to).on((WALL, ACTORS)).first_hit().unwrap();
        assert_eq!((hit.entity, hit.layer), (None, WALL));
        assert!((hit.fraction - num(0.4)).abs() <= 0.000_01);
        let hit = space.ray(to, from).on((WALL, ACTORS)).first_hit().unwrap();
        assert_eq!((hit.entity, hit.layer), (Some(actor), ACTORS));
    })
}

#[test]
pub(super) fn tiled_face_rays_match_the_same_rect_at_a_row_join() -> Result {
    const RECTANGLE: Layer = Layer::new("rectangle");
    let mut game = Game::new("Tiled wall face")
        .tick_rate(1)
        .scene(|scene: &mut Scene| {
            scene.tiles(Tileset::new("stone").solid('#', WALL));
            scene.on_enter(|room: Content<'_, Room>, mut level: LevelMut2d<'_>| {
                level.load(&room.get(test_id("column")).map);
                level.add_rect(Rect::new(vec2(0, 0), vec2(1, 2)), RECTANGLE);
            });
        })
        .test_setup()
        .with_content(
            "column",
            Room {
                map: Tilemap::from_rows(["#", "#"]),
            },
        )
        .start()?;
    let actor = game.spawn((Transform2d::at(2, 1), Collider2d::circle(0.25).on(ACTORS)))?;
    for (from, to, fraction, speed) in [
        (vec2(0, 1), vec2(3, 1), 0.0, 3),
        (vec2(0, 1), vec2(3, 2), 0.0, 3),
        (vec2(0, 1), vec2(3, 0), 0.0, 3),
        (vec2(0, 1), vec2(-3, 1), 0.0, -3),
        (vec2(0, 1), vec2(0, 2), 0.0, 0),
        (vec2(-2, 0), vec2(2, 2), 0.5, 4),
        (vec2(-2, 2), vec2(2, 0), 0.5, 4),
        (
            vec2(-197_720, 1),
            vec2(147_337, 1),
            197_720.0 / 345_057.0,
            345_057,
        ),
    ] {
        let level = game.level2d();
        let rectangle = level.ray(from, to).on(RECTANGLE).first_hit().unwrap();
        let assert_contact = |hit: Hit| {
            assert_eq!((hit.entity, hit.layer), (None, WALL));
            assert_eq!(hit.normal, vec2(-1, 0), "ray {from:?} to {to:?}");
            assert_eq!(
                (hit.fraction, hit.depth, hit.approach_speed),
                (num(fraction), Num::ZERO, Num::from(speed))
            );
            assert_eq!(hit.normal, rectangle.normal);
            assert_eq!(hit.point, rectangle.point);
            assert_eq!(hit.mover_position, rectangle.mover_position);
            assert_eq!(hit.remaining_motion, rectangle.remaining_motion);
            assert_eq!(hit.approach_speed, rectangle.approach_speed);
        };
        assert_contact(
            level
                .ray(from, to)
                .on(WALL)
                .first_hit()
                .unwrap_or_else(|| panic!("ray from {from:?} to {to:?} missed the wall")),
        );
        assert_contact(game.run(move |space: Space2d<'_>| {
            space.ray(from, to).on((WALL, ACTORS)).first_hit().unwrap()
        })?);
    }
    game.run(move |space: Space2d<'_>| {
        let hit = space
            .ray(vec2(3, 1), vec2(0, 1))
            .on((WALL, ACTORS))
            .first_hit()
            .unwrap();
        assert_eq!((hit.entity, hit.layer), (Some(actor), ACTORS));
    })
}

#[test]
fn a_box_keeps_its_tangent_across_uneven_rows_of_a_solid_wall() -> Result {
    let game = Game::new("Tiled wall")
        .scene(|scene: &mut Scene| {
            scene.tiles(Tileset::new("stone").solid('#', WALL).solid('%', WALL));
            scene.on_enter(|room: Content<'_, Room>, mut level: LevelMut2d<'_>| {
                level.load(&room.get(test_id("lower")).map);
                level.add_tiles(&room.get(test_id("upper")).map, vec2(0, 2));
            });
        })
        .test_setup()
        .with_content(
            "lower",
            Room {
                map: Tilemap::from_rows(["##", "#"]),
            },
        )
        .with_content(
            "upper",
            Room {
                map: Tilemap::from_rows(["#", "%##"]),
            },
        )
        .start()?;
    let level = game.level2d();
    let from = vec2(-0.5, 0.25);
    for body in [Collider2d::rect(1, 1), Collider2d::circle(0.5)] {
        let travel = vec2(0, 3);
        let climbed = level.move_shape(from, &body, travel).on(WALL);
        assert!((climbed.position - (from + travel)).length() <= 0.000_01);
        assert!((climbed.slide(travel) - travel).length() <= 0.000_01);
        assert_eq!(climbed.wall(), Some(Side::Right));
        assert!(
            climbed
                .contacts()
                .iter()
                .all(|hit| hit.normal.y.abs() <= 0.000_01)
        );
        let arriving = level
            .move_shape(vec2(-1.5, 0.25), &body, vec2(2, 3))
            .on(WALL);
        assert!((arriving.position - (from + travel)).length() <= 0.000_01);
        assert!((arriving.slide(vec2(2, 3)) - travel).length() <= 0.000_01);
    }
    Ok(())
}

#[test]
fn a_move_can_exclude_its_own_collider() -> Result {
    let mut game = mixed()?;
    let body = Collider2d::circle(0.5).on(ACTORS);
    let me = game.spawn((Transform2d::at(0, 1), body))?;
    let other = game.spawn((Transform2d::at(3, 1), body))?;
    game.run(move |space: Space2d<'_>| {
        let from = vec2(0, 1);
        let step = vec2(7, 0);
        let includes_me = space.move_shape(from, &body, step).on(ACTORS);
        let first = includes_me.contacts()[0];
        assert_eq!(first.entity, Some(me));
        assert_eq!(first.fraction, 0);
        let except_me = space.move_shape(from, &body, step).except(me).on(ACTORS);
        assert_eq!(except_me.contacts()[0].entity, Some(other));
        assert_eq!(except_me.position, vec2(2, 1));
    })
}

#[test]
fn fixed_segment_and_tile_span_preserve_query_geometry() -> Result {
    let game = Game::new("Ramp and tiles")
        .scene(|scene: &mut Scene| {
            scene.tiles(Tileset::new("stone").solid('#', FLOOR));
            scene.on_enter(|room: Content<'_, Room>, mut level: LevelMut2d<'_>| {
                level.load(&room.get(test_id("span")).map);
                level.add_segment(vec2(4, 0), vec2(8, 4), LEDGE);
            });
        })
        .test_setup()
        .with_content(
            "span",
            Room {
                map: Tilemap::from_rows(["####"]),
            },
        )
        .start()?;
    let level = game.level2d();
    let circle = Collider2d::circle(0.4);
    let cells: Vec<_> = level
        .touching(vec2(2.9, 0.5), &circle)
        .on(FLOOR)
        .iter()
        .map(|tile| tile.cell)
        .collect();
    assert_eq!(cells, [Some((2, 0)), Some((3, 0))]);
    let ray = level
        .ray(vec2(6, 5), vec2(6, 0))
        .on(LEDGE)
        .first_hit()
        .unwrap();
    assert_eq!(ray.point, vec2(6, 2));
    let square = Collider2d::rect(1, 1);
    let moved = level
        .move_shape(vec2(6, 5), &square, vec2(0, -2.5))
        .on(LEDGE);
    let hit = moved.contacts().first().unwrap();
    assert!((hit.mover_position.y - 3).abs() <= 0.000_01);
    assert!(hit.normal.x < 0 && hit.normal.y > 0);
    assert!(moved.position.x < 6);
    Ok(())
}

#[test]
fn segment_rays_report_the_entered_face_in_either_endpoint_order() -> Result {
    let game = Game::new("Two-sided segment")
        .tick_rate(1)
        .scene(|scene: &mut Scene| {
            scene.on_enter(|mut level: LevelMut2d<'_>| {
                level.add_segment(vec2(0, 3), vec2(3, 3), FLOOR);
                level.add_segment(vec2(3, 3), vec2(0, 3), LEDGE);
            });
        })
        .test()?;
    let level = game.level2d();
    for (from_y, to_y, normal) in [(5, 1, vec2(0, 1)), (1, 5, vec2(0, -1))] {
        for (from_x, to_x, hit_x) in [(1, 1, 1), (0, 2, 1), (0, 0, 0)] {
            for layer in [FLOOR, LEDGE] {
                let hit = level
                    .ray(vec2(from_x, from_y), vec2(to_x, to_y))
                    .on(layer)
                    .first_hit()
                    .expect("ray crosses the segment");
                assert_eq!(hit.point, vec2(hit_x, 3));
                assert_eq!((hit.fraction, hit.depth), (num(0.5), Num::ZERO));
                assert_eq!(hit.normal, normal, "segment on {layer:?} from y={from_y}");
                assert_eq!(hit.approach_speed, 4);
            }
        }
    }
    Ok(())
}
