# AUDIO log

- 2026-11-27 User: approved the Game SDK's design and answered its scope question 3, audio in the first release, with the planner's recommendation: yes, in the small form, behind an engine module (as the lead's task and [the module list](../ARCHITECTURE.md#track-7-the-game-sdk) record it).
- 2026-11-27 Lead, in the task for this plan: "No agent can hear, so items that judge sound wait for the owner's ear; keep those few and clearly marked."
- 2026-11-27 Planned. Design, plan and the items of WP1 and WP2. Five work packages; `GAME-SDK` WP18 waits for WP4.
- 2026-11-27 [Planning probe](../../../.orchestrate/evidence/AUDIO/planning-probe.md): a mixer-shaped loop gave one digest natively, under Node and inside Chrome's audio worklet at every pull size tried; the worklet ran an import-free WebAssembly module with no cross-origin isolation and kept its rate through a 500 ms stall of the page; the Mac's default output unit took 48 kHz stereo float at 512 frames a pull.
- 2026-11-27 Chosen: one software mix on every target, pulled; own outputs (an audio unit on Apple, an audio worklet with its own WebAssembly instance in Chrome) and not `cpal`, whose web backends either mix on the page's thread or need cross-origin isolation; QOA for music, decoded inside the pull; 16-bit samples for sounds; `lewton`, `hound` and `rubato` in the cook only. [The design](DESIGN.md#techniques-and-evidence) has the account of each.
- 2026-11-27 Settled the SDK's open question "which sound formats a `MusicAsset` streams from": either source format, `.wav` or `.ogg`, cooks to the one streamed form.
- 2026-11-28 [Design review 1](../../../.orchestrate/evidence/AUDIO/design-review-1.md) asked for changes, with 11 Must Fix findings. Revised the design, WP1 and WP2; [what changed for each finding](../../../.orchestrate/evidence/AUDIO/design-revision-1.md).
  - Findings 1 to 3, in the design's mechanisms 2, 10 and 12: plays carry an event identity, a tick and the output epoch and end in one outcome (WP1.6, new WP1.11); outputs open silenced with an output tap, and a handle run goes through each device; Chrome's port is bounded by the worklet's answers.
  - Findings 4 to 8, in the items: WP1.3 names which plays start; mechanism 5 is the one emitter policy WP1.4 judges by; mechanism 8 gives the fade's gains and a tail slot, checked in WP2.4; WP1.1(7) holds pitch 0.9 to 1.1; WP2.1(3) holds a resampled tone's image 40 dB down.
  - Findings 9 to 11: WP1.7 claims allocations only and WP1.4(7) watches the release; WP2.3 drops the encoder-error comparison; WP5 and its owner sitting are removed, with `GAME-SDK` WP19 the one acceptance point.
  - Suggestion taken: the plan's assumptions say a track is downloaded whole in Chrome before its first play.
- 2026-11-28 For the planner of WP3 and WP4:
  - WP3 carries the silenced opening and the output tap on the Mac and in the simulator, the handle run on both, the reference script's digest folded from the tap, and a suspend that expires a play caught by it.
  - WP4 carries the same in Chrome, and the bounded port: a track of minutes transferred while plays and listener updates are made each frame, with every play in the tap or given an outcome, the last listener applied, the in-flight high-water marks inside their bounds and no pull skipped. It also carries the engine's guide to sound with the listening room as its runnable example, the maturity ledger's entry with "heard" left unjudged, and the Chrome risks the design numbers 1 and 2.
  - WP4 is the module's last work package, so it also carries a check that the listening room's sounds and music are in `docs/provenance/AUDIO.md` with permissive licences, and an item that deletes whatever of `scripts/audio.py` only a Record used, keeping the build of the mix module. No item carries `human_feedback`.
- 2026-11-28 For the project planner, since this planner changed no other module's file:
  - The module list's interface row for sound output says "until `AUDIO`'s design defines it". It can point at [What AUDIO provides](DESIGN.md#what-audio-provides), and `GAME-SDK` WP18's `depends_on` is `AUDIO:WP4`.
  - `GAME-SDK` WP18 gives each play the event identity and tick of the event behind it, and may read outcomes for `screen.sounds()`. It forwards the app's lifecycle to the output's suspend and resume.
  - `GAME-SDK` WP19's sitting is the one place the owner judges sound. [The design's list of nine](DESIGN.md#what-only-an-ear-can-judge) is the engine's part of what to listen for.
- 2026-11-28 [Design review 2](../../../.orchestrate/evidence/AUDIO/design-review-2.md) asked for changes, with 4 Must Fix findings. It was the second in a row, so the design left by this revision is approved without another review. [What changed for each finding](../../../.orchestrate/evidence/AUDIO/design-revision-2.md).
  - Finding 1, a change part-way through a cross-fade took level out of the music. Mechanism 8 has no tail now: both streams of the fade under way fall across the whole of the new fade, so the squares of the gains sum to 1 throughout. A change while three streams sound waits for the fade to end, and only the last one asked for waits. WP2.4(5) to (7) are rewritten to those gains, with the change made at 1/20 and at 1/2 of the first fade and the summed squares held at every frame. WP2.6 and the performance tripwire render three streams.
  - Finding 2, a cook that encodes the wrong channel passed. New WP2.3(3) compares a cooked stereo track with its source, a different tone in each channel, from a `.wav` and from an `.ogg`.
  - Finding 3, an outcome could not be matched to its play. Mechanism 2 gives every play call a play number, which the call returns and the outcome carries. Outcomes have no promised order. WP1.11(1) to (3) check the numbers, and two plays of one event with different fates.
  - Finding 4, four plays could be admitted and one mixed. WP1.3 is rewritten on a sound of one constant value: every frame holds that value times the number of started plays that cover it, with the frames named for each case.
  - Suggestion taken: the glossary's Emitter entry follows mechanism 5. Outcome names the play number, and Play number is a new proposed name.
- 2026-11-28 For the project planner: `GAME-SDK` WP18 keeps each play's place and volume under the play number its call returns, and reads `screen.sounds()` from the outcomes whose fate is `started`, matched by that number.
- 2026-11-28 WP1 built the 48 kHz buffer, the game-side handle and the import-free mix module from the same
  mix source. Set the initial 64-voice pool to 48 one-shots and 16 emitters, with 256 commands, 512 outcomes,
  256 sounds, a 128-frame ramp, a 1/128 glide step, a 0.75 knee, a 0.25 listener `near` and a 0.125 emitter
  margin. The placed-stereo downmix weights the channels equally and preserves the level of identical channels.
- 2026-11-28 WP1 established reference digest `cf7b0128f410d7db`. The
  [proof record](../../../.orchestrate/evidence/AUDIO/WP1/README.md) gives the Mac buffer, Node and source
  checks. The [module command](../../../crates/thrum-audio/README.md) builds the artifact for the web build step.
- 2026-11-28 WP1 review repair. State retries leave room for emitter changes under continuous control
  writes. Resume reconciles slots with the restored state, and dropping the mix closes its epoch. The mix
  completes outgoing ramps after PCM exhaustion, glides stereo routing, and counts same-sound emitters and
  audible releases. A radius exit can extend beyond the ordinary ramp to respect the glide step after pan.
  Active slot indices preserve summation order without visiting vacant slots on each frame.
- 2026-11-28 All ten automated WP1 item checks and the source audit passed on their specified targets.
  The Mac release suite passed 44 tests, and Node matched the native reference digest at both required pull
  sizes. The [proof record](../../../.orchestrate/evidence/AUDIO/WP1/README.md) includes the full-pool and sparse
  timings. The later output work packages own the device routes.
- 2026-11-28 Second WP1 review repair. Deferred state gets a queue turn during continuous play and stop
  requests. A hold and release preserve the loop phase and use one envelope while voice gain glides wait.
  A settled hold keeps its slot and sample lease outside the per-frame voice list.
  [Mac, Node and source proof](../../../.orchestrate/evidence/AUDIO/WP1/hold-repair/README.md)
  includes all ten automated checks and the held-voice cost under shared load.
- 2026-11-28 WP1 resume repair. A deferred retry with queue space publishes the current desired state before
  enqueueing it. The command revision now describes the same emitter state a resume can restore, including
  when the output stops again before the queue drains. A full queue still returns immediately.
- 2026-11-28 All ten automated WP1 item checks and the source audit passed. The Mac buffer probes reached
  silence when a restored emitter ended, 0.125 when it released, and 0.0625 after a volume change during
  queue pressure. Node matched `cf7b0128f410d7db` at both pull sizes.
  [Target proof, cost and source audit](../../../.orchestrate/evidence/AUDIO/WP1/resume-repair/README.md)
- 2026-11-28 Planned WP3 and WP4 against the approved device interfaces and WP1 reviews. The Mac and Chrome lifecycle runs carry the repeated ended-emitter case through the output tap. WP4 measures transfer bounds in headed Chrome and closes the engine work with the listening room. The owner's listening judgment stays in GAME-SDK WP19.
- 2026-11-28 WP2 added WAV and Ogg Vorbis cooking, portable sound and QOA music products, and a
  music mix with three stream slots. Each slot holds a decoder and loop cursor. The handle publishes
  validated compressed slices as they arrive, and the cooker retains the prior product on a refused edit.
  The cooker uses an adjacent `<stem>.music.json` sidecar with optional `loop_seconds`.
- 2026-11-28 WP2 changed the reference digest from `cf7b0128f410d7db` to `7c8d60131770561f` by
  adding a cooked effect play and loop, a looping track and interrupted cross-fades. The Mac buffer,
  import-free module under Node, cooker, dependency and source checks passed.
  [WP2 target evidence and costs](../../../.orchestrate/evidence/AUDIO/WP2/README.md)

- 2026-11-28 Revised the device work packages after the [WP3 and WP4 design review](../../../.orchestrate/evidence/AUDIO/design-review.md).
  1. WP4.2 sends two overlapping plays through the Chrome handle and port. Four specific source frames distinguish pitch 2, and the two numbered outcomes distinguish a limit of one from an unlimited play.
  2. WP4.5 retains the frame and sample checks and measures delivery during transfer against an equal-duration run with the track already loaded. Underruns or elapsed callback times reveal delays hidden by consecutive frame numbers. The record includes load and a paired repeat when a gap appears.
  3. WP3.2 and WP4.4 reproduce the ended-emitter sequence on Mac and Chrome. The handle submits the competing silent play after pulling restarts and before the first update. Its numbered outcome confirms it started in the resumed epoch. The tap checks both channels from the first resumed frame through the ramp and the following pull.
  4. WP4.4 rejects Chrome worklet setup and checks the caller's typed error, continued updates and the new play's fate. A working opening on the same handle must render the retained loop and music.
  5. WP4.6 and WP4.7 trace the documented Mac and Chrome launches to the audible mode at adapter open. Their automated control runs select silenced mode. The owner judges sound in GAME-SDK WP19.
- 2026-11-28 Final WP3 and WP4 design review, Must Fix 1. Mechanism 12 and WP4.2 now compare the Chrome handle's submitted pitch of 1.0625 and voice limit of 4 with the values the production mix uses for that play number. Rounding the pitch to 1 or reducing the limit to 1 fails its own comparison. WP1.1 and WP1.3 already test interpolation and voice admission in the buffer.
- 2026-11-28 WP2 review repair. The cook reads left-aligned 24-bit PCM in 32-bit containers.
  The Mac, Wasm and iOS shipping guards caught a Mac-only cooker dependency in a scratch manifest.
  Remote publications resolve audio products, and nonfinite fades count the bad value and keep the track playing.
  [WAV proof](../../../.orchestrate/evidence/AUDIO/WP2/wp2.1-review-repair.log) and
  [closure proof](../../../.orchestrate/evidence/AUDIO/WP2/wp2.7-review-repair.log).
- 2026-11-28 WP2 second review repair. The cook uses Hound to decode WAV and Rubato to resample.
  Mono and stereo produce identical cooked PCM for packed and wider containers at each supported
  integer precision. The shipping guard caught the new cooker dependencies in its Mac negative control.
  [Cooker proof](../../../.orchestrate/evidence/AUDIO/WP2/review-2-final-cooker.log) and
  [closure proof](../../../.orchestrate/evidence/AUDIO/WP2/review-2-shipping.log).
- 2026-11-28 WP2 third review repair. The cooker versions the Hound and Rubato recipe for both
  sound and music. On Mac, opening a store from the old resampler published the same product
  hashes as a fresh cook, and reopening it again reused both products.
  [Store upgrade proof](../../../.orchestrate/evidence/AUDIO/WP2/review-3-store.log).
- 2026-11-28 WP3 added the default Apple output unit on Mac, Remote I/O with an Ambient session on iOS,
  and the silenced output tap. The first resumed pull now reconciles the latest emitter and music
  snapshot before applying queued commands. The ended emitter stays silent throughout the resumed ramp.
- 2026-11-28 The Mac and iPhone simulator gave the retained `7c8d60131770561f` reference digest and exact
  game-handle stereo samples. Both held the clock during suspension and resumed the continuous sources
  in the new epoch. The Mac also passed the full-queue ended-emitter case and the device-free loss and
  recovery guard. [WP3 evidence](../../../.orchestrate/evidence/AUDIO/WP3/README.md)
- 2026-11-28 WP3 review repair restored stopped state before admitting the next epoch's commands and
  replaced the scan per retained emitter with fixed-width identity matching. The first Mac pull preserved
  listener and play order. A two-emitter reassignment kept both loop phases.
- 2026-11-28 The iPhone simulator held its pull clock through a UIKit foreground event during an
  interruption and a session reset followed by an interruption begin. The device-free Mac tests now drive
  the output owner's own open, loss service and reopen. Both Apple tap checks retained the reference
  digest and all four automated WP3 checks passed. [Review repair evidence](../../../.orchestrate/evidence/AUDIO/WP3/review-repair.md)
- 2026-11-28 WP3 repaired the restart handoff so a completed stopped write reaches the first resumed pull
  and later commands keep FIFO order. Explicit Apple open now returns a typed error when the device
  remains unavailable. The deterministic race guard, both Apple output taps, the Mac recovery guard,
  and the simulator's media-services loss and reset passed. [Restart and failed-open evidence](../../../.orchestrate/evidence/AUDIO/WP3/resume-review-repair.md)
- 2026-11-28 WP3 uses the revision restored at restart to retire redundant deferred controls and
  emitter commands. Mac resume processes pending route notifications before admitting or retaining pulls.
  [Apple target evidence](../../../.orchestrate/evidence/AUDIO/WP3/route-and-queue-repair.md)
- 2026-11-29 WP4 connected the public handle to the Chrome worklet through a bounded port. Three
  unanswered messages allow a command batch, a data piece and a stop. The selected 32 KiB piece
  size cut post count fourfold from 8 KiB and kept copies below a render quantum in the headed
  trial. The guide and listening room share cooked, provenance-pinned assets across Mac and Chrome.
- 2026-11-29 Headed Chrome retained the buffer digest and continued across a 500 ms page stall.
  The device taps check lifecycle and the listening room on their named targets. One-time cost and
  Apple record drivers moved to the working folder. The build and buffer guards remain in-tree.
  [WP4 evidence](../../../.orchestrate/evidence/AUDIO/WP4/README.md)
- 2026-11-29 WP4 fixed the headed Chrome proof driver. It wakes the display for the run, keeps
  overlapping desktop windows from occluding its tab, waits for the original tab's real visibility
  event on return, and waits for its Chrome process group to exit before removing the profile.
  The port measurement, lifecycle sequence, large transfer and listening room passed again on
  headed Chrome with a minimal shell environment. The transfer and loaded control reported zero
  underruns. [Rerun evidence](../../../.orchestrate/evidence/AUDIO/WP4/README.md)
- 2026-11-29 WP4 review repair. Chrome handles the first trusted press during setup, serves
  queued commands' dependencies before background pieces, and collects terminal play outcomes
  on close. Reopening preserves counters, emitter phases and music cursors and fades. Both
  browser instances use the requested mix configuration.
- 2026-11-29 Headed Chrome passed the first-press, close and reopen, capacity and two-track
  cases. Four ready markers started with only five of the unrelated track's 72 pieces copied.
  The paired transfer and control each added zero underruns. The restored WP3 wrapper ran the
  Mac output, Mac lifecycle and simulator target checks. [Review repair evidence](../../../.orchestrate/evidence/AUDIO/WP4/README.md#first-review-repair)
- 2026-11-29 WP4 review repair. The Chrome holder can opt into visibility forwarding before
  worklet setup. Browser sound products keep a stable version across page sample-slot reuse.
  The worklet releases a retired version after its last sample lease ends and reports surviving
  emitter versions in the close checkpoint. A native mix rebuild retains the emitter voice pool.
- 2026-11-29 Headed Chrome opened the hidden listening room with zero frames, rejected its
  numbered play and started its retained emitter and music on show. The two replacement runs
  checked original and replacement samples in both channels. The native stereo guard matched
  an ordinary stop/start across the rebuild and ramp. [Review repair evidence](../../../.orchestrate/evidence/AUDIO/WP4/README.md#second-review-repair)
- 2026-12-02 User, as the swarm-survival game's session relayed it: "when we miss something we'd expect a mature trend leading game engine to provide then we give that as a requirement to thrum to support."
- 2026-12-02 Planned WP5 from the game's ninth requirement, layered music and sound assets that are cooked and heard changed when saved. Planner's decisions: layers are one stream's, decoded in step from one position, up to four; the handle says each layer's gain with the track; a replaced track is a change to its new data. Cross-fading separate tracks was ruled out because each would start from its first frame. `GAME-SDK` WP18 now waits for WP5 as well as WP4.
- 2026-12-02 WP5's design review asked for changes, with eight Must Fix findings; the entries below say what changed for each. [review](../../../.orchestrate/evidence/AUDIO/design-review-5.md)
- 2026-12-02 Must Fix 1, Chrome could ignore layer gains and a replaced track: mechanism 12 gains the handle run for layers, and WP5.8(3) runs it through Chrome's public handle, with gains that are not all 1, a layer moved to 0.25 and the playing track replaced, each read from the tap.
- 2026-12-02 Must Fix 2, a saved layer was outside the incremental cook: mechanism 13 makes every named recording an input of the track, and WP5.3(4) saves over the second and the fourth recording and compares the published product with a cook from an empty store.
- 2026-12-02 Must Fix 3, a gain said every frame restarted its fade: mechanism 13 judges each layer by its own target, unchanged keeping its move and changed moving from the gain reached. WP5.2(2) says a gain again every 800 frames and WP5.2(3) changes one layer during another's move.
- 2026-12-02 Must Fix 4, Chrome opened again during a replacement lost the old recording: mechanism 13 says what a rebuilt mix keeps for music, each stream's own data, position, stream gain and fade, and each layer's gain, target and frames left. WP5.11, new, closes and reopens Chrome's output part-way through a replacement with a layer moving.
- 2026-12-02 Must Fix 5, a changed list of layers had no gain mapping. Planner's decision, with `GAME-SDK`: the cooked track holds its layers' names, replace takes only data with the same names in the same order, and another list is a typed error with nothing changed; the SDK treats a changed list as a saved catalog. WP5.4(3) refuses an inserted layer, a reorder and a rename, and WP5.3 cooks the names. An assumption is in the plan file.
- 2026-12-02 Must Fix 6, the layered form's reader was unchecked: mechanism 13 extends validation on opening to every layer and to pieces as they are given. WP5.9, new, changes a frame header in each layer, cuts the product at every length and gives the handle a bad piece.
- 2026-12-02 Must Fix 7, WP5.5's counter could not count frees and its size comparison could not be made: the test binary now counts frees itself, with a control, and the loading bound compares two four-layer tracks of different lengths.
- 2026-12-02 Must Fix 8, the real-time tripwire timed three decoders where WP5 admits twelve: WP5.10, new, times a minute with three four-layer tracks, natively and in the mix module, with WP2's collapse rule.
- 2026-12-02 Suggestion taken: WP5.1(2) and the proof table say the 90,000-frame fixture shows the mechanism and the literal minute is `GAME-SDK` WP18's. The design header's link to the WP3 and WP4 review is corrected.
- 2026-12-02 WP5's second design review asked for changes, with one Must Fix finding; this was the last round, so the design as left here is the one built from. [review](../../../.orchestrate/evidence/AUDIO/design-review.md)
- 2026-12-02 Must Fix 1, WP5.4(4) refused the prompt release of a recording no stream held: mechanism 13 and the interface row now say data no stream holds may be released inside the replace call, and data a stream is decoding is kept through every pull that uses it and released in a later call on the handle, never in a pull. WP5.4(4) keeps the 1,000-pull hold for the playing case of (2) only, and for the idle case of (1) asks for a release inside a call on the handle, the replace call or a later one.
- 2026-12-02 Suggestions, both taken. WP5.4(2) says its layers are settled and leaves a replacement during a layer's move to WP5.11, so the two items do not overlap. WP5.1(2) and the proof table say `GAME-SDK` WP18 shows the literal minute in the buffer, as its design says, and not with a game running.
- 2026-12-02 WP5 implemented synchronized layers, independent gain moves and one-second replacement at the
  same track identity. The cooker tracks every named recording as an input. An outgoing stream pins the
  old compressed bytes until it ends, and the game side releases them. Chrome checkpoints the data
  version, position and fade state of every live stream. The glossary records the proposed term “Layer (music)”.
- 2026-12-02 WP5 changed the full reference digest deliberately from `7c8d60131770561f` to
  `348499a9c1faca35` by appending the layered section. The 8,193 earlier frames keep the old digest,
  and the cooker retains the prior single-layer stereo PCM digest `7837daa77243627f` for the
  generated legacy WAV. Mac buffer, cooker, allocator and output tap, Node and headed Chrome proofs
  passed. The full-pool tripwire stayed faster than real time under shared load. No simulator rerun
  or judgement by ear. [WP5 records](../../../.orchestrate/evidence/AUDIO/WP5/README.md)
- 2026-12-02 The merge gate caught a legacy music error-order regression. Check the product's
  declared length before comparing it with the QOA file header, so an inconsistent frame count
  still reports `Length`. The merge failure came from the existing single-layer hostile-product guard.
- 2026-12-02 WP5 review repair. A raced music description retains the last published binding while
  other assets can publish. The Mac cooker guard checked every generation through a valid edit, an
  empty-layer refusal and deletion. The music handle now refuses a full table before reading or
  allocating the offered track, counts each clamped gain and drops a nonfinite request after one
  bad-value count. The Mac allocator and debug assertion guards passed.
  [Review repair receipts](../../../.orchestrate/evidence/AUDIO/WP5/README.md#review-repair)
- 2026-12-13 The lead, for the code review of 12 December (`038917660`): "Plan work packages that fix this module's must-fix findings, placed ahead of its unfinished feature work. Bring in a medium finding only where it shares the fix or the root cause with a must-fix." The owner, as the module list's track 12 quotes: "The owner wants the fixes from the code review planned."
- 2026-12-13 Planned WP6 for AU1-1, the module's one must-fix finding. It was read against main at `a24cb27b9`: no file of `crates/thrum-audio` or `crates/thrum/src/sound` has changed since the review, so it stands as written. All five earlier work packages are Done, so WP6 is the only one open.
- 2026-12-13 Mechanism chosen: the output opens itself from `service` while its owner wants sound, prompted by a default-device listener kept for as long as it is wanted and by a retry interval. The review offered this or a retry in the SDK's loop. The output was chosen because the fault was an interface that asked every owner to retry and gave none a signal to retry on, and because it leaves `GAME-SDK`'s owner unchanged.
- 2026-12-13 Brought in from the medium tier, in part: AU1-3's cause for the missed fault, a stand-in that branched the owner's decisions and signalled after close. WP6 narrows the stand-in to Core Audio's calls. The rest of AU1-3 (the test hooks and `diagnostics` exported from the production crate, and no check on hidden public items) is a different fix and waits for the medium round.
- 2026-12-13 Left for the medium round, as sharing neither fix nor cause with AU1-1: AU1-2 (a panic in a pull unwinds into Core Audio), GAP6-1 (a trap in the audio module leaves Chrome's handle unable to close), AU1-4 (Chrome's port allocates every frame) and GR4-10 (WP5's design was approved by the round limit). Not planned, and why: the same never-retried first opening on the iPhone. The finding is the Mac's, the simulator always has a device, no physical iPhone is run, and a reset of the media services already opens the unit again there, so a fix could not be proved.
- 2026-12-14 WP6 implemented Mac automatic device recovery from `service` with a 0.5 s (500 ms) retry interval (`RETRY_INTERVAL` in `crates/thrum-audio/src/output/apple/mac.rs`). `AppleOutput` now stays wanted from `open` until `close`, keeps its `kAudioHardwarePropertyDefaultOutputDevice` listener registered across failed first opens and device losses, and narrows the device-free stand-in to Core Audio property queries, listener add/remove, and unit open. Updated `output_open` tests on the narrowed stand-in, added `output_found` tests, added `audio-proof -- owner`, and updated `crates/thrum-audio/README.md` and `docs/SOUND.md`. Verified: `output_open` and `output_found` on the stand-in, `audio-proof -- owner` silenced on the Mac's default output (`MacBook Pro Speakers`, `tries=1`, `epoch=0`, bit-for-bit sample match), `thrum-audio` compilation on `aarch64-apple-ios-sim`, and `clippy -D warnings`. Not directly tested: physically unplugging a real Mac audio device (traced in the WP6.4 audit). [WP6 evidence](../../../.orchestrate/evidence/AUDIO/WP6/README.md)
- 2026-12-20 The swarm demo game found that a game's `Music` record with no `loop_from` loops, where the SDK's sound chapter says it plays once. `GAME-SDK` WP105 changes that one default in `thrum-cook`'s read of a game's music file, under [ruling 3 of the demo games' second batch](../ARCHITECTURE.md#the-second-batch-from-all-three-games). The product's format and the mixer already hold a track with no loop point. No item of this module changed.

- 2026-12-20 Owner, via the lead, “Ok fold this all into the orchestrator plan” (track 15, decisions 10–13). S1 → WP7. S2 → WP8. S3 → WP9. S4 → WP10. First checks cover the offline mix.
- 2026-12-20 AUDIO design review, Must Fix 1. WP7 and WP7.1 now check each bus's glide to half gain,
  mute and separate low-pass response against all three contributions with speech ducking. This catches
  mute-only gains and an effects-only filter. WP7.2 also traces the route and gain through Chrome's
  command encoding and decoding.
- 2026-12-20 Planned WP8 and WP9 for track 15 S2 and S3. SIM-3D WP3 supplies the segment hits.
  The caller supplies coverage so an unloaded wall stays unknown. The optional headphone path uses
  forward as well as right to distinguish front from rear. Both packages compare silent pulls and
  leave the audible comparison in the listening room under the existing GAME-SDK WP19 policy.
- 2026-12-20 WP7 added speech routing, three bus gains and filters, and one duck after the music
  cross-fade. Both Mac offline selectors passed on 300ceb112, including the retained digest,
  restart, stopped speech and zero heap activity. Apple and Chrome paths were traced in code.
  No listening or device result is claimed. [WP7 proof](../../../.orchestrate/evidence/AUDIO/WP7/README.md)
- 2026-12-20 WP8 added opt-in room paths to the handle and shared mix. Committed SIM-3D rays
  selected detours of 449 and 947 frames. Silent Mac pulls verified arrival, treble loss, the
  2,496-frame reflection tail, linear transitions, epoch clearing and no heap work in the pull.
  The silenced Mac listening room replayed the crossing. Audible clicks remain for the owner's
  ear. [WP8 proof](../../../.orchestrate/evidence/AUDIO/WP8/README.md)
- 2026-12-21 Planned WP10 for track 15 S4 while WP9 builds unchanged. In the opt-in crowded mix,
  priority ranks ahead of loudness with speech defaulted above effects, unvoiced emitters track
  virtual loop phase by elapsed mix frames and pitch without pull work, and cooked layered music
  streams from a fixed-capacity block queue with starvation and WP6 stand-in recovery. Audible
  speech clarity stays in the Mac listening room under GAME-SDK WP19.
- 2026-12-21 WP9 added optional short-HRTF headphone spatialisation (4 taps/ear, 32-frame history)
  and radial Doppler motion on one selected listener. Silent Mac pulls verified direction,
  half-turn symmetry, distance attenuation, Doppler pitch, teleports, stereo fallback, retained
  digest `348499a9c1faca35`, split-pull continuity, epoch clear, zero pull heap activity, and the
  import-free Wasm build. Perceived placement remains for the owner's ear.
  [WP9 proof](../../../.orchestrate/evidence/AUDIO/WP9/README.md)
- 2026-12-21 WP10 added opt-in crowded-mix priority, virtual-voice loop phase continuity with zero
  pull work on unvoiced emitters, and bounded-block progressive streaming for cooked QOA tracks
  (native, Chrome handle/wire/port, Mac listening room and `docs/SOUND.md`). Silent Mac pulls,
  WP6 stand-in recovery, Wasm digest `348499a9c1faca35` and zero pull heap activity passed; fix
  round repaired Chrome close/reopen progressive checkpoint restore (in-stretch seek, lazy loop
  seek, bounded unconsumed-block retention across worklets) and verified 160,000 frames bit-exact
  under Node. [WP10 proof](../../../.orchestrate/evidence/AUDIO/WP10/README.md)
- 2026-12-23 River Gun asked for treble lost with distance and an outdoor echo. Both are engine work by what Unreal, Unity and Godot give a game. New: WP11, a
  [heading](DESIGN.md#far-sounds-outdoors-wp11-a-heading) for after the first release, with its choices recorded. The sound files it also asked for are the owner's choice, in [the module list](../ARCHITECTURE.md#the-fourth-batch-from-river-gun).
