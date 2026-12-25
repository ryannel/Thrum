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
  small game to change ([the first 3D game](../sdk/first3d.md)). It has a camera that stays out of walls, built-in
  shapes and materials, [glTF models](../sdk/models.md) with their materials and clips, [people who
  walk](../sdk/figures.md) with planted feet as a rule moves them, [cloaks that swing](../sdk/cloth.md), a look that
  turns with the mouse, a stick or a finger, levels, [hills with soils](../sdk/worlds.md) where grass stands by itself,
  characters that walk, climb steps and ride lifts, and rigid bodies that stack, rest and are knocked over as in 2D. A
  first-person game [shows what the player holds](../sdk/feel.md), with its weight and its kick. A course can hang in the
  open sky or over a sea of cloud, with ice, rubber and decks that carry what rolls on them. Bursts, streams,
  flashes of light, tracers, trails and decals are calls a 2D maker knows, and effect files need no art. It is drawn
  with the standard look and a sky that can be hazy, dusk or night ([light a 3D scene](../sdk/light3d.md)). On every
  device, Chrome too, lamps stop at walls and light bounces: a wall lights who stands before it, and a closed room is
  dark. It holds an even rate by itself, and says which part of the picture gave way.
- **A 3D game can have a lake and a river.** Two calls pour them. The river cuts its own bed in the scene's hills, and a rule asks
  how high and deep the water is and where it runs ([weather, lakes and rivers](../sdk/outdoors.md)).
- **Somebody new can make a 3D game in an hour.** On 24 December 2026 an agent that had never seen Thrum, with only the
  installed tool and its book, went from an empty folder to a finished marble course in 36 minutes: rigid bodies, sound,
  checkpoints, a saved best time and seven tests, on a Mac that other builds kept busy.
- **A new engine scene looks good with nothing set.** `Look::standard()` holds every choice of how a scene is drawn, and a
  glTF model is drawn with its own materials.
- **A game names one crate, and the engine is compiled once for every game on a Mac.** One line in `Cargo.toml` names a
  revision, or a checkout whose edits then show in every game that names it. There are no features to choose and nothing to
  patch, a game may add any crate beside the engine, and a page is refused only a second `wasm-bindgen`
  ([the manifest](../sdk/manifest.md)). rust-analyzer explains the engine's items, opens their source and checks a save.
- **The renderer is strong.** Sky, clouds, water, forests, lit rooms, animation and sleeping rigid bodies exist as engine crates.
- **The Sun's shadows cost what moves.** Their maps are kept from picture to picture, in a third of the memory. A new 3D
  scene holds 780 MB of graphics memory where it held 1,236, and is drawn in a millisecond less.
- **An agent can ask what Thrum has.** `thrum describe` lists every capability, command, tool and error, `thrum docs` answers a
  name or a question, and a wrong request is refused with the field at fault and what it may be.
- **A model is seen before it is used.** `thrum view fox.glb` draws it as a game will, at four hours of the day, from every
  side and in every clip, and says in words what is wrong with it ([look at a model](../sdk/view.md)).
- **An agent plays as a player does.** The `screen` tool reads the texts and buttons on the screen and presses them, and keys and
  a pad, with no window, no sound and none of the player's own saves.
- **A game can be played a thousand times in seconds.** `thrum playtest` compares two values of a setting over seeds with no
  window, and any play of it opens in the trace, in an agent's session and on the review page.
- **Checks follow the change.** `./dev quick` checks an edit while you work, `./dev check` runs once before a push, and
  `./dev slow` runs the rest.
- **A game's window keeps its rate beside a build.** With the Mac at a load of 100, the slowest twentieth of frames took
  8 to 17 ms to prepare instead of 102 to 124 ms.
- [The maturity ledger](../design/maturity.json) says what each capability has proved.

## Now

### 1. Make a 3D game with the public SDK

*Ambition 2. A 3D game should read like a 2D one.*

| Slice | What a game maker gets | Known by |
|---|---|---|
| Rate | 120 pictures a second over the Mac's whole screen, at two thirds of its size or more. Today a game settles there at an even 60 | A minute of each of those scenes and of the templates at full screen with no late picture |
| Characters | Waving, holding and looking ([design](next/people.md)), beside the walking, jumping, riding and climbing that are there | A person from a public animation set walks the template's course, takes a torch and looks at who passes |
| World | Rain, woods, a lake that rises and boats that ride its waves as SDK calls ([design](next/world.md)), beside the [weather, lakes and rivers](../sdk/outdoors.md) that are there. And a first start with weather in under 5 seconds: on 24 December it took 5 to 6 on a busy Mac and 4.5 to 5 in Chrome, where one without takes 4.7 and 1.8, because a scene is prepared twice when it has weather and Chrome stops for half a second after | `examples/starter` and the river valley are ported and lose their engine code |

River Gun, which patches the engine today, then builds without its patches.

Files: `crates/thrum/src/`, `tools/thrum-cli/templates/`, `docs/sdk/`. A design in `docs/plans/next/` is settled and not
built. Its first part is the book page, which moves to `docs/sdk/` as its slices land, and then the design goes.

### 2. See every change in under a second

*Ambition 3. Measured with `scripts/iteration_bench.py` on a 14-core Mac, as medians. On 24 December 2026, beside builds
that held it at a load of 22 to 36: 1.7 s to a new game's first picture, 0.5 s from a saved rule or frame function to
the picture and 0.1 s from a saved look. The day before, at a load of 90: 3.5 s, 0.6 s and 0.2 s. At 130 to 180 they
took 5 to 7 s and 0.7 to 1.6 s. The first game on an engine revision builds the engine, in 3 to 5 minutes. For the
engine, `./dev quick` takes 26 to 52 s after a one-function renderer edit at a load of 31 to 42. The whole of
`./dev check` takes 2 to 4 minutes at a load of 17 to 27, where it took 47, and the long tests take 7 to 12, where they
took 45.*

- **A game:** done for the Mac. New games share one engine build, and a saved rule goes straight to the compiler and loads
  from memory.
- **An agent's 3D game** (`scripts/agent_bench.py`, at a load of 40): a picture, a step or a read takes 0.02 s, where a
  picture took half a second or more, and a picture after a jump 0.1 s, where it took two. One call shows a save before
  and after and names what changed, in 0.8 to 1.3 s. A saved rule shows in 0.7 to 1.8 s: the compiler needs 0.3 s of the
  processor for it and waits for the rest, so half a second needs a quieter Mac.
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

### 3. Hand the engine over ready to use

*Ambitions 2 and 3. The owner agreed on 23 December 2026 that the engine is delivered as a package. Today a new user downloads
812 MB of history, and the first game on an engine revision compiles the engine for 3 to 4 minutes.
[Design](next/deliver.md).*

A release can be made and installed on this Mac today ([how](../../CONTRIBUTING.md#a-release-on-this-mac)): a small command
from a registry fetches the engine compiled, with its source beside it. What is left:

- **Versions.** Two side by side, and forward and back by the one line in a game's manifest.
- **Chrome and the iPhone.** Their engines arrive compiled too.
- **One command makes a release** and stops at what must not go out. Nothing goes out before
  [its name, licence, home and keys are agreed](#waiting-for-the-owner).

Known by: in an account with an empty Cargo folder and no copy of Thrum, one command installs it, and a new game shows its first
picture within 30 seconds of the download with no engine crate compiled.

### 4. Let an agent find and drive everything

*Ambition 1.* `thrum describe`, `thrum docs` and the refusals carried a newcomer through a whole 3D game without a look at
the engine's source. What got in its way is mended: silence where there was a mistake, a menu that no agent could press,
text with no room and one size, and an exported game that offered its player the maker's sliders and no options. What is
left is to see it work for somebody new.

Known by: a second newcomer makes another game and meets none of the faults that the first wrote down.

### 5. Make a new scene look good with nothing set

*Ambition 7.* `Look::standard()` gives reconstruction, contact shading, bounced light, reflections, gentle bloom and one tone
curve. What is left is its cost, and faults a player would notice in motion. One is the exposure over a valley in shade: from
60 m up in `examples/dale` with a low Sun, the sunlit rock and snow above it burn out to one cream and a mud track looks pale.

Known by: `examples/starter`, built only on defaults, passes a look review at noon, low Sun and night on both targets.

### 6. See inside a frame

*Ambition 5.* Click a pixel in a 2D or 3D picture and get the entity, its asset and its source line. Read the time and
graphics memory each system uses. Engine scenes answer the same tools as games.

Known by: through `thrum mcp` alone, an agent names the pass that holds the most memory in the river scene.

### 7. Give back frame time that buys nothing

*Ambition 4. Measured on 23 December 2026 with paired runs at 1280 by 720 on an M3 Max. A walk by the river costs 50 to
60 ms of GPU time, looking up at its sky about 135 ms, and the forest walk about 29 ms. A new 3D game with everything on
takes 19 ms outdoors by day and 28 to 30 ms among lamps on the Mac's own full screen, drawn at two thirds of its size,
where 120 pictures a second leave 8.3.*

| Change | What it gives back |
|---|---|
| Opaque Metal surfaces stop writing a sample mask, which switches off hidden-surface removal | 3.8 ms on the river |
| The shore film is drawn only where there can be a shore | Up to 5 ms on the river |
| The cloud trace keeps its refresh stride when there is ground mist | About 70 ms when the river looks up |
| Plant shadows use cheaper distant shapes and solid trunks, and skip surfaces facing away | 5 ms or more in the forest |
| Cloud shapes are kept between frames instead of rebuilt | About half the river's processor time |
| Browser builds use WebAssembly SIMD | To be measured |

Known by: `scripts/paired_timing.py` for each change with the same picture before and after, read by walk segment, because a
whole-walk median hid the largest cost here.

### 8. Let agents play a game thousands of times

*Ambitions 6 and 8.* `thrum playtest` plays a scenario from the game's own code over seeds and settings, names the better
setting with its interval, and keeps the seeds worth opening ([play it a thousand times](../sdk/testing.md#play-it-a-thousand-times)).
Still to come: a scenario with several players, and taking over a recorded play part way through.

Known by: a template game is balanced from the report, and the change is judged on the review page.

### 9. Release River Bend

*Ambition 7, on the web.* River Bend stays the first public demo, aimed at Friday 22 January 2027, with a lake and a boat
beside it. It takes the engine as it improves and no longer orders the engine's work.

Known by: two rounds of [the visual battery](../CAPTURE.md#visual-battery) with nothing of impact 3 or more, 60 frames a
second on this Mac and never below 30. It is published only when [the owner has decided](#waiting-for-the-owner).

## Next

In rough order, by what each does for the vision. Take one when the item before it needs it or a builder is free.

- **More game feel in 3D** ([design](next/feel.md)): empty cases that fly, and what River Gun still does by hand. Kicks,
  things held in first person, smoke, flashes, tracers, trails, bullet holes, a lens, a hit stop and an echo from the
  place itself are built ([the book](../sdk/feel.md)).
- **Craft, ropes and falls** ([design](next/joints.md)): ropes, ragdolls and a hover craft that is good to fly, as steady
  in a replay as the bodies are. [Doors, chains and cranes](../sdk/joints.md) and [cars](../sdk/cars.md) are built. Nobody
  who did not build the car has driven it yet.
- **Characters with a mind** ([design](next/minds.md)): a herd that weighs what it wants, cover, doors and ladders, in 2D
  too. In 3D hundreds already [find their own way](../sdk/minds.md), and guards look, listen, remember and search.
- **2D papercuts from three outside games:** plain numbers in frame functions, shared modules for rules, fades, parallax,
  styled text, enums in content, sheets packed in one order.
- **Rules beside the picture** ([design](next/lane.md)), so a heavy tick, a save or a level load never drops a picture.
- **Full screen at 120 Hz by the river and in the forest,** once item 7 has paid for it: every frame on time, drawn at two
  thirds of the panel's size or more.
- **Water, clouds and wet ground worth travelling for:** breaking waves, falls, storms that arrive. What a look review of River
  Bend and the starter asks for comes first.
- **More cloth, and soft bodies** ([design](next/cloth.md)): anybody's skirt, hair and straps, many wearers at once, then flags,
  nets and things that squash.
- **Split screen** ([design](next/views.md)): a part of the window for each player, with a camera of its own. People at one Mac
  [share one picture](../sdk/together.md) today, and an agent [plays two versions side by
  side](../sdk/agent.md#play-two-versions-side-by-side). A person's window with both versions is to come.
- **Hosted matches** ([design](MATCH-HOSTING/DESIGN.md)): a match service that keeps itself running, proved on this Mac. A rented
  server is a cost to approve first.
- **Streamed worlds** ([design](next/worlds.md)) for places larger than one valley: kilometres, roads, places that wake and
  far shapes. One valley with layered soils and grass [is built](../sdk/worlds.md).
- **Motion matching and a free motion library** for people.
- **Drawing beyond Apple:** a run on a discrete GPU on Windows and Linux.

## Waiting for the owner

1. May the demo pages go public, and where? Hosting and any cost need approval.
2. On what terms? The cloud volumes copied from Broadsides carry an owner-only licence. An answer by 8 January keeps the date.
3. Under what name and licence does the engine's package go out, from where, and who holds the keys? Publishing it is agreed.
   A registry release can never be taken back, so this is asked before the first one. Recommended: a clean public
   repository `thrum` in an organisation of its own, and the name `thrum-dev` for this one, which is public already
   ([why](next/deliver.md#what-the-owner-decides)).

## How work runs

- One item, one outcome, one proof. Commit working steps and push them once `./dev check` passes.
- Design follows building: change the module's `DESIGN.md` in place when code makes it untrue, and keep it short.
- A look is judged in the running picture, by somebody who did not build it.
- A claim about speed comes with a paired measurement. A busy Mac proves nothing.
- Defects a player would notice go before features.
