# PLAY-REVIEW plan

Turns an agent tried are kept, a designer points into one with a line of text, and the two compare
playable alternatives.
[Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) ·
[the brief](../../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md), whose label each work package below carries

Before any work package, read [Mechanisms](DESIGN.md#mechanisms), the "Not built" list of [the scope](DESIGN.md#purpose-and-scope)
and [ruling 4 of track 15](../ARCHITECTURE.md#seam-rulings-for-track-15).

## Open for the user

- Assumption: takes are kept in the project's folder, where Git ignores them, under a storage budget the project sets. WP1 chooses the template's default from the measured size of the starter's turn.
- Assumption: a marker names a moment in a kept take. A marker for a take that has expired says so and resolves to nothing else.
- Assumption: the designer talks to their agent in whatever chat they already use. Thrum stores no message.

## WP1 A turn an agent tried is kept: closed and reopened, refused if altered, and pinned turns outlive the storage budget

Brief label R1. WP1.1 uses a CPU fixture with events and requested readings. WP1.2 uses
[the book's turn](../../sdk/agent.md#repeat-a-turn-from-the-same-tick) unchanged. Its first plan requests
no reading. The experiment is in `tools/thrum-cli/src/mcp/experiment.rs` and its folder, with pins in
`recorded.rs`. `crates/thrum-build-id` gives the build's identity and `CONTENT-LOOP` WP6 the drawn content's.
Commands are added in `tools/thrum-cli/src/review/` through `GAME-SDK` WP119's table.

## WP2 A designer copies a short marker for a moment of play, and any agent with the project finds the same frame from another session

Brief label R2. The tools page is `tools/thrum-cli/src/tools_page.rs`, edited additively under ruling 4. `T2-CAPTURE`'s records give the capture session, the submission and the time record that a marker resolves to.

## WP3 A designer plays, pauses, scrubs and compares a recorded turn in the browser, and copies a marker from it

Brief label R3. `PLAYTEST` owns `examples/helm-course` (which declares `default = []` and only `helm-course-worker` until `PLAYTEST` WP3 lands), so leave `examples/helm-course` untouched in the repository and stage an isolated scratch copy from its verbatim `src/rules.rs` and `src/course.rs` with `default = ["play"]`, a `src/main.rs` runner and a 2D course screen outside `src/rules.rs` (`Camera2d` and `Draw2d`) so `rules_module!(crate::rules)` keeps its exact digest. `crates/thrum` (`GAME-SDK`) already reports 2D camera parameters (`view.centre` and `view.pixels_per_unit`) on pictured submissions through `frame_costs` (`gpu: false`), Mac `fixed` and `realtime` taps through `--thrum-fixed` and `--thrum-realtime` (`crates/thrum/src/game/play/mac/capture.rs`), and Chrome submitted capture through `window.thrum.capture()`, `poll()` and `endCapture()` (`crates/thrum/src/game/play/web.rs`); leave `crates/thrum` and shared CLI dispatch untouched, register CLI and MCP additions only in `tools/thrum-cli/src/review/` (keeping `docs/sdk` or `docs/sdk/reference-only.toml` and `scripts/sdk_book.py write` current for `scripts/test_sdk_guides.py`), and extend `tools/thrum-cli/src/tools_page.rs` and `tools/thrum-cli/support/tools.{html,js,css}` additively under ruling 4 while preserving `thrum tools`'s no-running-game refusal, `Content-Security-Policy: default-src 'self'` (serve review images and sequence downloads from the loopback origin), and `Cargo.lock` (`--locked --offline`, no new external crate).

## WP4 Three steering variants are saved, replayed under their own rules and rerun on the same inputs, and yesterday's playable version comes back without touching source

Brief label R4. After `PLAY-REVIEW` WP3, `GAME-SDK` WP30, `GAME-SDK` WP90.

## WP5 A playtest is handed over as a local link and a clean export that both start without a checkout

Brief label R6. After `PLAY-REVIEW` WP3, `GAME-SDK` WP27.

## WP6 A balance report links its numbers to the median run, a failure and an outlier, each playable

Brief label P9. After `PLAYTEST` WP3, `PLAY-REVIEW` WP4.

## WP7 Dynamic, baked and hybrid takes of one scene are compared, and a marker names the lighting it was drawn with

Brief label I12. After `LIGHTING` WP12, `LIGHT-BAKING` WP6, `PLAY-REVIEW` WP3.

## WP8 A designer flies a free camera through a recorded 3D moment and asks what a pixel is

Brief label R5. After `PLAY-REVIEW` WP3, `GAME-SDK` WP62, `GAME-SDK` WP94, `GAME-SDK` WP95, `GAME-SDK` WP96.
