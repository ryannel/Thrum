# BENCHMARKS log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/BENCHMARKS/LOG.md`).

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  WP9 (the review's item 19, paired timing) comes first and WP10 (the draft's first unplanned job) second, both ahead of WP2.
  WP10 is the one quiet sitting this design allows. No other work package or item changed.
- 2026-12-22 Revised WP9 and WP10 for [design review 6](../../../.orchestrate/evidence/BENCHMARKS/design-review.md). WP1 to WP3 are unchanged.
  - Must Fix 1 (what a run can resolve): the design, WP9.1 and the glossary now name one statistic, the 95% interval of the median paired difference. What a run can resolve is the far end of that interval for a version against itself. WP9.2 must tell added work of 0.8 to 1.2 ms from it in both orders. Tried on the lab's archives, the rule gives the lab's own conclusions, and WP9.1 keeps those tables as a test.
  - Must Fix 2 (two builds on the GPU): there is now only the two-program way, and two settings are one program launched twice. WP9.2 proves it on Metal with separately built programs on the river and forest walks and both recipes. WP9.3 delivers the forest walk, valley route, exit route and river walk by name, which `CULLING`, `COOKED-DRAW`, `LIGHTING` and `V1-FRAME-COST` wait for.
  - Must Fix 3 (draw counts): a different number of frames, or a frame at another pose or size, is refused. Draw calls are reported and never refused.
  - Must Fix 4 (River Bend): WP10 measures a scratch copy of its program, built on a `main` revision that holds `CULLING` WP6 and `COOKED-DRAW` WP14, with the exchange and six switches added. The check refuses an older engine. WP10 waits for no work in the valley project.
  - Split off from WP9: comparing two settings inside one program, and trying the exchange from a game outside this repository, which WP10 now does first.
  - Suggestions taken: 1 (the report's contents and two rows in "Provided"), 3 (a scene slow only in Chrome), 4 (WP2.3 and WP3.3 read `open` again; WP1's builder had set them by mistake), 5 (the forest walk named), and 2 in part (the record names the page it measured).
- 2026-12-23 Built WP9: `scripts/paired_timing.py`, `thrum-bench`'s `paired` module, the two walk programs and [the page](../../PAIRED-TIMING.md). Evidence and every try are in `.orchestrate/evidence/BENCHMARKS/WP9/README.md`.
  - Verified: on the sixth try all twelve comparisons passed in 25 minutes, at a load of 14 to 53. The added work took 0.98 ms alone and was found as 0.96 to 1.43 ms. Over all six tries 38 verdicts passed, 21 were unjudged and none was wrong. Five tries did not finish all twelve, so a rerun beside heavy GPU work can end unjudged.
  - Verified: work in a compute pass of its own did not lengthen the river's frame (+0.09 ms for 1.0 ms), so the added work is drawn just before tone mapping, where the picture waits for it. A pass that got faster need not make the frame faster.
  - Choices: the proof draws the river at 1280 x 720 and lets two launches share out a walk's frames, to fit 30 minutes. `time` uses 2560 x 1440 and whole walks. The river there resolved 0.40 to 0.72 ms in four minutes, the forest 0.06 to 0.34 ms.
  - Seen, not explained: the river program's memory grew from about 4 GB to 13 GB along the walk, nearly all of it graphics memory, and the exit's stands at 9 to 10 GB. Two river programs then fill most of a 36 GB Mac. Probably true: the swapping this causes is part of the river's noise.
- 2026-12-23 WP9 after its first check on the merged tip, which failed WP9.2 and WP9.3 at a load of 60 to 119:
  - The added work read 1.95 ms alone on a crowded GPU. It is now the calmest 20 of its submissions, and read 0.98 to 0.99 ms in 27 runs beside other work.
  - A river program's command buffer failed at frame 92. `walks` now repeats such a run up to twice and records it, and `prove` counts it as unjudged. Probably true: memory ran short, since two river programs hold 26 GB of this Mac's 36.
  - Verified: the river program's memory is no leak. It stays at 4.2 GB, then gains 8.9 GB of graphics memory in one step and stays there. It does so with every water setting at its lowest too, and the exit walk holds 9 GB. Which pass causes it is not known. It matters to the release scenes, and both walks draw clouds, so `CLOUDS` is the first place to look.
- 2026-12-23 WP9.2 again: at adff3d376 all twelve passed in 26 minutes, and at 928faca54 ten did and two stayed unjudged for want of a minute. `prove` now gives every comparison one short run first and the time left to those still unjudged.
- 2026-12-23 WP9.2, tries 9 and 10, both on a busy Mac:
  - Try 9, the check on the merged tip, passed all six forest comparisons and none on the river. One river run answered "faster" by 5.63 ms (2.18 to 8.88) for a true gap of about 1 ms. The direction was right, but the interval did not hold the truth. That run could resolve only 1.58 ms, so by WP9.2's own words it was unjudged. `prove` now says so for any run that resolves less than the added work, whatever it answered. No verdict of tries 1 to 8 changes.
  - Try 10 held `gpu.alone` and all eight comparisons it reached were unjudged. So keeping other runs off the lock does not make the proof pass.
  - The page now says that the size of a gap is rough when a run resolves a millisecond or worse.
