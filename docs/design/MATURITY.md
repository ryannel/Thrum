# The maturity ledger's rules

[The maturity ledger](maturity.json) says where each capability of the engine stands, in one short row, so that an
agent or the owner reads it whole in one read. It holds where things stand and nothing of how they got there: that
is in each module's record, its work packages' evidence and Git. These are its rules, and
[the compact ledger's design](../plans/DEAD-TOOLS/DESIGN.md#the-compact-maturity-ledger-wp7) gives the reasons.

## What a row is

A row is a capability: one thing a game or a contributor can use, named as a plan names what someone can see or
do, such as "Ray-traced Sun and lamp shadows". A planning module has one row, unless parts of what it builds stand
differently in one of the four statuses or wait on different things; then each such part has a row. A
responsibility nothing is built for has one row that says so. No row is for a work package, a landing, a review or
a milestone.

The ledger has seven top-level keys: `schema_version` (2), `reading` (how to read a row), `targets` (the targets a
`device` status may name), `state_vocabulary`, `responsibilities` (the 32 of
[the engine requirements](ARCHITECTURE-BRIEF.md), each with `id`, `name`, `design` and, for a child, `parent`),
`capabilities` (the rows) and `techniques` (the technique register of
[the performance design](AI-PERFORMANCE.md#technique-register), each with `technique`, `source`, `owner` and
`capability`, the id of the row that carries its status).

## Each field and state

| Field | Holds |
|---|---|
| `id` | A stable name in lower case with underscores. An id an open item names is kept |
| `name` | What someone can see or do |
| `responsibility` | One id from `responsibilities` |
| `reach` | How a game uses it: `sdk <chapter>`, the chapter of the SDK's book that teaches it; `crate <name> ...`, the engine crates that offer it when the SDK does not; or `none`, when it is not built, is only in an example scene or serves contributors. `thrum describe` tells makers what it says |
| `modules` | The planning modules that build it |
| `implementation`, `correctness`, `visuals` | One state each |
| `device` | A state for each target a proof ran on. A target it does not name is `not_run`, which covers a physical iPhone, Windows and Android |
| `rests_on` | What the states rest on: work packages as `WATERS:WP8`, whose record is `docs/plans/WATERS/RECORD.json`, or a commit hash for work older than the records. They are the work packages that prove the states as they stand, not every one that ever touched the capability |
| `waits_on`, optional | Each open work package that will settle one of the states, as `WATERS:WP11` and then a few words on what it settles |
| `note`, optional | One sentence for what the words cannot say: an opt-in, a recipe or target one status leaves out, a known weakness, or one headline figure with "under load" beside it |

| Status | States, the first being where a row starts | What a state means |
|---|---|---|
| `implementation` | `not_started`, `partial`, `feature_complete` | `feature_complete`: everything its plans give the capability is on main, and no open work package adds to it |
| `correctness` | `not_run`, `failing`, `partial`, `passed` | `passed`: the check items of the work packages in `rests_on` pass for all that is implemented. `partial`: for part of it |
| `visuals` | `not_reviewed`, `not_applicable`, `inspected`, `changes_requested`, `accepted` | `inspected`: judged in the running game against a work package's inspection list. `changes_requested`: a review or the owner asked for a change that is still open, and `waits_on` names its work package. `accepted`: the owner's steer, which gates nothing |
| `device`, for each target | `not_run`, `function_only`, `under_load`, `qualified`, `failing`, `out_of_scope` | `function_only`: it ran and behaved, with no timing claimed, as on the simulator or a stand-in. `under_load`: its cost was recorded as a tripwire while other builders worked. `qualified`: a sitting that a design asks for by name was held and passed. `failing`: the latest record shows a collapse |

A row with any state above where a row starts names a pointer in `rests_on`. A row has no date, no "review owed",
no path into the working folder and no table of figures.

## What a landing writes

These five rules are the whole of it.

1. A landing that changes what a row says edits that row in place: its states, `reach`, `rests_on`,
   `waits_on` and `note`.
2. A landing that changes nothing a row says writes nothing to the ledger. Most landings write nothing.
3. A landing adds a row only for a capability no row covers, and never one for its work package.
4. Figures, captures, lists of weaknesses and accounts of what was tried go in the work package's evidence,
   which its record names, or in the module's design or guide. The row points; it does not copy.
5. A planner's item asks the ledger for a row's states and what it rests on, and for nothing a row cannot hold.

A status that only a measurement, a sitting or a person's judgement can settle names the open work package that
will settle it in `waits_on`. The landing of that work package moves the state and takes the entry out, in the same
edit. A work package that is parked or blocked after its code landed is named there too, by whoever parks it, and
its states say only what was proved. When a tool is deleted, its row goes.

Edit a row as one line and keep the file in the one layout: `python3 scripts/ledger.py --layout` rewrites the file
into it and leaves a file already in it byte for byte as it was. A branch that holds an entry of the old shape takes
main's file and makes its edit again as a row edit.

## Reading a row against its record

Whether a work package is Done, when, at which commit and with which review verdict is in its module's
`docs/plans/<MODULE>/RECORD.json`, and the ledger does not repeat it. So a row is written once, by the landing that
moves it, and stays true when the review passes. Read a row's states, then open the records of the work packages
in `rests_on`: until a record says a named work package is Done, the row is that builder's claim. The work package's
done-when file, `docs/plans/<MODULE>/DONE.json`, gives the items that prove each state and the targets they ran on;
its evidence and the module's design or guide hold the figures.

## Items written before 19 December 2026

An item written before 19 December 2026 that asks the ledger to list, carry figures or link records is met by the
capability's row: its states, what it waits on, its note, and its pointer to the record that holds the rest. "The
`E1.water` row" or "the water row" in such an item means the rows of that responsibility, and the same holds for
any responsibility's row. A key such an item names that the ledger no longer has, such as an entry of the old
shape, means the ledger at the commit below.

## What the check refuses

`./dev check-docs` and the repository guards of `./dev check` run `scripts/ledger.py` and refuse a ledger with:

- a top-level key outside the seven, or a key of the old shape, whose message points at the five rules above;
- a row field outside the twelve above, or a required one missing;
- a `reach` that names no chapter of the book or no crate, or one other than `none` on a row nothing is built for;
- a state outside the vocabulary;
- a `device` target outside `targets`;
- a row over 800 characters written on one line;
- a technique over 400 characters, or one whose `capability` is no row;
- a file over 50,000 bytes;
- an id used twice;
- a `responsibility` that is not listed;
- a `rests_on` or `waits_on` entry naming a work package that no done-when file has;
- a layout other than the one layout, in which each row is one line with an empty line before the next.

Each message names the row or key and says what to write instead. The check fails on nothing that changes without
an edit to the ledger or to a done-when file. It prints, without failing, each `waits_on` entry whose work package
is Done and each row that rests on a parked or blocked work package; the next landing in that module clears them.

The size comes from a measured read: one call of Claude Code's Read tool, with no offset and no limit, returns
about 58,000 bytes of ledger text, so the cap of 50,000 leaves room for text that costs more tokens a byte.

The digests of the current design documents are in [design-digests.json](design-digests.json), beside the ledger.
`python3 scripts/design_hashes.py` checks them, and `./dev refresh-design-hashes` rewrites them after a reviewed
design change; neither touches the ledger.

## The long ledger and its history

Until 19 December 2026 the ledger was a long record of 856,424 bytes: landing and slice entries, copies of the
records, the paper reviews of 1 and 2 November, the paper design's decision, design-stage and integration-review
statuses, and the design digests. This document then also held dated sections from "Historical review sequence"
on, describing those reviews. Commit `83f8e47fb` is the last to hold the long ledger and those sections. A
document that cites a ledger record by a name the ledger no longer has means the ledger at that commit, which
`git show 83f8e47fb:docs/design/maturity.json` prints. Rows that described code no longer on main were not carried
over: the N1 and I1 slices that `d1505b8ec` removed, and the headless release toolchain that `DEAD-TOOLS` WP1 deleted.
