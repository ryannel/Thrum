# ATMOSPHERE plan

[Design](DESIGN.md) · [Done-when file](DONE.json) · [Completed package reviews](RECORD.json) · [Log](LOG.md) · [Module list](../ARCHITECTURE.md)

## Weather over the valley and sea

Compare the [overcast camera response](DESIGN.md#adapting-to-an-overcast-sky) through the
[CLOUDS passage](../CLOUDS/PLAN.md#weather-front-delivery) and into low light. Check
the horizon against the storm, the reflection against the same sky and the timing of
the light on land. Keep the two existing air and mist measurements with the river replay.

For the [waterline comparison](../CLOUDS/PLAN.md#next-session-on-water-air-and-light),
hold the sky, metering settings and hull track fixed between the two
runs. Inspect the direct solar path, the return through reflected
mist and the final display values separately. Check a bright opening
against an occluded Sun before changing the response across scenes.
Keep the slab and transparent-provider checks in the proving ground at
the original quadratic depths. Check the same 80 m lit and sheltered rays
on both grids in `haze_scale_gpu` and the short paths in moving ground mist.

## Open for the owner

- Assumption: WP14.8 judges the 1 m radius by visible contact and the two-step smooth-ground allowance. An exact world-space cutoff for every depth-buffer sample is outside its scope.
- Assumption: WP14.6 records paired costs and ways to reduce them. `APPLE-PRESENTATION` WP17 owns the full-screen 120 Hz judgement. If WP14 slows the frame measured at its closing sitting, the builder asks the lead to repeat that sitting.
- Assumption: the valley and exit showcase request screen-space ambient occlusion on Mac and Chrome. Other engine scenes opt in. `CREATOR` and `GAME-SDK` own their scenes’ defaults.
- Assumption: a one-frame delay is acceptable if the darkening follows an object that arrives or leaves within a few frames.
- Assumption: off-screen and hidden objects contribute no screen-space occlusion, and mirrors show none. The traced method covers those cases.
- Assumption: a scene requesting occlusion falls back to screen space where rays cannot run. A device with insufficient bindings refuses the scene.
- Assumption: at the `sunset-sun` stop, where the west ridge shades the whole view, the land may read in one even tone at the V1 exit. Light cannot separate it. The other choice is evening haze lying in the exit's valley, which is weather and would be planned across `CLOUDS` and `SHOWCASE`.

## WP5 Other modules read the one sky and Sun, and one cloud optical depth dims direct sunlight once

## WP9 Haze near sea level deepens evenly to the horizon: it no longer thins just above the horizon or lies in bands across low ground and water, on the Mac and in Chrome

## WP10 A balloon adrift over the valley no longer lays a dark bar across the far ground or blinks one on and off: beyond the Sun's shadow maps, only the ground and what stands on it cast shadow

## WP11 Small Metal probes keep the atmospheric lookup checks fast

## WP6 The valley's sky and sunlight pass the route in motion on Mac and Chrome, and G3s closes

## WP7 Haze thickens from crisp air to murk and takes the colour of its kind under a control, and shafts of sunlight stand in it below ridges and broken cloud, on the Mac and in Chrome

## WP8 A test bank of fog stands in the valley: the land fades into it, sunlight dims inside it, and the camera walks in and out of it, on the Mac and in Chrome

## WP3 A renderer developer can reproduce the shadow sampling failure and assess one filter offline

## WP4 A renderer developer can locate finite-disk shadow errors on reproducible terrain and caster cases

## WP12 The sky's charts are rebuilt over several frames under the governor, so they cost each frame a fraction of what they did and nothing in the sky is seen to update

## WP13 Sun shadows hold still as the Sun moves, start at the foot of what casts them, and thin out with distance with no line where they stop, on the Mac and in Chrome

[WP13 review](../../../.orchestrate/evidence/ATMOSPHERE/WP13-review.md)

## WP15 The native valley references reproduce the merged Sun cascades

## WP14 Things standing in shade look grounded: a soft darkening where they meet the ground, steady while flying, on the Mac and in Chrome

## WP16 Updating the sky and reflection charts costs less on the governed valley and exit

## WP17 The portable Sun filter reproduces Chrome’s retained day scene-linear frames

## WP18 The exit valley has a daylight sky, a dark night, balloons that recede into haze and a clear setting Sun on all three rows

## WP19 The metered clear Sun retains its scene-linear detail from bright sky to shaded ground

## WP20 Ground and props light continuously as the low Sun crosses the lookout

## WP21 The moonless exit shows depth from the near ground to the ridge

## WP22 The ridge at dawn and the foreground at dusk change light continuously at the authored rate

## WP23 A scene with clouds overhead and sunlight through water draws, and two features can no longer claim one slot of the forward light group unnoticed

## WP25 Ground fog softens a wooded ridge without showing a second Sun in front of it

## WP26 Chrome draws Sun shadows without a zero-instance warning

Follow [empty Sun draws](DESIGN.md#empty-sun-draws-wp26) independently of the browser timing work.
Use engine-owned inputs. Keep the Chrome check, affected revision ID and paired traces in the
WP26 working folder so the reviewer can match the original warning to the repaired scene.

## WP29 The wooded-ridge fog example compiles in the cross-target check

## WP31 Every sky reflection compute pipeline carries a Metal stage key for offline library and archive harvest

## WP30 A trunk or ridge in mist hides the Sun across the whole crossing while moving and held still, while an opening stays bright

## WP24 Sky reflections on rough surfaces cost a fraction of what they did to keep current, and look the same from noon through twilight, on the Mac and in Chrome

Code-review finding R5b-1. Retain the old counts as a selectable full-quality setting on both
targets. Compare the settings in WP24.2–4 and keep the full choice as default unless the lower
cost path wins with the same look.
[Reflection prefilter](DESIGN.md#the-reflection-prefilter-wp24)

## WP33 Shade takes the colour of the scene's own ground, and distant ridges fade as they do in ordinary air

Trial before code. The trial picks the default air; the ground colour and the named airs are built
whatever it finds. The haze lid of the review's item 9 is later work.
[Design](DESIGN.md#the-ground-below-the-horizon-and-ordinary-air-wp33)

## WP28 A player can see mist drift through light and shadow at play speed

Use [mist at play speed](DESIGN.md#mist-at-play-speed-wp28). Measure the visibility term
before adding a cheaper integration setting. Repeat the hidden-Sun review.

For the near view, compare the paired boat crossing with the same run
without body stirring. Check transmission against fine integration both
in front of the hull and out to the 500 m join. Include the drifting bank
and moving hollow in sunlight. Keep the empty, dry grid and the forward
shadow check. Count the maximum samples down a full column at each setting
and time the change on moving views.

## WP27 A maker can lower cloud tracing and Sun refresh cost while mist still moves

Later: start it after the two cloud trials of `CLOUDS` WP56, which may replace the trace it tunes.
Use [cloud light at play speed](DESIGN.md#cloud-light-at-play-speed-wp27) after RIVERS WP18.
Extend the replay checks. Keep trace and Sun scheduling with CLOUDS.

## WP32 Mist in a room is lit by the room and not by the open sky

Held, with no items, for `LIGHTING` WP2 and the lead's hold on air files:
[the air indoors](DESIGN.md#bounced-light-and-the-air-indoors-track-14).
