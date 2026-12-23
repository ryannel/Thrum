# River Bend: the first public demo

[The roadmap](ROADMAP.md) holds the priorities and the order. This page keeps only what the River Bend release is and what
it needs, for the person who works on it. It is one item on the roadmap: it takes the engine as it improves and doesn't
order the engine's work.

## What the release shows

1. **River Bend.** Walk both banks at sunset, change the weather and the hour, and run time-lapse. Deer and hawks appear
   across the river.
2. **Light on a lake.** Move the Sun and the mist, and see why the picture changes.
3. **A boat in the water.** Steer, and see how the hull makes its wake.
4. **A short film of the working loop.** A designer copies a marker from a moment of play and an agent finds the same frame.

It is aimed at Friday 22 January 2027. If River Bend can't hold 30 frames a second in Chrome by 5 January, make the walk
smaller, and if that isn't enough, show the lake and the boat first.

**The look is finished** when two rounds in a row of [the visual battery](../CAPTURE.md#visual-battery), each with two
independent reviewers, find nothing of impact 3 or more in the three scenes, on the Mac and in Chrome, at 60 frames a second
on this Mac and never below 30.

<a id="what-river-bend-needs-to-do"></a>

## What River Bend needs to do

This is a list for the owner and their agent. Thrum changes nothing in `/Users/ryannel/Workspace/valley-showcase`.

1. **Move to the release engine.** It is pinned at `62af44b29`, from mid-December.
2. **Take the new defaults and remove its own corrections:** its tone and grade, its exposure offset, its haze range and any
   ground tint. Each was made for the old defaults and would count twice.
3. **Choose the water and cloud qualities** it ships with, and offer them as named choices.
4. **Bring in the weather, the hour, the time-lapse and the animals.**
5. **Add the paired timing exchange** to its measuring program, so `scripts/paired_timing.py` can compare its frames.
6. **Smooth the close bank.** Its own notes call it too smooth in the texture and too flat underfoot.
7. **Use the release page**, with a film for browsers that can't run it
   ([how a scene opens](PLATFORM-RUNTIME-WEB/DESIGN.md#how-a-scene-opens)).
8. **List the source and licence of everything it ships.**
9. **Join the visual battery,** so the scene that is published is the scene that is tested.
10. **Bring the memory down.** The process held 4.65 GiB in mid-December.

## What waits for the owner

Whether the pages go public, where, and on what terms: see [the roadmap](ROADMAP.md#waiting-for-the-owner).

<a id="where-the-additions-come-from"></a>
<a id="the-40-places"></a>
<a id="decisions-still-open"></a>

The list of 40 places this page held until 23 December 2026, and the review of 22 December that shaped it, are in Git history.
