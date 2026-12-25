use thrum::prelude::*;

const PEOPLE: Layer = Layer::new("people");
const POST: Mark = Mark::new("post");

#[derive(Component)]
pub struct Guard;

fn post_a_guard(mut level: LevelMut3d, mut entities: Entities) {
    let posts = [
        vec3(-5, 0, -9),
        vec3(4, 0, -7),
        vec3(10, 1.5, -1),
        vec3(-5, 0, 8),
    ];
    for post in posts {
        level.set_mark(POST, post);
    }
    entities.spawn((
        Transform3d::at(-5, 0, -9),
        Collider3d::capsule(0.35, 1.8).standing(),
        Model::capsule(0.25, 1.8)
            .standing()
            .material(Color::hex(0x6d5078)),
        Walker3d::new().walks(1.4).runs(4),
        Senses3d::of(PEOPLE)
            .sight(18, Angle::degrees(110))
            .remembers(seconds(12)),
        Guard,
    ));
}

fn guard(mut guards: Query<(&mut Walker3d, &Senses3d), With<Guard>>) {
    for (walker, senses) in &mut guards {
        if let Some(thief) = senses.sees() {
            walker.run_to(thief);
        } else if let Some(thief) = senses.lost() {
            walker.running().search(thief, 8);
        } else if let Some(noise) = senses.heard() {
            walker.search(noise, 3);
        } else {
            walker.walk_round(POST, seconds(2));
        }
    }
}
