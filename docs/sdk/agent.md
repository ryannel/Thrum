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
| `profile` | Start or stop timing rules and frame passes. Start with `operation` of `start`, then drain samples with `events` while the game commits ticks and submits pictures. Stop with the subscription ID. |
| `network` | In a match, read (`operation: "get"`) or set (`operation: "set"`) one-way `delay_ms`, `jitter_ms`, and `loss_ppm` (optionally for a `seat` on the host) and read live RTT, loss, ticks ahead, and corrections. |
| `log` | Drain coded dev-link errors since the last log read. |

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
