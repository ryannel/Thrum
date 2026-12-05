# Next game after V1: a high-speed anti-gravity racer

The owner set this on 4 December 2026, after the swarm game proved that the engine works ("We've proved what we
wanted to from creating the swarm game. The game engine works."). The next game is an original racer in the
genre of the late-1990s pod-racing games: low-flying craft racing at extreme speed through spectacular landscapes.
Building starts once V1 exits. It is planned beforehand, so that builders can start straight away. On 5 December 2026 the owner put the [forest valley showcase](NEXT-GOAL-FOREST-SHOWCASE.md) ahead of it; the racer waits until the showcase is delivered.

## What the owner asked for
- **High-speed racing, guided on the track.** The track holds the racer to its course, so the player can go really
  fast without constantly fighting the walls. Steering, boosting and line choice matter. Constant wall-scraping does not.
- **Choose and customise your racer.** Pick a craft, then choose its parts, boosts and abilities.
- **Stages with rewards.** A series of stages whose rewards let the player alter and upgrade their racer.
- **Damage.** Racers take damage from collisions, hazards and rivals, and damage affects how they perform.
- **Local split screen with Xbox controllers.** Two players race side by side on one machine, each with an Xbox
  controller.
- **A fun, designed game.** Unlike the swarm game, the bar includes game design and feel. The design is reviewed
  before building starts, and playtests judge whether the game is fun as well as whether it runs well.
- **The showcase centrepiece.** The racer is Thrum's main visual demo. It races through Thrum's sky, atmosphere,
  sunsets and terrain, and brings forward the visual modules held until last (clouds, water, rivers, puddles).

It's an original game, with its own name, craft, characters, tracks and art. It borrows nothing from any existing
franchise.

## Defaults until the owner says otherwise
These fill gaps the owner didn't specify. A planner may change any of them with reasons, and lists the changes for
the owner.
- It is built like the swarm game: in its own repository, as an outside SDK user that depends on Thrum's public API
  only. Engine gaps go to that repository's `ENGINE-FEEDBACK.md` and become Thrum plan tasks.
- It targets V1's targets: Mac (native) and Chrome. It plays full screen with two players, split screen, at the
  display's refresh rate, and the owner judges how smooth it is.
- Each player can also play against AI rivals, so the game works with one controller.
- There is no online play. MATCH-HOSTING stays held.
- Once V1 exits, the held visual modules are released in the order the racer's tracks need them.

## Engine capabilities it is expected to need
These are expectations for the planner to verify, not a design:
- gamepad input on the Mac and in Chrome;
- several viewports and cameras in one frame, at split-screen cost;
- streaming terrain and scenery at racing speed;
- craft movement constrained to a track, with collisions and damage;
- speed effects such as motion blur and camera shake;
- audio for engines and impacts.

## How it is planned
Before V1 exits, a planner adds the engine work the racer needs to Thrum's module plan, ordered to start after V1. The
game's own vision, design and plan are written in its repository, with a design review before building starts.
