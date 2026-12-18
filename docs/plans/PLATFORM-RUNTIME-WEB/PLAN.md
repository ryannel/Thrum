# PLATFORM-RUNTIME-WEB plan

The browser shell in `thrum_app::web` (gate G3b). [Design](DESIGN.md) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md) · siblings [Mac](../PLATFORM-RUNTIME-MAC/PLAN.md) and
[iOS](../PLATFORM-RUNTIME-IOS/PLAN.md)

## Open for the user
- Assumption: no page opts into compressed textures in WP4. The V1 page, the proving ground's existing scenes and SDK games keep today's uncompressed Chrome request until GAME-SDK exposes the option, so no Chrome picture changes.
- Assumption: the owner's "a device replacement may change that choice, and the game finds out" is planned for Chrome only. The Mac and iPhone shells always request compression and give no notice in WP4.

## WP1 The V1 page runs unchanged in Chrome on the engine's own web shell: done
[record and reviews](../../../.orchestrate/evidence/PLATFORM-RUNTIME-WEB/WP1-record.md)

## WP2 Chrome submits the next frame as soon as a frame slot is safe to reuse: done
[review](../../../.orchestrate/evidence/PLATFORM-RUNTIME-WEB/WP2-review.md)

## WP3 Chrome keeps feeding GPU time to the governor when Sun shadows drop out

Follow WP2 immediately at the same [post-round-one priority](../ARCHITECTURE.md#river-bend-priority),
ahead of other unstarted features. Use engine-owned inputs only. Keep the outside runs private and
local, out of qualification, evidence and Git. ATMOSPHERE owns Sun shadow encoding.

## WP4 A Chrome game on the engine's shell opts into compressed textures and learns its profile choice at start and after every restore

Take the owner's 14 December order for browser texture selection: ahead of other unstarted feature
work, behind round one. [The design](DESIGN.md#browser-profile-choice-through-the-shell-wp4) says
what a hosted game gets. CONTENT-LOOP WP24 left a probe
(`examples/v1-game/src/browser/texture_profile_probe.rs`), the fixture stores (`thrum-cook`'s
`texture-profile-stores` example) and a Chrome driver (`scripts/texture_profiles_browser.mjs`, run
by `scripts/check_texture_profiles.py chrome`). That probe opens its own device, so reuse the
stores and the driver's serving and adapter checks, and host the new clients through the shell.
The shell keeps one feature mask for every generation today (`create_game_with_feature_mask`), and
WP4.2 needs a different mask on a replacement, which is a qualification seam this work package
adds. WP4.2's check script does not exist yet and is yours to write at the path the item names.
`thrum_app::Game` is HOST's contract, and the recipe, `profile_choice`, `DevClient` and the loader
are used as CONTENT-LOOP built them. If one of them has to change for an item to pass, end
`BLOCKED` naming the change, because its owner and the native shells are affected. GAME-SDK's
public API over this is its own later work package.
