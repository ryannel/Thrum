use thrum::prelude::*;

const FLOOR: Layer = Layer::new("floor");
const WALL: Layer = Layer::new("wall");
const CEILING: Layer = Layer::new("ceiling");
const LEDGE: Layer = Layer::new("ledge");
const ACTORS: Layer = Layer::new("actors");
const MOVER: Layer = Layer::new("mover");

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

#[derive(Resource, Default)]
struct Travel {
    mover: Option<Entity>,
    end: Vec2,
    teleport: bool,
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
