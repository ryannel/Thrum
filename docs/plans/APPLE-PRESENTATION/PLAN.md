# APPLE-PRESENTATION plan

Reconstruction, display and the quality governor (gate G4), governed by
[the G3t boundary decision](../../design/decisions/G3T-METAL-BOUNDARY.md) and C04, C06, C07 and C12.
[Design](DESIGN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list and seam rulings](../ARCHITECTURE.md#interfaces) · paired plan [APPLE-TILE](../APPLE-TILE/PLAN.md)

## Open for the owner

- Assumption: aim for about 2 s per fast test when run alone on a quiet Mac. The owner can revise this target.
- Assumption: the governor drops scale after three frames over budget, recovers at most one step per second,
  and makes at most two scale changes on an unloaded route.
- Assumption: WP10 pins wgpu-hal 30.0.1 for the Metal library loader. WP12 adds the archive to that copy.
- Assumption: WP12 also pins wgpu-core 30.0.1, changed only so that a pipeline cache's header can be written and
  checked on Metal. Released wgpu-core does that for Vulkan alone, so the archive cannot be saved or loaded
  through wgpu without it.
- Assumption: WP16 keeps the device safe for timestamp query sets created at the engine's one call site. Code
  that creates one with wgpu directly, in the same process and at the same moment as an engine request, is not
  protected, because that needs a change to wgpu's Metal backend. The owner can ask for that change.
- Assumption: a viewer cannot see a brightness difference under 1% of a frame's mean luminance, so D8.3 allows
  MetalFX that much. It is a little under one step of the 8-bit output at the brightness of D8.3's frames.
- Assumption: until WP17 shows 120 Hz held, a full-screen window asks for 60 Hz by itself and a smaller window
  keeps the display's full refresh. A launch setting forces either.
- Assumption: the output scale is promoted only if it holds 120 Hz on the populated exit flythrough as well as
  on the bare valley route, so the promoted value covers both routes.
- Assumption: both of the Mac's recipes use the one full-screen output scale, measured on the Apple recipe, so
  the showcase's rows compare at one extent. The showcase records the cadence the portable recipe achieves at the shipping rate.

## WP1 Every pixel of the valley carries correct motion under jitter, including the sky and stars: done
[review](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP1-review.md)

## WP2 Depth, motion, reactive and exposure are stored for reconstruction, and history advances only with submitted frames: done
[review](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP2-review.md)

## WP3 TAAU reconstructs the valley at native scale in the game, on the Mac and in Chrome: done
[review](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP3-review.md)

## WP4 The valley fills the window at any size, and keeps presenting while the window is resized: done
[review](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP4-review.md)

## WP14 The retained native valley images reflect the corrected material mip bias: done
[review](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP14-review.md)

## WP13 A small exposure check catches a twilight brightness rebound: done
[review](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP13-review.md)

## WP5 Render scale steps during play with no hitch and no history reset: done
[review](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP5-review.md)

## WP15 Chrome's SDR valley matches the retained frames again: done
[review](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP15-review.md)

## WP6 Highlights go brighter than SDR white on the built-in XDR display: done
[review](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP6-review.md)

## WP16 The long tests pass again, and running out of GPU timers is a named error, not a lost device: done

## WP7 The governor holds the display rate under forced load, then recovers step by step: done
[review](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP7-review.md)

## WP8 MetalFX reconstructs the valley on Apple tile, with TAAU as its prepared fallback: done
[review](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP8-review.md)

## WP9 Surface, device and display changes create nothing during play, and launch-to-ready time is on record: done
[review](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP9-review.md)

## WP10 Shaders compiled ahead of time load at launch with no WGSL translation, and pipelines are prepared in parallel: done
[review](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP10-review.md)

## WP12 A warm launch compiles no pipeline: the local pipeline archive is proved by a strict fresh-process run: done
[review](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP12-review.md)

## WP11 Apple tile with MetalFX and EDR is compared with portable TAAU on the route, and each clause of G4 is proved: done
[review](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP11-review.md)

## WP19 The long tests pass again: the output-scale device test passes beside the other tests of its binary: done
[review record](RECORD.json)

## WP18 A launch setting draws the valley below the window's pixel size and the display scales it to fill, with no hitch at the change: done
[review record](RECORD.json)

## WP20 The Mac render worker spends its deadline on work the current display interval needs: done
[review record](RECORD.json)

## WP21 Numbered Mac submissions can deliver three ordered timing reports across two render slots: done
[review record](RECORD.json)

## WP23 MetalFX delivers the clear setting Sun’s gradient to the display pass

Start with the three-arm capture at `8518f5c5f6cf` on `build/apple-presentation-4677b76c`.
Its diagnostic patch and raw captures are in the [builder’s handoff](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP22/README.md).
Trace the colour and exposure bindings in the native scaler encode, repair the provider, and
hand WP22 the repaired capture after review. [Reconstruction design](DESIGN.md#metalfx-and-the-clear-setting-sun-wp23)

## WP22 The clear setting Sun retains highlight detail on the Apple output at headroom two

Use WP23’s reviewed 32 post-MetalFX samples and their GPU exposure for the Metal RGBA16Float
guard. Tune the scene-wide shoulder and inspect the submitted half-float output alongside the
WP6 identity controls.
[Display design](DESIGN.md#clear-sun-detail-at-headroom-two-wp22)

## WP24 The bright core of the setting Sun retains detail in SDR on Mac and Chrome

Start with the [Portable shoulder audit and three submitted disks](../../../.orchestrate/evidence/SHOWCASE/WP8/integrated-release/fixed/README.md).
Use release `6212c6c7f46a` from `build/showcase-29afac37`, with the same 32 positions and resolved
exposure through quantization. Keep WP24 and WP25 independently selectable for APPLE-TILE WP18.
[SDR shoulder](DESIGN.md#the-clear-sun-on-an-sdr-surface-wp24)

## WP25 Distant scatter stays steady in the held Chrome view

Use the reviewed shader at `845ac63e8658` as the starting point. WP25.1 has two fixed stage
witnesses and a capture-off cost pair. Reuse the reviewed records when the shader, selection and
inputs match. WP25.2 is the visual decision. Play the half-draw dusk in context before opening crops.
If a square still catches the eye, use the accepted submissions around that flash to isolate what the
resolve added. The existing reveal and moving-light checks guard changes to the candidate.
[Reviewed stages, timing and player view](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP25-review.md) ·
[Resolve design](DESIGN.md#temporal-stability-of-distant-scatter-in-chrome-wp25)

## WP26 A nearer moving beam stays in front of a thin post

Extend the crossing already in the hardware reveal fixture with the dark-green beam at 0.81 over
the pale post at 0.80. Use the retained failing shader as the negative control. Give APPLE-TILE
WP18 the reviewed resolve and the WP25 dusk and cost evidence for the shader it will activate.
[Crossing design](DESIGN.md#opaque-beam-crossing-a-post-wp26)

## WP27 A graphics device lost in the middle of a frame no longer crashes the Mac game when MetalFX is on

Finding U1-1 of the 12 December code review. The lost-device case in `runtime/tests/device/native.rs` destroys
the device after encoding; this one destroys it before.
[Design](DESIGN.md#a-native-segment-on-a-device-that-has-just-been-lost-wp27-finding-u1-1)

## WP28 A long Mac or iPhone session no longer collects Objective-C objects on the render thread

Findings U1-2 and GAP6-3. Do not measure the growth first.
[Design](DESIGN.md#the-render-worker-drains-its-autorelease-pool-every-request-wp28-findings-u1-2-and-gap6-3)

## WP29 A pipeline missing from the Mac's saved pipeline archive is always compiled, whatever Metal's error message says

Finding GAP1-1. Change the archive patch file and the vendored copy together, so the pin check passes. Cargo will
not run the vendored backend's own unit tests from this workspace, so the cases go in `thrum-render`'s
`pipeline_archive` tests. U2 reviews the patch as this leaves it.
[Design](DESIGN.md#a-pipeline-the-archive-cannot-serve-is-still-compiled-wp29-finding-gap1-1)

## WP17 The valley holds the display's full 120 Hz at full screen on the built-in display

After V1-FRAME-COST WP10 delivers its [qualified candidate](../V1-FRAME-COST/DESIGN.md#the-candidate-for-the-next-sitting-wp10),
integrate WP17’s rate change from `4680422f5c42` with WP20’s admission and carry forward the D17.1 proof.
Collect D17.5’s under-load witnesses before the sitting. Follow the [full-screen qualification](DESIGN.md#reaching-the-full-refresh-at-full-screen-wp17)
for selection, closing, visual cues and the D17.6 timing pair. Use the complete exit flythrough for D17.2.
Record the result in `.orchestrate/evidence/render/G4-PAIRED-<date>.md` and the maturity ledger.
Invite the owner to look at the panel and continue while they review. [Builder handoff](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP17-handoff.md)

## U1 The owner can read, in one reviewed document, what Thrum's Metal pipeline cache would offer wgpu and what to settle there first: done
[review record](RECORD.json)

## U2 The two local wgpu cache patches pass independent code review and cache tests on Metal

Review the HAL archive and core header against the release Thrum builds. The [refreshed U1 briefing](../../../.orchestrate/evidence/APPLE-PRESENTATION/U2/upstream-notes.md)
maps the diffs. Use the independent work-package review for the code judgement.
[Local patch design](DESIGN.md#local-metal-pipeline-cache-patches-u2-and-u3)

## U3 Thrum isolates the local cache patches and flags the wgpu release that can replace them

Start at thrum-render's archive preparation, its public round-trip test and WP10's Metal build wrapper.
Run the same cooked-stage load proof with both cache patches present and again with only the stage-record
patch. Put the removal steps in
[the pin provenance](../../provenance/APPLE-PRESENTATION.md). Exercise the release notice with a
known-positive case while the live release is still outside Thrum's control.
