### A picture

Milliseconds of the graphics chip for one picture at 1920 by 1080, with everything on. At 8.3 the screen gets 120 a second, and at 16.7 it gets 60.

| Scene | On the Mac | In Chrome | Measured |
|---|---|---|---|
| A yard by day | 8.9 | 7.1 | 25 December 2026 |
| A street with twelve lamps | 12.1 | 9.1 | 25 December 2026 |
| A room with four lamps | 13.5 | 11.0 | 25 December 2026 |

On the whole of that Mac's own screen a new 3D game takes 13 to 20 ms, so it settles at an even 60. A game that can't keep up gives way in small steps and holds its rate.

### A change

From saving a file to seeing it, as the middle of many tries.

| What you change | You see it after | Measured |
|---|---|---|
| A rule of the game | 0.5 s | 24 December 2026 |
| A colour or a light | 0.1 s | 24 December 2026 |
| A rule, in Chrome | 2 to 6 s | 24 December 2026 |
| Nothing: a new game's first picture | 1.7 s | 24 December 2026 |
| Nothing: the first game on a Mac, which builds the engine | 3 to 5 minutes | 24 December 2026 |

### A crowd

People who find their way through a town and notice one another, for one tick of the rules.

| How many | On the Mac | In Chrome | Measured |
|---|---|---|---|
| 200 | 0.4 ms | 0.5 ms | 24 December 2026 |
| 2,000 | 3 ms | 4 ms | 24 December 2026 |
| 10,000 | 15 ms | 20 ms | 24 December 2026 |

The scripts that measured these are in the repository, under `scripts/`.
