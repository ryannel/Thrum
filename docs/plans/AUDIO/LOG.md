# AUDIO log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/AUDIO/LOG.md`).

- 2026-12-20 WP8 added opt-in room paths to the handle and shared mix. Committed SIM-3D rays
  selected detours of 449 and 947 frames. Silent Mac pulls verified arrival, treble loss, the
  2,496-frame reflection tail, linear transitions, epoch clearing and no heap work in the pull.
  The silenced Mac listening room replayed the crossing. Audible clicks remain for the owner's
  ear. [WP8 proof](../../../.orchestrate/evidence/AUDIO/WP8/README.md)
- 2026-12-21 Planned WP10 for track 15 S4 while WP9 builds unchanged. In the opt-in crowded mix,
  priority ranks ahead of loudness with speech defaulted above effects, unvoiced emitters track
  virtual loop phase by elapsed mix frames and pitch without pull work, and cooked layered music
  streams from a fixed-capacity block queue with starvation and WP6 stand-in recovery. Audible
  speech clarity stays in the Mac listening room under GAME-SDK WP19.
- 2026-12-21 WP9 added optional short-HRTF headphone spatialisation (4 taps/ear, 32-frame history)
  and radial Doppler motion on one selected listener. Silent Mac pulls verified direction,
  half-turn symmetry, distance attenuation, Doppler pitch, teleports, stereo fallback, retained
  digest `348499a9c1faca35`, split-pull continuity, epoch clear, zero pull heap activity, and the
  import-free Wasm build. Perceived placement remains for the owner's ear.
  [WP9 proof](../../../.orchestrate/evidence/AUDIO/WP9/README.md)
- 2026-12-21 WP10 added opt-in crowded-mix priority, virtual-voice loop phase continuity with zero
  pull work on unvoiced emitters, and bounded-block progressive streaming for cooked QOA tracks
  (native, Chrome handle/wire/port, Mac listening room and `docs/SOUND.md`). Silent Mac pulls,
  WP6 stand-in recovery, Wasm digest `348499a9c1faca35` and zero pull heap activity passed; fix
  round repaired Chrome close/reopen progressive checkpoint restore (in-stretch seek, lazy loop
  seek, bounded unconsumed-block retention across worklets) and verified 160,000 frames bit-exact
  under Node. [WP10 proof](../../../.orchestrate/evidence/AUDIO/WP10/README.md)
- 2026-12-23 River Gun asked for treble lost with distance and an outdoor echo. Both are engine work by what Unreal, Unity and Godot give a game. New: WP11, a
  [heading](DESIGN.md#far-sounds-outdoors-wp11-a-heading) for after the first release, with its choices recorded. The sound files it also asked for are the owner's choice, in [the module list](../ARCHITECTURE.md#the-fourth-batch-from-river-gun).
