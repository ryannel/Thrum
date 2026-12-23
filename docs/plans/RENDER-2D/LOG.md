# RENDER-2D log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/RENDER-2D/LOG.md`).

- 2026-12-21 WP16 built. `Draw2d` gains `rect`, `line`, `polyline`, `circle`, `ring` and `shape`
  returning `ShapeDraw`, `LineDraw` and `RingDraw`, kept as screen state in `Looks` (`ScreenShapes`)
  and reported by `TestScreen::drawn_shapes`. Shapes expand into frame rows of the scene's one sprite
  draw on slot 0's `shape_sheet()` with a 1×1 centred frame for crisp rects, pixel-snapped hairlines,
  polylines and rings (<=128 segments), and an analytic `SPRITE_DISC` frame kind in `pass.wgsl`.
  To hold the device-test ratchet, `sprite_colour`'s SDR/float device cases run as one case.
  Verified: WP16.1 (6/6 CPU), WP16.2 (8 Metal readings), WP16.3 (Chrome WebGPU), WP16.4 (outside game,
  `test_sdk_guides.py` 13/13, 1,610 doc tests). Evidence: `.orchestrate/evidence/RENDER-2D/WP16/`.
- 2026-12-21 WP16 review repair (`a73ec37d6`). Added analytic per-axis 1-output-pixel box coverage
  (`SPRITE_BOX` + 1.5-px per-axis vertex padding in `pass.wgsl`) for `FRAME_PIXEL`, shared one
  `shape_sprite_scene` constructor across `Hosted::new` and `install_program` (live reload), closed
  interior vertex notches on dashed polylines, and added direct empty-shapes row unit tests. Re-verified
  WP16.1–WP16.4 on Metal and Chrome WebGPU including clipped dashes, 1.5-px strokes, zoomed-out subpixel
  shapes, dashed polyline corners, and scene-rebuilding live reload.
- 2026-12-22 WP17 built (`522a4c66d`, rebased onto `eaa1ae385`). Authored `assets/effects/<name>.effect.ron`
  files validate in `thrum-cook`, generate `EffectAsset` constants in `src/art.rs`, and hot-reload with 0
  Cargo units via `reload_effects`. Closed-form CPU particle evaluation emits frame rows into the scene's
  one sprite draw (16×16 soft dot on slot 0 when no sprite is named), with `Draw2d::emit`/`EmitDraw`,
  `BurstDraw` overrides, `Scene::max_particles`, `Particles` setting, and `TestScreen::particles()`.
  Verified WP17.1–WP17.5 on Metal, Chrome WebGPU, outside game, SDK guide guard and `night-street`
  `Effects` scene (960 frames, 22.09 s realtime 1920×1080). Evidence: `.orchestrate/evidence/RENDER-2D/WP17/`.
- 2026-12-22 WP17.4's check timed out on the script's checkout: at a load of about 140 its cold tool build took
  15 minutes and the outside game's first `thrum check` took 7, all under the `gpu` lock. No assertion failed. The
  outside game's script now keeps its builds in `$TMPDIR/thrum-wp17-builds`, and its `warm` command fills that
  folder with no lock held. A run reuses the installed tool only at the same revision, and always makes the
  game, its cooked store and its pictures afresh. Engine code is unchanged. Log:
  `.orchestrate/evidence/RENDER-2D/WP17/warm.log`.
- 2026-12-22 WP17.5 recaptured, and its scene repaired. The earlier inspection passed wrongly: the rain read as snow,
  started below the view's top edge, and the tail broke into beads. Rain is now slanted streaks born above the view.
  Only `examples/night-street` changed. Verified: `inspection-mac.md` and a CPU test of even rain.
  - Proposal for a planner: an effect file has no way to point a particle along its path, so the scene needs five rain
    files and five turned drawings for one gust. A `facing` field that turns a particle to its velocity would need one.
  - Seen: `thrum run` writes an asset constant longer than 100 columns on one line and rustfmt splits it, so the
    catalog then reads as stale (T0612). The scene uses a shorter name.
