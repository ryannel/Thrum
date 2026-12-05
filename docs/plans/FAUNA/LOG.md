# FAUNA log

- 2026-12-05 The [owner’s forest goal](../../design/NEXT-GOAL-FOREST-SHOWCASE.md) asks for “a little river flowing through the scene with animals moving around.” Added WP1, WP2 for the running forest.
- 2026-12-05 Design review 1. WP1 selects poses across the main view, mirror and shadow draws. Both host inspections follow a flex seen only in the mirror.
- 2026-12-05 Design review 2. WP1.5 reads the motion supplied to reconstruction at a moving limb and a stationary point, then checks invalid correspondence on re-entry against C07.
- 2026-12-05 Design review 3. WP1.4 refuses a travelling clip root. The C03 movement policy requests route travel once, and WP2 checks gait and hoof contact against achieved motion.
- 2026-12-05 Design review 4. WP2 compares clear and wet approaches at one held hour. It follows the actual hoof and wing poses through pause, resume, an hour jump and replay.
- 2026-12-05 Design review 5. WP1.3 exercises assembled binding identity with a valid triple and a same-size, differently ordered clip before asset audition.
- 2026-12-05 Design review 6. WP1.6 and WP2.4 require measured near and far costs on the shared Mac for the fixtures and selected animals. Full-forest cadence stays with SHOWCASE WP17.
- 2026-12-05 Took the culling suggestion. A conservative sphere can still lose a turning wing to a bind-pose normal cone, so the design applies the existing visibility requirement to both tests through clips and blends.
- 2026-12-05 Design review 2, Must Fix 1. WP1.3 now exercises runtime admission of a cooked skin with a matching 12-joint binding and an influence at index 12, alongside the reordered clip. Both refusals must leave the last good generation drawing under CONTENT-LOOP’s publication rule.
- 2026-12-05 Took the motion-check suggestion. WP1.5 requires GPU admission so an unavailable Metal adapter fails the standalone check.
- 2026-12-05 WP1 implements a three-product in-place cook, atomic cooked residency and portable indexed vertex skinning. The clearing uses an original twelve-joint roe fixture. Static meshes keep their existing draw path. Skins use a conservative full-clip sphere and no bind-pose normal cone.
- WP1 traces each instance’s previous submitted main-view pose to C07. Side, silhouette and reflection-only camera shots use one pose per instance across the draw union. The cost switch isolates the same main-view shader draw for Metal stage-boundary timestamps, leaving ordinary playback fused.
- WP1 builder proof is in `.orchestrate/evidence/FAUNA/WP1/index.md`. Both T2 targets show separate gait phases and a complete reflected flex. Mac Metal refused both hostile replacements, restored the good drawn rig on a new device, and agreed with the analytical limb motion probe. The cooker refused invalid authoring. In the matched cost pair, far sampling wrote 95,232 palette bytes versus 221,184 near. The loaded timestamp pair is not a display-cadence claim.
