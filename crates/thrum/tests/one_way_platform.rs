use thrum::prelude::*;

const LEDGE: Layer = Layer::new("ledge");

#[derive(Content)]
struct Course(Tilemap);

#[test]
fn landing_supports_the_next_step() -> Result {
    let game = Game::new("Raised walkway")
        .tick_rate(1)
        .scene(|scene: &mut Scene| {
            scene.tiles(Tileset::new("catwalk").one_way('=', LEDGE));
            scene.on_enter(|courses: Content<'_, Course>, mut level: LevelMut2d<'_>| {
                level.add_tiles(&courses.get(test_id("room")).0, vec2(32, 0));
            });
        })
        .test_setup()
        .with_content("room", Course(Tilemap::from_rows(["===="])))
        .start()?;
    let level = game.level2d();
    let tolerance = num(1.0 / 1_048_576.0) * 36;
    for body in [Collider2d::rect(1, 1), Collider2d::circle(0.5)] {
        let up = level.move_shape(vec2(34, 0), &body, vec2(0, 2)).on(LEDGE);
        assert_eq!(up.position, vec2(34, 2));
        assert_eq!(up.contacts(), []);

        let fall = level
            .move_shape(vec2(34, 22), &body, vec2(0, -37))
            .on(LEDGE);
        let hit = fall.contacts().first().expect("arrival from above");
        assert_eq!((hit.normal, hit.depth), (vec2(0, 1), Num::ZERO));
        assert!((fall.position - vec2(34, 1.5)).length() <= tolerance);
        assert!(fall.on_floor(), "lost support at {:?}", fall.position);

        for start in [fall.position, vec2(34, 1.49999)] {
            let next = level.move_shape(start, &body, vec2(0, -0.1)).on(LEDGE);
            let hit = next.contacts().first().expect("initial support");
            assert_eq!(
                (hit.fraction, hit.normal, hit.depth),
                (Num::ZERO, vec2(0, 1), Num::ZERO)
            );
            assert!(next.on_floor());
            assert!((next.position - start).length() <= tolerance);
        }
    }
    for (body, left) in [
        (Collider2d::rect(1, 1), num(31.5)),
        (Collider2d::circle(0.5), num(32.0)),
    ] {
        let step = vec2(1, -0.05);
        let from = vec2(left - num(0.0001), 1.50002);
        let fall = level.move_shape(from, &body, step).on(LEDGE);
        let hit = fall
            .contacts()
            .first()
            .expect("crosses the top after entering its span");
        assert!(hit.fraction > 0 && hit.approach_speed > 0);
        assert_eq!((hit.normal, hit.depth), (vec2(0, 1), Num::ZERO));
        assert_eq!(fall.position, vec2(from.x + 1, 1.5));
        assert!(fall.on_floor());
        let next = level
            .move_shape(fall.position, &body, vec2(0, -0.2))
            .on(LEDGE);
        assert!(next.on_floor());
        assert_eq!(next.contacts()[0].fraction, Num::ZERO);
        assert_eq!(next.position, fall.position);

        let from = vec2(left - num(0.001), 1.50002);
        let missed = level.move_shape(from, &body, step).on(LEDGE);
        assert!(missed.contacts().is_empty());
        assert_eq!(missed.position, from + step);
    }
    Ok(())
}
