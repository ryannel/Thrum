# CLOUDS plan

[Design](DESIGN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[brief](BRIEF.md) · [module list](../ARCHITECTURE.md) · [reviews](RECORD.json)

Before any work package, read [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff),
[the seam rulings](../ARCHITECTURE.md#seam-rulings-for-clouds) and
[Exact baselines](../ARCHITECTURE.md#exact-baselines).

## Next session on water, air and light

Run the [player visual battery](../../CAPTURE.md#visual-battery) on both targets
before selecting fixes. Keep independent reviews of the same round separate
until ranking. Revisit the top three engine defects at the same tick after a change, then
walk the full battery again and rerank.

Judge the waterline, mist, sunlight and cost together in
[the two-launch crossing](../../CAPTURE.md#weather-passages). The
[measured trim](DESIGN.md#what-to-compare-across-water-air-and-light) is in the design. The stripe is
paint. Test immersion against the shell. [Powered wash](../../../.orchestrate/evidence/CLOUDS/crossing-light/drive/README.md)
carries the film. [Bow entry](../../../.orchestrate/evidence/CLOUDS/crossing-light/entry/README.md)
now sends shorter waves through it. Check the outside bow in the turn
and the breakup of the reflected Sun along the trailing ridges. Check
the window openings in direct and reflected views against the
[measured foreground light](../../../.orchestrate/evidence/CLOUDS/crossing-light/light/README.md).
Keep the [moving cost check](../../../.orchestrate/evidence/CLOUDS/crossing-light/map/README.md)
beside the fixed view. Frame gaps still exceed the 30 Hz budget.

The rest of the comparisons, across water, air and the weather types, are in
[what to compare across water, air and light](DESIGN.md#what-to-compare-across-water-air-and-light).

## Weather-front delivery

Check the [front](DESIGN.md#a-storm-moving-across-the-valley) over land and sea
through a full turn at play speed. Compare line and local initiation.
[Measure play](../../CAPTURE.md#weather-in-play) at 2560 × 1440 across settings
and internal scales. Isolate the coast's water and compare spatial and average
air on the [shore walk](../../CAPTURE.md) at 1× and 60×. Resolve roofs, wetting and water response at the first hit
before enabling this rain in sheltered or wettable places.

## Open for the human

- Assumption: general Mac measurements use 2560×1440 pending the showcase extent. WP17.7 uses the [gameplay qualification protocol](DESIGN.md#gameplay-cost-wp177).
- Assumption: sunset uses ordinary valley framing, fair or overcast weather and a matching cloud-off control.
- Assumption: the fair sky qualifies on the 8.33 ms frame and displayed cadence at 67%. The 1.00 ms cloud target is a tripwire only.
- Assumption: tripped cost records require the builder’s written finding, regardless of magnitude.

## WP1 The weather over any place and time is computed on the CPU alone, from a clear sky to overcast, and repeats exactly: done

## WP13 Mist, fog and low cloud over any ground are computed on the CPU alone, and a game can ask how far it can see: done

## WP2 Cloud shade crosses the valley in step with the weather, with no cloud drawn: done

## WP3 Fair-weather cumulus stands over the valley under the engine's own sky, and what it costs is on record against the display's refresh

## WP4 The same sky and the same shade draw in Chrome

## WP5 Clouds are lit through the whole day: bright sides and shadowed bases at noon, a silver lining against the Sun, sunset colour, and dark shapes against the stars

## WP18 Small cloud products check Metal and portable limits with headroom

## WP6 A cloud made as content stands in the sky where the weather or the game puts it, lit and shading like the clouds around it, and one grows through its staged keys

## WP7 The sky runs from clear through fair and broken to overcast and back, and its clouds drift, form, grow and thin

## WP19 While clouds drift, the game can say where each lost refresh went, and the losses the clouds cause are fixed

## WP20 With clouds drifting, the player sees a new frame as steadily as in the same game without them, in its ordinary window on the Mac

## WP8 Under a clouded sky the land is lit by the clouds: an overcast valley is grey and soft, haze dims with it, and polished surfaces reflect the clouds

## WP9 A visitor changes coverage, cloud type, wind and time of day with the controls, and the sky holds up in motion, on the Mac and in Chrome

## WP10 The twelve accepted cloud volumes and the growing congestus each read as themselves in the finished sky

## WP14 Mist lies in the valley's hollows and fades the land near the camera, in the land's own light

## WP15 Mist and fog banks reach the horizon, low cloud hides the hilltops, and a climbing camera passes into the cloud and out above it

## WP16 Through a day mist forms after dusk and burns off in the morning, haze runs from crisp to murky, and a visitor sets them, on the Mac and in Chrome

## WP11 Clouds drift over the open sea, shade it and show in its reflections, and a fog bank drifts ashore

## WP23 The weather's own clouds take a new form, a cluster of rounded heaps, in what a game reads and in stills drawn from it on the CPU

## WP24 The engine draws, shades and answers for the new cloud form on the Mac and in Chrome, and the old form is gone

## WP26 The owner accepts the fair-weather sky in both valley pans: done

## WP28 The fair valley updates its weather and cloud shadows within the cloud budget: done

## WP37 A fair bank grows over the ridge without bobbing: done

## WP40 The fair bank’s lower shoulder recedes between overlapping sunlit billows: done

## WP42 The cloud bank keeps its depth as dusk crosses the forest hollow: done

[Handoff](../../../.orchestrate/evidence/CLOUDS/WP42-handoff.md) · [Record](RECORD.json)

## WP41 At noon, exposed cloud shoulders catch the Sun and thin fringes show sky through them: done

## WP38 Banks, clearings and wisps keep their shape as the player turns and walks: done

## WP39 Sunlight picks out crowns, rims and sheltered cores over the valley: done

## WP45 The proving ground's cloud and frame-graph device tests pass on main again: done

## WP43 Distant cloud banks cost one read a sample and keep their form: done

## WP44 Land in view and the clouds’ updates cost the frame only when something changed: done

## WP46 Clouds keep their sunlit shoulders and shaded recesses with their light read from a cache: done

## WP47 The cloud march spends its time only where cloud is, and the sky looks the same: done

## WP53 The plume cloud device checks compile only the pipelines they run, and the hourly GPU check stops timing out on them: done

## WP48 A cloud cost tripwire that trips is answered by what its builder found, and never by the script: done

## WP49 Moving the camera no longer refills the Sun path under placed clouds: done

## WP50 A weather change keeps the sky's sparse refresh: done

## WP51 A moving Sun keeps the sky's sparse refresh: done

## WP52 Thin wisps break up and thick clouds show layered relief: done

## WP56 Two small trials say whether fair clouds should be drawn a different way

The one cloud package of [the north star](../NORTH-STAR.md). Work on a branch, keep the code off `main`, and stop each trial at its first clear answer.
WP54, WP55 and WP29 wait for the result. [Design](DESIGN.md#two-trials-before-more-cloud-work-wp56)

## WP54 The cloud march skips eroded-clear air, refines only cloud silhouettes and keeps the sky's detail

[Handoff](../../../.orchestrate/evidence/CLOUDS/WP29-handoff.md) · [Design](DESIGN.md#gameplay-cost-structure-wp43-wp44-and-wp29)

## WP55 Volume fills, light-cache sweeps and cloud compose touch only occupied cloud

[Design](DESIGN.md#gameplay-cost-structure-wp43-wp44-and-wp29)

## WP29 The stable, detailed valley sky runs at gameplay cost

Integrate WP43–55 and measure the running sky (`gpu.alone` when available). If the repeated screen still misses 8.33 ms, end `BLOCKED` with in-run attribution and build no further reduction here. Deliver the replay, screen and prepared binary for WP17. [Design](DESIGN.md#fair-weather-renderer-repair-wp28-and-wp29) · [Limits](DESIGN.md#gameplay-cost-wp177)

## WP17 The valley clouds hold their form, low-Sun relief and motion at gameplay settings

Time the whole scene with clouds on and off by `BENCHMARKS` WP9's command at both heights. Retain WP17.10’s controls and refresh WP17.5’s fixture on the qualified digest.

## WP32 A sunset candidate passes the valley inspections on Metal and Chrome

Build from WP17 on a local trial branch retained until owner acceptance. Hand off the lead-approved visual trial, prepared binary and per-height fair reuse decisions. [Attempt limit and inspection](DESIGN.md#sunset-lighting-wp27)

## WP27 The owner accepts a gorgeous sunset over the valley clouds

Time the held sunset, the descent and fair noon whole, as WP17 does. Match the qualified digest to WP32’s clips and refresh WP17.5’s fixture before owner acceptance and merge.

decides: human — Does the qualified sunset meet the forest showcase’s whole-look bar in motion? Recommend acceptance when lit crowns, sheltered bodies, terrain light and motion hold together on both targets.

## WP12 On the Mac's Apple recipe the sky runs with MetalFX and the governor, its cadence on the built-in display is on record, and the module is closed

Run WP12.1's check first. If it fails, end `BLOCKED` with `needs_dependency` and build nothing. WP12.6 needs
the owner's attended sitting; do every other item first.

## WP22 Below broken cloud, shafts of sunlight stand in the valley's mist

Follow [the broken-cloud shaft follow-up](DESIGN.md#the-broken-cloud-shaft-follow-up-wp22). Take
WP22.6's starting cost arms first, and note that commit for WP22.8.
