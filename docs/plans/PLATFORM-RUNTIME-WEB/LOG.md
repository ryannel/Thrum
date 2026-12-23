# PLATFORM-RUNTIME-WEB log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/PLATFORM-RUNTIME-WEB/LOG.md`).

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  WP5, the page the first release's scenes open in, is new: the draft's fourth unplanned job. It publishes nothing.

- 2026-12-22 Planner: the design review asked for changes, 3 Must Fix, all in WP5. [Design](DESIGN.md#the-release-page-wp5) and WP5.1 to WP5.4 rewritten.
  - 1: the page's logic is a small script loaded before the Wasm, and the size list is written with the folder.
  - 2: one typed control holds the qualities. The scene's description names it and the recommended choice.
  - 3: one command makes a static release folder whose store is read once. SDK games are out of WP5.
  - All seven suggestions taken. [Detail](../../../.orchestrate/evidence/PLATFORM-RUNTIME-WEB/design-revision-2026-12-22.md).

- 2026-12-22 Planner: the second design review asked for changes, 1 Must Fix, in WP5: River Bend couldn't open in the page as designed.
  - **How it opens.** The page also takes a scene's own `create_game_scene`, as the developer's page does. [The design](DESIGN.md#how-a-scene-opens)
    says what that entry receives, what its page object answers and what River Bend changes.
  - **Files after the first picture.** The size list keeps start files apart from later ones. Progress counts only the first, the page states
    both, and a file that fails after the first picture ends nothing.
  - **Proof.** WP5.1, WP5.2 and WP5.4 cover both. WP5.4 opens a test scene that starts the way River Bend does. WP5.3 is unchanged.
  - All four suggestions taken: a place for a scene's own words, how launch parameters reach the scene, the page's files built into the command, and
    the glossary's *quality preset*. The north star's list for River Bend links to its changes.

- 2026-12-23 Builder, WP5: the release page, `thrum-cook release-folder` and a test scene. [The guide](../../RELEASE-PAGE.md) is for a scene's owner. The
  choices and new calls are in `.orchestrate/evidence/PLATFORM-RUNTIME-WEB/WP5/builder-notes.md`, beside the evidence.
  - **Verified in Chrome.** The poster and progress stay until the GPU has finished the first frame with content.
  - **A cost for `WATERS`.** Switching the water's preset held the picture still for 8 to 10 s in early takes and 0.2 to 0.7 s in later ones. Probably
    pipelines compiling before the system has cached them, not traced. The Mac prepares a preset beside the running one, and Chrome doesn't.
  - **Seen, not changed.** The SDK's `ExportedStore` (`crates/thrum/src/game/play/web.rs`) could use `web::read_exported_store`.
- 2026-12-23 Builder, WP5 after its first review: the page now says a quality is changing before it asks the scene, and that it has changed once the GPU
  has finished pictures made with it. `scripts/record_release_page.mjs` records loads and quality changes with shaders the Mac has never compiled.
  - **Traced.** The water makes about ten pipelines in the first three frames of a change, and the GPU finished those frames 8 s later, which stops the
    page as well. Removing that wait is still for `WATERS`: Chrome needs its pipelines made beside the running ones.
  - **The poster too.** On a first visit the picture froze for 2 to 5 s just after the poster lifted, because the GPU finishes some pipelines only when they are
    first drawn with. The poster now stays until a picture made ten callbacks after the first is finished.
  - **Also changed.** A folder with a file its owner added is refused, not replaced. A reload during the download keeps the visitor's address. The
    browser check fails on a fetched file that the size list doesn't name.
