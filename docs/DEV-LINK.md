# The dev link

Making your own game? Start with [Make a game with Thrum](sdk/README.md).

What `thrum mcp`, `thrum tools` and `thrum trace --live` say to a running game, for whoever changes either end
(`crates/thrum/src/dev/wire.rs`). It is separate from MCP. The tool and the game exchange UTF-8 JSON lines. The Mac process connects back over loopback. Chrome exchanges
the same lines through the game server. This protocol is version **1**,
reported by `status`. Requests have unsigned `id` and string `request`
fields. Omitted optional fields are shown with `?`. A field path is a
list of nested field names.

| Request (v1) | Fields after `id` and `request` | Result |
|---|---|---|
| `status` | — | `version`, `scene`, `paused`, `game_tick`, `sound`, `profile_work`, `frame_cost_work`, `frame_costs`. A drawn 3D game adds `look`: `parts`, each with `part`, `asked`, `chosen` and `why`, `lamps`, with `shown`, `left_out` and `most`, and `rate`, with `governed` and, when it is, `screen_hertz`, `pictures_a_second`, `picture_may_take_ms`, `order`, `gave_way`, `all_given`, `limited_by` and `why`. A game that goes on from a take adds [`turn`](sdk/compare.md#play-two-versions-side-by-side) |
| `picture` | `step?`, `show?`, `fresh?`, `starts?`, `size?` | `session`, `submission`, `device_generation`, `world_epoch`, `timeline`, `older_tick`, `newer_tick`, `fraction`, `extent`, `png` (base64), and `physics` if it is shown |
| `show` | `show` | An empty reply, and every picture from then on has those layers over it. `status` lists under `shows` what the game has |
| `frame_costs` | `operation?`, `gpu?`, `session?`, `submission?` | `start` and `stop` acknowledge with `armed`. A read (the default) returns the [frame cost report](sdk/why.md#read-what-a-frame-cost) of one pictured submission. |
| `pixel` | `x?`, `y?`, `entity?`, `show?`, `parts?` | [What the pixel is](sdk/why.md#ask-what-a-pixel-is), or without a place what the person points at. `parts` adds [why it looks as it does](sdk/why.md#ask-why-it-looks-as-it-does). A long answer sends `progress` messages first. |
| `reload_content` | — | Rebuild the content catalog with the running game module at the next frame boundary. |
| `reload_shader` | `shaders` | Replace WGSL sources by asset name on the kept device. A refusal keeps the prior pipeline. |
| `reload_engine_shaders` | — | On a Mac, reload the engine's own saved shader files. The reply gives `files` and `outcome`, or null when none changed. An error gives `place`: `file`, `line` and `column`. |
| `reload_effects` | `effects` | Replace particle effect specs by asset name on the kept device, taking effect in the next picture. |
| `trace_inspect` | `tick`, `input?`, `viewport` | Replay retained input on an independent world with the loaded game code. Available when status reports `recording.inspect`. |
| `trace_range` | `tick`, `ticks` | Return the initial controls, changes and verified digests for 1 to 120 consecutive retained ticks when `recording.inspect` is true. |
| `trace_recording` | `tick`, `offset`, `from?` | A UTF-8 recording fragment and `complete`. Start at byte zero, then advance by the fragment's byte length. With `from`, the recording also holds the world at that tick, which can be a reload's own tick. |
| `trace_prepare` | `tick`, `input?`, `viewport`, `digests?` | On the private replay, reconstruct the submitted interface and stop one commit before the requested tick. A recording with no commit shows its root. With `digests`, return the digest computed at each tick reached. |
| `moment` | `tick?`, `seconds?` | The world at least `seconds` (30) before `tick`, for a tool that keeps the play from there: `from`, `to`, `digest`, `seed`, `tick_rate` and `handoff` |
| `go` | `tick` | Stand at a tick that was played: `tick`, `digest`, `first_tick`, `latest_tick` |
| `take_over` | — | Forget what was played after this tick. The same fields as `go` |
| `say` | `text` | Show the person a line over the game for five seconds |
| `trace_commit` | — | On the prepared replay, observe one commit and return the input, rule and screen report. |
| `catalog` | — | `scene`, `scenes`, `prefabs`, `unassigned`, `components`, `resources`, `actions`, `settings`, as [the tool](sdk/agent.md#find-your-way-around) returns them |
| `world` | — | `digest`, `resources` by name, and `entities` by ID, each with its `prefab` and `components`. After 512 entities `unread` counts the rest. `experiment` compares two of them. |
| `census` | — | `prefabs` (counts), `unassigned` |
| `entities` | `group`, `has?`, `components?`, `limit` | List of rows with `entity`, `has` and `components` |
| `entity` | `entity`, `components?`, `field?` | Entity row with its `has`, or a requested field |
| `resource` | `name`, `field?` | Resource fields, or a requested field |
| `minds` | `entity?` | `minds`, each with `entity`, `name` and, as far as it has them, `order`, `going`, `knows`, `looks` and `before`, and `of`, how many there are |
| `figure` | `entity?`, `worst?` | `figures`, each with `entity`, `name` and `picture`: `clip`, `act`, `speed`, `facing`, `in_air` and `feet`, or null while it is not drawn; `of`, how many there are; and with `worst` as many steps, the worst first, each with `foot`, `clip`, `act`, the ticks it was down `from` and `to`, and its `slide` and `gap` in metres with their `tick` |
| `listen` | `seconds?`, `ticks?`, `only?` | `wav`, what was heard as a WAV file in base64, with the report inside it. Without `seconds` it is of the last `ticks` stepped, or of ten seconds. With `only`, of the sound that `listen_to` named |
| `listen_to` | `sound` | Acknowledgement. This sound is heard by itself from now on, until the next `listen` |
| `watch_minds` | — | Acknowledgement. The game draws what everybody has in mind over its picture until this is stopped |
| `watch_entity` | `entity`, `components?`, `field?` | Acknowledgement, then entity events |
| `watch_profile` | — | Acknowledgement, then profile and frame events |
| `watch_pointing` | — | Acknowledgement, and the pointer picks things until this watch is stopped. `pointed` events with `chosen` and `answer`, and `pointing` with `on` false when the person ends it |
| `stop` | `subscription` | Acknowledgement of the retired watch |
| `set_component` | `entity`, `name`, `field`, `value` | Acknowledgement at the admitting tick |
| `set_resource` | `name`, `field`, `value` | Acknowledgement at the admitting tick |
| `spawn` | `prefab` | Acknowledgement at the admitting tick |
| `despawn` | `entity` | Acknowledgement at the admitting tick |
| `settings` | — | Control declarations and values with `owner` on each control |
| `set_setting` | `key`, `value` | Acknowledgement at the admitting tick for shared values, immediate for local values |
| `scene_values` | — | `scene`, and as `controls` the numbers of a running 3D scene's sky, camera and look. A frame function that takes the same value is named in `set_by` |
| `set_scene_value` | `key`, `value`, `scene?`, `hold` | `key`, and the `value` that was stored: one outside its range moves to the end. The scene has it again when it starts anew or the code is reloaded, unless `hold` is false. It is true if left out |
| `made` | `entity?` | The line that made an entity as `made`, how many came from it as `of_line`, its `prefab` and `of_prefab`. Without `entity`, the lines that gave the running scene its `sky`, `camera` and `look` |
| `input` | `seat`, `map`, `field`, `edit`, `ticks?` | Acknowledgement that the input was queued |
| `screen` | `click?`, `choose?`, `key?`, `pad?`, `with_pad?`, `left_stick?`, `right_stick?`, `triggers?`, `pointer?`, `ticks?` | What the screen says after the act, with what each press did |
| `pause` | — | Acknowledgement of pause |
| `resume` | — | Acknowledgement that resume was queued |
| `step` | `ticks` | Acknowledgement after stepping |
| `mark` | — | A paused solo cursor, digest and maximum rewind distance in ticks |
| `rewind` | `mark?` | Digest and distance rewound to the most recent mark |
| `network` | — | Current link conditions and live RTT, loss, ticks-ahead and corrections |
| `set_network` | `delay_ms?`, `jitter_ms?`, `loss_ppm?`, `seat?` | Updated link conditions and live metrics |
| `take_reload_handoff` | — | Serialized solo world image and scene-entry handoff, with the committed pause state, digest and seed |
| `code_reload` | `library`, `pass` | Validate a checked native game candidate before handing over the world. |

`group` uses `by` of `prefab` or `component` with `name`, or
`unassigned` without `name`. Input `edit` uses `kind` of `hold`,
`release`, `press` or `steer`. Steering takes a numeric `x` and optional
`y`. A steering value for a heading is in turns, and
an aim takes its yaw as `x` and its pitch as `y`, both in turns. A zoom takes how many
times larger things are drawn as `x`. A timed hold or steer
lasts 1 to 120 eligible game ticks. A press takes one tick, and a release
has no duration. A paused edit does not consume any of those ticks.

While the game is paused, a hold, press or steer without `ticks` is refused with
an error that names `ticks`, and nothing of it is kept. A steer of a heading, an aim or
a zoom is the exception: it is taken at the next tick either way. An action whose map
belongs to a context that is not open, such as play under a menu, is ignored as
a key would be. Release a hold or steer that was ignored before you send it
again.

A success reply has `id`, committed `tick` and `result`, with `null`
for an acknowledgement. A refusal has `id`, `tick`, `error` and
`error_code`. A request the game cannot read is refused under its own `id` with
the code `invalid-request`. Only a line with no `id` gets an unaddressed `error`. Subscription messages reuse the watch ID and add `event`:

| Event (v1) | Fields beyond the reply envelope |
|---|---|
| `entity` | A committed entity row or field in `result`, or `null` if gone |
| `profile` | `result.rules` with `scene`, `phase`, `rule` and `nanos`, and `result.prefabs` with counts |
| `frame` | `result.frame` with `tick`, `submission` and profiled pass `rows` |
| `open_tools` | No reply envelope. The game's tools key asks the tool to open its local page. |
