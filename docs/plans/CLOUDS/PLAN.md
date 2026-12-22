# CLOUDS plan

[Design](DESIGN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[brief](BRIEF.md) · [module list](../ARCHITECTURE.md)

Before any work package, read [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff),
[the seam rulings](../ARCHITECTURE.md#seam-rulings-for-clouds) and
[Exact baselines](../ARCHITECTURE.md#exact-baselines).

## Next session on water, air and light

Run the [player visual battery](../../CAPTURE.md#visual-battery) on both targets
before selecting fixes. Keep independent reviews of the same round separate
until ranking. Revisit the top three engine defects at the same tick after a change, then
walk the full battery again and rerank.

Use [the two-launch crossing](../../CAPTURE.md#weather-passages) to
judge the waterline, mist, sunlight and cost together. The first
[pressure comparison](../../../.orchestrate/evidence/CLOUDS/crossing-light/research/README.md)
reduced the median gap between the stripe and the water at the transom
from 77 to 7 cm at the same speed. Calibrating [displacement](../../../.orchestrate/evidence/CLOUDS/crossing-light/hydro/README.md)
against the immersed triangles then put that gap near 10 cm with at
least 68 cm over the stern keel in the measured turn. The stripe is
paint. Test immersion against the shell. [Powered wash](../../../.orchestrate/evidence/CLOUDS/crossing-light/drive/README.md)
carries the film. [Bow entry](../../../.orchestrate/evidence/CLOUDS/crossing-light/entry/README.md)
now sends shorter waves through it. Check the outside bow in the turn
and the breakup of the reflected Sun along the trailing ridges. Check
the window openings in direct and reflected views against the
[measured foreground light](../../../.orchestrate/evidence/CLOUDS/crossing-light/light/README.md).
Keep the [moving cost check](../../../.orchestrate/evidence/CLOUDS/crossing-light/map/README.md)
beside the fixed view. Frame gaps still exceed the 30 Hz budget.

The sky and the lake now follow the incoming air's [particle growth](../../../.orchestrate/evidence/CLOUDS/crossing-light/humidity/README.md).
Check the [wind shift](../../../.orchestrate/evidence/CLOUDS/crossing-light/renewal/README.md)
against its damp control and keep `crossing.pair.solar` for direct glare.

Review the [display response](../../../.orchestrate/evidence/CLOUDS/crossing-light/filmic/README.md),
[near mist](../../../.orchestrate/evidence/CLOUDS/crossing-light/intervals/README.md)
and [receiver light](../../../.orchestrate/evidence/CLOUDS/crossing-light/contact/README.md)
separately. Check the moving shore and a dry hull against the same sky. Keep
the coast in the Chrome run because it exercises a different lighting variant.

1. Reproduce `crossing.pair` and its air control on Metal and Chrome.
   Follow seconds 5–8 from the bow through the turn. Keep a second
   run with `.solar`. Measure [play](../../CAPTURE.md#weather-in-play)
   from the fixed `crossing.across` view with capture off. Separate
   submission, completion and GPU passes. Keep the [water cost
   tripwire](../WATERS/PLAN.md#current-delivery-and-remaining-work).
2. At the same tick compare the six incident-wave stations, hull pose
   and visible water beside the transom. Separate self pressure, the
   travelling wake and trim before changing the coupling. Keep replay
   independent of render cadence. Check foam, reflection and refraction
   at contact from both boats.
3. Follow the [returning light](DESIGN.md#light-returning-from-water)
   from sky through mist to water. Check the reflected path near the
   Sun, then linear radiance, metering and display highlights separately.
   Preserve dusk, cloud shade and the moonless walk. Repeat at play speed
   in `hollow.at47000.walk` and on the coast in `squall.at1270.walk`.

Keep the [ground checks](DESIGN.md#rolling-ground-mist-and-passing-bodies).
Compare damp and dry inflow at 15, 32 and 55 m, cloud shadow and full
heating at the hollow, and rolling mist after days of wind. Watch the
[low deck](DESIGN.md#resolving-the-shallow-cloud-above-the-bank) for
repeated spacing. Keep the fixed-clock films separate from play cadence.

## Next comparison across weather types

Use the [paired player](../../CAPTURE.md#weather-passages) for all eight
passages and the lighting controls on one revision. Follow the [motion
and cause checks](DESIGN.md#what-counts-as-a-pass) with the surveys.
Check shower onset, the receding anvil, the two winds above the pass,
the moisture edge, the ridge lens and the structure of the marine deck.
Follow twilight light through foreground air, star gaps and water reflections.

## Weather-front delivery

Check the [front](DESIGN.md#a-storm-moving-across-the-valley) over land and sea
through a full turn at play speed. Compare line and local initiation.
[Measure play](../../CAPTURE.md#weather-in-play) at 2560 × 1440 across settings
and internal scales. Isolate the coast's water and compare spatial and average
air on the [shore walk](../../CAPTURE.md) at 1× and 60×. Keep formal work package
runs separate. Resolve roofs, wetting and water response at the first hit
before enabling this rain in sheltered or wettable places.

## Open for the human

- Assumption: general Mac measurements use 2560×1440 pending the showcase extent. WP17.7 uses the [gameplay qualification protocol](DESIGN.md#gameplay-cost-wp177).
- Assumption: sunset uses ordinary valley framing, fair or overcast weather and a matching cloud-off control.
- Assumption: the fair sky qualifies on the 8.33 ms frame and displayed cadence at 67%. The 1.00 ms cloud target is a tripwire only.
- Assumption: tripped cost records require the builder’s written finding, regardless of magnitude.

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

## WP47 The cloud march spends its time only where cloud is, and the sky looks the same: done

[Review](../../../.orchestrate/evidence/CLOUDS/WP47-review.md)

## WP53 The plume cloud device checks compile only the pipelines they run, and the hourly GPU check stops timing out on them: done

[Review](../../../.orchestrate/evidence/CLOUDS/WP53-review.md)

## WP48 A cloud cost tripwire that trips is answered by what its builder found, and never by the script: done

[Review](../../../.orchestrate/evidence/CLOUDS/WP48-review.md)

## WP49 Moving the camera no longer refills the Sun path under placed clouds: done

[Review](../../../.orchestrate/evidence/CLOUDS/WP49-review.md)

## WP50 A weather change keeps the sky's sparse refresh: done

[Review](../../../.orchestrate/evidence/CLOUDS/WP50-review.md)

## WP51 A moving Sun keeps the sky's sparse refresh: done

[Review](../../../.orchestrate/evidence/CLOUDS/WP51-review.md)

## WP52 Thin wisps break up and thick clouds show layered relief: done

[Review](../../../.orchestrate/evidence/CLOUDS/WP52-review.md)

## WP54 The cloud march skips eroded-clear air, refines only cloud silhouettes and keeps the sky's detail

[Handoff](../../../.orchestrate/evidence/CLOUDS/WP29-handoff.md) · [Design](DESIGN.md#gameplay-cost-structure-wp43-wp44-and-wp29)

## WP55 Volume fills, light-cache sweeps and cloud compose touch only occupied cloud

[Design](DESIGN.md#gameplay-cost-structure-wp43-wp44-and-wp29)

## WP29 The stable, detailed valley sky runs at gameplay cost

Integrate WP43–55 and measure the running sky (`gpu.alone` when available). If the repeated screen still misses 8.33 ms, end `BLOCKED` with in-run attribution and build no further reduction here. Deliver the replay, screen and prepared binary for WP30–31. [Design](DESIGN.md#fair-weather-renderer-repair-wp28-and-wp29) · [Limits](DESIGN.md#gameplay-cost-wp177)

## WP30 The fair sky’s window and full-screen brackets are recorded at 2 m

Time the prepared WP29 binary. [GPU and cadence protocol](DESIGN.md#gameplay-cost-wp177)

## WP31 The fair sky’s window and full-screen brackets are recorded at 40 m

Use WP30’s binary and protocol.

## WP17 The valley clouds hold their form, low-Sun relief and motion at gameplay settings

Export WP30–31’s timing-off traces, verify coverage and score cadence before qualifying the fair renderer alongside its player views and seeded field. Retain WP17.10’s controls and refresh WP17.5’s fixture on the qualified digest.

## WP32 A sunset candidate passes the valley inspections on Metal and Chrome

Build from WP17 on a local trial branch retained until owner acceptance. Hand off the lead-approved visual trial, prepared binary and per-height fair reuse decisions. [Attempt limit and inspection](DESIGN.md#sunset-lighting-wp27)

## WP33 The sunset trial supplies held sunset brackets at both heights

Run the prepared WP32 trial in the window and at full screen.

## WP34 The sunset trial supplies twilight descent brackets at both heights

Match the solar ticks across all arms on WP32’s binary.

## WP35 The sunset trial supplies fair noon brackets at both heights

Remeasure full-screen fair only at heights where WP32 found the workload or settings changed or equivalence is unproven.

## WP27 The owner accepts a gorgeous sunset over the valley clouds

Export WP33–35’s timing-off traces, verify coverage and score cadence. Match the qualified digest to WP32’s clips and refresh WP17.5’s fixture before owner acceptance and merge. Prepare the accepted binary, cooked valley and wind recorder for WP36.

decides: human — Does the qualified sunset meet the forest showcase’s whole-look bar in motion? Recommend acceptance when lit crowns, sheltered bodies, terrain light and motion hold together on both targets and the Mac release passes its cadence and GPU limits.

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
