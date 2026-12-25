# Levels and character moves in 2D

A 2D level is the fixed collision a game is played in: tile maps drawn from a tile sheet, and solid
rectangles and segments. It is not made of entities. Rules ask it where a moving shape stops, what a ray
meets and where the marked places are. The platformer template is a working tile game to start from:

```sh
thrum new runner --template platformer
cd runner
thrum check
```

This chapter builds the same kind of game a piece at a time.

## Draw tiles from a tile sheet

Put the tile picture beside a sheet description that names its tiles. Each tile gives the grid cell it
is drawn from with `fill`. An optional `top` cell is drawn instead where the tile above is not the same
tile, which gives a brick wall a grassy top.

```ron
Sheet(
    grid: (16, 16),
    unit: 16.0,
    tiles: {
        "brick": Tile(fill: 0, top: 1),
        "rail": Tile(fill: 2),
        "spikes": Tile(fill: 3),
    },
)
```

Saved as `assets/roofs/roofs.sheet.ron` beside `assets/roofs/roofs.png`, it gives `src/art.rs` a
`TilesAsset` for the sheet, `art::ROOFS`, and a `TileAsset` for each tile, such as `art::roofs::BRICK`.
The examples in this chapter spell out what `src/art.rs` would hold, so each one stands alone.

## Give each glyph a meaning

A map is rows of characters, or glyphs. The scene's `Tileset` says what each glyph means: which tile
draws it, which collision layer it is solid on, which place it marks and what it spawns.

```rust
use thrum::prelude::*;

const ROOFS: TilesAsset = TilesAsset::new("roofs");
const BRICK: TileAsset = TileAsset::new("roofs/brick");
const RAIL: TileAsset = TileAsset::new("roofs/rail");

const TERRAIN: Layer = Layer::new("terrain");
const START: Mark = Mark::new("start");

prefabs! {
    const COIN: Prefab = "coin";
}

fn level(scene: &mut Scene) {
    scene.tiles(
        Tileset::new(ROOFS)
            .tile_size(1)
            .draws('#', BRICK)
            .draws('=', RAIL)
            .solid('#', TERRAIN)
            .one_way('=', TERRAIN)
            .marks('@', START)
            .spawns('o', COIN),
    );
}
```

Notice:

- `Tileset::new` names the sheet that draws the map. `tile_size` is a tile's side in world units; the
  default is one.
- `solid` blocks from every side. `one_way` makes a platform that blocks only from above, so a character
  can jump up through it.
- A glyph can be drawn, solid and more at once, as `#` is here. A glyph with no meaning is drawn as empty
  space, and a map that uses an undeclared glyph other than a space is refused.

## Write a level as a content record

Keep each level in a content record with a `Tilemap` field, so a level is a file you edit, not code.
The record loads in the scene's entry rule. This example is a whole small game: one crate with its
rules module.

```rust
// src/lib.rs
use thrum::prelude::*;

mod rules;

pub fn game() -> Game {
    Game::new("Roofs")
        .add(rules_module!(crate::rules))
        .content::<rules::LevelDef>("levels")
        .scene(rules::level)
        .add(rules::prefabs)
}
```

```rust
// src/rules.rs
use thrum::prelude::*;
use thrum::{Moved2d, TileLoad};

const ROOFS: TilesAsset = TilesAsset::new("roofs");
const BRICK: TileAsset = TileAsset::new("roofs/brick");

const TERRAIN: Layer = Layer::new("terrain");
const COINS: Layer = Layer::new("coins");
const START: Mark = Mark::new("start");

#[derive(Content)]
pub struct LevelDef {
    pub name: String,
    pub tiles: Tilemap,
}

ids! {
    pub const ROOFTOPS: Id<LevelDef> = "rooftops";
}

#[derive(Scene)]
pub struct Level {
    pub def: Id<LevelDef>,
}

impl Default for Level {
    fn default() -> Self {
        Self { def: ROOFTOPS }
    }
}

#[derive(Component, Default)]
pub struct Hero {
    velocity: Vec2,
}

#[derive(Component)]
pub struct Coin;

#[derive(Resource, Default)]
pub struct Run {
    piece: Option<LevelPiece>,
    coins: u32,
}

prefabs! {
    const HERO: Prefab = "hero";
    const COIN: Prefab = "coin";
}

pub fn prefabs(game: Game) -> Game {
    game.prefab(HERO, (Hero::default(), Collider2d::rect(0.8, 1.4)))
        .prefab(COIN, (Coin, Collider2d::circle(0.3).on(COINS)))
}

pub fn level(scene: &mut Scene<Level>) {
    scene.tiles(
        Tileset::new(ROOFS)
            .draws('#', BRICK)
            .solid('#', TERRAIN)
            .marks('@', START)
            .spawns('o', coin),
    );
    scene.resource(Run::default());
    scene.on_enter((build, place_hero));
    scene.rules((walk, collect));
}

fn build(level: Res<'_, Level>, levels: Content<'_, LevelDef>, mut tiles: LevelMut2d<'_>, mut run: ResMut<'_, Run>) {
    let load: TileLoad<'_> = tiles.load(&levels.get(level.def).tiles);
    run.piece = Some(load.piece());
}

fn coin(placed: Placed) -> impl Spawn {
    COIN.at_point(placed.at)
}

fn place_hero(tiles: Level2d<'_>, mut entities: Entities<'_>) {
    entities.spawn(HERO.at_point(tiles.mark(START)));
}

fn walk(mut heroes: Query<'_, (&mut Hero, &mut Transform2d, &Collider2d)>, tiles: Level2d<'_>, tick: Tick) {
    for (hero, at, body) in &mut heroes {
        hero.velocity.x = Num::from(4);
        hero.velocity.y -= Num::from(40) * tick.dt();
        let moved: Moved2d = tiles.move_shape(at.position, body, hero.velocity * tick.dt()).on(TERRAIN);
        at.follow(&moved);
        hero.velocity = moved.slide(hero.velocity);
    }
}

fn collect(heroes: Query<'_, Entity, With<Hero>>, space: Space2d<'_>, mut entities: Entities<'_>, mut run: ResMut<'_, Run>) {
    for hero in &heroes {
        for found in space.touching(hero).on(COINS) {
            if entities.despawn(found.entity) {
                run.coins += 1;
            }
        }
    }
}
```

The level lives in `assets/content/levels/rooftops.ron`:

```ron
LevelDef(
    name: "Rooftops",
    tiles: [
        " @                      ",
        "                        ",
        "######     o   o   o    ",
        "      ##################",
    ],
)
```

Notice:

- `LevelMut2d::load` replaces the level with the map and gives a `TileLoad`. Its `piece` is the
  `LevelPiece` handle for the map, kept here so a later rule can remove it. `drawn_with(sheet)` draws the
  map from another sheet whose tiles have the same names, and also gives the piece.
- A map must come from a content record or a test fixture. Loading a map made in a rule is refused.
- A `Cell` is a column and row counted from the upper left, starting at zero. World positions are
  measured from the lower left, and a tile's centre is half a tile in from its corner.
- `.spawns('o', coin)` calls `coin` once for each `o` in row order. Pass a prefab directly, as in
  `.spawns('o', COIN)`, when the spawn needs nothing from the map. A spawn function receives `Placed`:
  the world point `at`, the `cell` and the `glyph`. It may take other read-only parameters too, and in a
  checked game it must be defined in the rules module. When it takes a borrowed parameter, write its
  return type `-> impl Spawn + use<>`.
- `Level2d::mark` finds the one place a mark names, and refuses the tick if there are none or several.

A test can load a map without a file: `TestSetup::with_content("rooftops", LevelDef { name: "Test".into(),
tiles: Tilemap::from_rows([" @ ", "###"]) })` ([Test a game with no window](testing.md)).

## Ask the level about a place

`Level2d` answers questions about the fixed collision as it stood when the rule began. Use it for
anything that needs to know where the walls and marks are.

```rust
use thrum::prelude::*;
use thrum::{Cell, FoundTiles, Tile};

const TERRAIN: Layer = Layer::new("terrain");
const SPIKES: Layer = Layer::new("spikes");
const FLAG: Mark = Mark::new("flag");

#[derive(Resource, Default)]
struct Seen {
    flags: u32,
    clear_shot: bool,
    hurt: bool,
    end_x: Num,
}

fn look_around(tiles: Level2d<'_>, hero: Single<'_, (&Transform2d, &Collider2d)>, mut seen: ResMut<'_, Seen>) {
    let (at, body) = hero.into_inner();
    seen.flags = tiles.marks(FLAG).count() as u32;
    seen.clear_shot = tiles.ray(at.position, at.position + vec2(8, 0)).first_hit().is_none();
    seen.end_x = tiles.bounds().max.x;

    let found: FoundTiles<'_> = tiles.touching(at.position, body).on(SPIKES);
    seen.hurt = found.any();
    if let Some(spike) = found.first() {
        let tile: Tile = spike;
        let _where: Option<Cell> = tile.cell;
        let _layer: Layer = tile.layer;
    }
    let _wall_below = tiles.solid_at(at.position - vec2(0, 1)) == Some(TERRAIN);
}
```

Notice:

- `marks` visits every place a mark names, in map and row order.
- `ray` and `sweep_circle` sweep a point or a circle and give a `Swept`; `first_hit` is the earliest
  contact.
- `touching` gives the `FoundTiles` a shape overlaps. `.on(layers)` keeps the selected layers, and each
  `Tile` gives its layer and, for a map tile, its `Cell`.
- `bounds` is the `Rect` around every piece of the level, and `solid_at` the layer solid at a point.

## Change the level while it runs

Add a gate, open it, build a bridge: `LevelMut2d` adds and removes pieces of the level. A change lands
when the rule finishes, and the level is part of the world, so it rewinds and saves with everything else.

```rust
use thrum::prelude::*;

const WALLS: Layer = Layer::new("walls");

#[derive(Resource, Default)]
struct Gate(Option<LevelPiece>);

fn arena(scene: &mut Scene) {
    scene.level_shapes(64);
    scene.resource(Gate::default());
}

fn close_gate(mut level: LevelMut2d<'_>, mut gate: ResMut<'_, Gate>) {
    gate.0 = Some(level.add_rect(Rect::centered(vec2(12, 2), 1, 4), WALLS));
    level.add_segment(vec2(0, 0), vec2(4, 2), WALLS);
}

fn open_gate(mut level: LevelMut2d<'_>, mut gate: ResMut<'_, Gate>) {
    if let Some(piece) = gate.0.take() {
        level.remove(piece);
    }
}
```

Rigid bodies slide and bounce on a piece as its layer says: `WALLS.friction(0.02)` is ice and `WALLS.bounce(0.8)` rubber,
here and in a tileset's `solid` ([the rules](bodies.md#ice-rubber-and-a-moving-deck)).

`add_rect` and `add_segment` give a `LevelPiece`, and `remove` takes it away once. `add_tiles(map, origin)`
places another map beside the first, and `clear` empties the level. `level.redraw(piece, sheet)` draws a map that
stands with another sheet, at dusk or in winter: its walls and what it spawned stay, where loading it again would spawn
its coins once more. A scene holds 256 pieces unless `scene.level_shapes` sets another limit.

## Move a character through the level

A character is moved, not pushed: each tick a rule asks the level how far its shape can go, and the move
slides along what it meets. A move alone pushes nothing; to push crates and be among things that fall and
collide, give the character a body, as [the rigid bodies chapter](bodies.md) shows.

```rust
use thrum::prelude::*;
use thrum::{Move2d, Moved2d};

const TERRAIN: Layer = Layer::new("terrain");

#[derive(Component, Default)]
struct Runner {
    velocity: Vec2,
    on_floor: bool,
    facing_wall: Option<Side>,
}

fn run(mut runners: Query<'_, (&mut Runner, &mut Transform2d, &Collider2d)>, tiles: Level2d<'_>, tick: Tick) {
    for (runner, at, body) in &mut runners {
        runner.velocity.y -= Num::from(48) * tick.dt();
        let moving: Move2d<'_> = tiles.move_shape(at.position, body, runner.velocity * tick.dt());
        let moved: Moved2d = moving.on(TERRAIN);
        at.follow(&moved);
        runner.velocity = moved.slide(runner.velocity);
        runner.on_floor = moved.on_floor();
        runner.facing_wall = moved.wall();
        if moved.on_ceiling() && runner.velocity.y > 0 {
            runner.velocity.y = Num::ZERO;
        }
    }
}

fn respawn(at: &mut Transform2d, checkpoint: Vec2) {
    at.teleport(checkpoint);
}
```

Notice:

- `move_shape(from, shape, step)` gives a `Move2d`. `.on(layers)` runs the move against those layers and
  gives a `Moved2d`: the end `position` and every contact.
- `at.follow(&moved)` puts the character at the end of the move and keeps the path it took through the
  tick, so a later rule can sweep along it. `at.teleport(point)` starts a new path instead.
- `slide(velocity)` removes the part of the velocity a contact stopped.
- `on_floor`, `on_ceiling` and `wall` tell what the character ends against; `wall` gives the `Side`,
  `Left` or `Right`. `floor` and `contacts` give each contact as a `thrum::Hit`, and `blocked` whether there is
  any.
- `.up(direction)` changes which way counts as up, for a level whose floor is a wall.

To collide with entities as well as the level, such as other characters, move through `Space2d` instead, and
skip the character's own collider. A platform that is an entity carries whoever stands on it when the rule
adds the platform's own motion:

```rust
use thrum::prelude::*;

const TERRAIN: Layer = Layer::new("terrain");

#[derive(Component, Default)]
struct Rider {
    fall: Num,
    platform: Option<Entity>,
}

fn ride(
    space: Space2d,
    mut riders: Query<(Entity, &mut Transform2d, &mut Rider, &Collider2d)>,
    tick: Tick,
) {
    // Runs after the rule that moves the platforms.
    for (me, at, rider, body) in &mut riders {
        rider.fall -= tick.dt() * 20;
        let carried = rider.platform.map_or(Vec2::ZERO, |on| space.motion_of(on).delta());
        let step = vec2(0, rider.fall * tick.dt()) + carried;
        let moved = space.move_shape(at.position, body, step).except(me).on(TERRAIN);
        rider.platform = moved.floor().and_then(|floor| floor.entity);
        rider.fall = moved.slide(vec2(0, rider.fall)).y;
        at.follow(&moved);
    }
}
```

A platform that rises into a character's foot, by no more than half the character's height, lifts it onto its
top, even where the rule forgets to add the motion or runs before the platform's. A low platform that slides into a
foot from the side picks the character up in the same way. Two characters in each other's
way rise together, and only the level holds one down.

## Find things near a point

`Space2d` finds entities by their `Collider2d`. Use it for pickups, area damage, aiming and lines of
sight. A collider is on the layer named with `.on(layer)`.

```rust
use thrum::prelude::*;
use thrum::{CellSize, Found, Layers, Motion, Near, Swept};

const COINS: Layer = Layer::new("coins");
const ENEMIES: Layer = Layer::new("enemies");
const WALLS: Layer = Layer::new("walls");

fn arena(scene: &mut Scene) {
    let cells: CellSize = Space2d::cells(4);
    scene.space2d(cells);
}

#[derive(Resource, Default)]
struct Senses {
    nearest_coin: Option<Entity>,
    in_blast: u32,
    in_room: u32,
    seen: bool,
}

fn sense(space: Space2d<'_>, hero: Single<'_, (Entity, &Transform2d)>, mut senses: ResMut<'_, Senses>) {
    let (me, at) = hero.into_inner();
    let coins: Found<'_> = space.nearest(at.position).on(COINS).within(10);
    senses.nearest_coin = coins.first().map(|near: Near| near.entity);
    senses.in_blast = space.within(at.position, 3).on(Layers::of((COINS, ENEMIES))).except(me).count() as u32;
    senses.in_room = space.in_rect(Rect::new(vec2(0, 0), vec2(16, 9))).count() as u32;

    let sight: Swept<'_> = space.ray(at.position, vec2(20, 2)).on(Layers::of(ENEMIES).with(WALLS));
    senses.seen = sight.first_hit().is_some_and(|hit| hit.layer == ENEMIES);
}

fn bullet_hits(space: Space2d<'_>, shots: Query<'_, Entity, With<Shot>>, mut hits: ResMut<'_, Hits>) {
    for shot in &shots {
        let motion: Motion<'_> = space.motion_of(shot);
        if motion.delta() != Vec2::ZERO && motion.sweep().on(ENEMIES).first_hit().is_some() {
            hits.0 += 1;
        }
    }
}

#[derive(Component)]
struct Shot;

#[derive(Resource, Default)]
struct Hits(u32);
```

Notice:

- `touching(entity)`, `within(point, radius)`, `in_rect(rect)` and `nearest(point)` give a `Found`.
  Narrow it with `.on(layers)`, `.except(entity)` and `.within(radius)`, then read `first`, `any`, `count`
  or `iter`. Each result is a `Near`: the `entity`, its collider's `position` and the `distance` to it.
  Results come nearest first.
- `Layers` selects several layers: `Layers::of((A, B))`, then `.with(C)` and `.without(D)`. One `Layer`
  works wherever layers are asked for.
- `ray` and `sweep_circle` give a `Swept` with the same filters, and `first_hit` or `hits` in time order.
- `motion_of(entity)` is a `Motion`: the entity's path over this tick. `delta` is how far it went, and
  `sweep` tests that path against the other colliders' paths, so a fast bullet cannot skip through a thin
  enemy between ticks.
- `at_tick_start()` asks the same questions of where colliders stood when the tick began.
- `scene.space2d` sets the `CellSize` of the grid that speeds up these queries. The default is four
  units; a size near the radius of a typical query works well.

## Keep the camera inside the level

The scene's camera follows the character and settles each picture in one order: where the character is
drawn, the lead, the dead zone, the damping, the offset and zoom, the bounds and then the shake. Each
is one word on the camera's line, in world units and seconds.

```rust
use thrum::prelude::*;

fn course(scene: &mut Scene) {
    scene.tiles(Tileset::new("roofs").solid('#', Layer::new("terrain")));
    scene.camera(
        Camera2d::exactly(16.0, 9.0)
            .following_my_character()
            .damping(seconds(0.15))
            .inside_level()
            .dead_zone(1.5, 3.0)
            .look_ahead(seconds(0.3)),
    );
}
```

- **Bounds.** `.inside_level()` keeps every picture inside the level's `bounds`, and `.inside(rect)`
  inside a `Rect` you name. Where the rectangle is narrower than the view, the view is centred on it. A
  scene with no level that says `.inside_level()` is refused at startup with `T0214`.
- **Dead zone.** `.dead_zone(width, height)` is a rectangle centred in the view. The character moves
  inside it without moving the view; when it leaves, the view moves to keep it on the edge.
- **Look-ahead.** `.look_ahead(time)` leads the character along the way it runs by where it will be in
  that time, even with damping, and returns to nothing when it stops. The lead eases in, across a
  turn and out over that time and the damping together, so a turn never whips the view. A jump does
  not move the lead.
- **Zoom and offset.** `.zoom(z)` divides the camera's rectangle by `z` on each axis about the same
  centre (clamped to `0.01..=100.0`, with no ease), and `.offset(x, y)` centres the view that far in
  world units from where follow, lead, dead zone and damping put it. Both apply before bounds, so a
  zoomed or offset view still stays inside the level.
- **Shake.** `camera.shake(amount)` displaces the view by up to `amount` units on each axis, differently
  in each picture, dying away over the rig's `shake_time`, 0.4 seconds unless set. A shake asked for
  while one plays takes the larger amount and starts again. It stays inside the bounds, turning back
  into the level at an edge rather than stopping there, so it keeps its size where the level has room;
  on an axis where the level is no bigger than the view it has none. It moves the world and not the
  interface, and when it ends the view is where it would have been.

```rust
use thrum::prelude::*;

#[derive(Event)]
struct Thunder;

fn thunder(events: Events<'_, Thunder>, mut camera: Screen<'_, Camera2d>) {
    for _ in events.read() {
        camera.shake(0.5);
    }
}

fn next_room(mut camera: Screen<'_, Camera2d>) {
    let rig = camera.rig();
    rig.bounds = Some(Rect::new(vec2(40, 0), vec2(80, 20)));
    rig.dead_zone = vec2(4, 2);
    rig.look_ahead = seconds(0.5);
    rig.shake_time = seconds(0.6);
    rig.zoom = 1.5;
    rig.offset = [0.0, 2.0];
    camera.cut();
}

fn far_edge(camera: Screen<'_, Camera2d>) -> Num {
    camera.view().max.x
}
```

A frame function changes the rig's numbers through `rig()`: `bounds`, `dead_zone`, `look_ahead`,
`shake_time`, `zoom` and `offset` take effect from that picture on. `camera.cut()`, like a character's
`teleport`, shows the next picture at the character, inside the bounds, with no lead. `camera.view()` is
the `Rect` of the world the picture shows (before any shake when read inside a frame function, and with
shake from the test screen). How hard a shake is, and whether a player may turn shakes down, are the
game's: scale `amount` by a setting of your own.

In a test, `game.screen().window(width, height)` sets the window the pictures are drawn for, and
`game.screen().camera2d().view()` reads what each one showed:

```rust
use thrum::TestGame;
use thrum::prelude::*;

fn inside(game: &mut TestGame) -> Result<bool> {
    game.screen().window(1920.0, 1080.0);
    game.step()?;
    game.screen().advance(seconds(1.0 / 60.0))?;
    let view = game.screen().camera2d().view();
    let level = game.level2d().bounds();
    Ok(view.min.x >= level.min.x && view.max.x <= level.max.x)
}
```

## When something goes wrong

| Code | Example | Fix |
| --- | --- | --- |
| `T0214` | A camera says `.inside_level()` in a scene with no level. | Give the scene `scene.tiles(..)` or use `.inside(rect)`. |
| `T0208` | A named glyph spawn is outside the declared rules module. | Move its definition into that module. |
| `T0603` | A content field names a prefab that has no matching declaration. | Use an existing prefab with the field's required input type. |
| `T0604` | A map uses `?` and its tileset has no meaning for it. | Declare the glyph or change the map. |
| `T0606` | A rule tries to load a map made inline. | Put the map in a registered content record or test fixture. |
| `T0607` | A rule adds a piece after all level slots are used. | Remove a piece or increase `scene.level_shapes`. |
| `T0608` | `level.mark(START)` finds zero or two starts. | Add exactly one start or use `level.marks` for repeated marks. |
| `T0609` | A rectangle has reversed bounds. | Supply valid geometry in the 2D query domain. |
| `T0610` | An ordinary rule takes `Placed`. | Take `Placed` in the function registered by `Tileset::spawns`. |

[Rigid bodies](bodies.md)
