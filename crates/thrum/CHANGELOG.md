# Thrum SDK changes

- `thrum run` opens the local tools page on F1 in the Mac window and in Chrome.
  Use `thrum tools` from the game's folder or bind a different key with `Game::dev_key`.
  Inspect live and recent committed entity fields, sort a prefab's table, edit a running world,
  and tune the game's shared and local settings alongside its tick and frame profiles.

## Unreleased

- A game can use the versioned SDK through one dependency line. The default uses the released
  wgpu backend, with `pinned-metal` and the two template patches available for the native Mac paths.
  `thrum check` explains how to restore the pin without discarding the game's lockfile.
  In a Cargo workspace it reports the selected game's backend, not a sibling package's.
  The web runner never requires the Mac patches.
- A repeat `thrum run`, `serve` or `check` of an unchanged game compiles nothing: the rules check
  no longer changes what the game's build is keyed on, so Cargo finds every unit fresh.
- The workspace's default capture configuration no longer pulls SHA-2 assembly into
  Linux, Windows, or WebGPU builds. Default Mac builds still compress qualification spools.
- A rule that only enables, disables or moves an entity is followed by the query overlap check
  (`T0303`), and a refused or panicking glyph callback no longer makes the next step panic;
  a panicking glyph callback's error carries the panic's message.

## 0.1.0

- `thrum mcp` lets an agent start a development game offscreen, in a Mac
  window or in Chrome, then read and edit its committed world, drive input
  and time, read settings and profiles, and get submitted pictures with
  their tick endpoints. See the [agent guide](../../docs/sdk/agent.md).

- Standalone authoring commands and embedded 2D and platformer templates.
- The tool resolves the game's SDK source before cooking assets or building.
