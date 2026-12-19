# Dead tools: scripts, benches and records that nothing runs or reads leave the tree

20 November 2026. [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-6-the-cleanup-of-20-november) ·
[exact baselines](../ARCHITECTURE.md#exact-baselines) · [REPO-RULES](../REPO-RULES/DESIGN.md), whose rule engine and
evidence store this module uses · [the compact maturity ledger](#the-compact-maturity-ledger-wp7), added 19
December 2026

The findings this module answers are cited by id, such as P1-01. They are in the cleanup review of 20 November,
which is kept in the main checkout at `/Users/ryannel/Workspace/thrum/tmp/cleanup-2026-11-20/`: `REPORT.md` ranks
them, `results.json` holds each finding with its verifier's note, and `findings/` and `verified/` hold the
write-ups, with every file list in full. Where a verifier corrected a finding, the verifier is right.

## The request

The owner, 20 November 2026: "We want to do a code cleanup and consolidation for Thrum." The lead's task for the
plan: make Thrum cheaper to change, with "no tools, records or code that nothing uses", and without changing
"what the engine draws, simulates or sends". The owner's decisions of the same day, as the lead gave them: all
nine benches that nothing runs are deleted, and provenance records are tracked in Git, in place before `CLOUDS` WP6
copies its first library.

## Purpose and who it is for

About 13,000 lines of scripts, benches and tool code have no caller, and 373 of the 406 files tracked under
`docs/evidence` are read by nothing. Each one costs something on every change: Clippy compiles the benches and a
dead binary on every check, a rename has to carry files nobody runs, and an agent landing cold reads a tool as
if it were in use and copies its shape. This module's users are builders and planners. Nothing a player sees
changes, and no tool that something runs changes what it does.

## Mechanisms

**1. One test for "nothing runs it".** A script, bench, command or test tool is dead when none of these names
it: a `./dev` command, a CI workflow, an open item's check, a script or test that is itself kept, or a tracked
document that tells a reader to run it. A name that only a Done item uses does not keep a tool alive, because
[a Done item's check is its record](../../../ORCHESTRATE.md#targets). The test is run with `git grep` for the
tool's name over the whole tree, on the commit the builder starts from, since main moves.

**2. A dead tool is deleted, and Git is the archive.** It is not moved to a folder of old tools, which
[REPO-RULES](../REPO-RULES/DESIGN.md) WP4.1 would otherwise do. A design or research note that describes a
deleted tool keeps its text and gains one line naming the last commit that held the code; its links to the
deleted files go, because the link check refuses a link to a missing file. A row of
[the maturity ledger](../../design/maturity.json) that describes a deleted tool says it is retired and names that
commit, and claims nothing as present. From WP7 such a row is deleted, as
[mechanism 14](#mechanisms-of-the-compact-ledger) says.

**3. Script deletions land once, and the pinned comparison files are never touched.** `scripts/` is a covered
path of the exact baselines, so each landing there asks the main-branch check `exact-images` for a run. WP1 deletes
every dead script in one landing. The registry pins seven comparison files by content, and no work package edits
one: `exact_baselines.py`, `exact_baselines_native.py`, `apple_tile_m0.py`, `apple_tile_m1.py`,
`apple_tile_m2.py`, `compare_v1_pixels.py` and `apple_tile_m1_compare_browser.py`. A script one of them imports,
directly or through another script, is not pinned and may be edited, but it keeps its name and everything the
pinned files use from it. Imported directly: `run_v1_showcase.py`, `t2_writer_probe.py`, `capture_spool.py`,
`capture_v1_runtime.py`, `capture_result.py` and `repo_check.py`. Imported through `repo_check.py`:
`evidence_store.py` and `shape_rules.py`, and through that `shape_matchers.py`. WP6, WP3 and WP4 edit four of these,
in the lines their rows name.

What WP1 deletes, each the owner's call where the plan says so:

| What | Finding | Size |
|---|---|---|
| The headless release-trust toolchain, written 1 to 3 November to prepare and verify a sealed release build for an example since deleted, run by nothing, compiled by every check. Fifteen scripts: `prepare_headless_cargo_home`, `prepare_macos_tool_root_clone`, `inventory_headless_tool_roots`, `run_bounded_native_build`, `qualify_held_macos_native_ab`, `release_cargo_selection`, the three `hold_macos_*` and the six `verify_*`. Their thirteen `test_*` suites, and the binary `tools/xtask/src/bin/rustc_receipt.rs` | P1-01, P2-01, L5-01 | 8,500 lines |
| Thirteen one-shot work package proof scripts and `creator_profile_probe.rs`, each written for one work package of `APPLE-TILE`, `APPLE-PRESENTATION`, `COOKED-DRAW`, `CREATOR` or `TRANSPORT`. WP1.2's check lists them | P1-03 | 1,650 lines |
| Three files that only one of those scripts, `reconstruction_motion.py`, runs: `capture_mac_m2_ungranted.py`, `mac_m2_capture_launcher.swift` and `review_v1_playback.mjs`. Deleting their one caller leaves them dead, and the rule `script-caller` of mechanism 8 would count them | P1-02 and L5-02, in their verifiers' notes | 210 lines |
| `culling_campaign.py` and its suite. `CULLING` is Done and its plan says no loaded campaign repeats | G2-05 | 350 lines with WP4's half |

**4. The check finds script suites itself.** Today `./dev check` runs 8 of 29 `scripts/test_*.py` suites from a
hand-kept list, and the suites of the shape rules the check enforces run nowhere. After the dead suites are
gone, the check discovers every `scripts/test_*.py`, and every `scripts/test_*.mjs` where node is installed.
Three kinds of suite are excluded by name, each with its reason in the check:

- A suite the check cannot run.
- A suite that fails on the commit WP1 starts from. It is listed with its failure and the module that owns its
  script, and is not changed here. `test_mac_m2_presented` is one: it ended with six errors when the planner ran
  it on 20 November.
- A suite of a script the cleanup review found dead and this module leaves for a second landing. Those are the
  three suites of `PLATFORM-RUNTIME-MAC`'s finished qualification scripts (`test_mac_m2_presented`,
  `test_mac_m3_commission` and `test_qualify_macos_display`; findings P1-02, P2-04 and L5-03, whose verifiers
  disagree on whether the scripts are still wanted). The check does not start running tests of code that may be
  deleted next.

A suite that takes over about a minute would be excluded too, with its measured time, and would join the
main-tier list of [GATE-TIME](../GATE-TIME/DESIGN.md#mechanisms). None does: every suite the check will newly
find took 5 seconds or less when the planner ran them. The time the new suites add is recorded.

**5. A bench is kept when something runs it.** Nine benches are named by no script, command or check, and
Clippy compiles them on every check: seven in `thrum-render` and `field_culling` and `material_reload` in the
game (L5-05). All nine go, by the owner's decision, and `thrum-render` drops the bench harness dependency only
they used. `./dev baseline-inventory` ran the fixed budgets of gate G0, which closed on 5 November; it goes with
the two benches only it ran, `g2r` and `frame` (L5-15, G2-03). The frame bench's two timing rows could build
without the command, but nothing else runs them, so the bench goes whole. Four benches stay, each run by a
script that is kept. Three more benches that the review did not look at also stay for now, as
[Not built here](#not-built-here) says, so seven benches are left in all:

| Bench | Run by |
|---|---|
| The game's `valley_culling` | `scripts/culling_cost.py` and `scripts/render2d.py` |
| The game's `cooked_edit` and the cooker's `edit_to_visible` | `scripts/check_g5_tripwires.sh` |
| `link-proof`'s `allocations` | `scripts/transport_link.py` |

**6. Evidence has three homes, a provenance record has a fourth, and `docs/evidence` is none of them.** The
merge refuses a new or changed file under `docs/evidence`, yet scripts, benches and tests still write and read
there.

- A **record of a run** is written to the working folder, `.orchestrate/evidence/<MODULE>/`, which every
  worktree shares and Git does not hold. Every cost script and tripwire bench writes there by default.
- **Test data**, which a check reads, is tracked in `tests/fixtures/<module>/` or beside the crate's tests, and
  moves there with the bytes it had. That covers the `RENDER-2D` cost receipts, the atmosphere's aerial volumes,
  `WATERS`' first-frame and island cost records, which later cost checks compare with, and the reference files
  the river, cloud-model and 2D conformance tests read.
- The **list of what left the tree** is one manifest under `.config/`, where today there are two with one schema,
  one of them inside the frozen folder beside a generated ignore file of 1,100 lines. `evidence_store.py`
  keeps its commands and reports the same entries.
- A **provenance record** lists each file a module copied or translated from elsewhere, with its source and its
  licence. A person has to read it to publish the code, so it is not evidence, and a clone has to get it, so it
  is tracked: `docs/provenance/<MODULE>.md`, beside the record of the 1 November import that Git already holds
  there. The merge accepts it, because its guard covers only the two evidence folders. Five modules have one
  today, in the working folder only: `SEA`, `WATERS`, `CLOUDS`, `PUDDLES` and `RIVERS` (L8-08). Each says nothing
  has been copied yet. WP5 tracks them, and `CLOUDS` WP6, the first work package that copies a library, waits for it.

The 373 unread records are deleted in one commit that only deletes. Each has a copy in the working folder. For
some the copy differs from the bytes Git holds, because a later run rewrote it or its links were rewritten when
evidence moved: the review counted 14 such files among the 373. Before the deletion, the committed bytes of every
file whose working copy differs are saved to the working folder under a second name, measured on the commit the
builder starts from. The rule `evidence-path` of mechanism 8 then holds the shape: no source file under `crates`,
`examples`, `scripts` or `tools` names a path under `docs/evidence`, except the evidence store's own code that
restores history. Data files are not source, so the exact-image fixtures that record old paths are untouched.

**7. Test tools nothing arms go with their plumbing.** The culling route test carries a TCP timing coordinator
that only an environment variable nothing sets can arm, and a campaign mode that only `culling_campaign.py`
drove (G2-05). Both go. The exact, timing and exit-arm modes stay, because `./dev check` and the cost scripts
run them.

**8. Each shape this module removes is frozen first, then counted down.** Scripts under `scripts/` went from 94
files to 185 in a week, and shader text edits in engine code from 7 to 24, while the plan waited to add each
rule until its cleanup had landed. So WP6, the second work package built, adds four rules through
[REPO-RULES](../REPO-RULES/DESIGN.md)' rule engine, each entered at the count of the commit it lands on. The
engine holds a count that can only fall, so from then on a landing that adds one more fails `./dev check`, and
each later work package here lowers a count as it deletes.

| Rule | What it counts | Who lowers it |
|---|---|---|
| `evidence-path` | A source file under `crates`, `examples`, `scripts` or `tools` that names a path under `docs/evidence`, except the evidence store's code that restores history | WP3 and WP4, to zero |
| `script-caller` | A file under `scripts/` that nothing names: not `dev`, `tools/xtask`, a CI workflow, a `Main-branch check` line, Rust source, a done-when item's check, a tracked document outside the plans folder and `docs/evidence`, nor another script that is itself named. A suite is counted with the script it is named for, and a suite named for no script is not counted | WP1, by its deletions |
| `bench-runner` | A `[[bench]]` target that no script, `./dev` command, CI workflow or tracked document outside the plans folder and `docs/evidence` names | WP2, to the benches left for a second landing |
| `shader-text-edit` | A `.replace(` or `.replacen(` in a non-test Rust file that mentions WGSL. It is coarse on purpose | Nobody in this track: [the design it waits for](../ARCHITECTURE.md#not-planned-in-track-6) is not planned yet |

**`script-caller` is the merge's gate, and it is looser than mechanism 1 on purpose.** Mechanism 1 is the test a
person applies before deleting, and asks what runs a tool today. The rule asks only whether anything names the
script, and takes as naming it two things mechanism 1 does not: a document that merely mentions it, and a
done-when item's check whether its work package is open or Done. Each keeps the count from moving at a time no
builder controls. A count that followed open checks only would rise on the day a work package closed and fail the
next unrelated merge. So the rule refuses a script that nothing names at all, and its message says what to do:
name it from what runs it.

**A proof tool is tracked.** A script that only its own work package's check runs lives under `scripts/`, at the
path its item names. By the owner's rule that
[a file a check reads is test data, not evidence](../../../ORCHESTRATE.md#starting-from-a-clean-clone), it is
not kept in the evidence folder: there no reviewer would read it in the merge, and it could change after the
review without a trace. Its item's check is what names it, so it lands with no extra step. These items name their proof tools:

| Script | Modules whose items name it |
|---|---|
| `game_ui.py`, `game_ui_sim.py` | `GAME-UI` |
| `render2d_sim.py` | `RENDER-2D`, `GAME-UI` |
| `view_volume.py`, `atmosphere_cost.py` | `ATMOSPHERE` |
| `repo_layout.py`, `open_check_names.py` | `REPO-RULES`, `GAME-SPLIT` |

When its work package is Done a proof tool is history. Nothing runs it again, mechanism 1 calls it dead unless
something else has come to run it, and any landing may delete it, as
[ruling 1](../ARCHITECTURE.md#seam-rulings-for-track-6) allows and as WP1 does for the thirteen there are today.
Nothing deletes it on the day its work package closes, so such tools stay until a cleanup landing takes them. That
is the cost of tracking them, and an assumption in [the plan](PLAN.md).

**A deletion must not raise a count.** Deleting a script's last caller, or a bench's, leaves it counted where it
was not, and the engine refuses a count above the lowest it has held. Two things keep a correct deletion from
failing its own check:

- *Records are not callers.* `docs/evidence` and the working folder name scripts and benches as history, and WP3
  deletes 373 such records. Neither rule reads them, so WP3 moves no count.
- *The change that removes a last caller deletes what it orphans, or gives it another caller, in the same
  landing.* That holds for a deleted script, document or Rust file in any module, and for a planner who drops
  the last check that names a script. The rule's failure names the orphaned file. WP1 meets it once: deleting
  `reconstruction_motion.py` orphans the three files listed with what WP1 deletes, which go with it.

A suite named for no script, such as `test_shape_ratchet.py`, is not counted, because WP1.3 takes the hand-kept
list of suites out of the check: from then on the check runs every suite it finds and names the ones it
excludes, so no suite is unrun and unnamed. There are six today.

The planner ran an approximation of the rule on the planning commit, which matches by file name and Python
import, so its counts are rough: about 35 of 179 files counted, 11 of them deleted by WP1, and WP1's deletions
orphan the three files above and no other. The script and its output are in the working folder, under
`planning/`.

`shader-text-edit` rides here because it is one landing in the same matcher file, and its message names the
hook shape the engineering patterns already ask for. A rule's message always says what to write instead.

## The compact maturity ledger (WP7)

Added 19 December 2026.

### The request, and where the ledger stands

The lead asked the owner on 19 December 2026 whether to compact the maturity ledger to one row for each
capability. The owner: "Yes, compact it." The purpose, in the lead's words: "an agent or the owner can read where
each capability stands (implementation, correctness, visuals, device measurements, kept separate as AGENTS.md
requires) quickly, from a file small enough to read whole." History moves to Git, each row keeps a pointer to the
record or commit its status rests on, and "the statuses that wait on a measurement or a sitting stay visible".
[The vision and scope document](../VISION.md)'s working constraints already say "Shrink plan, ledger and
evidence."

`docs/design/maturity.json` is 856,424 bytes at main `b2d76f9f1`, which no agent's file tool reads in one call.
It holds four kinds of thing:

| What | Size | Why it is not a status |
|---|---|---|
| 50 top-level entries and the 48 of `v1_slices`, each written by one landing | 253 KB | Each describes its landing, in prose, with figures and working-folder paths. A later landing adds an entry and corrects none |
| `modules`: 32 rows, one for each responsibility of [the engine requirements](../../design/ARCHITECTURE-BRIEF.md), with 209 more landing entries inside them | 386 KB | 28 of the 32 rows read `partial`, which tells a reader nothing. The rest of each row is the paper design's review state of 1 November |
| `work_package_records` and `records_reconciliation`, from the catch-up of 19 December (`206f8a995`) | 93 KB | They copy each module's `RECORD.json` |
| 16 records of the paper reviews of 1 to 2 November, the design digests and other lists | about 120 KB | History, and the hashes `./dev check-docs` compares |

The catch-up was needed because the ledger copies what the records own, such as whether a work package passed
its review, and nobody rewrites a copy. This module takes the work because the long ledger is a record nothing
can read, mechanism 2 already makes Git the archive, and the check that will hold the new shape sits beside the
frozen rules of mechanism 8.

### Mechanisms of the compact ledger

**9. A row is a capability, and each of its four statuses is one word.** A capability is one thing a game or a
contributor can use, named as a plan names what someone can see or do: "Ray-traced Sun shadows", "Invite codes",
"Open sea from calm to gale". A planning module has one row, unless parts of what it builds stand differently in
one of the four statuses or wait on different things; then each such part has a row. A responsibility nothing is
built for has one row that says so, so the ledger also shows what has not started. No row is for a work package,
a landing, a review or a milestone. The ledger has these top-level keys and no other:

| Key | Holds |
|---|---|
| `schema_version` | 2 |
| `reading` | A few sentences on how to read a row, for a reader who opens only this file |
| `targets` | The targets a `device` status may name: the three of [the project settings](../../../ORCHESTRATE.md#targets) and `linux-host` to start. A landing that first runs on another adds it |
| `state_vocabulary` | The states of the four statuses, as the second table gives them |
| `responsibilities` | The 32 responsibilities, each with `id`, `name`, `design` and, for a child, `parent`, with the ids they have today |
| `capabilities` | The rows |
| `techniques` | The technique register of [the performance design](../../design/AI-PERFORMANCE.md#technique-register): each with `technique`, `source`, `owner` and `capability`, the id of the row that carries its status |

A row has these fields and no other. Written on one line it is at most 800 characters, and a technique 400.

| Field | Holds |
|---|---|
| `id` | A stable name in lower case with underscores. An id an open item names is kept: `game_sdk_experiments` |
| `name` | What someone can see or do |
| `responsibility` | One id from `responsibilities` |
| `modules` | The planning modules that build it |
| `implementation`, `correctness`, `visuals` | One state each |
| `device` | A state for each target a proof ran on. A target it does not name is `not_run`, which covers a physical iPhone, Windows and Android |
| `rests_on` | What the states rest on: work packages as `WATERS:WP8`, whose record is `docs/plans/WATERS/RECORD.json`, or a commit hash for work older than the records. The work packages named are the ones that prove the states as they stand, not every one that ever touched the capability |
| `waits_on`, optional | Each open work package that will settle one of the states, as `WATERS:WP11` and then a few words on what it settles |
| `note`, optional | One sentence for what the words cannot say: an opt-in, a recipe or target one status leaves out, a known weakness, or one headline figure with "under load" beside it |

| Status | States, the first being where a row starts | What a state means |
|---|---|---|
| `implementation` | `not_started`, `partial`, `feature_complete` | `feature_complete`: everything its plans give the capability is on main, and no open work package adds to it |
| `correctness` | `not_run`, `failing`, `partial`, `passed` | `passed`: the check items of the work packages in `rests_on` pass for all that is implemented. `partial`: for part of it |
| `visuals` | `not_reviewed`, `not_applicable`, `inspected`, `changes_requested`, `accepted` | `inspected`: judged in the running game against a work package's inspection list. `changes_requested`: a review or the owner asked for a change that is still open, and `waits_on` names its work package. `accepted`: the owner's steer, which gates nothing |
| `device`, for each target | `not_run`, `function_only`, `under_load`, `qualified`, `failing`, `out_of_scope` | `function_only`: it ran and behaved, with no timing claimed, as on the simulator or a stand-in. `under_load`: its cost was recorded as a tripwire while other builders worked. `qualified`: a sitting that a design asks for by name was held and passed. `failing`: the latest record shows a collapse |

The paper design's three statuses (decision, design stage and integration review), each responsibility's
contract list and the review hashes leave the ledger with the reviews they describe. That is an assumption in
[the plan](PLAN.md).

**10. The record owns what a record can show.** [One authority for each kind of state](../../../AGENTS.md#engine-rules):
whether a work package is Done, when, at which commit and with which review verdict is in its module's
`RECORD.json`, and the ledger does not repeat it. A row says what its capability's work packages prove and names
them. It holds no date, no "review owed", no path into the working folder, which is cleared, and no table of
figures: those are in the record, the work package's evidence and the module's design or guide. So a row is
written once, by the landing that moves it, and stays true when the review passes, with nothing to rewrite
afterwards. Until the record says a named work package is Done, the row is its builder's claim, and
`reading` says so. This is the second assumption in the plan.

**11. What waits stays in the row.** A status that only a measurement, a sitting or a person's judgement can
settle names the open work package that will settle it in `waits_on`. The landing of that work package moves the
state and takes the entry out, in the same edit. A work package that is parked or blocked after its code landed
is named there too, by whoever parks it, and its states say only what was proved.

**12. What a landing writes.** These five rules are the whole of it, and
[the ledger's rules](../../design/MATURITY.md) give them in these words:

1. A landing that changes what a row says edits that row in place: its states, `rests_on`, `waits_on` and `note`.
2. A landing that changes nothing a row says writes nothing to the ledger. Most landings write nothing.
3. A landing adds a row only for a capability no row covers, and never one for its work package.
4. Figures, captures, lists of weaknesses and accounts of what was tried go in the work package's evidence,
   which its record names, or in the module's design or guide. The row points; it does not copy.
5. A planner's item asks the ledger for a row's states and what it rests on, and for nothing a row cannot hold.

**13. The check holds the shape, and fails only on what the person merging controls.** `./dev check-docs` and
the repository guards of `./dev check` refuse a ledger with a top-level key or a row field outside the tables
above, a state outside the vocabulary, a row over 800 characters or a technique over 400, a file over 50,000
bytes, an id used twice, a `responsibility` that is not listed, a `device` target that is not listed, a
`rests_on` or `waits_on` entry that names a work package no done-when file has, a technique whose `capability`
is no row, or a layout other than the one layout the check knows. In that layout each row is one line, and an
empty line stands between one row and the next. So a change to a row is a change of one line, two landings that
change neighbouring rows merge with no conflict, and one command rewrites the file into the layout without
moving any other line. Each message names the row and says what to write instead, and a key of the old shape
gets a message that points at the five rules.

The size comes from a measured read. "Read whole" means that one call of Claude Code's Read tool, with no offset
and no limit, returns the file to its last line. Claude Code is the host every role of
[the project settings](../../../ORCHESTRATE.md#agents) runs on, and its Read tool returns at most 25,000 tokens
by its own count, and at most 2,000 lines, and gives a file beyond either a page at a time. The planner measured
it on 19 December 2026 with made-up ledgers whose rows were drawn from the real modules' work package names:

| Ledger | Bytes | What one call returned |
|---|---|---|
| 110 rows in this layout, 277 lines | 64,153 | Its first 48,334 bytes, counted as 27,654 tokens: 2.32 bytes a token |
| 84 rows in this layout, 225 lines | 50,337 | The whole file |
| The design review's 119 rows with each field on a line of its own, 1,554 lines | 79,540 | Its first 952 lines, counted as 34,662 tokens: 2.29 bytes a token |

So the tool's limit falls near 58,000 bytes of ledger text. The check's cap of 50,000 bytes leaves about a
seventh under it, for text that costs more tokens a byte than the samples did, such as commit hashes. The work
package lands at 45,000 bytes or under, so that about ten more rows fit before the check asks for rows that
stand alike to be merged. The same 110 rows with each field on a line of its own take 72,870 bytes, an eighth
more, which is why a row is one line. Neighbouring one-line rows changed on two branches conflict in
`git merge-file`, and merge cleanly with an empty line between them, which is why the empty line is there.
Codex and Antigravity read files by other tools with other limits, which were not measured, and one call there
is not claimed: that is an assumption in [the plan](PLAN.md).

The check does not fail on anything that moves with no edit to the ledger or the plan, for the reason mechanism
8 gives for `script-caller`: a work package becoming Done must not fail the next unrelated merge. It prints,
without failing, each `waits_on` entry whose work package is Done and each row that rests on a work package
that is parked or blocked. The next landing in that module clears what it prints.

**14. History is in Git.** Everything else in the long ledger goes: the landing entries, `v1_slices`,
`work_package_records`, `records_reconciliation`, the paper reviews' records and the old fields of the 32 rows.
Rows that describe code no longer on main are not carried over: the N1 and I1 slices that `d1505b8ec` removed,
and the headless release toolchain this module's WP1 deleted. From this work package mechanism 2's rule for a
ledger row of a deleted tool is this one: the row goes. `MATURITY.md` becomes the ledger's rules alone, in at
most 12,000 bytes where it has 20,923: its dated sections, from "Historical review sequence" on, describe those
reviews and go with them. It names the commit that last held the long ledger and those sections, and says that a
document which cites a ledger record by a name the ledger no longer has means the ledger at that commit. The
design documents that cite such records are history and are not edited.

The digests of the design documents leave the ledger for a file of their own beside it, so that a planner or a
builder who edits a design refreshes a digest without touching the ledger. The same 45 documents are digested,
each once. `python3 scripts/design_hashes.py`, its `--write` and `./dev refresh-design-hashes` do what they did,
and a stale digest still fails `./dev check-docs`.

**15. The switch is one landing.** The compact ledger replaces the long one in one commit, with the check, the
rules and the digests' move. Ten builders may be landing meanwhile, and the ledger is one of the three files
that are everyone's. So before it merges, the builder lists every change to the ledger that reached main after
the commit it started from, and carries each into a row or names it in the log as history. A builder whose
branch then holds an entry of the old shape meets a conflict or the check's refusal, takes main's file and makes
its edit again as a row edit.

**16. An item written before the switch is read against the compact row.** Eleven open items ask something of the
ledger, and none is edited here, because each can be met as it is written. `MATURITY.md` and
[the project settings](../../../ORCHESTRATE.md#targets) say, from this landing: an item written before 19
December 2026 that asks the ledger to list, carry figures or link records is met by the capability's row, with
its states, what it waits on, its note and its pointer to the record that holds the rest; and "the `E1.water`
row" or "the water row" means the rows of that responsibility.

| Open item | What it asks of the ledger | Met by |
|---|---|---|
| `APPLE-PRESENTATION` D17.4 | The owed row for the full refresh at full screen is answered with what was held, and the owner's look is recorded as gating nothing | The row whose `waits_on` names WP17: its `device` state, a note that says present calls and not photons, and the look as `visuals` short of `accepted` |
| `CLOUDS` WP12.9 | The clouds entry keeps the four statuses apart, lists what is outstanding and two known weaknesses, and links two verdicts | The rows of `E1.clouds`: `waits_on` for what is outstanding, the notes for the weaknesses by their risk numbers in `CLOUDS`' design, and `rests_on` for WP17 and WP27 |
| `CLOUDS` WP22.7 | The `E1.clouds` row no longer lists the shaft below broken cloud as a weakness | The note of the row that carried it |
| `GAME-SDK` WP98.1 | `game_sdk_experiments` states the watched launch's result and names its record | That row, whose id is kept: its note, and WP98 in `rests_on` |
| `GAME-SDK` WP10.2 | The four statuses kept apart across `mac-metal`, `chrome-webgpu`, `ios-sim` and `linux-host` | The rows that name `GAME-SDK`, with `linux-host` in `targets` |
| `PARTICLES` WP2.5 | A row for particles; its check greps the file for `particles` | A row whose id or name has that word |
| `RIVERS` WP11.7, parked | The `E1.rivers` row says the heavy fall's look was judged on the island's fall, names what draws it there on the Mac and in Chrome, says its light in shade is unjudged, and says falls of other heights are unjudged by eye | One row of `E1.rivers` for the falls: `visuals` as `inspected` with WP11 in `rests_on`, and a note that carries the four statements. WP7's builder writes that row so that such a note fits it within 800 characters |
| `WATERS` WP11.10 | The `E1.water` row is current, with parked spikes and owed device runs listed | The rows of `E1.water` and their `waits_on` |
| `WATERS` WP37.1, WP39.4, WP40.4 | The water row carries closing figures as taken under load, records reflection by ray as run on this Mac and not a default, and says crest spray is drawn by `PARTICLES` | `device` as `under_load` with WP37 in `rests_on` and one headline figure in the note; a row for reflection by ray with its note; `PARTICLES` in `modules` |

### What still reads the ledger

| Reader | After the switch |
|---|---|
| `scripts/repo_check.py`, which `./dev check-docs` and `./dev check` run | Holds the shape of mechanism 13 where it checked module ids, contract references and states. It keeps its name and `anchors`, which the pinned `exact_baselines.py` imports |
| `scripts/design_hashes.py` and `./dev refresh-design-hashes` | Read and write the digest file |
| `scripts/test_repo_check.py` | Has a case for each refusal of mechanism 13 |
| The merge selection's test in `tools/xtask/src/selection.rs` | A change to the ledger or the digest file still selects no Rust test |
| `PARTICLES` WP2.5's check | Greps the same path |
| `AGENTS.md`, `ORCHESTRATE.md`, `CONTRIBUTING.md`, `README.md`, `docs/design/README.md`, the technique register paragraph of `docs/design/AI-PERFORMANCE.md`, and the engineering skill's `SKILL.md`, `references/building.md` and `references/performance.md` | Each says what the compact ledger holds, and none tells a builder to add an entry for a landing |

## Interfaces

| Interface | For |
|---|---|
| Where evidence goes: run records in the working folder, test data in fixtures, and the rule `evidence-path` | Every builder and planner |
| The rules `script-caller`, `bench-runner` and `shader-text-edit`, each a count that can only fall | Every builder and planner. A new script needs something that names it, which for a proof tool is its item's check, and a new bench needs something that runs it. A change that removes a script's or a bench's last caller deletes it or names it elsewhere in the same landing. A new shader variant is not made by replacing text. Modules land proof scripts at the paths their item checks name |
| A module's provenance record, tracked at `docs/provenance/<MODULE>.md` | Every module that copies or translates a file from elsewhere, and whoever publishes the code |
| The evidence manifest under `.config/`, with `evidence_store.py check` and `restore` as they were | Every builder and reviewer. It changes [REPO-RULES](../REPO-RULES/DESIGN.md) WP2's interface only in where the manifest is kept |
| The maturity ledger from WP7: a row for each capability with the fields and states of [mechanism 9](#mechanisms-of-the-compact-ledger), the five rules for what a landing writes, and the check that holds the shape | Every builder, planner and reviewer, and anyone who asks where a capability stands. A landing edits its capability's row in place or writes nothing. A planner's item asks for a row's states and pointers. A reviewer reads a row against the record it names |

## Files each work package touches

The lead confirms these against the builders at work before it starts a work package. A work package touches nothing
outside its row; a builder that finds it must writes the proposal in the log and ends `BLOCKED`.
Three files are everyone's: `.config/shape-baseline.json`, `docs/design/maturity.json` and `Cargo.lock`. Change
them when your landing moves them, whatever your row says; a landing that meets a conflict there rebases and
makes the same edit again. The rows are in build order, so WP5 is first and WP6 second. WP7 was added on 19
December 2026, after the others were Done.

| Work package | Files | Waits for | Who else is near |
|---|---|---|---|
| WP5 | Five new files, `docs/provenance/SEA.md`, `WATERS.md`, `CLOUDS.md`, `PUDDLES.md` and `RIVERS.md`; the `docs/provenance/` row of `docs/REPOSITORY.md`; one line at the head of each module's `PROVENANCE.md` in the working folder, which Git does not hold | Nothing | `CLOUDS` WP6 waits for this work package. Nobody else writes under `docs/provenance` |
| WP6 | The four rules in `scripts/shape_matchers.py` and `scripts/shape_rules.py`, their fixtures in `scripts/test_shape_rules.py`, and the sections of the engineering patterns their messages point at | Nothing | `TEST-SUPPORT` WP5 adds two rules to the same files: whichever lands second rebases. Both scripts are imported through a pinned comparison file, so each keeps its name and what that file uses |
| WP1 | The deleted files under `scripts/`, with any file there that a deletion leaves with no caller; `tools/xtask/src/bin/rustc_receipt.rs`; the script-suite step of `tools/xtask/src/main.rs`; the three F4 and T2 headless-build designs under `docs/design/` and the research notes that link the toolchain; the toolchain's rows of `docs/design/maturity.json`, and its entries in `.config/shape-baseline.json` and `.config/architecture.toml` | Nothing | No builder is in these scripts. `CLOUDS` works in `scripts/reference/cloud/`, which is not touched. `GATE-TIME` WP1 adds a command to the same `main.rs` |
| WP2 | `crates/thrum-render/benches/` and the `[[bench]]` tables and bench dependency of `crates/thrum-render/Cargo.toml`, with the `Cargo.lock` entries that follow from it; `examples/v1-game/benches/field_culling.rs`, `material_reload.rs`, `g2r.rs` and `frame.rs`, and the `[[bench]]` tables of `examples/v1-game/Cargo.toml`; the `baseline-inventory` command in `tools/xtask/src/main.rs`; its row in `CONTRIBUTING.md` | Nothing | `HOST` edited `field_culling.rs` seven times in three days and its WP3.2 asks about benches, so deleting first saves it work: tell its builder. `GATE-TIME` WP2 edits the `[[test]]` tables of the same game manifest |
| WP3 | The deletions under `docs/evidence/`; one link in `docs/design/decisions/G7-SHOWCASE-ROUTE.md`; `scripts/render2d.py`, `test_render2d.py` and the receipts they read; `crates/thrum-render/src/atmosphere/gpu/tests/aerial_ground.rs` and its volumes; `scripts/evidence_store.py`, its suite and the two manifests; `.gitignore`; the evidence text of `AGENTS.md`, `CONTRIBUTING.md`, `docs/ASSET-LIFECYCLE.md`, `docs/REPOSITORY.md`, the engineering patterns and `scripts/shape_matchers.py` | Nothing | `RENDER-2D` edits `render2d.py`, and its open WP2.10, WP2.11, WP5.4 and WP5.5 run `render2d.py costs`, which must read the same receipts after the move. `GATE-TIME` WP2 edits `atmosphere/gpu/tests.rs`, which declares `aerial_ground` |
| WP4 | The cost and proof scripts that name `docs/evidence` (`cloud_cost.py`, `water_cost.py`, `river_cost.py`, `rain_cost.py`, `scene_view_cost.py`, `sim2d_conformance.py`, `session_memory.py`, `session_prediction.py`, `ray_tracing_proof.py`, `transport_link.py`, `environment_products.py`, `cache_reconstruction.py`, `check_g5_tripwires.sh`, one line of `run_v1_showcase.py`); the tests and benches that do (`thrum-cloud-model`'s optics test, three `thrum-river-model` tests, the cooker's edit-to-visible bench, the game's `cooked_edit` bench, one line of the game's `host.rs`); the records they read, moved to fixtures; `examples/v1-game/tests/valley_route_support/` | `TEST-SUPPORT` WP2, which is rewriting `valley_route_support` | The busiest set here. Open checks of `CLOUDS`, `WATERS`, `RENDER-2D`, `SESSION` and `RAY-TRACING` run these scripts, and their builders edit them: each command must run as it did and read the same prior record |

| WP7 | `docs/design/maturity.json` and the new digest file beside it; `docs/design/MATURITY.md`; `scripts/repo_check.py`, `scripts/design_hashes.py` and `scripts/test_repo_check.py`; the `refresh-design-hashes` arm of `tools/xtask/src/main.rs` if the digest file needs it; the ledger text of `AGENTS.md`, `ORCHESTRATE.md`, `CONTRIBUTING.md`, `README.md`, `docs/design/README.md`, the technique register paragraph of `docs/design/AI-PERFORMANCE.md`, and the engineering skill's `SKILL.md`, `references/building.md` and `references/performance.md` | Nothing | Every builder: the ledger is everyone's file, and [mechanism 15](#mechanisms-of-the-compact-ledger) says how the switch meets their landings. `scripts/` is a covered path of the exact baselines, and `repo_check.py` is imported by a pinned file, so it keeps its name and `anchors`. `GAME-SDK` WP98 will write the row `game_sdk_experiments`, before or after |

## Not built here

- **The other dead scripts the review confirmed at low payoff** (L5-02, P2-04, P1-02, P2-05, L2-07: about 4,700
  lines). They are outside the review's ranked sections. A second landing can take them, or REPO-RULES WP4.1 moves
  them.
- **Three benches the review did not look at**: `thrum-core`'s `v1_workload`, `thrum-water-model`'s `surf`, and
  the game's `recipe_cost`, which `scripts/recipe_cost.py` runs from a binary built by hand. No script or check
  names the first two. They wait for a second landing, with the scripts above.
- **The frozen pre-sprite graph snapshot** (G2-09). It is a guard, not a dead tool: it is the only graph check
  driven by the game's own exit and valley setups. Keeping it is an assumption in the plan.
- **One harness for the eleven cost scripts and for the browser scripts** (P1-05, P1-04, P2-02, P2-08), which
  need a design of their own.
- **Retiring `evidence_store.py`'s `put` and `archive`** (L2-10), which the review did not verify.
- **A page that draws the ledger as a table**, and a status the script writes into a row when a review passes.
  The row is read as it is, beside [the status page](../STATUS.md), which the script already writes.
- **Rewording the eleven open items that ask something of the ledger.** [Mechanism 16](#mechanisms-of-the-compact-ledger)
  reads them as written. Their modules' planners may reword them at their next re-plan.

## What it must not do

Change what the engine draws, simulates or sends. Edit or delete a file the exact-baseline registry pins. Delete
or rename a script a pinned file imports, directly or through another script, or change anything the pinned files
use from it. Change what a kept script's command does, prints or exits with, beyond where it writes a record by
default. Edit a Done item, a review or a module's design. Delete a record that has no copy. Change what a
provenance record says was copied, from where, or under what licence. In WP7: give a row a state its pointers do
not prove, drop a status that waits on a measurement or a sitting, edit a design document that cites an old
ledger record, or make the check fail on something that moves with no edit to the ledger or the plan.

## Proof

A deletion is proved by the name's absence from everything that is left, by `./dev check` and `./dev check-docs`
passing with no frozen count raised, and by a reviewer applying mechanism 1 to what was deleted and to what was
kept. A move of test data is proved by Git blobs that match and by the tests that read it. The manifest is
proved by the store's own check and suite, with the counts it reported before. A rule is proved by its fixtures,
which a reviewer reads, by a reviewer's own count against the log's, by its count holding from the commit it
landed on, and for `evidence-path` by its zero. A tracked provenance record is proved by a reviewer reading it
against the working-folder record it came from.

The compact ledger is proved by its size and shape, which a check reads from the file; by a check that every
work package still waiting on a measurement or a sitting is named in a row; by the repository check's suite,
with a case for each thing it refuses; by a reviewer reading the rows of the six largest families against their
records; and by a new Claude Code agent that can reach only the ledger and its rules, reads the ledger whole
with one call of its Read tool, and answers six questions about where capabilities stand.
