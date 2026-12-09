# ANIMATION plan

Bodies move with weight, from the motion the world committed. [Design](DESIGN.md) ·
[done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md#track-10-game-ai) ·
[research](../../design/research/GAME-AI-2026-12-09.md)

Every work package is parked until the owner approves the design. It then goes through independent design review
before WP1. Each visible work package ends in the running scene on native Mac and hardware Chrome.

## Open for the user

- Assumption: motion matching and learned animation wait for a game that brings dense captured motion. Buying or capturing that motion is the owner's decision.
- Assumption: from this module's first work package, the skeletal cook, products and skinned draw that FAUNA WP1 delivered are this module's to extend. FAUNA keeps the forest's wildlife.
- Assumption: a game chooses what a character plays in Rust through the SDK. The engine ships no animation graph editor or state-machine asset.

## WP1 A walking animal speeds up, slows, turns and stops in the clearing without its feet sliding, on the Mac and in Chrome

It starts after FAUNA WP2, which works in the same cook and sampling code and whose deer shows what stride matching
and a held hoof must do. `examples/clearing` has the fixture animal, its generator, its pose driver and
`check_footing.py`. The fixture needs a faster gait and a turn on the spot, made by its generator. The pose driver's
travel and leg code is what this work package replaces with the engine's locomotion set, so the clearing ends with
less code than it started with. The ground layer is WP2, so the clearing's floor stays flat here.

## WP2 Hooves and feet meet slopes, steps and banks, the body pitches with the hill, and a head follows what it watches

## WP3 Two thousand animals animate in view at once, and the far ones cost the CPU nothing

## WP4 Each device skins the way that measured fastest for it

## WP5 A bird flaps, glides and banks from the way it is flying

## WP6 A character with dense captured motion moves by motion matching

Parked beyond the owner's approval of the design: it waits for a game that brings the motion data.
