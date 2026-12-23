# Engine-output capture on Mac

`scripts/capture_v1_runtime.py` records the ordinary V1 game through the renderer's submitted-output tap.
It requires a real Metal adapter, Python 3, Swift/CoreGraphics for a read-only permission preflight and
FFmpeg/FFprobe and the `zstd` CLI (independent source verification). It never requests Screen Recording permission or changes console lock. Unavailable hardware
and incomplete intervals fail explicitly.

Build and cook in this worktree:

```sh
rustup run stable cargo build --locked --offline --release -p v1-game
rustup run stable cargo build --locked --offline -p thrum-cook
target/debug/thrum-cook cook examples/v1-game/assets/showcase tmp/t2-capture-m0/valley
```

Set `ORCHESTRATE_LOOP` to the `build/scripts/agent_loop.py` beside the installed orchestrate
`build-milestone` skill directory. This location comes from the active skill installation.
Run the cooked noon pan with a new output directory:

```sh
python3 "${ORCHESTRATE_LOOP:?Set ORCHESTRATE_LOOP to the installed orchestrate build/scripts/agent_loop.py}" lock gpu --worktree . -- python3 scripts/capture_v1_runtime.py --binary target/release/v1-game --store tmp/t2-capture-m0/valley --output tmp/t2-capture-m0/pan --case pan --mode realtime
```

The explicit `--worktree .` also works around this installed lock script's parsing of the command separator.
Do not run compilers, cookers or other disk-heavy jobs concurrently with qualification/cost runs; the GPU lock
does not serialize disk traffic.

## Unattended AppKit windows

Engine captures that already run offscreen stay offscreen. A game run that does not test its window runs
off-screen, such as a sound, simulation or rules proof: use the SDK's MCP server, whose `start` defaults to the
`offscreen` target, `thrum shot <file>`, T2 engine capture, or a test on `thrum-app`'s off-screen adapter. These
need no display and run while the Mac's display sleeps. `background_launch.py` is for runs that need the real
window, surface presentation, cadence or a screen recording. When a check needs the actual Mac window and
surface, run it without taking over the desktop. Build first: a lease never spans a build, because it holds a
run area and keeps the display awake. `thrum run` builds its game before it opens the window, so
`scripts/lease_build.py prebuild` runs the same command and stops it once the game is built:

```sh
cargo build --locked -p v1-game
python3 scripts/background_launch.py -- cargo run --locked -p v1-game
(cd /path/to/game && python3 /path/to/thrum/scripts/lease_build.py prebuild -- thrum run)
python3 scripts/background_launch.py -- sh -c 'cd /path/to/game && exec thrum run'
```

A check script that leases around `thrum run` or MCP's `start` calls `lease_build.prebuild` before the lease and
runs the tool with `lease_build.guard`, which stops and fails a leased run whose first build compiles anything.
The game build ends with the executable or, for the two-part Mac host, the game library in
`thrum-mac-reload`. Compiling a probe or another library leaves the guard in force. Subsequent
rebuilds requested by a warm edit are recorded separately.

Every unattended window shares one virtual display, `Thrum Shared Display`: one constant identity
(vendor, product, serial, name), one WindowServer UUID and one ColorSync profile, however many runs use it at
once or over days. Its 3456x2234-point HiDPI mode is split into four run areas of 1728x1117 points, two by two.
A lease holds one run area, and the wrapper passes it to the run in the value of `THRUM_DISPLAY`
(`Thrum Shared Display#area=N:x,y,w,h`); `thrum-app` places the run's windows inside that area, below the menu
bar, and refuses the shared display named without an area. When every area is held, a lease waits for the next
area a release frees; one that waits five minutes returns the deferred result (exit 75) naming the full display.

Only the display host creates the display. It is a per-user process (`scripts/display_host.py`) that the first
lease starts when none answers; it holds a lock and a socket in `~/Library/Application Support/Thrum/virtual-display/`,
records the display's UUID there, grants areas, and frees an area only once its run's processes and its
`virtual-display` helper are gone. Each lease's helper holds its connection to the host; if the host dies, every
helper ends its lease with the reason `display_gone`. A killed launcher, helper or host, or a restart, leaves
nothing the next lease must clean up. There is no Screen Sharing slot lock: leases from any session share the one
display.

**The display is kept until logout or restart.** Every display created leaves WindowServer asking the ColorSync
daemons for profiles for the rest of the boot, so the host never removes the display because no lease is held:
it keeps it, holding no sleep assertion and doing no periodic work, until the user logs out, the Mac restarts,
the host is killed or the stop command ends it. A boot in which nothing goes wrong creates the display once.

**The pointer guard keeps the owner's pointer off the display.** The shared display is an extended display that
nothing on the owner's screens shows, so a pointer that slid onto it was lost. `scripts/pointer_guard.py` is one
small per-user process, separate from the host: any lease, and the status command, start it when the shared
display is online and none runs, and it exits when the display leaves the display list. It shares no process,
lock or connection with the host, holds no assertion and shows no window, so a fault in it cannot end the host or
spend a creation, and a lease never waits on it or fails because of it (a lease whose guard cannot start says so
in a `pointer_guard_failed` row and goes on). It does two things. It moves the shared display, never an owner's
display, the main display or mirroring, so that the display meets the owner's displays at one corner point and
shares no length of edge with any of them; it chooses the main display's bottom-right corner, else the first free
one of bottom-left, top-right and top-left, and places the display only while no leased run's window is on it and
again after a reconfiguration leaves an edge shared. macOS keeps that corner-only arrangement (measured on 18
December 2026). Each placement runs in a short-lived child process, because a process that has configured a
display stops seeing later display changes (measured on 19 December 2026), and the guard must keep seeing them;
the child runs the source the guard loaded, so it still works after the checkout that started the guard is removed. A
placement macOS refuses is recorded and left alone until the arrangement changes, or for a minute when the
configuration returned an error, as it does while the displays sleep. A lease or the status command from newer
guard code ends a running guard from older code and starts its own. And a pointer
that still gets onto the shared display is moved to the nearest point of the owner's screens within a second,
button held or not; a pointer on an owner's screen is never moved. It needs no Accessibility, Input Monitoring or
Screen Recording grant. Its state is in `pointer-guard/` inside the host's folder.

**The display sleeper puts the display back to sleep once nothing needs it.** macOS restarts its own
display-sleep timer after every wake and every released hold, so runs spread through a night kept the built-in
panel lit between and after their holds. `scripts/display_sleeper.py` is one small per-user process, separate
from the host and the pointer guard: any lease, and the status command, start it when none runs, one kernel lock
admits one, and it lasts until logout or `python3 scripts/display_sleeper.py stop`. It shares no process, lock or
connection with the host or the guard, holds no assertion and shows no window, and a lease never waits on it or
fails because of it (a lease whose sleeper cannot start says so in a `display_sleeper_failed` row and goes on).
Its rule: it calls `pmset displaysleepnow` (an action, with no setting written, no root and no permission) once
all of these have held without a break for the **sleep margin** (30 seconds): the built-in panel is online and
lit and Screen Sharing is not connected; the system reports display sleep not prevented and no user activity
declared (its own state from `IOPMCopyAssertionsStatus`, which covers a lease, a sitting, a script's
`caffeinate` and the owner's film alike, never a row in the assertion list); the owner's last keyboard,
trackpad or mouse input is older than the **owner-away time**; and the **wake gate** is free. The owner-away
time is macOS's own display-sleep time for the current power source, read on every pass, so the sleeper never
darkens a display macOS would still keep lit for the owner; with display sleep set to never it does nothing.
The wake gate is one per-user kernel lock: a lease holds it from before it reads the panel's state until its
helper's assertion is active, and the sleeper holds it alone while it takes every reading again and makes the call, so
no lease starts into a panel that is going dark. It fails towards lit: a pass on which a reading cannot be
taken makes no call and is recorded. It does not fight: after three sleeps in ten minutes each followed within
ten seconds by a lit panel with no input from the owner and nothing holding it, it stands down until the
owner's next input. The lead changes the sleep margin, the gather time and the owner-away time in
`display-sleeper/settings.json` inside the host's folder, for example
`{"margin_s": 30, "gather_s": 60, "owner_away_s": 300}` (leave `owner_away_s` out for macOS's own time); the
running sleeper reads them on every pass. Each sleep and each standing down is one line of
`display-sleeper/sleeper.log`.

**A lease wakes the panel itself; a run that needs a real window takes a lease and wakes nothing itself.** A
lease that finds the built-in panel online and asleep, with Screen Sharing not connected, wakes it inside the
wake gate by declaring user activity under Thrum's name (`Thrum lease wake` in the power log), and starts its
command only once the panel reports lit; the declaration is released once its helper's assertion is active. If
one wake does not light the panel, the lease cycles the display once (`pmset displaysleepnow`, three seconds) and
wakes again; if it is still dark, the lease ends with exit 75 naming the built-in panel, before its command and
holding no area. A lease that finds the panel lit wakes nothing and never waits. **Gathering:** a lease that
has to wake the panel waits for the **gather time** (60 seconds, `gather_s` in `display-sleeper/settings.json`,
which the lead changes) counted from the first lease that asked, and every lease that asks meanwhile starts with
it on one wake; they start sooner when as many wait as the shared display has run areas, or when anything else
lights the panel. With `gather_s` at 0 a lease wakes and starts at once. A lease's limit counts from its start,
and its ready receipt gives `waited_s` and a `panel` row saying what it found and whether it woke the panel. A
waiting lease that is interrupted, or whose launching run is gone, leaves without its command and without holding
the others up. A nested lease, a lease with Screen Sharing connected and one with no built-in panel online neither
wake nor wait. A caller's own timeout should allow the gather time on top of its run.

**The night report says what lit the display.** `python3 scripts/night_report.py --from 2026-12-18T22:00 --to
2026-12-19T06:40` reads the power log (`pmset -g log`, or `--log` a saved copy) and gives the time the display
was on, how much of it something held the display (split into Thrum's leases, sittings and display holds by
name, other tools such as `caffeinate`, the owner's input and other apps), how many times it turned on, and the
time lit with no cause (on, display sleep not prevented, no user activity declared) as a total and its longest
stretch with when it began. The window holds when that longest stretch is at most the sleep margin plus 30
seconds. `--extract PATH` writes the window's events with each owner's class and no other app's name, as the
tracked night of 18 December 2026 in `tests/fixtures/platform-runtime-mac/` is kept.

**The display creation budget and the load gate.** Before each creation the host counts it in the boot's
creation record (`creations.json` in the same folder, keyed by the kernel's boot session UUID) and refuses once five
creations have been made this boot; a record it cannot read counts as a spent budget. It also reads how busy
`colorsync.displayservices` is (display-profile requests a second, from the unified log, without root) and
refuses at or above the threshold a spent budget would give, or when the reading cannot be taken. Neither applies
to a lease that finds the display already there. A refusal is answered to every waiting lease, which returns the
deferred result (exit 75) before any window opens, and the host exits; nothing retries. It looks like this:

```json
{"result": "deferred", "operation": "create the shared display", "reason": "display creation budget spent",
 "budget": 5, "creations": 5, "remedy": "Restart the Mac (or log out and in), ... Do not retry: ..."}
{"result": "deferred", "operation": "create the shared display", "reason": "ColorSync daemons overloaded",
 "reading": 9.65, "threshold": 1.39, "unit": "display-profile requests per second", "remedy": "Restart the Mac ..."}
```

The remedy is to restart the Mac (or log out and in); do not retry, kill a process, restart a daemon or delete
macOS's display records. The host also refuses, and creates nothing, when the display-list query does not answer
within 10 seconds or the display reports a UUID other than the recorded one.

**A failure is reported once, and costs at most one creation.** Any failure of a host after it starts (a helper
that exits nonzero, output that does not parse) is a refusal like those above: it names the failure and the host
log (`host.log` in the same folder), which holds the host's error output, and the waiting lease returns it. A
lease starts no further host once a host it waited on has counted a creation, even one that was killed and could
record nothing; a later lease starts a new one, which is counted and gated as usual. Leases started together
wait for the one host that wins the start race. A refusal that would come again for the rest of the boot (a UUID
other than the recorded one, or the display helper's own deferral) is held in the boot's record and returned to
every later lease without a creation until the Mac restarts; a display that did not appear in time is not held.

**A lease can tighten a running host.** Each lease states its own checkout's budget and threshold, and the host
applies the lower of each for the rest of the boot (kept in the boot's record, so a later host of an older
checkout applies them too). The host saves the limits before granting, including when they equal its own
limits. If it cannot read the record or save the required limits, the lease returns a deferral with the cause
and the host log's path. Nothing a lease states raises either limit. The status report gives the budget and
threshold in force and where each came from.

- `python3 scripts/display_host.py status` gives the boot's creation count, the budget, the last reading and
  threshold, and the running host's process, display, areas, and the checkout and commit it started from. Its
  `pointer_guard` part says whether a pointer guard is running (starting one if the display is online and none
  is), how the shared display is placed (`touch` is `corner` when it meets the owner's displays at one point), any
  recorded refusal, and how many times the guard has returned the pointer. Its `display_sleeper` part says whether a display sleeper is running
  (starting one if none is), the sleep margin, gather time and owner-away time in force, what it is waiting for,
  its last sleep or refusal with the reason, and in `leases_waiting` each lease gathering for the panel with when
  it asked and when it starts at the latest.
- `python3 scripts/display_host.py stop` ends the host and removes the display, only when no lease is held; the
  next lease then spends one creation. A running host keeps the code it started with: a lease from a checkout
  with another protocol is refused naming this command, and nothing replaces a host automatically. No check or
  script stops, kills or waits for the host.
- `python3 scripts/display_host.py audit [PATH ...]` names every worktree of this repository and of the games
  repository, and any path given (pass scratch clones by path), whose code can create a virtual display other
  than through a display host speaking the current protocol. It also reads each host's budget and threshold:
  the audit compares them with its own checkout's and names a larger budget, a higher threshold, or a value that
  is not a literal number, and names a checkout whose leases start no pointer guard, and one whose leases start
  no display sleeper or take no wake gate. It reads files, changes none
  and exits 1 when it names any.

**A builder whose checkout the audit names takes `main` before it opens a window.** A checkout from before the
shared display creates a display per run, and one from the first shared-display build creates one each time its
host starts; neither is counted by the budget, though the load gate sees what they leave. A checkout of that
first build is refused through the shared state, before its command starts. A game in the games repository
carries no display helper of its own: it leases through the Thrum checkout's `scripts/background_launch.py`,
which `scripts/game_gate.py` stages beside it.

The standalone unattended native check/capture entry points and `python3 scripts/sdk_mcp.py mac-metal` lease
the same way. When driving the installed MCP server directly from a different repository proof, use the wrapper.
No owner display or extra app is needed. A private API setup failure exits 75 before opening game UI and reports
the operation, macOS version and how to retry. Receipts identify the display, the run area and the lease's UUID
and label its refresh timing simulated. For a native backing-grid capture without a fullscreen arm, use
`python3 scripts/apple_presentation.py extent --target mac-metal --window-only --output tmp/native-window-grid`.

Every lease ends. The `virtual-display` helper ends it, and stops the run's processes, when the first of these
happens: the launcher closes its pipe or dies, the lease's limit passes, or a process of the run that launched it
exits (its ancestors up to `launchd`, identified by start time, so a detached launch ends with its shell). The
limit is 30 minutes unless a caller names a shorter one with `--limit SECONDS` (or `limit=` in `native_entry`
and `virtual_display`); a nested call keeps its outer lease's deadline, in `THRUM_LEASE_DEADLINE`. A limit above
30 minutes, or of zero or less, is refused before a run area is requested. The helper holds a display-sleep
assertion for the lease, because a leased window presents nothing once the built-in panel sleeps
(`tests/fixtures/platform-runtime-mac/lease-sleep-measurement.json`); the 30-minute ceiling bounds that hold. A game window ordered behind the owner's windows on the built-in screen does not stand in for a leased one:
WP18's measurement outcome is `keep`, because AppKit reports such a window occluded, wgpu then acquires no
drawable and the window presents nothing, though its display link runs at 120 Hz
(`tests/fixtures/platform-runtime-mac/covered-window-measurement.json`). When the helper ends a lease itself, the
launcher stops its command, prints a release receipt naming the reason (`limit` or `run_gone`) and exits 124;
a launcher that does not finish within ten seconds is killed. If the helper dies, the launcher stops its command
and exits nonzero. Build before a lease, never inside one: the lease should cover only the windows. The scripts
that lease a run area are listed, with why each needs a real window, in
`tests/fixtures/platform-runtime-mac/lease-sites.json`; `scripts/test_background_launch.py LeaseCallerTests`
fails for a new one until it is listed there.

To use an existing screen explicitly, run
`THRUM_BACKGROUND=1 THRUM_DISPLAY=2 python3 scripts/background_launch.py --existing -- cargo run --locked -p v1-game`.
Display numbering is 1-based in AppKit order. Use an exact macOS name in place of the number. To list
the available numbers, names and IDs, set `THRUM_DISPLAY=0` with `--existing`. It refuses the launch
before opening a window. An unwrapped background window with no selector uses the primary display.
A window reports its actual `THRUM_WINDOW_DISPLAY` ID. The unattended Mac windowed match defers without
a passing record if either required window is fully covered, even on a virtual display.

Background windows have no Dock icon, do not become key, and open behind ordinary windows. They do
not grab the system cursor, float above your work, or switch Spaces. Unattended Chrome tests run in an
owned headless profile. Automated tools-page opens without an explicit browser driver report
`THRUM_TOOLS_URL`; an explicit driver should use an owned headless browser. Ordinary `thrum run`,
manual playtests and the G5 manual browser opening keep their interactive defaults.

For the attended built-in ProMotion cadence, fullscreen/Spaces or 1× panel smoothness sitting, use
`env -u THRUM_DISPLAY -u THRUM_VIRTUAL_DISPLAY_ID THRUM_BACKGROUND=0 THRUM_REQUIRE_BUILTIN_DISPLAY=1 …` with the named
qualification command. The native shell places the attended window on the built-in panel and verifies its actual display before
qualifying it. The full Mac `extent`, `output-scale`, `output-scale-mode` and `fullscreen-motion`
checks, native showcase cost routes and the built-in panel qualification all require explicit
`THRUM_BACKGROUND=0` outside a temporary-display lease, and otherwise defer before creating UI.
The built-in panel must be awake and active. To check a native display ID without starting a recording, run
`python3 scripts/qualify_mac_m2.py --preflight-display ID --output tmp/panel-preflight`. A virtual display can
prove placement, rendering and capture function, but its simulated cadence is not a measurement of the built-in panel. The separate native
Skylark cursor-lock proof also requires an attended foreground window and refuses to start as an
unattended run.


## Modes and controls

Use `--mode still` for one settled submitted image, `--mode fixed` for synthetic camera samples and
`--mode realtime` for actual monotonic elapsed time, including oversleep and stalls. Fixed samples may wait
between readbacks; their smoothness cannot prove runtime motion. Existing `THRUM_CAPTURE_SCENE` and
`FrameHost::capture_pixels` retain separate endpoint/no-history/alpha-one oracle semantics.
`--case checkpoint --mode fixed --params <file>` retains the first settled submission through the
fixed timebase with the chosen camera and game controls.

Mac realtime capture defaults to `--admission omit`. Opt-in `--admission wait` drains readbacks and writer
leases before taking another opportunity when all six staging slots are reserved. It preserves each actual
submission time and counts admission-wait gaps separately in `runtime.json` and the manifest. It can prove
that every submitted image was retained; only `omit` can qualify scheduling, cadence or observer cost.
The exact-image matrices select `wait` for their realtime motion arms; their fixed comparisons are unchanged.
The browser, simulator and windowed capture keep their existing admission.

A Mac runtime record with `complete: false` exits **75**, keeps an incomplete manifest and names the failed
conditions. Native matrices and the full exact-image verifier propagate that unjudged result. It covers no
commit and is never a pass. Compared-byte/identity differences, invalid joins/hashes/backend, crashes, absent
records and expired process/admission deadlines remain failures. A failure encountered before an incomplete
capture wins. There is no retry within a capture or verifier. The admission wait deadline is ten seconds.
`THRUM_CAPTURE_HOLD_FULL_MS=350` is a declared diagnostic that withholds image collection until the ring fills,
then releases it after 350 ms; it is disabled by default. Reproduce the bounded controls with
`scripts/capture_admission_proof.py ring-full` or `loaded` under the GPU lock.

The pan requests 120 opportunities/s at 1920×1080, holds yaw zero for one second, turns to 36° over two
seconds, then holds the accepted final state for at least one second. The world remains paused. A real
initial submission anchors zero; earlier request/accept observations retain signed times. Missing opportunity
indices name driver busy/oversleep. Submitted-image omissions invalidate continuous proof. Controls enter
normal parameter validation and `Game::apply`, the handler used by the native panel. The engine adapter
owns scheduling and supplies an engine texture through ordinary presenter/`SurfaceOutput` admission.
World work remains on its resident lane; rendering runs on the dedicated render-owner thread.
The engine opportunity clock targets the next 120 Hz opportunity. `Offscreen::step_for` consumes that target
with the native actor's shared `display_target_lead` policy (expired target: zero, maximum: 50 ms).
The offscreen runner reads the world clock once: that observation both measures the lead and advances/observes
the world. The host stamps `observation_ns`, `presentation_lead_ns`, `display_phase`, `alpha` and
`clock_interpolating` on each submitted image's sample, together with `tick_due_time_ns` while interpolating
(null otherwise). Observation, platform target and tick due time are host times; lead is a host duration.
The V1 time record also writes `platform_target_ns`
(the runner's scheduled opportunity target in the host origin) and `lead_status`: `future`, `late`,
`invalid` or `clamped`. Untargeted prime/warmup steps declare zero lead and no platform target/status.
The consumed target is observation plus lead: a future frame consumes the platform target, a late or invalid
frame consumes its observation, and a clamped frame consumes observation plus 50 ms. The display phase is
the fraction since the committed tick at that consumed target, capped at one plus 50 ms in ticks; alpha is
the phase held to one. When the clock is paused, overloaded, holding or queued, `clock_interpolating` is false
and both are one; those frames do not describe a consumed target. Endpoint oracle captures likewise give one.
Counts of lead statuses, bound phases and stopped clocks retain those frames rather than silently dropping them.
The tick's due time `t_C` gives the span's origin `O = t_C - C * d`, where `d` is the tick duration.
World display time is `(C - 1 + phase) * d`, or, below the bound, `(C - 1) * d + observation + lead - t_C`.
It is not a host timestamp: equivalently it is the consumed target less `O` and one tick. Equal origins
identify one running span; within it display-time differences equal consumed-target differences.
Across origins subtract the origin difference too, excluding paused/overloaded time and the discarded
part-tick. Stopped, queued and held frames show `C * d`. Counts retain origin changes as well.
Opportunity records also retain requests that produced no submitted frame, for example while an optional world
publication is unavailable. Those requests are distinct from omissions in the submitted-image tap.
This is an offscreen target policy, not a measured display target or a claim that its alpha equals a window's.

Additional cases use the same binary:

- `--case running`, without `--store`: moving diagnostic grid, with a running 60 Hz world between holds.
- `--case render-stall`: diagnostic 250 ms render-owner delay before the ordinary step.
- `--case input-stall`: diagnostic 250 ms dispatch delay before semantic handling; renders continue with held controls. Intermediate edits are coalesced to the newest value; requested/start coincide at diagnostic activation.
- `--case writer-slow`: running-world slow output, delaying 4 MiB writer calls 500 ms. Use `THRUM_CAPTURE_ENCODING=raw` for the saturation/refusal control; the compressed diagnostic grid can fit the finite encoded reserve and finish successfully.
- `--case off`: matched pan with capture disabled; no tap buffers or writer queue.
- `--case variants`: semantic noon/night/noon edits at one and three seconds, using the prepared star variants.
- `--case route --route examples/v1-game/routes/moving-v1.json`: validates the cooked root and runs the checked route on the resident world lane. Use a route copy with a 1920×1080 render extent for this full-resolution driver. The initial hold precedes normal world resume, and the final hold follows the last authored tick.
- `--case exit-route --route examples/v1-game/routes/exit-flythrough.json` and `--case exit-drift`: in
  real time these request 60 Hz with GPU pass timing disabled. Each frame samples the actual elapsed
  observation and records submission time, tick and interpolation. `--observer-only` runs the same scenario
  without image readback or a spool writer. The driver resumes a world that overloaded and retains that
  interval as incomplete evidence.

`--params PATH` selects a checked parameter file before warmup. `--source scene-linear` captures the existing
RGBA16Float scene colour after its last writer, including stars at night. It preserves all eight stored bytes
without float conversion. This source uses 32 CPU buffers and verification-only packaging. The default
`--source sdr` retains the submitted RGBA8 output and ordinary PNG/movie packaging. Both sources include the
actual GPU exposure packet as eight raw u32 words in each image's provenance. Its fields are storage scale,
inverse gain, EV100, lux, flags, submission serial low/high and display selector.

The complete APPLE-TILE M0 command, its fixed controls and retained sources are documented in
[the M0 evidence](../.orchestrate/evidence/render/apple-tile-m0/README.md).

Ordinary pan/running/off schedules contain no diagnostic actions.

For Weather and Shade, `THRUM_CLOUDS=shade` selects the real game contribution.
`THRUM_CLOUD_WIND` sets initial X wind in m/s and `THRUM_CLOUD_TIME_SCALE` sets
weather speed (1–60), both validated before world construction. With the cooked
valley, `THRUM_CAMERA_HEIGHT` selects the camera's absolute height in metres.
`THRUM_CAMERA_X` and `THRUM_CAMERA_Z` optionally move that elevated camera in the valley.
`--case clouds-still --mode fixed` retains one held submitted checkpoint;
`--case clouds-drift --mode realtime` holds the view, runs the ordinary world
from one to 21 seconds, then pauses for a final hold. Its explicit 4,096-record
writer/decoder limit admits twenty seconds at 120 opportunities/s.

`THRUM_CLOUD_PRESET` selects `clear`, `fair`, `broken` or `overcast` when clouds
are enabled. The weather captures hold the initial Sun and camera through a
running world. Use `clouds-wind` at 120 opportunities/s for a 20-second drift
take. `THRUM_CLOUD_SEQUENCE=wind-turn` turns the wind 90° after ten world
seconds. Use `clouds-cycle` with `THRUM_CLOUD_SEQUENCE=presets` for the full
four-minute sequence. `clouds-life` at 8× and `clouds-life-fast` at 60× show a
full procedural cloud lifetime in a held view. The four-minute takes admit
16,384 records at 60 opportunities/s. Pixel queues, encoded queues and the
output-byte bound stay the same. Use a small extent for these longer takes.
On the Mac panel, set `THRUM_PARAMS` to a file such as
[`clouds-broken.params.json`](../examples/v1-game/params/clouds-broken.params.json).
On the Chrome page, use `?clouds=sky&params=clouds-broken.params.json`. Both accept
the same display units. Coverage is a percentage, wind direction goes from world +X
toward +Z in degrees, and the weather time-lapse ranges from 1× to 60×.
The Internal field slider shows the name of each field at its selected stop.

Use `--case clouds-inspect --cloud-take PATH --mode realtime --reconstruction taau`
for a timed Mac inspection. A take is a JSON object with a `kind` of `pan`, `walk`,
`lapse`, `preset`, `cut`, `profile`, `day` or `sweep`. A pan supplies `from` and `to` yaw in
degrees. A sweep supplies a typed control `key` and `from` and `to` in its display
units, applied over 20 seconds. Set `logarithmic: true` for multiplicative changes
between positive endpoints. Profile changes use the prepared layer's scale knob.

For Chrome, a cloud view can supply `preset`, `weather_rate` and `wind`, plus
`duration_seconds` between 1 and 60 for an elapsed-time take. Its optional `motion`
object accepts the same motion kinds as the Mac. For a `day` take, select `dawn-mist`, use 60×,
and start held at late afternoon. The capture resumes the world without holding the Sun.
For a fixed Ground parameter still, use 60× with `THRUM_CAPTURE_SETTLE_GROUND=1` on Mac
or `settle_ground: true` in the Chrome view. These run 16 weather ticks before holding the shot.
Use these same options at 1× to settle the initial controls of a Ground sweep for 72 ticks.
Use `--cloud-store PATH`
with a cooked cloud library to include placed clouds in a fixed cloud view.

For the approaching storm, choose `THRUM_CLOUDS=front` on the cooked valley with
`THRUM_PARAMS=examples/v1-game/params/clouds-front.params.json`. On the proving page use
`?clouds=front&params=clouds-front.params.json` with that valley. This starts a 60× weather
inspection at solar hour 15. Use the time-lapse control at 1× to walk underneath it in real time.
At zero surface wind the front advances along +Z from Z = −21 km relative to the valley centre. Face -Z, then turn around after the passage to see the trailing rain and ice.
For a held view set `THRUM_CLOUD_INITIAL_TIME` in weather seconds or `initial_time` in the
Chrome cloud view. Ages 500, 1144 and 1550 sample the approach, shelf and retreat.
At 2350 seconds look back down the valley. At 4000 seconds the front has gone.
The shallow clouds should keep forming, casting shadows and breaking up.
The browser's front motion capture at or below 1280 × 720 has 128 export slots.
The file worker may hold these while storage catches up. Count every submitted image
and reject the whole take for any renderer or export omission.

### Visual battery

Use the scenes to find defects in Thrum and rank them by how much they hurt the
player's experience. Better test assets can help expose or verify an engine issue.
Keep feedback about the assets themselves separate from the engine ranking.

The default round follows thirteen player journeys, 262 seconds per device plus
thirteen endpoint frames. Each journey combines systems a player encounters together.
`python3 scripts/visual_battery.py list` shows their names, routes and clocks.
The examples own their simulations. Use the same game inputs, camera paths and
elapsed time on Metal and hardware Chrome WebGPU. Judge throughput separately
with [weather in play](#weather-in-play).

| Journey | Seconds | Player experience |
| --- | ---: | --- |
| River Bend | 32 | Follow the gravel bar between the channels. Wade over the stones, look into the sun through mist and climb into the trees. |
| Collect a parcel | 23 | Enter a furnished storeroom, look along the lit shelf and turn toward the high window. |
| Clear the loading bay | 26 | Push a crate, follow the lift, dodge the falling stack and push the ball back into the debris. |
| Knock a load clear | 8 | Walk to the edge of a raised deck and send a load spinning past the lip. |
| Fight through the gap | 12 | Follow a fighter through 2,400 bodies. See each swing, burst and change in the hit count. |
| Carry the ember | 16 | Follow the runner along a scrolling street through lamplight, a watch beam and lightning. |
| Cross the herd | 10 | Descend through the moving herd, keep pace with one deer, then pull up. |
| Stay close | 27 | Follow a walker as they crouch, stop, stand and move off. |
| Approach the herd | 28 | Approach the pool, lower your eye as one deer drinks and watch the pair react and turn away. |
| Follow the rain to shore | 32 | Watch a gust carry rain beneath an open roof, step past the wall and follow the clearing shower to the lake. |
| Ride out the shower | 16 | Ride on one of two moving launches, watch the other cross and follow its wake into the rain. |
| Find a crossing | 20 | Look upstream, wade into a flood, dip below the surface, recover and look back from the bank. |
| Under the lip | 12 | Duck into a breaking wave, ride through it and turn back through the spray. |

The 3D load ends in free flight. The 2D loading bay exercises contacts and breakage.
The herd follows seeded lanes. Its approach tests animation and changes in detail.
Use `--suite transition` on list, capture and build for the first wider round and
when checking the earlier rain or shadow fixes. This adds the original yard and
doorway. Use `--suite original` for the first eight journeys, including the foggy hollow.

River Bend uses the actual Valley Showcase world and sunset replay. Prepare it
from a trusted checkout with the installed Grove runtime. The command stages a
copy under `tmp/river-bend/` and cooks it with this Thrum build. The pinned
Grove hosts need an opaque material field and a common opening view, start time
and endpoint. Only the copy receives those changes. The controller and world
stay intact. The round records both revisions and compares player contact,
camera and foam ticks on Metal and Chrome. Use `--suite engine` for the twelve
in-repository examples when working without the showcase. That leaves release
coverage open.

The yard compresses ground wetting for the first eight seconds and drying for the
last four. Motion and impacts run at 1×. Its rain supply is authored independently
of the lake storm. On the bank, one front drives the sky, falling rain, ground
and water. Only weather advances at 10×. Look for agreement between what falls and what hits, flows,
soaks in, sticks to a surface or leaves a trace. A scripted change in the water
budget alone cannot establish that those systems interact. The pool in the clearing
is a reflection plane. Use the scenes to distinguish engine gaps from fixture limits.

From a clean checkout use a fresh directory per revision and setting. Run the two
capture commands separately under Orchestrate's shared `gpu` and `chrome` locks respectively.
Chrome can reuse a build directory under `tmp/` through `THRUM_SCENE_OUTPUT`.
The defaults are High for water, the scene defaults elsewhere, 960 × 540 and 30 frames/s. Add `--full` to both commands for
2560 × 1440. A restart verifies and skips completed shots. Each capture records
the submitted ticks, controls and movie digest. The sky scenes also record
exposure. The 2D scenes use `cargo play` and the SDK's submitted frame tap.
Build checks both sets, compares the SDK clocks, poses, views and HUD text and
decodes each film.
The diagnostic strips and the largest luma changes in `round.json` help navigation.

```sh
out="$(git rev-parse --path-format=absolute --git-common-dir)/orchestrate/evidence/CLOUDS/visual-rounds/player-03"
export PATH="$PATH:${CARGO_HOME:-$HOME/.cargo}/bin"
export THRUM_SCENE_OUTPUT="$PWD/tmp/visual-rounds/web"
python3 scripts/river_bend.py prepare ../valley-showcase
python3 "${ORCHESTRATE_LOOP:?Set ORCHESTRATE_LOOP to the installed agent_loop.py}" lock --worktree . gpu -- python3 scripts/visual_battery.py capture "$out" --suite transition --target metal
python3 "${ORCHESTRATE_LOOP:?Set ORCHESTRATE_LOOP to the installed agent_loop.py}" lock --worktree . chrome -- python3 scripts/visual_battery.py capture "$out" --suite transition --target chrome
python3 scripts/visual_battery.py build "$out" --suite transition --previous "$(dirname "$out")/player-02"
```

Open `watch.html` before reading findings. Give the same unlabelled movies to a
second reviewer for an independent pass. Watch every journey in motion at 1×
before comparing notes or ranking issues. Judge image quality and
how natural and correct the movement feels against shipped high-end games. A scene
can look convincing in stills and fall apart in motion. Use the local player
(`watch.html`) or Video Understanding when available to inspect the MP4s.

In the player, switch device with B, step with the arrows, or loop two seconds.
Use N to mark the displayed moment. Confirm each watched view and export one JSON file
per reviewer. Keep files under the round.
For direct MP4 review use `blank.json` and the routes in `round.json`.
Record the reviewer, the views actually watched such as `launch/metal`, and
an entry like this in `issues` for each sighting. Tick is elapsed playback time
times 60, rounded to the nearest submitted tick (even at 30 fps). The SDK views
also show the actual game tick. Combat and the street run at 30 Hz. Each reviewer
must watch every scene on at least one device. An empty list is valid.

```json
{"key":"example-key","view":"launch/metal","tick":360,"impact":4,
 "seen":"Which feature changed and where.","expect":"What a successful replay should show."}
```

5 breaks the illusion, 4 immediately distracts, 3 is obvious on replay,
2 is a local distraction and 1 takes close inspection. Describe the visible symptom.
Separate a suspected cause from the observation. Group synonyms after review with
an optional JSON dictionary such as `{"second-name":"first-name"}` saved as
`aliases.json` in the round directory. Reuse the same key when a fault recurs in another scene,
backend or round. Keep unrelated problems separate.

If a replay shows the cause is in the test clip, asset or route, keep the original
votes. In the round's `fixture-notes.json`, map the grouped issue key to the evidence
that explains the observation. The ranking lists these sightings separately from
engine defects. Leave uncertain cases in the ranking while you investigate.

```sh
python3 scripts/visual_battery.py rank "$out" --shared
```

Every reviewer runs this command after saving a complete `review-<agent>.json`
with a distinct name in the same round directory. It combines all the round's
reviews under a lock and updates one [shared findings file](../.orchestrate/evidence/CLOUDS/visual-rounds/FINDINGS.md)
in the parent directory. All worktrees use the common Git directory shown above.
Keep the ballots and aliases. The command replaces only that round's section, so
repeating it adds no votes and older rounds stay separate. Use the command to
update the file. Hand edits within the section will be replaced.

Each entry links to the recorded moment and gives the route, backend, elapsed
time, tick, observed behaviour and visible recheck. To reproduce a finding, open
the link, loop two seconds at 1× and press B to check the other backend. The round
heading gives the revision and capture settings to recreate a retired recording.

Open `ranked.html` to jump from each finding to its evidence. Give fresh reviewers
only `watch.html` until they export. Use `findings.md` for direct links and
`ranked.json` for scripts. Each reviewer contributes one peak impact
per issue. Sort by median impact, then number of independent reviewers, then
distinct scenes. Give release scenes priority on ties. River Bend is the first.
The bank and launch are controls until the lake and boat demos join the round.
Repeated frames and backend switches cannot add votes.
Replay the three highest-ranked engine issues before fixing them.
If a player experience needs a missing Thrum capability, send the requirement and
its evidence to the Thrum Delivery Lead session in Claude Code. Let the lead arrange
planning and review, then take the agreed feature work as its builder. Keep walking
and fixing independent issues while planning runs.
After fixes capture both targets in a new directory. Use
`python3 scripts/visual_battery.py build "$next" --previous "$out"` for a matched
toggle with the same clock, routes, dimensions and quality. Only journeys shared
by both rounds can toggle. Give changed routes a new ID. Recheck old issue
ticks by copying the hash from each finding to the new player. Record resolved,
persistent and new issues separately and rank fresh reviews. Keep both rounds
through comparison. Retire superseded scratch following the [storage rules](ASSET-LIFECYCLE.md).

Use `--suite classic` on list, capture and build for the original six water and
sky visits (90 seconds per device, including two weather time lapses). Keep the
rounds in the same folder and compare matching routes. In the water example,
`?walk=reef` with **Ride the barrel** and `?walk=river` with **Wade across** and
eye height 0.68 m reproduce the controls. The latter is a low viewpoint chosen
to enter and leave the water. Use `?passage=crossing.pair.broken` to follow the
launches. The [weather passages](#weather-passages) remain available for deeper
coverage and the independent weather survey.

### Weather passages

Use `THRUM_WEATHER_PASSAGE=tower ./dev scene examples/water` on Mac.
On `./dev scene examples/water --web` open `?passage=tower&quality=high`.
Each passage selects a site, weather source and camera. Omit other scene selectors.
The [weather comparison](plans/CLOUDS/DESIGN.md#cloud-and-weather-transition-tests)
gives the inspection list. Choose `tower` (50 minutes at the lake),
`squall` (30 minutes at the coast), `veil` (90 minutes at the coast),
`winds` (40 minutes on the high pass), `closing` (six hours at the coast),
`lifting` (two hours at the lake), `streets` (90 minutes at the coast) or
`ridge` (45 minutes on the high pass). Compare `ridge.layers` against
`ridge` at the far landmark to inspect two separate elevated lenses.
Compare `veil.rough` against `veil` for the arc around the Sun. Keep the
wind and water path fixed. Use `veil.control` to remove the shear instead.
`clear` and `overcast` keep the coastal lookout for the lighting references.
Use `lifting.solar` to start 15 minutes before dawn and `streets.solar`
to cross sunset and twilight. The `streets.solar`, `clear.solar` and
`overcast.solar` replays continue an extra hour to moonless night. Each
lasts 150 seconds at 60×. Use `streets.solar.at8400.rate1` for a play-speed
look at stars behind the moving clouds.

The local mist comparisons share the same shore, air and fixed clock.
Select them with `scripts/weather_battery.py --event mist --event hollow --event crossing --event drift`
and a fresh output directory. Take the 22-second `mist` view from a clear
lake at 8× and use `mist.control` with the water at air temperature.
Use `mist.at300.rate1` for motion at the settled temperature and
`mist.at300.walk` to wade through it. The trail feeds the motion of the body
to the air. Camera aim and camera shake have no effect on the wake.

`hollow` starts at 17:30 with a moving Sun. Run 90 seconds from dusk,
use `hollow.at7200` for the night, and `hollow.at43200` for 150 seconds
through sunrise. Withhold cooling with `hollow.at43200.control`.
Use `hollow.at47000.walk` for the climb from the shore at normal speed.
All starts integrate the previous heat exchange. Use
`hollow.damp.at1200` for an evening starting closer to saturation.
The other bank at `hollow.across.at44100` gives side light at dawn.

With low clouds, `hollow.damp.broken.at420` starts before the first
droplets form. Run `hollow.broken.across.at47160` for 24 seconds to
see a cloud cross the Sun and the bank clear. Add `.control` to admit
full solar heat to the surface while keeping the same visible sky and
longwave exchange. In **Surface mist**, blue is absorbed sunlight in
W/m² for these views. The survey marks net gains and losses against
thermal emission at air temperature. Use
`hollow.broken.across.at47736.rate1` for 52 seconds at normal speed.

For a wind shift, run `drift` and `drift.control` for 46 seconds.
`drift.across` and `drift.across.control` watch the same change
from the bank with the wind crossing the view.
The air turns 10 seconds into both recordings. Only the first gets
warmer, drier inflow. In the paired player choose **Surface mist**
to inspect suspended water, the first 50 m of the view and wake
samples against the weather clock. The blue curve samples the
survey and the numerical count follows each submitted frame.
For the wind shift the lower diagram shows suspended water along a
65 m line across the inlet. It reads interpolated supply before fine
eddies at one-metre intervals, from a grid with cells about seven
metres wide. Seek the first clearing at 15, 32 and 55 m. The damp
control should retain liquid at those stations.

Run `crossing` and `crossing.control` for 16 seconds
at 1×. Both start at release, looking along the wake from the shallows.
Watch the air behind the cabin and the light reaching the water. Only
the first feeds the sweep of the boat to the air. These takes require
a fixed observer and start of zero, with the launch simulated throughout.
Use the same clock, seed, quality and solar option in both.

Use `crossing.across` and `crossing.across.control` for nine seconds
beside the launch. Both views keep the boat and its pressure waves.
For a camera aboard the launch run `crossing.follow` and
`crossing.follow.control` for nine seconds. Look for air opening
behind the cabin and closing as the wake drifts away.

Run `crossing.pair` and `crossing.pair.control` for twelve seconds.
The leading boat turns across the bow of the second. At six to seven
seconds watch the second boat reach the disturbed air as the camera
turns astern. The control retains the water response and omits both
sweeps through the air. Append `.solar` to both for a moving Sun.
The battery samples the mounted views at 30 Hz. For a paired review
select `--event crossing --view pair --view pair-control` on each target.

In these cases the battery compares the ground extinction bound
(in 1/m) and the wake count from the upload with an independent replay.
In `survey.json`, `mist.tau_50m` measures optical depth due to droplets
in the first 50 m along the centre ray, ignoring terrain interception.
The `mist` readings complement the elevated cloud and rain columns.
The crossing and wind shift begin after five minutes over the lake.

The longer passages default to a fixed lookout at 60×, seed 33, with the Sun held.
Append `.control` for the one change in the comparison table, `.seed39`
to change the seed, `.solar` to run the Sun, `.at1270` for elapsed weather
seconds or `.rate8` to advance at 8× (integer rates 1 through 60).
Append `.walk` for a 20-second walk at 1×. The ice cases turn overhead.
The observer moves in real time. Seeking sets the atmospheric age and
steady wind integral. Waves and exposure history start afresh.

For motion comparisons use the existing Metal test or browser tap through
`scripts/capture_weather.py`. Choose a fresh directory per take. These commands
need FFmpeg with libx264 and ffprobe. The Mac driver pipes one submitted image
at a time to the encoder. Check the movie and its tick record alongside each
other. A take includes both endpoints. These fixed-clock sequences measure no
live frame times. For these recordings Chrome emulates a focused tab so
that switching tabs cannot reset the fixed clock through the page’s visibility
listener. Live timing runs retain normal focus and visibility events.
Chrome holds the timestamp while a drawable is unavailable.
The per-frame `deferrals` count records these attempts. A missing submitted
image or change of device ends the take.

```sh
python3 scripts/capture_weather.py tower --target metal --seconds 50 --output tmp/weather/tower
python3 scripts/capture_weather.py squall.at1270.walk --target chrome --seconds 20 --output tmp/weather/rain
```

The default is 960 × 540 at 30 samples per second. Use `--full` for
2560 × 1440, `--fps 20` for every third tick, `--quality medium` to
change preset or `--off` to omit the cloud contribution. Use the same
take and flags on the other target. Keep the movie, `take.json` and
the named submissions file together.

### Weather comparison runner

Use `python3 scripts/weather_battery.py --list` for the event recordings,
controls, second seed, walks, solar replays and lighting references. The
schedule comes from the same durations and forcing as the scenes.
Use `--view night` for the late walk under broken cloud, `--view shade` for
a play-speed look at the squall's shadow, and `--view shadow` for the
accelerated last approach of rain across the high headland. On a
clean revision run one or both targets. Select `--event` and `--view` as
often as needed. Omit them for the whole battery. Under a shared device
lease split long recordings into separate calls within the lease limit.

```sh
python3 scripts/weather_battery.py --output tmp/sky --event ridge --target metal
python3 scripts/weather_battery.py --output tmp/sky --event ridge --target chrome
python3 scripts/weather_battery.py --output tmp/sky --event ridge --verify
```

Use `--review` in place of `--verify` to check both targets, decode every
selected movie and write `watch.html` beside the passage folders. Open
it locally with the movies in place. Compare Metal and Chrome, change
the forcing or look at the same coast under a different sky on either
target. Pause and step to match individual frames. The curves show the
two CPU light paths and point rain at the selected station. Dashed traces follow the
alternate weather. The buttons under the graph jump to the first and
last changes in each quantity at that station. The 50% crossings refer
to direct sunlight after cloud attenuation while the Sun is up, and
transmission through clouds along the sight line. A column can hold
rain while the station stays dry. The meter beside each film is the submitted image's
reading. Use the buttons under the graph to find the biggest change in
each film and the largest difference between the two frame means. These
are signals to inspect, measured in luma codes at 256 × 144. They do
not grade the pictures.

Reusing the output directory verifies complete takes before continuing.
Keep failed partial takes apart for diagnosis. The default time lapse
records 20 fps at 960 × 540 and the walks record 30 fps. Use `--full`
for 2560 × 1440 and `--quality low|medium|high|ultra` to change the preset.

For a tower or squall the height diagram follows the whole storm, including
the distant cloud while all four stations stay dry. At 50 m above datum and
every 100 m higher, take the largest concentration of each phase across
all convective parcels. Brighter colour means greater concentration.
Where the phases overlap they may be far apart horizontally. The storm
buttons seek the first survey sample after each appearance or loss of a
phase above 0.001. Rain in this diagram can still be aloft.

Beside each movie, `survey.json` holds the CPU replay of the camera,
illumination and air at about half-second intervals and both endpoints.
Both targets record a `clouds` receipt alongside every submitted image.
It carries trace extent, quality, parcel count, airborne rain at the eye,
local streak count and uploaded bytes. The runner checks tick and order,
matches rain to the independent survey at each recorded station time and
requires streaks exactly when there is rain at the eye. Chrome reads the
same front report as Metal before advancing the fixed clock. Ordinary
play and cadence measurements make no calls to this observer. A paired
review also compares the active trace extent, quality and eye rain
between Metal and Chrome at every frame. Expand the details to see both
submitted readings at the playhead beside the input conditions.
Each target saves the renderer's eight `exposure_words` on every
submission. The first four are float32 bits for storage scale, reciprocal
gain, display EV and measured illuminance in lux. The other four retain
flags, serial and display selection. Use `weather_battery.meter(frame)`
to read EV and lux. The runner rejects invalid or unmetered frames and discontinuous meter serials.
Chrome retains the page, image and clock receipts. The weather survey
is the same independent reconstruction on both targets.

`cargo run --release -p water-scene --example weather_survey -- squall 1800 30`
prints the same readings without a device. Supply the selector, last
world tick and interval in ticks. Each range spans consecutive samples above the receiver with concentration
greater than 0.001. Gaps separate the layers. Concentrations
are fractions. The light reading integrates the coarse medium only.
See the [comparison design](plans/CLOUDS/DESIGN.md#what-counts-as-a-pass).

### Weather in play

Run `scripts/weather_budget.py` from the same clean revision on each
target. This drives the example at 1× with capture off and the output
at 2560 × 1440 by default. Allow two seconds for warm-up. Measure four
seconds by default. Chrome's history holds 600 completions, so use at
most seven measured seconds on the 60 Hz headless host. A missing
completion fails the run. Use separate output folders for changes
of recipe, scale, output height, duration or revision.

To isolate output work, compare `--height 1440 --scale 50` with
`--height 720 --scale 100`. Both render at 1280 × 720. The second
also changes the reconstruction path to a matching grid. Hold the
output height fixed and vary scale for the complementary comparison.
Use `--passage crossing.pair --seconds 7` for the moving turn from
2 to 9 seconds. The weather-off arms retain the launches. Add
`.solar` to the passage name for the alternate Sun position.

```sh
python3 scripts/weather_budget.py --target metal --output tmp/sky/live
python3 scripts/weather_budget.py --target chrome --output tmp/sky/live
python3 scripts/weather_budget.py --target metal --passage hollow.broken.across.at47736 --passage crossing.across --scale 50 --output tmp/mist/live
python3 scripts/weather_budget.py --target metal --scale 50 --recipe apple-tile --passage closing.at20100 --quality high --mode cadence --output tmp/sky/apple
```

By default take clear coast, crossing winds and steady rain at all four
presets. Each bracket holds the scene and water preset, with the cloud
contribution off, on and off again. Use `--passage`, `--quality` and
`--mode` to choose subsets. Use `--scale` for the renderer's supported
internal resolutions. By default run the example's ordinary reconstruction.
Metal can also select `--recipe apple-tile` or `--recipe portable`.
Record the device load. Keep the two targets separate for comparisons.

The `cadence` arm requests no GPU timestamps. Each record includes the
requests, CPU drive, submitted frames, misses and internal resolutions.
Read gaps between successful submissions as well as both ends of the
window. The `passes` arm repeats the same run with GPU timestamps.
Compare timed spans separately from cadence and check missing timings.
Pass intervals can overlap on Apple GPUs. Never add them to estimate
a frame. Keep the raw JSON records for [interpretation](plans/CLOUDS/DESIGN.md#measuring-the-passage).
The ordinary native offscreen clock and Chrome animation callbacks
measure submission, without a display swap measurement.

### Other sea and shore views

For an ocean horizon use `THRUM_WATER_CLOUDS=front THRUM_WATER_FRONT_TIME=320 THRUM_WATER_WEATHER_SPEED=60 ./dev scene examples/water`.
On the scene's web page use `?clouds=front&front-time=320&weather-speed=60`.
The trade wind is shared with the sea. The weather clock alone accelerates. It starts at
320 s by default, at real time unless 8× or 60× is requested. Use `cloud-sun=low` or
`THRUM_WATER_CLOUD_SUN=low` for the low Sun. The pitch control allows a look up
through the approaching bank. The sea simulation, wave clock and floating bodies are unchanged.

For the front over the sea or on a walk, add `THRUM_WATER_FRONT_AIR=spatial`
or `&front-air=spatial` to sample shadows along the view ray at the atmosphere's
default aerosol. Select `average` or leave the setting out for the cheaper
camera-wide haze response. Both modes use the same cloud shadow on water and
the same exposure policy. The realtime walk receipts record `spatial_air`.

The water scene selects the front at launch with `THRUM_WATER_QUALITY` or
`quality=`. Low traces at 30% of each internal dimension, Medium at 40%,
High (default) and Ultra at 50%. The Water quality panel controls water.
To compare clouds on a walk, start the scene again at another preset.

For a continuous walk at the water's edge with a turn towards the incoming front, use

```sh
THRUM_WATER_WALK=lake THRUM_WATER_CLOUDS=front THRUM_WATER_FRONT_TIME=420 \
  THRUM_WATER_WEATHER_SPEED=60 THRUM_PARAMS=examples/water/front-walk.params.json \
  ./dev scene examples/water
```

On the web page use `?walk=lake&clouds=front&front-time=420&weather-speed=60&params=front-walk.params.json`.
Replace `lake` with `sea` or `river` to change the shore. Turn and Tilt remain
live. Switch off Walk and scrub Position to inspect any point in the turn.
Walking takes 18 seconds at every speed. Use 1× to judge ordinary motion and 60×
to watch the front arrive and leave. In the Mac and Chrome realtime water
captures set `THRUM_WATER_ROUTE=weather` with the same four water variables.
Both drivers apply the scene's parameter file and record its values, starting
weather age and clock rate. A fixed-step Mac walk records the effective weather
in `walk.json` too. An explicit cloud selection that fails to parse aborts the
proof, including a front speed outside 1, 8 and 60.

For the capture-off sea comparison on Metal, run the `clouds_sea_gpu` test
`capture_selected_water_weather` in release mode with `THRUM_WATER_CLOUD_CAPTURE=cost`,
`THRUM_WATER_CLOUDS=front`, a cooked water asset store, output directory and
revision. For example, with `THRUM_ASSET_STORE` pointing to that store, run

```sh
THRUM_REQUIRE_GPU=1 THRUM_WATER_CLOUD_CAPTURE=cost THRUM_WATER_CLOUDS=front \
  THRUM_WATER_FRONT_TIME=1325 THRUM_WATER_FRONT_AIR=spatial THRUM_WATER_QUALITY=high \
  THRUM_WATER_COMMIT="$(git rev-parse HEAD)" THRUM_WATER_OUTPUT=tmp/sky-cost/high-wet \
  cargo test --release --locked -p water-scene --test clouds_sea_gpu capture_selected_water_weather -- --exact
```

Use a fresh directory per run. In `cost.json` compare the absent and visible arms
at the same effective water settings and render extent. The trace reports the
submitted cloud budget. Each arm warms up for eight submissions and requests
24 timed samples at 2560 × 1440. Inspect timing refusals. Use `whole_timed_gpu_ms`
for the interval from the first timed pass to the output consumer, including
intervening work. It excludes earlier uploads. A missing interval is unknown.
The existing sea cost tripwire uses `gpu_ms`, the sum of pass durations including
presentation. Passes can overlap. Neither reading includes a player loop.

On Mac set `THRUM_CLOUD_FRONT_QUALITY` to 0, 1 or 2. In Chrome captures select
`--clouds front` and set `front_quality` in the view. Inspect the submitted trace extent,
profile, parcel count and upload bytes in `runtime.json`. For capture-off timings, repeat
the moving inspection with `--observer-only` on Mac or `--control off` and
`"pass_timings": true` in the Chrome view. Keep the render scale, weather start, camera,
extent, governor and take fixed within a comparison. For a Metal capture-off test at
120 opportunities per second add `--cloud-observer-hz 120` to the realtime `clouds-inspect`
control. This changes only the offscreen opportunity clock. Check `requested_hz` in the
runtime record and count submissions over elapsed time. The 60 Hz simulation tick,
ordinary motion recordings and physical display cadence are separate.

To time the same view with no cloud work, use `THRUM_CLOUDS=off` on Mac and
`--clouds off --scene day --control off --mode realtime` on Chrome. Use only the camera,
clock, extent, duration, motion and pass timings in the browser view. Omit weather controls
and the front quality selection. Verify that neither the cloud resources nor any named
cloud passes appear in the control. Record the system load and compare the GPU spans
and submission intervals. Pass timers may overlap.

Select `THRUM_CLOUDS=world-light` for the sky overlay in reflections and diffuse light,
and for cloud-scaled aerial in-scatter in scenes without the view volume. The
incident meter retains the actual lux at the camera. Its display gain adapts
over submitted frames and preserves part of the change in daylight. With this
selection, use `clouds-light-cycle` and `THRUM_CLOUD_SEQUENCE=coverage-sweep` for
a minute of increasing deck coverage followed by a minute of clearing.

The ordinary V1 window runs until closed and reports submitted frame counts,
CPU times and the refresh account on exit. The account counts an opportunity
as served when one new frame's present call falls in that refresh interval.
The built-in panel cadence measurement uses the OS-reported presented times
from the presented-time witness. Keep the frame profiler closed and leave
`THRUM_REPORT` unset for ordinary play. Set `THRUM_REPORT=1` when the run
needs per-pass GPU timestamps.

For the governed 3D window's numbered frame admission, enable
`THRUM_MAC_FRAME_POLICY_TRACE=1` with `THRUM_MAC_TRANSITION` and retain the
launch receipt, the content and route identities, and the transition trace.
Run `python3 scripts/mac_numbered_window_audit.py TRACE_DIR --route ROUTE_JSON`
on the resulting cooked exit trace. It joins requests, slot occupancy, timing
reports and present calls. It uses the refresh account's boundaries, including
deadlines synthesized across missing callbacks. This is a match of app calls
to intervals, not a measurement of when the OS presented the frames.

On the unlocked Mac, `python3 scripts/cloud_cost.py cadence --scene wind`
records the 1920×1080 game on the built-in panel. It alternates the five cloud
wind settings with clouds-absent runs, each measured for 20 seconds after
warm-up. Each arm retains the exact interval, refresh account, drawable and
signpost exports, and the witness result. The timing diagnostics run separately.
`hold --scene wind` applies the count and stall verdict to the same measurement.

To retain the individual display targets for diagnosis, launch the proving build with
`THRUM_MAC_QUALIFY` set to an existing output directory, `THRUM_MAC_TAP=off`
and `THRUM_MAC_QUALIFY_MODE=wind`. Use `THRUM_V1_FRAMES=10000` so the frame
limit outlasts the observation. Select the cooked valley and running weather
as for a wind take. The observer retains a 20-second interval after warm-up and
leaves the camera and the window's GPU timing policy alone.
Join `requests.tsv` and `surface.tsv` by sequence to check the display-link
target interval between submitted frames.

`--case clouds-route --route PATH --mode realtime` records a cloud inspection
route in the same versioned route format. It admits at most 1,800 simulation
ticks including preparation and drain, with 4,096 submitted records and a
34.5-second host deadline. The existing `route` case keeps its 560-frame
admission and timing. This native inspection case supports the ten-second pan,
40 m walk and cut required by CLOUDS M3; pose, cut, cooked-root and checkpoint
validation still apply. The route sets solar time and camera, and the ordinary
world runs at 1x unless the selected parameters explicitly change it.

### Status display

Set `THRUM_SCENE=interface`, `THRUM_INTERFACE_TEXT=status` and `THRUM_FONT_STORE` to the cooked
`tests/fixtures/game-ui/font-source` store on the Mac. The `sprites-status` case records a held checkpoint
with `--mode fixed` or the moving field with `--mode realtime`. A fixed checkpoint can set
`THRUM_CAPTURE_STATUS_TICK` to 0, 80 or 120 for a full, one-third or empty health bar. Set
`THRUM_CAPTURE_STATUS_INSETS` to four interface-point insets in left, top, right and bottom order.
The Mac target uses display density 2 for its built-in Retina panel. Override the intended presentation
density with `THRUM_CAPTURE_STATUS_DENSITY` when preparing a capture for another density.

Use `node scripts/capture_v1_browser.mjs --scene sprites-status --mode realtime --dpr 2 --output tmp/status-chrome`
for the matching Chrome take. Run `python3 scripts/review_interface_status.py <capture> <review-folder>` to
check the submitted bar widths and extract native-size crops. Pass the same `--insets` to review an inset take.

### Modal choice and join screen

Select `THRUM_SCENE=interface` and `THRUM_INTERFACE_TEXT=menu` with the same cooked font store.
The scene opens the choice with M, Join with J and Host with H. On Mac,
`--join-ticket TICKET` passes the whole launch argument to the join screen. In the browser use
`?scene=interface&text-card=menu&assets=STORE#TICKET`. The game uses a scripted host and roster
in this proving scene.

For Mac capture, build `cargo build --release --locked --offline -p v1-game --bin v1-game`
and run `python3 scripts/review_interface_menu.py --output tmp/menu-review` under the GPU lock.
The fixed captures use the `sprites-menu` T2 case with `THRUM_CAPTURE_MENU_STATE` taking values
such as `choice:pressed` and `joining:ticket`. The realtime capture plays a scripted choice
with the player holding a direction and retains its event times beside the submitted frames.
The Chrome `interface-modal` check captures the menu through the submitted-output tap at DPR 1 and 2.

### Placed cloud library

Build the release V1 game, `thrum-cook` and the `cook_cloud_library` example. Cook the valley and the cloud library
once, then run `python3 scripts/capture_cloud_library.py --help` for the gallery, growth, mixed sky and cost views.
Each fixed capture supplies its own held camera and weather setup. The motion group uses elapsed engine time.
The Chrome group uses the proving web build and the same cooked library publication.

### Navigation selection

The forest valley's navigation selection (NAVIGATION WP2) runs with `THRUM_SCENE=forest` and
`THRUM_NAVIGATION=1` natively, or `--navigation on` for `scripts/capture_v1_browser.mjs`. Its walker crosses
from the ridge to the riverbank on the world lane under the navigation overlay. `THRUM_NAVIGATION_FROM=TICKS`
(`--navigation-from TICKS` in Chrome) opens the walk that many ticks on, because a fixed forest take holds its
first frames and a realtime take is capped below the whole walk. `python3 scripts/nav_valley_routes.py BINDING
OUTPUT` writes the overhead, walking-height and two walk routes for a bound valley as `OUTPUT/<view>.json`, its
docstring names the tick each opens at, and `OUTPUT/binding` is the binding with those views added as approaches,
since a route's first eye must be its approach's camera. Capture with `--case forest-route --scene forest --route
OUTPUT/<view>.json`, `THRUM_FOREST_BINDING=OUTPUT/binding` and `THRUM_FOREST_APPROACH=<view>` natively, or with
`--forest-binding OUTPUT/binding --route-file OUTPUT/<view>.json` in Chrome.

The selection loads its navigation tiles from a cooked store (NAVIGATION WP3) when given one.
`cargo run --release -p v1-game --example nav_valley_store -- cook BINDING STORE` cooks the valley's tiles, gate
open and closed, into `STORE`, and `... walk BINDING [STORE]` runs the reference walk with or without it. In Chrome,
`--nav-store STORE` (forest scene, `--navigation on`) serves that store to the page. `python3
scripts/nav_conformance.py store --output RECORD` writes the Mac record, and `--target chrome-webgpu --mac
MAC_RECORD` the Chrome one from the Mac's store.

`THRUM_NAVIGATION=routes` runs NAVIGATION WP7's selection instead: the keeper and the stray hold routes from the
same start to the same place, the keeper skirting the marsh and opening the nav gate in the fence, the stray wading
the marsh and walking round the fence's end, and the keeper's rule moves its goal once a little past the gate. Over
each walker a badge gives its route's next step: white walking to a corner, yellow at a shut nav gate, green
arrived, black searching, red no way. A post in the walker's colour marks its goal. `python3
scripts/nav_valley_routes.py BINDING OUTPUT --routes` writes its views, and its docstring names the tick for each.

### Wildlife selection

NPC WP3's wildlife selection runs with `THRUM_SCENE=forest` and `THRUM_WILDLIFE=1` natively, or `--wildlife on`
for `scripts/capture_v1_browser.mjs`: a herd of 32 crosses from the top of the stand below the ridge to the
riverbank on NAVIGATION's routes, going round the log that falls across its way, and stands along the bank, while
a flock of 56 circles above the stand. Both are drawn as stand-in solids through the navigation overlay, with the
stand's posts and the log. `THRUM_WILDLIFE_FROM=TICKS` (`--wildlife-from TICKS` in Chrome) opens the crossing that
many ticks on. `python3 scripts/nav_valley_routes.py BINDING OUTPUT --wildlife` writes its views, and its
docstring names the tick for each.

## Artifacts and bounds

`runtime.json` joins opportunities, requested/accepted controls, exact submission IDs, adjacent endpoint ticks,
timeline, interpolation alpha, consumed presentation lead, history epoch, device generation, engine presenter
generation, map observations and GPU/CPU samples. The renderer stamps device and presenter identities at actual
submission; presenter generation advances on prepare/resize/device publish and does not identify an OS lease.
Capture
is of the scene grid: surface viewport resize does not relabel old pixels as a new-sized screenshot.

`manifest.json` pins source revision, dirty diff and source files (including untracked implementation), binary,
shaders, cooked products, scenario/parameters, recipe/features, colour/stage and lock/permission observations.
The current V1 route has no independent selected recipe registry; its resolved recipe digest covers the route,
capability record and shaders. Native controls and OS composition are excluded.

The graph copies the actual final SDR engine texture in the ordinary submission, retaining temporal history.
There is no endpoint redraw, extra scene render, second queue or drawable acquisition/lease extension. Six GPU
slots and 96 reusable CPU buffers use 846,028,800 pixel bytes plus 192 GPU staging bytes for exposure within a 1 GiB allowance. This is a bounded
0.8-second CPU burst reserve at 120 records/s, not the four-second session in RAM. Earlier raw-spool
profiles overflowed on this normally 94–97%-full volume. The current writer hashes each original RGBA record,
XORs it with its predecessor, then uses Zstd level 1 with two workers and a 4 MiB window. It preserves every
channel exactly. The ARM SHA-256 path is enabled; the software-only hash was too slow in the feasibility probe.
Compression and disk I/O have separate workers. A finite 64 × 4 MiB encoded-buffer pool absorbs the moving
portion's byte burst; two full-frame codec scratch buffers and codec allocations are additional to pixel leases.
The encoded reserve is sized from the observed ~580 MB / two-second pan burst at a 200 MB/s disk cap, rather
than from the four-second raw session. The inherited file is `F_NOCACHE`; final `fsync` and `F_FULLFSYNC` are
charged after capture. This is not a guarantee on arbitrary scenes or slower disks: run the same series on a new
workload/device. Record all attempts, including refusals; never silently retry a failed continuous proof.
Nonblocking pixel admission and generation checks keep slow/failed capture from stopping the app. Exhaustion,
stale sessions, output-byte refusal, write/flush errors and finalization deadlines produce incomplete results.
Sessions are limited to 1024 full-size records. Raw encoding remains an explicit diagnostic control via
`THRUM_CAPTURE_ENCODING=raw`; it is not the reliable default on this disk.

Each arm records host load averages, a background-process snapshot and one-second `iostat -d -C -U` CPU/disk
samples (first data row averages since boot; default devices include spool disk0). The engine image record's
`readback_copy_gpu_bracket_ns` measures a GPU upper bracket around the texture-to-buffer and 32-byte exposure copies. Real compute
markers read the staging buffer before and after its blit write, forcing WAR/RAW dependencies; stage-boundary
counters measure before-marker end to after-marker end. The bracket includes the after-marker and encoder
transitions; it excludes mapping, CPU row unpacking and timestamp-resolution cost. It uses enabled native
`MAPPABLE_PRIMARY_BUFFERS` plus `TIMESTAMP_QUERY`; unsupported devices explicitly record null. Timers resolve
asynchronously in later coordinator work after completion. Scene GPU timings remain separate; neither measures
a whole-GPU span. Capture-disabled frames allocate no copy timers or marker resources.
Use `--profile` for separate matched CPU-sampled arms. `/usr/bin/sample` begins after the engine's pre-prime ready
marker (observed within 10 ms), samples at 1 ms through process exit, and writes `cpu-sample.txt`; sampling arms
are not used as unprofiled cost baselines.

Capture defaults to sleep-paced elapsed-time opportunities and requested user-interactive thread QoS.
QoS is recorded before/after; it is not CPU affinity. Each opportunity records active thread CPU time, wall time
and its start/end CPU numbers. The lighter sleeping OFF loop can migrate to efficiency cores and run at a
different CPU power state from ON. Do not subtract those noisy callback medians to claim a speedup or observer
cost. `THRUM_CAPTURE_PACING=active` is an explicit **diagnostic cost control**: both OFF and ON actively wait for
the same 120 Hz deadlines, keeping the render owner runnable. It burns CPU in pacing, outside the step/loop
regions; whole-child CPU includes that cost, preparation and warmup. Compare matched active arms for controlled
step/loop overhead, and retain ordinary sleep-paced runs separately. This is not a native/display performance
promotion. `THRUM_CAPTURE_QOS=inherited` retains the inherited class for diagnosis.

Packaging follows capture/drain and durable storage flush. `frames.zst` is itself the lossless source archive:
the independent `zstd` CLI decodes temporal differences, then Python reconstructs full RGBA and checks every
original **pre-encoding** writer SHA-256. Its record order is ordinal; manifest submission records own host time.
`--defer` records a pending, **not complete** manifest so consecutive sessions do not run heavy packaging between
captures. Afterwards run:

```sh
python3 scripts/capture_v1_runtime.py --output tmp/t2-capture-m0/pan --finalize --verify-only
```

This verifies every full source frame without duplicating PNGs/movie. Omit `--verify-only` to create all PNGs,
`timeline.ffconcat`, `preview-1x.mp4` and `contact.png`. PNG round trips must match the same original hashes.
If `zstd` cannot start or finalization cannot read the runtime report or spool, it exits 1 and records
`verification_failure`. Restore the decoder or source access and run the same finalization command on the
retained archive. The retry also works with older manifests that stored a
decoder or packaging error in `failure`. A saved OS error without a filename is retryable if the older driver
recorded that capture had completed, as can happen when a write to an open PNG runs out of space.
`--verify-only` checks the original writer hashes and leaves failed packaging pending. Restore access to
the output directory and any missing preview tools, then omit `--verify-only` to rebuild the generated files.
A failed capture child or a detected source mismatch remains a permanent failure for that capture.
The preview preserves host submission times (synthetic times in fixed mode), holding the previous image across
gaps. One labelled terminal duplicate is not a submission. FFprobe verifies frame coverage and PTS error.
`contact.png` is navigation; inspect native frames/crops and the source sequence. There is no pixel interpolation,
frame synthesis or time compression.

Legacy `THRUM_CAPTURE_MOTION_FRAMES` and `THRUM_CAPTURE_ROUTE` collect the same renderer tap. Their existing
fixed-time clocks, BGRA stream/checkpoint format and endpoint oracles remain unchanged. They are not live-motion proof.

## Retention and handoff

Create a task storage record before bulk work. A four-second session needs 16 GiB free and has a 16 GiB output
allowance including compressed source/PNG/preview coexistence. Run sessions serially. Verify the archive, timing records and
selected promoted evidence before deleting owned reconstructible expanded PNG files. Retain complete local sources
through review with an explicit expiry decision. Promote compact selected excerpts, hashes, timings and previews
to Git. The [current M0 evidence](../.orchestrate/evidence/render/t2-capture-m0/reliability/README.md) records the repeated series, all attempts and controlled observer arms. Local bulk archives are not durable backups; no remote/LFS store is configured or implied.

Archive record ordinal `k` maps to its `submission_id`, RGBA hash and `submit_ns` in `manifest.json`.
`scripts/capture_spool.py:decoded_frames` streams verified originals from `frames.zst` using the writer's hashes
in `runtime.json`. To rebuild PNGs/timeline/preview, run `--finalize` without `--verify-only` in the retained session.
Historical `source-lossless.mkv` archives use the old FFmpeg extraction recipe; they are not the new live format.

Mac M2.3 owns real-window tap/lease qualification; M2.4 owns bounded trace-finalization diagnosis. M2.2 owns
attended built-in-panel swaps with capture OFF and separate ON observer/content arms. Engine timestamps,
requested opportunities and movie PTS prove no compositor swaps, panel refresh, EDR or input-to-photon.
Mac M2 needs T2 M0 only; APPLE-TILE stays parked. Chrome endpoint captures retain fixed-time endpoint/oracle
scope until T2 M1; simulator OS captures retain function/UI scope until T2 M2 supplies submitted output.
Physical-device qualification remains separate.

## Chrome WebGPU

Build the portable game and cooker, then choose a new output directory under `tmp/`:

```sh
sh examples/v1-game/web/build.sh
rustup run stable cargo build --locked --offline -p thrum-cook
python3 "${ORCHESTRATE_LOOP:?Set ORCHESTRATE_LOOP from the installed build-milestone skill}" lock gpu --worktree . -- node scripts/capture_v1_browser.mjs --mode realtime --output tmp/t2-capture-m1/my-route
python3 scripts/package_v1_browser.py --output tmp/t2-capture-m1/my-route
```

If the compiler cache cannot start in the restricted runner, set `RUSTC_WRAPPER=` for the build.
The Chrome command requires Node 24+, this Mac's real Apple M3 Max/Metal WebGPU adapter, Chrome, Xcode's Swift
compiler, local ad-hoc codesigning and LaunchServices. It builds a local background launcher app under the output
folder. LaunchServices gives that app its own permission identity. The launcher only starts Chrome when its
read-only Screen Recording preflight is false, records it again after Chrome exits and never requests access.
The runner refuses software GPUs, unavailable hardware, incomplete exports and a changed permission preflight.
Console state is observed before and after the run. Accepted T2 M1 retains its locked-run capability witness.
For open checks and later consumers, either state or a transition is accepted as witness metadata. The denied
launcher preflights establish independence from desktop capture; no manual console-lock setup is required.

`--mode fixed` uses synthetic 60 Hz world samples and may wait for GPU completion and export. `--mode realtime`
feeds actual elapsed page time to the ordinary web shell. Its visible headless page uses 60 Hz timer opportunities,
with normal visibility, pause, overload and recovery policy. Browser flags and scheduling are recorded. This is a
controlled browser workload. It supplies no actual-tab display or panel timing claim. The original deterministic
`route.html` and its refusal controls retain their existing behavior.

Both modes install the checked-in cooked moving route at its ordinary tick barrier, capture an initial paused
hold, release the normal pause control, run the complete route including its cut, and retain a final hold. The
renderer copies its actual final submitted SDR output in the same coordinator submission. It preserves history,
three GPU slots and eight CPU leases. JS copies a ready image to a typed array and immediately returns its CPU
lease. Up to eight asynchronous HTTP exports are admitted, with a separate eight-request receiver bound. Node's
compression workers package each original RGBA record losslessly. The declared conservative export working
allowance is 32 full frames, in addition to the renderer's 11 frame buffers and codec/runtime allocations.
An export deadline, ring exhaustion, missing submission, write failure or output allowance refusal invalidates
continuous evidence while the ordinary page loop continues. Each session preflights 16 GiB free and caps output
at 16 GiB. Consecutive content qualification must use the consuming workload and retain every attempt.

For `--scene exit --mode realtime`, the ordinary and capture-off arms use the page's animation-frame
callbacks with GPU pass timing disabled. The ordinary 720p SDR arm transfers up to 64 reusable typed arrays
through a dedicated upload worker. The receiver writes originals at their submission offsets in one
bounded disk spool. It verifies and compresses each original after the page signals completion.

The V1 game page accepts `?clouds=shade` for ground shade and `?clouds=sky` for the visible layer and
shade. The capture runner accepts the same selections through `--clouds`. A fixed SDR run with
`--cloud-view path.json` takes one held submission from a cooked valley. The file supplies the camera
`eye` in metres, the pixel `extent` and the game's `params` for the held shot. A realtime cloud route
uses the same browser animation-frame callbacks and upload spool as the exit capture. Its runtime
record preserves the callback timestamps as `raf_ms`.

`manifest.json` pins source files, actual served Wasm/JS/route hashes, cooked root/generation, GPU/browser, launcher,
flags, encoding and permission/lock observations. `runtime.json` retains opportunities, world clocks, pauses,
submission IDs, source ticks/timeline, alpha, history/device/presenter generations and omissions. Renderer
`submit_ms` is monotonic time since the session's origin. The page records a bracket around session creation.
Pixel availability and HTTP completion never become sample times. Images include canvas scene/engine overlays.
DOM controls, browser/native chrome, OS composition and physical output are excluded.

The receiver hashes original RGBA before gzip. Final verification independently decompresses every source and
checks size, hash, contiguous submission IDs and complete head/tail coverage against the shell's presentation
counter. Final storage sync is recorded separately. Deferred packaging verifies PNG round trips and builds a 1×
preview from host submit times in real-time mode, or the declared synthetic times in fixed mode. A terminal
encoding duplicate is labelled. Skipped opportunities preserve elapsed gaps with the previous image held.
`packaging.json` records FFprobe coverage/PTS verification. Retain the compressed full sources through review,
then promote selected native frames, timeline records and previews under the storage rules.

Diagnostic controls use `--control stall`, `resize`, `saturation`, `slow`, `loss` or `off`. The stall blocks actual
page dispatch for 250 ms. Saturation withholds readback collection for two seconds. Slow output delays each
receiver request by 500 ms. Loss destroys the actual GPUDevice with a readback pending, proves authority progress
and stale-session refusal, then captures a replacement-device image. Negative controls return success only when
the expected incomplete outcome is proved, with `complete: false` and `negative_control_pass: true` in the manifest.
The off arm allocates no tap and is labelled `observer_only`. It is for matched observer cost. It cannot supply
image evidence. Rerun existing actual-tab/visibility/device-loss checks separately with `scripts/check_v1_browser.mjs`.

## iOS simulator submitted-output workflow

From the repository root, point `ORCHESTRATE_LOOP` to `skills/orchestration/lead/scripts/agent_loop.py`
in the installed orchestrate plugin and use a new output directory.

```sh
ORCHESTRATE_SCRIPT="${ORCHESTRATE_LOOP:?Set ORCHESTRATE_LOOP to the installed agent_loop.py}" python3 "$ORCHESTRATE_LOOP" lock simulator --worktree . -- python3 scripts/capture_v1_simulator.py --case all --output tmp/t2-capture-m2/my-route
```

The command takes the exclusive simulator lock for the whole run, including the build and cook. Keep the
turn within the 30-minute hold limit. The capture records the actual native foreground engine texture.
The [shared lifecycle](plans/SESSION/DESIGN.md#simulator-lifecycle-in-the-proof-harnesses-wp5) starts each run with a fresh app installation and data container, a new proof directory and cleared XCTest
runner state. The supervisor holds admission across the LaunchServices handoff and verifies shutdown before
release on completion, worker failure or cancellation. The owned device stays shut down for reuse.

The attributed LaunchServices parent performs denied read-only Screen Recording preflights before and after.
Console observations are witness metadata with no admission condition. `--no-build` reuses the linked app and
cooker and records their exact hashes.

Cases include disabled capture, three held-world cooked pans, running semantic axes, an eight-second render stall, pending surface/background/device retirement, ring saturation, explicit Raw slow-output refusal and the existing real UIKit touch/rotation regression. Simulator function is qualified separately from physical iPhone/display performance. Native UIKit and OS composition are excluded from the texture. The portrait diagnostic controlled actor can be outside the camera, so visible autonomous grid motion and committed semantic actor movement are separate observations.

The simulator uses six GPU slots, 32 CPU buffers and a 1 GiB pixel allowance, plus the shared finite 256 MiB encoded reserve and codec scratch. Writer output is bounded at 8 GiB, 1,024 records, 16 seconds and ten seconds to finalize. The complete driver preflights 20 GiB. Exhaustion/cancellation refuses continuous evidence. Callback dispositions and exact source extent, adjacent endpoint, alpha, history, surface/device identity and original hashes accompany every session. Source images retain native resolution.

`python3 scripts/package_v1_simulator.py --session <output>/01-pan` independently decodes every original, verifies PNG round trips and packages a VFR 1x viewing aid from actual submission time. Selected full-native PNGs and native crops accompany the preview. Keep full local spools through review. The driver restarts IconServices only in its owned simulator before app launch to recover headless fresh-device startup. See [M2 qualification](../.orchestrate/evidence/render/t2-capture-m2/qualified/README.md) for measured results, exact provenance, exceptions and retention.

## SDK tools page crowd proof

Run `python3 scripts/sdk_tools_page.py mac-metal` under the GPU lock, or use
`chrome-webgpu` under the Chrome lock. This installs the candidate from a local
Git source, generates a game outside the checkout, and drives the real game
and its separate tools page. The windowed Metal take uses the submitted-output
tap with a fixed observation step. Chrome advances its capture at fixed samples
through the ordinary WebGPU page. The proof writes the browser screenshots,
committed reads and submitted-image records together under the GAME-SDK
working evidence folder.

On the Mac, add `--key-bindings-only` to exercise the F2 and disabled overrides
with a recording opener instead of running the crowd inspection.
