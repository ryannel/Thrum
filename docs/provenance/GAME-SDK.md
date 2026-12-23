# Game SDK provenance

## Berth 07 steering experiment

The [reproduction package](../../.orchestrate/evidence/GAME-SDK/docking-loop/example/narrows.zip)
starts from `thrum new narrows --template 2d`. Its Rust rules, HUD, harbour, channel data, shader,
input schedule and comparison script were written for this exercise. The [package notes][narrows]
give the command to run the four steering variants, keep the selected rules and check them in a new game. The
[short template exercise](../sdk/agent.md#repeat-a-turn-from-the-same-tick) works independently.

| Input | SHA-256 |
|---|---|
| [Template ship](../../tools/thrum-cli/templates/2d/assets/ship/ship.png) | `83d942337cfb620d6c2e11613d7971325df26e2ea72f150caaca5ff8b1a8f0a2` |
| [WP90 Starboard ship](../../.orchestrate/evidence/GAME-SDK/WP90/starboard/reskinned.png) | `eedd82cc151f3d67e1b61209062688b62bd662e0e78577032d22d1c367ac30c7` |
| `narrows.zip` | `f444d4df1a47ae1ce12e199d01caacb98a6a197e645fd762930099eef0a78034` |

Both ship images use the template's 24 × 24 sheet. The package includes the Thrum MIT notice.
The [run records][narrows-runs] keep the trial sources, tool versions, submitted images and review.
The package was unpacked and run locally. Adding the licence and source notes left the 19 tested files unchanged. These records live on the shared Mac without a remote copy.

[narrows]: ../../.orchestrate/evidence/GAME-SDK/docking-loop/example/README.md
[narrows-runs]: ../../.orchestrate/evidence/GAME-SDK/docking-loop/report.md

### A longer hold

The 400 ms example extends that
experiment with a speed limit and a live recording. Its [launcher](../../scripts/sdk_docking.py)
starts from the same template, adds the [Narrows files](../../tests/fixtures/game-sdk/narrows)
and uses the unmodified WP90 Starboard ship above. The rules, content, HUD and
comparison page were written for Thrum. The example uses no recorded input file
or precomputed game state. Each invocation generates its own replay and pictures.

The [archive](../../.orchestrate/evidence/GAME-SDK/docking-followup/example/narrows.zip)
contains the launcher, fixture, instructions and MIT notice. Its SHA-256 is
`fd5c7e34e5c5cd2ce8cf1247c19a0b0b48fc1da7e88ca150cff96483d3cf4b72`.
See the [source hashes](../../.orchestrate/evidence/GAME-SDK/docking-followup/example/SOURCES.sha256)
and [measurements](../../.orchestrate/evidence/GAME-SDK/docking-followup/report.md) on the shared Mac.

## SDK crowd

The SDK crowd is authored in this repository from the GAME-SDK design's Example E. It uses
the SDK's public API and includes no imported game code or assets. The hand-written
`crowd-2d` implementation supplies the paired cost baseline and keeps its own retained traces.

The recorded trace in `examples/crowd-sdk/retained/crowd.txt` contains the straight Mac
timeline's fold and checkpoints, plus 40 committed tick digests at the 64-body setting. Capture a
new candidate with `python3 scripts/sim2d_conformance.py record --package crowd-sdk --trace crowd
--output tmp/game-sdk-wp2/crowd-candidate.txt`. The independent target runs compare the full
64- and 10,000-body timelines to those commitments and verify the replay digest for eight ticks.
The Mac merge test compares every digest of the small slice.

The target records and paired release costs are kept in the [WP2 evidence folder][proofs].
The cost runs use an eight-tick history in both games and count allocations in the process,
including the SDK's rule workers.

Example E

[proofs]: ../../.orchestrate/evidence/GAME-SDK/WP2/

## Bundled interface type

The default interface font is Roboto Regular, inherited from the GAME-UI font fixture at
`tests/fixtures/game-ui/font-source/type/Roboto-Regular.ttf`. That source has SHA-256
`56a45233d29f11b4dfb86d248e921939d115778f87325e7ae8cc108383d6664d`. Its Apache License 2.0
notice ships beside the runtime asset as `crates/thrum/assets/interface/LICENSE-Roboto.txt`.

The recipe at `crates/thrum/assets/interface/font.json` retains two sizes at scales 1–3 and names no
characters, so the cooker takes the interface's default set: Basic Latin, the Latin-1 Supplement (the
middle dot among it), Latin Extended-A and the common punctuation outside them, less the left and right
arrows, which Roboto lacks (GAME-UI WP7). To regenerate, stage the recipe and original font
together in a directory under the cooker source, then run `thrum-cook cook <source> <store>` from this
repository. Compress the font product whose BLAKE3 is
`ba28ef891168084a5d2a6b5293b317a19e9b76690ee2dc590bc066bb3bf6275a` (18,166,388 bytes) with Python
`zlib.compress(data, 9)`. The embedded `roboto.font.zlib` (978,090 bytes) has SHA-256
`f35e6eb4d4b5628f5d5bb9f9b40290c2d3300e0c3f3681f30e2b0b538d60f66d`.
The SDK uses the checked-in product directly and does not link the cooker.

## Release-package proof

Run `python3 scripts/sdk_publish_ready.py package` on the Mac to assemble the
release closure with Cargo and build each generated archive. The driver uses
[sdk_publish_registry.py](../../scripts/sdk_publish_registry.py) to serve these
archives on loopback. It does not publish to any external registry.

Run the same driver with `mac-metal` to test the installed registry game on a
temporary display. The proof sends steering input to its own window and records
its Metal submission and the display ID. The display is removed at exit. The
`package`, `docs` and `chrome-webgpu` modes do not allocate a native display.

## Sound fixtures

`crates/thrum/tests/fixtures/sound/` holds cooked products for `sound_mix`, made in WP18 from pure tones and
no outside recording. Python's `wave` module wrote 48 kHz 16-bit mono sines: `sounds/beep.wav` 440 Hz for 1 s,
`sounds/tick.wav` 1 kHz for 10 ms and `sounds/hum.wav` 220 Hz for 0.5 s at half scale; `music/calm.wav`,
`hunt.wav`, `boss.wav` and `drums.wav` at 300, 500, 700 and 900 Hz and `music/night.wav` at 350 Hz, each 1.75 s
at 0.4 scale. `music/fight.music.ron` is `Music(loop_from: 0.0, layers: ["calm.wav", "hunt.wav", "boss.wav",
"drums.wav"])` and `music/night.music.ron` is `Music(loop_from: 0.0)`. `thrum-cook cook <source> <store>` cooked
them with the portable profile, and each product's bytes were copied from the store by its catalog name.

| File | SHA-256 |
|---|---|
| `music-fight.music` | `92fbc1498569048c8abce0c9bf0626e0a6968d3b274f62074be2c1f90b6e0abf` |
| `music-night.music` | `a8a4d9601c0c04e325dbd67707e388fea4bdb42abadba2c5439b07845f89d9a5` |
| `sounds-beep.sound` | `cdc9e9e71137f52784812d89af199b9d7f4f89fc12cbabb3a8d0a7308194ce11` |
| `sounds-hum.sound` | `deea7759221a728a68408a278248e38fcc82c46d10d8cce8e832fd2c1f3fe470` |
| `sounds-tick.sound` | `097e13902655eb35fea6283655983e38a8e2306f4200daa76b258da77b7f685f` |

## Frame cost reports

WP85's proof drives the installed tool on a small 2D game, the fixture in
`tests/fixtures/game-sdk/frame-costs/` (a busy rule, dot and full-screen veil prefabs, and a rocks sheet
for the second-sheet variant). sdk_frame_costs.py installs the
tool from the checkout's HEAD and builds the game with `prepare offscreen|chrome-webgpu`, then
`run offscreen` (under the gpu lock) or `run chrome-webgpu` (under the chrome lock) saves every MCP
reply, picture and report in `.orchestrate/evidence/GAME-SDK/WP85/`, where `check.py` judges them
offline. The Chrome run also opens its own headless Chrome over the DevTools pipe, whose page hides
`timestamp-query`, for the report without GPU timestamps.

## Sounds of the 3D templates

The nine sounds in `tools/thrum-cli/templates/3d/assets/sounds/` and
`tools/thrum-cli/templates/first-person/assets/sounds/` are our own. A short Python script wrote them as sums of sines and
filtered noise with `wave`, from no recording and no other work.
