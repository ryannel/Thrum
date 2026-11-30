use thrum::__derive::{Declaration, IdDeclaration};
use thrum::prelude::*;

use super::{Enemy, diagnostic, folder};

#[derive(Content)]
struct DeclaredRecord {
    speed: Num,
}

static FOUNDRY_DECLARATION: IdDeclaration =
    IdDeclaration::new::<DeclaredRecord>("fondry", concat!(file!(), ":", line!()), "FOUNDRY");
const FOUNDRY: Id<DeclaredRecord> = Id::__declared(&FOUNDRY_DECLARATION);
static BAT_DECLARATION: Declaration =
    Declaration::new("bat", module_path!(), "BAT", Prefab::<()>::__requirement());
const BAT: Prefab = Prefab::__declared(&BAT_DECLARATION);

#[derive(Content)]
struct SpawnRecord {
    enemy: Prefab,
}

#[derive(Component)]
struct Species(Option<[Id<Enemy>; 1]>);

fn use_only_later(tick: Tick, levels: Content<'_, DeclaredRecord>) {
    if tick.seconds() > seconds(100) {
        assert!(levels.get(FOUNDRY).speed > 0);
    }
}

fn check_linked_names() {
    let untaken_id = || {
        Game::new("Untaken ID")
            .prefab(BAT, ())
            .scene(|scene: &mut Scene| scene.rules(use_only_later))
    };
    diagnostic(untaken_id().test(), "T0602", &["FOUNDRY", "fondry"]);
    diagnostic(
        untaken_id()
            .content::<DeclaredRecord>(folder("missing-id"))
            .test(),
        "T0602",
        &[
            "FOUNDRY",
            "fondry",
            "nearest name is \"foundry\"",
            "Use the name",
        ],
    );
    // RON fields resolve before the catalog checks linked ID declarations.
    diagnostic(
        Game::new("Unresolved prefab")
            .prefab(BAT, ())
            .content::<SpawnRecord>(folder("unresolved-prefab"))
            .scene(|_: &mut Scene| {})
            .test(),
        "T0603",
        &[
            "rooftops.ron",
            "field enemy",
            "unknown prefab \"bt\"",
            "nearest name is \"bat\"",
            "Correct",
        ],
    );
}

fn check_prefab_defaults() -> Result {
    let start = |definition| {
        Game::new("Prefab content ID")
            .prefab(BAT, definition)
            .scene(|scene: &mut Scene| {
                scene.on_enter(|mut entities: Entities<'_>| {
                    entities.spawn(BAT.at_point(Vec2::ZERO));
                });
                scene.rules(
                    |species: Single<'_, &Species>, enemies: Content<'_, Enemy>| {
                        let [id] = species.0.expect("the prefab supplies an enemy ID");
                        assert_eq!(enemies.get(id).speed, 3);
                    },
                );
            })
            .test_setup()
            .with_content("bat", Enemy { speed: num(3.0) })
            .with_content("fondry", DeclaredRecord { speed: num(9.0) })
            .start()
    };
    let species = |name| Species(Some([test_id(name)]));
    let wing = Part::new("wing");
    diagnostic(
        start(PrefabDef::new((species("bt"),))),
        "T0602",
        &[
            "prefab \"bat\"",
            "Species",
            "unknown record \"bt\"",
            "nearest name is \"bat\"",
        ],
    );
    diagnostic(
        start(PrefabDef::new(()).part(wing, (species("bt"),))),
        "T0602",
        &[
            "prefab \"bat\" part wing",
            "Species",
            "unknown record \"bt\"",
            "nearest name is \"bat\"",
        ],
    );
    start(PrefabDef::new((species("bat"),)))?.step()?;
    start(PrefabDef::new(()).part(wing, (species("bat"),)))?.step()?;
    Ok(())
}

pub(super) fn check() -> Result {
    // These are the same registration calls as the macros' linker constructors.
    // Run them only in the child to keep the other games independent.
    FOUNDRY_DECLARATION.register();
    BAT_DECLARATION.__register();
    check_linked_names();
    check_prefab_defaults()
}
