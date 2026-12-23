# RIVERS log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/RIVERS/LOG.md`).

- Checked the intermediate flood and recession volumes against integrated bed columns and
  the island spring against its supply ledger. A Chrome comparison of the submerged rock
  isolated an air-side sun glint on the bed. The receiver now uses the submerged light
  direction and dielectric contrast. The bank-walk and performance verdicts remain open.

- 16 December 2026. Added the original Bend and Cinder surveys and their matched
  timing recorder. Restored actual casters in secondary depth passes after correlating
  missing Metal timings with empty shadow work. Pilot receipts covered every submitted
  pose. Full paired qualification, instrumented work counts and elapsed-time walks remain open.

- 16 December 2026. A separate observer counted 13,380,253 fewer depth trials
  on the bend and 13,284,447 fewer in the gorge for Play in a 191-pose pilot.
  The invoked coverage masks matched. This is diagnostic work under load.
  Recheck the integrated build, bank crossing and frame times before promotion.

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  The lead's hold is lifted. WP6 and WP11 (the waterfall) are dropped by the owner. WP6 had two failed reviews and its
  handoff stays in the evidence folder. Checked against main: WP16's code and CPU cases are there, so its two items join WP18,
  which comes first now. WP17 is ready as written. WP19 aims for 60 with a floor of 30 and waits for WATERS WP50.

- 2026-12-23 WP18. Verified: two full takes on Metal under load, the record on main at 581291176
  ([report](../../../.orchestrate/evidence/RIVERS/WP18/REPORT.md)). Looking at the sky, the cloud trace spans 83–205 ms and
  is the largest cost on both reaches. It is `CLOUDS`' to fix, outside WP19's listed water fixes. An unregistered chart costs
  13–25 ms more than the same chart registered, in the water surface pass, which is `WATERS`' to look at.
  Chart bounds, gains, cadence, depth refinement, mirror, stride and the moving Sun are unresolved under this load, so no default changes.
  Added `BandSupport::correction` and the `surveyed_river` example.
  The verifier now binds a take to the main commit it ran on and to an unchanged scene and recorder. Before, any engine
  merge voided it. `valley_cost.py warm` compiles the shaders first, because one cold arm took up to 298 s and a warm one about 25 s, so a cold take could overrun the lock limit.
  Probably true, not isolated: the unregistered chart takes the general chart path.
