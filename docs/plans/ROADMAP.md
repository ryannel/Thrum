# Roadmap

What Thrum works on now, in order, and how each piece is known to be finished. [The vision](VISION.md) holds the goal
and only the owner changes it. This page holds the priorities, and whoever leads the work keeps it short and true.

**How to use it.** Take the highest item nobody is on. Read its files, then the module's `DESIGN.md` if you need the
reasons behind them. An item is finished when its proof holds on `main`. Then delete the item and put what is now true
under [Where it stands](#where-it-stands). Git keeps the history, so nothing here is a log.

## Where it stands

- **2D games are in good shape.** The public crate `thrum` covers rules, levels, bodies, lights, sound, saves, online play,
  replay and live reload, and four outside games use it. A save the game cannot read is kept beside the new one, and a match
  that fails gives the host's own world back.
- **An online game answers the player's hand at once.** Drive, throw, push or shoot: over a line of 100 ms there and back
  that shakes and loses one packet in twenty, a guest sees it within two pictures, in a match of up to sixteen. A crowd too
  dear to play ahead shows the player's own character ahead and the rest as confirmed
  ([matches](../sdk/multiplayer.md#what-answers-at-once)).
- **A 3D game can be written with the public crate.** `thrum new --template 3d`, `first-person` or `stealth` starts a
  small game to change ([the first 3D game](../sdk/first3d.md)). It has a camera that stays out of walls, [shapes and
  surfaces made from a few numbers](../sdk/shapes.md), [glTF models](../sdk/models.md) with their materials and clips,
  [people who walk](../sdk/figures.md) with planted feet as a rule moves them, [wave, carry, aim and
  fall](../sdk/acting.md), [cloaks that swing](../sdk/cloth.md), a look that
  turns with the mouse, a stick or a finger, levels, [hills with soils](../sdk/worlds.md) where grass stands by itself
  and [a wood](../sdk/worlds.md#plant-a-wood) by one call, characters that walk, climb steps and ride lifts, and
  rigid bodies that stack, rest and are knocked over as in 2D. A first-person game [shows what the player holds](../sdk/feel.md), with its weight and its kick. A course can hang in the
  open sky or over a sea of cloud, with ice, rubber and decks that carry what rolls on them. Bursts, streams,
  flashes of light, tracers, trails and decals are calls a 2D maker knows, and effect files need no art. It is drawn
  with the standard look and a sky that can be hazy, dusk or night ([light a 3D scene](../sdk/light3d.md)). On every
  device, Chrome too, lamps stop at walls and light bounces: a wall lights who stands before it, and a closed room is
  dark. It holds an even rate by itself, and says which part of the picture gave way.
- **A 3D game can have a lake and a river.** Two calls pour them. The river cuts its own bed in the scene's hills, and a rule asks
  how high and deep the water is and where it runs ([weather, lakes and rivers](../sdk/outdoors.md)).
- **Somebody new can make a 3D game in an hour or two.** Two agents that had never seen Thrum, with only the installed tool
  and its book, each went from an empty folder to a finished game on a Mac that other builds kept busy. The first made a
  marble course in 36 minutes, with rigid bodies, sound, checkpoints and a saved best time. The second made a
  first-person night in a dark house in 102, playable after 16: a lantern, three keys, doors, and a thing that hears, sees,
  hunts and loses you. The small stones they wrote down are gone, and nobody new has tried since.
- **A new engine scene looks good with nothing set.** `Look::standard()` holds every choice of how a scene is drawn, and a
  glTF model is drawn with its own materials.
- **A game names one crate, and the engine is compiled once for every game on a Mac.** One line in `Cargo.toml` names a
  revision, or a checkout whose edits then show in every game that names it. There are no features to choose and nothing to
  patch, a game may add any crate beside the engine, and a page is refused only a second `wasm-bindgen`
  ([the manifest](../sdk/manifest.md)). rust-analyzer explains the engine's items, opens their source and checks a save.
- **The renderer is strong.** Sky, clouds, water, forests, lit rooms, animation and sleeping rigid bodies exist as engine crates.
- **The Sun's shadows cost what moves.** Their maps are kept from picture to picture, in a third of the memory. A new 3D
  scene holds 780 MB of graphics memory where it held 1,236, and is drawn in a millisecond less.
- **An agent can ask what Thrum has, and what it has not.** `thrum describe capabilities <any words>` answers yes with what to
  use and a line of code, or no with what there is instead, and a check holds the names in both to the public crate. `thrum docs`
  answers a name or a question, and a wrong request is refused with the field at fault and what it may be.
- **A model is seen before it is used.** `thrum view fox.glb` draws it as a game will, at four hours of the day, from every
  side and in every clip, and says in words what is wrong with it ([look at a model](../sdk/view.md)). With
  `--clip Walk --time 0.4`, `thrum inspect` writes where its joints and vertices are, in the order of the file, for a
  maker's own checks.
- **Point at a thing in a picture and know what it is.** `pixel` names the entity, its prefab, file and mesh and the line of
  Rust that made it, in 2D and 3D, on the Mac and in Chrome, in about a tenth of a second. A person points in the running
  game and an agent reads what they chose ([ask what a pixel is](../sdk/why.md#ask-what-a-pixel-is)). An engine scene names
  the part that drew it, and which system holds its graphics memory.
- **A designer plays and an agent works beside them in the same folder.** Neither locks the other out, and a save is cooked
  once for both. One key keeps the last half minute as a marker, and the agent stands on that tick with the same digest. The
  open game goes back to any tick of its last five minutes, and a play goes to another copy, or an exported page, as one
  small file ([go back](../sdk/tools.md#go-back-and-keep-what-just-happened)).
- **A failure says where it came from.** A panic, a refusal or a rule that never comes back names the rule, the tick, the line
  and the entity it was at, within about a second, and the game goes on with its world
  ([when a rule fails](../sdk/errors.md#when-a-rule-fails-hangs-or-crashes)). `log!` says a line of a rule's own. Nobody has
  yet searched a game for planted faults with nothing else to go by.
- **What is tuned by hand stays.** The tools page and an agent have one list of what anybody changed in the running game, from
  what to what and which line of the source gives it. Each change is undone, or kept: the number goes into that line in its own
  style, and the game goes on ([undo or keep](../sdk/tools.md#undo-or-keep-what-you-changed)).
- **An agent plays as a player does.** The `screen` tool reads the texts and buttons on the screen and presses them, and keys and
  a pad, with no window, no sound and none of the player's own saves.
- **An agent hears a game as a player does.** `thrum listen` plays a stretch and answers with a sound file, its loudness, what
  clips, what played when and what drowned what. An agent that knew nothing of it found four planted faults in a mix within
  five minutes, and two more that nobody had planted ([listen to the game](../sdk/sound.md#listen-to-the-game)).
- **A place made in Blender is a place in the game.** One file brings the houses, the streets, the lamps, the cameras and where
  people stand. What looks open is open to walkers, rays, shots, the camera and bodies, and a save in Blender shows in the
  running game while play goes on ([a level in Blender](../sdk/levelfiles.md)).
- **A game has the interface that games have.** Pictures, bars, grids, a hotbar, lists that scroll, names and health over heads,
  a name typed in, and menus that a pad alone can walk through. A screen reader reads them on the Mac and in Chrome
  ([the interface](../sdk/interface.md)).
- **A game can be played a thousand times in seconds.** `thrum playtest` compares two values of a setting over seeds with no
  window, and any play of it opens in the trace, in an agent's session and on the review page.
- **A game is searched for what is wrong with it.** `thrum playtest --explore` needs no scenario. It finishes the 2D and the 3D
  template by itself, says where a player gets to, where it falls out or is shut in, what breaks and what an edit put out of
  reach, each with a recording and a map ([find out what nobody asked](../sdk/testing.md#find-out-what-nobody-asked)).
- **Checks follow the change.** `./dev quick` checks an edit while you work, `./dev check` runs once before a push, and
  `./dev slow` runs the rest.
- **A game's window keeps its rate beside a build.** With the Mac at a load of 100, the slowest twentieth of frames took
  8 to 17 ms to prepare instead of 102 to 124 ms.
- [The maturity ledger](../design/maturity.json) says what each capability has proved.

## Now

On 25 December 2026 three readers who had never seen Thrum held it against the vision, as a game maker, as an agent beside a
designer, and as a player's machine. Their findings set this order.

### 1. A designer and an agent at one running game

*Ambitions 5 and 6. The engine explains a game well to an agent alone. Beside a person it stumbles.*

| Slice | What they get | Known by |
|---|---|---|
| Number | A save that changed only a number shows in a tenth of a second with no compile. It takes about a second now | `scripts/iteration_bench.py`, before and after, on the Mac and in Chrome |
| See | What is solid is drawn over the picture, in 2D and 3D. A late picture is remembered with its cause | A collider half a metre too wide found from one picture, and planted hitches named afterwards |

### 2. What an ambitious 3D game misses

*Ambitions 2, 7 and 8. In the first week with Thrum a maker runs into these.*

| Slice | What a game maker gets | Known by |
|---|---|---|
| Outdoors | Rain that falls and wets, boats and crates that float ([design](next/world.md)), beside the [woods](../sdk/worlds.md#plant-a-wood) that are there | A shed in a storm: dry floor, wet yard; a boat on a lake that climbs two metres |
| Surfaces | A maker's own surface and picture shaders in 3D, and glass | A dissolve, an outline and a window at dusk, each in under thirty lines |

River Gun, which patches the engine today, then builds without its patches.

A design in `docs/plans/next/` is settled and not built. Its first part is the book page, which moves to `docs/sdk/` as its
slices land, and then the design goes.

### 3. The full rate, for a game somebody makes

*Ambition 4. With everything on, a yard takes this Mac's own full screen 7.7 ms, a town 8.9, a street 12.0 and a room 13.5,
drawn at two thirds of its size, where 120 pictures a second leave 8.3. The yard holds them, timed off-screen on a quiet
Mac. The other three settle at an even 60, for all that gives way ([where the time goes](APPLE-PRESENTATION/DESIGN.md#full-screen-runs-at-the-panels-own-rate)).*

| Change | What it gives |
|---|---|
| Lamps, mirrors and bounced light cost each surface less, with half precision where it does | The street, the room and the town at 120 over the whole screen too |
| A lake's surface is found without a search in each pixel, which takes a third of its time | 2 ms of the 9.5 that a lake and a river add at 1920 by 1080 ([costs](next/world.md)) |
| The clouds keep their light in a cache behind ground mist too, as they do without it | The 1.5 ms by which the river looking up still costs more than walking, with the same picture |
| Plant shadows use cheaper distant shapes and solid trunks | 5 ms or more in the forest |
| [Rules beside the picture](next/lane.md) | A heavy tick, a save or a level load never drops a picture |
| Shaders cooked for games as they are for the engine's own scene | A first picture in about a second, where a first start takes 4.7 |
| Coarser versions of a maker's model, made by the cooker | A model of a million triangles costs what it shows |

Known by: a minute of each scene with `--thrum-full-screen 60` and no late picture, and `scripts/paired_timing.py` for each
change with the same picture before and after, read by walk segment, because a whole-walk median hid the largest cost here.

### 4. Hand it over ready to use

*Ambitions 2 and 3. The owner agreed on 23 December 2026 that the engine is delivered as a package. [Design](next/deliver.md).*

A release can be made and installed on this Mac today ([how](../../CONTRIBUTING.md#a-release-on-this-mac)): a small command
from a registry fetches the engine compiled, with its source beside it. What is left:

- **Versions.** Two side by side, and forward and back by the one line in a game's manifest.
- **Chrome and the iPhone.** Their engines arrive compiled too.
- **The website and its showcase** of eight games are built from [site/](../../site/README.md) and switched off.
- **One command makes a release** and stops at what must not go out. Nothing goes out before
  [its name, licence, home and keys are agreed](#waiting-for-the-owner).
- **A finished game too:** its icon, name and version, signed and notarised with the maker's own identity, and a page that
  shows a picture when its link is sent.

Known by: in an account with an empty Cargo folder and no copy of Thrum, one command installs it, and a new game shows its first
picture within 30 seconds of the download with no engine crate compiled.

### 5. See every change in under a second

*Ambition 3. Measured with `scripts/iteration_bench.py` on a 14-core Mac, as medians. On 24 December 2026, beside builds
that held it at a load of 22 to 36: 1.7 s to a new game's first picture, 0.5 s from a saved rule or frame function to
the picture and 0.1 s from a saved look. The day before, at a load of 90: 3.5 s, 0.6 s and 0.2 s. The first game on an
engine revision builds the engine, in 3 to 5 minutes. For the engine, `./dev quick` takes 26 to 52 s after a one-function
renderer edit at a load of 31 to 42. The whole of `./dev check` takes 2 to 4 minutes at a load of 17 to 27, where it took
47, and the long tests take 7 to 12, where they took 45.*

- **A game:** done for the Mac. New games share one engine build, and a saved rule goes straight to the compiler and loads
  from memory.
- **An agent's 3D game** (`scripts/agent_bench.py`, at a load of 40): a picture, a step or a read takes 0.02 s, and a picture
  after a jump 0.1 s. One call shows a save before and after and names what changed, in 0.8 to 1.3 s. A saved rule shows in
  0.7 to 1.8 s: the compiler needs 0.3 s of the processor for it and waits for the rest.
- **Chrome** takes 2 to 6 s for a saved rule. `wasm-bindgen` rewrites the whole engine at each save, which is 1.5 s of the
  processor's time, and the page starts anew.
- **An engine shader:** done for a Mac scene or game that runs from a checkout. A save shows in 0.2 to 0.7 s beside other
  builds, an error names its line and the last picture stays
  ([how](CONTENT-LOOP/DESIGN.md#saved-engine-shaders)). The two largest shaders, the starter's lit surfaces and the sea under
  clouds, still take 1.3 s, nearly all of it in Apple's compiler.
- **An engine change:** done for the processor's tests ([what their time goes on](GATE-TIME/DESIGN.md)). The graphics tests a
  renderer change needs take five to seven minutes beside other builds, where they took over ten.

Known by: `scripts/iteration_bench.py` and `scripts/agent_bench.py` on a quiet and a busy Mac, and the step times that
`./dev check` prints.

### 6. A game that finds its own faults

*Ambitions 1, 6 and 8.* `thrum playtest` plays a scenario from the game's own code over seeds and settings, names the better
setting with its interval, and keeps the seeds worth opening ([play it a thousand times](../sdk/testing.md#play-it-a-thousand-times)).
`--explore` needs no scenario and looks for what is wrong. Still to come: a scenario and a search with several players.

Known by: a match of two is searched as one player's game is. A third newcomer makes another game and meets none of the
faults that the first two wrote down.

### 7. Good to look at with nothing set

*Ambition 7.* `Look::standard()` gives reconstruction, contact shading, bounced light, reflections, gentle bloom and one tone
curve. What is left is faults a player would notice in motion, a dark house lit by one lamp in the player's hand (dark
fringes along every frame, a burnt hand and a white disc on the nearest wall), and templates that look like prototypes: flat
blocks, and cones for trees, though a line of hills and grass makes a far better picture.

Known by: every template, built only on defaults, passes a look review at noon, low Sun and night on the Mac and in Chrome,
and nobody who is shown its first picture calls it a prototype.

### 8. Release River Bend

*Ambition 7, on the web.* River Bend stays the first public demo, aimed at Friday 22 January 2027, with a lake and a boat
beside it. It takes the engine as it improves and no longer orders the engine's work.

Known by: two rounds of [the visual battery](../CAPTURE.md#visual-battery) with nothing of impact 3 or more, 60 frames a
second on this Mac and never below 30. It is published only when [the owner has decided](#waiting-for-the-owner).

## Next

In rough order, by what each does for the vision. Take one when the item before it needs it or a builder is free.

- **People seen close** ([design](next/faces.md)). The character work asks for them in
  [issues 6 to 12](https://github.com/ryannel/Thrum/issues), and not at once. First a face that speaks and blinks from one
  file, whose vertices its own checks can now [read in numbers](../sdk/view.md#read-a-pose-in-numbers). Then shapes that
  follow a joint, eyes, skin and hair, and pictures from cameras of one's own. Clothes in layers come
  [with the cloth](next/cloth.md#slices).
- **What meets what,** and shapes from models: layers that pass through each other, hulls for moving bodies, and in 2D the
  joints, sensors and compound shapes that 3D has.
- **A thousand bodies in contact in 2 ms a tick,** to the same bit on every device. Today it takes 7.7 on a busy Mac.
- **Shots:** a scene written like a shot list, with focus and blur by motion.
- **Rooms without walls for the maker:** a world that grows by itself, names and lists in components, one kind of place in
  rules and frame functions.
- **2D from an artist's files:** LDtk levels, Aseprite sheets, parallax, people who find their way, and the papercuts from
  three outside games: fades, enums in content, sheets packed in one order.
- **A game at rest costs nothing:** no new picture when nothing moved, Low Power Mode heeded, graphics memory to fit the device.
- **When something fails for a player:** a page that loses its graphics device comes back, and a crash leaves a recording
  that opens on the tick it happened.
- **Windows, Linux and a real iPhone.** The portable renderer that Chrome uses, in a window of its own, proved on a discrete
  GPU. No phone has run Thrum yet, only the simulator. Both wait for machines.
- **More game feel in 3D** ([design](next/feel.md)): empty cases that fly, and what River Gun still does by hand. Kicks,
  things held in first person, smoke, flashes, tracers, trails, bullet holes, a lens, a hit stop and an echo from the
  place itself are built ([the book](../sdk/feel.md)).
- **Craft, ropes and falls** ([design](next/joints.md)): ropes and a hover craft that is good to fly, as steady in a replay as
  the bodies are. [Doors, chains and cranes](../sdk/joints.md) and [cars](../sdk/cars.md) are built. Nobody who did not
  build the car has driven it yet.
- **Characters with a mind** ([design](next/minds.md)): a herd that weighs what it wants, cover and ladders, in 2D
  too. In 3D hundreds already [find their own way](../sdk/minds.md), open [doors](../sdk/doors.md), and guards look,
  listen, remember and search.
- **The one sky, further.** `Weather` gives every game heaps with flat bases, banks, decks, high ice and a thunderhead that a
  rule calls up. Still wanted, some of it from the water scene's storm line: relief in an overcast deck, a storm's rain seen
  falling, crisp edges on the clouds overhead, moonlight on them, and the 2 to 3 ms that a sunset seen while turning costs
  over the old sky at 960 × 540.
- **Water and wet ground worth travelling for:** breaking waves, falls, rain that falls. What a look review of River
  Bend and the starter asks for comes first.
- **More cloth, and soft bodies** ([design](next/cloth.md)): anybody's skirt, hair and straps, many wearers at once, then flags,
  nets and things that squash.
- **Split screen** ([design](next/views.md)): a part of the window for each player, with a camera of its own. People at one Mac
  [share one picture](../sdk/together.md) today, and an agent [plays two versions side by
  side](../sdk/compare.md#play-two-versions-side-by-side). A person's window with both versions is to come.
- **Hosted matches** ([design](MATCH-HOSTING/DESIGN.md)): a match service that keeps itself running, proved on this Mac. A rented
  server is a cost to approve first.
- **Streamed worlds** ([design](next/worlds.md)) for places larger than one valley: kilometres, roads, places that wake and
  far shapes. One valley with layered soils and grass [is built](../sdk/worlds.md).
- **Motion matching and a free motion library** for people.

## Waiting for the owner

1. May the new repository, [thrum-engine/thrum](https://github.com/thrum-engine), and the website with its showcase go
   public? Both are being made ready on this Mac. The first push does it, and it can't be taken back. Settled on 25 December
   2026: work moves there from a clean snapshot and this repository stays as an archive; the licence is MIT or Apache-2.0,
   the user's choice; a game names the package `thrum-engine` and writes
   `use thrum::prelude::*`, and the command is in `thrum-cli`.
2. Who holds the keys to those two packages on crates.io, and when does the first release go out? A release there can
   never be taken back.
3. May free characters, motions and sounds (CC0) and four photographed soils come into the repository? Templates look like
   prototypes without them, and people have only been tried on bodies that a script wrote.
4. Is there an iPhone to try games on, with a signing team, and a Windows PC with a graphics card of its own? No phone and
   nothing beyond a Mac has run Thrum yet.

## How work runs

- One item, one outcome, one proof. Commit working steps and push them once `./dev check` passes.
- Design follows building: change the module's `DESIGN.md` in place when code makes it untrue, and keep it short.
- A look is judged in the running picture, by somebody who did not build it.
- A claim about speed comes with a paired measurement. A busy Mac proves nothing.
- Defects a player would notice go before features.
