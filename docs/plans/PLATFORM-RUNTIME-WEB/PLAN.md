# PLATFORM-RUNTIME-WEB plan

The browser shell in `thrum_app::web` (gate G3b). [Design](DESIGN.md) · [done-when file](DONE.json) ·
[log](LOG.md) · [module list](../ARCHITECTURE.md) · siblings [Mac](../PLATFORM-RUNTIME-MAC/PLAN.md) and
[iOS](../PLATFORM-RUNTIME-IOS/PLAN.md)

The shell itself, "The V1 page runs unchanged in Chrome on the engine's own web shell", was built and
accepted on 8 November 2026, before Orchestrate tracked this module.
[Its acceptance record](../../../.orchestrate/evidence/PLATFORM-RUNTIME-WEB/WP1-record.md) holds its items
and reviews, and the done-when file starts at WP2. It has no heading below, because the script reads a
work package heading with no entry in the done-when file as one still waiting for its items.

WP5 is the release's page. The design's
[follow-up](DESIGN.md#follow-ups) waits for its own commission.

## Open for the user
- Assumption: no page opts into compressed textures in WP4. The V1 page, the proving ground's existing scenes and SDK games keep today's uncompressed Chrome request until GAME-SDK exposes the option, so no Chrome picture changes.
- Assumption: the owner's "a device replacement may change that choice, and the game finds out" is planned for Chrome only. The Mac and iPhone shells always request compression and give no notice in WP4.
- Assumption: the release page opens scenes built on the engine's own crates, as all three release scenes are, through the kit's entry or one of the scene's own. A game made with the SDK keeps the page `thrum export --web` writes, with no stated size, quality choice or film around it.
- Assumption: nothing large downloads until the visitor presses start, and a phone that can run the scene may try it.
- Assumption: a scene that keeps downloading as the visitor moves, as River Bend does, states two sizes: what the start needs, and the most that may follow.

## WP2 Chrome submits the next frame as soon as a frame slot is safe to reuse: done
[review](../../../.orchestrate/evidence/PLATFORM-RUNTIME-WEB/WP2-review.md)

## WP3 Chrome keeps feeding GPU time to the governor when Sun shadows drop out: done
[review](../../../.orchestrate/evidence/PLATFORM-RUNTIME-WEB/WP3-review.md)

## WP4 A Chrome game on the engine's shell opts into compressed textures and learns its profile choice at start and after every restore: done
[review](../../../.orchestrate/evidence/PLATFORM-RUNTIME-WEB/WP4-review.md)

## WP5 A visitor's page says how big it is, shows it loading, offers a quality and plays a film where the scene can't run

For [the north star](../NORTH-STAR.md). Build the page, the command that makes its folder and a small test scene that starts the way River Bend does.
Leave the demos' words and other controls to `SHOWCASE` WP19, and River Bend's own changes to its project. The posters and films used here are short takes of the two scenes, kept as test data or in the evidence folder. Nothing is
put on a public host: that is the owner's decision. [Design](DESIGN.md#the-release-page-wp5)
