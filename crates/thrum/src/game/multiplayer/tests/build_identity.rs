use crate::prelude::*;

mod rules {
    use super::*;

    #[derive(Resource, Default)]
    pub(super) struct SurfaceRead(pub i32);

    pub(super) const FLOOR: Layer = Layer::new("floor");

    pub(super) fn level(mut level: LevelMut2d<'_>) {
        level.add_segment(vec2(0, 3), vec2(3, 3), FLOOR);
    }

    pub(super) fn observe(level: Level2d<'_>, mut read: ResMut<'_, SurfaceRead>) {
        let hit = level
            .ray(vec2(1, 5), vec2(1, 1))
            .on(FLOOR)
            .first_hit()
            .unwrap();
        read.0 = if hit.normal.y > 0 { 1 } else { -1 };
    }
}

fn game() -> Game {
    use sha2::{Digest, Sha256};

    static DIGEST: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let digest =
        DIGEST.get_or_init(|| format!("{:x}", Sha256::digest(include_bytes!("build_identity.rs"))));
    Game::new("Two sided floor")
        .add(crate::RulesModule::declared(
            module_path!(),
            "crate::game::multiplayer::tests::build_identity::rules",
            Some(digest),
            None,
            (None, None, "thrum-engine", None),
        ))
        .multiplayer(Multiplayer::players(1..=2))
        .max_entities(8)
        .resource(rules::SurfaceRead::default())
        .scene(|scene: &mut Scene| {
            scene.on_enter(rules::level);
            scene.rules(rules::observe);
        })
}

#[test]
fn the_collision_build_is_part_of_negotiation() {
    // The device probe runs this same game from two separate builds over the
    // native carrier. Keep the ordinary merge case small and simulated.
    #[cfg(target_os = "macos")]
    if let Ok(mode) = std::env::var("THRUM_MATCH_BUILD_PROBE") {
        native::probe(&mode);
        return;
    }
    let mut table = TestMatch::new(game).unwrap();
    let peer = table.join(Link::default()).unwrap();
    let before = table.peer(peer).committed_tick();
    table.step_for(seconds(0.5)).unwrap();
    assert!(table.peer(peer).committed_tick() > before + 10);
    assert_eq!(
        table.peer(peer).resource::<rules::SurfaceRead>().unwrap().0,
        1
    );
    assert!(table.digests_agree());
    println!(
        "Matching simulation build advanced from {before} to {}",
        table.peer(peer).committed_tick()
    );
}

#[cfg(target_os = "macos")]
#[path = "build_identity/native.rs"]
mod native;
