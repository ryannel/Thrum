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
[follow-ups](DESIGN.md#follow-ups) each wait for their own commission.

## Open for the user
- Assumption: no page opts into compressed textures in WP4. The V1 page, the proving ground's existing scenes and SDK games keep today's uncompressed Chrome request until GAME-SDK exposes the option, so no Chrome picture changes.
- Assumption: the owner's "a device replacement may change that choice, and the game finds out" is planned for Chrome only. The Mac and iPhone shells always request compression and give no notice in WP4.

## WP2 Chrome submits the next frame as soon as a frame slot is safe to reuse: done
[review](../../../.orchestrate/evidence/PLATFORM-RUNTIME-WEB/WP2-review.md)

## WP3 Chrome keeps feeding GPU time to the governor when Sun shadows drop out: done
[review](../../../.orchestrate/evidence/PLATFORM-RUNTIME-WEB/WP3-review.md)

## WP4 A Chrome game on the engine's shell opts into compressed textures and learns its profile choice at start and after every restore: done
[review](../../../.orchestrate/evidence/PLATFORM-RUNTIME-WEB/WP4-review.md)

## WP5 A visitor's page says how big it is, shows it loading, offers a quality and plays a film where the scene can't run

For [the north star](../NORTH-STAR.md). Build the page any scene can use, and leave the demos' words and scenes to `SHOWCASE` WP19. Nothing here is put on a
public host: that is the owner's decision. [Design](DESIGN.md#the-release-page-wp5)
