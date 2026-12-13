# CLOUDS plan

[Design](DESIGN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[brief](BRIEF.md) · [module list](../ARCHITECTURE.md)

Before any work package, read [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff),
[the seam rulings](../ARCHITECTURE.md#seam-rulings-for-clouds) and
[Exact baselines](../ARCHITECTURE.md#exact-baselines).

## Open for the human

- Assumption: general Mac measurements use 2560×1440 pending the showcase extent. WP17.7 uses the [gameplay qualification protocol](DESIGN.md#gameplay-cost-wp177).
- Assumption: sunset uses ordinary valley framing, fair or overcast weather and a matching cloud-off control.
- Assumption: the fair sky qualifies on the 8.33 ms frame and displayed cadence at 67%. The 1.00 ms cloud cost is a design target recorded as a tripwire, as the project settings ask of speed, and no longer stops a qualification by itself.
- Assumption: a cost tripwire that trips needs the builder's written finding before its record checks. No figure fails by its size.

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

## WP42 The cloud bank keeps its depth as dusk crosses the forest hollow: done

[Handoff](../../../.orchestrate/evidence/CLOUDS/WP42-handoff.md) · [Record](RECORD.json)

## WP41 At noon, exposed cloud shoulders catch the Sun and thin fringes show sky through them: done

[Review](../../../.orchestrate/evidence/CLOUDS/WP41-review.md)

## WP38 Banks, clearings and wisps keep their shape as the player turns and walks: done

[Review](../../../.orchestrate/evidence/CLOUDS/WP38-review.md)

## WP39 Sunlight picks out crowns, rims and sheltered cores over the valley: done

[Review](../../../.orchestrate/evidence/CLOUDS/WP39-review.md)

## WP45 The proving ground's cloud and frame-graph device tests pass on main again: done

[Review](../../../.orchestrate/evidence/CLOUDS/WP45-review.md)

## WP43 Distant cloud banks cost one read a sample and keep their form: done

[Review](../../../.orchestrate/evidence/CLOUDS/WP43-review.md)

## WP44 Land in view and the clouds’ updates cost the frame only when something changed: done

[Review](../../../.orchestrate/evidence/CLOUDS/WP44-review.md)

## WP46 Clouds keep their sunlit shoulders and shaded recesses with their light read from a cache: done
[Review](../../../.orchestrate/evidence/CLOUDS/WP46-review.md)

## WP47 The cloud march spends its time only where cloud is, and the sky looks the same

Take WP47.1's before arms first, on WP46's merged build. The 12 December diagnostic patch, `.orchestrate/evidence/CLOUDS/WP29/session4/ab-arms.patch`, is not for merge as it stands, but has arms for constant lighting, no detail noise and the march skipped (codes 17, 49 and 81 in `cloud_ab_arm`). [Structure](DESIGN.md#gameplay-cost-structure-wp43-wp44-and-wp29)

## WP48 A cloud cost tripwire that trips is answered by what its builder found, and never by the script

[Rule](DESIGN.md#a-cost-tripwire-that-trips-is-answered-by-the-builder-not-by-the-script-wp48)

## WP49 Moving the camera no longer refills the Sun path under placed clouds

[Rule](DESIGN.md#a-changed-placed-map-ages-the-suns-path-and-never-refills-it-wp49)

## WP50 A weather change keeps the sky's sparse refresh

[Rule](DESIGN.md#a-global-change-is-judged-across-the-refresh-cycle-wp50-and-wp51)

## WP51 A moving Sun keeps the sky's sparse refresh

## WP29 The stable, detailed valley sky runs at gameplay cost

Integrate WP43–51 and measure the running sky. If the repeated screen still misses 8.33 ms, end `BLOCKED` with the in-run attribution of what remains and build no further reduction here. Deliver its gameplay replay, the capture-off screen and the prepared binary for WP30–31. Take the screen with `gpu.alone` when the machine allows. [Repair and qualification](DESIGN.md#fair-weather-renderer-repair-wp28-and-wp29) · [Frame limit and cloud target](DESIGN.md#gameplay-cost-wp177)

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
