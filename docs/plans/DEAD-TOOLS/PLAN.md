# DEAD-TOOLS plan

Scripts, benches and records that nothing runs or reads leave the tree, and no tool writes into `docs/evidence`.
[Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-6-the-cleanup-of-20-november)

WP5, WP6 and WP1 to WP4 are Done, and what each built is in [the log](LOG.md). WP7, added 19 December 2026, is
the one open work package. Main moves, so run the design's test for "nothing runs it" again on the commit you
start from before deleting anything.

## Open for the human

- Assumption: the headless release-trust toolchain is deleted, 8,500 lines: the scripts and binary written on 1 to 3 November to prepare and verify a sealed release build. Nothing has run them since, and they target an example that no longer exists. They stay in Git history, and the designs that describe them say so. The other choice is that a sealed headless release build is still wanted: then the toolchain stays whole and only its dead links are fixed.
- Assumption: `./dev baseline-inventory` and the bench only it drove go whole, and no plain simulation bench is kept in their place, because that bench measured the game's simulation, which leaves with the game. The other choice keeps one ordinary simulation cost bench, about 300 lines.
- Assumption: the game's frame bench goes too, 865 lines, because `./dev baseline-inventory` was the only thing that ran it and you saw no need to keep a bench nothing runs. The other choice keeps its two timing rows and adds a `./dev` command that runs them.
- Assumption: the culling campaign script and the campaign mode in the culling route test are deleted, because `CULLING` is Done and its plan says no loaded campaign repeats. The other choice keeps both for a later campaign.
- Assumption: the frozen pre-sprite graph snapshot stays, because it is the only graph check driven by the game's own exit and valley setups. The other choice retires it, about 326 lines: the test and its text file.
- Assumption: a proof tool that only its own work package's check runs is tracked under `scripts/`, because your rule is that a file a check reads is tracked and not evidence, and there a reviewer reads it. So `script-caller` takes any done-when item's check as naming a script and refuses only a script nothing names at all, and a tool whose work package is Done stays until a cleanup landing deletes it, as WP1 deletes thirteen now. The other choice keeps such tools in the work package's evidence folder, outside Git and outside review: that reverses your rule, and the open items of six modules that name nine scripts not yet written would have to be planned again.
- Assumption: three benches the review did not look at are left for a second landing: `thrum-core`'s `v1_workload`, `thrum-water-model`'s `surf` and the game's `recipe_cost`. Your decision named the nine. The other choice deletes any that nothing runs, in WP2.
- Assumption: the compact maturity ledger keeps your four statuses (implementation, correctness, visuals, device) and drops the paper design's three (decision, design stage, integration review), each responsibility's contract list and the review hashes, because they describe the reviews of 1 November that move to Git and nothing has read them since. The other choice keeps those three words on each of the 32 responsibilities, about 3 KB.
- Assumption: a row does not say whether its work package has passed review, or when. It names the work package, and the module's record says. A copy of the verdict in the ledger is what went stale and needed the catch-up of 19 December, because nobody rewrites a row after a review. The other choice is a "reviewed" word in each row that someone rewrites after every review.
- Assumption: "small enough to read whole" means that one call of Claude Code's Read tool, with no offset and no limit, returns the whole ledger, because every role in the project settings' Agents table runs on Claude Code. That tool returns at most 25,000 tokens, which a measured read puts near 58,000 bytes of ledger text. So the ledger is 45,000 bytes or under when WP7 lands, and the check refuses one over 50,000 bytes and a row over 800 characters. You gave no number. The plan leaves out Codex and Antigravity, which read files by other tools with other limits that were not measured, so one call there is not claimed. The other choice is a smaller cap, sized to another host's tool by the same kind of measured read.

## WP5 Each module's record of what it copied, from where and under what licence is tracked in Git, where a clone gets it: done
[review](../../../.orchestrate/evidence/DEAD-TOOLS/WP5-review.md)

## WP6 The check refuses a new script or bench that nothing runs, a new source file that names `docs/evidence`, and a new shader text edit: each count is frozen where it stands: done
[review](../../../.orchestrate/evidence/DEAD-TOOLS/WP6-review.md)

## WP1 Scripts that nothing runs are gone in one landing, and the check finds the script suites that are left by itself: done
[review](../../../.orchestrate/evidence/DEAD-TOOLS/WP1-review.md)

## WP2 Benches and a command that nothing runs are gone: nine benches, and `./dev baseline-inventory` with the two benches only it ran: done
[review](../../../.orchestrate/evidence/DEAD-TOOLS/WP2-review.md)

## WP3 The records nobody reads are out of the tree, the test data the check reads is in fixtures, and one manifest lists what left: done
[review](../../../.orchestrate/evidence/DEAD-TOOLS/WP3-review.md)

## WP4 No script, bench or test reads or writes under `docs/evidence`, and the culling route test carries no tool nothing arms: done
[review](../../../.orchestrate/evidence/DEAD-TOOLS/WP4-review.md)

## WP7 The maturity ledger is one short row for each capability, read whole in one read, and the check keeps it that size

Read [the compact maturity ledger](DESIGN.md#the-compact-maturity-ledger-wp7) first. Name the commit you start
from in the log, because WP7.4 reads the ledger's history from it.

The long ledger does not fit one read, so read it a key at a time. A first draft of the rows can come from each
module's done-when and record files; the old entries then give what those do not hold: the notes, the known
weaknesses and the device states. Three parts of the long ledger map old entries to work packages and are worth
reading before they go: `records_reconciliation.entry_records`, each row's `status_record`, and
`records_reconciliation.waiting_on_a_measurement_or_sitting`, which has eight of WP7.3's thirteen.

`scripts/design_hashes.py --write` rewrites the whole ledger with `json.dumps`, and the file is not in that
layout today, so do not run it on the long ledger. `MATURITY.md`, `AI-PERFORMANCE.md` and `docs/design/README.md`
are digested documents: refresh their digests in the same landing. `scripts/` is a covered path of the exact
baselines, which the main-branch check `exact-images` verifies after the merge, and `exact_baselines.py`, a
pinned file, imports `anchors` from `repo_check.py`.

The landing changes `ORCHESTRATE.md`, which the script reads from the main checkout: say so in your report, so
the lead fast-forwards it.

WP7.6 proves the read itself, so the new agent has to open the ledger with its own Read tool: text pasted into
its prompt would pass at any size. Start a Claude Code agent where it can reach copies of the two files and
nothing else, give it the two names and the six questions, and keep its transcript with each tool call and
result.
