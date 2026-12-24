# Building in Thrum

What proves a feature here, how capture works, and which claims need which evidence.

## A feature is proven in a scene

A feature is proven when a scene uses it the way a game will: through the public interface a game has, with shipped
content and settings, beside the neighbours that normally run (sky, clouds, water, shadows), and under the scene's own
controls. Use an SDK game or template where the SDK reaches the feature, and `examples/v1-game` or a kit scene where it
does not yet. It is then captured running and watched in motion. A solver test, a geometry inspector or an offline high-sample render is a diagnostic: useful for
finding a cause, but it proves nothing about the product.

- **The first visual checkpoint shows the interaction itself.** If the feature is a wake behind a boat, it shows a boat
  making a wake, not a plot of the wave field.
- **If no scene can host the feature yet, making one is part of the work.** Add it through public APIs, with simple
  labelled stand-ins for neighbours that don't exist.
- **Drive behaviour with its real inputs.** A wake follows the boat's speed; a cloud's shade follows the cloud. A
  constant tuned by eye is fine when it holds across the feature's range and the commit says what changed.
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
- **Reference pictures:** run `./dev pictures` after a rendering change. Look at what moved, and accept a change you meant
  in the same landing with `./dev pictures --accept`.
- **Status:** the capability's one-line row in `docs/design/maturity.json`, with implementation, correctness,
  visuals and device kept apart and a pointer to what proved them. A check passing moves none of
  them. Edit the row in place only when the landing changes what it says; figures and captures go in the evidence
  ([the five rules](../../../../docs/design/MATURITY.md#what-a-landing-writes)).
- **Evidence:** the commit message says what was run and what it showed. Keep a clip or a few stills in
  `.orchestrate/evidence/<MODULE>/` when a picture is the proof. Bulk output follows `docs/ASSET-LIFECYCLE.md`.

Report the result, what was verified with its evidence, the measured cost, and what remains unqualified or failed.
A path that couldn't be run, such as a fallback, a device or a resource-loss case, stays unqualified rather than
passing quietly.

## Leaving the machine

Run `cargo clean` in your worktree when work stops, because builders stall when the disk falls below about 16 GiB.
Remove the worktree once its commit is on `origin/main`.
