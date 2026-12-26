# Paired timing

`scripts/paired_timing.py` says which of two versions of the engine draws faster on a named walk, or that the run cannot
tell. Use it before you claim that a change gives a player more frames. It is a tool and not a gate: no result fails a
check.

| You want to time | Use |
|---|---|
| Two versions, two settings or a shader edit against each other | This page |
| One picture of a 2D game, part by part | `thrum mcp`'s `frame_costs` ([what a frame cost](sdk/why.md#read-what-a-frame-cost)) |
| How long a new game or a saved change takes to show | `python3 scripts/iteration_bench.py` ([what it times](plans/PLAY-REVIEW/DESIGN.md#the-wait-for-a-change)) |
| How long an agent waits for each call while it makes a 3D game, and what it reads | `python3 scripts/agent_bench.py`, whose `--compare` sets two results side by side |
| Weather, at play speed on the Mac and in Chrome | [Weather in play](CAPTURE.md#weather-in-play) |

[The performance policy](design/AI-PERFORMANCE.md#proving-a-gain) says when a gain is worth keeping.

## Why it works this way

On a Mac that other builds share, two separate runs of one build differed by 5 to 7 ms on the river walk (22 December
2026, M3 Max). That is more than most changes are worth, so comparing a run from before with a run from after says
nothing.

- **The two versions take turns.** Both draw the same frame at the same place and size, first one leading and then the
  other, and the GPU finishes one before the next starts. The load falls on both.
- **They are two programs,** because two builds cannot share one. Two settings of one build are the same program started
  twice.
- **The first version is also timed against a copy of itself.** What that comparison shows is noise by definition, so it
  is the smallest gap the run can claim.
- **The run ends on the copy's evidence, never on the answer,** so it cannot stop on a lucky lead.
- **Neighbouring pairs are resampled together,** ten at a time, because load comes in stretches. The arithmetic is in
  `crates/thrum-bench/src/paired.rs`.

What lost: more repeats of separate runs, because the load drifts between them by more than the effect; a quiet Mac for
each comparison, which stops everybody else; and two versions held in one program, which cannot compare two builds.

## Time a change

Commit your change or leave it in the checkout. Make a checkout of `main` once, then time the two:

```sh
git worktree add --detach tmp/paired-timing/main origin/main
python3 scripts/paired_timing.py time --walk forest --first tmp/paired-timing/main --second .
python3 scripts/paired_timing.py time --walk forest --recipe apple-tile --first tmp/paired-timing/main --second .
```

The command builds both checkouts, cooks each one's content with its own cooker, and prints the report. It also takes
the `gpu` lock for the turns by itself, so don't wrap it in a lock yourself. Update the checkout of `main` with
`git -C tmp/paired-timing/main checkout --detach origin/main`. Both checkouts must hold this command. It looks for this
page in each, so if the page moves, timing refuses every checkout. The first forest run on a Mac restores its plants
with Blender, which takes about three minutes and is then kept.

| Walk | What it is | Frames |
|---|---|---|
| `forest` | 25 seconds along the bank of the forest pond, through grass, shrubs and trees | 251 |
| `valley` | `examples/v1-game/routes/moving-v1.json` | 181 |
| `exit` | `examples/v1-game/routes/exit-flythrough.json` | 226 |
| `river` | the 191 poses of the river bend | 191 |

Every tick of the world runs. The forest and the exit route show every sixth tick and the valley every second, so work
that is spread over several frames, such as refreshing distant shadows, costs more in each of these frames than at the
walk's full rate.

- `--recipe portable` or `--recipe apple-tile` chooses the Mac recipe, with TAAU or MetalFX to match, and `--sun-hour 7`
  the Sun's hour.
- `--second-set THRUM_CULLING=direct` launches the second version with a setting. With no `--first` or `--second` both
  are this checkout, so that compares two settings of one build. A `THRUM_` variable set in your shell is dropped, so
  give every setting this way.
- The output is 2560 × 1440 drawn at 50% on each axis. `--output` and `--scale` change that.
- `--seconds` is the longest time to take turns, 300 by default.

## Time shader edits without a build

`--variants` times edits of the shaders against the shaders as they are. The program is built once, and each variant
applies its edits when it starts, so another trial costs only its turns:

```sh
python3 scripts/paired_timing.py time --walk river --recipe apple-tile --sun-hour 17 --resolve 0.1 --variants edits.toml
```

```toml
[[variant]]
name = "no sample mask"

[[variant.edit]]
find = "    @builtin(sample_mask) coverage: u32,\n"
replace = ""

[[variant.edit]]
find = ", 0xffffffffu)"
replace = ")"
```

- The edits apply in order to the whole text of each shader, after its files are joined, and to every place that holds
  the text. A variant with an edit that no shader of the scene holds is refused, because its time would be the stock
  time.
- A trial that doesn't compile ends the run with the compiler's message, which names the shader.
- Give several `[[variant]]` tables to time them in one run. They share the copy, and each has its own report.
- A development build of an SDK game takes the same edits with `--thrum-shader-edits FILE`, beside `--thrum-costs`,
  `--thrum-paired` or `--thrum-shot`. The file holds each `find` and `replace` in turn with a zero byte between them.
- `--first` and `--first-set` choose the checkout and its settings. `--variants` takes the place of the second version.

## Read the answer

The gap is the median of the paired differences in whole-frame GPU time, second minus first, with the 95% confidence
interval of that median. The run also times the first version against a second copy of itself. **What the run can
resolve** is the end of that copy's interval that lies further from zero.

- **Faster** or **slower**: the whole interval of the gap lies beyond what the run can resolve.
- **Cannot tell**: it does not. If there is a gap, it is probably smaller than what the run could resolve, or the Mac
  was too busy. It never means that the two are equal. Try a longer `--seconds`, or a calmer moment.

Trust the size of a gap only when the run resolves well under a millisecond. On a crowded Mac a run that resolved 1.58
ms put a gap of 1 ms at 5.63 ms, with an interval of 2.18 to 8.88 ms. The interval covers the load that the run met, not
the load it would have met at another time.

The run stops when it can resolve half a millisecond (`--resolve`) or when its time is up, and says which. Don't repeat
a run until it gives the answer you hoped for. Take a longer one instead.

The report also gives each version's build, settings, own median GPU and processor time, draw calls and peak memory, and
the frames counted and the load. Subtracting the two own medians does not give the gap. Versions that drew a different
number of frames, or a frame at another pose or size, are refused by name. A program that stops answering ends the run
with its name instead of a figure. If it says that a command buffer failed, the GPU dropped its work, probably because
memory ran short: two river programs hold about 26 GB between them. Run it again when less is running.

The gap is in the whole frame and not in one pass. The GPU runs work side by side where it can, so a pass that nothing
waits for can grow without the frame taking longer.

A table of the walk's parts follows the reports, and `parts.md` keeps it. The river's are the hold, the walk and the
look up at the sky, and another walk is given in quarters. It gives medians without an interval, so use it to see where
a gap lies and not to decide whether there is one.

**What it cannot tell.** It times drawing, one frame at a time with nothing else in flight. It does not say how steadily
frames reach a display, its memory is not a game's, and it does not time Chrome, where a page can't wait for its GPU
without changing the result. The river program doesn't count its draw calls.

**Dead code beside it.** `record.rs`, `report.rs` and the `report` command in `crates/thrum-bench` summarise a record
that no script writes any more. Don't build on them.

## The exchange

Any program that draws numbered frames can be timed. The driver starts it, writes one JSON message on each line of its
standard input, and reads one reply for each. A reply is one line of standard output that starts with `paired-timing `.
Other lines are ignored, so a program may still print.

| Message | What the program does | Reply after `paired-timing ` |
|---|---|---|
| `{"prepare":{"walk":"river","output":[2560,1440],"scale_percent":50,"sun_hour":null}}` | Loads everything, settles on the first frame | `{"prepared":{"frames":191,"settings":{"recipe":"portable"}}}` |
| `{"draw":0}` | Draws that frame and waits until the GPU has finished with it | `{"finished":{"frame":0,"pose":[1.0,2.0,3.0],"output":[2560,1440],"drawn":[1280,720],"gpu_ms":8.4,"cpu_ms":2.1,"draw_calls":{"main":120}}}` |
| `"stop"` | Exits with status 0 | none |

- Frames come in rising order from zero to `frames` − 1. Each launch draws the whole walk once, unless the plan sets
  `"shares": 2`. Then each launch draws every second frame and the next draws the rest.
- Everything on the walk follows from the frame number. Never read the wall clock, or the two programs draw different
  worlds.
- `gpu_ms` is the whole frame's time by the GPU's own timestamps, from the first pass to the end of the output. Report
  every frame, however slow.
- `pose` is any list of numbers that fixes the camera, in the same order in both versions.
- `draw_calls` and `settings` may be left out. `draw_calls` holds counts by names of your own.
- If the program can't go on, it replies `{"failed":"why"}`.

A Rust program can use `thrum_bench::paired::exchange`: implement `Program` and call `serve`. For an engine host,
`thrum_test_support::paired::Stage` opens the device and an offscreen output, draws one frame and returns its GPU time.
[`examples/water/examples/paired_river/river.rs`](../examples/water/examples/paired_river/river.rs) is a whole program
built from the two.

To time programs that `scripts/paired_timing.py` doesn't build, write a plan and run
`cargo run --release -p thrum-bench -- pairs plan.json <folder>` under the `gpu` lock:

```json
{
  "versions": [
    {"name": "before", "build": "abc123", "command": ["/path/before"], "folder": "/tmp", "variables": {}},
    {"name": "after", "build": "def456", "command": ["/path/after"], "folder": "/tmp", "variables": {}}
  ],
  "walk": {"walk": "my walk", "output": [2560, 1440], "scale_percent": 50, "sun_hour": null},
  "resolve_ms": 0.5,
  "seconds": 300
}
```

To hold more versions against the first in the same run, list them under `"others"`. Each gets a report of its own, in
the folders `2`, `3` and so on, and they share the copy's launches.

A game made with the SDK is already such a program. Launch it with `--thrum-paired WALK --thrum-scene 'Town'` and it
draws the first four seconds of that scene two pictures a tick, so one plan times two builds of any game, or one build at
two sizes. `examples/town` and `examples/lamplight` are there to be timed this way.

Its replies say more than the driver reads, for a script of your own that writes the lines above:

- `finished` has `passes`: when each pass began and ended, in nanoseconds from the first one's beginning. Passes overlap,
  so what one costs the picture is not its length but how far it moves the end.
- `{"run":1200,"rate":120}`, after `prepare`, plays instead of measuring. A picture is started for each refresh of a
  display that turns 120 times a second, as in play, with two at most under way. The reply `{"ran":{...}}` lists the
  refreshes that got no picture of their own in `skipped`, each picture's time from its refresh to its end in `each_ms`,
  and how often the program itself was more than 2 ms late in `woken_late`. It needs no display and shows whether a scene
  keeps up, on a Mac where nothing else runs.

**To compare what two versions draw,** set `THRUM_PAIRED_PICTURE` to a file. The river and the walks then write each frame
they draw to it as rows of RGBA bytes, before they reply. Draw each version against itself first: the clouds, the
exposure and the ray-traced light settle a little differently each time, and that difference is the least that counts.

The folder then holds `report.md`, `report.json`, every frame in `record.json`, and what each program printed on
standard error.
