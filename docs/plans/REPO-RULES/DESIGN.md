# Repository rules: the shapes the check holds

`scripts/repo_check.py` runs in `./dev check` and `./dev check-docs`. It checks links and headings, the crate policy in
`.config/architecture.toml`, the maturity ledger's shape, that every test file is built, and the shape rules below.
`./dev quick` runs `repo_check.py --only <files>`, the part that the changed files decide. How the module came to be is
in Git (`git log -- docs/plans/REPO-RULES/DESIGN.md`).

## Shape rules are ratchets

Each rule counts its violations in each file. A checked-in baseline,
`.config/shape-baseline.json`, is the inventory: for each rule, the count in each file that has any, one entry a
line, sorted by path, so two builders who each lower a count merge cleanly. The check has two halves.

- **The tree.** Every file's count equals its entry, and a file with no entry has none. When a file's count
  differs, the check names the rule, the file and line, the patterns section to read and the shape to use.
  A change that redistributes or reduces the count comes with a run of `tighten` to record the current counts.
  The history half decides whether their total is allowed.
- **The history.** The accepted state is what has already landed: for each rule, the lowest total its baseline
  has held at any commit on the first-parent history of `HEAD`, since the rule was registered. The present total
  may not exceed it. So a change that adds a violation and rewrites the baseline to match is refused, whether it
  is uncommitted, committed on a branch or already merged, because the low mark comes from Git and
  not from the file under review. The comparison needs no remote and no branch name, so it is the same in
  every checkout. The refusal names each file
  whose count is above its entry at the low mark.

Four cases are not growth, so none needs an exception:

- **A rule is registered.** A rule is registered by the commit that brings it to the main branch. Its history
  starts there, at the first commit whose baseline lists it, with whatever counts the code on main has then. The
  baseline records each rule's version, which is part of the rule's definition. A change to what a rule matches
  is a new version, in the commit that changes the matcher, and starts its history again.
- **Main moves before a rule lands.** The rule's branch is made again on the new main, so that the commit that
  first lists the rule holds main's counts. The check reads only Git history and cannot tell an unmerged branch from
  main.
- **A file moves.** The ratchet is on a rule's total, so a move, a rename or a split carries a file's allowance
  to wherever its lines go and grants none. The same holds for a change that removes one violation and adds
  another: the repository is no worse, and it passes.
- **A violation slipped onto main past a registered rule.** The low mark is unchanged, so every check fails
  until the violation is removed, and then passes. Nothing has to be waived or rewritten.

In a tree with no Git history, such as the game gate's detached copy, only the tree half runs, and the check says
so. So no rule needs the codebase cleaned first, nobody is stopped by code they did not write, and
every fix is kept.

## The rules

`RULES` in `scripts/shape_matchers.py` lists each rule with its version, the section of
[patterns](../../../.agents/skills/thrum-engineering/references/patterns.md) that explains it and its remedy.
`scripts/test_shape_rules.py` holds a violating and a corrected fixture for each. A rule protects the code and is stated
in the code's own terms: none asks for a plan, an owner or a record.

`script-caller` finds a script that nothing runs, `test-binary` a test target beside its package's
`it` with no reason in `Cargo.toml`, and `limit-exempt` a test excused from the ten-second limit. `layering` counts what the frame runtime, the
presenter, the graph and the pass timing in `thrum-render` name in the scene renderer and the atmosphere. For the graph
and the timing that count goes to zero; the runtime and the presenter hold the prepared scene, so theirs may only fall.

`python3 scripts/shape_rules.py inventory` prints the counts, `check --rule NAME` runs one rule, and `tighten` records
lower counts. No flag or variable skips a rule.

<a id="one-folder-for-what-sits-outside-the-checkout-wp7"></a>

## One folder for what sits outside the checkout

- **One folder beside the main checkout, `thrum-projects`, holds every Thrum folder that is not the checkout.**
  On this Mac it is `/Users/ryannel/Workspace/thrum-projects/`, with the games repository at
  `thrum-projects/thrum-games`.
- **A script finds the folder from Git's common directory**, which gives the main checkout from any worktree, then
  the main checkout's parent, then `thrum-projects/<name>`. `scripts/thrum_projects.py` holds the folder's name once.
- **`THRUM_GAMES` overrides the games repository's place**, and is then the only place looked.
- **A game sees no change.** The game gate builds through its own folder of links, where `thrum` and `thrum-games` sit
  side by side, so a game's manifests keep `../../thrum/crates/…`. A `cargo` command run inside the games repository
  finds no engine there; the gate is how a game is built.
