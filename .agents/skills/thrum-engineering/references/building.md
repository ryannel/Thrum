# Building in Thrum

What a Thrum builder needs that the orchestrate builder skill and `ORCHESTRATE.md` don't say: what proves a work
package here, how capture works, and which claims need which evidence. Merging, proof on main, locks and timings
under load are in `ORCHESTRATE.md`.

## A work package is proven in the game

A work package is proven when the engine's test game, `examples/v1-game`, uses the module the way a game will: in
its own scene, through the module's public interface, with shipped content and settings, beside the neighbours that
normally run (sky, clouds, water, shadows), and under the game's own controls. It is then captured running and
watched in motion. A solver test, a geometry inspector or an offline high-sample render is a diagnostic: useful for
finding a cause, but it proves nothing about the product.

- **The first visual checkpoint shows the interaction itself.** If the work package promises a wake behind a boat,
  it shows a boat making a wake, not a plot of the wave field.
- **If the game can't host the work package yet, making it able to is part of the work.** Add the scene through
  public APIs, with simple labelled stand-ins for neighbours that don't exist. A change that would alter another
  module's design goes to the lead.
- **Drive behaviour with its real inputs.** A wake follows the boat's speed; a cloud's shade follows the cloud. A
  constant tuned by eye is fine when it holds across the work package's range and the evidence says what changed.
- **Faults hide at the joins** between representations, bands and levels of detail, so look there.
- **Rebuild before reusing evidence.** When a source or recipe changes, rebuild the affected products and recheck the
  loaded result before carrying evidence forward.

## Capture

Engine capture renders the running game's frames through the shipped renderer, off-screen, at the shipped
simulation rate and settings. It needs no display and no Screen Recording grant, so it is how motion is watched.
The runbook is `docs/CAPTURE.md`, and the modes each target supports are in `ORCHESTRATE.md`. Keep the encoded
clip, the per-frame GPU timings and a few cited stills, and delete raw frames once they are encoded. Capture once,
after your last merge: a capture from before a rebase shows a different build from the one under review.

Presentation (cadence and latency on the real display) is a separate measurement in a real window, needed only by
items about pacing.

## Which claim needs which evidence

- **Timing:** `benches/` (divan, `=0.1.21`) with a stored baseline.
- **Allocation:** a counting-allocator test, such as `examples/v1-game/tests/frame_alloc.rs`.
- **Parsers of untrusted bytes** (wire input, a remote product store): a fuzz target. None exists yet, so the first
  sets the pattern.
- **Devices, frame time and visuals:** only runs on the targets in `ORCHESTRATE.md` (this M3 Max, Chrome and the
  iPhone simulator). The simulator shows function, never speed. A Mac standing in for an iPhone is labelled
  `proxy:iphone`.
- **Exact images:** a shader change you mean to make refreshes its references in the same landing, following
  `CONTRIBUTING.md`.
- **Status:** the capability's one-line row in `docs/design/maturity.json`, with implementation, correctness,
  visuals and device kept apart and a pointer to the work packages that prove them. A check passing moves none of
  them. Edit the row in place only when the landing changes what it says; figures and captures go in the evidence
  ([the five rules](../../../../docs/design/MATURITY.md#what-a-landing-writes)).
- **Evidence:** at most one page per work package, linked from its items. A fix round adds what the fix changed,
  not a second full set. Bulk output follows `docs/ASSET-LIFECYCLE.md`.

Report the result, what was verified with its evidence, the measured cost, and what remains unqualified or failed.
A path that couldn't be run, such as a fallback, a device or a resource-loss case, stays unqualified rather than
passing quietly.

## Leaving the machine

Run `cargo clean` in your worktree when work stops, because builders stall when the disk falls below about 16 GiB.
Remove the worktree once its commit is on `origin/main`.
