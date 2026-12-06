# CLOUDS plan

[Design](DESIGN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[brief](BRIEF.md) · [module list](../ARCHITECTURE.md)

Before any work package, read [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff),
[the seam rulings](../ARCHITECTURE.md#seam-rulings-for-clouds) and
[Exact baselines](../ARCHITECTURE.md#exact-baselines).

## Open for the human

- Assumption: WP37–39 use the cooked valley while SHOWCASE builds the forest sightline.
- Assumption: general Mac measurements use 2560×1440 pending the showcase extent. WP17.7 uses the [gameplay qualification protocol](DESIGN.md#gameplay-cost-wp177).
- Assumption: sunset uses ordinary valley framing, fair or overcast weather and a matching cloud-off control.

## WP1 The weather over any place and time is computed on the CPU alone, from a clear sky to overcast, and repeats exactly: done
[Review](RECORD.json)

## WP13 Mist, fog and low cloud over any ground are computed on the CPU alone, and a game can ask how far it can see: done
[Review](RECORD.json)

## WP2 Cloud shade crosses the valley in step with the weather, with no cloud drawn: done
[Review](RECORD.json)

## WP3 Fair-weather cumulus stands over the valley under the engine's own sky, and what it costs is on record against the display's refresh

[Review](RECORD.json)

## WP4 The same sky and the same shade draw in Chrome

[Review](RECORD.json)

## WP5 Clouds are lit through the whole day: bright sides and shadowed bases at noon, a silver lining against the Sun, sunset colour, and dark shapes against the stars

[Review](RECORD.json)

## WP18 Small cloud products check Metal and portable limits with headroom

[Review](RECORD.json)

## WP6 A cloud made as content stands in the sky where the weather or the game puts it, lit and shading like the clouds around it, and one grows through its staged keys

[Review](RECORD.json)

## WP7 The sky runs from clear through fair and broken to overcast and back, and its clouds drift, form, grow and thin

[Review](RECORD.json)

## WP19 While clouds drift, the game can say where each lost refresh went, and the losses the clouds cause are fixed

[Review](RECORD.json)

## WP20 With clouds drifting, the player sees a new frame as steadily as in the same game without them, in its ordinary window on the Mac

[Review](RECORD.json)

## WP8 Under a clouded sky the land is lit by the clouds: an overcast valley is grey and soft, haze dims with it, and polished surfaces reflect the clouds

[Review](RECORD.json)

## WP9 A visitor changes coverage, cloud type, wind and time of day with the controls, and the sky holds up in motion, on the Mac and in Chrome

[Review](RECORD.json)

## WP10 The twelve accepted cloud volumes and the growing congestus each read as themselves in the finished sky

[Review](RECORD.json)

## WP14 Mist lies in the valley's hollows and fades the land near the camera, in the land's own light

[Review](RECORD.json)

## WP15 Mist and fog banks reach the horizon, low cloud hides the hilltops, and a climbing camera passes into the cloud and out above it

[Review](RECORD.json)

## WP16 Through a day mist forms after dusk and burns off in the morning, haze runs from crisp to murky, and a visitor sets them, on the Mac and in Chrome

[Review](RECORD.json)

## WP11 Clouds drift over the open sea, shade it and show in its reflections, and a fog bank drifts ashore

[Review](RECORD.json)

## WP23 The weather's own clouds take a new form, a cluster of rounded heaps, in what a game reads and in stills drawn from it on the CPU

[Review](RECORD.json)

## WP24 The engine draws, shades and answers for the new cloud form on the Mac and in Chrome, and the old form is gone

[Review](RECORD.json)

## WP26 The owner accepts the fair-weather sky in both valley pans: done

[Recorded decision](RECORD.json)

## WP28 The fair valley updates its weather and cloud shadows within the cloud budget: done

[WP28 record](RECORD.json)

## WP37 A fair bank grows over the ridge without bobbing: done

[Review](../../../.orchestrate/evidence/CLOUDS/WP37-review.md)

## WP40 The fair bank’s lower shoulder recedes between overlapping sunlit billows: done

[Review](../../../.orchestrate/evidence/CLOUDS/WP40-review.md)

## WP42 The cloud bank keeps its depth as dusk crosses the forest hollow

Resume from `build/clouds-35c3c214` at `27216d22f118`. Its exact combined playable, `3118ae27e5dd`, includes the existing ENVIRONMENT WP3 repair. Start with that playable and its recorded target takes. Keep the route, exposure, weather and ground medium fixed. [Playable bundle, takes and replay recipe](../../../.orchestrate/evidence/CLOUDS/WP42/PROTECTED-SHOULDER.md)

Judge the bank in the full dusk passage on Mac Metal and hardware Chrome WebGPU. Look for the warm transmitting fringe against the darker body, then follow the bank into blue hour for depth and any defect in the cloud itself. Give ENVIRONMENT WP1 the qualified CLOUDS and playable revisions, launch settings and target takes. WP1 owns the whole-scene judgement, including stepped ground and mist contact with the hollow. [WP42 handoff](../../../.orchestrate/evidence/CLOUDS/WP42-handoff.md) · [ENVIRONMENT WP1](../ENVIRONMENT/PLAN.md#wp1-hold-a-sunset-change-the-weather-and-watch-midnight-pass)

## WP41 At noon, exposed cloud shoulders catch the Sun and thin fringes show sky through them

The trial on the seed-39 fair 40 m owner and opposite noon holds reached its revision limit at `36828e7ec`. Both target inspections remain open. WP38 still needs a qualified noon commit, both playable builds and their held-view recipes. [Noon trial and revision limit](DESIGN.md#noon-light-on-the-retained-banks-wp41) · [Trial handoff](../../../.orchestrate/evidence/CLOUDS/WP41-handoff.md)

## WP38 Banks, clearings and wisps keep their shape as the player turns and walks

Integrate WP41’s qualified field, lighting and reconstruction with the current tree. On Metal and portable Chrome, replay the broken 40 m dense-current/production pair, the fair and broken pans at 2 m and 40 m, and the translating turn/cut/return in both weather states. Keep the first submitted frame and history receipt at each cut. Use Chrome takes free of overload and timestamp clamps. Refresh the affected keyed, work and GPU measurements on both targets, including lighting cost. Merge after all three WP38 items pass. [Builder handoff](../../../.orchestrate/evidence/CLOUDS/WP38-handoff.md) · [Replay recipes](../../../.orchestrate/evidence/CLOUDS/WP38/noon-relief/playable/README.md)

## WP39 Sunlight picks out crowns, rims and sheltered cores over the valley

Carry WP41’s noon lighting and WP42’s low-Sun result through the full fair and broken daylight replay on the WP38-qualified field. WP39 owns the 10° hold, descent, terrain response and shared optical-path inspection. Deliver the same playable passage on both targets.

## WP29 The stable, detailed valley sky runs at gameplay cost

Measure the running sky from WP37–40. Deliver its gameplay replay, the capture-off screen and the prepared binary for WP30–31. [Repair and qualification](DESIGN.md#fair-weather-renderer-repair-wp28-and-wp29)

## WP30 The fair sky’s window and full-screen brackets are recorded at 2 m

Time the prepared WP29 binary. [GPU and cadence protocol](DESIGN.md#gameplay-cost-wp177)

## WP31 The fair sky’s window and full-screen brackets are recorded at 40 m

Use WP30’s binary and protocol.

## WP17 The valley clouds hold their form, low-Sun relief and motion at gameplay settings

Export WP30–31’s timing-off traces, verify coverage and compare cadence with the off flanks before qualifying the fair renderer alongside its player views and seeded field. Retain WP17.10’s archived controls and refresh WP17.5’s fixture on the qualified digest.

## WP32 A sunset candidate passes the valley inspections on Metal and Chrome

Build from WP17 on a local trial branch retained until owner acceptance. Hand off the lead-approved visual trial, prepared binary and per-height fair reuse decisions. [Attempt limit and inspection](DESIGN.md#sunset-lighting-wp27)

## WP33 The sunset trial supplies held sunset brackets at both heights

Run the prepared WP32 trial in the window and at full screen.

## WP34 The sunset trial supplies twilight descent brackets at both heights

Match the solar ticks across all arms on WP32’s binary.

## WP35 The sunset trial supplies fair noon brackets at both heights

Remeasure full-screen fair only at heights where WP32 found the workload or settings changed or equivalence is unproven.

## WP27 The owner accepts a gorgeous sunset over the valley clouds

Export WP33–35’s fresh timing-off traces, verify coverage and compare cadence with the off flanks. Match the qualified digest to WP32’s player clips and refresh WP17.5’s fixture before seeking owner acceptance and merging the trial. Prepare the accepted binary, cooked valley and wind recorder for WP36.

decides: human — Does the qualified sunset meet the forest showcase’s whole-look bar in motion? Recommend acceptance when the lit crowns, sheltered bodies, terrain light and stable motion hold together in ordinary play on both targets and the matched Mac release passes its existing cadence and GPU limits.

## WP36 The accepted renderer records one quiet wind series on the built-in display

Record the eleven consecutive WP20 arms under `.orchestrate/evidence/CLOUDS/WP36/wind/`.

## WP25 With the new clouds drifting, the player still sees a new frame as steadily as in the same game without them

In review, verify the accepted binary, decode WP36’s eleven traces and score each wind arm against its two off flanks. Retain any failed series for the lead. [Wind protocol](DESIGN.md#holding-the-displays-refresh-while-clouds-drift-wp19-and-wp20)

## WP12 On the Mac's Apple recipe the sky runs with MetalFX and the governor, its cadence on the built-in display is on record, and the module is closed

Run WP12.1's check first. If it fails, end `BLOCKED` with `needs_dependency` and build nothing. WP12.6 needs
the owner's attended sitting; do every other item first.

## WP22 Below broken cloud, shafts of sunlight stand in the valley's mist

Follow [the broken-cloud shaft follow-up](DESIGN.md#the-broken-cloud-shaft-follow-up-wp22). Take
WP22.6's starting cost arms first, and note that commit for WP22.8.
