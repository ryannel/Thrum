# How to read and edit the maturity ledger

[The maturity ledger](maturity.json) says where each capability of the engine stands, in one short row each, so that an agent
can read it whole at once. It holds where things stand and nothing about how they got there, which is in Git.

It is for the people and agents who build the engine. What a game can do is another question, and the book answers it:
[what to use for a task](../sdk/howto.md) and [what is not built](../sdk/not-built.md). `thrum describe capabilities` reads
those two pages, and a test of the tool (`reach` in `tools/thrum-cli`) holds both to the SDK's public items.

## What a row is

A row is one thing a game or a contributor can use, named as somebody would see it, such as "Ray-traced Sun and lamp
shadows". A module has one row unless its parts stand differently. A piece of work, a landing or a review never has a row.

| Field | Holds |
|---|---|
| `id` | a stable name in lower case with underscores |
| `name` | what someone can see or do |
| `responsibility` | one id from the ledger's `responsibilities` |
| `modules` | the modules that build it |
| `implementation`, `correctness`, `visuals` | one state each, below |
| `device` | a state for each target a proof ran on; a target it does not name is `not_run` |
| `rests_on` | what proves the states, in plain words: a test by name, a dated measurement, a guide or a commit |
| `waits_on` (optional) | what will settle an open state |
| `note` (optional) | one sentence for what the states cannot say |

The states of each status, from where a row starts:

- **`implementation`**: `not_started`, `partial`, `feature_complete`, which means all it is meant to be is on main.
- **`correctness`**: `not_run`, `failing`, `partial`, `passed`, which means the tests in `rests_on` pass for all that is
  built.
- **`visuals`**: `not_reviewed`, `not_applicable`, `inspected` (judged in motion in the running game), `changes_requested`,
  `accepted` (the owner's word, which nothing waits for).
- **`device`**: `not_run`, `function_only` (it ran, and nothing is claimed about speed), `under_load` (its cost was recorded
  while others used the machine), `qualified` (measured alone, as its design asks, and passed), `failing`, `out_of_scope`.

The four are kept apart because one does not imply another. Passing tests say nothing about the look, and a good look on a
Mac says nothing about Chrome.

A row names the modules it belongs to. Find a module's design through [where things live](../plans/ARCHITECTURE.md).

## What a landing writes

1. A landing that changes what a row says edits that row in place.
2. A landing that changes nothing a row says writes nothing here. Most landings write nothing.
3. A landing adds a row only for a capability that no row covers.
4. Figures, captures, weaknesses and what was tried go in the design, the guide or the commit message. The row points to
   them and does not copy them.
5. When a feature is deleted, its row goes.

Edit a row as one line. `python3 scripts/ledger.py --layout` puts the file in its one layout, and `./dev check-docs` and
`./dev check` refuse anything `scripts/ledger.py` does not accept, with a message that says what to write instead. The limits
are 800 characters a row, 400 a technique and 50,000 bytes in all, which is what one read by an agent can hold.

## Older entries

Some `rests_on` and `waits_on` entries name numbered work packages, such as `WATERS:WP8, WP9`, from a queue that has closed. To
read its record, run `git show 24899b717:docs/plans/WATERS/RECORD.json`. Write plain words instead when you next edit the row.
