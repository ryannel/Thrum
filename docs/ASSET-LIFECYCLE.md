# Where files go, and how long they stay

For anybody adding a file to this repository, making an asset, or leaving gigabytes behind on this Mac.
[Where things live](plans/ARCHITECTURE.md) maps the code itself.

## Where a new file goes

| It is | Put it in | In Git |
|---|---|---|
| An engine library | `crates/`, registered in `.config/architecture.toml` with the crates it may use | yes |
| A runnable scene or a proof that needs one | `examples/`, registered the same way. Games live outside this repository | yes |
| A contributor's command, or the `thrum` tool | `tools/xtask`, `tools/thrum-cli`. A small check or capture tool goes in `scripts/` | yes |
| Data that a check reads | Beside the crate's tests, or `tests/fixtures/<module>/` for a script | yes |
| A module's reasons | `docs/plans/<MODULE>/DESIGN.md` | yes |
| Where copied code, art or data came from, and its licence | `docs/provenance/<MODULE>.md` | yes |
| A note, picture or log from a run | `.orchestrate/evidence/<MODULE>/` | no |
| Anything you are trying out | `tmp/<task>/` | no |
| Build output | `target/`. Delete it whenever you like | no |

Engine code never depends on a tool, an example or `tmp/`. The reference pictures are in
`tests/fixtures/pictures/`, and `./dev pictures --accept` writes them.

**`.orchestrate/evidence/` has no copy anywhere else.** Every worktree on this Mac shares it, and a lost disk loses it. Keep a
short note there with the command, the revision and a few small pictures, not whole recordings. Older evidence is in Git's
history, up to commit `24899b717`.

## Make or change an asset

1. Work in `tmp/<task>/`, and look at the free space first. Never let candidates into a scene's `assets/`: the watcher cooks
   them. [What the AI asset tools can do](asset-tools/README.md) may help you choose one.
2. Keep the source you can edit, the recipe, the tool versions, the inputs, the licence and the chosen result. A generated
   asset can't be made again from its prompt, so keep the file.
3. Look at it in the running scene before a game or scene takes it, and keep the old one until the new one has been drawn
   there. A new version in a library changes no game by itself.
4. Don't call a source recoverable until you have restored it from the place that is meant to hold it. An ignored folder is
   not a backup.
5. Then delete the rejected candidates.

## Clean up what you made

Cleaning up is part of the run, whether it worked, failed or was cancelled. Do it in a `finally` or an exit handler, and look
for leftovers of an interrupted run before you start the next.

- **Delete only what your run made.** Other agents work on this Mac at the same time. A name, an age or a closed file does
  not show that something is yours. Look first, and delete in a separate command.
- **Never delete the only copy of a chosen source,** or stop a shared service.
- **Instruments leaves large files in the system's temporary folder,** such as `instruments*.ktrace` and `xrgpu_aps_*`,
  outside the trace you asked for. Give `xctrace` an output path and a time limit, note what appears while it runs, check that
  the numbers you need can be read, then delete the rest.
- **Reuse one Python environment** for related runs. For a throwaway one, point `UV_CACHE_DIR` into `tmp/<task>/`. Leave the
  shared cache alone.
