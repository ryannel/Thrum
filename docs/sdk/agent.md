# Look into a running game with an agent

From your game's folder, start the Model Context Protocol (MCP) server.

```sh
thrum mcp
```

Set your MCP client's command to `thrum`, its argument to `mcp`, and its
working directory to the game. It uses standard input and output, so a client
starts it directly and talks to it without a port or a browser extension.
The tools connect to a development game that this server starts, or attach to
a running game's loopback tools server with `target: "attach"`.
They are not part of an exported game.

| Tool | What to ask it for |
|---|---|
| `start`, `stop` | Start paused for solo (`target` of `offscreen`, `mac-metal`, or `chrome-webgpu`), start a live match with `host: true` or `join: "<ticket>"`, or attach to a running tools server with `target: "attach"` and `tools_url`. Stop releases the game or detaches. |
| `check` | Validate the game in this folder. A rules finding gives its code, source span and suggested fix. This checks source on disk, not the running world. |
| `status` | Read the pause state, committed tick and game tick. A paused edit can commit without advancing the game tick. |
| `entities`, `entity`, `resource` | Copy committed fields, with the read's tick. Filter a bounded entity list by prefab or component, then use an entity's stable ID to read its fields directly. |
| `watch_entity`, `events`, `unsubscribe` | Subscribe for committed reads by entity ID, drain the recent events, and retire the subscription. Use the ID of the subscription response to stop it. |
| `settings` | List values, ranges and owners. Set by key with `operation` of `set`. Local values affect one screen. Shared values enter the world at the reply's committed tick. |
| `input` | Hold, press, release or steer a registered action on a seat. Supply `ticks` to queue a timed action while paused, then step the ticks that consume it. |
| `time` | Use `operation` of `pause`, `resume`, or `step`. A step takes `ticks` from zero through 120. |
| `edit` | Admit a component edit, a resource edit, a spawn or a despawn. The reply names the commit. This does not rewrite source. |
| `picture` | Read the next ordinary submitted image as a PNG, with the session, submission, two committed ticks and fraction. A running frame can be between two reads. In a paused session without a window the fraction is one. |
| `trace_input` | Follow one committed tick through UI, rules and screen changes, with an optional pair of submitted pictures. |
| `profile` | Start or stop timing rules and frame passes. Start with `operation` of `start`, then drain samples with `events` while the game commits ticks and submits pictures. Stop with the subscription ID. |
| `network` | In a match, read (`operation: "get"`) or set (`operation: "set"`) one-way `delay_ms`, `jitter_ms`, and `loss_ppm` (optionally for a `seat` on the host) and read live RTT, loss, ticks ahead, and corrections. |
| `log` | Drain coded dev-link errors since the last log read. |

## Trace a key press or touch

Use the committed tick from `status` or `time`. A solo development session
retains recent input automatically. Call `trace_input` with
`{"tick": 42, "pictures": true}` while the game stays open. From the game
folder, `thrum trace --live --tick 42` connects to the same loopback server as
`thrum tools`. It reads the retained recording, detaches when finished and
leaves the game running. It uses the running game's target by default.

Read `recording.first_tick` and `recording.latest_tick` in `status` for the
inclusive range. It is empty until a tick commits. The session keeps the
current segment and its predecessor. Each segment ends at 4,096 ticks or
65,536 screen observations, whichever comes first. A world reload starts
a new range. The image itself is the starting state, so trace the next
committed tick. Save a recording from launch with `--record` if you need a
longer history, including screen interactions before the retained range.

To trace a saved run, add `"recording": "roof.thrum-rec"` or use the command line in the game
folder.

```sh
thrum trace --live --tick 42 --input key:Space --pictures target/live-trace
thrum trace roof.thrum-rec --tick 42 --message-format=json
thrum trace roof.thrum-rec --tick 42 --input key:Space --pictures target/trace
thrum trace roof.thrum-rec --tick 42 --web --pictures target/web-trace
```

The optional `input` argument accepts `key:Space`, `pad:South`, `click:420,260`
and `touch:180,640`. Use `width` and `height` in pixels for a probe
(`--width 960 --height 540` on the CLI). The requested extent applies to both
endpoints, including the control layout, and defaults to 960 × 540. A matching press selects its recorded
contact. The pad witness attributes changes to the button that moved. An
unmatched press tries a different input on an isolated replay. It replaces
the displaced frames' commands, offer replies, pause and scene requests while
keeping independent commands and earlier work in the queue. A trigger
probe sets its travel to one and keeps the other pad controls in place.
Check `routing.source` before drawing conclusions. A value of `probe` means the
digest can differ from `recorded_digest`. A value of `admitted_recording` means
only admitted actions and commands were available. For example, with a paused
MCP session, send a timed press (`"ticks": 1`), step once and trace the returned
tick without an `input` argument. A physical key probe instead tests how that
screen handles the key, including any pause gate.

Read `routing` for the hit control, suppression reason, frame handlers and
action transitions. Then follow `rules` in scene order to see which rules ran,
which maps they borrowed, and their writes. A map borrow identifies the bound
fields the rule could read. In `screen.changes` a sprite, shape, tile or temporary effect has
`world_bounds` (left, bottom, width, height in world units) and `bounds` (left,
top, width, height in viewport pixels) for its extracted quad. A transparent
margin can make the changed pixels occupy less of the screen than the quad.
A `sound/<entity>` entry describes a continuing voice. The `sounds` and
`rumble` lists contain requests made across this input and its resulting picture.
With pictures, `screen.pixels` compares the two submitted frames at
fraction one. Its bounds are inclusive left, top, right and bottom pixel
coordinates, or null if nothing changed. MCP returns the earlier image first.
Each frame includes the SHA-256 of the submitted PNG. The CLI returns both paths
and preserves earlier pictures when another probe changes the same tick.
Use `target` of `chrome-webgpu` to replay a saved file in Chrome. The default
follows the owned session, or uses offscreen Metal.

Use the same rules as the recording. `T0901` means the tick is outside the
recorded interval, `T0902` means the source is missing or incompatible, and
`T0903` means the probe or arguments are invalid. After reloading, choose a
commit after the new baseline. Record longer investigations with `--record`.

## Find a slow rule in a crowd

Build the 2,000-entity [crowd from the tools-page chapter](tools.md#find-out-what-is-slow).
Start it offscreen and ask for the `enemy` prefab. Start a profile, step
several ticks, and use `events` to collect the rule and frame events. Rule
rows identify the scene, phase, rule and elapsed nanoseconds. Compare the
rows within several ticks. The `redundant_scan` rule should dominate the
rule table without a corresponding increase in a render pass. It only
writes `Scratch`, which no gameplay rule reads. Stop the subscription and
the game, remove that rule from the schedule, and repeat the same steps.
Use a picture and committed reads to verify the crowd still moves as before.

If a moving object is missing from a picture, subscribe before taking it.
Use the committed reads from the two ticks alongside the PNG. The position
is the older position plus the reported fraction of the difference to the
newer one, unless the game deliberately cuts the object's presentation
history. A setting or edit acknowledged before a picture request is in
the newer commit named by that picture or an earlier commit.

## Dev link messages

The dev link is separate from MCP. The tool and the game exchange UTF-8
JSON lines. The Mac process connects back over loopback. Chrome exchanges
the same lines through the game server. This protocol is version **1**,
reported by `status`. Requests have unsigned `id` and string `request`
fields. Omitted optional fields are shown with `?`. A field path is a
list of nested field names.

| Request (v1) | Fields after `id` and `request` | Result |
|---|---|---|
| `status` | — | `version`, `paused`, `game_tick`, `profile_work` |
| `picture` | — | `submission`, `device_generation`, `world_epoch`, `timeline`, `older_tick`, `newer_tick`, `fraction`, `extent`, `png` (base64) |
| `reload_shader` | `shaders` | Replace WGSL sources by asset name on the kept device. A refusal keeps the prior pipeline. |
| `trace_recording` | `tick`, `offset` | A UTF-8 recording fragment and `complete`. Start at byte zero, then advance by the fragment's byte length. |
| `trace_prepare` | `tick`, `input?`, `viewport` | On the private replay, reconstruct the submitted interface and stop one commit before the requested tick. |
| `trace_commit` | — | On the prepared replay, observe one commit and return the input, rule and screen report. |
| `catalog` | — | `prefabs`, `components`, `resources` |
| `census` | — | `prefabs` (counts), `unassigned` |
| `entities` | `group`, `has?`, `components?`, `limit` | List of rows with `entity` and `components` |
| `entity` | `entity`, `components?`, `field?` | Entity row, or a requested field |
| `resource` | `name`, `field?` | Resource fields, or a requested field |
| `watch_entity` | `entity`, `components?`, `field?` | Acknowledgement, then entity events |
| `watch_profile` | — | Acknowledgement, then profile and frame events |
| `stop` | `subscription` | Acknowledgement of the retired watch |
| `set_component` | `entity`, `name`, `field`, `value` | Acknowledgement at the admitting tick |
| `set_resource` | `name`, `field`, `value` | Acknowledgement at the admitting tick |
| `spawn` | `prefab` | Acknowledgement at the admitting tick |
| `despawn` | `entity` | Acknowledgement at the admitting tick |
| `settings` | — | Control declarations and values with `owner` on each control |
| `set_setting` | `key`, `value` | Acknowledgement at the admitting tick for shared values, immediate for local values |
| `input` | `seat`, `map`, `field`, `edit`, `ticks?` | Acknowledgement that the input was queued |
| `pause` | — | Acknowledgement of pause |
| `resume` | — | Acknowledgement that resume was queued |
| `step` | `ticks` | Acknowledgement after stepping |
| `network` | — | Current link conditions and live RTT, loss, ticks-ahead and corrections |
| `set_network` | `delay_ms?`, `jitter_ms?`, `loss_ppm?`, `seat?` | Updated link conditions and live metrics |
| `take_reload_handoff` | — | Serialized solo world image and scene-entry handoff for a live code reload |
| `code_reload` | `library` | Load a rebuilt native game library in place into the running host, preserving the world when compatible |

`group` uses `by` of `prefab` or `component` with `name`, or
`unassigned` without `name`. Input `edit` uses `kind` of `hold`,
`release`, `press` or `steer`. Steering takes a numeric `x` and optional
`y`. A steering value for a heading is in turns. A timed hold or steer
lasts 1 to 120 eligible game ticks. A press takes one tick, and a release
has no duration. A paused edit does not consume any of those ticks.

A success reply has `id`, committed `tick` and `result`, with `null`
for an acknowledgement. A refusal has `id`, `tick`, `error` and
`error_code`. Invalid envelopes can instead return an unaddressed
`error`. Subscription messages reuse the watch ID and add `event`:

| Event (v1) | Fields beyond the reply envelope |
|---|---|
| `entity` | A committed entity row or field in `result`, or `null` if gone |
| `profile` | `result.rules` with `scene`, `phase`, `rule` and `nanos`, and `result.prefabs` with counts |
| `frame` | `result.frame` with `tick`, `submission` and profiled pass `rows` |
| `open_tools` | No reply envelope. The game's tools key asks the tool to open its local page. |
