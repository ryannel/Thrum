# Show a game's interface

A rule changes the world. A frame function reads the latest world and describes what this player sees.
Put the frame function on the scene with `scene.each_frame`. Its `Ui` is drawn on the Mac, in Chrome
and on the iPhone. The same description runs without a window in tests.

This chapter is about what is on the screen during play: health, a hotbar, names over heads and a map.
[Make menus and pages](menus.md) goes on with what stops play: options, an inventory, a shop, a title page.

Start with a crowd and status display, or add the following functions to a game you already have.

```sh
thrum new crowd --template top-down
cd crowd
thrum check
thrum run
```

## Show status over play

Keep the wave and health in a resource. Read the game's clock from `Frame` instead of counting
pictures or copying time from a rule. The displayed clock stops when the game pauses.

```rust
use thrum::prelude::*;

#[derive(Resource)]
struct Run { wave: u32, health: u16 }

fn arena(scene: &mut Scene) {
    scene.resource(Run { wave: 1, health: 100 });
    scene.each_frame(status);
}

fn status(mut ui: Ui<'_>, run: Res<'_, Run>, frame: Frame) {
    ui.top_left(|ui| {
        ui.text(format!("Wave {}", run.wave));
        ui.bar(f32::from(run.health) / 100.0);
        ui.time(frame.in_scene());
    });
}
```

A frame function reads the world as the last tick left it: `Query` for components, `Res` for resources,
`Phase` for [the scene's phase](rules.md#split-a-scene-into-phases) and `Events` for what rules sent.

## Say what is there, and where

A frame function describes groups in nine places: `ui.top_left`, `ui.top_center`, `ui.center`,
`ui.bottom_right` and the others. The SDK sets them. You need to say nothing for these to hold:

- A line takes the width it needs. Past about sixty letters it wraps, balanced where it is centred.
- Groups make room for each other. Two in one place stand one under the other, one that would cover
  another moves up or down past it, and status that is too much for the screen is set smaller, to about
  half size. Text that is still cut or covered then is named on the console and
  [in your tests](#check-it-on-every-screen).
- Text keeps its share of the picture: 16 points of a wide picture's 720 from top to bottom, or of a
  tall one's 420 across. It never falls below what reads on the display in hand.
- Letters are drawn at the size they are shown, so a banner on a 4K screen is as sharp as a caption.
- Everything keeps clear of a phone's rounded corners and its camera.

`ui.text`, `ui.title` and `ui.banner` say how much a line matters. A `Style` can name a size from the
same scale:

| Size | Points | For |
|---|---|---|
| `Size::Small` | 13 | a credit, a footnote |
| `Size::Text` | 16 | `ui.text`: hints, status, captions |
| `Size::Large` | 20 | a score, a line to read first |
| `Size::Title` | 28 | `ui.title`: a menu's name |
| `Size::Banner` | 56 | `ui.banner`: a level's name, a win |
| `Size::Poster` | 96 | a page's title: the name of the game |

A group with a banner stands on the scene with no panel, and its letters cast a soft shadow. A banner
too wide for a phone is drawn smaller before it wraps.

For a place of your own there is `ui.at([across, down], |ui| ..)`: from `[0.0, 0.0]`, the top left, to
`[1.0, 1.0]`, the bottom right. What is at `[1.0, 1.0]` ends in that corner, so it is never over the edge.
Nothing moves it aside and it moves nothing, so keep it for a logo, a vignette's words or a version number.

## Show pictures beside words

`ui.image` shows a frame of a [sprite sheet](sprites.md), 48 points along its longer side unless `.size(points)`
says otherwise. `ui.row` sets things side by side, `ui.column` under one another, and they go inside each other.
This is a portrait, a name with a bar of health under it, and a purse:

```rust
use thrum::prelude::*;

const FACE: SpriteAsset = SpriteAsset::new("hud/face");
const COIN: SpriteAsset = SpriteAsset::new("items/coin");

#[derive(Resource)]
struct Hero { health: Num, coins: u32 }

fn status(mut ui: Ui<'_>, hero: Res<'_, Hero>) {
    ui.top_left(|ui| {
        ui.row(|ui| {
            ui.image(FACE).size(44.0);
            ui.column(|ui| {
                ui.text("Ada");
                ui.bar(hero.health.f32()).width(150.0).color(Color::hex(0xff6b7e));
            });
            ui.image(COIN).size(26.0).called("Coins");
            ui.title(hero.coins.to_string());
        });
    });
}
```

- A row sets everything on one middle line. Where the screen is too narrow, its parts give way and then go on
  to a second line. A `BoxView` says more: `.gap(points)` between things, `.width(points)`, `.height(points)`,
  `.align(Align::Left)` for what is narrower than the box, and `.panel(Panel::Theme)` for a panel of its own.
- `ui.space()` in a row takes the room left over, so that what follows stands at the far end.
- A picture is known by its name to tests, agents and a player who can't see it: `hud/face` is "Face". `.called("Coins")`
  gives it other words. An `ImageView` also takes `.tint(color)`, `.alpha(a)` and `.turned(angle)`.
- A `BarView` is `.width(points)` long, `.height(points)` thick and of a `.color(c)`. `.called("Health")` says what it
  measures to those who can't see it.

A line can have its own strong words, colours and pictures. Build it as `Words`, and give it to anything that
takes a text:

```rust
use thrum::prelude::*;

const KEY: SpriteAsset = SpriteAsset::new("items/key");

fn found(mut ui: Ui<'_>) {
    ui.bottom_center(|ui| {
        ui.text(Words::new().plain("You found ").picture(KEY).strong(" the moon key").color(Color::GOLD));
    });
}
```

`.color(c)` paints the part before it.

## Show what the player carries

A slot is a square with a picture in it, or empty. A hotbar is a row of them:

```rust
use thrum::prelude::*;

const ITEMS: [(SpriteAsset, &str); 3] = [
    (SpriteAsset::new("items/lantern"), "Lantern"),
    (SpriteAsset::new("items/potion"), "Red potion"),
    (SpriteAsset::new("items/sword"), "Short sword"),
];

#[derive(LocalActions)]
struct Hands {
    #[bind(Key::R, Pad::EAST)]
    drink: Button,
}

#[derive(Resource)]
struct Bag { counts: [u32; 3], strike: Cooldown }

fn hotbar(mut ui: Ui<'_>, bag: Res<'_, Bag>, mut held: Screen<'_, usize>, frame: Frame) {
    ui.bottom_center(|ui| {
        ui.row(|ui| {
            for at in 0..8 {
                let item = ITEMS.get(at).filter(|_| bag.counts[at] > 0);
                let slot = ui.slot(item.map(|(picture, _)| *picture)).key(at).selected(at == *held);
                let slot = match item {
                    Some((_, name)) => slot.called(*name).count(bag.counts[at]),
                    None => slot,
                };
                let slot = match at {
                    1 => slot.prompt(Hands::DRINK),
                    2 => slot.cooling(1.0 - frame.fraction(&bag.strike)),
                    _ => slot,
                };
                if slot.clicked() {
                    *held = at;
                }
            }
        }).gap(5.0);
    });
}
```

- `.count(n)` writes the number in the corner when there is more than one, and greys the picture at none.
  `.selected(true)` marks the one in hand, `.cooling(left)` shades the part that is still to wait, and
  `.prompt(action)` shows the key or button that uses it, on whatever the player holds. Add `.pressed_by(action)` and
  that key presses the slot as a finger does. `Key::Digit1` to `Key::Digit9` are the row of numbers.
- A `SlotView` is a control like a button: a finger or a pointer presses it with `.clicked()`. During play the
  keys and the pad stay with the hero, so give them actions of their own, as `drink` is. In a menu they go from
  slot to slot by themselves.
- On a phone held upright the slots get smaller, and more than eight break into two even lines.

## Put names over heads

`ui.over` shows something over a thing in the world. Name the thing, and it stays there:

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Moth { name: Text<16>, health: Num }

fn names(mut ui: Ui<'_>, moths: Query<'_, (Entity, &Moth)>) {
    for (moth, it) in &moths {
        ui.over(moth, |ui| {
            ui.text(it.name.as_str());
            ui.bar(it.health.f32());
        })
        .hidden_by_walls()
        .within(30.0);
    }
}
```

- The label is where its thing is in the same picture, between two ticks too, whatever the camera does.
- It stands just above the thing's collider or shape. `.raised(units)` lifts it further.
- `.hidden_by_walls()` lets the solid parts of a 3D level hide it, and it fades rather than blinks.
  `.within(distance)` fades it away in the distance. Without them it shows through everything.
- `.kept_on_screen()` holds it at the screen's edge while its thing is off it, for a goal or a friend.
- Two names over each other read as neither, so the farther one goes faint.
- Two hundred names, each with a bar, take 0.2 ms of a picture on an M3 Max, and 0.6 ms if all of them ask about walls.
- Over a place in the world, write `ui.over([4.0, 2.0, -1.0], ..)`, or two numbers in a 2D scene. An `OverView`
  also takes `.panel(..)`, `.alpha(..)`, `.offset(..)` and `.grown(..)`. What a label can stand over is an `Anchor`.

Damage that floats up is a label that a frame function lifts and fades:

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Hurt { amount: u32, since: Timer }

fn numbers(mut ui: Ui<'_>, hurts: Query<'_, (Entity, &Hurt)>, frame: Frame) {
    for (hurt, it) in &hurts {
        let gone = frame.fraction(&it.since);
        ui.over(hurt, |ui| ui.title(it.amount.to_string()))
            .offset([0.0, -40.0 * gone])
            .alpha(1.0 - gone);
    }
}
```

## Put a map in the corner

`ui.map(middle, across, ..)` shows a piece of the world from above, so many of its units across. Say what is on
it, the lowest first, in the world's own places:

```rust
use thrum::prelude::*;

const ARROW: SpriteAsset = SpriteAsset::new("map/arrow");
const SHOP: SpriteAsset = SpriteAsset::new("map/shop");

#[derive(Component)]
struct Hero;
#[derive(Component)]
struct Moth;

fn corner(mut ui: Ui<'_>, heroes: Query<'_, &Pose3d, With<Hero>>, moths: Query<'_, &Pose3d, With<Moth>>) {
    let Some(me) = heroes.iter().next() else { return };
    ui.top_right(|ui| {
        ui.map(me.position, 40.0, |map| {
            map.area([-20.0, 0.0, -20.0], [20.0, 0.0, -18.0], Color::rgb(0.4, 0.36, 0.3));
            map.mark(SHOP, [6.0, 0.0, 3.0]).kept_on_map().called("Oda's shop");
            for moth in &moths {
                map.dot(moth.position, Color::RED);
            }
            map.mark(ARROW, me.position).facing(me.rotation.forward()).called("You");
        })
        .round();
    });
}
```

- In a 3D scene north is away from the camera's start, toward smaller `z`. In a 2D scene it is up.
- `map.picture(asset, from, to)` lays a drawn map between two corners of the world. `map.area` fills a box.
- A `MarkView` takes `.size(points)`, `.tint(color)`, `.facing(way)` for a picture whose top is its front, and
  `.kept_on_map()` to wait at the edge. A `MapView` takes `.round()`, `.size(points)`, `.alpha(a)` and
  `.facing(way)`, which turns the map so that `way` is up.
- `Map` is what the closure is given, and `MapPlace` any place it takes: a `Vec3`, a `Vec2` or an array.

## Let things move, fade and answer

A button lights up under the pointer, gives way under a finger and springs back, and so do slots, cards and
tiles. You write nothing for it. For movement of your own, `ui.ease` follows a number instead of jumping to it,
and `ui.arriving` counts from 0 to 1 when something is new:

```rust
use thrum::prelude::*;

#[derive(Resource)]
struct Purse { coins: u32, streak: u32 }

fn purse(mut ui: Ui<'_>, purse: Res<'_, Purse>) {
    let coins = ui.ease("coins", purse.coins as f32);
    ui.top_right(|ui| ui.title(format!("{coins:.0}")));

    if purse.streak > 2 {
        // A new number starts again, larger, and settles.
        let new = ui.arriving(purse.streak);
        ui.at([0.5, 0.25], |ui| ui.banner(format!("{} in a row", purse.streak)))
            .grown(1.6 - 0.6 * new)
            .alpha(new);
    }
}
```

Every box takes `.offset([across, down])` in points, `.alpha(a)` and `.grown(times)`. They change only the drawing: a box
that slides or grows keeps its room, so nothing beside it moves. A finger presses it where it is seen, and nothing presses
or chooses what has faded to 0.

## Choose how it all looks

Every panel, button, prompt and bar takes its look from one `Theme`, set on the game. Name what should
differ from the SDK's own look and leave the rest:

```rust
use thrum::prelude::*;

const WOOD: Skin = Skin::new(SpriteAsset::new("frames/wood"), 24.0).wide(16.0);
const PLANK: Skin = Skin::new(SpriteAsset::new("frames/plank"), 24.0).wide(12.0);

fn game() -> Game {
    Game::new("Lanterns")
        .theme(
            Theme::new()
                .ink(Color::hex(0xfff3e0))
                .accent(Color::hex(0xffb347))
                .panel(Color::hex(0x24160f))
                .border(2.0, Color::hex(0x8a5a34))
                .corner(4.0)
                .panel_skin(WOOD)
                .button_skin(PLANK),
        )
        .scene(|scene: &mut Scene| { scene.each_frame(status); })
}

fn status(mut ui: Ui<'_>) {
    ui.top_left(|ui| ui.text("Lanterns 3 of 8"));
}
```

A `Skin` is a picture drawn as a frame. Its outer 24 texels keep their shape and are drawn 16 points wide, and
what is between them stretches to fit. `.panel_skin`, `.button_skin` and `.slot_skin` say where it goes, and
`Panel::Skin(skin)` gives one to a single box or line. The colours still matter: they stand in until the
pictures have arrived.

`.padding(points)` sets the space inside a panel and `.scale(1.25)` draws the whole interface larger.
A player who needs larger words has [their own option](menus.md#give-the-game-its-options-menu) for it.
`.font(include_bytes!("../assets/Nunito.ttf"))` sets every text in your own TrueType or OpenType file,
and `.heading_font(..)` gives titles, buttons and keys another. A picture drawn while you edit the
theme takes it at the next reload.

## Style a line and fade it in

`ui.text`, `ui.title` and `ui.banner` return a `TextView`. Call `.style(s)` on it to give that line a
`Style` for this picture: `.color(c)`, `.alpha(a)` from 0 to 1, `.align(Align::Left)`, `Align::Center`
or `Align::Right`, `.size(Size::Large)`, `.tabular()` for digits that keep their width, and
`.panel(Panel::None)` or `.panel(Panel::Color(c))` in place of the theme's panel. Text is centred in
the middle column, a modal and a page, and at the left elsewhere, unless a style says otherwise.
`ui.styled(s, |ui| ..)` gives a style to every text and title described inside it; a control's label,
a bar, a prompt and the title of a modal or page keep their looks.

A style lasts one picture, so a line fades when a frame function sets its opacity from a clock the
world already keeps. Start a `Timer` in a rule and read its fraction in the frame:

```rust
use thrum::prelude::*;

const GOLD: Color = Color::rgb(1.0, 0.7, 0.2);

#[derive(Resource)]
struct Story { shown: Timer }

fn shore(scene: &mut Scene) {
    scene.resource(Story { shown: Timer::IDLE });
    scene.rules(begin);
    scene.each_frame(title);
    scene.each_frame(story);
}

fn begin(tick: Tick, mut story: ResMut<'_, Story>) {
    if tick.in_scene() == seconds(1) {
        story.shown.start(tick, seconds(2));
    }
}

fn title(mut ui: Ui<'_>) {
    ui.top_center(|ui| {
        ui.banner("The Long Tide").style(Style::new().color(GOLD));
    });
}

fn story(mut ui: Ui<'_>, story: Res<'_, Story>, frame: Frame) {
    let line = Style::new().panel(Panel::None);
    ui.bottom_center(|ui| {
        ui.text("The lamps went out one by one.")
            .style(line.alpha(frame.fraction(&story.shown)));
    });
}
```

- The timer is idle until the rule starts it, and an idle timer's fraction is 0, so the line is not
  drawn before then. At opacity 0 a line and its panel add nothing to the picture.
- Colours are linear values, and the interface blends in linear light, as sprites do: white at half
  opacity over black shows as 188 of 255, not 128, and a fading line keeps its hue.
- Alignment places the line's advance box, so the ink of a centred line stands off its place by the
  side bearings of its first and last letters.
- The SDK's font, Roboto, draws Latin with its accents, Greek, Cyrillic, Vietnamese, currency signs,
  common punctuation and the arrows. A character it lacks draws as an empty box, so a game in another
  script brings a font that has it.
- `screen.texts()` in a test lists each text in the picture as a `ShownText`, with its colour,
  opacity, alignment, size, digits and panel; [Test a game](testing.md) shows the test screen.

## Show which button does what

A prompt shows the key or pad button for an action on the device the player last used.
`ui.prompt(Walk::JUMP)` draws one, where `Walk::JUMP` is the typed name of the `jump` field of the
`Walk` action map. It returns a `PromptView`; call `.caption("Jump")` on it to name what the action
does. The prompt shows `Space` until the player touches the pad, then the pad's face glyph, and it
follows the player's own bindings after a remap. See
[Show which button does what](input.md#show-which-button-does-what) for an example.

## Check it on every screen

To see a screen as another display shows it, ask for the picture:

```sh
thrum shot target/wide.png --size 1920x1080
thrum shot target/phone.png --size 1170x2532 --density 3
```

`screen.cut_text([1170, 2532], 3.0)?` names each text that is cut or covered in a picture of that
size on a display of that density, the numbers a shot's `--size` and `--density` give. This only
happens when a screen says far too much at once. A game that runs says the same on the console.
Hold every screen to it on the displays you ship to, with a phone's own density, since a phone sets
text larger for its size:

```rust
use thrum::prelude::*;

fn hint(mut ui: Ui<'_>) {
    ui.bottom_center(|ui| ui.text("Push the weight onto the plate to open the gate"));
}

#[test]
fn nothing_is_cut_on_any_screen() {
    let mut game = Game::new("Rollaway")
        .scene(|scene: &mut Scene| { scene.each_frame(hint); })
        .test()
        .unwrap();
    let laptop = [([960, 540], 1.0), ([1920, 1080], 1.0), ([3840, 2160], 2.0)];
    let phone = [([1170, 2532], 3.0), ([2532, 1170], 3.0)];
    for (size, density) in laptop.into_iter().chain(phone) {
        assert!(game.screen().cut_text(size, density).unwrap().is_empty());
    }
}
```
