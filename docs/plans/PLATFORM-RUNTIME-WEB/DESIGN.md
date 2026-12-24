# The browser page

This module runs a Thrum game on a web page with WebGPU, and gives a finished scene a page fit for visitors. It has two
halves. The **browser shell** (`thrum_app::web`) turns animation callbacks into frames on a canvas and brings the
picture back after the graphics device is lost. The **release page** shows a visitor a picture at once, says how large
the download is, starts the scene when asked, and plays a film where the scene can't run.

Read this before changing `crates/thrum-app/src/web.rs`, `crates/thrum-app/src/web/`, the `web_*.rs` files beside it,
`crates/thrum-app/web/`, or `crates/thrum-cook/src/release.rs`. [HOST](../HOST/DESIGN.md) owns how a device is opened
and the `Game` contract shared with the other shells. [RELEASE-PAGE](../../RELEASE-PAGE.md) is the guide for somebody
making a release folder.

## Shape

Everything runs on the page's one thread, the world included. A page with threads needs special headers from its host,
and this one runs from any. The Mac's world lane and render owner have no counterpart here.

| Part | What it does |
|---|---|
| `WebShell<W, V>` in `web.rs` | Owns the canvas surface, device, renderer, clock, loss watch and recovery; runs the frame |
| `PageGame<G>` in `web/page.rs` | A shell, a `Game` and its controls, driven as one page object |
| `export_page_methods!` in `web/page_exports.rs` | Writes the Wasm methods that the engine's pages and the release page call |
| `web/host-page.js`, `web/interface-input.js` | The page's side: animation callbacks, visibility, keys, focus, the Restore button |
| `web/index.html`, `web/scene.js` | The developer's page for `./dev scene --web` |
| `web/release/` | The release page. `release.js` decides; `page.js` is its browser side |

**The page owns the browser, and the shell owns the frame.** Only JavaScript asks for animation callbacks or listens for
visibility, focus and input. The shell is told the time and whether it is visible, and touches nothing of the document
but its canvas. Both could have listened, and then two owners would disagree about whether the game is running.

SDK games have a page of their own (`crates/thrum/src/game/play/web.rs`, `tools/thrum-cli/support/play.html` and
`export.html`). It drives the same `PageGame` but not `host-page.js` or `export_page_methods!`. `publish` in that
`web.rs` hands the page its methods one by one, so a new page method has to be added there and called in both HTML
files.

## One frame

`frame_with_edits` in `web.rs`:

1. Read the clock. If the page is hidden, stop here.
2. Take in a finished replacement device, if there is one.
3. Apply the game's edits.
4. If the device is lost, advance the world and draw nothing.
5. Resize the surface, but only when no submitted frame is still pending.
6. Advance the world, encode, and only then take the canvas texture. Submit, present, and collect finished frames.

The world advances whatever happens to the picture.

**Clock** (`web_clock.rs`). The first timestamp is the origin. A timestamp that goes backwards is held and counted,
since browsers do send them. Hidden time never reaches the world. Being hidden and being paused by the player are
separate, so showing the page again doesn't resume a paused game. Accepted ticks drain before a resume.

**Governor.** Browsers don't report the display's rate or the machine's heat. `web_cadence.rs` measures the interval
from the first 20 callbacks. It believes a faster rhythm after three in a row, and a slower one only after 40 in which
no picture was late, because a heavy scene slows the callbacks too. Where the device has no GPU timestamps, how soon
after its submission a picture was finished tells the two apart (`Governor::animation_frame`): one that the graphics
chip had ready within the refresh was not held up by it, so a display that turned slower costs no quality. The soonest
of the last eight counts, because a busy page can only make the news later. Heat always reads as nominal. A page whose
look is governed, as a 3D game's is, has a governor from the start; another asks with `enable_governor`.

## Losing the graphics device

A browser can take the device away, and the shell must not touch a dead one. The types enforce that. `WebShell` gives
read access to its renderer through `host()` and named methods for changes. It has no `host_mut`, which would let a page
make a GPU call while the device is lost.

| While the device is lost | What happens |
|---|---|
| Controls, camera, input, pause | Allowed. They change CPU state, and the replacement draws it |
| Capture | Refused |
| Attaching a scene contribution | Held, a later one replacing it, and attached once the replacement is in. A refusal then comes from `take_attach_error` |

**Recovery is asked for.** `request_graphics_recovery` starts it, normally from a Restore button. The Mac and iPhone
recover by themselves. `web/recovery.rs` builds the replacement beside the dead device and publishes it only when its
generation is current and a real canvas texture has been obtained. The attempt holds only a weak link back, so dropping
a game abandons it. A frame callback publishes it, so nothing is restored while the page is hidden. WebGPU's `configure`
returns nothing, so obtaining a texture is the proof that it worked.

- **A canvas of zero size is never configured.** Configuring writes the canvas's own size.
- **Timings belong to one device.** They are cleared at each replacement; the world's counters carry on.

## Textures and the device's profile

Pages open the portable device. Compressed textures are an option (`DeviceOptions::compressed_textures`), and a
replacement asks for them again. A replacement can still answer differently, and then the game must choose its cooked
textures again.

So the shell gives a game its `DeviceProfiles`, made only from features the device really enabled. There are none from
the moment a loss is seen until a replacement is published. Then exactly one notice arrives, even when the answer is the
same: the notice means "a new device", which a game can't otherwise tell from "nothing happened". The choice itself is
made only by `thrum_asset_gpu::profile_choice`. `web_profile_choice.rs` holds the notice rules, and
`scripts/check_web_profile_choice.py` proves them in Chrome.

## Completed frames reach the game

Every frame the GPU finishes goes to `Game::observe_frame`, whether or not anybody asked for timings. A game may need
the finish itself, for example to know which picture a player saw. GPU timestamps cost work, so they are switched on
only when `Game::frame_timing_demand`, the profiler or a report asks. Tying the two together left a game blind whenever
the profiler was closed.

`first_picture` is true once a frame has been presented, `Game::content_drawn` agrees, and the GPU has finished that
frame. Presenting alone isn't enough: the first pictures can wait seconds for the browser to compile pipelines.

**A pass that only clears has no usable time.** Chrome on Apple hardware writes no valid timestamps for it. A Sun shadow
pass with no caster is therefore recorded as cleared, not timed. Reading its timestamps made whole frames look invalid
and starved the governor (`crates/thrum-render/src/synthetic/frame_stats/tests/shadow_timing_feedback.rs`).

## The release page

The states are opening, ready, loading, running, unavailable and failed. `release.js` holds every decision and names no
browser object, so `node --test scripts/test_release_page.mjs` runs it as it is.

- **The device is checked before the size is offered.** No visitor downloads a scene their machine can't draw. A
  software renderer counts as unable. These visitors see the film.
- **Progress counts real bytes.** While the scene starts, the page puts a counting `fetch` in place of the browser's. A
  start file counts once, however often it is asked for. The browser fetches imported scripts and workers itself, so the
  page can't count those.
- **The poster lifts late.** After the first picture the page waits for ten more callbacks and for the GPU to finish the
  last of them. Pictures just after the first still bring new pipelines, and each can freeze the page.
- **A change of quality is announced before it is made.** A preset's first use can hold the page still for many seconds,
  so the notice must reach the screen first. The choice comes from the address, then the last visit, then the
  description.
- **A lost device can be restored in place.** Any other failure offers a reload that starts by itself. A file that fails
  after the first picture never ends the visit.
- **The kit's canvas is capped** at 2560×1440 pixels in all, and two pixels a point.

It is JavaScript because page logic in Wasm would arrive inside the file it has to announce. A service worker lost to
content names, which already let a browser keep every file. There is no WebGL fallback, because the engine has no such
renderer; the film takes its place.

### How a scene opens

If the scene's script exports `create_game_scene(canvas, store, files)`, the page calls it, and that scene fetches its
own data and sizes its own canvas. Otherwise the page calls `open_scene(canvas, store)`, which every scene registered
with `thrum_app::sky::run` has. Either returns a page object with the methods `export_page_methods!` writes.

Scenes read launch parameters from the page's address. The page therefore lends them the description's parameters before
the script loads, and gives the visitor's address back at the first picture or a failure.

The store is read once, with `read_exported_store` in `web/store.rs`. The developer's page polls its store for new
content instead, which on a static host would never end.

### The release folder

`thrum-cook release-folder` writes it (`crates/thrum-cook/src/release.rs`). The page's files are built into the command
through the `thrum-app-web` package, so a project needs no Thrum checkout.

- **Only `index.html` can change under its name.** Hosts and browsers may keep everything else for ever.
- **The Wasm and all its scripts share one folder named by their content.** An old script can never meet a new Wasm.
  That folder, `scene/<name>/`, is the page's base address, so a scene's own relative addresses still work.
- **The scene's data has a second such folder**, so new data doesn't rename the Wasm.
- **The store client chooses the products**, by running over the cooked files. The folder, the stated size and the
  browser's requests are then one selection.
- **The folder appears only when whole**, and replaces the old one entirely. A stranger beside `index.html` is refused.
  A file somebody added inside `scene/`, `data/`, `page/` or `store/` is deleted without a word.

## Checks

| Script | What it shows |
|---|---|
| `scripts/check_v1_browser.mjs` | The shell under a full game: loss, recovery, visibility, resizing |
| `scripts/check_release_page.mjs` | Built release folders on a plain static server, in hardware Chrome |
| `scripts/record_release_page.mjs` | What a visitor sees; also takes a scene's poster and film |
| `crates/thrum-render/src/runtime/tests/device/web_frame_admission.rs` | Frame slots under load, without a browser |

## Known limits

- An SDK game's page never asks for recovery, so a lost device leaves its last picture frozen while the world runs on.
  Nothing tells the player. `publish` exposes neither the fault nor the request.
- A visitor whose graphics hardware is refused can't try again without reloading.
- Imported scripts are in the stated size but not in the progress.
- Only Chrome is checked.
