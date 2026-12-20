# REPO-RULES plan

`./dev check` refuses the code shapes the 14 November review found, bulk files leave the tracked tree, and names
and layout are put right once. [Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria ·
[log](LOG.md) · [module list](../ARCHITECTURE.md#track-4-the-code-review-and-the-games-separation)

Read [Mechanisms](DESIGN.md#mechanisms) and [Exact baselines](../ARCHITECTURE.md#exact-baselines) before any
work package. The scheduled `exact-images` check covers changes to `scripts/` after they land.

## Open for the human

- Assumption: the rules bind every builder from the day WP1 lands, running builders included. A rule only stops new violations, never code that was already there, and its message says what to write instead. The cap on evidence files binds from WP2, when a refused file has somewhere to go.
- Assumption: code that reaches main before the rules do counts as already there. `WATERS` WP1 added eight `#[path]` attributes to its tests on 15 November, against the patterns reference and before any check could refuse them; they enter the baseline, and `TEST-SUPPORT` WP2 removes them with the rest. The other choice, which WP1's builder asked for, holds WP1 until `WATERS` removes them, and holds it again for each violation another builder lands first.
- Assumption: the cap on an evidence file is 2 MiB, the review's figure. About 2.3 GiB of 3.7 GiB leaves the checkout and about 1.4 GiB of smaller files stays. A lower cap removes more; say so and WP2's cap changes.
- Assumption: files that leave stay recoverable from Git history on this Mac and on the remote, by one command. New large captures go to one folder, `/Users/ryannel/Workspace/thrum-projects/thrum-evidence-store` from WP7, shared by every worktree, with no remote copy and no service, so a lost disk loses them.
- Assumption: a rule counts a kind of violation across the whole repository and that count can only go down. A change that removes one violation and adds another of the same kind passes, because the repository is no worse; that is what lets a file be moved or split without an exception.
- Assumption: `thrum-render` stays one crate, and its frame runtime and presenter go on naming the scene renderer's types. The review wanted that dependency turned round and the crate split in three. A rename cannot do it and no module plans the interface it needs, so a rule stops the dependency growing and holds the graph and timing clean. Say so and the interface is planned as its own work package.
- Assumption: nothing is built now to stop a stalled browser tick from changing one record's identity in a Chrome capture, which is what stopped WP1. It is known twice, each costing one more verifier run of about 17 minutes, and no image is wrong. The fix changes a covered path, so landing it alone makes every builder with an open proof run the verifier again. Say so and it becomes an item of `HOST` WP2, which rewrites that policy, or a work package of its own now.
- Assumption: three of the review's themes get no fix work package now, because its order of attack does not schedule them: shader source assembled four ways (T7), environment variables read as configuration (T8, beyond a rule that stops new reads in libraries) and mechanisms built several times (T11).
- Assumption: the `layering` count is taken as main stands when WP6 lands, about 61 references where the design of 14 November found 14. The growth is frozen and not undone. The other choice asks renderer builders to remove references before the rule lands.

## WP1 A change that adds a string error, a hidden reach across packages, an environment read in a library or a copied device request is refused by `./dev check`

Done. [The log](LOG.md) holds what its landing took, under its earlier name, M1.

## WP2 The checkout no longer carries bulk media: every file that left is listed, comes back by one command, and every link still resolves

Evidence folders belong to their modules, and several have builders at work. Remove files only by the rule, never
by judging another module's evidence, and leave every review, record and design as written: the link check learns
about the manifest so that nothing needs editing. `.gitignore` already ignores archives and `.webm` under
`.orchestrate/evidence/`. A check must leave the loop's clean checkout unchanged, so tests work in scratch. `docs/ASSET-LIFECYCLE.md` and `CONTRIBUTING.md` gain the rule for
new captures. Measure the tree before and after.

## WP5 The repository gate passes with migrated plans

Build WP5 first, independently of WP3 and WP4. The orchestrate migration at `77c70eaac` already fixed the
renamed-heading and brief links it could resolve. Before WP5 merges, the lead routes the one remaining plan
link to an ATMOSPHERE planner: in [its design](../ATMOSPHERE/DESIGN.md), repoint “Apple tile M0.4” to
[APPLE-TILE WP0](../APPLE-TILE/PLAN.md#wp0-a-repeatable-offscreen-valley-proves-the-comparison-path-done).
The plan-only change can land while the gate is red. ATMOSPHERE owes a design review for its changed design.
WP5 needs the link correction on main and can merge while that review is pending.

Read `work_packages` in `done_when_checks()` and `pinned_names()` and exercise both readers in the existing
shape-rule suite. Keep the rule versions and baseline. In the same landing, remove these three tracked paths
from the checkout and record their original bytes as history entries in `.config/evidence-manifest.json`:

- `docs/evidence/CULLING/M2.md`
- `docs/evidence/render/cooked-draw/BASE`
- `docs/evidence/v1-workload/G7-CHROME-VALLEY-2026-11-07.md`

Keep a working-folder copy of each record, preserving any copy already there. The history entries keep existing
links and Done proof references recoverable. The repository guard uses the manifest and tracked paths it already
reads to skip outbound links from restored Markdown. Extend the existing evidence-store suite in scratch using
the original G7 bytes. Run the production Markdown walk and link check with the record absent and again after
`restore`, with a tracked page linking to its `#checks` heading in both runs. Confirm that adding a missing-file
link to the tracked page still yields a diagnostic after restore. WP5 lands through the normal `./dev check`
gate, which checks the registered exact-baseline references. The scheduled `exact-images` check compares
rendered images on main after merges.

## WP6 The frame runtime and the presenter gain no new dependency on the scene renderer

Register the rule as [the design](DESIGN.md#the-layering-count-is-registered-ahead-of-the-rename-wp6) says, in
`scripts/shape_rules.py`, `scripts/shape_matchers.py` and `.config/shape-baseline.json`, as the other counted
rules are. Rename nothing and move no code: that is WP3's.

## WP7 Thrum's folders outside the checkout sit in one `thrum-projects` folder, and the game gate, the display audit and the evidence store find them there

Read [one folder for what sits outside the checkout](DESIGN.md#one-folder-for-what-sits-outside-the-checkout-wp7).
This work package works outside this repository, on the owner's word of 20 December ([log](LOG.md)). Use one
`mv` for each folder into `/Users/ryannel/Workspace/thrum-projects/`, which exists, and copy or delete nothing.
`thrum-evidence-store` is a symbolic link: move the link itself.

Change and test the lookups first, against scratch layouts. Move last, straight before the merge check, and
land in the same session, because until your commit is on `main` every other checkout looks in the old places:
the game gate exits 3, and `test_background_launch.py` fails in any merge that selects it. If the landing cannot
go through in that session, move both back.

The games repository's `README.md` links the engine as `../thrum` and says it sits beside the engine checkout:
put both right and commit there, since the gate refuses a games tree with uncommitted changes.
In `AGENTS.md` and the `thrum-engineering` skill, change the path where it stands and add no sentence.

## WP3 Names describe their jobs and the renderer's layers point one way

This lands as one change so other builders rebase once. Take the list of names that open checks use from every
`docs/plans/*/DONE.json` at the commit you start from, and again before you land, because other modules' plans move
while you work. The showcase game's files are `SHOWCASE`'s and the proving ground's selections are their modules':
rename inside them only what the renames above force. Preserve the pinned APPLE-TILE comparison and its two
environment keys as specified in [mechanism 5](DESIGN.md#mechanisms). WP3.4's check names `src/graph.rs`, `src/graph/`,
`src/timing.rs` and `src/timing/` in `thrum-render`: the split keeps the graph and timing under those paths.
`runtime.rs` imports the scene renderer in about fifteen places today and `present.rs` in one; they stay.

## WP4 The repository is tidy: scripts are findable, superseded designs are marked, pins are declared once, and feature-gated code is checked

`scripts/` is a covered path and its top-level names are used by hundreds of approved checks, so the layout is
built around the names that are in use. Documents under `docs/design/` are linked from approved designs; mark and
list, do not move.
