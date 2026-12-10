# Game SDK provenance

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

[Example E](../plans/GAME-SDK/DESIGN.md#e-the-swarm-games-core-loop)

[proofs]: ../../.orchestrate/evidence/GAME-SDK/WP2/

## Bundled interface type

The default interface font is Roboto Regular, inherited from the GAME-UI font fixture at
`tests/fixtures/game-ui/font-source/type/Roboto-Regular.ttf`. That source has SHA-256
`56a45233d29f11b4dfb86d248e921939d115778f87325e7ae8cc108383d6664d`. Its Apache License 2.0
notice ships beside the runtime asset as `crates/thrum/assets/interface/LICENSE-Roboto.txt`.

The recipe at `crates/thrum/assets/interface/font.json` retains two sizes at scales 1–3,
basic Latin plus the listed punctuation and letters. To regenerate, stage the recipe and original font
together in a directory under the cooker source, then run `thrum-cook cook <source> <store>` from this
repository. Compress the font product whose BLAKE3 is
`4625bce00753d4d919bb9c5a1493658d4c861416cdb2366f7f2eb7e90b7b275f` with Python
`zlib.compress(data, 9)`. The embedded `roboto.font.zlib` has SHA-256
`bd158e751312ca0d38b91310d32e43ccf1b451d9be1d6a2435e2b15e7ef5d949`.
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
