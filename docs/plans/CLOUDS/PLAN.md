# CLOUDS plan

[Design](DESIGN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[brief](BRIEF.md) · [module list](../ARCHITECTURE.md)

Before any work package, read [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff),
[the seam rulings](../ARCHITECTURE.md#seam-rulings-for-clouds) and
[Exact baselines](../ARCHITECTURE.md#exact-baselines).

## Open for the human

- Assumption: clouds, mist and fog share one droplet field. Mist forms after dusk, burns off after sunrise and takes the day's light.
- Assumption: a camera 2–40 m above terrain can enter low cloud and emerge above a layered deck on a summit.
- Assumption: headless visibility through a placed cloud is a marked estimate unless the game supplies its voxels.
- Assumption: scenes can omit shade, visible sky, world light, shapes or ground condensate at zero cost. Shade from cooked shapes still needs their loaded volumes (27 MiB).
- Assumption: a game may place up to 16 shapes.
- Assumption: droplets determine first-order scattering. Builders may tune the multiple-scattering flux solution by eye.
- Assumption: the owner's 14 November licence covers Broadsides-authored work, including its cloud library. Third-party licences apply separately. GPL and share-alike material stay excluded.
- Assumption: clouds are opt-in in `examples/v1-game` and `examples/water`. The V1 exit scene stays as agreed.
- Assumption: scope excludes Broadsides' ten genera, squalls, warm fronts, rain, simulation-written clouds, wind-locked clouds and lamps glowing in fog.
- Assumption: time-lapse spans 1×–60× and the horizon extends about 200 km.
- Assumption: cost measurements use the Mac at 2560×1440 pending the showcase extent. WP17.7 uses the separate [gameplay window, full-screen run and budget](DESIGN.md#gameplay-cost-wp177).
- Assumption: the fair sky has 1.00 ms of the 8.33 ms GPU frame. Qualification requires a fitting clouds-absent bracket.
- Assumption: only fair weather must hold display refresh. WP25 measures the release game's 1920×1080 Apple TAAU window in one sitting alone. Baseline refresh losses go to `PLATFORM-RUNTIME-MAC` and the performance phase. [Cadence rule](DESIGN.md#holding-the-displays-refresh-while-clouds-drift-wp19-and-wp20).
- Assumption: WP12 records and investigates broken and overcast cost and finished-sky cadence. Further tuning belongs to the performance phase.
- Assumption: sunset uses ordinary valley framing with fair or overcast weather and a matching cloud-off control.
- Assumption: gameplay queries use committed weather. The governor preserves the volume's fill cadence. [Sampling and clear-column guarantees](DESIGN.md#the-weather-volume).
- Assumption: WP12 closes after the `APPLE-PRESENTATION` governor and MetalFX packages. It records weak noon relief on broad library lobes. The [noon-relief follow-up](DESIGN.md#the-noon-relief-follow-up) awaits the lead.
- Assumption: WP22 owns shafts seen from inside mist below broken cloud. [Risk 15](DESIGN.md#risks).
- Assumption: Ground pays its full-refresh trace even at zero fog, where it must match the view without Ground.
- Assumption: the far-mist toggle is the only inspection from inside upper cloud.

## WP1 The weather over any place and time is computed on the CPU alone, from a clear sky to overcast, and repeats exactly: done
[review](../../../.orchestrate/evidence/CLOUDS/WP1-review.md)

## WP13 Mist, fog and low cloud over any ground are computed on the CPU alone, and a game can ask how far it can see: done
[review](../../../.orchestrate/evidence/CLOUDS/WP13-review.md)

## WP2 Cloud shade crosses the valley in step with the weather, with no cloud drawn: done
[review](../../../.orchestrate/evidence/CLOUDS/WP2-review.md)

## WP3 Fair-weather cumulus stands over the valley under the engine's own sky, and what it costs is on record against the display's refresh

[Review](../../../.orchestrate/evidence/CLOUDS/WP3-review.md)

## WP4 The same sky and the same shade draw in Chrome

[Review](../../../.orchestrate/evidence/CLOUDS/WP4-review.md)

## WP5 Clouds are lit through the whole day: bright sides and shadowed bases at noon, a silver lining against the Sun, sunset colour, and dark shapes against the stars

[Review](../../../.orchestrate/evidence/CLOUDS/WP5-review.md)

## WP18 Small cloud products check Metal and portable limits with headroom

[Review](../../../.orchestrate/evidence/CLOUDS/WP18-review.md)

## WP6 A cloud made as content stands in the sky where the weather or the game puts it, lit and shading like the clouds around it, and one grows through its staged keys

[Review](../../../.orchestrate/evidence/CLOUDS/WP6-review.md)

## WP7 The sky runs from clear through fair and broken to overcast and back, and its clouds drift, form, grow and thin

[Review](../../../.orchestrate/evidence/CLOUDS/WP7-review.md)

## WP19 While clouds drift, the game can say where each lost refresh went, and the losses the clouds cause are fixed

[Review](../../../.orchestrate/evidence/CLOUDS/WP19-review.md)

## WP20 With clouds drifting, the player sees a new frame as steadily as in the same game without them, in its ordinary window on the Mac

[Review](../../../.orchestrate/evidence/CLOUDS/WP20-review.md)

## WP8 Under a clouded sky the land is lit by the clouds: an overcast valley is grey and soft, haze dims with it, and polished surfaces reflect the clouds

[Review](../../../.orchestrate/evidence/CLOUDS/WP8-review.md)

## WP9 A visitor changes coverage, cloud type, wind and time of day with the controls, and the sky holds up in motion, on the Mac and in Chrome

[Review](../../../.orchestrate/evidence/CLOUDS/WP9-review.md)

## WP10 The twelve accepted cloud volumes and the growing congestus each read as themselves in the finished sky

[Review](../../../.orchestrate/evidence/CLOUDS/WP10-review.md)

## WP14 Mist lies in the valley's hollows and fades the land near the camera, in the land's own light

[Review](../../../.orchestrate/evidence/CLOUDS/WP14-review.md)

## WP15 Mist and fog banks reach the horizon, low cloud hides the hilltops, and a climbing camera passes into the cloud and out above it

[Review](../../../.orchestrate/evidence/CLOUDS/WP15-review.md)

## WP16 Through a day mist forms after dusk and burns off in the morning, haze runs from crisp to murky, and a visitor sets them, on the Mac and in Chrome

[Review](../../../.orchestrate/evidence/CLOUDS/WP16-review.md)

## WP11 Clouds drift over the open sea, shade it and show in its reflections, and a fog bank drifts ashore

[Review](../../../.orchestrate/evidence/CLOUDS/WP11-review.md)

## WP23 The weather's own clouds take a new form, a cluster of rounded heaps, in what a game reads and in stills drawn from it on the CPU

[Review](../../../.orchestrate/evidence/CLOUDS/WP23-review.md)

## WP24 The engine draws, shades and answers for the new cloud form on the Mac and in Chrome, and the old form is gone

[Review](../../../.orchestrate/evidence/CLOUDS/WP24-review.md)

## WP26 The owner accepts the fair-weather sky in both valley pans

Close WP26.1 with the [six replacement clips and builder’s assessment](../../../.orchestrate/evidence/CLOUDS/WP26/replacement/README.md).
The [recorded WP26.2 answer](RECORD.json) accepts both fair pans on Metal and Chrome at
`trial/clouds-wp26-replacement@628b0d2d3`. Use that reply and the linked form digest to close WP26.2
and merge the verified checkpoint. The two held sunset clips are WP27’s baseline.

## WP28 The fair valley updates its weather and cloud shadows within the cloud budget

Start with the [landed measurements and controls](../../../.orchestrate/evidence/CLOUDS/WP17/merged-fair/replan-attribution.md).
Use WP28's quiet reservation for the two shader substitutions and the update budget. Deliver the cheaper
shared products and the measured trace, resolve and attachment costs to WP29.
[Repair design](DESIGN.md#fair-weather-renderer-repair-wp28-and-wp29)

## WP29 The repaired fair sky keeps its crowns and clearings at gameplay cost

Use WP28's measurements to remove the remaining cost from trace, reconstruction and compose.
Replay the [accepted pans and held sunset](../../../.orchestrate/evidence/CLOUDS/WP26/replacement/README.md)
and use WP29's quiet reservation for the deciding 2 m development bracket
before promoting the integrated checkpoint. Check the real full-screen extents and clouds-off
headroom early enough to distinguish a platform limit from the cost of the repair.

## WP17 The valley clouds hold their form, low-Sun relief and motion at gameplay settings

Qualify WP29 on a fresh release build. Retain WP17.10's archived defect controls. Start with
the accepted pans and the [gameplay cost screen](DESIGN.md#gameplay-cost-wp177) at 2 m and 40 m,
in the original window and at full screen. A confirmed miss ends qualification with the
checkpoint, cause and receipts. On a fitting build complete the seeded-field controls, the
remaining inspections and WP17.5's first-frame fixture. WP27 takes that qualified renderer next.

## WP27 The owner accepts a gorgeous sunset over the valley clouds

Start from the fair-weather renderer qualified by WP17.
Use the [sunset lighting design and inspection](DESIGN.md#sunset-lighting-wp27) for one candidate
and at most one targeted revision. The lead watches the matched player clips first. Preserve the
fair 10° views on both targets and repeat the affected WP17.7 field comparisons if the stripe
repair changes density or its reconstruction. WP27 runs alone to qualify the held sunset, the
twilight descent and the original fair workload at both eye heights in the comparison window.
At full screen, measure both sunsets at both heights and reuse WP17 fair receipts where the
qualified work is preserved. Remeasure each affected fair height on the candidate. Show the owner a candidate
that passes the visual inspection and the 67% gameplay cost screen. Record the owner’s sunset
decision against the checkpoint and form digest before merging it.

## WP25 With the new clouds drifting, the player still sees a new frame as steadily as in the same game without them

Run the accepted WP27 renderer, identified by its refreshed fair-weather fixture, through
[WP20's wind series](DESIGN.md#holding-the-displays-refresh-while-clouds-drift-wp19-and-wp20).
If a cloud run does not hold, end `BLOCKED` with the series and build no repair.

## WP12 On the Mac's Apple recipe the sky runs with MetalFX and the governor, its cadence on the built-in display is on record, and the module is closed

Run WP12.1's check first. If it fails, end `BLOCKED` with `needs_dependency` and build nothing. WP12.6 needs
the owner's attended sitting; do every other item first.

## WP22 Below broken cloud, shafts of sunlight stand in the valley's mist

Follow [the broken-cloud shaft follow-up](DESIGN.md#the-broken-cloud-shaft-follow-up-wp22). Take
WP22.6's starting cost arms first, and note that commit for WP22.8.
