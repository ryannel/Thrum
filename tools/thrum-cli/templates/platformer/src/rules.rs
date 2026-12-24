//! Skylark's authoritative rules and game data.

use thrum::prelude::*;

use crate::art;

#[derive(Actions)]
/// Actions used by the platforming rules.
pub struct Controls {
    #[bind(Keys::A_D, Keys::LEFT_RIGHT, Pad::LEFT_STICK_X, Touch::stick_x())]
    /// Left and right movement.
    pub run: Axis,
    #[bind(Key::Space, Pad::SOUTH, Touch::button("Jump"))]
    /// Jump press and release.
    pub jump: Button,
    #[bind(Key::R, Pad::NORTH)]
    #[label("Change the roofs")]
    /// Change the current roof sheet.
    pub relight: Button,
    #[bind(Key::T, Pad::WEST)]
    #[label("Back to the checkpoint")]
    /// Return to the current checkpoint for the camera cut.
    pub restart: Button,
}

#[derive(Content)]
/// One authored level record.
pub struct LevelDef {
    /// Display name.
    pub name: String,
    /// Target completion time.
    pub par: Seconds,
    /// Following level, if one is available.
    pub next: Option<Id<LevelDef>>,
    /// Collision, markers and placed pickups.
    pub tiles: Tilemap,
}

ids! {
    /// The course that starts the game.
    pub const ROOFTOPS: Id<LevelDef> = "rooftops";
    /// The course after Rooftops.
    pub const FOUNDRY: Id<LevelDef> = "foundry";
}

#[derive(Scene)]
/// The course and its planned route.
pub struct Level {
    /// The entered course.
    pub def: Id<LevelDef>,
    /// Courses queued after this one.
    pub route: List<Id<LevelDef>, 4>,
}

impl Default for Level {
    fn default() -> Self {
        Self {
            def: ROOFTOPS,
            route: List::from([FOUNDRY]),
        }
    }
}

#[derive(Phase)]
/// The rules running within one level.
pub enum Stage {
    /// The regular course, which can be cleared.
    Playing,
    /// Controls and pickups without clearing the course.
    Practice,
    /// The hero has reached the end.
    Cleared,
}

#[derive(Settings)]
/// Movement settings shared by all heroes.
pub struct Feel {
    #[slider(4.0..=14.0, default = 9.0, label = "Run speed")]
    /// Horizontal speed in units per second.
    pub run_speed: Num,
    #[slider(8.0..=24.0, default = 16.0, label = "Jump speed")]
    /// Initial upward speed in units per second.
    pub jump_speed: Num,
    #[slider(20.0..=80.0, default = 48.0, label = "Gravity")]
    /// Downward acceleration.
    pub gravity: Num,
}

#[derive(Component, Default)]
/// The state of one player character.
pub struct Hero {
    /// Current velocity.
    pub velocity: Vec2,
    /// Whether the last move found support.
    pub on_floor: bool,
    /// Remaining grace time after floor contact.
    pub coyote: Timer,
    /// Remaining time for a press awaiting floor contact.
    pub buffered_jump: Timer,
    /// The last claimed checkpoint.
    pub checkpoint: Vec2,
    /// Delay before this hero returns to their checkpoint.
    pub dying: Timer,
}

#[derive(Component)]
/// The direction the hero faces between steps.
pub struct Facing(pub Side);

#[derive(Component)]
/// A pickup placed by the level.
pub struct Coin;

#[derive(Resource, Default)]
/// The scene’s progress and following course.
pub struct Run {
    /// Pickups collected during this run.
    pub coins: u32,
    /// Following level, if one is available.
    pub next: Option<Id<LevelDef>>,
    piece: Option<LevelPiece>,
    dusk: bool,
}

#[derive(Event)]
/// One buffered or immediate jump that took effect.
pub struct Jumped {
    /// The footwork began at this character position.
    pub at: Vec2,
}

#[derive(Event)]
/// The hero met the floor after a fall.
pub struct Landed {
    /// The fall ended at this character position.
    pub at: Vec2,
    /// The downward speed at the moment of landing, in units per second.
    pub speed: Num,
}

const TERRAIN: Layer = Layer::new("terrain");
const SPIKES: Layer = Layer::new("spikes");
const COINS: Layer = Layer::new("coins");
const START: Mark = Mark::new("start");
const FLAG: Mark = Mark::new("flag");

prefabs! {
    const HERO: Prefab<Hero> = "hero";
    const COIN: Prefab = "coin";
}

/// Register the hero and the map’s pickup prefab.
pub fn prefabs(game: Game) -> Game {
    game.prefab(
        HERO,
        (
            Collider2d::rect(0.8, 1.4),
            Facing(Side::Right),
            Sprite::new(art::hero::IDLE),
        ),
    )
    .prefab(
        COIN,
        (
            Coin,
            Collider2d::circle(0.3).on(COINS),
            Shape2d::circle(0.19).color(Color::rgb(1.0, 0.74, 0.2)),
        ),
    )
}

/// Describe the authoritative rules for a course.
pub fn level(scene: &mut Scene<Level>) {
    scene.tiles(
        Tileset::new(art::ROOFS)
            .draws('#', art::roofs::BRICK)
            .draws('=', art::roofs::RAIL)
            .draws('^', art::roofs::SPIKES)
            .solid('#', TERRAIN)
            .one_way('=', TERRAIN)
            .solid('^', SPIKES)
            .marks('@', START)
            .marks('F', FLAG)
            .spawns('o', COIN),
    );
    scene.resource(Run::default());
    scene.phases(Stage::Playing);
    scene.phase(Stage::Practice);
    scene.phase(Stage::Cleared);
    scene.on_enter(build_level);
    scene.players().spawn(hero_at_start).control(run_and_jump);
    scene.rules((collect_coins, touch_flags).during((Stage::Playing, Stage::Practice)));
    scene.rules((reach_the_end.during(Stage::Playing), relight));
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn build_level(
    level: Res<'_, Level>,
    levels: Content<'_, LevelDef>,
    mut tiles: LevelMut2d<'_>,
    mut run: ResMut<'_, Run>,
) {
    let definition = levels.get(level.def);
    run.piece = Some(tiles.load(&definition.tiles).piece());
    run.next = level.route.first().copied().or(definition.next);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn relight(
    input: Inputs<'_, Controls>,
    level: Res<'_, Level>,
    levels: Content<'_, LevelDef>,
    mut tiles: LevelMut2d<'_>,
    mut run: ResMut<'_, Run>,
) {
    if input.of(Player::FIRST).relight.pressed {
        if let Some(piece) = run.piece {
            tiles.remove(piece);
        }
        run.dusk = !run.dusk;
        let sheet = if run.dusk { art::DUSK } else { art::ROOFS };
        run.piece = Some(tiles.load(&levels.get(level.def).tiles).drawn_with(sheet));
    }
}

fn hero_at_start(tiles: Level2d<'_>) -> impl Spawn + use<> {
    let start = tiles.mark(START);
    HERO.with(Hero {
        checkpoint: start,
        ..Hero::default()
    })
    .at_point(start)
}

#[derive(Params)]
struct Jump<'t> {
    feel: Res<'t, Feel>,
    tiles: Level2d<'t>,
    jumped: Emit<'t, Jumped>,
    landed: Emit<'t, Landed>,
    tick: Tick,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn run_and_jump(
    hero: &mut Hero,
    at: &mut Transform2d,
    body: &Collider2d,
    controls: &Controls,
    phase: Phase<'_, Stage>,
    mut jump: Jump<'_>,
) {
    let tick = jump.tick;
    if controls.restart.pressed {
        at.teleport(hero.checkpoint);
        hero.velocity = Vec2::ZERO;
    }
    if phase.is(Stage::Cleared) || hero.dying.running(tick) {
        return;
    }
    if hero.dying.finished(tick) {
        hero.dying.clear();
        hero.velocity = Vec2::ZERO;
        at.teleport(hero.checkpoint);
        return;
    }
    hero.velocity.x = controls.run * jump.feel.run_speed;
    hero.velocity.y -= jump.feel.gravity * tick.dt();

    if controls.jump.pressed {
        hero.buffered_jump.start(tick, seconds(0.1));
    }
    if hero.buffered_jump.running(tick) && hero.coyote.running(tick) {
        hero.velocity.y = jump.feel.jump_speed;
        hero.buffered_jump.clear();
        hero.coyote.clear();
        jump.jumped.send(Jumped { at: at.position });
    }
    if controls.jump.released && hero.velocity.y > 0 {
        hero.velocity.y *= 0.5;
    }

    let moved = jump
        .tiles
        .move_shape(at.position, body, hero.velocity * tick.dt())
        .on(TERRAIN);
    at.follow(&moved);
    let falling = -hero.velocity.y;
    let was_on_floor = hero.on_floor;
    hero.velocity = moved.slide(hero.velocity);
    hero.on_floor = moved.on_floor();
    if hero.on_floor && !was_on_floor {
        jump.landed.send(Landed {
            at: at.position,
            speed: falling,
        });
    }
    if hero.on_floor {
        hero.coyote.start(tick, seconds(0.1));
    }
    if jump.tiles.touching(at.position, body).on(SPIKES).any() {
        hero.dying.start(tick, seconds(0.6));
    }
}

fn touch_flags(
    mut heroes: Query<'_, (&mut Hero, &mut Facing, &Transform2d)>,
    tiles: Level2d<'_>,
    tick: Tick,
) {
    for (hero, facing, at) in &mut heroes {
        if hero.dying.running(tick) {
            continue;
        }
        if hero.velocity.x > 0 {
            facing.0 = Side::Right;
        }
        if hero.velocity.x < 0 {
            facing.0 = Side::Left;
        }
        // Ahead of the hero, a checkpoint is claimed when its flag comes
        // within reach. The facing component also applies while the hero rests.
        for flag in tiles.marks(FLAG) {
            let offset = flag - at.position;
            let ahead = match facing.0 {
                Side::Left => -offset.x,
                Side::Right => offset.x,
            };
            if (Num::ZERO..=num(0.6)).contains(&ahead) && offset.y.abs() <= 1 {
                hero.checkpoint = flag;
            }
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn collect_coins(
    heroes: Query<'_, (Entity, &Hero)>,
    space: Space2d<'_>,
    tick: Tick,
    mut entities: Entities<'_>,
    mut run: ResMut<'_, Run>,
) {
    for (entity, hero) in &heroes {
        if hero.dying.running(tick) {
            continue;
        }
        for hit in space.touching(entity).on(COINS) {
            if entities.despawn(hit.entity) {
                run.coins += 1;
            }
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "SDK rule parameters are passed by value"
)]
fn reach_the_end(
    heroes: Query<'_, (&Hero, &Transform2d)>,
    tiles: Level2d<'_>,
    mut phase: PhaseMut<'_, Stage>,
    tick: Tick,
) {
    let end = tiles.bounds().max.x - 1;
    if heroes
        .iter()
        .any(|(hero, at)| !hero.dying.running(tick) && at.position.x > end)
    {
        phase.go_to(Stage::Cleared);
    }
}
